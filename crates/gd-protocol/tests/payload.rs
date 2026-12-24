use gd_protocol::{Envelope, EventPayload, EventType};
use serde_json::Value;

fn event(name: &str) -> EventType {
    *EventType::ALL
        .iter()
        .find(|e| e.as_str() == name)
        .unwrap_or_else(|| panic!("unknown event {name}"))
}

fn def_for(event_type: EventType) -> &'static str {
    use EventType as E;
    match event_type {
        E::SessionCreate => "SessionCreate",
        E::InputTextAppend => "InputTextAppend",
        E::InputAudioEnd => "InputAudioEnd",
        E::ComputerCommandResults => "CommandResults",
        E::ComputerInputNack => "InputNack",
        E::TaskActivate | E::TaskDismiss | E::TaskFinish => "TaskAction",
        E::ConfirmReply => "ConfirmReply",
        E::ClientState => "ClientState",
        E::MediaFrameMeta => "FrameMeta",
        E::LiveStart => "LiveStart",
        E::LiveStop => "Empty",
        E::AxResult => "AXResult",
        E::AxElements => "AXElements",
        E::MemorySet => "MemorySet",
        E::AnswerInsert => "AnswerInsert",
        E::DrawEvent => "DrawEvent",
        E::RoutinesSet => "RoutinesSet",
        E::SessionCreated => "SessionCreated",
        E::ComputerLabelUpdated => "LabelUpdated",
        E::ComputerCommands => "Commands",
        E::ComputerSafetyStarted | E::ComputerSafetyFinished => "SafetyEvent",
        E::ConfirmRequest => "ConfirmRequest",
        E::InkDraw => "InkDraw",
        E::Say => "Say",
        E::TaskUpdated => "TaskUpdated",
        E::ClockReport => "ClockReport",
        E::Error => "Error",
        E::LiveState => "LiveState",
        E::LiveTranscript => "LiveTranscript",
        E::LiveActivity => "LiveActivity",
        E::AxQuery => "AXQuery",
        E::FrameRequest => "FrameRequest",
    }
}

#[test]
fn every_schema_example_decodes_and_reencodes() {
    let schema: Value = serde_json::from_str(gd_protocol::schema::SCHEMA_JSON).unwrap();
    let mut checked = 0;
    for event_type in EventType::ALL {
        let def = def_for(event_type);
        let examples = schema["$defs"][def]
            .get("examples")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if event_type == EventType::LiveStop {
            let payload = EventPayload::from_value(event_type, serde_json::json!({})).unwrap();
            assert_eq!(payload.event_type(), EventType::LiveStop);
            checked += 1;
            continue;
        }
        assert!(
            !examples.is_empty(),
            "{} ({def}) has no schema examples",
            event_type.as_str()
        );
        for example in examples {
            let payload = EventPayload::from_value(event_type, example)
                .unwrap_or_else(|e| panic!("{}: {e}", event_type.as_str()));
            let reencoded = payload.to_value().unwrap();
            let again = EventPayload::from_value(event_type, reencoded.clone())
                .unwrap_or_else(|e| panic!("{} reencode: {e}", event_type.as_str()));
            assert_eq!(payload, again, "{} roundtrip", event_type.as_str());
            let envelope = Envelope {
                event_type,
                id: Some("e1".into()),
                session: Some("s1".into()),
                ts: Some(1.0),
                data: reencoded,
            };
            let decoded = envelope.decode().unwrap();
            assert_eq!(decoded, payload);
            checked += 1;
        }
    }
    assert!(checked >= 35, "checked {checked} schemas");
}

#[test]
fn typed_envelope_roundtrip() {
    let payload =
        EventPayload::from_value(event("say"), serde_json::json!({"text": "hello"})).unwrap();
    let env = Envelope::from_payload(payload.clone()).unwrap();
    assert_eq!(env.event_type, EventType::Say);
    assert_eq!(env.decode().unwrap(), payload);
    assert_eq!(env.data, serde_json::json!({"text": "hello"}));
}

#[test]
fn shared_payload_event_types_decode() {
    for name in ["task.activate", "task.dismiss", "task.finish"] {
        let et = event(name);
        let p = EventPayload::from_value(et, serde_json::json!({"task_id": 3})).unwrap();
        assert!(matches!(p, EventPayload::TaskAction(_)));
    }
    for name in ["computer.safety.started", "computer.safety.finished"] {
        let et = event(name);
        let p =
            EventPayload::from_value(et, serde_json::json!({"cmd_id": "c1", "outcome": "allow"}))
                .unwrap();
        assert!(matches!(p, EventPayload::SafetyEvent(_)));
    }
}

#[test]
fn live_transcript_uses_final_field() {
    let et = event("live.transcript");
    let p = EventPayload::from_value(
        et,
        serde_json::json!({"role": "agent", "text": "hi", "final": true}),
    )
    .unwrap();
    assert_eq!(p.to_value().unwrap()["final"], true);
    let EventPayload::LiveTranscript(t) = p else {
        panic!("expected transcript");
    };
    assert_eq!(t.final_, Some(true));
    let bad = EventPayload::from_value(et, serde_json::json!({"role": "nobody", "text": "x"}));
    assert!(bad.is_err());
}
