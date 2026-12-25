//! Vision provider contract, shared options and input validation bounds.

use crate::VisionError;

pub const DEFAULT_MAX_TOKENS: u32 = 512;
pub const MAX_MAX_TOKENS: u32 = 8_192;
pub const DEFAULT_TIMEOUT_MS: u64 = 60_000;
pub const DEFAULT_MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_PROMPT_CHARS: usize = 16_384;
pub const MAX_SYSTEM_CHARS: usize = 16_384;
pub const MAX_ERROR_BODY_CHARS: usize = 200;
pub const MAX_FALLBACK_ERROR_CHARS: usize = 512;

/// Options for one vision request. `max_tokens` defaults to 512 and is clamped
/// to `1..=8192` before being sent to a provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskOptions {
    pub system: Option<String>,
    pub max_tokens: u32,
}

impl Default for AskOptions {
    fn default() -> Self {
        Self {
            system: None,
            max_tokens: DEFAULT_MAX_TOKENS,
        }
    }
}

impl AskOptions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_system(mut self, system: impl Into<String>) -> Self {
        self.system = Some(system.into());
        self
    }

    pub fn with_max_tokens(mut self, max_tokens: u32) -> Self {
        self.max_tokens = max_tokens;
        self
    }

    pub fn effective_max_tokens(&self) -> u32 {
        self.max_tokens.clamp(1, MAX_MAX_TOKENS)
    }
}

/// Synchronous vision grounding provider (mirrors `gd_stt::Stt`; callers can
/// wrap calls in an async runtime when needed).
pub trait VisionProvider: Send + Sync {
    /// Ask the provider a question about a PNG/JPEG image.
    fn ask(&self, image: &[u8], prompt: &str, opts: &AskOptions) -> Result<String, VisionError>;

    /// Stable provider name used in fallback diagnostics.
    fn name(&self) -> &str;
}

pub(crate) fn validate_prompt(prompt: &str) -> Result<(), VisionError> {
    if prompt.trim().is_empty() {
        return Err(VisionError::new(
            "invalid_prompt",
            "prompt must not be empty",
        ));
    }
    if prompt.chars().count() > MAX_PROMPT_CHARS {
        return Err(VisionError::new(
            "prompt_too_long",
            format!("prompt exceeds {MAX_PROMPT_CHARS} characters"),
        ));
    }
    Ok(())
}

pub(crate) fn validate_system(system: Option<&str>) -> Result<(), VisionError> {
    if let Some(system) = system {
        if system.chars().count() > MAX_SYSTEM_CHARS {
            return Err(VisionError::new(
                "system_too_long",
                format!("system prompt exceeds {MAX_SYSTEM_CHARS} characters"),
            ));
        }
    }
    Ok(())
}

/// Validate a credential/version value before placing it in an HTTP header.
pub(crate) fn validate_secret_field(
    value: &str,
    code: &'static str,
    label: &str,
) -> Result<(), VisionError> {
    if value.trim().is_empty() {
        return Err(VisionError::new(code, format!("{label} must not be empty")));
    }
    if value.trim() != value || value.chars().any(char::is_control) {
        return Err(VisionError::new(
            code,
            format!("{label} contains invalid whitespace or control characters"),
        ));
    }
    Ok(())
}

pub(crate) fn validate_api_key(api_key: &str) -> Result<(), VisionError> {
    validate_secret_field(api_key, "invalid_api_key", "api key")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_default_and_clamp() {
        let opts = AskOptions::default();
        assert_eq!(opts.system, None);
        assert_eq!(opts.max_tokens, DEFAULT_MAX_TOKENS);
        assert_eq!(AskOptions::new(), opts);
        assert_eq!(
            AskOptions::default()
                .with_max_tokens(0)
                .effective_max_tokens(),
            1
        );
        assert_eq!(
            AskOptions::default()
                .with_max_tokens(99_999)
                .effective_max_tokens(),
            MAX_MAX_TOKENS
        );
        assert_eq!(
            AskOptions::default().with_system("sys").system.as_deref(),
            Some("sys")
        );
    }

    #[test]
    fn validates_prompt_system_and_secrets() {
        assert!(validate_prompt("describe").is_ok());
        assert_eq!(validate_prompt("  ").unwrap_err().code, "invalid_prompt");
        assert_eq!(
            validate_prompt(&"a".repeat(MAX_PROMPT_CHARS + 1))
                .unwrap_err()
                .code,
            "prompt_too_long"
        );
        assert!(validate_system(None).is_ok());
        assert_eq!(
            validate_system(Some(&"s".repeat(MAX_SYSTEM_CHARS + 1)))
                .unwrap_err()
                .code,
            "system_too_long"
        );
        assert!(validate_api_key("sk-test").is_ok());
        assert_eq!(validate_api_key("").unwrap_err().code, "invalid_api_key");
        assert_eq!(validate_api_key(" sk").unwrap_err().code, "invalid_api_key");
        assert_eq!(
            validate_api_key("sk\nbad").unwrap_err().code,
            "invalid_api_key"
        );
    }
}
