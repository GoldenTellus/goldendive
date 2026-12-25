//! MCP `execute_action` adapter for `browser.*` actions. The source is always
//! `BrowserSource::Mcp` (never spoofable from input), so the global
//! `mcpBrowserControl` grant is required.
use serde_json::Value;

use crate::registry::ToolError;

use super::config::{BrowserId, BrowserSource};
use super::controller::{BrowserController, BrowserRequest};

pub const BROWSER_ACTION_PREFIX: &str = "browser.";
pub const MCP_BROWSER_OWNER: &str = "mcp";

pub fn is_browser_action(id: &str) -> bool {
    id.starts_with(BROWSER_ACTION_PREFIX)
}

pub fn execute_browser_action(
    controller: &BrowserController,
    id: &str,
    input: &Value,
) -> Result<Value, ToolError> {
    if let Some(source) = input.get("source").and_then(Value::as_str) {
        if !source.eq_ignore_ascii_case("mcp") {
            return Err(ToolError::new(
                "invalid_args",
                "browser action source is fixed to mcp",
            ));
        }
    }
    let browser_raw = optional_text(input, "browser")
        .ok_or_else(|| ToolError::new("invalid_args", "input.browser is required"))?;
    let browser = BrowserId::parse(&browser_raw).ok_or_else(|| {
        ToolError::new(
            "invalid_args",
            "input.browser must be chrome, chromium, edge, brave, arc or safari",
        )
    })?;
    let owner = optional_text(input, "owner").unwrap_or_else(|| MCP_BROWSER_OWNER.to_string());
    let endpoint = optional_text(input, "endpoint");
    let target = optional_text(input, "target");
    let app = optional_text(input, "app");
    let request = BrowserRequest {
        browser,
        source: BrowserSource::Mcp,
        owner: &owner,
        endpoint: endpoint.as_deref(),
        target: target.as_deref(),
        app: app.as_deref(),
    };
    let outcome = match id {
        "browser.list_tabs" => controller.list_tabs(&request),
        "browser.click_text" => {
            let text = required_text(input, "text")?;
            controller.click_text(&request, &text)
        }
        "browser.type" => {
            let text = required_text(input, "text")?;
            controller.type_text(&request, &text)
        }
        "browser.navigate" => {
            let url = required_text(input, "url")?;
            controller.navigate(&request, &url)
        }
        _ => {
            return Err(ToolError::new(
                "action_not_found",
                format!("unknown browser action: {id}"),
            ));
        }
    }
    .map_err(|error| ToolError::new(error.code, error.message))?;
    Ok(outcome.to_json())
}

fn optional_text(input: &Value, key: &str) -> Option<String> {
    input
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn required_text(input: &Value, key: &str) -> Result<String, ToolError> {
    optional_text(input, key)
        .ok_or_else(|| ToolError::new("invalid_args", format!("input.{key} is required")))
}
