#![allow(dead_code)]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use gd_core::{
    ActionPlan, CommandSink, Condition, CoreError, CoreResult, Executor, Frame, FrameSource,
    Observation, PlanGroup, QuerySource, Receipt, Step, Target, WaitOutcome,
};
use gd_protocol::Mode;

pub fn plan(
    plan_id: &str,
    cursor: &str,
    app: Option<&str>,
    mode: Mode,
    ops: &[&str],
) -> ActionPlan {
    let steps = ops
        .iter()
        .enumerate()
        .map(|(i, op)| Step::new(format!("s{i}"), *op))
        .collect();
    let mut plan = ActionPlan::new(plan_id, mode, steps);
    plan.cursor = Some(cursor.to_string());
    plan.app = app.map(str::to_string);
    plan
}

pub fn group(plans: Vec<ActionPlan>) -> PlanGroup {
    PlanGroup::new(plans).expect("valid group")
}

pub fn element_click(step_id: &str) -> Step {
    Step::new(step_id, "pointer.click").with_target(Target::Element {
        snapshot_id: "cap-1".into(),
        index: 2,
    })
}

/// Executor that yields during dispatch and tracks concurrent in-flight calls.
pub struct ProbeExecutor {
    active: AtomicUsize,
    max_active: AtomicUsize,
    ops: Mutex<Vec<String>>,
    resets: Mutex<Vec<Option<String>>>,
    fail: Mutex<Option<(&'static str, String)>>,
    slow: Mutex<Option<(String, Duration)>>,
}

impl ProbeExecutor {
    pub fn new() -> Self {
        Self {
            active: AtomicUsize::new(0),
            max_active: AtomicUsize::new(0),
            ops: Mutex::new(Vec::new()),
            resets: Mutex::new(Vec::new()),
            fail: Mutex::new(None),
            slow: Mutex::new(None),
        }
    }

    pub fn failing(plan_id: &str, code: &'static str) -> Self {
        let exec = Self::new();
        *exec.fail.lock().expect("lock") = Some((code, plan_id.to_string()));
        exec
    }

    pub fn slow(plan_id: &str, delay: Duration) -> Self {
        let exec = Self::new();
        *exec.slow.lock().expect("lock") = Some((plan_id.to_string(), delay));
        exec
    }

    pub fn max_active(&self) -> usize {
        self.max_active.load(Ordering::SeqCst)
    }

    pub fn ops(&self) -> Vec<String> {
        self.ops.lock().expect("lock").clone()
    }

    pub fn resets(&self) -> Vec<Option<String>> {
        self.resets.lock().expect("lock").clone()
    }
}

#[async_trait]
impl FrameSource for ProbeExecutor {
    async fn frame(&self, _app: Option<&str>) -> CoreResult<Frame> {
        Ok(Frame {
            seq: 1,
            width: 1,
            height: 1,
            hash: "probe".into(),
            capture_id: None,
        })
    }
    async fn hash(&self, _app: Option<&str>) -> CoreResult<String> {
        Ok("probe".into())
    }
}

#[async_trait]
impl QuerySource for ProbeExecutor {
    async fn observe(&self, app: Option<&str>) -> CoreResult<Observation> {
        Ok(Observation {
            app: app.unwrap_or_default().to_string(),
            text: String::new(),
            frame_seq: None,
        })
    }
}

#[async_trait]
impl CommandSink for ProbeExecutor {
    async fn dispatch(&self, plan: &ActionPlan, step: &Step) -> CoreResult<Receipt> {
        let active = self.active.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_active.fetch_max(active, Ordering::SeqCst);
        self.ops
            .lock()
            .expect("lock")
            .push(format!("{}:{}", plan.plan_id, step.op));
        {
            let fail = self.fail.lock().expect("lock");
            if let Some((code, target)) = fail.as_ref() {
                if target == &plan.plan_id {
                    let code = *code;
                    drop(fail);
                    self.active.fetch_sub(1, Ordering::SeqCst);
                    return Err(CoreError::new(
                        code,
                        format!("probe failure for {}", plan.plan_id),
                    ));
                }
            }
        }
        let delay = self
            .slow
            .lock()
            .expect("lock")
            .as_ref()
            .and_then(|(id, d)| (id == &plan.plan_id).then_some(*d));
        match delay {
            Some(delay) => tokio::time::sleep(delay).await,
            None => tokio::task::yield_now().await,
        }
        self.active.fetch_sub(1, Ordering::SeqCst);
        Ok(Receipt::confirmed(&plan.plan_id, &step.step_id))
    }

    async fn reset(&self, app: Option<&str>) {
        self.resets
            .lock()
            .expect("lock")
            .push(app.map(str::to_string));
    }
}

#[async_trait]
impl Executor for ProbeExecutor {
    async fn wait_until(&self, _cond: &Condition, _timeout_ms: u64) -> CoreResult<WaitOutcome> {
        Ok(WaitOutcome::Matched)
    }
    async fn quit(&self, _app: &str, _timeout_ms: u64) -> CoreResult<()> {
        Ok(())
    }
}
