//! Ordered fallback chain across vision providers.

use std::fmt;

use crate::error::truncate_chars;
use crate::provider::{AskOptions, VisionProvider, MAX_FALLBACK_ERROR_CHARS};
use crate::VisionError;

/// Tries providers in order and returns the first successful answer. If every
/// provider fails, returns a bounded aggregated error naming each provider.
pub struct FallbackVision {
    pub providers: Vec<Box<dyn VisionProvider>>,
}

impl FallbackVision {
    pub fn new(providers: Vec<Box<dyn VisionProvider>>) -> Self {
        Self { providers }
    }
}

impl VisionProvider for FallbackVision {
    fn name(&self) -> &str {
        "fallback"
    }

    fn ask(&self, image: &[u8], prompt: &str, opts: &AskOptions) -> Result<String, VisionError> {
        if self.providers.is_empty() {
            return Err(VisionError::new(
                "fallback_failed",
                "no vision providers configured",
            ));
        }
        let mut failures = Vec::with_capacity(self.providers.len());
        for provider in &self.providers {
            match provider.ask(image, prompt, opts) {
                Ok(text) => return Ok(text),
                Err(err) => failures.push(format!("{}: {}", provider.name(), err)),
            }
        }
        let message = format!("all vision providers failed: {}", failures.join("; "));
        Err(VisionError::new(
            "fallback_failed",
            truncate_chars(&message, MAX_FALLBACK_ERROR_CHARS),
        ))
    }
}

impl fmt::Debug for FallbackVision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = self.providers.iter().map(|p| p.name()).collect();
        f.debug_struct("FallbackVision")
            .field("providers", &names)
            .finish()
    }
}
