//! macOS native helper-backed audio capture, playback and system-TTS adapters.
//!
//! The native helper exposes audio/TTS operations through its JSONL protocol
//! (`native/macos-helper/README.md`, PR #99). Nothing in this module calls
//! AVFoundation, a microphone, a speaker or TCC directly: every request goes
//! through the injected [`HelperJsonlCall`] boundary (in production a
//! `gd_macos_client::MacosHelperClient` over `UnixTransport`; in tests a fake).
//!
//! Implemented adapters:
//! - [`HelperAudioCapture`]: `audio.capture.start/read/stop/cancel` polling with
//!   bounded PCM16 base64 decoding, frame/sample/byte limits and graceful
//!   stop-and-drain into `VoicePipeline`/VAD.
//! - [`HelperAudioPlayback`]: `audio.play/stop/mute/barge_in` with the 256 KiB
//!   raw PCM payload cap and `audio.status` playback-end polling.
//! - [`HelperTts`] / [`HelperSpeechBridge`]: `tts.speak/stop` plus
//!   `audio.status` speech polling for `audio_end_id` completion, implementing
//!   both [`crate::TtsEngine`] and [`crate::SystemSpeechBridge`].
//!
//! Error mapping: helper `permission` -> [`AudioError::PermissionDenied`],
//! `auth_failed`/`PlatformError::Auth` -> [`AudioError::AuthFailed`],
//! `timeout`/`PlatformError::Timeout` -> [`AudioError::Timeout`],
//! transport `Io` -> [`AudioError::Unavailable`], malformed JSON/base64/fields
//! -> [`AudioError::Protocol`]. Audio frames, spoken text and auth tokens are
//! never logged or echoed in errors.

use serde_json::{Map, Value};

use crate::audio_error::AudioError;

pub mod capture;
pub mod playback;
pub mod status;
pub mod tts;

pub use capture::{
    CaptureCancelInfo, CaptureReadBatch, CaptureStartInfo, CaptureStopInfo, HelperAudioCapture,
    HelperCaptureConfig, PermissionRequestInfo,
};
pub use gd_macos_client::{
    helper_auth_token_from_env, HelperJsonlCall, HelperReply, PlatformError, SharedHelperJsonl,
    HELPER_TOKEN_ENV,
};
pub use playback::{
    HelperAudioPlayback, HelperPlaybackConfig, PlaybackBargeInInfo, PlaybackInfo, PlaybackMuteInfo,
    PlaybackStopInfo, PlaybackStopReason,
};
pub use status::{
    HelperAudioStatus, HelperCaptureStatus, HelperPlaybackStatus, HelperSpeechStatus, PlaybackEnd,
    SpeechEnd, SpeechEndKind,
};
pub use tts::{
    poll_speech_audio_end, query_speech_status, HelperSpeechBridge, HelperTts, SpeechStopInfo,
    SpeechVoice, SpeechVoiceList, MAX_HELPER_TTS_CHARS,
};

/// Helper `audio.capture.read`/`audio.capture.start` frame queue bound.
pub const MAX_HELPER_CAPTURE_FRAMES: usize = 4096;
/// Helper `audio.capture.read` raw byte bound per call (512 KiB).
pub const MAX_HELPER_CAPTURE_READ_BYTES: usize = 512 * 1024;
/// Helper maximum frame size in samples (2 s at 48 kHz / 1 s at 96 kHz).
pub const MAX_HELPER_FRAME_SAMPLES: usize = 96_000;
/// Helper maximum frame size in raw PCM bytes.
pub const MAX_HELPER_FRAME_BYTES: usize = MAX_HELPER_FRAME_SAMPLES * 2;
/// Helper `audio.play` raw PCM payload limit (256 KiB, ~5.46 s at 24 kHz).
pub const MAX_HELPER_PLAY_PCM_BYTES: usize = 256 * 1024;
/// Sanity cap for local capture buffering (frames and bytes).
pub const MAX_HELPER_BUFFERED_BYTES: usize = 8 * 1024 * 1024;
/// Sample-rate range accepted by helper audio config.
pub const MIN_HELPER_SAMPLE_RATE: u32 = 8_000;
/// Maximum sample rate accepted by helper audio config.
pub const MAX_HELPER_SAMPLE_RATE: u32 = 192_000;
/// Maximum `frame_ms` accepted by helper audio config.
pub const MAX_HELPER_FRAME_MS: u32 = 1_000;
/// Explicit microphone permission request timeout bounds.
pub const MIN_HELPER_PERMISSION_TIMEOUT_MS: u32 = 100;
/// Explicit microphone permission request timeout upper bound.
pub const MAX_HELPER_PERMISSION_TIMEOUT_MS: u32 = 60_000;
/// Maximum helper TTS voice query length.
pub const MAX_HELPER_VOICE_QUERY_CHARS: usize = 80;
/// Maximum helper TTS language code length.
pub const MAX_HELPER_LANGUAGE_CHARS: usize = 35;

const B64_ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Send one helper op, mapping transport failures and `ok:false` replies to [`AudioError`].
pub(crate) fn call_ok<C: HelperJsonlCall + ?Sized>(
    call: &mut C,
    op: &str,
    args: Map<String, Value>,
) -> Result<HelperReply, AudioError> {
    let reply = call
        .call_helper(op, args)
        .map_err(|error| AudioError::from_platform(&error))?;
    if !reply.ok {
        return Err(AudioError::from_helper_reply(
            reply.code.as_deref(),
            reply.error.as_deref(),
        ));
    }
    Ok(reply)
}

/// Build a JSON argument map from key/value pairs.
pub(crate) fn args(pairs: impl IntoIterator<Item = (&'static str, Value)>) -> Map<String, Value> {
    pairs
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect()
}

/// Encode bytes as canonical padded standard base64.
pub(crate) fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0];
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);
        out.push(B64_ALPHABET[(b0 >> 2) as usize] as char);
        out.push(B64_ALPHABET[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64_ALPHABET[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64_ALPHABET[(b2 & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn base64_value(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// Decode strict standard base64 with a hard output byte cap.
///
/// The encoded input length is checked before allocation/decoding so oversized
/// helper payloads are rejected without materializing decoded audio. Invalid
/// padding, invalid bytes and non-canonical lengths return [`AudioError::Protocol`].
pub(crate) fn base64_decode_bounded(input: &str, max_bytes: usize) -> Result<Vec<u8>, AudioError> {
    let max_encoded = max_bytes.div_ceil(3).saturating_mul(4);
    if input.len() > max_encoded {
        return Err(AudioError::PayloadTooLarge {
            bytes: input.len(),
            max: max_encoded,
        });
    }
    let bytes = input.as_bytes();
    if bytes.len() % 4 != 0 {
        return Err(AudioError::Protocol(
            "base64 payload length is not a multiple of 4".into(),
        ));
    }
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    let chunks = bytes.len() / 4;
    let mut out = Vec::with_capacity(chunks * 3);
    for (index, chunk) in bytes.as_chunks::<4>().0.iter().enumerate() {
        let last = index + 1 == chunks;
        let mut vals = [0u8; 4];
        let mut padding = 0usize;
        for (pos, &byte) in chunk.iter().enumerate() {
            if byte == b'=' {
                if !last || pos < 2 {
                    return Err(AudioError::Protocol("invalid base64 padding".into()));
                }
                if pos == 2 && chunk[3] != b'=' {
                    return Err(AudioError::Protocol("invalid base64 padding".into()));
                }
                padding += 1;
                continue;
            }
            if padding > 0 {
                return Err(AudioError::Protocol(
                    "base64 data appears after padding".into(),
                ));
            }
            vals[pos] = base64_value(byte)
                .ok_or_else(|| AudioError::Protocol("invalid base64 character".into()))?;
        }
        let produced = 3 - padding;
        let first = (vals[0] << 2) | (vals[1] >> 4);
        let second = (vals[1] << 4) | (vals[2] >> 2);
        let third = (vals[2] << 6) | vals[3];
        match produced {
            1 => out.push(first),
            2 => out.extend_from_slice(&[first, second]),
            3 => out.extend_from_slice(&[first, second, third]),
            _ => return Err(AudioError::Protocol("invalid base64 padding".into())),
        }
        if out.len() > max_bytes {
            return Err(AudioError::PayloadTooLarge {
                bytes: out.len(),
                max: max_bytes,
            });
        }
    }
    Ok(out)
}

// ---- Payload field parsing helpers (strict types, sanitized error messages) ----

pub(crate) fn field_opt_string(
    payload: &Map<String, Value>,
    key: &str,
) -> Result<Option<String>, AudioError> {
    match payload.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(AudioError::Protocol(format!(
            "helper field '{key}' must be a string or null"
        ))),
    }
}

pub(crate) fn field_req_string(
    payload: &Map<String, Value>,
    key: &str,
) -> Result<String, AudioError> {
    field_opt_string(payload, key)?
        .ok_or_else(|| AudioError::Protocol(format!("helper reply missing string field '{key}'")))
}

pub(crate) fn field_opt_bool(
    payload: &Map<String, Value>,
    key: &str,
) -> Result<Option<bool>, AudioError> {
    match payload.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(value)) => Ok(Some(*value)),
        Some(_) => Err(AudioError::Protocol(format!(
            "helper field '{key}' must be a boolean"
        ))),
    }
}

pub(crate) fn field_bool_or(
    payload: &Map<String, Value>,
    key: &str,
    default: bool,
) -> Result<bool, AudioError> {
    Ok(field_opt_bool(payload, key)?.unwrap_or(default))
}

pub(crate) fn field_opt_u64(
    payload: &Map<String, Value>,
    key: &str,
) -> Result<Option<u64>, AudioError> {
    match payload.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(number)) => number.as_u64().map(Some).ok_or_else(|| {
            AudioError::Protocol(format!(
                "helper field '{key}' must be a non-negative integer"
            ))
        }),
        Some(_) => Err(AudioError::Protocol(format!(
            "helper field '{key}' must be a non-negative integer"
        ))),
    }
}

pub(crate) fn field_u64(payload: &Map<String, Value>, key: &str) -> Result<u64, AudioError> {
    field_opt_u64(payload, key)?
        .ok_or_else(|| AudioError::Protocol(format!("helper reply missing integer field '{key}'")))
}

pub(crate) fn field_opt_u32(
    payload: &Map<String, Value>,
    key: &str,
) -> Result<Option<u32>, AudioError> {
    match field_opt_u64(payload, key)? {
        None => Ok(None),
        Some(value) => u32::try_from(value)
            .map(Some)
            .map_err(|_| AudioError::Protocol(format!("helper field '{key}' is out of range"))),
    }
}

pub(crate) fn field_u32(payload: &Map<String, Value>, key: &str) -> Result<u32, AudioError> {
    field_opt_u32(payload, key)?
        .ok_or_else(|| AudioError::Protocol(format!("helper reply missing integer field '{key}'")))
}

pub(crate) fn field_opt_usize(
    payload: &Map<String, Value>,
    key: &str,
) -> Result<Option<usize>, AudioError> {
    match field_opt_u64(payload, key)? {
        None => Ok(None),
        Some(value) => usize::try_from(value)
            .map(Some)
            .map_err(|_| AudioError::Protocol(format!("helper field '{key}' is out of range"))),
    }
}

pub(crate) fn field_usize_or(
    payload: &Map<String, Value>,
    key: &str,
    default: usize,
) -> Result<usize, AudioError> {
    Ok(field_opt_usize(payload, key)?.unwrap_or(default))
}

pub(crate) fn field_opt_object<'a>(
    payload: &'a Map<String, Value>,
    key: &str,
) -> Result<Option<&'a Map<String, Value>>, AudioError> {
    match payload.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Object(object)) => Ok(Some(object)),
        Some(_) => Err(AudioError::Protocol(format!(
            "helper field '{key}' must be an object"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_error::sanitize_message;

    #[test]
    fn base64_roundtrip_and_bounds() {
        let data = [0xfb, 0xff, 0x00, 0x12, 0x34];
        let encoded = base64_encode(&data);
        assert_eq!(encoded, "+/8AEjQ=");
        assert_eq!(base64_decode_bounded(&encoded, 5).unwrap(), data);
        assert_eq!(base64_encode(&[0xfb, 0xff]), "+/8=");
        assert_eq!(base64_decode_bounded("AQACAA==", 4).unwrap(), [1, 0, 2, 0]);
        assert!(matches!(
            base64_decode_bounded("****", 8),
            Err(AudioError::Protocol(_))
        ));
        assert!(matches!(
            base64_decode_bounded("AA=A", 8),
            Err(AudioError::Protocol(_))
        ));
        assert!(matches!(
            base64_decode_bounded("A===", 8),
            Err(AudioError::Protocol(_))
        ));
        assert!(matches!(
            base64_decode_bounded("AAA", 8),
            Err(AudioError::Protocol(_))
        ));
        assert!(matches!(
            base64_decode_bounded("AAAAAAAA", 2),
            Err(AudioError::PayloadTooLarge { .. })
        ));
        assert!(matches!(
            base64_decode_bounded(&"A".repeat(64), 3),
            Err(AudioError::PayloadTooLarge { .. })
        ));
    }

    #[test]
    fn sanitize_strips_controls_and_bounds() {
        let cleaned = sanitize_message("bad\u{0000}\n message");
        assert_eq!(cleaned, "bad message");
        let long = sanitize_message(&"x".repeat(1000));
        assert_eq!(
            long.chars().count(),
            crate::audio_error::MAX_AUDIO_ERROR_CHARS
        );
    }
}
