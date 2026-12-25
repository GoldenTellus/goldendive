use async_trait::async_trait;

use crate::ir::{ActionPlan, Condition, Receipt, Step};
use crate::secret::SecretValue;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreError {
    pub code: &'static str,
    pub message: String,
}

impl CoreError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

pub type CoreResult<T> = Result<T, CoreError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observation {
    pub app: String,
    pub text: String,
    pub frame_seq: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub seq: u32,
    pub width: u32,
    pub height: u32,
    pub hash: String,
    pub capture_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitOutcome {
    Matched,
    TimedOut,
    Aborted,
}

#[async_trait]
pub trait FrameSource: Send + Sync {
    async fn frame(&self, app: Option<&str>) -> CoreResult<Frame>;
    async fn hash(&self, app: Option<&str>) -> CoreResult<String>;
}

#[async_trait]
pub trait QuerySource: Send + Sync {
    async fn observe(&self, app: Option<&str>) -> CoreResult<Observation>;
}

/// Unified command dispatch contract. Implementations return ActionResult-shaped receipts.
#[async_trait]
pub trait CommandSink: Send + Sync {
    async fn dispatch(&self, plan: &ActionPlan, step: &Step) -> CoreResult<Receipt>;
    /// Dispatch a resolved secret without putting its value into `Step::args`, events or receipts.
    /// Executors that cannot fill secrets fail closed with `unsupported_op`.
    async fn dispatch_secret(
        &self,
        _plan: &ActionPlan,
        _step: &Step,
        _secret: &SecretValue,
    ) -> CoreResult<Receipt> {
        Err(CoreError::new(
            "unsupported_op",
            "executor does not support secret.fill",
        ))
    }
    async fn reset(&self, app: Option<&str>);
}

/// Platform executor surface used by the engine and fake harnesses.
#[async_trait]
pub trait Executor: FrameSource + QuerySource + CommandSink {
    async fn wait_until(&self, cond: &Condition, timeout_ms: u64) -> CoreResult<WaitOutcome>;
    /// Wait with the pre-action frame hash baseline (used by `screen_changed`).
    async fn wait_until_with_baseline(
        &self,
        cond: &Condition,
        timeout_ms: u64,
        _baseline: Option<&str>,
    ) -> CoreResult<WaitOutcome> {
        self.wait_until(cond, timeout_ms).await
    }
    async fn quit(&self, app: &str, timeout_ms: u64) -> CoreResult<()>;
}
