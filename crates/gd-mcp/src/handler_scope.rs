//! Per-client token app allowlist enforcement at the handler boundary.
use serde_json::Value;

use crate::client_tokens::{app_not_allowed_result, app_scope_for_tool, AppScope};
use crate::handler::CoreToolHandler;
use crate::registry::{CallIdentity, ToolResult};

impl CoreToolHandler {
    /// Enforce a per-client token's `allowedApps` allowlist before any lane,
    /// lock or backend dispatch. Unscoped/master callers are unaffected.
    pub(crate) fn client_scope_denial(
        &self,
        identity: &CallIdentity,
        name: &str,
        args: &Value,
    ) -> Option<ToolResult> {
        if !identity.is_client_token() {
            return None;
        }
        match app_scope_for_tool(name, args) {
            AppScope::Denied(message) => {
                Some(app_not_allowed_result(identity, None, None, message))
            }
            AppScope::Required(apps) => self.check_required_apps(identity, &apps),
            AppScope::Unscoped => self.check_execute_action_scope(identity, name, args),
        }
    }

    fn check_required_apps(
        &self,
        identity: &CallIdentity,
        apps: &[Option<String>],
    ) -> Option<ToolResult> {
        if apps.is_empty() {
            return Some(app_not_allowed_result(
                identity,
                None,
                None,
                "App is required for this token",
            ));
        }
        for app in apps {
            match app {
                Some(app) if identity.allows_app(app) => {}
                Some(app) => {
                    return Some(app_not_allowed_result(
                        identity,
                        Some(app),
                        Some(app),
                        format!("App \"{app}\" is not allowed for this token"),
                    ));
                }
                None => {
                    return Some(app_not_allowed_result(
                        identity,
                        None,
                        None,
                        "App is required for this token",
                    ));
                }
            }
        }
        None
    }

    fn check_execute_action_scope(
        &self,
        identity: &CallIdentity,
        name: &str,
        args: &Value,
    ) -> Option<ToolResult> {
        if name != "execute_action" {
            return None;
        }
        let input_app = args
            .pointer("/input/app")
            .and_then(Value::as_str)
            .and_then(trim_nonempty);
        let action_app = args
            .get("action_id")
            .and_then(Value::as_str)
            .and_then(|id| self.catalog.guide(id))
            .map(|action| action.app.clone());
        let requested = input_app.or(action_app)?;
        if identity.allows_app(&requested) {
            None
        } else {
            Some(app_not_allowed_result(
                identity,
                Some(&requested),
                Some(&requested),
                format!("App \"{requested}\" is not allowed for this token"),
            ))
        }
    }
}

fn trim_nonempty(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}
