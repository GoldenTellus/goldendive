//! Read-only, best-effort Unix-socket probes for the desktop shell.
//!
//! - Helper health: JSONL `{"id":1,"op":"health"}` over the native helper socket
//!   (`~/.local/state/goldendive/native.sock`, `GOLDENDIVE_HELPER_SOCKET`, or an
//!   explicit command path) with optional `GOLDENDIVE_HELPER_TOKEN` auth.
//! - Relay state: control-socket `{"cmd":"status"}` over the per-user relay
//!   control socket (`$TMPDIR/goldendive-input-relay-<uid>.sock`,
//!   `GOLDENDIVE_INPUT_RELAY_SOCK`, or an explicit command path).
//!
//! Nothing here starts a helper, arms a relay, installs drivers or touches TCC.
//! Missing/refused/insecure sockets, timeouts and malformed replies are reported
//! as structured `unavailable` / `degraded` / `error` states with a `code`; they
//! are never turned into fake success. Socket paths are validated as real,
//! owner-only (no group/other bits) Unix sockets owned by the current UID before
//! connecting.

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const DEFAULT_PROBE_TIMEOUT: Duration = Duration::from_millis(750);

#[cfg(unix)]
const MAX_HELPER_REPLY_BYTES: usize = 256 * 1024;
#[cfg(unix)]
const MAX_RELAY_REPLY_BYTES: usize = 256 * 1024;
#[cfg(unix)]
const MAX_HELPER_REPLY_LINES: usize = 16;

pub const HELPER_TOKEN_ENV: &str = "GOLDENDIVE_HELPER_TOKEN";
pub const HELPER_SOCKET_ENV: &str = "GOLDENDIVE_HELPER_SOCKET";
pub const RELAY_SOCKET_ENV: &str = "GOLDENDIVE_INPUT_RELAY_SOCK";
pub const RELAY_STATUS_SCHEMA_PREFIX: &str = "goldendive.input-relay.status.v1";

#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct HelperHealth {
    /// "ok" | "degraded" | "unavailable" | "notConnected"
    pub state: String,
    /// True only when the helper answered `ok:true` to the health request.
    pub available: bool,
    /// Stable outcome code: "ok", "unavailable", "timeout", "malformed_reply",
    /// "invalid_socket", "insecure_socket", "auth_failed", "unsupported", ...
    pub code: String,
    /// False for every real probe (live or unavailable); true only for mock/stub data.
    pub simulated: bool,
    /// True when a real socket probe was attempted (Unix).
    pub live_probe: bool,
    pub detail: String,
    pub socket_path: String,
    pub pid: Option<u64>,
    pub helper_version: Option<String>,
    pub auth_required: Option<bool>,
    pub session: Option<String>,
    pub accessibility: Option<bool>,
    pub screen_recording: Option<bool>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct RelayForceLock {
    pub state: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct RelaySafety {
    pub enabled: bool,
    pub fail_closed: bool,
    pub require_confirmation: bool,
    pub high_risk: bool,
    pub confirmation_pending: bool,
    pub confirmation_remaining_ms: u64,
    pub last: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct RelayBridge {
    pub kind: String,
    pub ready: bool,
    pub connected: bool,
    pub kbd_ready: bool,
    pub pointing_ready: bool,
    pub driver_activated: bool,
    pub driver_connected: bool,
    pub version_mismatch: bool,
    pub bridge_pid: i64,
    pub reports_sent: u64,
    pub reports_failed: u64,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct RelayTaps {
    pub created_mask: u64,
    pub complete: bool,
    pub prereqs_ready: bool,
    pub rebuilds: i64,
    pub disabled_count: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct RelayCounters {
    pub events: u64,
    pub relayed: u64,
    pub passed: u64,
    pub consumed: u64,
    pub relay_reports: u64,
    pub relay_kbd: u64,
    pub relay_pointing: u64,
    pub relay_scroll: u64,
    pub resets: u64,
    pub resets_overflow: u64,
    pub resets_takeover: u64,
    pub resets_offline: u64,
    pub resets_recovery: u64,
    pub resets_exit: u64,
    pub watchdog_mouse_releases: u64,
    pub watchdog_kbd_releases: u64,
    pub f42_stamps: u64,
    pub f42_strips: u64,
    pub force_locks: u64,
    pub force_lock_denials: u64,
    pub safety_denials: u64,
    pub sender_rejections: u64,
    pub shape_rejections: u64,
    pub ime_bypass: u64,
    pub sysdef_passthrough: u64,
    pub tap_retired: u64,
    pub warp_fallbacks: u64,
    pub cursor_steps: u64,
    pub moves_coalesced: u64,
    pub evicted_moves: u64,
    pub dropped_moves: u64,
    pub scroll_deferred: u64,
    pub bridge_failures: u64,
    pub helper_noop: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct RelayState {
    /// "running" | "configured" | "error" | "unavailable" | "unconfigured"
    pub state: String,
    /// True only when the control socket answered a valid `ok:true` status.
    pub available: bool,
    /// Stable outcome code: "ok", "unavailable", "timeout", "malformed_reply",
    /// "invalid_socket", "insecure_socket", "worker_error", "unsupported", ...
    pub code: String,
    pub simulated: bool,
    pub live_probe: bool,
    pub detail: String,
    pub socket_path: String,
    pub mode: Option<String>,
    pub schema_version: Option<String>,
    pub safety: Option<RelaySafety>,
    pub bridge: Option<RelayBridge>,
    pub taps: Option<RelayTaps>,
    pub counters: Option<RelayCounters>,
    pub force_lock: Option<RelayForceLock>,
}

pub fn helper_unavailable(
    code: &str,
    detail: impl Into<String>,
    socket_path: impl Into<String>,
    live_probe: bool,
) -> HelperHealth {
    HelperHealth {
        state: "unavailable".into(),
        available: false,
        code: code.into(),
        simulated: false,
        live_probe,
        detail: detail.into(),
        socket_path: socket_path.into(),
        ..HelperHealth::default()
    }
}

pub fn relay_unavailable(
    code: &str,
    detail: impl Into<String>,
    socket_path: impl Into<String>,
    live_probe: bool,
) -> RelayState {
    RelayState {
        state: "unavailable".into(),
        available: false,
        code: code.into(),
        simulated: false,
        live_probe,
        detail: detail.into(),
        socket_path: socket_path.into(),
        ..RelayState::default()
    }
}

/// Resolve the helper socket path from an explicit/env override or HOME.
/// Mirrors `gd_platform::StatePaths::for_home(.., Macos|Linux).helper_socket`.
pub fn helper_socket_path_for(home: Option<&Path>, env_override: Option<&str>) -> Option<PathBuf> {
    if let Some(path) = env_override.filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(path));
    }
    home.map(|home| home.join(".local/state/goldendive/native.sock"))
}

pub fn default_helper_socket_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let env_override = std::env::var(HELPER_SOCKET_ENV).ok();
    helper_socket_path_for(home.as_deref(), env_override.as_deref())
}

pub fn env_helper_token() -> Option<String> {
    std::env::var(HELPER_TOKEN_ENV)
        .ok()
        .filter(|token| !token.is_empty())
}

/// Resolve the relay control socket path.
///
/// Order: `GOLDENDIVE_INPUT_RELAY_SOCK` (absolute, < 100 bytes), then
/// `$TMPDIR/goldendive-input-relay-<uid>.sock` (TMPDIR must be absolute),
/// falling back to `~/Library/Application Support/Goldendive/relay-<uid>.sock`
/// (matching `RelayPathPrep`) and finally `/tmp/goldendive-input-relay-<uid>.sock`.
pub fn relay_socket_path_for(
    home: Option<&Path>,
    tmpdir: Option<&str>,
    uid: u32,
    env_override: Option<&str>,
) -> Option<PathBuf> {
    if let Some(path) = env_override.filter(|value| value.starts_with('/') && value.len() < 100) {
        return Some(PathBuf::from(path));
    }
    let tmp = tmpdir
        .filter(|value| value.starts_with('/'))
        .unwrap_or("/tmp");
    let candidate = format!(
        "{}/goldendive-input-relay-{uid}.sock",
        tmp.trim_end_matches('/')
    );
    if candidate.len() < 100 {
        return Some(PathBuf::from(candidate));
    }
    if let Some(home) = home {
        let fallback = home
            .join("Library/Application Support/Goldendive")
            .join(format!("relay-{uid}.sock"));
        if fallback.to_string_lossy().len() <= 103 {
            return Some(fallback);
        }
    }
    Some(PathBuf::from(format!(
        "/tmp/goldendive-input-relay-{uid}.sock"
    )))
}

pub fn default_relay_socket_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let tmpdir = std::env::var("TMPDIR").ok();
    let env_override = std::env::var(RELAY_SOCKET_ENV).ok();
    relay_socket_path_for(
        home.as_deref(),
        tmpdir.as_deref(),
        current_uid(),
        env_override.as_deref(),
    )
}

#[cfg(unix)]
pub(crate) fn current_uid() -> u32 {
    extern "C" {
        fn geteuid() -> u32;
    }
    // SAFETY: geteuid(2) has no preconditions and no side effects.
    unsafe { geteuid() }
}

#[cfg(not(unix))]
fn current_uid() -> u32 {
    0
}

/// Probe the helper using the env/default socket path.
pub fn helper_health_snapshot(socket_path_override: Option<&str>) -> HelperHealth {
    helper_health_snapshot_with_auth(socket_path_override, None)
}

/// Probe the helper using the env/default socket path, optionally with the
/// in-memory auth token for a helper started by this app. The in-memory token
/// is only attached when its recorded socket path matches the probe target; it
/// is never sent to a different/foreign socket.
pub fn helper_health_snapshot_with_auth(
    socket_path_override: Option<&str>,
    in_memory_auth: Option<(&Path, &str)>,
) -> HelperHealth {
    #[cfg(unix)]
    {
        let path = socket_path_override
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(default_helper_socket_path);
        match path {
            Some(path) => {
                let scoped_token = in_memory_auth
                    .filter(|(auth_path, _)| *auth_path == path.as_path())
                    .map(|(_, token)| token.to_string());
                let token = scoped_token.or_else(env_helper_token);
                probe_helper_path(&path, token.as_deref())
            }
            None => helper_unavailable(
                "unavailable",
                "helper socket path unavailable: HOME is not set and no socket path override was given",
                "",
                false,
            ),
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (socket_path_override, in_memory_auth);
        helper_unavailable(
            "unsupported",
            "helper socket probing is only implemented on Unix",
            "",
            false,
        )
    }
}

/// Probe the relay using the env/default control socket path.
pub fn relay_state_snapshot(socket_path_override: Option<&str>) -> RelayState {
    #[cfg(unix)]
    {
        let path = socket_path_override
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(default_relay_socket_path);
        match path {
            Some(path) => probe_relay_path(&path),
            None => relay_unavailable(
                "unavailable",
                "relay control socket path unavailable",
                "",
                false,
            ),
        }
    }
    #[cfg(not(unix))]
    {
        let _ = socket_path_override;
        relay_unavailable(
            "unsupported",
            "relay control socket probing is only implemented on Unix",
            "",
            false,
        )
    }
}

#[cfg(unix)]
pub fn probe_helper_path(socket_path: &Path, token: Option<&str>) -> HelperHealth {
    probe_helper_path_with_timeout(socket_path, token, DEFAULT_PROBE_TIMEOUT)
}

#[cfg(not(unix))]
pub fn probe_helper_path(socket_path: &Path, _token: Option<&str>) -> HelperHealth {
    probe_helper_path_with_timeout(socket_path, None, DEFAULT_PROBE_TIMEOUT)
}

#[cfg(unix)]
pub fn probe_helper_path_with_timeout(
    socket_path: &Path,
    token: Option<&str>,
    timeout: Duration,
) -> HelperHealth {
    use std::io::BufReader;

    let display = socket_path.display().to_string();
    let deadline = Instant::now() + timeout;
    let mut request = serde_json::Map::new();
    request.insert("id".into(), serde_json::Value::from(1u64));
    request.insert("op".into(), serde_json::Value::from("health"));
    if let Some(token) = token.filter(|value| !value.is_empty()) {
        request.insert("auth".into(), serde_json::Value::from(token));
    }
    let line = format!("{}\n", serde_json::Value::Object(request));

    let mut stream = match connect_socket(socket_path, timeout, "helper") {
        Ok(stream) => stream,
        Err(error) => return helper_unavailable(error.code, error.detail, display, true),
    };
    if let Err(error) = send_request(&mut stream, line.as_bytes(), "helper", socket_path) {
        return helper_unavailable(error.code, error.detail, display, true);
    }

    let mut reader = BufReader::new(stream);
    for _ in 0..MAX_HELPER_REPLY_LINES {
        let line = match read_reply_line(
            &mut reader,
            deadline,
            "helper",
            socket_path,
            MAX_HELPER_REPLY_BYTES,
        ) {
            Ok(Some(line)) => line,
            Ok(None) => {
                return helper_unavailable(
                    "unavailable",
                    format!(
                        "helper closed the connection without a reply at {}",
                        socket_path.display()
                    ),
                    display,
                    true,
                )
            }
            Err(error) => return helper_unavailable(error.code, error.detail, display, true),
        };
        if line.trim().is_empty() {
            continue;
        }
        let value: serde_json::Value = match serde_json::from_str(&line) {
            Ok(value) => value,
            Err(error) => {
                return helper_unavailable(
                    "malformed_reply",
                    format!(
                        "malformed helper reply from {}: {error}",
                        socket_path.display()
                    ),
                    display,
                    true,
                )
            }
        };
        let Some(obj) = value.as_object() else {
            return helper_unavailable(
                "malformed_reply",
                format!(
                    "helper reply from {} is not a JSON object",
                    socket_path.display()
                ),
                display,
                true,
            );
        };
        let Some(id) = obj.get("id").and_then(serde_json::Value::as_u64) else {
            return helper_unavailable(
                "malformed_reply",
                format!(
                    "helper reply from {} is missing a numeric id",
                    socket_path.display()
                ),
                display,
                true,
            );
        };
        if id != 1 {
            // Unrelated reply; keep reading until our id or the deadline.
            continue;
        }
        let Some(ok) = obj.get("ok").and_then(serde_json::Value::as_bool) else {
            return helper_unavailable(
                "malformed_reply",
                format!(
                    "helper reply from {} is missing a bool ok field",
                    socket_path.display()
                ),
                display,
                true,
            );
        };
        if !ok {
            let code = obj
                .get("code")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("helper_error")
                .to_string();
            let error = obj
                .get("error")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("helper returned ok=false");
            return HelperHealth {
                state: "degraded".into(),
                available: false,
                code,
                simulated: false,
                live_probe: true,
                detail: format!(
                    "helper health rejected at {}: {error}",
                    socket_path.display()
                ),
                socket_path: display,
                ..HelperHealth::default()
            };
        }
        let pid = obj.get("pid").and_then(serde_json::Value::as_u64);
        let helper_version = obj
            .get("version")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);
        let auth_required = obj
            .get("auth_required")
            .and_then(serde_json::Value::as_bool);
        let session = obj
            .get("session")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);
        let accessibility = obj
            .get("accessibility")
            .and_then(serde_json::Value::as_bool);
        let screen_recording = obj
            .get("screenRecording")
            .and_then(serde_json::Value::as_bool);
        let detail = format!(
            "helper health ok at {} (pid={}, version={}, session={}, accessibility={}, screenRecording={}, authRequired={})",
            socket_path.display(),
            pid.map(|value| value.to_string())
                .unwrap_or_else(|| "?".into()),
            helper_version.as_deref().unwrap_or("?"),
            session.as_deref().unwrap_or("?"),
            accessibility
                .map(|value| value.to_string())
                .unwrap_or_else(|| "?".into()),
            screen_recording
                .map(|value| value.to_string())
                .unwrap_or_else(|| "?".into()),
            auth_required
                .map(|value| value.to_string())
                .unwrap_or_else(|| "?".into()),
        );
        return HelperHealth {
            state: "ok".into(),
            available: true,
            code: "ok".into(),
            simulated: false,
            live_probe: true,
            detail,
            socket_path: display,
            pid,
            helper_version,
            auth_required,
            session,
            accessibility,
            screen_recording,
        };
    }
    helper_unavailable(
        "malformed_reply",
        format!(
            "helper sent no reply with id 1 after {MAX_HELPER_REPLY_LINES} lines at {}",
            socket_path.display()
        ),
        display,
        true,
    )
}

#[cfg(not(unix))]
pub fn probe_helper_path_with_timeout(
    socket_path: &Path,
    _token: Option<&str>,
    _timeout: Duration,
) -> HelperHealth {
    helper_unavailable(
        "unsupported",
        "helper socket probing is only implemented on Unix",
        socket_path.display().to_string(),
        false,
    )
}

#[cfg(unix)]
pub fn probe_relay_path(socket_path: &Path) -> RelayState {
    probe_relay_path_with_timeout(socket_path, DEFAULT_PROBE_TIMEOUT)
}

#[cfg(not(unix))]
pub fn probe_relay_path(socket_path: &Path) -> RelayState {
    probe_relay_path_with_timeout(socket_path, DEFAULT_PROBE_TIMEOUT)
}

#[cfg(unix)]
pub fn probe_relay_path_with_timeout(socket_path: &Path, timeout: Duration) -> RelayState {
    use std::io::BufReader;

    let display = socket_path.display().to_string();
    let deadline = Instant::now() + timeout;
    let mut stream = match connect_socket(socket_path, timeout, "relay") {
        Ok(stream) => stream,
        Err(error) => return relay_unavailable(error.code, error.detail, display, true),
    };
    if let Err(error) = send_request(&mut stream, b"{\"cmd\":\"status\"}\n", "relay", socket_path) {
        return relay_unavailable(error.code, error.detail, display, true);
    }
    let mut reader = BufReader::new(stream);
    let line = match read_reply_line(
        &mut reader,
        deadline,
        "relay",
        socket_path,
        MAX_RELAY_REPLY_BYTES,
    ) {
        Ok(Some(line)) => line,
        Ok(None) => {
            return relay_unavailable(
                "unavailable",
                format!(
                    "relay control socket closed the connection without a reply at {}",
                    socket_path.display()
                ),
                display,
                true,
            )
        }
        Err(error) => return relay_unavailable(error.code, error.detail, display, true),
    };
    let value: serde_json::Value = match serde_json::from_str(line.trim()) {
        Ok(value) => value,
        Err(error) => {
            return relay_unavailable(
                "malformed_reply",
                format!(
                    "malformed relay status reply from {}: {error}",
                    socket_path.display()
                ),
                display,
                true,
            )
        }
    };
    match parse_relay_status(&value, socket_path, &display) {
        Ok(state) => state,
        Err(error) => relay_unavailable(error.code, error.detail, display, true),
    }
}

#[cfg(not(unix))]
pub fn probe_relay_path_with_timeout(socket_path: &Path, _timeout: Duration) -> RelayState {
    relay_unavailable(
        "unsupported",
        "relay control socket probing is only implemented on Unix",
        socket_path.display().to_string(),
        false,
    )
}

fn parse_relay_status(
    value: &serde_json::Value,
    socket_path: &Path,
    display: &str,
) -> Result<RelayState, ProbeError> {
    let Some(obj) = value.as_object() else {
        return Err(ProbeError::new(
            "malformed_reply",
            format!(
                "relay status reply from {} is not a JSON object",
                socket_path.display()
            ),
        ));
    };
    let Some(ok) = obj.get("ok").and_then(serde_json::Value::as_bool) else {
        return Err(ProbeError::new(
            "malformed_reply",
            format!(
                "relay status reply from {} is missing a bool ok field",
                socket_path.display()
            ),
        ));
    };
    if !ok {
        let error = obj
            .get("error")
            .and_then(serde_json::Value::as_str)
            .or_else(|| obj.get("detail").and_then(serde_json::Value::as_str))
            .unwrap_or("unknown error");
        return Ok(RelayState {
            state: "error".into(),
            available: false,
            code: "worker_error".into(),
            simulated: false,
            live_probe: true,
            detail: format!(
                "relay worker reported error at {}: {error}",
                socket_path.display()
            ),
            socket_path: display.to_string(),
            ..RelayState::default()
        });
    }
    let Some(schema) = obj.get("schema").and_then(serde_json::Value::as_str) else {
        return Err(ProbeError::new(
            "malformed_reply",
            format!(
                "relay status reply from {} is missing schema",
                socket_path.display()
            ),
        ));
    };
    if !schema.starts_with(RELAY_STATUS_SCHEMA_PREFIX) {
        return Err(ProbeError::new(
            "malformed_reply",
            format!(
                "unexpected relay status schema '{schema}' from {}",
                socket_path.display()
            ),
        ));
    }
    let mode = obj
        .get("mode")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    let engine = obj.get("engine").and_then(serde_json::Value::as_object);
    let safety = engine
        .and_then(|engine| engine.get("safety"))
        .and_then(serde_json::Value::as_object)
        .map(parse_safety);
    let force_lock = engine
        .and_then(|engine| engine.get("force_lock"))
        .and_then(serde_json::Value::as_object)
        .map(parse_force_lock);
    let counters = engine
        .and_then(|engine| engine.get("counters"))
        .and_then(serde_json::Value::as_object)
        .map(parse_counters);
    let bridge = obj
        .get("bridge")
        .and_then(serde_json::Value::as_object)
        .map(parse_bridge);
    let taps = obj
        .get("taps")
        .and_then(serde_json::Value::as_object)
        .map(parse_taps);
    let reply_detail = obj.get("detail").and_then(serde_json::Value::as_str);
    let state = if mode.as_deref() == Some("run") {
        "running"
    } else {
        "configured"
    };
    let detail = summarize_relay(
        socket_path,
        mode.as_deref(),
        reply_detail,
        safety.as_ref(),
        bridge.as_ref(),
        taps.as_ref(),
        counters.as_ref(),
    );
    Ok(RelayState {
        state: state.into(),
        available: true,
        code: "ok".into(),
        simulated: false,
        live_probe: true,
        detail,
        socket_path: display.to_string(),
        mode,
        schema_version: Some(schema.to_string()),
        safety,
        bridge,
        taps,
        counters,
        force_lock,
    })
}

fn summarize_relay(
    socket_path: &Path,
    mode: Option<&str>,
    reply_detail: Option<&str>,
    safety: Option<&RelaySafety>,
    bridge: Option<&RelayBridge>,
    taps: Option<&RelayTaps>,
    counters: Option<&RelayCounters>,
) -> String {
    let mut parts = vec![format!(
        "relay worker {} at {}",
        mode.unwrap_or("unknown"),
        socket_path.display()
    )];
    if let Some(detail) = reply_detail.filter(|value| !value.is_empty()) {
        parts.push(format!("detail={detail}"));
    }
    if let Some(safety) = safety {
        parts.push(format!(
            "safety(enabled={}, failClosed={}, requireConfirmation={}, highRisk={}, confirmationPending={}, last={})",
            safety.enabled,
            safety.fail_closed,
            safety.require_confirmation,
            safety.high_risk,
            safety.confirmation_pending,
            safety.last.as_deref().unwrap_or("?")
        ));
    }
    if let Some(bridge) = bridge {
        parts.push(format!(
            "bridge(kind={}, ready={}, connected={}, detail={})",
            bridge.kind, bridge.ready, bridge.connected, bridge.detail
        ));
    }
    if let Some(taps) = taps {
        parts.push(format!(
            "taps(complete={}, prereqsReady={}, rebuilds={}, disabled={})",
            taps.complete, taps.prereqs_ready, taps.rebuilds, taps.disabled_count
        ));
    }
    if let Some(counters) = counters {
        parts.push(format!(
            "counters(events={}, relayed={}, passed={}, consumed={}, safetyDenials={}, bridgeFailures={})",
            counters.events,
            counters.relayed,
            counters.passed,
            counters.consumed,
            counters.safety_denials,
            counters.bridge_failures
        ));
    }
    parts.join(" · ")
}

fn bool_or(obj: &serde_json::Map<String, serde_json::Value>, key: &str, default: bool) -> bool {
    obj.get(key)
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(default)
}

fn u64_or(obj: &serde_json::Map<String, serde_json::Value>, key: &str, default: u64) -> u64 {
    obj.get(key)
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(default)
}

fn i64_or(obj: &serde_json::Map<String, serde_json::Value>, key: &str, default: i64) -> i64 {
    obj.get(key)
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(default)
}

fn string_or(obj: &serde_json::Map<String, serde_json::Value>, key: &str) -> String {
    obj.get(key)
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn parse_safety(obj: &serde_json::Map<String, serde_json::Value>) -> RelaySafety {
    RelaySafety {
        enabled: bool_or(obj, "enabled", false),
        fail_closed: bool_or(obj, "fail_closed", false),
        require_confirmation: bool_or(obj, "require_confirmation", false),
        high_risk: bool_or(obj, "high_risk", false),
        confirmation_pending: bool_or(obj, "confirmation_pending", false),
        confirmation_remaining_ms: u64_or(obj, "confirmation_remaining_ms", 0),
        last: obj
            .get("last")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned),
    }
}

fn parse_force_lock(obj: &serde_json::Map<String, serde_json::Value>) -> RelayForceLock {
    RelayForceLock {
        state: string_or(obj, "state"),
        reason: string_or(obj, "reason"),
    }
}

fn parse_bridge(obj: &serde_json::Map<String, serde_json::Value>) -> RelayBridge {
    RelayBridge {
        kind: string_or(obj, "kind"),
        ready: bool_or(obj, "ready", false),
        connected: bool_or(obj, "connected", false),
        kbd_ready: bool_or(obj, "kbd_ready", false),
        pointing_ready: bool_or(obj, "pointing_ready", false),
        driver_activated: bool_or(obj, "driver_activated", false),
        driver_connected: bool_or(obj, "driver_connected", false),
        version_mismatch: bool_or(obj, "version_mismatch", false),
        bridge_pid: i64_or(obj, "bridge_pid", 0),
        reports_sent: u64_or(obj, "reports_sent", 0),
        reports_failed: u64_or(obj, "reports_failed", 0),
        detail: string_or(obj, "detail"),
    }
}

fn parse_taps(obj: &serde_json::Map<String, serde_json::Value>) -> RelayTaps {
    RelayTaps {
        created_mask: u64_or(obj, "created_mask", 0),
        complete: bool_or(obj, "complete", false),
        prereqs_ready: bool_or(obj, "prereqs_ready", false),
        rebuilds: i64_or(obj, "rebuilds", 0),
        disabled_count: u64_or(obj, "disabled_count", 0),
    }
}

fn parse_counters(obj: &serde_json::Map<String, serde_json::Value>) -> RelayCounters {
    RelayCounters {
        events: u64_or(obj, "events", 0),
        relayed: u64_or(obj, "relayed", 0),
        passed: u64_or(obj, "passed", 0),
        consumed: u64_or(obj, "consumed", 0),
        relay_reports: u64_or(obj, "relay_reports", 0),
        relay_kbd: u64_or(obj, "relay_kbd", 0),
        relay_pointing: u64_or(obj, "relay_pointing", 0),
        relay_scroll: u64_or(obj, "relay_scroll", 0),
        resets: u64_or(obj, "resets", 0),
        resets_overflow: u64_or(obj, "resets_overflow", 0),
        resets_takeover: u64_or(obj, "resets_takeover", 0),
        resets_offline: u64_or(obj, "resets_offline", 0),
        resets_recovery: u64_or(obj, "resets_recovery", 0),
        resets_exit: u64_or(obj, "resets_exit", 0),
        watchdog_mouse_releases: u64_or(obj, "watchdog_mouse_releases", 0),
        watchdog_kbd_releases: u64_or(obj, "watchdog_kbd_releases", 0),
        f42_stamps: u64_or(obj, "f42_stamps", 0),
        f42_strips: u64_or(obj, "f42_strips", 0),
        force_locks: u64_or(obj, "force_locks", 0),
        force_lock_denials: u64_or(obj, "force_lock_denials", 0),
        safety_denials: u64_or(obj, "safety_denials", 0),
        sender_rejections: u64_or(obj, "sender_rejections", 0),
        shape_rejections: u64_or(obj, "shape_rejections", 0),
        ime_bypass: u64_or(obj, "ime_bypass", 0),
        sysdef_passthrough: u64_or(obj, "sysdef_passthrough", 0),
        tap_retired: u64_or(obj, "tap_retired", 0),
        warp_fallbacks: u64_or(obj, "warp_fallbacks", 0),
        cursor_steps: u64_or(obj, "cursor_steps", 0),
        moves_coalesced: u64_or(obj, "moves_coalesced", 0),
        evicted_moves: u64_or(obj, "evicted_moves", 0),
        dropped_moves: u64_or(obj, "dropped_moves", 0),
        scroll_deferred: u64_or(obj, "scroll_deferred", 0),
        bridge_failures: u64_or(obj, "bridge_failures", 0),
        helper_noop: u64_or(obj, "helper_noop", 0),
    }
}

#[cfg(unix)]
use std::time::Instant;

#[cfg(unix)]
struct ProbeError {
    code: &'static str,
    detail: String,
}

#[cfg(unix)]
impl ProbeError {
    fn new(code: &'static str, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
        }
    }
}

#[cfg(unix)]
fn is_timeout(error: &std::io::Error) -> bool {
    matches!(
        error.kind(),
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
    )
}

#[cfg(unix)]
fn timeout_error(label: &str, path: &Path) -> ProbeError {
    ProbeError::new(
        "timeout",
        format!(
            "{label} probe timed out waiting for a reply from {}",
            path.display()
        ),
    )
}

#[cfg(unix)]
fn validate_socket(path: &Path, label: &str) -> Result<(), ProbeError> {
    use std::io::ErrorKind;
    use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};

    let meta = std::fs::symlink_metadata(path).map_err(|error| match error.kind() {
        ErrorKind::NotFound => ProbeError::new(
            "unavailable",
            format!("{label} socket not found at {}", path.display()),
        ),
        ErrorKind::PermissionDenied => ProbeError::new(
            "insecure_socket",
            format!(
                "{label} socket at {} is not accessible: {error}",
                path.display()
            ),
        ),
        _ => ProbeError::new(
            "unavailable",
            format!(
                "cannot inspect {label} socket at {}: {error}",
                path.display()
            ),
        ),
    })?;
    if meta.file_type().is_symlink() || !meta.file_type().is_socket() {
        return Err(ProbeError::new(
            "invalid_socket",
            format!("{label} path {} is not a real Unix socket", path.display()),
        ));
    }
    let mode = meta.permissions().mode() & 0o777;
    if mode & 0o077 != 0 {
        return Err(ProbeError::new(
            "insecure_socket",
            format!(
                "{label} socket {} has permissions {mode:o}, expected owner-only (0600 or stricter)",
                path.display()
            ),
        ));
    }
    let uid = current_uid();
    if meta.uid() != uid {
        return Err(ProbeError::new(
            "insecure_socket",
            format!(
                "{label} socket {} is owned by uid {}, expected {uid}",
                path.display(),
                meta.uid()
            ),
        ));
    }
    Ok(())
}

#[cfg(unix)]
fn connect_socket(
    path: &Path,
    timeout: Duration,
    label: &str,
) -> Result<std::os::unix::net::UnixStream, ProbeError> {
    use std::io::ErrorKind;
    use std::os::unix::net::UnixStream;

    validate_socket(path, label)?;
    let stream = UnixStream::connect(path).map_err(|error| {
        let code = match error.kind() {
            ErrorKind::PermissionDenied => "insecure_socket",
            _ => "unavailable",
        };
        ProbeError::new(
            code,
            format!("{label} socket unavailable at {}: {error}", path.display()),
        )
    })?;
    stream
        .set_read_timeout(Some(timeout))
        .and_then(|_| stream.set_write_timeout(Some(timeout)))
        .map_err(|error| {
            ProbeError::new(
                "unavailable",
                format!(
                    "cannot set timeout on {label} socket {}: {error}",
                    path.display()
                ),
            )
        })?;
    Ok(stream)
}

#[cfg(unix)]
fn send_request(
    stream: &mut std::os::unix::net::UnixStream,
    bytes: &[u8],
    label: &str,
    path: &Path,
) -> Result<(), ProbeError> {
    use std::io::Write;

    stream
        .write_all(bytes)
        .and_then(|_| stream.flush())
        .map_err(|error| {
            if is_timeout(&error) {
                timeout_error(label, path)
            } else {
                ProbeError::new(
                    "unavailable",
                    format!("{label} write failed at {}: {error}", path.display()),
                )
            }
        })
}

#[cfg(unix)]
fn read_reply_line(
    reader: &mut std::io::BufReader<std::os::unix::net::UnixStream>,
    deadline: Instant,
    label: &str,
    path: &Path,
    max_bytes: usize,
) -> Result<Option<String>, ProbeError> {
    use std::io::{BufRead, ErrorKind};

    let mut out: Vec<u8> = Vec::new();
    loop {
        // Only touch the socket timeout when new bytes must be read. macOS
        // returns EINVAL for SO_RCVTIMEO once the peer has closed, even though
        // already-received buffered lines / EOF are still readable; the initial
        // timeout set on connect remains in effect, so tolerate that case.
        if reader.buffer().is_empty() {
            let remaining = match deadline.checked_duration_since(Instant::now()) {
                Some(remaining) if !remaining.is_zero() => remaining,
                _ => return Err(timeout_error(label, path)),
            };
            if let Err(error) = reader.get_ref().set_read_timeout(Some(remaining)) {
                if error.kind() != ErrorKind::InvalidInput {
                    return Err(ProbeError::new(
                        "unavailable",
                        format!(
                            "cannot set read timeout on {label} socket {}: {error}",
                            path.display()
                        ),
                    ));
                }
            }
        }
        let buf = match reader.fill_buf() {
            Ok(buf) => buf,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) if is_timeout(&error) => return Err(timeout_error(label, path)),
            Err(error) => {
                return Err(ProbeError::new(
                    "unavailable",
                    format!("{label} read failed at {}: {error}", path.display()),
                ))
            }
        };
        if buf.is_empty() {
            if out.is_empty() {
                return Ok(None);
            }
            break;
        }
        if let Some(pos) = buf.iter().position(|byte| *byte == b'\n') {
            if out.len() + pos > max_bytes {
                return Err(ProbeError::new(
                    "malformed_reply",
                    format!(
                        "{label} reply from {} exceeds {max_bytes} bytes",
                        path.display()
                    ),
                ));
            }
            out.extend_from_slice(&buf[..pos]);
            reader.consume(pos + 1);
            break;
        }
        if out.len() + buf.len() > max_bytes {
            return Err(ProbeError::new(
                "malformed_reply",
                format!(
                    "{label} reply from {} exceeds {max_bytes} bytes",
                    path.display()
                ),
            ));
        }
        out.extend_from_slice(buf);
        let consumed = buf.len();
        reader.consume(consumed);
    }
    let text = String::from_utf8(out).map_err(|_| {
        ProbeError::new(
            "malformed_reply",
            format!("{label} reply from {} is not valid UTF-8", path.display()),
        )
    })?;
    Ok(Some(text.trim_end_matches('\r').to_string()))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::Duration;

    static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

    struct TempSocket {
        dir: PathBuf,
        path: PathBuf,
    }

    impl TempSocket {
        fn new(label: &str) -> Self {
            let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
            let name = format!("gd-desktop-{label}-{}-{id}", std::process::id());
            let base = std::env::temp_dir();
            let candidate = base.join(&name);
            let dir = if candidate.to_string_lossy().len() < 70 {
                candidate
            } else {
                PathBuf::from("/tmp").join(name)
            };
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("create temp dir");
            let path = dir.join("s.sock");
            Self { dir, path }
        }
    }

    impl Drop for TempSocket {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn bind_socket(socket: &TempSocket) -> UnixListener {
        let listener = UnixListener::bind(&socket.path).expect("bind temp socket");
        std::fs::set_permissions(&socket.path, std::fs::Permissions::from_mode(0o600))
            .expect("chmod temp socket");
        listener
    }

    /// Accept one connection, record the request line, then run `respond`.
    fn serve_one(
        listener: UnixListener,
        respond: impl FnOnce(&mut std::os::unix::net::UnixStream) + Send + 'static,
    ) -> (thread::JoinHandle<()>, Arc<Mutex<Vec<String>>>) {
        let recorded = Arc::new(Mutex::new(Vec::new()));
        let recorded_clone = recorded.clone();
        let handle = thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept");
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut line = String::new();
            let _ = reader.read_line(&mut line);
            recorded_clone.lock().expect("lock").push(line);
            let mut stream = stream;
            respond(&mut stream);
        });
        (handle, recorded)
    }

    fn write_line(stream: &mut std::os::unix::net::UnixStream, line: &str) {
        let _ = stream.write_all(line.as_bytes());
        let _ = stream.write_all(b"\n");
        let _ = stream.flush();
    }

    const RELAY_OK: &str = r#"{"schema":"goldendive.input-relay.status.v1","ok":true,"mode":"run","dry_run":false,"simulate":false,"preflight":{"listen":true,"post":true,"screen_recording":true,"ax_trusted":true},"bridge":{"kind":"vhid","ready":true,"connected":true,"kbd_ready":true,"pointing_ready":false,"driver_activated":true,"driver_connected":true,"version_mismatch":false,"bridge_pid":99,"reports_sent":12,"reports_failed":1,"detail":"ok"},"taps":{"created_mask":31,"complete":true,"prereqs_ready":true,"rebuilds":2,"disabled_count":0},"engine":{"backend_ready":true,"force_lock":{"state":"unlocked","reason":"none"},"safety":{"enabled":true,"fail_closed":true,"require_confirmation":true,"high_risk":false,"confirmation_pending":false,"confirmation_remaining_ms":0,"last":"allow"},"counters":{"events":10,"relayed":4,"passed":5,"consumed":4,"safety_denials":2,"bridge_failures":1}},"audit":{"enabled":true,"path":"/tmp/a.jsonl","lines":3,"dropped":0},"control":{"socket":"/tmp/x.sock"},"detail":"running"}"#;

    #[test]
    fn helper_probe_reports_live_health_and_sends_auth_token() {
        let socket = TempSocket::new("helper-ok");
        let listener = bind_socket(&socket);
        let (server, recorded) = serve_one(listener, |stream| {
            write_line(
                stream,
                r#"{"id":1,"ok":true,"pid":4242,"version":"0.1.0","accessibility":true,"screenRecording":false,"auth_required":true,"session":"active"}"#,
            );
        });
        let health = probe_helper_path_with_timeout(
            &socket.path,
            Some("secret-token"),
            Duration::from_millis(500),
        );
        server.join().expect("server join");

        assert_eq!(health.state, "ok");
        assert!(health.available);
        assert_eq!(health.code, "ok");
        assert!(!health.simulated);
        assert!(health.live_probe);
        assert_eq!(health.pid, Some(4242));
        assert_eq!(health.helper_version.as_deref(), Some("0.1.0"));
        assert_eq!(health.auth_required, Some(true));
        assert_eq!(health.session.as_deref(), Some("active"));
        assert_eq!(health.accessibility, Some(true));
        assert_eq!(health.screen_recording, Some(false));
        assert!(health.detail.contains("pid=4242"));
        assert_eq!(health.socket_path, socket.path.display().to_string());

        let request = recorded.lock().expect("lock")[0].clone();
        let value: serde_json::Value = serde_json::from_str(request.trim()).expect("request json");
        assert_eq!(value["id"], 1);
        assert_eq!(value["op"], "health");
        assert_eq!(value["auth"], "secret-token");
    }

    #[test]
    fn helper_probe_omits_auth_when_no_token() {
        let socket = TempSocket::new("helper-noauth");
        let listener = bind_socket(&socket);
        let (server, recorded) = serve_one(listener, |stream| {
            write_line(stream, r#"{"id":1,"ok":true,"pid":7,"version":"0.1.0"}"#);
        });
        let health = probe_helper_path_with_timeout(&socket.path, None, Duration::from_millis(500));
        server.join().expect("server join");
        assert!(health.available);
        let request = recorded.lock().expect("lock")[0].clone();
        let value: serde_json::Value = serde_json::from_str(request.trim()).expect("request json");
        assert!(value.get("auth").is_none());
    }

    #[test]
    fn helper_probe_skips_unrelated_reply_id() {
        let socket = TempSocket::new("helper-id");
        let listener = bind_socket(&socket);
        let (server, _) = serve_one(listener, |stream| {
            write_line(stream, r#"{"id":99,"ok":true,"pid":1}"#);
            write_line(stream, r#"{"id":1,"ok":true,"pid":1234,"version":"0.1.0"}"#);
        });
        let health = probe_helper_path_with_timeout(&socket.path, None, Duration::from_millis(500));
        server.join().expect("server join");
        assert!(health.available, "health={health:?}");
        assert_eq!(health.pid, Some(1234));
    }

    #[test]
    fn helper_probe_reports_degraded_auth_failure() {
        let socket = TempSocket::new("helper-authfail");
        let listener = bind_socket(&socket);
        let (server, _) = serve_one(listener, |stream| {
            write_line(
                stream,
                r#"{"id":1,"ok":false,"code":"auth_failed","error":"auth_failed: missing or invalid auth token"}"#,
            );
        });
        let health =
            probe_helper_path_with_timeout(&socket.path, Some("wrong"), Duration::from_millis(500));
        server.join().expect("server join");
        assert_eq!(health.state, "degraded");
        assert!(!health.available);
        assert_eq!(health.code, "auth_failed");
        assert!(!health.simulated);
        assert!(health.live_probe);
        assert!(health.detail.contains("auth_failed"));
        assert!(!health.detail.contains("wrong"));
    }

    #[test]
    fn helper_probe_missing_socket_is_unavailable() {
        let socket = TempSocket::new("helper-missing");
        let health = probe_helper_path_with_timeout(&socket.path, None, Duration::from_millis(200));
        assert_eq!(health.state, "unavailable");
        assert!(!health.available);
        assert_eq!(health.code, "unavailable");
        assert!(!health.simulated);
        assert!(health.live_probe);
        assert!(health.detail.contains("not found"));
    }

    #[test]
    fn helper_probe_refused_socket_is_unavailable() {
        let socket = TempSocket::new("helper-refused");
        let listener = bind_socket(&socket);
        drop(listener);
        let health = probe_helper_path_with_timeout(&socket.path, None, Duration::from_millis(200));
        assert_eq!(health.state, "unavailable");
        assert!(!health.available);
        assert_eq!(health.code, "unavailable");
    }

    #[test]
    fn helper_probe_rejects_non_owner_only_socket() {
        let socket = TempSocket::new("helper-perms");
        let listener = bind_socket(&socket);
        std::fs::set_permissions(&socket.path, std::fs::Permissions::from_mode(0o666))
            .expect("chmod temp socket");
        let health = probe_helper_path_with_timeout(&socket.path, None, Duration::from_millis(200));
        drop(listener);
        assert_eq!(health.state, "unavailable");
        assert_eq!(health.code, "insecure_socket");
        assert!(!health.available);
    }

    #[test]
    fn helper_probe_malformed_reply() {
        let socket = TempSocket::new("helper-malformed");
        let listener = bind_socket(&socket);
        let (server, _) = serve_one(listener, |stream| write_line(stream, "not json"));
        let health = probe_helper_path_with_timeout(&socket.path, None, Duration::from_millis(500));
        server.join().expect("server join");
        assert_eq!(health.state, "unavailable");
        assert_eq!(health.code, "malformed_reply");
        assert!(!health.available);
    }

    #[test]
    fn helper_probe_times_out() {
        let socket = TempSocket::new("helper-timeout");
        let listener = bind_socket(&socket);
        let (server, _) = serve_one(listener, |_stream| {
            thread::sleep(Duration::from_millis(300));
        });
        let health = probe_helper_path_with_timeout(&socket.path, None, Duration::from_millis(80));
        server.join().expect("server join");
        assert_eq!(health.state, "unavailable");
        assert_eq!(health.code, "timeout");
        assert!(!health.available);
        assert!(health.live_probe);
    }

    #[test]
    fn relay_probe_parses_live_status() {
        let socket = TempSocket::new("relay-ok");
        let listener = bind_socket(&socket);
        let (server, recorded) = serve_one(listener, |stream| write_line(stream, RELAY_OK));
        let state = probe_relay_path_with_timeout(&socket.path, Duration::from_millis(500));
        server.join().expect("server join");

        assert_eq!(state.state, "running");
        assert!(state.available);
        assert_eq!(state.code, "ok");
        assert!(!state.simulated);
        assert!(state.live_probe);
        assert_eq!(state.mode.as_deref(), Some("run"));
        assert_eq!(
            state.schema_version.as_deref(),
            Some("goldendive.input-relay.status.v1")
        );
        let safety = state.safety.as_ref().expect("safety parsed");
        assert!(safety.enabled);
        assert!(safety.fail_closed);
        assert!(safety.require_confirmation);
        assert!(!safety.high_risk);
        assert!(!safety.confirmation_pending);
        assert_eq!(safety.last.as_deref(), Some("allow"));
        let bridge = state.bridge.as_ref().expect("bridge parsed");
        assert_eq!(bridge.kind, "vhid");
        assert!(bridge.ready);
        assert_eq!(bridge.bridge_pid, 99);
        assert_eq!(bridge.reports_sent, 12);
        let taps = state.taps.as_ref().expect("taps parsed");
        assert_eq!(taps.created_mask, 31);
        assert!(taps.complete);
        assert_eq!(taps.rebuilds, 2);
        let counters = state.counters.as_ref().expect("counters parsed");
        assert_eq!(counters.events, 10);
        assert_eq!(counters.relayed, 4);
        assert_eq!(counters.safety_denials, 2);
        assert_eq!(counters.bridge_failures, 1);
        let force_lock = state.force_lock.as_ref().expect("force lock parsed");
        assert_eq!(force_lock.state, "unlocked");
        assert!(state.detail.contains("safety("));
        assert!(state.detail.contains("bridge("));
        assert!(state.detail.contains("taps("));
        assert!(state.detail.contains("counters("));

        let request = recorded.lock().expect("lock")[0].clone();
        let value: serde_json::Value = serde_json::from_str(request.trim()).expect("request json");
        assert_eq!(value["cmd"], "status");
    }

    #[test]
    fn relay_probe_missing_or_refused_socket_is_unavailable() {
        let missing = TempSocket::new("relay-missing");
        let state = probe_relay_path_with_timeout(&missing.path, Duration::from_millis(200));
        assert_eq!(state.state, "unavailable");
        assert_eq!(state.code, "unavailable");
        assert!(!state.available);
        assert!(!state.simulated);
        assert!(state.live_probe);

        let refused = TempSocket::new("relay-refused");
        let listener = bind_socket(&refused);
        drop(listener);
        let state = probe_relay_path_with_timeout(&refused.path, Duration::from_millis(200));
        assert_eq!(state.state, "unavailable");
        assert_eq!(state.code, "unavailable");
        assert!(!state.available);
    }

    #[test]
    fn relay_probe_worker_error_reply_is_structured_error() {
        let socket = TempSocket::new("relay-error");
        let listener = bind_socket(&socket);
        let (server, _) = serve_one(listener, |stream| {
            write_line(
                stream,
                r#"{"schema":"goldendive.input-relay.status.v1","ok":false,"error":"bridge_open_or_auth_failed"}"#,
            );
        });
        let state = probe_relay_path_with_timeout(&socket.path, Duration::from_millis(500));
        server.join().expect("server join");
        assert_eq!(state.state, "error");
        assert_eq!(state.code, "worker_error");
        assert!(!state.available);
        assert!(state.detail.contains("bridge_open_or_auth_failed"));
    }

    #[test]
    fn relay_probe_malformed_replies() {
        for reply in [
            "not json",
            r#"{"ok":true}"#,
            r#"{"schema":"other.v9","ok":true,"mode":"run"}"#,
        ] {
            let socket = TempSocket::new("relay-malformed");
            let listener = bind_socket(&socket);
            let reply = reply.to_string();
            let reply_for_server = reply.clone();
            let (server, _) = serve_one(listener, move |stream| {
                write_line(stream, &reply_for_server)
            });
            let state = probe_relay_path_with_timeout(&socket.path, Duration::from_millis(500));
            server.join().expect("server join");
            assert_eq!(state.state, "unavailable");
            assert_eq!(state.code, "malformed_reply", "reply={reply}");
            assert!(!state.available);
        }
    }

    #[test]
    fn relay_probe_times_out() {
        let socket = TempSocket::new("relay-timeout");
        let listener = bind_socket(&socket);
        let (server, _) = serve_one(listener, |_stream| {
            thread::sleep(Duration::from_millis(300));
        });
        let state = probe_relay_path_with_timeout(&socket.path, Duration::from_millis(80));
        server.join().expect("server join");
        assert_eq!(state.state, "unavailable");
        assert_eq!(state.code, "timeout");
        assert!(!state.available);
        assert!(state.live_probe);
    }

    #[test]
    fn helper_socket_path_resolution_prefers_env_override() {
        let home = Path::new("/Users/alice");
        assert_eq!(
            helper_socket_path_for(Some(home), None),
            Some(PathBuf::from(
                "/Users/alice/.local/state/goldendive/native.sock"
            ))
        );
        assert_eq!(
            helper_socket_path_for(Some(home), Some("/tmp/custom.sock")),
            Some(PathBuf::from("/tmp/custom.sock"))
        );
        assert_eq!(helper_socket_path_for(None, None), None);
    }

    #[test]
    fn relay_socket_path_resolution_matches_per_user_conventions() {
        let home = Path::new("/Users/alice");
        assert_eq!(
            relay_socket_path_for(None, Some("/var/folders/x/T/"), 501, None),
            Some(PathBuf::from(
                "/var/folders/x/T/goldendive-input-relay-501.sock"
            ))
        );
        assert_eq!(
            relay_socket_path_for(Some(home), Some("/tmp"), 501, Some("/tmp/custom.sock")),
            Some(PathBuf::from("/tmp/custom.sock"))
        );
        // Relative env overrides are ignored, matching gd_control_path_default.
        assert_eq!(
            relay_socket_path_for(Some(home), None, 501, Some("relative.sock")),
            Some(PathBuf::from("/tmp/goldendive-input-relay-501.sock"))
        );
        // Overlong TMPDIR falls back to Application Support.
        let long_tmp = format!("/{}", "x".repeat(100));
        assert_eq!(
            relay_socket_path_for(Some(home), Some(&long_tmp), 501, None),
            Some(PathBuf::from(
                "/Users/alice/Library/Application Support/Goldendive/relay-501.sock"
            ))
        );
    }
}
