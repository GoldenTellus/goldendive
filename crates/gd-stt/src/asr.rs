//! Streaming ASR contracts, partial/final transcript events and deterministic fakes.
//!
//! The pipeline only depends on [`StreamingAsr`]; real local models
//! (SenseVoice/Qwen3-ASR/Whisper) and cloud adapters can implement it later. A
//! [`BatchSttAsr`] adapter bridges the existing offline [`Stt`] trait into the
//! streaming pipeline.

use std::collections::VecDeque;
use std::fmt;

use crate::pcm::duration_ms;
use crate::Stt;

/// Error returned by a streaming ASR implementation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AsrError {
    NotStarted,
    AlreadyActive,
    TooLarge,
    Backend(String),
}

impl fmt::Display for AsrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotStarted => write!(f, "no active utterance"),
            Self::AlreadyActive => write!(f, "utterance already active"),
            Self::TooLarge => write!(f, "asr input exceeds bound"),
            Self::Backend(message) => write!(f, "asr backend error: {message}"),
        }
    }
}

impl std::error::Error for AsrError {}

/// Metadata for one utterance handed to the ASR backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AsrUtterance {
    pub id: u64,
    pub started_at_ms: u64,
    pub sample_rate_hz: u32,
}

/// Normalized transcript events (partial text is cumulative for the utterance).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TranscriptEvent {
    Partial {
        utterance_id: u64,
        text: String,
    },
    Final {
        utterance_id: u64,
        text: String,
        audio_ms: u64,
        truncated: bool,
    },
    Error {
        utterance_id: Option<u64>,
        message: String,
    },
}

/// Streaming recognizer contract: start -> feed chunks -> finish/cancel.
pub trait StreamingAsr: Send {
    fn start_utterance(&mut self, utterance: &AsrUtterance) -> Result<(), AsrError>;
    fn feed(&mut self, samples: &[i16]) -> Result<Vec<TranscriptEvent>, AsrError>;
    fn finish(&mut self, truncated: bool) -> Result<Vec<TranscriptEvent>, AsrError>;
    fn cancel(&mut self);
    fn is_active(&self) -> bool;
}

/// Wraps a batch [`Stt`] implementation as a streaming ASR (final transcript only).
pub struct BatchSttAsr<S: Stt> {
    stt: S,
    max_samples: usize,
    active: Option<BatchState>,
}

struct BatchState {
    id: u64,
    sample_rate_hz: u32,
    samples: Vec<i16>,
}

impl<S: Stt> BatchSttAsr<S> {
    pub const DEFAULT_MAX_SAMPLES: usize = 24_000 * 120;

    pub fn new(stt: S) -> Self {
        Self {
            stt,
            max_samples: Self::DEFAULT_MAX_SAMPLES,
            active: None,
        }
    }

    pub fn with_max_samples(mut self, max_samples: usize) -> Self {
        self.max_samples = max_samples;
        self
    }

    pub fn stt(&self) -> &S {
        &self.stt
    }
}

impl<S: Stt> StreamingAsr for BatchSttAsr<S> {
    fn start_utterance(&mut self, utterance: &AsrUtterance) -> Result<(), AsrError> {
        if self.active.is_some() {
            return Err(AsrError::AlreadyActive);
        }
        if utterance.sample_rate_hz == 0 {
            return Err(AsrError::Backend("invalid sample rate".into()));
        }
        self.active = Some(BatchState {
            id: utterance.id,
            sample_rate_hz: utterance.sample_rate_hz,
            samples: Vec::new(),
        });
        Ok(())
    }

    fn feed(&mut self, samples: &[i16]) -> Result<Vec<TranscriptEvent>, AsrError> {
        let state = self.active.as_mut().ok_or(AsrError::NotStarted)?;
        if state.samples.len().saturating_add(samples.len()) > self.max_samples {
            return Err(AsrError::TooLarge);
        }
        state.samples.extend_from_slice(samples);
        Ok(Vec::new())
    }

    fn finish(&mut self, truncated: bool) -> Result<Vec<TranscriptEvent>, AsrError> {
        let state = self.active.take().ok_or(AsrError::NotStarted)?;
        let text = self
            .stt
            .transcribe(&state.samples, state.sample_rate_hz)
            .map_err(AsrError::Backend)?;
        let audio_ms = duration_ms(&state.samples, state.sample_rate_hz);
        Ok(vec![TranscriptEvent::Final {
            utterance_id: state.id,
            text,
            audio_ms,
            truncated,
        }])
    }

    fn cancel(&mut self) {
        self.active = None;
    }

    fn is_active(&self) -> bool {
        self.active.is_some()
    }
}

/// Scripted utterance for [`FakeStreamingAsr`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeUtteranceScript {
    pub partials: Vec<String>,
    pub final_text: String,
    pub finish_error: Option<String>,
}

impl FakeUtteranceScript {
    pub fn new(final_text: impl Into<String>) -> Self {
        Self {
            partials: Vec::new(),
            final_text: final_text.into(),
            finish_error: None,
        }
    }

    pub fn with_partials(mut self, partials: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.partials = partials.into_iter().map(Into::into).collect();
        self
    }

    pub fn failing(final_text: impl Into<String>, error: impl Into<String>) -> Self {
        Self {
            partials: Vec::new(),
            final_text: final_text.into(),
            finish_error: Some(error.into()),
        }
    }
}

struct FakeActive {
    id: u64,
    sample_rate_hz: u32,
    total_samples: u64,
    script: FakeUtteranceScript,
    next_partial: usize,
}

/// Deterministic streaming ASR driven by per-utterance scripts.
///
/// Each `feed` call emits at most one scripted cumulative partial; `finish`
/// emits any remaining partials followed by the final transcript. Script errors
/// are surfaced at `finish` so callers exercise pipeline error paths.
pub struct FakeStreamingAsr {
    scripts: VecDeque<FakeUtteranceScript>,
    active: Option<FakeActive>,
    canceled: Vec<u64>,
    started: Vec<u64>,
}

impl Default for FakeStreamingAsr {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeStreamingAsr {
    pub fn new() -> Self {
        Self {
            scripts: VecDeque::new(),
            active: None,
            canceled: Vec::new(),
            started: Vec::new(),
        }
    }

    pub fn with_scripts(scripts: impl IntoIterator<Item = FakeUtteranceScript>) -> Self {
        Self {
            scripts: scripts.into_iter().collect(),
            ..Self::new()
        }
    }

    pub fn push_script(&mut self, script: FakeUtteranceScript) {
        self.scripts.push_back(script);
    }

    pub fn push_final(&mut self, final_text: impl Into<String>) {
        self.push_script(FakeUtteranceScript::new(final_text));
    }

    pub fn remaining_scripts(&self) -> usize {
        self.scripts.len()
    }

    pub fn canceled_ids(&self) -> &[u64] {
        &self.canceled
    }

    pub fn started_ids(&self) -> &[u64] {
        &self.started
    }
}

fn next_partial_event(active: &mut FakeActive) -> Option<TranscriptEvent> {
    if active.next_partial >= active.script.partials.len() {
        return None;
    }
    let text = active.script.partials[active.next_partial].clone();
    active.next_partial += 1;
    Some(TranscriptEvent::Partial {
        utterance_id: active.id,
        text,
    })
}

impl StreamingAsr for FakeStreamingAsr {
    fn start_utterance(&mut self, utterance: &AsrUtterance) -> Result<(), AsrError> {
        if self.active.is_some() {
            return Err(AsrError::AlreadyActive);
        }
        if utterance.sample_rate_hz == 0 {
            return Err(AsrError::Backend("invalid sample rate".into()));
        }
        self.started.push(utterance.id);
        let script = self
            .scripts
            .pop_front()
            .unwrap_or_else(|| FakeUtteranceScript::new(format!("utterance-{}", utterance.id)));
        self.active = Some(FakeActive {
            id: utterance.id,
            sample_rate_hz: utterance.sample_rate_hz,
            total_samples: 0,
            script,
            next_partial: 0,
        });
        Ok(())
    }

    fn feed(&mut self, samples: &[i16]) -> Result<Vec<TranscriptEvent>, AsrError> {
        let active = self.active.as_mut().ok_or(AsrError::NotStarted)?;
        active.total_samples = active.total_samples.saturating_add(samples.len() as u64);
        Ok(next_partial_event(active).into_iter().collect())
    }

    fn finish(&mut self, truncated: bool) -> Result<Vec<TranscriptEvent>, AsrError> {
        let mut active = self.active.take().ok_or(AsrError::NotStarted)?;
        if let Some(error) = active.script.finish_error.clone() {
            return Err(AsrError::Backend(error));
        }
        let mut events: Vec<TranscriptEvent> = Vec::new();
        while let Some(event) = next_partial_event(&mut active) {
            events.push(event);
        }
        let audio_ms = if active.sample_rate_hz == 0 {
            0
        } else {
            (active.total_samples * 1000) / u64::from(active.sample_rate_hz)
        };
        events.push(TranscriptEvent::Final {
            utterance_id: active.id,
            text: active.script.final_text,
            audio_ms,
            truncated,
        });
        Ok(events)
    }

    fn cancel(&mut self) {
        if let Some(active) = self.active.take() {
            self.canceled.push(active.id);
        }
    }

    fn is_active(&self) -> bool {
        self.active.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pcm::TARGET_RATE_HZ;

    struct UpperStt;

    impl Stt for UpperStt {
        fn transcribe(&self, samples: &[i16], sample_rate_hz: u32) -> Result<String, String> {
            if samples.is_empty() {
                return Err("empty".into());
            }
            Ok(format!("{}@{sample_rate_hz}", samples.len()))
        }
    }

    #[test]
    fn fake_asr_streams_partials_and_final_with_error_path() {
        let mut asr = FakeStreamingAsr::with_scripts([
            FakeUtteranceScript::new("hello world").with_partials(["hel", "hello"]),
            FakeUtteranceScript::failing("x", "decode failed"),
        ]);
        let meta = AsrUtterance {
            id: 7,
            started_at_ms: 100,
            sample_rate_hz: TARGET_RATE_HZ,
        };
        asr.start_utterance(&meta).unwrap();
        let first = asr.feed(&[0i16; 480]).unwrap();
        assert_eq!(
            first,
            vec![TranscriptEvent::Partial {
                utterance_id: 7,
                text: "hel".into()
            }]
        );
        let second = asr.feed(&[0i16; 480]).unwrap();
        assert_eq!(
            second,
            vec![TranscriptEvent::Partial {
                utterance_id: 7,
                text: "hello".into()
            }]
        );
        let done = asr.finish(false).unwrap();
        assert_eq!(
            done,
            vec![TranscriptEvent::Final {
                utterance_id: 7,
                text: "hello world".into(),
                audio_ms: 40,
                truncated: false
            }]
        );
        assert!(!asr.is_active());
        asr.start_utterance(&AsrUtterance { id: 8, ..meta })
            .unwrap();
        assert!(asr.finish(false).is_err());
        assert_eq!(asr.started_ids(), &[7, 8]);
    }

    #[test]
    fn batch_adapter_uses_offline_stt_and_bounds_input() {
        let mut asr = BatchSttAsr::new(UpperStt).with_max_samples(1000);
        let meta = AsrUtterance {
            id: 1,
            started_at_ms: 0,
            sample_rate_hz: TARGET_RATE_HZ,
        };
        asr.start_utterance(&meta).unwrap();
        assert!(asr.feed(&[0i16; 600]).unwrap().is_empty());
        assert!(matches!(asr.feed(&[0i16; 600]), Err(AsrError::TooLarge)));
        let out = asr.finish(true).unwrap();
        let mut total = 0;
        // feed failed before appending the second chunk.
        if let [TranscriptEvent::Final {
            text,
            audio_ms,
            truncated,
            ..
        }] = out.as_slice()
        {
            assert_eq!(text, "600@24000");
            assert_eq!(*audio_ms, 25);
            assert!(*truncated);
            total += 1;
        }
        assert_eq!(total, 1);
        assert!(matches!(asr.finish(false), Err(AsrError::NotStarted)));
    }

    #[test]
    fn cancel_discards_active_utterance() {
        let mut asr = FakeStreamingAsr::new();
        let meta = AsrUtterance {
            id: 9,
            started_at_ms: 0,
            sample_rate_hz: TARGET_RATE_HZ,
        };
        asr.start_utterance(&meta).unwrap();
        asr.cancel();
        assert_eq!(asr.canceled_ids(), &[9]);
        assert!(!asr.is_active());
    }
}
