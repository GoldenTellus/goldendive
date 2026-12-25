//! Composition bridge between the local `gd-stt` streaming pipeline/TTS and the
//! realtime WebSocket session events/commands.
//!
//! Responsibilities:
//! - audio in: gated PCM16 frames -> local VAD/ASR events and optional provider
//!   `audio.input.append` / commit commands,
//! - transcripts: local partial/final + provider partial/final -> unified events
//!   and final [`VoiceTurn`]s for the agent bridge,
//! - audio out: provider deltas and local TTS PCM -> chunked `AudioOut` frames,
//! - barge-in / interrupt / mute: cancel TTS, cancel provider response/truncate,
//!   and reset local pipeline state; reconnect events surface `revalidate`/`replay`
//!   flags and never queue audio for replay.

use gd_stt::{
    bytes_to_samples, samples_per_frame, AudioFrame, GateError, GatingMode, PipelineEvent,
    PipelineStage, TtsEngine, TtsRequest, VoicePipeline,
};

use crate::agent_bridge::{TranscriptSource, VoiceTurn};
use crate::realtime::{InterruptReason, LiveStopReason, RealtimeCommand, RealtimeEvent};
use crate::state::LivePhase;

/// Configuration for [`VoiceBridge`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceBridgeConfig {
    pub sample_rate_hz: u32,
    pub output_frame_ms: u32,
    /// Forward gated microphone audio to the realtime provider as append/commit.
    pub forward_audio_to_provider: bool,
    /// Emit `AgentTurn` for local pipeline final transcripts.
    pub local_agent_turns: bool,
    /// Emit `AgentTurn` for provider final transcripts.
    pub provider_agent_turns: bool,
    pub tts_voice: Option<String>,
}

impl Default for VoiceBridgeConfig {
    fn default() -> Self {
        Self {
            sample_rate_hz: gd_stt::DEFAULT_SAMPLE_RATE_HZ,
            output_frame_ms: 20,
            forward_audio_to_provider: false,
            local_agent_turns: true,
            provider_agent_turns: true,
            tts_voice: None,
        }
    }
}

/// Normalized bridge output consumed by UI/agent/transport layers.
#[derive(Debug, Clone, PartialEq)]
pub enum VoiceBridgeEvent {
    /// Outbound command to forward to the realtime session.
    ProviderCommand(RealtimeCommand),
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
        utterance_id: Option<u64>,
        text: String,
        source: TranscriptSource,
    },
    TranscriptFinal {
        utterance_id: Option<u64>,
        text: String,
        audio_ms: u64,
        truncated: bool,
        source: TranscriptSource,
    },
    AssistantTranscript {
        text: String,
        is_final: bool,
    },
    /// Final transcript routed toward `gd-agent` / `gd-core`.
    AgentTurn(VoiceTurn),
    /// Chunked PCM16 output for the live `voice_out` path (`final_chunk` marks
    /// the last chunk of one synthesized utterance/delta).
    AudioOut {
        audio_end_id: Option<String>,
        samples: Vec<i16>,
        sample_rate_hz: u32,
        speech_fallback: bool,
        final_chunk: bool,
    },
    AudioEnded {
        audio_end_id: String,
    },
    BargeInCancelled {
        reason: InterruptReason,
    },
    ProviderSpeechStarted,
    ProviderSpeechStopped,
    ToolCallDelta {
        call_id: String,
        name: Option<String>,
        arguments_delta: String,
    },
    ToolCall {
        call_id: String,
        name: String,
        arguments: String,
    },
    ReconnectRequired {
        attempt: u8,
        delay_ms: u64,
        revalidate: bool,
        replay: bool,
    },
    Reconnected {
        attempt: u8,
    },
    ProviderStopped {
        reason: LiveStopReason,
    },
    ProviderError {
        code: Option<String>,
        message: String,
    },
    ProviderClosed {
        code: Option<u16>,
        reason: String,
    },
    Phase {
        phase: LivePhase,
    },
    Error {
        stage: &'static str,
        message: String,
    },
}

/// Composes local streaming voice input/TTS with realtime session events.
pub struct VoiceBridge {
    cfg: VoiceBridgeConfig,
    pipeline: VoicePipeline,
    tts: Box<dyn TtsEngine>,
    muted: bool,
    now_ms: u64,
    next_provider_utterance_id: u64,
    current_provider_utterance: Option<u64>,
    provider_playing: bool,
    provider_item_id: Option<String>,
    provider_audio_end_id: Option<String>,
    provider_audio_bytes: u64,
}

impl VoiceBridge {
    pub fn new(cfg: VoiceBridgeConfig, pipeline: VoicePipeline, tts: Box<dyn TtsEngine>) -> Self {
        Self {
            cfg,
            pipeline,
            tts,
            muted: false,
            now_ms: 0,
            next_provider_utterance_id: 1,
            current_provider_utterance: None,
            provider_playing: false,
            provider_item_id: None,
            provider_audio_end_id: None,
            provider_audio_bytes: 0,
        }
    }

    pub fn config(&self) -> &VoiceBridgeConfig {
        &self.cfg
    }

    pub fn is_muted(&self) -> bool {
        self.muted
    }

    pub fn gate_mode(&self) -> GatingMode {
        self.pipeline.gate_mode()
    }

    pub fn ptt_retired(&self) -> bool {
        self.pipeline.ptt_retired()
    }

    pub fn is_speaking(&self) -> bool {
        self.pipeline.is_speaking()
    }

    pub fn tts_is_speaking(&self) -> bool {
        self.tts.is_speaking()
    }

    pub fn active_utterance_id(&self) -> Option<u64> {
        self.pipeline.active_utterance_id()
    }

    fn provider_played_ms(&self) -> u64 {
        let samples = self.provider_audio_bytes / 2;
        samples.saturating_mul(1000) / u64::from(self.cfg.sample_rate_hz.max(1))
    }

    fn clear_provider_playing(&mut self) {
        self.provider_playing = false;
        self.provider_item_id = None;
        self.provider_audio_end_id = None;
        self.provider_audio_bytes = 0;
    }

    fn ensure_provider_utterance(&mut self) -> u64 {
        if let Some(id) = self.current_provider_utterance {
            return id;
        }
        let id = self.next_provider_utterance_id;
        self.next_provider_utterance_id = self.next_provider_utterance_id.saturating_add(1);
        self.current_provider_utterance = Some(id);
        id
    }

    /// Feed one PCM16 frame (gate -> VAD -> ASR; optional provider append/commit).
    pub fn push_audio_frame(&mut self, frame: AudioFrame) -> Vec<VoiceBridgeEvent> {
        if self.muted {
            return Vec::new();
        }
        self.now_ms = self
            .now_ms
            .max(frame.timestamp_ms.saturating_add(frame.duration_ms()));
        let (pipeline_events, gated_frames) = self.pipeline.push_frame_with_input(frame);
        let mut out = Vec::new();
        if self.cfg.forward_audio_to_provider {
            for gated in gated_frames {
                out.push(VoiceBridgeEvent::ProviderCommand(
                    RealtimeCommand::AppendAudio(gated.to_pcm16()),
                ));
            }
        }
        for event in pipeline_events {
            self.map_pipeline_event(event, &mut out);
        }
        out
    }

    /// Release/flush the local pipeline (PTT release, end of stream).
    pub fn flush(&mut self) -> Vec<VoiceBridgeEvent> {
        let events = self.pipeline.flush();
        let mut out = Vec::new();
        for event in events {
            self.map_pipeline_event(event, &mut out);
        }
        out
    }

    /// Press/release PTT; release flushes the current utterance.
    pub fn set_ptt(&mut self, pressed: bool) -> Vec<VoiceBridgeEvent> {
        let events = self.pipeline.set_ptt(pressed);
        let mut out = Vec::new();
        for event in events {
            self.map_pipeline_event(event, &mut out);
        }
        out
    }

    /// Toggle realtime mode; PTT is retired (`Err(PttRetiredInRealtime)`) if active.
    pub fn set_realtime(&mut self, realtime: bool) -> Result<GatingMode, GateError> {
        self.pipeline.set_realtime(realtime)
    }

    /// Drop the active local utterance without a final transcript (barge-in/mute).
    pub fn cancel_local_utterance(&mut self) {
        self.pipeline.cancel();
    }

    /// Interrupt local/system TTS without emitting provider barge-in commands.
    pub fn interrupt_tts(&mut self) {
        self.tts.interrupt();
    }

    fn map_pipeline_event(&mut self, event: PipelineEvent, out: &mut Vec<VoiceBridgeEvent>) {
        match event {
            PipelineEvent::SpeechStarted {
                utterance_id,
                started_at_ms,
            } => out.push(VoiceBridgeEvent::SpeechStarted {
                utterance_id,
                started_at_ms,
            }),
            PipelineEvent::SpeechEnded {
                utterance_id,
                audio_ms,
                truncated,
            } => {
                out.push(VoiceBridgeEvent::SpeechEnded {
                    utterance_id,
                    audio_ms,
                    truncated,
                });
                if self.cfg.forward_audio_to_provider {
                    out.push(VoiceBridgeEvent::ProviderCommand(
                        RealtimeCommand::CommitAudio,
                    ));
                }
            }
            PipelineEvent::SpeechDiscarded {
                utterance_id,
                audio_ms,
            } => out.push(VoiceBridgeEvent::SpeechDiscarded {
                utterance_id,
                audio_ms,
            }),
            PipelineEvent::TranscriptPartial { utterance_id, text } => {
                out.push(VoiceBridgeEvent::TranscriptPartial {
                    utterance_id: Some(utterance_id),
                    text,
                    source: TranscriptSource::LocalAsr,
                });
            }
            PipelineEvent::TranscriptFinal {
                utterance_id,
                text,
                audio_ms,
                truncated,
            } => {
                out.push(VoiceBridgeEvent::TranscriptFinal {
                    utterance_id: Some(utterance_id),
                    text: text.clone(),
                    audio_ms,
                    truncated,
                    source: TranscriptSource::LocalAsr,
                });
                if self.cfg.local_agent_turns {
                    out.push(VoiceBridgeEvent::AgentTurn(VoiceTurn::new(
                        utterance_id,
                        text,
                        TranscriptSource::LocalAsr,
                        self.now_ms,
                    )));
                }
            }
            PipelineEvent::Error { stage, message } => out.push(VoiceBridgeEvent::Error {
                stage: match stage {
                    PipelineStage::Vad => "vad",
                    PipelineStage::Asr => "asr",
                },
                message,
            }),
        }
    }

    /// Handle one normalized realtime provider event.
    pub fn on_provider_event(&mut self, event: RealtimeEvent) -> Vec<VoiceBridgeEvent> {
        let mut out = Vec::new();
        match event {
            RealtimeEvent::Phase { phase } => out.push(VoiceBridgeEvent::Phase { phase }),
            RealtimeEvent::SpeechStarted => {
                out.push(VoiceBridgeEvent::ProviderSpeechStarted);
                let had_output = self.provider_playing || self.tts.is_speaking();
                if had_output {
                    self.tts.interrupt();
                    let item = self.provider_item_id.take();
                    let end = self.provider_played_ms();
                    self.clear_provider_playing();
                    out.push(VoiceBridgeEvent::ProviderCommand(
                        RealtimeCommand::CancelResponse {
                            item_id: item,
                            audio_end_ms: Some(end),
                        },
                    ));
                    out.push(VoiceBridgeEvent::BargeInCancelled {
                        reason: InterruptReason::BargeIn,
                    });
                }
            }
            RealtimeEvent::SpeechStopped => out.push(VoiceBridgeEvent::ProviderSpeechStopped),
            RealtimeEvent::UserTranscript { text, is_final } => {
                if self.muted {
                    return out;
                }
                let id = self.ensure_provider_utterance();
                if is_final {
                    self.current_provider_utterance = None;
                    out.push(VoiceBridgeEvent::TranscriptFinal {
                        utterance_id: Some(id),
                        text: text.clone(),
                        audio_ms: 0,
                        truncated: false,
                        source: TranscriptSource::ProviderRealtime,
                    });
                    if self.cfg.provider_agent_turns {
                        out.push(VoiceBridgeEvent::AgentTurn(VoiceTurn::new(
                            id,
                            text,
                            TranscriptSource::ProviderRealtime,
                            self.now_ms,
                        )));
                    }
                } else {
                    out.push(VoiceBridgeEvent::TranscriptPartial {
                        utterance_id: Some(id),
                        text,
                        source: TranscriptSource::ProviderRealtime,
                    });
                }
            }
            RealtimeEvent::AssistantTranscript { text, is_final } => {
                if !self.muted {
                    out.push(VoiceBridgeEvent::AssistantTranscript { text, is_final });
                }
            }
            RealtimeEvent::AudioDelta {
                bytes,
                response_id,
                item_id,
            } => {
                if self.muted {
                    return out;
                }
                let samples = bytes_to_samples(&bytes);
                if item_id.is_some() {
                    self.provider_item_id = item_id.clone();
                }
                if let Some(audio_end_id) = item_id.or(response_id) {
                    self.provider_audio_end_id = Some(audio_end_id);
                }
                self.provider_audio_bytes =
                    self.provider_audio_bytes.saturating_add(bytes.len() as u64);
                let per_frame =
                    samples_per_frame(self.cfg.sample_rate_hz, self.cfg.output_frame_ms).max(1);
                if !samples.is_empty() {
                    self.provider_playing = true;
                    for chunk in samples.chunks(per_frame) {
                        out.push(VoiceBridgeEvent::AudioOut {
                            audio_end_id: self.provider_audio_end_id.clone(),
                            samples: chunk.to_vec(),
                            sample_rate_hz: self.cfg.sample_rate_hz,
                            speech_fallback: false,
                            final_chunk: false,
                        });
                    }
                }
            }
            RealtimeEvent::AudioDone {
                response_id,
                item_id,
            } => {
                if self.muted {
                    self.clear_provider_playing();
                    return out;
                }
                let audio_end_id = item_id
                    .or(response_id)
                    .or_else(|| self.provider_audio_end_id.clone());
                self.clear_provider_playing();
                if let Some(audio_end_id) = audio_end_id {
                    out.push(VoiceBridgeEvent::AudioEnded { audio_end_id });
                }
            }
            RealtimeEvent::ResponseStarted { .. } => {
                self.clear_provider_playing();
            }
            RealtimeEvent::ResponseDone { .. } => {
                let pending_id = self.provider_audio_end_id.take();
                let had_audio = self.provider_audio_bytes > 0;
                self.clear_provider_playing();
                if had_audio {
                    if let Some(audio_end_id) = pending_id {
                        out.push(VoiceBridgeEvent::AudioEnded { audio_end_id });
                    }
                }
            }
            RealtimeEvent::Interrupted { reason } => {
                self.tts.interrupt();
                self.clear_provider_playing();
                let already_muted = reason == InterruptReason::Muted && self.muted;
                if reason == InterruptReason::Muted {
                    self.muted = true;
                    self.pipeline.cancel();
                }
                if !already_muted {
                    out.push(VoiceBridgeEvent::BargeInCancelled { reason });
                }
            }
            RealtimeEvent::ToolCallDelta {
                call_id,
                name,
                arguments_delta,
            } => out.push(VoiceBridgeEvent::ToolCallDelta {
                call_id,
                name,
                arguments_delta,
            }),
            RealtimeEvent::ToolCall {
                call_id,
                name,
                arguments,
            } => out.push(VoiceBridgeEvent::ToolCall {
                call_id,
                name,
                arguments,
            }),
            RealtimeEvent::Error { code, message } => {
                out.push(VoiceBridgeEvent::ProviderError { code, message });
            }
            RealtimeEvent::Closed { code, reason } => {
                self.clear_provider_playing();
                out.push(VoiceBridgeEvent::ProviderClosed { code, reason });
            }
            RealtimeEvent::Reconnecting {
                attempt,
                delay_ms,
                revalidate,
                replay,
            } => {
                // In-flight output is dropped; nothing is queued for replay.
                self.clear_provider_playing();
                out.push(VoiceBridgeEvent::ReconnectRequired {
                    attempt,
                    delay_ms,
                    revalidate,
                    replay,
                });
            }
            RealtimeEvent::Reconnected { attempt } => {
                out.push(VoiceBridgeEvent::Reconnected { attempt });
            }
            RealtimeEvent::Stopped { reason } => {
                self.tts.interrupt();
                if matches!(reason, LiveStopReason::Muted | LiveStopReason::Cancelled) {
                    self.pipeline.cancel();
                }
                if reason == LiveStopReason::Muted {
                    self.muted = true;
                }
                self.clear_provider_playing();
                out.push(VoiceBridgeEvent::ProviderStopped { reason });
            }
            RealtimeEvent::SessionCreated { .. } | RealtimeEvent::SessionUpdated { .. } => {}
        }
        out
    }

    /// Synthesize speech locally and emit `AudioOut` chunks + `AudioEnded`.
    pub fn speak(&mut self, text: &str) -> Vec<VoiceBridgeEvent> {
        let mut out = Vec::new();
        if self.muted {
            out.push(VoiceBridgeEvent::Error {
                stage: "tts",
                message: "voice bridge is muted".into(),
            });
            return out;
        }
        let request = TtsRequest {
            text: text.to_string(),
            voice: self.cfg.tts_voice.clone(),
            sample_rate_hz: self.cfg.sample_rate_hz,
        };
        match self.tts.synthesize(&request) {
            Ok(output) => {
                let chunks = output.chunks(self.cfg.output_frame_ms);
                if chunks.is_empty() {
                    out.push(VoiceBridgeEvent::AudioOut {
                        audio_end_id: Some(output.audio_end_id.clone()),
                        samples: Vec::new(),
                        sample_rate_hz: output.sample_rate_hz,
                        speech_fallback: output.speech_fallback,
                        final_chunk: true,
                    });
                } else {
                    let total = chunks.len();
                    for (index, chunk) in chunks.into_iter().enumerate() {
                        out.push(VoiceBridgeEvent::AudioOut {
                            audio_end_id: Some(output.audio_end_id.clone()),
                            samples: chunk,
                            sample_rate_hz: output.sample_rate_hz,
                            speech_fallback: output.speech_fallback,
                            final_chunk: index + 1 == total,
                        });
                    }
                }
                out.push(VoiceBridgeEvent::AudioEnded {
                    audio_end_id: output.audio_end_id,
                });
            }
            Err(error) => out.push(VoiceBridgeEvent::Error {
                stage: "tts",
                message: error.to_string(),
            }),
        }
        out
    }

    /// Cancel assistant playback (TTS + provider response) and emit cancel/truncate.
    pub fn barge_in(&mut self, reason: InterruptReason) -> Vec<VoiceBridgeEvent> {
        self.tts.interrupt();
        let item = self.provider_item_id.take();
        let end = self.provider_played_ms();
        self.clear_provider_playing();
        vec![
            VoiceBridgeEvent::ProviderCommand(RealtimeCommand::CancelResponse {
                item_id: item,
                audio_end_ms: Some(end),
            }),
            VoiceBridgeEvent::BargeInCancelled { reason },
        ]
    }

    /// Mute/unmute: cancels local pipeline/TTS and emits the session mute command.
    ///
    /// The caller forwards `ProviderCommand(SetMuted(..))` to the realtime session,
    /// which sends `response.cancel` + truncate if a response is active and cancels
    /// reconnect retries while muted.
    pub fn set_muted(&mut self, muted: bool) -> Vec<VoiceBridgeEvent> {
        self.muted = muted;
        let mut out = vec![VoiceBridgeEvent::ProviderCommand(
            RealtimeCommand::SetMuted(muted),
        )];
        if muted {
            self.pipeline.cancel();
            self.tts.interrupt();
            self.clear_provider_playing();
            out.push(VoiceBridgeEvent::BargeInCancelled {
                reason: InterruptReason::Muted,
            });
        }
        out
    }
}
