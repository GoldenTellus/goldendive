//! App identifier validation, normalization and the high-risk denylist.
//!
//! App identifiers are opaque canonical strings (macOS bundle identifiers on
//! macOS). Matching is case-insensitive; `.app` path/Info.plist resolution is
//! not implemented in this build (callers supply canonical ids). Wildcards are
//! rejected so an allowlist is always an explicit list of apps.
use std::fmt;

use super::store::TokenError;

/// Maximum accepted app identifier length in characters.
pub const MAX_APP_CHARS: usize = 256;

/// High-risk apps that can never be granted to a token or trusted for control:
/// password managers, terminals, screen-mirroring/consent and remote-control UI.
pub const HIGH_RISK_APPS: &[&str] = &[
    // macOS
    "com.apple.passwords",
    "com.apple.keychainaccess",
    "com.1password.1password",
    "com.bitwarden.desktop",
    "com.apple.terminal",
    "com.googlecode.iterm2",
    "com.apple.screencontinuity",
    "com.apple.usernotificationcenter",
    // Windows (lower-case image name or AppUserModelID)
    "iexplore.exe",
    "1password.exe",
    "bitwarden.exe",
    "keepass.exe",
    "keepassxc.exe",
    "dashlane.exe",
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "windowsterminal.exe",
    "wt.exe",
    "conhost.exe",
    "openconsole.exe",
    "mintty.exe",
    "wsl.exe",
    "bash.exe",
    "consent.exe",
    "logonui.exe",
    "credentialuibroker.exe",
    "lockapp.exe",
    "mstsc.exe",
    "msrdc.exe",
    "anydesk.exe",
    "teamviewer.exe",
    "microsoft.windowsterminal_8wekyb3d8bbwe!app",
];

/// Whether an app identifier is on the hard high-risk denylist.
pub fn is_high_risk_app(app: &str) -> bool {
    let key = app.trim().to_ascii_lowercase();
    HIGH_RISK_APPS.iter().any(|denied| *denied == key)
}

/// Validation failure for one app identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppError {
    Empty,
    Control,
    TooLong,
    Wildcard,
    HighRisk(String),
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("app identifier must not be empty"),
            Self::Control => f.write_str("app identifier must not contain control characters"),
            Self::TooLong => write!(
                f,
                "app identifier must be at most {MAX_APP_CHARS} characters"
            ),
            Self::Wildcard => f.write_str("wildcard app identifiers are not supported"),
            Self::HighRisk(app) => write!(
                f,
                "{app} is high risk (a password manager, terminal, mirroring or remote-control app) and cannot be granted"
            ),
        }
    }
}

/// Validate and trim one app identifier.
pub fn validate_app(raw: &str, reject_high_risk: bool) -> Result<String, AppError> {
    let app = raw.trim();
    if app.is_empty() {
        return Err(AppError::Empty);
    }
    if app.chars().any(char::is_control) {
        return Err(AppError::Control);
    }
    if app.chars().count() > MAX_APP_CHARS {
        return Err(AppError::TooLong);
    }
    if app.contains('*') || app.contains('?') {
        return Err(AppError::Wildcard);
    }
    if reject_high_risk && is_high_risk_app(app) {
        return Err(AppError::HighRisk(app.to_string()));
    }
    Ok(app.to_string())
}

/// Validate a list of app identifiers and dedupe case-insensitively while
/// preserving the first spelling. An empty result is allowed (callers decide
/// whether at least one app is required); an empty allowlist denies all apps.
pub fn normalize_apps(raw: &[String], reject_high_risk: bool) -> Result<Vec<String>, AppError> {
    let mut out: Vec<String> = Vec::with_capacity(raw.len());
    let mut seen: Vec<String> = Vec::new();
    for item in raw {
        let app = validate_app(item, reject_high_risk)?;
        let key = app.to_ascii_lowercase();
        if !seen.iter().any(|existing| existing == &key) {
            seen.push(key);
            out.push(app);
        }
    }
    Ok(out)
}

/// Convert an app validation failure into the store error used by CLI/storage.
pub fn app_error(error: AppError) -> TokenError {
    let message = error.to_string();
    match error {
        AppError::HighRisk(_) => TokenError::HighRisk(message),
        _ => TokenError::InvalidArgs(message),
    }
}

/// Normalize an app list for storage, mapping validation errors to [`TokenError`].
pub fn validated_apps(raw: &[String], reject_high_risk: bool) -> Result<Vec<String>, TokenError> {
    normalize_apps(raw, reject_high_risk).map_err(app_error)
}
