//! goldendive desktop shell host (Tauri 2).
//! Commands are intentionally typed and honest: helper/relay status are read-only
//! Unix-socket probes (live-or-unavailable, no helper start/relay arm), permission
//! preflight is a real read-only macOS probe, panel specs come from gd-desktop,
//! secondary panel windows are real Tauri WebView windows with documented native
//! limitations, and the in-process session service wires `/agent/task` through
//! gd-mcp ControlPlane/LiveRuntimeBackend to the helper socket (dry-run default).

pub mod panel_specs;
pub mod panel_windows;
pub mod permissions;
pub mod probe;
pub mod session;
pub mod status;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(panel_windows::PanelManager::default())
        .manage(std::sync::Arc::new(
            session::SessionService::from_environment(),
        ))
        .setup(|app| {
            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }
            panel_windows::install_main_cleanup(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            status::backend_status,
            status::app_version,
            status::helper_health,
            status::relay_state,
            permissions::permission_status,
            panel_specs::panel_specs,
            panel_windows::panel_state,
            panel_windows::open_panel,
            panel_windows::close_panel,
            panel_windows::hide_panels,
            panel_windows::set_panel_click_through,
            session::commands::session_status,
            session::commands::submit_task,
            session::commands::approve_task,
            session::commands::stop_task,
            session::commands::task_status,
            session::commands::task_history,
            session::commands::list_pending_approval,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app_handle, event| {
            if matches!(
                event,
                tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit
            ) {
                panel_windows::cleanup_panels(app_handle);
            }
        });
}
