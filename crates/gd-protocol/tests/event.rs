use gd_protocol::schema::SCHEMA_JSON;
use gd_protocol::{Envelope, EventType};
#[test]
fn event_names_are_unique_and_match_schema() {
    let mut names: Vec<&str> = EventType::ALL.iter().map(|e| e.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), 35);
    let schema: serde_json::Value = serde_json::from_str(SCHEMA_JSON).unwrap();
    let schema_names: Vec<String> = schema["$defs"]["Envelope"]["properties"]["type"]["enum"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    let mut expected: Vec<String> = EventType::ALL
        .iter()
        .map(|e| e.as_str().to_string())
        .collect();
    expected.sort();
    let mut actual = schema_names;
    actual.sort();
    assert_eq!(actual, expected);
}

#[test]
fn envelope_roundtrip() {
    let env = Envelope {
        event_type: EventType::Say,
        id: Some("1".into()),
        session: Some("s".into()),
        ts: Some(1.0),
        data: serde_json::json!({"text": "hello"}),
    };
    let s = serde_json::to_string(&env).unwrap();
    let back: Envelope = serde_json::from_str(&s).unwrap();
    assert_eq!(back, env);
    assert!(s.contains("say"));
}
