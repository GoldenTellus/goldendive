//! Helper-backed microphone capture adapter (`audio.capture.*`, `audio.status`).
//!
//! Capture is strictly polled: `start` opens the helper AVAudioEngine session,
//! repeated `audio.capture.read` calls drain bounded PCM16 frames, and `stop`
//! flushes the partial tail before a bounded drain. `cancel` discards queued
//! frames. Every frame's base64 payload is decoded with a hard bound derived
//! from the configured frame size, and frame/sample/byte counts are validated
//! against the helper's reported metadata.

use std::collections::VecDeque;

use serde_json::json;

use crate::audio_error::{sanitize_message, AudioError};
use crate::capture::{samples_per_frame, AudioCapture, AudioFrame, CaptureError, MAX_FRAME_BYTES};
use crate::helper::status::parse_audio_status;
use crate::helper::{
    args, base64_decode_bounded, call_ok, field_bool_or, field_opt_string, field_opt_u32,
    field_opt_u64, field_req_string, field_u32, field_u64, field_usize_or, HelperAudioStatus,
    HelperJsonlCall, HelperReply, MAX_HELPER_BUFFERED_BYTES, MAX_HELPER_CAPTURE_FRAMES,
    MAX_HELPER_CAPTURE_READ_BYTES, MAX_HELPER_FRAME_BYTES, MAX_HELPER_FRAME_MS,
    MAX_HELPER_FRAME_SAMPLES, MAX_HELPER_PERMISSION_TIMEOUT_MS, MAX_HELPER_SAMPLE_RATE,
    MIN_HELPER_PERMISSION_TIMEOUT_MS, MIN_HELPER_SAMPLE_RATE,
};

const MAX_DRAIN_BATCHES: usize = 256;

/// Configuration for [`HelperAudioCapture`] and the matching helper capture session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HelperCaptureConfig {
    pub sample_rate_hz: u32,
    pub frame_ms: u32,
    pub max_queue_frames: usize,
    pub max_frames_per_read: usize,
    pub max_bytes_per_read: usize,
    pub max_buffered_frames: usize,
    pub max_buffered_bytes: usize,
}

impl Default for HelperCaptureConfig {
    fn default() -> Self {
        Self {
            sample_rate_hz: crate::pcm::TARGET_RATE_HZ,
            frame_ms: crate::capture::DEFAULT_FRAME_MS,
            max_queue_frames: 64,
            max_frames_per_read: 32,
            max_bytes_per_read: 65_536,
            max_buffered_frames: 256,
            max_buffered_bytes: 1024 * 1024,
        }
    }
}

impl HelperCaptureConfig {
    /// Validate all helper-visible and local bounds.
    pub fn validate(&self) -> Result<(), AudioError> {
        if !(MIN_HELPER_SAMPLE_RATE..=MAX_HELPER_SAMPLE_RATE).contains(&self.sample_rate_hz) {
            return Err(AudioError::InvalidArgs(format!(
                "sample_rate must be between {MIN_HELPER_SAMPLE_RATE} and {MAX_HELPER_SAMPLE_RATE} Hz"
            )));
        }
        if self.frame_ms == 0 || self.frame_ms > MAX_HELPER_FRAME_MS {
            return Err(AudioError::InvalidArgs(format!(
                "frame_ms must be between 1 and {MAX_HELPER_FRAME_MS}"
            )));
        }
        let frame_samples = samples_per_frame(self.sample_rate_hz, self.frame_ms);
        if frame_samples == 0 || frame_samples > MAX_HELPER_FRAME_SAMPLES {
            return Err(AudioError::InvalidArgs(format!(
                "frame size {frame_samples} samples exceeds helper limit {MAX_HELPER_FRAME_SAMPLES}"
            )));
        }
        if frame_samples.saturating_mul(2) > MAX_HELPER_FRAME_BYTES
            || frame_samples.saturating_mul(2) > MAX_FRAME_BYTES
        {
            return Err(AudioError::InvalidArgs(
                "frame payload exceeds capture frame byte bound".into(),
            ));
        }
        if self.max_queue_frames == 0 || self.max_queue_frames > MAX_HELPER_CAPTURE_FRAMES {
            return Err(AudioError::InvalidArgs(format!(
                "max_queue_frames must be between 1 and {MAX_HELPER_CAPTURE_FRAMES}"
            )));
        }
        if self.max_frames_per_read == 0 || self.max_frames_per_read > MAX_HELPER_CAPTURE_FRAMES {
            return Err(AudioError::InvalidArgs(format!(
                "max_frames_per_read must be between 1 and {MAX_HELPER_CAPTURE_FRAMES}"
            )));
        }
        if self.max_bytes_per_read < 2 || self.max_bytes_per_read > MAX_HELPER_CAPTURE_READ_BYTES {
            return Err(AudioError::InvalidArgs(format!(
                "max_bytes_per_read must be between 2 and {MAX_HELPER_CAPTURE_READ_BYTES}"
            )));
        }
        if self.max_buffered_frames == 0 || self.max_buffered_frames > MAX_HELPER_CAPTURE_FRAMES {
            return Err(AudioError::InvalidArgs(format!(
                "max_buffered_frames must be between 1 and {MAX_HELPER_CAPTURE_FRAMES}"
            )));
        }
        if self.max_buffered_bytes < 2 || self.max_buffered_bytes > MAX_HELPER_BUFFERED_BYTES {
            return Err(AudioError::InvalidArgs(format!(
                "max_buffered_bytes must be between 2 and {MAX_HELPER_BUFFERED_BYTES}"
            )));
        }
        Ok(())
    }
}

/// Reply metadata for `audio.capture.start`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureStartInfo {
    pub sample_rate_hz: u32,
    pub frame_ms: u32,
    pub frame_samples: usize,
    pub max_queue_frames: usize,
    pub active: bool,
}

/// Reply metadata for `audio.capture.stop`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CaptureStopInfo {
    pub stopped: bool,
    pub partial_samples_flushed: usize,
    pub queued_frames: usize,
    pub queued_samples: usize,
    pub queued_bytes: usize,
    pub state: Option<String>,
}

/// Reply metadata for `audio.capture.cancel`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CaptureCancelInfo {
    pub cancelled: bool,
    pub was_active: bool,
    pub discarded_frames: usize,
    pub discarded_samples: usize,
    pub discarded_bytes: usize,
    pub partial_samples_discarded: usize,
}

/// One decoded `audio.capture.read` batch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureReadBatch {
    pub frames: Vec<AudioFrame>,
    pub frame_count: usize,
    pub remaining_frames: usize,
    pub remaining_bytes: usize,
    pub active: bool,
    pub state: Option<String>,
}

/// Reply metadata for explicit `audio.permission.request`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionRequestInfo {
    pub microphone: String,
    pub granted: bool,
    pub prompted: bool,
}

/// Polling helper microphone capture source.
pub struct HelperAudioCapture<C: HelperJsonlCall> {
    call: C,
    config: HelperCaptureConfig,
    expected_frame_samples: usize,
    expected_frame_bytes: usize,
    read_max_bytes: usize,
    started: bool,
    active: bool,
    stopped: bool,
    draining: bool,
    buffered: VecDeque<AudioFrame>,
    buffered_bytes: usize,
    last_state: Option<String>,
}

impl<C: HelperJsonlCall> HelperAudioCapture<C> {
    pub fn new(call: C, config: HelperCaptureConfig) -> Self {
        Self {
            call,
            config,
            expected_frame_samples: 0,
            expected_frame_bytes: 0,
            read_max_bytes: config.max_bytes_per_read,
            started: false,
            active: false,
            stopped: false,
            draining: false,
            buffered: VecDeque::new(),
            buffered_bytes: 0,
            last_state: None,
        }
    }

    pub fn config(&self) -> &HelperCaptureConfig {
        &self.config
    }

    pub fn buffered_len(&self) -> usize {
        self.buffered.len()
    }

    /// Last capture state reported by a helper reply (`running`, `interrupted`, ...).
    pub fn last_state(&self) -> Option<&str> {
        self.last_state.as_deref()
    }

    fn prepare_frame_bounds(&mut self) -> Result<(), AudioError> {
        self.config.validate()?;
        let samples = samples_per_frame(self.config.sample_rate_hz, self.config.frame_ms);
        let bytes = samples.saturating_mul(2);
        self.read_max_bytes = self
            .config
            .max_bytes_per_read
            .max(bytes)
            .min(MAX_HELPER_CAPTURE_READ_BYTES);
        self.expected_frame_samples = samples;
        self.expected_frame_bytes = bytes;
        Ok(())
    }

    /// Send `audio.capture.start`; fails closed on permission/session/busy errors.
    pub fn start(&mut self) -> Result<CaptureStartInfo, AudioError> {
        self.prepare_frame_bounds()?;
        if self.started && self.active && !self.stopped {
            return Err(AudioError::Busy);
        }
        let request = args([
            ("sample_rate", json!(self.config.sample_rate_hz)),
            ("frame_ms", json!(self.config.frame_ms)),
            ("max_queue_frames", json!(self.config.max_queue_frames)),
        ]);
        let reply: HelperReply = call_ok(&mut self.call, "audio.capture.start", request)?;
        let payload = &reply.payload;
        if let Some(permission) = field_opt_string(payload, "permission")? {
            if permission != "granted" {
                return Err(AudioError::PermissionDenied);
            }
        }
        let sample_rate_hz =
            field_opt_u32(payload, "sample_rate")?.unwrap_or(self.config.sample_rate_hz);
        if sample_rate_hz != self.config.sample_rate_hz {
            return Err(AudioError::Protocol(format!(
                "helper started capture at {sample_rate_hz} Hz, expected {}",
                self.config.sample_rate_hz
            )));
        }
        let frame_ms = field_opt_u32(payload, "frame_ms")?.unwrap_or(self.config.frame_ms);
        if frame_ms != self.config.frame_ms {
            return Err(AudioError::Protocol(format!(
                "helper started capture at {frame_ms} ms frames, expected {}",
                self.config.frame_ms
            )));
        }
        let frame_samples = field_usize_or(payload, "frame_samples", self.expected_frame_samples)?;
        if frame_samples != self.expected_frame_samples {
            return Err(AudioError::Protocol(format!(
                "helper frame_samples {frame_samples} does not match expected {}",
                self.expected_frame_samples
            )));
        }
        let max_queue_frames =
            field_usize_or(payload, "max_queue_frames", self.config.max_queue_frames)?;
        if max_queue_frames == 0 || max_queue_frames > MAX_HELPER_CAPTURE_FRAMES {
            return Err(AudioError::Protocol(
                "helper reported out-of-range max_queue_frames".into(),
            ));
        }
        let active = field_bool_or(payload, "active", true)?;
        if !active {
            return Err(AudioError::Protocol(
                "helper reported capture inactive after start".into(),
            ));
        }
        self.started = true;
        self.active = true;
        self.stopped = false;
        self.draining = false;
        self.buffered.clear();
        self.buffered_bytes = 0;
        self.last_state = Some("running".into());
        Ok(CaptureStartInfo {
            sample_rate_hz,
            frame_ms,
            frame_samples,
            max_queue_frames,
            active,
        })
    }

    /// Query `audio.status` (read-only TCC preflight; never prompts).
    pub fn status(&mut self) -> Result<HelperAudioStatus, AudioError> {
        let reply = call_ok(&mut self.call, "audio.status", args([]))?;
        parse_audio_status(&reply.payload)
    }

    /// Explicit `audio.permission.request` (owner/UI path only; may prompt).
    pub fn request_permission(
        &mut self,
        timeout_ms: u32,
    ) -> Result<PermissionRequestInfo, AudioError> {
        if !(MIN_HELPER_PERMISSION_TIMEOUT_MS..=MAX_HELPER_PERMISSION_TIMEOUT_MS)
            .contains(&timeout_ms)
        {
            return Err(AudioError::InvalidArgs(format!(
                "timeout_ms must be between {MIN_HELPER_PERMISSION_TIMEOUT_MS} and {MAX_HELPER_PERMISSION_TIMEOUT_MS}"
            )));
        }
        let reply = call_ok(
            &mut self.call,
            "audio.permission.request",
            args([("timeout_ms", json!(timeout_ms))]),
        )?;
        Ok(PermissionRequestInfo {
            microphone: field_req_string(&reply.payload, "microphone")?,
            granted: field_bool_or(&reply.payload, "granted", false)?,
            prompted: field_bool_or(&reply.payload, "prompted", false)?,
        })
    }

    fn decode_frame(&self, value: &serde_json::Value) -> Result<AudioFrame, AudioError> {
        let object = value
            .as_object()
            .ok_or_else(|| AudioError::Protocol("capture frame is not an object".into()))?;
        let seq = field_u64(object, "seq")?;
        let timestamp_ms = field_u64(object, "timestamp_ms")?;
        let sample_rate_hz = field_u32(object, "sample_rate")?;
        if sample_rate_hz != self.config.sample_rate_hz {
            return Err(AudioError::Protocol(format!(
                "capture frame rate {sample_rate_hz} does not match configured {}",
                self.config.sample_rate_hz
            )));
        }
        let pcm = field_req_string(object, "pcm")?;
        let max_frame_bytes = self.expected_frame_bytes.clamp(2, MAX_HELPER_FRAME_BYTES);
        let bytes = base64_decode_bounded(&pcm, max_frame_bytes)?;
        if bytes.is_empty() {
            return Err(AudioError::Protocol("capture frame pcm is empty".into()));
        }
        if bytes.len() % 2 != 0 {
            return Err(AudioError::Protocol(
                "capture frame pcm has odd byte length".into(),
            ));
        }
        if let Some(declared_bytes) = field_opt_u64(object, "bytes")? {
            if declared_bytes != bytes.len() as u64 {
                return Err(AudioError::Protocol(format!(
                    "capture frame bytes mismatch: declared {declared_bytes}, decoded {}",
                    bytes.len()
                )));
            }
        }
        if let Some(declared_samples) = field_opt_u64(object, "samples")? {
            if declared_samples != (bytes.len() / 2) as u64 {
                return Err(AudioError::Protocol(format!(
                    "capture frame samples mismatch: declared {declared_samples}, decoded {}",
                    bytes.len() / 2
                )));
            }
        }
        let frame = AudioFrame::from_pcm16(&bytes, seq, timestamp_ms, sample_rate_hz)
            .map_err(|error| AudioError::Protocol(error.to_string()))?;
        if frame.samples.len() > self.expected_frame_samples {
            return Err(AudioError::Protocol(format!(
                "capture frame has {} samples, expected at most {}",
                frame.samples.len(),
                self.expected_frame_samples
            )));
        }
        Ok(frame)
    }

    fn read_once(&mut self) -> Result<CaptureReadBatch, AudioError> {
        if !self.started || self.stopped {
            return Err(AudioError::Protocol(
                "capture is not active; call start first".into(),
            ));
        }
        let max_frames = self.config.max_frames_per_read;
        let max_bytes = self.read_max_bytes;
        let reply = call_ok(
            &mut self.call,
            "audio.capture.read",
            args([
                ("max_frames", json!(max_frames)),
                ("max_bytes", json!(max_bytes)),
            ]),
        )?;
        let payload = &reply.payload;
        let frames_value = payload
            .get("frames")
            .ok_or_else(|| AudioError::Protocol("capture read reply missing 'frames'".into()))?;
        let array = frames_value
            .as_array()
            .ok_or_else(|| AudioError::Protocol("capture 'frames' must be an array".into()))?;
        if array.len() > max_frames || array.len() > MAX_HELPER_CAPTURE_FRAMES {
            return Err(AudioError::Protocol(format!(
                "helper returned {} frames, requested at most {max_frames}",
                array.len()
            )));
        }
        let frame_count = field_usize_or(payload, "frame_count", array.len())?;
        if frame_count != array.len() {
            return Err(AudioError::Protocol(format!(
                "capture frame_count {frame_count} does not match {} frames",
                array.len()
            )));
        }
        let remaining_frames = field_usize_or(payload, "remaining_frames", 0)?;
        if remaining_frames > MAX_HELPER_CAPTURE_FRAMES {
            return Err(AudioError::Protocol(format!(
                "helper reported {remaining_frames} remaining frames, max is {MAX_HELPER_CAPTURE_FRAMES}"
            )));
        }
        let remaining_bytes = field_usize_or(payload, "remaining_bytes", 0)?;
        let state = field_opt_string(payload, "state")?;
        let last_error = field_opt_string(payload, "last_error")?;
        if state.as_deref() == Some("failed") {
            return Err(AudioError::Helper {
                code: "failed".into(),
                message: sanitize_message(
                    last_error
                        .as_deref()
                        .unwrap_or("helper audio capture failed"),
                ),
            });
        }
        let active = field_bool_or(payload, "active", self.active)?;
        let mut frames = Vec::with_capacity(array.len());
        for value in array {
            frames.push(self.decode_frame(value)?);
        }
        Ok(CaptureReadBatch {
            frames,
            frame_count,
            remaining_frames,
            remaining_bytes,
            active,
            state,
        })
    }

    fn fetch_batch(&mut self) -> Result<CaptureReadBatch, AudioError> {
        let mut attempts = 0usize;
        loop {
            let batch = self.read_once()?;
            if batch.frames.is_empty() && batch.remaining_frames > 0 {
                if batch.remaining_bytes > self.read_max_bytes
                    && batch.remaining_bytes <= MAX_HELPER_CAPTURE_READ_BYTES
                    && attempts < 2
                {
                    self.read_max_bytes = batch.remaining_bytes;
                    attempts += 1;
                    continue;
                }
                return Err(AudioError::Protocol(
                    "helper reported remaining frames but returned no frames".into(),
                ));
            }
            return Ok(batch);
        }
    }

    fn note_batch_state(&mut self, batch: &CaptureReadBatch) {
        self.last_state = batch.state.clone();
        if !batch.active {
            self.active = false;
            if !self.stopped {
                self.draining = true;
            }
        }
    }

    /// Drain one bounded batch from `audio.capture.read` without local buffering.
    pub fn read_frames(&mut self) -> Result<CaptureReadBatch, AudioError> {
        let batch = self.fetch_batch()?;
        self.note_batch_state(&batch);
        Ok(batch)
    }

    /// Poll one frame, buffering any extra frames from the same read batch.
    ///
    /// Returns `Ok(None)` when the helper has no frames ready right now (the
    /// capture may still be active) or when a stopped session has drained.
    pub fn next_helper_frame(&mut self) -> Result<Option<AudioFrame>, AudioError> {
        if self.stopped {
            return Ok(None);
        }
        if let Some(frame) = self.buffered.pop_front() {
            self.buffered_bytes = self.buffered_bytes.saturating_sub(frame.samples.len() * 2);
            return Ok(Some(frame));
        }
        if !self.started {
            return Err(AudioError::Protocol(
                "capture is not started; call start first".into(),
            ));
        }
        if !self.active && !self.draining {
            return Ok(None);
        }
        let batch = self.fetch_batch()?;
        self.note_batch_state(&batch);
        let incoming_bytes: usize = batch.frames.iter().map(|f| f.samples.len() * 2).sum();
        let total_frames = self.buffered.len() + batch.frames.len();
        let total_bytes = self.buffered_bytes + incoming_bytes;
        if total_frames > self.config.max_buffered_frames {
            return Err(AudioError::PayloadTooLarge {
                bytes: total_frames,
                max: self.config.max_buffered_frames,
            });
        }
        if total_bytes > self.config.max_buffered_bytes {
            return Err(AudioError::PayloadTooLarge {
                bytes: total_bytes,
                max: self.config.max_buffered_bytes,
            });
        }
        for frame in batch.frames {
            self.buffered_bytes += frame.samples.len() * 2;
            self.buffered.push_back(frame);
        }
        if let Some(frame) = self.buffered.pop_front() {
            self.buffered_bytes = self.buffered_bytes.saturating_sub(frame.samples.len() * 2);
            return Ok(Some(frame));
        }
        if self.draining && !self.active && batch.remaining_frames == 0 {
            self.draining = false;
        }
        Ok(None)
    }

    /// Send `audio.capture.stop` (flush tail, keep queued frames for reads).
    pub fn stop_capture(&mut self) -> Result<CaptureStopInfo, AudioError> {
        if !self.started || self.stopped {
            return Err(AudioError::Protocol(
                "capture is not started; cannot stop".into(),
            ));
        }
        let reply = call_ok(&mut self.call, "audio.capture.stop", args([]))?;
        let payload = &reply.payload;
        let info = CaptureStopInfo {
            stopped: field_bool_or(payload, "stopped", true)?,
            partial_samples_flushed: field_usize_or(payload, "partial_samples_flushed", 0)?,
            queued_frames: field_usize_or(payload, "queued_frames", 0)?,
            queued_samples: field_usize_or(payload, "queued_samples", 0)?,
            queued_bytes: field_usize_or(payload, "queued_bytes", 0)?,
            state: field_opt_string(payload, "state")?,
        };
        self.active = false;
        self.draining = !self.stopped;
        self.last_state = info.state.clone().or_else(|| Some("idle".into()));
        Ok(info)
    }

    /// Bounded drain after `stop_capture`: read queued frames until empty.
    pub fn drain_after_stop(&mut self) -> Result<Vec<AudioFrame>, AudioError> {
        if !self.started || self.stopped {
            return Err(AudioError::Protocol(
                "capture is not started; cannot drain".into(),
            ));
        }
        let mut out = Vec::new();
        while let Some(frame) = self.buffered.pop_front() {
            self.buffered_bytes = self.buffered_bytes.saturating_sub(frame.samples.len() * 2);
            out.push(frame);
        }
        let mut batches = 0usize;
        loop {
            if batches >= MAX_DRAIN_BATCHES {
                return Err(AudioError::Protocol(
                    "capture drain exceeded bounded batch count".into(),
                ));
            }
            let batch = self.fetch_batch()?;
            self.note_batch_state(&batch);
            if !batch.frames.is_empty()
                && (out.len() + batch.frames.len() > self.config.max_buffered_frames
                    || out
                        .iter()
                        .chain(batch.frames.iter())
                        .map(|frame| frame.samples.len() * 2)
                        .sum::<usize>()
                        > self.config.max_buffered_bytes)
            {
                return Err(AudioError::PayloadTooLarge {
                    bytes: out.len() + batch.frames.len(),
                    max: self.config.max_buffered_frames,
                });
            }
            let remaining = batch.remaining_frames;
            out.extend(batch.frames);
            batches += 1;
            if remaining == 0 {
                break;
            }
        }
        self.draining = false;
        Ok(out)
    }

    /// Graceful stop followed by a bounded drain of the flushed partial/queued frames.
    pub fn stop_and_drain(&mut self) -> Result<(CaptureStopInfo, Vec<AudioFrame>), AudioError> {
        let info = self.stop_capture()?;
        if info.queued_frames == 0 && self.buffered.is_empty() {
            self.draining = false;
            return Ok((info, Vec::new()));
        }
        let frames = self.drain_after_stop()?;
        Ok((info, frames))
    }

    /// Send `audio.capture.cancel`, discarding queued and partial frames.
    pub fn cancel(&mut self) -> Result<CaptureCancelInfo, AudioError> {
        if !self.started || self.stopped {
            self.started = false;
            self.active = false;
            self.draining = false;
            self.stopped = true;
            self.buffered.clear();
            self.buffered_bytes = 0;
            self.last_state = None;
            return Ok(CaptureCancelInfo::default());
        }
        let reply = call_ok(&mut self.call, "audio.capture.cancel", args([]))?;
        let payload = &reply.payload;
        let info = CaptureCancelInfo {
            cancelled: field_bool_or(payload, "cancelled", true)?,
            was_active: field_bool_or(payload, "was_active", false)?,
            discarded_frames: field_usize_or(payload, "discarded_frames", 0)?,
            discarded_samples: field_usize_or(payload, "discarded_samples", 0)?,
            discarded_bytes: field_usize_or(payload, "discarded_bytes", 0)?,
            partial_samples_discarded: field_usize_or(payload, "partial_samples_discarded", 0)?,
        };
        self.started = false;
        self.active = false;
        self.draining = false;
        self.stopped = true;
        self.buffered.clear();
        self.buffered_bytes = 0;
        self.last_state = None;
        Ok(info)
    }
}

impl<C: HelperJsonlCall> AudioCapture for HelperAudioCapture<C> {
    fn next_frame(&mut self) -> Result<Option<AudioFrame>, CaptureError> {
        if self.stopped {
            return Ok(None);
        }
        if !self.started {
            self.start().map_err(CaptureError::Helper)?;
        }
        self.next_helper_frame().map_err(CaptureError::Helper)
    }

    fn stop(&mut self) {
        let _ = self.cancel();
        self.started = false;
        self.active = false;
        self.draining = false;
        self.stopped = true;
        self.buffered.clear();
        self.buffered_bytes = 0;
    }

    fn is_active(&self) -> bool {
        self.started && self.active && !self.stopped
    }
}
