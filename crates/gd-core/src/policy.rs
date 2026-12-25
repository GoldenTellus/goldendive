//! Engine run policy: cancellation, progress events, consent/confirmation hooks, budgets and hooks
//! for SafetyGate/egress/secret resolution. Everything defaults fail-closed or side-effect free.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use gd_platform::PlatformKind;
use gd_safety::{Approval, Caller, ConfirmDecision, EgressPolicy, Platform, RiskDecider};

use crate::ir::{ActionPlan, Condition, Step};
use crate::secret::SecretSource;

/// Cooperative cancellation for a running plan (checked between steps, waits and retries).
#[derive(Debug, Default)]
pub struct CancelToken {
    cancelled: AtomicBool,
    reason: Mutex<Option<String>>,
    notify: tokio::sync::Notify,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self, reason: impl Into<String>) {
        let reason = reason.into();
        if let Ok(mut slot) = self.reason.lock() {
            if slot.is_none() {
                *slot = Some(reason);
            }
        }
        self.cancelled.store(true, Ordering::SeqCst);
        self.notify.notify_waiters();
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
    pub fn reason(&self) -> Option<String> {
        self.reason.lock().ok().and_then(|r| r.clone())
    }
    /// Resolves once the token is cancelled; safe to drop when the caller stops waiting.
    pub async fn cancelled(&self) {
        loop {
            let notified = self.notify.notified();
            if self.is_cancelled() {
                return;
            }
            notified.await;
        }
    }
}

/// Drive mode consent/confirmation hook. Drive refuses to run without one.
pub trait ConsentHook: Send + Sync {
    /// Plan-level consent before any step.
    fn consent_plan(&self, _plan: &ActionPlan) -> bool {
        false
    }
    /// Per-step confirmation in drive mode.
    fn confirm_step(&self, _plan: &ActionPlan, _step: &Step, _reason: &str) -> ConfirmDecision {
        ConfirmDecision::Denied
    }
}

/// Explicit opt-in hook for tests/UI that already granted drive consent.
pub struct AllowAllConsent;

impl ConsentHook for AllowAllConsent {
    fn consent_plan(&self, _plan: &ActionPlan) -> bool {
        true
    }
    fn confirm_step(&self, _plan: &ActionPlan, _step: &Step, _reason: &str) -> ConfirmDecision {
        ConfirmDecision::Approved
    }
}

/// Fail-closed default (never grant drive consent on behalf of the user).
pub struct DenyAllConsent;

impl ConsentHook for DenyAllConsent {
    fn consent_plan(&self, _plan: &ActionPlan) -> bool {
        false
    }
}

/// App allowlist hook (per-client token or trust allowlist at the execution boundary).
pub trait AppAllowlist: Send + Sync {
    fn allows(&self, app: &str) -> bool;
}

/// Case-insensitive static allowlist.
#[derive(Debug, Clone, Default)]
pub struct StaticAllowlist {
    apps: Vec<String>,
}

impl StaticAllowlist {
    pub fn new(apps: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            apps: apps
                .into_iter()
                .map(|a| a.into().trim().to_ascii_lowercase())
                .collect(),
        }
    }
}

impl AppAllowlist for StaticAllowlist {
    fn allows(&self, app: &str) -> bool {
        let key = app.trim().to_ascii_lowercase();
        self.apps.iter().any(|allowed| allowed == &key)
    }
}

/// Egress allowlist pair (policy + caller identity).
#[derive(Clone, Copy)]
pub struct EgressHook<'a> {
    pub policy: &'a EgressPolicy,
    pub caller: &'a Caller,
}

/// Progress event emitted per plan/step; never contains args, typed text or secrets.
#[derive(Debug, Clone, PartialEq)]
pub enum EngineEvent {
    PlanStarted {
        plan_id: String,
        cursor: Option<String>,
        mode: gd_protocol::Mode,
        step_count: usize,
    },
    PlanFinished {
        plan_id: String,
        effect: crate::ir::ActionEffect,
        timed_out: bool,
        aborted: bool,
        steps_run: usize,
    },
    StepStarted {
        plan_id: String,
        step_id: String,
        op: String,
        index: usize,
    },
    StepFinished {
        plan_id: String,
        step_id: String,
        op: String,
        index: usize,
        effect: crate::ir::ActionEffect,
        ok: bool,
        route: Option<String>,
        error_code: Option<String>,
    },
    StepRetry {
        plan_id: String,
        step_id: String,
        attempt: u32,
        error_code: String,
        backoff_ms: u64,
    },
    WaitStarted {
        plan_id: String,
        step_id: Option<String>,
        condition: Condition,
        timeout_ms: u64,
    },
    WaitFinished {
        plan_id: String,
        step_id: Option<String>,
        outcome: crate::executor::WaitOutcome,
    },
    PlanCancelled {
        plan_id: String,
        reason: String,
    },
    Reset {
        plan_id: String,
        app: Option<String>,
        reason: String,
    },
}

pub trait EventSink: Send + Sync {
    fn emit(&self, event: &EngineEvent);
}

/// Sink that discards events (default).
pub struct NoopEvents;

impl EventSink for NoopEvents {
    fn emit(&self, _event: &EngineEvent) {}
}

/// In-memory event collector for tests and embedding callers.
#[derive(Debug, Default)]
pub struct CollectEvents {
    events: Mutex<Vec<EngineEvent>>,
}

impl CollectEvents {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn events(&self) -> Vec<EngineEvent> {
        self.events.lock().expect("events lock").clone()
    }
    pub fn take(&self) -> Vec<EngineEvent> {
        std::mem::take(&mut *self.events.lock().expect("events lock"))
    }
}

impl EventSink for CollectEvents {
    fn emit(&self, event: &EngineEvent) {
        self.events.lock().expect("events lock").push(event.clone());
    }
}

pub const DEFAULT_MAX_STEPS: usize = 64;
pub const DEFAULT_WAIT_TIMEOUT_MS: u64 = 8000;

/// Everything the engine needs beyond the plan and executor. `Default` matches the historical
/// `Engine::run` behavior (no retries, local safety decider, no consent for drive).
#[derive(Clone, Copy)]
pub struct RunOptions<'a> {
    pub max_steps: usize,
    pub max_duration_ms: Option<u64>,
    pub step_retries: u32,
    pub retry_backoff_ms: u64,
    pub events: Option<&'a dyn EventSink>,
    pub cancel: Option<&'a CancelToken>,
    pub approval: Option<&'a dyn Approval>,
    pub drive_consent: Option<&'a dyn ConsentHook>,
    pub secrets: Option<&'a dyn SecretSource>,
    pub platform: Platform,
    pub decider: Option<&'a dyn RiskDecider>,
    pub egress: Option<EgressHook<'a>>,
    pub app_allowlist: Option<&'a dyn AppAllowlist>,
    pub reset_on_finish: bool,
    pub refresh_frame: bool,
    pub safety_enabled: bool,
}

impl Default for RunOptions<'_> {
    fn default() -> Self {
        let platform = match PlatformKind::current() {
            PlatformKind::Macos => Platform::Macos,
            PlatformKind::Windows => Platform::Windows,
            PlatformKind::Linux => Platform::Linux,
        };
        Self {
            max_steps: DEFAULT_MAX_STEPS,
            max_duration_ms: None,
            step_retries: 0,
            retry_backoff_ms: 0,
            events: None,
            cancel: None,
            approval: None,
            drive_consent: None,
            secrets: None,
            platform,
            decider: None,
            egress: None,
            app_allowlist: None,
            reset_on_finish: true,
            refresh_frame: true,
            safety_enabled: true,
        }
    }
}

impl<'a> RunOptions<'a> {
    pub fn with_events(mut self, events: &'a dyn EventSink) -> Self {
        self.events = Some(events);
        self
    }
    pub fn with_cancel(mut self, cancel: &'a CancelToken) -> Self {
        self.cancel = Some(cancel);
        self
    }
    pub fn with_approval(mut self, approval: &'a dyn Approval) -> Self {
        self.approval = Some(approval);
        self
    }
    pub fn with_drive_consent(mut self, consent: &'a dyn ConsentHook) -> Self {
        self.drive_consent = Some(consent);
        self
    }
    pub fn with_secrets(mut self, secrets: &'a dyn SecretSource) -> Self {
        self.secrets = Some(secrets);
        self
    }
}

#[cfg(test)]
mod tests;
