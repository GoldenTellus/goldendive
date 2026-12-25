//! `VoiceEngine` abstraction and runner/pipeline assembly.
//!
//! `VoiceEngine` is the injectable seam for tests; the blanket impl delegates a
//! real `VoiceRunner<C>` (helper audio/TTS + `VoiceBridge`) directly.

use gd_live::{VoiceRunner, VoiceRunnerConfig, VoiceRunnerEvent, VoiceRunnerState, VoiceTurn};
use gd_macos_client::HelperJsonlCall;
use gd_stt::{BatchSttAsr, GateConfig, GatingMode, InputGate, PipelineConfig, Stt, VoicePipeline};

use crate::voice::error::VoiceError;
use crate::voice::types::ValidatedStart;

/// Object-safe engine boundary used by `VoiceService` (sync, `Send` for Tauri state).
pub trait VoiceEngine: Send {
    fn start(&mut self) -> Vec<VoiceRunnerEvent>;
    fn poll(&mut self) -> Vec<VoiceRunnerEvent>;
    fn stop(&mut self) -> Vec<VoiceRunnerEvent>;
    fn cancel(&mut self) -> Vec<VoiceRunnerEvent>;
    fn set_ptt(&mut self, pressed: bool) -> Vec<VoiceRunnerEvent>;
    fn speak(&mut self, text: &str) -> Vec<VoiceRunnerEvent>;
    fn state(&self) -> VoiceRunnerState;
    fn is_muted(&self) -> bool;
    fn helper_available(&self) -> bool;
    fn take_pending_turns(&mut self) -> Vec<VoiceTurn>;
}

impl<C: HelperJsonlCall + 'static> VoiceEngine for VoiceRunner<C> {
    fn start(&mut self) -> Vec<VoiceRunnerEvent> {
        VoiceRunner::start(self)
    }

    fn poll(&mut self) -> Vec<VoiceRunnerEvent> {
        VoiceRunner::poll(self)
    }

    fn stop(&mut self) -> Vec<VoiceRunnerEvent> {
        VoiceRunner::stop(self)
    }

    fn cancel(&mut self) -> Vec<VoiceRunnerEvent> {
        VoiceRunner::cancel(self)
    }

    fn set_ptt(&mut self, pressed: bool) -> Vec<VoiceRunnerEvent> {
        VoiceRunner::set_ptt(self, pressed)
    }

    fn speak(&mut self, text: &str) -> Vec<VoiceRunnerEvent> {
        VoiceRunner::speak(self, text)
    }

    fn state(&self) -> VoiceRunnerState {
        VoiceRunner::state(self)
    }

    fn is_muted(&self) -> bool {
        VoiceRunner::is_muted(self)
    }

    fn helper_available(&self) -> bool {
        VoiceRunner::helper_available(self)
    }

    fn take_pending_turns(&mut self) -> Vec<VoiceTurn> {
        VoiceRunner::take_pending_turns(self)
    }
}

/// Build the gate -> VAD -> `BatchSttAsr` pipeline at the default 24 kHz rate.
pub fn build_pipeline<S: Stt + 'static>(
    stt: S,
    mode: GatingMode,
) -> Result<VoicePipeline, VoiceError> {
    let asr = BatchSttAsr::new(stt);
    let gate = InputGate::new(mode, false, GateConfig::default(), None)
        .map_err(|error| VoiceError::invalid_args(format!("invalid gating mode: {error}")))?;
    Ok(VoicePipeline::new(
        PipelineConfig::default(),
        Box::new(asr),
        gate,
    ))
}

/// Build the voice runner with helper audio/TTS, no provider audio forwarding
/// and no agent loop (pending turns are queued for the host to dispatch later).
pub fn build_runner<C: HelperJsonlCall + 'static>(
    client: C,
    pipeline: VoicePipeline,
    validated: &ValidatedStart,
) -> Result<VoiceRunner<C>, VoiceError> {
    let config = VoiceRunnerConfig {
        forward_audio_to_provider: false,
        local_agent_turns: true,
        provider_agent_turns: false,
        tts_voice: validated.tts_voice.clone(),
        allow_tts_fallback: true,
        allow_helper_playback: true,
        ..Default::default()
    };
    VoiceRunner::new(config, client, pipeline).map_err(|error| {
        VoiceError::internal(format!("voice runner configuration invalid: {error}"))
    })
}
