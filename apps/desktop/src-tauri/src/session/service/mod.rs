//! In-process desktop session service.
//!
//! Wraps the gd-mcp `ControlPlane` (`/agent/task` state machine + validation)
//! and the desktop task runtime. Snapshots are mirrored into a bounded local
//! map for `task_status`, and persisted (when a TaskStore is attached) to the
//! SQLite `tasks`/`history` tables for `task_history` across restarts; no raw
//! instruction/typed text is stored.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex};

use gd_agent::TaskStore;
use gd_config::Config;
use gd_core::Executor;
use gd_mcp::{
    handle_control_request, parse_task_request, AgentTaskRuntime, ControlPlane,
    AGENT_TASK_APPROVE_PATH, AGENT_TASK_PATH, AGENT_TASK_STOP_PATH,
};
use gd_protocol::Mode;
use serde_json::{json, Map, Value};

use crate::consent::ConsentService;
use crate::helper::SharedHelperAuth;
use crate::probe;
use crate::session::error::SessionError;
use crate::session::planner::mode_from_str;
use crate::session::redact::Redactor;
use crate::session::runtime::DesktopTaskRuntime;
use crate::session::stream::SessionEventSink;
use crate::session::types::{
    SessionHistoryEntry, SessionTaskView, StopTaskResult, SubmitTaskRequest,
};

mod convert;
mod persist;
mod query;
mod snapshot;

pub use persist::open_default_task_store;

#[derive(Default)]
pub(crate) struct ServiceState {
    pub(super) tasks: HashMap<String, SessionTaskView>,
    pub(super) order: VecDeque<String>,
    pub(super) persisted: Vec<SessionHistoryEntry>,
    pub(super) persisted_terminal: HashSet<String>,
}

pub struct SessionService {
    runtime: Arc<DesktopTaskRuntime>,
    plane: ControlPlane,
    state: Mutex<ServiceState>,
    submit_lock: Mutex<()>,
    pub(super) store: Option<Arc<TaskStore>>,
    consent: Option<Arc<ConsentService>>,
}

impl SessionService {
    /// Real desktop service with env/default helper socket semantics.
    pub fn from_environment() -> Self {
        Self::from_environment_with_auth(SharedHelperAuth::new())
    }

    /// Real desktop service driven by the shared in-memory auth of a helper
    /// started by this app (falling back to env/default socket when none is owned).
    /// Provider config is re-read from the state config dir on each model-plan
    /// attempt so BYOK saves take effect without restarting the app.
    pub fn from_environment_with_auth(auth: SharedHelperAuth) -> Self {
        let token = probe::env_helper_token();
        let config_path =
            gd_platform::StatePaths::current().map(|paths| paths.config_dir.join("config.json"));
        let mut secrets: Vec<String> = token.into_iter().collect();
        if let Some(path) = &config_path {
            secrets.extend(provider_key_env_values(path));
        }
        let mut runtime =
            DesktopTaskRuntime::from_shared_helper_auth(auth).with_redaction_secrets(secrets);
        if let Some(path) = config_path {
            runtime = runtime.with_config_path(path);
        }
        Self::new(runtime)
    }

    pub fn from_helper_socket(socket: Option<std::path::PathBuf>, token: Option<String>) -> Self {
        Self::new(DesktopTaskRuntime::from_helper_socket(socket, token))
    }

    pub fn from_executor(executor: Arc<dyn Executor>) -> Self {
        Self::new(DesktopTaskRuntime::from_executor(executor))
    }

    pub fn new(runtime: DesktopTaskRuntime) -> Self {
        let runtime = Arc::new(runtime);
        let plane = ControlPlane::new(runtime.clone() as Arc<dyn AgentTaskRuntime>);
        Self {
            runtime,
            plane,
            state: Mutex::new(ServiceState::default()),
            submit_lock: Mutex::new(()),
            store: None,
            consent: None,
        }
    }

    /// Attach the backend-persisted first-use consent gate. Without it the
    /// service is a lower-level/test harness; the desktop host always attaches it.
    pub fn with_consent(mut self, consent: Arc<ConsentService>) -> Self {
        self.consent = Some(consent);
        self
    }

    pub fn runtime(&self) -> &Arc<DesktopTaskRuntime> {
        &self.runtime
    }

    /// Attach the Tauri progress event sink once the app handle exists.
    pub fn set_event_sink(&self, sink: Arc<dyn SessionEventSink>) {
        self.runtime.set_event_sink(sink);
    }

    fn redactor(&self) -> Redactor {
        self.runtime.redactor()
    }

    pub(super) fn lock_state(
        &self,
    ) -> Result<std::sync::MutexGuard<'_, ServiceState>, SessionError> {
        self.state
            .lock()
            .map_err(|_| SessionError::internal("session state lock is poisoned"))
    }

    pub(super) fn control(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Value, SessionError> {
        let headers: Vec<(String, String)> = if body.is_some() {
            vec![("Content-Type".into(), "application/json".into())]
        } else {
            Vec::new()
        };
        let bytes = body
            .map(|value| value.to_string().into_bytes())
            .unwrap_or_default();
        let response = handle_control_request(&self.plane, method, path, &headers, &bytes);
        let parsed: Value = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        if (200..300).contains(&response.status) {
            return Ok(parsed);
        }
        let code = parsed
            .pointer("/error/code")
            .and_then(Value::as_str)
            .unwrap_or("control_error")
            .to_string();
        let message = parsed
            .pointer("/error/message")
            .and_then(Value::as_str)
            .unwrap_or("control-plane request failed");
        Err(SessionError::new(
            response.status,
            code,
            self.redactor().sanitize(message),
        ))
    }

    pub(super) fn plane_snapshot(&self) -> Result<Value, SessionError> {
        self.control("GET", AGENT_TASK_PATH, None)
    }

    pub fn submit_task(&self, request: SubmitTaskRequest) -> Result<SessionTaskView, SessionError> {
        if let Some(consent) = &self.consent {
            let status = consent.status();
            if !status.valid {
                let detail = status.error.clone().unwrap_or_else(|| {
                    format!(
                        "first-use disclosure consent is required before starting a session ({})",
                        status.state
                    )
                });
                return Err(SessionError::new(
                    403,
                    "consent_required",
                    self.redactor().sanitize(&detail),
                ));
            }
        }
        let mode = mode_from_str(request.mode.as_deref()).map_err(|failure| {
            SessionError::new(
                400,
                failure.code,
                self.redactor().sanitize(&failure.message),
            )
        })?;
        let drive_consent = request.drive_consent.unwrap_or(false);
        if mode == Mode::Drive && !drive_consent {
            return Err(SessionError::new(
                400,
                "drive_consent_required",
                "drive mode requires explicit consent and confirmation",
            ));
        }
        let mut body = Map::new();
        body.insert("instruction".into(), json!(request.instruction));
        let apps = request
            .apps
            .clone()
            .unwrap_or_else(|| vec!["desktop".to_string()]);
        body.insert("apps".into(), json!(apps));
        if let Some(max_turns) = request.max_turns {
            body.insert("max_turns".into(), json!(max_turns));
        }
        if let Some(max_seconds) = request.max_seconds {
            body.insert("max_seconds".into(), json!(max_seconds));
        }
        if let Some(approve) = request.approve.clone() {
            body.insert("approve".into(), json!(approve));
        }
        if let Some(approval_seconds) = request.approval_seconds {
            body.insert("approval_seconds".into(), json!(approval_seconds));
        }
        let value = Value::Object(body);
        parse_task_request(&value).map_err(|error| {
            SessionError::new(
                error.status,
                error.code,
                self.redactor().sanitize(&error.message),
            )
        })?;
        let _guard = self
            .submit_lock
            .lock()
            .map_err(|_| SessionError::internal("session submit lock is poisoned"))?;
        self.runtime.set_submission(mode, drive_consent);
        let result = self.control("POST", AGENT_TASK_PATH, Some(&value));
        self.runtime.clear_submission();
        let snapshot = result?;
        self.store_snapshot(&snapshot, Some(mode.as_str()))
    }

    pub fn approve_task(
        &self,
        approval_id: &str,
        approved: bool,
    ) -> Result<SessionTaskView, SessionError> {
        let body = json!({"approval_id": approval_id, "approved": approved});
        let snapshot = self.control("POST", AGENT_TASK_APPROVE_PATH, Some(&body))?;
        self.store_snapshot(&snapshot, None)
    }

    pub fn stop_task(&self, task_id: Option<String>) -> Result<StopTaskResult, SessionError> {
        let cancel_hit = self.runtime.request_cancel(task_id.as_deref());
        let mut body = Map::new();
        if let Some(task_id) = &task_id {
            body.insert("task_id".into(), json!(task_id));
        }
        let response = self.control("POST", AGENT_TASK_STOP_PATH, Some(&Value::Object(body)))?;
        let stopped_response = response
            .get("stopped")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let snapshot = self.plane_snapshot()?;
        let Some(view) = self.task_from_snapshot(&snapshot, None, 0) else {
            if let Some(requested) = &task_id {
                if !self.lock_state()?.tasks.contains_key(requested) {
                    return Err(SessionError::not_found(format!(
                        "unknown task id: {}",
                        self.redactor().sanitize(requested)
                    )));
                }
            }
            return Ok(StopTaskResult {
                stopped: false,
                task: None,
            });
        };
        if let Some(requested) = &task_id {
            if view.task_id != *requested && !self.lock_state()?.tasks.contains_key(requested) {
                return Err(SessionError::not_found(format!(
                    "unknown task id: {}",
                    self.redactor().sanitize(requested)
                )));
            }
        }
        let stored = self.store_snapshot(&snapshot, None)?;
        let stopped = cancel_hit || stopped_response;
        Ok(StopTaskResult {
            stopped,
            task: Some(stored),
        })
    }
}

fn provider_key_env_values(path: &Path) -> Vec<String> {
    let Ok(config) = Config::from_file(path) else {
        return Vec::new();
    };
    config
        .providers
        .iter()
        .filter_map(|provider| provider.api_key_env.as_deref())
        .filter_map(|name| std::env::var(name).ok())
        .filter(|value| !value.trim().is_empty())
        .collect()
}
