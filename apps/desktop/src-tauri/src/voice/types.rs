//! Serialized voice DTOs shared by Tauri commands, `voice://event` and tests.

use serde::{Deserialize, Serialize};

use crate::voice::error::VoiceError;

/// Bound on transcript/assistant text retained in one event.
pub const MAX_EVENT_TEXT_CHARS: usize = 4_000;
/// Bound on error messages/reasons retained in one event.
pub const MAX_EVENT_ERROR_CHARS: usize = 256;
/// Bound on events returned/emitted by one service call.
pub const MAX_EVENTS_PER_CALL: usize = 128;
/// Bound on pending `VoiceTurn` records drained by the service.
pub const MAX_PENDING_TURNS: usize = 16;
/// Bound on one dispatch call's turns (drained per call).
pub const MAX_DISPATCH_TURNS: usize = 4;
/// Bound on recently collected turns retained for dispatch-by-id.
pub const MAX_TAKEN_TURNS: usize = 16;
/// Bound on one agent turn's text.
pub const MAX_TURN_CHARS: usize = 2_000;
const MAX_LANGUAGE_CHARS: usize = 32;
const MAX_TTS_VOICE_CHARS: usize = 128;

/// Start request: gating mode (`continuous` default, or `ptt`), optional STT
/// language hint and optional helper TTS voice id.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VoiceStartRequest {
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub tts_voice: Option<String>,
}

/// Validated start request used to build the pipeline/runner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedStart {
    pub mode: gd_stt::GatingMode,
    pub language: Option<String>,
    pub tts_voice: Option<String>,
}

impl VoiceStartRequest {
    pub fn validate(&self) -> Result<ValidatedStart, VoiceError> {
        let mode = parse_gating_mode(self.mode.as_deref())?;
        let language = optional_field(self.language.as_deref(), "language", MAX_LANGUAGE_CHARS)?;
        if let Some(language) = &language {
            if language
                .chars()
                .any(|ch| ch.is_control() || ch.is_whitespace())
            {
                return Err(VoiceError::invalid_args(
                    "language must be a language code like en or zh-CN",
                ));
            }
        }
        let tts_voice = optional_field(self.tts_voice.as_deref(), "ttsVoice", MAX_TTS_VOICE_CHARS)?;
        Ok(ValidatedStart {
            mode,
            language,
            tts_voice,
        })
    }
}

fn parse_gating_mode(raw: Option<&str>) -> Result<gd_stt::GatingMode, VoiceError> {
    let value = raw.map(str::trim).filter(|value| !value.is_empty());
    match value.unwrap_or("continuous") {
        "continuous" | "realtime" => Ok(gd_stt::GatingMode::Continuous),
        "ptt" | "push_to_talk" | "push-to-talk" => Ok(gd_stt::GatingMode::PushToTalk),
        "wake" => Err(VoiceError::invalid_args(
            "wake gating requires a local wake detector and is not available in the desktop voice slice",
        )),
        _ => Err(VoiceError::invalid_args(
            "mode must be 'continuous' or 'ptt'",
        )),
    }
}

fn optional_field(
    raw: Option<&str>,
    name: &str,
    max_chars: usize,
) -> Result<Option<String>, VoiceError> {
    let Some(value) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if value.chars().any(char::is_control) {
        return Err(VoiceError::invalid_args(format!(
            "{name} contains control characters"
        )));
    }
    if value.chars().count() > max_chars {
        return Err(VoiceError::invalid_args(format!(
            "{name} exceeds {max_chars} characters"
        )));
    }
    Ok(Some(value.to_string()))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VoiceStatusView {
    /// idle | running | degraded | permission_denied | stopped | failed
    pub state: String,
    pub active: bool,
    pub muted: bool,
    pub helper_available: bool,
    pub helper_code: Option<String>,
    pub engine_ready: bool,
    pub mode: Option<String>,
    pub pending_turns: usize,
}

/// Bounded, content-safe voice event DTO. PCM samples are never serialized.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VoiceEventView {
    pub kind: String,
    pub state: String,
    pub utterance_id: Option<u64>,
    pub speech_utterance_id: Option<String>,
    pub text: Option<String>,
    pub source: Option<String>,
    pub audio_end_id: Option<String>,
    pub audio_ms: Option<u64>,
    pub started_at_ms: Option<u64>,
    pub truncated: Option<bool>,
    pub cancelled: Option<bool>,
    pub speech_fallback: Option<bool>,
    pub final_chunk: Option<bool>,
    pub sample_rate_hz: Option<u32>,
    pub muted: Option<bool>,
    pub reason: Option<String>,
    pub stage: Option<String>,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub attempt: Option<u32>,
    pub delay_ms: Option<u64>,
    pub revalidate: Option<bool>,
    pub replay: Option<bool>,
    pub phase: Option<String>,
    pub is_final: Option<bool>,
    pub call_id: Option<String>,
    pub name: Option<String>,
    pub at_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VoiceOutcomeView {
    pub status: VoiceStatusView,
    pub events: Vec<VoiceEventView>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VoiceTurnView {
    pub utterance_id: u64,
    pub text: String,
    pub source: String,
    pub at_ms: u64,
}
