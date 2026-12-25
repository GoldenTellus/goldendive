//! Browser identifiers and caller sources for browser control policy.
use serde::Serialize;

/// Browsers with independent switches in the persistent browser policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BrowserId {
    Chrome,
    Chromium,
    Edge,
    Brave,
    Arc,
    Safari,
}

impl BrowserId {
    pub const ALL: [BrowserId; 6] = [
        Self::Chrome,
        Self::Chromium,
        Self::Edge,
        Self::Brave,
        Self::Arc,
        Self::Safari,
    ];

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "chrome" | "google-chrome" | "googlechrome" => Some(Self::Chrome),
            "chromium" | "chrome-chromium" => Some(Self::Chromium),
            "edge" | "microsoft-edge" | "msedge" => Some(Self::Edge),
            "brave" | "brave-browser" => Some(Self::Brave),
            "arc" => Some(Self::Arc),
            "safari" => Some(Self::Safari),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Chrome => "chrome",
            Self::Chromium => "chromium",
            Self::Edge => "edge",
            Self::Brave => "brave",
            Self::Arc => "arc",
            Self::Safari => "safari",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Chrome => "Google Chrome",
            Self::Chromium => "Chromium",
            Self::Edge => "Microsoft Edge",
            Self::Brave => "Brave",
            Self::Arc => "Arc",
            Self::Safari => "Safari",
        }
    }

    /// macOS bundle identifier for the browser application.
    pub fn app_bundle(self) -> &'static str {
        match self {
            Self::Chrome => "com.google.Chrome",
            Self::Chromium => "org.chromium.Chromium",
            Self::Edge => "com.microsoft.edgemac",
            Self::Brave => "com.brave.Browser",
            Self::Arc => "company.thebrowser.Browser",
            Self::Safari => "com.apple.Safari",
        }
    }
}

/// Request origin. Only [`BrowserSource::App`] may mutate browser policy;
/// command-bar and delegate callers are exempt from the global MCP grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BrowserSource {
    App,
    CommandBar,
    Delegate,
    Mcp,
    Plugin,
}

impl BrowserSource {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "app" | "desktop" => Some(Self::App),
            "command_bar" | "command-bar" | "commandbar" => Some(Self::CommandBar),
            "delegate" => Some(Self::Delegate),
            "mcp" => Some(Self::Mcp),
            "plugin" => Some(Self::Plugin),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::App => "app",
            Self::CommandBar => "command_bar",
            Self::Delegate => "delegate",
            Self::Mcp => "mcp",
            Self::Plugin => "plugin",
        }
    }

    /// Only the App (local owner UI/CLI) may change browser policy.
    pub fn can_write_config(self) -> bool {
        matches!(self, Self::App)
    }

    /// MCP and plugin callers require the global one-time `mcpBrowserControl`
    /// grant; App, command bar and delegated tasks do not.
    pub fn requires_mcp_grant(self) -> bool {
        matches!(self, Self::Mcp | Self::Plugin)
    }
}
