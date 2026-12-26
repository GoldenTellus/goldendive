//! Tauri command surface for the desktop voice service (`voice://event`).

use std::sync::Arc;

use tauri::{AppHandle, Emitter, State};

use crate::consent::ConsentService;
use crate::session::{SessionService, SESSION_STATE_EVENT};
use crate::voice::dispatch::{dispatch_turns, VoiceDispatchRequest, VoiceDispatchView};
use crate::voice::error::VoiceError;
use crate::voice::service::VoiceService;
use crate::voice::types::{
    VoiceEventView, VoiceOutcomeView, VoiceStartRequest, VoiceStatusView, VoiceTurnView,
};

pub const VOICE_EVENT: &str = "voice://event";

fn emit_events(app: &AppHandle, events: &[VoiceEventView]) {
    for event in events {
        let _ = app.emit(VOICE_EVENT, event);
    }
}

async fn run_blocking<F>(
    app: AppHandle,
    service: Arc<VoiceService>,
    work: F,
) -> Result<VoiceOutcomeView, VoiceError>
where
    F: FnOnce(&VoiceService) -> Result<VoiceOutcomeView, VoiceError> + Send + 'static,
{
    let result = tauri::async_runtime::spawn_blocking(move || work(&service))
        .await
        .map_err(|_| VoiceError::internal("voice command task failed"))?;
    if let Ok(outcome) = &result {
        emit_events(&app, &outcome.events);
    }
    result
}

/// Tauri command: current voice engine status (no auto-start).
#[tauri::command]
pub async fn voice_status(
    service: State<'_, Arc<VoiceService>>,
) -> Result<VoiceStatusView, VoiceError> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.status())
        .await
        .map_err(|_| VoiceError::internal("voice_status task failed"))
}

fn require_voice_consent(consent: &ConsentService) -> Result<(), VoiceError> {
    let status = consent.status();
    if status.valid {
        return Ok(());
    }
    Err(VoiceError::new(
        403,
        "consent_required",
        status.error.unwrap_or_else(|| {
            "first-use disclosure consent is required before voice capture".into()
        }),
    ))
}

/// Tauri command: start a voice session (helper capture + cloud STT + helper TTS).
#[tauri::command]
pub async fn voice_start(
    app: AppHandle,
    service: State<'_, Arc<VoiceService>>,
    consent: State<'_, Arc<ConsentService>>,
    request: Option<VoiceStartRequest>,
) -> Result<VoiceOutcomeView, VoiceError> {
    require_voice_consent(consent.inner())?;
    let service = service.inner().clone();
    let request = request.unwrap_or_default();
    run_blocking(app, service, move |service| service.start(request)).await
}

/// Tauri command: poll bounded capture frames/events (empty when idle).
#[tauri::command]
pub async fn voice_poll(
    app: AppHandle,
    service: State<'_, Arc<VoiceService>>,
) -> Result<VoiceOutcomeView, VoiceError> {
    let service = service.inner().clone();
    run_blocking(app, service, move |service| Ok(service.poll())).await
}

/// Tauri command: gracefully stop capture/TTS/playback (idempotent).
#[tauri::command]
pub async fn voice_stop(
    app: AppHandle,
    service: State<'_, Arc<VoiceService>>,
) -> Result<VoiceOutcomeView, VoiceError> {
    let service = service.inner().clone();
    run_blocking(app, service, move |service| Ok(service.stop())).await
}

/// Tauri command: cancel capture/utterance/TTS/playback immediately (idempotent).
#[tauri::command]
pub async fn voice_cancel(
    app: AppHandle,
    service: State<'_, Arc<VoiceService>>,
) -> Result<VoiceOutcomeView, VoiceError> {
    let service = service.inner().clone();
    run_blocking(app, service, move |service| Ok(service.cancel())).await
}

/// Tauri command: push-to-talk press/release.
#[tauri::command]
pub async fn voice_ptt(
    app: AppHandle,
    service: State<'_, Arc<VoiceService>>,
    pressed: bool,
) -> Result<VoiceOutcomeView, VoiceError> {
    let service = service.inner().clone();
    run_blocking(app, service, move |service| Ok(service.set_ptt(pressed))).await
}

/// Tauri command: speak bounded text via helper AVSpeech TTS.
#[tauri::command]
pub async fn voice_speak(
    app: AppHandle,
    service: State<'_, Arc<VoiceService>>,
    text: String,
) -> Result<VoiceOutcomeView, VoiceError> {
    let service = service.inner().clone();
    run_blocking(app, service, move |service| service.speak(&text)).await
}

/// Tauri command: drain bounded, redacted finalized voice turns for display.
#[tauri::command]
pub async fn voice_take_turns(
    service: State<'_, Arc<VoiceService>>,
) -> Result<Vec<VoiceTurnView>, VoiceError> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.take_turns())
        .await
        .map_err(|_| VoiceError::internal("voice_take_turns task failed"))
}

/// Tauri command: dispatch finalized voice turns through the session service
/// (dry-run default, background explicit, drive rejected). Per-turn session
/// errors are returned in the result; request errors reject before draining.
#[tauri::command]
pub async fn voice_dispatch_turns(
    app: AppHandle,
    voice: State<'_, Arc<VoiceService>>,
    session: State<'_, Arc<SessionService>>,
    mode: Option<String>,
    apps: Option<Vec<String>>,
    turn_ids: Option<Vec<u64>>,
) -> Result<VoiceDispatchView, VoiceError> {
    let voice = voice.inner().clone();
    let session = session.inner().clone();
    let request = VoiceDispatchRequest {
        mode,
        apps,
        turn_ids,
    };
    let (result, event) = tauri::async_runtime::spawn_blocking(move || {
        let result = dispatch_turns(&voice, &session, request);
        let event = result.as_ref().ok().map(|_| session.session_state());
        (result, event)
    })
    .await
    .map_err(|_| VoiceError::internal("voice_dispatch_turns task failed"))?;
    if let Some(event) = event {
        let _ = app.emit(SESSION_STATE_EVENT, &event);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(std::path::PathBuf);
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn voice_start_consent_gate_blocks_until_recorded() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("gd-voice-consent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        let temp = TempDir(dir);
        let consent = ConsentService::with_path(temp.0.join("consent.json"));
        let error = require_voice_consent(&consent).unwrap_err();
        assert_eq!(error.status, 403);
        assert_eq!(error.code, "consent_required");
        consent
            .record(
                vec!["api.openai.com".into()],
                crate::consent::DISCLOSURE_VERSION,
            )
            .unwrap();
        assert!(require_voice_consent(&consent).is_ok());
    }
}
