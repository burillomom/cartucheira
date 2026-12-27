use crate::db::Database;
use crate::features::launcher::launch_game;
use crate::hardware::drives::list_live_partitions;
use std::collections::HashMap;
use std::sync::Arc;
use zbus::{interface, ConnectionBuilder};

struct KRunnerProvider {
    db: Arc<Database>,
}

#[interface(name = "org.kde.krunner1")]
impl KRunnerProvider {
    async fn actions(&self) -> Vec<(String, String, String)> {
        vec![("play".into(), "Jogar".into(), "media-playback-start".into())]
    }

    #[zbus(name = "Match")]
    async fn match_(&self, query: String) -> Vec<(String, String, String, i32, f64, HashMap<String, zbus::zvariant::OwnedValue>)> {
        let q = query.trim().to_lowercase();
        if q.len() < 2 {
            return Vec::new();
        }
        let games = self.db.load_games().unwrap_or_default();
        let drives = self.db.load_drives().unwrap_or_default();
        let live_ids: std::collections::HashSet<String> = list_live_partitions()
            .into_iter()
            .filter(|p| p.mountpoint.is_some())
            .filter_map(|p| {
                if p.is_internal {
                    Some("internal".into())
                } else {
                    p.uuid.or_else(|| p.label.map(|l| format!("label:{}", l)))
                }
            })
            .collect();

        let drive_map: HashMap<String, String> = drives
            .into_iter()
            .map(|d| (d.id, d.nickname))
            .collect();

        games
            .into_iter()
            .filter(|g| g.title.to_lowercase().contains(&q))
            .take(8)
            .map(|g| {
                let online = g.drive_id == "internal" || live_ids.contains(&g.drive_id);
                let status = if online { "🟢 Plugado" } else { "⚪ Offline" };
                let dname = drive_map.get(&g.drive_id).map(|s| s.as_str()).unwrap_or("Externo");
                let mut props: HashMap<String, zbus::zvariant::OwnedValue> = HashMap::new();
                if let Ok(v) = zbus::zvariant::OwnedValue::try_from(
                    zbus::zvariant::Value::from(format!("{} • {} ({})", status, dname, g.source)),
                ) {
                    props.insert("subtext".into(), v);
                }
                let relevance = if g.title.to_lowercase().starts_with(&q) { 1.0 } else { 0.8 };
                (
                    g.id,
                    g.title,
                    if online { "applications-games".into() } else { "drive-removable-media".into() },
                    100, // ExactMatch / Helper
                    relevance,
                    props,
                )
            })
            .collect()
    }

    async fn run(&self, match_id: String, _action_id: String) {
        let games = self.db.load_games().unwrap_or_default();
        let drives = self.db.load_drives().unwrap_or_default();
        if let Some(g) = games.into_iter().find(|g| g.id == match_id) {
            let mut drive = drives.into_iter().find(|d| d.id == g.drive_id);
            if let Some(ref mut d) = drive {
                if let Some(live) = list_live_partitions().into_iter().find(|p| {
                    (d.is_internal && p.is_internal)
                        || (p.uuid.is_some() && p.uuid == d.uuid)
                        || (p.label.is_some() && p.label == d.label)
                }) {
                    d.is_online = true;
                    d.is_mounted = live.mountpoint.is_some();
                    d.current_mount_point = live.mountpoint;
                }
            }
            let _ = launch_game(&g, drive.as_ref(), true, Some(self.db.clone()));
        }
    }
}

pub fn spawn_krunner_service(db: Arc<Database>) {
    tauri::async_runtime::spawn(async move {
        let res = ConnectionBuilder::session()
            .and_then(|b| b.name("io.cartucheira.KRunner"))
            .and_then(|b| b.serve_at("/krunner", KRunnerProvider { db }));
        if let Ok(builder) = res {
            match builder.build().await {
                Ok(_conn) => {
                    loop {
                        tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
                    }
                }
                Err(e) => eprintln!("[cartucheira] KRunner D-Bus skipped: {}", e),
            }
        }
    });
}
