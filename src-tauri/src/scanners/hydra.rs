use crate::hardware::drives::extract_drive_segment_from_path;
use crate::models::Game;
use crate::scanners::steam::{steam_cdn_cover, steam_cdn_hero};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub struct HydraScanResult {
    pub games: Vec<Game>,
    pub discovered_ghost_drives: Vec<(String, String)>,
}

pub fn hydra_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("~/.config"))
        .join("hydralauncher")
}

/// Safely reads Hydra Launcher's LevelDB `.ldb` and `.log` files in READ-ONLY mode
/// without ever acquiring LevelDB's LOCK file (safe even while Hydra is running!).
pub fn scan_hydra() -> HydraScanResult {
    let db_dir = hydra_dir().join("hydra-db");
    let mut best_by_id: HashMap<String, (f64, Game)> = HashMap::new();
    let mut ghost_drives = Vec::new();

    if !db_dir.exists() {
        return HydraScanResult {
            games: Vec::new(),
            discovered_ghost_drives: ghost_drives,
        };
    }

    let Ok(entries) = fs::read_dir(&db_dir) else {
        return HydraScanResult {
            games: Vec::new(),
            discovered_ghost_drives: ghost_drives,
        };
    };

    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|path| {
            matches!(
                path.extension().and_then(|e| e.to_str()),
                Some("ldb") | Some("log")
            )
        })
        .collect();
    files.sort_by_key(|p| {
        let is_log = p.extension().and_then(|e| e.to_str()) == Some("log");
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        (is_log, name)
    });

    for path in files {
        let Ok(bytes) = fs::read(&path) else { continue };
        extract_hydra_games_from_bytes(&bytes, &mut best_by_id, &mut ghost_drives);
    }

    let games = best_by_id.into_values().map(|(_, g)| g).collect();
    HydraScanResult {
        games,
        discovered_ghost_drives: ghost_drives,
    }
}

fn extract_json_object_at(bytes: &[u8], start: usize, max_len: usize) -> Option<&str> {
    if bytes.get(start) != Some(&b'{') {
        return None;
    }
    let mut depth = 0i32;
    let mut in_str = false;
    let mut escaped = false;
    let max_scan = (start + max_len).min(bytes.len());

    for (j, &b) in bytes[start..max_scan].iter().enumerate() {
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else {
            match b {
                b'"' => in_str = true,
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        return std::str::from_utf8(&bytes[start..start + j + 1]).ok();
                    }
                }
                _ => {}
            }
        }
    }
    None
}

fn extract_hydra_games_from_bytes(
    bytes: &[u8],
    best_by_id: &mut HashMap<String, (f64, Game)>,
    ghost_drives: &mut Vec<(String, String)>,
) {
    // 1. Legacy/direct records starting with {"objectId":"
    let needle = b"{\"objectId\":\"";
    let mut i = 0usize;
    while i + needle.len() < bytes.len() {
        let Some(rel) = find_subslice(&bytes[i..], needle) else {
            break;
        };
        let start = i + rel;
        i = start + needle.len();

        if let Some(slice_str) = extract_json_object_at(bytes, start, 16384) {
            parse_and_insert_game(slice_str, best_by_id, ghost_drives);
        }
    }

    // 2. LevelDB !games!<shop>:<id> records whose JSON keys start with other fields (e.g. "title")
    let key_needle = b"!games!";
    let mut k = 0usize;
    while k + key_needle.len() < bytes.len() {
        let Some(rel) = find_subslice(&bytes[k..], key_needle) else {
            break;
        };
        let after_key = k + rel + key_needle.len();
        k = after_key;

        let search_end = (after_key + 48).min(bytes.len());
        if let Some(brace_rel) = bytes[after_key..search_end].iter().position(|&b| b == b'{') {
            let start = after_key + brace_rel;
            if let Some(slice_str) = extract_json_object_at(bytes, start, 16384) {
                parse_and_insert_game(slice_str, best_by_id, ghost_drives);
            }
        }
    }
}

fn parse_and_insert_game(
    slice_str: &str,
    best_by_id: &mut HashMap<String, (f64, Game)>,
    ghost_drives: &mut Vec<(String, String)>,
) {
        let Ok(val) = serde_json::from_str::<Value>(slice_str) else {
            return;
        };

        // Must be a non-deleted game with an executable path
        if val.get("isDeleted").and_then(|v| v.as_bool()).unwrap_or(false) {
            return;
        }
        let Some(exec_path) = val.get("executablePath").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) else {
            return;
        };
        let Some(object_id) = val.get("objectId").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) else {
            return;
        };
        let Some(title) = val.get("title").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) else {
            return;
        };

        let playtime_ms = val.get("playTimeInMilliseconds").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let size_bytes = val.get("installedSizeInBytes").and_then(|v| v.as_u64()).unwrap_or(0);
        let last_played = val.get("lastTimePlayed").and_then(|v| v.as_str()).map(|s| s.to_string());
        let proton_path = val.get("protonPath").and_then(|v| v.as_str()).map(|s| {
            Path::new(s)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| s.to_string())
        });
        let shop = val.get("shop").and_then(|v| v.as_str()).unwrap_or("");
        let steam_appid = if shop == "steam" {
            object_id.parse::<u32>().ok()
        } else {
            None
        };

        let hero_url = val
            .get("customHeroImageUrl")
            .or_else(|| val.get("libraryHeroImageUrl"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or_else(|| steam_appid.map(steam_cdn_hero));
        let cover_url = val
            .get("customCoverImageUrl")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or_else(|| steam_appid.map(steam_cdn_cover));
        let logo_url = val
            .get("customLogoImageUrl")
            .or_else(|| val.get("logoImageUrl"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        let drive_id = if let Some((did, _)) = extract_drive_segment_from_path(exec_path) {
            ghost_drives.push((did.clone(), exec_path.to_string()));
            did
        } else {
            "internal".to_string()
        };

        let install_path = Path::new(exec_path)
            .parent()
            .map(|p| p.to_string_lossy().to_string());

        let game = Game {
            id: format!("hydra:{}", object_id),
            title: title.to_string(),
            source: "hydra".to_string(),
            platform: "pc".to_string(),
            drive_id,
            install_path,
            executable_path: Some(exec_path.to_string()),
            steam_appid,
            proton_version: proton_path,
            size_bytes,
            playtime_minutes: (playtime_ms / 60000.0).round() as u32,
            last_played_at: last_played,
            cover_url,
            hero_url,
            logo_url,
            use_nvidia_offload: true,
            use_gamemode: true,
            ..Default::default()
        };

        let replace = best_by_id
            .get(object_id)
            .map(|(old_pt, _)| playtime_ms >= *old_pt)
            .unwrap_or(true);
        if replace {
            best_by_id.insert(object_id.to_string(), (playtime_ms, game));
        }
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_games_prefixed_record_starting_with_title() {
        let raw = b"\x01\x13!games!steam:753640\x83\n{\"title\":\"Outer Wilds\",\"objectId\":\"753640\",\"shop\":\"steam\",\"isDeleted\":false,\"playTimeInMilliseconds\":1288190.0,\"executablePath\":\"/run/media/user/11111111-2222-3333-4444-555555555555/Games/Outer Wilds/OuterWilds.exe\",\"installedSizeInBytes\":11703106433}";
        let mut best = HashMap::new();
        let mut ghosts = Vec::new();
        extract_hydra_games_from_bytes(raw, &mut best, &mut ghosts);

        let (_, g) = best.get("753640").expect("should parse Outer Wilds");
        assert_eq!(g.id, "hydra:753640");
        assert_eq!(g.title, "Outer Wilds");
        assert_eq!(g.drive_id, "11111111-2222-3333-4444-555555555555");
        assert_eq!(g.steam_appid, Some(753640));
        assert_eq!(g.size_bytes, 11703106433);
    }
}
