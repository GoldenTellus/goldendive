//! Mapping from `gd_live::VoiceRunnerEvent` to bounded, redacted DTOs.

use gd_live::{VoiceRunnerEvent, VoiceRunnerState};
use gd_stt::{AudioError, SpeechEndKind, TtsError};

use crate::session::redact::Redactor;
use crate::voice::bridge_view::map_bridge_event;
use crate::voice::types::VoiceEventView;
use crate::voice::view::{base_event, safe_ident, safe_reason};

fn audio_error_code(error: &AudioError) -> &'static str {
    match error {
        AudioError::PermissionDenied => "permission_denied",
        AudioError::ScreenLocked => "screen_locked",
        AudioError::AuthFailed => "auth_failed",
        AudioError::Timeout => "timeout",
        AudioError::Unavailable(_) => "unavailable",
        AudioError::Denied => "denied",
        AudioError::Busy => "busy",
        AudioError::InvalidArgs(_) => "invalid_args",
        AudioError::Unsupported(_) => "unsupported",
        AudioError::PayloadTooLarge { .. } => "payload_too_large",
        AudioError::Protocol(_) => "protocol",
        AudioError::Helper { .. } => "helper_error",
    }
}

fn tts_error_code(error: &TtsError) -> &'static str {
    match error {
        TtsError::EmptyText => "empty_text",
        TtsError::TooLong { .. } => "text_too_long",
        TtsError::Unsupported(_) => "unsupported",
        TtsError::Backend(_) => "tts_backend",
        TtsError::PermissionDenied => "permission_denied",
        TtsError::AuthFailed => "auth_failed",
        TtsError::Timeout => "timeout",
        TtsError::Unavailable(_) => "unavailable",
        TtsError::Denied => "denied",
        TtsError::Busy => "busy",
        TtsError::InvalidArgs(_) => "invalid_args",
        TtsError::PayloadTooLarge { .. } => "payload_too_large",
        TtsError::Protocol(_) => "protocol",
        TtsError::Helper { .. } => "helper_error",
    }
}

fn error_event(
    state: VoiceRunnerState,
    redactor: &Redactor,
    kind: &str,
    code: &'static str,
    message: &str,
) -> VoiceEventView {
    let mut view = base_event(state, kind);
    view.error_code = Some(code.to_string());
    view.error_message = Some(safe_reason(redactor, message));
    view
}

/// Map one runner event. Transcript text is preserved (bounded); error/reason
/// fields are redacted and control characters stripped.
pub fn map_runner_event(
    state: VoiceRunnerState,
    event: &VoiceRunnerEvent,
    redactor: &Redactor,
) -> VoiceEventView {
    match event {
        VoiceRunnerEvent::Started => base_event(state, "started"),
        VoiceRunnerEvent::Fallback { reason } => error_event(
            state,
            redactor,
            "fallback",
            audio_error_code(reason),
            &reason.to_string(),
        ),
        VoiceRunnerEvent::PermissionDenied { error } => error_event(
            state,
            redactor,
            "permission_denied",
            audio_error_code(error),
            &error.to_string(),
        ),
        VoiceRunnerEvent::TtsFallback { reason } => error_event(
            state,
            redactor,
            "tts_fallback",
            tts_error_code(reason),
            &reason.to_string(),
        ),
        VoiceRunnerEvent::TtsError { error } => error_event(
            state,
            redactor,
            "tts_error",
            tts_error_code(error),
            &error.to_string(),
        ),
        VoiceRunnerEvent::TtsAudioEnded {
            utterance_id,
            audio_end_id,
            kind,
        } => {
            let mut view = base_event(state, "tts_audio_ended");
            view.audio_end_id = Some(safe_ident(redactor, audio_end_id));
            view.speech_utterance_id = utterance_id.as_deref().map(|id| safe_ident(redactor, id));
            match kind {
                SpeechEndKind::Finished => view.reason = Some("finished".into()),
                SpeechEndKind::Cancelled => view.reason = Some("cancelled".into()),
                SpeechEndKind::Error(message) => {
                    view.reason = Some("error".into());
                    view.error_code = Some("tts_failed".into());
                    view.error_message = Some(safe_reason(redactor, message));
                }
            }
            view
        }
        VoiceRunnerEvent::PlaybackEnded { end } => {
            let mut view = base_event(state, "playback_ended");
            view.audio_end_id = Some(safe_ident(redactor, &end.audio_end_id));
            view.reason = Some(safe_reason(redactor, &end.reason));
            view.cancelled = Some(end.cancelled);
            view
        }
        VoiceRunnerEvent::Bridge(event) => map_bridge_event(state, event, redactor),
        VoiceRunnerEvent::AudioError { stage, error } => {
            let mut view = error_event(
                state,
                redactor,
                "audio_error",
                audio_error_code(error),
                &error.to_string(),
            );
            view.stage = Some((*stage).to_string());
            view
        }
        VoiceRunnerEvent::Reconnected { attempt } => {
            let mut view = base_event(state, "reconnected");
            view.attempt = Some(*attempt);
            view
        }
        VoiceRunnerEvent::ReconnectFailed { attempt, error } => {
            let mut view = error_event(
                state,
                redactor,
                "reconnect_failed",
                audio_error_code(error),
                &error.to_string(),
            );
            view.attempt = Some(*attempt);
            view
        }
        VoiceRunnerEvent::Muted { muted } => {
            let mut view = base_event(state, "muted");
            view.muted = Some(*muted);
            view
        }
        VoiceRunnerEvent::BargeIn { reason } => {
            let mut view = base_event(state, "barge_in");
            view.reason = Some(reason.id().to_string());
            view
        }
        VoiceRunnerEvent::Stopped => base_event(state, "stopped"),
    }
}
