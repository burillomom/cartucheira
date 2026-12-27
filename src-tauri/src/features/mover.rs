use crate::db::Database;
use crate::models::{Drive, Game, MoveProgress};
use anyhow::{anyhow, Result};
use chrono::Utc;
use regex::Regex;
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibEntry {
    pub index: String,
    pub path: String,
    pub label: String,
    pub contentid: String,
    pub totalsize: String,
    pub extra_fields: Vec<(String, String)>,
    pub apps: Vec<(String, String)>,
}

fn deterministic_content_id(path: &str) -> String {
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    // Keep high bit clear so it looks like a positive 63-bit Steam contentid
    ((hasher.finish() & 0x7FFF_FFFF_FFFF_FFFF) | 1).to_string()
}

fn parse_quoted_tokens(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            let mut buf = String::new();
            while let Some(nc) = chars.next() {
                if nc == '\\' {
                    if let Some(esc) = chars.next() {
                        buf.push(esc);
                    }
                } else if nc == '"' {
                    break;
                } else {
                    buf.push(nc);
                }
            }
            out.push(buf);
        } else if c == '/' && chars.peek() == Some(&'/') {
            break;
        }
    }
    out
}

pub fn parse_libraryfolders_vdf(text: &str) -> Result<Vec<LibEntry>> {
    let mut entries = Vec::new();
    let mut depth: i32 = 0;
    let mut in_libraryfolders = false;
    let mut in_apps = false;
    let mut current: Option<LibEntry> = None;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if line == "{" {
            depth += 1;
            continue;
        }
        if line == "}" {
            if depth == 3 && in_apps {
                in_apps = false;
            } else if depth == 2 {
                if let Some(entry) = current.take() {
                    entries.push(entry);
                }
            } else if depth == 1 && in_libraryfolders {
                in_libraryfolders = false;
            }
            depth -= 1;
            continue;
        }

        let tokens = parse_quoted_tokens(line);
        if tokens.is_empty() {
            continue;
        }

        if depth == 0 && tokens[0].eq_ignore_ascii_case("libraryfolders") {
            in_libraryfolders = true;
            continue;
        }
        if !in_libraryfolders {
            continue;
        }

        if depth == 1 && tokens.len() == 1 {
            current = Some(LibEntry {
                index: tokens[0].clone(),
                path: String::new(),
                label: String::new(),
                contentid: String::new(),
                totalsize: "0".into(),
                extra_fields: Vec::new(),
                apps: Vec::new(),
            });
            continue;
        }

        if depth == 2 {
            if tokens.len() == 1 && tokens[0].eq_ignore_ascii_case("apps") {
                in_apps = true;
                continue;
            }
            if tokens.len() >= 2 {
                if let Some(ref mut entry) = current {
                    match tokens[0].to_lowercase().as_str() {
                        "path" => entry.path = tokens[1].clone(),
                        "label" => entry.label = tokens[1].clone(),
                        "contentid" => entry.contentid = tokens[1].clone(),
                        "totalsize" => entry.totalsize = tokens[1].clone(),
                        _ => entry
                            .extra_fields
                            .push((tokens[0].clone(), tokens[1].clone())),
                    }
                }
            }
            continue;
        }

        if depth == 3 && in_apps && tokens.len() >= 2 {
            if let Some(ref mut entry) = current {
                entry.apps.push((tokens[0].clone(), tokens[1].clone()));
            }
        }
    }

    if entries.is_empty() {
        return Err(anyhow!("Nenhuma biblioteca encontrada em libraryfolders.vdf"));
    }
    Ok(entries)
}

pub fn serialize_libraryfolders_vdf(entries: &[LibEntry]) -> String {
    let mut out = String::from("\"libraryfolders\"\n{\n");
    for e in entries {
        out.push_str(&format!("\t\"{}\"\n\t{{\n", e.index));
        out.push_str(&format!("\t\t\"path\"\t\t\"{}\"\n", e.path));
        out.push_str(&format!("\t\t\"label\"\t\t\"{}\"\n", e.label));
        out.push_str(&format!("\t\t\"contentid\"\t\t\"{}\"\n", e.contentid));
        out.push_str(&format!("\t\t\"totalsize\"\t\t\"{}\"\n", e.totalsize));
        for (k, v) in &e.extra_fields {
            out.push_str(&format!("\t\t\"{}\"\t\t\"{}\"\n", k, v));
        }
        out.push_str("\t\t\"apps\"\n\t\t{\n");
        for (appid, size) in &e.apps {
            out.push_str(&format!("\t\t\t\"{}\"\t\t\"{}\"\n", appid, size));
        }
        out.push_str("\t\t}\n\t}\n");
    }
    out.push_str("}\n");
    out
}

pub fn update_libraryfolders_vdf_text(
    text: &str,
    appid: u32,
    size_bytes: u64,
    dest_lib_path: &str,
    dest_total_bytes: u64,
    dest_label: &str,
) -> Result<String> {
    let mut entries = parse_libraryfolders_vdf(text)?;
    let appid_s = appid.to_string();
    let norm_dest = dest_lib_path.trim_end_matches('/');

    for e in &mut entries {
        e.apps.retain(|(id, _)| id != &appid_s);
    }

    if let Some(target) = entries
        .iter_mut()
        .find(|e| e.path.trim_end_matches('/') == norm_dest)
    {
        target.apps.push((appid_s, size_bytes.to_string()));
    } else {
        let next_idx = entries
            .iter()
            .filter_map(|e| e.index.parse::<u32>().ok())
            .max()
            .map(|m| m + 1)
            .unwrap_or(0);
        entries.push(LibEntry {
            index: next_idx.to_string(),
            path: norm_dest.to_string(),
            label: dest_label.to_string(),
            contentid: deterministic_content_id(norm_dest),
            totalsize: dest_total_bytes.to_string(),
            extra_fields: vec![
                ("update_clean_bytes_tally".into(), "0".into()),
                ("time_last_update_verified".into(), "0".into()),
            ],
            apps: vec![(appid_s, size_bytes.to_string())],
        });
    }

    Ok(serialize_libraryfolders_vdf(&entries))
}

fn has_live_steam_in_ps(ps_output: &str) -> bool {
    ps_output.lines().any(|line| {
        let mut parts = line.split_whitespace();
        let (Some(stat), Some(comm)) = (parts.next(), parts.next()) else {
            return false;
        };
        comm == "steam" && !stat.starts_with('Z')
    })
}

pub(crate) fn is_steam_running_exact() -> bool {
    Command::new("ps")
        .args(["-eo", "stat=,comm="])
        .output()
        .map(|o| has_live_steam_in_ps(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or(false)
}

fn shutdown_steam_gracefully() -> Result<bool> {
    if !is_steam_running_exact() {
        return Ok(false);
    }
    let _ = Command::new("steam")
        .arg("-shutdown")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();

    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(20) {
        if !is_steam_running_exact() {
            return Ok(true);
        }
        thread::sleep(Duration::from_millis(500));
    }

    Err(anyhow!(
        "A Steam não fechou em 20s. Feche a Steam manualmente antes de mover jogos da Steam."
    ))
}

fn relaunch_steam_silent() {
    let _ = Command::new("sh")
        .args(["-c", "setsid steam -silent >/dev/null 2>&1 </dev/null &"])
        .status();
}

fn write_atomic_with_backup(path: &Path, content: &str, ts: &str) -> Result<()> {
    if path.exists() {
        let bak = path.with_file_name(format!(
            "{}.bak.{}",
            path.file_name().unwrap_or_default().to_string_lossy(),
            ts
        ));
        let _ = fs::copy(path, bak);
    }
    let tmp = path.with_file_name(format!(
        "{}.tmp",
        path.file_name().unwrap_or_default().to_string_lossy()
    ));
    fs::write(&tmp, content)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

fn update_steam_libraryfolders_files(
    appid: u32,
    size_bytes: u64,
    dest_lib: &Path,
    dest_total_bytes: u64,
    dest_label: &str,
) -> Result<()> {
    let Some(home) = dirs::home_dir() else {
        return Err(anyhow!("Pasta HOME não encontrada"));
    };
    let ts = Utc::now().format("%Y%m%d_%H%M%S").to_string();
    let dest_str = dest_lib.to_string_lossy().to_string();

    let candidates = [
        home.join(".local/share/Steam/steamapps/libraryfolders.vdf"),
        home.join(".local/share/Steam/config/libraryfolders.vdf"),
    ];
    let mut updated_any = false;
    for path in &candidates {
        if !path.exists() {
            continue;
        }
        let raw = fs::read_to_string(path)?;
        let updated = update_libraryfolders_vdf_text(
            &raw,
            appid,
            size_bytes,
            &dest_str,
            dest_total_bytes,
            dest_label,
        )?;
        write_atomic_with_backup(path, &updated, &ts)?;
        updated_any = true;
    }

    if !updated_any {
        return Err(anyhow!("libraryfolders.vdf não encontrado em ~/.local/share/Steam"));
    }
    Ok(())
}

fn resolve_steam_dest_library(target_drive: &Drive, dest_mount: &str) -> Result<PathBuf> {
    if target_drive.is_internal {
        let home = dirs::home_dir().ok_or_else(|| anyhow!("Pasta HOME não encontrada"))?;
        return Ok(home.join(".local/share/Steam"));
    }

    let mp = Path::new(dest_mount);
    let lib = if mp.join("SteamLibrary").exists() {
        mp.join("SteamLibrary")
    } else if mp.join("steamapps").exists() {
        mp.to_path_buf()
    } else {
        mp.join("SteamLibrary")
    };

    fs::create_dir_all(lib.join("steamapps/common"))?;
    fs::create_dir_all(lib.join("steamapps/compatdata"))?;
    fs::create_dir_all(lib.join("steamapps/shadercache"))?;

    let vdf = lib.join("libraryfolder.vdf");
    if !vdf.exists() {
        let content = format!(
            "\"libraryfolder\"\n{{\n\t\"contentid\"\t\t\"{}\"\n\t\"label\"\t\t\"{}\"\n}}\n",
            deterministic_content_id(&lib.to_string_lossy()),
            target_drive.nickname
        );
        fs::write(&vdf, content)?;
    }

    Ok(lib)
}

fn run_rsync_with_progress(
    src_dir: &Path,
    dest_path: &Path,
    emit: &dyn Fn(f64, &str, &str, &str, &str),
) -> Result<()> {
    fs::create_dir_all(dest_path)?;
    let re_pct = Regex::new(r"(\d{1,3})%").unwrap();
    let re_spd = Regex::new(r"([\d.,]+[kMGT]?B/s)").unwrap();
    let re_eta = Regex::new(r"(\d+:\d{2}:\d{2})").unwrap();

    let mut child = Command::new("rsync")
        .args([
            "-a",
            "--info=progress2",
            "--no-inc-recursive",
            &format!("{}/", src_dir.to_string_lossy().trim_end_matches('/')),
            &format!("{}/", dest_path.to_string_lossy().trim_end_matches('/')),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    if let Some(stdout) = child.stdout.take() {
        let reader = BufReader::new(stdout);
        for line in reader.split(b'\r').flatten() {
            let text = String::from_utf8_lossy(&line);
            let pct = re_pct
                .captures(&text)
                .and_then(|c| c[1].parse::<f64>().ok())
                .unwrap_or(0.0);
            let spd = re_spd
                .captures(&text)
                .map(|c| c[1].to_string())
                .unwrap_or_else(|| "--".into());
            let eta = re_eta
                .captures(&text)
                .map(|c| c[1].to_string())
                .unwrap_or_else(|| "--".into());
            emit(pct, &spd, &eta, "running", "Copiando arquivos do jogo…");
        }
    }

    let status = child.wait()?;
    if !status.success() {
        return Err(anyhow!(
            "rsync falhou com código {:?}. A pasta original não foi apagada.",
            status.code()
        ));
    }
    Ok(())
}

pub fn move_game_between_drives(
    app: AppHandle,
    db: Arc<Database>,
    game: Game,
    target_drive: Drive,
    delete_source: bool,
) -> Result<String> {
    let src_dir = game
        .install_path
        .clone()
        .ok_or_else(|| anyhow!("Diretório de instalação do jogo não conhecido."))?;
    let src_path = Path::new(&src_dir);
    if !src_path.exists() {
        return Err(anyhow!(
            "Diretório de origem não está acessível: {}",
            src_dir
        ));
    }
    if !target_drive.is_online || (!target_drive.is_mounted && !target_drive.is_internal) {
        return Err(anyhow!(
            "O SSD de destino '{}' não está conectado/montado.",
            target_drive.nickname
        ));
    }
    let dest_mount = target_drive
        .current_mount_point
        .as_deref()
        .ok_or_else(|| anyhow!("SSD de destino sem ponto de montagem."))?;

    let folder_name = src_path
        .file_name()
        .ok_or_else(|| anyhow!("Nome da pasta de origem inválido"))?
        .to_string_lossy()
        .to_string();

    let emit = |pct: f64, spd: &str, eta: &str, status: &str, msg: &str| {
        let _ = app.emit(
            "move-progress",
            MoveProgress {
                game_id: game.id.clone(),
                game_title: game.title.clone(),
                percent: pct,
                speed: spd.to_string(),
                eta: eta.to_string(),
                status: status.to_string(),
                message: msg.to_string(),
            },
        );
    };

    // Native Steam library move path
    if game.source == "steam" {
        if let Some(appid) = game.steam_appid {
            if is_steam_running_exact() {
                emit(
                    0.0,
                    "--",
                    "--",
                    "running",
                    "Fechando a Steam com segurança para atualizar o manifesto…",
                );
            }
            let reopened_steam = shutdown_steam_gracefully()?;
            let dest_lib = match resolve_steam_dest_library(&target_drive, dest_mount) {
                Ok(l) => l,
                Err(e) => {
                    if reopened_steam {
                        relaunch_steam_silent();
                    }
                    return Err(e);
                }
            };
            let dest_steamapps = dest_lib.join("steamapps");
            let dest_path = dest_steamapps.join("common").join(&folder_name);

            emit(
                0.0,
                "--",
                "--",
                "running",
                "Iniciando cópia segura com rsync para SteamLibrary…",
            );

            if let Err(e) = run_rsync_with_progress(src_path, &dest_path, &emit) {
                emit(
                    0.0,
                    "--",
                    "--",
                    "error",
                    "Falha durante o rsync. Origem mantida intacta!",
                );
                if reopened_steam {
                    relaunch_steam_silent();
                }
                return Err(e);
            }

            let src_steamapps = src_path.parent().and_then(|p| p.parent());
            let linux_fs = matches!(
                target_drive.filesystem.as_deref(),
                Some("ext4" | "btrfs" | "xfs" | "f2fs")
            );
            let mut copied_compatdata = false;

            if let Some(src_sa) = src_steamapps {
                // Copy appmanifest_<appid>.acf atomically
                let manifest_name = format!("appmanifest_{}.acf", appid);
                let src_manifest = src_sa.join(&manifest_name);
                let dest_manifest = dest_steamapps.join(&manifest_name);
                if src_manifest.exists() {
                    emit(
                        99.0,
                        "--",
                        "--",
                        "verifying",
                        "Copiando manifesto da Steam…",
                    );
                    let tmp_manifest = dest_steamapps.join(format!("{}.tmp", manifest_name));
                    fs::copy(&src_manifest, &tmp_manifest)?;
                    fs::rename(&tmp_manifest, &dest_manifest)?;
                }

                // Copy Proton prefix & local saves (compatdata) on Linux-native filesystems
                let src_compat = src_sa.join("compatdata").join(appid.to_string());
                let dest_compat = dest_steamapps.join("compatdata").join(appid.to_string());
                if linux_fs && src_compat.exists() && src_compat != dest_compat {
                    emit(
                        99.0,
                        "--",
                        "--",
                        "verifying",
                        "Copiando prefixo Proton e saves locais (compatdata)…",
                    );
                    fs::create_dir_all(&dest_compat)?;
                    let st = Command::new("rsync")
                        .args([
                            "-a",
                            &format!("{}/", src_compat.to_string_lossy().trim_end_matches('/')),
                            &format!("{}/", dest_compat.to_string_lossy().trim_end_matches('/')),
                        ])
                        .status()?;
                    if st.success() {
                        copied_compatdata = true;
                    }
                }
            }

            emit(
                100.0,
                "--",
                "0:00:00",
                "verifying",
                "Atualizando libraryfolders.vdf e catálogo…",
            );

            if let Err(e) = update_steam_libraryfolders_files(
                appid,
                game.size_bytes,
                &dest_lib,
                target_drive.total_bytes,
                &target_drive.nickname,
            ) {
                emit(0.0, "--", "--", "error", "Falha ao atualizar libraryfolders.vdf.");
                if reopened_steam {
                    relaunch_steam_silent();
                }
                return Err(e);
            }

            let new_exec = game.executable_path.as_ref().map(|ex| {
                ex.replace(
                    src_dir.trim_end_matches('/'),
                    &dest_path.to_string_lossy(),
                )
            });
            db.update_game_location(
                &game.id,
                &target_drive.id,
                &dest_path.to_string_lossy(),
                new_exec.as_deref(),
            )?;

            if delete_source && src_path != dest_path {
                let _ = fs::remove_dir_all(src_path);
                if let Some(src_sa) = src_steamapps {
                    let src_manifest = src_sa.join(format!("appmanifest_{}.acf", appid));
                    if src_manifest.exists() {
                        let _ = fs::remove_file(src_manifest);
                    }
                    if linux_fs && copied_compatdata {
                        let src_compat = src_sa.join("compatdata").join(appid.to_string());
                        if src_compat.exists() {
                            let _ = fs::remove_dir_all(src_compat);
                        }
                        let src_shader = src_sa.join("shadercache").join(appid.to_string());
                        if src_shader.exists() {
                            let _ = fs::remove_dir_all(src_shader);
                        }
                    }
                }
            }

            if reopened_steam {
                relaunch_steam_silent();
            }

            emit(
                100.0,
                "--",
                "0:00:00",
                "done",
                "Jogo da Steam movido com sucesso!",
            );
            return Ok(format!(
                "{} movido para {} ({})",
                game.title,
                target_drive.nickname,
                dest_path.display()
            ));
        }
    }

    // Standard non-Steam game move path
    let dest_root = Path::new(dest_mount).join("Games");
    fs::create_dir_all(&dest_root)?;
    let dest_path = dest_root.join(&folder_name);

    emit(
        0.0,
        "--",
        "--",
        "running",
        "Iniciando cópia segura com rsync…",
    );

    if let Err(e) = run_rsync_with_progress(src_path, &dest_path, &emit) {
        emit(
            0.0,
            "--",
            "--",
            "error",
            "Falha durante o rsync. Origem mantida intacta!",
        );
        return Err(e);
    }

    emit(
        100.0,
        "--",
        "0:00:00",
        "verifying",
        "Atualizando catálogo e preservando prefixo Proton…",
    );

    let new_exec = game.executable_path.as_ref().map(|ex| {
        ex.replace(
            src_dir.trim_end_matches('/'),
            &dest_path.to_string_lossy(),
        )
    });

    db.update_game_location(
        &game.id,
        &target_drive.id,
        &dest_path.to_string_lossy(),
        new_exec.as_deref(),
    )?;

    if delete_source && src_path != dest_path {
        let _ = fs::remove_dir_all(src_path);
    }

    emit(100.0, "--", "0:00:00", "done", "Jogo movido com sucesso!");
    Ok(format!(
        "{} movido para {} ({})",
        game.title,
        target_drive.nickname,
        dest_path.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_VDF: &str = r#""libraryfolders"
{
	"0"
	{
		"path"		"/home/user/.local/share/Steam"
		"label"		""
		"contentid"		"1421466619880557068"
		"totalsize"		"0"
		"update_clean_bytes_tally"		"2149547657"
		"time_last_update_verified"		"1797300329"
		"apps"
		{
			"228980"		"250357601"
			"409710"		"23163732888"
			"979690"		"21814605871"
		}
	}
	"1"
	{
		"path"		"/run/media/user/11111111-2222-3333-4444-555555555555/SteamLibrary"
		"label"		""
		"contentid"		"6159339099370427096"
		"totalsize"		"1000203091968"
		"apps"
		{
			"601150"		"36565507098"
		}
	}
}
"#;

    #[test]
    fn moves_app_to_new_steam_library_in_vdf() {
        let updated = update_libraryfolders_vdf_text(
            SAMPLE_VDF,
            409710,
            23_163_732_888,
            "/run/media/user/SSD Games/SteamLibrary",
            500_107_862_016,
            "SSD Games",
        )
        .unwrap();
        let parsed = parse_libraryfolders_vdf(&updated).unwrap();
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].index, "0");
        assert!(!parsed[0].apps.iter().any(|(id, _)| id == "409710"));
        assert!(parsed[0].apps.iter().any(|(id, _)| id == "979690"));
        assert!(parsed[0].apps.iter().any(|(id, _)| id == "228980"));
        assert_eq!(parsed[1].index, "1");
        assert!(parsed[1].apps.iter().any(|(id, _)| id == "601150"));
        assert_eq!(parsed[2].index, "2");
        assert_eq!(
            parsed[2].path,
            "/run/media/user/SSD Games/SteamLibrary"
        );
        assert!(parsed[2].apps.iter().any(|(id, _)| id == "409710"));
    }

    #[test]
    fn moves_second_app_into_existing_steam_library() {
        let after_first = update_libraryfolders_vdf_text(
            SAMPLE_VDF,
            409710,
            23_163_732_888,
            "/run/media/user/SSD Games/SteamLibrary",
            500_107_862_016,
            "SSD Games",
        )
        .unwrap();
        let after_second = update_libraryfolders_vdf_text(
            &after_first,
            979690,
            21_814_605_871,
            "/run/media/user/SSD Games/SteamLibrary",
            500_107_862_016,
            "SSD Games",
        )
        .unwrap();
        let parsed = parse_libraryfolders_vdf(&after_second).unwrap();
        assert_eq!(parsed.len(), 3);
        assert!(!parsed[0].apps.iter().any(|(id, _)| id == "979690"));
        assert!(parsed[2].apps.iter().any(|(id, _)| id == "409710"));
        assert!(parsed[2].apps.iter().any(|(id, _)| id == "979690"));
    }

    #[test]
    fn ignores_zombie_steam_processes_in_ps() {
        assert!(!has_live_steam_in_ps("Z<+  steam\nS    bash\n"));
        assert!(has_live_steam_in_ps("Z<+  steam\nS<l  steam\n"));
    }
}
