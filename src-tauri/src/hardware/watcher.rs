use crate::db::Database;
use crate::hardware::drives::{list_live_partitions, mount_drive, send_kde_notification, update_stable_symlink};
use futures_util::StreamExt;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use zbus::{Connection, MatchRule, MessageStream};

/// Spawns a background Tokio task watching `org.freedesktop.UDisks2` over D-Bus.
/// On hotplug/unplug events, debounces 350ms, auto-mounts registered drives if enabled,
/// updates stable symlinks, notifies KDE Plasma, and emits `drives-changed` to the frontend.
pub fn spawn_udisks_watcher(app: AppHandle, db: Arc<Database>) {
    tauri::async_runtime::spawn(async move {
        let conn = match Connection::system().await {
            Ok(c) => c,
            Err(e) => {
                eprintln!("[cartucheira] D-Bus system connection unavailable: {}", e);
                return;
            }
        };

        let rule_added = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender("org.freedesktop.UDisks2")
            .ok()
            .and_then(|b| b.interface("org.freedesktop.DBus.ObjectManager").ok())
            .and_then(|b| b.member("InterfacesAdded").ok())
            .map(|b| b.build());

        let Some(rule) = rule_added else { return };
        let Ok(mut stream) = MessageStream::for_match_rule(rule, &conn, None).await else {
            // Fallback: listen to all UDisks2 signals if ObjectManager rule fails
            let _ = app.emit("drives-changed", "init");
            return;
        };

        let mut last_online_ids: std::collections::HashSet<String> = list_live_partitions()
            .into_iter()
            .filter_map(|p| p.uuid.or_else(|| p.label.map(|l| format!("label:{}", l))))
            .collect();

        while let Some(_msg) = stream.next().await {
            tokio::time::sleep(Duration::from_millis(350)).await;
            let live = list_live_partitions();
            let saved_drives = db.load_drives().unwrap_or_default();

            let mut current_ids = std::collections::HashSet::new();
            for part in &live {
                let id = if part.is_internal {
                    "internal".to_string()
                } else if let Some(ref u) = part.uuid {
                    u.clone()
                } else if let Some(ref l) = part.label {
                    format!("label:{}", l)
                } else {
                    continue;
                };
                current_ids.insert(id.clone());

                if !last_online_ids.contains(&id) && !part.is_internal {
                    if let Some(d) = saved_drives.iter().find(|sd| sd.id == id) {
                        if d.auto_mount && part.mountpoint.is_none() {
                            let target = d.uuid.as_deref().unwrap_or(&part.block_device);
                            if mount_drive(target).is_ok() {
                                send_kde_notification(
                                    &format!("{} conectado", d.nickname),
                                    "Cartucheira montou o SSD automaticamente. Jogos prontos!",
                                );
                            }
                        } else {
                            send_kde_notification(
                                &format!("{} conectado", d.nickname),
                                "Jogos deste SSD agora estão disponíveis.",
                            );
                        }
                    }
                }

                if let Some(ref mp) = part.mountpoint {
                    let _ = update_stable_symlink(&id, mp);
                }
            }

            last_online_ids = current_ids;
            let _ = app.emit("drives-changed", serde_json::json!({ "ts": chrono::Utc::now().to_rfc3339() }));
        }
    });
}
