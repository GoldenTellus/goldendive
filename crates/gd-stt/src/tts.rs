//! TTS adapter contracts, deterministic fake TTS and a system/AVSpeech-style bridge.
//!
//! [`TtsEngine`] returns PCM16 samples for streaming `voice_out` (`speech_fallback
//! = false`) or delegates to a host speech bridge (system TTS fallback, empty
//! samples, `speech_fallback = true`). The macOS adapter is behind `cfg` and only
//! callable through [`SystemSpeechBridge`]; it never invokes OS APIs in tests.

use std::fmt;

use crate::audio_error::AudioError;
use crate::capture::samples_per_frame;

/// Default output rate for synthesized audio.
pub const DEFAULT_TTS_RATE_HZ: u32 = 24_000;
/// Maximum accepted TTS text length in characters.
pub const MAX_TTS_CHARS: usize = 2_000;

/// One synthesis request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TtsRequest {
    pub text: String,
    pub voice: Option<String>,
    pub sample_rate_hz: u32,
}

impl TtsRequest {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            voice: None,
            sample_rate_hz: DEFAULT_TTS_RATE_HZ,
        }
    }

    pub fn with_voice(mut self, voice: impl Into<String>) -> Self {
        self.voice = Some(voice.into());
        self
    }

    pub fn with_rate(mut self, sample_rate_hz: u32) -> Self {
        self.sample_rate_hz = sample_rate_hz;
        self
    }
}

/// Result of a synthesis call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TtsOutput {
    pub samples: Vec<i16>,
    pub sample_rate_hz: u32,
    /// Correlates this output with the `audio_end_id` playback completion event.
    pub audio_end_id: String,
    /// True when a host/system TTS spoke the text instead of returning PCM.
    pub speech_fallback: bool,
}

impl TtsOutput {
    /// Split PCM into fixed-duration chunks (last chunk may be shorter).
    pub fn chunks(&self, frame_ms: u32) -> Vec<Vec<i16>> {
        let per_frame = samples_per_frame(self.sample_rate_hz, frame_ms).max(1);
        self.samples
            .chunks(per_frame)
            .map(|chunk| chunk.to_vec())
            .collect()
    }
}

/// Errors from a TTS adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TtsError {
    EmptyText,
    TooLong { chars: usize, max: usize },
    Unsupported(String),
    Backend(String),
    PermissionDenied,
    AuthFailed,
    Timeout,
    Unavailable(String),
    Denied,
    Busy,
    InvalidArgs(String),
    PayloadTooLarge { bytes: usize, max: usize },
    Protocol(String),
    Helper { code: String, message: String },
}

impl TtsError {
    /// Transport-level helper unavailability/timeouts eligible for fake-TTS fallback.
    pub fn is_helper_unavailable(&self) -> bool {
        matches!(self, Self::Unavailable(_) | Self::Timeout)
    }
}

impl From<AudioError> for TtsError {
    fn from(error: AudioError) -> Self {
        match error {
            AudioError::PermissionDenied => Self::PermissionDenied,
            AudioError::ScreenLocked => Self::Unavailable("screen is locked".into()),
            AudioError::AuthFailed => Self::AuthFailed,
            AudioError::Timeout => Self::Timeout,
            AudioError::Unavailable(message) => Self::Unavailable(message),
            AudioError::Denied => Self::Denied,
            AudioError::Busy => Self::Busy,
            AudioError::InvalidArgs(message) => Self::InvalidArgs(message),
            AudioError::Unsupported(message) => Self::Unsupported(message),
            AudioError::PayloadTooLarge { bytes, max } => Self::PayloadTooLarge { bytes, max },
            AudioError::Protocol(message) => Self::Protocol(message),
            AudioError::Helper { code, message } => Self::Helper { code, message },
        }
    }
}

impl fmt::Display for TtsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyText => write!(f, "tts text is empty"),
            Self::TooLong { chars, max } => {
                write!(f, "tts text has {chars} chars, max is {max}")
            }
            Self::Unsupported(reason) => write!(f, "tts unsupported: {reason}"),
            Self::Backend(message) => write!(f, "tts backend error: {message}"),
            Self::PermissionDenied => write!(f, "tts permission denied"),
            Self::AuthFailed => write!(f, "tts helper authentication failed"),
            Self::Timeout => write!(f, "tts request timed out"),
            Self::Unavailable(message) => write!(f, "tts backend unavailable: {message}"),
            Self::Denied => write!(f, "tts request denied"),
            Self::Busy => write!(f, "tts backend busy"),
            Self::InvalidArgs(message) => write!(f, "invalid tts arguments: {message}"),
            Self::PayloadTooLarge { bytes, max } => {
                write!(f, "tts payload too large: {bytes} bytes (max {max})")
            }
            Self::Protocol(message) => write!(f, "tts protocol error: {message}"),
            Self::Helper { code, message } => {
                write!(f, "tts helper error ({code}): {message}")
            }
        }
    }
}

impl std::error::Error for TtsError {}

/// Local/system TTS engine contract with barge-in interruption.
pub trait TtsEngine: Send {
    fn synthesize(&mut self, request: &TtsRequest) -> Result<TtsOutput, TtsError>;
    /// Stop current playback immediately (barge-in / mute).
    fn interrupt(&mut self) {}
    fn is_speaking(&self) -> bool {
        false
    }
}

pub(crate) fn validate_request(request: &TtsRequest) -> Result<usize, TtsError> {
    let chars = request.text.chars().count();
    if request.text.trim().is_empty() {
        return Err(TtsError::EmptyText);
    }
    if chars > MAX_TTS_CHARS {
        return Err(TtsError::TooLong {
            chars,
            max: MAX_TTS_CHARS,
        });
    }
    if request.sample_rate_hz == 0 || request.sample_rate_hz > 192_000 {
        return Err(TtsError::Backend(format!(
            "invalid sample rate {}",
            request.sample_rate_hz
        )));
    }
    Ok(chars)
}

/// Deterministic fake TTS: square-wave PCM sized by the text length.
///
/// Frames = `clamp(char_count, 1, 40)` at 20 ms; per-frame samples alternate
/// between `+8000` and `-8000` in quarter-frame groups so tests can assert exact
/// lengths and waveform boundaries without audio hardware.
#[derive(Debug, Default, Clone)]
pub struct FakeTts {
    next_id: u64,
    requests: Vec<TtsRequest>,
    interrupts: u32,
    speaking: bool,
    fail_next: Option<TtsError>,
}

impl FakeTts {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn fail_next(&mut self, error: TtsError) {
        self.fail_next = Some(error);
    }

    pub fn requests(&self) -> &[TtsRequest] {
        &self.requests
    }

    pub fn take_requests(&mut self) -> Vec<TtsRequest> {
        std::mem::take(&mut self.requests)
    }

    pub fn interrupts(&self) -> u32 {
        self.interrupts
    }
}

impl TtsEngine for FakeTts {
    fn synthesize(&mut self, request: &TtsRequest) -> Result<TtsOutput, TtsError> {
        let chars = validate_request(request)?;
        if let Some(error) = self.fail_next.take() {
            return Err(error);
        }
        let per_frame = samples_per_frame(request.sample_rate_hz, 20).max(1);
        let frames = chars.clamp(1, 40);
        let mut samples = Vec::with_capacity(per_frame * frames);
        let quarter = (per_frame / 4).max(1);
        for frame in 0..frames {
            for index in 0..per_frame {
                let sign = if (index / quarter + frame) % 2 == 0 {
                    1
                } else {
                    -1
                };
                samples.push(sign * 8_000);
            }
        }
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        self.requests.push(request.clone());
        self.speaking = true;
        Ok(TtsOutput {
            samples,
            sample_rate_hz: request.sample_rate_hz,
            audio_end_id: format!("tts-{id}"),
            speech_fallback: false,
        })
    }

    fn interrupt(&mut self) {
        self.interrupts = self.interrupts.saturating_add(1);
        self.speaking = false;
    }

    fn is_speaking(&self) -> bool {
        self.speaking
    }
}

/// Host/system speech bridge (e.g. macOS AVSpeech).
pub trait SystemSpeechBridge: Send {
    fn speak(&mut self, text: &str, voice: Option<&str>) -> Result<(), TtsError>;
    fn stop(&mut self);
}

/// Records calls instead of invoking any OS speech API (tests/harnesses).
#[derive(Debug, Default, Clone)]
pub struct FakeSpeechBridge {
    pub spoken: Vec<(String, Option<String>)>,
    pub stops: u32,
    pub fail_next: bool,
}

impl SystemSpeechBridge for FakeSpeechBridge {
    fn speak(&mut self, text: &str, voice: Option<&str>) -> Result<(), TtsError> {
        if self.fail_next {
            self.fail_next = false;
            return Err(TtsError::Backend("fake speech bridge failure".into()));
        }
        self.spoken
            .push((text.to_string(), voice.map(str::to_string)));
        Ok(())
    }

    fn stop(&mut self) {
        self.stops = self.stops.saturating_add(1);
    }
}

/// System TTS adapter: delegates speaking to a [`SystemSpeechBridge`] and emits a
/// `speech_fallback = true` output with an `audio_end_id`.
#[derive(Debug)]
pub struct SystemTts<B: SystemSpeechBridge> {
    bridge: B,
    next_id: u64,
    speaking: bool,
}

impl<B: SystemSpeechBridge> SystemTts<B> {
    pub fn new(bridge: B) -> Self {
        Self {
            bridge,
            next_id: 0,
            speaking: false,
        }
    }

    pub fn bridge(&self) -> &B {
        &self.bridge
    }

    pub fn bridge_mut(&mut self) -> &mut B {
        &mut self.bridge
    }

    pub fn into_bridge(self) -> B {
        self.bridge
    }
}

impl<B: SystemSpeechBridge> TtsEngine for SystemTts<B> {
    fn synthesize(&mut self, request: &TtsRequest) -> Result<TtsOutput, TtsError> {
        validate_request(request)?;
        self.bridge.speak(&request.text, request.voice.as_deref())?;
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        self.speaking = true;
        Ok(TtsOutput {
            samples: Vec::new(),
            sample_rate_hz: request.sample_rate_hz,
            audio_end_id: format!("system-{id}"),
            speech_fallback: true,
        })
    }

    fn interrupt(&mut self) {
        self.bridge.stop();
        self.speaking = false;
    }

    fn is_speaking(&self) -> bool {
        self.speaking
    }
}

/// macOS AVSpeech-style adapter placeholder.
///
/// The native AVSpeech/`NSSpeechSynthesizer` bridge is not linked into this
/// workspace build yet, so this adapter performs **no OS call** and fails closed
/// with [`TtsError::Unsupported`]. Tests exercise it without touching audio
/// hardware; a future host bridge can replace the implementation behind the
/// same [`SystemSpeechBridge`] trait.
#[cfg(target_os = "macos")]
#[derive(Debug, Default, Clone, Copy)]
pub struct AvSpeechBridge;

#[cfg(target_os = "macos")]
impl SystemSpeechBridge for AvSpeechBridge {
    fn speak(&mut self, _text: &str, _voice: Option<&str>) -> Result<(), TtsError> {
        Err(TtsError::Unsupported(
            "native AVSpeech bridge is not linked in this build".into(),
        ))
    }

    fn stop(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fake_tts_is_deterministic_and_chunkable() {
        let mut tts = FakeTts::new();
        let req = TtsRequest::new("hello").with_voice("alloy");
        let out = tts.synthesize(&req).unwrap();
        assert_eq!(out.audio_end_id, "tts-0");
        assert!(!out.speech_fallback);
        assert_eq!(out.samples.len(), 480 * 5);
        assert_eq!(out.samples[0], 8_000);
        assert_eq!(out.samples[120], -8_000);
        let chunks = out.chunks(20);
        assert_eq!(chunks.len(), 5);
        assert!(chunks.iter().all(|c| c.len() == 480));
        assert!(tts.is_speaking());
        assert_eq!(tts.requests(), &[req]);
        tts.interrupt();
        assert_eq!(tts.interrupts(), 1);
        assert!(!tts.is_speaking());

        let out2 = tts.synthesize(&TtsRequest::new("hello")).unwrap();
        assert_eq!(out2.audio_end_id, "tts-1");
        assert_eq!(out2.samples, out.samples);
    }

    #[test]
    fn validates_text_and_surfaces_backend_error() {
        let mut tts = FakeTts::new();
        assert_eq!(
            tts.synthesize(&TtsRequest::new("   ")),
            Err(TtsError::EmptyText)
        );
        let long = "a".repeat(MAX_TTS_CHARS + 1);
        assert!(matches!(
            tts.synthesize(&TtsRequest::new(long)),
            Err(TtsError::TooLong { .. })
        ));
        tts.fail_next(TtsError::Backend("audio device gone".into()));
        assert_eq!(
            tts.synthesize(&TtsRequest::new("hi")),
            Err(TtsError::Backend("audio device gone".into()))
        );
    }

    #[test]
    fn system_tts_delegates_to_bridge_without_os_calls() {
        let mut tts = SystemTts::new(FakeSpeechBridge::default());
        let out = tts
            .synthesize(&TtsRequest::new("hello").with_voice("compact"))
            .unwrap();
        assert!(out.speech_fallback);
        assert!(out.samples.is_empty());
        assert_eq!(out.audio_end_id, "system-0");
        assert_eq!(
            tts.bridge().spoken,
            vec![("hello".to_string(), Some("compact".to_string()))]
        );
        assert!(tts.is_speaking());
        tts.interrupt();
        assert_eq!(tts.bridge().stops, 1);
        assert!(!tts.is_speaking());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn avspeech_adapter_fails_closed_without_os_call() {
        let mut tts = SystemTts::new(AvSpeechBridge);
        assert!(matches!(
            tts.synthesize(&TtsRequest::new("hello")),
            Err(TtsError::Unsupported(_))
        ));
        tts.interrupt();
    }
}
