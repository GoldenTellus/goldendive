//! Audio capture abstraction for the streaming PCM16 voice path.
//!
//! Real microphone backends are intentionally not wired here: callers implement
//! [`AudioCapture`] (or use [`VecCapture`] in tests/harnesses) and feed fixed-size
//! PCM16 frames into [`crate::pipeline::VoicePipeline`]. All frames are 24 kHz mono
//! PCM16 by default with 20 ms packets (480 samples), matching the live `audio_in`
//! media contract.

use std::collections::VecDeque;

use crate::pcm::{bytes_to_samples, samples_to_bytes, TARGET_RATE_HZ};

/// Default audio packet duration (20 ms).
pub const DEFAULT_FRAME_MS: u32 = 20;
/// Upper bound for a single captured frame (2 s of 48 kHz mono PCM16).
pub const MAX_FRAME_BYTES: usize = 96_000 * 2;
/// Maximum supported sample rate for capture frames.
pub const MAX_SAMPLE_RATE_HZ: u32 = 192_000;

/// Samples per frame for a rate and duration; returns 0 for invalid inputs.
pub fn samples_per_frame(sample_rate_hz: u32, frame_ms: u32) -> usize {
    if sample_rate_hz == 0 || frame_ms == 0 || sample_rate_hz > MAX_SAMPLE_RATE_HZ {
        return 0;
    }
    ((u64::from(sample_rate_hz) * u64::from(frame_ms)) / 1000) as usize
}

fn validate_rate(sample_rate_hz: u32) -> Result<(), CaptureError> {
    if sample_rate_hz == 0 || sample_rate_hz > MAX_SAMPLE_RATE_HZ {
        return Err(CaptureError::InvalidSampleRate(sample_rate_hz));
    }
    Ok(())
}

/// Errors produced by capture sources and frame validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureError {
    InvalidSampleRate(u32),
    InvalidFrameMs(u32),
    OddPcmLength(usize),
    FrameTooLarge {
        samples: usize,
        max: usize,
    },
    Stopped,
    Unsupported(String),
    /// Structured error from a helper-backed capture adapter.
    Helper(crate::audio_error::AudioError),
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidSampleRate(rate) => write!(f, "invalid sample rate {rate}"),
            Self::InvalidFrameMs(ms) => write!(f, "invalid frame duration {ms} ms"),
            Self::OddPcmLength(len) => write!(f, "pcm16 buffer must have even length, got {len}"),
            Self::FrameTooLarge { samples, max } => {
                write!(f, "capture frame has {samples} samples, max is {max}")
            }
            Self::Stopped => write!(f, "audio capture is stopped"),
            Self::Unsupported(reason) => write!(f, "capture unsupported: {reason}"),
            Self::Helper(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for CaptureError {}

impl From<crate::audio_error::AudioError> for CaptureError {
    fn from(error: crate::audio_error::AudioError) -> Self {
        Self::Helper(error)
    }
}

/// One PCM16 audio frame with monotonic sequence and timestamp metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioFrame {
    pub seq: u64,
    pub timestamp_ms: u64,
    pub sample_rate_hz: u32,
    pub samples: Vec<i16>,
}

impl AudioFrame {
    /// Validate and construct a frame. Empty frames are rejected as unsupported.
    pub fn new(
        seq: u64,
        timestamp_ms: u64,
        sample_rate_hz: u32,
        samples: Vec<i16>,
    ) -> Result<Self, CaptureError> {
        validate_rate(sample_rate_hz)?;
        if samples.is_empty() {
            return Err(CaptureError::InvalidFrameMs(0));
        }
        let max_samples = MAX_FRAME_BYTES / 2;
        if samples.len() > max_samples {
            return Err(CaptureError::FrameTooLarge {
                samples: samples.len(),
                max: max_samples,
            });
        }
        Ok(Self {
            seq,
            timestamp_ms,
            sample_rate_hz,
            samples,
        })
    }

    /// Decode a little-endian PCM16 frame; odd byte lengths are rejected.
    pub fn from_pcm16(
        bytes: &[u8],
        seq: u64,
        timestamp_ms: u64,
        sample_rate_hz: u32,
    ) -> Result<Self, CaptureError> {
        if bytes.len() % 2 != 0 {
            return Err(CaptureError::OddPcmLength(bytes.len()));
        }
        let samples = bytes_to_samples(bytes);
        Self::new(seq, timestamp_ms, sample_rate_hz, samples)
    }

    pub fn to_pcm16(&self) -> Vec<u8> {
        samples_to_bytes(&self.samples)
    }

    /// Frame duration in milliseconds (0 for invalid rates).
    pub fn duration_ms(&self) -> u64 {
        if self.sample_rate_hz == 0 {
            return 0;
        }
        (self.samples.len() as u64 * 1000) / u64::from(self.sample_rate_hz)
    }

    /// Normalized RMS in `[0, 1]` (0.0 for silence).
    pub fn rms_normalized(&self) -> f32 {
        if self.samples.is_empty() {
            return 0.0;
        }
        let sum: f64 = self
            .samples
            .iter()
            .map(|s| f64::from(*s) / 32768.0)
            .map(|v| v * v)
            .sum();
        (sum / self.samples.len() as f64).sqrt() as f32
    }
}

/// Push/pull capture contract used by the streaming pipeline.
pub trait AudioCapture: Send {
    /// Return the next PCM16 frame, or `None` when the source is exhausted/stopped.
    fn next_frame(&mut self) -> Result<Option<AudioFrame>, CaptureError>;
    /// Stop capture and release any buffered frames.
    fn stop(&mut self);
    fn is_active(&self) -> bool;
}

/// Deterministic in-memory capture source backed by a queue of frames.
#[derive(Debug, Default, Clone)]
pub struct VecCapture {
    frames: VecDeque<AudioFrame>,
    stopped: bool,
    next_seq: u64,
}

impl VecCapture {
    pub fn new(frames: impl IntoIterator<Item = AudioFrame>) -> Self {
        let frames: VecDeque<AudioFrame> = frames.into_iter().collect();
        let next_seq = frames.back().map_or(0, |f| f.seq.saturating_add(1));
        Self {
            frames,
            stopped: false,
            next_seq,
        }
    }

    /// Split mono PCM16 samples into fixed-duration frames starting at `seq = 0`.
    pub fn from_samples(
        samples: &[i16],
        sample_rate_hz: u32,
        frame_ms: u32,
    ) -> Result<Self, CaptureError> {
        validate_rate(sample_rate_hz)?;
        let per_frame = samples_per_frame(sample_rate_hz, frame_ms);
        if per_frame == 0 {
            return Err(CaptureError::InvalidFrameMs(frame_ms));
        }
        let mut frames = Vec::new();
        for (seq, chunk) in samples.chunks(per_frame).enumerate() {
            let seq = seq as u64;
            let timestamp_ms = seq * u64::from(frame_ms);
            frames.push(AudioFrame::new(
                seq,
                timestamp_ms,
                sample_rate_hz,
                chunk.to_vec(),
            )?);
        }
        Ok(Self::new(frames))
    }

    /// Build frames from raw little-endian PCM16 bytes.
    pub fn from_pcm16(
        bytes: &[u8],
        sample_rate_hz: u32,
        frame_ms: u32,
    ) -> Result<Self, CaptureError> {
        if bytes.len() % 2 != 0 {
            return Err(CaptureError::OddPcmLength(bytes.len()));
        }
        let samples = bytes_to_samples(bytes);
        Self::from_samples(&samples, sample_rate_hz, frame_ms)
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    pub fn push_frame(&mut self, frame: AudioFrame) {
        if !self.stopped {
            self.next_seq = self.next_seq.max(frame.seq.saturating_add(1));
            self.frames.push_back(frame);
        }
    }

    pub fn push_samples(
        &mut self,
        samples: &[i16],
        sample_rate_hz: u32,
        frame_ms: u32,
    ) -> Result<(), CaptureError> {
        let extra = Self::from_samples(samples, sample_rate_hz, frame_ms)?;
        for frame in extra.frames {
            let seq = self.next_seq;
            let timestamp_ms = seq * u64::from(frame_ms);
            self.push_frame(AudioFrame::new(
                seq,
                timestamp_ms,
                frame.sample_rate_hz,
                frame.samples,
            )?);
        }
        Ok(())
    }
}

impl AudioCapture for VecCapture {
    fn next_frame(&mut self) -> Result<Option<AudioFrame>, CaptureError> {
        if self.stopped {
            return Ok(None);
        }
        Ok(self.frames.pop_front())
    }

    fn stop(&mut self) {
        self.stopped = true;
        self.frames.clear();
    }

    fn is_active(&self) -> bool {
        !self.stopped && !self.frames.is_empty()
    }
}

/// Convenience: build a single 24 kHz/20 ms frame from samples.
pub fn target_frame(seq: u64, samples: Vec<i16>) -> Result<AudioFrame, CaptureError> {
    AudioFrame::new(
        seq,
        seq * u64::from(DEFAULT_FRAME_MS),
        TARGET_RATE_HZ,
        samples,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_validation_and_conversion() {
        let frame = AudioFrame::from_pcm16(&[0, 1, 0, 2], 0, 0, TARGET_RATE_HZ).unwrap();
        assert_eq!(frame.samples, vec![256, 512]);
        assert_eq!(frame.to_pcm16(), vec![0, 1, 0, 2]);
        assert!(matches!(
            AudioFrame::from_pcm16(&[1], 0, 0, TARGET_RATE_HZ),
            Err(CaptureError::OddPcmLength(1))
        ));
        assert!(matches!(
            AudioFrame::new(0, 0, 0, vec![0, 0]),
            Err(CaptureError::InvalidSampleRate(0))
        ));
        assert_eq!(samples_per_frame(24_000, 20), 480);
        assert_eq!(samples_per_frame(16_000, 20), 320);
        assert_eq!(samples_per_frame(0, 20), 0);
    }

    #[test]
    fn vec_capture_splits_frames_and_stops() {
        let samples = vec![1000i16; 1000];
        let mut cap = VecCapture::from_samples(&samples, 24_000, 20).unwrap();
        assert_eq!(cap.len(), 3);
        let mut seqs = Vec::new();
        while let Some(frame) = cap.next_frame().unwrap() {
            seqs.push((frame.seq, frame.duration_ms()));
        }
        assert_eq!(seqs, vec![(0, 20), (1, 20), (2, 1)]);
        assert!(!cap.is_active());

        let mut cap = VecCapture::from_samples(&samples, 24_000, 20).unwrap();
        cap.stop();
        assert!(cap.next_frame().unwrap().is_none());
        assert!(!cap.is_active());
    }

    #[test]
    fn from_pcm16_rejects_odd_bytes() {
        assert!(matches!(
            VecCapture::from_pcm16(&[0, 1, 2], 24_000, 20),
            Err(CaptureError::OddPcmLength(3))
        ));
        assert!(matches!(
            VecCapture::from_samples(&[0; 8], 24_000, 0),
            Err(CaptureError::InvalidFrameMs(0))
        ));
    }
}
