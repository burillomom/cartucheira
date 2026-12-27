//! cartucheira-gate: Smart Steam Console Mode launch shim.
//! Resolves a physical drive by UUID or label via `lsblk`, auto-mounts with `udisksctl` / `udev` if needed,
//! replaces `{MOUNT}` placeholders in the target command, and execs cleanly (zero FPS overhead!).
//! If the drive is unplugged, shows a TV-friendly `kdialog` prompt + critical KDE notification
//! and waits up to 90s for the user to plug it in — closing the dialog automatically once connected.

use serde::Deserialize;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Deserialize)]
struct LsblkOut {
    blockdevices: Vec<Dev>,
}

#[derive(Deserialize)]
struct Dev {
    kname: Option<String>,
    uuid: Option<String>,
    label: Option<String>,
    mountpoint: Option<String>,
    #[serde(default)]
    children: Vec<Dev>,
}

fn find_drive(target_id: &str) -> Option<(String, Option<String>)> {
    let out = Command::new("lsblk")
        .args(["-J", "-o", "KNAME,UUID,LABEL,MOUNTPOINT"])
        .output()
        .ok()?;
    let parsed: LsblkOut = serde_json::from_slice(&out.stdout).ok()?;
    let want_label = target_id.strip_prefix("label:");

    let mut stack: Vec<Dev> = parsed.blockdevices;
    while let Some(d) = stack.pop() {
        let matched = if let Some(lbl) = want_label {
            d.label.as_deref() == Some(lbl)
        } else {
            d.uuid
                .as_deref()
                .map(|u| u.eq_ignore_ascii_case(target_id))
                .unwrap_or(false)
        };
        if matched {
            let dev = format!("/dev/{}", d.kname.unwrap_or_default());
            return Some((dev, d.mountpoint.filter(|s| !s.is_empty())));
        }
        stack.extend(d.children);
    }
    None
}

fn close_dialog(dialog: &mut Option<Child>) {
    if let Some(mut child) = dialog.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn print_help() {
    println!(
        "cartucheira-gate — Porteiro inteligente de SSD para Steam Console Mode\n\n\
         Uso:\n  cartucheira-gate --drive <UUID|label:NOME> [--drive-name <APELIDO>] [--title <NOME>] [--timeout <SEG>] -- <COMANDO> [ARGS...]\n\n\
         Exemplo:\n  cartucheira-gate --drive \"11111111-2222-3333-4444-555555555555\" --drive-name \"SSD Emulators\" --title \"Game\" -- flatpak run io.github.ryubing.Ryujinx --fullscreen \"{{MOUNT}}/Nintendo Switch/ROMs/Game.nsp\""
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        print_help();
        return;
    }

    let mut drive_id: Option<String> = None;
    let mut drive_name: Option<String> = None;
    let mut title = "Jogo".to_string();
    let mut timeout_secs = 90u64;
    let mut cmd_args: Vec<String> = Vec::new();
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--" => {
                cmd_args = args[i + 1..].to_vec();
                break;
            }
            "--drive" if i + 1 < args.len() => {
                drive_id = Some(args[i + 1].clone());
                i += 2;
            }
            "--drive-name" if i + 1 < args.len() => {
                drive_name = Some(args[i + 1].clone());
                i += 2;
            }
            "--title" if i + 1 < args.len() => {
                title = args[i + 1].clone();
                i += 2;
            }
            "--timeout" if i + 1 < args.len() => {
                timeout_secs = args[i + 1].parse().unwrap_or(90);
                i += 2;
            }
            _ => i += 1,
        }
    }

    let Some(target_id) = drive_id else {
        eprintln!("[cartucheira-gate] Erro: --drive obrigatório.");
        std::process::exit(2);
    };
    let display_name = drive_name
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| target_id.clone());

    if cmd_args.is_empty() {
        eprintln!("[cartucheira-gate] Erro: nenhum comando após '--'.");
        std::process::exit(2);
    }

    let mut mount_point: Option<String> = None;
    let mut notified = false;
    let mut dialog: Option<Child> = None;
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);

    while Instant::now() < deadline {
        if let Some((dev, mp)) = find_drive(&target_id) {
            if let Some(m) = mp {
                mount_point = Some(m);
                break;
            }
            // Give udev/systemd a moment to auto-mount fixed /mnt/ssds/* entries first
            thread::sleep(Duration::from_millis(600));
            if let Some((_, Some(m))) = find_drive(&target_id) {
                mount_point = Some(m);
                break;
            }
            let _ = Command::new("udisksctl")
                .args(["mount", "-b", &dev, "--no-user-interaction"])
                .output();
            thread::sleep(Duration::from_millis(600));
            if let Some((_, Some(m))) = find_drive(&target_id) {
                mount_point = Some(m);
                break;
            }
        }

        // If the user manually closed the kdialog prompt, cancel launching cleanly
        if let Some(ref mut child) = dialog {
            if let Ok(Some(_)) = child.try_wait() {
                eprintln!("[cartucheira-gate] Cancelado pelo usuário.");
                std::process::exit(1);
            }
        }

        if !notified {
            let msg = format!(
                "Conecte o SSD '{}' para jogar {}.\n\nAguardando conexão (até {}s) — esta janela fecha sozinha assim que o SSD for reconhecido.",
                display_name, title, timeout_secs
            );
            let _ = Command::new("notify-send")
                .args([
                    "--urgency=critical",
                    "--app-name=Cartucheira",
                    "--icon=drive-removable-media",
                    &format!("Conecte o SSD para jogar {}", title),
                    &format!("Aguardando '{}' (até {}s)…", display_name, timeout_secs),
                ])
                .status();
            dialog = Command::new("kdialog")
                .args(["--title", "Cartucheira", "--msgbox", &msg])
                .spawn()
                .ok();
            notified = true;
        }
        thread::sleep(Duration::from_millis(500));
    }

    close_dialog(&mut dialog);

    let Some(mp) = mount_point else {
        eprintln!(
            "[cartucheira-gate] Timeout: SSD '{}' ({}) não foi conectado.",
            display_name, target_id
        );
        std::process::exit(1);
    };

    let resolved: Vec<String> = cmd_args
        .into_iter()
        .map(|a| a.replace("{MOUNT}", mp.trim_end_matches('/')))
        .collect();

    let err = Command::new(&resolved[0]).args(&resolved[1..]).exec();
    eprintln!(
        "[cartucheira-gate] Falha ao executar '{}': {}",
        resolved[0], err
    );
    std::process::exit(127);
}
