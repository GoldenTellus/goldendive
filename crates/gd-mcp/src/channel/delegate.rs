//! Delegate run state machine and decider wiring (Claude Code / Antigravity).
//!
//! Foundation only: timeouts and verdict/standby semantics are real and tested,
//! but no live Claude Code/Antigravity CLI process is spawned in CI.
use std::time::{Duration, Instant};

use crate::channel::status::{DelegateOutcome, DelegateVerdict};
use crate::channel::types::{ChannelConfig, MAX_DELEGATE_TEXT_CHARS};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DelegateState {
    Running,
    Standby,
    Done,
    NotDone,
    Timeout,
    Stopped,
    Error,
}

impl DelegateState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Standby => "standby",
            Self::Done => "done",
            Self::NotDone => "not_done",
            Self::Timeout => "timeout",
            Self::Stopped => "stopped",
            Self::Error => "error",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DelegateError {
    pub code: &'static str,
    pub message: String,
}

impl DelegateError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// One delegated run: idle watch (180 s), stdio hard limit (15 min), reply
/// verdict and standby window (150 s).
#[derive(Debug, Clone)]
pub struct DelegateRun {
    run_id: String,
    channel_id: String,
    thread_id: Option<String>,
    idle_timeout: Duration,
    standby_timeout: Duration,
    started_at: Instant,
    last_activity: Instant,
    hard_deadline: Instant,
    state: DelegateState,
    standby_until: Option<Instant>,
    outcome: Option<DelegateOutcome>,
    tool_calls: u64,
}

impl DelegateRun {
    pub fn new(
        run_id: impl Into<String>,
        channel_id: impl Into<String>,
        thread_id: Option<String>,
        config: &ChannelConfig,
        now: Instant,
    ) -> Self {
        Self {
            run_id: run_id.into(),
            channel_id: channel_id.into(),
            thread_id,
            idle_timeout: config.idle_timeout,
            standby_timeout: config.standby_timeout,
            started_at: now,
            last_activity: now,
            hard_deadline: now + config.stdio_timeout,
            state: DelegateState::Running,
            standby_until: None,
            outcome: None,
            tool_calls: 0,
        }
    }

    pub fn run_id(&self) -> &str {
        &self.run_id
    }

    pub fn channel_id(&self) -> &str {
        &self.channel_id
    }

    pub fn thread_id(&self) -> Option<&str> {
        self.thread_id.as_deref()
    }

    pub fn state(&self) -> DelegateState {
        self.state
    }

    pub fn tool_calls(&self) -> u64 {
        self.tool_calls
    }

    pub fn outcome(&self) -> Option<&DelegateOutcome> {
        self.outcome.as_ref()
    }

    /// Record a tool call started by the agent (resets the idle watchdog).
    pub fn tool_called(&mut self, now: Instant) -> Result<(), DelegateError> {
        if self.state != DelegateState::Running {
            return Err(DelegateError::new(
                "delegate_finished",
                "delegate run is no longer running",
            ));
        }
        self.tool_calls = self.tool_calls.saturating_add(1);
        self.last_activity = now;
        Ok(())
    }

    /// Accept the agent's `reply` call; `standby` opens the 150 s wait window.
    pub fn reply(
        &mut self,
        run_id: &str,
        text: &str,
        done: bool,
        standby: bool,
        now: Instant,
    ) -> Result<DelegateOutcome, DelegateError> {
        if run_id != self.run_id {
            return Err(DelegateError::new(
                "run_mismatch",
                "reply run_id does not match this delegate run",
            ));
        }
        if self.outcome.is_some() {
            return Err(DelegateError::new(
                "delegate_finished",
                "delegate run already has an outcome",
            ));
        }
        let elapsed_ms = now
            .saturating_duration_since(self.started_at)
            .as_millis()
            .min(u128::from(u64::MAX)) as u64;
        let verdict = if done {
            DelegateVerdict::Done
        } else {
            DelegateVerdict::NotDone
        };
        let outcome = DelegateOutcome {
            run_id: self.run_id.clone(),
            channel_id: self.channel_id.clone(),
            verdict,
            ok: done,
            text: sanitize_text(text),
            code: if done {
                None
            } else {
                Some("delegate_not_done")
            },
            elapsed_ms,
            standby,
        };
        self.outcome = Some(outcome.clone());
        if standby {
            self.state = DelegateState::Standby;
            self.standby_until = Some(now + self.standby_timeout);
        } else {
            self.state = if done {
                DelegateState::Done
            } else {
                DelegateState::NotDone
            };
        }
        Ok(outcome)
    }

    /// Stop the run (user stop wins over a still-running agent).
    pub fn stop(&mut self, now: Instant) -> DelegateOutcome {
        if let Some(outcome) = &self.outcome {
            return outcome.clone();
        }
        let outcome = DelegateOutcome {
            run_id: self.run_id.clone(),
            channel_id: self.channel_id.clone(),
            verdict: DelegateVerdict::Stopped,
            ok: false,
            text: "(Stopped by the user before finishing.)".into(),
            code: Some("delegate_stopped"),
            elapsed_ms: now
                .saturating_duration_since(self.started_at)
                .as_millis()
                .min(u128::from(u64::MAX)) as u64,
            standby: false,
        };
        self.state = DelegateState::Stopped;
        self.standby_until = None;
        self.outcome = Some(outcome.clone());
        outcome
    }

    /// Fail the run with a structured backend/stdio error.
    pub fn fail(&mut self, now: Instant, code: &'static str, message: &str) -> DelegateOutcome {
        if let Some(outcome) = &self.outcome {
            return outcome.clone();
        }
        let outcome = DelegateOutcome {
            run_id: self.run_id.clone(),
            channel_id: self.channel_id.clone(),
            verdict: DelegateVerdict::Error,
            ok: false,
            text: sanitize_text(message),
            code: Some(code),
            elapsed_ms: now
                .saturating_duration_since(self.started_at)
                .as_millis()
                .min(u128::from(u64::MAX)) as u64,
            standby: false,
        };
        self.state = DelegateState::Error;
        self.standby_until = None;
        self.outcome = Some(outcome.clone());
        outcome
    }

    fn timeout(&mut self, now: Instant, code: &'static str, message: &str) -> DelegateOutcome {
        let outcome = DelegateOutcome {
            run_id: self.run_id.clone(),
            channel_id: self.channel_id.clone(),
            verdict: DelegateVerdict::Timeout,
            ok: false,
            text: sanitize_text(message),
            code: Some(code),
            elapsed_ms: now
                .saturating_duration_since(self.started_at)
                .as_millis()
                .min(u128::from(u64::MAX)) as u64,
            standby: false,
        };
        self.state = DelegateState::Timeout;
        self.standby_until = None;
        self.outcome = Some(outcome.clone());
        outcome
    }

    /// Advance timers: idle 180 s / stdio 15 min while running, standby 150 s
    /// ends the wait window. Returns the new terminal outcome when one occurs.
    pub fn tick(&mut self, now: Instant) -> Option<DelegateOutcome> {
        if self.outcome.is_none() {
            if now >= self.hard_deadline {
                return Some(self.timeout(now, "delegate_stdio_timeout", "Channel stdio timeout."));
            }
            if now.saturating_duration_since(self.last_activity) >= self.idle_timeout {
                return Some(self.timeout(
                    now,
                    "delegate_idle_timeout",
                    "The channel agent stopped answering.",
                ));
            }
            return None;
        }
        if self.state == DelegateState::Standby
            && self.standby_until.is_some_and(|deadline| now >= deadline)
        {
            self.standby_until = None;
            if let Some(outcome) = self.outcome.as_mut() {
                outcome.standby = false;
                self.state = if outcome.ok {
                    DelegateState::Done
                } else {
                    DelegateState::NotDone
                };
            }
        }
        None
    }

    /// Whether the 150 s standby window is still open.
    pub fn standby_active(&self, now: Instant) -> bool {
        self.state == DelegateState::Standby && self.standby_until.is_some_and(|d| now < d)
    }
}

fn sanitize_text(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .take(MAX_DELEGATE_TEXT_CHARS)
        .collect()
}
