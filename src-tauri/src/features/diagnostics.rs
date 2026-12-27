use crate::hardware::drives::extract_drive_segment_from_path;
use crate::models::{Diagnostic, Drive, Game};
use crate::scanners::steam::{
    list_proton_versions, read_shortcuts_raw, steam_root, vdf_get_str, vdf_set_str,
    write_shortcuts_with_backup, ParsedShortcut, VdfValue,
};
use anyhow::{anyhow, Result};
use chrono::Utc;
use regex::Regex;
use std::fs;
use std::path::Path;

pub fn compute_diagnostics(
    drives: &[Drive],
    games: &[Game],
    shortcuts: &[ParsedShortcut],
) -> Vec<Diagnostic> {
    let mut list = Vec::new();

    // 1. Stale mount collision suffix in shortcuts.vdf (e.g. Witcher 3 `...c11` instead of `...c1`)
    for sc in shortcuts {
        if let Some(ref stale_path) = sc.stale_mount_path {
            list.push(Diagnostic {
                id: format!("stale-mount:{}", sc.appid),
                code: "STALE_MOUNT_SUFFIX".into(),
                severity: "critical".into(),
                title: format!("Caminho quebrado na Steam: {}", sc.app_name),
                description: format!(
                    "O atalho aponta para um ponto de montagem com sufixo duplicado do UDisks2 ({}). Isso impede o jogo de abrir mesmo com o SSD conectado.",
                    stale_path
                ),
                affected_game_id: Some(format!("shortcut:{}", sc.appid)),
                affected_drive_id: Some(sc.drive_id.clone()),
                can_auto_fix: true,
                fix_action: Some(format!("fix_stale_mount:{}", sc.appid)),
                fix_label: Some("Corrigir no shortcuts.vdf (com backup)".into()),
            });
        }

        // 2. Outdated Ryujinx Flatpak ID (`org.ryujinx.Ryujinx` -> `io.github.ryubing.Ryujinx`)
        let combined = format!("{} {}", sc.exe, sc.launch_options);
        if combined.contains("org.ryujinx.Ryujinx") {
            list.push(Diagnostic {
                id: format!("ryujinx-id:{}", sc.appid),
                code: "BROKEN_EMULATOR_FLATPAK".into(),
                severity: "critical".into(),
                title: format!("ID antigo do Ryujinx na Steam: {}", sc.app_name),
                description: "Este atalho chama o Flatpak antigo `org.ryujinx.Ryujinx`, mas o instalado no seu Fedora é `io.github.ryubing.Ryujinx` (Ryubing).".into(),
                affected_game_id: Some(format!("shortcut:{}", sc.appid)),
                affected_drive_id: Some(sc.drive_id.clone()),
                can_auto_fix: true,
                fix_action: Some(format!("fix_ryujinx_id:{}", sc.appid)),
                fix_label: Some("Atualizar para Ryubing (com backup)".into()),
            });
        }
    }

    // 3. USB 2.0 bottleneck on NVMe / SATA SSD
    for d in drives {
        if !d.is_internal && d.is_online {
            if let Some(speed) = d.usb_speed_mbps {
                if speed <= 480 && (d.drive_type == "nvme" || d.drive_type == "sata") {
                    list.push(Diagnostic {
                        id: format!("usb-bottleneck:{}", d.id),
                        code: "USB_SPEED_BOTTLENECK".into(),
                        severity: "warning".into(),
                        title: format!("Porta USB lenta em {}", d.nickname),
                        description: format!(
                            "Este {} está negociando apenas {} Mbps (USB 2.0). Troque para uma porta USB 3.x / USB-C para evitar travamentos em jogos.",
                            d.drive_type.to_uppercase(),
                            speed
                        ),
                        affected_game_id: None,
                        affected_drive_id: Some(d.id.clone()),
                        can_auto_fix: false,
                        fix_action: None,
                        fix_label: None,
                    });
                }
            }
        }

        // 4. NTFS Proton warning for external drives holding PC games
        if !d.is_internal
            && matches!(d.filesystem.as_deref(), Some("ntfs") | Some("ntfs3") | Some("fuseblk"))
            && games.iter().any(|g| g.drive_id == d.id && g.platform == "pc")
        {
            list.push(Diagnostic {
                id: format!("ntfs-risk:{}", d.id),
                code: "NTFS_PROTON_RISK".into(),
                severity: "warning".into(),
                title: format!("SSD {} está em NTFS", d.nickname),
                description: "Partições NTFS no Linux podem causar falhas de permissão e symlinks no Proton/Steam. Para jogos exclusivos do Fedora, Btrfs com compress=zstd ou ext4 é muito mais confiável.".into(),
                affected_game_id: None,
                affected_drive_id: Some(d.id.clone()),
                can_auto_fix: false,
                fix_action: None,
                fix_label: None,
            });
        }
    }

    // 5. Smart Placement Advisor: large AAA games (>= 40 GB) on SATA
    let gb40 = 40 * 1024 * 1024 * 1024u64;
    for g in games {
        if g.platform == "pc" && g.size_bytes >= gb40 && g.drive_type.as_deref() == Some("sata") {
            let gb = g.size_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
            list.push(Diagnostic {
                id: format!("placement-aaa:{}", g.id),
                code: "SATA_NVME_PLACEMENT".into(),
                severity: "info".into(),
                title: format!("Jogo pesado em SATA: {} ({:.0} GB)", g.title, gb),
                description: format!(
                    "Está em {} (classificado como SATA). Se tiver um SSD NVMe livre, mover este jogo pode reduzir drasticamente os carregamentos.",
                    g.drive_nickname.as_deref().unwrap_or("drive externo")
                ),
                affected_game_id: Some(g.id.clone()),
                affected_drive_id: Some(g.drive_id.clone()),
                can_auto_fix: false,
                fix_action: None,
                fix_label: None,
            });
        }
    }

    // 6. Duplicate ROMs present on both internal SSD and an external SSD
    for ext in games.iter().filter(|g| g.source == "emulator" && g.drive_id != "internal") {
        let ext_title_lc = ext.title.to_lowercase();
        if let Some(dup_int) = games.iter().find(|g| {
            g.source == "emulator"
                && g.drive_id == "internal"
                && g.title.to_lowercase() == ext_title_lc
        }) {
            let gb = dup_int.size_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
            list.push(Diagnostic {
                id: format!("dup-rom:{}", dup_int.id),
                code: "DUPLICATE_ROM_INTERNAL".into(),
                severity: "warning".into(),
                title: format!("ROM duplicada no SSD interno: {}", dup_int.title),
                description: format!(
                    "Existe uma cópia em {} ({:.1} GB no SSD interno) e outra registrada em {}. Apagar a cópia antiga libera espaço no interno.",
                    dup_int.install_path.as_deref().unwrap_or("~/Emulation/roms"),
                    gb,
                    ext.drive_nickname.as_deref().unwrap_or(&ext.drive_id)
                ),
                affected_game_id: Some(dup_int.id.clone()),
                affected_drive_id: Some("internal".into()),
                can_auto_fix: false,
                fix_action: None,
                fix_label: None,
            });
        }
    }

    // 7. Old GE-Proton versions accumulating in compatibilitytools.d
    let ge_versions: Vec<String> = list_proton_versions()
        .into_iter()
        .filter(|v| v.starts_with("GE-Proton"))
        .collect();
    if ge_versions.len() > 1 {
        let latest = &ge_versions[0];
        let old = &ge_versions[1..];
        let est_gb = old.len() as f64 * 1.6;
        list.push(Diagnostic {
            id: "old-ge-proton".into(),
            code: "OLD_GE_PROTON_VERSIONS".into(),
            severity: "info".into(),
            title: format!("{} versões antigas do GE-Proton instaladas", old.len()),
            description: format!(
                "Mais recente: {}. Antigas: {}. Unifica os jogos da Steam no config.vdf (com backup) e remove as pastas antigas (~{:.1} GB livres). Feche a Steam antes de aplicar.",
                latest,
                old.join(", "),
                est_gb
            ),
            affected_game_id: None,
            affected_drive_id: Some("internal".into()),
            can_auto_fix: true,
            fix_action: Some("cleanup_old_ge_proton".into()),
            fix_label: Some("Unificar no mais recente e limpar".into()),
        });
    }

    list
}

fn dir_size_bytes(path: &Path) -> u64 {
    walkdir::WalkDir::new(path)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .map(|e| e.metadata().ok().map(|m| m.len()).unwrap_or(0))
        .sum()
}

pub fn migrate_config_vdf_to_latest_ge(text: &str, latest_ge: &str) -> Result<String> {
    let key_pos = text
        .find("\"CompatToolMapping\"")
        .ok_or_else(|| anyhow!("Seção CompatToolMapping não encontrada em config.vdf"))?;
    let rel_open = text[key_pos..]
        .find('{')
        .ok_or_else(|| anyhow!("Chave de abertura de CompatToolMapping não encontrada"))?;
    let open_idx = key_pos + rel_open;

    let bytes = text.as_bytes();
    let mut depth = 0i32;
    let mut close_idx = None;
    for (offset, &b) in bytes[open_idx..].iter().enumerate() {
        if b == b'{' {
            depth += 1;
        } else if b == b'}' {
            depth -= 1;
            if depth == 0 {
                close_idx = Some(open_idx + offset);
                break;
            }
        }
    }
    let close_idx = close_idx
        .ok_or_else(|| anyhow!("Chave de fechamento de CompatToolMapping não encontrada"))?;

    let inner = &text[open_idx + 1..close_idx];
    let re_ge_name = Regex::new(r#"("name"\s+")GE-Proton[^"]*(")"#).unwrap();
    let mut new_inner = re_ge_name
        .replace_all(inner, |caps: &regex::Captures| {
            format!("{}{}{}", &caps[1], latest_ge, &caps[2])
        })
        .to_string();

    let re_global_zero = Regex::new(r#"(?m)^[ \t]*"0"[ \t]*$"#).unwrap();
    if !re_global_zero.is_match(&new_inner) {
        let indent = Regex::new(r#"(?m)^([ \t]*)"\d+"[ \t]*$"#)
            .unwrap()
            .captures(&new_inner)
            .map(|c| c[1].to_string())
            .unwrap_or_else(|| "\t\t\t\t\t".to_string());
        let global_block = format!(
            "\n{ind}\"0\"\n{ind}{{\n{ind}\t\"name\"\t\t\"{ge}\"\n{ind}\t\"config\"\t\t\"\"\n{ind}\t\"priority\"\t\t\"250\"\n{ind}}}",
            ind = indent,
            ge = latest_ge
        );
        new_inner.insert_str(0, &global_block);
    }

    let mut out = String::with_capacity(text.len() + 128);
    out.push_str(&text[..open_idx + 1]);
    out.push_str(&new_inner);
    out.push_str(&text[close_idx..]);
    Ok(out)
}

/// Applies a user-requested diagnostic fix to `shortcuts.vdf` (ALWAYS creates a timestamped backup first).
pub fn apply_diagnostic_fix(fix_action: &str) -> Result<String> {
    if fix_action == "cleanup_old_ge_proton" {
        if crate::features::mover::is_steam_running_exact() {
            return Err(anyhow!(
                "Feche a Steam primeiro (aguarde seus downloads terminarem) para atualizar config.vdf e limpar o GE-Proton com segurança."
            ));
        }
        let ge_versions: Vec<String> = list_proton_versions()
            .into_iter()
            .filter(|v| v.starts_with("GE-Proton"))
            .collect();
        if ge_versions.len() <= 1 {
            return Ok("Já existe apenas a versão mais recente do GE-Proton instalada.".into());
        }
        let latest = &ge_versions[0];
        let old = &ge_versions[1..];

        let cfg_path = steam_root().join("config/config.vdf");
        if cfg_path.exists() {
            let raw = fs::read_to_string(&cfg_path)?;
            let updated = migrate_config_vdf_to_latest_ge(&raw, latest)?;
            let ts = Utc::now().format("%Y%m%d_%H%M%S").to_string();
            let bak = cfg_path.with_file_name(format!("config.vdf.bak.{}", ts));
            fs::copy(&cfg_path, &bak)?;
            let tmp = cfg_path.with_file_name("config.vdf.tmp");
            fs::write(&tmp, updated)?;
            fs::rename(&tmp, &cfg_path)?;
        }

        let compat_dir = steam_root().join("compatibilitytools.d");
        let mut removed = 0usize;
        let mut freed_bytes = 0u64;
        for ver in old {
            let p = compat_dir.join(ver);
            if p.is_dir() {
                freed_bytes += dir_size_bytes(&p);
                fs::remove_dir_all(&p)?;
                removed += 1;
            }
        }
        let freed_gb = freed_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
        return Ok(format!(
            "Steam unificada em {} e {} versões antigas removidas ({:.1} GB liberados).",
            latest, removed, freed_gb
        ));
    }

    let mut root = read_shortcuts_raw()?;
    let mut changed = false;
    let mut summary = String::new();

    let sc_pos = root
        .iter()
        .position(|(k, _)| k.eq_ignore_ascii_case("shortcuts"))
        .ok_or_else(|| anyhow!("Seção shortcuts não encontrada"))?;

    let VdfValue::Map(ref mut sc_map) = root[sc_pos].1 else {
        return Err(anyhow!("Formato inesperado em shortcuts.vdf"));
    };

    if let Some(appid_str) = fix_action.strip_prefix("fix_stale_mount:") {
        let target_appid: u32 = appid_str.parse()?;
        let re_seg = Regex::new(r"(/run/media/[^/]+/)([^/]+)").unwrap();

        for (_, val) in sc_map.iter_mut() {
            let VdfValue::Map(ref mut item) = val else { continue };
            let appid = item.iter().find_map(|(k, v)| {
                if k.eq_ignore_ascii_case("appid") {
                    if let VdfValue::Int(n) = v { Some(*n) } else { None }
                } else { None }
            });
            if appid != Some(target_appid) {
                continue;
            }
            for field in ["Exe", "StartDir", "LaunchOptions"] {
                if let Some(orig) = vdf_get_str(item, field).map(|s| s.to_string()) {
                    let fixed = re_seg.replace_all(&orig, |caps: &regex::Captures| {
                        let prefix = &caps[1];
                        let seg = &caps[2];
                        let full = format!("{}{}", prefix, seg);
                        if let Some((clean_id, true)) = extract_drive_segment_from_path(&full) {
                            format!("{}{}", prefix, clean_id)
                        } else {
                            full
                        }
                    });
                    if fixed != orig {
                        vdf_set_str(item, field, fixed.to_string());
                        changed = true;
                    }
                }
            }
            summary = format!(
                "Atalho '{}' corrigido (removido sufixo duplicado do UUID).",
                vdf_get_str(item, "AppName").unwrap_or("jogo")
            );
        }
    } else if let Some(appid_str) = fix_action.strip_prefix("fix_ryujinx_id:") {
        let target_appid: u32 = appid_str.parse()?;
        for (_, val) in sc_map.iter_mut() {
            let VdfValue::Map(ref mut item) = val else { continue };
            let appid = item.iter().find_map(|(k, v)| {
                if k.eq_ignore_ascii_case("appid") {
                    if let VdfValue::Int(n) = v { Some(*n) } else { None }
                } else { None }
            });
            if appid != Some(target_appid) {
                continue;
            }
            for field in ["Exe", "LaunchOptions"] {
                if let Some(orig) = vdf_get_str(item, field).map(|s| s.to_string()) {
                    if orig.contains("org.ryujinx.Ryujinx") {
                        let fixed = orig.replace("org.ryujinx.Ryujinx", "io.github.ryubing.Ryujinx");
                        vdf_set_str(item, field, fixed);
                        changed = true;
                    }
                }
            }
            summary = format!(
                "Atalho '{}' atualizado para io.github.ryubing.Ryujinx!",
                vdf_get_str(item, "AppName").unwrap_or("jogo")
            );
        }
    } else {
        return Err(anyhow!("Ação de correção desconhecida: {}", fix_action));
    }

    if !changed {
        return Ok("Nenhuma alteração necessária (atalho já estava corrigido).".into());
    }

    let backup = write_shortcuts_with_backup(&root)?;
    Ok(format!("{} Backup salvo em: {}", summary, backup.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_config_vdf_compat_tool_mapping_to_latest_ge() {
        let sample = r#""InstallConfigStore"
{
	"Software"
	{
		"Valve"
		{
			"Steam"
			{
				"OtherKey"		"GE-Proton11-7-x86_64"
				"CompatToolMapping"
				{
					"979690"
					{
						"name"		"GE-Proton11-7-x86_64"
						"config"		""
						"priority"		"250"
					}
					"3894054757"
					{
						"name"		"GE-Proton11-12-x86_64"
						"config"		""
						"priority"		"250"
					}
				}
			}
		}
	}
}
"#;
        let out = migrate_config_vdf_to_latest_ge(sample, "GE-Proton11-19-x86_64").unwrap();
        // Outside CompatToolMapping untouched
        assert!(out.contains(r#""OtherKey"		"GE-Proton11-7-x86_64""#));
        // Inside CompatToolMapping upgraded + global "0" inserted
        assert!(out.contains("\"0\""));
        assert!(!out.contains("\"name\"\t\t\"GE-Proton11-7-x86_64\""));
        assert!(!out.contains("\"name\"\t\t\"GE-Proton11-12-x86_64\""));
        assert_eq!(out.matches("\"name\"\t\t\"GE-Proton11-19-x86_64\"").count(), 3);
    }
}
