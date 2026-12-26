//! Desktop settings bridge for the gd-mcp browser control policy
//! (`state_dir/browsers.json`). Uses the same `BrowserPolicy` implementation as
//! `/browsers` and CLI `browsers`; all writes are App-source and fail closed on
//! corrupt/insecure config via the shared policy layer.

pub mod commands;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

use gd_mcp::browser::{BrowserError, BrowserId, BrowserPolicy, BrowserSource, BROWSERS_FILE};
use gd_platform::StatePaths;
use serde::Serialize;
use serde_json::{json, Value};

pub use commands::{
    browser_settings_ack, browser_settings_get, browser_settings_mcp_grant, browser_settings_set,
};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BrowserSettingsError {
    pub status: u16,
    pub code: String,
    pub message: String,
}

impl BrowserSettingsError {
    fn unavailable(message: impl Into<String>) -> Self {
        Self {
            status: 503,
            code: "browser_settings_unavailable".into(),
            message: message.into(),
        }
    }

    fn from_browser(error: BrowserError) -> Self {
        let status = match error.code() {
            "browser_policy_app_only" => 403,
            "browser_config_io" | "browser_config_corrupt" => 500,
            "browser_off" | "mcp_browser_off" | "app_not_allowed" => 403,
            _ => 400,
        };
        Self {
            status,
            code: error.code.to_string(),
            message: error.message,
        }
    }
}

pub struct BrowserSettingsService {
    path: Option<PathBuf>,
}

impl BrowserSettingsService {
    pub fn from_environment() -> Self {
        let path = StatePaths::current().map(|paths| paths.state_dir.join(BROWSERS_FILE));
        Self { path }
    }

    pub fn with_path(path: impl Into<PathBuf>) -> Self {
        Self {
            path: Some(path.into()),
        }
    }

    fn policy(&self) -> Result<BrowserPolicy, BrowserSettingsError> {
        let path = self.path.as_ref().ok_or_else(|| {
            BrowserSettingsError::unavailable(
                "cannot resolve the per-user state directory (HOME is not set)",
            )
        })?;
        Ok(BrowserPolicy::new(path.clone()))
    }

    pub fn view(&self) -> Result<Value, BrowserSettingsError> {
        let policy = self.policy()?;
        Ok(policy.status_json())
    }

    pub fn set_browser(&self, browser: &str, enabled: bool) -> Result<Value, BrowserSettingsError> {
        let policy = self.policy()?;
        let id = BrowserId::parse(browser).ok_or_else(|| BrowserSettingsError {
            status: 400,
            code: "invalid_browser".into(),
            message: format!("unknown browser id: {browser}"),
        })?;
        let result = if enabled {
            policy.enable(id, BrowserSource::App)
        } else {
            policy.disable(id, BrowserSource::App)
        };
        result.map_err(BrowserSettingsError::from_browser)?;
        Ok(policy.status_json())
    }

    pub fn acknowledge_first_use(&self) -> Result<Value, BrowserSettingsError> {
        let policy = self.policy()?;
        policy
            .ack_first_use(BrowserSource::App)
            .map_err(BrowserSettingsError::from_browser)?;
        Ok(policy.status_json())
    }

    pub fn set_mcp_grant(&self, granted: bool) -> Result<Value, BrowserSettingsError> {
        let policy = self.policy()?;
        let result = if granted {
            policy.mcp_grant(BrowserSource::App)
        } else {
            policy.revoke_mcp_grant(BrowserSource::App)
        };
        result.map_err(BrowserSettingsError::from_browser)?;
        Ok(policy.status_json())
    }
}

pub fn unavailable_view(message: &str) -> Value {
    json!({
        "configPath": "",
        "failClosed": true,
        "configError": message,
        "configErrorCode": "unavailable",
        "browsers": [],
        "firstUseAck": false,
        "firstUsePrompt": true,
        "mcpBrowserControl": {"granted": false, "grantedAt": Value::Null},
    })
}
