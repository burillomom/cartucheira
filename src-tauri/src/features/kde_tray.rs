use ksni::{menu::StandardItem, MenuItem, Tray, TrayService};
use tauri::{AppHandle, Manager};

struct CartridgeTray {
    app: AppHandle,
}

impl Tray for CartridgeTray {
    fn id(&self) -> String {
        "cartucheira".into()
    }

    fn icon_name(&self) -> String {
        "drive-removable-media".into()
    }

    fn title(&self) -> String {
        "Cartucheira".into()
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        if let Some(w) = self.app.get_webview_window("main") {
            let _ = w.show();
            let _ = w.set_focus();
        }
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        vec![
            StandardItem {
                label: "Abrir Cartucheira".into(),
                icon_name: "applications-games".into(),
                activate: Box::new(|this: &mut Self| {
                    if let Some(w) = this.app.get_webview_window("main") {
                        let _ = w.show();
                        let _ = w.set_focus();
                    }
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Abrir Steam Console Mode".into(),
                icon_name: "input-gaming".into(),
                activate: Box::new(|_| {
                    let _ = std::process::Command::new("steam").arg("-bigpicture").spawn();
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Sair".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|this: &mut Self| {
                    this.app.exit(0);
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

/// Pure-Rust KDE Plasma StatusNotifierItem tray icon (no libayatana-appindicator3 needed!).
pub fn spawn_kde_tray(app: AppHandle) {
    std::thread::spawn(move || {
        let service = TrayService::new(CartridgeTray { app });
        let _handle = service.spawn();
        loop {
            std::thread::park();
        }
    });
}
