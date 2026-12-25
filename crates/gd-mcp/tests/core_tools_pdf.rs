mod support;

use std::fs::OpenOptions;

use serde_json::json;
use support::core_tools::{
    assert_static_argv_safe, error_code_from_result, execute, executor, fail, ok, FakeRunner,
    TempHome,
};

const PDFKIT_OK: &str = r#"{"ok":true,"pages":2,"text":"hello pdf","truncated":false}"#;

#[test]
fn read_pdf_uses_static_jxa_pdfkit_and_verifies_readback() {
    let home = TempHome::new("pdf-kit");
    let pdf = home.file("Desktop/doc.pdf", "%PDF-1.4 fake");
    let runner = FakeRunner::new(vec![ok(PDFKIT_OK)]);
    let exec = executor(&runner, &home.home);

    let result = execute(
        &exec,
        "core.files",
        json!({"action": "read_pdf", "path": "doc.pdf"}),
    )
    .expect("read_pdf should succeed");
    assert_eq!(result["action"], "read_pdf");
    assert_eq!(result["pages"], 2);
    assert_eq!(result["text"], "hello pdf");
    assert_eq!(result["extraction"], "pdfkit");
    assert_eq!(result["truncated"], false);
    assert_eq!(result["size_bytes"], 13);
    assert_eq!(result["readback"]["verified"], true);
    assert_eq!(result["readback"]["path_exists"], true);
    assert_eq!(result["readback"]["text_chars"], 9);
    assert_eq!(
        result["resolved_path"].as_str().unwrap(),
        pdf.to_string_lossy()
    );

    let calls = runner.calls();
    assert_eq!(calls.len(), 1);
    assert_static_argv_safe(&calls);
    let request = &calls[0];
    assert_eq!(request.program, "/usr/bin/osascript");
    assert_eq!(request.args[0], "-l");
    assert_eq!(request.args[1], "JavaScript");
    assert_eq!(request.args[2], "-e");
    assert!(request.args[3].contains("PDFKit"));
    assert_eq!(request.args[4], "--");
    assert_eq!(request.args[5], pdf.to_string_lossy());
    assert!(!request.args[3].contains("doc.pdf"));
    assert_eq!(request.timeout_ms, 30_000);
}

#[test]
fn read_pdf_falls_back_to_mdls_and_textutil() {
    let home = TempHome::new("pdf-fallback");
    let pdf = home.file("Documents/doc.pdf", "%PDF-1.4 fake");
    let runner = FakeRunner::new(vec![
        fail(1, "PDFKit script failed"),
        ok("3\n"),
        ok("fallback text"),
    ]);
    let exec = executor(&runner, &home.home);

    let result = execute(
        &exec,
        "core.files",
        json!({"action": "read_pdf", "path": "doc.pdf"}),
    )
    .expect("fallback should succeed");
    assert_eq!(result["extraction"], "mdls_textutil");
    assert_eq!(result["pages"], 3);
    assert_eq!(result["text"], "fallback text");
    assert_eq!(result["readback"]["verified"], true);
    assert_eq!(result["readback"]["pages"], 3);

    let calls = runner.calls();
    assert_eq!(calls.len(), 3);
    assert_static_argv_safe(&calls);
    assert_eq!(calls[0].program, "/usr/bin/osascript");
    assert_eq!(calls[1].program, "/usr/bin/mdls");
    assert_eq!(
        calls[1].args,
        vec![
            "-raw".to_string(),
            "-name".to_string(),
            "kMDItemNumberOfPages".to_string(),
            pdf.to_string_lossy().into_owned()
        ]
    );
    assert_eq!(calls[2].program, "/usr/bin/textutil");
    assert_eq!(
        calls[2].args,
        vec![
            "-convert".to_string(),
            "txt".to_string(),
            "-stdout".to_string(),
            pdf.to_string_lossy().into_owned()
        ]
    );
}

#[test]
fn read_pdf_reports_extraction_failure_and_truncates_long_text() {
    let home = TempHome::new("pdf-errors");
    home.file("Desktop/doc.pdf", "%PDF-1.4 fake");
    let runner = FakeRunner::new(vec![
        ok(r#"{"ok":false,"error":"open_failed"}"#),
        fail(1, "mdls failed"),
        fail(1, "textutil failed"),
    ]);
    let exec = executor(&runner, &home.home);
    let failed = execute(
        &exec,
        "core.files",
        json!({"action": "read_pdf", "path": "doc.pdf"}),
    );
    assert_eq!(error_code_from_result(&failed), "backend_error");
    assert_eq!(runner.calls().len(), 3);

    let long_text = "a".repeat(200_005);
    let response = json!({"ok": true, "pages": 1, "text": long_text, "truncated": false});
    let runner = FakeRunner::new(vec![ok(&response.to_string())]);
    let exec = executor(&runner, &home.home);
    let truncated = execute(
        &exec,
        "core.files",
        json!({"action": "read_pdf", "path": "doc.pdf"}),
    )
    .expect("truncated readback");
    assert_eq!(truncated["truncated"], true);
    assert_eq!(truncated["text"].as_str().unwrap().chars().count(), 200_000);
}

#[test]
fn read_pdf_validates_extension_size_and_path_guards() {
    let home = TempHome::new("pdf-guard");
    home.file("Desktop/note.txt", "not a pdf");
    home.file("Desktop/fake.pdf", "%PDF"); // directory is tested below
    std::fs::create_dir_all(home.desktop().join("dir.pdf")).unwrap();
    home.file(".ssh/secret.pdf", "%PDF");
    let runner = FakeRunner::new(vec![]);
    let exec = executor(&runner, &home.home);

    let cases = [
        (
            json!({"action": "read_pdf", "path": "note.txt"}),
            "invalid_args",
        ),
        (
            json!({"action": "read_pdf", "path": "dir.pdf"}),
            "invalid_args",
        ),
        (
            json!({"action": "read_pdf", "path": "missing.pdf"}),
            "not_found",
        ),
        (
            json!({"action": "read_pdf", "path": ".ssh/secret.pdf"}),
            "forbidden_path",
        ),
        (
            json!({"action": "read_pdf", "path": "fake.pdf", "extra": true}),
            "invalid_args",
        ),
        (json!({"action": "read_pdf"}), "invalid_args"),
    ];
    for (input, code) in cases {
        let result = execute(&exec, "core.files", input);
        assert_eq!(error_code_from_result(&result), code);
    }
    assert!(runner.calls().is_empty());

    let big = home.file("Desktop/big.pdf", "");
    let file = OpenOptions::new().write(true).open(&big).unwrap();
    file.set_len(64 * 1024 * 1024 + 1).unwrap();
    let result = execute(
        &exec,
        "core.files",
        json!({"action": "read_pdf", "path": "big.pdf"}),
    );
    assert_eq!(error_code_from_result(&result), "invalid_args");
}
