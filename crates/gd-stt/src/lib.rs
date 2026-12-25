//! Voice input primitives: PCM/WAV, VAD/onset, wake/PTT gating, streaming ASR/TTS
//! contracts and pipeline, instant shortcuts and local model management.
#![forbid(unsafe_code)]

pub mod asr;
pub mod audio_error;
pub mod capture;
pub mod gating;
pub mod helper;
pub mod instant;
pub mod models;
mod openai_config;
mod openai_request;
mod openai_response;
pub mod openai_stt;
pub mod pcm;
pub mod pipeline;
pub mod segment;
pub mod tts;
pub mod vad;

pub use asr::{
    AsrError, AsrUtterance, BatchSttAsr, FakeStreamingAsr, FakeUtteranceScript, StreamingAsr,
    TranscriptEvent,
};
pub use audio_error::AudioError;
pub use capture::{
    samples_per_frame, target_frame, AudioCapture, AudioFrame, CaptureError, VecCapture,
    DEFAULT_FRAME_MS, MAX_FRAME_BYTES, MAX_SAMPLE_RATE_HZ,
};
pub use gating::{
    effective_mode, EnergyWakeDetector, GateConfig, GateError, GateOutput, GatingMode, InputGate,
    ScriptedWakeDetector, WakeDetector, WAKE_PRE_ROLL_MS, WAKE_WINDOW_MS,
};
pub use helper::{
    helper_auth_token_from_env, poll_speech_audio_end, query_speech_status, CaptureCancelInfo,
    CaptureReadBatch, CaptureStartInfo, CaptureStopInfo, HelperAudioCapture, HelperAudioPlayback,
    HelperAudioStatus, HelperCaptureConfig, HelperCaptureStatus, HelperJsonlCall,
    HelperPlaybackConfig, HelperPlaybackStatus, HelperReply, HelperSpeechBridge,
    HelperSpeechStatus, HelperTts, PermissionRequestInfo, PlatformError, PlaybackBargeInInfo,
    PlaybackEnd, PlaybackInfo, PlaybackMuteInfo, PlaybackStopInfo, PlaybackStopReason,
    SharedHelperJsonl, SpeechEnd, SpeechEndKind, SpeechStopInfo, SpeechVoice, SpeechVoiceList,
    HELPER_TOKEN_ENV, MAX_HELPER_BUFFERED_BYTES, MAX_HELPER_CAPTURE_FRAMES,
    MAX_HELPER_CAPTURE_READ_BYTES, MAX_HELPER_FRAME_BYTES, MAX_HELPER_FRAME_MS,
    MAX_HELPER_FRAME_SAMPLES, MAX_HELPER_PLAY_PCM_BYTES, MAX_HELPER_SAMPLE_RATE,
    MAX_HELPER_TTS_CHARS, MAX_HELPER_VOICE_QUERY_CHARS, MIN_HELPER_SAMPLE_RATE,
};
pub use instant::{builtin_rules, match_instant, InstantMatcher, InstantRule};
pub use models::{LocalModel, ModelError, ModelKind, ModelPermission, ModelRegistry, ModelState};
pub use openai_config::{
    api_key_from_env, SttConfig, DEFAULT_STT_MAX_AUDIO_MS, DEFAULT_STT_MAX_RESPONSE_BYTES,
    DEFAULT_STT_TIMEOUT_MS,
};
pub use openai_stt::OpenAiCompatibleStt;
pub use pcm::{
    bytes_to_samples, duration_ms, encode_wav, frames, normalize_peak, parse_wav_header, rms,
    samples_to_bytes, wav_header, WavInfo, TARGET_BITS, TARGET_CHANNELS, TARGET_RATE_HZ,
};
pub use pipeline::{
    PipelineConfig, PipelineEvent, PipelineStage, VoicePipeline, DEFAULT_MAX_TRANSCRIPT_CHARS,
    DEFAULT_SAMPLE_RATE_HZ,
};
pub use segment::{
    SegmentConfig, SegmentEvent, VadSegmenter, DEFAULT_MAX_UTTERANCE_MS, DEFAULT_MIN_SPEECH_MS,
    DEFAULT_PRE_ROLL_MS,
};
#[cfg(target_os = "macos")]
pub use tts::AvSpeechBridge;
pub use tts::{
    FakeSpeechBridge, FakeTts, SystemSpeechBridge, SystemTts, TtsEngine, TtsError, TtsOutput,
    TtsRequest, DEFAULT_TTS_RATE_HZ, MAX_TTS_CHARS,
};
pub use vad::{EnergyVad, VadConfig, VadEvent};

pub trait Stt: Send + Sync {
    fn transcribe(&self, samples: &[i16], sample_rate_hz: u32) -> Result<String, String>;
}
pub trait Tts: Send + Sync {
    fn synthesize(&self, text: &str) -> Result<Vec<i16>, String>;
}
