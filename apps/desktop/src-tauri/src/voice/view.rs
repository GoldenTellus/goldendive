//! Shared helpers for mapping runner/bridge events into bounded DTOs.

use gd_live::{VoiceRunnerState, VoiceTurn};

use crate::session::redact::Redactor;
use crate::voice::types::{
    VoiceEventView, VoiceTurnView, MAX_EVENTS_PER_CALL, MAX_EVENT_ERROR_CHARS,
    MAX_EVENT_TEXT_CHARS, MAX_TURN_CHARS,
};

pub fn state_name(state: VoiceRunnerState) -> &'static str {
    match state {
        VoiceRunnerState::Idle => "idle",
        VoiceRunnerState::Running => "running",
        VoiceRunnerState::Degraded => "degraded",
        VoiceRunnerState::PermissionDenied => "permission_denied",
        VoiceRunnerState::Stopped => "stopped",
        VoiceRunnerState::Failed => "failed",
    }
}

pub fn truncate_chars(text: &str, max: usize) -> String {
    if max == 0 {
        return String::new();
    }
    text.chars().take(max).collect()
}

pub(crate) fn base_event(state: VoiceRunnerState, kind: &str) -> VoiceEventView {
    VoiceEventView {
        kind: kind.to_string(),
        state: state_name(state).to_string(),
        ..Default::default()
    }
}

pub(crate) fn safe_ident(redactor: &Redactor, value: &str) -> String {
    redactor.sanitize_bounded(value, 128)
}

pub(crate) fn safe_reason(redactor: &Redactor, value: &str) -> String {
    redactor.sanitize_bounded(value, MAX_EVENT_ERROR_CHARS)
}

/// Map one pending agent turn into a bounded DTO.
pub fn voice_turn_view(turn: &VoiceTurn) -> VoiceTurnView {
    VoiceTurnView {
        utterance_id: turn.utterance_id,
        text: truncate_chars(&turn.text, MAX_TURN_CHARS),
        source: turn.source.id().to_string(),
        at_ms: turn.at_ms,
    }
}

/// Bound the event list returned/emitted by a single call while preserving the
/// final event (e.g. `audio_ended` after many `audio_out` chunks).
pub fn bound_events(mut events: Vec<VoiceEventView>) -> Vec<VoiceEventView> {
    if events.len() <= MAX_EVENTS_PER_CALL {
        return events;
    }
    let last = events.pop();
    let mut bounded: Vec<VoiceEventView> = events
        .into_iter()
        .take(MAX_EVENTS_PER_CALL.saturating_sub(1))
        .collect();
    if let Some(last) = last {
        bounded.push(last);
    }
    bounded
}

/// Transcript/assistant text is bounded (not secret-redacted: the UI requested it).
pub fn bounded_event_text(text: &str) -> String {
    truncate_chars(text, MAX_EVENT_TEXT_CHARS)
}
