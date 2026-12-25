mod support;

use std::fs;
use std::sync::{Arc, Mutex};

use gd_mcp::core_tools::CommandOutput;
use serde_json::json;
use support::core_tools::{
    assert_static_argv_safe, error_code_from_result, execute, executor, fail, ok, FakeRunner,
    TempHome,
};

#[test]
fn shortcuts_list_and_run_use_cli_argv_and_list_readback() {
    let home = TempHome::new("shortcuts-list-run");
    let runner = FakeRunner::new(vec![
        ok("Alpha\nBeta\n\n"),
        ok("Alpha\nBeta\n\n"),
        ok("run output"),
    ]);
    let exec = executor(&runner, &home.home);
    let listed = execute(&exec, "core.shortcuts", json!({"action": "list"})).unwrap();
    assert_eq!(listed["action"], "list");
    assert_eq!(listed["shortcuts"], json!(["Alpha", "Beta"]));
    assert_eq!(listed["count"], 2);
    assert_eq!(listed["truncated"], false);
    assert_eq!(listed["readback"]["listed"], 2);
    assert_eq!(listed["readback"]["verified"], true);
    assert_eq!(runner.calls()[0].args, vec!["list".to_string()]);

    let ran = execute(
        &exec,
        "core.shortcuts",
        json!({"action": "run", "name": "Beta"}),
    )
    .unwrap();
    assert_eq!(ran["action"], "run");
    assert_eq!(ran["name"], "Beta");
    assert_eq!(ran["readback"]["listed"], true);
    assert_eq!(ran["readback"]["verified"], true);
    let calls = runner.calls();
    assert_eq!(calls.len(), 3);
    assert_eq!(calls[0].args, vec!["list".to_string()]);
    assert_eq!(calls[1].args, vec!["list".to_string()]);
    assert_eq!(calls[2].args, vec!["run".to_string(), "Beta".to_string()]);
    assert_eq!(calls[2].timeout_ms, 30_000);
    assert_static_argv_safe(&calls);

    let runner = FakeRunner::new(vec![ok("Alpha\n")]);
    let exec = executor(&runner, &home.home);
    let missing = execute(
        &exec,
        "core.shortcuts",
        json!({"action": "run", "name": "Nope"}),
    );
    assert_eq!(error_code_from_result(&missing), "not_found");
    assert_eq!(runner.calls().len(), 1);

    let runner = FakeRunner::new(vec![ok("Alpha\n"), fail(1, "Not authorized")]);
    let exec = executor(&runner, &home.home);
    let denied = execute(
        &exec,
        "core.shortcuts",
        json!({"action": "run", "name": "Alpha"}),
    );
    assert_eq!(error_code_from_result(&denied), "permission_denied");
}

#[test]
fn shortcuts_create_writes_plist_runs_static_sign_and_verifies_file() {
    let home = TempHome::new("shortcuts-create");
    let captured: Arc<Mutex<Option<(String, String, String)>>> = Arc::new(Mutex::new(None));
    let captures = captured.clone();
    let runner = FakeRunner::with_handler(move |request| {
        assert_eq!(request.program, "/usr/bin/shortcuts");
        let input = arg_after(&request.args, "--input");
        let output = arg_after(&request.args, "--output");
        let xml = fs::read_to_string(&input).unwrap();
        fs::write(&output, b"SIGNED").unwrap();
        *captures.lock().unwrap() = Some((xml, input, output));
        Ok(CommandOutput::success(""))
    });
    let exec = executor(&runner, &home.home);
    let created = execute(
        &exec,
        "core.shortcuts",
        json!({
            "action": "create",
            "name": "My Shortcut",
            "actions": [
                {"type": "show_result", "text": "hello <&>"},
                {"type": "open_url", "url": "https://example.com/x?a=1&b=2"}
            ]
        }),
    )
    .expect("create shortcut");
    assert_eq!(created["action"], "create");
    assert_eq!(created["name"], "My Shortcut");
    assert_eq!(created["signed_file"], true);
    assert_eq!(created["readback"]["signed_file"], true);
    assert_eq!(created["readback"]["size_bytes"], 6);
    assert_eq!(created["readback"]["verified"], true);
    assert_eq!(created["actions"], json!(["show_result", "open_url"]));
    assert!(created["limitation"].as_str().unwrap().contains("import"));
    let path = created["path"].as_str().unwrap();
    assert!(path.ends_with("My Shortcut.shortcut"));
    assert_eq!(fs::read(path).unwrap(), b"SIGNED");

    let calls = runner.calls();
    assert_eq!(calls.len(), 1);
    assert_static_argv_safe(&calls);
    let request = &calls[0];
    assert_eq!(request.args[0], "sign");
    assert_eq!(
        request.args[1..4],
        [
            "--mode".to_string(),
            "anyone".to_string(),
            "--input".to_string()
        ]
    );
    assert!(request.args.iter().any(|arg| arg == "--output"));
    let (xml, unsigned, output) = captured.lock().unwrap().clone().unwrap();
    assert_eq!(output, path);
    assert!(!std::path::Path::new(&unsigned).exists());
    assert!(xml.contains("WFWorkflowName"));
    assert!(xml.contains("is.workflow.actions.showresult"));
    assert!(xml.contains("is.workflow.actions.openurl"));
    assert!(xml.contains("hello &lt;&amp;&gt;"));
    assert!(xml.contains("https://example.com/x?a=1&amp;b=2"));
    assert!(!xml.contains("hello <&>"));

    // Existing destination is rejected before calling the signer.
    let again = execute(
        &exec,
        "core.shortcuts",
        json!({
            "action": "create",
            "name": "My Shortcut",
            "actions": [{"type": "text", "text": "x"}]
        }),
    );
    assert_eq!(error_code_from_result(&again), "invalid_args");
    assert_eq!(runner.calls().len(), 1);
}

#[test]
fn shortcuts_create_failure_cleans_temp_and_reports_readback() {
    let home = TempHome::new("shortcuts-fail");
    let unsigned_path: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let seen = unsigned_path.clone();
    let runner = FakeRunner::with_handler(move |request| {
        let input = arg_after(&request.args, "--input");
        *seen.lock().unwrap() = Some(input);
        Ok(CommandOutput::failure(1, "sign failed"))
    });
    let exec = executor(&runner, &home.home);
    let failed = execute(
        &exec,
        "core.shortcuts",
        json!({
            "action": "create",
            "name": "Bad",
            "actions": [{"type": "speak_text", "text": "hi"}]
        }),
    );
    assert_eq!(error_code_from_result(&failed), "backend_error");
    let input = unsigned_path.lock().unwrap().clone().unwrap();
    assert!(!std::path::Path::new(&input).exists());
    assert!(!home.desktop().join("Bad.shortcut").exists());

    let runner = FakeRunner::with_handler(move |_request| Ok(CommandOutput::success("")));
    let exec = executor(&runner, &home.home);
    let missing = execute(
        &exec,
        "core.shortcuts",
        json!({
            "action": "create",
            "name": "MissingOutput",
            "actions": [{"type": "text", "text": "hi"}]
        }),
    );
    assert_eq!(error_code_from_result(&missing), "readback_failed");
}

#[test]
fn shortcuts_validate_inputs_and_sign_is_not_an_action() {
    let home = TempHome::new("shortcuts-args");
    let runner = FakeRunner::new(vec![]);
    let exec = executor(&runner, &home.home);
    let many_actions: Vec<serde_json::Value> = (0..21)
        .map(|_| json!({"type": "text", "text": "x"}))
        .collect();
    for input in [
        json!({"action": "sign", "name": "x"}),
        json!({"action": "create"}),
        json!({"action": "create", "name": "x"}),
        json!({"action": "create", "name": "x", "actions": []}),
        json!({"action": "create", "name": "../escape", "actions": [{"type": "text", "text": "x"}]}),
        json!({"action": "create", "name": "x", "actions": [{"type": "nope", "text": "x"}]}),
        json!({"action": "create", "name": "x", "actions": [{"type": "show_result"}]}),
        json!({"action": "create", "name": "x", "actions": [{"type": "open_url"}]}),
        json!({"action": "create", "name": "x", "actions": [{"type": "text", "text": "x", "extra": 1}]}),
        json!({"action": "create", "name": "x", "actions": many_actions}),
        json!({"action": "run"}),
        json!({"action": "run", "name": ""}),
        json!({"action": "list", "extra": 1}),
    ] {
        let result = execute(&exec, "core.shortcuts", input);
        assert_eq!(error_code_from_result(&result), "invalid_args");
    }
    assert!(runner.calls().is_empty());
}

fn arg_after(args: &[String], flag: &str) -> String {
    let index = args
        .iter()
        .position(|arg| arg == flag)
        .unwrap_or_else(|| panic!("missing {flag} in {args:?}"));
    args[index + 1].clone()
}
