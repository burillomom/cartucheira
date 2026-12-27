use crate::db::symlinks_dir;
use crate::models::{Drive, EjectResult};
use anyhow::{anyhow, Result};
use chrono::Utc;
use regex::Regex;
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

#[derive(Debug, Deserialize)]
struct LsblkOutput {
    blockdevices: Vec<LsblkDevice>,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct LsblkDevice {
    name: String,
    kname: Option<String>,
    pkname: Option<String>,
    label: Option<String>,
    fstype: Option<String>,
    size: Option<u64>,
    tran: Option<String>,
    rota: Option<bool>,
    hotplug: Option<bool>,
    uuid: Option<String>,
    model: Option<String>,
    serial: Option<String>,
    mountpoint: Option<String>,
    #[serde(default)]
    children: Vec<LsblkDevice>,
}

#[derive(Debug, Clone)]
pub struct LivePartition {
    pub block_device: String,
    pub parent_device: String,
    pub parent_name: String,
    pub uuid: Option<String>,
    pub serial: Option<String>,
    pub label: Option<String>,
    pub fstype: Option<String>,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub tran: Option<String>,
    pub hotplug: bool,
    pub model: Option<String>,
    pub mountpoint: Option<String>,
    pub usb_speed_mbps: Option<u32>,
    pub temperature_c: Option<f64>,
    pub is_internal: bool,
}

const STICKER_PALETTE: &[&str] = &[
    "#10B981", // Emerald
    "#3B82F6", // Electric Blue
    "#F59E0B", // Amber
    "#8B5CF6", // Violet
    "#EC4899", // Rose
    "#06B6D4", // Cyan
    "#EF4444", // Coral Red
];

pub fn pick_color_for_id(id: &str) -> String {
    let mut hash: usize = 0;
    for b in id.bytes() {
        hash = hash.wrapping_mul(31).wrapping_add(b as usize);
    }
    STICKER_PALETTE[hash % STICKER_PALETTE.len()].to_string()
}

pub fn sanitize_id_for_fs(id: &str) -> String {
    id.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect()
}

pub fn is_valid_uuid(s: &str) -> bool {
    let re = Regex::new(r"^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$").unwrap();
    re.is_match(s)
}

/// Reads `/etc/fstab` content to resolve a fixed mount point (e.g. `/mnt/ssds/games`)
/// back to its partition UUID (lowercased, without quotes).
pub fn parse_fstab_uuid_for_mountpoint(fstab: &str, mount_path: &str) -> Option<String> {
    for raw_line in fstab.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split_whitespace();
        let (Some(spec), Some(target)) = (fields.next(), fields.next()) else {
            continue;
        };
        if target != mount_path {
            continue;
        }
        if let Some(uuid) = spec
            .strip_prefix("UUID=")
            .or_else(|| spec.strip_prefix("uuid="))
        {
            let clean = uuid.trim_matches('"').trim_matches('\'').trim();
            if !clean.is_empty() {
                return Some(clean.to_lowercase());
            }
        }
    }
    None
}

/// Normalizes a path segment under `/run/media/<user>/<segment>` or `/mnt/ssds/<segment>`.
/// Returns `(canonical_id, optional_stale_collision_suffix_detected)`.
pub fn extract_drive_segment_from_path(path: &str) -> Option<(String, bool)> {
    let re_fixed = Regex::new(r"^/mnt/ssds/([^/]+)").unwrap();
    if let Some(caps) = re_fixed.captures(path) {
        let raw = caps.get(1)?.as_str();
        let mp = format!("/mnt/ssds/{}", raw);
        let id = fs::read_to_string("/etc/fstab")
            .ok()
            .and_then(|content| parse_fstab_uuid_for_mountpoint(&content, &mp))
            .unwrap_or_else(|| format!("label:{}", raw));
        return Some((id, false));
    }

    let re = Regex::new(r"^/run/media/[^/]+/([^/]+)").unwrap();
    let caps = re.captures(path)?;
    let raw = caps.get(1)?.as_str();

    // Check for UDisks2 stale mount collision: valid 36-char UUID + trailing digit(s) like `...c11`
    if raw.len() == 37 || raw.len() == 38 {
        let base = &raw[..36];
        let suffix = &raw[36..];
        if is_valid_uuid(base) && suffix.chars().all(|c| c.is_ascii_digit()) {
            return Some((base.to_lowercase(), true));
        }
    }
    if is_valid_uuid(raw) {
        return Some((raw.to_lowercase(), false));
    }
    Some((format!("label:{}", raw), false))
}

pub fn list_live_partitions() -> Vec<LivePartition> {
    let output = Command::new("lsblk")
        .args([
            "-J",
            "-b",
            "-o",
            "NAME,KNAME,PKNAME,LABEL,FSTYPE,SIZE,TRAN,ROTA,HOTPLUG,UUID,MODEL,SERIAL,MOUNTPOINT",
        ])
        .output();

    let Ok(out) = output else { return Vec::new() };
    if !out.status.success() {
        return Vec::new();
    }
    let Ok(parsed) = serde_json::from_slice::<LsblkOutput>(&out.stdout) else {
        return Vec::new();
    };

    let df_used = read_df_usage();
    let temps = read_hwmon_nvme_temps();
    let mut results = Vec::new();

    for top in &parsed.blockdevices {
        if top.name.starts_with("zram") || top.name.starts_with("loop") {
            continue;
        }
        let parent_name = top.name.clone();
        let parent_tran = top.tran.clone();
        let parent_hotplug = top.hotplug.unwrap_or(false);
        let parent_model = top.model.clone().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let parent_serial = top.serial.clone().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let usb_speed = read_usb_speed_mbps(&parent_name);

        let nodes: Vec<&LsblkDevice> = if top.children.is_empty() {
            vec![top]
        } else {
            top.children.iter().collect()
        };

        for part in nodes {
            let fstype = part.fstype.clone().filter(|s| !s.is_empty());
            let Some(ref fs) = fstype else { continue };
            if fs == "swap" || fs == "crypto_LUKS" || fs == "LVM2_member" {
                continue;
            }
            let size = part.size.unwrap_or(0);
            // Ignore tiny EFI/MSR/recovery partitions
            if size < 2 * 1024 * 1024 * 1024 {
                continue;
            }
            let mp = part.mountpoint.clone().filter(|s| !s.is_empty());
            if matches!(mp.as_deref(), Some("/boot") | Some("/boot/efi") | Some("[SWAP]")) {
                continue;
            }

            let hotplug = part.hotplug.unwrap_or(parent_hotplug);
            let tran = part.tran.clone().or_else(|| parent_tran.clone());
            let is_internal_root = matches!(mp.as_deref(), Some("/") | Some("/home"));
            let is_internal_disk = !hotplug && matches!(tran.as_deref(), Some("nvme") | Some("sata") | Some("ata"));
            // Skip secondary internal non-root partitions (e.g. Windows NTFS dual-boot) unless mounted with a game library
            if is_internal_disk && !is_internal_root {
                continue;
            }
            let is_internal = is_internal_root || is_internal_disk;
            let dev_path = format!("/dev/{}", part.kname.as_deref().unwrap_or(&part.name));
            let used = mp
                .as_deref()
                .and_then(|m| df_used.get(m).copied())
                .unwrap_or(0);
            let temp = if tran.as_deref() == Some("nvme") {
                temps.first().copied()
            } else {
                None
            };

            results.push(LivePartition {
                block_device: dev_path,
                parent_device: format!("/dev/{}", parent_name),
                parent_name: parent_name.clone(),
                uuid: part.uuid.clone().filter(|s| !s.is_empty()).map(|s| s.to_lowercase()),
                serial: part.serial.clone().or_else(|| parent_serial.clone()).filter(|s| !s.is_empty()),
                label: part.label.clone().filter(|s| !s.is_empty()),
                fstype: Some(fs.clone()),
                total_bytes: size,
                used_bytes: used,
                tran,
                hotplug,
                model: part.model.clone().or_else(|| parent_model.clone()),
                mountpoint: mp,
                usb_speed_mbps: usb_speed,
                temperature_c: temp,
                is_internal,
            });
        }
    }

    results
}

fn parse_df_usage_line(line: &str) -> Option<(String, u64)> {
    let trimmed = line.trim();
    let (used_s, rest) = trimmed.split_once(char::is_whitespace)?;
    let target = rest.trim();
    if target.is_empty() {
        return None;
    }
    let used = used_s.parse::<u64>().ok()?;
    Some((target.to_string(), used))
}

fn read_df_usage() -> HashMap<String, u64> {
    let mut map = HashMap::new();
    let Ok(out) = Command::new("df").args(["-B1", "--output=used,target"]).output() else {
        return map;
    };
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines().skip(1) {
        if let Some((target, used)) = parse_df_usage_line(line) {
            map.insert(target, used);
        }
    }
    map
}

fn read_usb_speed_mbps(block_name: &str) -> Option<u32> {
    let dev_link = PathBuf::from(format!("/sys/block/{}/device", block_name));
    let canonical = fs::canonicalize(dev_link).ok()?;
    let mut cur: Option<&Path> = Some(canonical.as_path());
    while let Some(dir) = cur {
        let speed_file = dir.join("speed");
        if speed_file.exists() {
            if let Ok(raw) = fs::read_to_string(&speed_file) {
                if let Ok(val) = raw.trim().parse::<u32>() {
                    return Some(val);
                }
            }
        }
        cur = dir.parent();
    }
    None
}

fn read_hwmon_nvme_temps() -> Vec<f64> {
    let mut temps = Vec::new();
    let Ok(entries) = fs::read_dir("/sys/class/hwmon") else {
        return temps;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if let Ok(name) = fs::read_to_string(p.join("name")) {
            if name.trim().contains("nvme") {
                if let Ok(val) = fs::read_to_string(p.join("temp1_input")) {
                    if let Ok(millic) = val.trim().parse::<f64>() {
                        temps.push((millic / 1000.0 * 10.0).round() / 10.0);
                    }
                }
            }
        }
    }
    temps
}

pub fn classify_drive_type(part: &LivePartition) -> String {
    if part.is_internal {
        return "internal".to_string();
    }
    let model_lc = part.model.as_deref().unwrap_or("").to_lowercase();
    if part.tran.as_deref() == Some("nvme")
        || model_lc.contains("nvme")
        || model_lc.contains("m.2")
        || part.usb_speed_mbps.unwrap_or(0) >= 10000
    {
        return "nvme".to_string();
    }
    if part.fstype.as_deref() == Some("vfat") && part.total_bytes < 128 * 1024 * 1024 * 1024 {
        return "usb".to_string();
    }
    "sata".to_string()
}

pub fn update_stable_symlink(drive_id: &str, mount_point: &str) -> Option<String> {
    let dir = symlinks_dir();
    let _ = fs::create_dir_all(&dir);
    let link_path = dir.join(sanitize_id_for_fs(drive_id));
    if link_path.exists() || link_path.symlink_metadata().is_ok() {
        let _ = fs::remove_file(&link_path);
    }
    if symlink(mount_point, &link_path).is_ok() {
        Some(link_path.to_string_lossy().to_string())
    } else {
        None
    }
}

pub fn drive_from_live_partition(part: &LivePartition, bay_index: usize) -> Drive {
    let id = if part.is_internal {
        "internal".to_string()
    } else if let Some(ref u) = part.uuid {
        u.clone()
    } else if let Some(ref l) = part.label {
        format!("label:{}", l)
    } else {
        format!("dev:{}", part.parent_name)
    };

    let nickname = if part.is_internal {
        "SSD Interno (Fedora)".to_string()
    } else if let Some(ref l) = part.label {
        l.clone()
    } else if let Some(ref m) = part.model {
        m.clone()
    } else {
        format!("Drive {}", &id[..id.len().min(8)])
    };

    let bay_code = if part.is_internal {
        "INT-01".to_string()
    } else if nickname.to_lowercase().contains("emul")
        || nickname.to_lowercase().contains("switch")
    {
        format!("EMU-{:02}", bay_index)
    } else {
        format!("BAY-{:02}", bay_index)
    };

    let drive_type = classify_drive_type(part);
    let is_mounted = part.mountpoint.is_some();
    let stable_symlink = part
        .mountpoint
        .as_deref()
        .and_then(|mp| update_stable_symlink(&id, mp));

    Drive {
        id: id.clone(),
        uuid: part.uuid.clone(),
        serial: part.serial.clone(),
        label: part.label.clone(),
        nickname,
        color: if part.is_internal { "#64748B".into() } else { pick_color_for_id(&id) },
        bay_code,
        drive_type,
        drive_type_override: None,
        filesystem: part.fstype.clone(),
        total_bytes: part.total_bytes,
        used_bytes: part.used_bytes,
        is_internal: part.is_internal,
        is_hidden: false,
        auto_mount: true,
        custom_scan_paths: Vec::new(),
        last_mount_point: part.mountpoint.clone(),
        last_seen_at: Some(Utc::now().to_rfc3339()),
        bench_read_mbps: None,
        is_online: true,
        is_mounted,
        block_device: Some(part.block_device.clone()),
        parent_device: Some(part.parent_device.clone()),
        current_mount_point: part.mountpoint.clone(),
        usb_speed_mbps: part.usb_speed_mbps,
        temperature_c: part.temperature_c,
        model: part.model.clone(),
        game_count: 0,
        stable_symlink,
    }
}

pub fn make_ghost_drive(id: &str, sample_path: Option<&str>, bay_index: usize) -> Drive {
    let label = if let Some(stripped) = id.strip_prefix("label:") {
        Some(stripped.to_string())
    } else {
        None
    };

    let is_emulator = id.to_lowercase().contains("emul")
        || sample_path
            .map(|p| p.to_lowercase().contains("switch") || p.to_lowercase().contains("roms"))
            .unwrap_or(false);

    let nickname = if let Some(ref l) = label {
        l.clone()
    } else {
        format!("SSD {}", &id[..id.len().min(8)])
    };

    let bay_code = if is_emulator {
        format!("EMU-{:02}", bay_index)
    } else {
        format!("BAY-{:02}", bay_index)
    };

    Drive {
        id: id.to_string(),
        uuid: if is_valid_uuid(id) { Some(id.to_string()) } else { None },
        serial: None,
        label,
        nickname,
        color: pick_color_for_id(id),
        bay_code,
        drive_type: "sata".to_string(),
        drive_type_override: None,
        filesystem: None,
        total_bytes: 0,
        used_bytes: 0,
        is_internal: false,
        is_hidden: false,
        auto_mount: true,
        custom_scan_paths: Vec::new(),
        last_mount_point: sample_path.and_then(|p| {
            let re = Regex::new(r"^(/run/media/[^/]+/[^/]+)").unwrap();
            re.captures(p).map(|c| c[1].to_string())
        }),
        last_seen_at: None,
        bench_read_mbps: None,
        is_online: false,
        is_mounted: false,
        ..Default::default()
    }
}

pub fn mount_drive(block_or_uuid: &str) -> Result<String> {
    let dev = if block_or_uuid.starts_with("/dev/") {
        block_or_uuid.to_string()
    } else {
        format!("/dev/disk/by-uuid/{}", block_or_uuid)
    };
    let out = Command::new("udisksctl")
        .args(["mount", "-b", &dev, "--no-user-interaction"])
        .output()?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if stderr.to_lowercase().contains("already mounted") {
            return Ok(stderr);
        }
        return Err(anyhow!("Falha ao montar {}: {}", dev, stderr));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn safe_eject_drive(
    mount_point: Option<&str>,
    block_device: &str,
    parent_device: Option<&str>,
    force_kill_wine: bool,
) -> EjectResult {
    if let Some(mp) = mount_point {
        if force_kill_wine {
            let _ = Command::new("wineserver").arg("-k").output();
        }
        // Check blocking processes with fuser
        if let Ok(out) = Command::new("fuser").args(["-m", mp]).output() {
            let pids_str = String::from_utf8_lossy(&out.stdout);
            let pids: Vec<&str> = pids_str.split_whitespace().collect();
            if !pids.is_empty() {
                let mut names = Vec::new();
                for pid in &pids {
                    if let Ok(comm) = fs::read_to_string(format!("/proc/{}/comm", pid)) {
                        names.push(format!("{} (PID {})", comm.trim(), pid));
                    } else {
                        names.push(format!("PID {}", pid));
                    }
                }
                return EjectResult {
                    ok: false,
                    message: format!("Drive em uso por {} processo(s). Feche os jogos antes de ejetar.", names.len()),
                    blocking_processes: names,
                };
            }
        }
        let _ = Command::new("sync").output();
    }

    let unmount_out = Command::new("udisksctl")
        .args(["unmount", "-b", block_device, "--no-user-interaction"])
        .output();

    if let Ok(o) = unmount_out {
        if !o.status.success() {
            let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
            if !err.to_lowercase().contains("not mounted") {
                return EjectResult {
                    ok: false,
                    message: format!("Erro ao desmontar: {}", err),
                    blocking_processes: Vec::new(),
                };
            }
        }
    }

    if let Some(parent) = parent_device {
        let _ = Command::new("udisksctl")
            .args(["power-off", "-b", parent, "--no-user-interaction"])
            .output();
    }

    EjectResult {
        ok: true,
        message: "SSD desmontado e desligado com segurança. Pode remover o cabo!".to_string(),
        blocking_processes: Vec::new(),
    }
}

/// Quick sequential read benchmark (~3 seconds, up to 256 MB) on a mounted drive.
pub fn run_quick_benchmark(mount_point: &str) -> Result<f64> {
    let mp = Path::new(mount_point);
    if !mp.exists() {
        return Err(anyhow!("Ponto de montagem não acessível: {}", mount_point));
    }

    // Try finding a large existing file to avoid writing
    let mut candidate: Option<PathBuf> = None;
    for entry in walkdir::WalkDir::new(mp).max_depth(4).into_iter().flatten() {
        if entry.file_type().is_file() {
            if let Ok(meta) = entry.metadata() {
                if meta.len() >= 64 * 1024 * 1024 {
                    candidate = Some(entry.path().to_path_buf());
                    break;
                }
            }
        }
    }

    let mut temp_file: Option<PathBuf> = None;
    let target = if let Some(c) = candidate {
        c
    } else {
        // Fallback: write a 64 MB temp file then read it
        let tf = mp.join(".cartucheira_bench.tmp");
        let buf = vec![0x5Au8; 1024 * 1024];
        use std::io::Write;
        let mut f = fs::File::create(&tf)?;
        for _ in 0..64 {
            f.write_all(&buf)?;
        }
        f.sync_all()?;
        temp_file = Some(tf.clone());
        tf
    };

    use std::io::Read;
    let mut f = fs::File::open(&target)?;
    let mut buf = vec![0u8; 4 * 1024 * 1024];
    let max_bytes = 256 * 1024 * 1024u64;
    let mut total_read = 0u64;
    let start = Instant::now();

    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        total_read += n as u64;
        if total_read >= max_bytes || start.elapsed().as_secs_f64() >= 3.0 {
            break;
        }
    }

    let elapsed = start.elapsed().as_secs_f64().max(0.01);
    if let Some(tf) = temp_file {
        let _ = fs::remove_file(tf);
    }

    let mbps = (total_read as f64 / (1024.0 * 1024.0)) / elapsed;
    Ok((mbps * 10.0).round() / 10.0)
}

pub fn send_kde_notification(summary: &str, body: &str) {
    let _ = Command::new("notify-send")
        .args([
            "--app-name=Cartucheira",
            "--icon=drive-removable-media",
            summary,
            body,
        ])
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_stale_mount_collision_suffix() {
        let p = "/run/media/user/11111111-2222-3333-4444-5555555555551/Games/Sample Game/bin/game.exe";
        let res = extract_drive_segment_from_path(p);
        assert_eq!(
            res,
            Some(("11111111-2222-3333-4444-555555555555".to_string(), true))
        );
    }

    #[test]
    fn extracts_clean_uuid() {
        let p = "/run/media/user/11111111-2222-3333-4444-555555555555/Games/Sample/game.exe";
        let res = extract_drive_segment_from_path(p);
        assert_eq!(
            res,
            Some(("11111111-2222-3333-4444-555555555555".to_string(), false))
        );
    }

    #[test]
    fn extracts_label_drive() {
        let p = "/run/media/user/SSD Emulators/Nintendo Switch/ROMs/Game.nsp";
        let res = extract_drive_segment_from_path(p);
        assert_eq!(res, Some(("label:SSD Emulators".to_string(), false)));
    }

    #[test]
    fn parses_df_usage_line_with_spaces() {
        let line = " 158376919040 /run/media/user/SSD Emulators";
        assert_eq!(
            parse_df_usage_line(line),
            Some((
                "/run/media/user/SSD Emulators".to_string(),
                158376919040
            ))
        );
    }

    #[test]
    fn parses_fstab_uuid_for_fixed_mount() {
        let sample = "\
# Cartucheira fixed mounts
UUID=11111111-2222-3333-4444-555555555555 /mnt/ssds/games ext4 defaults,noatime,nofail,noauto 0 0
UUID=\"AABBCCDD-EEFF-0011\" /mnt/ssds/emulators ntfs3 rw,nofail,noauto 0 0
";
        assert_eq!(
            parse_fstab_uuid_for_mountpoint(sample, "/mnt/ssds/games"),
            Some("11111111-2222-3333-4444-555555555555".to_string())
        );
        assert_eq!(
            parse_fstab_uuid_for_mountpoint(sample, "/mnt/ssds/emulators"),
            Some("aabbccdd-eeff-0011".to_string())
        );
        assert_eq!(
            parse_fstab_uuid_for_mountpoint(sample, "/mnt/ssds/missing"),
            None
        );
    }
}
