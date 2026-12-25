//! `goldendive logs [--dir PATH] [--lines N] [--json]` tail of local redacted trace logs.
#![forbid(unsafe_code)]

use std::collections::VecDeque;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use gd_platform::StatePaths;
use gd_trace::TraceEvent;

use crate::args::{self, split_flag};
use crate::CliError;

const DEFAULT_LINES: usize = 50;
const MAX_LINES: usize = 10_000;
const MAX_LINE_BYTES: usize = 1024 * 1024;

pub fn help() -> String {
    [
        "usage: goldendive logs [--dir PATH] [--lines N] [--json]",
        "read the tail of the local redacted trace log (active traces.jsonl)",
        "  --dir PATH     override the trace directory",
        "  --lines N      number of trailing events (default 50, alias --limit)",
        "  --json         machine-readable JSON array (oldest to newest)",
        "no network; sensitive fields are already redacted at write time and re-redacted on read",
    ]
    .join("\n")
}

pub fn run(args: &[String]) -> Result<String, CliError> {
    let mut dir: Option<PathBuf> = None;
    let mut lines = DEFAULT_LINES;
    let mut json = false;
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
                "--lines" | "--limit" => {
                    let value = args::option_value(args, &mut i, inline, flag)?;
                    lines = args::parse_usize(&value, flag)?;
                    if lines == 0 || lines > MAX_LINES {
                        return Err(CliError::InvalidArgs(format!(
                            "{flag} must be between 1 and {MAX_LINES}"
                        )));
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
        } else if arg == "tail" || arg == "read" {
            // Accepted as explicit subcommand aliases of the default behavior.
        } else {
            return Err(CliError::InvalidArgs(format!("unexpected argument {arg}")));
        }
        i += 1;
    }
    let dir = dir.unwrap_or_else(default_trace_dir);
    let events = read_tail_redacted_events(&dir, lines).map_err(|e| CliError::Io(e.to_string()))?;
    if json {
        serde_json::to_string(&events).map_err(|e| CliError::Io(e.to_string()))
    } else if events.is_empty() {
        Ok(format!("logs: none in {}", dir.display()))
    } else {
        let mut out = vec![format!(
            "logs: {} event(s) from {}",
            events.len(),
            dir.display()
        )];
        for e in &events {
            out.push(format!(
                "{} {} {} seq={} {}",
                e.ts, e.run_id, e.kind, e.seq, e.data
            ));
        }
        Ok(out.join("\n"))
    }
}

fn default_trace_dir() -> PathBuf {
    StatePaths::current()
        .map(|p| p.state_dir.join("traces"))
        .unwrap_or_else(|| PathBuf::from(".goldendive/traces"))
}

/// Read the last `limit` redacted events from `<dir>/traces.jsonl`.
/// Rejects symlinks/non-regular files and re-redacts every returned event.
pub fn read_tail_redacted_events(dir: &Path, limit: usize) -> std::io::Result<Vec<TraceEvent>> {
    if limit == 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "limit must be positive",
        ));
    }
    match fs::symlink_metadata(dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "trace dir must be a real directory",
            ));
        }
        Ok(_) => {}
    }
    let active = dir.join("traces.jsonl");
    match fs::symlink_metadata(&active) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_file() => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "trace path must be a regular file",
            ));
        }
        Ok(_) => {}
    }
    let file = fs::File::open(&active)?;
    let mut reader = BufReader::new(file);
    let mut tail: VecDeque<String> = VecDeque::with_capacity(limit.min(1024));
    let mut line = Vec::new();
    loop {
        line.clear();
        let n = reader.read_until(b'\n', &mut line)?;
        if n == 0 {
            break;
        }
        if line.len() > MAX_LINE_BYTES {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "trace line exceeds 1 MiB",
            ));
        }
        let text = std::str::from_utf8(&line).map_err(|_| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "trace log is not valid UTF-8",
            )
        })?;
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        if tail.len() == limit {
            tail.pop_front();
        }
        tail.push_back(trimmed.to_string());
    }
    let mut events = Vec::with_capacity(tail.len());
    for raw in tail {
        let event: TraceEvent = serde_json::from_str(&raw).map_err(|e| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("malformed trace event: {e}"),
            )
        })?;
        events.push(event.redacted());
    }
    Ok(events)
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
        let p = std::env::temp_dir().join(format!("gd-cli-logs-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        p
    }

    fn write_events() -> PathBuf {
        let dir = temp_dir();
        let mut sink = FileTraceSink::open_with(&dir, 4096, 2).unwrap();
        for i in 1..=4 {
            sink.write(&TraceEvent::new(
                "r1",
                i,
                "step",
                json!({"n": i, "token": format!("secret-{i}")}),
            ))
            .unwrap();
        }
        dir
    }

    #[test]
    fn tails_last_events_with_redaction_and_json() {
        let dir = write_events();
        let out = run(&[
            "--dir".into(),
            dir.to_string_lossy().into(),
            "--lines".into(),
            "2".into(),
        ])
        .unwrap();
        assert!(out.contains("logs: 2 event(s)"));
        assert!(out.contains("seq=3"));
        assert!(out.contains("seq=4"));
        assert!(!out.contains("seq=1"));
        assert!(!out.contains("secret-3"));
        assert!(out.contains("[redacted]"));
        let json = run(&[
            "--dir".into(),
            dir.to_string_lossy().into(),
            "--limit=2".into(),
            "--json".into(),
        ])
        .unwrap();
        let parsed: Vec<TraceEvent> = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].seq, 3);
        assert_eq!(parsed[1].seq, 4);
        assert_eq!(parsed[0].data["token"], "[redacted]");
        let empty = temp_dir();
        let none = run(&["--dir".into(), empty.to_string_lossy().into()]).unwrap();
        assert!(none.contains("logs: none"));
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&empty);
    }

    #[test]
    fn rejects_symlinks_and_bad_args() {
        assert!(matches!(
            run(&["--bogus".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&["--dir".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&["--lines".into(), "0".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&["--lines".into(), "10001".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&["junk".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        let dir = temp_dir();
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("real.jsonl"), b"").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.join("real.jsonl"), dir.join("traces.jsonl")).unwrap();
            let err = read_tail_redacted_events(&dir, 1).unwrap_err();
            assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
