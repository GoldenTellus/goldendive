mod support;

use std::fs;

use serde_json::json;
use support::core_tools::{error_code_from_result, execute, executor, FakeRunner, TempHome};

#[test]
fn files_path_guard_rejects_traversal_forbidden_and_outside_paths() {
    let home = TempHome::new("files-guard");
    for segment in [
        ".ssh",
        ".gnupg",
        ".aws",
        ".kube",
        ".config",
        "Keychains",
        "Library/Keychains",
    ] {
        let path = home.home.join(segment);
        if segment.contains('/') {
            fs::create_dir_all(&path).unwrap();
            fs::write(path.join("secret"), "x").unwrap();
        } else if segment == "Keychains" {
            fs::create_dir_all(&path).unwrap();
        } else {
            fs::create_dir_all(&path).unwrap();
            fs::write(path.join("secret"), "x").unwrap();
        }
        let runner = FakeRunner::new(vec![]);
        let exec = executor(&runner, &home.home);
        let absolute = path.to_string_lossy().into_owned();
        let result = execute(
            &exec,
            "core.files",
            json!({"action": "list", "path": absolute}),
        );
        assert_eq!(
            error_code_from_result(&result),
            "forbidden_path",
            "{segment}"
        );
        let relative = format!("{segment}/secret");
        let result = execute(
            &exec,
            "core.files",
            json!({"action": "list", "path": relative}),
        );
        assert_eq!(
            error_code_from_result(&result),
            "forbidden_path",
            "relative {segment}"
        );
    }

    let runner = FakeRunner::new(vec![]);
    let exec = executor(&runner, &home.home);
    for path in ["../outside", "docs/../../outside", "~/../outside"] {
        let result = execute(&exec, "core.files", json!({"action": "list", "path": path}));
        assert_eq!(error_code_from_result(&result), "forbidden_path", "{path}");
    }
    let other_user = execute(
        &exec,
        "core.files",
        json!({"action": "list", "path": "~root"}),
    );
    assert_eq!(error_code_from_result(&other_user), "invalid_args");
    let outside = execute(
        &exec,
        "core.files",
        json!({"action": "list", "path": "/etc"}),
    );
    assert_eq!(error_code_from_result(&outside), "forbidden_path");
    let root = execute(&exec, "core.files", json!({"action": "list", "path": "/"}));
    assert_eq!(error_code_from_result(&root), "forbidden_path");

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let outside_dir = std::env::temp_dir().join(format!(
            "gd-core-outside-{}-{}",
            std::process::id(),
            home.home.file_name().unwrap().to_string_lossy()
        ));
        let _ = fs::remove_dir_all(&outside_dir);
        fs::create_dir_all(&outside_dir).unwrap();
        fs::write(outside_dir.join("hidden.txt"), "secret").unwrap();
        let escape = home.desktop().join("escape");
        symlink(&outside_dir, &escape).unwrap();
        let listed = execute(
            &exec,
            "core.files",
            json!({"action": "list", "path": "escape"}),
        );
        assert_eq!(error_code_from_result(&listed), "forbidden_path");

        let secret = home.home.join(".ssh/secret");
        let ssh_link = home.desktop().join("sshlink");
        symlink(&secret, &ssh_link).unwrap();
        let read = execute(
            &exec,
            "core.files",
            json!({"action": "list", "path": "sshlink"}),
        );
        assert_eq!(error_code_from_result(&read), "forbidden_path");

        let target = home.desktop().join("target");
        symlink(outside_dir.join("hidden.txt"), &target).unwrap();
        home.file("Desktop/src.txt", "src");
        let rename = execute(
            &exec,
            "core.files",
            json!({"action": "rename", "renames": [{"from": "src.txt", "to": "target"}]}),
        );
        assert_eq!(error_code_from_result(&rename), "forbidden_path");
        assert!(home.desktop().join("src.txt").exists());
        let _ = fs::remove_dir_all(&outside_dir);
    }
}
