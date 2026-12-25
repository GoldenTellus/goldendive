#[path = "channel_support/mod.rs"]
mod support;

use std::time::Duration;

use gd_mcp::channel::delegate::DelegateRun;
use gd_mcp::channel::types::ChannelConfig;
use gd_mcp::channel::{ChannelType, DelegateState, DelegateVerdict};
use support::*;

#[test]
fn delegate_run_idle_stdio_standby_and_verdict() {
    let cfg = ChannelConfig::default();
    let start = std::time::Instant::now();
    let mut run = DelegateRun::new("run-1", "ch-1", Some("thread-1".into()), &cfg, start);
    assert_eq!(run.state(), DelegateState::Running);
    run.tool_called(start + Duration::from_secs(170)).unwrap();
    assert_eq!(run.tool_calls(), 1);
    assert!(run.tick(start + Duration::from_secs(171)).is_none());
    assert!(run.tick(start + Duration::from_secs(170 + 179)).is_none());
    let outcome = run
        .tick(start + Duration::from_secs(170 + 180))
        .expect("idle timeout");
    assert_eq!(outcome.verdict, DelegateVerdict::Timeout);
    assert_eq!(outcome.code, Some("delegate_idle_timeout"));
    assert!(!outcome.ok);
    assert_eq!(run.state(), DelegateState::Timeout);

    let stdio_cfg = ChannelConfig {
        idle_timeout: Duration::from_secs(1200),
        stdio_timeout: Duration::from_secs(900),
        ..cfg.clone()
    };
    let mut stdio_run = DelegateRun::new("run-2", "ch-1", None, &stdio_cfg, start);
    assert!(stdio_run.tick(start + Duration::from_secs(899)).is_none());
    let outcome = stdio_run
        .tick(start + Duration::from_secs(900))
        .expect("stdio timeout");
    assert_eq!(outcome.verdict, DelegateVerdict::Timeout);
    assert_eq!(outcome.code, Some("delegate_stdio_timeout"));

    let mut done_run = DelegateRun::new("run-3", "ch-1", None, &cfg, start);
    let err = done_run
        .reply("wrong-run", "done", true, false, start)
        .unwrap_err();
    assert_eq!(err.code, "run_mismatch");
    let outcome = done_run
        .reply(
            "run-3",
            "all done",
            true,
            false,
            start + Duration::from_secs(5),
        )
        .unwrap();
    assert_eq!(outcome.verdict, DelegateVerdict::Done);
    assert!(outcome.ok);
    assert_eq!(outcome.code, None);
    assert_eq!(done_run.state(), DelegateState::Done);
    assert_eq!(
        done_run
            .reply("run-3", "again", true, false, start)
            .unwrap_err()
            .code,
        "delegate_finished"
    );
    assert_eq!(done_run.stop(start).verdict, DelegateVerdict::Done);

    let mut not_done = DelegateRun::new("run-4", "ch-1", None, &cfg, start);
    let outcome = not_done
        .reply("run-4", "could not finish", false, false, start)
        .unwrap();
    assert_eq!(outcome.verdict, DelegateVerdict::NotDone);
    assert_eq!(outcome.code, Some("delegate_not_done"));
    assert!(!outcome.ok);

    let mut standby = DelegateRun::new("run-5", "ch-1", None, &cfg, start);
    let outcome = standby.reply("run-5", "shown", true, true, start).unwrap();
    assert!(outcome.standby);
    assert_eq!(standby.state(), DelegateState::Standby);
    assert!(standby.standby_active(start + Duration::from_secs(149)));
    assert!(standby.tick(start + Duration::from_secs(149)).is_none());
    assert_eq!(standby.state(), DelegateState::Standby);
    assert!(standby.tick(start + Duration::from_secs(151)).is_none());
    assert_eq!(standby.state(), DelegateState::Done);
    assert!(!standby.standby_active(start + Duration::from_secs(151)));
    assert!(!standby.outcome().unwrap().standby);

    let mut stopped = DelegateRun::new("run-6", "ch-1", None, &cfg, start);
    let outcome = stopped.stop(start + Duration::from_secs(3));
    assert_eq!(outcome.verdict, DelegateVerdict::Stopped);
    assert_eq!(outcome.code, Some("delegate_stopped"));
    assert!(stopped.reply("run-6", "late", true, false, start).is_err());
    let mut failed = DelegateRun::new("run-7", "ch-1", None, &cfg, start);
    assert_eq!(
        failed.fail(start, "backend_error", "boom").verdict,
        DelegateVerdict::Error
    );
}

#[test]
fn delegate_decider_selects_only_builtin_channels() {
    use gd_mcp::channel::DelegateDecider;

    let (hub, _clock) = hub_and_clock(config());
    let decider = DelegateDecider::new(hub.clone());
    assert!(matches!(
        decider.status("claude"),
        Err(error) if error.code == "channel_unavailable"
    ));
    let claude = hub.attach(attach_req(ChannelType::ClaudeCode)).unwrap();
    let ant = hub.attach(attach_req(ChannelType::Antigravity)).unwrap();
    assert_eq!(
        DelegateDecider::parse_decider("claude-code").unwrap(),
        ChannelType::ClaudeCode
    );
    assert_eq!(
        DelegateDecider::parse_decider("agy").unwrap(),
        ChannelType::Antigravity
    );
    for external in ["opencode", "codex", "cursor"] {
        assert!(
            DelegateDecider::parse_decider(external).is_err(),
            "{external}"
        );
    }
    assert_eq!(
        decider.status("claude").unwrap().channel_id,
        claude.status.channel_id
    );
    assert_eq!(
        decider.status("antigravity").unwrap().channel_id,
        ant.status.channel_id
    );
    let run = decider
        .start_run("claude", "run-1", Some("thread-1".into()))
        .unwrap();
    assert_eq!(run.run_id(), "run-1");
    assert_eq!(run.channel_id(), claude.status.channel_id);
    assert_eq!(run.thread_id(), Some("thread-1"));
    assert!(decider.start_run("opencode", "run-2", None).is_err());
}
