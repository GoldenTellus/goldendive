//! Tool-specific routing for [`CoreToolHandler`]: discovery, task and observe tools.
use gd_discovery::{ActionSpec, CATALOG_VERSION};
use gd_plugin::PluginError;
use gd_protocol::Mode;
use gd_safety::EgressDeny;
use serde_json::{json, Value};

use crate::handler::CoreToolHandler;
use crate::plan::{parse_mode, required_text_arg};
use crate::registry::{ToolError, ToolResult};
use crate::runtime::{backend_result, ok_result, ObserveRequest, TaskRequest};

impl CoreToolHandler {
    pub(crate) fn call_discovery(&self, name: &str, args: &Value) -> Result<ToolResult, ToolError> {
        match name {
            "list_apps" => {
                let apps = self.catalog.apps();
                let text = if apps.is_empty() {
                    "0 apps".to_string()
                } else {
                    format!("{} apps: {}", apps.len(), apps.join(", "))
                };
                Ok(ok_result(
                    text,
                    json!({
                        "apps": apps,
                        "count": apps.len(),
                        "catalog_version": CATALOG_VERSION,
                    }),
                ))
            }
            "search_actions" => {
                let query = args
                    .get("query")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let matches: Vec<Value> = self
                    .catalog
                    .search(&query)
                    .into_iter()
                    .map(action_json)
                    .collect();
                let text = if matches.is_empty() {
                    "no matching actions".to_string()
                } else {
                    format!("{} matching action(s)", matches.len())
                };
                Ok(ok_result(
                    text,
                    json!({
                        "query": query,
                        "actions": matches,
                        "count": matches.len(),
                        "catalog_version": CATALOG_VERSION,
                    }),
                ))
            }
            "get_action_guide" => {
                let id = required_text_arg(args, "action_id")?;
                let action = self
                    .catalog
                    .guide(&id)
                    .ok_or_else(|| action_not_found(&id))?;
                Ok(ok_result(
                    format!("{}: {}", action.id, action.guide),
                    json!({
                        "action": action_json(action),
                        "catalog_version": CATALOG_VERSION,
                    }),
                ))
            }
            _ => Err(ToolError::new(
                "unknown_tool",
                format!("unknown tool: {name}"),
            )),
        }
    }

    pub(crate) fn call_execute_action(&self, args: &Value) -> Result<ToolResult, ToolError> {
        let id = required_text_arg(args, "action_id")?;
        let action = self
            .catalog
            .guide(&id)
            .ok_or_else(|| action_not_found(&id))?;
        if action.mutating {
            if self.readonly.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(ToolError::new(
                    "blocked_readonly",
                    "mutating action refused in readonly mode",
                ));
            }
            if self.mode() == Mode::Guide {
                return Err(ToolError::new(
                    "blocked_guide",
                    "mutating action refused in guide mode",
                ));
            }
        }
        let input = match args.get("input") {
            Some(value) if value.is_object() => value.clone(),
            _ => json!({}),
        };
        if action.id == "plugins.list" {
            return Ok(plugins_list_result(self));
        }
        if action.plugin.is_some() {
            if action.mutating
                && self.mode() == Mode::DryRun
                && input.get("dry_run").and_then(Value::as_bool) == Some(false)
            {
                return Err(ToolError::new(
                    "blocked_dry_run",
                    "mutating plugin action cannot disable dry_run in dry-run mode",
                ));
            }
            let runtime = self.plugins.as_ref().ok_or_else(|| {
                ToolError::new(
                    "capability_unavailable",
                    format!(
                        "plugin action {} is not wired to a plugin executor",
                        action.id
                    ),
                )
            })?;
            let result = runtime.execute(&action.id, &input).map_err(plugin_error)?;
            return Ok(backend_result("execute_action", result));
        }
        if crate::browser::is_browser_action(&action.id) {
            let controller = self.browsers.as_ref().ok_or_else(|| {
                ToolError::new(
                    "capability_unavailable",
                    "browser control is not wired to this handler",
                )
            })?;
            let value = crate::browser::execute_browser_action(controller, &action.id, &input)?;
            return Ok(backend_result("execute_action", value));
        }
        let backend = self.backend("execute_action")?;
        let result = backend.execute_action(action, &input)?;
        Ok(backend_result("execute_action", result))
    }

    pub(crate) fn call_run_task(&self, args: &Value) -> Result<ToolResult, ToolError> {
        let text = required_text_arg(args, "text")?;
        let mode = match args.get("mode").and_then(Value::as_str) {
            Some(value) => parse_mode(value)
                .ok_or_else(|| ToolError::new("invalid_args", "arguments.mode: unknown mode"))?,
            None => self.mode(),
        };
        if mode == Mode::Drive {
            return Err(ToolError::new(
                "drive_consent_required",
                "drive mode consent can only be granted in the desktop UI",
            ));
        }
        let provider = optional_text(args, "provider");
        let decider = optional_text(args, "decider");
        let caller = self.egress_caller();
        if let Some(provider) = &provider {
            self.egress
                .authorize_provider(provider, &caller)
                .map_err(egress_denied)?;
        }
        if let Some(decider) = &decider {
            self.egress
                .authorize_decider(decider, &caller)
                .map_err(egress_denied)?;
        }
        let request = TaskRequest {
            text,
            mode,
            provider,
            decider,
        };
        let backend = self.backend("run_task")?;
        Ok(backend_result("run_task", backend.run_task(request)?))
    }

    pub(crate) fn call_set_mode(&self, args: &Value) -> Result<ToolResult, ToolError> {
        let value = required_text_arg(args, "mode")?;
        let mode = parse_mode(&value)
            .ok_or_else(|| ToolError::new("invalid_args", "arguments.mode: unknown mode"))?;
        if mode == Mode::Drive {
            return Err(ToolError::new(
                "drive_consent_required",
                "drive mode consent can only be granted in the desktop UI",
            ));
        }
        let backend = self.backend("set_mode")?;
        let result = backend.set_mode(mode)?;
        *self.mode.lock().expect("mode lock") = mode;
        Ok(backend_result("set_mode", result))
    }

    pub(crate) fn call_observe(&self, args: &Value) -> Result<ToolResult, ToolError> {
        let app = required_text_arg(args, "app")?;
        let max_width = match args.get("max_width") {
            Some(value) => Some(positive_u64(value, "arguments.max_width")?),
            None => None,
        };
        let request = ObserveRequest {
            app,
            screenshot: bool_arg(args, "screenshot"),
            ocr: bool_arg(args, "ocr"),
            max_width,
        };
        let backend = self.backend("observe")?;
        Ok(backend_result("observe", backend.observe(request)?))
    }
}

fn action_json(action: &ActionSpec) -> Value {
    json!({
        "id": action.id,
        "app": action.app,
        "summary": action.summary,
        "guide": action.guide,
        "mutating": action.mutating,
        "version": action.version,
        "plugin": action.plugin,
    })
}

fn plugins_list_result(handler: &CoreToolHandler) -> ToolResult {
    let actions: Vec<Value> = handler
        .catalog
        .entries()
        .iter()
        .filter(|action| action.plugin.is_some())
        .map(action_json)
        .collect();
    let text = if actions.is_empty() {
        "0 plugin actions".to_string()
    } else {
        format!("{} plugin action(s)", actions.len())
    };
    ok_result(
        text,
        json!({
            "actions": actions,
            "count": actions.len(),
            "catalog_version": CATALOG_VERSION,
        }),
    )
}

fn plugin_error(error: PluginError) -> ToolError {
    ToolError::new(error.code(), error.message().to_string())
}

fn action_not_found(id: &str) -> ToolError {
    ToolError::new("action_not_found", format!("unknown action_id: {id}"))
}

fn egress_denied(deny: EgressDeny) -> ToolError {
    ToolError::new(deny.code, deny.reason)
}

fn optional_text(args: &Value, key: &str) -> Option<String> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .map(str::to_string)
}

fn bool_arg(args: &Value, key: &str) -> bool {
    args.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn positive_u64(value: &Value, path: &str) -> Result<u64, ToolError> {
    let number = optional_non_negative_f64(value, path)?;
    if number <= 0.0 || number > u64::MAX as f64 {
        return Err(ToolError::new(
            "invalid_args",
            format!("{path}: expected a positive integer"),
        ));
    }
    Ok(number as u64)
}

pub(crate) fn optional_non_negative_f64(value: &Value, path: &str) -> Result<f64, ToolError> {
    value
        .as_f64()
        .filter(|number| number.is_finite() && *number >= 0.0)
        .ok_or_else(|| {
            ToolError::new(
                "invalid_args",
                format!("{path}: expected a non-negative number"),
            )
        })
}
