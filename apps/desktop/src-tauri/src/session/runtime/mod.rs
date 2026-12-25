//! In-process `/agent/task` runtime for the desktop session service.
//!
//! Wires `ControlPlane` → `LiveRuntimeBackend`/`HelperExecutor` → the real
//! owner-only helper Unix socket, with deterministic line-DSL planning plus an
//! optional injected/configured `ModelPlanner`. SafetyGate confirmation and
//! drive consent suspend the task with a pending approval; nothing mutating
//! executes until `approve_task` allows it.

mod execute;
mod pending;
mod plan;
mod state;
mod update;

use std::path::PathBuf;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gd_core::Executor;
use gd_mcp::{
    AgentTaskRequest, AgentTaskRuntime, AgentTaskStatus, ControlError, LiveRuntimeBackend,
    SocketHelperCall, TaskUpdate,
};
use gd_protocol::Mode;
use serde_json::json;

use crate::helper::SharedHelperAuth;
use crate::probe::{self, HelperHealth};
use crate::session::planner::ModelLinePlanner;
use crate::session::redact::Redactor;
use crate::session::runtime::state::{PendingSubmission, RuntimeState};
use crate::session::runtime::update::{
    denied_update, helper_unavailable, safety_confirm_steps, timed_out_update,
};
use crate::session::stream::SessionEventSink;

pub use state::PendingMeta;

pub const HELPER_PROBE_TIMEOUT: Duration = Duration::from_secs(2);

pub struct DesktopTaskRuntime {
    backend: Option<Arc<LiveRuntimeBackend>>,
    dynamic_auth: Option<SharedHelperAuth>,
    probe: Arc<dyn Fn() -> HelperHealth + Send + Sync>,
    model_config_path: Option<PathBuf>,
    injected_model: Option<Arc<dyn ModelLinePlanner>>,
    redactor: Redactor,
    event_sink: Mutex<Option<Arc<dyn SessionEventSink>>>,
    state: Mutex<RuntimeState>,
    submission: Mutex<Option<PendingSubmission>>,
    next_approval: AtomicU64,
}

impl DesktopTaskRuntime {
    /// Real helper-socket runtime; `None` socket reports helper_unavailable.
    pub fn from_helper_socket(socket: Option<PathBuf>, token: Option<String>) -> Self {
        let backend = socket.as_ref().map(|path| {
            let call = SocketHelperCall::new(path.clone()).with_auth_token(token.clone());
            Arc::new(LiveRuntimeBackend::from_helper_call(call))
        });
        let socket_for_probe = socket.clone();
        let token_for_probe = token.clone();
        let probe = Arc::new(move || match &socket_for_probe {
            Some(path) => probe::probe_helper_path_with_timeout(
                path,
                token_for_probe.as_deref(),
                HELPER_PROBE_TIMEOUT,
            ),
            None => probe::helper_unavailable(
                "unavailable",
                "helper socket path unavailable: HOME is not set and no socket override was given",
                "",
                false,
            ),
        });
        let redactor = Redactor::new(token);
        Self {
            backend,
            dynamic_auth: None,
            probe,
            model_config_path: None,
            injected_model: None,
            redactor,
            event_sink: Mutex::new(None),
            state: Mutex::new(RuntimeState::default()),
            submission: Mutex::new(None),
            next_approval: AtomicU64::new(1),
        }
    }

    /// Runtime driven by the shared in-memory auth of a helper started by this
    /// app. When no owned helper is present, probes fall back to env/default
    /// socket semantics (external helper detection with honest auth reporting).
    pub fn from_shared_helper_auth(auth: SharedHelperAuth) -> Self {
        let probe_auth = auth.clone();
        let probe = Arc::new(move || match probe_auth.snapshot() {
            Some(helper) => probe::probe_helper_path_with_timeout(
                &helper.socket_path,
                Some(&helper.token),
                HELPER_PROBE_TIMEOUT,
            ),
            None => probe::helper_health_snapshot(None),
        });
        Self {
            backend: None,
            dynamic_auth: Some(auth),
            probe,
            model_config_path: None,
            injected_model: None,
            redactor: Redactor::default(),
            event_sink: Mutex::new(None),
            state: Mutex::new(RuntimeState::default()),
            submission: Mutex::new(None),
            next_approval: AtomicU64::new(1),
        }
    }

    /// Hermetic test runtime over an injected executor (no helper socket).
    pub fn from_executor(executor: Arc<dyn Executor>) -> Self {
        let probe = Arc::new(|| HelperHealth {
            state: "ok".into(),
            available: true,
            code: "test_double".into(),
            simulated: true,
            live_probe: false,
            detail: "injected test executor (no helper socket probe)".into(),
            socket_path: String::new(),
            ..HelperHealth::default()
        });
        Self {
            backend: Some(Arc::new(LiveRuntimeBackend::new(executor))),
            dynamic_auth: None,
            probe,
            model_config_path: None,
            injected_model: None,
            redactor: Redactor::default(),
            event_sink: Mutex::new(None),
            state: Mutex::new(RuntimeState::default()),
            submission: Mutex::new(None),
            next_approval: AtomicU64::new(1),
        }
    }

    pub fn with_probe(mut self, probe: impl Fn() -> HelperHealth + Send + Sync + 'static) -> Self {
        self.probe = Arc::new(probe);
        self
    }

    pub fn with_model_planner(mut self, planner: Arc<dyn ModelLinePlanner>) -> Self {
        self.injected_model = Some(planner);
        self
    }

    pub fn with_config_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.model_config_path = Some(path.into());
        self
    }

    pub fn with_redaction_secrets(mut self, secrets: impl IntoIterator<Item = String>) -> Self {
        self.redactor = self.redactor.with_secrets(secrets);
        self
    }

    pub fn helper_health(&self) -> HelperHealth {
        (self.probe)()
    }

    /// Attach a progress sink (Tauri `session://step` emitter in production).
    pub fn set_event_sink(&self, sink: Arc<dyn SessionEventSink>) {
        if let Ok(mut slot) = self.event_sink.lock() {
            *slot = Some(sink);
        }
    }

    pub(super) fn event_sink(&self) -> Option<Arc<dyn SessionEventSink>> {
        self.event_sink
            .lock()
            .ok()
            .and_then(|slot| slot.as_ref().map(Arc::clone))
    }

    pub fn redactor(&self) -> Redactor {
        let mut redactor = self.redactor.clone();
        if let Some(auth) = self.dynamic_auth.as_ref().and_then(|auth| auth.snapshot()) {
            redactor = redactor.with_secrets([auth.token]);
        }
        if let Some(path) = &self.model_config_path {
            redactor = redactor.with_secrets(config_env_secrets(path));
        }
        redactor
    }

    pub(super) fn active_backend(&self) -> Option<Arc<LiveRuntimeBackend>> {
        if let Some(backend) = &self.backend {
            return Some(backend.clone());
        }
        let (socket, token) = match self.dynamic_auth.as_ref().and_then(|auth| auth.snapshot()) {
            Some(auth) => (Some(auth.socket_path), Some(auth.token)),
            None => (
                probe::default_helper_socket_path(),
                probe::env_helper_token(),
            ),
        };
        let socket = socket?;
        let call = SocketHelperCall::new(socket).with_auth_token(token);
        Some(Arc::new(LiveRuntimeBackend::from_helper_call(call)))
    }
}

fn config_env_secrets(path: &std::path::Path) -> Vec<String> {
    let Ok(config) = gd_config::Config::from_file(path) else {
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

impl AgentTaskRuntime for DesktopTaskRuntime {
    fn planner_available(&self) -> bool {
        true
    }

    fn begin(&self, task_id: &str, request: &AgentTaskRequest) -> Result<TaskUpdate, ControlError> {
        let submission = self.take_submission();
        if submission.mode == Mode::Drive && !submission.drive_consent {
            return Err(ControlError::new(
                400,
                "drive_consent_required",
                "drive mode requires explicit consent and confirmation",
            ));
        }
        let health = (self.probe)();
        if !health.available {
            let detail = if health.detail.trim().is_empty() {
                format!("helper unavailable ({})", health.code)
            } else {
                health.detail.clone()
            };
            return Err(helper_unavailable(&self.redactor(), &detail));
        }
        let plan = self.plan_for(task_id, request, submission.mode)?;
        let (confirm_reasons, confirm_step) = if submission.mode == Mode::DryRun {
            (Vec::new(), None)
        } else {
            safety_confirm_steps(&plan)
        };
        let drive = submission.mode == Mode::Drive;
        let needs_approval = drive || !confirm_reasons.is_empty();
        if needs_approval && submission.mode != Mode::DryRun {
            return Ok(self.pending_update(
                task_id,
                plan,
                request.clone(),
                submission.mode,
                drive,
                confirm_reasons,
                confirm_step,
            ));
        }
        self.execute_plan(task_id, &plan, submission.mode, request, false, false)
    }

    fn approve(
        &self,
        task_id: &str,
        approval_id: &str,
        approved: bool,
    ) -> Result<TaskUpdate, ControlError> {
        let pending = {
            let Ok(mut state) = self.state.lock() else {
                return Err(ControlError::new(
                    500,
                    "internal_error",
                    "runtime state lock is poisoned",
                ));
            };
            let Some(entry) = state.entries.get_mut(task_id) else {
                return Err(ControlError::new(
                    409,
                    "no_pending_approval",
                    "the task is not waiting for approval",
                ));
            };
            let Some(current) = entry.pending.as_ref() else {
                return Err(ControlError::new(
                    409,
                    "no_pending_approval",
                    "the task is not waiting for approval",
                ));
            };
            if current.approval_id != approval_id {
                return Err(ControlError::new(
                    409,
                    "approval_mismatch",
                    "approval_id does not match the pending approval",
                ));
            }
            let pending = entry.pending.take().expect("pending checked above");
            entry.pending_meta = None;
            pending
        };
        if Instant::now() >= pending.deadline {
            return Ok(timed_out_update(&self.redactor(), pending.mode));
        }
        if !approved {
            let (code, message) = if pending.drive_consent {
                ("drive_consent_denied", "drive consent denied by user")
            } else {
                ("confirmation_denied", "approval denied by user")
            };
            return Ok(denied_update(&self.redactor(), pending.mode, code, message));
        }
        match self.execute_plan(
            task_id,
            &pending.plan,
            pending.mode,
            &pending.request,
            true,
            pending.drive_consent,
        ) {
            Ok(update) => Ok(update),
            Err(error) => {
                let mut update = TaskUpdate::new(AgentTaskStatus::Error);
                update.error = Some(json!({
                    "code": error.code,
                    "message": self.redactor().sanitize(&error.message),
                }));
                update.result = Some(json!({
                    "effect": "refused",
                    "mode": pending.mode.as_str(),
                    "stepsRun": 0,
                    "timedOut": false,
                    "aborted": false,
                    "receipts": [],
                }));
                Ok(update)
            }
        }
    }

    fn stop(&self, task_id: &str) -> Result<TaskUpdate, ControlError> {
        self.request_cancel(Some(task_id));
        Ok(TaskUpdate::new(AgentTaskStatus::Stopped))
    }
}
