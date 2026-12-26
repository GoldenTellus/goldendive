//! goldendive desktop shell host (Tauri 2).
//! Commands are intentionally typed and honest: helper/relay status are read-only
//! Unix-socket probes (live-or-unavailable, no helper start/relay arm), permission
//! preflight is a real read-only macOS probe, panel specs come from gd-desktop,
//! secondary panel windows are real Tauri WebView windows with documented native
//! limitations, and the in-process session service wires `/agent/task` through
//! gd-mcp ControlPlane/LiveRuntimeBackend to the helper socket (dry-run default).

pub mod browser_settings;
pub mod connected_agents;
pub mod consent;
pub mod diagnostics_export;
pub mod helper;
pub mod memory_settings;
pub mod panel_native;
pub mod panel_specs;
pub mod panel_windows;
pub mod permissions;
pub mod probe;
pub mod provider_config;
pub mod session;
pub mod skills_settings;
pub mod status;
pub mod traces_settings;
pub mod voice;

use std::sync::Arc;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let helper_manager = Arc::new(helper::HelperManager::from_environment());
    let mut session_service =
        session::SessionService::from_environment_with_auth(helper_manager.shared_auth());
    if let Some(store) = session::open_default_task_store() {
        session_service = session_service.with_task_store(store);
    }
    let consent_service = Arc::new(consent::ConsentService::from_environment());
    let diagnostics_export =
        Arc::new(diagnostics_export::DiagnosticsExportService::from_environment());
    session_service = session_service.with_consent(consent_service.clone());
    let session_service = Arc::new(session_service);
    let memory_settings = Arc::new(memory_settings::from_environment());
    let browser_settings = Arc::new(browser_settings::BrowserSettingsService::from_environment());
    let traces_settings = Arc::new(traces_settings::TraceSettingsService::from_environment());
    let connected_agents = Arc::new(connected_agents::ConnectedAgentsService::from_environment());
    let skills_settings = Arc::new(skills_settings::SkillsSettingsService::from_environment());
    let voice_service = Arc::new(voice::VoiceService::from_environment_with_auth(
        helper_manager.shared_auth(),
    ));
    let provider_config = Arc::new(provider_config::from_environment());
    tauri::Builder::default()
        .manage(panel_windows::PanelManager::default())
        .manage(session_service)
        .manage(voice_service)
        .manage(helper_manager)
        .manage(provider_config)
        .manage(consent_service)
        .manage(diagnostics_export)
        .manage(memory_settings)
        .manage(browser_settings)
        .manage(traces_settings)
        .manage(connected_agents)
        .manage(skills_settings)
        .setup(|app| {
            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }
            panel_windows::install_main_cleanup(app.handle());
            if let Some(service) = app.try_state::<Arc<session::SessionService>>() {
                let handle = app.handle().clone();
                service
                    .inner()
                    .set_event_sink(Arc::new(session::TauriSessionEventSink::new(handle)));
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
            panel_windows::panel_state,
            panel_windows::panel_monitors,
            panel_windows::open_panel,
            panel_windows::close_panel,
            panel_windows::hide_panels,
            panel_windows::set_panel_click_through,
            panel_native::panel_native_probe,
            session::commands::session_status,
            session::commands::submit_task,
            session::commands::approve_task,
            session::commands::stop_task,
            session::commands::task_status,
            session::commands::task_history,
            session::commands::list_pending_approval,
            helper::commands::helper_start,
            helper::commands::helper_stop,
            helper::commands::helper_status,
            provider_config::commands::provider_config_get,
            provider_config::commands::provider_config_save,
            consent::commands::consent_status,
            consent::commands::consent_record,
            consent::commands::consent_revoke,
            diagnostics_export::diagnostics_export,
            memory_settings::commands::memory_settings_get,
            memory_settings::commands::memory_settings_gc,
            memory_settings::commands::memory_settings_clear,
            browser_settings::commands::browser_settings_get,
            browser_settings::commands::browser_settings_set,
            browser_settings::commands::browser_settings_ack,
            browser_settings::commands::browser_settings_mcp_grant,
            traces_settings::commands::traces_settings_get,
            connected_agents::commands::connected_agents_get,
            skills_settings::commands::skills_settings_get,
            skills_settings::commands::skills_settings_read,
            voice::commands::voice_status,
            voice::commands::voice_start,
            voice::commands::voice_poll,
            voice::commands::voice_stop,
            voice::commands::voice_cancel,
            voice::commands::voice_ptt,
            voice::commands::voice_speak,
            voice::commands::voice_take_turns,
            voice::commands::voice_dispatch_turns,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app_handle, event| {
            if matches!(
                event,
                tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit
            ) {
                panel_windows::cleanup_panels(app_handle);
                if let Some(manager) = app_handle.try_state::<Arc<helper::HelperManager>>() {
                    // Stop only a helper started by this app; external helpers are left alone.
                    manager.inner().stop_on_exit();
                }
            }
        });
}
