//! Voice session runner: helper audio/TTS -> local pipeline -> `VoiceBridge` ->
//! `gd-agent`/`gd-core` dispatch.
//!
//! Flow (also documented in [`HelperAudioCapture`]/[`HelperTts`]):
//! 1. `start` calls `audio.capture.start` through the injected
//!    [`HelperJsonlCall`] (real `MacosHelperClient`/`UnixTransport` in
//!    production, a scripted fake JSONL backend in tests). Permission denial is
//!    surfaced as [`VoiceRunnerEvent::PermissionDenied`]; transport
//!    unavailability/timeouts enter degraded mode with fake-TTS fallback when
//!    [`VoiceRunnerConfig::allow_tts_fallback`] is enabled.
//! 2. `poll` pumps bounded `audio.capture.read` frames from
//!    [`HelperAudioCapture`] into the existing `VoiceBridge`/`VoicePipeline`
//!    (gate -> VAD -> streaming ASR). Final transcripts emit
//!    [`VoiceBridgeEvent::AgentTurn`] events and are queued for
//!    [`VoiceRunner::dispatch_pending_turns`], which runs `dispatch_voice_turn`
//!    against the caller's planner/executor (`gd-agent`/`gd-core`).
//! 3. `speak` routes through the helper system-TTS adapter (or fake TTS after
//!    fallback); `poll_audio_end`/`wait_for_audio_end` poll `audio.status` for
//!    the helper `audio_end_id`. Provider `AudioOut` PCM is sent to
//!    `audio.play` when helper playback is enabled.
//! 4. `barge_in`, `set_muted`, `cancel` and `stop` map to the helper
//!    `audio.barge_in` / `audio.mute` / `audio.capture.*` / `tts.stop` ops and
//!    emit bridge cancellation/stop events. `reconnect` retries helper capture
//!    after unavailability or permission recovery; provider reconnect events
//!    are forwarded through `on_provider_event` and never replay audio.

use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use gd_agent::{Planner, SessionConfig};
use gd_core::Executor;
use gd_stt::{
    poll_speech_audio_end, AudioCapture, AudioError, FakeTts, GatingMode, HelperAudioCapture,
    HelperAudioPlayback, HelperCaptureConfig, HelperJsonlCall, HelperTts, PlaybackEnd,
    PlaybackStopReason, SharedHelperJsonl, SpeechEndKind, TtsEngine, TtsError, TtsOutput,
    TtsRequest, VoicePipeline, MAX_HELPER_CAPTURE_FRAMES,
};

use crate::agent_bridge::{
    dispatch_voice_turn, VoiceAgentOutcome, VoiceEventSink, VoiceTurn, VoiceTurnRouter,
};
use crate::realtime::{InterruptReason, RealtimeEvent};
use crate::voice::{VoiceBridge, VoiceBridgeConfig, VoiceBridgeEvent};

const MAX_TTS_POLLS: usize = 1024;

/// Runner configuration (capture bounds + bridge policy + fallback/playback switches).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceRunnerConfig {
    pub capture: HelperCaptureConfig,
    pub forward_audio_to_provider: bool,
    pub local_agent_turns: bool,
    pub provider_agent_turns: bool,
    pub tts_voice: Option<String>,
    pub allow_tts_fallback: bool,
    pub allow_helper_playback: bool,
    pub max_frames_per_poll: usize,
    pub max_tts_polls: usize,
}

impl Default for VoiceRunnerConfig {
    fn default() -> Self {
        Self {
            capture: HelperCaptureConfig::default(),
            forward_audio_to_provider: false,
            local_agent_turns: true,
            provider_agent_turns: true,
            tts_voice: None,
            allow_tts_fallback: true,
            allow_helper_playback: true,
            max_frames_per_poll: 32,
            max_tts_polls: 16,
        }
    }
}

/// Configuration errors for [`VoiceRunner`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoiceRunnerError {
    InvalidConfig(String),
}

impl fmt::Display for VoiceRunnerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(message) => write!(f, "invalid voice runner config: {message}"),
        }
    }
}

impl std::error::Error for VoiceRunnerError {}

/// Current runner lifecycle/backend state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceRunnerState {
    Idle,
    Running,
    /// Helper unavailable; fake TTS fallback may be active and capture is inactive.
    Degraded,
    PermissionDenied,
    Stopped,
    Failed,
}

/// Events emitted by [`VoiceRunner`] methods.
#[derive(Debug, Clone, PartialEq)]
pub enum VoiceRunnerEvent {
    Started,
    /// Helper unavailable/timeout; fake TTS fallback is active (or selected).
    Fallback {
        reason: AudioError,
    },
    PermissionDenied {
        error: AudioError,
    },
    /// TTS primary failed and the fallback engine produced speech.
    TtsFallback {
        reason: TtsError,
    },
    /// Structured TTS error (also mirrored as a `Bridge(Error)` event).
    TtsError {
        error: TtsError,
    },
    /// Terminal helper system-TTS status poll result for `audio_end_id`.
    TtsAudioEnded {
        utterance_id: Option<String>,
        audio_end_id: String,
        kind: SpeechEndKind,
    },
    PlaybackEnded {
        end: PlaybackEnd,
    },
    Bridge(VoiceBridgeEvent),
    AudioError {
        stage: &'static str,
        error: AudioError,
    },
    Reconnected {
        attempt: u32,
    },
    ReconnectFailed {
        attempt: u32,
        error: AudioError,
    },
    Muted {
        muted: bool,
    },
    BargeIn {
        reason: InterruptReason,
    },
    Stopped,
}

#[derive(Default)]
struct TtsRuntime {
    helper_available: AtomicBool,
    fallback_used: AtomicU32,
    pending_fallbacks: Mutex<Vec<TtsError>>,
    pending_errors: Mutex<Vec<TtsError>>,
    last_unavailable: Mutex<Option<TtsError>>,
}

impl TtsRuntime {
    fn new() -> Self {
        Self {
            helper_available: AtomicBool::new(true),
            fallback_used: AtomicU32::new(0),
            pending_fallbacks: Mutex::new(Vec::new()),
            pending_errors: Mutex::new(Vec::new()),
            last_unavailable: Mutex::new(None),
        }
    }

    fn set_available(&self, available: bool) {
        self.helper_available.store(available, Ordering::SeqCst);
    }

    fn is_available(&self) -> bool {
        self.helper_available.load(Ordering::SeqCst)
    }

    fn mark_unavailable(&self, error: TtsError) {
        self.helper_available.store(false, Ordering::SeqCst);
        *self
            .last_unavailable
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = Some(error);
    }

    fn last_unavailable(&self) -> Option<TtsError> {
        self.last_unavailable
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    fn record_fallback_use(&self) {
        self.fallback_used.fetch_add(1, Ordering::SeqCst);
    }

    fn push_fallback(&self, error: TtsError) {
        self.record_fallback_use();
        self.pending_fallbacks
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(error);
    }

    fn push_error(&self, error: TtsError) {
        self.pending_errors
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(error);
    }

    fn take_fallbacks(&self) -> Vec<TtsError> {
        std::mem::take(
            &mut *self
                .pending_fallbacks
                .lock()
                .unwrap_or_else(|poison| poison.into_inner()),
        )
    }

    fn take_errors(&self) -> Vec<TtsError> {
        std::mem::take(
            &mut *self
                .pending_errors
                .lock()
                .unwrap_or_else(|poison| poison.into_inner()),
        )
    }

    fn fallback_used(&self) -> u32 {
        self.fallback_used.load(Ordering::SeqCst)
    }
}

/// TTS engine wrapper: helper system TTS with optional degraded fake-TTS fallback.
struct RunnerTts<C: HelperJsonlCall> {
    helper: HelperTts<C>,
    fallback: Option<Box<dyn TtsEngine>>,
    allow_fallback: bool,
    runtime: Arc<TtsRuntime>,
}

impl<C: HelperJsonlCall> RunnerTts<C> {
    fn new(
        helper: HelperTts<C>,
        fallback: Option<Box<dyn TtsEngine>>,
        allow_fallback: bool,
        runtime: Arc<TtsRuntime>,
    ) -> Self {
        Self {
            helper,
            fallback,
            allow_fallback,
            runtime,
        }
    }

    fn synthesize_with_fallback(
        &mut self,
        request: &TtsRequest,
        reason: Option<TtsError>,
    ) -> Result<TtsOutput, TtsError> {
        if self.allow_fallback {
            if let Some(fallback) = self.fallback.as_mut() {
                if let Some(reason) = reason {
                    self.runtime.push_fallback(reason);
                } else {
                    self.runtime.record_fallback_use();
                }
                let result = fallback.synthesize(request);
                if let Err(error) = &result {
                    self.runtime.push_error(error.clone());
                }
                return result;
            }
        }
        let error = reason.unwrap_or_else(|| {
            self.runtime
                .last_unavailable()
                .unwrap_or_else(|| TtsError::Unavailable("helper tts unavailable".into()))
        });
        self.runtime.push_error(error.clone());
        Err(error)
    }
}

impl<C: HelperJsonlCall> TtsEngine for RunnerTts<C> {
    fn synthesize(&mut self, request: &TtsRequest) -> Result<TtsOutput, TtsError> {
        if self.runtime.is_available() {
            match self.helper.synthesize(request) {
                Ok(output) => return Ok(output),
                Err(error) => {
                    if self.allow_fallback && error.is_helper_unavailable() {
                        self.runtime.mark_unavailable(error.clone());
                        return self.synthesize_with_fallback(request, Some(error));
                    }
                    self.runtime.push_error(error.clone());
                    return Err(error);
                }
            }
        }
        self.synthesize_with_fallback(request, None)
    }

    fn interrupt(&mut self) {
        if self.runtime.is_available() {
            self.helper.interrupt();
            if let Some(error) = self.helper.take_last_error() {
                if self.allow_fallback && error.is_helper_unavailable() {
                    self.runtime.mark_unavailable(error);
                } else {
                    self.runtime.push_error(error);
                }
            }
        }
        if let Some(fallback) = self.fallback.as_mut() {
            fallback.interrupt();
        }
    }

    fn is_speaking(&self) -> bool {
        (self.runtime.is_available() && self.helper.is_speaking())
            || self
                .fallback
                .as_ref()
                .is_some_and(|fallback| fallback.is_speaking())
    }
}

#[derive(Debug, Clone)]
struct ExpectedSpeech {
    audio_end_id: String,
}

/// Voice session helper connecting helper audio/TTS to the live voice bridge and agent loop.
pub struct VoiceRunner<C: HelperJsonlCall> {
    config: VoiceRunnerConfig,
    shared: SharedHelperJsonl<C>,
    capture: HelperAudioCapture<SharedHelperJsonl<C>>,
    playback: HelperAudioPlayback<SharedHelperJsonl<C>>,
    bridge: VoiceBridge,
    runtime: Arc<TtsRuntime>,
    state: VoiceRunnerState,
    reconnect_attempts: u32,
    pending_turns: Vec<VoiceTurn>,
    pending_speech_end: Option<ExpectedSpeech>,
}

impl<C: HelperJsonlCall + 'static> VoiceRunner<C> {
    /// Create a runner with the deterministic [`FakeTts`] fallback engine.
    pub fn new(
        config: VoiceRunnerConfig,
        call: C,
        pipeline: VoicePipeline,
    ) -> Result<Self, VoiceRunnerError> {
        Self::with_fallback_tts(config, call, pipeline, Box::new(FakeTts::new()))
    }

    /// Create a runner with an explicit fallback TTS engine.
    pub fn with_fallback_tts(
        config: VoiceRunnerConfig,
        call: C,
        pipeline: VoicePipeline,
        fallback_tts: Box<dyn TtsEngine>,
    ) -> Result<Self, VoiceRunnerError> {
        config
            .capture
            .validate()
            .map_err(|error| VoiceRunnerError::InvalidConfig(error.to_string()))?;
        if config.max_frames_per_poll == 0 || config.max_frames_per_poll > MAX_HELPER_CAPTURE_FRAMES
        {
            return Err(VoiceRunnerError::InvalidConfig(format!(
                "max_frames_per_poll must be between 1 and {MAX_HELPER_CAPTURE_FRAMES}"
            )));
        }
        if config.max_tts_polls == 0 || config.max_tts_polls > MAX_TTS_POLLS {
            return Err(VoiceRunnerError::InvalidConfig(format!(
                "max_tts_polls must be between 1 and {MAX_TTS_POLLS}"
            )));
        }
        if pipeline.config().sample_rate_hz != config.capture.sample_rate_hz {
            return Err(VoiceRunnerError::InvalidConfig(format!(
                "pipeline sample rate {} does not match capture rate {}",
                pipeline.config().sample_rate_hz,
                config.capture.sample_rate_hz
            )));
        }
        let shared = SharedHelperJsonl::new(call);
        let capture = HelperAudioCapture::new(shared.clone(), config.capture);
        let playback = HelperAudioPlayback::new(shared.clone());
        let runtime = Arc::new(TtsRuntime::new());
        let helper_tts = HelperTts::new(shared.clone());
        let fallback = if config.allow_tts_fallback {
            Some(fallback_tts)
        } else {
            None
        };
        let runner_tts = RunnerTts::new(
            helper_tts,
            fallback,
            config.allow_tts_fallback,
            Arc::clone(&runtime),
        );
        let bridge_config = VoiceBridgeConfig {
            sample_rate_hz: config.capture.sample_rate_hz,
            output_frame_ms: config.capture.frame_ms,
            forward_audio_to_provider: config.forward_audio_to_provider,
            local_agent_turns: config.local_agent_turns,
            provider_agent_turns: config.provider_agent_turns,
            tts_voice: config.tts_voice.clone(),
        };
        let bridge = VoiceBridge::new(bridge_config, pipeline, Box::new(runner_tts));
        Ok(Self {
            config,
            shared,
            capture,
            playback,
            bridge,
            runtime,
            state: VoiceRunnerState::Idle,
            reconnect_attempts: 0,
            pending_turns: Vec::new(),
            pending_speech_end: None,
        })
    }

    pub fn config(&self) -> &VoiceRunnerConfig {
        &self.config
    }

    pub fn state(&self) -> VoiceRunnerState {
        self.state
    }

    pub fn is_muted(&self) -> bool {
        self.bridge.is_muted()
    }

    pub fn helper_available(&self) -> bool {
        self.runtime.is_available()
    }

    pub fn tts_fallback_count(&self) -> u32 {
        self.runtime.fallback_used()
    }

    pub fn reconnect_attempts(&self) -> u32 {
        self.reconnect_attempts
    }

    pub fn pending_turn_count(&self) -> usize {
        self.pending_turns.len()
    }

    pub fn take_pending_turns(&mut self) -> Vec<VoiceTurn> {
        std::mem::take(&mut self.pending_turns)
    }

    /// Start helper capture. Permission denial and unavailability are reported via events.
    pub fn start(&mut self) -> Vec<VoiceRunnerEvent> {
        let mut out = Vec::new();
        if self.state == VoiceRunnerState::Running {
            return out;
        }
        self.pending_speech_end = None;
        match self.capture.start() {
            Ok(_info) => {
                self.state = VoiceRunnerState::Running;
                self.runtime.set_available(true);
                out.push(VoiceRunnerEvent::Started);
            }
            Err(error) => match error {
                AudioError::PermissionDenied => {
                    self.state = VoiceRunnerState::PermissionDenied;
                    out.push(VoiceRunnerEvent::PermissionDenied { error });
                }
                AudioError::AuthFailed => {
                    self.state = VoiceRunnerState::Failed;
                    out.push(VoiceRunnerEvent::AudioError {
                        stage: "helper",
                        error,
                    });
                }
                other if other.is_unavailable() && self.config.allow_tts_fallback => {
                    let tts_error = TtsError::from(other.clone());
                    self.state = VoiceRunnerState::Degraded;
                    self.runtime.mark_unavailable(tts_error);
                    out.push(VoiceRunnerEvent::Fallback { reason: other });
                }
                other if other.is_unavailable() => {
                    let tts_error = TtsError::from(other.clone());
                    self.state = VoiceRunnerState::Failed;
                    self.runtime.mark_unavailable(tts_error);
                    out.push(VoiceRunnerEvent::AudioError {
                        stage: "start",
                        error: other,
                    });
                }
                other => {
                    self.state = VoiceRunnerState::Failed;
                    out.push(VoiceRunnerEvent::AudioError {
                        stage: "start",
                        error: other,
                    });
                }
            },
        }
        out
    }

    /// Poll up to `max_frames_per_poll` helper capture frames through the voice bridge.
    pub fn poll(&mut self) -> Vec<VoiceRunnerEvent> {
        let mut out = Vec::new();
        if self.state != VoiceRunnerState::Running || !self.runtime.is_available() {
            return out;
        }
        for _ in 0..self.config.max_frames_per_poll {
            match self.capture.next_helper_frame() {
                Ok(Some(frame)) => {
                    let events = self.bridge.push_audio_frame(frame);
                    self.map_bridge_events(events, &mut out);
                    if self.state != VoiceRunnerState::Running {
                        break;
                    }
                }
                Ok(None) => break,
                Err(error) => {
                    self.handle_capture_error(error, &mut out);
                    break;
                }
            }
        }
        out
    }

    fn handle_capture_error(&mut self, error: AudioError, out: &mut Vec<VoiceRunnerEvent>) {
        match error {
            AudioError::PermissionDenied => {
                self.state = VoiceRunnerState::PermissionDenied;
                out.push(VoiceRunnerEvent::PermissionDenied { error });
            }
            AudioError::AuthFailed => {
                self.state = VoiceRunnerState::Failed;
                out.push(VoiceRunnerEvent::AudioError {
                    stage: "capture",
                    error,
                });
            }
            other if other.is_unavailable() && self.config.allow_tts_fallback => {
                let tts_error = TtsError::from(other.clone());
                self.runtime.mark_unavailable(tts_error);
                if self.state != VoiceRunnerState::Degraded {
                    self.state = VoiceRunnerState::Degraded;
                    out.push(VoiceRunnerEvent::Fallback { reason: other });
                }
                self.pending_speech_end = None;
            }
            other => {
                self.state = VoiceRunnerState::Failed;
                out.push(VoiceRunnerEvent::AudioError {
                    stage: "capture",
                    error: other,
                });
            }
        }
    }

    fn note_helper_error(
        &mut self,
        stage: &'static str,
        error: AudioError,
        out: &mut Vec<VoiceRunnerEvent>,
    ) {
        if error.is_unavailable() {
            let tts_error = TtsError::from(error.clone());
            self.runtime.mark_unavailable(tts_error);
            out.push(VoiceRunnerEvent::AudioError {
                stage,
                error: error.clone(),
            });
            if self.state == VoiceRunnerState::Running {
                self.state = VoiceRunnerState::Degraded;
                out.push(VoiceRunnerEvent::Fallback { reason: error });
                self.pending_speech_end = None;
            }
        } else {
            out.push(VoiceRunnerEvent::AudioError { stage, error });
        }
    }

    fn drain_runtime_events(&mut self, out: &mut Vec<VoiceRunnerEvent>) {
        for error in self.runtime.take_errors() {
            out.push(VoiceRunnerEvent::TtsError { error });
        }
        for reason in self.runtime.take_fallbacks() {
            out.push(VoiceRunnerEvent::TtsFallback { reason });
            if self.state == VoiceRunnerState::Running {
                self.state = VoiceRunnerState::Degraded;
            }
            self.pending_speech_end = None;
        }
    }

    fn map_bridge_events(
        &mut self,
        events: Vec<VoiceBridgeEvent>,
        out: &mut Vec<VoiceRunnerEvent>,
    ) {
        for event in events {
            let mut playback_request: Option<(Vec<i16>, u32)> = None;
            if let VoiceBridgeEvent::AgentTurn(turn) = &event {
                self.pending_turns.push(turn.clone());
            }
            if let VoiceBridgeEvent::AudioOut {
                audio_end_id,
                samples,
                sample_rate_hz,
                speech_fallback,
                ..
            } = &event
            {
                if *speech_fallback {
                    if let Some(audio_end_id) = audio_end_id {
                        if self.runtime.is_available() {
                            self.pending_speech_end = Some(ExpectedSpeech {
                                audio_end_id: audio_end_id.clone(),
                            });
                        }
                    }
                } else if !samples.is_empty()
                    && self.config.allow_helper_playback
                    && self.state == VoiceRunnerState::Running
                    && self.runtime.is_available()
                {
                    playback_request = Some((samples.clone(), *sample_rate_hz));
                }
            }
            out.push(VoiceRunnerEvent::Bridge(event));
            if let Some((samples, sample_rate_hz)) = playback_request {
                match self
                    .playback
                    .play_pcm(&samples, sample_rate_hz, self.config.capture.frame_ms)
                {
                    Ok(_) => {}
                    Err(error) => self.note_helper_error("playback", error, out),
                }
            }
        }
        self.drain_runtime_events(out);
    }

    fn stop_helper_media(&mut self, out: &mut Vec<VoiceRunnerEvent>) {
        if !self.runtime.is_available() {
            return;
        }
        if self.bridge.tts_is_speaking() || self.pending_speech_end.is_some() {
            let mut tts = HelperTts::new(self.shared.clone());
            if let Err(error) = tts.stop_with_reason("stop", "immediate") {
                if error.is_helper_unavailable() {
                    self.runtime.mark_unavailable(error.clone());
                    self.runtime.set_available(false);
                }
                out.push(VoiceRunnerEvent::TtsError { error });
            }
        }
        if self.playback.is_active() {
            if let Err(error) = self.playback.stop(PlaybackStopReason::Stop) {
                self.note_helper_error("playback", error, out);
            }
        }
    }

    /// Gracefully stop capture (drain flushed tail), flush the pipeline and stop helper speech/playback.
    pub fn stop(&mut self) -> Vec<VoiceRunnerEvent> {
        let mut out = Vec::new();
        if self.state == VoiceRunnerState::Running && self.runtime.is_available() {
            match self.capture.stop_and_drain() {
                Ok((_info, frames)) => {
                    for frame in frames {
                        let events = self.bridge.push_audio_frame(frame);
                        self.map_bridge_events(events, &mut out);
                    }
                    let flush = self.bridge.flush();
                    self.map_bridge_events(flush, &mut out);
                }
                Err(error) => {
                    if error.is_unavailable() {
                        let tts_error = TtsError::from(error.clone());
                        self.runtime.mark_unavailable(tts_error);
                        out.push(VoiceRunnerEvent::AudioError {
                            stage: "stop",
                            error,
                        });
                    } else {
                        out.push(VoiceRunnerEvent::AudioError {
                            stage: "stop",
                            error,
                        });
                    }
                }
            }
        } else if self.state == VoiceRunnerState::Running {
            let flush = self.bridge.flush();
            self.map_bridge_events(flush, &mut out);
        }
        self.stop_helper_media(&mut out);
        if !self.runtime.is_available() {
            self.bridge.interrupt_tts();
        }
        self.pending_speech_end = None;
        self.state = VoiceRunnerState::Stopped;
        out.push(VoiceRunnerEvent::Stopped);
        out
    }

    /// Cancel capture/utterance/playback/speech immediately.
    pub fn cancel(&mut self) -> Vec<VoiceRunnerEvent> {
        let mut out = Vec::new();
        let was_active = self.state == VoiceRunnerState::Running;
        if was_active && self.runtime.is_available() {
            if let Err(error) = self.capture.cancel() {
                self.note_helper_error("capture", error, &mut out);
            }
        }
        self.bridge.cancel_local_utterance();
        let events = self.bridge.barge_in(InterruptReason::BargeIn);
        self.pending_speech_end = None;
        self.map_bridge_events(events, &mut out);
        if was_active && self.runtime.is_available() {
            if let Err(error) = self.playback.barge_in() {
                self.note_helper_error("barge_in", error, &mut out);
            }
        }
        self.state = VoiceRunnerState::Stopped;
        out.push(VoiceRunnerEvent::Stopped);
        out
    }

    /// Press/release push-to-talk; release flushes the active utterance.
    pub fn set_ptt(&mut self, pressed: bool) -> Vec<VoiceRunnerEvent> {
        let mut out = Vec::new();
        let events = self.bridge.set_ptt(pressed);
        self.map_bridge_events(events, &mut out);
        out
    }

    /// Toggle realtime mode (retires PTT when active).
    pub fn set_realtime(&mut self, realtime: bool) -> Result<GatingMode, gd_stt::GateError> {
        self.bridge.set_realtime(realtime)
    }

    /// Synthesize speech through helper TTS (or fallback fake TTS in degraded mode).
    pub fn speak(&mut self, text: &str) -> Vec<VoiceRunnerEvent> {
        let mut out = Vec::new();
        self.pending_speech_end = None;
        let events = self.bridge.speak(text);
        self.map_bridge_events(events, &mut out);
        out
    }

    /// Poll `audio.status` once for the helper TTS audio end.
    pub fn poll_audio_end(&mut self) -> Vec<VoiceRunnerEvent> {
        let mut out = Vec::new();
        let Some(expected) = self.pending_speech_end.clone() else {
            return out;
        };
        if !self.runtime.is_available() {
            self.pending_speech_end = None;
            return out;
        }
        let mut shared = self.shared.clone();
        match poll_speech_audio_end(&mut shared, Some(&expected.audio_end_id), None) {
            Ok(Some(end)) => {
                self.pending_speech_end = None;
                out.push(VoiceRunnerEvent::TtsAudioEnded {
                    utterance_id: end.utterance_id,
                    audio_end_id: end.audio_end_id,
                    kind: end.kind,
                });
            }
            Ok(None) => {}
            Err(error) => self.note_helper_error("tts-status", error, &mut out),
        }
        out
    }

    /// Poll `audio.status` up to `max_tts_polls` times for the TTS audio end.
    pub fn wait_for_audio_end(&mut self) -> Vec<VoiceRunnerEvent> {
        let mut out = Vec::new();
        let polls = self.config.max_tts_polls.clamp(1, MAX_TTS_POLLS);
        for _ in 0..polls {
            let events = self.poll_audio_end();
            if events.is_empty() {
                continue;
            }
            let terminal = events.iter().any(|event| {
                matches!(
                    event,
                    VoiceRunnerEvent::TtsAudioEnded { .. }
                        | VoiceRunnerEvent::AudioError { .. }
                        | VoiceRunnerEvent::TtsFallback { .. }
                )
            });
            out.extend(events);
            if terminal {
                break;
            }
        }
        out
    }

    /// Poll `audio.status` once for helper playback completion.
    pub fn poll_playback_end(&mut self) -> Vec<VoiceRunnerEvent> {
        let mut out = Vec::new();
        if !self.runtime.is_available() || !self.config.allow_helper_playback {
            return out;
        }
        match self.playback.poll_end() {
            Ok(Some(end)) => out.push(VoiceRunnerEvent::PlaybackEnded { end }),
            Ok(None) => {}
            Err(error) => self.note_helper_error("playback-status", error, &mut out),
        }
        out
    }

    /// Interrupt assistant output via bridge + helper `audio.barge_in`.
    pub fn barge_in(&mut self, reason: InterruptReason) -> Vec<VoiceRunnerEvent> {
        let mut out = Vec::new();
        let events = self.bridge.barge_in(reason);
        self.pending_speech_end = None;
        self.map_bridge_events(events, &mut out);
        if self.runtime.is_available()
            && !matches!(
                self.state,
                VoiceRunnerState::Stopped | VoiceRunnerState::Failed
            )
        {
            if let Err(error) = self.playback.barge_in() {
                self.note_helper_error("barge_in", error, &mut out);
            }
        }
        out.push(VoiceRunnerEvent::BargeIn { reason });
        out
    }

    /// Mute/unmute local voice output and helper playback/speech (`audio.mute`).
    pub fn set_muted(&mut self, muted: bool) -> Vec<VoiceRunnerEvent> {
        let mut out = Vec::new();
        let events = self.bridge.set_muted(muted);
        if muted {
            self.pending_speech_end = None;
        }
        self.map_bridge_events(events, &mut out);
        if self.runtime.is_available()
            && !matches!(
                self.state,
                VoiceRunnerState::Stopped | VoiceRunnerState::Failed
            )
        {
            if let Err(error) = self.playback.mute(muted) {
                self.note_helper_error("mute", error, &mut out);
            }
        }
        out.push(VoiceRunnerEvent::Muted {
            muted: self.bridge.is_muted(),
        });
        out
    }

    /// Forward one normalized realtime provider event through the bridge.
    pub fn on_provider_event(&mut self, event: RealtimeEvent) -> Vec<VoiceRunnerEvent> {
        let mut out = Vec::new();
        let events = self.bridge.on_provider_event(event);
        let mut sync_muted = false;
        let mut sync_barge = false;
        for bridge_event in &events {
            if let VoiceBridgeEvent::BargeInCancelled { reason } = bridge_event {
                if *reason == InterruptReason::Muted {
                    sync_muted = true;
                } else {
                    sync_barge = true;
                }
            }
        }
        self.map_bridge_events(events, &mut out);
        if sync_muted || sync_barge {
            self.pending_speech_end = None;
        }
        if self.runtime.is_available()
            && !matches!(
                self.state,
                VoiceRunnerState::Stopped | VoiceRunnerState::Failed
            )
        {
            if sync_muted {
                if let Err(error) = self.playback.mute(true) {
                    self.note_helper_error("mute", error, &mut out);
                }
            } else if sync_barge {
                if let Err(error) = self.playback.barge_in() {
                    self.note_helper_error("barge_in", error, &mut out);
                }
            }
        }
        out
    }

    /// Attempt to reconnect helper capture after unavailability/permission recovery.
    pub fn reconnect(&mut self) -> Vec<VoiceRunnerEvent> {
        let mut out = Vec::new();
        self.reconnect_attempts = self.reconnect_attempts.saturating_add(1);
        let attempt = self.reconnect_attempts;
        if self.state == VoiceRunnerState::Running {
            match self.capture.status() {
                Ok(_) => {
                    self.runtime.set_available(true);
                    out.push(VoiceRunnerEvent::Reconnected { attempt });
                }
                Err(error) => self.fail_reconnect(attempt, error, &mut out),
            }
            return out;
        }
        if self.capture.is_active() {
            let _ = self.capture.cancel();
        }
        match self.capture.start() {
            Ok(_info) => {
                self.state = VoiceRunnerState::Running;
                self.runtime.set_available(true);
                out.push(VoiceRunnerEvent::Reconnected { attempt });
            }
            Err(error) => self.fail_reconnect(attempt, error, &mut out),
        }
        out
    }

    fn fail_reconnect(&mut self, attempt: u32, error: AudioError, out: &mut Vec<VoiceRunnerEvent>) {
        match &error {
            AudioError::PermissionDenied => {
                self.state = VoiceRunnerState::PermissionDenied;
            }
            AudioError::AuthFailed => {
                self.state = VoiceRunnerState::Failed;
            }
            other if other.is_unavailable() => {
                let tts_error = TtsError::from(other.clone());
                self.runtime.mark_unavailable(tts_error);
                self.state = if self.config.allow_tts_fallback {
                    VoiceRunnerState::Degraded
                } else {
                    VoiceRunnerState::Failed
                };
            }
            _ => {
                self.state = VoiceRunnerState::Failed;
            }
        }
        out.push(VoiceRunnerEvent::ReconnectFailed { attempt, error });
    }

    /// Route and run all pending agent turns through `dispatch_voice_turn`.
    pub async fn dispatch_pending_turns(
        &mut self,
        router: &mut VoiceTurnRouter,
        planner: &mut dyn Planner,
        executor: &dyn Executor,
        config: &SessionConfig,
        sink: &mut dyn VoiceEventSink,
    ) -> Vec<VoiceAgentOutcome> {
        let turns = std::mem::take(&mut self.pending_turns);
        let mut outcomes = Vec::with_capacity(turns.len());
        for turn in &turns {
            let outcome = dispatch_voice_turn(router, planner, executor, config, turn, sink).await;
            outcomes.push(outcome);
        }
        outcomes
    }
}
