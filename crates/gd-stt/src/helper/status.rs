//! Parsed `audio.status` snapshots and speech/playback completion helpers.

use serde_json::{Map, Value};

use crate::audio_error::{sanitize_message, AudioError};
use crate::helper::{
    field_bool_or, field_opt_object, field_opt_string, field_opt_u32, field_opt_u64,
    field_req_string, field_usize_or,
};

/// Playback end event from `audio.status.playback.last_end`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackEnd {
    pub play_id: String,
    pub audio_end_id: String,
    pub reason: String,
    pub cancelled: bool,
    pub frames: usize,
    pub samples: usize,
    pub sample_rate_hz: u32,
}

/// Terminal speech outcome derived from `audio.status.speech`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpeechEndKind {
    Finished,
    Cancelled,
    Error(String),
}

/// Completed (or cancelled/failed) helper system-TTS utterance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpeechEnd {
    pub utterance_id: Option<String>,
    pub audio_end_id: String,
    pub kind: SpeechEndKind,
    pub last_stop_reason: Option<String>,
}

/// Capture section of `audio.status` / capture op replies.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HelperCaptureStatus {
    pub state: Option<String>,
    pub active: bool,
    pub sample_rate_hz: u32,
    pub frame_ms: u32,
    pub frame_samples: usize,
    pub max_queue_frames: usize,
    pub queued_frames: usize,
    pub frames_captured: u64,
    pub frames_dropped: u64,
    pub interruptions: u64,
    pub last_error: Option<String>,
}

/// Playback section of `audio.status`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HelperPlaybackStatus {
    pub state: Option<String>,
    pub muted: bool,
    pub queued_frames: usize,
    pub play_id: Option<String>,
    pub audio_end_id: Option<String>,
    pub last_end: Option<PlaybackEnd>,
    pub last_error: Option<String>,
}

/// Speech section of `audio.status`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HelperSpeechStatus {
    pub speaking: bool,
    pub current_utterance_id: Option<String>,
    pub last_event: Option<String>,
    pub last_event_utterance_id: Option<String>,
    pub last_audio_end_id: Option<String>,
    pub last_stop_reason: Option<String>,
    pub last_error: Option<String>,
    pub completed: u64,
    pub cancelled: u64,
    pub failed: u64,
    pub voice_count: usize,
    pub speech_fallback: bool,
}

/// Parsed subset of the helper `audio.status` reply used by Rust adapters.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HelperAudioStatus {
    pub microphone: Option<String>,
    pub permission_granted: bool,
    pub muted: bool,
    pub capture: HelperCaptureStatus,
    pub playback: HelperPlaybackStatus,
    pub speech: HelperSpeechStatus,
}

fn sanitize_field(value: Option<String>) -> Option<String> {
    value.map(|text| sanitize_message(&text))
}

fn parse_playback_end(value: &Value) -> Result<Option<PlaybackEnd>, AudioError> {
    match value {
        Value::Null => Ok(None),
        Value::Object(object) => {
            let play_id = field_req_string(object, "play_id")?;
            let audio_end_id = field_req_string(object, "audio_end_id")?;
            let reason = field_opt_string(object, "reason")?.unwrap_or_default();
            let cancelled = field_bool_or(object, "cancelled", false)?;
            let frames = field_usize_or(object, "frames", 0)?;
            let samples = field_usize_or(object, "samples", 0)?;
            let sample_rate_hz = field_opt_u32(object, "sample_rate")?.unwrap_or(0);
            Ok(Some(PlaybackEnd {
                play_id,
                audio_end_id,
                reason: sanitize_message(&reason),
                cancelled,
                frames,
                samples,
                sample_rate_hz,
            }))
        }
        _ => Err(AudioError::Protocol(
            "helper field 'playback.last_end' must be an object or null".into(),
        )),
    }
}

fn parse_capture(payload: &Map<String, Value>) -> Result<HelperCaptureStatus, AudioError> {
    Ok(HelperCaptureStatus {
        state: sanitize_field(field_opt_string(payload, "state")?),
        active: field_bool_or(payload, "active", false)?,
        sample_rate_hz: field_opt_u32(payload, "sample_rate")?.unwrap_or(0),
        frame_ms: field_opt_u32(payload, "frame_ms")?.unwrap_or(0),
        frame_samples: field_usize_or(payload, "frame_samples", 0)?,
        max_queue_frames: field_usize_or(payload, "max_queue_frames", 0)?,
        queued_frames: field_usize_or(payload, "queued_frames", 0)?,
        frames_captured: field_opt_u64(payload, "frames_captured")?.unwrap_or(0),
        frames_dropped: field_opt_u64(payload, "frames_dropped")?.unwrap_or(0),
        interruptions: field_opt_u64(payload, "interruptions")?.unwrap_or(0),
        last_error: sanitize_field(field_opt_string(payload, "last_error")?),
    })
}

fn parse_playback(payload: &Map<String, Value>) -> Result<HelperPlaybackStatus, AudioError> {
    let last_end = match payload.get("last_end") {
        Some(value) => parse_playback_end(value)?,
        None => None,
    };
    Ok(HelperPlaybackStatus {
        state: sanitize_field(field_opt_string(payload, "state")?),
        muted: field_bool_or(payload, "muted", false)?,
        queued_frames: field_usize_or(payload, "queued_frames", 0)?,
        play_id: field_opt_string(payload, "play_id")?,
        audio_end_id: field_opt_string(payload, "audio_end_id")?,
        last_end,
        last_error: sanitize_field(field_opt_string(payload, "last_error")?),
    })
}

fn parse_speech(payload: &Map<String, Value>) -> Result<HelperSpeechStatus, AudioError> {
    Ok(HelperSpeechStatus {
        speaking: field_bool_or(payload, "speaking", false)?,
        current_utterance_id: field_opt_string(payload, "current_utterance_id")?,
        last_event: field_opt_string(payload, "last_event")?,
        last_event_utterance_id: field_opt_string(payload, "last_event_utterance_id")?,
        last_audio_end_id: field_opt_string(payload, "last_audio_end_id")?,
        last_stop_reason: field_opt_string(payload, "last_stop_reason")?,
        last_error: sanitize_field(field_opt_string(payload, "last_error")?),
        completed: field_opt_u64(payload, "completed")?.unwrap_or(0),
        cancelled: field_opt_u64(payload, "cancelled")?.unwrap_or(0),
        failed: field_opt_u64(payload, "failed")?.unwrap_or(0),
        voice_count: field_usize_or(payload, "voice_count", 0)?,
        speech_fallback: field_bool_or(payload, "speech_fallback", true)?,
    })
}

/// Parse the flattened payload of a successful `audio.status` reply.
pub(crate) fn parse_audio_status(
    payload: &Map<String, Value>,
) -> Result<HelperAudioStatus, AudioError> {
    let (microphone, permission_granted) = match field_opt_object(payload, "permissions")? {
        Some(permissions) => (
            field_opt_string(permissions, "microphone")?,
            field_bool_or(permissions, "granted", false)?,
        ),
        None => (None, false),
    };
    let capture = match field_opt_object(payload, "capture")? {
        Some(capture) => parse_capture(capture)?,
        None => HelperCaptureStatus::default(),
    };
    let playback = match field_opt_object(payload, "playback")? {
        Some(playback) => parse_playback(playback)?,
        None => HelperPlaybackStatus::default(),
    };
    let speech = match field_opt_object(payload, "speech")? {
        Some(speech) => parse_speech(speech)?,
        None => HelperSpeechStatus::default(),
    };
    Ok(HelperAudioStatus {
        microphone,
        permission_granted,
        muted: field_bool_or(payload, "muted", false)?,
        capture,
        playback,
        speech,
    })
}

/// Derive a terminal [`SpeechEnd`] when the status matches the expected utterance.
///
/// Matching uses `last_audio_end_id` and/or `last_event_utterance_id`; a status
/// with no terminal event (e.g. `started` or still `speaking`) yields `None`.
pub(crate) fn speech_end_from_status(
    status: &HelperSpeechStatus,
    expected_audio_end_id: Option<&str>,
    expected_utterance_id: Option<&str>,
    reported: bool,
) -> Option<SpeechEnd> {
    if reported || status.speaking {
        return None;
    }
    let event = status.last_event.as_deref()?;
    let kind = match event {
        "finished" => SpeechEndKind::Finished,
        "cancelled" => SpeechEndKind::Cancelled,
        "error" => SpeechEndKind::Error(
            status
                .last_error
                .clone()
                .unwrap_or_else(|| "speech synthesis failed".into()),
        ),
        _ => return None,
    };
    if let Some(expected) = expected_audio_end_id {
        match status.last_audio_end_id.as_deref() {
            Some(actual) if actual == expected => {}
            _ => return None,
        }
    }
    if let Some(expected) = expected_utterance_id {
        match status.last_event_utterance_id.as_deref() {
            Some(actual) if actual == expected => {}
            _ => return None,
        }
    }
    let audio_end_id = status
        .last_audio_end_id
        .clone()
        .or_else(|| expected_audio_end_id.map(str::to_string))?;
    Some(SpeechEnd {
        utterance_id: status
            .last_event_utterance_id
            .clone()
            .or_else(|| expected_utterance_id.map(str::to_string)),
        audio_end_id,
        kind,
        last_stop_reason: status.last_stop_reason.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_status_and_terminal_speech_events() {
        let value = json!({
            "permissions": {"microphone": "granted", "granted": true},
            "muted": false,
            "capture": {"state": "running", "active": true, "sample_rate": 24000, "frame_ms": 20, "frame_samples": 480},
            "playback": {"state": "idle", "muted": false, "queued_frames": 0, "last_end": null},
            "speech": {
                "speaking": false,
                "last_event": "finished",
                "last_event_utterance_id": "speech-1",
                "last_audio_end_id": "system-1",
                "last_stop_reason": null,
                "completed": 1
            }
        });
        let payload = value.as_object().unwrap();
        let status = parse_audio_status(payload).unwrap();
        assert_eq!(status.microphone.as_deref(), Some("granted"));
        assert!(status.permission_granted);
        assert!(status.capture.active);
        assert_eq!(status.capture.sample_rate_hz, 24_000);
        assert_eq!(status.speech.last_event.as_deref(), Some("finished"));
        let end = speech_end_from_status(&status.speech, Some("system-1"), Some("speech-1"), false)
            .expect("terminal speech end");
        assert_eq!(end.audio_end_id, "system-1");
        assert_eq!(end.utterance_id.as_deref(), Some("speech-1"));
        assert_eq!(end.kind, SpeechEndKind::Finished);
        assert!(
            speech_end_from_status(&status.speech, Some("system-1"), Some("speech-1"), true)
                .is_none()
        );
        assert!(
            speech_end_from_status(&status.speech, Some("system-2"), Some("speech-1"), false)
                .is_none()
        );
    }
}
