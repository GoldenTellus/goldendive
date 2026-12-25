//! Real MCP tool handler: schema validation, discovery routing, egress checks
//! and delegation to a [`RuntimeBackend`] (live runtime/helper).
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use gd_config::Config;
use gd_core::{is_guide_allowed, is_mutating_op, Step};
use gd_discovery::{default_catalog, ActionCatalog};
use gd_plugin::PluginRuntime;
use gd_protocol::Mode;
use gd_safety::{Caller, EgressPolicy};
use serde_json::{json, Value};

use crate::handler_tools::optional_non_negative_f64;
use crate::plan::{build_act_request, build_group, required_text_arg};
use crate::registry::{CallIdentity, ToolError, ToolHandler, ToolResult};
use crate::runtime::{backend_result, RuntimeBackend};
use crate::tools;
use crate::validate::validate_arguments;

/// Routes the 16 unified tools to discovery catalog, egress policy and runtime.
pub struct CoreToolHandler {
    pub(crate) catalog: ActionCatalog,
    pub(crate) egress: EgressPolicy,
    pub(crate) caller_loopback: bool,
    pub(crate) backend: Option<Arc<dyn RuntimeBackend>>,
    pub(crate) plugins: Option<Arc<PluginRuntime>>,
    pub(crate) browsers: Option<Arc<crate::browser::BrowserController>>,
    pub(crate) mode: Mutex<Mode>,
    pub(crate) readonly: AtomicBool,
}

impl Default for CoreToolHandler {
    fn default() -> Self {
        Self::new()
    }
}

impl CoreToolHandler {
    pub fn new() -> Self {
        Self {
            catalog: default_catalog(),
            egress: EgressPolicy::new(Vec::<String>::new(), Vec::<String>::new(), false, false),
            caller_loopback: false,
            backend: None,
            plugins: None,
            browsers: None,
            mode: Mutex::new(Mode::DryRun),
            readonly: AtomicBool::new(false),
        }
    }

    /// Wire allowlists from user config (configured + allowed providers; allowed deciders).
    pub fn from_config(catalog: ActionCatalog, config: &Config) -> Self {
        let providers = config.allowed_providers.iter().cloned().chain(
            config
                .providers
                .iter()
                .map(|provider| provider.name.clone()),
        );
        let deciders = config.allowed_deciders.iter().cloned();
        Self::new()
            .with_catalog(catalog)
            .with_egress(EgressPolicy::new(providers, deciders, true, false))
            .with_loopback_caller(true)
    }

    pub fn with_catalog(mut self, catalog: ActionCatalog) -> Self {
        self.catalog = catalog;
        if let Some(runtime) = &self.plugins {
            self.catalog.register_plugins(runtime.registry());
        }
        self
    }

    pub fn with_egress(mut self, egress: EgressPolicy) -> Self {
        self.egress = egress;
        self
    }

    pub fn with_loopback_caller(mut self, loopback: bool) -> Self {
        self.caller_loopback = loopback;
        self
    }

    pub fn with_backend(mut self, backend: Arc<dyn RuntimeBackend>) -> Self {
        self.backend = Some(backend);
        self
    }

    /// Attach an explicit plugin runtime and expose its plugin actions in the
    /// discovery catalog. Plugin actions execute only through this binding; when
    /// absent they remain discoverable (if registered) but execution is gated with
    /// `capability_unavailable`.
    pub fn with_plugin_runtime(mut self, runtime: Arc<PluginRuntime>) -> Self {
        self.catalog.register_plugins(runtime.registry());
        self.plugins = Some(runtime);
        self
    }

    /// Wire `browser.*` catalog actions to a browser controller (CDP policy,
    /// lease and loopback discovery). When absent those actions stay
    /// discoverable but execution returns `capability_unavailable`.
    pub fn with_browser_controller(
        mut self,
        controller: Arc<crate::browser::BrowserController>,
    ) -> Self {
        self.browsers = Some(controller);
        self
    }

    pub fn with_mode(self, mode: Mode) -> Self {
        *self.mode.lock().expect("mode lock") = mode;
        self
    }

    pub fn with_readonly(self, readonly: bool) -> Self {
        self.readonly.store(readonly, Ordering::Relaxed);
        self
    }

    pub fn catalog(&self) -> &ActionCatalog {
        &self.catalog
    }

    pub fn mode(&self) -> Mode {
        *self.mode.lock().expect("mode lock")
    }

    pub(crate) fn backend(&self, tool: &str) -> Result<&dyn RuntimeBackend, ToolError> {
        self.backend.as_deref().ok_or_else(|| {
            ToolError::new(
                "capability_unavailable",
                format!("{tool} is not wired to a runtime backend"),
            )
        })
    }

    pub(crate) fn egress_caller(&self) -> Caller {
        Caller {
            name: "mcp".into(),
            is_mcp: true,
            is_loopback: self.caller_loopback,
        }
    }

    fn ensure_steps_allowed(&self, steps: &[Step], mode: Mode) -> Result<(), ToolError> {
        let readonly = self.readonly.load(Ordering::Relaxed);
        for step in steps {
            if mode == Mode::Guide && !is_guide_allowed(&step.op) {
                return Err(ToolError::new(
                    "blocked_guide",
                    format!("step '{}' is not allowed in guide mode", step.op),
                ));
            }
            if readonly && is_mutating_op(&step.op) {
                return Err(ToolError::new(
                    "blocked_readonly",
                    format!("step '{}' is mutating in readonly mode", step.op),
                ));
            }
        }
        Ok(())
    }
}

impl ToolHandler for CoreToolHandler {
    fn call_with_identity(
        &self,
        identity: &CallIdentity,
        name: &str,
        args: &Value,
    ) -> Result<ToolResult, ToolError> {
        if let Some(denied) = self.client_scope_denial(identity, name, args) {
            return Ok(denied);
        }
        let mut result = self.call(name, args)?;
        if identity.is_client_token() {
            if let Some(object) = result
                .structured_content
                .as_mut()
                .and_then(Value::as_object_mut)
            {
                if let Some(owner) = &identity.owner {
                    object.insert("owner".into(), json!(owner));
                }
                if let Some(token_id) = &identity.token_id {
                    object.insert("token_id".into(), json!(token_id));
                }
            }
        }
        Ok(result)
    }

    fn call(&self, name: &str, args: &Value) -> Result<ToolResult, ToolError> {
        let Some(spec) = tools::tools().into_iter().find(|spec| spec.name == name) else {
            return Err(ToolError::new(
                "unknown_tool",
                format!("unknown tool: {name}"),
            ));
        };
        validate_arguments(&spec, args)?;
        match name {
            "list_apps" | "search_actions" | "get_action_guide" => self.call_discovery(name, args),
            "execute_action" => self.call_execute_action(args),
            "run_task" => self.call_run_task(args),
            "set_mode" => self.call_set_mode(args),
            "observe" => self.call_observe(args),
            "act" => {
                let mode = self.mode();
                let request = build_act_request(args, mode)?;
                self.ensure_steps_allowed(&request.plan.steps, mode)?;
                let backend = self.backend("act")?;
                Ok(backend_result("act", backend.act(request)?))
            }
            "act_together" => {
                let (group, raw) = build_group(args, self.mode())?;
                for plan in &group.plans {
                    self.ensure_steps_allowed(&plan.steps, plan.mode)?;
                }
                let backend = self.backend("act_together")?;
                Ok(backend_result(
                    "act_together",
                    backend.act_together(group, raw)?,
                ))
            }
            "point" => {
                let instruction = required_text_arg(args, "instruction")?;
                let backend = self.backend("point")?;
                Ok(backend_result("point", backend.point(&instruction)?))
            }
            "task_status" => {
                let id = required_text_arg(args, "id")?;
                let backend = self.backend("task_status")?;
                Ok(backend_result("task_status", backend.task_status(&id)?))
            }
            "wait_task" => {
                let id = required_text_arg(args, "id")?;
                let timeout_s = match args.get("timeout_s") {
                    Some(value) => Some(optional_non_negative_f64(value, "arguments.timeout_s")?),
                    None => None,
                };
                let backend = self.backend("wait_task")?;
                Ok(backend_result(
                    "wait_task",
                    backend.wait_task(&id, timeout_s)?,
                ))
            }
            "tasks" => {
                let backend = self.backend("tasks")?;
                Ok(backend_result("tasks", backend.tasks()?))
            }
            "stop" => {
                let backend = self.backend("stop")?;
                Ok(backend_result("stop", backend.stop()?))
            }
            "status" => {
                let backend = self.backend("status")?;
                Ok(backend_result("status", backend.status()?))
            }
            "decide" => {
                let questions = args
                    .get("questions")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let backend = self.backend("decide")?;
                Ok(backend_result("decide", backend.decide(&questions)?))
            }
            _ => Err(ToolError::new(
                "unknown_tool",
                format!("unknown tool: {name}"),
            )),
        }
    }
}
