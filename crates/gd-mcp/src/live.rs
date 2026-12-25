//! Live MCP [`RuntimeBackend`]: `gd-core` Engine/Executor dispatch with
//! SafetyGate/confirmation hooks, an optional task planner and honest
//! `capability_unavailable` errors when a capability is not wired.
use std::future::Future;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use gd_core::{
    effect_name, ActionEffect, ActionPlan, AppAllowlist, ConsentHook, CoreError, EgressHook,
    Engine, Executor, GroupOptions, PlanGroup, PlanOutcome, PlanResult, RunOptions,
};
use gd_protocol::Mode;
use gd_safety::{Approval, Caller, EgressPolicy, RiskDecider};
use serde_json::{json, Value};

use crate::core_tools::{is_core_action_id, CoreBackend, CoreToolsExecutor, SystemRunner};
use crate::helper_backend::HelperCall;
use crate::helper_executor::HelperExecutor;
use crate::helper_socket::SocketHelperCall;
use crate::registry::ToolError;
use crate::runtime::{ObserveRequest, RuntimeBackend, TaskRequest};

/// Pluggable natural-language planner boundary for `run_task`. Returning an
/// error (or having no planner configured) yields a structured tool error;
/// there is no implicit fallback planner in the MCP runtime.
pub trait TaskPlanner: Send + Sync {
    fn plan(&self, request: &TaskRequest) -> Result<ActionPlan, ToolError>;
}

/// Safety/confirmation hooks passed through to `gd-core` [`RunOptions`].
#[derive(Clone, Default)]
pub struct RuntimePolicy {
    pub approval: Option<Arc<dyn Approval>>,
    pub drive_consent: Option<Arc<dyn ConsentHook>>,
    pub decider: Option<Arc<dyn RiskDecider>>,
    pub app_allowlist: Option<Arc<dyn AppAllowlist>>,
    pub egress: Option<(EgressPolicy, Caller)>,
}

impl RuntimePolicy {
    fn run_options(&self) -> RunOptions<'_> {
        RunOptions {
            approval: self.approval.as_deref(),
            drive_consent: self.drive_consent.as_deref(),
            decider: self.decider.as_deref(),
            app_allowlist: self.app_allowlist.as_deref(),
            egress: self
                .egress
                .as_ref()
                .map(|(policy, caller)| EgressHook { policy, caller }),
            ..RunOptions::default()
        }
    }
}

#[derive(Debug, Clone)]
struct TaskRecord {
    id: String,
    value: Value,
}

type StatusProbe = Arc<dyn Fn() -> Result<Value, ToolError> + Send + Sync>;

/// Runtime backend wired to a real `gd-core` executor (e.g. [`HelperExecutor`]).
pub struct LiveRuntimeBackend {
    executor: Arc<dyn Executor>,
    policy: RuntimePolicy,
    planner: Option<Arc<dyn TaskPlanner>>,
    status_probe: Option<StatusProbe>,
    core_tools: Option<Arc<dyn CoreBackend>>,
    mode: Mutex<Mode>,
    tasks: Mutex<Vec<TaskRecord>>,
    task_seq: AtomicU64,
}

impl LiveRuntimeBackend {
    pub fn new(executor: Arc<dyn Executor>) -> Self {
        Self {
            executor,
            policy: RuntimePolicy::default(),
            planner: None,
            status_probe: None,
            core_tools: None,
            mode: Mutex::new(Mode::DryRun),
            tasks: Mutex::new(Vec::new()),
            task_seq: AtomicU64::new(1),
        }
    }

    /// Build a runtime over the real helper socket transport.
    pub fn from_helper_call(call: impl HelperCall + 'static) -> Self {
        let helper = Arc::new(HelperExecutor::new(call));
        let probe = helper.clone();
        let executor: Arc<dyn Executor> = helper;
        let core_tools: Arc<dyn CoreBackend> = Arc::new(CoreToolsExecutor::new(SystemRunner));
        Self::new(executor)
            .with_core_tools(core_tools)
            .with_status_probe(Arc::new(move || {
                let health = probe.health().map_err(core_to_tool)?;
                Ok(json!({
                    "source": "helper",
                    "readiness": "healthy",
                    "runtime": "live",
                    "helper": Value::Object(health),
                }))
            }))
    }

    /// Build a runtime connected to an explicit helper socket path.
    pub fn from_helper_socket(path: impl Into<PathBuf>) -> Self {
        Self::from_helper_call(SocketHelperCall::new(path))
    }

    /// Resolve the default helper socket from the platform state paths.
    pub fn from_state_paths() -> Result<Self, ToolError> {
        let call = SocketHelperCall::from_env().map_err(|error| {
            ToolError::new(
                "capability_unavailable",
                format!(
                    "helper socket unavailable: {}",
                    describe_platform_error(&error)
                ),
            )
        })?;
        Ok(Self::from_helper_call(call))
    }

    pub fn with_policy(mut self, policy: RuntimePolicy) -> Self {
        self.policy = policy;
        self
    }

    pub fn with_approval(mut self, approval: Arc<dyn Approval>) -> Self {
        self.policy.approval = Some(approval);
        self
    }

    pub fn with_drive_consent(mut self, consent: Arc<dyn ConsentHook>) -> Self {
        self.policy.drive_consent = Some(consent);
        self
    }

    pub fn with_decider(mut self, decider: Arc<dyn RiskDecider>) -> Self {
        self.policy.decider = Some(decider);
        self
    }

    pub fn with_app_allowlist(mut self, allowlist: Arc<dyn AppAllowlist>) -> Self {
        self.policy.app_allowlist = Some(allowlist);
        self
    }

    pub fn with_egress(mut self, policy: EgressPolicy, caller: Caller) -> Self {
        self.policy.egress = Some((policy, caller));
        self
    }

    pub fn with_planner(mut self, planner: Arc<dyn TaskPlanner>) -> Self {
        self.planner = Some(planner);
        self
    }

    pub fn with_status_probe(mut self, probe: StatusProbe) -> Self {
        self.status_probe = Some(probe);
        self
    }

    /// Wire an injectable `core.*` action executor (real over the helper
    /// transport via [`Self::from_helper_call`], or a fake backend in tests).
    pub fn with_core_tools(mut self, core_tools: Arc<dyn CoreBackend>) -> Self {
        self.core_tools = Some(core_tools);
        self
    }

    pub fn policy(&self) -> &RuntimePolicy {
        &self.policy
    }

    pub fn executor(&self) -> Arc<dyn Executor> {
        self.executor.clone()
    }

    fn run_single(&self, plan: ActionPlan) -> Result<Value, ToolError> {
        if plan.steps.is_empty() {
            return Err(ToolError::new(
                "invalid_args",
                "plan must contain at least one step",
            ));
        }
        let plan_id = plan.plan_id.clone();
        let policy = self.policy.clone();
        let executor = self.executor.clone();
        let outcome = block_on(async move {
            let options = policy.run_options();
            Engine::run_with(&plan, executor.as_ref(), &options).await
        })
        .map_err(core_to_tool)?;
        Ok(outcome_to_value(&plan_id, &outcome))
    }

    fn record_task(&self, value: Value, status: &str) -> Value {
        let id = format!("task-{}", self.task_seq.fetch_add(1, Ordering::Relaxed));
        let record = json!({
            "id": id,
            "task_id": id,
            "status": status,
            "result": value,
        });
        if let Ok(mut tasks) = self.tasks.lock() {
            tasks.push(TaskRecord {
                id: id.clone(),
                value: record.clone(),
            });
        }
        record
    }

    fn task_value(&self, id: &str) -> Result<Value, ToolError> {
        self.tasks
            .lock()
            .ok()
            .and_then(|tasks| tasks.iter().find(|task| task.id == id).cloned())
            .map(|task| task.value)
            .ok_or_else(|| ToolError::new("task_not_found", format!("unknown task id: {id}")))
    }
}

impl RuntimeBackend for LiveRuntimeBackend {
    fn status(&self) -> Result<Value, ToolError> {
        if let Some(probe) = &self.status_probe {
            return probe();
        }
        Ok(json!({
            "source": "runtime",
            "readiness": "ready",
            "backend": "live",
            "mode": self.mode().as_str(),
        }))
    }

    fn observe(&self, request: ObserveRequest) -> Result<Value, ToolError> {
        if request.screenshot {
            return Err(ToolError::new(
                "unsupported",
                "screenshot requires the runtime media path",
            ));
        }
        if request.ocr {
            return Err(ToolError::new(
                "unsupported",
                "ocr requires the runtime vision path",
            ));
        }
        let executor = self.executor.clone();
        let app = request.app.clone();
        let observation =
            block_on(async move { executor.observe(Some(&app)).await }).map_err(core_to_tool)?;
        Ok(json!({
            "summary": "observed",
            "app": request.app,
            "text": observation.text,
            "frame_seq": observation.frame_seq,
            "max_width": request.max_width,
        }))
    }

    fn act(&self, request: crate::runtime::ActRequest) -> Result<Value, ToolError> {
        self.run_single(request.plan)
    }

    fn act_together(&self, group: PlanGroup, _raw: Value) -> Result<Value, ToolError> {
        let policy = self.policy.clone();
        let executor = self.executor.clone();
        let outcome = block_on(async move {
            let options = policy.run_options();
            let group_options = GroupOptions {
                run: options,
                reset_all_on_failure: false,
                plan_timeout_ms: None,
            };
            Engine::run_group_with(&group, executor.as_ref(), &group_options).await
        })
        .map_err(core_to_tool)?;
        let mut plans = serde_json::Map::new();
        for cursor in &outcome.order {
            let entry = match outcome.result(cursor) {
                Some(PlanResult::Completed(plan_outcome)) => json!({
                    "status": plan_status(plan_outcome),
                    "effect": effect_name(plan_outcome.effect),
                    "timed_out": plan_outcome.timed_out,
                    "aborted": plan_outcome.aborted,
                    "steps_run": plan_outcome.steps_run,
                    "receipts": serde_json::to_value(&plan_outcome.receipts).unwrap_or(Value::Null),
                }),
                Some(PlanResult::Failed(error)) => json!({
                    "status": "failed",
                    "error": {"code": error.code, "message": error.message},
                }),
                None => json!({"status": "missing"}),
            };
            plans.insert(cursor.clone(), entry);
        }
        let effect = effect_name(outcome.effect);
        let ok = outcome.failed.is_empty() && outcome.effect != ActionEffect::Refused;
        Ok(json!({
            "summary": format!("{} plan(s) finished: {effect}", outcome.order.len()),
            "effect": effect,
            "ok": ok,
            "failed": outcome.failed,
            "timed_out": outcome.timed_out,
            "plans": plans,
        }))
    }

    fn point(&self, _instruction: &str) -> Result<Value, ToolError> {
        Err(ToolError::new(
            "capability_unavailable",
            "point is not wired to the pointer/vision path",
        ))
    }

    fn run_task(&self, request: TaskRequest) -> Result<Value, ToolError> {
        if request.mode == Mode::Drive {
            return Err(ToolError::new(
                "drive_consent_required",
                "drive mode consent can only be granted in the desktop UI",
            ));
        }
        let planner = self.planner.as_ref().ok_or_else(|| {
            ToolError::new(
                "capability_unavailable",
                "run_task is not wired to a task planner",
            )
        })?;
        let mut plan = planner.plan(&request)?;
        plan.mode = request.mode;
        let result = self.run_single(plan)?;
        let status = if result.get("ok").and_then(Value::as_bool) == Some(true) {
            "done"
        } else {
            "error"
        };
        let record = self.record_task(result, status);
        Ok(json!({
            "summary": format!("task {status}"),
            "id": record["id"],
            "task_id": record["task_id"],
            "status": status,
            "result": record["result"],
        }))
    }

    fn task_status(&self, id: &str) -> Result<Value, ToolError> {
        self.task_value(id)
    }

    fn wait_task(&self, id: &str, _timeout_s: Option<f64>) -> Result<Value, ToolError> {
        self.task_value(id)
    }

    fn tasks(&self) -> Result<Value, ToolError> {
        let tasks: Vec<Value> = self
            .tasks
            .lock()
            .map(|tasks| tasks.iter().map(|task| task.value.clone()).collect())
            .unwrap_or_default();
        Ok(json!({
            "summary": format!("{} task(s)", tasks.len()),
            "count": tasks.len(),
            "tasks": tasks,
        }))
    }

    fn stop(&self) -> Result<Value, ToolError> {
        Ok(json!({
            "summary": "no active task to stop",
            "stopped": false,
        }))
    }

    fn set_mode(&self, mode: Mode) -> Result<Value, ToolError> {
        *self
            .mode
            .lock()
            .map_err(|_| ToolError::new("runtime_error", "mode lock is poisoned"))? = mode;
        Ok(json!({
            "summary": format!("mode set to {}", mode.as_str()),
            "mode": mode.as_str(),
        }))
    }

    fn decide(&self, _questions: &[Value]) -> Result<Value, ToolError> {
        Err(ToolError::new(
            "capability_unavailable",
            "decide is not wired to a model/decision backend",
        ))
    }

    fn execute_action(
        &self,
        action: &gd_discovery::ActionSpec,
        input: &Value,
    ) -> Result<Value, ToolError> {
        if is_core_action_id(&action.id) {
            if let Some(core_tools) = &self.core_tools {
                return core_tools.execute(&action.id, input);
            }
        }
        Err(ToolError::new(
            "capability_unavailable",
            "execute_action is not wired to an action executor",
        ))
    }
}

impl LiveRuntimeBackend {
    fn mode(&self) -> Mode {
        self.mode.lock().map(|mode| *mode).unwrap_or(Mode::DryRun)
    }
}

/// Convenience: map a plan outcome to a stable status string.
fn plan_status(outcome: &PlanOutcome) -> &'static str {
    if outcome.effect == ActionEffect::Refused {
        "refused"
    } else if outcome.timed_out {
        "timed_out"
    } else if outcome.aborted {
        "aborted"
    } else {
        "completed"
    }
}

fn outcome_to_value(plan_id: &str, outcome: &PlanOutcome) -> Value {
    let effect = effect_name(outcome.effect);
    json!({
        "summary": format!(
            "plan {plan_id}: {effect} ({} step(s))",
            outcome.steps_run
        ),
        "effect": effect,
        "ok": outcome.effect != ActionEffect::Refused,
        "timed_out": outcome.timed_out,
        "aborted": outcome.aborted,
        "steps_run": outcome.steps_run,
        "receipts": serde_json::to_value(&outcome.receipts).unwrap_or(Value::Null),
    })
}

fn block_on<F: Future>(future: F) -> F::Output {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build tokio runtime");
    runtime.block_on(future)
}

fn core_to_tool(error: CoreError) -> ToolError {
    ToolError::new(static_code(error.code), sanitize(&error.message))
}

fn static_code(code: &str) -> &'static str {
    match code {
        "invalid_args" => "invalid_args",
        "stale_context" => "stale_context",
        "stale_target" => "stale_target",
        "blocked_readonly" => "blocked_readonly",
        "blocked_safety" => "blocked_safety",
        "drive_consent_required" => "drive_consent_required",
        "drive_consent_denied" => "drive_consent_denied",
        "confirmation_required" => "confirmation_required",
        "confirmation_denied" => "confirmation_denied",
        "confirmation_timeout" => "confirmation_timeout",
        "confirmation_withdrawn" => "confirmation_withdrawn",
        "capability_unavailable" => "capability_unavailable",
        "unsupported_op" | "unsupported" => "unsupported",
        "app_not_allowed" => "app_not_allowed",
        "egress_denied" => "egress_denied",
        "helper_auth_failed" => "helper_auth_failed",
        "helper_timeout" => "helper_timeout",
        "helper_protocol" => "helper_protocol",
        "helper_permission" => "helper_permission",
        "helper_needs_focus" => "helper_needs_focus",
        "helper_denied" => "helper_denied",
        "helper_busy" => "helper_busy",
        "helper_stale" => "helper_stale",
        "helper_not_found" => "helper_not_found",
        "helper_ambiguous" => "helper_ambiguous",
        "helper_screen_locked" => "helper_screen_locked",
        "helper_failed" => "helper_failed",
        "helper_error" => "helper_error",
        "helper_io" => "helper_io",
        _ => "runtime_error",
    }
}

fn describe_platform_error(error: &gd_platform::PlatformError) -> String {
    match error {
        gd_platform::PlatformError::Io(message) => message.clone(),
        gd_platform::PlatformError::Protocol(message) => message.clone(),
        gd_platform::PlatformError::Auth(message) => message.clone(),
        gd_platform::PlatformError::Timeout => "helper request timed out".into(),
    }
}

fn sanitize(message: &str) -> String {
    message
        .chars()
        .filter(|c| !c.is_control())
        .take(512)
        .collect()
}

#[cfg(test)]
mod contract_tests {
    use super::static_code;
    use serde_json::Value;

    const MCP_CONTRACT: &str = include_str!("../../../protocol/contracts/mcp_contract.json");

    #[test]
    fn protocol_client_errors_pass_through_mcp_static_codes() {
        let fixture: Value = serde_json::from_str(MCP_CONTRACT).unwrap();
        let passthrough = fixture["shared_protocol"]["protocol_errors_passthrough_to_mcp"]
            .as_array()
            .unwrap();
        assert!(!passthrough.is_empty());
        for error in passthrough {
            let error = error.as_str().unwrap();
            assert!(gd_protocol::CLIENT_ERRORS.contains(&error));
            assert_eq!(static_code(error), error);
        }
        // Shared validation code used by helper JSONL, MCP tools and control plane.
        assert_eq!(static_code("invalid_args"), "invalid_args");
        assert_eq!(static_code("not_a_known_code"), "runtime_error");
    }
}
