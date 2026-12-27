import hashlib
import json
import os
import shutil
import sqlite3
import uuid
from contextlib import contextmanager
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Optional
from urllib.parse import unquote

import httpx
from fastapi import Depends, FastAPI, HTTPException, Query, Request
from fastapi.responses import FileResponse, StreamingResponse
from pydantic import BaseModel

DATA_DIR = Path(os.environ.get("DATA_DIR", "/data"))
SAVES_DIR = DATA_DIR / "saves"
COLD_DIR = DATA_DIR / "cold-storage"
DB_PATH = DATA_DIR / "server.db"
STATIC_DIR = Path(__file__).parent / "static"

AUTH_TOKEN = (os.environ.get("CARTUCHEIRA_TOKEN") or os.environ.get("CARTRIDGEBAY_TOKEN") or "").strip()
ALERT_WEBHOOK_URL = os.environ.get("ALERT_WEBHOOK_URL", "").strip()
MAX_SNAPSHOTS_PER_GAME = int(os.environ.get("MAX_SNAPSHOTS_PER_GAME", "20"))
SERVER_VERSION = "0.2.0"

DATA_DIR.mkdir(parents=True, exist_ok=True)
SAVES_DIR.mkdir(parents=True, exist_ok=True)
COLD_DIR.mkdir(parents=True, exist_ok=True)


def utc_now() -> str:
    return datetime.now(timezone.utc).isoformat()


@contextmanager
def get_db():
    conn = sqlite3.connect(DB_PATH, timeout=30.0)
    conn.row_factory = sqlite3.Row
    try:
        yield conn
        conn.commit()
    finally:
        conn.close()


def init_db():
    with get_db() as conn:
        conn.executescript(
            """
            PRAGMA journal_mode = WAL;

            CREATE TABLE IF NOT EXISTS catalog_state (
                id INTEGER PRIMARY KEY CHECK(id = 1),
                updated_at TEXT NOT NULL,
                host_name TEXT NOT NULL,
                payload_json TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS save_snapshots (
                id TEXT PRIMARY KEY,
                game_id TEXT NOT NULL,
                game_title TEXT NOT NULL,
                source TEXT NOT NULL,
                note TEXT NOT NULL,
                size_bytes INTEGER NOT NULL,
                sha256 TEXT NOT NULL,
                created_at TEXT NOT NULL,
                host_name TEXT NOT NULL,
                file_name TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_snapshots_game ON save_snapshots(game_id, created_at DESC);

            CREATE TABLE IF NOT EXISTS cold_archives (
                id TEXT PRIMARY KEY,
                game_id TEXT NOT NULL,
                title TEXT NOT NULL,
                source TEXT NOT NULL,
                platform TEXT NOT NULL,
                original_drive_id TEXT NOT NULL,
                original_size_bytes INTEGER NOT NULL,
                compressed_size_bytes INTEGER NOT NULL,
                sha256 TEXT NOT NULL,
                cover_url TEXT,
                hero_url TEXT,
                steam_appid INTEGER,
                heroic_app_name TEXT,
                heroic_runner TEXT,
                archived_at TEXT NOT NULL,
                file_name TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS action_queue (
                id TEXT PRIMARY KEY,
                action_type TEXT NOT NULL,
                payload_json TEXT NOT NULL,
                status TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                result_message TEXT
            );
            """
        )


init_db()

app = FastAPI(title="Cartucheira Homelab Server", version=SERVER_VERSION)


def require_auth(request: Request):
    if not AUTH_TOKEN:
        return
    header = request.headers.get("Authorization", "")
    token = ""
    if header.lower().startswith("bearer "):
        token = header[7:].strip()
    if not token:
        token = request.query_params.get("token", "").strip()
    if token != AUTH_TOKEN:
        raise HTTPException(status_code=401, detail="Token inválido ou ausente")


def disk_usage() -> dict[str, int]:
    usage = shutil.disk_usage(DATA_DIR)
    return {
        "total_bytes": int(usage.total),
        "used_bytes": int(usage.used),
        "free_bytes": int(usage.free),
    }


async def send_alert(title: str, message: str):
    if not ALERT_WEBHOOK_URL:
        return False
    try:
        async with httpx.AsyncClient(timeout=5.0) as client:
            if "discord.com/api/webhooks" in ALERT_WEBHOOK_URL or "discordapp.com/api/webhooks" in ALERT_WEBHOOK_URL:
                await client.post(
                    ALERT_WEBHOOK_URL,
                    json={"content": f"**[Cartucheira] {title}**\n{message}"},
                )
            else:
                await client.post(
                    ALERT_WEBHOOK_URL,
                    content=f"{title}: {message}".encode("utf-8"),
                    headers={"Title": f"Cartucheira — {title}"},
                )
        return True
    except Exception:
        return False


def row_to_snapshot(r: sqlite3.Row) -> dict[str, Any]:
    return {
        "id": r["id"],
        "game_id": r["game_id"],
        "game_title": r["game_title"],
        "source": r["source"],
        "note": r["note"],
        "size_bytes": r["size_bytes"],
        "sha256": r["sha256"],
        "created_at": r["created_at"],
        "host_name": r["host_name"],
    }


def row_to_archive(r: sqlite3.Row) -> dict[str, Any]:
    return {
        "id": r["id"],
        "game_id": r["game_id"],
        "title": r["title"],
        "source": r["source"],
        "platform": r["platform"],
        "original_drive_id": r["original_drive_id"],
        "original_size_bytes": r["original_size_bytes"],
        "compressed_size_bytes": r["compressed_size_bytes"],
        "sha256": r["sha256"],
        "cover_url": r["cover_url"],
        "hero_url": r["hero_url"],
        "steam_appid": r["steam_appid"],
        "heroic_app_name": r["heroic_app_name"],
        "heroic_runner": r["heroic_runner"],
        "archived_at": r["archived_at"],
    }


def row_to_queue(r: sqlite3.Row) -> dict[str, Any]:
    return {
        "id": r["id"],
        "action_type": r["action_type"],
        "payload_json": r["payload_json"],
        "status": r["status"],
        "created_at": r["created_at"],
        "updated_at": r["updated_at"],
        "result_message": r["result_message"],
    }


@app.get("/")
async def index():
    idx = STATIC_DIR / "index.html"
    if not idx.exists():
        raise HTTPException(status_code=404, detail="Dashboard não encontrado")
    return FileResponse(idx)


@app.get("/api/health")
async def health():
    d = disk_usage()
    with get_db() as conn:
        snaps = conn.execute("SELECT COUNT(*) FROM save_snapshots").fetchone()[0]
        archs = conn.execute("SELECT COUNT(*) FROM cold_archives").fetchone()[0]
        pend = conn.execute("SELECT COUNT(*) FROM action_queue WHERE status='pending'").fetchone()[0]
    return {
        "ok": True,
        "version": SERVER_VERSION,
        "auth_required": bool(AUTH_TOKEN),
        "disk_total_bytes": d["total_bytes"],
        "disk_used_bytes": d["used_bytes"],
        "disk_free_bytes": d["free_bytes"],
        "snapshots_count": snaps,
        "archives_count": archs,
        "pending_queue_count": pend,
    }


class CatalogSyncBody(BaseModel):
    host_name: str = "fedora"
    drives: list[dict[str, Any]] = []
    games: list[dict[str, Any]] = []


@app.post("/api/catalog/sync", dependencies=[Depends(require_auth)])
async def sync_catalog(body: CatalogSyncBody):
    now = utc_now()
    payload = json.dumps({"drives": body.drives, "games": body.games})
    with get_db() as conn:
        conn.execute(
            """
            INSERT INTO catalog_state (id, updated_at, host_name, payload_json)
            VALUES (1, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
              updated_at=excluded.updated_at,
              host_name=excluded.host_name,
              payload_json=excluded.payload_json
            """,
            (now, body.host_name, payload),
        )
    # Optional thermal alert if any external SSD exceeds 68C
    for drv in body.drives:
        temp = drv.get("temperature_c")
        if temp is not None and isinstance(temp, (int, float)) and temp >= 68:
            await send_alert(
                "Temperatura alta em SSD",
                f"{drv.get('nickname', drv.get('id'))} está em {temp:.0f}°C no {body.host_name}!",
            )
    return {
        "ok": True,
        "updated_at": now,
        "drives_count": len(body.drives),
        "games_count": len(body.games),
    }


@app.get("/api/catalog", dependencies=[Depends(require_auth)])
async def get_catalog():
    with get_db() as conn:
        row = conn.execute("SELECT updated_at, host_name, payload_json FROM catalog_state WHERE id=1").fetchone()
        archs = [row_to_archive(r) for r in conn.execute("SELECT * FROM cold_archives ORDER BY archived_at DESC").fetchall()]
        pend = [row_to_queue(r) for r in conn.execute("SELECT * FROM action_queue WHERE status='pending' ORDER BY created_at DESC").fetchall()]
    drives = []
    games = []
    updated_at = None
    host_name = None
    if row:
        updated_at = row["updated_at"]
        host_name = row["host_name"]
        parsed = json.loads(row["payload_json"])
        drives = parsed.get("drives", [])
        games = parsed.get("games", [])
    return {
        "updated_at": updated_at,
        "host_name": host_name,
        "drives": drives,
        "games": games,
        "cold_archives": archs,
        "disk": disk_usage(),
        "pending_queue": pend,
    }


# =========================================================================
# Feature #1: Versioned Save Cloud (SHA-256 deduplicated streaming .tar.zst)
# =========================================================================

@app.get("/api/saves/snapshots", dependencies=[Depends(require_auth)])
async def list_snapshots(game_id: Optional[str] = Query(default=None)):
    with get_db() as conn:
        if game_id:
            rows = conn.execute(
                "SELECT * FROM save_snapshots WHERE game_id=? ORDER BY created_at DESC",
                (game_id,),
            ).fetchall()
        else:
            rows = conn.execute("SELECT * FROM save_snapshots ORDER BY created_at DESC LIMIT 200").fetchall()
    return [row_to_snapshot(r) for r in rows]


@app.post("/api/saves/snapshots", dependencies=[Depends(require_auth)])
async def upload_snapshot(
    request: Request,
    game_id: str = Query("vault:all"),
    game_title: str = Query("Cofre Completo"),
    source: str = Query("vault"),
    note: str = Query(""),
    host_name: str = Query("fedora"),
):
    snap_id = uuid.uuid4().hex
    tmp_path = SAVES_DIR / f"{snap_id}.tar.zst.part"
    final_name = f"{snap_id}.tar.zst"
    final_path = SAVES_DIR / final_name

    hasher = hashlib.sha256()
    total = 0
    try:
        with open(tmp_path, "wb") as f:
            async for chunk in request.stream():
                if not chunk:
                    continue
                f.write(chunk)
                hasher.update(chunk)
                total += len(chunk)
    except Exception as exc:
        if tmp_path.exists():
            tmp_path.unlink(missing_ok=True)
        raise HTTPException(status_code=500, detail=f"Falha ao receber stream: {exc}")

    if total == 0:
        tmp_path.unlink(missing_ok=True)
        raise HTTPException(status_code=400, detail="Snapshot vazio")

    sha = hasher.hexdigest()

    # Deduplicate against the most recent snapshot of the same game_id
    with get_db() as conn:
        latest = conn.execute(
            "SELECT * FROM save_snapshots WHERE game_id=? ORDER BY created_at DESC LIMIT 1",
            (game_id,),
        ).fetchone()
        if latest and latest["sha256"] == sha:
            tmp_path.unlink(missing_ok=True)
            return {"deduplicated": True, "snapshot": row_to_snapshot(latest)}

        os.replace(tmp_path, final_path)
        now = utc_now()
        conn.execute(
            """
            INSERT INTO save_snapshots
              (id, game_id, game_title, source, note, size_bytes, sha256, created_at, host_name, file_name)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            """,
            (snap_id, game_id, unquote(game_title), source, unquote(note), total, sha, now, host_name, final_name),
        )

        # Prune oldest snapshots beyond MAX_SNAPSHOTS_PER_GAME
        old_rows = conn.execute(
            "SELECT id, file_name FROM save_snapshots WHERE game_id=? ORDER BY created_at DESC LIMIT -1 OFFSET ?",
            (game_id, MAX_SNAPSHOTS_PER_GAME),
        ).fetchall()
        for old in old_rows:
            conn.execute("DELETE FROM save_snapshots WHERE id=?", (old["id"],))
            (SAVES_DIR / old["file_name"]).unlink(missing_ok=True)

        saved = conn.execute("SELECT * FROM save_snapshots WHERE id=?", (snap_id,)).fetchone()

    return {"deduplicated": False, "snapshot": row_to_snapshot(saved)}


@app.get("/api/saves/snapshots/{snapshot_id}/download", dependencies=[Depends(require_auth)])
async def download_snapshot(snapshot_id: str):
    with get_db() as conn:
        row = conn.execute("SELECT * FROM save_snapshots WHERE id=?", (snapshot_id,)).fetchone()
    if not row:
        raise HTTPException(status_code=404, detail="Snapshot não encontrado")
    fpath = SAVES_DIR / row["file_name"]
    if not fpath.exists():
        raise HTTPException(status_code=404, detail="Arquivo do snapshot ausente no disco")

    def iter_file():
        with open(fpath, "rb") as f:
            while chunk := f.read(1024 * 1024):
                yield chunk

    safe_name = "".join(c if c.isalnum() or c in "-_" else "_" for c in row["game_title"])
    return StreamingResponse(
        iter_file(),
        media_type="application/zstd",
        headers={
            "Content-Disposition": f'attachment; filename="{safe_name}_{snapshot_id[:8]}.tar.zst"',
            "Content-Length": str(row["size_bytes"]),
            "X-Snapshot-Sha256": row["sha256"],
        },
    )


@app.delete("/api/saves/snapshots/{snapshot_id}", dependencies=[Depends(require_auth)])
async def delete_snapshot(snapshot_id: str):
    with get_db() as conn:
        row = conn.execute("SELECT file_name FROM save_snapshots WHERE id=?", (snapshot_id,)).fetchone()
        if not row:
            raise HTTPException(status_code=404, detail="Snapshot não encontrado")
        conn.execute("DELETE FROM save_snapshots WHERE id=?", (snapshot_id,))
    (SAVES_DIR / row["file_name"]).unlink(missing_ok=True)
    return {"ok": True}


# =========================================================================
# Feature #2: Cold Storage on NAS (Streaming tar.zst archive & restore)
# =========================================================================

@app.get("/api/cold-storage", dependencies=[Depends(require_auth)])
async def list_cold_storage():
    with get_db() as conn:
        rows = conn.execute("SELECT * FROM cold_archives ORDER BY archived_at DESC").fetchall()
    return {
        "disk": disk_usage(),
        "archives": [row_to_archive(r) for r in rows],
    }


@app.post("/api/cold-storage/upload", dependencies=[Depends(require_auth)])
async def upload_cold_archive(
    request: Request,
    game_id: str = Query(...),
    title: str = Query(...),
    source: str = Query("pc"),
    platform: str = Query("pc"),
    original_drive_id: str = Query(""),
    original_size_bytes: int = Query(0),
    cover_url: Optional[str] = Query(default=None),
    hero_url: Optional[str] = Query(default=None),
    steam_appid: Optional[int] = Query(default=None),
    heroic_app_name: Optional[str] = Query(default=None),
    heroic_runner: Optional[str] = Query(default=None),
):
    arch_id = uuid.uuid4().hex
    tmp_path = COLD_DIR / f"{arch_id}.tar.zst.part"
    final_name = f"{arch_id}.tar.zst"
    final_path = COLD_DIR / final_name

    hasher = hashlib.sha256()
    total = 0
    try:
        with open(tmp_path, "wb") as f:
            async for chunk in request.stream():
                if not chunk:
                    continue
                f.write(chunk)
                hasher.update(chunk)
                total += len(chunk)
    except Exception as exc:
        tmp_path.unlink(missing_ok=True)
        raise HTTPException(status_code=500, detail=f"Falha no stream do Cold Storage: {exc}")

    if total == 0:
        tmp_path.unlink(missing_ok=True)
        raise HTTPException(status_code=400, detail="Arquivo vazio")

    sha = hasher.hexdigest()
    os.replace(tmp_path, final_path)
    now = utc_now()

    with get_db() as conn:
        # Remove previous archive for the same game_id to avoid stale duplicates
        prev_rows = conn.execute("SELECT id, file_name FROM cold_archives WHERE game_id=?", (game_id,)).fetchall()
        for prev in prev_rows:
            conn.execute("DELETE FROM cold_archives WHERE id=?", (prev["id"],))
            (COLD_DIR / prev["file_name"]).unlink(missing_ok=True)

        conn.execute(
            """
            INSERT INTO cold_archives (
              id, game_id, title, source, platform, original_drive_id,
              original_size_bytes, compressed_size_bytes, sha256,
              cover_url, hero_url, steam_appid, heroic_app_name, heroic_runner,
              archived_at, file_name
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            """,
            (
                arch_id, game_id, title, source, platform, original_drive_id,
                original_size_bytes, total, sha,
                cover_url, hero_url, steam_appid, heroic_app_name, heroic_runner,
                now, final_name,
            ),
        )
        saved = conn.execute("SELECT * FROM cold_archives WHERE id=?", (arch_id,)).fetchone()

    await send_alert(
        "Jogo arquivado no NAS",
        f"{title} foi arquivado ({total / (1024**3):.2f} GB comprimido).",
    )
    return row_to_archive(saved)


@app.get("/api/cold-storage/{archive_id}/download", dependencies=[Depends(require_auth)])
async def download_cold_archive(archive_id: str):
    with get_db() as conn:
        row = conn.execute("SELECT * FROM cold_archives WHERE id=?", (archive_id,)).fetchone()
    if not row:
        raise HTTPException(status_code=404, detail="Arquivo não encontrado no Cold Storage")
    fpath = COLD_DIR / row["file_name"]
    if not fpath.exists():
        raise HTTPException(status_code=404, detail="Arquivo ausente no disco do NAS")

    def iter_file():
        with open(fpath, "rb") as f:
            while chunk := f.read(1024 * 1024):
                yield chunk

    safe_name = "".join(c if c.isalnum() or c in "-_" else "_" for c in row["title"])
    return StreamingResponse(
        iter_file(),
        media_type="application/zstd",
        headers={
            "Content-Disposition": f'attachment; filename="{safe_name}.tar.zst"',
            "Content-Length": str(row["compressed_size_bytes"]),
            "X-Archive-Sha256": row["sha256"],
        },
    )


@app.delete("/api/cold-storage/{archive_id}", dependencies=[Depends(require_auth)])
async def delete_cold_archive(archive_id: str):
    with get_db() as conn:
        row = conn.execute("SELECT file_name FROM cold_archives WHERE id=?", (archive_id,)).fetchone()
        if not row:
            raise HTTPException(status_code=404, detail="Arquivo não encontrado")
        conn.execute("DELETE FROM cold_archives WHERE id=?", (archive_id,))
    (COLD_DIR / row["file_name"]).unlink(missing_ok=True)
    return {"ok": True}


# =========================================================================
# Feature #3: Remote Action Queue (Mobile/Web -> Fedora PC) & Alert Tests
# =========================================================================

class QueueCreateBody(BaseModel):
    action_type: str
    payload: dict[str, Any] = {}


class QueueAckBody(BaseModel):
    status: str = "done"
    result_message: Optional[str] = None


@app.get("/api/queue", dependencies=[Depends(require_auth)])
async def list_queue(status: Optional[str] = Query(default=None)):
    with get_db() as conn:
        if status:
            rows = conn.execute(
                "SELECT * FROM action_queue WHERE status=? ORDER BY created_at DESC LIMIT 50",
                (status,),
            ).fetchall()
        else:
            rows = conn.execute("SELECT * FROM action_queue ORDER BY created_at DESC LIMIT 50").fetchall()
    return [row_to_queue(r) for r in rows]


@app.post("/api/queue", dependencies=[Depends(require_auth)])
async def enqueue_action(body: QueueCreateBody):
    qid = uuid.uuid4().hex
    now = utc_now()
    with get_db() as conn:
        conn.execute(
            """
            INSERT INTO action_queue (id, action_type, payload_json, status, created_at, updated_at, result_message)
            VALUES (?, ?, ?, 'pending', ?, ?, NULL)
            """,
            (qid, body.action_type, json.dumps(body.payload), now, now),
        )
        row = conn.execute("SELECT * FROM action_queue WHERE id=?", (qid,)).fetchone()
    return row_to_queue(row)


@app.post("/api/queue/{queue_id}/ack", dependencies=[Depends(require_auth)])
async def ack_queue_item(queue_id: str, body: QueueAckBody):
    now = utc_now()
    with get_db() as conn:
        cur = conn.execute(
            "UPDATE action_queue SET status=?, updated_at=?, result_message=? WHERE id=?",
            (body.status, now, body.result_message, queue_id),
        )
        if cur.rowcount == 0:
            raise HTTPException(status_code=404, detail="Item da fila não encontrado")
        row = conn.execute("SELECT * FROM action_queue WHERE id=?", (queue_id,)).fetchone()
    return row_to_queue(row)


@app.post("/api/alerts/test", dependencies=[Depends(require_auth)])
async def test_alert():
    if not ALERT_WEBHOOK_URL:
        return {"ok": False, "message": "ALERT_WEBHOOK_URL não configurado no .env do servidor."}
    sent = await send_alert("Teste de Alerta", "Cartucheira Homelab conectado e pronto!")
    return {
        "ok": sent,
        "message": "Notificação enviada!" if sent else "Falha ao enviar para o webhook configurado.",
    }
