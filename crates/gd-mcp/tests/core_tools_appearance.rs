mod support;

use gd_discovery::default_catalog;
use gd_mcp::core_tools::RunnerError;
use serde_json::json;
use support::core_tools::{
    assert_static_argv_safe, error_code_from_result, execute, executor, fail, ok, runner_error,
    FakeRunner, TempHome,
};

#[test]
fn appearance_sets_toggles_and_reads_back() {
    let home = TempHome::new("appearance");
    let runner = FakeRunner::new(vec![ok("false\n"), ok("true\n"), ok("true\n")]);
    let exec = executor(&runner, &home.home);
    let dark = execute(&exec, "core.appearance", json!({"mode": "dark"})).unwrap();
    assert_eq!(dark["mode"], "dark");
    assert_eq!(dark["requested"], "dark");
    assert_eq!(dark["previous"], "light");
    assert_eq!(dark["action"], "mode");
    assert_eq!(dark["readback"]["dark"], true);
    assert_eq!(dark["readback"]["mode"], "dark");
    assert_eq!(dark["readback"]["verified"], true);
    let calls = runner.calls();
    assert_eq!(calls.len(), 3);
    assert_static_argv_safe(&calls);
    assert!(calls[0].args[1].contains("get dark mode"));
    assert_eq!(calls[0].args[2], "--");
    assert!(calls[1].args[1].contains("set dark mode"));
    assert_eq!(calls[1].args[2], "--");
    assert_eq!(calls[1].args[3], "true");
    assert!(calls[2].args[1].contains("get dark mode"));

    let runner = FakeRunner::new(vec![ok("true"), ok("false"), ok("false")]);
    let exec = executor(&runner, &home.home);
    let light = execute(&exec, "core.appearance", json!({"mode": "light"})).unwrap();
    assert_eq!(light["mode"], "light");
    assert_eq!(light["previous"], "dark");
    assert_eq!(runner.calls()[1].args[3], "false");

    let runner = FakeRunner::new(vec![ok("true"), ok("false"), ok("false")]);
    let exec = executor(&runner, &home.home);
    let toggled = execute(&exec, "core.appearance", json!({"mode": "toggle"})).unwrap();
    assert_eq!(toggled["requested"], "toggle");
    assert_eq!(toggled["mode"], "light");
    assert_eq!(toggled["previous"], "dark");
    assert_eq!(runner.calls().len(), 3);

    // Already in the requested state: no set call, readback still queried.
    let runner = FakeRunner::new(vec![ok("true"), ok("true")]);
    let exec = executor(&runner, &home.home);
    let unchanged = execute(&exec, "core.appearance", json!({"mode": "dark"})).unwrap();
    assert_eq!(unchanged["mode"], "dark");
    assert_eq!(runner.calls().len(), 2);
}

#[test]
fn appearance_readback_and_permission_errors_are_honest() {
    let home = TempHome::new("appearance-errors");
    let runner = FakeRunner::new(vec![ok("false"), ok("true"), ok("false")]);
    let exec = executor(&runner, &home.home);
    let mismatch = execute(&exec, "core.appearance", json!({"mode": "dark"}));
    assert_eq!(error_code_from_result(&mismatch), "readback_failed");

    let runner = FakeRunner::new(vec![ok("maybe")]);
    let exec = executor(&runner, &home.home);
    let garbage = execute(&exec, "core.appearance", json!({"mode": "dark"}));
    assert_eq!(error_code_from_result(&garbage), "readback_failed");

    let runner = FakeRunner::new(vec![fail(
        1,
        "execution error: Not authorized to send Apple events (-1743)",
    )]);
    let exec = executor(&runner, &home.home);
    let denied = execute(&exec, "core.appearance", json!({"mode": "dark"}));
    assert_eq!(error_code_from_result(&denied), "permission_denied");

    for (error, code) in [
        (RunnerError::Timeout, "timeout"),
        (RunnerError::Spawn("missing".into()), "backend_unavailable"),
        (RunnerError::OutputLimit, "output_too_large"),
    ] {
        let runner = FakeRunner::new(vec![runner_error(error)]);
        let exec = executor(&runner, &home.home);
        let result = execute(&exec, "core.appearance", json!({"mode": "dark"}));
        assert_eq!(error_code_from_result(&result), code);
    }
}

#[test]
fn appearance_validates_arguments() {
    let home = TempHome::new("appearance-args");
    let runner = FakeRunner::new(vec![]);
    let exec = executor(&runner, &home.home);
    for input in [
        json!({}),
        json!({"mode": "auto"}),
        json!({"mode": 42}),
        json!({"mode": "dark", "extra": true}),
        json!(null),
        json!({"mode": ""}),
    ] {
        let result = execute(&exec, "core.appearance", input);
        assert_eq!(error_code_from_result(&result), "invalid_args");
    }
    assert!(runner.calls().is_empty());
}

#[test]
fn hand_to_user_tracks_pause_state_and_continue() {
    let home = TempHome::new("hand");
    let runner = FakeRunner::new(vec![]);
    let exec = executor(&runner, &home.home);
    assert!(!exec.hand_to_user_state().paused);

    let paused = execute(
        &exec,
        "core.hand_to_user",
        json!({"reason": "solve captcha", "app": "Safari"}),
    )
    .unwrap();
    assert_eq!(paused["action"], "pause");
    assert_eq!(paused["paused"], true);
    assert_eq!(paused["reason"], "solve captcha");
    assert_eq!(paused["app"], "Safari");
    assert_eq!(paused["readback"]["paused"], true);
    let state = exec.hand_to_user_state();
    assert!(state.paused);
    assert_eq!(state.reason.as_deref(), Some("solve captcha"));
    assert_eq!(state.app.as_deref(), Some("Safari"));

    let resumed = execute(&exec, "core.hand_to_user", json!({"action": "continue"})).unwrap();
    assert_eq!(resumed["action"], "continue");
    assert_eq!(resumed["paused"], false);
    assert_eq!(resumed["reason"], serde_json::Value::Null);
    assert!(!exec.hand_to_user_state().paused);

    let explicit = execute(
        &exec,
        "core.hand_to_user",
        json!({"action": "pause", "reason": "2fa", "app": "Mail"}),
    )
    .unwrap();
    assert_eq!(explicit["paused"], true);
    assert_eq!(explicit["reason"], "2fa");
    let legacy = execute(&exec, "core.hand_to_user", json!({"continue": true})).unwrap();
    assert_eq!(legacy["action"], "continue");
    assert_eq!(legacy["paused"], false);

    for input in [
        json!({"action": "stop"}),
        json!({"action": 1}),
        json!({"reason": 5}),
        json!({"app": 5}),
        json!({"continue": "yes"}),
        json!({"action": "pause", "extra": 1}),
        json!([]),
    ] {
        let result = execute(&exec, "core.hand_to_user", input);
        assert_eq!(error_code_from_result(&result), "invalid_args");
    }
    assert!(runner.calls().is_empty());
}

#[test]
fn unknown_core_actions_and_internal_sh_are_not_exposed() {
    let home = TempHome::new("unknown");
    let runner = FakeRunner::new(vec![]);
    let exec = executor(&runner, &home.home);
    for action in [
        "core.sh",
        "core.unknown",
        "core.appearance.sh",
        "core.files.rename_all",
    ] {
        let result = execute(&exec, action, json!({}));
        assert_eq!(error_code_from_result(&result), "not_found", "{action}");
    }
    let catalog = default_catalog();
    assert!(catalog.guide("core.sh").is_none());
    assert!(catalog
        .entries()
        .iter()
        .all(|entry| entry.id != "core.sh" && entry.id != "sh"));
}
