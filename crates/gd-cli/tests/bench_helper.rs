#![cfg(unix)]

mod support;

use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Output};

use serde_json::Value;
use support::bench_helper::{HelperScript, ScriptedHelper};
use support::TempDir;

fn run_bin(args: &[&str], envs: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_goldendive"));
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

fn assert_stats(result: &Value, expected_count: u64) {
    assert_eq!(result["count"], expected_count);
    let min = result["min_ms"].as_f64().expect("min_ms");
    let median = result["median_ms"].as_f64().expect("median_ms");
    let p50 = result["p50_ms"].as_f64().expect("p50_ms");
    let p95 = result["p95_ms"].as_f64().expect("p95_ms");
    let max = result["max_ms"].as_f64().expect("max_ms");
    assert!(min >= 0.0 && min <= median);
    assert_eq!(median, p50);
    assert!(median <= p95 && p95 <= max, "{result}");
    assert_eq!(
        result["samples_ms"].as_array().unwrap().len() as u64,
        expected_count
    );
}

#[test]
fn helper_bench_measures_scripted_socket_and_never_leaks_token() {
    let temp = TempDir::new("bench-helper-ok");
    let socket = temp.join("helper.sock");
    let helper =
        ScriptedHelper::start_at(socket.clone(), HelperScript::with_auth("secret-token-123"));
    let token = "secret-token-123";
    let out = run_bin(
        &[
            "bench",
            "--socket",
            socket.to_str().unwrap(),
            "--token-env",
            "GD_BENCH_TOKEN",
            "--reps",
            "5",
            "--warmup",
            "2",
            "--json",
        ],
        &[("GD_BENCH_TOKEN", token)],
    );
    assert_eq!(code(&out), 0, "stderr: {}", stderr(&out));
    let raw = stdout(&out);
    assert!(!raw.contains(token), "token leaked in stdout");
    assert!(!stderr(&out).contains(token), "token leaked in stderr");
    let report: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(report["schema"], "goldendive.bench.v1");
    assert_eq!(report["schema_version"], 1);
    assert_eq!(report["kind"], "helper_latency");
    assert_eq!(report["mode"], "helper");
    assert_eq!(report["source"], "real_helper_roundtrip");
    assert_eq!(report["simulated"], false);
    assert_eq!(report["status"], "ok");
    assert_eq!(report["reps"], 5);
    assert_eq!(report["warmup"], 2);
    assert_eq!(report["platform"], std::env::consts::OS);
    assert_eq!(report["arch"], std::env::consts::ARCH);
    assert!(!report["version"].as_str().unwrap().is_empty());
    assert!(report["timestamp"].as_str().unwrap().ends_with('Z'));
    assert!(report["machine"]["cpu_count"].is_u64());
    assert_eq!(report["parameters"]["auth"], "env");
    assert_eq!(report["parameters"]["token_env"], "GD_BENCH_TOKEN");
    assert_eq!(report["parameters"]["timeout_ms"], 5000);
    assert_eq!(report["parameters"]["target_app"], "Finder");
    let results = report["results"].as_array().unwrap();
    assert_eq!(results.len(), 4);
    let ops: Vec<&str> = results
        .iter()
        .map(|result| result["op"].as_str().unwrap())
        .collect();
    assert_eq!(ops, vec!["ping", "health", "ax", "frame"]);
    for result in results {
        assert_eq!(result["status"], "ok");
        assert!(result["code"].is_null());
        assert_stats(result, 5);
    }
    assert_eq!(report["totals"]["measurements"], 20);
    assert_eq!(report["totals"]["measured_ops"], 4);
    assert_eq!(report["totals"]["skipped_ops"], 0);

    let requests = helper.requests();
    assert_eq!(requests.len(), 28, "4 ops x (2 warmup + 5 reps)");
    assert!(
        requests
            .iter()
            .all(|request| request["auth"].as_str() == Some(token)),
        "helper client must send env auth token"
    );
    for op in ["ping", "health", "ax", "frame"] {
        assert_eq!(
            requests
                .iter()
                .filter(|request| request["op"].as_str() == Some(op))
                .count(),
            7,
            "op {op}"
        );
    }

    let human = run_bin(
        &[
            "bench",
            "--socket",
            socket.to_str().unwrap(),
            "--token-env",
            "GD_BENCH_TOKEN",
            "--reps",
            "1",
            "--warmup",
            "0",
        ],
        &[("GD_BENCH_TOKEN", token)],
    );
    assert_eq!(code(&human), 0);
    let text = stdout(&human);
    assert!(text.contains("status=ok"), "{text}");
    for op in ["ping", "health", "ax", "frame"] {
        assert!(text.contains(op), "{text}");
    }
    assert!(!text.contains(token));
    helper.stop();
}

#[test]
fn helper_frame_failure_is_skipped_not_faked() {
    let temp = TempDir::new("bench-helper-partial");
    let socket = temp.join("helper.sock");
    let script = HelperScript {
        fail_frame: Some((
            "permission_denied".into(),
            "screen recording permission is not granted".into(),
        )),
        ..HelperScript::default()
    };
    let _helper = ScriptedHelper::start_at(socket.clone(), script);
    let out = run_bin(
        &[
            "bench",
            "--socket",
            socket.to_str().unwrap(),
            "--reps",
            "2",
            "--warmup",
            "0",
            "--json",
        ],
        &[],
    );
    assert_eq!(code(&out), 0, "stderr: {}", stderr(&out));
    let report: Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(report["status"], "partial");
    assert_eq!(report["code"], "permission_denied");
    let results = report["results"].as_array().unwrap();
    for result in results {
        if result["op"] == "frame" {
            assert_eq!(result["status"], "skipped");
            assert_eq!(result["count"], 0);
            assert!(result["min_ms"].is_null());
            assert_eq!(result["code"], "permission_denied");
            assert!(result["reason"]
                .as_str()
                .unwrap()
                .contains("screen recording"));
        } else {
            assert_eq!(result["status"], "ok");
            assert_stats(result, 2);
        }
    }
    assert_eq!(report["totals"]["measurements"], 6);
    assert_eq!(report["totals"]["measured_ops"], 3);
    assert_eq!(report["totals"]["skipped_ops"], 1);
}

#[test]
fn helper_auth_failure_redacts_echoed_token() {
    let temp = TempDir::new("bench-helper-auth");
    let socket = temp.join("helper.sock");
    let mut script = HelperScript::with_auth("expected-token");
    script.echo_auth_on_error = true;
    let _helper = ScriptedHelper::start_at(socket.clone(), script);
    let leaked = "leaked-secret-token-xyz";
    let out_path = temp.join("auth-report.json");
    let out = run_bin(
        &[
            "bench",
            "--socket",
            socket.to_str().unwrap(),
            "--token-env",
            "GD_BENCH_TOKEN",
            "--reps",
            "1",
            "--warmup",
            "0",
            "--json",
            "--out",
            out_path.to_str().unwrap(),
        ],
        &[("GD_BENCH_TOKEN", leaked)],
    );
    assert_eq!(code(&out), 3, "stderr: {}", stderr(&out));
    let raw = stdout(&out);
    let written = std::fs::read_to_string(&out_path).unwrap();
    assert!(!raw.contains(leaked), "token leaked in stdout");
    assert!(!stderr(&out).contains(leaked), "token leaked in stderr");
    assert!(!written.contains(leaked), "token leaked in --out");
    assert!(raw.contains("[REDACTED]"), "{raw}");
    assert!(written.contains("[REDACTED]"));
    let report: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(report["status"], "unavailable");
    assert_eq!(report["code"], "auth_failed");
    assert_eq!(report["totals"]["measurements"], 0);
    for result in report["results"].as_array().unwrap() {
        assert_eq!(result["status"], "skipped");
        assert_eq!(result["code"], "auth_failed");
        assert!(result["reason"].as_str().unwrap().contains("[REDACTED]"));
    }
}

#[test]
fn bench_rejects_loose_permissions_and_symlink() {
    let temp = TempDir::new("bench-helper-perm");
    let socket = temp.join("helper.sock");
    let _helper = ScriptedHelper::start_at(socket.clone(), HelperScript::default());
    std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o666)).unwrap();
    let loose = run_bin(
        &[
            "bench",
            "--socket",
            socket.to_str().unwrap(),
            "--reps",
            "1",
            "--warmup",
            "0",
            "--json",
        ],
        &[],
    );
    assert_eq!(code(&loose), 3);
    let report: Value = serde_json::from_str(&stdout(&loose)).unwrap();
    assert_eq!(report["status"], "unavailable");
    assert_eq!(report["code"], "protocol");
    assert!(report["reason"].as_str().unwrap().contains("owner-only"));

    std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600)).unwrap();
    let link = temp.join("helper-link.sock");
    std::os::unix::fs::symlink(&socket, &link).unwrap();
    let symlink_run = run_bin(
        &[
            "bench",
            "--socket",
            link.to_str().unwrap(),
            "--reps",
            "1",
            "--warmup",
            "0",
            "--json",
        ],
        &[],
    );
    assert_eq!(code(&symlink_run), 3);
    let report: Value = serde_json::from_str(&stdout(&symlink_run)).unwrap();
    assert_eq!(report["status"], "unavailable");
    assert_eq!(report["code"], "protocol");
    assert!(report["reason"]
        .as_str()
        .unwrap()
        .contains("not a real socket"));
}
