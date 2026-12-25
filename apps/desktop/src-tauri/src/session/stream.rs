//! Streaming progress events for desktop session tasks (`session://step`).
//!
//! Each event mirrors a `gd_core::EngineEvent` with the owning task id. Events
//! never contain step arguments, typed text or secrets: only ids, op names,
//! effects, routes and structured error codes.

use std::sync::Arc;

use gd_core::{effect_name, EngineEvent, EventSink, WaitOutcome};
use serde::Serialize;
use tauri::Emitter;

pub const SESSION_STEP_EVENT: &str = "session://step";

/// Progress event emitted while a desktop task plan executes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionStepEvent {
    pub task_id: String,
    pub event: String,
    pub plan_id: Option<String>,
    pub cursor: Option<String>,
    pub step_id: Option<String>,
    pub op: Option<String>,
    pub index: Option<usize>,
    pub mode: Option<String>,
    pub step_count: Option<usize>,
    pub effect: Option<String>,
    pub ok: Option<bool>,
    pub route: Option<String>,
    pub error_code: Option<String>,
    pub attempt: Option<u32>,
    pub backoff_ms: Option<u64>,
    pub timeout_ms: Option<u64>,
    pub outcome: Option<String>,
    pub timed_out: Option<bool>,
    pub aborted: Option<bool>,
    pub steps_run: Option<usize>,
    pub app: Option<String>,
    pub reason: Option<String>,
}

impl SessionStepEvent {
    fn new(task_id: &str, event: &str) -> Self {
        Self {
            task_id: task_id.to_string(),
            event: event.to_string(),
            plan_id: None,
            cursor: None,
            step_id: None,
            op: None,
            index: None,
            mode: None,
            step_count: None,
            effect: None,
            ok: None,
            route: None,
            error_code: None,
            attempt: None,
            backoff_ms: None,
            timeout_ms: None,
            outcome: None,
            timed_out: None,
            aborted: None,
            steps_run: None,
            app: None,
            reason: None,
        }
    }
}

fn wait_outcome_name(outcome: WaitOutcome) -> &'static str {
    match outcome {
        WaitOutcome::Matched => "matched",
        WaitOutcome::TimedOut => "timed_out",
        WaitOutcome::Aborted => "aborted",
    }
}

/// Map an engine event to the bounded desktop progress DTO.
pub fn map_engine_event(task_id: &str, event: &EngineEvent) -> SessionStepEvent {
    match event {
        EngineEvent::PlanStarted {
            plan_id,
            cursor,
            mode,
            step_count,
        } => {
            let mut out = SessionStepEvent::new(task_id, "plan_started");
            out.plan_id = Some(plan_id.clone());
            out.cursor = cursor.clone();
            out.mode = Some(mode.as_str().to_string());
            out.step_count = Some(*step_count);
            out
        }
        EngineEvent::PlanFinished {
            plan_id,
            effect,
            timed_out,
            aborted,
            steps_run,
        } => {
            let mut out = SessionStepEvent::new(task_id, "plan_finished");
            out.plan_id = Some(plan_id.clone());
            out.effect = Some(effect_name(*effect).to_string());
            out.timed_out = Some(*timed_out);
            out.aborted = Some(*aborted);
            out.steps_run = Some(*steps_run);
            out
        }
        EngineEvent::StepStarted {
            plan_id,
            step_id,
            op,
            index,
        } => {
            let mut out = SessionStepEvent::new(task_id, "step_started");
            out.plan_id = Some(plan_id.clone());
            out.step_id = Some(step_id.clone());
            out.op = Some(op.clone());
            out.index = Some(*index);
            out
        }
        EngineEvent::StepFinished {
            plan_id,
            step_id,
            op,
            index,
            effect,
            ok,
            route,
            error_code,
        } => {
            let mut out = SessionStepEvent::new(task_id, "step_finished");
            out.plan_id = Some(plan_id.clone());
            out.step_id = Some(step_id.clone());
            out.op = Some(op.clone());
            out.index = Some(*index);
            out.effect = Some(effect_name(*effect).to_string());
            out.ok = Some(*ok);
            out.route = route.clone();
            out.error_code = error_code.clone();
            out
        }
        EngineEvent::StepRetry {
            plan_id,
            step_id,
            attempt,
            error_code,
            backoff_ms,
        } => {
            let mut out = SessionStepEvent::new(task_id, "step_retry");
            out.plan_id = Some(plan_id.clone());
            out.step_id = Some(step_id.clone());
            out.attempt = Some(*attempt);
            out.error_code = Some(error_code.clone());
            out.backoff_ms = Some(*backoff_ms);
            out
        }
        EngineEvent::WaitStarted {
            plan_id,
            step_id,
            timeout_ms,
            ..
        } => {
            let mut out = SessionStepEvent::new(task_id, "wait_started");
            out.plan_id = Some(plan_id.clone());
            out.step_id = step_id.clone();
            out.timeout_ms = Some(*timeout_ms);
            out
        }
        EngineEvent::WaitFinished {
            plan_id,
            step_id,
            outcome,
        } => {
            let mut out = SessionStepEvent::new(task_id, "wait_finished");
            out.plan_id = Some(plan_id.clone());
            out.step_id = step_id.clone();
            out.outcome = Some(wait_outcome_name(*outcome).to_string());
            out
        }
        EngineEvent::PlanCancelled { plan_id, reason } => {
            let mut out = SessionStepEvent::new(task_id, "plan_cancelled");
            out.plan_id = Some(plan_id.clone());
            out.reason = Some(reason.clone());
            out
        }
        EngineEvent::Reset {
            plan_id,
            app,
            reason,
        } => {
            let mut out = SessionStepEvent::new(task_id, "reset");
            out.plan_id = Some(plan_id.clone());
            out.app = app.clone();
            out.reason = Some(reason.clone());
            out
        }
    }
}

/// Sink abstraction so the runtime can stream progress without depending on
/// Tauri in unit tests.
pub trait SessionEventSink: Send + Sync {
    fn emit(&self, event: &SessionStepEvent);
}

/// Bridge from engine events to the desktop `session://step` Tauri event.
pub struct TauriSessionEventSink {
    app: tauri::AppHandle,
}

impl TauriSessionEventSink {
    pub fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

impl SessionEventSink for TauriSessionEventSink {
    fn emit(&self, event: &SessionStepEvent) {
        let _ = self.app.emit(SESSION_STEP_EVENT, event);
    }
}

/// Per-task adapter passed to `RunOptions::events`.
pub struct TaskEventSink {
    task_id: String,
    sink: Arc<dyn SessionEventSink>,
}

impl TaskEventSink {
    pub fn new(task_id: impl Into<String>, sink: Arc<dyn SessionEventSink>) -> Self {
        Self {
            task_id: task_id.into(),
            sink,
        }
    }
}

impl EventSink for TaskEventSink {
    fn emit(&self, event: &EngineEvent) {
        self.sink.emit(&map_engine_event(&self.task_id, event));
    }
}

#[cfg(test)]
#[path = "stream_tests.rs"]
mod tests;
