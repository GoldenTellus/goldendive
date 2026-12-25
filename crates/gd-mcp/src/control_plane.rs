//! A-05 control-plane module: `/agent/task` validation + state machine,
//! `/agent/task/approve`, read-only `/providers` + `/guides` and explicit 501
//! responses for routes that are not implemented in this build.
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use gd_config::Config;
use gd_discovery::{ActionCatalog, CATALOG_VERSION};
use serde_json::{json, Map, Value};

use crate::channel::{
    handle_channel_request, ChannelHub, CHANNEL_ATTACH_PATH, CHANNEL_CALL_PATH, CHANNEL_TOOLS_PATH,
};
use crate::http::{content_type_ok, empty, json_response, HttpResponse, MAX_HTTP_BODY_BYTES};

pub const AGENT_TASK_PATH: &str = "/agent/task";
pub const AGENT_TASK_APPROVE_PATH: &str = "/agent/task/approve";
pub const AGENT_TASK_STOP_PATH: &str = "/agent/task/stop";
pub const AGENT_STOP_PATH: &str = "/agent/stop";
pub const PROVIDERS_PATH: &str = "/providers";
pub const GUIDES_PATH: &str = "/guides";
pub const SHUTDOWN_PATH: &str = "/shutdown";

pub const TASK_APPS_MIN: usize = 1;
pub const TASK_APPS_MAX: usize = 8;
pub const TASK_MAX_TURNS_MIN: u64 = 1;
pub const TASK_MAX_TURNS_MAX: u64 = 40;
pub const TASK_MAX_TURNS_DEFAULT: u64 = 20;
pub const TASK_MAX_SECONDS_MIN: u64 = 10;
pub const TASK_MAX_SECONDS_MAX: u64 = 900;
pub const TASK_MAX_SECONDS_DEFAULT: u64 = 300;
pub const TASK_APPROVAL_SECONDS_MIN: u64 = 5;
pub const TASK_APPROVAL_SECONDS_MAX: u64 = 900;
pub const TASK_APPROVAL_SECONDS_DEFAULT: u64 = 300;
/// Most recent task steps retained in status responses.
pub const TASK_STEP_RETENTION: usize = 30;
/// Allowed `/agent/task` tools (scope A-05): no front/quit/draw/settings.
pub const TASK_ALLOWED_TOOLS: &[&str] = &[
    "observe",
    "click",
    "type_text",
    "press_key",
    "scroll",
    "wait_for",
    "open_app",
];

const TASK_HISTORY_LIMIT: usize = 16;
const TASK_INSTRUCTION_MAX_CHARS: usize = 8192;

/// Control-plane paths implemented or explicitly reported as not implemented.
const CONTROL_PREFIXES: &[&str] = &[
    "/agent",
    "/channel",
    "/point",
    "/voice",
    "/providers",
    "/guides",
    "/browsers",
    "/shutdown",
];

/// Whether a request path belongs to the A-05 control plane.
pub fn is_control_path(path: &str) -> bool {
    let path = normalized_path(path);
    CONTROL_PREFIXES
        .iter()
        .any(|prefix| matches_prefix(path, prefix))
}

fn normalized_path(path: &str) -> &str {
    path.split('?').next().unwrap_or(path)
}

fn matches_prefix(path: &str, prefix: &str) -> bool {
    path.strip_prefix(prefix)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// Structured control-plane error mapped directly to an HTTP status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlError {
    pub status: u16,
    pub code: &'static str,
    pub message: String,
}

impl ControlError {
    pub fn new(status: u16, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
        }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(400, "invalid_args", message)
    }

    pub fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(409, code, message)
    }

    pub fn unavailable(message: impl Into<String>) -> Self {
        Self::new(503, "planner_unavailable", message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(500, "internal_error", message)
    }

    pub fn to_response(&self) -> HttpResponse {
        json_response(
            self.status,
            json!({"error": {"code": self.code, "message": self.message}})
                .to_string()
                .into_bytes(),
        )
    }
}

/// `approve` policy accepted by `/agent/task`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApproveMode {
    Acts,
    None,
}

impl ApproveMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Acts => "acts",
            Self::None => "none",
        }
    }
}

/// Validated `/agent/task` request contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentTaskRequest {
    pub instruction: String,
    pub apps: Vec<String>,
    pub max_turns: u64,
    pub max_seconds: u64,
    pub approve: ApproveMode,
    pub approval_seconds: u64,
}

/// Validated `POST /agent/task/approve` request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApproveRequest {
    pub approval_id: String,
    pub approved: bool,
    pub approval_seconds: Option<u64>,
}

/// Task lifecycle statuses exposed by the control plane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentTaskStatus {
    Running,
    Done,
    Error,
    Stopped,
    Timeout,
}

impl AgentTaskStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Done => "done",
            Self::Error => "error",
            Self::Stopped => "stopped",
            Self::Timeout => "timeout",
        }
    }
}

/// One task step retained for status (most recent 30 kept).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskStepRecord {
    pub tool: String,
    pub app: Option<String>,
    pub effect: Option<String>,
    pub note: Option<String>,
}

impl TaskStepRecord {
    fn to_json(&self, step: u64) -> Value {
        let mut out = Map::new();
        out.insert("step".into(), json!(step));
        out.insert("tool".into(), Value::String(self.tool.clone()));
        if let Some(app) = &self.app {
            out.insert("app".into(), Value::String(app.clone()));
        }
        if let Some(effect) = &self.effect {
            out.insert("effect".into(), Value::String(effect.clone()));
        }
        if let Some(note) = &self.note {
            out.insert("note".into(), Value::String(note.clone()));
        }
        Value::Object(out)
    }
}

/// Pending approval payload (`approval_id/name/args/app/target/secure_field`).
#[derive(Debug, Clone, PartialEq)]
pub struct PendingApproval {
    pub approval_id: String,
    pub name: String,
    pub args: Value,
    pub app: String,
    pub target: Value,
    pub secure_field: bool,
}

impl PendingApproval {
    fn to_json(&self) -> Value {
        json!({
            "approval_id": self.approval_id,
            "name": self.name,
            "args": self.args,
            "app": self.app,
            "target": self.target,
            "secure_field": self.secure_field,
        })
    }
}

/// Progress returned by an [`AgentTaskRuntime`] for one task step/transition.
#[derive(Debug, Clone, PartialEq)]
pub struct TaskUpdate {
    pub status: AgentTaskStatus,
    pub steps: Vec<TaskStepRecord>,
    pub pending: Option<PendingApproval>,
    pub result: Option<Value>,
    pub error: Option<Value>,
}

impl TaskUpdate {
    pub fn new(status: AgentTaskStatus) -> Self {
        Self {
            status,
            steps: Vec::new(),
            pending: None,
            result: None,
            error: None,
        }
    }
}

/// Pluggable task runtime (real agent/planner or test fake).
pub trait AgentTaskRuntime: Send + Sync {
    /// Whether a planner is configured; false makes `/agent/task` return 503.
    fn planner_available(&self) -> bool {
        true
    }

    /// Start a task; may return a suspended update with a pending approval.
    fn begin(&self, task_id: &str, request: &AgentTaskRequest) -> Result<TaskUpdate, ControlError>;

    /// Resume a suspended task with an approval decision.
    fn approve(
        &self,
        task_id: &str,
        approval_id: &str,
        approved: bool,
    ) -> Result<TaskUpdate, ControlError>;

    /// Stop an active task; the default reports a stopped terminal update.
    fn stop(&self, _task_id: &str) -> Result<TaskUpdate, ControlError> {
        Ok(TaskUpdate::new(AgentTaskStatus::Stopped))
    }
}

impl ControlError {
    fn from_runtime(error: ControlError) -> Self {
        error
    }
}

/// Whether a task runtime may report this tool name.
pub fn is_task_tool_allowed(tool: &str) -> bool {
    TASK_ALLOWED_TOOLS.contains(&tool)
}

#[derive(Debug, Clone)]
struct StoredTask {
    task_id: String,
    request: AgentTaskRequest,
    status: AgentTaskStatus,
    steps: VecDeque<(u64, TaskStepRecord)>,
    steps_total: u64,
    pending: Option<PendingApproval>,
    result: Option<Value>,
    error: Option<Value>,
}

impl StoredTask {
    fn new(task_id: String, request: AgentTaskRequest) -> Self {
        Self {
            task_id,
            request,
            status: AgentTaskStatus::Running,
            steps: VecDeque::new(),
            steps_total: 0,
            pending: None,
            result: None,
            error: None,
        }
    }

    fn apply(&mut self, update: TaskUpdate) {
        for step in &update.steps {
            if !is_task_tool_allowed(&step.tool) {
                self.status = AgentTaskStatus::Error;
                self.error = Some(json!({
                    "code": "tool_not_allowed",
                    "message": format!(
                        "task runtime requested disallowed tool '{}'",
                        sanitize(&step.tool, 64)
                    ),
                }));
                self.pending = None;
                return;
            }
        }
        for step in update.steps {
            self.steps_total = self.steps_total.saturating_add(1);
            let seq = self.steps_total;
            self.steps.push_back((seq, step));
            while self.steps.len() > TASK_STEP_RETENTION {
                self.steps.pop_front();
            }
        }
        self.status = update.status;
        if self.status == AgentTaskStatus::Running {
            self.pending = update.pending;
        } else {
            self.pending = None;
        }
        if update.result.is_some() {
            self.result = update.result;
        }
        if update.error.is_some() {
            self.error = update.error;
        }
        if self.status == AgentTaskStatus::Error && self.error.is_none() {
            self.error = Some(json!({
                "code": "task_error",
                "message": "task runtime reported an error",
            }));
        }
    }

    fn snapshot(&self) -> Value {
        let steps: Vec<Value> = self
            .steps
            .iter()
            .map(|(seq, step)| step.to_json(*seq))
            .collect();
        json!({
            "task_id": self.task_id,
            "status": self.status.as_str(),
            "apps": self.request.apps,
            "max_turns": self.request.max_turns,
            "max_seconds": self.request.max_seconds,
            "approve": self.request.approve.as_str(),
            "approval_seconds": self.request.approval_seconds,
            "steps": steps,
            "steps_total": self.steps_total,
            "pending": self.pending.as_ref().map(PendingApproval::to_json),
            "result": self.result,
            "error": self.error,
        })
    }
}

#[derive(Debug, Default)]
struct TaskState {
    active: Option<String>,
    last: Option<String>,
    order: VecDeque<String>,
    records: HashMap<String, StoredTask>,
}

impl TaskState {
    fn insert(&mut self, task: StoredTask) {
        let id = task.task_id.clone();
        self.order.push_back(id.clone());
        self.records.insert(id.clone(), task);
        self.last = Some(id);
        while self.order.len() > TASK_HISTORY_LIMIT {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if self.active.as_deref() != Some(oldest.as_str()) {
                self.records.remove(&oldest);
            }
        }
    }

    fn status_json(&self) -> Value {
        if let Some(id) = self.active.as_ref().or(self.last.as_ref()) {
            if let Some(task) = self.records.get(id) {
                return task.snapshot();
            }
        }
        json!({
            "task_id": null,
            "status": "idle",
            "apps": [],
            "steps": [],
            "steps_total": 0,
            "pending": null,
            "result": null,
            "error": null,
        })
    }
}

/// Shared A-05 control-plane state (task machine, runtime, read-only lists).
#[derive(Clone)]
pub struct ControlPlane {
    runtime: Option<Arc<dyn AgentTaskRuntime>>,
    tasks: Arc<Mutex<TaskState>>,
    next_task: Arc<AtomicU64>,
    providers: Vec<Value>,
    guides: Vec<Value>,
    browser_policy: Option<crate::browser::BrowserPolicy>,
    shutdown: Option<Arc<AtomicBool>>,
    channel: ChannelHub,
}

impl Default for ControlPlane {
    fn default() -> Self {
        Self {
            runtime: None,
            tasks: Arc::new(Mutex::new(TaskState::default())),
            next_task: Arc::new(AtomicU64::new(1)),
            providers: Vec::new(),
            guides: Vec::new(),
            browser_policy: None,
            shutdown: None,
            channel: ChannelHub::default(),
        }
    }
}

impl ControlPlane {
    pub fn new(runtime: Arc<dyn AgentTaskRuntime>) -> Self {
        Self::default().with_runtime(runtime)
    }

    pub fn with_runtime(mut self, runtime: Arc<dyn AgentTaskRuntime>) -> Self {
        self.runtime = Some(runtime);
        self
    }

    /// Seed the task id counter (1-based). Used to keep `task-N` ids globally
    /// increasing when a persistent TaskStore already holds task rows.
    pub fn with_task_seq(mut self, next: u64) -> Self {
        self.next_task = Arc::new(AtomicU64::new(next.max(1)));
        self
    }

    pub fn with_providers(mut self, providers: Vec<Value>) -> Self {
        self.providers = providers;
        self
    }

    pub fn with_guides(mut self, guides: Vec<Value>) -> Self {
        self.guides = guides;
        self
    }

    /// Wire a channel hub (backend/clock) for `/channel/*`.
    pub fn with_channel_hub(mut self, channel: ChannelHub) -> Self {
        self.channel = channel;
        self
    }

    pub fn channel_hub(&self) -> &ChannelHub {
        &self.channel
    }

    /// Wire read/App-write browser policy routes (`/browsers`).
    pub fn with_browsers(mut self, policy: crate::browser::BrowserPolicy) -> Self {
        self.browser_policy = Some(policy);
        self
    }

    pub fn browser_policy(&self) -> Option<&crate::browser::BrowserPolicy> {
        self.browser_policy.as_ref()
    }

    /// Wire `POST /shutdown` to the server's graceful-shutdown flag.
    pub fn with_shutdown_flag(mut self, flag: Arc<AtomicBool>) -> Self {
        self.shutdown = Some(flag);
        self
    }

    /// Populate `/providers` from the loaded config (never exposes key material).
    pub fn with_config(mut self, config: &Config) -> Self {
        self.providers = providers_from_config(config);
        self
    }

    /// Populate `/guides` from the discovery catalog.
    pub fn with_catalog(mut self, catalog: &ActionCatalog) -> Self {
        self.guides = guides_from_catalog(catalog);
        self
    }

    pub fn clear_runtime(mut self) -> Self {
        self.runtime = None;
        self
    }

    fn begin_task(&self, request: AgentTaskRequest) -> Result<Value, ControlError> {
        let mut state = self
            .tasks
            .lock()
            .map_err(|_| ControlError::internal("task state lock is poisoned"))?;
        if state.active.is_some() {
            return Err(ControlError::conflict(
                "run_in_progress",
                "another agent run is in progress",
            ));
        }
        let runtime = self
            .runtime
            .as_ref()
            .ok_or_else(|| ControlError::unavailable("agent task planner is unavailable"))?;
        if !runtime.planner_available() {
            return Err(ControlError::unavailable(
                "agent task planner is unavailable",
            ));
        }
        let task_id = format!("task-{}", self.next_task.fetch_add(1, Ordering::Relaxed));
        let mut task = StoredTask::new(task_id.clone(), request);
        let update = runtime
            .begin(&task_id, &task.request)
            .map_err(ControlError::from_runtime)?;
        task.apply(update);
        let active = task.status == AgentTaskStatus::Running;
        let snapshot = task.snapshot();
        state.insert(task);
        if active {
            state.active = Some(task_id);
        } else {
            state.active = None;
        }
        Ok(snapshot)
    }

    fn approve_task(&self, approval: ApproveRequest) -> Result<Value, ControlError> {
        let mut state = self
            .tasks
            .lock()
            .map_err(|_| ControlError::internal("task state lock is poisoned"))?;
        let active_id = state.active.clone().ok_or_else(|| {
            ControlError::conflict("no_active_task", "there is no active agent task")
        })?;
        let pending_id = {
            let task = state.records.get(&active_id).ok_or_else(|| {
                ControlError::conflict("no_active_task", "there is no active agent task")
            })?;
            let pending = task.pending.as_ref().ok_or_else(|| {
                ControlError::conflict(
                    "no_pending_approval",
                    "the active task is not waiting for approval",
                )
            })?;
            pending.approval_id.clone()
        };
        if pending_id != approval.approval_id {
            return Err(ControlError::conflict(
                "approval_mismatch",
                "approval_id does not match the pending approval",
            ));
        }
        let runtime = self
            .runtime
            .as_ref()
            .ok_or_else(|| ControlError::unavailable("agent task planner is unavailable"))?;
        let update = runtime
            .approve(&active_id, &approval.approval_id, approval.approved)
            .map_err(ControlError::from_runtime)?;
        let (snapshot, still_running) = {
            let task = state.records.get_mut(&active_id).ok_or_else(|| {
                ControlError::conflict("no_active_task", "there is no active agent task")
            })?;
            task.apply(update);
            (task.snapshot(), task.status == AgentTaskStatus::Running)
        };
        if !still_running {
            state.active = None;
            state.last = Some(active_id);
        }
        Ok(snapshot)
    }

    fn stop_task(&self, requested_task_id: Option<&str>) -> Result<Value, ControlError> {
        let mut state = self
            .tasks
            .lock()
            .map_err(|_| ControlError::internal("task state lock is poisoned"))?;
        let Some(active_id) = state.active.clone() else {
            let snapshot = state.status_json();
            let status = snapshot
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("idle")
                .to_string();
            let task_id = snapshot.get("task_id").cloned().unwrap_or(Value::Null);
            return Ok(json!({
                "stopped": false,
                "status": status,
                "task_id": task_id,
            }));
        };
        if let Some(requested) = requested_task_id {
            if requested != active_id {
                return Err(ControlError::conflict(
                    "task_mismatch",
                    "task_id does not match the active task",
                ));
            }
        }
        let runtime = self
            .runtime
            .as_ref()
            .ok_or_else(|| ControlError::unavailable("agent task planner is unavailable"))?;
        let mut update = runtime
            .stop(&active_id)
            .map_err(ControlError::from_runtime)?;
        if update.status == AgentTaskStatus::Running {
            update = TaskUpdate::new(AgentTaskStatus::Stopped);
        }
        let snapshot = {
            let task = state.records.get_mut(&active_id).ok_or_else(|| {
                ControlError::conflict("no_active_task", "there is no active agent task")
            })?;
            task.apply(update);
            let mut snapshot = task.snapshot();
            snapshot["stopped"] = json!(true);
            snapshot
        };
        state.active = None;
        state.last = Some(active_id);
        Ok(snapshot)
    }

    fn status_json(&self) -> Result<Value, ControlError> {
        let state = self
            .tasks
            .lock()
            .map_err(|_| ControlError::internal("task state lock is poisoned"))?;
        Ok(state.status_json())
    }

    fn providers_json(&self) -> Value {
        json!({
            "providers": self.providers,
            "count": self.providers.len(),
        })
    }

    fn guides_json(&self) -> Value {
        json!({
            "guides": self.guides,
            "count": self.guides.len(),
            "catalog_version": CATALOG_VERSION,
        })
    }
}

/// Provider summaries derived from loaded config; key material never appears.
pub fn providers_from_config(config: &Config) -> Vec<Value> {
    config
        .providers
        .iter()
        .map(|provider| {
            json!({
                "name": provider.name,
                "base_url": provider.base_url,
                "model": provider.model,
                "convention": provider.convention,
                "stream": provider.stream,
                "live": provider.live,
                "api_key_configured": provider.api_key_env.is_some(),
            })
        })
        .collect()
}

/// Read-only guide list derived from the discovery catalog.
pub fn guides_from_catalog(catalog: &ActionCatalog) -> Vec<Value> {
    catalog
        .entries()
        .iter()
        .map(|action| {
            json!({
                "id": action.id,
                "app": action.app,
                "summary": action.summary,
                "guide": action.guide,
                "mutating": action.mutating,
                "version": action.version,
                "plugin": action.plugin,
            })
        })
        .collect()
}

/// Parse and validate a `/agent/task` JSON body according to the A-05 contract.
pub fn parse_task_request(body: &Value) -> Result<AgentTaskRequest, ControlError> {
    let object = body
        .as_object()
        .ok_or_else(|| ControlError::invalid("body must be a JSON object"))?;
    const ALLOWED: &[&str] = &[
        "instruction",
        "text",
        "task",
        "prompt",
        "apps",
        "max_turns",
        "max_seconds",
        "approve",
        "approval_seconds",
    ];
    for key in object.keys() {
        if !ALLOWED.contains(&key.as_str()) {
            return Err(ControlError::invalid(format!("{key}: unknown field")));
        }
    }
    let instruction = task_instruction(object)?;
    let apps = parse_apps(object)?;
    let max_turns = optional_range(
        object,
        "max_turns",
        TASK_MAX_TURNS_DEFAULT,
        TASK_MAX_TURNS_MIN,
        TASK_MAX_TURNS_MAX,
    )?;
    let max_seconds = optional_range(
        object,
        "max_seconds",
        TASK_MAX_SECONDS_DEFAULT,
        TASK_MAX_SECONDS_MIN,
        TASK_MAX_SECONDS_MAX,
    )?;
    let approval_seconds = optional_range(
        object,
        "approval_seconds",
        TASK_APPROVAL_SECONDS_DEFAULT,
        TASK_APPROVAL_SECONDS_MIN,
        TASK_APPROVAL_SECONDS_MAX,
    )?;
    let approve = match object.get("approve") {
        None => ApproveMode::Acts,
        Some(Value::String(value)) if value == "acts" => ApproveMode::Acts,
        Some(Value::String(value)) if value == "none" => ApproveMode::None,
        Some(_) => return Err(ControlError::invalid("approve: must be 'acts' or 'none'")),
    };
    Ok(AgentTaskRequest {
        instruction,
        apps,
        max_turns,
        max_seconds,
        approve,
        approval_seconds,
    })
}

fn task_instruction(object: &Map<String, Value>) -> Result<String, ControlError> {
    let mut found: Option<(&str, &Value)> = None;
    for key in ["instruction", "text", "task", "prompt"] {
        if let Some(value) = object.get(key) {
            if found.is_some() {
                return Err(ControlError::invalid(
                    "provide only one of instruction/text/task/prompt",
                ));
            }
            found = Some((key, value));
        }
    }
    let Some((key, value)) = found else {
        return Err(ControlError::invalid("instruction: is required"));
    };
    let text = value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| ControlError::invalid(format!("{key}: must be a non-empty string")))?;
    if text.chars().count() > TASK_INSTRUCTION_MAX_CHARS {
        return Err(ControlError::invalid(format!(
            "{key}: must be at most {TASK_INSTRUCTION_MAX_CHARS} characters"
        )));
    }
    Ok(text.to_string())
}

fn parse_apps(object: &Map<String, Value>) -> Result<Vec<String>, ControlError> {
    let value = object
        .get("apps")
        .ok_or_else(|| ControlError::invalid("apps: is required"))?;
    let items = value
        .as_array()
        .ok_or_else(|| ControlError::invalid("apps: expected an array"))?;
    if !(TASK_APPS_MIN..=TASK_APPS_MAX).contains(&items.len()) {
        return Err(ControlError::invalid(format!(
            "apps: must contain {TASK_APPS_MIN}-{TASK_APPS_MAX} app names"
        )));
    }
    let mut apps: Vec<String> = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let app = item
            .as_str()
            .map(str::trim)
            .filter(|app| !app.is_empty() && !app.chars().any(char::is_control))
            .ok_or_else(|| {
                ControlError::invalid(format!("apps[{index}]: must be a non-empty string"))
            })?;
        if app.chars().count() > 256 {
            return Err(ControlError::invalid(format!(
                "apps[{index}]: name is too long"
            )));
        }
        if apps
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(app))
        {
            return Err(ControlError::invalid(format!(
                "apps[{index}]: duplicate app"
            )));
        }
        apps.push(app.to_string());
    }
    Ok(apps)
}

fn optional_range(
    object: &Map<String, Value>,
    key: &str,
    default: u64,
    min: u64,
    max: u64,
) -> Result<u64, ControlError> {
    match object.get(key) {
        None => Ok(default),
        Some(value) => {
            let number = value
                .as_u64()
                .ok_or_else(|| ControlError::invalid(format!("{key}: expected an integer")))?;
            if number < min || number > max {
                return Err(ControlError::invalid(format!(
                    "{key}: must be between {min} and {max}"
                )));
            }
            Ok(number)
        }
    }
}

/// Parse and validate a `POST /agent/task/approve` JSON body.
pub fn parse_approve_request(body: &Value) -> Result<ApproveRequest, ControlError> {
    let object = body
        .as_object()
        .ok_or_else(|| ControlError::invalid("body must be a JSON object"))?;
    for key in object.keys() {
        if !matches!(
            key.as_str(),
            "approval_id" | "approved" | "approval_seconds"
        ) {
            return Err(ControlError::invalid(format!("{key}: unknown field")));
        }
    }
    let approval_id = object
        .get("approval_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty() && !id.chars().any(char::is_control))
        .ok_or_else(|| ControlError::invalid("approval_id: must be a non-empty string"))?;
    if approval_id.chars().count() > 256 {
        return Err(ControlError::invalid("approval_id: is too long"));
    }
    let approved = object
        .get("approved")
        .and_then(Value::as_bool)
        .ok_or_else(|| ControlError::invalid("approved: expected a boolean"))?;
    let approval_seconds = match object.get("approval_seconds") {
        None => None,
        Some(_) => Some(optional_range(
            object,
            "approval_seconds",
            TASK_APPROVAL_SECONDS_DEFAULT,
            TASK_APPROVAL_SECONDS_MIN,
            TASK_APPROVAL_SECONDS_MAX,
        )?),
    };
    Ok(ApproveRequest {
        approval_id: approval_id.to_string(),
        approved,
        approval_seconds,
    })
}

/// Parse and validate a `POST /agent/task/stop` body (empty body means stop active).
pub fn parse_stop_request(
    headers: &[(String, String)],
    body: &[u8],
) -> Result<Option<String>, ControlError> {
    if body.is_empty() || body.iter().all(|b| b.is_ascii_whitespace()) {
        return Ok(None);
    }
    let value = parse_json_object(headers, body)?;
    let object = value
        .as_object()
        .ok_or_else(|| ControlError::invalid("body must be a JSON object"))?;
    for key in object.keys() {
        if key != "task_id" {
            return Err(ControlError::invalid(format!("{key}: unknown field")));
        }
    }
    match object.get("task_id") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(task_id)) => {
            let task_id = task_id.trim();
            if task_id.is_empty() || task_id.chars().any(char::is_control) {
                return Err(ControlError::invalid("task_id: must be a non-empty string"));
            }
            if task_id.chars().count() > 256 {
                return Err(ControlError::invalid("task_id: is too long"));
            }
            Ok(Some(task_id.to_string()))
        }
        Some(_) => Err(ControlError::invalid("task_id: expected a string")),
    }
}

/// Handle one control-plane request (origin/auth/rate limiting are done by the caller).
pub fn handle_control_request(
    plane: &ControlPlane,
    method: &str,
    path: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> HttpResponse {
    let raw_path = path;
    let path = normalized_path(path);
    if matches!(
        path,
        CHANNEL_ATTACH_PATH | CHANNEL_TOOLS_PATH | CHANNEL_CALL_PATH
    ) {
        return handle_channel_request(plane.channel_hub(), method, raw_path, headers, body);
    }
    match path {
        AGENT_TASK_PATH => handle_agent_task(plane, method, headers, body),
        AGENT_TASK_APPROVE_PATH => handle_agent_approve(plane, method, headers, body),
        AGENT_TASK_STOP_PATH | AGENT_STOP_PATH => handle_agent_stop(plane, method, headers, body),
        SHUTDOWN_PATH => handle_shutdown(plane, method),
        PROVIDERS_PATH => handle_read_list(method, plane.providers_json()),
        GUIDES_PATH => handle_read_list(method, plane.guides_json()),
        crate::browser::BROWSERS_PATH => crate::browser::handle_browsers_request(
            plane.browser_policy.as_ref(),
            method,
            headers,
            body,
        ),
        _ => not_implemented(path),
    }
}

fn handle_agent_task(
    plane: &ControlPlane,
    method: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> HttpResponse {
    match method {
        "GET" => match plane.status_json() {
            Ok(value) => ok_json(value),
            Err(error) => error.to_response(),
        },
        "POST" => {
            let parsed =
                parse_json_object(headers, body).and_then(|value| parse_task_request(&value));
            match parsed.and_then(|request| plane.begin_task(request)) {
                Ok(snapshot) => ok_json(snapshot),
                Err(error) => error.to_response(),
            }
        }
        _ => method_not_allowed("GET, POST"),
    }
}

fn handle_agent_approve(
    plane: &ControlPlane,
    method: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> HttpResponse {
    if method != "POST" {
        return method_not_allowed("POST");
    }
    let parsed = parse_json_object(headers, body).and_then(|value| parse_approve_request(&value));
    match parsed.and_then(|request| plane.approve_task(request)) {
        Ok(snapshot) => ok_json(snapshot),
        Err(error) => error.to_response(),
    }
}

fn handle_agent_stop(
    plane: &ControlPlane,
    method: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> HttpResponse {
    if method != "POST" {
        return method_not_allowed("POST");
    }
    let parsed = parse_stop_request(headers, body);
    match parsed.and_then(|task_id| plane.stop_task(task_id.as_deref())) {
        Ok(snapshot) => ok_json(snapshot),
        Err(error) => error.to_response(),
    }
}

fn handle_shutdown(plane: &ControlPlane, method: &str) -> HttpResponse {
    if method != "POST" {
        return method_not_allowed("POST");
    }
    match &plane.shutdown {
        Some(flag) => {
            flag.store(true, Ordering::Relaxed);
            ok_json(json!({"shutdown": true}))
        }
        None => ControlError::new(
            503,
            "shutdown_unavailable",
            "shutdown is not wired to this control plane",
        )
        .to_response(),
    }
}

fn handle_read_list(method: &str, value: Value) -> HttpResponse {
    if method != "GET" {
        return method_not_allowed("GET");
    }
    ok_json(value)
}

fn parse_json_object(headers: &[(String, String)], body: &[u8]) -> Result<Value, ControlError> {
    if !content_type_ok(headers) {
        return Err(ControlError::new(
            415,
            "unsupported_media_type",
            "Content-Type must be application/json",
        ));
    }
    if body.len() > MAX_HTTP_BODY_BYTES {
        return Err(ControlError::new(
            413,
            "payload_too_large",
            "request body is too large",
        ));
    }
    let value: Value = serde_json::from_slice(body)
        .map_err(|_| ControlError::invalid("body must be valid JSON"))?;
    if !value.is_object() {
        return Err(ControlError::invalid("body must be a JSON object"));
    }
    Ok(value)
}

fn ok_json(value: Value) -> HttpResponse {
    json_response(200, value.to_string().into_bytes())
}

fn method_not_allowed(allow: &str) -> HttpResponse {
    let mut response = empty(405);
    response.headers.push(("Allow".into(), allow.into()));
    response
}

fn not_implemented(path: &str) -> HttpResponse {
    let safe = sanitize(path, 256);
    json_response(
        501,
        json!({
            "error": {
                "code": "not_implemented",
                "message": "control-plane route is not implemented in this build",
                "route": safe,
            }
        })
        .to_string()
        .into_bytes(),
    )
}

fn sanitize(value: &str, limit: usize) -> String {
    value
        .chars()
        .filter(|c| !c.is_control())
        .take(limit)
        .collect()
}
