//! Streaming VAD segmentation: energy/RMS frames -> utterance start/chunk/end events.
//!
//! The segmenter wraps the existing [`EnergyVad`] state machine with:
//! - a bounded pre-roll ring (default 500 ms, wake/onset padding),
//! - optional minimum speech duration (short noise rejected),
//! - a 120 s maximum utterance cap (truncated, matching the voice-input limit).
//!
//! It is synchronous and deterministic so tests can drive it frame by frame.
//! The 20 ms silence hangover comes from [`VadConfig::silence_frames_to_end`].

use std::collections::VecDeque;

use crate::capture::AudioFrame;
use crate::vad::{EnergyVad, VadConfig, VadEvent};

/// Default pre-roll kept before speech onset (scope: wake 500 ms pre-record).
pub const DEFAULT_PRE_ROLL_MS: u32 = 500;
/// Default minimum voiced duration for an utterance to be emitted.
pub const DEFAULT_MIN_SPEECH_MS: u64 = 100;
/// Default maximum utterance duration before forced truncation (scope: 120 s).
pub const DEFAULT_MAX_UTTERANCE_MS: u64 = 120_000;

/// VAD segmentation configuration.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SegmentConfig {
    pub vad: VadConfig,
    pub pre_roll_ms: u32,
    pub min_speech_ms: u64,
    /// `0` disables the utterance length cap.
    pub max_utterance_ms: u64,
}

impl Default for SegmentConfig {
    fn default() -> Self {
        Self {
            vad: VadConfig::default(),
            pre_roll_ms: DEFAULT_PRE_ROLL_MS,
            min_speech_ms: DEFAULT_MIN_SPEECH_MS,
            max_utterance_ms: DEFAULT_MAX_UTTERANCE_MS,
        }
    }
}

/// Events emitted while segmenting a PCM16 stream.
#[derive(Debug, Clone, PartialEq)]
pub enum SegmentEvent {
    /// Speech onset detected. `pre_roll` holds buffered frames preceding onset
    /// (concatenated samples, no duplicate of the triggering frame).
    SpeechStarted {
        id: u64,
        started_at_ms: u64,
        pre_roll: Vec<i16>,
    },
    /// A frame belonging to the active utterance (including trailing silence).
    SpeechChunk { id: u64, samples: Vec<i16> },
    /// Utterance finished. `discarded` means it was shorter than `min_speech_ms`.
    SpeechEnded {
        id: u64,
        duration_ms: u64,
        truncated: bool,
        discarded: bool,
    },
}

struct PreRollFrame {
    samples: Vec<i16>,
    duration_ms: u64,
}

fn samples_to_ms(samples: usize, rate: u32) -> u64 {
    if rate == 0 {
        return 0;
    }
    (samples as u64 * 1000) / u64::from(rate)
}

/// Streaming energy VAD segmenter with pre-roll, hangover and truncation.
pub struct VadSegmenter {
    cfg: SegmentConfig,
    vad: EnergyVad,
    pre_roll: VecDeque<PreRollFrame>,
    pre_roll_ms: u64,
    in_speech: bool,
    current_id: u64,
    next_id: u64,
    utterance_total_ms: u64,
    utterance_chunk_samples: u64,
    utterance_rate_hz: u32,
    truncated: bool,
}

impl VadSegmenter {
    pub fn new(cfg: SegmentConfig) -> Self {
        Self {
            cfg,
            vad: EnergyVad::new(cfg.vad),
            pre_roll: VecDeque::new(),
            pre_roll_ms: 0,
            in_speech: false,
            current_id: 0,
            next_id: 1,
            utterance_total_ms: 0,
            utterance_chunk_samples: 0,
            utterance_rate_hz: 0,
            truncated: false,
        }
    }

    pub fn config(&self) -> &SegmentConfig {
        &self.cfg
    }

    pub fn is_speaking(&self) -> bool {
        self.in_speech
    }

    pub fn current_id(&self) -> Option<u64> {
        self.in_speech.then_some(self.current_id)
    }

    fn push_pre_roll(&mut self, frame: &AudioFrame) {
        if self.cfg.pre_roll_ms == 0 {
            return;
        }
        let duration_ms = frame.duration_ms().max(1);
        self.pre_roll.push_back(PreRollFrame {
            samples: frame.samples.clone(),
            duration_ms,
        });
        self.pre_roll_ms = self.pre_roll_ms.saturating_add(duration_ms);
        while self.pre_roll_ms > u64::from(self.cfg.pre_roll_ms) && self.pre_roll.len() > 1 {
            if let Some(removed) = self.pre_roll.pop_front() {
                self.pre_roll_ms = self.pre_roll_ms.saturating_sub(removed.duration_ms);
            }
        }
    }

    fn begin_speech(&mut self, frame: &AudioFrame, out: &mut Vec<SegmentEvent>) {
        let id = self.next_id;
        self.current_id = id;
        self.next_id = self.next_id.saturating_add(1);
        let mut pre_roll_samples = Vec::new();
        for entry in self.pre_roll.drain(..) {
            pre_roll_samples.extend_from_slice(&entry.samples);
        }
        let pre_roll_ms = self.pre_roll_ms;
        self.pre_roll_ms = 0;
        self.in_speech = true;
        self.utterance_total_ms = pre_roll_ms;
        self.utterance_chunk_samples = 0;
        self.utterance_rate_hz = frame.sample_rate_hz;
        self.truncated = false;
        let started_at_ms = frame.timestamp_ms.saturating_sub(pre_roll_ms);
        out.push(SegmentEvent::SpeechStarted {
            id,
            started_at_ms,
            pre_roll: pre_roll_samples,
        });
    }

    fn append_chunk(&mut self, frame: &AudioFrame, out: &mut Vec<SegmentEvent>) {
        if !self.in_speech {
            return;
        }
        let id = self.current_id;
        let rate = frame.sample_rate_hz;
        let mut samples = frame.samples.as_slice();
        let cap_ms = self.cfg.max_utterance_ms;
        if cap_ms > 0 && self.utterance_total_ms >= cap_ms {
            self.finish_speech(true, out);
            return;
        }
        let mut reached_cap = false;
        if cap_ms > 0 {
            let remaining_ms = cap_ms.saturating_sub(self.utterance_total_ms);
            let remaining_samples = (remaining_ms.saturating_mul(u64::from(rate)) / 1000) as usize;
            if samples.len() > remaining_samples {
                samples = &samples[..remaining_samples];
                reached_cap = true;
            }
        }
        if !samples.is_empty() {
            out.push(SegmentEvent::SpeechChunk {
                id,
                samples: samples.to_vec(),
            });
            self.utterance_chunk_samples = self
                .utterance_chunk_samples
                .saturating_add(samples.len() as u64);
            self.utterance_total_ms = self
                .utterance_total_ms
                .saturating_add(samples_to_ms(samples.len(), rate));
        }
        if reached_cap {
            self.finish_speech(true, out);
        }
    }

    fn finish_speech(&mut self, truncated: bool, out: &mut Vec<SegmentEvent>) {
        let id = self.current_id;
        let chunk_ms = samples_to_ms(
            self.utterance_chunk_samples as usize,
            self.utterance_rate_hz,
        );
        let discarded = !truncated && chunk_ms < self.cfg.min_speech_ms;
        out.push(SegmentEvent::SpeechEnded {
            id,
            duration_ms: self.utterance_total_ms,
            truncated: truncated || self.truncated,
            discarded,
        });
        self.in_speech = false;
        self.pre_roll.clear();
        self.pre_roll_ms = 0;
        self.utterance_total_ms = 0;
        self.utterance_chunk_samples = 0;
        self.utterance_rate_hz = 0;
        self.truncated = false;
        self.vad = EnergyVad::new(self.cfg.vad);
    }

    /// Feed one audio frame and return segmentation events.
    pub fn feed(&mut self, frame: &AudioFrame) -> Vec<SegmentEvent> {
        let mut out = Vec::new();
        if frame.sample_rate_hz == 0 || frame.samples.is_empty() {
            return out;
        }
        let vad_events = self.vad.feed(&frame.samples);
        let started = vad_events.contains(&VadEvent::SpeechStart);
        let ended = vad_events.contains(&VadEvent::SpeechEnd);

        if self.in_speech {
            self.append_chunk(frame, &mut out);
            if ended && self.in_speech {
                self.finish_speech(false, &mut out);
            }
        } else if started {
            self.begin_speech(frame, &mut out);
            if self.in_speech {
                self.append_chunk(frame, &mut out);
            }
        } else {
            self.push_pre_roll(frame);
        }
        out
    }

    /// End any active utterance (PTT release, wake-window close, stream end).
    pub fn flush(&mut self) -> Vec<SegmentEvent> {
        let mut out = Vec::new();
        if self.in_speech {
            self.finish_speech(self.truncated, &mut out);
        } else {
            self.pre_roll.clear();
            self.pre_roll_ms = 0;
            self.vad = EnergyVad::new(self.cfg.vad);
        }
        out
    }

    /// Drop the active utterance and reset VAD state (barge-in / mute).
    pub fn cancel(&mut self) {
        self.in_speech = false;
        self.pre_roll.clear();
        self.pre_roll_ms = 0;
        self.utterance_total_ms = 0;
        self.utterance_chunk_samples = 0;
        self.utterance_rate_hz = 0;
        self.truncated = false;
        self.vad = EnergyVad::new(self.cfg.vad);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(seq: u64, amplitude: i16) -> AudioFrame {
        AudioFrame::new(seq, seq * 20, 24_000, vec![amplitude; 480]).unwrap()
    }

    fn run(seg: &mut VadSegmenter, seq: u64, amplitude: i16) -> Vec<SegmentEvent> {
        seg.feed(&frame(seq, amplitude))
    }

    #[test]
    fn scope_defaults_match_500ms_pre_roll_and_120s_cap() {
        assert_eq!(DEFAULT_PRE_ROLL_MS, 500);
        assert_eq!(DEFAULT_MAX_UTTERANCE_MS, 120_000);
        let cfg = SegmentConfig::default();
        assert_eq!(cfg.pre_roll_ms, 500);
        assert_eq!(cfg.max_utterance_ms, 120_000);
    }

    #[test]
    fn pre_roll_padding_start_and_end() {
        let cfg = SegmentConfig {
            pre_roll_ms: 100,
            min_speech_ms: 40,
            ..SegmentConfig::default()
        };
        let mut seg = VadSegmenter::new(cfg);
        // Three quiet frames: ring keeps only 100 ms = 5 frames worth; 3 frames retained.
        for seq in 0..3 {
            assert!(run(&mut seg, seq, 0).is_empty());
        }
        let start = run(&mut seg, 3, 10_000);
        assert_eq!(start.len(), 2);
        match &start[0] {
            SegmentEvent::SpeechStarted {
                id,
                started_at_ms,
                pre_roll,
            } => {
                assert_eq!(*id, 1);
                assert_eq!(pre_roll.len(), 3 * 480);
                assert_eq!(*started_at_ms, 0);
            }
            other => panic!("expected SpeechStarted, got {other:?}"),
        }
        match &start[1] {
            SegmentEvent::SpeechChunk { id, samples } => {
                assert_eq!(*id, 1);
                assert_eq!(samples.len(), 480);
            }
            other => panic!("expected SpeechChunk, got {other:?}"),
        }
        // Two silent frames: still speaking. Third ends the utterance (hangover = 3).
        assert!(run(&mut seg, 4, 0)
            .iter()
            .all(|e| matches!(e, SegmentEvent::SpeechChunk { .. })));
        assert!(run(&mut seg, 5, 0)
            .iter()
            .all(|e| matches!(e, SegmentEvent::SpeechChunk { .. })));
        let end = run(&mut seg, 6, 0);
        let ended = end
            .iter()
            .find_map(|e| match e {
                SegmentEvent::SpeechEnded {
                    id,
                    duration_ms,
                    truncated,
                    discarded,
                } => Some((*id, *duration_ms, *truncated, *discarded)),
                _ => None,
            })
            .expect("SpeechEnded");
        assert_eq!(ended, (1, 140, false, false));
        assert!(!seg.is_speaking());
    }

    #[test]
    fn short_noise_is_discarded_and_max_utterance_truncates() {
        let cfg = SegmentConfig {
            min_speech_ms: 100,
            pre_roll_ms: 0,
            max_utterance_ms: 60,
            vad: VadConfig {
                speech_frames_to_start: 1,
                silence_frames_to_end: 10,
                ..VadConfig::default()
            },
        };
        let mut seg = VadSegmenter::new(cfg);
        let events = run(&mut seg, 0, 10_000);
        // With max=60 ms and a 20 ms frame, trigger chunk is 480 samples (20 ms).
        assert!(events
            .iter()
            .any(|e| matches!(e, SegmentEvent::SpeechChunk { .. })));
        // Feed until truncation.
        let mut truncated = false;
        for seq in 1..6 {
            let evs = run(&mut seg, seq, 10_000);
            if evs.iter().any(|e| {
                matches!(
                    e,
                    SegmentEvent::SpeechEnded {
                        truncated: true,
                        discarded: false,
                        duration_ms: 60,
                        ..
                    }
                )
            }) {
                truncated = true;
                break;
            }
        }
        assert!(truncated, "utterance should truncate at 60 ms");

        // Separate segmenter: below min_speech_ms gets discarded.
        let mut seg = VadSegmenter::new(SegmentConfig {
            min_speech_ms: 100,
            pre_roll_ms: 0,
            vad: VadConfig {
                speech_frames_to_start: 1,
                silence_frames_to_end: 1,
                ..VadConfig::default()
            },
            ..SegmentConfig::default()
        });
        let _ = run(&mut seg, 0, 10_000);
        let evs = run(&mut seg, 1, 0);
        assert!(evs.iter().any(|e| matches!(
            e,
            SegmentEvent::SpeechEnded {
                discarded: true,
                truncated: false,
                ..
            }
        )));
    }

    #[test]
    fn flush_ends_active_speech() {
        let mut seg = VadSegmenter::new(SegmentConfig {
            min_speech_ms: 20,
            ..SegmentConfig::default()
        });
        let _ = run(&mut seg, 0, 10_000);
        assert!(seg.is_speaking());
        let evs = seg.flush();
        assert!(matches!(
            evs.as_slice(),
            [SegmentEvent::SpeechEnded {
                truncated: false,
                discarded: false,
                ..
            }]
        ));
        assert!(!seg.is_speaking());
        assert!(seg.flush().is_empty());
        seg.cancel();
    }
}
