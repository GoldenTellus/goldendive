mod support;

use serde_json::json;
use support::core_tools::{
    assert_static_argv_safe, error_code_from_result, execute, executor, fail, ok, FakeRunner,
    TempHome,
};

fn list_json(items: &[(&str, &str, bool)]) -> String {
    let reminders: Vec<serde_json::Value> = items
        .iter()
        .map(|(id, name, completed)| json!({"id": id, "name": name, "completed": completed}))
        .collect();
    json!({"ok": true, "reminders": reminders, "count": reminders.len()}).to_string()
}

#[test]
fn reminders_add_passes_params_as_argv_and_verifies_readback() {
    let home = TempHome::new("reminders-add");
    let runner = FakeRunner::new(vec![
        ok(r#"{"ok":true,"id":"R1","name":"Buy milk"}"#),
        ok(&list_json(&[("R1", "Buy milk", false)])),
    ]);
    let exec = executor(&runner, &home.home);
    let added = execute(
        &exec,
        "core.reminders",
        json!({
            "action": "add",
            "title": "Buy milk",
            "list": "Work",
            "notes": "line1\nline2",
            "due_date": "2026-12-31",
            "due_time": "09:30"
        }),
    )
    .expect("add reminder");
    assert_eq!(added["action"], "add");
    assert_eq!(added["id"], "R1");
    assert_eq!(added["title"], "Buy milk");
    assert_eq!(added["list"], "Work");
    assert_eq!(added["due_date"], "2026-12-31");
    assert_eq!(added["due_time"], "09:30");
    assert_eq!(added["notes_provided"], true);
    assert_eq!(added["readback"]["found"], true);
    assert_eq!(added["readback"]["verified"], true);
    assert_eq!(added["readback"]["id"], "R1");

    let calls = runner.calls();
    assert_eq!(calls.len(), 2);
    assert_static_argv_safe(&calls);
    for call in &calls {
        assert_eq!(call.program, "/usr/bin/osascript");
        assert_eq!(call.args[0], "-l");
        assert_eq!(call.args[1], "JavaScript");
        assert_eq!(call.args[2], "-e");
        assert_eq!(call.args[4], "--");
    }
    assert_eq!(
        calls[0].args[5..],
        [
            "Work".to_string(),
            "Buy milk".to_string(),
            "line1\nline2".to_string(),
            "2026-12-31T09:30:00".to_string()
        ]
    );
    assert!(!calls[0].args[3].contains("Buy milk"));
    assert_eq!(calls[1].args[5], "Work");
}

#[test]
fn reminders_list_and_complete_use_readback() {
    let home = TempHome::new("reminders-list");
    let listing = list_json(&[("R1", "Buy milk", false), ("R2", "Call", true)]);
    let runner = FakeRunner::new(vec![ok(&listing)]);
    let exec = executor(&runner, &home.home);
    let listed = execute(
        &exec,
        "core.reminders",
        json!({"action": "list", "list": "Work"}),
    )
    .expect("list reminders");
    assert_eq!(listed["count"], 2);
    assert_eq!(listed["reminders"][0]["id"], "R1");
    assert_eq!(listed["reminders"][0]["completed"], false);
    assert_eq!(listed["reminders"][1]["completed"], true);
    assert_eq!(listed["readback"]["verified"], true);
    assert_eq!(runner.calls()[0].args[5], "Work");

    let runner = FakeRunner::new(vec![ok(&listing)]);
    let exec = executor(&runner, &home.home);
    let default_list = execute(&exec, "core.reminders", json!({"action": "list"})).unwrap();
    assert_eq!(default_list["list"], "Reminders");
    assert_eq!(runner.calls()[0].args[5], "Reminders");

    let runner = FakeRunner::new(vec![
        ok(r#"{"ok":true,"id":"R1","name":"Buy milk"}"#),
        ok(&list_json(&[("R1", "Buy milk", true)])),
    ]);
    let exec = executor(&runner, &home.home);
    let completed = execute(
        &exec,
        "core.reminders",
        json!({"action": "complete", "title": "Buy milk", "list": "Work"}),
    )
    .expect("complete reminder");
    assert_eq!(completed["action"], "complete");
    assert_eq!(completed["completed"], true);
    assert_eq!(completed["readback"]["completed"], true);
    let calls = runner.calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(
        calls[0].args[5..],
        ["Work".to_string(), "Buy milk".to_string()]
    );
    assert_static_argv_safe(&calls);
}

#[test]
fn reminders_readback_and_backend_errors_are_structured() {
    let home = TempHome::new("reminders-errors");
    let runner = FakeRunner::new(vec![
        ok(r#"{"ok":true,"id":"R1","name":"Buy milk"}"#),
        ok(&list_json(&[])),
    ]);
    let exec = executor(&runner, &home.home);
    let missing = execute(
        &exec,
        "core.reminders",
        json!({"action": "add", "title": "Buy milk"}),
    );
    assert_eq!(error_code_from_result(&missing), "readback_failed");

    let runner = FakeRunner::new(vec![
        ok(r#"{"ok":true,"id":"R1","name":"Buy milk"}"#),
        ok(&list_json(&[("R1", "Buy milk", false)])),
    ]);
    let exec = executor(&runner, &home.home);
    let still_open = execute(
        &exec,
        "core.reminders",
        json!({"action": "complete", "title": "Buy milk"}),
    );
    assert_eq!(error_code_from_result(&still_open), "readback_failed");

    let runner = FakeRunner::new(vec![ok(r#"{"ok":false,"error":"not_found"}"#)]);
    let exec = executor(&runner, &home.home);
    let missing_item = execute(
        &exec,
        "core.reminders",
        json!({"action": "complete", "title": "Nope"}),
    );
    assert_eq!(error_code_from_result(&missing_item), "not_found");

    let runner = FakeRunner::new(vec![fail(1, "Not allowed to send Apple events")]);
    let exec = executor(&runner, &home.home);
    let denied = execute(&exec, "core.reminders", json!({"action": "list"}));
    assert_eq!(error_code_from_result(&denied), "permission_denied");

    let runner = FakeRunner::new(vec![ok("not json")]);
    let exec = executor(&runner, &home.home);
    let malformed = execute(&exec, "core.reminders", json!({"action": "list"}));
    assert_eq!(error_code_from_result(&malformed), "readback_failed");
}

#[test]
fn reminders_validate_arguments() {
    let home = TempHome::new("reminders-args");
    let runner = FakeRunner::new(vec![]);
    let exec = executor(&runner, &home.home);
    for input in [
        json!({"action": "add"}),
        json!({"action": "add", "title": 7}),
        json!({"action": "add", "title": "x", "due_date": "2026-13-40"}),
        json!({"action": "add", "title": "x", "due_date": "12/31/2026"}),
        json!({"action": "add", "title": "x", "due_time": "25:00", "due_date": "2026-12-31"}),
        json!({"action": "add", "title": "x", "due_time": "09:00"}),
        json!({"action": "list", "extra": 1}),
        json!({"action": "complete"}),
        json!({"action": "delete"}),
        json!({"action": "add", "title": "x", "list": ""}),
    ] {
        let result = execute(&exec, "core.reminders", input);
        assert_eq!(error_code_from_result(&result), "invalid_args");
    }
    assert!(runner.calls().is_empty());
}
