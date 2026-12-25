mod support;

use std::process::{Command, Output};

use serde_json::Value;
use support::TempDir;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_goldendive")
}

fn run_bin(args: &[&str], envs: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(bin());
    cmd.args(args)
        .env_remove("GOLDENDIVE_HELPER_TOKEN")
        .env_remove("GOLDENDIVE_HELPER_SOCKET")
        .env_remove("GD_BENCH_TOKEN");
    for (key, value) in envs {
        cmd.env(key, value);
    }
    cmd.output().expect("run goldendive bench")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn code(output: &Output) -> i32 {
    output.status.code().expect("exit code")
}

fn json_stdout(output: &Output) -> Value {
    serde_json::from_str(&stdout(output)).unwrap_or_else(|e| panic!("bad JSON stdout: {e}"))
}

fn run_json_ok(args: &[&str], envs: &[(&str, &str)]) -> Value {
    let output = run_bin(args, envs);
    assert_eq!(code(&output), 0, "stderr: {}", stderr(&output));
    json_stdout(&output)
}

fn assert_stats(result: &Value, expected_count: u64) {
    assert_eq!(result["count"], expected_count);
    let min = result["min_ms"].as_f64().expect("min_ms");
    let median = result["median_ms"].as_f64().expect("median_ms");
    let p50 = result["p50_ms"].as_f64().expect("p50_ms");
    let p95 = result["p95_ms"].as_f64().expect("p95_ms");
    let max = result["max_ms"].as_f64().expect("max_ms");
    assert!(min >= 0.0 && min <= median && median == p50 && p50 <= p95 && p95 <= max);
    assert_eq!(
        result["samples_ms"].as_array().unwrap().len() as u64,
        expected_count
    );
}

#[test]
fn help_lists_bench_flags_and_kpi_subcommand() {
    let out = run_bin(&["bench", "--help"], &[]);
    assert_eq!(code(&out), 0);
    let text = stdout(&out);
    for needle in [
        "usage: goldendive bench",
        "--json",
        "--reps",
        "--warmup",
        "--socket",
        "--token-env",
        "--timeout-ms",
        "--helper-only",
        "--offline",
        "--out",
        "bench kpi",
    ] {
        assert!(text.contains(needle), "missing {needle}: {text}");
    }
    let kpi_help = run_bin(&["bench", "kpi", "--help"], &[]);
    assert_eq!(code(&kpi_help), 0);
    assert!(stdout(&kpi_help).contains("bench kpi"));
}

#[test]
fn invalid_reps_warmup_timeout_and_flags_exit_2() {
    let cases: Vec<Vec<&str>> = vec![
        vec!["bench", "--reps", "0"],
        vec!["bench", "--reps", "1001"],
        vec!["bench", "--reps", "abc"],
        vec!["bench", "--reps"],
        vec!["bench", "--warmup", "1001"],
        vec!["bench", "--warmup", "-1"],
        vec!["bench", "--timeout-ms", "0"],
        vec!["bench", "--timeout-ms", "600001"],
        vec!["bench", "--json=true"],
        vec!["bench", "--helper-only=1"],
        vec!["bench", "--socket", " "],
        vec!["bench", "--unknown"],
        vec!["bench", "extra"],
        vec!["bench", "kpi", "--bogus"],
        vec!["bench", "kpi", "extra"],
    ];
    for args in cases {
        let out = run_bin(&args, &[]);
        assert_eq!(code(&out), 2, "{args:?}: {}", stderr(&out));
        assert!(!stderr(&out).is_empty(), "{args:?}");
    }
}

#[test]
fn offline_mode_is_labelled_simulated_and_repeatable() {
    let args = [
        "bench",
        "--offline",
        "--reps",
        "4",
        "--warmup",
        "1",
        "--json",
    ];
    let first = run_json_ok(&args, &[]);
    assert_eq!(first["schema"], "goldendive.bench.v1");
    assert_eq!(first["kind"], "offline_fake_executor");
    assert_eq!(first["mode"], "offline/simulated");
    assert_eq!(first["simulated"], true);
    assert_eq!(first["status"], "ok");
    assert_eq!(first["results"].as_array().unwrap().len(), 1);
    let result = &first["results"][0];
    assert_eq!(result["op"], "fake_executor.plan");
    assert_stats(result, 4);
    assert_eq!(first["parameters"]["steps_per_rep"], 3);
    assert_eq!(first["parameters"]["executor"], "gd_core::FakeExecutor");
    assert_eq!(first["totals"]["measurements"], 4);

    let second = run_json_ok(&args, &[]);
    assert_eq!(second["mode"], first["mode"]);
    assert_eq!(
        second["parameters"]["step_ops"],
        first["parameters"]["step_ops"]
    );
    assert_eq!(second["results"][0]["count"], 4);

    let temp = TempDir::new("bench-offline-out");
    let out_path = temp.join("offline.json");
    let out_args = [
        "bench",
        "--offline",
        "--json",
        "--out",
        out_path.to_str().unwrap(),
    ];
    let out = run_bin(&out_args, &[]);
    assert_eq!(code(&out), 0);
    let written: Value =
        serde_json::from_str(&std::fs::read_to_string(&out_path).unwrap()).unwrap();
    assert_eq!(written["mode"], "offline/simulated");

    let human = run_bin(&["bench", "--offline", "--reps", "1", "--warmup", "0"], &[]);
    assert_eq!(code(&human), 0);
    let text = stdout(&human);
    assert!(text.contains("simulated=true"), "{text}");
    assert!(text.contains("offline/simulated"), "{text}");
    assert!(text.contains("fake_executor.plan"), "{text}");
}

#[cfg(unix)]
#[test]
fn missing_socket_reports_unavailable_exit_3_and_writes_out() {
    let temp = TempDir::new("bench-missing");
    let missing = temp.join("missing.sock");
    let out_path = temp.join("report.json");
    let missing_str = missing.to_str().unwrap();
    let out_str = out_path.to_str().unwrap();
    let args = vec![
        "bench",
        "--socket",
        missing_str,
        "--reps",
        "2",
        "--warmup",
        "0",
        "--json",
        "--out",
        out_str,
    ];
    let out = run_bin(&args, &[]);
    assert_eq!(code(&out), 3, "stderr: {}", stderr(&out));
    let report = json_stdout(&out);
    assert_eq!(report["kind"], "helper_latency");
    assert_eq!(report["status"], "unavailable");
    assert!(report["code"].as_str().is_some());
    assert!(!report["reason"].as_str().unwrap_or("").is_empty());
    assert_eq!(report["totals"]["measurements"], 0);
    let results = report["results"].as_array().unwrap();
    assert_eq!(results.len(), 4);
    for result in results {
        assert_eq!(result["status"], "skipped");
        assert_eq!(result["count"], 0);
        for field in ["min_ms", "median_ms", "p50_ms", "p95_ms", "max_ms"] {
            assert!(result[field].is_null(), "{field}");
        }
        assert!(result["code"].as_str().is_some());
        assert!(result["reason"].as_str().is_some());
    }
    let written: Value =
        serde_json::from_str(&std::fs::read_to_string(&out_path).unwrap()).unwrap();
    assert_eq!(written["status"], "unavailable");
    assert_eq!(written["results"], report["results"]);

    let human_args = [
        "bench",
        "--socket",
        missing_str,
        "--reps",
        "1",
        "--warmup",
        "0",
    ];
    let human = run_bin(&human_args, &[]);
    assert_eq!(code(&human), 3);
    let text = stdout(&human);
    assert!(text.contains("status=unavailable"), "{text}");
}

#[test]
fn kpi_dry_run_plan_has_seven_combos_and_pending_status() {
    let plan = run_json_ok(&["bench", "kpi", "--dry-run", "--json"], &[]);
    assert_eq!(plan["kind"], "kpi_plan");
    assert_eq!(plan["status"], "pending_owner_device");
    assert_eq!(plan["no_fabricated_results"], true);
    assert_eq!(plan["required_samples_per_combo"], 100);
    let combos = plan["combos"].as_array().unwrap();
    assert_eq!(combos.len(), 7);
    let ids: Vec<&str> = combos
        .iter()
        .map(|combo| combo["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        vec![
            "full/guide",
            "full/dry-run",
            "full/drive",
            "private/guide",
            "private/dry-run",
            "private/background",
            "private/drive",
        ]
    );
    for combo in combos {
        assert_eq!(combo["required_samples"], 100);
        assert_eq!(combo["recorded_samples"], 0);
        assert_eq!(combo["status"], "pending_owner_device");
        assert!(combo["results"].is_null());
        assert_eq!(
            combo["required_latency_fields"].as_array().unwrap().len(),
            6
        );
    }
    let segments = plan["latency_segments"].as_array().unwrap();
    assert_eq!(segments.len(), 6);
    for segment in segments {
        assert_eq!(
            segment["required_stats"],
            serde_json::json!(["p50_ms", "p95_ms"])
        );
    }
    assert_eq!(plan["anti_detection_e2e"]["total"], 32);
    assert_eq!(plan["anti_detection_e2e"]["required_passed"], 32);
    assert_eq!(plan["anti_detection_e2e"]["status"], "pending_owner_device");
    assert_eq!(plan["pointer_check"]["required_samples_per_mode"], 100);
    assert_eq!(plan["pointer_check"]["status"], "pending_owner_device");
    assert_eq!(plan["thresholds"]["first_action_p50_ms_max"], 1000);
    assert_eq!(plan["thresholds"]["first_action_p95_ms_max"], 2000);
    assert_eq!(
        plan["reporting_rules"]["upstream_numbers_as_goldendive"],
        false
    );

    let temp = TempDir::new("bench-kpi");
    let out_path = temp.join("kpi-plan.json");
    let human_args = [
        "bench",
        "kpi",
        "--dry-run",
        "--out",
        out_path.to_str().unwrap(),
    ];
    let human = run_bin(&human_args, &[]);
    assert_eq!(code(&human), 0);
    let text = stdout(&human);
    assert!(text.contains("pending_owner_device"), "{text}");
    let written: Value =
        serde_json::from_str(&std::fs::read_to_string(&out_path).unwrap()).unwrap();
    assert_eq!(written["status"], "pending_owner_device");
}
