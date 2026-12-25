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
        let redactor = self.redactor();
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
            push_turn(&mut state.turns, turn, &redactor);
        }
        drop(guard);
        Some(self.outcome(runner_state, events))
    }

    /// Start a voice session (idempotent while already running). Rejects start
    /// when the factory reports missing helper/config/key/STT errors.
    pub fn start(&self, request: VoiceStartRequest) -> Result<VoiceOutcomeView, VoiceError> {
        let validated = request.validate()?;
        let redactor = self.redactor();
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
        guard.taken.clear();
        let mut engine = engine;
        let events = engine.start();
        let state = engine.state();
        let turns = engine.take_pending_turns();
        for turn in &turns {
            push_turn(&mut guard.turns, turn, &redactor);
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
    /// Drained turns are archived (bounded) so the UI can dispatch one by id
    /// after collecting them.
    pub fn take_turns(&self) -> Vec<VoiceTurnView> {
        let redactor = self.redactor();
        let mut guard = self.lock_state();
        let state = &mut *guard;
        if let Some(engine) = state.engine.as_deref_mut() {
            let turns = engine.take_pending_turns();
            for turn in &turns {
                push_turn(&mut state.turns, turn, &redactor);
            }
        }
        let drained: Vec<QueuedTurn> = state.turns.drain(..).take(MAX_PENDING_TURNS).collect();
        let views = drained.iter().map(|turn| turn.view.clone()).collect();
        for turn in drained {
            archive_turn(&mut state.taken, turn);
        }
        views
    }

    /// Select turns for dispatch without losing them on validation errors.
    /// When `turn_ids` is set, lookup checks pending then the bounded archive.
    pub(crate) fn take_turns_for_dispatch(
        &self,
        turn_ids: Option<&[u64]>,
        limit: usize,
    ) -> Result<Vec<QueuedTurn>, VoiceError> {
        let redactor = self.redactor();
        let mut guard = self.lock_state();
        let state = &mut *guard;
        if let Some(engine) = state.engine.as_deref_mut() {
            let turns = engine.take_pending_turns();
            for turn in &turns {
                push_turn(&mut state.turns, turn, &redactor);
            }
        }
        let selected: Vec<QueuedTurn> = match turn_ids {
            Some(ids) => {
                let mut chosen = Vec::with_capacity(ids.len());
                for id in ids {
                    let item = state
                        .turns
                        .iter()
                        .find(|turn| turn.view.utterance_id == *id)
                        .or_else(|| {
                            state
                                .taken
                                .iter()
                                .find(|turn| turn.view.utterance_id == *id)
                        })
                        .cloned()
                        .ok_or_else(|| {
                            VoiceError::new(
                                404,
                                "turn_not_found",
                                format!("voice turn {id} is not pending or recently collected"),
                            )
                        })?;
                    chosen.push(item);
                }
                chosen
            }
            None => state.turns.iter().take(limit).cloned().collect(),
        };
        if selected.is_empty() {
            return Err(VoiceError::conflict(
                "no_pending_turns",
                "no finalized voice turns are pending; speak a turn first",
            ));
        }
        for turn in &selected {
            validate_dispatch_turn(turn)?;
        }
        for turn in &selected {
            let id = turn.view.utterance_id;
            if let Some(index) = state
                .turns
                .iter()
                .position(|item| item.view.utterance_id == id)
            {
                state.turns.remove(index);
            }
            archive_turn(&mut state.taken, turn.clone());
        }
        Ok(selected)
    }

    /// Drop an archived turn once dispatch returned a session task.
    pub(crate) fn confirm_turn_dispatched(&self, utterance_id: u64) {
        let mut guard = self.lock_state();
        guard
            .taken
            .retain(|turn| turn.view.utterance_id != utterance_id);
    }
}

fn validate_dispatch_turn(turn: &QueuedTurn) -> Result<(), VoiceError> {
    if turn.view.text.trim().is_empty() {
        return Err(VoiceError::invalid_args(format!(
            "voice turn {} transcript is empty",
            turn.view.utterance_id
        )));
    }
    if turn.original_chars > MAX_TURN_CHARS {
        return Err(VoiceError::invalid_args(format!(
            "voice turn {} transcript has {} chars, max is {MAX_TURN_CHARS}",
            turn.view.utterance_id, turn.original_chars
        )));
    }
    Ok(())
}
