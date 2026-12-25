mod support;

use std::fs;
use std::sync::{Arc, Mutex};

use gd_mcp::core_tools::CommandOutput;
use serde_json::json;
use support::core_tools::{
    assert_static_argv_safe, error_code_from_result, execute, executor, ok, FakeRunner, TempHome,
};

#[test]
fn textedit_write_document_verifies_script_readback() {
    let home = TempHome::new("textedit");
    let write = json!({"ok": true, "name": "Untitled", "saved": false});
    let read = json!({"ok": true, "name": "Untitled", "text": "hello\n"});
    let runner = FakeRunner::new(vec![ok(&write.to_string()), ok(&read.to_string())]);
    let exec = executor(&runner, &home.home);
    let written = execute(
        &exec,
        "core.textedit",
        json!({
            "action": "write_document",
            "text": "hello",
            "open_with": "textedit"
        }),
    )
    .expect("write textedit document");
    assert_eq!(written["tool"], "textedit");
    assert_eq!(written["action"], "write_document");
    assert_eq!(written["name"], "Untitled");
    assert_eq!(written["chars"], 5);
    assert_eq!(written["saved"], false);
    assert_eq!(written["open_with"], "textedit");
    assert_eq!(written["readback"]["text_matches"], true);
    assert_eq!(written["readback"]["verified"], true);
    let calls = runner.calls();
    assert_eq!(calls.len(), 2);
    assert_static_argv_safe(&calls);
    assert_eq!(calls[0].args[4], "--");
    assert_eq!(calls[0].args[5], "hello");
    assert_eq!(calls[0].args[6], "");
    assert!(!calls[0].args[3].contains("hello"));
    assert_eq!(calls[1].args.len(), 5);
}

#[test]
fn pages_write_document_with_save_path_reads_back_the_file() {
    let home = TempHome::new("pages-save");
    let save_path = home.documents().join("report.pages");
    let expected = save_path.to_string_lossy().into_owned();
    let seen: Arc<Mutex<Option<Vec<String>>>> = Arc::new(Mutex::new(None));
    let recording = seen.clone();
    let runner = FakeRunner::with_handler(move |request| {
        *recording.lock().unwrap() = Some(request.args.clone());
        let destination = &request.args[6];
        fs::write(destination, b"PAGES").unwrap();
        let payload = json!({"ok": true, "name": "report", "saved": true});
        Ok(CommandOutput::success(payload.to_string()))
    });
    let exec = executor(&runner, &home.home);
    let written = execute(
        &exec,
        "core.pages",
        json!({
            "action": "write_document",
            "text": "page body",
            "save_path": expected,
            "open_with": "pages"
        }),
    )
    .expect("write pages document");
    assert_eq!(written["tool"], "pages");
    assert_eq!(written["saved"], true);
    assert_eq!(written["readback"]["saved_file"], true);
    assert_eq!(written["readback"]["verified"], true);
    assert_eq!(written["readback"]["size_bytes"], 5);
    assert_eq!(written["save_path"], expected);
    assert!(save_path.exists());
    let args = seen.lock().unwrap().clone().unwrap();
    assert_eq!(args[0], "-l");
    assert_eq!(args[1], "JavaScript");
    assert_eq!(args[4], "--");
    assert_eq!(args[5], "page body");
    assert_eq!(args[6], expected);
    assert!(!args[3].contains("page body"));
    let calls = runner.calls();
    assert_eq!(calls.len(), 1);
    assert_static_argv_safe(&calls);
}

#[test]
fn write_document_readback_and_text_mismatch_fail() {
    let home = TempHome::new("documents-readback");
    let write = json!({"ok": true, "name": "Doc", "saved": false});
    let wrong = json!({"ok": true, "name": "Doc", "text": "different"});
    let runner = FakeRunner::new(vec![ok(&write.to_string()), ok(&wrong.to_string())]);
    let exec = executor(&runner, &home.home);
    let mismatch = execute(
        &exec,
        "core.pages",
        json!({"action": "write_document", "text": "expected"}),
    );
    assert_eq!(error_code_from_result(&mismatch), "readback_failed");

    let runner = FakeRunner::new(vec![ok(r#"{"ok":false,"error":"no_document"}"#)]);
    let exec = executor(&runner, &home.home);
    let no_doc = execute(
        &exec,
        "core.textedit",
        json!({"action": "write_document", "text": "expected"}),
    );
    assert_eq!(error_code_from_result(&no_doc), "not_found");

    // Save script reports success but no file appeared -> honest readback failure.
    let runner = FakeRunner::with_handler(|_request| {
        let payload = json!({"ok": true, "name": "Ghost", "saved": true});
        Ok(CommandOutput::success(payload.to_string()))
    });
    let exec = executor(&runner, &home.home);
    let ghost_path = home
        .desktop()
        .join("ghost.txt")
        .to_string_lossy()
        .into_owned();
    let missing_file = execute(
        &exec,
        "core.textedit",
        json!({
            "action": "write_document",
            "text": "x",
            "save_path": ghost_path
        }),
    );
    assert_eq!(error_code_from_result(&missing_file), "readback_failed");
}

#[test]
fn write_document_save_path_is_guarded_and_args_validated() {
    let home = TempHome::new("documents-guard");
    home.file(".ssh/secret.txt", "secret");
    fs::create_dir_all(home.desktop().join("dir")).unwrap();
    let runner = FakeRunner::new(vec![]);
    let exec = executor(&runner, &home.home);
    let absolute_ssh = home
        .home
        .join(".ssh/out.txt")
        .to_string_lossy()
        .into_owned();
    for input in [
        json!({"action": "write_document", "text": "x", "save_path": ".ssh/out.txt"}),
        json!({"action": "write_document", "text": "x", "save_path": absolute_ssh}),
        json!({"action": "write_document", "text": "x", "save_path": "../escape.txt"}),
        json!({"action": "write_document", "text": "x", "save_path": "dir"}),
        json!({"action": "write_document", "text": "x", "save_path": "missing/out.txt"}),
    ] {
        let result = execute(&exec, "core.pages", input);
        let code = error_code_from_result(&result);
        assert!(
            matches!(code, "forbidden_path" | "invalid_args" | "not_found"),
            "unexpected code {code}"
        );
    }
    for input in [
        json!({"text": "x"}),
        json!({"action": "write_document"}),
        json!({"action": "write_document", "text": 7}),
        json!({"action": "write_document", "text": "x", "extra": true}),
        json!({"action": "write_document", "text": "x".repeat(100_001)}),
        json!({"action": "write_document", "text": "x", "save_path": 7}),
        json!({"action": "append", "text": "x"}),
        json!({"action": "write_document", "text": "x", "open_with": ""}),
    ] {
        let result = execute(&exec, "core.textedit", input);
        assert_eq!(error_code_from_result(&result), "invalid_args");
    }
    assert!(runner.calls().is_empty());
}
