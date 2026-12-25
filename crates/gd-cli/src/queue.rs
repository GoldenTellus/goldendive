//! `goldendive queue` persisted desk/live queue operations via `gd-core`.
#![forbid(unsafe_code)]

use std::path::PathBuf;

use gd_core::queue::SlotState;
use gd_core::{
    AbortOutcome, NewSlot, PersistentQueue, Priority, QueueKind, RecoveryReport, SteerOutcome,
};
use serde_json::{json, Value};

use crate::args::{self, split_flag};
use crate::config;
use crate::CliError;

pub fn help() -> String {
    [
        "usage: goldendive queue [--kind live|desk] [--dir PATH] [--home DIR] [--json] <command>",
        "commands:",
        "  list (default)             list queued/running slots in priority/FIFO order",
        "  status                     show holder, waiting slots, counts and recovery report",
        "  enqueue <label>            add a slot (--id ID --priority low|normal|high|critical",
        "                             --app APP --cursor CURSOR)",
        "  steer <id> [--note TEXT]   move a waiting slot to the front or note a running slot",
        "  abort <id>                 abort one waiting/running slot",
        "  abort-all                  abort all waiting slots and cancel running tokens",
        "  --dir PATH                 override the queue directory (default under state_dir)",
        "  --json                     machine-readable JSON output",
    ]
    .join("\n")
}

const PRIORITIES: &[&str] = &["low", "normal", "high", "critical"];

pub fn run(args: &[String]) -> Result<String, CliError> {
    let mut kind = QueueKind::Live;
    let mut dir: Option<PathBuf> = None;
    let mut home: Option<String> = None;
    let mut json = false;
    let mut id_flag: Option<String> = None;
    let mut priority = Priority::Normal;
    let mut label_flag: Option<String> = None;
    let mut app: Option<String> = None;
    let mut cursor: Option<String> = None;
    let mut note: Option<String> = None;
    let mut all = false;
    let mut positionals: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if let Some((flag, inline)) = split_flag(arg) {
            match flag {
                "--kind" => {
                    let value = args::option_value(args, &mut i, inline, "--kind")?;
                    kind = match value.as_str() {
                        "live" => QueueKind::Live,
                        "desk" => QueueKind::Desk,
                        other => {
                            return Err(CliError::InvalidArgs(format!(
                                "unknown queue kind '{other}' (expected live or desk)"
                            )))
                        }
                    };
                }
                "--dir" => {
                    dir = Some(PathBuf::from(args::option_value(
                        args, &mut i, inline, "--dir",
                    )?));
                }
                "--home" => home = Some(args::option_value(args, &mut i, inline, "--home")?),
                "--json" => {
                    if inline.is_some() {
                        return Err(CliError::InvalidArgs("--json takes no value".into()));
                    }
                    json = true;
                }
                "--id" => id_flag = Some(args::option_value(args, &mut i, inline, "--id")?),
                "--priority" => {
                    let value = args::option_value(args, &mut i, inline, "--priority")?;
                    if !PRIORITIES.contains(&value.as_str()) {
                        return Err(CliError::InvalidArgs(format!(
                            "unknown priority '{value}' (expected low, normal, high or critical)"
                        )));
                    }
                    priority = match value.as_str() {
                        "low" => Priority::Low,
                        "normal" => Priority::Normal,
                        "high" => Priority::High,
                        "critical" => Priority::Critical,
                        _ => unreachable!(),
                    };
                }
                "--label" => {
                    label_flag = Some(args::option_value(args, &mut i, inline, "--label")?)
                }
                "--app" => app = Some(args::option_value(args, &mut i, inline, "--app")?),
                "--cursor" => cursor = Some(args::option_value(args, &mut i, inline, "--cursor")?),
                "--note" => note = Some(args::option_value(args, &mut i, inline, "--note")?),
                "--all" => {
                    if inline.is_some() {
                        return Err(CliError::InvalidArgs("--all takes no value".into()));
                    }
                    all = true;
                }
                other => return Err(CliError::InvalidArgs(format!("unknown flag {other}"))),
            }
        } else {
            positionals.push(arg.clone());
        }
        i += 1;
    }
    let (subcommand, rest) = match positionals.split_first() {
        Some((first, rest)) => (first.as_str(), rest),
        None => ("list", &[][..]),
    };
    let queue_dir = match dir {
        Some(dir) => dir,
        None => {
            let paths = config::resolve_paths(home.as_deref())?;
            kind.default_dir(&paths)
        }
    };
    let queue = PersistentQueue::open(&queue_dir, kind).map_err(CliError::domain)?;
    let recovery = queue.recovery_report();
    match subcommand {
        "list" => {
            ensure_no_positionals(rest, "list")?;
            let slots = queue.list().map_err(CliError::domain)?;
            let values: Vec<Value> = slots
                .iter()
                .map(|slot| serde_json::to_value(slot).unwrap_or(Value::Null))
                .collect();
            if json {
                return Ok(json!({
                    "kind": kind.as_str(),
                    "dir": queue.dir().display().to_string(),
                    "count": values.len(),
                    "slots": values,
                    "recovery": recovery_json(&recovery),
                })
                .to_string());
            }
            if slots.is_empty() {
                return Ok(format!(
                    "queue[{}]: empty in {}",
                    kind.as_str(),
                    queue.dir().display()
                ));
            }
            let mut out = vec![format!(
                "queue[{}]: {} slot(s) in {}",
                kind.as_str(),
                slots.len(),
                queue.dir().display()
            )];
            for (index, slot) in slots.iter().enumerate() {
                out.push(format!(
                    "#{} id={} state={} priority={} app={} cursor={} label={}",
                    index + 1,
                    slot.id,
                    slot_state(slot.state),
                    priority_name(slot.priority),
                    slot.app.as_deref().unwrap_or("-"),
                    slot.cursor.as_deref().unwrap_or("-"),
                    slot.label
                ));
            }
            Ok(out.join("\n"))
        }
        "status" => {
            ensure_no_positionals(rest, "status")?;
            let slots = queue.list().map_err(CliError::domain)?;
            let status = queue.status().map_err(CliError::domain)?;
            let queued = slots.iter().filter(|s| s.state == SlotState::Queued).count();
            let running = slots.iter().filter(|s| s.state == SlotState::Running).count();
            let aborted = slots.iter().filter(|s| s.state == SlotState::Aborted).count();
            let holder = status
                .holder
                .as_ref()
                .map(|slot| serde_json::to_value(slot).unwrap_or(Value::Null));
            let waiting: Vec<Value> = status
                .waiting
                .iter()
                .map(|slot| serde_json::to_value(slot).unwrap_or(Value::Null))
                .collect();
            if json {
                return Ok(json!({
                    "kind": kind.as_str(),
                    "dir": queue.dir().display().to_string(),
                    "holder": holder,
                    "waiting": waiting,
                    "counts": {
                        "queued": queued,
                        "running": running,
                        "aborted": aborted,
                        "total": slots.len(),
                    },
                    "recovery": recovery_json(&recovery),
                })
                .to_string());
            }
            let mut out = vec![format!(
                "queue[{}]: holder={} queued={} running={} aborted={} total={} dir={}",
                kind.as_str(),
                status
                    .holder
                    .as_ref()
                    .map(|slot| format!("{} (pid lock)", slot.id))
                    .unwrap_or_else(|| "none".into()),
                queued,
                running,
                aborted,
                slots.len(),
                queue.dir().display()
            )];
            for (index, slot) in status.waiting.iter().enumerate() {
                out.push(format!(
                    "waiting#{} id={} priority={} app={} label={}",
                    index + 1,
                    slot.id,
                    priority_name(slot.priority),
                    slot.app.as_deref().unwrap_or("-"),
                    slot.label
                ));
            }
            if recovery.dropped_expired > 0 || recovery.dropped_interrupted > 0 {
                out.push(format!(
                    "recovery: dropped_expired={} dropped_interrupted={} holder_cleared={}",
                    recovery.dropped_expired,
                    recovery.dropped_interrupted,
                    recovery.holder_cleared
                ));
            }
            Ok(out.join("\n"))
        }
        "enqueue" => {
            let label = match (label_flag, rest.is_empty()) {
                (Some(label), true) => label,
                (None, false) => rest.join(" "),
                (Some(_), false) => {
                    return Err(CliError::InvalidArgs(
                        "pass the label either positionally or via --label, not both".into(),
                    ))
                }
                (None, true) => {
                    return Err(CliError::InvalidArgs(
                        "enqueue requires a label: queue enqueue <label>".into(),
                    ))
                }
            };
            let mut request = NewSlot::new(label).with_priority(priority);
            if let Some(id) = id_flag {
                request = request.with_id(id);
            }
            if let Some(app) = app {
                request = request.with_app(app);
            }
            if let Some(cursor) = cursor {
                request = request.with_cursor(cursor);
            }
            let slot = queue.enqueue(request).map_err(CliError::domain)?;
            let value = serde_json::to_value(&slot).unwrap_or(Value::Null);
            if json {
                return Ok(json!({"enqueued": value, "recovery": recovery_json(&recovery)}).to_string());
            }
            Ok(format!(
                "queue[{}]: enqueued id={} priority={} state={} label={}",
                kind.as_str(),
                slot.id,
                priority_name(slot.priority),
                slot_state(slot.state),
                slot.label
            ))
        }
        "steer" => {
            let id = single_positional(rest, "steer <id>")?;
            let outcome = queue
                .steer(&id, note.as_deref())
                .map_err(CliError::domain)?;
            match outcome {
                SteerOutcome::Queued { position } => {
                    if json {
                        Ok(json!({"slot_id": id, "outcome": "queued", "position": position})
                            .to_string())
                    } else {
                        Ok(format!("queue[{}]: steered {id} to position {position}", kind.as_str()))
                    }
                }
                SteerOutcome::Running { delivered } => {
                    if json {
                        Ok(json!({"slot_id": id, "outcome": "running", "delivered": delivered})
                            .to_string())
                    } else {
                        Ok(format!(
                            "queue[{}]: slot {id} is running; steer delivered={delivered}",
                            kind.as_str()
                        ))
                    }
                }
                SteerOutcome::NotFound => Err(CliError::Domain {
                    code: "not_found".into(),
                    message: format!("slot not found: {id}"),
                }),
            }
        }
        "abort" => {
            if all {
                ensure_no_positionals(rest, "abort --all")?;
                return abort_all(&queue, kind, json);
            }
            let id = single_positional(rest, "abort <id>")?;
            let outcome = queue.abort(&id).map_err(CliError::domain)?;
            match outcome {
                AbortOutcome::AbortedQueued => {
                    if json {
                        Ok(json!({"slot_id": id, "outcome": "aborted_queued"}).to_string())
                    } else {
                        Ok(format!("queue[{}]: aborted queued slot {id}", kind.as_str()))
                    }
                }
                AbortOutcome::CancelledRunning => {
                    if json {
                        Ok(json!({"slot_id": id, "outcome": "cancelled_running"}).to_string())
                    } else {
                        Ok(format!("queue[{}]: cancelled running slot {id}", kind.as_str()))
                    }
                }
                AbortOutcome::NotFound => Err(CliError::Domain {
                    code: "not_found".into(),
                    message: format!("slot not found: {id}"),
                }),
            }
        }
        "abort-all" | "clear" => {
            ensure_no_positionals(rest, subcommand)?;
            abort_all(&queue, kind, json)
        }
        other => Err(CliError::InvalidArgs(format!(
            "unknown queue command '{other}' (expected list, status, enqueue, steer, abort, abort-all)"
        ))),
    }
}

fn abort_all(queue: &PersistentQueue, kind: QueueKind, json_out: bool) -> Result<String, CliError> {
    let count = queue.abort_all().map_err(CliError::domain)?;
    if json_out {
        Ok(json!({"kind": kind.as_str(), "aborted": count}).to_string())
    } else {
        Ok(format!("queue[{}]: aborted {count} slot(s)", kind.as_str()))
    }
}

fn ensure_no_positionals(rest: &[String], command: &str) -> Result<(), CliError> {
    if rest.is_empty() {
        Ok(())
    } else {
        Err(CliError::InvalidArgs(format!(
            "{command} does not take positional arguments: {}",
            rest.join(" ")
        )))
    }
}

fn single_positional(rest: &[String], usage: &str) -> Result<String, CliError> {
    match rest {
        [id] if !id.trim().is_empty() => Ok(id.clone()),
        [] => Err(CliError::InvalidArgs(format!(
            "missing slot id: queue {usage}"
        ))),
        _ => Err(CliError::InvalidArgs(format!(
            "expected exactly one slot id: queue {usage}"
        ))),
    }
}

fn recovery_json(report: &RecoveryReport) -> Value {
    json!({
        "loaded": report.loaded,
        "dropped_expired": report.dropped_expired,
        "dropped_interrupted": report.dropped_interrupted,
        "dropped_terminal": report.dropped_terminal,
        "truncated": report.truncated,
        "holder_cleared": report.holder_cleared,
    })
}

fn slot_state(state: SlotState) -> &'static str {
    match state {
        SlotState::Queued => "queued",
        SlotState::Running => "running",
        SlotState::Aborted => "aborted",
    }
}

fn priority_name(priority: Priority) -> &'static str {
    match priority {
        Priority::Low => "low",
        Priority::Normal => "normal",
        Priority::High => "high",
        Priority::Critical => "critical",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn temp_dir() -> PathBuf {
        let id = NEXT.fetch_add(1, Ordering::SeqCst);
        let p = std::env::temp_dir().join(format!("gd-cli-queue-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        p
    }

    fn run_q(dir: &std::path::Path, extra: &[&str]) -> Result<String, CliError> {
        let mut args = vec![
            "--dir".to_string(),
            dir.to_string_lossy().into_owned(),
            "--kind".to_string(),
            "live".to_string(),
        ];
        args.extend(extra.iter().map(|s| s.to_string()));
        run(&args)
    }

    #[test]
    fn enqueue_list_status_steer_abort_roundtrip() {
        let dir = temp_dir();
        let a = run_q(&dir, &["enqueue", "first", "--id", "a", "--app", "Notes"]).unwrap();
        assert!(a.contains("enqueued id=a"));
        let b = run_q(
            &dir,
            &[
                "enqueue",
                "second",
                "--id",
                "b",
                "--priority",
                "high",
                "--cursor",
                "c1",
            ],
        )
        .unwrap();
        assert!(b.contains("id=b"));
        let list = run_q(&dir, &["list"]).unwrap();
        assert!(list.contains("#1 id=b state=queued priority=high"));
        assert!(list.contains("#2 id=a state=queued priority=normal app=notes"));
        let json_list = run_q(&dir, &["list", "--json"]).unwrap();
        let value: Value = serde_json::from_str(&json_list).unwrap();
        assert_eq!(value["kind"], "live");
        assert_eq!(value["count"], 2);
        assert_eq!(value["slots"][0]["id"], "b");
        assert_eq!(value["slots"][1]["app"], "notes");

        let steered = run_q(&dir, &["steer", "a"]).unwrap();
        assert!(steered.contains("position 1"));
        let json_steer = run_q(&dir, &["steer", "a", "--json"]).unwrap();
        let value: Value = serde_json::from_str(&json_steer).unwrap();
        assert_eq!(value["outcome"], "queued");
        assert_eq!(value["position"], 1);

        let status = run_q(&dir, &["status", "--json"]).unwrap();
        let value: Value = serde_json::from_str(&status).unwrap();
        assert_eq!(value["counts"]["queued"], 2);
        assert_eq!(value["waiting"][0]["id"], "a");
        assert!(value["holder"].is_null());

        let aborted = run_q(&dir, &["abort", "a", "--json"]).unwrap();
        let value: Value = serde_json::from_str(&aborted).unwrap();
        assert_eq!(value["outcome"], "aborted_queued");
        let remaining = run_q(&dir, &["list", "--json"]).unwrap();
        let value: Value = serde_json::from_str(&remaining).unwrap();
        assert_eq!(value["count"], 1);
        assert_eq!(value["slots"][0]["id"], "b");
        let all = run_q(&dir, &["abort-all", "--json"]).unwrap();
        let value: Value = serde_json::from_str(&all).unwrap();
        assert_eq!(value["aborted"], 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn running_slot_steer_abort_and_errors() {
        let dir = temp_dir();
        let queue = PersistentQueue::open(&dir, QueueKind::Live).unwrap();
        queue.enqueue(NewSlot::new("job").with_id("job")).unwrap();
        let lease = queue.acquire("job", std::process::id()).unwrap().unwrap();
        let steer = run_q(&dir, &["steer", "job", "--note", "faster", "--json"]).unwrap();
        let value: Value = serde_json::from_str(&steer).unwrap();
        assert_eq!(value["outcome"], "running");
        assert_eq!(value["delivered"], true);
        let abort = run_q(&dir, &["abort", "job", "--json"]).unwrap();
        let value: Value = serde_json::from_str(&abort).unwrap();
        assert_eq!(value["outcome"], "cancelled_running");
        // Cross-process CLI abort updates persisted state; the in-memory token
        // belongs to the holder process, so release uses the holder pid here.
        assert!(!lease.cancel.is_cancelled());
        queue.release("job", std::process::id()).unwrap();

        assert!(matches!(
            run_q(&dir, &["steer", "missing"]),
            Err(CliError::Domain { code, .. }) if code == "not_found"
        ));
        assert!(matches!(
            run_q(&dir, &["abort", "missing"]),
            Err(CliError::Domain { code, .. }) if code == "not_found"
        ));
        assert!(matches!(
            run_q(&dir, &["enqueue"]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run_q(&dir, &["enqueue", "x", "--id", "bad/id"]),
            Err(CliError::Domain { code, .. }) if code == "invalid_args"
        ));
        assert!(matches!(
            run_q(&dir, &["list", "extra"]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run_q(&dir, &["--bogus"]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run_q(&dir, &["enqueue", "x", "--priority", "urgent"]),
            Err(CliError::InvalidArgs(_))
        ));
        let _ = fs::remove_dir_all(&dir);
    }
}
