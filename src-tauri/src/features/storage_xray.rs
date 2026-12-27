use crate::models::{CompatItem, Game, StorageXRayReport};
use crate::scanners::hydra::hydra_dir;
use crate::scanners::steam::{steam_root, STEAM_RUNTIME_APPIDS};
use anyhow::{anyhow, Result};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::process::Command;

fn dir_size(path: &Path) -> u64 {
    walkdir::WalkDir::new(path)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| e.metadata().ok().map(|m| m.len()))
        .sum()
}

pub fn build_storage_xray(games: &[Game], internal_total: u64, internal_used: u64) -> StorageXRayReport {
    let mut game_by_appid: HashMap<String, &Game> = HashMap::new();
    for g in games {
        if let Some(id) = g.steam_appid {
            game_by_appid.insert(id.to_string(), g);
        }
        if let Some(sc) = g.steam_shortcut_appid {
            game_by_appid.insert(sc.to_string(), g);
        }
    }

    let mut items = Vec::new();
    let mut total_compat = 0u64;
    let mut total_shader = 0u64;
    let mut total_hydra = 0u64;

    let mut scan_dir = |base: std::path::PathBuf, kind: &str, can_clean: bool| {
        let Ok(entries) = fs::read_dir(&base) else {
            return;
        };
        for e in entries.flatten() {
            let p = e.path();
            if !p.is_dir() {
                continue;
            }
            let id = e.file_name().to_string_lossy().to_string();
            let sz = dir_size(&p);
            if sz < 1024 * 1024 {
                continue;
            }

            let is_runtime = id
                .parse::<u32>()
                .map(|n| STEAM_RUNTIME_APPIDS.contains(&n))
                .unwrap_or(false)
                || id == "0";

            let matched = game_by_appid.get(&id).copied();
            let title = if let Some(g) = matched {
                g.title.clone()
            } else if id == "1493710" {
                "Proton Experimental".into()
            } else if id == "1628350" {
                "Steam Linux Runtime 3.0 (Sniper)".into()
            } else if id == "2180100" {
                "Proton Hotfix".into()
            } else if id == "228980" {
                "Steamworks Common Redist".into()
            } else if id == "0" {
                "Cache Global Steam".into()
            } else {
                format!("AppID {}", id)
            };

            match kind {
                "compatdata" => total_compat += sz,
                "shadercache" => total_shader += sz,
                "hydra_prefix" => total_hydra += sz,
                _ => {}
            }

            items.push(CompatItem {
                id: format!("{}:{}", kind, id),
                game_title: title,
                kind: kind.to_string(),
                path: p.to_string_lossy().to_string(),
                size_bytes: sz,
                is_runtime,
                can_clean: can_clean && !is_runtime,
                drive_id: matched.map(|g| g.drive_id.clone()),
                drive_nickname: matched.and_then(|g| g.drive_nickname.clone()),
            });
        }
    };

    let st = steam_root();
    scan_dir(st.join("steamapps/compatdata"), "compatdata", false);
    scan_dir(st.join("steamapps/shadercache"), "shadercache", true);
    scan_dir(hydra_dir().join("wine-prefixes"), "hydra_prefix", false);

    items.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes));

    StorageXRayReport {
        total_compat_bytes: total_compat,
        total_shader_bytes: total_shader,
        total_hydra_prefix_bytes: total_hydra,
        internal_total_bytes: internal_total,
        internal_used_bytes: internal_used,
        items,
    }
}

pub fn clean_shader_cache(path: &str) -> Result<String> {
    let target = Path::new(path);
    let allowed_root = steam_root().join("steamapps/shadercache");
    if !target.starts_with(&allowed_root) {
        return Err(anyhow!("Por segurança, apenas pastas dentro de shadercache/ podem ser limpas."));
    }
    if !target.exists() {
        return Ok("Pasta já estava limpa.".into());
    }
    let freed = dir_size(target);
    fs::remove_dir_all(target)?;
    Ok(format!(
        "Cache de shaders limpo! {:.1} MB liberados no SSD interno.",
        freed as f64 / (1024.0 * 1024.0)
    ))
}

pub fn open_in_dolphin(path: &str) -> Result<()> {
    Command::new("dolphin").arg(path).spawn()?;
    Ok(())
}
