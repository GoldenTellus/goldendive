use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use gd_plugin::{
    CompositeExecutor, ExcelExecutor, JianyingExecutor, PluginError, PluginHost, PluginRegistry,
    PluginRuntime,
};
use serde_json::{json, Value};

static NEXT: AtomicU64 = AtomicU64::new(0);

fn repo_plugin(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../plugins/{name}"))
}

fn temp_project(label: &str) -> PathBuf {
    let id = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("gd-vertical-{label}-{}-{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("fixtures")).unwrap();
    fs::create_dir_all(dir.join("assets")).unwrap();
    dir
}

fn copy_fixture(plugin: &str, relative: &str, project: &Path) {
    let source = repo_plugin(plugin).join("fixtures").join(relative);
    let target = project.join("fixtures").join(relative);
    fs::copy(source, target).unwrap();
}

#[test]
fn vertical_packages_load_with_provenance_and_safe_execute_through_host() {
    for (plugin, actions) in [("jianying", 7), ("excel", 4)] {
        let dir = repo_plugin(plugin);
        let manifest_text = fs::read_to_string(dir.join("manifest.json")).unwrap();
        let manifest: Value = serde_json::from_str(&manifest_text).unwrap();
        assert_eq!(manifest["license"], "PolyForm-Noncommercial-1.0.0");
        assert_eq!(manifest["source"], "original");
        assert_eq!(manifest["catalog_version"], 2);
        assert!(dir.join("LICENSE").is_file());
        let readme = fs::read_to_string(dir.join("README.md")).unwrap();
        assert!(readme.contains("PolyForm Noncommercial 1.0.0"));
        assert!(readme.contains("Provenance"));
        assert!(readme.contains("origin"));
        assert!(!dir.join("fixtures").read_dir().unwrap().next().is_none());
        assert_eq!(manifest["actions"].as_array().unwrap().len(), actions);
    }

    let project = temp_project("host");
    copy_fixture("jianying", "sample_draft.json", &project);
    copy_fixture("excel", "sample.csv", &project);
    copy_fixture("excel", "sample.tsv", &project);
    fs::write(project.join("assets/bgm.wav"), b"RIFF-not-decoded").unwrap();

    let mut registry = PluginRegistry::new();
    let jianying = registry.load_from_dir(&repo_plugin("jianying")).unwrap();
    assert_eq!(jianying.id, "jianying");
    assert_eq!(jianying.actions.len(), 7);
    assert!(jianying.permissions.writes_files);
    assert!(!jianying.permissions.network);
    assert_eq!(
        jianying
            .actions
            .iter()
            .filter(|action| action.mutating)
            .count(),
        6
    );
    let excel = registry.load_from_dir(&repo_plugin("excel")).unwrap();
    assert_eq!(excel.id, "excel");
    assert_eq!(excel.actions.len(), 4);

    let executor = CompositeExecutor::new(vec![
        Box::new(JianyingExecutor::new(&project).unwrap()),
        Box::new(ExcelExecutor::new(&project).unwrap()),
    ]);

    {
        let host = PluginHost::new(&registry, &executor);
        assert!(host.find_action("jianying.draft.create").unwrap().mutating);
        assert!(!host.find_action("jianying.draft.inspect").unwrap().mutating);

        let csv = host
            .execute("excel.csv.read", &json!({"path": "fixtures/sample.csv"}))
            .unwrap();
        assert_eq!(csv["row_count"], 3);
        assert_eq!(csv["rows"][1][0], "Widget, large");
        assert_eq!(csv["rows"][1][2], "quoted \"note\"");

        let tsv = host
            .execute("excel.csv.read", &json!({"path": "fixtures/sample.tsv"}))
            .unwrap();
        assert_eq!(tsv["delimiter"], "\t");
        assert_eq!(tsv["rows"][1][0], "Widget");

        let missing_xlsx = host
            .execute("excel.xlsx.read", &json!({"path": "fixtures/book.xlsx"}))
            .unwrap_err();
        assert!(matches!(missing_xlsx, PluginError::Invalid(_)));
        assert_eq!(missing_xlsx.code(), "plugin_invalid_args");
        assert!(!project.join("fixtures/book.xlsx").exists());

        fs::write(project.join("bad.xlsx"), b"not a zip").unwrap();
        let malformed_xlsx = host
            .execute("excel.xlsx.read", &json!({"path": "bad.xlsx"}))
            .unwrap_err();
        assert_eq!(malformed_xlsx.code(), "plugin_parse_error");

        assert!(matches!(
            host.execute("sample.echo", &json!({"text": "x"})),
            Err(PluginError::Invalid(_))
        ));
        assert!(host
            .execute("jianying.draft.create", &json!([1, 2]))
            .is_err());
    }

    let runtime = PluginRuntime::from_executor(registry, executor);

    // Import the bundled JSON draft fixture via dry-run then confirm.
    let import_dry = runtime
        .execute(
            "jianying.draft.import",
            &json!({"source": "fixtures/sample_draft.json", "name": "promo"}),
        )
        .unwrap();
    assert_eq!(import_dry["dry_run"], true);
    assert!(!project.join("drafts/promo/draft_content.json").exists());

    let refused = runtime
        .execute(
            "jianying.draft.import",
            &json!({"source": "fixtures/sample_draft.json", "name": "promo", "dry_run": false}),
        )
        .unwrap_err();
    assert_eq!(refused.code(), "confirmation_required");
    assert!(!project.join("drafts/promo/draft_content.json").exists());

    let imported = runtime
        .execute(
            "jianying.draft.import",
            &json!({"source": "fixtures/sample_draft.json", "name": "promo", "dry_run": false, "confirm": true}),
        )
        .unwrap();
    assert_eq!(imported["dry_run"], false);
    assert!(project.join("drafts/promo/draft_content.json").is_file());

    runtime
        .execute(
            "jianying.text.add",
            &json!({"name": "promo", "text": "新品发布", "start_ms": 0, "duration_ms": 1200, "dry_run": false, "confirm": true}),
        )
        .unwrap();
    runtime
        .execute(
            "jianying.transition.add",
            &json!({"name": "promo", "effect": "dissolve", "duration_ms": 400, "at_ms": 1000, "dry_run": false, "confirm": true}),
        )
        .unwrap();
    runtime
        .execute(
            "jianying.audio.add",
            &json!({"name": "promo", "asset": "assets/bgm.wav", "start_ms": 0, "duration_ms": 3200, "volume": 0.7, "dry_run": false, "confirm": true}),
        )
        .unwrap();

    let inspected = runtime
        .execute("jianying.draft.inspect", &json!({"name": "promo"}))
        .unwrap();
    assert_eq!(inspected["draft"]["texts"], 1);
    assert_eq!(inspected["draft"]["transitions"], 1);
    assert_eq!(inspected["draft"]["audios"], 1);
    assert_eq!(inspected["draft"]["duration_ms"], 3200);

    let export_dry = runtime
        .execute("jianying.draft.export", &json!({"name": "promo"}))
        .unwrap();
    assert_eq!(export_dry["dry_run"], true);
    assert!(!project.join("exports/promo").exists());
    let exported = runtime
        .execute(
            "jianying.draft.export",
            &json!({"name": "promo", "dry_run": false, "confirm": true}),
        )
        .unwrap();
    assert_eq!(exported["dry_run"], false);
    assert!(project.join("exports/promo/draft_content.json").is_file());
    let export_summary: Value = serde_json::from_slice(
        &fs::read(project.join("exports/promo/draft_summary.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(export_summary["format"], "goldendive.jianying.export.v1");
    assert_eq!(export_summary["draft"]["texts"], 1);

    // Excel CSV write/read roundtrip through the same runtime.
    let csv_dry = runtime
        .execute(
            "excel.csv.write",
            &json!({"path": "out/summary.csv", "rows": [["k", "v"], ["a,b", "1"]]}),
        )
        .unwrap();
    assert_eq!(csv_dry["dry_run"], true);
    assert!(!project.join("out/summary.csv").exists());
    runtime
        .execute(
            "excel.csv.write",
            &json!({"path": "out/summary.csv", "rows": [["k", "v"], ["a,b", "1"]], "dry_run": false, "confirm": true}),
        )
        .unwrap();
    let read_back = runtime
        .execute("excel.csv.read", &json!({"path": "out/summary.csv"}))
        .unwrap();
    assert_eq!(read_back["rows"][1][0], "a,b");

    // Excel XLSX dry-run/confirm, atomic write and read-back roundtrip.
    let xlsx_sheets = json!([
        {
            "name": "Data",
            "rows": [
                ["name", "score", "active"],
                ["Ada", 10, true],
                ["李雷", 3.5, false],
                ["formula", "=1+1", null]
            ]
        },
        {
            "name": "Notes",
            "rows": [["note", "line1\nline2"]]
        }
    ]);
    let xlsx_dry = runtime
        .execute(
            "excel.xlsx.write",
            &json!({"path": "out/book.xlsx", "sheets": xlsx_sheets}),
        )
        .unwrap();
    assert_eq!(xlsx_dry["dry_run"], true);
    assert_eq!(xlsx_dry["sheet_count"], 2);
    assert_eq!(xlsx_dry["sheet_names"], json!(["Data", "Notes"]));
    assert!(!project.join("out/book.xlsx").exists());

    let xlsx_refused = runtime
        .execute(
            "excel.xlsx.write",
            &json!({"path": "out/book.xlsx", "sheets": xlsx_sheets, "dry_run": false}),
        )
        .unwrap_err();
    assert_eq!(xlsx_refused.code(), "confirmation_required");
    assert!(!project.join("out/book.xlsx").exists());

    let xlsx_written = runtime
        .execute(
            "excel.xlsx.write",
            &json!({"path": "out/book.xlsx", "sheets": xlsx_sheets, "dry_run": false, "confirm": true}),
        )
        .unwrap();
    assert_eq!(xlsx_written["dry_run"], false);
    assert_eq!(xlsx_written["sheet_count"], 2);
    assert_eq!(xlsx_written["row_count"], 5);
    assert!(project.join("out/book.xlsx").is_file());

    let xlsx_read = runtime
        .execute("excel.xlsx.read", &json!({"path": "out/book.xlsx"}))
        .unwrap();
    assert_eq!(xlsx_read["sheet_names"], json!(["Data", "Notes"]));
    assert_eq!(xlsx_read["sheets"][0]["rows"][1][1], 10);
    assert_eq!(xlsx_read["sheets"][0]["rows"][2][0], "李雷");
    assert_eq!(xlsx_read["sheets"][0]["rows"][3][1], "=1+1");
    assert_eq!(xlsx_read["sheets"][0]["rows"][3][2], Value::Null);
    assert_eq!(xlsx_read["sheets"][1]["rows"][0][1], "line1\nline2");

    let xlsx_filtered = runtime
        .execute(
            "excel.xlsx.read",
            &json!({"path": "out/book.xlsx", "sheet": "Notes"}),
        )
        .unwrap();
    assert_eq!(xlsx_filtered["sheet_count"], 1);
    assert_eq!(xlsx_filtered["sheets"][0]["name"], "Notes");

    let xlsx_bad = runtime
        .execute("excel.xlsx.read", &json!({"path": "bad.xlsx"}))
        .unwrap_err();
    assert_eq!(xlsx_bad.code(), "plugin_parse_error");

    let _ = fs::remove_dir_all(&project);
}
