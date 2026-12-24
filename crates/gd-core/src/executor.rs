use async_trait::async_trait;

use crate::ir::{ActionPlan, Condition, Receipt, Step};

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
    async fn reset(&self, app: Option<&str>);
}

/// Platform executor surface used by the engine and fake harnesses.
#[async_trait]
pub trait Executor: FrameSource + QuerySource + CommandSink {
    async fn wait_until(&self, cond: &Condition, timeout_ms: u64) -> CoreResult<WaitOutcome>;
    async fn quit(&self, app: &str, timeout_ms: u64) -> CoreResult<()>;
}
