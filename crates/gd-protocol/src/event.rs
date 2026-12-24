use serde::{Deserialize, Serialize};

/// All 35 events in `goldendive.protocol.v1` (19 c2b + 16 b2c).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EventType {
    #[serde(rename = "session.create")]
    SessionCreate,
    #[serde(rename = "input.text.append")]
    InputTextAppend,
    #[serde(rename = "input.audio.end")]
    InputAudioEnd,
    #[serde(rename = "computer.command.results")]
    ComputerCommandResults,
    #[serde(rename = "computer.input.nack")]
    ComputerInputNack,
    #[serde(rename = "task.activate")]
    TaskActivate,
    #[serde(rename = "task.dismiss")]
    TaskDismiss,
    #[serde(rename = "task.finish")]
    TaskFinish,
    #[serde(rename = "confirm.reply")]
    ConfirmReply,
    #[serde(rename = "client.state")]
    ClientState,
    #[serde(rename = "media.frame.meta")]
    MediaFrameMeta,
    #[serde(rename = "live.start")]
    LiveStart,
    #[serde(rename = "live.stop")]
    LiveStop,
    #[serde(rename = "ax.result")]
    AxResult,
    #[serde(rename = "ax.elements")]
    AxElements,
    #[serde(rename = "memory.set")]
    MemorySet,
    #[serde(rename = "answer.insert")]
    AnswerInsert,
    #[serde(rename = "draw.event")]
    DrawEvent,
    #[serde(rename = "routines.set")]
    RoutinesSet,
    #[serde(rename = "session.created")]
    SessionCreated,
    #[serde(rename = "computer.label.updated")]
    ComputerLabelUpdated,
    #[serde(rename = "computer.commands")]
    ComputerCommands,
    #[serde(rename = "computer.safety.started")]
    ComputerSafetyStarted,
    #[serde(rename = "computer.safety.finished")]
    ComputerSafetyFinished,
    #[serde(rename = "confirm.request")]
    ConfirmRequest,
    #[serde(rename = "ink.draw")]
    InkDraw,
    #[serde(rename = "say")]
    Say,
    #[serde(rename = "task.updated")]
    TaskUpdated,
    #[serde(rename = "clock.report")]
    ClockReport,
    #[serde(rename = "error")]
    Error,
    #[serde(rename = "live.state")]
    LiveState,
    #[serde(rename = "live.transcript")]
    LiveTranscript,
    #[serde(rename = "live.activity")]
    LiveActivity,
    #[serde(rename = "ax.query")]
    AxQuery,
    #[serde(rename = "frame.request")]
    FrameRequest,
}

impl EventType {
    pub const ALL: [EventType; 35] = [
        EventType::SessionCreate,
        EventType::InputTextAppend,
        EventType::InputAudioEnd,
        EventType::ComputerCommandResults,
        EventType::ComputerInputNack,
        EventType::TaskActivate,
        EventType::TaskDismiss,
        EventType::TaskFinish,
        EventType::ConfirmReply,
        EventType::ClientState,
        EventType::MediaFrameMeta,
        EventType::LiveStart,
        EventType::LiveStop,
        EventType::AxResult,
        EventType::AxElements,
        EventType::MemorySet,
        EventType::AnswerInsert,
        EventType::DrawEvent,
        EventType::RoutinesSet,
        EventType::SessionCreated,
        EventType::ComputerLabelUpdated,
        EventType::ComputerCommands,
        EventType::ComputerSafetyStarted,
        EventType::ComputerSafetyFinished,
        EventType::ConfirmRequest,
        EventType::InkDraw,
        EventType::Say,
        EventType::TaskUpdated,
        EventType::ClockReport,
        EventType::Error,
        EventType::LiveState,
        EventType::LiveTranscript,
        EventType::LiveActivity,
        EventType::AxQuery,
        EventType::FrameRequest,
    ];

    pub fn as_str(self) -> &'static str {
        assert_eq!(Self::ALL.len(), 35);
        match self {
            EventType::SessionCreate => "session.create",
            EventType::InputTextAppend => "input.text.append",
            EventType::InputAudioEnd => "input.audio.end",
            EventType::ComputerCommandResults => "computer.command.results",
            EventType::ComputerInputNack => "computer.input.nack",
            EventType::TaskActivate => "task.activate",
            EventType::TaskDismiss => "task.dismiss",
            EventType::TaskFinish => "task.finish",
            EventType::ConfirmReply => "confirm.reply",
            EventType::ClientState => "client.state",
            EventType::MediaFrameMeta => "media.frame.meta",
            EventType::LiveStart => "live.start",
            EventType::LiveStop => "live.stop",
            EventType::AxResult => "ax.result",
            EventType::AxElements => "ax.elements",
            EventType::MemorySet => "memory.set",
            EventType::AnswerInsert => "answer.insert",
            EventType::DrawEvent => "draw.event",
            EventType::RoutinesSet => "routines.set",
            EventType::SessionCreated => "session.created",
            EventType::ComputerLabelUpdated => "computer.label.updated",
            EventType::ComputerCommands => "computer.commands",
            EventType::ComputerSafetyStarted => "computer.safety.started",
            EventType::ComputerSafetyFinished => "computer.safety.finished",
            EventType::ConfirmRequest => "confirm.request",
            EventType::InkDraw => "ink.draw",
            EventType::Say => "say",
            EventType::TaskUpdated => "task.updated",
            EventType::ClockReport => "clock.report",
            EventType::Error => "error",
            EventType::LiveState => "live.state",
            EventType::LiveTranscript => "live.transcript",
            EventType::LiveActivity => "live.activity",
            EventType::AxQuery => "ax.query",
            EventType::FrameRequest => "frame.request",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    #[serde(rename = "type")]
    pub event_type: EventType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ts: Option<f64>,
    pub data: serde_json::Value,
}

/// Brain envelope always carries `id`, `session`, `ts` (BrainEnvelope in schema).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrainEnvelope {
    #[serde(rename = "type")]
    pub event_type: EventType,
    pub id: String,
    pub session: String,
    pub ts: f64,
    pub data: serde_json::Value,
}
