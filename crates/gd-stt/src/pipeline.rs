//! Streaming voice pipeline: gate -> VAD segmentation -> streaming ASR -> events.
//!
//! `VoicePipeline` is transport-agnostic and synchronous. The caller drives it
//! frame by frame (from `AudioCapture` or a live WebSocket) and forwards
//! [`PipelineEvent`]s to transcripts/agent/UI. Wake and PTT gating are applied
//! before segmentation; barge-in/mute calls [`VoicePipeline::cancel`].

use crate::asr::{AsrUtterance, StreamingAsr, TranscriptEvent};
use crate::capture::AudioFrame;
use crate::gating::{GateError, GatingMode, InputGate};
use crate::segment::{SegmentConfig, SegmentEvent, VadSegmenter};

/// Default streaming sample rate (24 kHz mono PCM16, matching live `audio_in`).
pub const DEFAULT_SAMPLE_RATE_HZ: u32 = 24_000;
/// Upper bound on transcript text retained per event.
pub const DEFAULT_MAX_TRANSCRIPT_CHARS: usize = 4_000;

/// Pipeline configuration (rate, VAD segmentation bounds, transcript bound).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PipelineConfig {
    pub sample_rate_hz: u32,
    pub segment: SegmentConfig,
    pub max_transcript_chars: usize,
}

impl Default for PipelineConfig {
    fn default() -> Self {
        Self {
            sample_rate_hz: DEFAULT_SAMPLE_RATE_HZ,
            segment: SegmentConfig::default(),
            max_transcript_chars: DEFAULT_MAX_TRANSCRIPT_CHARS,
        }
    }
}

/// Which stage produced a pipeline error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipelineStage {
    Vad,
    Asr,
}

/// Events emitted by the local voice pipeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PipelineEvent {
    SpeechStarted {
        utterance_id: u64,
        started_at_ms: u64,
    },
    SpeechEnded {
        utterance_id: u64,
        audio_ms: u64,
        truncated: bool,
    },
    SpeechDiscarded {
        utterance_id: u64,
        audio_ms: u64,
    },
    TranscriptPartial {
        utterance_id: u64,
        text: String,
    },
    TranscriptFinal {
        utterance_id: u64,
        text: String,
        audio_ms: u64,
        truncated: bool,
    },
    Error {
        stage: PipelineStage,
        message: String,
    },
}

fn truncate_chars(text: String, max: usize) -> String {
    if max == 0 {
        return String::new();
    }
    if text.chars().count() <= max {
        return text;
    }
    text.chars().take(max).collect()
}

fn push_transcript(cfg: &PipelineConfig, event: TranscriptEvent, out: &mut Vec<PipelineEvent>) {
    match event {
        TranscriptEvent::Partial { utterance_id, text } => {
            out.push(PipelineEvent::TranscriptPartial {
                utterance_id,
                text: truncate_chars(text, cfg.max_transcript_chars),
            })
        }
        TranscriptEvent::Final {
            utterance_id,
            text,
            audio_ms,
            truncated,
        } => out.push(PipelineEvent::TranscriptFinal {
            utterance_id,
            text: truncate_chars(text, cfg.max_transcript_chars),
            audio_ms,
            truncated,
        }),
        TranscriptEvent::Error {
            utterance_id,
            message,
        } => {
            let prefix = utterance_id
                .map(|id| format!("utterance {id}: "))
                .unwrap_or_default();
            out.push(PipelineEvent::Error {
                stage: PipelineStage::Asr,
                message: format!("{prefix}{message}"),
            });
        }
    }
}

/// Frame-driven streaming voice pipeline.
pub struct VoicePipeline {
    cfg: PipelineConfig,
    segmenter: VadSegmenter,
    asr: Box<dyn StreamingAsr>,
    gate: InputGate,
    active_utterance: Option<u64>,
}

impl VoicePipeline {
    pub fn new(cfg: PipelineConfig, asr: Box<dyn StreamingAsr>, gate: InputGate) -> Self {
        Self {
            cfg,
            segmenter: VadSegmenter::new(cfg.segment),
            asr,
            gate,
            active_utterance: None,
        }
    }

    pub fn config(&self) -> &PipelineConfig {
        &self.cfg
    }

    pub fn gate_mode(&self) -> GatingMode {
        self.gate.mode()
    }

    pub fn is_awake(&self) -> bool {
        self.gate.is_awake()
    }

    pub fn ptt_retired(&self) -> bool {
        self.gate.ptt_retired()
    }

    pub fn is_speaking(&self) -> bool {
        self.segmenter.is_speaking()
    }

    pub fn active_utterance_id(&self) -> Option<u64> {
        self.active_utterance
    }

    /// Set the realtime session flag; PTT is retired if it was active.
    pub fn set_realtime(&mut self, realtime: bool) -> Result<GatingMode, GateError> {
        self.gate.set_realtime(realtime)
    }

    /// Press/release PTT. Release flushes the active utterance (final transcript).
    pub fn set_ptt(&mut self, pressed: bool) -> Vec<PipelineEvent> {
        let released = self.gate.set_ptt(pressed);
        if released {
            self.flush()
        } else {
            Vec::new()
        }
    }

    /// Feed one PCM16 frame through gate -> VAD -> ASR.
    pub fn push_frame(&mut self, frame: AudioFrame) -> Vec<PipelineEvent> {
        self.push_frame_with_input(frame).0
    }

    /// Like [`Self::push_frame`], also returning the frames released by the input
    /// gate (used by realtime bridges to forward gated audio to a provider).
    pub fn push_frame_with_input(
        &mut self,
        frame: AudioFrame,
    ) -> (Vec<PipelineEvent>, Vec<AudioFrame>) {
        let mut out = Vec::new();
        if frame.sample_rate_hz != self.cfg.sample_rate_hz {
            out.push(PipelineEvent::Error {
                stage: PipelineStage::Vad,
                message: format!(
                    "frame rate {} does not match pipeline rate {}",
                    frame.sample_rate_hz, self.cfg.sample_rate_hz
                ),
            });
            return (out, Vec::new());
        }
        let gated = self.gate.process(frame);
        for frame in &gated.frames {
            self.process_gated_frame(frame, &mut out);
        }
        if gated.utterance_end {
            out.extend(self.flush());
        }
        (out, gated.frames)
    }

    fn process_gated_frame(&mut self, frame: &AudioFrame, out: &mut Vec<PipelineEvent>) {
        let events = self.segmenter.feed(frame);
        for event in events {
            self.handle_segment_event(event, out);
        }
    }

    fn handle_segment_event(&mut self, event: SegmentEvent, out: &mut Vec<PipelineEvent>) {
        match event {
            SegmentEvent::SpeechStarted {
                id,
                started_at_ms,
                pre_roll,
            } => {
                self.active_utterance = Some(id);
                out.push(PipelineEvent::SpeechStarted {
                    utterance_id: id,
                    started_at_ms,
                });
                let utterance = AsrUtterance {
                    id,
                    started_at_ms,
                    sample_rate_hz: self.cfg.sample_rate_hz,
                };
                if let Err(error) = self.asr.start_utterance(&utterance) {
                    out.push(PipelineEvent::Error {
                        stage: PipelineStage::Asr,
                        message: error.to_string(),
                    });
                    self.segmenter.cancel();
                    self.active_utterance = None;
                    return;
                }
                if !pre_roll.is_empty() {
                    self.feed_asr(&pre_roll, out);
                }
            }
            SegmentEvent::SpeechChunk { id, samples } => {
                if self.active_utterance == Some(id) {
                    self.feed_asr(&samples, out);
                }
            }
            SegmentEvent::SpeechEnded {
                id,
                duration_ms,
                truncated,
                discarded,
            } => {
                if self.active_utterance != Some(id) {
                    return;
                }
                self.active_utterance = None;
                if discarded {
                    self.asr.cancel();
                    out.push(PipelineEvent::SpeechDiscarded {
                        utterance_id: id,
                        audio_ms: duration_ms,
                    });
                    return;
                }
                out.push(PipelineEvent::SpeechEnded {
                    utterance_id: id,
                    audio_ms: duration_ms,
                    truncated,
                });
                match self.asr.finish(truncated) {
                    Ok(events) => {
                        for event in events {
                            push_transcript(&self.cfg, event, out);
                        }
                    }
                    Err(error) => out.push(PipelineEvent::Error {
                        stage: PipelineStage::Asr,
                        message: error.to_string(),
                    }),
                }
            }
        }
    }

    fn feed_asr(&mut self, samples: &[i16], out: &mut Vec<PipelineEvent>) {
        match self.asr.feed(samples) {
            Ok(events) => {
                for event in events {
                    push_transcript(&self.cfg, event, out);
                }
            }
            Err(error) => out.push(PipelineEvent::Error {
                stage: PipelineStage::Asr,
                message: error.to_string(),
            }),
        }
    }

    /// End any active utterance (PTT release, wake window close, end of stream).
    pub fn flush(&mut self) -> Vec<PipelineEvent> {
        let mut out = Vec::new();
        for event in self.segmenter.flush() {
            self.handle_segment_event(event, &mut out);
        }
        out
    }

    /// Drop the active utterance without emitting a final transcript (barge-in/mute).
    pub fn cancel(&mut self) {
        self.segmenter.cancel();
        self.asr.cancel();
        self.gate.reset();
        self.active_utterance = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asr::{FakeStreamingAsr, FakeUtteranceScript};
    use crate::gating::{GateConfig, ScriptedWakeDetector};

    fn loud(seq: u64) -> AudioFrame {
        AudioFrame::new(seq, seq * 20, 24_000, vec![10_000; 480]).unwrap()
    }

    fn quiet(seq: u64) -> AudioFrame {
        AudioFrame::new(seq, seq * 20, 24_000, vec![0; 480]).unwrap()
    }

    #[test]
    fn speech_frames_produce_partials_and_final() {
        let asr = FakeStreamingAsr::with_scripts([
            FakeUtteranceScript::new("hello there").with_partials(["hel", "hello"])
        ]);
        let gate =
            InputGate::new(GatingMode::Continuous, false, GateConfig::default(), None).unwrap();
        let mut pipeline = VoicePipeline::new(PipelineConfig::default(), Box::new(asr), gate);
        let mut events = Vec::new();
        for seq in 0..2 {
            events.extend(pipeline.push_frame(quiet(seq)));
        }
        for seq in 2..5 {
            events.extend(pipeline.push_frame(loud(seq)));
        }
        for seq in 5..8 {
            events.extend(pipeline.push_frame(quiet(seq)));
        }
        assert!(events.iter().any(|e| matches!(
            e,
            PipelineEvent::SpeechStarted {
                utterance_id: 1,
                ..
            }
        )));
        assert!(events.iter().any(|e| matches!(
            e,
            PipelineEvent::TranscriptPartial { text, .. } if text == "hello"
        )));
        assert!(events.iter().any(|e| matches!(
            e,
            PipelineEvent::TranscriptFinal {
                utterance_id: 1,
                text,
                truncated: false,
                ..
            } if text == "hello there"
        )));
        assert!(pipeline.active_utterance_id().is_none());
    }

    #[test]
    fn wake_gating_emits_pre_roll_and_flushes_on_window_close() {
        let asr = FakeStreamingAsr::with_scripts([FakeUtteranceScript::new("wake words")]);
        let gate = InputGate::new(
            GatingMode::Wake,
            false,
            GateConfig {
                wake_pre_roll_ms: 100,
                wake_window_ms: 60,
            },
            Some(Box::new(ScriptedWakeDetector::new(Some(3)))),
        )
        .unwrap();
        let cfg = PipelineConfig {
            segment: SegmentConfig {
                min_speech_ms: 40,
                ..SegmentConfig::default()
            },
            ..PipelineConfig::default()
        };
        let mut pipeline = VoicePipeline::new(cfg, Box::new(asr), gate);
        let mut events = Vec::new();
        for seq in 0..3 {
            assert!(pipeline.push_frame(quiet(seq)).is_empty());
        }
        for seq in 3..8 {
            events.extend(pipeline.push_frame(loud(seq)));
        }
        // Window closes at seq 6 (end 140 >= 120+60? trigger at 60..80, until 140; seq6 ends 140).
        assert!(events.iter().any(|e| matches!(
            e,
            PipelineEvent::TranscriptFinal { text, .. } if text == "wake words"
        )));
    }

    #[test]
    fn cancel_drops_active_utterance_without_final() {
        let asr = FakeStreamingAsr::with_scripts([FakeUtteranceScript::new("never")]);
        let gate =
            InputGate::new(GatingMode::Continuous, false, GateConfig::default(), None).unwrap();
        let mut pipeline = VoicePipeline::new(PipelineConfig::default(), Box::new(asr), gate);
        let mut events = Vec::new();
        for seq in 0..3 {
            events.extend(pipeline.push_frame(loud(seq)));
        }
        assert!(pipeline.is_speaking());
        pipeline.cancel();
        assert!(!pipeline.is_speaking());
        assert!(!events
            .iter()
            .any(|e| matches!(e, PipelineEvent::TranscriptFinal { .. })));
    }
}
