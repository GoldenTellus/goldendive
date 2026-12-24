use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use tokio::sync::{OwnedRwLockReadGuard, OwnedRwLockWriteGuard, RwLock};

use crate::executor::{
    CommandSink, CoreResult, Executor, Frame, FrameSource, Observation, QuerySource, WaitOutcome,
};
use crate::ir::{ActionPlan, Condition, Receipt, Step, Target};
use crate::lanes::{classify_step, lane_key, StepClass};

/// Shared per-app / global asynchronous lane coordination for a plan group.
#[derive(Default)]
pub(crate) struct LaneArbiter {
    global: Arc<RwLock<()>>,
    apps: Mutex<HashMap<String, Arc<RwLock<()>>>>,
}

impl LaneArbiter {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    fn app_lock(&self, key: &str) -> Arc<RwLock<()>> {
        let mut apps = self.apps.lock().expect("lane map poisoned");
        apps.entry(key.to_string())
            .or_insert_with(|| Arc::new(RwLock::new(())))
            .clone()
    }

    /// `app == None` / blank is a global exclusive barrier; shared steps take a
    /// read lock on the app lane, exclusive/gesture steps its write lock.
    pub(crate) async fn acquire(&self, app: Option<&str>, class: StepClass) -> LaneGuards {
        let Some(key) = lane_key(app) else {
            return LaneGuards {
                _app: None,
                _global: Gate::Write(self.global.clone().write_owned().await),
            };
        };
        let global = Gate::Read(self.global.clone().read_owned().await);
        let lock = self.app_lock(&key);
        let app_guard = match class {
            StepClass::Shared => Gate::Read(lock.read_owned().await),
            StepClass::Exclusive => Gate::Write(lock.write_owned().await),
        };
        LaneGuards {
            _app: Some(app_guard),
            _global: global,
        }
    }
}

#[allow(dead_code)]
enum Gate {
    Read(OwnedRwLockReadGuard<()>),
    Write(OwnedRwLockWriteGuard<()>),
}

/// Held lane guards; dropping releases in declaration order (app, then global).
#[allow(dead_code)]
pub(crate) struct LaneGuards {
    _app: Option<Gate>,
    _global: Gate,
}

/// Executor wrapper that refuses draw and gates each step by app lane.
pub(crate) struct LaneExecutor<'a> {
    inner: &'a dyn Executor,
    arbiter: &'a LaneArbiter,
}

impl<'a> LaneExecutor<'a> {
    pub(crate) fn new(inner: &'a dyn Executor, arbiter: &'a LaneArbiter) -> Self {
        Self { inner, arbiter }
    }

    /// Finish a plan request with an exclusive lane-held `reset()`.
    pub(crate) async fn reset_plan(&self, app: Option<&str>) {
        let _guards = self.arbiter.acquire(app, StepClass::Exclusive).await;
        self.inner.reset(app).await;
    }
}

#[async_trait]
impl FrameSource for LaneExecutor<'_> {
    async fn frame(&self, app: Option<&str>) -> CoreResult<Frame> {
        self.inner.frame(app).await
    }
    async fn hash(&self, app: Option<&str>) -> CoreResult<String> {
        self.inner.hash(app).await
    }
}

#[async_trait]
impl QuerySource for LaneExecutor<'_> {
    async fn observe(&self, app: Option<&str>) -> CoreResult<Observation> {
        self.inner.observe(app).await
    }
}

#[async_trait]
impl CommandSink for LaneExecutor<'_> {
    async fn dispatch(&self, plan: &ActionPlan, step: &Step) -> CoreResult<Receipt> {
        if is_draw_op(&step.op) {
            return Ok(Receipt::refused(
                &plan.plan_id,
                &step.step_id,
                "draw_refused",
            ));
        }
        let class = schedule_class(&step.op, step.target.as_ref());
        let _guards = self.arbiter.acquire(plan.app.as_deref(), class).await;
        self.inner.dispatch(plan, step).await
    }
    async fn reset(&self, app: Option<&str>) {
        self.inner.reset(app).await;
    }
}

#[async_trait]
impl Executor for LaneExecutor<'_> {
    async fn wait_until(&self, cond: &Condition, timeout_ms: u64) -> CoreResult<WaitOutcome> {
        self.inner.wait_until(cond, timeout_ms).await
    }
    async fn quit(&self, app: &str, timeout_ms: u64) -> CoreResult<()> {
        self.inner.quit(app, timeout_ms).await
    }
}

/// Any `draw` namespace op (`draw`, `canvas.draw`, `overlay.draw`, ...).
fn is_draw_op(op: &str) -> bool {
    let lower = op.trim().to_ascii_lowercase();
    lower == "draw" || lower.split(['.', '_']).any(|segment| segment == "draw")
}

/// Whole-gesture steps alternate atomically on a same-app lane.
fn is_gesture_op(op: &str) -> bool {
    let lower = op.trim().to_ascii_lowercase();
    matches!(lower.as_str(), "drag" | "strokes" | "gesture" | "gestures")
        || lower.ends_with(".drag")
        || lower.ends_with(".strokes")
        || lower.ends_with(".path")
        || lower.ends_with(".gesture")
}

/// Excel content steps (`excel.*`, `plugin.excel.*`, `sheet.*`, ...) may share a lane.
fn is_excel_content_op(op: &str) -> bool {
    let lower = op.trim().to_ascii_lowercase();
    let segments: Vec<&str> = lower.split(['.', '_']).collect();
    let excel = segments
        .iter()
        .any(|s| matches!(*s, "excel" | "xlsx" | "sheet" | "sheets"));
    let app_level = segments
        .iter()
        .any(|s| matches!(*s, "quit" | "open" | "close" | "launch"));
    excel && !app_level
}

fn schedule_class(op: &str, target: Option<&Target>) -> StepClass {
    if is_gesture_op(op) {
        StepClass::Exclusive
    } else if is_excel_content_op(op) {
        StepClass::Shared
    } else {
        classify_step(op, target)
    }
}
