use crate::db::{saves_dir, Database};
use crate::models::{HomelabTestResult, SaveVaultStatus};
use crate::scanners::hydra::hydra_dir;
use anyhow::{anyhow, Result};
use chrono::Utc;
use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn detect_ludusavi() -> Option<PathBuf> {
    let bundled = hydra_dir().join("ludusavi/ludusavi");
    if bundled.exists() {
        return Some(bundled);
    }
    if let Ok(out) = Command::new("which").arg("ludusavi").output() {
        if out.status.success() {
            let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !p.is_empty() {
                return Some(PathBuf::from(p));
            }
        }
    }
    None
}

fn ryujinx_saves_dir() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_default()
        .join(".var/app/io.github.ryubing.Ryujinx/config/Ryujinx/bis/user/save")
}

fn dir_size(path: &Path) -> u64 {
    if !path.exists() {
        return 0;
    }
    walkdir::WalkDir::new(path)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| e.metadata().ok().map(|m| m.len()))
        .sum()
}

pub fn get_save_vault_status(db: &Database) -> SaveVaultStatus {
    let lud = detect_ludusavi();
    let ryu = ryujinx_saves_dir();
    let local_dir = saves_dir();
    let mut recent = Vec::new();
    if let Ok(entries) = fs::read_dir(local_dir.join("ludusavi")) {
        for e in entries.flatten().take(12) {
            recent.push(e.file_name().to_string_lossy().to_string());
        }
    }
    if local_dir.join("ryujinx").exists() {
        recent.push("Nintendo Switch (Ryujinx)".into());
    }
    recent.sort();

    SaveVaultStatus {
        ludusavi_found: lud.is_some(),
        ludusavi_path: lud.map(|p| p.to_string_lossy().to_string()),
        ryujinx_saves_found: ryu.exists(),
        ryujinx_saves_path: if ryu.exists() { Some(ryu.to_string_lossy().to_string()) } else { None },
        ryujinx_saves_bytes: dir_size(&ryu),
        local_vault_dir: local_dir.to_string_lossy().to_string(),
        local_vault_bytes: dir_size(&local_dir),
        last_local_backup: db.get_setting("last_local_backup"),
        last_homelab_sync: db.get_setting("last_homelab_sync"),
        homelab_mode: db.get_setting("homelab_mode").unwrap_or_else(|| "ssh".into()),
        homelab_nas_path: db
            .get_setting("homelab_nas_path")
            .unwrap_or_else(|| "/mnt/nas/cartucheira/saves".into()),
        homelab_ssh_target: db
            .get_setting("homelab_ssh_target")
            .unwrap_or_else(|| "user@homelab".into()),
        homelab_ssh_path: db
            .get_setting("homelab_ssh_path")
            .unwrap_or_else(|| "~/cartucheira-saves".into()),
        auto_backup_after_play: db
            .get_setting("auto_backup_after_play")
            .map(|v| v == "true")
            .unwrap_or(true),
        recent_backups: recent,
    }
}

pub fn run_local_backup(db: &Database) -> Result<String> {
    let local_dir = saves_dir();
    let lud_dest = local_dir.join("ludusavi");
    let ryu_dest = local_dir.join("ryujinx");
    fs::create_dir_all(&lud_dest)?;
    fs::create_dir_all(&ryu_dest)?;

    let mut notes = Vec::new();

    // 1. Ludusavi backup (PC/Steam/Hydra/Heroic saves)
    if let Some(lud_bin) = detect_ludusavi() {
        let out = Command::new(lud_bin)
            .args([
                "backup",
                "--force",
                "--path",
                &lud_dest.to_string_lossy(),
                "--api",
            ])
            .output();
        match out {
            Ok(o) if o.status.success() => notes.push("Saves PC (Ludusavi) atualizados".to_string()),
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr);
                notes.push(format!("Ludusavi avisou: {}", err.lines().next().unwrap_or("ok parcial")));
            }
            Err(e) => notes.push(format!("Ludusavi falhou: {}", e)),
        }
    }

    // 2. Ryujinx Switch saves mirror
    let ryu_src = ryujinx_saves_dir();
    if ryu_src.exists() {
        let out = Command::new("rsync")
            .args([
                "-a",
                "--delete",
                &format!("{}/", ryu_src.to_string_lossy()),
                &format!("{}/", ryu_dest.to_string_lossy()),
            ])
            .output();
        if let Ok(o) = out {
            if o.status.success() {
                notes.push("Saves Switch (Ryujinx) espelhados".to_string());
            }
        }
    }

    let now = Utc::now().to_rfc3339();
    let _ = db.set_setting("last_local_backup", &now);
    Ok(if notes.is_empty() {
        "Backup local concluído.".into()
    } else {
        notes.join(" • ")
    })
}

fn extract_tailscale_url(text: &str) -> Option<String> {
    let re = Regex::new(r"https://login\.tailscale\.com/\S+").unwrap();
    re.find(text).map(|m| m.as_str().to_string())
}

pub fn test_homelab_connection(mode: &str, nas_path: &str, ssh_target: &str) -> HomelabTestResult {
    if mode == "nas" {
        let p = Path::new(nas_path);
        let root_nas = p.parent().and_then(|p| p.parent()).unwrap_or(p);
        let ok = Command::new("timeout")
            .args(["3", "ls", &root_nas.to_string_lossy()])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        return HomelabTestResult {
            ok,
            mode: "nas".into(),
            message: if ok {
                format!("NAS acessível em {}", nas_path)
            } else {
                format!("NAS offline ou não montado em {}. Verifique a VPN/rede local ou use o modo SSH.", root_nas.display())
            },
            tailscale_auth_url: None,
        };
    }

    // SSH mode (e.g. user@homelab)
    let out = Command::new("ssh")
        .args([
            "-o", "BatchMode=yes",
            "-o", "ConnectTimeout=4",
            ssh_target,
            "echo CARTUCHEIRA_OK",
        ])
        .output();

    match out {
        Ok(o) => {
            let stdout = String::from_utf8_lossy(&o.stdout);
            let stderr = String::from_utf8_lossy(&o.stderr);
            let combined = format!("{}\n{}", stdout, stderr);
            if stdout.contains("CARTUCHEIRA_OK") {
                HomelabTestResult {
                    ok: true,
                    mode: "ssh".into(),
                    message: format!("Conectado com sucesso a {}!", ssh_target),
                    tailscale_auth_url: None,
                }
            } else if let Some(url) = extract_tailscale_url(&combined) {
                HomelabTestResult {
                    ok: false,
                    mode: "ssh".into(),
                    message: "O Tailscale SSH pediu autenticação adicional no navegador.".into(),
                    tailscale_auth_url: Some(url),
                }
            } else {
                HomelabTestResult {
                    ok: false,
                    mode: "ssh".into(),
                    message: format!("Falha SSH: {}", combined.trim().lines().next().unwrap_or("timeout")),
                    tailscale_auth_url: None,
                }
            }
        }
        Err(e) => HomelabTestResult {
            ok: false,
            mode: "ssh".into(),
            message: format!("Erro executando ssh: {}", e),
            tailscale_auth_url: None,
        },
    }
}

pub fn sync_to_homelab(db: &Database) -> Result<HomelabTestResult> {
    let status = get_save_vault_status(db);
    let src = format!("{}/", status.local_vault_dir.trim_end_matches('/'));
    fs::create_dir_all(&status.local_vault_dir)?;

    if status.homelab_mode == "nas" {
        let dest = PathBuf::from(&status.homelab_nas_path);
        fs::create_dir_all(&dest).map_err(|e| anyhow!("NAS inacessível ({}): {}", dest.display(), e))?;
        let out = Command::new("rsync")
            .args(["-az", "--delete", &src, &format!("{}/", dest.display())])
            .output()?;
        if !out.status.success() {
            return Err(anyhow!("Erro rsync NAS: {}", String::from_utf8_lossy(&out.stderr)));
        }
        let _ = db.set_setting("last_homelab_sync", &Utc::now().to_rfc3339());
        return Ok(HomelabTestResult {
            ok: true,
            mode: "nas".into(),
            message: format!("Saves sincronizados para {}", dest.display()),
            tailscale_auth_url: None,
        });
    }

    let remote_dest = format!("{}:{}/", status.homelab_ssh_target, status.homelab_ssh_path.trim_end_matches('/'));
    let out = Command::new("rsync")
        .args([
            "-az",
            "-e", "ssh -o BatchMode=yes -o ConnectTimeout=5",
            &src,
            &remote_dest,
        ])
        .output()?;
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if out.status.success() {
        let _ = db.set_setting("last_homelab_sync", &Utc::now().to_rfc3339());
        return Ok(HomelabTestResult {
            ok: true,
            mode: "ssh".into(),
            message: format!("Saves sincronizados para {}!", remote_dest),
            tailscale_auth_url: None,
        });
    }
    if let Some(url) = extract_tailscale_url(&combined) {
        return Ok(HomelabTestResult {
            ok: false,
            mode: "ssh".into(),
            message: "Tailscale SSH requer autenticação no navegador antes do sync.".into(),
            tailscale_auth_url: Some(url),
        });
    }
    Err(anyhow!("Falha no rsync SSH: {}", combined.trim()))
}
