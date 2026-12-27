pub mod emulators;
pub mod heroic;
pub mod hydra;
pub mod steam;

use crate::db::Database;
use crate::features::diagnostics::compute_diagnostics;
use crate::hardware::drives::{
    drive_from_live_partition, list_live_partitions, make_ghost_drive, update_stable_symlink,
};
use crate::models::{AppStateSnapshot, Drive, Game};
use crate::scanners::emulators::{clean_rom_title, scan_emulators};
use crate::scanners::heroic::scan_heroic;
use crate::scanners::hydra::scan_hydra;
use crate::scanners::steam::{is_steam_running, list_proton_versions, scan_steam};
use chrono::Utc;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Full library + hardware reconciliation scan.
/// Merges live partitions with persisted ghost drives, unifies Steam + Heroic + Hydra + Shortcuts + Emulators,
/// and computes live diagnostics WITHOUT mutating any user launcher files.
pub fn run_full_scan(db: &Database) -> AppStateSnapshot {
    let ignored: HashSet<String> = db.load_ignored_drives().into_iter().collect();
    let is_ignored = |id: &str, label: Option<&str>| -> bool {
        ignored.contains(&id.to_lowercase())
            || label
                .map(|l| ignored.contains(&l.to_lowercase()))
                .unwrap_or(false)
    };

    // 1. Load saved drive preferences
    let mut drives_map: HashMap<String, Drive> = db
        .load_drives()
        .unwrap_or_default()
        .into_iter()
        .filter(|d| !is_ignored(&d.id, d.label.as_deref()))
        .map(|mut d| {
            d.is_online = false;
            d.is_mounted = false;
            d.current_mount_point = None;
            d.block_device = None;
            d.parent_device = None;
            d.usb_speed_mbps = None;
            d.temperature_c = None;
            (d.id.clone(), d)
        })
        .collect();

    // 2. Overlay live hardware partitions
    let live_parts = list_live_partitions();
    let mut bay_counter = drives_map.values().filter(|d| !d.is_internal).count() + 1;

    for part in &live_parts {
        // Skip internal Windows NTFS partition from cluttering the dock unless it holds games later
        let mut fresh = drive_from_live_partition(part, bay_counter);
        if is_ignored(&fresh.id, fresh.label.as_deref()) {
            continue;
        }
        let id = fresh.id.clone();

        if let Some(existing) = drives_map.get_mut(&id) {
            existing.uuid = fresh.uuid.or(existing.uuid.clone());
            existing.serial = fresh.serial.or(existing.serial.clone());
            existing.label = fresh.label.or(existing.label.clone());
            existing.drive_type = existing
                .drive_type_override
                .clone()
                .unwrap_or(fresh.drive_type);
            existing.filesystem = fresh.filesystem;
            existing.total_bytes = fresh.total_bytes;
            existing.used_bytes = fresh.used_bytes;
            existing.is_internal = fresh.is_internal;
            existing.is_online = true;
            existing.is_mounted = fresh.is_mounted;
            existing.block_device = fresh.block_device;
            existing.parent_device = fresh.parent_device;
            existing.current_mount_point = fresh.current_mount_point.clone();
            existing.last_mount_point = fresh.current_mount_point.clone().or(existing.last_mount_point.clone());
            existing.last_seen_at = Some(Utc::now().to_rfc3339());
            existing.usb_speed_mbps = fresh.usb_speed_mbps;
            existing.temperature_c = fresh.temperature_c;
            existing.model = fresh.model;
            existing.stable_symlink = fresh.stable_symlink;
            if let Some(ref mp) = existing.current_mount_point {
                let _ = update_stable_symlink(&id, mp);
            }
        } else if let Some(old_key) = fresh.label.as_deref().and_then(|lbl| {
            let target = format!("label:{}", lbl).to_lowercase();
            drives_map
                .keys()
                .find(|k| k.to_lowercase() == target)
                .cloned()
        }) {
            if let Some(old_drive) = drives_map.remove(&old_key) {
                fresh.nickname = old_drive.nickname;
                fresh.color = old_drive.color;
                fresh.bay_code = old_drive.bay_code;
                fresh.drive_type_override = old_drive.drive_type_override.clone();
                if let Some(ref ov) = old_drive.drive_type_override {
                    fresh.drive_type = ov.clone();
                }
                fresh.is_hidden = old_drive.is_hidden;
                fresh.auto_mount = old_drive.auto_mount;
                fresh.custom_scan_paths = old_drive.custom_scan_paths;
                if let Some(ref mp) = fresh.current_mount_point {
                    let _ = update_stable_symlink(&id, mp);
                }
                let _ = db.migrate_drive_id(&old_key, &id);
            }
            drives_map.insert(id, fresh);
        } else if let Some(old_key) = fresh.serial.as_deref().filter(|s| !s.is_empty()).and_then(|ser| {
            drives_map
                .values()
                .find(|d| !d.is_internal && !d.is_online && d.serial.as_deref() == Some(ser))
                .map(|d| d.id.clone())
        }) {
            // Same physical hardware reformatted with a new UUID: preserve bay/prefs and migrate ID
            if let Some(old_drive) = drives_map.remove(&old_key) {
                if fresh.label.is_none() {
                    fresh.nickname = old_drive.nickname;
                }
                fresh.color = old_drive.color;
                fresh.bay_code = old_drive.bay_code;
                fresh.drive_type_override = old_drive.drive_type_override.clone();
                if let Some(ref ov) = old_drive.drive_type_override {
                    fresh.drive_type = ov.clone();
                }
                fresh.is_hidden = old_drive.is_hidden;
                fresh.auto_mount = old_drive.auto_mount;
                fresh.custom_scan_paths = old_drive.custom_scan_paths;
                if let Some(ref mp) = fresh.current_mount_point {
                    let _ = update_stable_symlink(&id, mp);
                }
                let _ = db.migrate_drive_id(&old_key, &id);
            }
            drives_map.insert(id, fresh);
        } else {
            if !fresh.is_internal {
                let prefix = if fresh.bay_code.starts_with("EMU-") {
                    "EMU"
                } else {
                    "BAY"
                };
                let mut n = 1usize;
                loop {
                    let candidate = format!("{}-{:02}", prefix, n);
                    if !drives_map.values().any(|d| d.bay_code == candidate) {
                        fresh.bay_code = candidate;
                        break;
                    }
                    n += 1;
                }
                bay_counter += 1;
            }
            drives_map.insert(id, fresh);
        }
    }

    // Build label:<label> -> canonical UUID map so shortcuts/scanners never split a live drive
    let label_to_drive_id: HashMap<String, String> = drives_map
        .values()
        .filter_map(|d| {
            d.label
                .as_deref()
                .map(|l| (format!("label:{}", l).to_lowercase(), d.id.clone()))
        })
        .collect();
    let normalize_drive_id = |raw: &str| -> String {
        label_to_drive_id
            .get(&raw.to_lowercase())
            .cloned()
            .unwrap_or_else(|| raw.to_string())
    };

    // 3. Run all game scanners
    let steam_res = scan_steam(db);
    let heroic_res = scan_heroic();
    let hydra_res = scan_hydra();

    // Register ghost drives discovered from launcher configs/shortcuts
    let mut all_ghost_refs = Vec::new();
    all_ghost_refs.extend(steam_res.discovered_ghost_drives.clone());
    all_ghost_refs.extend(heroic_res.discovered_ghost_drives.clone());
    all_ghost_refs.extend(hydra_res.discovered_ghost_drives.clone());

    for (gid, sample_path) in all_ghost_refs {
        let gid = normalize_drive_id(&gid);
        if is_ignored(&gid, gid.strip_prefix("label:")) {
            continue;
        }
        if !drives_map.contains_key(&gid) {
            let g = make_ghost_drive(&gid, Some(&sample_path), bay_counter);
            bay_counter += 1;
            drives_map.insert(gid, g);
        }
    }

    // Persist drives
    for d in drives_map.values() {
        let _ = db.upsert_drive(d);
    }

    // Scan emulators now that drives_map is populated
    let drives_vec_for_emu: Vec<Drive> = drives_map.values().cloned().collect();
    let mut emu_res = scan_emulators(&drives_vec_for_emu);

    // 4. Merge & deduplicate games
    let mut games_map: HashMap<String, Game> = HashMap::new();

    // Purge legacy emulator IDs lacking drive_id so external ROMs never merge into internal copies
    let _ = db.prune_old_format_emulator_games();

    // Preload previously saved games so offline custom/unmounted metadata is never lost
    for g in db.load_games().unwrap_or_default() {
        if g.drive_id.starts_with("label:") && normalize_drive_id(&g.drive_id) != g.drive_id {
            let _ = db.delete_game(&g.id);
            continue;
        }
        let drive_live = drives_map
            .get(&g.drive_id)
            .map(|d| d.is_online && (d.is_mounted || d.is_internal))
            .unwrap_or(false);
        if g.source == "emulator" && drive_live {
            let exists = g
                .executable_path
                .as_deref()
                .or(g.install_path.as_deref())
                .map(|p| Path::new(p).exists())
                .unwrap_or(false);
            if !exists {
                let _ = db.delete_game(&g.id);
                continue;
            }
        }
        games_map.insert(g.id.clone(), g);
    }

    for mut g in steam_res.games {
        g.drive_id = normalize_drive_id(&g.drive_id);
        games_map.insert(g.id.clone(), g);
    }
    for mut g in heroic_res.games {
        g.drive_id = normalize_drive_id(&g.drive_id);
        games_map.insert(g.id.clone(), g);
    }
    for mut g in hydra_res.games {
        g.drive_id = normalize_drive_id(&g.drive_id);
        games_map.insert(g.id.clone(), g);
    }
    for mut g in emu_res.games {
        g.drive_id = normalize_drive_id(&g.drive_id);
        games_map.insert(g.id.clone(), g);
    }

    // 5. Reconcile Steam shortcuts with Heroic / Hydra / Emulator games (and add unmatched ones)
    for sc in &steam_res.shortcuts {
        // Ignore bare emulator entry "Ryujinx" itself
        if sc.app_name.eq_ignore_ascii_case("ryujinx") {
            continue;
        }

        // Case A: Heroic shortcut
        if let (Some(ref h_app), Some(ref h_runner)) = (&sc.heroic_app_name, &sc.heroic_runner) {
            let key_prefix = match h_runner.as_str() {
                "legendary" => "heroic:epic:",
                "gog" => "heroic:gog:",
                "nile" => "heroic:nile:",
                _ => "heroic:",
            };
            let target_id = format!("{}{}", key_prefix, h_app);
            if let Some(g) = games_map.get_mut(&target_id) {
                g.steam_shortcut_appid = Some(sc.appid);
                g.synced_to_steam = true;
                if sc.local_cover.is_some() {
                    g.local_cover_path = sc.local_cover.clone();
                }
                if sc.local_hero.is_some() {
                    g.local_hero_path = sc.local_hero.clone();
                }
                if sc.local_logo.is_some() {
                    g.logo_url = sc.local_logo.clone().or(g.logo_url.clone());
                }
                continue;
            }
        }

        // Case B: Switch / Ryujinx ROM shortcut
        let sc_drive_id = normalize_drive_id(&sc.drive_id);
        if let Some(ref rom_path) = sc.ryujinx_rom_path {
            let fname = Path::new(rom_path)
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| sc.app_name.clone());
            let emu_id = format!("emu:switch:{}:{}", sc_drive_id, fname.to_lowercase());
            if let Some(g) = games_map.get_mut(&emu_id) {
                g.steam_shortcut_appid = Some(sc.appid);
                g.synced_to_steam = true;
                g.local_cover_path = sc.local_cover.clone().or(g.local_cover_path.clone());
                g.local_hero_path = sc.local_hero.clone().or(g.local_hero_path.clone());
                if sc.stale_mount_path.is_some() {
                    g.stale_mount_path = sc.stale_mount_path.clone();
                }
            } else {
                games_map.insert(
                    emu_id.clone(),
                    Game {
                        id: emu_id,
                        title: clean_rom_title(&fname),
                        source: "emulator".to_string(),
                        platform: "switch".to_string(),
                        drive_id: sc_drive_id.clone(),
                        install_path: Path::new(rom_path)
                            .parent()
                            .map(|p| p.to_string_lossy().to_string()),
                        executable_path: Some(rom_path.clone()),
                        steam_shortcut_appid: Some(sc.appid),
                        synced_to_steam: true,
                        local_cover_path: sc.local_cover.clone(),
                        local_hero_path: sc.local_hero.clone(),
                        logo_url: sc.local_logo.clone(),
                        stale_mount_path: sc.stale_mount_path.clone(),
                        use_nvidia_offload: true,
                        use_gamemode: true,
                        ..Default::default()
                    },
                );
            }
            continue;
        }

        // Case C: Non-Steam PC executable shortcut — link to existing Heroic/Hydra game by normalized title/path if possible
        let sc_title_lc = sc.app_name.to_lowercase();
        let matched_id = games_map.values().find_map(|g| {
            let g_lc = g.title.to_lowercase();
            if g.source == "heroic_gog" && sc_title_lc.contains("witcher 3") && g_lc.contains("witcher 3") {
                return Some(g.id.clone());
            }
            if g.source == "hydra" && (g_lc == sc_title_lc || sc_title_lc.contains(&g_lc) || g_lc.contains(&sc_title_lc)) {
                return Some(g.id.clone());
            }
            None
        });

        if let Some(mid) = matched_id {
            if let Some(g) = games_map.get_mut(&mid) {
                g.steam_shortcut_appid = Some(sc.appid);
                g.synced_to_steam = true;
                g.local_cover_path = sc.local_cover.clone().or(g.local_cover_path.clone());
                g.local_hero_path = sc.local_hero.clone().or(g.local_hero_path.clone());
                if sc.stale_mount_path.is_some() {
                    g.stale_mount_path = sc.stale_mount_path.clone();
                }
                if !sc.exe.is_empty() && g.executable_path.is_none() {
                    g.executable_path = Some(sc.exe.trim_matches('"').to_string());
                }
            }
        } else {
            let id = format!("shortcut:{}", sc.appid);
            let cover_url = if sc.app_name.to_lowercase().contains("cyberpunk 2077") {
                Some("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/1091500/library_600x900_2x.jpg".into())
            } else {
                None
            };
            games_map.insert(
                id.clone(),
                Game {
                    id,
                    title: sc.app_name.clone(),
                    source: "steam_shortcut".to_string(),
                    platform: "pc".to_string(),
                    drive_id: sc_drive_id.clone(),
                    install_path: Some(sc.start_dir.trim_matches('"').to_string()),
                    executable_path: Some(sc.exe.trim_matches('"').to_string()),
                    launch_options: Some(sc.launch_options.clone()),
                    steam_shortcut_appid: Some(sc.appid),
                    synced_to_steam: true,
                    cover_url,
                    local_cover_path: sc.local_cover.clone(),
                    local_hero_path: sc.local_hero.clone(),
                    logo_url: sc.local_logo.clone(),
                    tags: sc.tags.clone(),
                    stale_mount_path: sc.stale_mount_path.clone(),
                    use_nvidia_offload: true,
                    use_gamemode: true,
                    ..Default::default()
                },
            );
        }
    }

    // Persist games
    for g in games_map.values() {
        let _ = db.upsert_game(g);
    }

    // Re-read persisted games so user preferences (favorites, proton, toggles) are strictly preserved
    let mut final_games = db.load_games().unwrap_or_default();

    // Hydrate live drive status onto games & count games per drive
    let mut counts: HashMap<String, usize> = HashMap::new();
    for g in &mut final_games {
        // Carry over ephemeral fields computed during this scan
        if let Some(scanned) = games_map.get(&g.id) {
            g.synced_to_steam = scanned.synced_to_steam || g.steam_shortcut_appid.is_some();
            g.stale_mount_path = scanned.stale_mount_path.clone();
            if g.local_cover_path.is_none() {
                g.local_cover_path = scanned.local_cover_path.clone();
            }
            if g.local_hero_path.is_none() {
                g.local_hero_path = scanned.local_hero_path.clone();
            }
        }
        *counts.entry(g.drive_id.clone()).or_insert(0) += 1;
        if g.drive_id == "homelab:nas" {
            g.is_online = false;
            g.drive_nickname = Some("NAS-01 • Cold Storage".into());
            g.drive_color = Some("#06B6D4".into());
            g.drive_bay_code = Some("NAS-01".into());
            g.drive_type = Some("nas".into());
        } else if let Some(d) = drives_map.get(&g.drive_id) {
            g.is_online = d.is_online && (d.is_mounted || d.is_internal);
            g.drive_nickname = Some(d.nickname.clone());
            g.drive_color = Some(d.color.clone());
            g.drive_bay_code = Some(d.bay_code.clone());
            g.drive_type = Some(d.drive_type.clone());
        }
    }

    let mut final_drives: Vec<Drive> = drives_map
        .into_values()
        .map(|mut d| {
            d.game_count = *counts.get(&d.id).unwrap_or(&0);
            d
        })
        .filter(|d| !d.is_hidden)
        .collect();

    // Keep Dock clean: show internal Fedora drive, any drive with games,
    // and online non-vfat drives (hide offline 0-game USB sticks like Windows installers).
    final_drives.retain(|d| {
        d.is_internal
            || d.game_count > 0
            || (d.is_online && d.drive_type != "usb")
    });

    final_drives.sort_by(|a, b| {
        b.is_online
            .cmp(&a.is_online)
            .then_with(|| a.is_internal.cmp(&b.is_internal))
            .then_with(|| b.game_count.cmp(&a.game_count))
            .then_with(|| a.bay_code.cmp(&b.bay_code))
    });

    // Update emulator counts after shortcut merge
    for emu in &mut emu_res.emulators {
        emu.game_count = final_games.iter().filter(|g| g.platform == emu.platform).count();
    }

    // Compute diagnostics
    let diagnostics = compute_diagnostics(&final_drives, &final_games, &steam_res.shortcuts);

    AppStateSnapshot {
        drives: final_drives,
        games: final_games,
        diagnostics,
        proton_versions: list_proton_versions(),
        emulators: emu_res.emulators,
        steam_running: is_steam_running(),
        last_scan_at: Utc::now().to_rfc3339(),
    }
}
