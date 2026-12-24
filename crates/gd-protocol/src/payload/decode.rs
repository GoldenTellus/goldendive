use serde_json::Value;

use super::{EventPayload, PayloadError};
use crate::event::{Envelope, EventType};

impl EventPayload {
    /// Decode the `data` object for an envelope's event type.
    pub fn from_value(event_type: EventType, data: Value) -> Result<Self, PayloadError> {
        use EventType as E;
        let bad = |e: serde_json::Error| PayloadError {
            event_type,
            message: e.to_string(),
        };
        match event_type {
            E::SessionCreate => serde_json::from_value(data)
                .map(EventPayload::SessionCreate)
                .map_err(bad),
            E::InputTextAppend => serde_json::from_value(data)
                .map(EventPayload::InputTextAppend)
                .map_err(bad),
            E::InputAudioEnd => serde_json::from_value(data)
                .map(EventPayload::InputAudioEnd)
                .map_err(bad),
            E::ComputerCommandResults => serde_json::from_value(data)
                .map(EventPayload::CommandResults)
                .map_err(bad),
            E::ComputerInputNack => serde_json::from_value(data)
                .map(EventPayload::InputNack)
                .map_err(bad),
            E::TaskActivate | E::TaskDismiss | E::TaskFinish => serde_json::from_value(data)
                .map(EventPayload::TaskAction)
                .map_err(bad),
            E::ConfirmReply => serde_json::from_value(data)
                .map(EventPayload::ConfirmReply)
                .map_err(bad),
            E::ClientState => serde_json::from_value(data)
                .map(EventPayload::ClientState)
                .map_err(bad),
            E::MediaFrameMeta => serde_json::from_value(data)
                .map(EventPayload::FrameMeta)
                .map_err(bad),
            E::LiveStart => serde_json::from_value(data)
                .map(EventPayload::LiveStart)
                .map_err(bad),
            E::LiveStop => serde_json::from_value(data)
                .map(EventPayload::LiveStop)
                .map_err(bad),
            E::AxResult => serde_json::from_value(data)
                .map(EventPayload::AxResult)
                .map_err(bad),
            E::AxElements => serde_json::from_value(data)
                .map(EventPayload::AxElements)
                .map_err(bad),
            E::MemorySet => serde_json::from_value(data)
                .map(EventPayload::MemorySet)
                .map_err(bad),
            E::AnswerInsert => serde_json::from_value(data)
                .map(EventPayload::AnswerInsert)
                .map_err(bad),
            E::DrawEvent => serde_json::from_value(data)
                .map(EventPayload::DrawEvent)
                .map_err(bad),
            E::RoutinesSet => serde_json::from_value(data)
                .map(EventPayload::RoutinesSet)
                .map_err(bad),
            E::SessionCreated => serde_json::from_value(data)
                .map(EventPayload::SessionCreated)
                .map_err(bad),
            E::ComputerLabelUpdated => serde_json::from_value(data)
                .map(EventPayload::LabelUpdated)
                .map_err(bad),
            E::ComputerCommands => serde_json::from_value(data)
                .map(EventPayload::Commands)
                .map_err(bad),
            E::ComputerSafetyStarted | E::ComputerSafetyFinished => serde_json::from_value(data)
                .map(EventPayload::SafetyEvent)
                .map_err(bad),
            E::ConfirmRequest => serde_json::from_value(data)
                .map(EventPayload::ConfirmRequest)
                .map_err(bad),
            E::InkDraw => serde_json::from_value(data)
                .map(EventPayload::InkDraw)
                .map_err(bad),
            E::Say => serde_json::from_value(data)
                .map(EventPayload::Say)
                .map_err(bad),
            E::TaskUpdated => serde_json::from_value(data)
                .map(EventPayload::TaskUpdated)
                .map_err(bad),
            E::ClockReport => serde_json::from_value(data)
                .map(EventPayload::ClockReport)
                .map_err(bad),
            E::Error => serde_json::from_value(data)
                .map(EventPayload::Error)
                .map_err(bad),
            E::LiveState => serde_json::from_value(data)
                .map(EventPayload::LiveState)
                .map_err(bad),
            E::LiveTranscript => serde_json::from_value(data)
                .map(EventPayload::LiveTranscript)
                .map_err(bad),
            E::LiveActivity => serde_json::from_value(data)
                .map(EventPayload::LiveActivity)
                .map_err(bad),
            E::AxQuery => serde_json::from_value(data)
                .map(EventPayload::AxQuery)
                .map_err(bad),
            E::FrameRequest => serde_json::from_value(data)
                .map(EventPayload::FrameRequest)
                .map_err(bad),
        }
    }
}

impl Envelope {
    /// Decode this envelope's `data` using its event type.
    pub fn decode(&self) -> Result<EventPayload, PayloadError> {
        EventPayload::from_value(self.event_type, self.data.clone())
    }

    /// Build an envelope from a typed payload (canonical event type).
    pub fn from_payload(payload: EventPayload) -> Result<Self, serde_json::Error> {
        Ok(Self {
            event_type: payload.event_type(),
            id: None,
            session: None,
            ts: None,
            data: payload.to_value()?,
        })
    }
}
