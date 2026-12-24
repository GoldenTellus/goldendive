use serde_json::Value;

use super::EventPayload;

impl EventPayload {
    /// Serialize just the payload data object (the envelope's `data`).
    pub fn to_value(&self) -> Result<Value, serde_json::Error> {
        match self {
            EventPayload::SessionCreate(v) => serde_json::to_value(v),
            EventPayload::InputTextAppend(v) => serde_json::to_value(v),
            EventPayload::InputAudioEnd(v) => serde_json::to_value(v),
            EventPayload::CommandResults(v) => serde_json::to_value(v),
            EventPayload::InputNack(v) => serde_json::to_value(v),
            EventPayload::TaskAction(v) => serde_json::to_value(v),
            EventPayload::ConfirmReply(v) => serde_json::to_value(v),
            EventPayload::ClientState(v) => serde_json::to_value(v),
            EventPayload::FrameMeta(v) => serde_json::to_value(v),
            EventPayload::LiveStart(v) => serde_json::to_value(v),
            EventPayload::LiveStop(v) => serde_json::to_value(v),
            EventPayload::AxResult(v) => serde_json::to_value(v),
            EventPayload::AxElements(v) => serde_json::to_value(v),
            EventPayload::MemorySet(v) => serde_json::to_value(v),
            EventPayload::AnswerInsert(v) => serde_json::to_value(v),
            EventPayload::DrawEvent(v) => serde_json::to_value(v),
            EventPayload::RoutinesSet(v) => serde_json::to_value(v),
            EventPayload::SessionCreated(v) => serde_json::to_value(v),
            EventPayload::LabelUpdated(v) => serde_json::to_value(v),
            EventPayload::Commands(v) => serde_json::to_value(v),
            EventPayload::SafetyEvent(v) => serde_json::to_value(v),
            EventPayload::ConfirmRequest(v) => serde_json::to_value(v),
            EventPayload::InkDraw(v) => serde_json::to_value(v),
            EventPayload::Say(v) => serde_json::to_value(v),
            EventPayload::TaskUpdated(v) => serde_json::to_value(v),
            EventPayload::ClockReport(v) => serde_json::to_value(v),
            EventPayload::Error(v) => serde_json::to_value(v),
            EventPayload::LiveState(v) => serde_json::to_value(v),
            EventPayload::LiveTranscript(v) => serde_json::to_value(v),
            EventPayload::LiveActivity(v) => serde_json::to_value(v),
            EventPayload::AxQuery(v) => serde_json::to_value(v),
            EventPayload::FrameRequest(v) => serde_json::to_value(v),
        }
    }
}
