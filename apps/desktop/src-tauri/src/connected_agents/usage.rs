//! Bounded read of the MCP client usage log written by `goldendive serve`
//! (`state_dir/mcp-clients.jsonl`). Lines contain only `{ts, client, op, ok}`;
//! no prompts, arguments, tokens or response bodies. Symlinked/non-regular logs
//! are rejected fail-closed; malformed lines are skipped.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use serde_json::Value;

use super::{AgentPresetView, AgentUsageView};

pub const MAX_USAGE_TAIL_BYTES: u64 = 2 * 1024 * 1024;
pub const MAX_USAGE_ROWS: usize = 32;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UsageRead {
    pub rows: Vec<AgentUsageView>,
    pub error: Option<String>,
}

fn sanitize(value: &str, max_chars: usize) -> String {
    value
        .trim()
        .chars()
        .filter(|ch| !ch.is_control())
        .take(max_chars)
        .collect()
}

fn matched_preset<'a>(presets: &'a [AgentPresetView], client: &str) -> Option<&'a AgentPresetView> {
    let lower = client.to_ascii_lowercase();
    presets.iter().find(|preset| {
        preset.id.eq_ignore_ascii_case(client)
            || preset
                .aliases
                .iter()
                .any(|alias| lower.starts_with(&alias.to_ascii_lowercase()))
    })
}

pub fn read_usage(path: &Path, presets: &[AgentPresetView]) -> UsageRead {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return UsageRead::default();
        }
        Err(error) => {
            return UsageRead {
                rows: Vec::new(),
                error: Some(format!("usage log unreadable: {error}")),
            };
        }
    };
    if meta.file_type().is_symlink() || !meta.is_file() {
        return UsageRead {
            rows: Vec::new(),
            error: Some("usage log must be a regular non-symlink file".into()),
        };
    }
    let length = meta.len();
    let seek_to = length.saturating_sub(MAX_USAGE_TAIL_BYTES);
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) => {
            return UsageRead {
                rows: Vec::new(),
                error: Some(format!("usage log unreadable: {error}")),
            };
        }
    };
    if file.seek(SeekFrom::Start(seek_to)).is_err() {
        return UsageRead {
            rows: Vec::new(),
            error: Some("usage log seek failed".into()),
        };
    }
    let mut bytes = Vec::new();
    if file
        .take(MAX_USAGE_TAIL_BYTES)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return UsageRead {
            rows: Vec::new(),
            error: Some("usage log read failed".into()),
        };
    }
    let text = String::from_utf8_lossy(&bytes);
    let mut lines: Vec<&str> = text.lines().collect();
    if seek_to > 0 && !lines.is_empty() {
        // The first line may be a partial record cut by the tail seek.
        lines.remove(0);
    }
    let mut totals: HashMap<String, (u64, u64, u64)> = HashMap::new();
    for line in lines {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(ts) = value.get("ts").and_then(Value::as_u64) else {
            continue;
        };
        let Some(raw_client) = value.get("client").and_then(Value::as_str) else {
            continue;
        };
        let Some(ok) = value.get("ok").and_then(Value::as_bool) else {
            continue;
        };
        let client = sanitize(raw_client, 64);
        if client.is_empty() || client.eq_ignore_ascii_case("unknown") {
            continue;
        }
        let key = match matched_preset(presets, &client) {
            Some(preset) => {
                if !preset.detects {
                    continue;
                }
                preset.id.clone()
            }
            None => client,
        };
        let entry = totals.entry(key).or_insert((0, 0, 0));
        entry.0 = entry.0.saturating_add(1);
        if !ok {
            entry.1 = entry.1.saturating_add(1);
        }
        entry.2 = entry.2.max(ts);
    }
    let mut rows: Vec<AgentUsageView> = totals
        .into_iter()
        .map(|(client, (calls, failures, last_seen))| AgentUsageView {
            client,
            calls,
            failures,
            last_seen,
        })
        .collect();
    rows.sort_by(|left, right| {
        right
            .last_seen
            .cmp(&left.last_seen)
            .then_with(|| left.client.cmp(&right.client))
    });
    rows.truncate(MAX_USAGE_ROWS);
    UsageRead { rows, error: None }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn temp_file(label: &str) -> PathBuf {
        let id = NEXT.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "gd-connected-usage-{}-{label}-{id}.jsonl",
            std::process::id()
        ))
    }

    #[test]
    fn aggregates_presets_aliases_and_skips_unknown_or_malformed() {
        let path = temp_file("aggregate");
        let mut file = File::create(&path).unwrap();
        writeln!(file, "{{bad json").unwrap();
        writeln!(
            file,
            "{{\"ts\":100,\"client\":\"deepseek-harness\",\"op\":\"initialize\",\"ok\":true}}"
        )
        .unwrap();
        writeln!(file, "{{\"ts\":110,\"client\":\"dsh-mcp-client/1.2\",\"op\":\"tools/call:observe\",\"ok\":false}}").unwrap();
        writeln!(
            file,
            "{{\"ts\":120,\"client\":\"unknown\",\"op\":\"initialize\",\"ok\":true}}"
        )
        .unwrap();
        writeln!(
            file,
            "{{\"ts\":130,\"client\":\"orca\",\"op\":\"initialize\",\"ok\":true}}"
        )
        .unwrap();
        writeln!(
            file,
            "{{\"ts\":140,\"client\":\"custom-client\",\"op\":\"initialize\",\"ok\":true}}"
        )
        .unwrap();
        drop(file);
        let read = read_usage(&path, &super::super::catalog::presets());
        assert!(read.error.is_none());
        assert_eq!(read.rows.len(), 2);
        let deepseek = read
            .rows
            .iter()
            .find(|row| row.client == "deepseek-harness")
            .unwrap();
        assert_eq!(deepseek.calls, 2);
        assert_eq!(deepseek.failures, 1);
        assert_eq!(deepseek.last_seen, 110);
        let custom = read
            .rows
            .iter()
            .find(|row| row.client == "custom-client")
            .unwrap();
        assert_eq!(custom.calls, 1);
        assert_eq!(custom.last_seen, 140);
        assert_eq!(read.rows[0].client, "custom-client");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn missing_log_is_empty_and_symlink_is_rejected() {
        let missing = temp_file("missing");
        let _ = std::fs::remove_file(&missing);
        let read = read_usage(&missing, &super::super::catalog::presets());
        assert_eq!(read, UsageRead::default());

        let path = temp_file("symlink");
        let target = temp_file("target");
        std::fs::write(
            &target,
            "{\"ts\":1,\"client\":\"codex\",\"op\":\"initialize\",\"ok\":true}\n",
        )
        .unwrap();
        let _ = std::fs::remove_file(&path);
        std::os::unix::fs::symlink(&target, &path).unwrap();
        let read = read_usage(&path, &super::super::catalog::presets());
        assert!(read.rows.is_empty());
        assert!(read.error.unwrap().contains("symlink"));
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&target);
    }

    #[test]
    fn tail_read_drops_partial_leading_record_and_is_bounded() {
        let path = temp_file("tail");
        let mut file = File::create(&path).unwrap();
        let filler = "{\"ts\":1,\"client\":\"filler\",\"op\":\"ping\",\"ok\":true}\n";
        let pad = filler.repeat((MAX_USAGE_TAIL_BYTES as usize / filler.len()) + 16);
        file.write_all(pad.as_bytes()).unwrap();
        file.write_all(b"{\"ts\":999,\"client\":\"codex\",\"op\":\"initialize\",\"ok\":true}\n")
            .unwrap();
        drop(file);
        let read = read_usage(&path, &super::super::catalog::presets());
        assert!(read.error.is_none());
        let codex = read.rows.iter().find(|row| row.client == "codex").unwrap();
        assert_eq!(codex.last_seen, 999);
        assert_eq!(read.rows[0].client, "codex");
        assert!(read.rows.len() <= MAX_USAGE_ROWS);
        let _ = std::fs::remove_file(&path);
    }
}
