//! Tauri command surface for the desktop voice service (`voice://event`).

use std::sync::Arc;

use tauri::{AppHandle, Emitter, State};

use crate::voice::error::VoiceError;
use crate::voice::service::VoiceService;
use crate::voice::types::{VoiceEventView, VoiceOutcomeView, VoiceStartRequest, VoiceStatusView};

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

/// Tauri command: start a voice session (helper capture + cloud STT + helper TTS).
#[tauri::command]
pub async fn voice_start(
    app: AppHandle,
    service: State<'_, Arc<VoiceService>>,
    request: Option<VoiceStartRequest>,
) -> Result<VoiceOutcomeView, VoiceError> {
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
