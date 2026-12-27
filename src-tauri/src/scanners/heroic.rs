use crate::hardware::drives::extract_drive_segment_from_path;
use crate::models::Game;
use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

pub struct HeroicScanResult {
    pub games: Vec<Game>,
    pub discovered_ghost_drives: Vec<(String, String)>,
}

fn heroic_config_dir() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".var/app/com.heroicgameslauncher.hgl/config/heroic")
}

/// Parses human-readable sizes like `"64.11 GiB"`, `"757.75 MiB"`, `"12.3 GB"` into bytes.
pub fn parse_size_string(s: &str) -> u64 {
    let re = Regex::new(r"(?i)([\d.,]+)\s*(tib|tb|gib|gb|mib|mb|kib|kb|b)?").unwrap();
    let Some(caps) = re.captures(s.trim()) else {
        return 0;
    };
    let num_str = caps[1].replace(',', ".");
    let Ok(val) = num_str.parse::<f64>() else {
        return 0;
    };
    let unit = caps.get(2).map(|m| m.as_str().to_lowercase()).unwrap_or_default();
    let mult: f64 = match unit.as_str() {
        "tib" => 1024.0_f64.powi(4),
        "tb" => 1_000_000_000_000.0,
        "gib" => 1024.0_f64.powi(3),
        "gb" => 1_000_000_000.0,
        "mib" => 1024.0_f64.powi(2),
        "mb" => 1_000_000.0,
        "kib" => 1024.0,
        "kb" => 1_000.0,
        _ => 1.0,
    };
    (val * mult).round() as u64
}

fn load_art_map(path: PathBuf) -> HashMap<String, (String, Option<String>, Option<String>)> {
    let mut map = HashMap::new();
    let Ok(text) = fs::read_to_string(path) else {
        return map;
    };
    let Ok(val) = serde_json::from_str::<Value>(&text) else {
        return map;
    };
    let arr = if let Some(a) = val.as_array() {
        a
    } else if let Some(a) = val.get("library").and_then(|v| v.as_array()) {
        a
    } else if let Some(a) = val.get("games").and_then(|v| v.as_array()) {
        a
    } else {
        return map;
    };

    for item in arr {
        let app_name = item
            .get("app_name")
            .or_else(|| item.get("id"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let title = item
            .get("title")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        if let (Some(an), Some(t)) = (app_name, title) {
            let square = item
                .get("art_square")
                .or_else(|| item.get("art_cover"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let hero = item
                .get("art_cover")
                .or_else(|| item.get("art_background"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            map.insert(an, (t, square, hero));
        }
    }
    map
}

pub fn scan_heroic() -> HeroicScanResult {
    let base = heroic_config_dir();
    let mut games = Vec::new();
    let mut ghost_drives = Vec::new();

    if !base.exists() {
        return HeroicScanResult {
            games,
            discovered_ghost_drives: ghost_drives,
        };
    }

    // 1. Epic (Legendary)
    let epic_art = load_art_map(base.join("store_cache/legendary_library.json"));
    if let Ok(text) = fs::read_to_string(base.join("legendaryConfig/legendary/installed.json")) {
        if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&text) {
            for (app_name, info) in map {
                let install_path = info.get("install_path").and_then(|v| v.as_str()).unwrap_or("");
                let exe_rel = info.get("executable").and_then(|v| v.as_str()).unwrap_or("");
                let exec_path = if !exe_rel.is_empty() && !install_path.is_empty() {
                    Some(format!("{}/{}", install_path.trim_end_matches('/'), exe_rel))
                } else {
                    None
                };
                let art = epic_art.get(&app_name);
                let title = info
                    .get("title")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .or_else(|| art.map(|a| a.0.clone()))
                    .unwrap_or_else(|| app_name.clone());
                let size = info.get("install_size").and_then(|v| v.as_u64()).unwrap_or(0);
                let drive_id = if let Some((did, _)) = extract_drive_segment_from_path(install_path) {
                    ghost_drives.push((did.clone(), install_path.to_string()));
                    did
                } else {
                    "internal".to_string()
                };

                games.push(Game {
                    id: format!("heroic:epic:{}", app_name),
                    title,
                    source: "heroic_epic".to_string(),
                    platform: "pc".to_string(),
                    drive_id,
                    install_path: Some(install_path.to_string()),
                    executable_path: exec_path,
                    size_bytes: size,
                    cover_url: art.and_then(|a| a.1.clone()),
                    hero_url: art.and_then(|a| a.2.clone()),
                    heroic_app_name: Some(app_name),
                    heroic_runner: Some("legendary".to_string()),
                    use_nvidia_offload: true,
                    use_gamemode: true,
                    ..Default::default()
                });
            }
        }
    }

    // 2. GOG
    let gog_art = load_art_map(base.join("store_cache/gog_library.json"));
    if let Ok(text) = fs::read_to_string(base.join("gog_store/installed.json")) {
        if let Ok(val) = serde_json::from_str::<Value>(&text) {
            if let Some(arr) = val.get("installed").and_then(|v| v.as_array()) {
                for info in arr {
                    let Some(app_name) = info.get("appName").and_then(|v| v.as_str()) else {
                        continue;
                    };
                    let install_path = info.get("install_path").and_then(|v| v.as_str()).unwrap_or("");
                    let art = gog_art.get(app_name);
                    let title = art
                        .map(|a| a.0.clone())
                        .or_else(|| {
                            PathBuf::from(install_path)
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                        })
                        .unwrap_or_else(|| app_name.to_string());
                    let size = info
                        .get("install_size")
                        .and_then(|v| v.as_str())
                        .map(parse_size_string)
                        .unwrap_or(0);
                    let drive_id = if let Some((did, _)) = extract_drive_segment_from_path(install_path) {
                        ghost_drives.push((did.clone(), install_path.to_string()));
                        did
                    } else {
                        "internal".to_string()
                    };

                    games.push(Game {
                        id: format!("heroic:gog:{}", app_name),
                        title,
                        source: "heroic_gog".to_string(),
                        platform: "pc".to_string(),
                        drive_id,
                        install_path: Some(install_path.to_string()),
                        size_bytes: size,
                        cover_url: art.and_then(|a| a.1.clone()),
                        hero_url: art.and_then(|a| a.2.clone()),
                        heroic_app_name: Some(app_name.to_string()),
                        heroic_runner: Some("gog".to_string()),
                        use_nvidia_offload: true,
                        use_gamemode: true,
                        ..Default::default()
                    });
                }
            }
        }
    }

    // 3. Amazon (Nile)
    let nile_art = load_art_map(base.join("store_cache/nile_library.json"));
    if let Ok(text) = fs::read_to_string(base.join("nile_config/nile/installed.json")) {
        if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&text) {
            for info in arr {
                let Some(app_name) = info.get("id").and_then(|v| v.as_str()) else {
                    continue;
                };
                let install_path = info.get("path").and_then(|v| v.as_str()).unwrap_or("");
                let art = nile_art.get(app_name);
                let title = art
                    .map(|a| a.0.clone())
                    .or_else(|| {
                        PathBuf::from(install_path)
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                    })
                    .unwrap_or_else(|| app_name.to_string());
                let size = info.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
                let drive_id = if let Some((did, _)) = extract_drive_segment_from_path(install_path) {
                    ghost_drives.push((did.clone(), install_path.to_string()));
                    did
                } else {
                    "internal".to_string()
                };

                games.push(Game {
                    id: format!("heroic:nile:{}", app_name),
                    title,
                    source: "heroic_amazon".to_string(),
                    platform: "pc".to_string(),
                    drive_id,
                    install_path: Some(install_path.to_string()),
                    size_bytes: size,
                    cover_url: art.and_then(|a| a.1.clone()),
                    hero_url: art.and_then(|a| a.2.clone()),
                    heroic_app_name: Some(app_name.to_string()),
                    heroic_runner: Some("nile".to_string()),
                    use_nvidia_offload: true,
                    use_gamemode: true,
                    ..Default::default()
                });
            }
        }
    }

    HeroicScanResult {
        games,
        discovered_ghost_drives: ghost_drives,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_heroic_size_strings() {
        assert_eq!(parse_size_string("757.75 MiB"), 794_558_464);
        let gb = parse_size_string("64.11 GiB");
        assert!(gb > 68_000_000_000 && gb < 69_000_000_000);
        assert_eq!(parse_size_string(""), 0);
    }
}
