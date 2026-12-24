//! Voice input primitives: VAD, instant shortcuts, local model registry and STT/TTS traits.
#![forbid(unsafe_code)]

pub mod instant;
pub mod models;
pub mod vad;

pub use instant::{builtin_rules, match_instant, InstantMatcher, InstantRule};
pub use models::{LocalModel, ModelKind, ModelRegistry};
pub use vad::{EnergyVad, VadConfig, VadEvent};

pub trait Stt: Send + Sync {
    fn transcribe(&self, samples: &[i16], sample_rate_hz: u32) -> Result<String, String>;
}
pub trait Tts: Send + Sync {
    fn synthesize(&self, text: &str) -> Result<Vec<i16>, String>;
}
