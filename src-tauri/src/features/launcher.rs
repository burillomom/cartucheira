use crate::db::Database;
use crate::features::homelab::spawn_post_game_backup_watcher;
use crate::models::{Drive, Game, LaunchResult};
use crate::scanners::steam::{latest_ge_proton, shortcut_rungameid, steam_root};
use std::path::Path;
use std::process::Command;
use std::sync::Arc;

pub fn resolve_path_on_drive(original_path: &str, drive: &Drive) -> String {
    let Some(ref mp) = drive.current_mount_point else {
        return original_path.to_string();
    };
    if original_path.starts_with(mp) {
        return original_path.to_string();
    }
    // Rewrite /run/media/<user>/<anything>/rest -> <current_mount_point>/rest
    if let Some(after) = original_path.strip_prefix("/run/media/") {
        let parts: Vec<&str> = after.splitn(3, '/').collect();
        if parts.len() == 3 {
            return format!("{}/{}", mp.trim_end_matches('/'), parts[2]);
        }
    }
    // Rewrite /mnt/ssds/<anything>/rest -> <current_mount_point>/rest
    if let Some(after) = original_path.strip_prefix("/mnt/ssds/") {
        let parts: Vec<&str> = after.splitn(2, '/').collect();
        if parts.len() == 2 {
            return format!("{}/{}", mp.trim_end_matches('/'), parts[1]);
        }
    }
    original_path.to_string()
}

pub fn launch_game(game: &Game, drive: Option<&Drive>, prefer_steam_console: bool, db: Option<Arc<Database>>) -> LaunchResult {
    // 1. Offline drive check -> trigger Cartridge Wait Modal
    if let Some(d) = drive {
        if !d.is_internal && (!d.is_online || !d.is_mounted) {
            return LaunchResult {
                status: "wait_for_drive".into(),
                message: format!("Conecte o SSD '{}' para iniciar {}", d.nickname, game.title),
                drive_id: Some(d.id.clone()),
                drive_nickname: Some(d.nickname.clone()),
                game_id: game.id.clone(),
            };
        }
    }

    // 2. Native Steam game
    if game.source == "steam" {
        if let Some(appid) = game.steam_appid {
            let uri = format!("steam://rungameid/{}", appid);
            let mut cmd = Command::new("steam");
            crate::scanners::steam::apply_nvidia_env(&mut cmd);
            if prefer_steam_console {
                cmd.arg("-bigpicture");
            }
            cmd.arg(&uri);
            return match cmd.spawn() {
                Ok(_) => LaunchResult {
                    status: "launched".into(),
                    message: format!("Iniciando {} via Steam…", game.title),
                    drive_id: None,
                    drive_nickname: None,
                    game_id: game.id.clone(),
                },
                Err(e) => LaunchResult {
                    status: "error".into(),
                    message: format!("Erro ao abrir Steam: {}", e),
                    drive_id: None,
                    drive_nickname: None,
                    game_id: game.id.clone(),
                },
            };
        }
    }

    // 3. If user prefers Steam Console Mode AND the game already has a Steam shortcut
    if prefer_steam_console {
        if let Some(sc_id) = game.steam_shortcut_appid {
            let full_id = shortcut_rungameid(sc_id);
            let uri = format!("steam://rungameid/{}", full_id);
            let mut cmd = Command::new("steam");
            crate::scanners::steam::apply_nvidia_env(&mut cmd);
            cmd.arg(&uri);
            return match cmd.spawn() {
                Ok(_) => LaunchResult {
                    status: "launched".into(),
                    message: format!("Iniciando {} via Steam Console Mode (Proton)…", game.title),
                    drive_id: None,
                    drive_nickname: None,
                    game_id: game.id.clone(),
                },
                Err(e) => LaunchResult {
                    status: "error".into(),
                    message: format!("Falha ao acionar atalho Steam: {}", e),
                    drive_id: None,
                    drive_nickname: None,
                    game_id: game.id.clone(),
                },
            };
        }
    }

    // 4. Switch / 3DS Emulators
    if game.source == "emulator" {
        let raw_rom = game.executable_path.as_deref().unwrap_or("");
        let rom = if let Some(d) = drive {
            resolve_path_on_drive(raw_rom, d)
        } else {
            raw_rom.to_string()
        };
        if game.platform == "switch" {
            let mut cmd = Command::new("flatpak");
            cmd.args(["run", "io.github.ryubing.Ryujinx", "--fullscreen", &rom]);
            return match cmd.spawn() {
                Ok(child) => {
                    if let Some(d) = db {
                        spawn_post_game_backup_watcher(d, child, game.id.clone(), game.title.clone(), game.source.clone());
                    }
                    LaunchResult {
                        status: "launched".into(),
                        message: format!("Abrindo {} no Ryujinx (Ryubing)…", game.title),
                        drive_id: None,
                        drive_nickname: None,
                        game_id: game.id.clone(),
                    }
                }
                Err(e) => LaunchResult {
                    status: "error".into(),
                    message: format!("Erro ao abrir Ryujinx: {}", e),
                    drive_id: None,
                    drive_nickname: None,
                    game_id: game.id.clone(),
                },
            };
        }
        if game.platform == "3ds" {
            let azahar = dirs::home_dir()
                .unwrap_or_default()
                .join("Applications/azahar.AppImage");
            return match Command::new(azahar).arg(&rom).spawn() {
                Ok(_) => LaunchResult {
                    status: "launched".into(),
                    message: format!("Abrindo {} no Azahar…", game.title),
                    drive_id: None,
                    drive_nickname: None,
                    game_id: game.id.clone(),
                },
                Err(e) => LaunchResult {
                    status: "error".into(),
                    message: format!("Erro ao abrir Azahar: {}", e),
                    drive_id: None,
                    drive_nickname: None,
                    game_id: game.id.clone(),
                },
            };
        }
    }

    // 5. Heroic (Epic / GOG / Amazon)
    if let (Some(app_name), Some(runner)) = (&game.heroic_app_name, &game.heroic_runner) {
        let uri = format!("heroic://launch?appName={}&runner={}", app_name, runner);
        return match Command::new("flatpak")
            .args([
                "run",
                "com.heroicgameslauncher.hgl",
                "--no-gui",
                "--no-sandbox",
                &uri,
            ])
            .spawn()
        {
            Ok(_) => LaunchResult {
                status: "launched".into(),
                message: format!("Abrindo {} via Heroic ({})…", game.title, runner),
                drive_id: None,
                drive_nickname: None,
                game_id: game.id.clone(),
            },
            Err(e) => LaunchResult {
                status: "error".into(),
                message: format!("Erro ao abrir Heroic: {}", e),
                drive_id: None,
                drive_nickname: None,
                game_id: game.id.clone(),
            },
        };
    }

    // 6. Hydra / standalone PC executable -> launch via umu-run + GE-Proton
    let raw_exe = game.executable_path.as_deref().unwrap_or("");
    let exe = if let Some(d) = drive {
        resolve_path_on_drive(raw_exe, d)
    } else {
        raw_exe.to_string()
    };

    if exe.is_empty() {
        return LaunchResult {
            status: "error".into(),
            message: "Executável não definido para este jogo.".into(),
            drive_id: None,
            drive_nickname: None,
            game_id: game.id.clone(),
        };
    }

    let umu = dirs::home_dir()
        .unwrap_or_default()
        .join(".local/bin/umu-run");
    let wrapper_bin = if game.use_gamescope {
        "gamescope".to_string()
    } else if game.use_gamemode {
        "gamemoderun".to_string()
    } else if umu.exists() {
        umu.to_string_lossy().to_string()
    } else {
        "wine".to_string()
    };

    let mut cmd = Command::new(&wrapper_bin);
    if game.use_gamescope {
        cmd.args(["-f", "--"]);
        if game.use_gamemode {
            cmd.arg("gamemoderun");
        }
        cmd.arg(&umu);
    } else if game.use_gamemode {
        cmd.arg(&umu);
    }
    cmd.arg(&exe);
    if crate::scanners::steam::is_unreal_engine_game(game.install_path.as_deref(), Some(&exe)) {
        cmd.arg("-culture=pt-BR");
    }

    if let Some(parent) = Path::new(&exe).parent() {
        if parent.exists() {
            cmd.current_dir(parent);
        }
    }

    if game.use_nvidia_offload {
        crate::scanners::steam::apply_nvidia_env(&mut cmd);
    }
    if game.use_mangohud {
        cmd.env("MANGOHUD", "1");
    }
    let resolved_proton = match game.proton_version.as_deref() {
        Some(p) if !p.is_empty() && p != "ge-proton-latest" => Some(p.to_string()),
        _ => latest_ge_proton(),
    };
    if let Some(ref proton) = resolved_proton {
        let p_compat = steam_root().join("compatibilitytools.d").join(proton);
        let p_common = steam_root().join("steamapps/common").join(proton);
        if p_compat.exists() {
            cmd.env("PROTONPATH", p_compat);
        } else if p_common.exists() {
            cmd.env("PROTONPATH", p_common);
        }
    }
    if let Some(appid) = game.steam_appid {
        cmd.env("GAMEID", format!("umu-{}", appid));
    }

    match cmd.spawn() {
        Ok(child) => {
            if let Some(d) = db {
                spawn_post_game_backup_watcher(d, child, game.id.clone(), game.title.clone(), game.source.clone());
            }
            LaunchResult {
                status: "launched".into(),
                message: format!("Iniciando {} via Proton/umu-run…", game.title),
                drive_id: None,
                drive_nickname: None,
                game_id: game.id.clone(),
            }
        }
        Err(e) => LaunchResult {
            status: "error".into(),
            message: format!("Erro ao lançar jogo: {}", e),
            drive_id: None,
            drive_nickname: None,
            game_id: game.id.clone(),
        },
    }
}
