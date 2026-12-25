//! Persistent browser control policy (`state_dir/browsers.json`).
//!
//! Per-browser switches default to enabled and are re-read on every check
//! (hot reload). Corrupt, unreadable or unsupported config turns **all**
//! browsers off (fail closed). Writes are atomic, file mode 0600 / parent 0700,
//! refuse symlinks and only accept the [`BrowserSource::App`] source.
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::client_tokens::file;
use crate::client_tokens::{is_high_risk_app, iso8601_now};

use super::config::{
    parse_doc, BrowserDoc, BrowserId, BrowserSource, BROWSERS_CONFIG_VERSION, BROWSERS_FILE,
};
use super::error::BrowserError;

/// File-backed browser policy; cheap to clone and always re-read (hot reload).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserPolicy {
    path: PathBuf,
}

impl BrowserPolicy {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Open a browser policy at an explicit `browsers.json` path.
    pub fn load(path: impl Into<PathBuf>) -> Self {
        Self::new(path)
    }

    /// `StatePaths.state_dir/browsers.json`.
    pub fn for_state_paths(paths: &gd_platform::StatePaths) -> Self {
        Self::new(paths.state_dir.join(BROWSERS_FILE))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether one browser is currently enabled. Read errors fail closed.
    pub fn is_enabled(&self, browser: BrowserId) -> bool {
        self.load_doc()
            .map(|doc| doc.browsers.get(browser))
            .unwrap_or(false)
    }

    /// Whether the global one-time `mcpBrowserControl` grant is active. Read
    /// errors fail closed.
    pub fn mcp_allowed(&self) -> bool {
        self.load_doc()
            .map(|doc| doc.mcp_browser_control.granted)
            .unwrap_or(false)
    }

    pub fn first_use_acknowledged(&self) -> bool {
        self.load_doc()
            .map(|doc| doc.first_use_ack)
            .unwrap_or(false)
    }

    pub fn needs_first_use_prompt(&self) -> bool {
        !self.first_use_acknowledged()
    }

    /// Check a browser action for `source`. Stable denials: `browser_off` for
    /// a disabled browser or unusable config, `mcp_browser_off` when an
    /// MCP/plugin caller lacks the global grant.
    pub fn check(&self, browser: BrowserId, source: BrowserSource) -> Result<(), BrowserError> {
        let doc = self.load_doc().map_err(|error| {
            BrowserError::new(
                "browser_off",
                format!("browser control is off: {}", error.message),
            )
        })?;
        if !doc.browsers.get(browser) {
            return Err(BrowserError::new(
                "browser_off",
                format!("{} control is disabled", browser.display_name()),
            ));
        }
        if source.requires_mcp_grant() && !doc.mcp_browser_control.granted {
            return Err(BrowserError::new(
                "mcp_browser_off",
                "mcpBrowserControl grant is disabled or not yet granted",
            ));
        }
        Ok(())
    }

    /// High-risk bundle/app denylist shared with the rest of gd-mcp.
    pub fn check_browser_app(&self, app: &str) -> Result<(), BrowserError> {
        if is_high_risk_app(app) {
            return Err(BrowserError::new(
                "app_not_allowed",
                format!("{app} is high risk and cannot be used for browser actions"),
            ));
        }
        Ok(())
    }

    /// Enable one browser (App source only).
    pub fn enable(&self, browser: BrowserId, source: BrowserSource) -> Result<(), BrowserError> {
        self.update(source, |doc| {
            doc.browsers.set(browser, true);
            Ok(())
        })
    }

    /// Disable one browser (App source only).
    pub fn disable(&self, browser: BrowserId, source: BrowserSource) -> Result<(), BrowserError> {
        self.update(source, |doc| {
            doc.browsers.set(browser, false);
            Ok(())
        })
    }

    /// Acknowledge the first-use prompt (App source only).
    pub fn ack_first_use(&self, source: BrowserSource) -> Result<(), BrowserError> {
        self.update(source, |doc| {
            doc.first_use_ack = true;
            Ok(())
        })
    }

    /// Grant global browser control to MCP/plugin callers (App source only).
    pub fn mcp_grant(&self, source: BrowserSource) -> Result<(), BrowserError> {
        self.update(source, |doc| {
            if !doc.mcp_browser_control.granted {
                doc.mcp_browser_control.granted = true;
                doc.mcp_browser_control.granted_at = Some(iso8601_now());
            }
            Ok(())
        })
    }

    /// Revoke the global MCP grant; subsequent MCP checks return `mcp_browser_off`.
    pub fn revoke_mcp_grant(&self, source: BrowserSource) -> Result<(), BrowserError> {
        self.update(source, |doc| {
            doc.mcp_browser_control.granted = false;
            doc.mcp_browser_control.granted_at = None;
            Ok(())
        })
    }

    /// Read-only status JSON for `/browsers` and CLI `browsers list`.
    pub fn status_json(&self) -> Value {
        super::status::status_json(self)
    }

    pub(crate) fn load_doc(&self) -> Result<BrowserDoc, BrowserError> {
        let raw = file::read_optional(&self.path)
            .map_err(|error| BrowserError::new("browser_config_io", error.to_string()))?;
        match raw {
            None => Ok(BrowserDoc::default()),
            Some(text) => parse_doc(&text, &self.path),
        }
    }

    fn update<T>(
        &self,
        source: BrowserSource,
        mut change: impl FnMut(&mut BrowserDoc) -> Result<T, BrowserError>,
    ) -> Result<T, BrowserError> {
        if !source.can_write_config() {
            return Err(BrowserError::new(
                "browser_policy_app_only",
                format!(
                    "browser policy writes require the App source (got {})",
                    source.as_str()
                ),
            ));
        }
        for attempt in 0..8u32 {
            let raw = file::read_optional(&self.path)
                .map_err(|error| BrowserError::new("browser_config_io", error.to_string()))?;
            let mut doc = match &raw {
                None => BrowserDoc::default(),
                Some(text) => parse_doc(text, &self.path)?,
            };
            let value = change(&mut doc)?;
            doc.version = BROWSERS_CONFIG_VERSION;
            let body = format!(
                "{}\n",
                serde_json::to_string_pretty(&doc).map_err(|error| BrowserError::new(
                    "browser_config_io",
                    format!("serialize failed: {error}")
                ))?
            );
            let tmp = file::write_temp(&self.path, &body, attempt)
                .map_err(|error| BrowserError::new("browser_config_io", error.to_string()))?;
            if file::replace_if_unchanged(&self.path, &tmp, raw.as_deref())
                .map_err(|error| BrowserError::new("browser_config_io", error.to_string()))?
            {
                return Ok(value);
            }
        }
        Err(BrowserError::new(
            "browser_config_io",
            format!(
                "{}: browsers config kept changing; update aborted",
                self.path.display()
            ),
        ))
    }
}
