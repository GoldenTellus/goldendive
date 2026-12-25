#[path = "channel_support/mod.rs"]
mod support;

use std::time::Duration;

use gd_mcp::channel::protocol::{
    parse_attach_query, parse_attach_value, parse_call_value, parse_tools_query, CallRequest,
};
use gd_mcp::channel::tools::{delegate_tools, is_delegate_tool, tools_json};
use gd_mcp::channel::{ChannelConfig, ChannelState, ChannelType};
use serde_json::json;
use support::*;

#[test]
fn defaults_match_scope_timeouts_and_only_two_channel_types() {
    let defaults = ChannelConfig::default();
    assert_eq!(defaults.idle_timeout, Duration::from_secs(180));
    assert_eq!(defaults.stdio_timeout, Duration::from_secs(900));
    assert_eq!(defaults.standby_timeout, Duration::from_secs(150));
    assert_eq!(defaults.resident_timeout, Duration::from_secs(900));
    assert_eq!(
        ChannelType::ALL,
        [ChannelType::ClaudeCode, ChannelType::Antigravity]
    );
    assert_eq!(
        ChannelType::parse("claude-code"),
        Some(ChannelType::ClaudeCode)
    );
    assert_eq!(
        ChannelType::parse("antigravity"),
        Some(ChannelType::Antigravity)
    );
    for external in ["opencode", "codex", "cursor", "claude", "agy", ""] {
        assert_eq!(ChannelType::parse(external), None, "{external}");
    }
    let reg = parse_attach_value(&json!({
        "version": gd_mcp::channel::CHANNEL_PROTOCOL,
        "type": "claude-code",
    }))
    .unwrap();
    assert_eq!(reg.channel_type, ChannelType::ClaudeCode);
}

#[test]
fn attach_tools_and_handle_security() {
    let (hub, _clock) = hub_and_clock(config());
    assert_eq!(hub.backend_mode(), "queue");
    let attached = hub.attach(attach_req(ChannelType::Antigravity)).unwrap();
    assert_eq!(attached.status.channel_type, ChannelType::Antigravity);
    assert_eq!(attached.status.state, ChannelState::Attached);
    assert_eq!(attached.status.client, "test-client");
    assert_eq!(attached.status.bridge_id, "bridge-1");
    assert!(attached.handle.starts_with("chh_"));
    let status_json = attached.status.to_json().to_string();
    assert!(!status_json.contains(&attached.handle));
    assert!(!status_json.contains("test-secret"));

    let tools = delegate_tools();
    assert_eq!(tools.len(), 17);
    assert!(is_delegate_tool("observe") && is_delegate_tool("reply"));
    assert!(!is_delegate_tool("run_task_typo"));
    let json = tools_json();
    assert_eq!(json["protocol"], gd_mcp::channel::CHANNEL_PROTOCOL);
    assert_eq!(json["count"], 17);
    assert!(json["tools"]
        .as_array()
        .unwrap()
        .iter()
        .any(|tool| tool["name"] == "reply" && tool["read_only"] == true));

    let channel_id = attached.status.channel_id.clone();
    assert!(hub.detach(&channel_id, "wrong-handle").is_err());
    assert!(hub.status(&channel_id).is_ok());
    hub.detach(&channel_id, &attached.handle).unwrap();
    assert!(hub.status(&channel_id).is_err());
    // Second attach gets a fresh id and handle.
    let other = hub.attach(attach_req(ChannelType::ClaudeCode)).unwrap();
    assert_ne!(other.handle, attached.handle);
    assert_ne!(other.status.channel_id, channel_id);
}

#[test]
fn versioned_protocol_validation_is_fail_closed() {
    let cfg = config();
    let good_version = gd_mcp::channel::CHANNEL_PROTOCOL;
    for (body, code) in [
        (json!({"type": "claude-code"}), "invalid_args"),
        (
            json!({"version": "goldendive.channel.v0", "type": "claude-code"}),
            "channel_version_mismatch",
        ),
        (
            json!({"version": good_version, "type": "opencode"}),
            "unknown_channel_type",
        ),
        (
            json!({"version": good_version, "type": "claude-code", "extra": 1}),
            "invalid_args",
        ),
        (
            json!({"version": good_version, "type": "claude-code", "client": 5}),
            "invalid_args",
        ),
    ] {
        assert_eq!(parse_attach_value(&body).unwrap_err().code, code, "{body}");
    }
    assert_eq!(
        parse_attach_query(Some("version=bad&type=claude-code"))
            .unwrap_err()
            .code,
        "channel_version_mismatch"
    );
    assert_eq!(
        parse_attach_query(Some("version=goldendive.channel.v1&type=codex"))
            .unwrap_err()
            .code,
        "unknown_channel_type"
    );
    assert_eq!(
        parse_attach_query(Some(
            "version=goldendive.channel.v1&type=claude-code&bogus=1"
        ))
        .unwrap_err()
        .code,
        "invalid_args"
    );
    let parsed = parse_attach_query(Some(
        "version=goldendive.channel.v1&type=antigravity&client=agy%2F1&bridge_id=b1",
    ))
    .unwrap();
    assert_eq!(parsed.channel_type, ChannelType::Antigravity);
    assert_eq!(parsed.client.as_deref(), Some("agy/1"));
    assert_eq!(parsed.bridge_id.as_deref(), Some("b1"));
    parse_tools_query(None).unwrap();
    parse_tools_query(Some("version=goldendive.channel.v1")).unwrap();
    assert_eq!(
        parse_tools_query(Some("version=old")).unwrap_err().code,
        "channel_version_mismatch"
    );
    assert_eq!(
        parse_tools_query(Some("x=1")).unwrap_err().code,
        "invalid_args"
    );

    let call = parse_call_value(
        &json!({"version": good_version, "name": "observe", "arguments": {"app": "A"}}),
        &cfg,
    )
    .unwrap();
    assert!(call.channel_id.is_none() && call.handle.is_none());
    for (body, code) in [
        (json!({"name": "observe"}), "invalid_args"),
        (
            json!({"version": "bad", "name": "observe"}),
            "channel_version_mismatch",
        ),
        (
            json!({"version": good_version, "name": "bogus"}),
            "invalid_args",
        ),
        (
            json!({"version": good_version, "name": "observe", "arguments": []}),
            "invalid_args",
        ),
        (
            json!({"version": good_version, "name": "observe", "channel_id": "ch-1"}),
            "invalid_args",
        ),
        (
            json!({"version": good_version, "name": "observe", "timeout_ms": 0}),
            "invalid_args",
        ),
        (
            json!({"version": good_version, "name": "observe", "extra": true}),
            "invalid_args",
        ),
    ] {
        assert_eq!(
            parse_call_value(&body, &cfg).unwrap_err().code,
            code,
            "{body}"
        );
    }
    let too_big = json!({
        "version": good_version,
        "name": "observe",
        "arguments": {"blob": "x".repeat(200)}
    });
    let err = parse_call_value(&too_big, &cfg).unwrap_err();
    assert_eq!((err.status, err.code), (413, "payload_too_large"));
}

#[test]
fn queued_calls_are_bounded_validated_and_redacted() {
    let (hub, _clock) = hub_and_clock(config());
    let (channel_id, handle) = attach_with_handle(&hub);
    let secret = "TOP_SECRET_VALUE_123";
    let req = CallRequest {
        channel_id: Some(channel_id.clone()),
        handle: Some(handle.clone()),
        name: "observe".into(),
        arguments: json!({"app": "Calculator", "note": secret}),
        timeout_ms: Some(500),
        run_id: Some("run-1".into()),
    };
    let first = hub.call(req.clone()).unwrap();
    let gd_mcp::channel::CallResult::Queued {
        call_id, queue_len, ..
    } = &first
    else {
        panic!("expected queued call");
    };
    assert_eq!(*queue_len, 1);
    assert!(!first.to_json().to_string().contains(secret));
    let second = hub.call(req.clone()).unwrap();
    assert!(matches!(
        second,
        gd_mcp::channel::CallResult::Queued { queue_len: 2, .. }
    ));
    let full = hub.call(req).unwrap_err();
    assert_eq!((full.status, full.code), (429, "channel_queue_full"));
    assert_eq!(hub.status(&channel_id).unwrap().pending_calls, 2);
    assert!(!hub
        .status(&channel_id)
        .unwrap()
        .to_json()
        .to_string()
        .contains(secret));

    let pending = hub.take_pending(&channel_id, &handle).unwrap().unwrap();
    assert_eq!(pending.call_id, *call_id);
    assert_eq!(pending.name, "observe");
    assert_eq!(pending.arguments["app"], "Calculator");
    assert!(format!("{pending:?}").contains("[redacted]"));
    assert!(!format!("{pending:?}").contains(secret));
    assert_eq!(pending.timeout, Duration::from_millis(500));
    assert_eq!(hub.status(&channel_id).unwrap().pending_calls, 1);

    // Subscribe and verify events never carry tool arguments.
    let sub = hub.subscribe(&channel_id, &handle, None).unwrap();
    let queued = hub
        .call(CallRequest {
            channel_id: Some(channel_id.clone()),
            handle: Some(handle.clone()),
            name: "observe".into(),
            arguments: json!({"app": "Notes", "secret": secret}),
            timeout_ms: None,
            run_id: None,
        })
        .unwrap();
    assert!(matches!(
        queued,
        gd_mcp::channel::CallResult::Queued { queue_len: 2, .. }
    ));
    let event = match sub.recv_timeout(Duration::from_millis(100)) {
        gd_mcp::session_stream::StreamRecv::Event(event) => event,
        other => panic!("expected event, got {other:?}"),
    };
    assert_eq!(event.event, "call");
    assert!(!event.data.contains(secret));
    assert!(event.data.contains("queued"));
    drop(sub);
}

#[test]
fn queue_bounds_and_listener_bounds_are_enforced() {
    let mut cfg = config();
    cfg.max_channels = 1;
    cfg.max_streams_per_channel = 1;
    let (hub, _clock) = hub_and_clock(cfg);
    let first = hub.attach(attach_req(ChannelType::ClaudeCode)).unwrap();
    let limit = hub
        .attach(attach_req(ChannelType::Antigravity))
        .unwrap_err();
    assert_eq!((limit.status, limit.code), (503, "channel_limit_reached"));
    let channel_id = first.status.channel_id.clone();
    let sub = hub.subscribe(&channel_id, &first.handle, None).unwrap();
    let stream_limit = hub.subscribe(&channel_id, &first.handle, None).unwrap_err();
    assert_eq!(
        (stream_limit.status, stream_limit.code),
        (429, "channel_stream_limit")
    );
    drop(sub);

    // Wrong/unknown channel fail closed.
    let unknown = hub.take_pending("ch-999", &first.handle).unwrap_err();
    assert_eq!((unknown.status, unknown.code), (404, "unknown_channel"));
    let wrong = hub.take_pending(&channel_id, "nope").unwrap_err();
    assert_eq!((wrong.status, wrong.code), (403, "invalid_channel_handle"));
}
