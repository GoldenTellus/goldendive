//! `goldendive bench`: honest helper latency benchmark, offline simulated loop, and KPI plan.
#![forbid(unsafe_code)]

mod helper;
mod kpi;
mod offline;
mod report;
mod stats;

use std::path::PathBuf;

use serde_json::Value;

use crate::args::{self, split_flag};
use crate::CliError;

pub const DEFAULT_REPS: usize = 20;
pub const MAX_REPS: usize = 1000;
pub const DEFAULT_WARMUP: usize = 3;
pub const MAX_WARMUP: usize = 1000;
pub const DEFAULT_TIMEOUT_MS: u64 = 5000;
pub const MAX_TIMEOUT_MS: u64 = 600_000;

pub fn help() -> String {
    [
        "usage: goldendive bench [options]",
        "       goldendive bench kpi [--dry-run] [--json] [--out FILE]",
        "measure helper round-trip latency (ping/health/ax/frame) or offline FakeExecutor loop",
        "  --json             machine-readable JSON output (schema goldendive.bench.v1)",
        "  --reps N           measured samples per operation (default 20, range 1..1000)",
        "  --warmup N         unmeasured warmup calls per operation (default 3, range 0..1000)",
        "  --socket PATH      helper Unix socket (default: GOLDENDIVE_HELPER_SOCKET or state path)",
        "  --token-env VAR    env var holding helper auth token (default: GOLDENDIVE_HELPER_TOKEN)",
        "  --timeout-ms N     per-call socket timeout in ms (default 5000, range 1..600000)",
        "  --helper-only      benchmark only real helper round-trips (default; never fabricates)",
        "  --offline          benchmark deterministic FakeExecutor loop (labelled offline/simulated)",
        "  --out FILE         write the JSON report to FILE (also when helper is unavailable)",
        "  --help             show this help",
        "helper mode never silently falls back to simulated numbers; missing/unsafe socket, auth or",
        "helper errors are reported as unavailable/skipped with code/reason. Exit 0 with measurements,",
        "2 invalid args, 3 when no measurements were taken (or helper unavailable).",
        "bench kpi emits the acceptance §1 owner-device checklist (7 combos x >=100 samples, six",
        "latency segments, 32 anti-detection E2E, pointer-check) with status=pending_owner_device.",
        "helper measurements use client wall-clock send-to-reply round trips (independent readback);",
        "the auth token value is never recorded, printed or written to --out.",
    ]
    .join("\n")
}

#[derive(Debug)]
struct Options {
    json: bool,
    reps: usize,
    warmup: usize,
    socket: Option<PathBuf>,
    token_env: String,
    timeout_ms: u64,
    offline: bool,
    out: Option<PathBuf>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            json: false,
            reps: DEFAULT_REPS,
            warmup: DEFAULT_WARMUP,
            socket: None,
            token_env: gd_macos_client::HELPER_TOKEN_ENV.to_string(),
            timeout_ms: DEFAULT_TIMEOUT_MS,
            offline: false,
            out: None,
        }
    }
}

fn no_value(inline: Option<&str>, flag: &str) -> Result<(), CliError> {
    if inline.is_some() {
        Err(CliError::InvalidArgs(format!("{flag} takes no value")))
    } else {
        Ok(())
    }
}

fn bounded(value: &str, flag: &str, min: u64, max: u64) -> Result<u64, CliError> {
    let parsed = value.parse::<u64>().ok();
    match parsed {
        Some(number) if (min..=max).contains(&number) => Ok(number),
        _ => Err(CliError::InvalidArgs(format!(
            "{flag} must be an integer between {min} and {max}"
        ))),
    }
}

fn parse(args: &[String]) -> Result<Options, CliError> {
    let mut opts = Options::default();
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if let Some((flag, inline)) = split_flag(arg) {
            match flag {
                "--json" => {
                    no_value(inline, "--json")?;
                    opts.json = true;
                }
                "--reps" => {
                    let value = args::option_value(args, &mut i, inline, "--reps")?;
                    opts.reps = bounded(&value, "--reps", 1, MAX_REPS as u64)? as usize;
                }
                "--warmup" => {
                    let value = args::option_value(args, &mut i, inline, "--warmup")?;
                    opts.warmup = bounded(&value, "--warmup", 0, MAX_WARMUP as u64)? as usize;
                }
                "--socket" => {
                    let value = args::option_value(args, &mut i, inline, "--socket")?;
                    if value.trim().is_empty() {
                        return Err(CliError::InvalidArgs("--socket must not be empty".into()));
                    }
                    opts.socket = Some(PathBuf::from(value));
                }
                "--token-env" => {
                    let value = args::option_value(args, &mut i, inline, "--token-env")?;
                    if value.trim().is_empty() {
                        return Err(CliError::InvalidArgs(
                            "--token-env must not be empty".into(),
                        ));
                    }
                    opts.token_env = value;
                }
                "--timeout-ms" => {
                    let value = args::option_value(args, &mut i, inline, "--timeout-ms")?;
                    opts.timeout_ms = bounded(&value, "--timeout-ms", 1, MAX_TIMEOUT_MS)?;
                }
                "--helper-only" => no_value(inline, "--helper-only")?,
                "--offline" => {
                    no_value(inline, "--offline")?;
                    opts.offline = true;
                }
                "--out" => {
                    let value = args::option_value(args, &mut i, inline, "--out")?;
                    if value.trim().is_empty() {
                        return Err(CliError::InvalidArgs("--out must not be empty".into()));
                    }
                    opts.out = Some(PathBuf::from(value));
                }
                other => return Err(CliError::InvalidArgs(format!("unknown flag {other}"))),
            }
        } else {
            return Err(CliError::InvalidArgs(format!("unexpected argument {arg}")));
        }
        i += 1;
    }
    Ok(opts)
}

pub fn run(args: &[String]) -> Result<String, CliError> {
    if args.first().map(String::as_str) == Some("kpi") {
        return kpi::run(&args[1..]);
    }
    let opts = parse(args)?;
    let (report, measured) = if opts.offline {
        let outcome = offline::benchmark(&offline::OfflineOptions {
            reps: opts.reps,
            warmup: opts.warmup,
        });
        (outcome.report, outcome.measured)
    } else {
        let outcome = helper::benchmark(&helper::HelperOptions {
            reps: opts.reps,
            warmup: opts.warmup,
            socket: opts.socket.clone(),
            token_env: opts.token_env.clone(),
            timeout_ms: opts.timeout_ms,
        });
        (outcome.report, outcome.measured)
    };
    if let Some(path) = &opts.out {
        report::write_out(path, &report)?;
    }
    let output = if opts.json {
        report.to_string()
    } else {
        report::render_bench_text(&report)
    };
    if measured == 0 {
        let status = report
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("unavailable");
        let code = report
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or("unavailable")
            .to_string();
        let reason = report
            .get("reason")
            .and_then(Value::as_str)
            .unwrap_or("no measurements were taken")
            .to_string();
        return Err(CliError::Report {
            exit_code: 3,
            code,
            message: format!("bench {status}: {reason}"),
            output,
        });
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reps_warmup_timeout_and_flag_forms_validate() {
        let opts = parse(&["--reps=5".into(), "--warmup=0".into()]).unwrap();
        assert_eq!(opts.reps, 5);
        assert_eq!(opts.warmup, 0);
        assert_eq!(opts.timeout_ms, DEFAULT_TIMEOUT_MS);
        assert!(parse(&["--reps".into(), "0".into()]).is_err());
        assert!(parse(&["--reps".into(), "1001".into()]).is_err());
        assert!(parse(&["--warmup".into(), "1001".into()]).is_err());
        assert!(parse(&["--timeout-ms".into(), "0".into()]).is_err());
        assert!(parse(&["--json=true".into()]).is_err());
        assert!(parse(&["--socket".into(), " ".into()]).is_err());
        assert!(parse(&["extra".into()]).is_err());
    }
}
