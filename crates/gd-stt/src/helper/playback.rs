//! Helper-backed PCM16 playback adapter (`audio.play/stop/mute/barge_in`).
//!
//! Playback input is little-endian mono PCM16 encoded as base64 and hard-capped
//! at the helper's 256 KiB raw payload limit before encoding/request creation.
//! Completion is polled from `audio.status.playback.last_end`.

use serde_json::json;

use crate::audio_error::AudioError;
use crate::helper::status::{parse_audio_status, PlaybackEnd};
use crate::helper::{
    args, base64_encode, call_ok, field_bool_or, field_opt_string, field_opt_u32, field_opt_u64,
    field_req_string, field_usize_or, HelperJsonlCall, MAX_HELPER_FRAME_MS,
    MAX_HELPER_PLAY_PCM_BYTES, MAX_HELPER_SAMPLE_RATE, MIN_HELPER_SAMPLE_RATE,
};
use crate::pcm::samples_to_bytes;

/// Playback configuration bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HelperPlaybackConfig {
    pub max_pcm_bytes: usize,
    pub default_frame_ms: u32,
    pub max_status_polls: usize,
}

impl Default for HelperPlaybackConfig {
    fn default() -> Self {
        Self {
            max_pcm_bytes: MAX_HELPER_PLAY_PCM_BYTES,
            default_frame_ms: crate::capture::DEFAULT_FRAME_MS,
            max_status_polls: 256,
        }
    }
}

impl HelperPlaybackConfig {
    pub fn validate(&self) -> Result<(), AudioError> {
        if self.max_pcm_bytes == 0
            || self.max_pcm_bytes > MAX_HELPER_PLAY_PCM_BYTES
            || self.max_pcm_bytes % 2 != 0
        {
            return Err(AudioError::InvalidArgs(format!(
                "max_pcm_bytes must be even and between 2 and {MAX_HELPER_PLAY_PCM_BYTES}"
            )));
        }
        if self.default_frame_ms == 0 || self.default_frame_ms > MAX_HELPER_FRAME_MS {
            return Err(AudioError::InvalidArgs(format!(
                "default_frame_ms must be between 1 and {MAX_HELPER_FRAME_MS}"
            )));
        }
        if self.max_status_polls == 0 {
            return Err(AudioError::InvalidArgs(
                "max_status_polls must be greater than zero".into(),
            ));
        }
        Ok(())
    }
}

/// Reason passed to `audio.stop`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackStopReason {
    Stop,
    Interrupt,
    BargeIn,
}

impl PlaybackStopReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stop => "stop",
            Self::Interrupt => "interrupt",
            Self::BargeIn => "barge_in",
        }
    }
}

/// Reply metadata for `audio.play`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackInfo {
    pub play_id: String,
    pub audio_end_id: String,
    pub frames: usize,
    pub samples: usize,
    pub bytes: usize,
    pub sample_rate_hz: u32,
    pub frame_ms: u32,
    pub duration_ms: u64,
    pub state: Option<String>,
}

/// Reply metadata for `audio.stop`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlaybackStopInfo {
    pub stopped: bool,
    pub play_id: Option<String>,
    pub audio_end_id: Option<String>,
    pub flushed_frames: usize,
    pub flushed_samples: usize,
    pub reason: Option<String>,
    pub state: Option<String>,
    pub speech_stopped: bool,
    pub speaking: bool,
}

/// Reply metadata for `audio.mute`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlaybackMuteInfo {
    pub muted: bool,
    pub changed: bool,
    pub playback_stopped: bool,
    pub play_id: Option<String>,
    pub audio_end_id: Option<String>,
    pub flushed_frames: usize,
    pub flushed_samples: usize,
    pub speech_stopped: bool,
    pub state: Option<String>,
    pub speaking: bool,
}

/// Reply metadata for `audio.barge_in`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlaybackBargeInInfo {
    pub stopped: bool,
    pub play_id: Option<String>,
    pub audio_end_id: Option<String>,
    pub flushed_frames: usize,
    pub flushed_samples: usize,
    pub state: Option<String>,
    pub speech_stopped: bool,
    pub speech_utterance_id: Option<String>,
    pub speech_audio_end_id: Option<String>,
    pub speech_reason: Option<String>,
    pub speaking: bool,
}

/// Helper PCM16 playback sink with bounded payloads and completion polling.
pub struct HelperAudioPlayback<C: HelperJsonlCall> {
    call: C,
    config: HelperPlaybackConfig,
    active: bool,
    muted: bool,
    last_play_id: Option<String>,
    last_audio_end_id: Option<String>,
    last_end_reported: Option<String>,
}

impl<C: HelperJsonlCall> HelperAudioPlayback<C> {
    pub fn new(call: C) -> Self {
        Self::with_config(call, HelperPlaybackConfig::default())
    }

    pub fn with_config(call: C, config: HelperPlaybackConfig) -> Self {
        Self {
            call,
            config,
            active: false,
            muted: false,
            last_play_id: None,
            last_audio_end_id: None,
            last_end_reported: None,
        }
    }

    pub fn config(&self) -> &HelperPlaybackConfig {
        &self.config
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn is_muted(&self) -> bool {
        self.muted
    }

    pub fn last_play_id(&self) -> Option<&str> {
        self.last_play_id.as_deref()
    }

    pub fn last_audio_end_id(&self) -> Option<&str> {
        self.last_audio_end_id.as_deref()
    }

    /// Enqueue PCM16 samples via `audio.play` (base64 little-endian mono).
    pub fn play_pcm(
        &mut self,
        samples: &[i16],
        sample_rate_hz: u32,
        frame_ms: u32,
    ) -> Result<PlaybackInfo, AudioError> {
        self.config.validate()?;
        if !(MIN_HELPER_SAMPLE_RATE..=MAX_HELPER_SAMPLE_RATE).contains(&sample_rate_hz) {
            return Err(AudioError::InvalidArgs(format!(
                "sample_rate must be between {MIN_HELPER_SAMPLE_RATE} and {MAX_HELPER_SAMPLE_RATE} Hz"
            )));
        }
        if frame_ms == 0 || frame_ms > MAX_HELPER_FRAME_MS {
            return Err(AudioError::InvalidArgs(format!(
                "frame_ms must be between 1 and {MAX_HELPER_FRAME_MS}"
            )));
        }
        if samples.is_empty() {
            return Err(AudioError::InvalidArgs("pcm is empty".into()));
        }
        let raw_bytes = samples
            .len()
            .checked_mul(2)
            .ok_or(AudioError::PayloadTooLarge {
                bytes: usize::MAX,
                max: self.config.max_pcm_bytes,
            })?;
        if raw_bytes > self.config.max_pcm_bytes {
            return Err(AudioError::PayloadTooLarge {
                bytes: raw_bytes,
                max: self.config.max_pcm_bytes,
            });
        }
        let encoded = base64_encode(&samples_to_bytes(samples));
        let reply = call_ok(
            &mut self.call,
            "audio.play",
            args([
                ("pcm", json!(encoded)),
                ("sample_rate", json!(sample_rate_hz)),
                ("frame_ms", json!(frame_ms)),
            ]),
        )?;
        let payload = &reply.payload;
        let play_id = field_req_string(payload, "play_id")?;
        let audio_end_id = field_req_string(payload, "audio_end_id")?;
        let info = PlaybackInfo {
            play_id,
            audio_end_id,
            frames: field_usize_or(payload, "frames", 0)?,
            samples: field_usize_or(payload, "samples", 0)?,
            bytes: field_usize_or(payload, "bytes", raw_bytes)?,
            sample_rate_hz: field_opt_u32(payload, "sample_rate")?.unwrap_or(sample_rate_hz),
            frame_ms: field_opt_u32(payload, "frame_ms")?.unwrap_or(frame_ms),
            duration_ms: field_opt_u64(payload, "duration_ms")?.unwrap_or(0),
            state: field_opt_string(payload, "state")?,
        };
        if let Some(declared) = field_opt_u64(payload, "bytes")? {
            if declared != raw_bytes as u64 {
                return Err(AudioError::Protocol(format!(
                    "playback bytes mismatch: declared {declared}, sent {raw_bytes}"
                )));
            }
        }
        self.active = true;
        self.last_play_id = Some(info.play_id.clone());
        self.last_audio_end_id = Some(info.audio_end_id.clone());
        self.last_end_reported = None;
        Ok(info)
    }

    /// Stop playback with an explicit reason via `audio.stop`.
    pub fn stop(&mut self, reason: PlaybackStopReason) -> Result<PlaybackStopInfo, AudioError> {
        let reply = call_ok(
            &mut self.call,
            "audio.stop",
            args([("reason", json!(reason.as_str()))]),
        )?;
        let payload = &reply.payload;
        let info = PlaybackStopInfo {
            stopped: field_bool_or(payload, "stopped", false)?,
            play_id: field_opt_string(payload, "play_id")?,
            audio_end_id: field_opt_string(payload, "audio_end_id")?,
            flushed_frames: field_usize_or(payload, "flushed_frames", 0)?,
            flushed_samples: field_usize_or(payload, "flushed_samples", 0)?,
            reason: field_opt_string(payload, "reason")?,
            state: field_opt_string(payload, "state")?,
            speech_stopped: field_bool_or(payload, "speech_stopped", false)?,
            speaking: field_bool_or(payload, "speaking", false)?,
        };
        if info.stopped || info.state.as_deref() == Some("idle") {
            self.active = false;
        }
        Ok(info)
    }

    /// Set helper output mute (`audio.mute`), flushing playback/speech when muted.
    pub fn mute(&mut self, muted: bool) -> Result<PlaybackMuteInfo, AudioError> {
        let reply = call_ok(
            &mut self.call,
            "audio.mute",
            args([("muted", json!(muted))]),
        )?;
        let payload = &reply.payload;
        let info = PlaybackMuteInfo {
            muted: field_bool_or(payload, "muted", muted)?,
            changed: field_bool_or(payload, "changed", false)?,
            playback_stopped: field_bool_or(payload, "playback_stopped", false)?,
            play_id: field_opt_string(payload, "play_id")?,
            audio_end_id: field_opt_string(payload, "audio_end_id")?,
            flushed_frames: field_usize_or(payload, "flushed_frames", 0)?,
            flushed_samples: field_usize_or(payload, "flushed_samples", 0)?,
            speech_stopped: field_bool_or(payload, "speech_stopped", false)?,
            state: field_opt_string(payload, "state")?,
            speaking: field_bool_or(payload, "speaking", false)?,
        };
        self.muted = info.muted;
        if self.muted || info.playback_stopped {
            self.active = false;
        }
        Ok(info)
    }

    /// Cancel playback and speech via `audio.barge_in`.
    pub fn barge_in(&mut self) -> Result<PlaybackBargeInInfo, AudioError> {
        let reply = call_ok(&mut self.call, "audio.barge_in", args([]))?;
        let payload = &reply.payload;
        let info = PlaybackBargeInInfo {
            stopped: field_bool_or(payload, "stopped", false)?,
            play_id: field_opt_string(payload, "play_id")?,
            audio_end_id: field_opt_string(payload, "audio_end_id")?,
            flushed_frames: field_usize_or(payload, "flushed_frames", 0)?,
            flushed_samples: field_usize_or(payload, "flushed_samples", 0)?,
            state: field_opt_string(payload, "state")?,
            speech_stopped: field_bool_or(payload, "speech_stopped", false)?,
            speech_utterance_id: field_opt_string(payload, "speech_utterance_id")?,
            speech_audio_end_id: field_opt_string(payload, "speech_audio_end_id")?,
            speech_reason: field_opt_string(payload, "speech_reason")?,
            speaking: field_bool_or(payload, "speaking", false)?,
        };
        self.active = false;
        Ok(info)
    }

    /// Poll `audio.status` for a new `playback.last_end` matching the current stream.
    pub fn poll_end(&mut self) -> Result<Option<PlaybackEnd>, AudioError> {
        let reply = call_ok(&mut self.call, "audio.status", args([]))?;
        let status = parse_audio_status(&reply.payload)?;
        self.muted = status.playback.muted || status.muted;
        let Some(end) = status.playback.last_end else {
            return Ok(None);
        };
        let matches_audio_end = self
            .last_audio_end_id
            .as_deref()
            .is_none_or(|expected| end.audio_end_id == expected);
        let matches_play = self
            .last_play_id
            .as_deref()
            .is_none_or(|expected| end.play_id == expected);
        if !matches_audio_end && !matches_play {
            return Ok(None);
        }
        if self.last_end_reported.as_deref() == Some(end.audio_end_id.as_str()) {
            return Ok(None);
        }
        self.last_end_reported = Some(end.audio_end_id.clone());
        self.active = false;
        Ok(Some(end))
    }

    /// Poll up to `max_polls` times for a playback end.
    pub fn wait_for_end(&mut self, max_polls: usize) -> Result<Option<PlaybackEnd>, AudioError> {
        let polls = max_polls.clamp(1, self.config.max_status_polls);
        for _ in 0..polls {
            if let Some(end) = self.poll_end()? {
                return Ok(Some(end));
            }
        }
        Ok(None)
    }
}
