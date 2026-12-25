//! Browser switch document (`state_dir/browsers.json`) schema and parser.
use serde::{Deserialize, Serialize};

use super::error::BrowserError;
pub use super::types::{BrowserId, BrowserSource};

pub const BROWSERS_FILE: &str = "browsers.json";
pub const BROWSERS_CONFIG_VERSION: u32 = 1;

fn default_true() -> bool {
    true
}

fn default_version() -> u32 {
    BROWSERS_CONFIG_VERSION
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BrowserSwitches {
    #[serde(default = "default_true")]
    pub chrome: bool,
    #[serde(default = "default_true")]
    pub chromium: bool,
    #[serde(default = "default_true")]
    pub edge: bool,
    #[serde(default = "default_true")]
    pub brave: bool,
    #[serde(default = "default_true")]
    pub arc: bool,
    #[serde(default = "default_true")]
    pub safari: bool,
}

impl Default for BrowserSwitches {
    fn default() -> Self {
        Self {
            chrome: true,
            chromium: true,
            edge: true,
            brave: true,
            arc: true,
            safari: true,
        }
    }
}

impl BrowserSwitches {
    pub(crate) fn get(&self, browser: BrowserId) -> bool {
        match browser {
            BrowserId::Chrome => self.chrome,
            BrowserId::Chromium => self.chromium,
            BrowserId::Edge => self.edge,
            BrowserId::Brave => self.brave,
            BrowserId::Arc => self.arc,
            BrowserId::Safari => self.safari,
        }
    }

    pub(crate) fn set(&mut self, browser: BrowserId, enabled: bool) {
        match browser {
            BrowserId::Chrome => self.chrome = enabled,
            BrowserId::Chromium => self.chromium = enabled,
            BrowserId::Edge => self.edge = enabled,
            BrowserId::Brave => self.brave = enabled,
            BrowserId::Arc => self.arc = enabled,
            BrowserId::Safari => self.safari = enabled,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub(crate) struct McpGrant {
    #[serde(default)]
    pub granted: bool,
    #[serde(
        rename = "grantedAt",
        alias = "granted_at",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub granted_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BrowserDoc {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub browsers: BrowserSwitches,
    #[serde(rename = "firstUseAck", alias = "first_use_ack", default)]
    pub first_use_ack: bool,
    #[serde(rename = "mcpBrowserControl", alias = "mcp_browser_control", default)]
    pub mcp_browser_control: McpGrant,
}

impl Default for BrowserDoc {
    fn default() -> Self {
        Self {
            version: BROWSERS_CONFIG_VERSION,
            browsers: BrowserSwitches::default(),
            first_use_ack: false,
            mcp_browser_control: McpGrant::default(),
        }
    }
}

pub(crate) fn parse_doc(text: &str, path: &std::path::Path) -> Result<BrowserDoc, BrowserError> {
    let doc: BrowserDoc = serde_json::from_str(text).map_err(|error| {
        BrowserError::new(
            "browser_config_corrupt",
            format!("{}: invalid browsers config: {error}", path.display()),
        )
    })?;
    if doc.version != BROWSERS_CONFIG_VERSION {
        return Err(BrowserError::new(
            "browser_config_corrupt",
            format!(
                "{}: unsupported browsers config version {}",
                path.display(),
                doc.version
            ),
        ));
    }
    Ok(doc)
}
