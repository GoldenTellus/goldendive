//! Desktop voice vertical slice: helper AVFoundation audio capture -> VAD ->
//! cloud STT (`OpenAiCompatibleStt` wrapped in `BatchSttAsr`) -> `VoiceRunner`/
//! `VoiceBridge` -> helper AVSpeech TTS/playback.
//!
//! BYOK provider config comes from per-user `config.json` (`api_key_env` only;
//! keys are read from env), helper auth is shared with `HelperManager`, and
//! failures are structured 400/503 errors. Secrets, PCM samples and transcript
//! text are never logged; `voice://event` DTOs omit PCM and raw args. Nothing
//! auto-starts on app launch.

pub mod bridge_view;
pub mod commands;
pub mod config;
pub mod dispatch;
pub mod engine;
pub mod error;
pub mod factory;
pub mod runner_view;
pub mod service;
pub mod types;
pub mod view;

pub use commands::{
    voice_cancel, voice_dispatch_turns, voice_poll, voice_ptt, voice_speak, voice_start,
    voice_status, voice_stop, voice_take_turns, VOICE_EVENT,
};
pub use dispatch::{
    dispatch_turns, VoiceDispatchRequest, VoiceDispatchTurnView, VoiceDispatchView,
};
pub use engine::VoiceEngine;
pub use error::VoiceError;
pub use service::{EngineFactory, HelperProbe, SecretSource, VoiceService};
pub use types::{
    VoiceEventView, VoiceOutcomeView, VoiceStartRequest, VoiceStatusView, VoiceTurnView,
    MAX_DISPATCH_TURNS, MAX_PENDING_TURNS, MAX_TAKEN_TURNS, MAX_TURN_CHARS,
};
