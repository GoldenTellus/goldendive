#![allow(dead_code)]

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use gd_core::{
    CancelToken, CommandSink, Condition, ConsentHook, CoreError, CoreResult, Executor, Frame,
    FrameSource, Observation, QuerySource, Receipt, Step, Target, WaitOutcome,
};
use gd_safety::{Approval, ConfirmDecision, ConfirmRequest};

#[derive(Debug, Clone, PartialEq)]
pub struct DispatchRecord {
    pub op: String,
    pub target: Option<Target>,
    pub args: serde_json::Value,
    pub secret: Option<String>,
}

pub type DispatchCallback = Arc<dyn Fn(&str) + Send + Sync>;

pub struct RecordingExecutor {
    pub dispatched: Mutex<Vec<DispatchRecord>>,
    pub resets: Mutex<Vec<Option<String>>>,
    pub frame_calls: AtomicUsize,
    pub hash_calls: AtomicUsize,
    pub frame: Mutex<Frame>,
    pub frame_fail: Mutex<Option<&'static str>>,
    pub wait_outcomes: Mutex<VecDeque<WaitOutcome>>,
    pub wait_conditions: Mutex<Vec<Condition>>,
    pub wait_baselines: Mutex<Vec<Option<String>>>,
    pub wait_timeouts: Mutex<Vec<u64>>,
    pub fail: Mutex<VecDeque<CoreError>>,
    pub receipt: Mutex<Option<Receipt>>,
    pub on_fail_cancel: Mutex<Option<Arc<CancelToken>>>,
    pub on_dispatch: Mutex<Option<DispatchCallback>>,
    pub dispatch_delay_ms: AtomicU64,
}

impl RecordingExecutor {
    pub fn new() -> Self {
        Self {
            dispatched: Mutex::new(Vec::new()),
            resets: Mutex::new(Vec::new()),
            frame_calls: AtomicUsize::new(0),
            hash_calls: AtomicUsize::new(0),
            frame_fail: Mutex::new(None),
            frame: Mutex::new(Frame {
                seq: 1,
                width: 1280,
                height: 800,
                hash: "h1".into(),
                capture_id: None,
            }),
            wait_outcomes: Mutex::new(VecDeque::new()),
            wait_conditions: Mutex::new(Vec::new()),
            wait_baselines: Mutex::new(Vec::new()),
            wait_timeouts: Mutex::new(Vec::new()),
            fail: Mutex::new(VecDeque::new()),
            receipt: Mutex::new(None),
            on_fail_cancel: Mutex::new(None),
            on_dispatch: Mutex::new(None),
            dispatch_delay_ms: AtomicU64::new(0),
        }
    }
    pub fn set_on_dispatch(&self, callback: DispatchCallback) {
        *self.on_dispatch.lock().expect("lock") = Some(callback);
    }
    pub fn set_dispatch_delay_ms(&self, ms: u64) {
        self.dispatch_delay_ms.store(ms, Ordering::SeqCst);
    }
    pub fn fail_frame(&self, code: &'static str) {
        *self.frame_fail.lock().expect("lock") = Some(code);
    }
    pub fn set_frame(&self, seq: u32, width: u32, height: u32, capture_id: Option<&str>) {
        *self.frame.lock().expect("lock") = Frame {
            seq,
            width,
            height,
            hash: "h1".into(),
            capture_id: capture_id.map(str::to_string),
        };
    }
    pub fn fail_next(&self, code: &'static str, message: impl Into<String>) {
        self.fail
            .lock()
            .expect("lock")
            .push_back(CoreError::new(code, message));
    }
    pub fn queue_wait(&self, outcome: WaitOutcome) {
        self.wait_outcomes.lock().expect("lock").push_back(outcome);
    }
    pub fn set_receipt(&self, receipt: Receipt) {
        *self.receipt.lock().expect("lock") = Some(receipt);
    }
    pub fn dispatched(&self) -> Vec<DispatchRecord> {
        self.dispatched.lock().expect("lock").clone()
    }
    pub fn ops(&self) -> Vec<String> {
        self.dispatched().into_iter().map(|d| d.op).collect()
    }
    pub fn resets(&self) -> Vec<Option<String>> {
        self.resets.lock().expect("lock").clone()
    }
    pub fn wait_conditions(&self) -> Vec<Condition> {
        self.wait_conditions.lock().expect("lock").clone()
    }
    pub fn wait_baselines(&self) -> Vec<Option<String>> {
        self.wait_baselines.lock().expect("lock").clone()
    }
    pub fn wait_timeouts(&self) -> Vec<u64> {
        self.wait_timeouts.lock().expect("lock").clone()
    }
}

impl Default for RecordingExecutor {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl FrameSource for RecordingExecutor {
    async fn frame(&self, _app: Option<&str>) -> CoreResult<Frame> {
        self.frame_calls.fetch_add(1, Ordering::SeqCst);
        if let Some(code) = self.frame_fail.lock().expect("lock").take() {
            return Err(CoreError::new(code, "frame unavailable"));
        }
        Ok(self.frame.lock().expect("lock").clone())
    }
    async fn hash(&self, _app: Option<&str>) -> CoreResult<String> {
        self.hash_calls.fetch_add(1, Ordering::SeqCst);
        Ok(self.frame.lock().expect("lock").hash.clone())
    }
}

#[async_trait]
impl QuerySource for RecordingExecutor {
    async fn observe(&self, app: Option<&str>) -> CoreResult<Observation> {
        Ok(Observation {
            app: app.unwrap_or_default().to_string(),
            text: String::new(),
            frame_seq: Some(1),
        })
    }
}

impl RecordingExecutor {
    fn take_failure(&self) -> Option<CoreError> {
        let fail = self.fail.lock().expect("lock").pop_front();
        if fail.is_some() {
            if let Some(token) = self.on_fail_cancel.lock().expect("lock").clone() {
                token.cancel("steered during retry");
            }
        }
        fail
    }
    fn record(&self, step: &Step, secret: Option<String>) -> CoreResult<Receipt> {
        if let Some(err) = self.take_failure() {
            return Err(err);
        }
        self.dispatched.lock().expect("lock").push(DispatchRecord {
            op: step.op.clone(),
            target: step.target.clone(),
            args: step.args.clone(),
            secret,
        });
        if let Some(callback) = self.on_dispatch.lock().expect("lock").clone() {
            callback(&step.op);
        }
        if let Some(receipt) = self.receipt.lock().expect("lock").clone() {
            return Ok(receipt);
        }
        Ok(Receipt::confirmed("p", &step.step_id))
    }
    async fn delayed(&self, result: CoreResult<Receipt>) -> CoreResult<Receipt> {
        if result.is_ok() {
            let ms = self.dispatch_delay_ms.load(Ordering::SeqCst);
            if ms > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
            }
        }
        result
    }
}

#[async_trait]
impl CommandSink for RecordingExecutor {
    async fn dispatch(&self, _plan: &gd_core::ActionPlan, step: &Step) -> CoreResult<Receipt> {
        let result = self.record(step, None);
        self.delayed(result).await
    }
    async fn dispatch_secret(
        &self,
        _plan: &gd_core::ActionPlan,
        step: &Step,
        secret: &gd_core::SecretValue,
    ) -> CoreResult<Receipt> {
        let result = self.record(step, Some(secret.expose().to_string()));
        self.delayed(result).await
    }
    async fn reset(&self, app: Option<&str>) {
        self.resets
            .lock()
            .expect("lock")
            .push(app.map(str::to_string));
    }
}

#[async_trait]
impl Executor for RecordingExecutor {
    async fn wait_until(&self, cond: &Condition, timeout_ms: u64) -> CoreResult<WaitOutcome> {
        self.wait_conditions
            .lock()
            .expect("lock")
            .push(cond.clone());
        self.wait_timeouts.lock().expect("lock").push(timeout_ms);
        Ok(self
            .wait_outcomes
            .lock()
            .expect("lock")
            .pop_front()
            .unwrap_or(WaitOutcome::Matched))
    }
    async fn wait_until_with_baseline(
        &self,
        cond: &Condition,
        timeout_ms: u64,
        baseline: Option<&str>,
    ) -> CoreResult<WaitOutcome> {
        self.wait_baselines
            .lock()
            .expect("lock")
            .push(baseline.map(str::to_string));
        self.wait_until(cond, timeout_ms).await
    }
    async fn quit(&self, _app: &str, _timeout_ms: u64) -> CoreResult<()> {
        Ok(())
    }
}

pub struct FixedApproval {
    pub decision: ConfirmDecision,
    pub calls: AtomicUsize,
}

impl FixedApproval {
    pub fn new(decision: ConfirmDecision) -> Self {
        Self {
            decision,
            calls: AtomicUsize::new(0),
        }
    }
}

impl Approval for FixedApproval {
    fn confirm(&self, _request: &ConfirmRequest) -> ConfirmDecision {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.decision
    }
}

pub struct FixedConsent {
    pub plan: bool,
    pub step: ConfirmDecision,
    pub reasons: Mutex<Vec<String>>,
}

impl FixedConsent {
    pub fn new(plan: bool, step: ConfirmDecision) -> Self {
        Self {
            plan,
            step,
            reasons: Mutex::new(Vec::new()),
        }
    }
}

impl ConsentHook for FixedConsent {
    fn consent_plan(&self, _plan: &gd_core::ActionPlan) -> bool {
        self.plan
    }
    fn confirm_step(
        &self,
        _plan: &gd_core::ActionPlan,
        _step: &Step,
        reason: &str,
    ) -> ConfirmDecision {
        self.reasons.lock().expect("lock").push(reason.to_string());
        self.step
    }
}
