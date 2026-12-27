use crate::db::Database;
use crate::hardware::drives::extract_drive_segment_from_path;
use crate::models::{Game, SteamSyncResult};
use anyhow::{anyhow, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const STEAM_RUNTIME_APPIDS: &[u32] = &[
    228980,  // Steamworks Common Redistributables
    1070560, // Steam Linux Runtime 1.0 (scout)
    1391110, // Steam Linux Runtime 2.0 (soldier)
    1493710, // Proton Experimental
    1628350, // Steam Linux Runtime 3.0 (sniper)
    2180100, // Proton Hotfix
    2230260, // Proton Next
    2348590, // Proton 8.0
    2805730, // Proton 9.0
    1887720, // Proton 7.0
    1580130, // Proton 6.3
    1420170, // Proton 5.13
    4183110, // Steam Linux Runtime 4.0 / runtime
    3658110, // Proton tool
    4628710, // Steam runtime
];

pub fn steam_root() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".local/share/Steam")
}

pub fn find_steam_userdata_dir() -> Option<PathBuf> {
    let ud = steam_root().join("userdata");
    let entries = fs::read_dir(&ud).ok()?;
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() && p.join("config").exists() {
            let mtime = e
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .unwrap_or(std::time::UNIX_EPOCH);
            if best.as_ref().map(|(t, _)| mtime > *t).unwrap_or(true) {
                best = Some((mtime, p));
            }
        }
    }
    best.map(|(_, p)| p)
}

pub const NVIDIA_ENV_PAIRS: &[(&str, &str)] = &[
    ("__NV_PRIME_RENDER_OFFLOAD", "1"),
    ("__GLX_VENDOR_LIBRARY_NAME", "nvidia"),
    ("__VK_LAYER_NV_optimus", "NVIDIA_only"),
    ("VK_LOADER_DRIVERS_SELECT", "*nvidia*"),
    ("VKD3D_FILTER_DEVICE_NAME", "NVIDIA"),
    ("DXVK_FILTER_DEVICE_NAME", "NVIDIA"),
    ("PROTON_ENABLE_NVAPI", "1"),
    ("DXVK_ENABLE_NVAPI", "1"),
    ("__GL_SHADER_DISK_CACHE", "1"),
    ("__GL_SHADER_DISK_CACHE_SIZE", "10737418240"),
    ("__GL_SHADER_DISK_CACHE_SKIP_CLEANUP", "1"),
];

pub const STEAM_NVIDIA_ENV_PREFIX: &str = "__NV_PRIME_RENDER_OFFLOAD=1 __GLX_VENDOR_LIBRARY_NAME=nvidia __VK_LAYER_NV_optimus=NVIDIA_only VK_LOADER_DRIVERS_SELECT=*nvidia* VKD3D_FILTER_DEVICE_NAME=\"NVIDIA\" DXVK_FILTER_DEVICE_NAME=\"NVIDIA\" PROTON_ENABLE_NVAPI=1 DXVK_ENABLE_NVAPI=1 __GL_SHADER_DISK_CACHE=1 __GL_SHADER_DISK_CACHE_SIZE=10737418240 __GL_SHADER_DISK_CACHE_SKIP_CLEANUP=1";

pub fn apply_nvidia_env(cmd: &mut Command) {
    for &(k, v) in NVIDIA_ENV_PAIRS {
        cmd.env(k, v);
    }
}

pub fn localconfig_vdf_path() -> Option<PathBuf> {
    find_steam_userdata_dir().map(|p| p.join("config/localconfig.vdf"))
}

pub fn shortcuts_vdf_path() -> Option<PathBuf> {
    find_steam_userdata_dir().map(|p| p.join("config/shortcuts.vdf"))
}

pub fn steam_grid_dir() -> Option<PathBuf> {
    find_steam_userdata_dir().map(|p| p.join("config/grid"))
}

pub fn is_steam_running() -> bool {
    Command::new("pgrep")
        .args(["-x", "steam"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn version_sort_key(name: &str) -> Vec<u32> {
    let mut nums = Vec::new();
    let mut cur = String::new();
    for c in name.chars() {
        if c.is_ascii_digit() {
            cur.push(c);
        } else if !cur.is_empty() {
            if let Ok(n) = cur.parse::<u32>() {
                nums.push(n);
            }
            cur.clear();
        }
    }
    if !cur.is_empty() {
        if let Ok(n) = cur.parse::<u32>() {
            nums.push(n);
        }
    }
    nums
}

pub fn sort_proton_versions_list(versions: &mut [String]) {
    versions.sort_by(|a, b| {
        let a_ge = a.starts_with("GE-Proton");
        let b_ge = b.starts_with("GE-Proton");
        b_ge.cmp(&a_ge)
            .then_with(|| version_sort_key(b).cmp(&version_sort_key(a)))
            .then_with(|| b.cmp(a))
    });
}

pub fn list_proton_versions() -> Vec<String> {
    let mut versions = Vec::new();
    let compat_dir = steam_root().join("compatibilitytools.d");
    if let Ok(entries) = fs::read_dir(&compat_dir) {
        for e in entries.flatten() {
            if e.path().is_dir() {
                if let Some(name) = e.file_name().to_str() {
                    versions.push(name.to_string());
                }
            }
        }
    }
    sort_proton_versions_list(&mut versions);

    // Add official Steam Proton options
    let mut official = Vec::new();
    let common = steam_root().join("steamapps/common");
    if let Ok(entries) = fs::read_dir(&common) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("Proton") && e.path().is_dir() {
                official.push(name);
            }
        }
    }
    official.sort_by(|a, b| {
        let rank = |s: &str| {
            if s.contains("Experimental") {
                0
            } else if s.contains("Hotfix") {
                1
            } else {
                2
            }
        };
        rank(a)
            .cmp(&rank(b))
            .then_with(|| version_sort_key(b).cmp(&version_sort_key(a)))
            .then_with(|| a.cmp(b))
    });
    versions.extend(official);
    versions
}

pub fn latest_ge_proton() -> Option<String> {
    list_proton_versions()
        .into_iter()
        .find(|v| v.starts_with("GE-Proton"))
}

/// Computes the 64-bit Steam launch ID for a Non-Steam shortcut (`steam://rungameid/<id>`).
pub fn shortcut_rungameid(appid: u32) -> u64 {
    ((appid as u64) << 32) | 0x02000000u64
}

pub fn compute_shortcut_appid(exe: &str, app_name: &str) -> u32 {
    let mut hasher = crc32fast::Hasher::new();
    hasher.update(exe.as_bytes());
    hasher.update(app_name.as_bytes());
    hasher.finalize() | 0x80000000u32
}

// =========================================================================
// Binary VDF (shortcuts.vdf) Lossless Parser & Writer
// =========================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum VdfValue {
    Map(Vec<(String, VdfValue)>),
    String(String),
    Int(u32),
}

pub fn parse_binary_vdf(data: &[u8]) -> Result<Vec<(String, VdfValue)>> {
    let mut pos = 0usize;
    parse_vdf_map(data, &mut pos)
}

fn parse_vdf_map(data: &[u8], pos: &mut usize) -> Result<Vec<(String, VdfValue)>> {
    let mut items = Vec::new();
    while *pos < data.len() {
        let tag = data[*pos];
        *pos += 1;
        if tag == 0x08 {
            return Ok(items);
        }
        let key = read_cstr(data, pos)?;
        let val = match tag {
            0x00 => VdfValue::Map(parse_vdf_map(data, pos)?),
            0x01 => VdfValue::String(read_cstr(data, pos)?),
            0x02 => {
                if *pos + 4 > data.len() {
                    return Err(anyhow!("Unexpected EOF reading u32 in binary VDF"));
                }
                let v = u32::from_le_bytes([data[*pos], data[*pos + 1], data[*pos + 2], data[*pos + 3]]);
                *pos += 4;
                VdfValue::Int(v)
            }
            other => return Err(anyhow!("Unknown binary VDF tag 0x{:02x} at offset {}", other, *pos - 1)),
        };
        items.push((key, val));
    }
    Ok(items)
}

fn read_cstr(data: &[u8], pos: &mut usize) -> Result<String> {
    let start = *pos;
    while *pos < data.len() && data[*pos] != 0 {
        *pos += 1;
    }
    if *pos >= data.len() {
        return Err(anyhow!("Unterminated string in binary VDF at {}", start));
    }
    let s = String::from_utf8_lossy(&data[start..*pos]).to_string();
    *pos += 1;
    Ok(s)
}

pub fn serialize_binary_vdf(entries: &[(String, VdfValue)]) -> Vec<u8> {
    let mut out = Vec::new();
    write_vdf_map(&mut out, entries);
    out
}

fn write_vdf_map(out: &mut Vec<u8>, entries: &[(String, VdfValue)]) {
    for (k, v) in entries {
        match v {
            VdfValue::Map(children) => {
                out.push(0x00);
                out.extend_from_slice(k.as_bytes());
                out.push(0x00);
                write_vdf_map(out, children);
            }
            VdfValue::String(s) => {
                out.push(0x01);
                out.extend_from_slice(k.as_bytes());
                out.push(0x00);
                out.extend_from_slice(s.as_bytes());
                out.push(0x00);
            }
            VdfValue::Int(n) => {
                out.push(0x02);
                out.extend_from_slice(k.as_bytes());
                out.push(0x00);
                out.extend_from_slice(&n.to_le_bytes());
            }
        }
    }
    out.push(0x08);
}

pub fn vdf_get_str<'a>(map: &'a [(String, VdfValue)], key: &str) -> Option<&'a str> {
    map.iter().find_map(|(k, v)| {
        if k.eq_ignore_ascii_case(key) {
            if let VdfValue::String(s) = v {
                return Some(s.as_str());
            }
        }
        None
    })
}

pub fn vdf_get_int(map: &[(String, VdfValue)], key: &str) -> Option<u32> {
    map.iter().find_map(|(k, v)| {
        if k.eq_ignore_ascii_case(key) {
            if let VdfValue::Int(n) = v {
                return Some(*n);
            }
        }
        None
    })
}

pub fn vdf_set_str(map: &mut Vec<(String, VdfValue)>, key: &str, value: String) {
    if let Some((_, v)) = map.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
        *v = VdfValue::String(value);
    } else {
        map.push((key.to_string(), VdfValue::String(value)));
    }
}

pub fn vdf_set_tags(map: &mut Vec<(String, VdfValue)>, tags: &[String]) {
    let mut tag_entries = Vec::new();
    for (i, t) in tags.iter().enumerate() {
        tag_entries.push((i.to_string(), VdfValue::String(t.clone())));
    }
    if let Some((_, v)) = map.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case("tags")) {
        *v = VdfValue::Map(tag_entries);
    } else {
        map.push(("tags".to_string(), VdfValue::Map(tag_entries)));
    }
}

pub fn vdf_get_tags(map: &[(String, VdfValue)]) -> Vec<String> {
    let mut out = Vec::new();
    if let Some((_, VdfValue::Map(children))) = map.iter().find(|(k, _)| k.eq_ignore_ascii_case("tags")) {
        for (_, v) in children {
            if let VdfValue::String(s) = v {
                out.push(s.clone());
            }
        }
    }
    out
}

pub fn read_shortcuts_raw() -> Result<Vec<(String, VdfValue)>> {
    let path = shortcuts_vdf_path().ok_or_else(|| anyhow!("shortcuts.vdf não encontrado"))?;
    if !path.exists() {
        return Ok(vec![("shortcuts".to_string(), VdfValue::Map(Vec::new()))]);
    }
    let data = fs::read(&path)?;
    parse_binary_vdf(&data)
}

pub fn write_shortcuts_with_backup(root: &[(String, VdfValue)]) -> Result<PathBuf> {
    let path = shortcuts_vdf_path().ok_or_else(|| anyhow!("Diretório userdata da Steam não encontrado"))?;
    let backup = path.with_file_name(format!(
        "shortcuts.vdf.cartucheira.{}.bak",
        chrono::Utc::now().format("%Y%m%d_%H%M%S")
    ));
    if path.exists() {
        fs::copy(&path, &backup)?;
    }
    let bytes = serialize_binary_vdf(root);
    fs::write(&path, bytes)?;
    Ok(backup)
}

// =========================================================================
// Text VDF parsing (libraryfolders.vdf & appmanifest_*.acf)
// =========================================================================

#[derive(Debug, Clone)]
pub struct SteamLibraryFolder {
    pub path: String,
    pub apps: BTreeMap<u32, u64>,
}

pub fn parse_libraryfolders_vdf(content: &str) -> Vec<SteamLibraryFolder> {
    let mut folders = Vec::new();
    let re_path = Regex::new(r#""path"\s+"([^"]+)""#).unwrap();
    let re_app = Regex::new(r#""(\d+)"\s+"(\d+)""#).unwrap();

    let mut current_path: Option<String> = None;
    let mut current_apps: BTreeMap<u32, u64> = BTreeMap::new();
    let mut in_apps = false;
    let mut brace_depth = 0i32;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line == "{" {
            brace_depth += 1;
            continue;
        }
        if line == "}" {
            if in_apps && brace_depth == 3 {
                in_apps = false;
            } else if brace_depth == 2 {
                if let Some(p) = current_path.take() {
                    folders.push(SteamLibraryFolder {
                        path: p,
                        apps: std::mem::take(&mut current_apps),
                    });
                }
            }
            brace_depth -= 1;
            continue;
        }
        if brace_depth == 2 {
            if let Some(caps) = re_path.captures(line) {
                current_path = Some(caps[1].to_string());
            } else if line == "\"apps\"" {
                in_apps = true;
            }
        } else if in_apps && brace_depth == 3 {
            if let Some(caps) = re_app.captures(line) {
                if let (Ok(id), Ok(sz)) = (caps[1].parse::<u32>(), caps[2].parse::<u64>()) {
                    current_apps.insert(id, sz);
                }
            }
        }
    }
    folders
}

fn parse_acf_file(path: &Path) -> Option<(u32, String, String, u64)> {
    let content = fs::read_to_string(path).ok()?;
    let re_kv = Regex::new(r#""([^"]+)"\s+"([^"]*)""#).unwrap();
    let mut appid: Option<u32> = None;
    let mut name: Option<String> = None;
    let mut installdir: Option<String> = None;
    let mut size: u64 = 0;

    for line in content.lines() {
        if let Some(caps) = re_kv.captures(line.trim()) {
            match &caps[1] {
                "appid" => appid = caps[2].parse().ok(),
                "name" => name = Some(caps[2].to_string()),
                "installdir" => installdir = Some(caps[2].to_string()),
                "SizeOnDisk" => size = caps[2].parse().unwrap_or(0),
                _ => {}
            }
        }
    }
    Some((appid?, name?, installdir.unwrap_or_default(), size))
}

pub fn is_runtime_or_tool(appid: u32, name: &str) -> bool {
    if STEAM_RUNTIME_APPIDS.contains(&appid) {
        return true;
    }
    let lc = name.to_lowercase();
    lc.starts_with("proton ")
        || lc.starts_with("steam linux runtime")
        || lc.contains("steamworks common redistributables")
}

pub fn find_local_grid_art(appid: u32) -> (Option<String>, Option<String>, Option<String>) {
    let Some(grid) = steam_grid_dir() else {
        return (None, None, None);
    };
    let find_any = |suffixes: &[String]| -> Option<String> {
        for s in suffixes {
            for ext in &["png", "jpg", "jpeg", "webp"] {
                let p = grid.join(format!("{}.{}", s, ext));
                if p.exists() {
                    return Some(p.to_string_lossy().to_string());
                }
            }
        }
        None
    };

    let cover = find_any(&[format!("{}p", appid), format!("{}", appid)]);
    let hero = find_any(&[format!("{}_hero", appid)]);
    let logo = find_any(&[format!("{}_logo", appid)]);
    (cover, hero, logo)
}

pub fn steam_cdn_cover(appid: u32) -> String {
    format!(
        "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{}/library_600x900_2x.jpg",
        appid
    )
}

pub fn steam_cdn_hero(appid: u32) -> String {
    format!(
        "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{}/library_hero.jpg",
        appid
    )
}

fn fetch_steam_title_blocking(appid: u32) -> Option<String> {
    let url = format!(
        "https://store.steampowered.com/api/appdetails?appids={}&filters=basic",
        appid
    );
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(4))
        .build()
        .ok()?;
    let resp: serde_json::Value = client.get(&url).send().ok()?.json().ok()?;
    let key = appid.to_string();
    let ok = resp.get(&key)?.get("success")?.as_bool()?;
    if !ok {
        return None;
    }
    resp.get(&key)?.get("data")?.get("name")?.as_str().map(|s| s.to_string())
}

pub struct SteamScanResult {
    pub games: Vec<Game>,
    pub shortcuts: Vec<ParsedShortcut>,
    pub discovered_ghost_drives: Vec<(String, String)>, // (drive_id, sample_path)
}

#[derive(Debug, Clone)]
pub struct ParsedShortcut {
    pub index_key: String,
    pub app_name: String,
    pub appid: u32,
    pub exe: String,
    pub start_dir: String,
    pub launch_options: String,
    pub tags: Vec<String>,
    pub local_cover: Option<String>,
    pub local_hero: Option<String>,
    pub local_logo: Option<String>,
    pub heroic_app_name: Option<String>,
    pub heroic_runner: Option<String>,
    pub ryujinx_rom_path: Option<String>,
    pub stale_mount_path: Option<String>,
    pub drive_id: String,
}

pub fn scan_steam(db: &Database) -> SteamScanResult {
    let mut games = Vec::new();
    let mut shortcuts_out = Vec::new();
    let mut ghost_drives = Vec::new();

    // 1. Parse libraryfolders.vdf
    let lf_path = steam_root().join("steamapps/libraryfolders.vdf");
    if let Ok(content) = fs::read_to_string(&lf_path) {
        let folders = parse_libraryfolders_vdf(&content);
        for folder in folders {
            let drive_id = if folder.path.starts_with("/home/") {
                "internal".to_string()
            } else if let Some((did, _)) = extract_drive_segment_from_path(&folder.path) {
                ghost_drives.push((did.clone(), folder.path.clone()));
                did
            } else {
                "internal".to_string()
            };

            let steamapps = PathBuf::from(&folder.path).join("steamapps");
            if steamapps.exists() {
                // Mounted library -> read exact appmanifest_*.acf
                if let Ok(entries) = fs::read_dir(&steamapps) {
                    for e in entries.flatten() {
                        let fname = e.file_name().to_string_lossy().to_string();
                        if fname.starts_with("appmanifest_") && fname.ends_with(".acf") {
                            if let Some((appid, name, installdir, size)) = parse_acf_file(&e.path()) {
                                if is_runtime_or_tool(appid, &name) {
                                    continue;
                                }
                                let install_path = steamapps.join("common").join(&installdir);
                                let _ = db.set_steam_metadata(
                                    appid,
                                    &name,
                                    Some(&steam_cdn_cover(appid)),
                                    Some(&steam_cdn_hero(appid)),
                                );
                                games.push(Game {
                                    id: format!("steam:{}", appid),
                                    title: name,
                                    source: "steam".to_string(),
                                    platform: "pc".to_string(),
                                    drive_id: drive_id.clone(),
                                    install_path: Some(install_path.to_string_lossy().to_string()),
                                    steam_appid: Some(appid),
                                    size_bytes: size,
                                    cover_url: Some(steam_cdn_cover(appid)),
                                    hero_url: Some(steam_cdn_hero(appid)),
                                    use_nvidia_offload: true,
                                    use_gamemode: true,
                                    synced_to_steam: true,
                                    ..Default::default()
                                });
                            }
                        }
                    }
                }
            } else {
                // Offline library! Extract every game from libraryfolders.vdf apps map
                for (appid, size) in folder.apps {
                    if STEAM_RUNTIME_APPIDS.contains(&appid) {
                        continue;
                    }
                    let title = if let Ok(Some((cached_name, _, _))) = db.get_steam_metadata(appid) {
                        cached_name
                    } else if let Some(fetched) = fetch_steam_title_blocking(appid) {
                        let _ = db.set_steam_metadata(
                            appid,
                            &fetched,
                            Some(&steam_cdn_cover(appid)),
                            Some(&steam_cdn_hero(appid)),
                        );
                        fetched
                    } else {
                        format!("Steam App {}", appid)
                    };

                    if is_runtime_or_tool(appid, &title) {
                        continue;
                    }

                    games.push(Game {
                        id: format!("steam:{}", appid),
                        title,
                        source: "steam".to_string(),
                        platform: "pc".to_string(),
                        drive_id: drive_id.clone(),
                        steam_appid: Some(appid),
                        size_bytes: size,
                        cover_url: Some(steam_cdn_cover(appid)),
                        hero_url: Some(steam_cdn_hero(appid)),
                        use_nvidia_offload: true,
                        use_gamemode: true,
                        synced_to_steam: true,
                        ..Default::default()
                    });
                }
            }
        }
    }

    // 2. Parse binary shortcuts.vdf
    let re_heroic = Regex::new(r#"heroic://launch\?appName=([^&"'\s]+)&runner=([^&"'\s]+)"#).unwrap();
    let re_rom = Regex::new(r#""([^"]+\.(?:nsp|xci|nro|3ds|cia|iso|rvz|chd))""#).unwrap();

    if let Ok(root) = read_shortcuts_raw() {
        if let Some((_, VdfValue::Map(sc_map))) = root.iter().find(|(k, _)| k.eq_ignore_ascii_case("shortcuts")) {
            for (idx_key, entry_val) in sc_map {
                let VdfValue::Map(item) = entry_val else { continue };
                let app_name = vdf_get_str(item, "AppName").unwrap_or("Atalho").to_string();
                let exe = vdf_get_str(item, "Exe").unwrap_or("").to_string();
                let start_dir = vdf_get_str(item, "StartDir").unwrap_or("").to_string();
                let launch_options = vdf_get_str(item, "LaunchOptions").unwrap_or("").to_string();
                let appid = vdf_get_int(item, "appid").unwrap_or_else(|| compute_shortcut_appid(&exe, &app_name));
                let tags = vdf_get_tags(item);
                let (local_cover, local_hero, local_logo) = find_local_grid_art(appid);

                let combined = format!("{} {}", exe, launch_options);
                let (heroic_app_name, heroic_runner) = if let Some(caps) = re_heroic.captures(&combined) {
                    (Some(caps[1].to_string()), Some(caps[2].to_string()))
                } else {
                    (None, None)
                };

                let ryujinx_rom_path = if combined.to_lowercase().contains("ryujinx") {
                    re_rom.captures(&combined).map(|c| c[1].to_string())
                } else {
                    None
                };

                let clean_exe = exe.trim_matches('"').to_string();
                let path_for_drive = ryujinx_rom_path
                    .as_deref()
                    .or_else(|| {
                        if clean_exe.starts_with("/run/media/") {
                            Some(clean_exe.as_str())
                        } else if start_dir.trim_matches('"').starts_with("/run/media/") {
                            Some(start_dir.trim_matches('"'))
                        } else {
                            None
                        }
                    })
                    .unwrap_or(&clean_exe);

                let mut stale_mount_path = None;
                let drive_id = if let Some((did, has_stale)) = extract_drive_segment_from_path(path_for_drive) {
                    if has_stale {
                        stale_mount_path = Some(path_for_drive.to_string());
                    }
                    ghost_drives.push((did.clone(), path_for_drive.to_string()));
                    did
                } else {
                    "internal".to_string()
                };

                shortcuts_out.push(ParsedShortcut {
                    index_key: idx_key.clone(),
                    app_name,
                    appid,
                    exe,
                    start_dir,
                    launch_options,
                    tags,
                    local_cover,
                    local_hero,
                    local_logo,
                    heroic_app_name,
                    heroic_runner,
                    ryujinx_rom_path,
                    stale_mount_path,
                    drive_id,
                });
            }
        }
    }

    SteamScanResult {
        games,
        shortcuts: shortcuts_out,
        discovered_ghost_drives: ghost_drives,
    }
}

/// Syncs selected games into Steam `shortcuts.vdf` (ALWAYS creates a timestamped backup first!).
fn gate_bin_path() -> String {
    let local_bin = dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".local/bin/cartucheira-gate");
    if local_bin.exists() {
        local_bin.to_string_lossy().to_string()
    } else {
        "cartucheira-gate".to_string()
    }
}

pub fn relative_path_on_drive(full_path: &str) -> Option<String> {
    if let Some(after) = full_path.strip_prefix("/run/media/") {
        let parts: Vec<&str> = after.splitn(3, '/').collect();
        if parts.len() == 3 {
            return Some(parts[2].to_string());
        }
    }
    if let Some(after) = full_path.strip_prefix("/mnt/ssds/") {
        let parts: Vec<&str> = after.splitn(2, '/').collect();
        if parts.len() == 2 {
            return Some(parts[1].to_string());
        }
    }
    None
}

fn split_shell_tokens(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_quote: Option<char> = None;
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        match in_quote {
            Some(q) if c == q => {
                cur.push(c);
                in_quote = None;
            }
            Some(_) => cur.push(c),
            None if c == '"' || c == '\'' => {
                cur.push(c);
                in_quote = Some(c);
            }
            None if c.is_whitespace() => {
                if !cur.is_empty() {
                    tokens.push(std::mem::take(&mut cur));
                }
            }
            None => cur.push(c),
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

fn is_env_assignment(tok: &str) -> bool {
    let Some((key, _)) = tok.split_once('=') else {
        return false;
    };
    !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !key.chars().next().unwrap().is_ascii_digit()
}

fn escape_vdf_str(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn unescape_vdf_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn read_quoted_vdf_token(s: &str) -> Option<(String, &str)> {
    let s = s.trim_start();
    let rest = s.strip_prefix('"')?;
    let mut raw = String::new();
    let mut escaped = false;
    for (idx, c) in rest.char_indices() {
        if escaped {
            raw.push('\\');
            raw.push(c);
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == '"' {
            return Some((unescape_vdf_str(&raw), &rest[idx + 1..]));
        } else {
            raw.push(c);
        }
    }
    None
}

fn parse_vdf_single_key(line: &str) -> Option<String> {
    let (key, rest) = read_quoted_vdf_token(line)?;
    if rest.trim().is_empty() {
        Some(key)
    } else {
        None
    }
}

fn parse_vdf_kv_line(line: &str) -> Option<(String, String)> {
    let (key, rest) = read_quoted_vdf_token(line)?;
    let (val, trailing) = read_quoted_vdf_token(rest)?;
    if trailing.trim().is_empty() {
        Some((key, val))
    } else {
        None
    }
}

pub fn is_unreal_engine_game(install_path: Option<&str>, executable_path: Option<&str>) -> bool {
    fn clean(s: &str) -> &str {
        s.trim().trim_matches('"')
    }
    if let Some(exe) = executable_path.map(clean).filter(|s| !s.is_empty()) {
        let lc = exe.to_lowercase();
        if lc.contains("-win64-shipping.exe") || lc.contains("/binaries/win64/") {
            return true;
        }
    }

    let root_dir = install_path
        .map(clean)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .or_else(|| {
            executable_path
                .map(clean)
                .filter(|s| !s.is_empty())
                .and_then(|e| Path::new(e).parent().map(|p| p.to_path_buf()))
                .filter(|p| p.is_dir())
        });

    let Some(root) = root_dir else {
        return false;
    };

    if root.join("Engine/Binaries").is_dir() || root.join("Engine/Content").is_dir() {
        return true;
    }

    if let Ok(entries) = fs::read_dir(&root) {
        for entry in entries.flatten() {
            let sub = entry.path();
            if sub.is_dir()
                && (sub.join("Binaries/Win64").is_dir() || sub.join("Content/Paks").is_dir())
            {
                return true;
            }
        }
    }

    false
}

pub fn merge_launch_options_with_nvidia_profile(existing: &str) -> String {
    merge_launch_options_with_profile(existing, false)
}

pub fn merge_launch_options_with_profile(existing: &str, unreal_pt_br: bool) -> String {
    let trimmed = existing.trim();
    let (before, after) = if let Some(idx) = trimmed.find("%command%") {
        (trimmed[..idx].trim(), trimmed[idx + "%command%".len()..].trim())
    } else {
        ("", trimmed)
    };

    let managed_keys: &[&str] = &[
        "__NV_PRIME_RENDER_OFFLOAD",
        "__GLX_VENDOR_LIBRARY_NAME",
        "__VK_LAYER_NV_optimus",
        "VK_LOADER_DRIVERS_SELECT",
        "VKD3D_FILTER_DEVICE_NAME",
        "DXVK_FILTER_DEVICE_NAME",
        "PROTON_ENABLE_NVAPI",
        "DXVK_ENABLE_NVAPI",
        "__GL_SHADER_DISK_CACHE",
        "__GL_SHADER_DISK_CACHE_SIZE",
        "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP",
    ];

    let tokens = split_shell_tokens(before);
    let mut extra_envs: Vec<String> = Vec::new();
    let mut extra_wrappers: Vec<String> = Vec::new();
    let mut gate_tokens: Vec<String> = Vec::new();
    let mut in_gate = false;

    for tok in tokens {
        if in_gate {
            let is_end = tok == "--";
            gate_tokens.push(tok);
            if is_end {
                in_gate = false;
            }
            continue;
        }
        if tok.contains("cartucheira-gate") {
            gate_tokens.push(tok);
            in_gate = true;
            continue;
        }
        if tok == "gamemoderun" {
            continue;
        }
        if is_env_assignment(&tok) {
            let key = tok.split_once('=').map(|(k, _)| k).unwrap_or("");
            if !managed_keys.contains(&key) {
                extra_envs.push(tok);
            }
            continue;
        }
        extra_wrappers.push(tok);
    }

    let mut parts: Vec<String> = vec![STEAM_NVIDIA_ENV_PREFIX.to_string()];
    parts.extend(extra_envs);
    parts.extend(extra_wrappers);
    parts.push("gamemoderun".to_string());
    parts.extend(gate_tokens);
    parts.push("%command%".to_string());
    if !after.is_empty() {
        parts.push(after.to_string());
    }
    if unreal_pt_br && !after.to_lowercase().contains("-culture=") {
        parts.push("-culture=\"pt-BR\"".to_string());
    }
    parts.join(" ")
}

pub fn update_localconfig_launch_options(content: &str, appids: &[u32]) -> (String, usize) {
    let empty = std::collections::HashSet::new();
    update_localconfig_launch_options_with_ue(content, appids, &empty)
}

pub fn update_localconfig_launch_options_with_ue(
    content: &str,
    appids: &[u32],
    unreal_appids: &std::collections::HashSet<u32>,
) -> (String, usize) {
    let mut unique_ids: Vec<String> = Vec::new();
    for id in appids {
        let s = id.to_string();
        if !unique_ids.contains(&s) {
            unique_ids.push(s);
        }
    }
    if unique_ids.is_empty() {
        return (content.to_string(), 0);
    }

    let default_opts = merge_launch_options_with_profile("", false);
    let default_escaped = escape_vdf_str(&default_opts);
    let ue_default_opts = merge_launch_options_with_profile("", true);
    let ue_default_escaped = escape_vdf_str(&ue_default_opts);
    let mut lines: Vec<String> = content.lines().map(|l| l.to_string()).collect();
    let had_trailing_nl = content.ends_with('\n');

    // First pass: find the exact line range (open_brace_idx, close_brace_idx) of Software -> Valve -> Steam -> apps
    let mut stack: Vec<String> = Vec::new();
    let mut pending_key: Option<String> = None;
    let mut apps_open: Option<usize> = None;
    let mut apps_close: Option<usize> = None;
    let mut apps_depth: Option<usize> = None;

    for (idx, line) in lines.iter().enumerate() {
        let t = line.trim();
        if t == "{" {
            let key = pending_key.take().unwrap_or_default();
            stack.push(key);
            if apps_open.is_none()
                && stack.len() >= 4
                && stack[stack.len() - 4].eq_ignore_ascii_case("Software")
                && stack[stack.len() - 3].eq_ignore_ascii_case("Valve")
                && stack[stack.len() - 2].eq_ignore_ascii_case("Steam")
                && stack[stack.len() - 1].eq_ignore_ascii_case("apps")
            {
                apps_open = Some(idx);
                apps_depth = Some(stack.len());
            }
            continue;
        }
        if t == "}" {
            if let (Some(ad), Some(_)) = (apps_depth, apps_open) {
                if stack.len() == ad {
                    apps_close = Some(idx);
                    break;
                }
            }
            stack.pop();
            pending_key = None;
            continue;
        }
        if let Some(k) = parse_vdf_single_key(t) {
            pending_key = Some(k);
        } else {
            pending_key = None;
        }
    }

    let (Some(a_open), Some(a_close)) = (apps_open, apps_close) else {
        return (content.to_string(), 0);
    };

    // Determine indentation inside "apps"
    let apps_indent = {
        let close_line = &lines[a_close];
        let ws_len = close_line.len() - close_line.trim_start().len();
        &close_line[..ws_len]
    };
    let app_indent = format!("{}\t", apps_indent);
    let prop_indent = format!("{}\t", app_indent);

    // Second pass inside (a_open..=a_close): locate existing target app blocks
    let mut updated = 0usize;
    let mut seen_ids: Vec<String> = Vec::new();
    let mut edits_replace: Vec<(usize, String)> = Vec::new();
    let mut edits_insert: Vec<(usize, Vec<String>)> = Vec::new();

    let mut depth = 0usize; // relative to apps body (0 = inside apps)
    let mut pkey: Option<String> = None;
    let mut cur_app_id: Option<String> = None;
    let mut cur_app_has_launch_opts = false;

    for idx in (a_open + 1)..a_close {
        let t = lines[idx].trim();
        if t == "{" {
            depth += 1;
            if depth == 1 {
                if let Some(k) = pkey.take() {
                    if unique_ids.contains(&k) {
                        cur_app_id = Some(k.clone());
                        cur_app_has_launch_opts = false;
                        seen_ids.push(k);
                    }
                }
            }
            pkey = None;
            continue;
        }
        if t == "}" {
            if depth == 1 {
                if let Some(aid) = cur_app_id.take() {
                    if !cur_app_has_launch_opts {
                        let is_ue = aid.parse::<u32>().map(|n| unreal_appids.contains(&n)).unwrap_or(false);
                        let opts_esc = if is_ue { &ue_default_escaped } else { &default_escaped };
                        edits_insert.push((
                            idx,
                            vec![format!(
                                "{}\"LaunchOptions\"\t\t\"{}\"",
                                prop_indent, opts_esc
                            )],
                        ));
                        updated += 1;
                    }
                }
            }
            if depth > 0 {
                depth -= 1;
            }
            pkey = None;
            continue;
        }
        if depth == 0 {
            if let Some(k) = parse_vdf_single_key(t) {
                pkey = Some(k);
            } else {
                pkey = None;
            }
            continue;
        }
        if depth == 1 && cur_app_id.is_some() {
            if let Some((k, v)) = parse_vdf_kv_line(t) {
                if k.eq_ignore_ascii_case("LaunchOptions") {
                    cur_app_has_launch_opts = true;
                    let is_ue = cur_app_id
                        .as_deref()
                        .and_then(|s| s.parse::<u32>().ok())
                        .map(|n| unreal_appids.contains(&n))
                        .unwrap_or(false);
                    let merged = merge_launch_options_with_profile(&v, is_ue);
                    if merged != v {
                        let leading_ws = &lines[idx][..lines[idx].len() - lines[idx].trim_start().len()];
                        edits_replace.push((
                            idx,
                            format!("{}\"LaunchOptions\"\t\t\"{}\"", leading_ws, escape_vdf_str(&merged)),
                        ));
                        updated += 1;
                    }
                }
            }
        }
    }

    // Queue new minimal app blocks for any target appid missing from "apps"
    let mut new_blocks: Vec<String> = Vec::new();
    for id in &unique_ids {
        if !seen_ids.contains(id) {
            let is_ue = id.parse::<u32>().map(|n| unreal_appids.contains(&n)).unwrap_or(false);
            let opts_esc = if is_ue { &ue_default_escaped } else { &default_escaped };
            new_blocks.push(format!("{}\"{}\"", app_indent, id));
            new_blocks.push(format!("{}{{", app_indent));
            new_blocks.push(format!("{}\"LaunchOptions\"\t\t\"{}\"", prop_indent, opts_esc));
            new_blocks.push(format!("{}}}", app_indent));
            updated += 1;
        }
    }
    if !new_blocks.is_empty() {
        edits_insert.push((a_close, new_blocks));
    }

    for (idx, new_line) in edits_replace {
        lines[idx] = new_line;
    }
    edits_insert.sort_by(|a, b| b.0.cmp(&a.0));
    for (idx, block) in edits_insert {
        for (offset, nl) in block.into_iter().enumerate() {
            lines.insert(idx + offset, nl);
        }
    }

    let mut out = lines.join("\n");
    if had_trailing_nl {
        out.push('\n');
    }
    (out, updated)
}

pub fn install_steam_nvidia_desktop_override() -> Result<()> {
    let home = dirs::home_dir().ok_or_else(|| anyhow!("HOME não encontrado"))?;
    let bin_dir = home.join(".local/bin");
    let apps_dir = home.join(".local/share/applications");
    fs::create_dir_all(&bin_dir)?;
    fs::create_dir_all(&apps_dir)?;

    let wrapper_path = bin_dir.join("steam-nvidia");
    let mut script = String::from("#!/usr/bin/env bash\n");
    for &(k, v) in NVIDIA_ENV_PAIRS {
        if v.contains('*') {
            script.push_str(&format!("export {}='{}'\n", k, v));
        } else if v == "NVIDIA" {
            script.push_str(&format!("export {}=\"{}\"\n", k, v));
        } else {
            script.push_str(&format!("export {}={}\n", k, v));
        }
    }
    script.push_str("exec /usr/bin/steam \"$@\"\n");
    fs::write(&wrapper_path, script)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&wrapper_path)?.permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&wrapper_path, perms)?;
    }

    let sys_desktop = Path::new("/usr/share/applications/steam.desktop");
    if sys_desktop.exists() {
        let raw = fs::read_to_string(sys_desktop)?;
        let exec_target = format!("Exec={}", wrapper_path.display());
        let patched = raw.replace("Exec=/usr/bin/steam", &exec_target);
        fs::write(apps_dir.join("steam.desktop"), patched)?;
        let _ = Command::new("update-desktop-database").arg(&apps_dir).status();
        let _ = Command::new("kbuildsycoca6").status();
    }
    Ok(())
}

pub fn apply_nvidia_profile_to_steam(games: &[Game]) -> Result<SteamSyncResult> {
    install_steam_nvidia_desktop_override()?;

    if crate::features::mover::is_steam_running_exact() {
        return Ok(SteamSyncResult {
            ok: true,
            backup_path: None,
            steam_running: true,
            added_count: 0,
            updated_count: 0,
            message: "Atalho global da Steam atualizado (~/.local/bin/steam-nvidia). Feche a Steam e clique novamente para gravar gamemoderun no localconfig.vdf e shortcuts.vdf.".into(),
        });
    }

    let ts = chrono::Utc::now().format("%Y%m%d_%H%M%S");
    let mut updated_total = 0usize;
    let mut backup_paths: Vec<String> = Vec::new();

    // 1. Native Steam games in localconfig.vdf
    if let Some(lc_path) = localconfig_vdf_path() {
        if lc_path.exists() {
            let mut unreal_appids = std::collections::HashSet::new();
            let appids: Vec<u32> = games
                .iter()
                .filter(|g| g.source == "steam")
                .filter_map(|g| {
                    let id = g.steam_appid?;
                    if is_runtime_or_tool(id, &g.title) {
                        None
                    } else {
                        if is_unreal_engine_game(g.install_path.as_deref(), g.executable_path.as_deref()) {
                            unreal_appids.insert(id);
                        }
                        Some(id)
                    }
                })
                .collect();

            if !appids.is_empty() {
                let raw = fs::read_to_string(&lc_path)?;
                let (next, count) = update_localconfig_launch_options_with_ue(&raw, &appids, &unreal_appids);
                if count > 0 {
                    let bak = lc_path.with_file_name(format!("localconfig.vdf.cartucheira.{}.bak", ts));
                    fs::copy(&lc_path, &bak)?;
                    fs::write(&lc_path, next)?;
                    backup_paths.push(bak.to_string_lossy().to_string());
                    updated_total += count;
                }
            }
        }
    }

    // 2. Non-Steam PC shortcuts in shortcuts.vdf (skip Flatpak & Cartucheira/Ryujinx)
    if let Some(sc_path) = shortcuts_vdf_path() {
        if sc_path.exists() {
            let mut root = read_shortcuts_raw()?;
            let mut sc_changed = 0usize;
            if let Some((_, VdfValue::Map(ref mut sc_map))) =
                root.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case("shortcuts"))
            {
                for (_, val) in sc_map.iter_mut() {
                    if let VdfValue::Map(ref mut m) = val {
                        let exe = vdf_get_str(m, "Exe").unwrap_or("").to_lowercase();
                        let name = vdf_get_str(m, "AppName").unwrap_or("").to_lowercase();
                        if exe.contains("flatpak") || name == "cartucheira" || name == "ryujinx" {
                            continue;
                        }
                        let cur_opts = vdf_get_str(m, "LaunchOptions").unwrap_or("").to_string();
                        let is_ue = is_unreal_engine_game(vdf_get_str(m, "StartDir"), vdf_get_str(m, "Exe"));
                        let merged = merge_launch_options_with_profile(&cur_opts, is_ue);
                        if merged != cur_opts {
                            vdf_set_str(m, "LaunchOptions", merged);
                            sc_changed += 1;
                        }
                    }
                }
            }
            if sc_changed > 0 {
                let bak = write_shortcuts_with_backup(&root)?;
                backup_paths.push(bak.to_string_lossy().to_string());
                updated_total += sc_changed;
            }
        }
    }

    let msg = if updated_total > 0 {
        format!(
            "Perfil NVIDIA + GameMode aplicado na Steam ({} jogo(s) atualizado(s)) e no atalho global. Backup salvo!",
            updated_total
        )
    } else {
        "Perfil NVIDIA + GameMode já está aplicado em todos os jogos e no atalho global da Steam.".into()
    };

    Ok(SteamSyncResult {
        ok: true,
        backup_path: backup_paths.first().cloned(),
        steam_running: false,
        added_count: 0,
        updated_count: updated_total,
        message: msg,
    })
}

pub fn wrap_proton_launch_options(
    orig_opts: &str,
    gate_bin: &str,
    drive_id: &str,
    drive_name: &str,
    title: &str,
) -> String {
    if orig_opts.contains("cartucheira-gate") {
        return orig_opts.to_string();
    }
    let tokens = split_shell_tokens(orig_opts);
    let mut split_idx = 0usize;
    while split_idx < tokens.len() && is_env_assignment(&tokens[split_idx]) {
        split_idx += 1;
    }
    let env_part = tokens[..split_idx].join(" ");
    let mut cmd_part = tokens[split_idx..].join(" ");
    if !cmd_part.contains("%command%") {
        cmd_part = if cmd_part.is_empty() {
            "%command%".to_string()
        } else {
            format!("{} %command%", cmd_part)
        };
    }
    let gate_prefix = format!(
        "\"{}\" --drive \"{}\" --drive-name \"{}\" --title \"{}\" -- {}",
        gate_bin, drive_id, drive_name, title, cmd_part
    );
    if env_part.is_empty() {
        gate_prefix
    } else {
        format!("{} {}", env_part, gate_prefix)
    }
}

fn fix_stale_mount_segments(input: &str) -> String {
    let re_seg = Regex::new(r"(/run/media/[^/]+/)([^/]+)").unwrap();
    re_seg
        .replace_all(input, |caps: &regex::Captures| {
            let prefix = &caps[1];
            let seg = &caps[2];
            let full = format!("{}{}", prefix, seg);
            if let Some((clean_id, true)) = extract_drive_segment_from_path(&full) {
                format!("{}{}", prefix, clean_id)
            } else {
                full
            }
        })
        .to_string()
}

pub fn sync_games_to_steam(
    games: &[Game],
    add_cartridgebay: bool,
    tag_by_drive: bool,
    use_gate: bool,
) -> Result<SteamSyncResult> {
    if crate::features::mover::is_steam_running_exact() {
        return Err(anyhow!(
            "Feche a Steam primeiro (aguarde seus downloads terminarem) para sincronizar atalhos, tags e porteiro de SSD sem a Steam sobrescrever."
        ));
    }

    let steam_running = false;
    let gate_bin = gate_bin_path();
    let mut root = read_shortcuts_raw()?;

    let sc_pos = root.iter().position(|(k, _)| k.eq_ignore_ascii_case("shortcuts"));
    let mut sc_map: Vec<(String, VdfValue)> = if let Some(idx) = sc_pos {
        match &root[idx].1 {
            VdfValue::Map(m) => m.clone(),
            _ => Vec::new(),
        }
    } else {
        Vec::new()
    };

    let mut added_count = 0usize;
    let mut updated_count = 0usize;
    let mut existing_by_appid: HashMap<u32, usize> = HashMap::new();
    let mut existing_by_name: HashMap<String, usize> = HashMap::new();
    for (i, (_, val)) in sc_map.iter().enumerate() {
        if let VdfValue::Map(m) = val {
            if let Some(id) = vdf_get_int(m, "appid") {
                existing_by_appid.insert(id, i);
            }
            if let Some(n) = vdf_get_str(m, "AppName") {
                existing_by_name.insert(n.to_lowercase(), i);
            }
        }
    }

    let mut next_idx = sc_map.len();

    for g in games {
        if g.source == "steam" {
            continue;
        }

        let drive_name = g
            .drive_nickname
            .as_deref()
            .unwrap_or(&g.drive_id);
        let drive_tag = format!("💾 {}", drive_name);
        let is_external = g.drive_id != "internal" && g.drive_id != "homelab:nas";

        let matched_pos = g
            .steam_shortcut_appid
            .and_then(|id| existing_by_appid.get(&id).copied())
            .or_else(|| existing_by_name.get(&g.title.to_lowercase()).copied());

        if let Some(pos) = matched_pos {
            if let VdfValue::Map(ref mut m) = sc_map[pos].1 {
                let mut touched = false;

                // 1. Repair stale UDisks2 mount suffixes & old Ryujinx Flatpak ID
                for field in ["Exe", "StartDir", "LaunchOptions"] {
                    if let Some(orig) = vdf_get_str(m, field).map(|s| s.to_string()) {
                        let fixed = fix_stale_mount_segments(&orig)
                            .replace("org.ryujinx.Ryujinx", "io.github.ryubing.Ryujinx");
                        if fixed != orig {
                            vdf_set_str(m, field, fixed);
                            touched = true;
                        }
                    }
                }

                // 2. Apply SSD collection tag (replacing any stale `💾 ...` tag)
                if tag_by_drive {
                    let mut tags = vdf_get_tags(m);
                    let prev = tags.clone();
                    tags.retain(|t| !t.starts_with("💾 "));
                    tags.push(drive_tag);
                    if tags != prev {
                        vdf_set_tags(m, &tags);
                        touched = true;
                    }
                }

                // 3. Wrap external non-Steam shortcuts with cartucheira-gate
                if use_gate && is_external {
                    let cur_exe = vdf_get_str(m, "Exe").unwrap_or("").to_string();
                    let cur_opts = vdf_get_str(m, "LaunchOptions").unwrap_or("").to_string();
                    if !cur_exe.contains("cartucheira-gate") && !cur_opts.contains("cartucheira-gate") {
                        if let (Some(app_name), Some(runner)) = (&g.heroic_app_name, &g.heroic_runner) {
                            vdf_set_str(m, "Exe", format!("\"{}\"", gate_bin));
                            vdf_set_str(
                                m,
                                "LaunchOptions",
                                format!(
                                    "--drive \"{}\" --drive-name \"{}\" --title \"{}\" -- flatpak run com.heroicgameslauncher.hgl --no-gui --no-sandbox \"heroic://launch?appName={}&runner={}\"",
                                    g.drive_id, drive_name, g.title, app_name, runner
                                ),
                            );
                            touched = true;
                        } else if g.platform == "switch" {
                            let rom = g.executable_path.as_deref().unwrap_or("");
                            let rom_arg = relative_path_on_drive(rom)
                                .map(|rel| format!("{{MOUNT}}/{}", rel))
                                .unwrap_or_else(|| rom.to_string());
                            vdf_set_str(m, "Exe", format!("\"{}\"", gate_bin));
                            vdf_set_str(
                                m,
                                "LaunchOptions",
                                format!(
                                    "--drive \"{}\" --drive-name \"{}\" --title \"{}\" -- /usr/bin/flatpak run io.github.ryubing.Ryujinx --fullscreen \"{}\"",
                                    g.drive_id, drive_name, g.title, rom_arg
                                ),
                            );
                            touched = true;
                        } else {
                            let wrapped = wrap_proton_launch_options(
                                &cur_opts,
                                &gate_bin,
                                &g.drive_id,
                                drive_name,
                                &g.title,
                            );
                            if wrapped != cur_opts {
                                vdf_set_str(m, "LaunchOptions", wrapped);
                                touched = true;
                            }
                        }
                    }
                }

                if touched {
                    updated_count += 1;
                }
            }
            continue;
        }

        let (exe, start_dir, launch_opts) = build_shortcut_command(g, use_gate, &gate_bin);
        let appid = compute_shortcut_appid(&exe, &g.title);
        let mut entry = vec![
            ("appid".into(), VdfValue::Int(appid)),
            ("AppName".into(), VdfValue::String(g.title.clone())),
            ("Exe".into(), VdfValue::String(exe)),
            ("StartDir".into(), VdfValue::String(start_dir)),
            ("icon".into(), VdfValue::String(String::new())),
            ("ShortcutPath".into(), VdfValue::String(String::new())),
            ("LaunchOptions".into(), VdfValue::String(launch_opts)),
            ("IsHidden".into(), VdfValue::Int(0)),
            ("AllowDesktopConfig".into(), VdfValue::Int(1)),
            ("AllowOverlay".into(), VdfValue::Int(1)),
            ("OpenVR".into(), VdfValue::Int(0)),
            ("Devkit".into(), VdfValue::Int(0)),
            ("DevkitGameID".into(), VdfValue::String(String::new())),
            ("DevkitOverrideAppID".into(), VdfValue::Int(0)),
            ("LastPlayTime".into(), VdfValue::Int(0)),
            ("FlatpakAppID".into(), VdfValue::String(String::new())),
        ];
        if tag_by_drive {
            vdf_set_tags(&mut entry, &[drive_tag, "Cartucheira".to_string()]);
        }
        sc_map.push((next_idx.to_string(), VdfValue::Map(entry)));
        next_idx += 1;
        added_count += 1;
    }

    if add_cartridgebay && !existing_by_name.contains_key("cartucheira") {
        let bin = std::env::current_exe()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| "cartucheira".to_string());
        let exe = format!("\"{}\"", bin);
        let appid = compute_shortcut_appid(&exe, "Cartucheira");
        let entry = vec![
            ("appid".into(), VdfValue::Int(appid)),
            ("AppName".into(), VdfValue::String("Cartucheira".into())),
            ("Exe".into(), VdfValue::String(exe)),
            ("StartDir".into(), VdfValue::String("/home".into())),
            ("LaunchOptions".into(), VdfValue::String("%command% --console".into())),
            ("AllowDesktopConfig".into(), VdfValue::Int(1)),
            ("AllowOverlay".into(), VdfValue::Int(1)),
            ("tags".into(), VdfValue::Map(vec![("0".into(), VdfValue::String("Ferramentas".into()))])),
        ];
        sc_map.push((next_idx.to_string(), VdfValue::Map(entry)));
        added_count += 1;
    }

    if let Some(pos) = sc_pos {
        root[pos].1 = VdfValue::Map(sc_map);
    } else {
        root.push(("shortcuts".into(), VdfValue::Map(sc_map)));
    }

    let backup_path = write_shortcuts_with_backup(&root)?;
    let msg = format!(
        "Sincronizado com sucesso ({} adicionados, {} atualizados). Backup salvo!",
        added_count, updated_count
    );

    Ok(SteamSyncResult {
        ok: true,
        backup_path: Some(backup_path.to_string_lossy().to_string()),
        steam_running,
        added_count,
        updated_count,
        message: msg,
    })
}

fn build_shortcut_command(g: &Game, use_gate: bool, gate_bin: &str) -> (String, String, String) {
    let is_external = g.drive_id != "internal" && g.drive_id != "homelab:nas";
    let drive_name = g.drive_nickname.as_deref().unwrap_or(&g.drive_id);

    if let (Some(app_name), Some(runner)) = (&g.heroic_app_name, &g.heroic_runner) {
        if use_gate && is_external {
            return (
                format!("\"{}\"", gate_bin),
                "\"/home\"".into(),
                format!(
                    "--drive \"{}\" --drive-name \"{}\" --title \"{}\" -- flatpak run com.heroicgameslauncher.hgl --no-gui --no-sandbox \"heroic://launch?appName={}&runner={}\"",
                    g.drive_id, drive_name, g.title, app_name, runner
                ),
            );
        }
        return (
            "\"flatpak\"".into(),
            "\"/home\"".into(),
            format!(
                "run com.heroicgameslauncher.hgl --no-gui --no-sandbox \"heroic://launch?appName={}&runner={}\"",
                app_name, runner
            ),
        );
    }
    if g.platform == "switch" {
        let rom = g.executable_path.as_deref().unwrap_or("");
        if use_gate && is_external {
            let rom_arg = relative_path_on_drive(rom)
                .map(|rel| format!("{{MOUNT}}/{}", rel))
                .unwrap_or_else(|| rom.to_string());
            return (
                format!("\"{}\"", gate_bin),
                "/usr/bin".into(),
                format!(
                    "--drive \"{}\" --drive-name \"{}\" --title \"{}\" -- /usr/bin/flatpak run io.github.ryubing.Ryujinx --fullscreen \"{}\"",
                    g.drive_id, drive_name, g.title, rom_arg
                ),
            );
        }
        return (
            "\"/usr/bin/flatpak\"".into(),
            "/usr/bin".into(),
            format!("run io.github.ryubing.Ryujinx --fullscreen \"{}\"", rom),
        );
    }
    let exe = g.executable_path.as_deref().unwrap_or("");
    let start_dir = Path::new(exe)
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "/home".into());
    let mut env_parts = Vec::new();
    if g.use_nvidia_offload {
        env_parts.push(STEAM_NVIDIA_ENV_PREFIX);
    }
    let prefix = if g.use_gamemode { "gamemoderun " } else { "" };
    let suffix = if is_unreal_engine_game(g.install_path.as_deref(), g.executable_path.as_deref()) {
        " -culture=\"pt-BR\""
    } else {
        ""
    };
    let base_opts = format!("{} {}%command%{}", env_parts.join(" "), prefix, suffix)
        .trim()
        .to_string();
    let opts = if use_gate && is_external {
        wrap_proton_launch_options(&base_opts, gate_bin, &g.drive_id, drive_name, &g.title)
    } else {
        base_opts
    };
    (format!("\"{}\"", exe), start_dir, opts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_vdf_round_trip() {
        let orig = vec![(
            "shortcuts".to_string(),
            VdfValue::Map(vec![(
                "0".to_string(),
                VdfValue::Map(vec![
                    ("appid".to_string(), VdfValue::Int(4274769478)),
                    ("AppName".to_string(), VdfValue::String("Cyberpunk 2077".to_string())),
                    ("Exe".to_string(), VdfValue::String("\"/mnt/ssd/Cyberpunk2077.exe\"".to_string())),
                    ("tags".to_string(), VdfValue::Map(vec![("0".to_string(), VdfValue::String("💾 NVMe".to_string()))])),
                ]),
            )]),
        )];
        let bytes = serialize_binary_vdf(&orig);
        let parsed = parse_binary_vdf(&bytes).expect("parse should succeed");
        assert_eq!(orig, parsed);
    }

    #[test]
    fn parses_libraryfolders() {
        let sample = r#"
"libraryfolders"
{
	"0"
	{
		"path"		"/home/user/.local/share/Steam"
		"apps"
		{
			"409710"		"23163732888"
		}
	}
	"1"
	{
		"path"		"/run/media/user/11111111-2222-3333-4444-555555555555/SteamLibrary"
		"apps"
		{
			"489830"		"16092533099"
			"601150"		"36565507098"
		}
	}
}
"#;
        let res = parse_libraryfolders_vdf(sample);
        assert_eq!(res.len(), 2);
        assert_eq!(res[1].apps.get(&489830), Some(&16092533099));
        assert_eq!(res[1].apps.get(&601150), Some(&36565507098));
    }

    #[test]
    fn sorts_ge_proton_versions_numerically() {
        let mut versions = vec![
            "GE-Proton11-7-x86_64".to_string(),
            "GE-Proton11-12-x86_64".to_string(),
            "GE-Proton11-19-x86_64".to_string(),
            "GE-Proton11-17-x86_64".to_string(),
        ];
        sort_proton_versions_list(&mut versions);
        assert_eq!(
            versions,
            vec![
                "GE-Proton11-19-x86_64",
                "GE-Proton11-17-x86_64",
                "GE-Proton11-12-x86_64",
                "GE-Proton11-7-x86_64",
            ]
        );
    }

    #[test]
    fn wraps_proton_launch_options_preserving_env_vars() {
        let orig = r#"__NV_PRIME_RENDER_OFFLOAD=1 VKD3D_FILTER_DEVICE_NAME="NVIDIA" WINEDLLOVERRIDES="cryptbase=n,b" gamemoderun %command% --launcher-skip"#;
        let wrapped = wrap_proton_launch_options(
            orig,
            "/home/u/.local/bin/cartucheira-gate",
            "11111111-2222-3333-4444-555555555555",
            "SSD Games 1TB",
            "Sample Game",
        );
        assert_eq!(
            wrapped,
            r#"__NV_PRIME_RENDER_OFFLOAD=1 VKD3D_FILTER_DEVICE_NAME="NVIDIA" WINEDLLOVERRIDES="cryptbase=n,b" "/home/u/.local/bin/cartucheira-gate" --drive "11111111-2222-3333-4444-555555555555" --drive-name "SSD Games 1TB" --title "Sample Game" -- gamemoderun %command% --launcher-skip"#
        );
        // Idempotent
        assert_eq!(
            wrap_proton_launch_options(
                &wrapped,
                "/home/u/.local/bin/cartucheira-gate",
                "11111111-2222-3333-4444-555555555555",
                "SSD Games 1TB",
                "Sample Game",
            ),
            wrapped
        );
    }

    #[test]
    fn strips_mount_prefix_for_gate_placeholder() {
        assert_eq!(
            relative_path_on_drive("/mnt/ssds/emulators/Nintendo Switch/ROMs/Game.nsp"),
            Some("Nintendo Switch/ROMs/Game.nsp".to_string())
        );
        assert_eq!(
            relative_path_on_drive("/run/media/user/11111111-2222-3333-4444-555555555555/Games/Sample/bin/game.exe"),
            Some("Games/Sample/bin/game.exe".to_string())
        );
    }

    #[test]
    fn merges_launch_options_with_nvidia_profile() {
        let empty = merge_launch_options_with_nvidia_profile("");
        assert_eq!(empty, format!("{} gamemoderun %command%", STEAM_NVIDIA_ENV_PREFIX));

        let culture = merge_launch_options_with_nvidia_profile(
            r#"PROTON_ENABLE_NVAPI=1 DXVK_ENABLE_NVAPI=1 gamemoderun %command% -culture="pt-BR""#,
        );
        assert_eq!(
            culture,
            format!("{} gamemoderun %command% -culture=\"pt-BR\"", STEAM_NVIDIA_ENV_PREFIX)
        );

        let w3 = merge_launch_options_with_nvidia_profile(
            r#"__NV_PRIME_RENDER_OFFLOAD=1 __VK_LAYER_NV_optimus=NVIDIA_only __GLX_VENDOR_LIBRARY_NAME=nvidia VKD3D_FILTER_DEVICE_NAME="NVIDIA" PROTON_ENABLE_NVAPI=1 PROTON_FORCE_LARGE_ADDRESS_AWARE=1 WINEDLLOVERRIDES="cryptbase=n,b" %command% --launcher-skip"#,
        );
        assert_eq!(
            w3,
            format!(
                "{} PROTON_FORCE_LARGE_ADDRESS_AWARE=1 WINEDLLOVERRIDES=\"cryptbase=n,b\" gamemoderun %command% --launcher-skip",
                STEAM_NVIDIA_ENV_PREFIX
            )
        );

        let cp = merge_launch_options_with_nvidia_profile(
            r#"__NV_PRIME_RENDER_OFFLOAD=1 __GLX_VENDOR_LIBRARY_NAME=nvidia __VK_LAYER_NV_optimus=NVIDIA_only VKD3D_FILTER_DEVICE_NAME="NVIDIA" DXVK_FILTER_DEVICE_NAME="NVIDIA" PROTON_ENABLE_NVAPI=1 __GL_SHADER_DISK_CACHE=1 __GL_SHADER_DISK_CACHE_SIZE=10737418240 __GL_SHADER_DISK_CACHE_SKIP_CLEANUP=1 gamemoderun %command% --launcher-skip -skipStartScreen"#,
        );
        assert_eq!(
            cp,
            format!("{} gamemoderun %command% --launcher-skip -skipStartScreen", STEAM_NVIDIA_ENV_PREFIX)
        );
        assert_eq!(merge_launch_options_with_nvidia_profile(&cp), cp);

        let gated = merge_launch_options_with_nvidia_profile(
            r#"__NV_PRIME_RENDER_OFFLOAD=1 WINEDLLOVERRIDES="cryptbase=n,b" "/home/u/.local/bin/cartucheira-gate" --drive "abc" --drive-name "SSD" --title "Jogo" -- gamemoderun %command% --launcher-skip"#,
        );
        assert_eq!(
            gated,
            format!(
                "{} WINEDLLOVERRIDES=\"cryptbase=n,b\" gamemoderun \"/home/u/.local/bin/cartucheira-gate\" --drive \"abc\" --drive-name \"SSD\" --title \"Jogo\" -- %command% --launcher-skip",
                STEAM_NVIDIA_ENV_PREFIX
            )
        );
        assert_eq!(merge_launch_options_with_nvidia_profile(&gated), gated);
    }

    #[test]
    fn updates_localconfig_launch_options_preserving_other_sections() {
        let sample = concat!(
            "\"UserLocalConfigStore\"\n",
            "{\n",
            "\t\"Software\"\n",
            "\t{\n",
            "\t\t\"Valve\"\n",
            "\t\t{\n",
            "\t\t\t\"Steam\"\n",
            "\t\t\t{\n",
            "\t\t\t\t\"apps\"\n",
            "\t\t\t\t{\n",
            "\t\t\t\t\t\"100\"\n",
            "\t\t\t\t\t{\n",
            "\t\t\t\t\t\t\"Playtime\"\t\t\"59\"\n",
            "\t\t\t\t\t\t\"LaunchOptions\"\t\t\"PROTON_ENABLE_NVAPI=1 gamemoderun %command% -culture=\\\"pt-BR\\\"\"\n",
            "\t\t\t\t\t}\n",
            "\t\t\t\t\t\"200\"\n",
            "\t\t\t\t\t{\n",
            "\t\t\t\t\t\t\"Playtime\"\t\t\"10\"\n",
            "\t\t\t\t\t}\n",
            "\t\t\t\t}\n",
            "\t\t\t}\n",
            "\t\t}\n",
            "\t}\n",
            "\t\"Other\"\n",
            "\t{\n",
            "\t\t\"Keep\"\t\t\"1\"\n",
            "\t}\n",
            "}\n",
        );

        let (updated, count) = update_localconfig_launch_options(sample, &[100, 200, 300]);
        assert_eq!(count, 3);
        assert!(updated.contains("DXVK_FILTER_DEVICE_NAME=\\\"NVIDIA\\\""));
        assert!(updated.contains("-culture=\\\"pt-BR\\\""));
        assert!(updated.contains("\"300\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"LaunchOptions\""));
        assert!(updated.contains("\"Other\"\n\t{\n\t\t\"Keep\"\t\t\"1\"\n\t}"));

        // Idempotent on second pass
        let (updated2, count2) = update_localconfig_launch_options(&updated, &[100, 200, 300]);
        assert_eq!(count2, 0);
        assert_eq!(updated2, updated);
    }

    #[test]
    fn detects_unreal_engine_games() {
        assert!(is_unreal_engine_game(
            None,
            Some("/mnt/ssds/games/Game/Game/Binaries/Win64/Game-Win64-Shipping.exe")
        ));
        let tmp = std::env::temp_dir().join(format!("cb_ue_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("Engine/Binaries")).unwrap();
        assert!(is_unreal_engine_game(Some(&tmp.to_string_lossy()), None));

        let non_ue = std::env::temp_dir().join(format!("cb_nonue_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&non_ue);
        fs::create_dir_all(non_ue.join("Data")).unwrap();
        assert!(!is_unreal_engine_game(Some(&non_ue.to_string_lossy()), None));

        let _ = fs::remove_dir_all(&tmp);
        let _ = fs::remove_dir_all(&non_ue);
    }

    #[test]
    fn adds_pt_br_culture_only_for_unreal_engine() {
        assert_eq!(
            merge_launch_options_with_profile("", true),
            format!("{} gamemoderun %command% -culture=\"pt-BR\"", STEAM_NVIDIA_ENV_PREFIX)
        );
        assert_eq!(
            merge_launch_options_with_profile("", false),
            format!("{} gamemoderun %command%", STEAM_NVIDIA_ENV_PREFIX)
        );
        assert_eq!(
            merge_launch_options_with_profile(r#"%command% -culture="en""#, true),
            format!("{} gamemoderun %command% -culture=\"en\"", STEAM_NVIDIA_ENV_PREFIX)
        );
        assert_eq!(
            merge_launch_options_with_profile(r#"%command% -culture="pt-BR""#, true),
            format!("{} gamemoderun %command% -culture=\"pt-BR\"", STEAM_NVIDIA_ENV_PREFIX)
        );

        let sample = concat!(
            "\"UserLocalConfigStore\"\n",
            "{\n",
            "\t\"Software\"\n",
            "\t{\n",
            "\t\t\"Valve\"\n",
            "\t\t{\n",
            "\t\t\t\"Steam\"\n",
            "\t\t\t{\n",
            "\t\t\t\t\"apps\"\n",
            "\t\t\t\t{\n",
            "\t\t\t\t\t\"100\"\n",
            "\t\t\t\t\t{\n",
            "\t\t\t\t\t\t\"Playtime\"\t\t\"5\"\n",
            "\t\t\t\t\t}\n",
            "\t\t\t\t\t\"200\"\n",
            "\t\t\t\t\t{\n",
            "\t\t\t\t\t\t\"Playtime\"\t\t\"8\"\n",
            "\t\t\t\t\t}\n",
            "\t\t\t\t}\n",
            "\t\t\t}\n",
            "\t\t}\n",
            "\t}\n",
            "}\n",
        );
        let mut ue = std::collections::HashSet::new();
        ue.insert(100);
        let (out, count) = update_localconfig_launch_options_with_ue(sample, &[100, 200], &ue);
        assert_eq!(count, 2);
        let lines: Vec<&str> = out.lines().collect();
        let line_100 = lines.iter().find(|l| l.contains("LaunchOptions")).copied().unwrap();
        let line_200 = lines.iter().rev().find(|l| l.contains("LaunchOptions")).copied().unwrap();
        assert!(line_100.contains("-culture=\\\"pt-BR\\\""));
        assert!(!line_200.contains("-culture="));
    }
}
