//! Real helper round-trip latency benchmark over the owner-only Unix JSONL socket.
//! Never fabricates success: missing/unsafe sockets, auth failures and helper errors are skipped
//! with a structured code/reason.
#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

#[cfg(unix)]
use std::time::{Duration, Instant};

#[cfg(unix)]
use serde_json::Value;

use serde_json::json;

use super::report::{self, OpResult};

pub const DEFAULT_TARGET_APP: &str = "Finder";
pub const HELPER_OPS: &[&str] = &["ping", "health", "ax", "frame"];

pub struct HelperOptions {
    pub reps: usize,
    pub warmup: usize,
    pub socket: Option<PathBuf>,
    pub token_env: String,
    pub timeout_ms: u64,
}

pub struct HelperOutcome {
    pub report: Value,
    pub measured: usize,
}

pub fn benchmark(opts: &HelperOptions) -> HelperOutcome {
    let token = std::env::var(&opts.token_env)
        .ok()
        .filter(|value| !value.is_empty());
    let socket = resolve_socket(opts.socket.as_deref());
    let results: Vec<OpResult> = HELPER_OPS
        .iter()
        .map(|op| match socket.as_deref() {
            Some(path) => bench_op(path, op, opts, token.as_deref()),
            None => OpResult::skipped(
                *op,
                "helper_unavailable",
                "cannot resolve helper socket (provide --socket or set HOME)",
            ),
        })
        .collect();

    let measurements: usize = results
        .iter()
        .filter_map(|result| result.stats.map(|stats| stats.count))
        .sum();
    let measured_ops = results
        .iter()
        .filter(|result| matches!(result.status.as_str(), "ok" | "partial"))
        .count();
    let skipped_ops = results
        .iter()
        .filter(|result| result.status == "skipped")
        .count();
    let status = if measurements == 0 {
        "unavailable"
    } else if results.iter().any(|result| result.status != "ok") {
        "partial"
    } else {
        "ok"
    };
    let failure = results
        .iter()
        .find(|result| result.status != "ok")
        .and_then(|result| result.code.clone().zip(result.reason.clone()));
    let (code, reason) = if status == "ok" {
        (None, None)
    } else {
        let (code, reason) = failure.unwrap_or_else(|| {
            (
                "no_measurements".into(),
                "helper benchmark produced no measurements".into(),
            )
        });
        (Some(code), Some(reason))
    };

    let report = report::with_metadata(json!({
        "schema": report::SCHEMA,
        "schema_version": report::SCHEMA_VERSION,
        "kind": "helper_latency",
        "mode": "helper",
        "source": "real_helper_roundtrip",
        "simulated": false,
        "status": status,
        "code": code,
        "reason": reason,
        "reps": opts.reps,
        "warmup": opts.warmup,
        "parameters": {
            "socket": socket.as_ref().map(|path| path.display().to_string()),
            "token_env": opts.token_env,
            "auth": if token.is_some() { "env" } else { "none" },
            "timeout_ms": opts.timeout_ms,
            "ops": HELPER_OPS,
            "target_app": DEFAULT_TARGET_APP,
            "measurement": "client wall-clock send-to-reply round trip (independent readback)",
        },
        "results": results.iter().map(OpResult::to_json).collect::<Vec<_>>(),
        "totals": {
            "measurements": measurements,
            "measured_ops": measured_ops,
            "skipped_ops": skipped_ops,
        },
    }));
    HelperOutcome {
        report,
        measured: measurements,
    }
}

fn resolve_socket(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(path) = explicit {
        return Some(path.to_path_buf());
    }
    if let Ok(path) = std::env::var("GOLDENDIVE_HELPER_SOCKET") {
        if !path.trim().is_empty() {
            return Some(PathBuf::from(path));
        }
    }
    gd_platform::StatePaths::current().map(|paths| paths.helper_socket)
}

#[cfg(unix)]
fn bench_op(path: &Path, op: &str, opts: &HelperOptions, token: Option<&str>) -> OpResult {
    use gd_macos_client::{MacosHelperClient, UnixTransport};

    let transport =
        match UnixTransport::connect_with_timeout(path, Duration::from_millis(opts.timeout_ms)) {
            Ok(transport) => transport,
            Err(error) => {
                return OpResult::skipped(
                    op,
                    error.code(),
                    report::sanitize(&platform_error_message(&error), token),
                )
            }
        };
    let mut client = MacosHelperClient::new(transport);
    if let Some(token) = token {
        client = client.with_auth(token);
    }
    for _ in 0..opts.warmup {
        match call_op(&mut client, op) {
            Ok(reply) if reply.ok => {}
            Ok(reply) => return reply_skipped(op, &reply, token),
            Err(error) => {
                return OpResult::skipped(
                    op,
                    error.code(),
                    report::sanitize(&platform_error_message(&error), token),
                )
            }
        }
    }

    let mut samples = Vec::with_capacity(opts.reps);
    let mut failure: Option<(String, String)> = None;
    for _ in 0..opts.reps {
        let started = Instant::now();
        let outcome = call_op(&mut client, op);
        let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
        match outcome {
            Ok(reply) if reply.ok => samples.push(elapsed_ms),
            Ok(reply) => {
                failure = Some(reply_error(&reply, token));
                break;
            }
            Err(error) => {
                failure = Some((
                    error.code().to_string(),
                    report::sanitize(&platform_error_message(&error), token),
                ));
                break;
            }
        }
    }
    match failure {
        Some((code, reason)) if samples.is_empty() => OpResult::skipped(op, code, reason),
        Some((code, reason)) => OpResult::partial(op, samples, code, reason),
        None => OpResult::ok(op, samples),
    }
}

#[cfg(unix)]
fn platform_error_message(error: &gd_platform::PlatformError) -> String {
    match error {
        gd_platform::PlatformError::Io(message)
        | gd_platform::PlatformError::Protocol(message)
        | gd_platform::PlatformError::Auth(message) => message.clone(),
        gd_platform::PlatformError::Timeout => "helper call timed out".into(),
    }
}

#[cfg(unix)]
fn reply_skipped(op: &str, reply: &gd_platform::HelperReply, token: Option<&str>) -> OpResult {
    let (code, reason) = reply_error(reply, token);
    OpResult::skipped(op, code, reason)
}

#[cfg(unix)]
fn reply_error(reply: &gd_platform::HelperReply, token: Option<&str>) -> (String, String) {
    let code = reply.code.clone().unwrap_or_else(|| "helper_error".into());
    let reason = reply
        .error
        .clone()
        .unwrap_or_else(|| format!("helper op failed with code {code}"));
    (code, report::sanitize(&reason, token))
}

#[cfg(unix)]
fn call_op<T: gd_macos_client::HelperTransport>(
    client: &mut gd_macos_client::MacosHelperClient<T>,
    op: &str,
) -> Result<gd_platform::HelperReply, gd_platform::PlatformError> {
    match op {
        "ping" => client.call("ping", serde_json::Map::new()),
        "health" => client.health(),
        "ax" => client.ax(DEFAULT_TARGET_APP),
        "frame" => {
            let mut args = serde_json::Map::new();
            args.insert("app".into(), Value::String(DEFAULT_TARGET_APP.to_string()));
            client.call("frame", args)
        }
        other => Err(gd_platform::PlatformError::Protocol(format!(
            "unknown helper bench op {other}"
        ))),
    }
}

#[cfg(not(unix))]
fn bench_op(_path: &Path, op: &str, _opts: &HelperOptions, _token: Option<&str>) -> OpResult {
    OpResult::skipped(
        op,
        "unsupported_platform",
        "helper Unix socket transport requires a unix host",
    )
}
