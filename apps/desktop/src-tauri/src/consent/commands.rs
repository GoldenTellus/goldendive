//! Tauri command surface for backend-persisted disclosure consent.

use std::sync::Arc;

use tauri::State;

use super::{ConsentError, ConsentService, ConsentStatusView};

/// Tauri command: read the backend consent state (missing/invalid/stale/ok).
#[tauri::command]
pub fn consent_status(service: State<'_, Arc<ConsentService>>) -> ConsentStatusView {
    service.status()
}

/// Tauri command: record explicit acknowledgement for the current disclosure.
#[tauri::command]
pub fn consent_record(
    service: State<'_, Arc<ConsentService>>,
    recipients: Vec<String>,
    disclosure_version: Option<u32>,
) -> Result<ConsentStatusView, ConsentError> {
    service.record(recipients, disclosure_version)
}

/// Tauri command: revoke consent (removes the backend record).
#[tauri::command]
pub fn consent_revoke(
    service: State<'_, Arc<ConsentService>>,
) -> Result<ConsentStatusView, ConsentError> {
    service.revoke()
}
