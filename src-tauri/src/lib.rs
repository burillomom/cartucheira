pub mod db;
pub mod features;
pub mod hardware;
pub mod models;
pub mod scanners;

use crate::db::Database;
use crate::features::diagnostics::apply_diagnostic_fix;
use crate::features::homelab::{
    ack_remote_queue, archive_game_to_homelab, check_homelab_health, delete_cold_archive,
    delete_save_snapshot, fetch_remote_queue, get_homelab_config, list_cold_archives,
    list_save_snapshots, push_catalog_to_homelab, restore_game_from_homelab,
    restore_save_snapshot, save_homelab_config, upload_save_snapshot,
};
use crate::features::kde_tray::spawn_kde_tray;
use crate::features::krunner::spawn_krunner_service;
use crate::features::launcher::launch_game as do_launch_game;
use crate::features::mover::move_game_between_drives;
use crate::features::saves::{
    get_save_vault_status, run_local_backup, sync_to_homelab, test_homelab_connection,
};
use crate::features::storage_xray::{build_storage_xray, clean_shader_cache, open_in_dolphin};
use crate::features::trip_planner::compute_trip_plan;
use crate::hardware::drives::{mount_drive, run_quick_benchmark, safe_eject_drive};
use crate::hardware::watcher::spawn_udisks_watcher;
use crate::models::{
    AppStateSnapshot, ColdArchive, ColdStorageReport, DriveUpdateRequest, EjectResult,
    GameUpdateRequest, HomelabServerConfig, HomelabServerHealth, HomelabTestResult, LaunchResult,
    RemoteQueueItem, SaveSnapshot, SaveVaultStatus, SnapshotUploadResult, SteamSyncResult,
    StorageXRayReport, TripPlanResult,
};
use crate::scanners::run_full_scan;
use crate::scanners::steam::sync_games_to_steam;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, State};

pub struct AppState {
    pub db: Arc<Database>,
    pub snapshot: Mutex<Option<AppStateSnapshot>>,
}

fn refresh_snapshot(state: &AppState) -> AppStateSnapshot {
    let snap = run_full_scan(&state.db);
    *state.snapshot.lock().unwrap() = Some(snap.clone());
    snap
}

#[tauri::command]
async fn get_app_state(state: State<'_, AppState>) -> Result<AppStateSnapshot, String> {
    let db = state.db.clone();
    let snap = tauri::async_runtime::spawn_blocking(move || run_full_scan(&db))
        .await
        .map_err(|e| e.to_string())?;
    *state.snapshot.lock().unwrap() = Some(snap.clone());
    Ok(snap)
}

#[tauri::command]
async fn update_drive(state: State<'_, AppState>, req: DriveUpdateRequest) -> Result<AppStateSnapshot, String> {
    state
        .db
        .update_drive_preferences(
            &req.id,
            &req.nickname,
            &req.color,
            &req.bay_code,
            req.drive_type_override.as_deref(),
            req.auto_mount,
            req.is_hidden,
            &req.custom_scan_paths,
        )
        .map_err(|e| e.to_string())?;
    Ok(refresh_snapshot(&state))
}

#[tauri::command]
async fn update_game(state: State<'_, AppState>, req: GameUpdateRequest) -> Result<AppStateSnapshot, String> {
    state
        .db
        .update_game_preferences(
            &req.id,
            req.proton_version.as_deref(),
            req.use_nvidia_offload,
            req.use_gamemode,
            req.use_mangohud,
            req.use_gamescope,
            req.is_favorite,
            req.launch_options.as_deref(),
        )
        .map_err(|e| e.to_string())?;
    Ok(refresh_snapshot(&state))
}

#[tauri::command]
async fn cmd_mount_drive(state: State<'_, AppState>, drive_id: String) -> Result<String, String> {
    let snap = state.snapshot.lock().unwrap().clone();
    let target = snap
        .and_then(|s| s.drives.into_iter().find(|d| d.id == drive_id))
        .and_then(|d| d.block_device.or(d.uuid))
        .unwrap_or(drive_id);
    mount_drive(&target).map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_eject_drive(
    state: State<'_, AppState>,
    drive_id: String,
    force_kill_wine: bool,
) -> Result<EjectResult, String> {
    let snap = state
        .snapshot
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "Estado não carregado".to_string())?;
    let drive = snap
        .drives
        .into_iter()
        .find(|d| d.id == drive_id)
        .ok_or_else(|| "SSD não encontrado".to_string())?;
    let block = drive
        .block_device
        .ok_or_else(|| "Dispositivo de bloco indisponível".to_string())?;
    Ok(safe_eject_drive(
        drive.current_mount_point.as_deref(),
        &block,
        drive.parent_device.as_deref(),
        force_kill_wine,
    ))
}

#[tauri::command]
async fn cmd_benchmark_drive(state: State<'_, AppState>, drive_id: String) -> Result<f64, String> {
    let snap = state
        .snapshot
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "Estado não carregado".to_string())?;
    let drive = snap
        .drives
        .into_iter()
        .find(|d| d.id == drive_id)
        .ok_or_else(|| "SSD não encontrado".to_string())?;
    let mp = drive
        .current_mount_point
        .ok_or_else(|| "SSD não está montado".to_string())?;
    let db = state.db.clone();
    let mbps = tauri::async_runtime::spawn_blocking(move || run_quick_benchmark(&mp))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    let _ = db.set_drive_benchmark(&drive_id, mbps);
    Ok(mbps)
}

#[tauri::command]
async fn cmd_launch_game(
    state: State<'_, AppState>,
    game_id: String,
    prefer_steam_console: bool,
) -> Result<LaunchResult, String> {
    let snap = refresh_snapshot(&state);
    let game = snap
        .games
        .iter()
        .find(|g| g.id == game_id)
        .ok_or_else(|| "Jogo não encontrado".to_string())?;
    let drive = snap.drives.iter().find(|d| d.id == game.drive_id);
    Ok(do_launch_game(game, drive, prefer_steam_console, Some(state.db.clone())))
}

#[tauri::command]
async fn cmd_get_homelab_config(state: State<'_, AppState>) -> Result<HomelabServerConfig, String> {
    Ok(get_homelab_config(&state.db))
}

#[tauri::command]
async fn cmd_save_homelab_config(
    state: State<'_, AppState>,
    config: HomelabServerConfig,
) -> Result<(), String> {
    save_homelab_config(&state.db, &config).map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_check_homelab_health(state: State<'_, AppState>) -> Result<HomelabServerHealth, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || check_homelab_health(&db))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_push_catalog_homelab(state: State<'_, AppState>) -> Result<String, String> {
    let snap = state
        .snapshot
        .lock()
        .unwrap()
        .clone()
        .unwrap_or_else(|| refresh_snapshot(&state));
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || push_catalog_to_homelab(&db, &snap))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_list_save_snapshots(
    state: State<'_, AppState>,
    game_id: Option<String>,
) -> Result<Vec<SaveSnapshot>, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || list_save_snapshots(&db, game_id.as_deref()))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_upload_save_snapshot(
    state: State<'_, AppState>,
    game_id: String,
    game_title: String,
    source: String,
    note: String,
) -> Result<SnapshotUploadResult, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        upload_save_snapshot(&db, &game_id, &game_title, &source, &note)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_restore_save_snapshot(
    state: State<'_, AppState>,
    snapshot_id: String,
    source: String,
) -> Result<String, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || restore_save_snapshot(&db, &snapshot_id, &source))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_delete_save_snapshot(
    state: State<'_, AppState>,
    snapshot_id: String,
) -> Result<(), String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || delete_save_snapshot(&db, &snapshot_id))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_list_cold_archives(state: State<'_, AppState>) -> Result<ColdStorageReport, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || list_cold_archives(&db))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_archive_game_homelab(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
    delete_local: bool,
) -> Result<ColdArchive, String> {
    let snap = refresh_snapshot(&state);
    let game = snap
        .games
        .into_iter()
        .find(|g| g.id == game_id)
        .ok_or_else(|| "Jogo não encontrado".to_string())?;
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        archive_game_to_homelab(app, db, game, delete_local)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_restore_game_homelab(
    app: AppHandle,
    state: State<'_, AppState>,
    archive_id: String,
    target_drive_id: String,
) -> Result<String, String> {
    let snap = refresh_snapshot(&state);
    let drive = snap
        .drives
        .into_iter()
        .find(|d| d.id == target_drive_id)
        .ok_or_else(|| "SSD de destino não encontrado".to_string())?;
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        restore_game_from_homelab(app, db, &archive_id, drive)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_delete_cold_archive(
    state: State<'_, AppState>,
    archive_id: String,
) -> Result<(), String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || delete_cold_archive(&db, &archive_id))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_fetch_remote_queue(state: State<'_, AppState>) -> Result<Vec<RemoteQueueItem>, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || fetch_remote_queue(&db))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_ack_remote_queue(
    state: State<'_, AppState>,
    id: String,
    status: String,
    result_message: Option<String>,
) -> Result<(), String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        ack_remote_queue(&db, &id, &status, result_message.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_apply_diagnostic_fix(
    state: State<'_, AppState>,
    fix_action: String,
) -> Result<(String, AppStateSnapshot), String> {
    let msg = apply_diagnostic_fix(&fix_action).map_err(|e| e.to_string())?;
    let snap = refresh_snapshot(&state);
    Ok((msg, snap))
}

#[tauri::command]
async fn cmd_get_storage_xray(state: State<'_, AppState>) -> Result<StorageXRayReport, String> {
    let snap = state
        .snapshot
        .lock()
        .unwrap()
        .clone()
        .unwrap_or_else(|| refresh_snapshot(&state));
    let internal = snap.drives.iter().find(|d| d.is_internal);
    let total = internal.map(|d| d.total_bytes).unwrap_or(0);
    let used = internal.map(|d| d.used_bytes).unwrap_or(0);
    let games = snap.games.clone();
    tauri::async_runtime::spawn_blocking(move || build_storage_xray(&games, total, used))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_clean_shader_cache(path: String) -> Result<String, String> {
    clean_shader_cache(&path).map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_open_in_dolphin(path: String) -> Result<(), String> {
    open_in_dolphin(&path).map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_move_game(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
    target_drive_id: String,
    delete_source: bool,
) -> Result<String, String> {
    let snap = refresh_snapshot(&state);
    let game = snap
        .games
        .into_iter()
        .find(|g| g.id == game_id)
        .ok_or_else(|| "Jogo não encontrado".to_string())?;
    let target = snap
        .drives
        .into_iter()
        .find(|d| d.id == target_drive_id)
        .ok_or_else(|| "SSD de destino não encontrado".to_string())?;
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        move_game_between_drives(app, db, game, target, delete_source)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_sync_to_steam(
    state: State<'_, AppState>,
    game_ids: Vec<String>,
    add_cartridgebay: bool,
    tag_by_drive: bool,
    use_gate: Option<bool>,
) -> Result<SteamSyncResult, String> {
    let snap = state
        .snapshot
        .lock()
        .unwrap()
        .clone()
        .unwrap_or_else(|| refresh_snapshot(&state));
    let selected: Vec<_> = snap
        .games
        .into_iter()
        .filter(|g| game_ids.contains(&g.id))
        .collect();
    sync_games_to_steam(
        &selected,
        add_cartridgebay,
        tag_by_drive,
        use_gate.unwrap_or(true),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_get_save_status(state: State<'_, AppState>) -> Result<SaveVaultStatus, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || get_save_vault_status(&db))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_save_settings(
    state: State<'_, AppState>,
    settings: HashMap<String, String>,
) -> Result<(), String> {
    for (k, v) in settings {
        state.db.set_setting(&k, &v).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
async fn cmd_run_local_backup(state: State<'_, AppState>) -> Result<String, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || run_local_backup(&db))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_test_homelab(
    mode: String,
    nas_path: String,
    ssh_target: String,
) -> Result<HomelabTestResult, String> {
    tauri::async_runtime::spawn_blocking(move || test_homelab_connection(&mode, &nas_path, &ssh_target))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_sync_homelab(state: State<'_, AppState>) -> Result<HomelabTestResult, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || sync_to_homelab(&db))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_compute_trip_plan(
    state: State<'_, AppState>,
    game_ids: Vec<String>,
) -> Result<TripPlanResult, String> {
    let snap = state
        .snapshot
        .lock()
        .unwrap()
        .clone()
        .unwrap_or_else(|| refresh_snapshot(&state));
    Ok(compute_trip_plan(&game_ids, &snap.games, &snap.drives))
}

#[tauri::command]
async fn cmd_open_steam_bigpicture() -> Result<(), String> {
    let mut cmd = std::process::Command::new("steam");
    crate::scanners::steam::apply_nvidia_env(&mut cmd);
    cmd.arg("-bigpicture")
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
async fn cmd_apply_steam_nvidia_profile(
    state: State<'_, AppState>,
) -> Result<SteamSyncResult, String> {
    let snap = state
        .snapshot
        .lock()
        .unwrap()
        .clone()
        .unwrap_or_else(|| refresh_snapshot(&state));
    crate::scanners::steam::apply_nvidia_profile_to_steam(&snap.games)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cmd_open_url(url: String) -> Result<(), String> {
    std::process::Command::new("xdg-open")
        .arg(&url)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
async fn cmd_toggle_fullscreen(app: AppHandle) -> Result<bool, String> {
    if let Some(w) = app.get_webview_window("main") {
        let cur = w.is_fullscreen().unwrap_or(false);
        let _ = w.set_fullscreen(!cur);
        return Ok(!cur);
    }
    Ok(false)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let db = Arc::new(Database::open_default().expect("Failed to initialize Cartucheira SQLite DB"));

    tauri::Builder::default()
        .manage(AppState {
            db: db.clone(),
            snapshot: Mutex::new(None),
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            spawn_udisks_watcher(handle.clone(), db.clone());
            spawn_kde_tray(handle);
            spawn_krunner_service(db.clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_app_state,
            update_drive,
            update_game,
            cmd_mount_drive,
            cmd_eject_drive,
            cmd_benchmark_drive,
            cmd_launch_game,
            cmd_apply_diagnostic_fix,
            cmd_get_storage_xray,
            cmd_clean_shader_cache,
            cmd_open_in_dolphin,
            cmd_move_game,
            cmd_sync_to_steam,
            cmd_get_save_status,
            cmd_save_settings,
            cmd_run_local_backup,
            cmd_test_homelab,
            cmd_sync_homelab,
            cmd_compute_trip_plan,
            cmd_open_steam_bigpicture,
            cmd_apply_steam_nvidia_profile,
            cmd_open_url,
            cmd_toggle_fullscreen,
            cmd_get_homelab_config,
            cmd_save_homelab_config,
            cmd_check_homelab_health,
            cmd_push_catalog_homelab,
            cmd_list_save_snapshots,
            cmd_upload_save_snapshot,
            cmd_restore_save_snapshot,
            cmd_delete_save_snapshot,
            cmd_list_cold_archives,
            cmd_archive_game_homelab,
            cmd_restore_game_homelab,
            cmd_delete_cold_archive,
            cmd_fetch_remote_queue,
            cmd_ack_remote_queue,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Cartucheira");
}
