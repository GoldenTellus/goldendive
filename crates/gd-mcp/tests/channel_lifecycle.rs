#[path = "channel_support/mod.rs"]
mod support;

use std::time::Duration;

use gd_mcp::channel::resident::{parse_followup, ShiftEdit};
use gd_mcp::channel::{ChannelState, ChannelType, FollowupUnit};
use serde_json::Value;
use support::*;

#[test]
fn idle_standby_and_resident_transitions_use_injectable_clock() {
    let cfg = config();
    let (hub, clock) = hub_and_clock(cfg);
    let (channel_id, handle) = attach_with_handle(&hub);

    // Standby: 150s default window, explicit exit.
    let status = hub.enter_standby(&channel_id, &handle).unwrap();
    assert_eq!(status.state, ChannelState::Standby);
    assert!(status.standby());
    assert_eq!(status.standby_remaining_ms, Some(150_000));
    clock.advance(Duration::from_secs(149));
    let status = hub.status(&channel_id).unwrap();
    assert_eq!(status.state, ChannelState::Standby);
    clock.advance(Duration::from_secs(2));
    let status = hub.status(&channel_id).unwrap();
    assert_eq!(status.state, ChannelState::Attached);
    assert!(!status.standby());
    let status = hub.enter_standby(&channel_id, &handle).unwrap();
    assert!(status.standby());
    assert_eq!(
        hub.exit_standby(&channel_id, &handle).unwrap().state,
        ChannelState::Attached
    );

    // Resident: only after a {shift} edit, 15min, direction+amount only.
    assert_eq!(
        hub.try_resident_followup(&channel_id, &handle, "back 5 seconds")
            .unwrap(),
        None
    );
    assert!(hub
        .mark_shift(&channel_id, &handle, ShiftEdit::new(None, 0, 5.0))
        .is_err());
    assert!(hub
        .mark_shift(&channel_id, &handle, ShiftEdit::new(None, 1, -5.0))
        .is_err());
    let status = hub
        .mark_shift(
            &channel_id,
            &handle,
            ShiftEdit::new(Some("CapCut".into()), 1, 10.0),
        )
        .unwrap();
    assert_eq!(status.state, ChannelState::Resident);
    assert!(status.resident());
    assert_eq!(status.resident_remaining_ms, Some(900_000));
    let follow = hub
        .try_resident_followup(&channel_id, &handle, "再往后 5 秒")
        .unwrap()
        .expect("resident follow-up");
    assert_eq!(follow.direction, 1);
    assert_eq!(follow.amount, 5.0);
    assert_eq!(follow.unit, FollowupUnit::Seconds);
    assert_eq!(
        hub.try_resident_followup(&channel_id, &handle, "please also open Safari")
            .unwrap(),
        None
    );
    clock.advance(Duration::from_secs(899));
    assert!(hub
        .try_resident_followup(&channel_id, &handle, "forward 2s")
        .unwrap()
        .is_some());
    clock.advance(Duration::from_secs(2));
    let status = hub.status(&channel_id).unwrap();
    assert_eq!(status.state, ChannelState::Attached);
    assert_eq!(
        hub.try_resident_followup(&channel_id, &handle, "back 2 seconds")
            .unwrap(),
        None
    );

    // Idle: 180s without activity detaches the channel.
    clock.advance(Duration::from_secs(179));
    assert!(hub.status(&channel_id).is_ok());
    clock.advance(Duration::from_secs(2));
    assert!(hub.status(&channel_id).is_err());
    assert!(!hub.has_channel(&channel_id));
}

#[test]
fn followup_parser_accepts_direction_amount_only() {
    let cases = [
        ("back 2 seconds", -1, 2.0, FollowupUnit::Seconds),
        ("forward 10s", 1, 10.0, FollowupUnit::Seconds),
        ("再往后 5 秒", 1, 5.0, FollowupUnit::Seconds),
        ("向前10秒", -1, 10.0, FollowupUnit::Seconds),
        ("5 seconds back", -1, 5.0, FollowupUnit::Seconds),
        ("forward 12 frames", 1, 12.0, FollowupUnit::Frames),
    ];
    for (text, direction, amount, unit) in cases {
        let parsed = parse_followup(text).unwrap_or_else(|| panic!("{text}"));
        assert_eq!(parsed.direction, direction, "{text}");
        assert_eq!(parsed.amount, amount, "{text}");
        assert_eq!(parsed.unit, unit, "{text}");
    }
    for bad in [
        "",
        "back",
        "5 seconds",
        "move it back 5 seconds",
        "back 0 seconds",
        "back -5 seconds",
        "back 5 bananas",
        "please close the window",
    ] {
        assert!(parse_followup(bad).is_none(), "{bad}");
    }
}

#[test]
fn sse_attach_stream_replays_and_cleans_up_on_disconnect() {
    let (hub, _clock) = hub_and_clock(config());
    let (sub, attached) = hub
        .attach_stream(attach_req(ChannelType::ClaudeCode))
        .unwrap();
    let event = match sub.recv_timeout(Duration::from_millis(100)) {
        gd_mcp::session_stream::StreamRecv::Event(event) => event,
        other => panic!("expected attached event, got {other:?}"),
    };
    assert_eq!(event.event, "attached");
    let data: Value = serde_json::from_str(&event.data).unwrap();
    assert_eq!(data["protocol"], gd_mcp::channel::CHANNEL_PROTOCOL);
    assert_eq!(data["data"]["handle"], attached.handle);
    assert_eq!(data["data"]["channel"]["state"], "attached");
    let channel_id = attached.status.channel_id.clone();
    hub.publish_task(&channel_id, "run-1", None, "do the thing")
        .unwrap();
    let task = match sub.recv_timeout(Duration::from_millis(100)) {
        gd_mcp::session_stream::StreamRecv::Event(event) => event,
        other => panic!("expected task event, got {other:?}"),
    };
    assert_eq!(task.event, "task");
    let task_data: Value = serde_json::from_str(&task.data).unwrap();
    assert_eq!(task_data["data"]["run_id"], "run-1");
    assert!(task.id.is_some());
    drop(sub);
    // SSE-attached channel is detached when its last stream closes.
    assert!(!hub.has_channel(&channel_id));
    assert!(hub.status(&channel_id).is_err());

    // POST-attached channel stays alive for replay subscriptions.
    let attached = hub.attach(attach_req(ChannelType::Antigravity)).unwrap();
    let channel_id = attached.status.channel_id.clone();
    let sub = hub.subscribe(&channel_id, &attached.handle, None).unwrap();
    let first = hub
        .publish_steer(&channel_id, "run-1", "steer one")
        .unwrap();
    drop(sub);
    let second = hub
        .publish_steer(&channel_id, "run-1", "steer two")
        .unwrap();
    assert!(second > first);
    let sub = hub
        .subscribe(&channel_id, &attached.handle, Some(first))
        .unwrap();
    let replay = match sub.recv_timeout(Duration::from_millis(100)) {
        gd_mcp::session_stream::StreamRecv::Event(event) => event,
        other => panic!("expected replay event, got {other:?}"),
    };
    assert_eq!(replay.id.as_deref(), Some(second.to_string().as_str()));
    assert!(replay.data.contains("steer two"));
    drop(sub);
    // POST-attached channel remains until detach/idle.
    assert!(hub.status(&channel_id).is_ok());
}
