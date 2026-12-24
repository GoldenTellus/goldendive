use std::collections::VecDeque;
use std::sync::Mutex;

use async_trait::async_trait;

use crate::executor::{
    CommandSink, CoreError, CoreResult, Executor, Frame, FrameSource, Observation, QuerySource,
    WaitOutcome,
};
use crate::ir::{ActionPlan, Condition, Receipt, Step};

/// Scriptable in-memory executor used by unit tests and fake harnesses.
#[derive(Debug)]
pub struct FakeExecutor {
    dispatched: Mutex<Vec<String>>,
    receipts: Mutex<VecDeque<Receipt>>,
    fail: Mutex<Option<&'static str>>,
    wait_outcome: Mutex<WaitOutcome>,
    conditions: Mutex<Vec<Condition>>,
    observe_text: Mutex<String>,
    frame_hash: Mutex<String>,
}

impl Default for FakeExecutor {
    fn default() -> Self {
        Self {
            dispatched: Mutex::new(Vec::new()),
            receipts: Mutex::new(VecDeque::new()),
            fail: Mutex::new(None),
            wait_outcome: Mutex::new(WaitOutcome::Matched),
            conditions: Mutex::new(Vec::new()),
            observe_text: Mutex::new(String::new()),
            frame_hash: Mutex::new("fake-hash".into()),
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
    pub fn set_observe_text(&self, text: impl Into<String>) {
        *self.observe_text.lock().expect("lock") = text.into();
    }
}

#[async_trait]
impl FrameSource for FakeExecutor {
    async fn frame(&self, _app: Option<&str>) -> CoreResult<Frame> {
        Ok(Frame {
            seq: 1,
            width: 1280,
            height: 800,
            hash: self.frame_hash.lock().expect("lock").clone(),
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
    async fn reset(&self, _app: Option<&str>) {}
}

#[async_trait]
impl Executor for FakeExecutor {
    async fn wait_until(&self, cond: &Condition, _timeout_ms: u64) -> CoreResult<WaitOutcome> {
        self.conditions.lock().expect("lock").push(cond.clone());
        Ok(*self.wait_outcome.lock().expect("lock"))
    }
    async fn quit(&self, _app: &str, _timeout_ms: u64) -> CoreResult<()> {
        Ok(())
    }
}
