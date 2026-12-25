//! goldendive desktop shell host (Tauri 2).
//! Commands are intentionally typed and honest: helper/relay status are read-only
//! Unix-socket probes (live-or-unavailable, no helper start/relay arm), permission
//! preflight is a real read-only macOS probe, and panel specs come from gd-desktop.
//! The session lifecycle remains a documented stub.

pub mod panel_specs;
pub mod permissions;
pub mod probe;
pub mod status;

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
            status::backend_status,
            status::app_version,
            status::helper_health,
            status::relay_state,
            permissions::permission_status,
            panel_specs::panel_specs,
        ])
        .run(tauri::generate_context!())
        .expect("error while building tauri application");
}
