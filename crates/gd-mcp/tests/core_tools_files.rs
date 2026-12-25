mod support;

use std::fs;

use serde_json::json;
use support::core_tools::{
    assert_static_argv_safe, error_code_from_result, execute, executor, FakeRunner, TempHome,
};

#[test]
fn files_list_relative_desktop_documents_and_absolute() {
    let home = TempHome::new("files-list");
    home.file("Desktop/notes/b.txt", "b");
    home.file("Desktop/notes/a.txt", "aa");
    fs::create_dir_all(home.desktop().join("notes/sub")).unwrap();
    fs::write(home.desktop().join("notes/sub/inner.txt"), "x").unwrap();
    home.file("Documents/docs/readme.md", "# hi");

    let runner = FakeRunner::new(vec![]);
    let exec = executor(&runner, &home.home);

    let listed = execute(
        &exec,
        "core.files",
        json!({"action": "list", "path": "notes"}),
    )
    .expect("relative list");
    assert_eq!(listed["action"], "list");
    assert_eq!(listed["count"], 3);
    assert_eq!(listed["truncated"], false);
    assert_eq!(listed["readback"]["verified"], true);
    assert_eq!(listed["readback"]["directory_exists"], true);
    let entries = listed["entries"].as_array().unwrap();
    let names: Vec<&str> = entries
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, vec!["a.txt", "b.txt", "sub"]);
    assert_eq!(entries[0]["kind"], "file");
    assert_eq!(entries[0]["size_bytes"], 2);
    assert_eq!(entries[2]["kind"], "dir");
    assert!(listed["resolved_path"]
        .as_str()
        .unwrap()
        .replace('\\', "/")
        .ends_with("Desktop/notes"));

    // Relative path falls back to ~/Documents when not under ~/Desktop.
    let docs = execute(
        &exec,
        "core.files",
        json!({"action": "list", "path": "docs"}),
    )
    .expect("documents list");
    assert_eq!(docs["count"], 1);
    assert_eq!(docs["entries"][0]["name"], "readme.md");
    assert!(docs["resolved_path"]
        .as_str()
        .unwrap()
        .replace('\\', "/")
        .ends_with("Documents/docs"));

    // Explicit Desktop/Documents prefixes are resolved relative to home.
    let prefixed = execute(
        &exec,
        "core.files",
        json!({"action": "list", "path": "Desktop/notes"}),
    )
    .expect("prefixed list");
    assert_eq!(prefixed["count"], 3);
    let prefixed_docs = execute(
        &exec,
        "core.files",
        json!({"action": "list", "path": "Documents/docs"}),
    )
    .expect("prefixed documents list");
    assert_eq!(prefixed_docs["count"], 1);

    // Absolute path within home and ~/ expansion are accepted.
    let absolute = home.desktop().join("notes");
    let listed_abs = execute(
        &exec,
        "core.files",
        json!({"action": "list", "path": absolute.to_string_lossy()}),
    )
    .expect("absolute list");
    assert_eq!(listed_abs["count"], 3);
    let tilde = execute(
        &exec,
        "core.files",
        json!({"action": "list", "path": "~/Documents/docs"}),
    )
    .expect("tilde list");
    assert_eq!(tilde["count"], 1);

    // No process runner was needed for pure filesystem list operations.
    assert!(runner.calls().is_empty());
    assert_static_argv_safe(&runner.calls());

    // Invalid inputs are structured errors.
    for (input, code) in [
        (json!({"action": "list"}), "invalid_args"),
        (json!({"action": "list", "path": ""}), "invalid_args"),
        (json!({"action": "list", "path": "missing"}), "not_found"),
        (
            json!({"action": "list", "path": "notes/a.txt"}),
            "invalid_args",
        ),
        (
            json!({"action": "list", "path": "notes", "extra": 1}),
            "invalid_args",
        ),
        (json!({"action": "nope", "path": "notes"}), "invalid_args"),
        (json!({"path": "notes"}), "invalid_args"),
    ] {
        let result = execute(&exec, "core.files", input);
        assert_eq!(error_code_from_result(&result), code);
    }
}

#[test]
fn files_rename_moves_real_files_and_verifies_readback() {
    let home = TempHome::new("files-rename");
    home.file("Desktop/a.txt", "hello");
    home.file("Desktop/second.txt", "two");
    home.file("Documents/c.txt", "docs");
    fs::create_dir_all(home.desktop().join("folder")).unwrap();
    fs::write(home.desktop().join("folder/inner.txt"), "inner").unwrap();
    let runner = FakeRunner::new(vec![]);
    let exec = executor(&runner, &home.home);

    let renamed = execute(
        &exec,
        "core.files",
        json!({"action": "rename", "renames": [
            {"from": "a.txt", "to": "b.txt"},
            {"from": "second.txt", "to": "third.txt"}
        ]}),
    )
    .expect("rename should succeed");
    assert_eq!(renamed["action"], "rename");
    assert_eq!(renamed["count"], 2);
    assert_eq!(renamed["readback"]["verified"], true);
    assert_eq!(renamed["readback"]["checks"].as_array().unwrap().len(), 2);
    assert!(home.desktop().join("b.txt").exists());
    assert!(!home.desktop().join("a.txt").exists());
    assert!(home.desktop().join("third.txt").exists());
    assert_eq!(
        fs::read_to_string(home.desktop().join("b.txt")).unwrap(),
        "hello"
    );

    // Relative destination stays in the same root as the relative source.
    let docs = execute(
        &exec,
        "core.files",
        json!({"action": "rename", "renames": [{"from": "c.txt", "to": "d.txt"}]}),
    )
    .expect("documents rename");
    assert_eq!(docs["count"], 1);
    assert!(home.documents().join("d.txt").exists());
    assert!(!home.documents().join("c.txt").exists());
    assert!(!home.desktop().join("d.txt").exists());

    let folder = execute(
        &exec,
        "core.files",
        json!({"action": "rename", "renames": [{"from": "folder", "to": "folder2"}]}),
    )
    .expect("directory rename");
    assert_eq!(folder["renames"][0]["kind"], "dir");
    assert!(home.desktop().join("folder2/inner.txt").exists());

    let absolute_from = home.desktop().join("b.txt");
    let absolute_to = home.desktop().join("absolute.txt");
    let absolute = execute(
        &exec,
        "core.files",
        json!({"action": "rename", "renames": [{
            "from": absolute_from.to_string_lossy(),
            "to": absolute_to.to_string_lossy()
        }]}),
    )
    .expect("absolute rename");
    assert_eq!(absolute["count"], 1);
    assert!(absolute_to.exists());
    assert!(runner.calls().is_empty());
}

#[test]
fn files_rename_validates_preconditions_before_mutating() {
    let home = TempHome::new("files-rename-errors");
    home.file("Desktop/a.txt", "hello");
    home.file("Desktop/exists.txt", "already");
    let runner = FakeRunner::new(vec![]);
    let exec = executor(&runner, &home.home);

    let cases = [
        (json!({"action": "rename"}), "invalid_args"),
        (json!({"action": "rename", "renames": []}), "invalid_args"),
        (
            json!({"action": "rename", "renames": "nope"}),
            "invalid_args",
        ),
        (
            json!({"action": "rename", "renames": [{"from": "a.txt", "to": "x.txt", "extra": 1}]}),
            "invalid_args",
        ),
        (
            json!({"action": "rename", "renames": [{"from": "missing.txt", "to": "x.txt"}]}),
            "not_found",
        ),
        (
            json!({"action": "rename", "renames": [{"from": "a.txt", "to": "exists.txt"}]}),
            "invalid_args",
        ),
        (
            json!({"action": "rename", "renames": [{"from": "a.txt", "to": "a.txt"}]}),
            "invalid_args",
        ),
        (
            json!({"action": "rename", "renames": [
                {"from": "a.txt", "to": "same.txt"},
                {"from": "exists.txt", "to": "same.txt"}
            ]}),
            "invalid_args",
        ),
        (
            json!({"action": "rename", "renames": [{"from": "a.txt", "to": ".ssh/key"}]}),
            "forbidden_path",
        ),
        (
            json!({"action": "rename", "renames": [{"from": "a.txt", "to": "../escape.txt"}]}),
            "forbidden_path",
        ),
    ];
    for (input, code) in cases {
        let result = execute(&exec, "core.files", input);
        assert_eq!(error_code_from_result(&result), code);
    }
    // Validation runs before any mutation.
    assert!(home.desktop().join("a.txt").exists());
    assert!(!home.desktop().join("x.txt").exists());
}
