//! Connected Agents settings bridge: a static upstream-aligned client preset
//! catalog plus a read-only loopback probe of `goldendive serve`'s `/health`.
//!
//! The desktop app never edits client configuration files and never hosts `/mcp`
//! itself. Presets only provide config snippets, commands and copyable prompts.
//! Client usage is read from `state_dir/mcp-clients.jsonl` (written by
//! `goldendive serve`) with preset/alias attribution; missing logs yield an
//! empty list and no fake Connected state.

pub mod catalog;
pub mod commands;
pub mod usage;
#[cfg(test)]
mod tests;

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

use gd_platform::StatePaths;
use serde::Serialize;

pub use commands::connected_agents_get;

/// Default `goldendive serve` loopback port (matches `gd-cli serve`).
pub const DEFAULT_PORT: u16 = 18790;
pub const DEFAULT_HOST: &str = "127.0.0.1";
pub const DEFAULT_MCP_URL: &str = "http://127.0.0.1:18790/mcp";
pub const DEFAULT_PROBE_TIMEOUT: Duration = Duration::from_millis(750);
pub const MAX_HEALTH_REPLY_BYTES: usize = 64 * 1024;

pub const CONNECTED_AGENTS_NOTE: &str =
    "Read-only presets: the desktop app never edits client configs and does not host /mcp itself. Start `goldendive serve` (default loopback 127.0.0.1:18790). No usage log is configured in this view; no Connected state is inferred.";
pub const CONNECTED_AGENTS_NOTE_TRACKED: &str =
    "Read-only presets: the desktop app never edits client configs and does not host /mcp itself. Client usage is read from local state_dir/mcp-clients.jsonl written by `goldendive serve` (?client=<id> or x-goldendive-client), matched to presets and capped at 32 rows; entries with detects=false are ignored.";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentPresetView {
    pub id: String,
    pub name: String,
    /// "desktop" | "cli"
    pub kind: String,
    pub summary: String,
    pub aliases: Vec<String>,
    pub detects: bool,
    pub bundle_id: Option<String>,
    pub config_path: Option<String>,
    pub snippet_language: Option<String>,
    pub snippet: Option<String>,
    pub hand_steps: Vec<String>,
    pub prompt: String,
    pub paste_hint: String,
    /// True only where the frozen upstream OpenSkydive catalog has a verified
    /// docs/clients guide; this is upstream provenance, not live goldendive E2E.
    pub verified_upstream: bool,
    pub guide: Option<String>,
    /// Loopback endpoint carrying `?client=<id>`.
    pub endpoint: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ServiceProbe {
    /// "ok" | "unreachable" | "timeout" | "malformed" | "http_error" | "unauthorized" | "unavailable"
    pub state: String,
    pub available: bool,
    pub code: String,
    /// Always false for backend probes; true only for explicit web mock data.
    pub simulated: bool,
    /// True when a real loopback TCP probe was attempted.
    pub live_probe: bool,
    pub detail: String,
    pub host: String,
    pub port: u16,
    pub status: Option<String>,
    pub version: Option<String>,
    pub server: Option<String>,
    pub sessions: Option<u64>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentUsageView {
    pub client: String,
    pub calls: u64,
    pub failures: u64,
    /// Unix epoch seconds of the last recorded call.
    pub last_seen: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConnectedAgentsView {
    pub endpoint: String,
    pub port: u16,
    pub service: ServiceProbe,
    pub presets: Vec<AgentPresetView>,
    /// Aggregated client calls from the bounded local usage log (empty when missing).
    pub usage: Vec<AgentUsageView>,
    pub usage_tracked: bool,
    pub usage_error: Option<String>,
    pub note: String,
}

#[derive(Debug, Clone)]
pub struct ConnectedAgentsService {
    addr: SocketAddr,
    timeout: Duration,
    usage_log: Option<PathBuf>,
}

impl ConnectedAgentsService {
    pub fn from_environment() -> Self {
        Self {
            addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), DEFAULT_PORT),
            timeout: DEFAULT_PROBE_TIMEOUT,
            usage_log: StatePaths::current()
                .map(|paths| paths.state_dir.join("mcp-clients.jsonl")),
        }
    }

    pub fn with_addr(addr: SocketAddr, timeout: Duration) -> Self {
        Self {
            addr,
            timeout,
            usage_log: None,
        }
    }

    pub fn with_usage_log(mut self, path: impl Into<PathBuf>) -> Self {
        self.usage_log = Some(path.into());
        self
    }

    pub fn view(&self) -> ConnectedAgentsView {
        let presets = catalog::presets();
        let (usage, usage_error) = match self.usage_log.as_deref() {
            Some(path) => {
                let read = usage::read_usage(path, &presets);
                (read.rows, read.error)
            }
            None => (Vec::new(), None),
        };
        let usage_tracked = self.usage_log.is_some();
        ConnectedAgentsView {
            endpoint: DEFAULT_MCP_URL.to_string(),
            port: self.addr.port(),
            service: probe_health(self.addr, self.timeout),
            presets,
            usage,
            usage_tracked,
            usage_error,
            note: if usage_tracked {
                CONNECTED_AGENTS_NOTE_TRACKED.to_string()
            } else {
                CONNECTED_AGENTS_NOTE.to_string()
            },
        }
    }
}

impl Default for ConnectedAgentsService {
    fn default() -> Self {
        Self::from_environment()
    }
}

fn unavailable_probe(
    addr: SocketAddr,
    state: &str,
    code: &str,
    detail: impl Into<String>,
    live: bool,
) -> ServiceProbe {
    ServiceProbe {
        state: state.to_string(),
        available: false,
        code: code.to_string(),
        simulated: false,
        live_probe: live,
        detail: detail.into(),
        host: addr.ip().to_string(),
        port: addr.port(),
        status: None,
        version: None,
        server: None,
        sessions: None,
    }
}

/// Probe a fixed loopback `/health` endpoint with bounded timeout and read
/// size. Never accepts a caller-supplied URL and never reads or prints tokens.
pub fn probe_health(addr: SocketAddr, timeout: Duration) -> ServiceProbe {
    if !addr.ip().is_loopback() {
        return unavailable_probe(
            addr,
            "unavailable",
            "non_loopback_target",
            "connected agents probe only targets loopback",
            false,
        );
    }
    let mut stream = match TcpStream::connect_timeout(&addr, timeout) {
        Ok(stream) => stream,
        Err(error) => {
            let code = match error.kind() {
                std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => "timeout",
                _ => "unreachable",
            };
            let state = if code == "timeout" {
                "timeout"
            } else {
                "unreachable"
            };
            return unavailable_probe(
                addr,
                state,
                code,
                "goldendive serve is not reachable on loopback",
                true,
            );
        }
    };
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let request = format!(
        "GET /health HTTP/1.1\r\nHost: {}:{}\r\nAccept: application/json\r\nConnection: close\r\n\r\n",
        addr.ip(),
        addr.port()
    );
    if stream.write_all(request.as_bytes()).is_err() {
        return unavailable_probe(
            addr,
            "unreachable",
            "write_failed",
            "could not send health request",
            true,
        );
    }

    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let mut expected_body: Option<usize> = None;
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => {
                if buf.len() + read > MAX_HEALTH_REPLY_BYTES {
                    return unavailable_probe(
                        addr,
                        "malformed",
                        "reply_too_large",
                        "health reply exceeded the 64 KiB bound",
                        true,
                    );
                }
                buf.extend_from_slice(&chunk[..read]);
                if expected_body.is_none() {
                    if let Some(header_end) = find_bytes(&buf, b"\r\n\r\n") {
                        expected_body = parse_content_length(&buf[..header_end]);
                    }
                }
                if let (Some(header_end), Some(length)) =
                    (find_bytes(&buf, b"\r\n\r\n"), expected_body)
                {
                    if buf.len().saturating_sub(header_end + 4) >= length {
                        break;
                    }
                }
            }
            Err(error) => {
                let code = match error.kind() {
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => "timeout",
                    _ => "unreachable",
                };
                let state = if code == "timeout" {
                    "timeout"
                } else {
                    "unreachable"
                };
                return unavailable_probe(addr, state, code, "health probe timed out", true);
            }
        }
    }
    parse_health_reply(addr, &buf)
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn parse_content_length(headers: &[u8]) -> Option<usize> {
    let text = std::str::from_utf8(headers).ok()?;
    for line in text.lines().skip(1) {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if name.eq_ignore_ascii_case("content-length") {
            return value.trim().parse::<usize>().ok();
        }
    }
    None
}

fn parse_health_reply(addr: SocketAddr, reply: &[u8]) -> ServiceProbe {
    let Some(header_end) = find_bytes(reply, b"\r\n\r\n") else {
        return unavailable_probe(
            addr,
            "malformed",
            "incomplete_reply",
            "health reply had no header terminator",
            true,
        );
    };
    let Ok(head) = std::str::from_utf8(&reply[..header_end]) else {
        return unavailable_probe(
            addr,
            "malformed",
            "malformed_reply",
            "health reply headers were not UTF-8",
            true,
        );
    };
    let Some(status_line) = head.lines().next() else {
        return unavailable_probe(
            addr,
            "malformed",
            "malformed_reply",
            "health reply had no status line",
            true,
        );
    };
    let mut parts = status_line.split_whitespace();
    let _http = parts.next();
    let status_code = parts.next().and_then(|value| value.parse::<u16>().ok());
    let Some(status_code) = status_code else {
        return unavailable_probe(
            addr,
            "malformed",
            "malformed_reply",
            "health reply status line was invalid",
            true,
        );
    };
    if status_code == 401 || status_code == 403 {
        return unavailable_probe(
            addr,
            "unauthorized",
            "unauthorized",
            "goldendive serve requires authentication for /health (no credentials are read or sent)",
            true,
        );
    }
    if status_code != 200 {
        return unavailable_probe(
            addr,
            "http_error",
            "http_error",
            format!("goldendive serve /health returned HTTP {status_code}"),
            true,
        );
    }
    let body = &reply[header_end + 4..];
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(body) else {
        return unavailable_probe(
            addr,
            "malformed",
            "malformed_reply",
            "health reply body was not valid JSON",
            true,
        );
    };
    let Some(status) = json.get("status").and_then(|value| value.as_str()) else {
        return unavailable_probe(
            addr,
            "malformed",
            "malformed_reply",
            "health reply did not include a status field",
            true,
        );
    };
    let version = json
        .get("version")
        .and_then(|value| value.as_str())
        .map(str::to_string);
    let server = json
        .get("server")
        .and_then(|value| value.as_str())
        .map(str::to_string);
    let sessions = json.get("sessions").and_then(|value| value.as_u64());
    if status != "ok" {
        let mut probe = unavailable_probe(
            addr,
            "http_error",
            "health_not_ok",
            format!("goldendive serve reported health status {status}"),
            true,
        );
        probe.status = Some(status.to_string());
        probe.version = version;
        probe.server = server;
        probe.sessions = sessions;
        return probe;
    }
    ServiceProbe {
        state: "ok".to_string(),
        available: true,
        code: "ok".to_string(),
        simulated: false,
        live_probe: true,
        detail: "goldendive serve /health responded ok".to_string(),
        host: addr.ip().to_string(),
        port: addr.port(),
        status: Some(status.to_string()),
        version,
        server,
        sessions,
    }
}
