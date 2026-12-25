//! `goldendive traces [show|path] [--dir PATH] [--limit N] [--json]`
#![forbid(unsafe_code)]

use std::path::PathBuf;

use gd_platform::StatePaths;
use gd_trace::{read_redacted_events, TraceEvent};

use crate::args::{self, split_flag};
use crate::CliError;

const DEFAULT_LIMIT: usize = 100;

pub fn help() -> String {
    [
        "usage: goldendive traces [show|path] [--dir PATH] [--limit N] [--json]",
        "  show (default)  list redacted trace events from the active trace file",
        "  path            print the resolved trace directory",
        "  --dir PATH      override the trace directory",
        "  --limit N       maximum events to show (default 100)",
        "  --json          machine-readable JSON output",
    ]
    .join("\n")
}

pub fn run(args: &[String]) -> Result<String, CliError> {
    let mut dir: Option<PathBuf> = None;
    let mut limit = DEFAULT_LIMIT;
    let mut json = false;
    let mut subcommand: Option<&str> = None;
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if let Some((flag, inline)) = split_flag(arg) {
            match flag {
                "--dir" => {
                    dir = Some(PathBuf::from(args::option_value(
                        args, &mut i, inline, "--dir",
                    )?));
                }
                "--limit" => {
                    let value = args::option_value(args, &mut i, inline, "--limit")?;
                    limit = value.parse::<usize>().map_err(|_| {
                        CliError::InvalidArgs("--limit must be a positive integer".into())
                    })?;
                    if limit == 0 {
                        return Err(CliError::InvalidArgs("--limit must be positive".into()));
                    }
                }
                "--json" => {
                    if inline.is_some() {
                        return Err(CliError::InvalidArgs("--json takes no value".into()));
                    }
                    json = true;
                }
                other => return Err(CliError::InvalidArgs(format!("unknown flag {other}"))),
            }
        } else {
            match arg.as_str() {
                "show" if subcommand.is_none() => subcommand = Some("show"),
                "path" if subcommand.is_none() => subcommand = Some("path"),
                other => {
                    return Err(CliError::InvalidArgs(format!(
                        "unexpected argument {other}"
                    )))
                }
            }
        }
        i += 1;
    }
    let dir = dir.unwrap_or_else(default_trace_dir);
    if subcommand == Some("path") {
        if json {
            return Ok(serde_json::json!({"dir": dir.display().to_string()}).to_string());
        }
        return Ok(dir.display().to_string());
    }
    let events = read_redacted_events(&dir, limit).map_err(|e| CliError::Io(e.to_string()))?;
    if json {
        serde_json::to_string(&events).map_err(|e| CliError::Io(e.to_string()))
    } else if events.is_empty() {
        Ok(format!("traces: none in {}", dir.display()))
    } else {
        Ok(format_events(&events, &dir))
    }
}

fn default_trace_dir() -> PathBuf {
    StatePaths::current()
        .map(|p| p.state_dir.join("traces"))
        .unwrap_or_else(|| PathBuf::from(".goldendive/traces"))
}

fn format_events(events: &[TraceEvent], dir: &std::path::Path) -> String {
    let mut out = vec![format!(
        "traces: {} event(s) in {}",
        events.len(),
        dir.display()
    )];
    for e in events {
        out.push(format!(
            "{} {} {} seq={} {}",
            e.ts, e.run_id, e.kind, e.seq, e.data
        ));
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use gd_trace::{FileTraceSink, TraceSink};
    use serde_json::json;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn temp_dir() -> PathBuf {
        let id = NEXT.fetch_add(1, Ordering::SeqCst);
        let p = std::env::temp_dir().join(format!("gd-cli-traces-{}-{id}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    fn write_events() -> PathBuf {
        let dir = temp_dir();
        let mut sink = FileTraceSink::open_with(&dir, 4096, 2).unwrap();
        sink.write(&TraceEvent::new(
            "r1",
            1,
            "say",
            json!({"text": "secret", "n": 1}),
        ))
        .unwrap();
        sink.write(&TraceEvent::new("r1", 2, "act", json!({"line": "click 1 2"})).with_ts(5))
            .unwrap();
        dir
    }

    #[test]
    fn reads_redacted_events_with_limit_and_json() {
        let dir = write_events();
        let out = run(&[
            "--dir".into(),
            dir.to_string_lossy().into(),
            "--limit".into(),
            "1".into(),
        ])
        .unwrap();
        assert!(out.contains("1 event(s)"));
        assert!(out.contains("[redacted]"));
        assert!(!out.contains("secret"));
        let json = run(&[
            "--dir".into(),
            dir.to_string_lossy().into(),
            "--json".into(),
        ])
        .unwrap();
        let parsed: Vec<TraceEvent> = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].data["text"], "[redacted]");
        assert_eq!(parsed[1].data["line"], "click 1 2");
        let empty = temp_dir();
        let none = run(&["--dir".into(), empty.to_string_lossy().into()]).unwrap();
        assert!(none.contains("traces: none"));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&empty);
    }

    #[test]
    fn show_and_path_subcommands_and_flag_forms() {
        let dir = write_events();
        let out = run(&["show".into(), format!("--dir={}", dir.to_string_lossy())]).unwrap();
        assert!(out.contains("2 event(s)"));
        let path = run(&["path".into(), format!("--dir={}", dir.to_string_lossy())]).unwrap();
        assert_eq!(path, dir.to_string_lossy());
        let path_json = run(&[
            "path".into(),
            format!("--dir={}", dir.to_string_lossy()),
            "--json".into(),
        ])
        .unwrap();
        let value: serde_json::Value = serde_json::from_str(&path_json).unwrap();
        assert_eq!(value["dir"], dir.to_string_lossy().as_ref());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_bad_flags_and_limit() {
        assert!(matches!(
            run(&["--bogus".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&["--dir".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&["--limit".into(), "0".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&["--limit".into(), "x".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&["extra".into()]),
            Err(CliError::InvalidArgs(_))
        ));
    }
}
