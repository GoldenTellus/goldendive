//! Bounded, append-only MCP client usage log for Connected Agents attribution.
//!
//! Each line records only `{ts, client, op, ok}` — never request params, tool
//! arguments, prompts, tokens or response bodies. The client label comes from
//! `?client=<id>` / `x-goldendive-client` (already sanitized to 64 chars).
//! Writes are best-effort and fail closed: symlinked/non-regular log paths or
//! fs errors are skipped so logging can never break an MCP request.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

pub const CLIENT_USAGE_FILE: &str = "mcp-clients.jsonl";
pub const MAX_CLIENT_USAGE_BYTES: u64 = 1024 * 1024;
const MAX_CLIENT_CHARS: usize = 64;
const MAX_OP_CHARS: usize = 96;

#[derive(Debug)]
pub struct ClientUsageLog {
    path: PathBuf,
    max_bytes: u64,
    lock: Mutex<()>,
}

impl ClientUsageLog {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            max_bytes: MAX_CLIENT_USAGE_BYTES,
            lock: Mutex::new(()),
        }
    }

    /// Test seam: override the rotation threshold.
    pub fn with_max_bytes(path: impl Into<PathBuf>, max_bytes: u64) -> Self {
        Self {
            path: path.into(),
            max_bytes: max_bytes.max(1),
            lock: Mutex::new(()),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Append one sanitized usage record. Returns false when skipped (unknown
    /// client, unsafe target, write error); never panics or touches request flow.
    pub fn record(&self, client: &str, op: &str, ok: bool) -> bool {
        let client = sanitize(client, MAX_CLIENT_CHARS);
        let op = sanitize(op, MAX_OP_CHARS);
        if client.is_empty() || client.eq_ignore_ascii_case("unknown") || op.is_empty() {
            return false;
        }
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0);
        let line = json!({"ts": ts, "client": client, "op": op, "ok": ok}).to_string();
        let Ok(_guard) = self.lock.lock() else {
            return false;
        };
        self.append_line(&line)
    }

    fn append_line(&self, line: &str) -> bool {
        if let Some(parent) = self.path.parent() {
            match fs::symlink_metadata(parent) {
                Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => return false,
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    if fs::create_dir_all(parent).is_err() {
                        return false;
                    }
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
                    }
                }
                Err(_) => return false,
            }
        }
        if let Ok(meta) = fs::symlink_metadata(&self.path) {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return false;
            }
            if meta.len() >= self.max_bytes {
                self.rotate();
            }
        }
        let mut options = OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let Ok(mut file) = options.open(&self.path) else {
            return false;
        };
        writeln!(file, "{line}").is_ok()
    }

    fn rotate(&self) {
        let Some(name) = self.path.file_name().and_then(|name| name.to_str()) else {
            return;
        };
        let rotated = self.path.with_file_name(format!("{name}.1"));
        let _ = fs::remove_file(&rotated);
        let _ = fs::rename(&self.path, rotated);
    }
}

fn sanitize(value: &str, max_chars: usize) -> String {
    value
        .trim()
        .chars()
        .filter(|ch| !ch.is_control())
        .take(max_chars)
        .collect()
}

/// Extract a sanitized operation label from an MCP JSON-RPC body without
/// retaining params. Returns None for non-JSON/missing method or non-POST bodies.
pub fn operation_from_body(body: &[u8]) -> Option<String> {
    let value: Value = serde_json::from_slice(body).ok()?;
    let method = value.get("method")?.as_str()?;
    let method = sanitize(method, 64);
    if method.is_empty() {
        return None;
    }
    if method == "tools/call" {
        let tool = value
            .get("params")
            .and_then(|params| params.get("name"))
            .and_then(Value::as_str)
            .map(|name| sanitize(name, 64))
            .filter(|name| !name.is_empty());
        return Some(match tool {
            Some(tool) => format!("tools/call:{tool}"),
            None => "tools/call".to_string(),
        });
    }
    Some(method)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn temp_path(label: &str) -> PathBuf {
        let id = NEXT.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "gd-client-usage-{}-{label}-{id}.jsonl",
            std::process::id()
        ))
    }

    #[test]
    fn records_only_ts_client_op_ok_and_skips_unknown() {
        let path = temp_path("record");
        let _ = fs::remove_file(&path);
        let log = ClientUsageLog::new(&path);
        assert!(log.record("deepseek-harness", "initialize", true));
        assert!(log.record("workbuddy", "tools/call:observe", false));
        assert!(!log.record("unknown", "initialize", true));
        assert!(!log.record("x", "", true));
        let lines: Vec<Value> = fs::read_to_string(&path)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["client"], "deepseek-harness");
        assert_eq!(lines[0]["op"], "initialize");
        assert_eq!(lines[0]["ok"], true);
        assert!(lines[0]["ts"].as_u64().unwrap() > 0);
        assert_eq!(lines[1]["client"], "workbuddy");
        assert_eq!(lines[1]["op"], "tools/call:observe");
        assert_eq!(lines[1]["ok"], false);
        assert_eq!(lines[0].as_object().unwrap().len(), 4);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn rotation_keeps_one_previous_file_and_bounds_current() {
        let path = temp_path("rotate");
        let rotated =
            path.with_file_name(format!("{}.1", path.file_name().unwrap().to_str().unwrap()));
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(&rotated);
        let log = ClientUsageLog::with_max_bytes(&path, 60);
        for index in 0..4 {
            assert!(log.record("codex", &format!("tools/call:op{index}"), true));
        }
        assert!(path.is_file());
        assert!(rotated.is_file());
        assert!(fs::metadata(&path).unwrap().len() < 200);
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(&rotated);
    }

    #[test]
    fn symlink_target_is_never_written() {
        let path = temp_path("symlink");
        let target = temp_path("target");
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(&target);
        fs::write(&target, b"").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&target, &path).unwrap();
        let log = ClientUsageLog::new(&path);
        assert!(!log.record("codex", "initialize", true));
        assert_eq!(fs::read_to_string(&target).unwrap(), "");
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(&target);
    }

    #[test]
    fn operation_from_body_captures_method_and_tool_without_params() {
        assert_eq!(
            operation_from_body(br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"clientInfo":{"name":"x"}}}"#).as_deref(),
            Some("initialize")
        );
        assert_eq!(
            operation_from_body(br#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"click","arguments":{"secret":"never-logged"}}}"#).as_deref(),
            Some("tools/call:click")
        );
        assert_eq!(
            operation_from_body(br#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{}}"#)
                .as_deref(),
            Some("tools/call")
        );
        assert_eq!(operation_from_body(b"not json"), None);
        assert_eq!(operation_from_body(br#"{"jsonrpc":"2.0"}"#), None);
        assert_eq!(operation_from_body(br#"{"method":"   "}"#), None);
    }
}
