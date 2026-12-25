use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use gd_macos_client::{HelperTransport, MacosHelperClient};
use gd_platform::PlatformError;
use serde_json::{json, Value};

const CONTRACT: &str = include_str!("../../../protocol/contracts/helper_contract.json");

fn contract() -> Value {
    serde_json::from_str(CONTRACT).expect("helper contract fixture")
}

fn fixture_line(fixture: &Value, kind: &str, name: &str) -> String {
    fixture[kind]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"].as_str() == Some(name))
        .unwrap_or_else(|| panic!("missing {kind} fixture {name}"))["line"]
        .as_str()
        .unwrap()
        .to_string()
}

struct FakeTransport {
    sent: Arc<Mutex<Vec<String>>>,
    incoming: VecDeque<String>,
}

impl HelperTransport for FakeTransport {
    fn send_line(&mut self, line: &str) -> Result<(), PlatformError> {
        self.sent.lock().unwrap().push(line.to_string());
        Ok(())
    }

    fn recv_line(&mut self) -> Result<String, PlatformError> {
        self.incoming
            .pop_front()
            .ok_or_else(|| PlatformError::Io("no scripted reply".into()))
    }
}

fn transport(incoming: Vec<String>) -> (FakeTransport, Arc<Mutex<Vec<String>>>) {
    let sent = Arc::new(Mutex::new(Vec::new()));
    (
        FakeTransport {
            sent: sent.clone(),
            incoming: incoming.into(),
        },
        sent,
    )
}

fn reply_for(fixture: &Value, name: &str, id: u64) -> String {
    let mut value: Value = serde_json::from_str(&fixture_line(fixture, "replies", name)).unwrap();
    value["id"] = json!(id);
    value.to_string()
}

fn sent_value(sent: &Arc<Mutex<Vec<String>>>) -> Value {
    let lines = sent.lock().unwrap();
    assert_eq!(lines.len(), 1);
    serde_json::from_str(&lines[0]).unwrap()
}

#[test]
fn helper_client_roundtrips_fixture_requests_and_replies() {
    let fixture = contract();
    let health_line = fixture_line(&fixture, "requests", "health_no_args");
    let health_reply = reply_for(&fixture, "health_success", 1);
    let expected_request: Value = serde_json::from_str(&health_line).unwrap();
    let expected_reply = fixture["replies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == "health_success")
        .unwrap();

    let (fake, sent) = transport(vec![health_reply]);
    let mut client = MacosHelperClient::new(fake);
    let reply = client.health().expect("health reply");
    assert_eq!(sent_value(&sent), expected_request);
    assert_eq!(reply.id, expected_reply["id"].as_u64().unwrap());
    assert_eq!(reply.ok, expected_reply["ok"].as_bool().unwrap());
    for (key, value) in expected_reply["payload"].as_object().unwrap() {
        assert_eq!(&reply.payload[key], value);
    }
}

#[test]
fn helper_client_adds_auth_and_surfaces_fixture_failure() {
    let fixture = contract();
    let auth_request: Value =
        serde_json::from_str(&fixture_line(&fixture, "requests", "auth_health")).unwrap();
    let failure_line = reply_for(&fixture, "failure_needs_focus", 1);
    let (fake, sent) = transport(vec![failure_line]);
    let mut client = MacosHelperClient::new(fake).with_auth("s3cret");
    let reply = client.health().unwrap();
    let sent = sent_value(&sent);
    assert_eq!(sent["id"], 1);
    assert_eq!(sent["op"], auth_request["op"]);
    assert_eq!(sent["auth"], auth_request["auth"]);
    assert!(!reply.ok);
    assert_eq!(reply.code.as_deref(), Some("needs_focus"));
    assert_eq!(
        reply.error.as_deref(),
        Some("needs_focus: window is not focused")
    );
    assert_eq!(reply.id, 1);
}

#[test]
fn helper_client_ax_request_matches_fixture_shape() {
    let fixture = contract();
    let ax_request: Value =
        serde_json::from_str(&fixture_line(&fixture, "requests", "ax_with_app")).unwrap();
    let ax_reply = reply_for(&fixture, "ax_success", 1);
    let (fake, sent) = transport(vec![ax_reply]);
    let mut client = MacosHelperClient::new(fake);
    let reply = client.ax("Safari").unwrap();
    let sent = sent_value(&sent);
    assert_eq!(sent["op"], ax_request["op"]);
    assert_eq!(sent["app"], ax_request["app"]);
    assert_eq!(sent["id"], 1);
    assert!(reply.ok);
    assert_eq!(reply.payload["capture_id"], json!("c1"));
}

#[test]
fn helper_client_directory_and_controls_match_fixture_shape() {
    let fixture = contract();
    let dir_request: Value =
        serde_json::from_str(&fixture_line(&fixture, "requests", "ax_directory_with_app")).unwrap();
    let dir_reply = reply_for(&fixture, "directory_success", 1);
    let (fake, sent) = transport(vec![dir_reply]);
    let mut client = MacosHelperClient::new(fake);
    let reply = client.ax_directory("Finder").unwrap();
    let sent = sent_value(&sent);
    assert_eq!(sent["op"], dir_request["op"]);
    assert_eq!(sent["app"], dir_request["app"]);
    assert_eq!(sent["id"], 1);
    assert!(reply.ok);
    assert_eq!(reply.payload["directory_token"], json!("dir_test"));

    let controls_request: Value =
        serde_json::from_str(&fixture_line(&fixture, "requests", "ax_controls_with_app")).unwrap();
    let controls_reply = reply_for(&fixture, "controls_success", 1);
    let (fake, sent) = transport(vec![controls_reply]);
    let mut client = MacosHelperClient::new(fake);
    let reply = client.ax_controls("Finder").unwrap();
    let sent = sent_value(&sent);
    assert_eq!(sent["op"], controls_request["op"]);
    assert_eq!(sent["app"], controls_request["app"]);
    assert!(reply.ok);
    assert_eq!(reply.payload["controls_table"], json!("ui_c1"));
    assert_eq!(
        reply.payload["candidates"][0]["pick_id"],
        json!("pick_c1-2")
    );
}

#[test]
fn helper_client_maps_transport_errors() {
    let (fake, _) = transport(vec!["not json".into()]);
    let mut client = MacosHelperClient::new(fake);
    assert_eq!(client.reset(None).unwrap_err().code(), "protocol");
}
