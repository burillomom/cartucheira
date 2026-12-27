export interface Drive {
  id: string;
  uuid?: string | null;
  serial?: string | null;
  label?: string | null;
  nickname: string;
  color: string;
  bay_code: string;
  drive_type: string; // "internal" | "nvme" | "sata" | "usb"
  drive_type_override?: string | null;
  filesystem?: string | null;
  total_bytes: number;
  used_bytes: number;
  is_internal: boolean;
  is_hidden: boolean;
  auto_mount: boolean;
  custom_scan_paths: string[];
  last_mount_point?: string | null;
  last_seen_at?: string | null;
  bench_read_mbps?: number | null;
  is_online: boolean;
  is_mounted: boolean;
  block_device?: string | null;
  parent_device?: string | null;
  current_mount_point?: string | null;
  usb_speed_mbps?: number | null;
  temperature_c?: number | null;
  model?: string | null;
  game_count: number;
  stable_symlink?: string | null;
}

export interface Game {
  id: string;
  title: string;
  source: string;
  platform: string;
  drive_id: string;
  install_path?: string | null;
  executable_path?: string | null;
  launch_command?: string | null;
  launch_options?: string | null;
  steam_appid?: number | null;
  steam_shortcut_appid?: number | null;
  proton_version?: string | null;
  size_bytes: number;
  playtime_minutes: number;
  last_played_at?: string | null;
  cover_url?: string | null;
  hero_url?: string | null;
  logo_url?: string | null;
  local_cover_path?: string | null;
  local_hero_path?: string | null;
  use_nvidia_offload: boolean;
  use_gamemode: boolean;
  use_mangohud: boolean;
  use_gamescope: boolean;
  tags: string[];
  is_favorite: boolean;
  is_online: boolean;
  drive_nickname?: string | null;
  drive_color?: string | null;
  drive_bay_code?: string | null;
  drive_type?: string | null;
  synced_to_steam: boolean;
  stale_mount_path?: string | null;
  heroic_app_name?: string | null;
  heroic_runner?: string | null;
}

export interface Diagnostic {
  id: string;
  code: string;
  severity: "critical" | "warning" | "info" | string;
  title: string;
  description: string;
  affected_game_id?: string | null;
  affected_drive_id?: string | null;
  can_auto_fix: boolean;
  fix_action?: string | null;
  fix_label?: string | null;
}

export interface EmulatorInfo {
  id: string;
  name: string;
  platform: string;
  installed: boolean;
  kind: string;
  launch_target: string;
  game_count: number;
}

export interface AppStateSnapshot {
  drives: Drive[];
  games: Game[];
  diagnostics: Diagnostic[];
  proton_versions: string[];
  emulators: EmulatorInfo[];
  steam_running: boolean;
  last_scan_at: string;
}

export interface CompatItem {
  id: string;
  game_title: string;
  kind: "compatdata" | "shadercache" | "hydra_prefix" | string;
  path: string;
  size_bytes: number;
  is_runtime: boolean;
  can_clean: boolean;
  drive_id?: string | null;
  drive_nickname?: string | null;
}

export interface StorageXRayReport {
  total_compat_bytes: number;
  total_shader_bytes: number;
  total_hydra_prefix_bytes: number;
  internal_total_bytes: number;
  internal_used_bytes: number;
  items: CompatItem[];
}

export interface MoveProgress {
  game_id: string;
  game_title: string;
  percent: number;
  speed: string;
  eta: string;
  status: string;
  message: string;
}

export interface LaunchResult {
  status: "launched" | "wait_for_drive" | "error" | string;
  message: string;
  drive_id?: string | null;
  drive_nickname?: string | null;
  game_id: string;
}

export interface SaveVaultStatus {
  ludusavi_found: boolean;
  ludusavi_path?: string | null;
  ryujinx_saves_found: boolean;
  ryujinx_saves_path?: string | null;
  ryujinx_saves_bytes: number;
  local_vault_dir: string;
  local_vault_bytes: number;
  last_local_backup?: string | null;
  last_homelab_sync?: string | null;
  homelab_mode: "nas" | "ssh" | string;
  homelab_nas_path: string;
  homelab_ssh_target: string;
  homelab_ssh_path: string;
  auto_backup_after_play: boolean;
  recent_backups: string[];
}

export interface HomelabTestResult {
  ok: boolean;
  mode: string;
  message: string;
  tailscale_auth_url?: string | null;
}

export interface TripPlanResult {
  selected_games: number;
  total_bytes: number;
  required_drives: Drive[];
  internal_games_count: number;
  suggestions: string[];
}

export interface SteamSyncResult {
  ok: boolean;
  backup_path?: string | null;
  steam_running: boolean;
  added_count: number;
  updated_count: number;
  message: string;
}

export interface EjectResult {
  ok: boolean;
  message: string;
  blocking_processes: string[];
}

export interface HomelabServerConfig {
  enabled: boolean;
  server_url: string;
  token: string;
  auto_sync_catalog: boolean;
  auto_backup_on_exit: boolean;
}

export interface HomelabServerHealth {
  online: boolean;
  version?: string | null;
  auth_required: boolean;
  disk_total_bytes: number;
  disk_used_bytes: number;
  disk_free_bytes: number;
  snapshots_count: number;
  archives_count: number;
  pending_queue_count: number;
  message: string;
}

export interface SaveSnapshot {
  id: string;
  game_id: string;
  game_title: string;
  source: string;
  note: string;
  size_bytes: number;
  sha256: string;
  created_at: string;
  host_name: string;
}

export interface SnapshotUploadResult {
  deduplicated: boolean;
  snapshot: SaveSnapshot;
}

export interface ColdArchive {
  id: string;
  game_id: string;
  title: string;
  source: string;
  platform: string;
  original_drive_id: string;
  original_size_bytes: number;
  compressed_size_bytes: number;
  sha256: string;
  cover_url?: string | null;
  hero_url?: string | null;
  steam_appid?: number | null;
  heroic_app_name?: string | null;
  heroic_runner?: string | null;
  archived_at: string;
}

export interface ColdStorageReport {
  disk_total_bytes: number;
  disk_used_bytes: number;
  disk_free_bytes: number;
  archives: ColdArchive[];
}

export interface ColdTransferProgress {
  game_id: string;
  title: string;
  direction: "archive" | "restore" | string;
  percent: number;
  bytes_done: number;
  total_bytes: number;
  speed_mbps: number;
  status: string;
  message: string;
}

export interface RemoteQueueItem {
  id: string;
  action_type: string;
  payload_json: string;
  status: string;
  created_at: string;
  result_message?: string | null;
}
