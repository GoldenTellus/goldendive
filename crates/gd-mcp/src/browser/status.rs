//! Read-only browser policy status JSON (fail-closed view on config errors).
use serde_json::{json, Value};

use super::config::BrowserDoc;
use super::types::BrowserId;
use super::BrowserPolicy;

pub(crate) fn status_json(policy: &BrowserPolicy) -> Value {
    let config_path = policy.path().display().to_string();
    match policy.load_doc() {
        Ok(doc) => json!({
            "configPath": config_path,
            "failClosed": false,
            "configError": Value::Null,
            "configErrorCode": Value::Null,
            "browsers": browsers_json(Some(&doc)),
            "firstUseAck": doc.first_use_ack,
            "firstUsePrompt": !doc.first_use_ack,
            "mcpBrowserControl": {
                "granted": doc.mcp_browser_control.granted,
                "grantedAt": doc.mcp_browser_control.granted_at,
            },
        }),
        Err(error) => json!({
            "configPath": config_path,
            "failClosed": true,
            "configError": error.message,
            "configErrorCode": error.code,
            "browsers": browsers_json(None),
            "firstUseAck": false,
            "firstUsePrompt": true,
            "mcpBrowserControl": {"granted": false, "grantedAt": Value::Null},
        }),
    }
}

fn browsers_json(doc: Option<&BrowserDoc>) -> Vec<Value> {
    BrowserId::ALL
        .iter()
        .map(|browser| {
            let enabled = doc.map(|doc| doc.browsers.get(*browser)).unwrap_or(false);
            json!({
                "id": browser.key(),
                "name": browser.display_name(),
                "bundle": browser.app_bundle(),
                "enabled": enabled,
            })
        })
        .collect()
}
