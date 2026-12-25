//! Async planner boundary shared by fake providers, scripted tests and real model planners.

use std::collections::VecDeque;
use std::fmt;
use std::future::Future;
use std::pin::Pin;

use gd_core::LineParser;
use gd_model::{
    CancelToken, ChatResponse, FakeProvider, ProviderEvent, StopReason as ModelStopReason,
    ToolCall, Usage,
};
use gd_protocol::Mode;

use crate::events::{AgentEvent, AgentEventSink};
use crate::session_types::PlanRequest;
use crate::thread::Message;

pub type PlannerFuture<'a> = Pin<Box<dyn Future<Output = Result<PlannerReply, PlannerError>> + 'a>>;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlannerReply {
    pub text: String,
    pub tool_calls: Vec<ToolCall>,
    pub usage: Option<Usage>,
    pub stop_reason: Option<ModelStopReason>,
}

impl PlannerReply {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }
    pub fn with_tool_calls(mut self, tool_calls: Vec<ToolCall>) -> Self {
        self.tool_calls = tool_calls;
        self
    }
    pub fn with_usage(mut self, usage: Usage) -> Self {
        self.usage = Some(usage);
        self
    }
    pub fn with_stop_reason(mut self, reason: ModelStopReason) -> Self {
        self.stop_reason = Some(reason);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlannerError {
    /// Provider/transport/model failure (already redacted by gd-model).
    Provider(String),
    /// Request/configuration problem (missing key name, egress, invalid endpoint).
    Config(String),
    /// Cooperative cancellation requested by the session.
    Cancelled,
    /// Model/provider request timed out.
    Timeout,
    /// Model returned malformed output (e.g. invalid tool-call JSON).
    Malformed(String),
    /// Model explicitly refused to continue.
    Refused(String),
    /// Sync planner error passthrough (string preserved for compatibility).
    Other(String),
}

impl fmt::Display for PlannerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Provider(message) => write!(f, "provider error: {message}"),
            Self::Config(message) => write!(f, "planner config error: {message}"),
            Self::Cancelled => f.write_str("planner cancelled"),
            Self::Timeout => f.write_str("planner timed out"),
            Self::Malformed(message) => write!(f, "malformed planner output: {message}"),
            Self::Refused(message) => write!(f, "planner refused: {message}"),
            Self::Other(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for PlannerError {}

/// Everything a planner needs for one turn (projected thread, feedback, cancellation, events).
pub struct PlannerContext<'a> {
    pub request: &'a PlanRequest<'a>,
    pub messages: &'a [Message],
    pub events: &'a dyn AgentEventSink,
    pub cancel: &'a CancelToken,
    pub mode: Option<Mode>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// Object-safe async planner trait implemented by real and fake planners.
pub trait AgentPlanner {
    fn plan_turn<'a>(&'a mut self, ctx: PlannerContext<'a>) -> PlannerFuture<'a>;
}

/// Adapts the legacy synchronous [`Planner`] trait into [`AgentPlanner`].
pub struct SyncPlannerAdapter<'a> {
    inner: &'a mut dyn super::session_types::Planner,
}

impl<'a> SyncPlannerAdapter<'a> {
    pub fn new(inner: &'a mut dyn super::session_types::Planner) -> Self {
        Self { inner }
    }
}

impl AgentPlanner for SyncPlannerAdapter<'_> {
    fn plan_turn<'a>(&'a mut self, ctx: PlannerContext<'a>) -> PlannerFuture<'a> {
        Box::pin(async move {
            self.inner
                .plan(ctx.request)
                .map(PlannerReply::text)
                .map_err(PlannerError::Other)
        })
    }
}

/// Scripted planner for deterministic multi-turn tests.
#[derive(Debug, Default, Clone)]
pub struct FakePlanner {
    replies: VecDeque<Result<PlannerReply, PlannerError>>,
    seen: Vec<(u8, String, String)>,
}

impl FakePlanner {
    pub fn new(replies: impl IntoIterator<Item = Result<PlannerReply, PlannerError>>) -> Self {
        Self {
            replies: replies.into_iter().collect(),
            seen: Vec::new(),
        }
    }

    pub fn from_text(
        replies: impl IntoIterator<Item = Result<&'static str, &'static str>>,
    ) -> Self {
        Self::new(replies.into_iter().map(|reply| {
            reply
                .map(PlannerReply::text)
                .map_err(|err| PlannerError::Other(err.to_string()))
        }))
    }

    pub fn push(&mut self, reply: Result<PlannerReply, PlannerError>) {
        self.replies.push_back(reply);
    }

    pub fn seen(&self) -> &[(u8, String, String)] {
        &self.seen
    }
}

impl AgentPlanner for FakePlanner {
    fn plan_turn<'a>(&'a mut self, ctx: PlannerContext<'a>) -> PlannerFuture<'a> {
        Box::pin(async move {
            self.seen.push((
                ctx.request.turn,
                ctx.request.instruction.to_string(),
                ctx.request.feedback.to_string(),
            ));
            self.replies
                .pop_front()
                .unwrap_or_else(|| Err(PlannerError::Other("script exhausted".into())))
        })
    }
}

/// Adapts gd-model's scripted [`FakeProvider`] behind the agent planner trait (no network).
#[derive(Debug, Default, Clone)]
pub struct FakeProviderPlanner {
    provider: FakeProvider,
}

impl FakeProviderPlanner {
    pub fn new(provider: FakeProvider) -> Self {
        Self { provider }
    }
}

impl AgentPlanner for FakeProviderPlanner {
    fn plan_turn<'a>(&'a mut self, ctx: PlannerContext<'a>) -> PlannerFuture<'a> {
        Box::pin(async move {
            let events = self.provider.stream(ctx.request.instruction);
            let mut text = String::new();
            for event in events {
                match event {
                    ProviderEvent::Delta(delta) => {
                        text.push_str(&delta);
                        ctx.events.emit(&AgentEvent::PlannerDelta {
                            turn: ctx.request.turn,
                            text: delta,
                        });
                    }
                    ProviderEvent::Error(message) => {
                        return Err(PlannerError::Provider(message));
                    }
                    ProviderEvent::Done => {}
                }
            }
            Ok(PlannerReply::text(text))
        })
    }
}

/// Parse line-DSL text through a fresh parser (helper used by fake/test planners).
pub fn parse_reply_text(
    text: &str,
    width: Option<u32>,
    height: Option<u32>,
) -> Vec<gd_core::ParsedLine> {
    let mut parser = LineParser::new(width, height);
    let mut lines = parser.feed(text, None);
    if !text.ends_with('\n') {
        lines.extend(parser.flush(None));
    }
    lines
}

/// Convert a gd-model chat response into a planner reply.
pub fn reply_from_chat(response: ChatResponse) -> PlannerReply {
    PlannerReply {
        text: response.text,
        tool_calls: response.tool_calls,
        usage: response.usage,
        stop_reason: response.stop_reason,
    }
}

/// Saturating usage accumulation across turns.
pub fn accumulate_usage(total: Usage, add: Usage) -> Usage {
    Usage {
        input_tokens: total.input_tokens.saturating_add(add.input_tokens),
        output_tokens: total.output_tokens.saturating_add(add.output_tokens),
        total_tokens: total.total_tokens.saturating_add(add.total_tokens),
    }
}
