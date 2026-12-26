//! Voice TTS control-plane backend boundary for `/agent/voice` and
//! `/agent/voice/preview`.
//!
//! Production uses the native helper (`tts.voices` / `tts.speak` through the
//! owner-only helper Unix socket). Tests inject a fake [`VoiceTtsBackend`];
//! missing helper/auth/permission/TCC conditions map to structured errors
//! without pretending that speech happened.

use std::path::PathBuf;

use gd_stt::{HelperTts, SpeechVoice, SpeechVoiceList, TtsEngine, TtsError, TtsOutput, TtsRequest};

use crate::control_plane::ControlError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoicePreview {
    pub audio_end_id: String,
    pub utterance_id: Option<String>,
    pub speech_fallback: bool,
    pub chars: usize,
}

/// Blocking TTS backend boundary used by the control plane.
pub trait VoiceTtsBackend: Send {
    fn voices(&mut self, language: Option<&str>, limit: u32) -> Result<SpeechVoiceList, TtsError>;

    fn preview(&mut self, text: &str, voice: Option<&str>) -> Result<VoicePreview, TtsError>;
}

/// Helper-socket-backed TTS backend (`tts.voices` / `tts.speak` via a fresh
/// owner-only connection per request; the token is only sent in the helper
/// request auth field and never logged or returned).
pub struct SocketVoiceTtsBackend {
    socket_path: PathBuf,
    auth_token: Option<String>,
}

impl SocketVoiceTtsBackend {
    pub fn new(socket_path: impl Into<PathBuf>, auth_token: Option<String>) -> Self {
        Self {
            socket_path: socket_path.into(),
            auth_token: auth_token.filter(|value| !value.trim().is_empty()),
        }
    }

    pub fn socket_path(&self) -> &std::path::Path {
        &self.socket_path
    }
}

#[cfg(unix)]
fn helper_tts(
    socket_path: &std::path::Path,
    token: Option<&str>,
) -> Result<HelperTts<gd_macos_client::MacosHelperClient<gd_macos_client::UnixTransport>>, TtsError>
{
    let transport = gd_macos_client::UnixTransport::connect(socket_path)
        .map_err(|error| TtsError::Unavailable(sanitize(&format!("{error:?}"), 240)))?;
    let mut client = gd_macos_client::MacosHelperClient::new(transport);
    if let Some(token) = token {
        client = client.with_auth(token);
    }
    Ok(HelperTts::new(client))
}

#[cfg(not(unix))]
fn helper_tts_unavailable() -> TtsError {
    TtsError::Unavailable("helper socket transport is only supported on Unix".into())
}

impl VoiceTtsBackend for SocketVoiceTtsBackend {
    fn voices(&mut self, language: Option<&str>, limit: u32) -> Result<SpeechVoiceList, TtsError> {
        #[cfg(unix)]
        {
            let mut tts = helper_tts(&self.socket_path, self.auth_token.as_deref())?;
            tts.voices(language, Some(limit))
        }
        #[cfg(not(unix))]
        {
            let _ = (language, limit);
            Err(helper_tts_unavailable())
        }
    }

    fn preview(&mut self, text: &str, voice: Option<&str>) -> Result<VoicePreview, TtsError> {
        #[cfg(unix)]
        {
            let mut tts = helper_tts(&self.socket_path, self.auth_token.as_deref())?;
            let mut request = TtsRequest::new(text);
            if let Some(voice) = voice {
                request = request.with_voice(voice);
            }
            let output: TtsOutput = tts.synthesize(&request)?;
            Ok(preview_from_output(&output, tts.last_utterance_id(), text))
        }
        #[cfg(not(unix))]
        {
            let _ = (text, voice);
            Err(helper_tts_unavailable())
        }
    }
}

fn preview_from_output(output: &TtsOutput, utterance_id: Option<&str>, text: &str) -> VoicePreview {
    VoicePreview {
        audio_end_id: output.audio_end_id.clone(),
        utterance_id: utterance_id.map(str::to_string),
        speech_fallback: output.speech_fallback,
        chars: text.chars().count(),
    }
}

fn sanitize(value: &str, limit: usize) -> String {
    value
        .chars()
        .filter(|ch| !ch.is_control())
        .take(limit)
        .collect()
}

/// Stable structured control-plane mapping for TTS errors. Never includes
/// spoken text, voice helper tokens or raw helper arguments.
pub fn control_error_from_tts(error: TtsError) -> ControlError {
    let message = sanitize(&format!("{error:?}"), 240);
    match error {
        TtsError::EmptyText => ControlError::invalid("text must not be empty"),
        TtsError::TooLong { chars, max } => {
            ControlError::invalid(format!("text is too long ({chars} chars, max {max})"))
        }
        TtsError::InvalidArgs(_) => ControlError::invalid(message),
        TtsError::PermissionDenied => ControlError::new(503, "helper_permission", message),
        TtsError::AuthFailed => ControlError::new(503, "helper_auth_failed", message),
        TtsError::Timeout => ControlError::new(503, "helper_timeout", message),
        TtsError::Unavailable(_) => ControlError::new(503, "helper_unavailable", message),
        TtsError::Denied => ControlError::new(403, "tts_denied", message),
        TtsError::Busy => ControlError::new(409, "voice_busy", message),
        TtsError::Unsupported(_) => ControlError::new(503, "voice_unsupported", message),
        TtsError::Backend(_) => ControlError::new(503, "voice_backend", message),
        TtsError::PayloadTooLarge { .. } => ControlError::new(413, "payload_too_large", message),
        TtsError::Protocol(_) => ControlError::new(502, "helper_protocol", message),
        TtsError::Helper { code, .. } => ControlError::new(
            503,
            "helper_error",
            format!("helper TTS error ({})", sanitize(&code, 64)),
        ),
    }
}

pub fn voices_json(list: &SpeechVoiceList) -> serde_json::Value {
    let voices: Vec<serde_json::Value> = list.voices.iter().map(voice_json).collect();
    serde_json::json!({
        "backend": "helper",
        "voices": voices,
        "count": list.count,
        "total": list.total,
        "limit": list.limit,
    })
}

fn voice_json(voice: &SpeechVoice) -> serde_json::Value {
    serde_json::json!({
        "id": voice.id,
        "name": voice.name,
        "language": voice.language,
        "quality": voice.quality,
    })
}

pub fn preview_json(preview: &VoicePreview) -> serde_json::Value {
    serde_json::json!({
        "ok": true,
        "audio_end_id": preview.audio_end_id,
        "utterance_id": preview.utterance_id,
        "speech_fallback": preview.speech_fallback,
        "chars": preview.chars,
    })
}
