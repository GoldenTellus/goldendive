mod support;

use serde_json::json;
use support::core_tools::{
    assert_static_argv_safe, error_code_from_result, execute, executor, ok, FakeRunner, TempHome,
};

#[test]
fn numbers_create_and_read_table_roundtrip_with_readback() {
    let home = TempHome::new("numbers");
    let create = json!({"ok": true, "name": "Sheet1", "row_count": 2, "column_count": 2});
    let read = json!({
        "ok": true,
        "name": "Sheet1",
        "rows": [["A", 1], ["B", true]],
        "row_count": 2,
        "column_count": 2
    });
    let runner = FakeRunner::new(vec![
        ok(&create.to_string()),
        ok(&read.to_string()),
        ok(&read.to_string()),
    ]);
    let exec = executor(&runner, &home.home);
    let created = execute(
        &exec,
        "core.numbers",
        json!({"action": "create_table", "rows": [["A", 1], ["B", true]]}),
    )
    .expect("create table");
    assert_eq!(created["action"], "create_table");
    assert_eq!(created["name"], "Sheet1");
    assert_eq!(created["row_count"], 2);
    assert_eq!(created["column_count"], 2);
    assert_eq!(created["readback"]["verified"], true);
    let calls = runner.calls();
    assert_eq!(calls.len(), 2);
    assert_static_argv_safe(&calls);
    assert_eq!(calls[0].args[0], "-l");
    assert_eq!(calls[0].args[1], "JavaScript");
    assert_eq!(calls[0].args[4], "--");
    assert_eq!(calls[0].args[5], r#"[["A",1],["B",true]]"#);
    assert!(!calls[0].args[3].contains("\"A\""));
    assert_static_argv_safe(&calls);

    let readback =
        execute(&exec, "core.numbers", json!({"action": "read_table"})).expect("read table");
    assert_eq!(readback["action"], "read_table");
    assert_eq!(readback["rows"], json!([["A", 1], ["B", true]]));
    assert_eq!(readback["row_count"], 2);
    assert_eq!(readback["column_count"], 2);
    assert_eq!(readback["readback"]["verified"], true);
    assert_eq!(runner.calls().len(), 3);
}

#[test]
fn numbers_readback_mismatch_and_no_document_errors() {
    let home = TempHome::new("numbers-errors");
    let create = json!({"ok": true, "name": "Sheet1", "row_count": 1, "column_count": 1});
    let wrong = json!({
        "ok": true,
        "name": "Sheet1",
        "rows": [["WRONG"]],
        "row_count": 1,
        "column_count": 1
    });
    let runner = FakeRunner::new(vec![ok(&create.to_string()), ok(&wrong.to_string())]);
    let exec = executor(&runner, &home.home);
    let mismatch = execute(
        &exec,
        "core.numbers",
        json!({"action": "create_table", "rows": [["A"]]}),
    );
    assert_eq!(error_code_from_result(&mismatch), "readback_failed");

    let runner = FakeRunner::new(vec![ok(r#"{"ok":false,"error":"no_document"}"#)]);
    let exec = executor(&runner, &home.home);
    let missing = execute(&exec, "core.numbers", json!({"action": "read_table"}));
    assert_eq!(error_code_from_result(&missing), "not_found");
}

#[test]
fn numbers_validate_rows_and_actions() {
    let home = TempHome::new("numbers-args");
    let runner = FakeRunner::new(vec![]);
    let exec = executor(&runner, &home.home);
    let wide: Vec<serde_json::Value> = (0..51).map(|i| json!(i)).collect();
    let tall: Vec<serde_json::Value> = (0..101).map(|_| json!(["x"])).collect();
    for input in [
        json!({"action": "create_table"}),
        json!({"action": "create_table", "rows": []}),
        json!({"action": "create_table", "rows": "nope"}),
        json!({"action": "create_table", "rows": [["a"], ["b", "c"]]}),
        json!({"action": "create_table", "rows": [[]]}),
        json!({"action": "create_table", "rows": [[null]]}),
        json!({"action": "create_table", "rows": [[{"x": 1}]]}),
        json!({"action": "create_table", "rows": [wide]}),
        json!({"action": "create_table", "rows": tall}),
        json!({"action": "create_table", "rows": [["x"]], "extra": 1}),
        json!({"action": "read_table", "rows": [["x"]]}),
        json!({"action": "delete_table"}),
        json!({"action": "create_table", "rows": [["x"]], "extra": true}),
    ] {
        let result = execute(&exec, "core.numbers", input);
        assert_eq!(error_code_from_result(&result), "invalid_args");
    }
    assert!(runner.calls().is_empty());
}

#[test]
fn keynote_update_chart_verifies_type_and_legend_readback() {
    let home = TempHome::new("keynote");
    let update = json!({"ok": true, "chart_type": "bar"});
    let readback = json!({"ok": true, "chart_type": "bar chart", "legend": true});
    let runner = FakeRunner::new(vec![ok(&update.to_string()), ok(&readback.to_string())]);
    let exec = executor(&runner, &home.home);
    let updated = execute(
        &exec,
        "core.keynote",
        json!({"action": "update_chart", "chart_type": "bar", "legend": true}),
    )
    .expect("update chart");
    assert_eq!(updated["action"], "update_chart");
    assert_eq!(updated["chart_type"], "bar");
    assert_eq!(updated["legend"], true);
    assert_eq!(updated["readback"]["chart_type"], "bar chart");
    assert_eq!(updated["readback"]["legend"], true);
    assert_eq!(updated["readback"]["verified"], true);
    let calls = runner.calls();
    assert_eq!(calls.len(), 2);
    assert_static_argv_safe(&calls);
    assert_eq!(calls[0].args[4], "--");
    assert_eq!(calls[0].args[5], "bar");
    assert_eq!(calls[0].args[6], "true");
    assert_eq!(calls[1].args.len(), 5);

    let update = json!({"ok": true, "chart_type": "line"});
    let readback = json!({"ok": true, "chart_type": "line chart", "legend": "Sales"});
    let runner = FakeRunner::new(vec![ok(&update.to_string()), ok(&readback.to_string())]);
    let exec = executor(&runner, &home.home);
    let named = execute(
        &exec,
        "core.keynote",
        json!({"action": "update_chart", "chart_type": "line", "legend": "Sales"}),
    )
    .unwrap();
    assert_eq!(named["legend"], "Sales");
    assert_eq!(runner.calls()[0].args[6], "\"Sales\"");
    assert!(!runner.calls()[0].args[3].contains("Sales"));

    let update = json!({"ok": true, "chart_type": "pie"});
    let readback = json!({"ok": true, "chart_type": "pie chart", "legend": null});
    let runner = FakeRunner::new(vec![ok(&update.to_string()), ok(&readback.to_string())]);
    let exec = executor(&runner, &home.home);
    let plain = execute(
        &exec,
        "core.keynote",
        json!({"action": "update_chart", "chart_type": "pie"}),
    )
    .unwrap();
    assert_eq!(plain["legend"], serde_json::Value::Null);
    assert_eq!(runner.calls()[0].args[6], "null");
}

#[test]
fn keynote_readback_failures_and_argument_validation() {
    let home = TempHome::new("keynote-errors");
    let update = json!({"ok": true, "chart_type": "area"});
    let wrong_type = json!({"ok": true, "chart_type": "pie chart", "legend": null});
    let runner = FakeRunner::new(vec![ok(&update.to_string()), ok(&wrong_type.to_string())]);
    let exec = executor(&runner, &home.home);
    let mismatch = execute(
        &exec,
        "core.keynote",
        json!({"action": "update_chart", "chart_type": "area"}),
    );
    assert_eq!(error_code_from_result(&mismatch), "readback_failed");

    let wrong_legend = json!({"ok": true, "chart_type": "area chart", "legend": false});
    let runner = FakeRunner::new(vec![ok(&update.to_string()), ok(&wrong_legend.to_string())]);
    let exec = executor(&runner, &home.home);
    let legend = execute(
        &exec,
        "core.keynote",
        json!({"action": "update_chart", "chart_type": "area", "legend": true}),
    );
    assert_eq!(error_code_from_result(&legend), "readback_failed");

    let runner = FakeRunner::new(vec![ok(r#"{"ok":false,"error":"no_chart"}"#)]);
    let exec = executor(&runner, &home.home);
    let no_chart = execute(
        &exec,
        "core.keynote",
        json!({"action": "update_chart", "chart_type": "bar"}),
    );
    assert_eq!(error_code_from_result(&no_chart), "not_found");

    let runner = FakeRunner::new(vec![]);
    let exec = executor(&runner, &home.home);
    for input in [
        json!({"action": "update_chart"}),
        json!({"action": "update_chart", "chart_type": "radar"}),
        json!({"action": "update_chart", "chart_type": "bar", "legend": 3}),
        json!({"action": "update_chart", "chart_type": "bar", "legend": "\n"}),
        json!({"action": "update_chart", "chart_type": "bar", "extra": 1}),
        json!({"action": "read_chart"}),
    ] {
        let result = execute(&exec, "core.keynote", input);
        assert_eq!(error_code_from_result(&result), "invalid_args");
    }
    assert!(runner.calls().is_empty());
}
