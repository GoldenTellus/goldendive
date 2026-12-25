//! Helper-backed system TTS adapter (`tts.speak/stop/voices`, `audio.status`).
//!
//! `tts.speak` returns immediately with helper-allocated `utterance_id` and
//! `audio_end_id` (`speech_fallback: true`). Completion is polled through
//! `audio.status.speech` (`speaking`, `last_event`, `last_audio_end_id`) because
//! the helper protocol is request/reply only. Spoken text is sent to the
//! helper and never logged or included in errors.

use serde_json::{json, Value};

use crate::audio_error::AudioError;
use crate::helper::status::{
    parse_audio_status, speech_end_from_status, HelperAudioStatus, HelperSpeechStatus, SpeechEnd,
    SpeechEndKind,
};
use crate::helper::{
    args, call_ok, field_bool_or, field_opt_string, field_opt_u32, field_req_string,
    field_usize_or, HelperJsonlCall, MAX_HELPER_LANGUAGE_CHARS, MAX_HELPER_VOICE_QUERY_CHARS,
};
use crate::tts::{
    validate_request, SystemSpeechBridge, TtsEngine, TtsError, TtsOutput, TtsRequest,
};

/// Maximum helper system-TTS text length (Unicode scalar values).
pub const MAX_HELPER_TTS_CHARS: usize = crate::tts::MAX_TTS_CHARS;
/// Maximum helper TTS voices catalog limit.
pub const MAX_HELPER_TTS_VOICES_LIMIT: u32 = 200;
/// Maximum `tts.stop` reason/boundary validation constant (documentation helper).
pub const MAX_HELPER_TTS_POLLS: usize = 1024;

/// Reply metadata for `tts.stop`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpeechStopInfo {
    pub stopped: bool,
    pub utterance_id: Option<String>,
    pub audio_end_id: Option<String>,
    pub reason: Option<String>,
    pub boundary: Option<String>,
    pub speaking: bool,
    pub speech_fallback: bool,
}

/// One system voice from `tts.voices`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpeechVoice {
    pub id: String,
    pub name: String,
    pub language: String,
    pub quality: String,
}

/// Reply metadata for `tts.voices`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpeechVoiceList {
    pub voices: Vec<SpeechVoice>,
    pub count: usize,
    pub total: usize,
    pub limit: usize,
}

fn validate_voice_query(voice: Option<&str>) -> Result<Option<String>, TtsError> {
    let Some(voice) = voice else {
        return Ok(None);
    };
    let trimmed = voice.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_HELPER_VOICE_QUERY_CHARS {
        return Err(TtsError::InvalidArgs(format!(
            "voice must be a non-empty string of at most {MAX_HELPER_VOICE_QUERY_CHARS} chars"
        )));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(TtsError::InvalidArgs(
            "voice must not contain control characters".into(),
        ));
    }
    Ok(Some(trimmed.to_string()))
}

fn validate_language(language: Option<&str>) -> Result<Option<String>, TtsError> {
    let Some(language) = language else {
        return Ok(None);
    };
    let trimmed = language.trim();
    let valid = !trimmed.is_empty()
        && trimmed.chars().count() <= MAX_HELPER_LANGUAGE_CHARS
        && trimmed
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'));
    if !valid {
        return Err(TtsError::InvalidArgs(
            "language must be a language code like 'en-US'".into(),
        ));
    }
    Ok(Some(trimmed.to_string()))
}

fn tts_error_from_audio(error: AudioError) -> TtsError {
    TtsError::from(error)
}

/// Query `audio.status` and return the speech section.
pub fn query_speech_status<C: HelperJsonlCall + ?Sized>(
    call: &mut C,
) -> Result<HelperSpeechStatus, AudioError> {
    let reply = call_ok(call, "audio.status", args([]))?;
    Ok(parse_audio_status(&reply.payload)?.speech)
}

/// Poll `audio.status` once for a terminal speech end matching the expected ids.
pub fn poll_speech_audio_end<C: HelperJsonlCall + ?Sized>(
    call: &mut C,
    expected_audio_end_id: Option<&str>,
    expected_utterance_id: Option<&str>,
) -> Result<Option<SpeechEnd>, AudioError> {
    let status = query_speech_status(call)?;
    Ok(speech_end_from_status(
        &status,
        expected_audio_end_id,
        expected_utterance_id,
        false,
    ))
}

/// Helper-backed system TTS engine (`tts.speak/stop/voices` + status polling).
pub struct HelperTts<C: HelperJsonlCall> {
    call: C,
    speaking: bool,
    last_utterance_id: Option<String>,
    last_audio_end_id: Option<String>,
    end_reported: bool,
    last_error: Option<TtsError>,
}

impl<C: HelperJsonlCall> HelperTts<C> {
    pub fn new(call: C) -> Self {
        Self {
            call,
            speaking: false,
            last_utterance_id: None,
            last_audio_end_id: None,
            end_reported: false,
            last_error: None,
        }
    }

    pub fn call(&self) -> &C {
        &self.call
    }

    pub fn call_mut(&mut self) -> &mut C {
        &mut self.call
    }

    pub fn into_inner(self) -> C {
        self.call
    }

    pub fn last_utterance_id(&self) -> Option<&str> {
        self.last_utterance_id.as_deref()
    }

    pub fn last_audio_end_id(&self) -> Option<&str> {
        self.last_audio_end_id.as_deref()
    }

    /// Last error observed by infallible trait hooks (`interrupt`) or polling.
    pub fn last_error(&self) -> Option<&TtsError> {
        self.last_error.as_ref()
    }

    pub fn take_last_error(&mut self) -> Option<TtsError> {
        self.last_error.take()
    }

    /// Stop current speech via `tts.stop` with explicit reason/boundary.
    pub fn stop_with_reason(
        &mut self,
        reason: &str,
        boundary: &str,
    ) -> Result<SpeechStopInfo, TtsError> {
        if !matches!(reason, "stop" | "interrupt" | "barge_in" | "mute") {
            return Err(TtsError::InvalidArgs(format!(
                "stop reason '{reason}' is not supported"
            )));
        }
        if !matches!(boundary, "immediate" | "word") {
            return Err(TtsError::InvalidArgs(format!(
                "stop boundary '{boundary}' is not supported"
            )));
        }
        let reply = call_ok(
            &mut self.call,
            "tts.stop",
            args([("reason", json!(reason)), ("boundary", json!(boundary))]),
        )
        .map_err(tts_error_from_audio)?;
        let payload = &reply.payload;
        let info = SpeechStopInfo {
            stopped: field_bool_or(payload, "stopped", false).map_err(tts_error_from_audio)?,
            utterance_id: field_opt_string(payload, "utterance_id")
                .map_err(tts_error_from_audio)?,
            audio_end_id: field_opt_string(payload, "audio_end_id")
                .map_err(tts_error_from_audio)?,
            reason: field_opt_string(payload, "reason").map_err(tts_error_from_audio)?,
            boundary: field_opt_string(payload, "boundary").map_err(tts_error_from_audio)?,
            speaking: field_bool_or(payload, "speaking", false).map_err(tts_error_from_audio)?,
            speech_fallback: field_bool_or(payload, "speech_fallback", true)
                .map_err(tts_error_from_audio)?,
        };
        self.speaking = info.speaking;
        self.last_error = None;
        Ok(info)
    }

    /// Barge-in stop (`tts.stop` with reason `barge_in`).
    pub fn barge_in(&mut self) -> Result<SpeechStopInfo, TtsError> {
        self.stop_with_reason("barge_in", "immediate")
    }

    /// Query `audio.status` (includes microphone permission preflight).
    pub fn status(&mut self) -> Result<HelperAudioStatus, AudioError> {
        let reply = call_ok(&mut self.call, "audio.status", args([]))?;
        parse_audio_status(&reply.payload)
    }

    /// List helper system voices (`tts.voices`).
    pub fn voices(
        &mut self,
        language: Option<&str>,
        limit: Option<u32>,
    ) -> Result<SpeechVoiceList, TtsError> {
        let language = validate_language(language)?;
        let limit = limit.unwrap_or(100);
        if !(1..=MAX_HELPER_TTS_VOICES_LIMIT).contains(&limit) {
            return Err(TtsError::InvalidArgs(format!(
                "limit must be between 1 and {MAX_HELPER_TTS_VOICES_LIMIT}"
            )));
        }
        let mut request = serde_json::Map::new();
        request.insert("limit".into(), json!(limit));
        if let Some(language) = language {
            request.insert("language".into(), json!(language));
        }
        let reply = call_ok(&mut self.call, "tts.voices", request).map_err(tts_error_from_audio)?;
        let payload = &reply.payload;
        let array = payload
            .get("voices")
            .and_then(Value::as_array)
            .ok_or_else(|| TtsError::Protocol("helper tts.voices reply missing 'voices'".into()))?;
        if array.len() > limit as usize || array.len() > MAX_HELPER_TTS_VOICES_LIMIT as usize {
            return Err(TtsError::Protocol(format!(
                "helper returned {} voices, limit is {limit}",
                array.len()
            )));
        }
        let mut voices = Vec::with_capacity(array.len());
        for value in array {
            let object = value
                .as_object()
                .ok_or_else(|| TtsError::Protocol("voice entry is not an object".into()))?;
            voices.push(SpeechVoice {
                id: field_req_string(object, "id").map_err(tts_error_from_audio)?,
                name: field_req_string(object, "name").map_err(tts_error_from_audio)?,
                language: field_req_string(object, "language").map_err(tts_error_from_audio)?,
                quality: field_opt_string(object, "quality")
                    .map_err(tts_error_from_audio)?
                    .unwrap_or_default(),
            });
        }
        let count = field_usize_or(payload, "count", voices.len()).map_err(tts_error_from_audio)?;
        if count != voices.len() {
            return Err(TtsError::Protocol(format!(
                "tts.voices count {count} does not match {} entries",
                voices.len()
            )));
        }
        let total = field_usize_or(payload, "total", voices.len()).map_err(tts_error_from_audio)?;
        if total < voices.len() {
            return Err(TtsError::Protocol(
                "tts.voices total is smaller than returned count".into(),
            ));
        }
        let reported_limit = field_opt_u32(payload, "limit")
            .map_err(tts_error_from_audio)?
            .unwrap_or(limit);
        Ok(SpeechVoiceList {
            voices,
            count,
            total,
            limit: reported_limit as usize,
        })
    }

    /// Poll `audio.status` once for the terminal speech end of the last utterance.
    pub fn poll_audio_end(&mut self) -> Result<Option<SpeechEnd>, AudioError> {
        if self.end_reported {
            return Ok(None);
        }
        if self.last_audio_end_id.is_none() && self.last_utterance_id.is_none() {
            return Ok(None);
        }
        let status = query_speech_status(&mut self.call)?;
        self.speaking = status.speaking;
        if let Some(end) = speech_end_from_status(
            &status,
            self.last_audio_end_id.as_deref(),
            self.last_utterance_id.as_deref(),
            self.end_reported,
        ) {
            self.end_reported = true;
            self.speaking = false;
            if let SpeechEndKind::Error(message) = &end.kind {
                self.last_error = Some(TtsError::Backend(message.clone()));
            }
            return Ok(Some(end));
        }
        Ok(None)
    }

    /// Poll `audio.status` up to `max_polls` times (bounded, no sleeping).
    pub fn wait_for_audio_end(
        &mut self,
        max_polls: usize,
    ) -> Result<Option<SpeechEnd>, AudioError> {
        let polls = max_polls.clamp(1, MAX_HELPER_TTS_POLLS);
        for _ in 0..polls {
            if let Some(end) = self.poll_audio_end()? {
                return Ok(Some(end));
            }
        }
        Ok(None)
    }
}

impl<C: HelperJsonlCall> TtsEngine for HelperTts<C> {
    fn synthesize(&mut self, request: &TtsRequest) -> Result<TtsOutput, TtsError> {
        validate_request(request)?;
        let voice = validate_voice_query(request.voice.as_deref())?;
        let mut request_args = serde_json::Map::new();
        request_args.insert("text".into(), json!(request.text));
        if let Some(voice) = voice {
            request_args.insert("voice".into(), json!(voice));
        }
        let reply =
            call_ok(&mut self.call, "tts.speak", request_args).map_err(tts_error_from_audio)?;
        let payload = &reply.payload;
        let audio_end_id =
            field_req_string(payload, "audio_end_id").map_err(tts_error_from_audio)?;
        let utterance_id =
            field_opt_string(payload, "utterance_id").map_err(tts_error_from_audio)?;
        let speech_fallback =
            field_bool_or(payload, "speech_fallback", true).map_err(tts_error_from_audio)?;
        let speaking = field_bool_or(payload, "speaking", true).map_err(tts_error_from_audio)?;
        self.speaking = speaking;
        self.last_utterance_id = utterance_id;
        self.last_audio_end_id = Some(audio_end_id.clone());
        self.end_reported = false;
        self.last_error = None;
        Ok(TtsOutput {
            samples: Vec::new(),
            sample_rate_hz: request.sample_rate_hz,
            audio_end_id,
            speech_fallback,
        })
    }

    fn interrupt(&mut self) {
        if !self.speaking {
            return;
        }
        match self.stop_with_reason("interrupt", "immediate") {
            Ok(info) => self.speaking = info.speaking,
            Err(error) => {
                self.last_error = Some(error);
                self.speaking = false;
            }
        }
    }

    fn is_speaking(&self) -> bool {
        self.speaking
    }
}

impl<C: HelperJsonlCall> SystemSpeechBridge for HelperTts<C> {
    fn speak(&mut self, text: &str, voice: Option<&str>) -> Result<(), TtsError> {
        let mut request = TtsRequest::new(text);
        if let Some(voice) = voice {
            request = request.with_voice(voice);
        }
        self.synthesize(&request).map(|_| ())
    }

    fn stop(&mut self) {
        if let Err(error) = self.stop_with_reason("stop", "immediate") {
            self.last_error = Some(error);
            self.speaking = false;
        }
    }
}

/// Real [`SystemSpeechBridge`] adapter over the helper `tts.*` ops.
///
/// Records the helper `audio_end_id`/`utterance_id` and exposes status polling
/// for callers that want to wait for actual spoken completion.
pub struct HelperSpeechBridge<C: HelperJsonlCall> {
    tts: HelperTts<C>,
    last_error: Option<TtsError>,
}

impl<C: HelperJsonlCall> HelperSpeechBridge<C> {
    pub fn new(call: C) -> Self {
        Self {
            tts: HelperTts::new(call),
            last_error: None,
        }
    }

    pub fn inner(&self) -> &HelperTts<C> {
        &self.tts
    }

    pub fn inner_mut(&mut self) -> &mut HelperTts<C> {
        &mut self.tts
    }

    pub fn into_inner(self) -> HelperTts<C> {
        self.tts
    }

    pub fn last_audio_end_id(&self) -> Option<&str> {
        self.tts.last_audio_end_id()
    }

    pub fn last_utterance_id(&self) -> Option<&str> {
        self.tts.last_utterance_id()
    }

    pub fn last_error(&self) -> Option<&TtsError> {
        self.last_error.as_ref().or_else(|| self.tts.last_error())
    }

    pub fn stop_with_reason(
        &mut self,
        reason: &str,
        boundary: &str,
    ) -> Result<SpeechStopInfo, TtsError> {
        self.tts.stop_with_reason(reason, boundary)
    }

    pub fn barge_in(&mut self) -> Result<SpeechStopInfo, TtsError> {
        self.tts.barge_in()
    }

    pub fn poll_audio_end(&mut self) -> Result<Option<SpeechEnd>, AudioError> {
        self.tts.poll_audio_end()
    }

    pub fn wait_for_audio_end(
        &mut self,
        max_polls: usize,
    ) -> Result<Option<SpeechEnd>, AudioError> {
        self.tts.wait_for_audio_end(max_polls)
    }

    pub fn status(&mut self) -> Result<HelperAudioStatus, AudioError> {
        self.tts.status()
    }

    pub fn voices(
        &mut self,
        language: Option<&str>,
        limit: Option<u32>,
    ) -> Result<SpeechVoiceList, TtsError> {
        self.tts.voices(language, limit)
    }
}

impl<C: HelperJsonlCall> SystemSpeechBridge for HelperSpeechBridge<C> {
    fn speak(&mut self, text: &str, voice: Option<&str>) -> Result<(), TtsError> {
        match self.tts.speak(text, voice) {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(error) => {
                self.last_error = Some(error.clone());
                Err(error)
            }
        }
    }

    fn stop(&mut self) {
        self.tts.stop();
        if let Some(error) = self.tts.take_last_error() {
            self.last_error = Some(error);
        }
    }
}
