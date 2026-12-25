//! `VoiceService`: Tauri-managed voice state over an injectable engine factory.
//!
//! The service owns at most one active `VoiceEngine` behind a mutex and never
//! auto-starts on app launch. Helper auth is shared with `HelperManager`; BYOK
//! provider config is resolved from `StatePaths::current().config_dir/config.json`
//! and keys are read from the process environment only. Public methods are
//! callable directly in tests without an `AppHandle`.

mod ops;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};

use gd_config::{ProcessEnv, SecretEnv};
use gd_live::{VoiceRunnerEvent, VoiceRunnerState, VoiceTurn};
use gd_platform::StatePaths;

use crate::helper::SharedHelperAuth;
use crate::probe::{self, HelperHealth};
use crate::session::redact::Redactor;
use crate::voice::config::{provider_secret_values, EnvLookup};
use crate::voice::engine::VoiceEngine;
use crate::voice::error::VoiceError;
use crate::voice::factory::{
    build_production_engine, production_helper_probe, ProductionOptions, HELPER_PROBE_TIMEOUT,
};
use crate::voice::runner_view::map_runner_event;
use crate::voice::types::{
    VoiceEventView, VoiceOutcomeView, VoiceStartRequest, VoiceStatusView, VoiceTurnView,
    MAX_PENDING_TURNS, MAX_TAKEN_TURNS, MAX_TURN_CHARS,
};
use crate::voice::view::{bound_events, state_name, voice_turn_view};

/// Creates one engine per start request (production factory or test fake).
pub type EngineFactory =
    Arc<dyn Fn(&VoiceStartRequest) -> Result<Box<dyn VoiceEngine>, VoiceError> + Send + Sync>;

/// Read-only helper health probe used by `status()` when no engine is active.
pub type HelperProbe = Arc<dyn Fn() -> HelperHealth + Send + Sync>;

/// Dynamic secret source for redacting errors/events (helper token + provider keys).
pub type SecretSource = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

/// Bounded, redacted pending turn with the original character count so
/// dispatch can reject overlong transcripts before they are truncated.
#[derive(Debug, Clone)]
pub(crate) struct QueuedTurn {
    pub(crate) view: VoiceTurnView,
    pub(crate) original_chars: usize,
}

struct ServiceState {
    engine: Option<Box<dyn VoiceEngine>>,
    mode: Option<String>,
    turns: VecDeque<QueuedTurn>,
    /// Turns drained by `take_turns` (bounded) so dispatch-by-id works after
    /// the UI collected them; removed only when dispatch returns a task.
    taken: VecDeque<QueuedTurn>,
}

pub struct VoiceService {
    state: Mutex<ServiceState>,
    factory: EngineFactory,
    helper_probe: HelperProbe,
    secrets: SecretSource,
}

impl VoiceService {
    /// Real desktop service with env/default helper socket semantics.
    pub fn from_environment() -> Self {
        Self::from_environment_with_auth(SharedHelperAuth::new())
    }

    /// Real desktop service driven by the shared in-memory auth of a helper
    /// started by this app (falling back to env/default socket when none is owned).
    pub fn from_environment_with_auth(auth: SharedHelperAuth) -> Self {
        let config_path = StatePaths::current().map(|paths| paths.config_dir.join("config.json"));
        let env: EnvLookup = Arc::new(|name: &str| ProcessEnv.get(name));
        let factory_auth = auth.clone();
        let factory_config = config_path.clone();
        let factory_env = Arc::clone(&env);
        let factory: EngineFactory = Arc::new(move |request| {
            let options = ProductionOptions {
                auth: factory_auth.clone(),
                config_path: factory_config.clone(),
                env: Arc::clone(&factory_env),
                default_socket: probe::default_helper_socket_path(),
                env_token: probe::env_helper_token(),
                probe_timeout: HELPER_PROBE_TIMEOUT,
            };
            build_production_engine(&options, request)
        });
        let probe_auth = auth.clone();
        let helper_probe: HelperProbe = Arc::new(move || production_helper_probe(&probe_auth));
        let secret_auth = auth;
        let secret_config = config_path;
        let secret_env = env;
        let secrets: SecretSource = Arc::new(move || {
            let mut values = Vec::new();
            if let Some(helper) = secret_auth.snapshot() {
                values.push(helper.token);
            }
            if let Some(path) = &secret_config {
                values.extend(provider_secret_values(path, &secret_env));
            }
            values
        });
        Self::with_secret_source(factory, helper_probe, secrets)
    }

    /// Hermetic constructor (tests inject a fake factory/probe; no secrets).
    pub fn new(factory: EngineFactory, helper_probe: HelperProbe) -> Self {
        Self::with_secret_source(factory, helper_probe, Arc::new(Vec::new))
    }

    pub fn with_secret_source(
        factory: EngineFactory,
        helper_probe: HelperProbe,
        secrets: SecretSource,
    ) -> Self {
        Self {
            state: Mutex::new(ServiceState {
                engine: None,
                mode: None,
                turns: VecDeque::new(),
                taken: VecDeque::new(),
            }),
            factory,
            helper_probe,
            secrets,
        }
    }

    fn lock_state(&self) -> MutexGuard<'_, ServiceState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(crate) fn redactor(&self) -> Redactor {
        Redactor::new((self.secrets)())
    }

    fn sanitize_error(&self, error: VoiceError) -> VoiceError {
        error.sanitized(&self.redactor())
    }

    fn outcome(&self, state: VoiceRunnerState, events: Vec<VoiceRunnerEvent>) -> VoiceOutcomeView {
        let redactor = self.redactor();
        let mapped: Vec<VoiceEventView> = events
            .iter()
            .map(|event| map_runner_event(state, event, &redactor))
            .collect();
        VoiceOutcomeView {
            status: self.status(),
            events: bound_events(mapped),
        }
    }

    /// Current voice status; probes helper health read-only when idle.
    pub fn status(&self) -> VoiceStatusView {
        let (engine, mode, pending_turns) = {
            let guard = self.lock_state();
            let detail = guard
                .engine
                .as_ref()
                .map(|engine| (engine.state(), engine.is_muted(), engine.helper_available()));
            (detail, guard.mode.clone(), guard.turns.len())
        };
        match engine {
            Some((state, muted, helper_available)) => VoiceStatusView {
                state: state_name(state).to_string(),
                active: state == VoiceRunnerState::Running,
                muted,
                helper_available,
                helper_code: None,
                engine_ready: true,
                mode,
                pending_turns,
            },
            None => {
                let health = (self.helper_probe)();
                VoiceStatusView {
                    state: "idle".into(),
                    active: false,
                    muted: false,
                    helper_available: health.available,
                    helper_code: Some(health.code),
                    engine_ready: false,
                    mode,
                    pending_turns,
                }
            }
        }
    }
}

fn queued_turn(turn: &VoiceTurn, redactor: &Redactor) -> QueuedTurn {
    let mut view = voice_turn_view(turn);
    view.text = redactor.sanitize_bounded(&view.text, MAX_TURN_CHARS);
    QueuedTurn {
        view,
        original_chars: turn.text.chars().count(),
    }
}

pub(crate) fn push_turn(
    queue: &mut VecDeque<QueuedTurn>,
    turn: &VoiceTurn,
    redactor: &Redactor,
) {
    while queue.len() >= MAX_PENDING_TURNS {
        queue.pop_front();
    }
    queue.push_back(queued_turn(turn, redactor));
}

pub(crate) fn archive_turn(queue: &mut VecDeque<QueuedTurn>, turn: QueuedTurn) {
    let id = turn.view.utterance_id;
    queue.retain(|item| item.view.utterance_id != id);
    while queue.len() >= MAX_TAKEN_TURNS {
        queue.pop_front();
    }
    queue.push_back(turn);
}
