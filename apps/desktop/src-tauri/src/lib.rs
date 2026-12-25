//! goldendive desktop shell host (Tauri 2).
//! Commands are intentionally typed and honest: status/helper/relay are in-memory stubs,
//! while permission preflight is a real read-only macOS probe and panel specs come from gd-desktop.

pub mod panel_specs;
pub mod permissions;
pub mod stub;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            stub::backend_status,
            stub::app_version,
            stub::helper_health,
            stub::relay_state,
            permissions::permission_status,
            panel_specs::panel_specs,
        ])
        .run(tauri::generate_context!())
        .expect("error while building tauri application");
}
