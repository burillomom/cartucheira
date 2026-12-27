use crate::db::{data_dir, saves_dir, Database};
use crate::features::saves::run_local_backup;
use crate::models::{
    AppStateSnapshot, ColdArchive, ColdStorageReport, ColdTransferProgress, Drive, Game,
    HomelabServerConfig, HomelabServerHealth, RemoteQueueItem, SaveSnapshot, SnapshotUploadResult,
};
use anyhow::{anyhow, Result};
use chrono::Utc;
use reqwest::blocking::{Body, Client};
use reqwest::header::{AUTHORIZATION, CONTENT_LENGTH};
use serde_json::Value;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

fn disk_tmp_dir() -> PathBuf {
    let d = data_dir().join("tmp");
    let _ = fs::create_dir_all(&d);
    d
}

fn hostname() -> String {
    fs::read_to_string("/etc/hostname")
        .map(|s| s.trim().to_string())
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "fedora".into())
}

pub fn get_homelab_config(db: &Database) -> HomelabServerConfig {
    HomelabServerConfig {
        enabled: db
            .get_setting("homelab_server_enabled")
            .map(|v| v == "true")
            .unwrap_or(true),
        server_url: db
            .get_setting("homelab_server_url")
            .unwrap_or_else(|| "http://homelab.local:8770".into())
            .trim_end_matches('/')
            .to_string(),
        token: db.get_setting("homelab_server_token").unwrap_or_default(),
        auto_sync_catalog: db
            .get_setting("homelab_auto_sync_catalog")
            .map(|v| v == "true")
            .unwrap_or(true),
        auto_backup_on_exit: db
            .get_setting("homelab_auto_backup_on_exit")
            .map(|v| v == "true")
            .unwrap_or(true),
    }
}

pub fn save_homelab_config(db: &Database, cfg: &HomelabServerConfig) -> Result<()> {
    db.set_setting("homelab_server_enabled", if cfg.enabled { "true" } else { "false" })?;
    db.set_setting("homelab_server_url", cfg.server_url.trim().trim_end_matches('/'))?;
    db.set_setting("homelab_server_token", cfg.token.trim())?;
    db.set_setting(
        "homelab_auto_sync_catalog",
        if cfg.auto_sync_catalog { "true" } else { "false" },
    )?;
    db.set_setting(
        "homelab_auto_backup_on_exit",
        if cfg.auto_backup_on_exit { "true" } else { "false" },
    )?;
    Ok(())
}

fn build_client(timeout_secs: u64) -> Result<Client> {
    Ok(Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .build()?)
}

fn apply_auth(req: reqwest::blocking::RequestBuilder, token: &str) -> reqwest::blocking::RequestBuilder {
    if token.trim().is_empty() {
        req
    } else {
        req.header(AUTHORIZATION, format!("Bearer {}", token.trim()))
    }
}

pub fn check_homelab_health(db: &Database) -> HomelabServerHealth {
    let cfg = get_homelab_config(db);
    let url = format!("{}/api/health", cfg.server_url);
    let client = match build_client(3) {
        Ok(c) => c,
        Err(e) => {
            return HomelabServerHealth {
                online: false,
                version: None,
                auth_required: false,
                disk_total_bytes: 0,
                disk_used_bytes: 0,
                disk_free_bytes: 0,
                snapshots_count: 0,
                archives_count: 0,
                pending_queue_count: 0,
                message: e.to_string(),
            }
        }
    };

    match client.get(&url).send() {
        Ok(resp) if resp.status().is_success() => {
            let val: Value = resp.json().unwrap_or(Value::Null);
            HomelabServerHealth {
                online: true,
                version: val.get("version").and_then(|v| v.as_str()).map(|s| s.to_string()),
                auth_required: val.get("auth_required").and_then(|v| v.as_bool()).unwrap_or(false),
                disk_total_bytes: val.get("disk_total_bytes").and_then(|v| v.as_u64()).unwrap_or(0),
                disk_used_bytes: val.get("disk_used_bytes").and_then(|v| v.as_u64()).unwrap_or(0),
                disk_free_bytes: val.get("disk_free_bytes").and_then(|v| v.as_u64()).unwrap_or(0),
                snapshots_count: val.get("snapshots_count").and_then(|v| v.as_u64()).unwrap_or(0) as usize,
                archives_count: val.get("archives_count").and_then(|v| v.as_u64()).unwrap_or(0) as usize,
                pending_queue_count: val.get("pending_queue_count").and_then(|v| v.as_u64()).unwrap_or(0) as usize,
                message: format!("Conectado a {}", cfg.server_url),
            }
        }
        Ok(resp) => HomelabServerHealth {
            online: false,
            version: None,
            auth_required: false,
            disk_total_bytes: 0,
            disk_used_bytes: 0,
            disk_free_bytes: 0,
            snapshots_count: 0,
            archives_count: 0,
            pending_queue_count: 0,
            message: format!("Servidor respondeu HTTP {}", resp.status()),
        },
        Err(_) => HomelabServerHealth {
            online: false,
            version: None,
            auth_required: false,
            disk_total_bytes: 0,
            disk_used_bytes: 0,
            disk_free_bytes: 0,
            snapshots_count: 0,
            archives_count: 0,
            pending_queue_count: 0,
            message: format!(
                "cartucheira-server offline em {}. Rode ./homelab/deploy-homelab.sh para subir no Docker!",
                cfg.server_url
            ),
        },
    }
}

pub fn push_catalog_to_homelab(db: &Database, snap: &AppStateSnapshot) -> Result<String> {
    let cfg = get_homelab_config(db);
    let url = format!("{}/api/catalog/sync", cfg.server_url);
    let client = build_client(10)?;
    let body = serde_json::json!({
        "host_name": hostname(),
        "drives": snap.drives,
        "games": snap.games,
    });
    let resp = apply_auth(client.post(&url).json(&body), &cfg.token).send()?;
    if !resp.status().is_success() {
        return Err(anyhow!("Erro HTTP {} ao sincronizar catálogo", resp.status()));
    }
    let _ = db.set_setting("last_catalog_homelab_sync", &Utc::now().to_rfc3339());
    Ok(format!(
        "Catálogo sincronizado ({} SSDs, {} jogos) com {}",
        snap.drives.len(),
        snap.games.len(),
        cfg.server_url
    ))
}

// =========================================================================
// Feature #1: Versioned Save Cloud (.tar.zst snapshots + SHA-256 dedup)
// =========================================================================

pub fn list_save_snapshots(db: &Database, game_id: Option<&str>) -> Result<Vec<SaveSnapshot>> {
    let cfg = get_homelab_config(db);
    let client = build_client(6)?;
    let mut url = format!("{}/api/saves/snapshots", cfg.server_url);
    if let Some(gid) = game_id {
        if !gid.is_empty() {
            url = format!("{}?game_id={}", url, urlencoding_simple(gid));
        }
    }
    let resp = apply_auth(client.get(&url), &cfg.token).send()?;
    if !resp.status().is_success() {
        return Err(anyhow!("Erro HTTP {} ao listar snapshots", resp.status()));
    }
    Ok(resp.json()?)
}

fn create_tar_zst(src_dir: &Path, dest_archive: &Path) -> Result<()> {
    let parent = src_dir.parent().unwrap_or_else(|| Path::new("."));
    let name = src_dir
        .file_name()
        .ok_or_else(|| anyhow!("Diretório de origem inválido"))?;
    let status = Command::new("sh")
        .args([
            "-c",
            "tar -cf - -C \"$1\" \"$2\" | zstd -T0 -3 -f -q -o \"$3\"",
            "--",
            &parent.to_string_lossy(),
            &name.to_string_lossy(),
            &dest_archive.to_string_lossy(),
        ])
        .status()?;
    if !status.success() {
        return Err(anyhow!("Falha ao compactar com tar+zstd (código {:?})", status.code()));
    }
    Ok(())
}

fn extract_tar_zst(archive_path: &Path, dest_parent: &Path) -> Result<()> {
    fs::create_dir_all(dest_parent)?;
    let status = Command::new("sh")
        .args([
            "-c",
            "zstd -d -c \"$1\" | tar -xf - -C \"$2\"",
            "--",
            &archive_path.to_string_lossy(),
            &dest_parent.to_string_lossy(),
        ])
        .status()?;
    if !status.success() {
        return Err(anyhow!("Falha ao extrair .tar.zst (código {:?})", status.code()));
    }
    Ok(())
}

pub fn upload_save_snapshot(
    db: &Database,
    game_id: &str,
    game_title: &str,
    source: &str,
    note: &str,
) -> Result<SnapshotUploadResult> {
    let cfg = get_homelab_config(db);

    // Refresh local backup first so vault/ryujinx copies are completely fresh
    let _ = run_local_backup(db);

    let local_vault = saves_dir();
    let target_dir = if source == "ryujinx" {
        let ryu = dirs::home_dir()
            .unwrap_or_default()
            .join(".var/app/io.github.ryubing.Ryujinx/config/Ryujinx/bis/user/save");
        if ryu.exists() {
            ryu
        } else {
            local_vault.join("ryujinx")
        }
    } else {
        local_vault
    };

    if !target_dir.exists() {
        return Err(anyhow!("Pasta de saves não encontrada: {}", target_dir.display()));
    }

    let tmp_archive = disk_tmp_dir().join(format!("cb_snap_{}.tar.zst", uuid::Uuid::new_v4()));
    create_tar_zst(&target_dir, &tmp_archive)?;

    let file = File::open(&tmp_archive)?;
    let file_len = file.metadata()?.len();

    let url = format!(
        "{}/api/saves/snapshots?game_id={}&game_title={}&source={}&note={}&host_name={}",
        cfg.server_url,
        urlencoding_simple(game_id),
        urlencoding_simple(game_title),
        urlencoding_simple(source),
        urlencoding_simple(note),
        urlencoding_simple(&hostname()),
    );

    let client = build_client(300)?;
    let resp = apply_auth(
        client
            .post(&url)
            .header(CONTENT_LENGTH, file_len)
            .body(Body::sized(file, file_len)),
        &cfg.token,
    )
    .send();

    let _ = fs::remove_file(&tmp_archive);
    let resp = resp?;
    if !resp.status().is_success() {
        return Err(anyhow!("Erro HTTP {} ao enviar snapshot", resp.status()));
    }
    let _ = db.set_setting("last_homelab_sync", &Utc::now().to_rfc3339());
    Ok(resp.json()?)
}

pub fn restore_save_snapshot(db: &Database, snapshot_id: &str, source: &str) -> Result<String> {
    let cfg = get_homelab_config(db);
    let client = build_client(300)?;
    let url = format!("{}/api/saves/snapshots/{}/download", cfg.server_url, snapshot_id);
    let mut resp = apply_auth(client.get(&url), &cfg.token).send()?;
    if !resp.status().is_success() {
        return Err(anyhow!("Erro HTTP {} ao baixar snapshot", resp.status()));
    }

    let tmp_archive = disk_tmp_dir().join(format!("cb_restore_{}.tar.zst", snapshot_id));
    {
        let mut out = File::create(&tmp_archive)?;
        std::io::copy(&mut resp, &mut out)?;
    }

    // Safety rollback copy before overwriting anything!
    let ts = Utc::now().format("%Y%m%d_%H%M%S");
    let safety_dir = saves_dir().join(format!("pre-restore-{}", ts));
    let _ = fs::create_dir_all(&safety_dir);

    let dest_parent = if source == "ryujinx" {
        let ryu_user = dirs::home_dir()
            .unwrap_or_default()
            .join(".var/app/io.github.ryubing.Ryujinx/config/Ryujinx/bis/user");
        let ryu_save = ryu_user.join("save");
        if ryu_save.exists() {
            let _ = Command::new("cp")
                .args(["-a", &ryu_save.to_string_lossy(), &safety_dir.to_string_lossy()])
                .output();
        }
        ryu_user
    } else {
        let vault_parent = saves_dir().parent().unwrap_or_else(|| Path::new(".")).to_path_buf();
        if saves_dir().exists() {
            let _ = Command::new("cp")
                .args(["-a", &saves_dir().to_string_lossy(), &safety_dir.to_string_lossy()])
                .output();
        }
        vault_parent
    };

    let res = extract_tar_zst(&tmp_archive, &dest_parent);
    let _ = fs::remove_file(&tmp_archive);
    res?;

    Ok(format!(
        "Snapshot restaurado em {}! Cópia de segurança salva em {}.",
        dest_parent.display(),
        safety_dir.display()
    ))
}

pub fn delete_save_snapshot(db: &Database, snapshot_id: &str) -> Result<()> {
    let cfg = get_homelab_config(db);
    let client = build_client(10)?;
    let url = format!("{}/api/saves/snapshots/{}", cfg.server_url, snapshot_id);
    let resp = apply_auth(client.delete(&url), &cfg.token).send()?;
    if !resp.status().is_success() {
        return Err(anyhow!("Erro HTTP {} ao excluir snapshot", resp.status()));
    }
    Ok(())
}

// =========================================================================
// Feature #2: Cold Storage on NAS (Streaming tar.zst archive & restore)
// =========================================================================

pub fn list_cold_archives(db: &Database) -> Result<ColdStorageReport> {
    let cfg = get_homelab_config(db);
    let client = build_client(8)?;
    let url = format!("{}/api/cold-storage", cfg.server_url);
    let resp = apply_auth(client.get(&url), &cfg.token).send()?;
    if !resp.status().is_success() {
        return Err(anyhow!("Erro HTTP {} ao listar Cold Storage", resp.status()));
    }
    let val: Value = resp.json()?;
    let disk = val.get("disk").cloned().unwrap_or(Value::Null);
    let archives: Vec<ColdArchive> = serde_json::from_value(
        val.get("archives").cloned().unwrap_or(Value::Array(Vec::new())),
    )?;
    Ok(ColdStorageReport {
        disk_total_bytes: disk.get("total_bytes").and_then(|v| v.as_u64()).unwrap_or(0),
        disk_used_bytes: disk.get("used_bytes").and_then(|v| v.as_u64()).unwrap_or(0),
        disk_free_bytes: disk.get("free_bytes").and_then(|v| v.as_u64()).unwrap_or(0),
        archives,
    })
}

struct ProgressReader<R: Read> {
    inner: R,
    done: u64,
    total: u64,
    start: Instant,
    last_emit: Instant,
    app: AppHandle,
    game_id: String,
    title: String,
}

impl<R: Read> Read for ProgressReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.done += n as u64;
        if n == 0 || self.last_emit.elapsed() >= Duration::from_millis(250) {
            self.last_emit = Instant::now();
            let elapsed = self.start.elapsed().as_secs_f64().max(0.01);
            let mbps = (self.done as f64 / (1024.0 * 1024.0)) / elapsed;
            let pct = if self.total > 0 {
                ((self.done as f64 / self.total as f64) * 100.0).min(99.0)
            } else {
                0.0
            };
            let _ = self.app.emit(
                "cold-transfer-progress",
                ColdTransferProgress {
                    game_id: self.game_id.clone(),
                    title: self.title.clone(),
                    direction: "archive".into(),
                    percent: pct,
                    bytes_done: self.done,
                    total_bytes: self.total,
                    speed_mbps: mbps,
                    status: "uploading".into(),
                    message: "Compactando e enviando ao NAS…".into(),
                },
            );
        }
        Ok(n)
    }
}

pub fn archive_game_to_homelab(
    app: AppHandle,
    db: Arc<Database>,
    game: Game,
    delete_local: bool,
) -> Result<ColdArchive> {
    let cfg = get_homelab_config(&db);
    let src_target = if game.source == "emulator" {
        game.executable_path
            .as_deref()
            .filter(|p| Path::new(p).exists())
            .map(|s| s.to_string())
            .or_else(|| game.install_path.clone())
    } else {
        game.install_path.clone()
    }
    .ok_or_else(|| anyhow!("Diretório ou arquivo do jogo não disponível."))?;

    let src_path = Path::new(&src_target);
    if !src_path.exists() {
        return Err(anyhow!(
            "Pasta ou arquivo do jogo não está acessível (conecte o SSD primeiro): {}",
            src_target
        ));
    }

    let parent = src_path
        .parent()
        .ok_or_else(|| anyhow!("Diretório pai inválido para {}", src_target))?;
    let name = src_path
        .file_name()
        .ok_or_else(|| anyhow!("Nome de arquivo inválido para {}", src_target))?;

    let emit = |status: &str, pct: f64, msg: &str| {
        let _ = app.emit(
            "cold-transfer-progress",
            ColdTransferProgress {
                game_id: game.id.clone(),
                title: game.title.clone(),
                direction: "archive".into(),
                percent: pct,
                bytes_done: 0,
                total_bytes: game.size_bytes,
                speed_mbps: 0.0,
                status: status.into(),
                message: msg.into(),
            },
        );
    };

    emit(
        "uploading",
        0.0,
        "Iniciando transmissão direta (tar + zstd) ao NAS…",
    );

    let mut child = Command::new("bash")
        .args([
            "-c",
            "set -o pipefail; tar -cf - -C \"$1\" \"$2\" | zstd -T0 -3 -c -q",
            "--",
            &parent.to_string_lossy(),
            &name.to_string_lossy(),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| anyhow!("Falha ao abrir pipe de compressão"))?;

    let reader = ProgressReader {
        inner: stdout,
        done: 0,
        total: game.size_bytes,
        start: Instant::now(),
        last_emit: Instant::now(),
        app: app.clone(),
        game_id: game.id.clone(),
        title: game.title.clone(),
    };

    let mut url = format!(
        "{}/api/cold-storage/upload?game_id={}&title={}&source={}&platform={}&original_drive_id={}&original_size_bytes={}",
        cfg.server_url,
        urlencoding_simple(&game.id),
        urlencoding_simple(&game.title),
        urlencoding_simple(&game.source),
        urlencoding_simple(&game.platform),
        urlencoding_simple(&game.drive_id),
        game.size_bytes,
    );
    if let Some(ref c) = game.cover_url {
        url.push_str(&format!("&cover_url={}", urlencoding_simple(c)));
    }
    if let Some(ref h) = game.hero_url {
        url.push_str(&format!("&hero_url={}", urlencoding_simple(h)));
    }
    if let Some(id) = game.steam_appid {
        url.push_str(&format!("&steam_appid={}", id));
    }
    if let Some(ref an) = game.heroic_app_name {
        url.push_str(&format!("&heroic_app_name={}", urlencoding_simple(an)));
    }
    if let Some(ref rn) = game.heroic_runner {
        url.push_str(&format!("&heroic_runner={}", urlencoding_simple(rn)));
    }

    let client = build_client(3600)?;
    let resp = apply_auth(client.post(&url).body(Body::new(reader)), &cfg.token).send();
    let child_status = child.wait()?;

    let resp = resp.map_err(|e| {
        emit("error", 0.0, &e.to_string());
        e
    })?;
    if !child_status.success() {
        let msg = format!(
            "Falha ao compactar durante o streaming (código {:?}). Origem mantida intacta!",
            child_status.code()
        );
        emit("error", 0.0, &msg);
        return Err(anyhow!(msg));
    }
    if !resp.status().is_success() {
        let msg = format!("Erro HTTP {} no upload pro NAS", resp.status());
        emit("error", 0.0, &msg);
        return Err(anyhow!(msg));
    }

    let archive: ColdArchive = resp.json()?;
    if delete_local {
        if src_path.is_file() {
            let _ = fs::remove_file(src_path);
        } else {
            let _ = fs::remove_dir_all(src_path);
        }
        let _ = db.update_game_location(&game.id, "homelab:nas", "homelab://cold-storage", None);
    }

    emit("done", 100.0, "Arquivado com sucesso no NAS!");
    Ok(archive)
}

pub fn restore_game_from_homelab(
    app: AppHandle,
    db: Arc<Database>,
    archive_id: &str,
    target_drive: Drive,
) -> Result<String> {
    let cfg = get_homelab_config(&db);
    if !target_drive.is_online || !target_drive.is_mounted {
        return Err(anyhow!(
            "O SSD de destino '{}' não está conectado/montado.",
            target_drive.nickname
        ));
    }
    let mount_point = target_drive
        .current_mount_point
        .as_deref()
        .ok_or_else(|| anyhow!("SSD sem ponto de montagem"))?;
    let games_dir = PathBuf::from(mount_point).join("Games");
    fs::create_dir_all(&games_dir)?;

    let report = list_cold_archives(&db)?;
    let archive = report
        .archives
        .into_iter()
        .find(|a| a.id == archive_id)
        .ok_or_else(|| anyhow!("Arquivo não encontrado no Cold Storage"))?;

    let client = build_client(3600)?;
    let url = format!("{}/api/cold-storage/{}/download", cfg.server_url, archive_id);
    let mut resp = apply_auth(client.get(&url), &cfg.token).send()?;
    if !resp.status().is_success() {
        return Err(anyhow!("Erro HTTP {} ao baixar do NAS", resp.status()));
    }

    let total = archive.compressed_size_bytes;
    let mut child = Command::new("tar")
        .args([
            "--zstd",
            "-xf",
            "-",
            "-C",
            &games_dir.to_string_lossy(),
        ])
        .stdin(Stdio::piped())
        .spawn()?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| anyhow!("Falha ao abrir pipe do tar para extração"))?;

    let mut buf = vec![0u8; 1024 * 1024];
    let mut done = 0u64;
    let start = Instant::now();
    let mut last_emit = Instant::now();

    let copy_res: Result<()> = (|| {
        loop {
            let n = resp.read(&mut buf)?;
            if n == 0 {
                break;
            }
            stdin.write_all(&buf[..n])?;
            done += n as u64;
            if last_emit.elapsed() >= Duration::from_millis(250) {
                last_emit = Instant::now();
                let elapsed = start.elapsed().as_secs_f64().max(0.01);
                let mbps = (done as f64 / (1024.0 * 1024.0)) / elapsed;
                let pct = if total > 0 {
                    ((done as f64 / total as f64) * 100.0).min(99.0)
                } else {
                    0.0
                };
                let _ = app.emit(
                    "cold-transfer-progress",
                    ColdTransferProgress {
                        game_id: archive.game_id.clone(),
                        title: archive.title.clone(),
                        direction: "restore".into(),
                        percent: pct,
                        bytes_done: done,
                        total_bytes: total,
                        speed_mbps: mbps,
                        status: "downloading".into(),
                        message: format!("Baixando e extraindo direto em {}…", target_drive.nickname),
                    },
                );
            }
        }
        Ok(())
    })();

    drop(stdin);
    let child_status = child.wait()?;
    copy_res?;
    if !child_status.success() {
        return Err(anyhow!(
            "Falha ao extrair arquivo do NAS (código {:?})",
            child_status.code()
        ));
    }

    let _ = db.update_game_location(
        &archive.game_id,
        &target_drive.id,
        &games_dir.to_string_lossy(),
        None,
    );

    let _ = app.emit(
        "cold-transfer-progress",
        ColdTransferProgress {
            game_id: archive.game_id.clone(),
            title: archive.title.clone(),
            direction: "restore".into(),
            percent: 100.0,
            bytes_done: done,
            total_bytes: total,
            speed_mbps: 0.0,
            status: "done".into(),
            message: format!("{} restaurado em {}!", archive.title, target_drive.nickname),
        },
    );

    Ok(format!("{} restaurado para {} ({})", archive.title, target_drive.nickname, games_dir.display()))
}

pub fn delete_cold_archive(db: &Database, archive_id: &str) -> Result<()> {
    let cfg = get_homelab_config(db);
    let client = build_client(15)?;
    let url = format!("{}/api/cold-storage/{}", cfg.server_url, archive_id);
    let resp = apply_auth(client.delete(&url), &cfg.token).send()?;
    if !resp.status().is_success() {
        return Err(anyhow!("Erro HTTP {} ao excluir arquivo do NAS", resp.status()));
    }
    Ok(())
}

// =========================================================================
// Feature #3: Remote Action Queue (Mobile/Web -> Fedora PC)
// =========================================================================

pub fn fetch_remote_queue(db: &Database) -> Result<Vec<RemoteQueueItem>> {
    let cfg = get_homelab_config(db);
    let client = build_client(5)?;
    let url = format!("{}/api/queue?status=pending", cfg.server_url);
    let resp = apply_auth(client.get(&url), &cfg.token).send()?;
    if !resp.status().is_success() {
        return Err(anyhow!("Erro HTTP {} ao ler fila remota", resp.status()));
    }
    Ok(resp.json()?)
}

pub fn ack_remote_queue(db: &Database, id: &str, status: &str, result_message: Option<&str>) -> Result<()> {
    let cfg = get_homelab_config(db);
    let client = build_client(5)?;
    let url = format!("{}/api/queue/{}/ack", cfg.server_url, id);
    let resp = apply_auth(
        client.post(&url).json(&serde_json::json!({
            "status": status,
            "result_message": result_message,
        })),
        &cfg.token,
    )
    .send()?;
    if !resp.status().is_success() {
        return Err(anyhow!("Erro HTTP {} ao atualizar fila", resp.status()));
    }
    Ok(())
}

fn urlencoding_simple(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Spawns a lightweight background watcher that uploads a save snapshot
/// when a launched game exits (when `auto_backup_on_exit` is enabled).
pub fn spawn_post_game_backup_watcher(
    db: Arc<Database>,
    mut child: std::process::Child,
    game_id: String,
    game_title: String,
    source: String,
) {
    let cfg = get_homelab_config(&db);
    if !cfg.enabled || !cfg.auto_backup_on_exit {
        return;
    }
    std::thread::spawn(move || {
        let _ = child.wait();
        let snap_source = if source == "emulator" { "ryujinx" } else { "vault" };
        if let Ok(res) = upload_save_snapshot(&db, &game_id, &game_title, snap_source, "Auto-backup ao fechar jogo") {
            let msg = if res.deduplicated {
                format!("Save de {} já estava sincronizado no Homelab.", game_title)
            } else {
                format!("Snapshot de {} enviado pro Homelab!", game_title)
            };
            crate::hardware::drives::send_kde_notification("Steam Cloud (Homelab)", &msg);
        }
    });
}
