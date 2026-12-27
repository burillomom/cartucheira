use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Drive {
    pub id: String,
    pub uuid: Option<String>,
    pub serial: Option<String>,
    pub label: Option<String>,
    pub nickname: String,
    pub color: String,
    pub bay_code: String,
    pub drive_type: String, // "internal" | "nvme" | "sata" | "usb"
    pub drive_type_override: Option<String>,
    pub filesystem: Option<String>,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub is_internal: bool,
    pub is_hidden: bool,
    pub auto_mount: bool,
    pub custom_scan_paths: Vec<String>,
    pub last_mount_point: Option<String>,
    pub last_seen_at: Option<String>,
    pub bench_read_mbps: Option<f64>,
    // Live ephemeral fields (not persisted in SQLite)
    #[serde(default)]
    pub is_online: bool,
    #[serde(default)]
    pub is_mounted: bool,
    #[serde(default)]
    pub block_device: Option<String>,
    #[serde(default)]
    pub parent_device: Option<String>,
    #[serde(default)]
    pub current_mount_point: Option<String>,
    #[serde(default)]
    pub usb_speed_mbps: Option<u32>,
    #[serde(default)]
    pub temperature_c: Option<f64>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub game_count: usize,
    #[serde(default)]
    pub stable_symlink: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Game {
    pub id: String,
    pub title: String,
    pub source: String, // "steam" | "heroic_epic" | "heroic_gog" | "heroic_amazon" | "hydra" | "steam_shortcut" | "emulator" | "custom"
    pub platform: String, // "pc" | "switch" | "3ds" | "ps2" | "gc" | "wii" | "psp" | "ps1" | "gba" | "snes" | "n64" | ...
    pub drive_id: String,
    pub install_path: Option<String>,
    pub executable_path: Option<String>,
    pub launch_command: Option<String>,
    pub launch_options: Option<String>,
    pub steam_appid: Option<u32>,
    pub steam_shortcut_appid: Option<u32>,
    pub proton_version: Option<String>,
    pub size_bytes: u64,
    pub playtime_minutes: u32,
    pub last_played_at: Option<String>,
    pub cover_url: Option<String>,
    pub hero_url: Option<String>,
    pub logo_url: Option<String>,
    pub local_cover_path: Option<String>,
    pub local_hero_path: Option<String>,
    pub use_nvidia_offload: bool,
    pub use_gamemode: bool,
    pub use_mangohud: bool,
    pub use_gamescope: bool,
    pub tags: Vec<String>,
    pub is_favorite: bool,
    // Derived live metadata
    #[serde(default)]
    pub is_online: bool,
    #[serde(default)]
    pub drive_nickname: Option<String>,
    #[serde(default)]
    pub drive_color: Option<String>,
    #[serde(default)]
    pub drive_bay_code: Option<String>,
    #[serde(default)]
    pub drive_type: Option<String>,
    #[serde(default)]
    pub synced_to_steam: bool,
    #[serde(default)]
    pub stale_mount_path: Option<String>,
    #[serde(default)]
    pub heroic_app_name: Option<String>,
    #[serde(default)]
    pub heroic_runner: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Diagnostic {
    pub id: String,
    pub code: String,
    pub severity: String, // "critical" | "warning" | "info"
    pub title: String,
    pub description: String,
    pub affected_game_id: Option<String>,
    pub affected_drive_id: Option<String>,
    pub can_auto_fix: bool,
    pub fix_action: Option<String>,
    pub fix_label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompatItem {
    pub id: String,
    pub game_title: String,
    pub kind: String, // "compatdata" | "shadercache" | "hydra_prefix"
    pub path: String,
    pub size_bytes: u64,
    pub is_runtime: bool,
    pub can_clean: bool,
    pub drive_id: Option<String>,
    pub drive_nickname: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageXRayReport {
    pub total_compat_bytes: u64,
    pub total_shader_bytes: u64,
    pub total_hydra_prefix_bytes: u64,
    pub internal_total_bytes: u64,
    pub internal_used_bytes: u64,
    pub items: Vec<CompatItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MoveProgress {
    pub game_id: String,
    pub game_title: String,
    pub percent: f64,
    pub speed: String,
    pub eta: String,
    pub status: String, // "running" | "verifying" | "done" | "error"
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaunchResult {
    pub status: String, // "launched" | "wait_for_drive" | "error"
    pub message: String,
    pub drive_id: Option<String>,
    pub drive_nickname: Option<String>,
    pub game_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveVaultStatus {
    pub ludusavi_found: bool,
    pub ludusavi_path: Option<String>,
    pub ryujinx_saves_found: bool,
    pub ryujinx_saves_path: Option<String>,
    pub ryujinx_saves_bytes: u64,
    pub local_vault_dir: String,
    pub local_vault_bytes: u64,
    pub last_local_backup: Option<String>,
    pub last_homelab_sync: Option<String>,
    pub homelab_mode: String, // "nas" | "ssh"
    pub homelab_nas_path: String,
    pub homelab_ssh_target: String,
    pub homelab_ssh_path: String,
    pub auto_backup_after_play: bool,
    pub recent_backups: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HomelabTestResult {
    pub ok: bool,
    pub mode: String,
    pub message: String,
    pub tailscale_auth_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmulatorInfo {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub installed: bool,
    pub kind: String, // "flatpak" | "appimage" | "native"
    pub launch_target: String,
    pub game_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TripPlanResult {
    pub selected_games: usize,
    pub total_bytes: u64,
    pub required_drives: Vec<Drive>,
    pub internal_games_count: usize,
    pub suggestions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SteamSyncResult {
    pub ok: bool,
    pub backup_path: Option<String>,
    pub steam_running: bool,
    pub added_count: usize,
    pub updated_count: usize,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EjectResult {
    pub ok: bool,
    pub message: String,
    pub blocking_processes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppStateSnapshot {
    pub drives: Vec<Drive>,
    pub games: Vec<Game>,
    pub diagnostics: Vec<Diagnostic>,
    pub proton_versions: Vec<String>,
    pub emulators: Vec<EmulatorInfo>,
    pub steam_running: bool,
    pub last_scan_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriveUpdateRequest {
    pub id: String,
    pub nickname: String,
    pub color: String,
    pub bay_code: String,
    pub drive_type_override: Option<String>,
    pub auto_mount: bool,
    pub is_hidden: bool,
    pub custom_scan_paths: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameUpdateRequest {
    pub id: String,
    pub proton_version: Option<String>,
    pub use_nvidia_offload: bool,
    pub use_gamemode: bool,
    pub use_mangohud: bool,
    pub use_gamescope: bool,
    pub is_favorite: bool,
    pub launch_options: Option<String>,
}

// =========================================================================
// Homelab Server Integration (Features #1, #2 & #3)
// =========================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HomelabServerConfig {
    pub enabled: bool,
    pub server_url: String,
    pub token: String,
    pub auto_sync_catalog: bool,
    pub auto_backup_on_exit: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HomelabServerHealth {
    pub online: bool,
    pub version: Option<String>,
    pub auth_required: bool,
    pub disk_total_bytes: u64,
    pub disk_used_bytes: u64,
    pub disk_free_bytes: u64,
    pub snapshots_count: usize,
    pub archives_count: usize,
    pub pending_queue_count: usize,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveSnapshot {
    pub id: String,
    pub game_id: String,
    pub game_title: String,
    pub source: String,
    pub note: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub created_at: String,
    pub host_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotUploadResult {
    pub deduplicated: bool,
    pub snapshot: SaveSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColdArchive {
    pub id: String,
    pub game_id: String,
    pub title: String,
    pub source: String,
    pub platform: String,
    pub original_drive_id: String,
    pub original_size_bytes: u64,
    pub compressed_size_bytes: u64,
    pub sha256: String,
    pub cover_url: Option<String>,
    pub hero_url: Option<String>,
    pub steam_appid: Option<u32>,
    pub heroic_app_name: Option<String>,
    pub heroic_runner: Option<String>,
    pub archived_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColdStorageReport {
    pub disk_total_bytes: u64,
    pub disk_used_bytes: u64,
    pub disk_free_bytes: u64,
    pub archives: Vec<ColdArchive>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColdTransferProgress {
    pub game_id: String,
    pub title: String,
    pub direction: String, // "archive" | "restore"
    pub percent: f64,
    pub bytes_done: u64,
    pub total_bytes: u64,
    pub speed_mbps: f64,
    pub status: String, // "compressing" | "uploading" | "downloading" | "extracting" | "done" | "error"
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteQueueItem {
    pub id: String,
    pub action_type: String,
    pub payload_json: String,
    pub status: String,
    pub created_at: String,
    pub result_message: Option<String>,
}
