use std::collections::VecDeque;
use std::sync::Mutex;

use async_trait::async_trait;

use crate::executor::{
    CommandSink, CoreError, CoreResult, Executor, Frame, FrameSource, Observation, QuerySource,
    WaitOutcome,
};
use crate::ir::{ActionPlan, Condition, Receipt, Step};
use crate::secret::SecretValue;

/// Scriptable in-memory executor used by unit tests and fake harnesses.
#[derive(Debug)]
pub struct FakeExecutor {
    dispatched: Mutex<Vec<String>>,
    receipts: Mutex<VecDeque<Receipt>>,
    fail: Mutex<Option<&'static str>>,
    wait_outcome: Mutex<WaitOutcome>,
    conditions: Mutex<Vec<Condition>>,
    wait_baselines: Mutex<Vec<Option<String>>>,
    observe_text: Mutex<String>,
    frame_hash: Mutex<String>,
    capture_id: Mutex<Option<String>>,
    frame_seq: Mutex<u32>,
    secrets_seen: Mutex<Vec<String>>,
    resets: Mutex<Vec<Option<String>>>,
}

impl Default for FakeExecutor {
    fn default() -> Self {
        Self {
            dispatched: Mutex::new(Vec::new()),
            receipts: Mutex::new(VecDeque::new()),
            fail: Mutex::new(None),
            wait_outcome: Mutex::new(WaitOutcome::Matched),
            conditions: Mutex::new(Vec::new()),
            wait_baselines: Mutex::new(Vec::new()),
            observe_text: Mutex::new(String::new()),
            frame_hash: Mutex::new("fake-hash".into()),
            capture_id: Mutex::new(None),
            frame_seq: Mutex::new(1),
            secrets_seen: Mutex::new(Vec::new()),
            resets: Mutex::new(Vec::new()),
        }
    }
}

impl FakeExecutor {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn dispatched_ops(&self) -> Vec<String> {
        self.dispatched.lock().expect("lock").clone()
    }
    pub fn push_receipt(&self, receipt: Receipt) {
        self.receipts.lock().expect("lock").push_back(receipt);
    }
    pub fn fail_next_dispatch(&self, code: &'static str) {
        *self.fail.lock().expect("lock") = Some(code);
    }
    pub fn set_wait_outcome(&self, outcome: WaitOutcome) {
        *self.wait_outcome.lock().expect("lock") = outcome;
    }
    pub fn conditions(&self) -> Vec<Condition> {
        self.conditions.lock().expect("lock").clone()
    }
    pub fn wait_baselines(&self) -> Vec<Option<String>> {
        self.wait_baselines.lock().expect("lock").clone()
    }
    pub fn set_observe_text(&self, text: impl Into<String>) {
        *self.observe_text.lock().expect("lock") = text.into();
    }
    pub fn set_capture_id(&self, capture_id: Option<&str>) {
        *self.capture_id.lock().expect("lock") = capture_id.map(str::to_string);
    }
    pub fn set_frame_seq(&self, seq: u32) {
        *self.frame_seq.lock().expect("lock") = seq;
    }
    pub fn secrets_seen(&self) -> Vec<String> {
        self.secrets_seen.lock().expect("lock").clone()
    }
    pub fn resets(&self) -> Vec<Option<String>> {
        self.resets.lock().expect("lock").clone()
    }
}

#[async_trait]
impl FrameSource for FakeExecutor {
    async fn frame(&self, _app: Option<&str>) -> CoreResult<Frame> {
        Ok(Frame {
            seq: *self.frame_seq.lock().expect("lock"),
            width: 1280,
            height: 800,
            hash: self.frame_hash.lock().expect("lock").clone(),
            capture_id: self.capture_id.lock().expect("lock").clone(),
        })
    }
    async fn hash(&self, _app: Option<&str>) -> CoreResult<String> {
        Ok(self.frame_hash.lock().expect("lock").clone())
    }
}

#[async_trait]
impl QuerySource for FakeExecutor {
    async fn observe(&self, app: Option<&str>) -> CoreResult<Observation> {
        Ok(Observation {
            app: app.unwrap_or_default().to_string(),
            text: self.observe_text.lock().expect("lock").clone(),
            frame_seq: Some(1),
        })
    }
}

#[async_trait]
impl CommandSink for FakeExecutor {
    async fn dispatch(&self, plan: &ActionPlan, step: &Step) -> CoreResult<Receipt> {
        if let Some(code) = self.fail.lock().expect("lock").take() {
            return Err(CoreError::new(
                code,
                format!("fake failure for {}", step.op),
            ));
        }
        self.dispatched.lock().expect("lock").push(step.op.clone());
        if let Some(r) = self.receipts.lock().expect("lock").pop_front() {
            return Ok(r);
        }
        Ok(Receipt::confirmed(&plan.plan_id, &step.step_id))
    }

    async fn dispatch_secret(
        &self,
        plan: &ActionPlan,
        step: &Step,
        secret: &SecretValue,
    ) -> CoreResult<Receipt> {
        if let Some(code) = self.fail.lock().expect("lock").take() {
            return Err(CoreError::new(
                code,
                format!("fake failure for {}", step.op),
            ));
        }
        self.dispatched.lock().expect("lock").push(step.op.clone());
        self.secrets_seen
            .lock()
            .expect("lock")
            .push(secret.expose().to_string());
        if let Some(r) = self.receipts.lock().expect("lock").pop_front() {
            return Ok(r);
        }
        Ok(Receipt::confirmed(&plan.plan_id, &step.step_id).with_route("secret"))
    }

    async fn reset(&self, app: Option<&str>) {
        self.resets
            .lock()
            .expect("lock")
            .push(app.map(str::to_string));
    }
}

#[async_trait]
impl Executor for FakeExecutor {
    async fn wait_until(&self, cond: &Condition, _timeout_ms: u64) -> CoreResult<WaitOutcome> {
        self.conditions.lock().expect("lock").push(cond.clone());
        Ok(*self.wait_outcome.lock().expect("lock"))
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
