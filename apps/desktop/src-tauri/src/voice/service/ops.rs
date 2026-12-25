//! Public voice service operations (callable without `AppHandle`).

use gd_live::VoiceRunnerState;
use gd_stt::MAX_TTS_CHARS;

use super::*;

fn validate_speak_text(text: &str) -> Result<(), VoiceError> {
    if text.trim().is_empty() {
        return Err(VoiceError::invalid_args("speak text must not be empty"));
    }
    let chars = text.chars().count();
    if chars > MAX_TTS_CHARS {
        return Err(VoiceError::invalid_args(format!(
            "speak text has {chars} chars, max is {MAX_TTS_CHARS}"
        )));
    }
    if text
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return Err(VoiceError::invalid_args(
            "speak text contains control characters",
        ));
    }
    Ok(())
}

impl VoiceService {
    fn empty_outcome(&self) -> VoiceOutcomeView {
        VoiceOutcomeView {
            status: self.status(),
            events: Vec::new(),
        }
    }

    fn action(
        &self,
        allow_stopped: bool,
        work: impl FnOnce(&mut dyn VoiceEngine) -> Vec<VoiceRunnerEvent>,
    ) -> Option<VoiceOutcomeView> {
        let mut guard = self.lock_state();
        let state = &mut *guard;
        let engine = state.engine.as_deref_mut()?;
        if !allow_stopped && engine.state() == VoiceRunnerState::Stopped {
            return None;
        }
        let events = work(engine);
        let runner_state = engine.state();
        let turns = engine.take_pending_turns();
        for turn in &turns {
            push_turn(&mut state.turns, turn);
        }
        drop(guard);
        Some(self.outcome(runner_state, events))
    }

    /// Start a voice session (idempotent while already running). Rejects start
    /// when the factory reports missing helper/config/key/STT errors.
    pub fn start(&self, request: VoiceStartRequest) -> Result<VoiceOutcomeView, VoiceError> {
        let validated = request.validate()?;
        let mut guard = self.lock_state();
        if guard
            .engine
            .as_ref()
            .is_some_and(|engine| engine.state() == VoiceRunnerState::Running)
        {
            drop(guard);
            return Ok(self.empty_outcome());
        }
        let engine = match (self.factory)(&request) {
            Ok(engine) => engine,
            Err(error) => return Err(self.sanitize_error(error)),
        };
        if let Some(mut old) = guard.engine.take() {
            let _ = old.stop();
        }
        guard.turns.clear();
        let mut engine = engine;
        let events = engine.start();
        let state = engine.state();
        let turns = engine.take_pending_turns();
        for turn in &turns {
            push_turn(&mut guard.turns, turn);
        }
        guard.mode = Some(validated.mode.id().to_string());
        guard.engine = Some(engine);
        drop(guard);
        Ok(self.outcome(state, events))
    }

    /// Poll capture frames through the pipeline. Idle returns an empty outcome.
    pub fn poll(&self) -> VoiceOutcomeView {
        self.action(true, |engine| engine.poll())
            .unwrap_or_else(|| self.empty_outcome())
    }

    /// Gracefully stop capture/TTS/playback. Idempotent once stopped.
    pub fn stop(&self) -> VoiceOutcomeView {
        self.action(false, |engine| engine.stop())
            .unwrap_or_else(|| self.empty_outcome())
    }

    /// Cancel capture/utterance/TTS/playback immediately. Idempotent once stopped.
    pub fn cancel(&self) -> VoiceOutcomeView {
        self.action(false, |engine| engine.cancel())
            .unwrap_or_else(|| self.empty_outcome())
    }

    /// Press/release push-to-talk. Idle is a no-op with empty events.
    pub fn set_ptt(&self, pressed: bool) -> VoiceOutcomeView {
        self.action(true, |engine| engine.set_ptt(pressed))
            .unwrap_or_else(|| self.empty_outcome())
    }

    /// Speak bounded text through helper AVSpeech TTS (fake-TTS fallback on helper loss).
    pub fn speak(&self, text: &str) -> Result<VoiceOutcomeView, VoiceError> {
        validate_speak_text(text)?;
        self.action(true, |engine| engine.speak(text))
            .ok_or_else(|| {
                VoiceError::conflict("voice_not_started", "voice session is not started")
            })
    }

    /// Drain bounded pending agent turns (drops oldest beyond `MAX_PENDING_TURNS`).
    pub fn take_turns(&self) -> Vec<VoiceTurnView> {
        let mut guard = self.lock_state();
        let state = &mut *guard;
        if let Some(engine) = state.engine.as_deref_mut() {
            let turns = engine.take_pending_turns();
            for turn in &turns {
                push_turn(&mut state.turns, turn);
            }
        }
        state.turns.drain(..).take(MAX_PENDING_TURNS).collect()
    }
}
