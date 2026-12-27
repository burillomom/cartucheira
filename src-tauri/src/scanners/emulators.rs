use crate::hardware::drives::extract_drive_segment_from_path;
use crate::models::{Drive, EmulatorInfo, Game};
use regex::Regex;
use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct EmulatorScanResult {
    pub games: Vec<Game>,
    pub emulators: Vec<EmulatorInfo>,
}

fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

pub fn detect_emulators() -> Vec<EmulatorInfo> {
    let flatpaks = Command::new("flatpak")
        .args(["list", "--app", "--columns=application"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();

    let has_flatpak = |id: &str| flatpaks.lines().any(|l| l.trim() == id);
    let azahar = home().join("Applications/azahar.AppImage");

    let mut list = vec![
        EmulatorInfo {
            id: "ryujinx".into(),
            name: "Ryujinx (Ryubing)".into(),
            platform: "switch".into(),
            installed: has_flatpak("io.github.ryubing.Ryujinx"),
            kind: "flatpak".into(),
            launch_target: "io.github.ryubing.Ryujinx".into(),
            game_count: 0,
        },
        EmulatorInfo {
            id: "azahar".into(),
            name: "Azahar (3DS)".into(),
            platform: "3ds".into(),
            installed: azahar.exists(),
            kind: "appimage".into(),
            launch_target: azahar.to_string_lossy().to_string(),
            game_count: 0,
        },
    ];

    for (id, name, plat, fp) in [
        ("dolphin", "Dolphin (GC/Wii)", "gc", "org.DolphinEmu.dolphin-emu"),
        ("pcsx2", "PCSX2 (PS2)", "ps2", "net.pcsx2.PCSX2"),
        ("rpcs3", "RPCS3 (PS3)", "ps3", "net.rpcs3.RPCS3"),
        ("cemu", "Cemu (Wii U)", "wiiu", "info.cemu.Cemu"),
        ("duckstation", "DuckStation (PS1)", "ps1", "org.duckstation.DuckStation"),
        ("retroarch", "RetroArch", "retro", "org.libretro.RetroArch"),
    ] {
        if has_flatpak(fp) {
            list.push(EmulatorInfo {
                id: id.into(),
                name: name.into(),
                platform: plat.into(),
                installed: true,
                kind: "flatpak".into(),
                launch_target: fp.into(),
                game_count: 0,
            });
        }
    }

    list
}

/// Cleans folder names (e.g. PS3 game folders) without stripping dot-containing titles via `file_stem()`.
pub fn clean_folder_title(folder_name: &str) -> String {
    let re_brackets = Regex::new(r"\[[^\]]*\]|\([^)]*\)|-BASE-NSP.*").unwrap();
    let cleaned = re_brackets.replace_all(folder_name, " ");
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        folder_name.to_string()
    } else {
        collapsed
    }
}

/// Cleans Switch/ROM filenames such as `Super Mario Odyssey [0100000000010000][v0](eShop).nsp`
pub fn clean_rom_title(filename: &str) -> String {
    let stem = Path::new(filename)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| filename.to_string());
    clean_folder_title(&stem)
}

fn is_switch_update_title_id(fname_lc: &str) -> bool {
    let re = Regex::new(r"\[0100[0-9a-f]{9}800\]").unwrap();
    re.is_match(fname_lc)
}

fn is_rom_file(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_lowercase();
    match ext.as_str() {
        "nsp" | "xci" | "nro" => Some("switch"),
        "3ds" | "cia" | "cxi" => Some("3ds"),
        "rvz" | "gcz" | "wbfs" => Some("gc"),
        "wux" | "wua" | "wud" => Some("wiiu"),
        "chd" => Some("ps2"),
        "iso" => {
            let p_lc = path.to_string_lossy().to_lowercase();
            if p_lc.contains("/ps2/") {
                Some("ps2")
            } else if p_lc.contains("/psp/") {
                Some("psp")
            } else if p_lc.contains("/gc/") || p_lc.contains("/wii/") {
                Some("gc")
            } else {
                None
            }
        }
        "sfc" | "smc" => Some("snes"),
        "gba" => Some("gba"),
        "z64" | "n64" | "v64" => Some("n64"),
        "nds" => Some("nds"),
        _ => None,
    }
}

fn dir_size_bytes(path: &Path) -> u64 {
    walkdir::WalkDir::new(path)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .map(|e| e.metadata().ok().map(|m| m.len()).unwrap_or(0))
        .sum()
}

fn extract_ps3_serial(game_dir: &Path) -> Option<String> {
    let raw = fs::read(game_dir.join("PS3_GAME/PARAM.SFO")).ok()?;
    let text = String::from_utf8_lossy(&raw);
    let re = Regex::new(r"\b(?:BLUS|BLES|BCUS|BCES|NPUB|NPEB|BLJM)[0-9]{5}\b").unwrap();
    re.find(&text).map(|m| m.as_str().to_string())
}

pub fn ps3_cover_url(serial: &str) -> String {
    let region = if serial.starts_with("BLUS") || serial.starts_with("BCUS") || serial.starts_with("NPUB") {
        "US"
    } else if serial.starts_with("BLJM") {
        "JA"
    } else {
        "EN"
    };
    let kind = if serial == "BCES01010" { "cover" } else { "coverHQ" };
    format!("https://art.gametdb.com/ps3/{}/{}/{}.jpg", kind, region, serial)
}

fn extract_ps2_cover_url(iso_path: &Path) -> Option<String> {
    let mut f = fs::File::open(iso_path).ok()?;
    let mut buf = vec![0u8; 1024 * 1024];
    let n = f.read(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf[..n]);
    let re = Regex::new(r"(SLUS|SLES|SCUS|SCES|SLPM|SLPS)_([0-9]{3})\.([0-9]{2})").unwrap();
    let caps = re.captures(&text)?;
    let serial = format!("{}-{}{}", &caps[1], &caps[2], &caps[3]);
    Some(format!(
        "https://raw.githubusercontent.com/xlenore/ps2-covers/main/covers/default/{}.jpg",
        serial
    ))
}

pub fn known_nintendo_cover_url(platform: &str, fname_lc: &str, title_lc: &str) -> Option<String> {
    match platform {
        "switch" => {
            if fname_lc.contains("0100152000022000") || title_lc.contains("mario kart 8") {
                Some("https://art.gametdb.com/switch/coverHQ/US/AABPA.jpg".into())
            } else if fname_lc.contains("0100000000010000") || title_lc.contains("mario odyssey") {
                Some("https://art.gametdb.com/switch/coverHQ/US/AAACA.jpg".into())
            } else if fname_lc.contains("01006fe013472000") || title_lc.contains("mario party superstars") {
                Some("https://art.gametdb.com/switch/coverHQ/US/AZ82A.jpg".into())
            } else if fname_lc.contains("0100354017668000") || title_lc.contains("a little to the left") {
                Some("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/1629520/library_600x900_2x.jpg".into())
            } else if fname_lc.contains("010027901c89c000") || title_lc.contains("hello kitty island") {
                Some("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/2495100/library_600x900_2x.jpg".into())
            } else if title_lc.contains("red dead redemption") {
                Some("https://art.gametdb.com/switch/coverHQ/US/A8N4A.jpg".into())
            } else {
                None
            }
        }
        "wiiu" => {
            if title_lc.contains("breath of the wild") {
                Some("https://art.gametdb.com/wiiu/coverHQ/US/ALZE01.jpg".into())
            } else {
                None
            }
        }
        _ => None,
    }
}

pub fn scan_emulators(drives: &[Drive]) -> EmulatorScanResult {
    let mut games = Vec::new();
    let mut seen_paths = HashSet::new();
    let mut emulators = detect_emulators();

    let mut scan_roots: Vec<(String, PathBuf)> = Vec::new();

    // 1. EmuDeck internal ROMs folder
    let emudeck_roms = home().join("Emulation/roms");
    if emudeck_roms.exists() {
        scan_roots.push(("internal".to_string(), emudeck_roms));
    }

    // 2. Ryujinx Config.json game_dirs
    let ryu_cfg = home().join(".var/app/io.github.ryubing.Ryujinx/config/Ryujinx/Config.json");
    if let Ok(text) = fs::read_to_string(&ryu_cfg) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(arr) = val.get("game_dirs").and_then(|v| v.as_array()) {
                for item in arr {
                    if let Some(p) = item.as_str() {
                        let pb = PathBuf::from(p);
                        if pb.exists() {
                            let did = drives
                                .iter()
                                .find(|d| {
                                    d.current_mount_point
                                        .as_deref()
                                        .map(|mp| pb.starts_with(mp))
                                        .unwrap_or(false)
                                })
                                .map(|d| d.id.clone())
                                .or_else(|| extract_drive_segment_from_path(p).map(|(d, _)| d))
                                .unwrap_or_else(|| "internal".into());
                            scan_roots.push((did, pb));
                        }
                    }
                }
            }
        }
    }

    // 3. Mounted external drives: check common ROM folder names + user custom_scan_paths
    for d in drives {
        if !d.is_online || !d.is_mounted || d.is_internal {
            continue;
        }
        let Some(ref mp) = d.current_mount_point else {
            continue;
        };
        let mp_path = PathBuf::from(mp);
        for candidate in [
            "Nintendo Switch/Jogos Switch",
            "Nintendo Switch",
            "Emulation/roms",
            "ROMS",
            "roms",
            "Jogos Switch",
            "PS2/Jogos",
            "PS2",
            "Wii U/Jogos",
            "Wii U",
        ] {
            let p = mp_path.join(candidate);
            if p.exists() {
                scan_roots.push((d.id.clone(), p));
            }
        }
        for custom in &d.custom_scan_paths {
            let p = PathBuf::from(custom);
            if p.exists() {
                scan_roots.push((d.id.clone(), p));
            }
        }
    }

    for (drive_id, root) in scan_roots {
        for entry in walkdir::WalkDir::new(&root).max_depth(4).into_iter().flatten() {
            if !entry.file_type().is_file() {
                continue;
            }
            let p = entry.path();
            let Some(detected_plat) = is_rom_file(p) else {
                continue;
            };
            let canonical = p.to_string_lossy().to_string();
            if !seen_paths.insert(canonical.clone()) {
                continue;
            }
            // Skip update/DLC files smaller than 1 MB or named "update"
            let size = entry.metadata().ok().map(|m| m.len()).unwrap_or(0);
            if size < 1024 * 1024 {
                continue;
            }

            let fname = entry.file_name().to_string_lossy().to_string();
            let fname_lc = fname.to_lowercase();
            // Skip Switch DLC / update NSPs (TitleID ending in 800 is an update; [dlc...] is DLC)
            if fname_lc.contains("[dlc")
                || fname_lc.contains("update")
                || is_switch_update_title_id(&fname_lc)
            {
                continue;
            }
            let mut title = clean_rom_title(&fname);
            if title.len() <= 4 {
                if let Ok(rel) = p.strip_prefix(&root) {
                    if let Some(first) = rel.components().next() {
                        let folder_name = first.as_os_str().to_string_lossy().to_string();
                        if folder_name != fname {
                            title = clean_folder_title(&folder_name);
                        }
                    }
                }
            }
            let plat = if canonical.to_lowercase().contains("/switch/")
                || canonical.to_lowercase().contains("jogos switch")
            {
                "switch"
            } else {
                detected_plat
            };

            let cover_url = if plat == "ps2" {
                extract_ps2_cover_url(p)
            } else {
                known_nintendo_cover_url(plat, &fname_lc, &title.to_lowercase())
            };
            let id = format!("emu:{}:{}:{}", plat, drive_id, fname.to_lowercase());
            games.push(Game {
                id,
                title,
                source: "emulator".to_string(),
                platform: plat.to_string(),
                drive_id: drive_id.clone(),
                install_path: p.parent().map(|d| d.to_string_lossy().to_string()),
                executable_path: Some(canonical),
                cover_url,
                size_bytes: size,
                use_nvidia_offload: true,
                use_gamemode: true,
                ..Default::default()
            });
        }
    }

    // 4. PS3 folder-format games (`<game>/PS3_GAME`) on mounted external drives
    for d in drives {
        if !d.is_online || !d.is_mounted || d.is_internal {
            continue;
        }
        let Some(ref mp) = d.current_mount_point else {
            continue;
        };
        let mp_path = PathBuf::from(mp);
        for candidate in ["PS3/Jogos ps3", "PS3/GAMES", "PS3"] {
            let ps3_root = mp_path.join(candidate);
            let Ok(entries) = fs::read_dir(&ps3_root) else {
                continue;
            };
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_dir() || !p.join("PS3_GAME").is_dir() {
                    continue;
                }
                let canonical = p.to_string_lossy().to_string();
                if !seen_paths.insert(canonical.clone()) {
                    continue;
                }
                let dir_name = entry.file_name().to_string_lossy().to_string();
                let size = dir_size_bytes(&p);
                let id = format!("emu:ps3:{}:{}", d.id, dir_name.to_lowercase());
                let title = clean_folder_title(&dir_name);
                let cover_url = extract_ps3_serial(&p).map(|s| ps3_cover_url(&s));
                games.push(Game {
                    id,
                    title,
                    source: "emulator".to_string(),
                    platform: "ps3".to_string(),
                    drive_id: d.id.clone(),
                    install_path: Some(canonical.clone()),
                    executable_path: Some(canonical),
                    cover_url,
                    size_bytes: size,
                    use_nvidia_offload: true,
                    use_gamemode: true,
                    ..Default::default()
                });
            }
        }
    }

    for emu in &mut emulators {
        emu.game_count = games.iter().filter(|g| g.platform == emu.platform).count();
    }

    EmulatorScanResult { games, emulators }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_rom_titles() {
        assert_eq!(
            clean_rom_title("Super Mario Odyssey [0100000000010000][v0](eShop).nsp"),
            "Super Mario Odyssey"
        );
        assert_eq!(
            clean_rom_title("Guitar Hero III - Legends of Rock (USA)"),
            "Guitar Hero III - Legends of Rock"
        );
    }

    #[test]
    fn cleans_folder_titles_preserving_dots() {
        assert_eq!(
            clean_folder_title("Mortal Kombat vs. DC Universe (Europe) (EnFrDeEsIt)"),
            "Mortal Kombat vs. DC Universe"
        );
        assert_eq!(clean_folder_title("Skate. (Europe) (EnFrDeEsIt)"), "Skate.");
        assert_eq!(
            clean_folder_title("Ultimate Marvel vs. Capcom 3 (Europe) (EnJaFrDeEsIt)"),
            "Ultimate Marvel vs. Capcom 3"
        );
    }

    #[test]
    fn detects_switch_update_title_id() {
        assert!(is_switch_update_title_id("mario kart 8 deluxe [0100152000022800][v983040].nsp"));
        assert!(!is_switch_update_title_id("mario kart 8 deluxe [0100152000022000][v0].xci"));
    }

    #[test]
    fn classifies_rom_extensions() {
        assert_eq!(is_rom_file(Path::new("/a/b/Game.nsp")), Some("switch"));
        assert_eq!(is_rom_file(Path::new("/a/Wii U/Jogos/BotW.wux")), Some("wiiu"));
        assert_eq!(
            is_rom_file(Path::new("/run/media/u/SSD/PS2/Jogos/NFS.iso")),
            Some("ps2")
        );
        assert_eq!(is_rom_file(Path::new("/home/u/Downloads/fedora.iso")), None);
    }

    #[test]
    fn builds_ps3_and_nintendo_cover_urls() {
        assert_eq!(
            ps3_cover_url("BLUS30074"),
            "https://art.gametdb.com/ps3/coverHQ/US/BLUS30074.jpg"
        );
        assert_eq!(
            ps3_cover_url("BLES00125"),
            "https://art.gametdb.com/ps3/coverHQ/EN/BLES00125.jpg"
        );
        assert_eq!(
            ps3_cover_url("BCES01010"),
            "https://art.gametdb.com/ps3/cover/EN/BCES01010.jpg"
        );
        assert_eq!(
            known_nintendo_cover_url("switch", "mario kart 8 deluxe [0100152000022000].xci", "mario kart 8 deluxe"),
            Some("https://art.gametdb.com/switch/coverHQ/US/AABPA.jpg".into())
        );
        assert_eq!(
            known_nintendo_cover_url("wiiu", "botw.wux", "legend of zelda, the - breath of the wild"),
            Some("https://art.gametdb.com/wiiu/coverHQ/US/ALZE01.jpg".into())
        );
    }
}
