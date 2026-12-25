//! Tauri command surface for the desktop session service.

use std::sync::Arc;

use serde_json::Value;
use tauri::{AppHandle, Emitter, State};

use crate::session::error::SessionError;
use crate::session::service::SessionService;
use crate::session::types::{
    PendingApprovalView, SessionHistoryView, SessionStateEvent, SessionStatusView, SessionTaskView,
    StopTaskResult, SubmitTaskRequest,
};

pub const SESSION_STATE_EVENT: &str = "session://state";

fn emit_state(app: &AppHandle, event: &SessionStateEvent) {
    let _ = app.emit(SESSION_STATE_EVENT, event);
}

/// Accept `approve: "acts" | "none"` (control-plane contract) and booleans.
fn parse_approve(value: Option<Value>) -> Result<Option<String>, SessionError> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text)),
        Some(Value::Bool(true)) => Ok(Some("acts".into())),
        Some(Value::Bool(false)) => Ok(Some("none".into())),
        Some(_) => Err(SessionError::invalid("approve: must be 'acts' or 'none'")),
    }
}

async fn run_blocking<T, F>(
    app: AppHandle,
    service: Arc<SessionService>,
    work: F,
) -> Result<T, SessionError>
where
    T: Send + 'static,
    F: FnOnce(&SessionService) -> Result<T, SessionError> + Send + 'static,
{
    let (result, event) = tauri::async_runtime::spawn_blocking(move || {
        let result = work(&service);
        let event = service.session_state();
        (result, event)
    })
    .await
    .map_err(|_| SessionError::internal("session command task failed"))?;
    emit_state(&app, &event);
    result
}

/// Tauri command: helper/socket/mode/active task/queue/approval summary.
#[tauri::command]
pub async fn session_status(
    service: State<'_, Arc<SessionService>>,
) -> Result<SessionStatusView, SessionError> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.session_status())
        .await
        .map_err(|_| SessionError::internal("session_status task failed"))
}

/// Tauri command: submit a line-DSL (or model-planned prose) task.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn submit_task(
    app: AppHandle,
    service: State<'_, Arc<SessionService>>,
    instruction: String,
    apps: Option<Vec<String>>,
    mode: Option<String>,
    max_turns: Option<u64>,
    max_seconds: Option<u64>,
    approve: Option<Value>,
    approval_seconds: Option<u64>,
    drive_consent: Option<bool>,
) -> Result<SessionTaskView, SessionError> {
    let approve = parse_approve(approve)?;
    let request = SubmitTaskRequest {
        instruction,
        apps,
        mode,
        max_turns,
        max_seconds,
        approve,
        approval_seconds,
        drive_consent,
    };
    run_blocking(app, service.inner().clone(), move |service| {
        service.submit_task(request)
    })
    .await
}

/// Tauri command: allow or deny the active task's pending approval.
#[tauri::command]
pub async fn approve_task(
    app: AppHandle,
    service: State<'_, Arc<SessionService>>,
    approval_id: String,
    approved: bool,
) -> Result<SessionTaskView, SessionError> {
    run_blocking(app, service.inner().clone(), move |service| {
        service.approve_task(&approval_id, approved)
    })
    .await
}

/// Tauri command: stop the active task (or a specific task id).
#[tauri::command]
pub async fn stop_task(
    app: AppHandle,
    service: State<'_, Arc<SessionService>>,
    task_id: Option<String>,
) -> Result<StopTaskResult, SessionError> {
    run_blocking(app, service.inner().clone(), move |service| {
        service.stop_task(task_id)
    })
    .await
}

/// Tauri command: last 30 steps/receipts for a task (default: most recent).
#[tauri::command]
pub async fn task_status(
    service: State<'_, Arc<SessionService>>,
    task_id: Option<String>,
) -> Result<Option<SessionTaskView>, SessionError> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.task_status(task_id))
        .await
        .map_err(|_| SessionError::internal("task_status task failed"))?
}

/// Tauri command: bounded local task history (no raw instruction/typed text).
#[tauri::command]
pub async fn task_history(
    service: State<'_, Arc<SessionService>>,
) -> Result<SessionHistoryView, SessionError> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.task_history())
        .await
        .map_err(|_| SessionError::internal("task_history task failed"))?
}

/// Tauri command: pending approval for the active task, if any.
#[tauri::command]
pub async fn list_pending_approval(
    service: State<'_, Arc<SessionService>>,
) -> Result<Option<PendingApprovalView>, SessionError> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.list_pending_approval())
        .await
        .map_err(|_| SessionError::internal("list_pending_approval task failed"))?
}
