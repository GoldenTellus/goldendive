//! Mapping from `gd_live::VoiceBridgeEvent` to bounded, redacted DTOs.

use gd_live::{LivePhase, LiveStopReason, VoiceBridgeEvent, VoiceRunnerState};

use crate::session::redact::Redactor;
use crate::voice::types::VoiceEventView;
use crate::voice::view::{base_event, bounded_event_text, safe_ident, safe_reason};

fn live_stop_reason_name(reason: LiveStopReason) -> &'static str {
    match reason {
        LiveStopReason::Muted => "muted",
        LiveStopReason::Cancelled => "cancelled",
        LiveStopReason::Closed => "closed",
        LiveStopReason::AuthFailed => "auth_failed",
        LiveStopReason::MaxAttempts => "max_attempts",
        LiveStopReason::ProtocolError => "protocol_error",
    }
}

fn phase_name(phase: LivePhase) -> &'static str {
    match phase {
        LivePhase::Idle => "idle",
        LivePhase::Connecting => "connecting",
        LivePhase::Streaming => "streaming",
        LivePhase::Playing => "playing",
        LivePhase::Acting => "acting",
        LivePhase::Reconnecting => "reconnecting",
        LivePhase::Stopped => "stopped",
    }
}

pub fn map_bridge_event(
    state: VoiceRunnerState,
    event: &VoiceBridgeEvent,
    redactor: &Redactor,
) -> VoiceEventView {
    match event {
        // Provider commands may carry PCM (append audio); never serialize args.
        VoiceBridgeEvent::ProviderCommand(_) => base_event(state, "provider_command"),
        VoiceBridgeEvent::SpeechStarted {
            utterance_id,
            started_at_ms,
        } => {
            let mut view = base_event(state, "speech_started");
            view.utterance_id = Some(*utterance_id);
            view.started_at_ms = Some(*started_at_ms);
            view
        }
        VoiceBridgeEvent::SpeechEnded {
            utterance_id,
            audio_ms,
            truncated,
        } => {
            let mut view = base_event(state, "speech_ended");
            view.utterance_id = Some(*utterance_id);
            view.audio_ms = Some(*audio_ms);
            view.truncated = Some(*truncated);
            view
        }
        VoiceBridgeEvent::SpeechDiscarded {
            utterance_id,
            audio_ms,
        } => {
            let mut view = base_event(state, "speech_discarded");
            view.utterance_id = Some(*utterance_id);
            view.audio_ms = Some(*audio_ms);
            view
        }
        VoiceBridgeEvent::TranscriptPartial {
            utterance_id,
            text,
            source,
        } => {
            let mut view = base_event(state, "transcript_partial");
            view.utterance_id = *utterance_id;
            view.text = Some(bounded_event_text(text));
            view.source = Some(source.id().to_string());
            view
        }
        VoiceBridgeEvent::TranscriptFinal {
            utterance_id,
            text,
            audio_ms,
            truncated,
            source,
        } => {
            let mut view = base_event(state, "transcript_final");
            view.utterance_id = *utterance_id;
            view.text = Some(bounded_event_text(text));
            view.audio_ms = Some(*audio_ms);
            view.truncated = Some(*truncated);
            view.source = Some(source.id().to_string());
            view
        }
        VoiceBridgeEvent::AssistantTranscript { text, is_final } => {
            let mut view = base_event(state, "assistant_transcript");
            view.text = Some(bounded_event_text(text));
            view.is_final = Some(*is_final);
            view
        }
        VoiceBridgeEvent::AgentTurn(turn) => {
            let mut view = base_event(state, "agent_turn");
            view.utterance_id = Some(turn.utterance_id);
            view.text = Some(bounded_event_text(&turn.text));
            view.source = Some(turn.source.id().to_string());
            view.at_ms = Some(turn.at_ms);
            view
        }
        VoiceBridgeEvent::AudioOut {
            audio_end_id,
            sample_rate_hz,
            speech_fallback,
            final_chunk,
            ..
        } => {
            // `samples` PCM is intentionally never included in the DTO.
            let mut view = base_event(state, "audio_out");
            view.audio_end_id = audio_end_id.as_deref().map(|id| safe_ident(redactor, id));
            view.sample_rate_hz = Some(*sample_rate_hz);
            view.speech_fallback = Some(*speech_fallback);
            view.final_chunk = Some(*final_chunk);
            view
        }
        VoiceBridgeEvent::AudioEnded { audio_end_id } => {
            let mut view = base_event(state, "audio_ended");
            view.audio_end_id = Some(safe_ident(redactor, audio_end_id));
            view
        }
        VoiceBridgeEvent::BargeInCancelled { reason } => {
            let mut view = base_event(state, "barge_in_cancelled");
            view.reason = Some(reason.id().to_string());
            view
        }
        VoiceBridgeEvent::ProviderSpeechStarted => base_event(state, "provider_speech_started"),
        VoiceBridgeEvent::ProviderSpeechStopped => base_event(state, "provider_speech_stopped"),
        VoiceBridgeEvent::ToolCallDelta { call_id, name, .. } => {
            // Tool arguments are never serialized.
            let mut view = base_event(state, "tool_call_delta");
            view.call_id = Some(safe_ident(redactor, call_id));
            view.name = name.as_deref().map(|name| safe_ident(redactor, name));
            view
        }
        VoiceBridgeEvent::ToolCall { call_id, name, .. } => {
            let mut view = base_event(state, "tool_call");
            view.call_id = Some(safe_ident(redactor, call_id));
            view.name = Some(safe_ident(redactor, name));
            view
        }
        VoiceBridgeEvent::ReconnectRequired {
            attempt,
            delay_ms,
            revalidate,
            replay,
        } => {
            let mut view = base_event(state, "reconnect_required");
            view.attempt = Some(u32::from(*attempt));
            view.delay_ms = Some(*delay_ms);
            view.revalidate = Some(*revalidate);
            view.replay = Some(*replay);
            view
        }
        VoiceBridgeEvent::Reconnected { attempt } => {
            let mut view = base_event(state, "reconnected");
            view.attempt = Some(u32::from(*attempt));
            view
        }
        VoiceBridgeEvent::ProviderStopped { reason } => {
            let mut view = base_event(state, "provider_stopped");
            view.reason = Some(live_stop_reason_name(*reason).to_string());
            view
        }
        VoiceBridgeEvent::ProviderError { code, message } => {
            let mut view = base_event(state, "provider_error");
            view.error_code = code.as_deref().map(|code| safe_ident(redactor, code));
            view.error_message = Some(safe_reason(redactor, message));
            view
        }
        VoiceBridgeEvent::ProviderClosed { code, reason } => {
            let mut view = base_event(state, "provider_closed");
            view.error_code = code.map(|code| code.to_string());
            view.reason = Some(safe_reason(redactor, reason));
            view
        }
        VoiceBridgeEvent::Phase { phase } => {
            let mut view = base_event(state, "phase");
            view.phase = Some(phase_name(*phase).to_string());
            view
        }
        VoiceBridgeEvent::Error { stage, message } => {
            let mut view = base_event(state, "error");
            view.stage = Some((*stage).to_string());
            view.error_code = Some("bridge_error".into());
            view.error_message = Some(safe_reason(redactor, message));
            view
        }
    }
}
