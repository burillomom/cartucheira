use crate::models::{Drive, Game};
use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    pub fn open_default() -> Result<Self> {
        let dir = data_dir();
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("cartucheira.db");
        Self::open_path(path)
    }

    pub fn open_path(path: PathBuf) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = OFF;

            CREATE TABLE IF NOT EXISTS drives (
                id TEXT PRIMARY KEY,
                uuid TEXT,
                serial TEXT,
                label TEXT,
                nickname TEXT NOT NULL,
                color TEXT NOT NULL,
                bay_code TEXT NOT NULL,
                drive_type TEXT NOT NULL,
                drive_type_override TEXT,
                filesystem TEXT,
                total_bytes INTEGER NOT NULL DEFAULT 0,
                used_bytes INTEGER NOT NULL DEFAULT 0,
                is_internal INTEGER NOT NULL DEFAULT 0,
                is_hidden INTEGER NOT NULL DEFAULT 0,
                auto_mount INTEGER NOT NULL DEFAULT 1,
                custom_scan_paths TEXT NOT NULL DEFAULT '[]',
                last_mount_point TEXT,
                last_seen_at TEXT,
                bench_read_mbps REAL
            );

            CREATE TABLE IF NOT EXISTS games (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                source TEXT NOT NULL,
                platform TEXT NOT NULL,
                drive_id TEXT NOT NULL,
                install_path TEXT,
                executable_path TEXT,
                launch_command TEXT,
                launch_options TEXT,
                steam_appid INTEGER,
                steam_shortcut_appid INTEGER,
                proton_version TEXT,
                size_bytes INTEGER NOT NULL DEFAULT 0,
                playtime_minutes INTEGER NOT NULL DEFAULT 0,
                last_played_at TEXT,
                cover_url TEXT,
                hero_url TEXT,
                logo_url TEXT,
                local_cover_path TEXT,
                local_hero_path TEXT,
                use_nvidia_offload INTEGER NOT NULL DEFAULT 1,
                use_gamemode INTEGER NOT NULL DEFAULT 1,
                use_mangohud INTEGER NOT NULL DEFAULT 0,
                use_gamescope INTEGER NOT NULL DEFAULT 0,
                tags TEXT NOT NULL DEFAULT '[]',
                is_favorite INTEGER NOT NULL DEFAULT 0,
                heroic_app_name TEXT,
                heroic_runner TEXT
            );

            CREATE TABLE IF NOT EXISTS steam_metadata_cache (
                appid INTEGER PRIMARY KEY,
                name TEXT NOT NULL,
                cover_url TEXT,
                hero_url TEXT,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            "#,
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn load_drives(&self) -> Result<Vec<Drive>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, uuid, serial, label, nickname, color, bay_code, drive_type, drive_type_override,
                    filesystem, total_bytes, used_bytes, is_internal, is_hidden, auto_mount,
                    custom_scan_paths, last_mount_point, last_seen_at, bench_read_mbps
             FROM drives ORDER BY is_internal DESC, bay_code ASC, nickname ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            let paths_json: String = r.get(15)?;
            Ok(Drive {
                id: r.get(0)?,
                uuid: r.get(1)?,
                serial: r.get(2)?,
                label: r.get(3)?,
                nickname: r.get(4)?,
                color: r.get(5)?,
                bay_code: r.get(6)?,
                drive_type: r.get(7)?,
                drive_type_override: r.get(8)?,
                filesystem: r.get(9)?,
                total_bytes: r.get::<_, i64>(10)?.max(0) as u64,
                used_bytes: r.get::<_, i64>(11)?.max(0) as u64,
                is_internal: r.get::<_, i32>(12)? != 0,
                is_hidden: r.get::<_, i32>(13)? != 0,
                auto_mount: r.get::<_, i32>(14)? != 0,
                custom_scan_paths: serde_json::from_str(&paths_json).unwrap_or_default(),
                last_mount_point: r.get(16)?,
                last_seen_at: r.get(17)?,
                bench_read_mbps: r.get(18)?,
                ..Default::default()
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn upsert_drive(&self, d: &Drive) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let paths_json = serde_json::to_string(&d.custom_scan_paths).unwrap_or_else(|_| "[]".into());
        conn.execute(
            r#"
            INSERT INTO drives (
                id, uuid, serial, label, nickname, color, bay_code, drive_type, drive_type_override,
                filesystem, total_bytes, used_bytes, is_internal, is_hidden, auto_mount,
                custom_scan_paths, last_mount_point, last_seen_at, bench_read_mbps
            ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19)
            ON CONFLICT(id) DO UPDATE SET
                uuid = COALESCE(excluded.uuid, drives.uuid),
                serial = COALESCE(excluded.serial, drives.serial),
                label = COALESCE(excluded.label, drives.label),
                drive_type = excluded.drive_type,
                filesystem = COALESCE(excluded.filesystem, drives.filesystem),
                total_bytes = CASE WHEN excluded.total_bytes > 0 THEN excluded.total_bytes ELSE drives.total_bytes END,
                used_bytes = CASE WHEN excluded.used_bytes > 0 THEN excluded.used_bytes ELSE drives.used_bytes END,
                is_internal = excluded.is_internal,
                last_mount_point = COALESCE(excluded.last_mount_point, drives.last_mount_point),
                last_seen_at = COALESCE(excluded.last_seen_at, drives.last_seen_at),
                bench_read_mbps = COALESCE(excluded.bench_read_mbps, drives.bench_read_mbps)
            "#,
            params![
                d.id,
                d.uuid,
                d.serial,
                d.label,
                d.nickname,
                d.color,
                d.bay_code,
                d.drive_type,
                d.drive_type_override,
                d.filesystem,
                d.total_bytes as i64,
                d.used_bytes as i64,
                if d.is_internal { 1 } else { 0 },
                if d.is_hidden { 1 } else { 0 },
                if d.auto_mount { 1 } else { 0 },
                paths_json,
                d.last_mount_point,
                d.last_seen_at,
                d.bench_read_mbps,
            ],
        )?;
        Ok(())
    }

    pub fn update_drive_preferences(
        &self,
        id: &str,
        nickname: &str,
        color: &str,
        bay_code: &str,
        drive_type_override: Option<&str>,
        auto_mount: bool,
        is_hidden: bool,
        custom_scan_paths: &[String],
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let paths_json = serde_json::to_string(custom_scan_paths).unwrap_or_else(|_| "[]".into());
        conn.execute(
            "UPDATE drives SET nickname=?2, color=?3, bay_code=?4, drive_type_override=?5,
             auto_mount=?6, is_hidden=?7, custom_scan_paths=?8 WHERE id=?1",
            params![
                id,
                nickname,
                color,
                bay_code,
                drive_type_override,
                if auto_mount { 1 } else { 0 },
                if is_hidden { 1 } else { 0 },
                paths_json,
            ],
        )?;
        Ok(())
    }

    pub fn set_drive_benchmark(&self, id: &str, mbps: f64) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE drives SET bench_read_mbps=?2 WHERE id=?1",
            params![id, mbps],
        )?;
        Ok(())
    }

    pub fn load_games(&self) -> Result<Vec<Game>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, title, source, platform, drive_id, install_path, executable_path,
                    launch_command, launch_options, steam_appid, steam_shortcut_appid,
                    proton_version, size_bytes, playtime_minutes, last_played_at,
                    cover_url, hero_url, logo_url, local_cover_path, local_hero_path,
                    use_nvidia_offload, use_gamemode, use_mangohud, use_gamescope,
                    tags, is_favorite, heroic_app_name, heroic_runner
             FROM games ORDER BY title COLLATE NOCASE ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            let tags_json: String = r.get(24)?;
            Ok(Game {
                id: r.get(0)?,
                title: r.get(1)?,
                source: r.get(2)?,
                platform: r.get(3)?,
                drive_id: r.get(4)?,
                install_path: r.get(5)?,
                executable_path: r.get(6)?,
                launch_command: r.get(7)?,
                launch_options: r.get(8)?,
                steam_appid: r.get::<_, Option<i64>>(9)?.map(|v| v as u32),
                steam_shortcut_appid: r.get::<_, Option<i64>>(10)?.map(|v| v as u32),
                proton_version: r.get(11)?,
                size_bytes: r.get::<_, i64>(12)?.max(0) as u64,
                playtime_minutes: r.get::<_, i64>(13)?.max(0) as u32,
                last_played_at: r.get(14)?,
                cover_url: r.get(15)?,
                hero_url: r.get(16)?,
                logo_url: r.get(17)?,
                local_cover_path: r.get(18)?,
                local_hero_path: r.get(19)?,
                use_nvidia_offload: r.get::<_, i32>(20)? != 0,
                use_gamemode: r.get::<_, i32>(21)? != 0,
                use_mangohud: r.get::<_, i32>(22)? != 0,
                use_gamescope: r.get::<_, i32>(23)? != 0,
                tags: serde_json::from_str(&tags_json).unwrap_or_default(),
                is_favorite: r.get::<_, i32>(25)? != 0,
                heroic_app_name: r.get(26)?,
                heroic_runner: r.get(27)?,
                ..Default::default()
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn upsert_game(&self, g: &Game) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let tags_json = serde_json::to_string(&g.tags).unwrap_or_else(|_| "[]".into());
        conn.execute(
            r#"
            INSERT INTO games (
                id, title, source, platform, drive_id, install_path, executable_path,
                launch_command, launch_options, steam_appid, steam_shortcut_appid,
                proton_version, size_bytes, playtime_minutes, last_played_at,
                cover_url, hero_url, logo_url, local_cover_path, local_hero_path,
                use_nvidia_offload, use_gamemode, use_mangohud, use_gamescope,
                tags, is_favorite, heroic_app_name, heroic_runner
            ) VALUES (
                ?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28
            )
            ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                source = excluded.source,
                platform = excluded.platform,
                drive_id = excluded.drive_id,
                install_path = COALESCE(excluded.install_path, games.install_path),
                executable_path = COALESCE(excluded.executable_path, games.executable_path),
                launch_command = COALESCE(excluded.launch_command, games.launch_command),
                launch_options = COALESCE(games.launch_options, excluded.launch_options),
                steam_appid = COALESCE(excluded.steam_appid, games.steam_appid),
                steam_shortcut_appid = COALESCE(excluded.steam_shortcut_appid, games.steam_shortcut_appid),
                proton_version = COALESCE(games.proton_version, excluded.proton_version),
                size_bytes = CASE WHEN excluded.size_bytes > 0 THEN excluded.size_bytes ELSE games.size_bytes END,
                playtime_minutes = MAX(games.playtime_minutes, excluded.playtime_minutes),
                last_played_at = COALESCE(excluded.last_played_at, games.last_played_at),
                cover_url = COALESCE(excluded.cover_url, games.cover_url),
                hero_url = COALESCE(excluded.hero_url, games.hero_url),
                logo_url = COALESCE(excluded.logo_url, games.logo_url),
                local_cover_path = COALESCE(excluded.local_cover_path, games.local_cover_path),
                local_hero_path = COALESCE(excluded.local_hero_path, games.local_hero_path),
                heroic_app_name = COALESCE(excluded.heroic_app_name, games.heroic_app_name),
                heroic_runner = COALESCE(excluded.heroic_runner, games.heroic_runner)
            "#,
            params![
                g.id,
                g.title,
                g.source,
                g.platform,
                g.drive_id,
                g.install_path,
                g.executable_path,
                g.launch_command,
                g.launch_options,
                g.steam_appid.map(|v| v as i64),
                g.steam_shortcut_appid.map(|v| v as i64),
                g.proton_version,
                g.size_bytes as i64,
                g.playtime_minutes as i64,
                g.last_played_at,
                g.cover_url,
                g.hero_url,
                g.logo_url,
                g.local_cover_path,
                g.local_hero_path,
                if g.use_nvidia_offload { 1 } else { 0 },
                if g.use_gamemode { 1 } else { 0 },
                if g.use_mangohud { 1 } else { 0 },
                if g.use_gamescope { 1 } else { 0 },
                tags_json,
                if g.is_favorite { 1 } else { 0 },
                g.heroic_app_name,
                g.heroic_runner,
            ],
        )?;
        Ok(())
    }

    pub fn update_game_preferences(
        &self,
        id: &str,
        proton_version: Option<&str>,
        use_nvidia_offload: bool,
        use_gamemode: bool,
        use_mangohud: bool,
        use_gamescope: bool,
        is_favorite: bool,
        launch_options: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE games SET proton_version=?2, use_nvidia_offload=?3, use_gamemode=?4,
             use_mangohud=?5, use_gamescope=?6, is_favorite=?7, launch_options=?8 WHERE id=?1",
            params![
                id,
                proton_version,
                if use_nvidia_offload { 1 } else { 0 },
                if use_gamemode { 1 } else { 0 },
                if use_mangohud { 1 } else { 0 },
                if use_gamescope { 1 } else { 0 },
                if is_favorite { 1 } else { 0 },
                launch_options,
            ],
        )?;
        Ok(())
    }

    pub fn update_game_location(
        &self,
        id: &str,
        new_drive_id: &str,
        new_install_path: &str,
        new_exec_path: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE games SET drive_id=?2, install_path=?3, executable_path=COALESCE(?4, executable_path) WHERE id=?1",
            params![id, new_drive_id, new_install_path, new_exec_path],
        )?;
        Ok(())
    }

    /// Removes legacy `emu:<platform>:<filename>` rows that lacked a drive_id segment
    /// (which previously collapsed external SSD ROMs into internal ROM copies).
    pub fn prune_old_format_emulator_games(&self) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM games WHERE id LIKE 'emu:%' AND id NOT LIKE 'emu:%:%:%'",
            [],
        )?;
        Ok(())
    }

    pub fn delete_drive(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM drives WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn delete_game(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM games WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn migrate_drive_id(&self, old_id: &str, new_id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let rows: Vec<(String, String, String)> = {
            let mut stmt = conn.prepare(
                "SELECT id, source, platform FROM games WHERE drive_id = ?1",
            )?;
            let mapped = stmt.query_map(params![old_id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?;
            mapped.flatten().collect()
        };

        for (game_id, _source, platform) in rows {
            let prefix = format!("emu:{}:{}:", platform, old_id);
            if let Some(rest) = game_id.strip_prefix(&prefix) {
                let new_game_id = format!("emu:{}:{}:{}", platform, new_id, rest);
                let exists: bool = conn
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM games WHERE id = ?1)",
                        params![new_game_id],
                        |r| r.get(0),
                    )
                    .unwrap_or(false);
                if exists {
                    conn.execute("DELETE FROM games WHERE id = ?1", params![game_id])?;
                } else {
                    conn.execute(
                        "UPDATE games SET id = ?2, drive_id = ?3 WHERE id = ?1",
                        params![game_id, new_game_id, new_id],
                    )?;
                }
            } else {
                conn.execute(
                    "UPDATE games SET drive_id = ?2 WHERE id = ?1",
                    params![game_id, new_id],
                )?;
            }
        }

        conn.execute("DELETE FROM drives WHERE id = ?1", params![old_id])?;
        Ok(())
    }

    pub fn load_ignored_drives(&self) -> Vec<String> {
        let Some(raw) = self.get_setting("ignored_drives") else {
            return Vec::new();
        };
        serde_json::from_str::<Vec<String>>(&raw)
            .unwrap_or_default()
            .into_iter()
            .map(|s| s.to_lowercase())
            .collect()
    }

    pub fn get_steam_metadata(&self, appid: u32) -> Result<Option<(String, Option<String>, Option<String>)>> {
        let conn = self.conn.lock().unwrap();
        let row = conn
            .query_row(
                "SELECT name, cover_url, hero_url FROM steam_metadata_cache WHERE appid=?1",
                params![appid as i64],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        Ok(row)
    }

    pub fn set_steam_metadata(&self, appid: u32, name: &str, cover_url: Option<&str>, hero_url: Option<&str>) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = chrono::Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO steam_metadata_cache (appid, name, cover_url, hero_url, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(appid) DO UPDATE SET name=excluded.name, cover_url=excluded.cover_url, hero_url=excluded.hero_url, updated_at=excluded.updated_at",
            params![appid as i64, name, cover_url, hero_url, now],
        )?;
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> Option<String> {
        let conn = self.conn.lock().unwrap();
        conn.query_row("SELECT value FROM settings WHERE key=?1", params![key], |r| r.get(0))
            .ok()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn get_all_settings(&self) -> HashMap<String, String> {
        let conn = self.conn.lock().unwrap();
        let mut map = HashMap::new();
        if let Ok(mut stmt) = conn.prepare("SELECT key, value FROM settings") {
            if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
                for r in rows.flatten() {
                    map.insert(r.0, r.1);
                }
            }
        }
        map
    }
}

pub fn data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cartucheira")
}

pub fn symlinks_dir() -> PathBuf {
    data_dir().join("drives")
}

pub fn saves_dir() -> PathBuf {
    data_dir().join("saves")
}
