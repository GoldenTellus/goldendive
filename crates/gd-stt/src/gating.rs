//! Input gating hooks: continuous voice (primary), optional push-to-talk, and wake.
//!
//! Scope rules:
//! - Continuous realtime voice is the primary path.
//! - Push-to-talk is optional and only valid outside realtime/Skydive modes; enabling
//!   realtime retires PTT (`GateError::PttRetiredInRealtime`) so both never share a key.
//! - Wake keeps a bounded pre-roll (default 500 ms) and closes after a short window
//!   (default 5 s) when no further wake signal arrives. Wake detection itself is a
//!   trait hook (non-fixed wake word).

use std::collections::VecDeque;
use std::fmt;

use crate::capture::AudioFrame;

/// Default pre-roll retained before a wake trigger.
pub const WAKE_PRE_ROLL_MS: u32 = 500;
/// Default wake collection window (scope: 5 s collapse).
pub const WAKE_WINDOW_MS: u64 = 5_000;

/// Gating mode selected by the voice UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatingMode {
    Continuous,
    PushToTalk,
    Wake,
}

impl GatingMode {
    pub fn id(self) -> &'static str {
        match self {
            Self::Continuous => "continuous",
            Self::PushToTalk => "ptt",
            Self::Wake => "wake",
        }
    }
}

/// Gating configuration errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GateError {
    PttRetiredInRealtime,
    MissingWakeDetector,
}

impl fmt::Display for GateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PttRetiredInRealtime => write!(
                f,
                "push-to-talk is retired while a realtime voice session is active"
            ),
            Self::MissingWakeDetector => write!(f, "wake gating requires a wake detector"),
        }
    }
}

impl std::error::Error for GateError {}

/// Resolve the effective gating mode for the current session type.
pub fn effective_mode(mode: GatingMode, realtime: bool) -> Result<GatingMode, GateError> {
    if realtime && mode == GatingMode::PushToTalk {
        return Err(GateError::PttRetiredInRealtime);
    }
    Ok(mode)
}

/// Wake detection hook (non-fixed wake word / local detector).
pub trait WakeDetector: Send {
    fn detect(&mut self, frame: &AudioFrame) -> bool;
    fn reset(&mut self) {}
}

/// Deterministic scripted wake detector: triggers once when `seq >= trigger_at_seq`.
#[derive(Debug, Default, Clone)]
pub struct ScriptedWakeDetector {
    pub trigger_at_seq: Option<u64>,
    pub triggered: bool,
}

impl ScriptedWakeDetector {
    pub fn new(trigger_at_seq: Option<u64>) -> Self {
        Self {
            trigger_at_seq,
            triggered: false,
        }
    }
}

impl WakeDetector for ScriptedWakeDetector {
    fn detect(&mut self, frame: &AudioFrame) -> bool {
        if !self.triggered && self.trigger_at_seq.is_some_and(|seq| frame.seq >= seq) {
            self.triggered = true;
            self.trigger_at_seq = None;
            return true;
        }
        false
    }

    fn reset(&mut self) {
        self.triggered = false;
    }
}

/// Energy-based wake hook: triggers after `frames_needed` consecutive loud frames.
#[derive(Debug, Clone)]
pub struct EnergyWakeDetector {
    threshold: f32,
    frames_needed: u32,
    count: u32,
    triggered: bool,
}

impl EnergyWakeDetector {
    pub fn new(threshold: f32, frames_needed: u32) -> Self {
        Self {
            threshold: threshold.clamp(0.0, 1.0),
            frames_needed: frames_needed.max(1),
            count: 0,
            triggered: false,
        }
    }
}

impl WakeDetector for EnergyWakeDetector {
    fn detect(&mut self, frame: &AudioFrame) -> bool {
        if self.triggered {
            return false;
        }
        if frame.rms_normalized() >= self.threshold {
            self.count = self.count.saturating_add(1);
            if self.count >= self.frames_needed {
                self.triggered = true;
                self.count = 0;
                return true;
            }
        } else {
            self.count = 0;
        }
        false
    }

    fn reset(&mut self) {
        self.triggered = false;
        self.count = 0;
    }
}

/// Wake/window timing configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GateConfig {
    pub wake_pre_roll_ms: u32,
    pub wake_window_ms: u64,
}

impl Default for GateConfig {
    fn default() -> Self {
        Self {
            wake_pre_roll_ms: WAKE_PRE_ROLL_MS,
            wake_window_ms: WAKE_WINDOW_MS,
        }
    }
}

/// Frames released to the pipeline plus an optional end-of-utterance flush hint.
#[derive(Debug, Clone, PartialEq)]
pub struct GateOutput {
    pub frames: Vec<AudioFrame>,
    pub utterance_end: bool,
}

impl GateOutput {
    fn empty() -> Self {
        Self {
            frames: Vec::new(),
            utterance_end: false,
        }
    }
    fn frame(frame: AudioFrame) -> Self {
        Self {
            frames: vec![frame],
            utterance_end: false,
        }
    }
}

/// Stateful input gate combining continuous/PTT/wake policies.
pub struct InputGate {
    mode: GatingMode,
    realtime: bool,
    ptt_retired: bool,
    ptt_pressed: bool,
    cfg: GateConfig,
    wake: Option<Box<dyn WakeDetector>>,
    wake_ring: VecDeque<AudioFrame>,
    wake_ring_ms: u64,
    awake_until_ms: Option<u64>,
}

impl InputGate {
    pub fn new(
        mode: GatingMode,
        realtime: bool,
        cfg: GateConfig,
        wake_detector: Option<Box<dyn WakeDetector>>,
    ) -> Result<Self, GateError> {
        let mode = effective_mode(mode, realtime)?;
        if mode == GatingMode::Wake && wake_detector.is_none() {
            return Err(GateError::MissingWakeDetector);
        }
        Ok(Self {
            mode,
            realtime,
            ptt_retired: false,
            ptt_pressed: false,
            cfg,
            wake: wake_detector,
            wake_ring: VecDeque::new(),
            wake_ring_ms: 0,
            awake_until_ms: None,
        })
    }

    pub fn mode(&self) -> GatingMode {
        self.mode
    }

    pub fn is_realtime(&self) -> bool {
        self.realtime
    }

    pub fn ptt_retired(&self) -> bool {
        self.ptt_retired
    }

    pub fn ptt_pressed(&self) -> bool {
        self.ptt_pressed
    }

    pub fn is_awake(&self) -> bool {
        self.awake_until_ms.is_some()
    }

    /// Update the realtime flag. If PTT was active it is retired to continuous
    /// gating and `Err(PttRetiredInRealtime)` is returned so UI can update keys.
    pub fn set_realtime(&mut self, realtime: bool) -> Result<GatingMode, GateError> {
        if realtime && self.mode == GatingMode::PushToTalk {
            self.mode = GatingMode::Continuous;
            self.ptt_pressed = false;
            self.ptt_retired = true;
            self.realtime = true;
            return Err(GateError::PttRetiredInRealtime);
        }
        self.realtime = realtime;
        Ok(self.mode)
    }

    /// Press/release PTT. Returns `true` only on the release edge (caller should flush).
    pub fn set_ptt(&mut self, pressed: bool) -> bool {
        if self.mode != GatingMode::PushToTalk || self.realtime {
            self.ptt_pressed = false;
            return false;
        }
        let was_pressed = self.ptt_pressed;
        self.ptt_pressed = pressed;
        was_pressed && !pressed
    }

    /// Process one frame and return what should be forwarded downstream.
    pub fn process(&mut self, frame: AudioFrame) -> GateOutput {
        match self.mode {
            GatingMode::Continuous => GateOutput::frame(frame),
            GatingMode::PushToTalk => {
                if self.ptt_pressed && !self.realtime {
                    GateOutput::frame(frame)
                } else {
                    GateOutput::empty()
                }
            }
            GatingMode::Wake => self.process_wake(frame),
        }
    }

    fn process_wake(&mut self, frame: AudioFrame) -> GateOutput {
        let duration_ms = frame.duration_ms().max(1);
        let end_ms = frame.timestamp_ms.saturating_add(duration_ms);
        if self.awake_until_ms.is_some() {
            if let Some(detector) = self.wake.as_mut() {
                if detector.detect(&frame) {
                    self.awake_until_ms = Some(end_ms.saturating_add(self.cfg.wake_window_ms));
                }
            }
            let expires = self.awake_until_ms.is_some_and(|u| end_ms >= u);
            let frames = vec![frame];
            if expires {
                self.awake_until_ms = None;
                if let Some(detector) = self.wake.as_mut() {
                    detector.reset();
                }
                self.wake_ring.clear();
                self.wake_ring_ms = 0;
                return GateOutput {
                    frames,
                    utterance_end: true,
                };
            }
            return GateOutput {
                frames,
                utterance_end: false,
            };
        }

        // Not awake: keep a bounded pre-roll and consult the detector.
        if self.cfg.wake_pre_roll_ms == 0 {
            let detected = self
                .wake
                .as_mut()
                .is_some_and(|detector| detector.detect(&frame));
            if detected {
                self.awake_until_ms = Some(end_ms.saturating_add(self.cfg.wake_window_ms));
                return GateOutput::frame(frame);
            }
            return GateOutput::empty();
        }
        self.wake_ring.push_back(frame.clone());
        self.wake_ring_ms = self.wake_ring_ms.saturating_add(duration_ms);
        while self.wake_ring_ms > u64::from(self.cfg.wake_pre_roll_ms) && self.wake_ring.len() > 1 {
            if let Some(removed) = self.wake_ring.pop_front() {
                self.wake_ring_ms = self
                    .wake_ring_ms
                    .saturating_sub(removed.duration_ms().max(1));
            }
        }
        let detected = self
            .wake
            .as_mut()
            .is_some_and(|detector| detector.detect(&frame));
        if detected {
            self.awake_until_ms = Some(end_ms.saturating_add(self.cfg.wake_window_ms));
            let frames: Vec<AudioFrame> = self.wake_ring.drain(..).collect();
            self.wake_ring_ms = 0;
            return GateOutput {
                frames,
                utterance_end: false,
            };
        }
        GateOutput::empty()
    }

    /// Drop buffered pre-roll, active wake window and PTT state.
    pub fn reset(&mut self) {
        self.ptt_pressed = false;
        self.wake_ring.clear();
        self.wake_ring_ms = 0;
        self.awake_until_ms = None;
        if let Some(detector) = self.wake.as_mut() {
            detector.reset();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(seq: u64, samples: &[i16]) -> AudioFrame {
        AudioFrame::new(seq, seq * 20, 24_000, samples.to_vec()).unwrap()
    }

    fn pcm_frame(seq: u64, amplitude: i16) -> AudioFrame {
        AudioFrame::new(seq, seq * 20, 24_000, vec![amplitude; 480]).unwrap()
    }

    #[test]
    fn wake_defaults_match_500ms_pre_roll_and_5s_window() {
        assert_eq!(WAKE_PRE_ROLL_MS, 500);
        assert_eq!(WAKE_WINDOW_MS, 5_000);
        let cfg = GateConfig::default();
        assert_eq!(cfg.wake_pre_roll_ms, 500);
        assert_eq!(cfg.wake_window_ms, 5_000);
    }

    #[test]
    fn ptt_retired_in_realtime_and_edge_flush() {
        assert_eq!(
            effective_mode(GatingMode::PushToTalk, true),
            Err(GateError::PttRetiredInRealtime)
        );
        assert_eq!(
            effective_mode(GatingMode::Continuous, true),
            Ok(GatingMode::Continuous)
        );
        assert!(matches!(
            InputGate::new(GatingMode::PushToTalk, true, GateConfig::default(), None),
            Err(GateError::PttRetiredInRealtime)
        ));

        let mut gate =
            InputGate::new(GatingMode::PushToTalk, false, GateConfig::default(), None).unwrap();
        assert!(gate.process(frame(0, &[1, 2])).frames.is_empty());
        assert!(!gate.set_ptt(true));
        assert_eq!(gate.process(frame(1, &[1, 2])).frames.len(), 1);
        assert!(gate.set_ptt(false));
        assert!(!gate.set_ptt(false));
        assert!(gate.process(frame(2, &[1, 2])).frames.is_empty());

        // Switching into realtime retires PTT to continuous.
        let err = gate.set_realtime(true).unwrap_err();
        assert_eq!(err, GateError::PttRetiredInRealtime);
        assert_eq!(gate.mode(), GatingMode::Continuous);
        assert!(gate.ptt_retired());
        assert_eq!(gate.process(frame(3, &[1, 2])).frames.len(), 1);
    }

    #[test]
    fn wake_emits_pre_roll_and_closes_window() {
        assert!(matches!(
            InputGate::new(GatingMode::Wake, false, GateConfig::default(), None),
            Err(GateError::MissingWakeDetector)
        ));
        let cfg = GateConfig {
            wake_pre_roll_ms: 100,
            wake_window_ms: 60,
        };
        let mut gate = InputGate::new(
            GatingMode::Wake,
            false,
            cfg,
            Some(Box::new(ScriptedWakeDetector::new(Some(5)))),
        )
        .unwrap();
        for seq in 0..5 {
            assert!(gate.process(pcm_frame(seq, 0)).frames.is_empty());
        }
        let out = gate.process(pcm_frame(5, 100));
        assert_eq!(out.frames.len(), 5); // 100 ms pre-roll window including trigger
        assert!(!out.utterance_end);
        assert!(gate.is_awake());
        // Wake window: trigger frame ends at 120 ms, window closes at 180 ms.
        for seq in 6..8 {
            let out = gate.process(pcm_frame(seq, 100));
            assert_eq!(out.frames.len(), 1);
            assert!(!out.utterance_end);
        }
        let close = gate.process(pcm_frame(8, 100));
        assert_eq!(close.frames.len(), 1);
        assert!(close.utterance_end);
        assert!(!gate.is_awake());
    }

    #[test]
    fn continuous_passes_every_frame() {
        let mut gate =
            InputGate::new(GatingMode::Continuous, true, GateConfig::default(), None).unwrap();
        assert_eq!(gate.process(frame(0, &[0])).frames.len(), 1);
        assert_eq!(gate.mode(), GatingMode::Continuous);
    }
}
