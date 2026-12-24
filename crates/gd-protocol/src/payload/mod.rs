//! Strongly typed payloads for all 35 `goldendive.protocol.v1` events.
//!
//! Mirrors `protocol/schema/goldendive.protocol.v1.json` `$defs`; free-form
//! objects whose schema leaves fields open (pointer, params, target, element)
//! use `serde_json::Value`. Optional fields are omitted when serializing.

use std::fmt;

use crate::event::EventType;
use crate::types::ErrorEvent;

mod ax;
mod commands;
mod common;
mod decode;
mod encode;
mod live;
mod overlay;
mod session;
mod tasks_system;

pub use ax::*;
pub use commands::*;
pub use common::*;
pub use live::*;
pub use overlay::*;
pub use session::*;
pub use tasks_system::*;

/// Typed data payload for one of the 35 protocol events.
#[derive(Debug, Clone, PartialEq)]
pub enum EventPayload {
    SessionCreate(SessionCreate),
    InputTextAppend(InputTextAppend),
    InputAudioEnd(InputAudioEnd),
    CommandResults(CommandResults),
    InputNack(InputNack),
    TaskAction(TaskAction),
    ConfirmReply(ConfirmReply),
    ClientState(ClientState),
    FrameMeta(FrameMeta),
    LiveStart(LiveStart),
    LiveStop(Empty),
    AxResult(AxResult),
    AxElements(AxElements),
    MemorySet(MemorySet),
    AnswerInsert(AnswerInsert),
    DrawEvent(DrawEvent),
    RoutinesSet(RoutinesSet),
    SessionCreated(SessionCreated),
    LabelUpdated(LabelUpdated),
    Commands(Commands),
    SafetyEvent(SafetyEvent),
    ConfirmRequest(ConfirmRequest),
    InkDraw(InkDraw),
    Say(Say),
    TaskUpdated(TaskUpdated),
    ClockReport(ClockReport),
    Error(ErrorEvent),
    LiveState(LiveState),
    LiveTranscript(LiveTranscript),
    LiveActivity(LiveActivity),
    AxQuery(AxQuery),
    FrameRequest(FrameRequest),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayloadError {
    pub event_type: EventType,
    pub message: String,
}

impl fmt::Display for PayloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} payload: {}", self.event_type.as_str(), self.message)
    }
}

impl std::error::Error for PayloadError {}

impl EventPayload {
    /// The payload kind's canonical event type. Shared payloads (task actions and
    /// safety events) report their first event type; keep the envelope's own
    /// `EventType` when the exact variant matters.
    pub fn event_type(&self) -> EventType {
        match self {
            EventPayload::SessionCreate(_) => EventType::SessionCreate,
            EventPayload::InputTextAppend(_) => EventType::InputTextAppend,
            EventPayload::InputAudioEnd(_) => EventType::InputAudioEnd,
            EventPayload::CommandResults(_) => EventType::ComputerCommandResults,
            EventPayload::InputNack(_) => EventType::ComputerInputNack,
            EventPayload::TaskAction(_) => EventType::TaskActivate,
            EventPayload::ConfirmReply(_) => EventType::ConfirmReply,
            EventPayload::ClientState(_) => EventType::ClientState,
            EventPayload::FrameMeta(_) => EventType::MediaFrameMeta,
            EventPayload::LiveStart(_) => EventType::LiveStart,
            EventPayload::LiveStop(_) => EventType::LiveStop,
            EventPayload::AxResult(_) => EventType::AxResult,
            EventPayload::AxElements(_) => EventType::AxElements,
            EventPayload::MemorySet(_) => EventType::MemorySet,
            EventPayload::AnswerInsert(_) => EventType::AnswerInsert,
            EventPayload::DrawEvent(_) => EventType::DrawEvent,
            EventPayload::RoutinesSet(_) => EventType::RoutinesSet,
            EventPayload::SessionCreated(_) => EventType::SessionCreated,
            EventPayload::LabelUpdated(_) => EventType::ComputerLabelUpdated,
            EventPayload::Commands(_) => EventType::ComputerCommands,
            EventPayload::SafetyEvent(_) => EventType::ComputerSafetyStarted,
            EventPayload::ConfirmRequest(_) => EventType::ConfirmRequest,
            EventPayload::InkDraw(_) => EventType::InkDraw,
            EventPayload::Say(_) => EventType::Say,
            EventPayload::TaskUpdated(_) => EventType::TaskUpdated,
            EventPayload::ClockReport(_) => EventType::ClockReport,
            EventPayload::Error(_) => EventType::Error,
            EventPayload::LiveState(_) => EventType::LiveState,
            EventPayload::LiveTranscript(_) => EventType::LiveTranscript,
            EventPayload::LiveActivity(_) => EventType::LiveActivity,
            EventPayload::AxQuery(_) => EventType::AxQuery,
            EventPayload::FrameRequest(_) => EventType::FrameRequest,
        }
    }
}
