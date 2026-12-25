//! Bridge from final voice transcripts to the `gd-agent` / `gd-core` pipeline.
//!
//! Voice turns are routed through instant-shortcut dedup first; everything else is
//! handed to `gd_agent::run_session` with a caller-supplied planner and executor.
//! The bridge never fabricates success: outcomes are the real session outcomes
//! (including planner/mapping/executor error stop reasons), and the caller controls
//! `SessionConfig` (mode/limits/timeout).

use gd_agent::{run_session, Planner, SessionConfig, SessionOutcome};
use gd_core::Executor;
use gd_stt::{match_instant, InstantMatcher};

/// Default maximum characters accepted from a single voice turn.
pub const DEFAULT_MAX_VOICE_TURN_CHARS: usize = 2_000;

/// Where a final transcript came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranscriptSource {
    LocalAsr,
    ProviderRealtime,
    PushToTalk,
}

impl TranscriptSource {
    pub fn id(self) -> &'static str {
        match self {
            Self::LocalAsr => "local_asr",
            Self::ProviderRealtime => "provider_realtime",
            Self::PushToTalk => "push_to_talk",
        }
    }
}

/// A final voice transcript ready to be routed to the agent/planner pipeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceTurn {
    pub utterance_id: u64,
    pub text: String,
    pub source: TranscriptSource,
    pub at_ms: u64,
}

impl VoiceTurn {
    pub fn new(
        utterance_id: u64,
        text: impl Into<String>,
        source: TranscriptSource,
        at_ms: u64,
    ) -> Self {
        Self {
            utterance_id,
            text: text.into(),
            source,
            at_ms,
        }
    }

    pub fn trimmed(&self) -> &str {
        self.text.trim()
    }
}

/// Routing decision for a voice turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoutedVoiceTurn {
    Empty,
    TooLong {
        chars: usize,
        max: usize,
    },
    Instant {
        command: &'static str,
    },
    /// Repeat of an instant shortcut inside the dedup window; dropped.
    SuppressedInstant {
        command: &'static str,
    },
    Planner {
        instruction: String,
    },
}

/// Routes final transcripts: instant shortcuts (with repeat window) or planner text.
#[derive(Debug, Clone)]
pub struct VoiceTurnRouter {
    matcher: InstantMatcher,
    max_chars: usize,
}

impl Default for VoiceTurnRouter {
    fn default() -> Self {
        Self::new()
    }
}

impl VoiceTurnRouter {
    pub fn new() -> Self {
        Self {
            matcher: InstantMatcher::default(),
            max_chars: DEFAULT_MAX_VOICE_TURN_CHARS,
        }
    }

    pub fn with_instant_window_ms(mut self, window_ms: u64) -> Self {
        self.matcher = InstantMatcher::new(window_ms);
        self
    }

    pub fn with_max_chars(mut self, max_chars: usize) -> Self {
        self.max_chars = max_chars;
        self
    }

    pub fn max_chars(&self) -> usize {
        self.max_chars
    }

    pub fn route(&mut self, turn: &VoiceTurn) -> RoutedVoiceTurn {
        let text = turn.text.trim();
        if text.is_empty() {
            return RoutedVoiceTurn::Empty;
        }
        let chars = text.chars().count();
        if chars > self.max_chars {
            return RoutedVoiceTurn::TooLong {
                chars,
                max: self.max_chars,
            };
        }
        if let Some(trigger) = match_instant(text) {
            if self.matcher.match_text(text, turn.at_ms).is_some() {
                return RoutedVoiceTurn::Instant { command: trigger };
            }
            return RoutedVoiceTurn::SuppressedInstant { command: trigger };
        }
        RoutedVoiceTurn::Planner {
            instruction: text.to_string(),
        }
    }
}

/// Events emitted while a voice turn is dispatched.
#[derive(Debug, Clone, PartialEq)]
pub enum VoiceAgentEvent {
    TranscriptAccepted {
        utterance_id: u64,
        source: TranscriptSource,
        text: String,
    },
    Rejected {
        utterance_id: u64,
        reason: String,
    },
    InstantCommand {
        utterance_id: u64,
        command: String,
    },
    InstantSuppressed {
        utterance_id: u64,
        command: String,
    },
    PlannerStarted {
        utterance_id: u64,
        instruction: String,
    },
    AgentOutcome {
        utterance_id: u64,
        outcome: SessionOutcome,
    },
}

/// Sink trait for dispatching events to UI/trace/planner bridges.
pub trait VoiceEventSink {
    fn emit(&mut self, event: VoiceAgentEvent);
}

/// In-memory event sink useful in tests and adapters.
#[derive(Debug, Default, Clone)]
pub struct VecEventSink {
    events: Vec<VoiceAgentEvent>,
}

impl VecEventSink {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn events(&self) -> &[VoiceAgentEvent] {
        &self.events
    }

    pub fn take(&mut self) -> Vec<VoiceAgentEvent> {
        std::mem::take(&mut self.events)
    }
}

impl VoiceEventSink for VecEventSink {
    fn emit(&mut self, event: VoiceAgentEvent) {
        self.events.push(event);
    }
}

/// Result of dispatching one voice turn.
#[derive(Debug, Clone, PartialEq)]
pub enum VoiceAgentOutcome {
    Empty,
    TooLong { chars: usize, max: usize },
    Instant { command: String },
    SuppressedInstant { command: String },
    Agent(SessionOutcome),
}

/// Route and dispatch a final voice transcript.
///
/// Instant shortcuts return without invoking the planner; planner turns run the
/// real `gd_agent::run_session` loop against the supplied executor. Planner,
/// mapping and executor failures are surfaced verbatim in the returned outcome.
pub async fn dispatch_voice_turn(
    router: &mut VoiceTurnRouter,
    planner: &mut dyn Planner,
    executor: &dyn Executor,
    config: &SessionConfig,
    turn: &VoiceTurn,
    sink: &mut dyn VoiceEventSink,
) -> VoiceAgentOutcome {
    match router.route(turn) {
        RoutedVoiceTurn::Empty => {
            sink.emit(VoiceAgentEvent::Rejected {
                utterance_id: turn.utterance_id,
                reason: "empty transcript".into(),
            });
            VoiceAgentOutcome::Empty
        }
        RoutedVoiceTurn::TooLong { chars, max } => {
            sink.emit(VoiceAgentEvent::Rejected {
                utterance_id: turn.utterance_id,
                reason: format!("transcript has {chars} chars, max is {max}"),
            });
            VoiceAgentOutcome::TooLong { chars, max }
        }
        RoutedVoiceTurn::Instant { command } => {
            sink.emit(VoiceAgentEvent::TranscriptAccepted {
                utterance_id: turn.utterance_id,
                source: turn.source,
                text: turn.text.clone(),
            });
            sink.emit(VoiceAgentEvent::InstantCommand {
                utterance_id: turn.utterance_id,
                command: command.to_string(),
            });
            VoiceAgentOutcome::Instant {
                command: command.to_string(),
            }
        }
        RoutedVoiceTurn::SuppressedInstant { command } => {
            sink.emit(VoiceAgentEvent::InstantSuppressed {
                utterance_id: turn.utterance_id,
                command: command.to_string(),
            });
            VoiceAgentOutcome::SuppressedInstant {
                command: command.to_string(),
            }
        }
        RoutedVoiceTurn::Planner { instruction } => {
            sink.emit(VoiceAgentEvent::TranscriptAccepted {
                utterance_id: turn.utterance_id,
                source: turn.source,
                text: turn.text.clone(),
            });
            sink.emit(VoiceAgentEvent::PlannerStarted {
                utterance_id: turn.utterance_id,
                instruction: instruction.clone(),
            });
            let outcome = run_session(planner, executor, &instruction, config).await;
            sink.emit(VoiceAgentEvent::AgentOutcome {
                utterance_id: turn.utterance_id,
                outcome: outcome.clone(),
            });
            VoiceAgentOutcome::Agent(outcome)
        }
    }
}
