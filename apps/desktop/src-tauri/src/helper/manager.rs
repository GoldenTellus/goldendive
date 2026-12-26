//! Helper process manager: preflight, start with readiness wait, status with
//! single-instance/external detection, and bounded graceful stop.

mod lifecycle;
mod ops;
mod preflight;
mod views;

use self::preflight::permission_flag;
pub use self::preflight::{preflight_binary, preflight_parts};

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::helper::auth::{generate_token, redact_token, SharedHelperAuth};
use crate::helper::process::{
    CapturedOutput, ChildProcess, ProcessSpawner, ProcessStatus, SpawnSpec, StdProcessSpawner,
};
use crate::helper::socket::{
    inspect_existing_socket, prepare_socket_dir, remove_socket_if_owned, resolve_socket_path,
    shutdown_helper, ExistingSocket, SocketIdentity,
};
use crate::permissions;
use crate::probe::{self, HelperHealth};

pub const HELPER_BINARY_ENV: &str = "GOLDENDIVE_HELPER_BIN";
/// Executable names accepted for the native helper bundled beside the Tauri app.
pub const BUNDLED_HELPER_BINARY_NAMES: &[&str] = &["goldendive-helper", "GoldendiveHelper"];
pub const HELPER_TCC_NOTE: &str = "The helper is spawned from the app bundle's bundled goldendive-helper sidecar when present (otherwise this app's own executable). Ad-hoc/unsigned rebuilds give each executable its own cdhash identity, so macOS may require separate or re-granted Accessibility, Screen Recording, Input Monitoring and Microphone permissions for the app and/or helper; verify in System Settings. This shell never runs tccutil, prompts for permissions, or modifies TCC.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelperTimeouts {
    pub start: Duration,
    pub poll: Duration,
    pub probe: Duration,
    pub shutdown_request: Duration,
    pub shutdown_grace: Duration,
    pub term_grace: Duration,
    pub kill_grace: Duration,
}

impl Default for HelperTimeouts {
    fn default() -> Self {
        Self {
            start: Duration::from_secs(5),
            poll: Duration::from_millis(25),
            probe: Duration::from_millis(250),
            shutdown_request: Duration::from_millis(500),
            shutdown_grace: Duration::from_secs(2),
            term_grace: Duration::from_secs(1),
            kill_grace: Duration::from_millis(500),
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HelperPreflight {
    pub binary_path: String,
    pub binary_exists: bool,
    pub binary_executable: bool,
    pub tcc_probed: bool,
    pub tcc_note: String,
    pub accessibility: Option<bool>,
    pub screen_recording: Option<bool>,
    pub input_monitoring: Option<bool>,
    pub issues: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HelperLifecycleStatus {
    /// running | external | auth_required | degraded | unavailable | stopped | error
    pub state: String,
    pub ok: bool,
    /// Stable outcome code: started, stopped, ok, already_running, external,
    /// auth_failed, helper_start_timeout, spawn_failed, preflight_failed, ...
    pub code: String,
    pub detail: String,
    pub simulated: bool,
    pub live_probe: bool,
    pub owned_by_app: bool,
    pub running: bool,
    pub socket_path: String,
    pub pid: Option<u32>,
    pub started_at_ms: Option<u64>,
    pub token_in_memory: bool,
    pub auth_required: Option<bool>,
    pub helper_version: Option<String>,
    pub health: HelperHealth,
    pub preflight: HelperPreflight,
    pub output_tail: Option<String>,
    pub last_error: Option<String>,
}

struct OwnedHelper {
    child: Box<dyn ChildProcess>,
    token: String,
    socket_path: PathBuf,
    socket_identity: Option<SocketIdentity>,
    started_at_ms: u64,
}

#[derive(Default)]
struct ManagerState {
    owned: Option<OwnedHelper>,
    starting: bool,
    last_error: Option<String>,
}

struct OwnedSnapshot {
    token: String,
    socket_path: PathBuf,
    pid: u32,
    started_at_ms: u64,
    output: CapturedOutput,
}

pub struct HelperManager {
    spawner: Arc<dyn ProcessSpawner>,
    auth: SharedHelperAuth,
    timeouts: HelperTimeouts,
    binary_override: Option<PathBuf>,
    default_socket: Option<PathBuf>,
    state: Mutex<ManagerState>,
    op_lock: Mutex<()>,
}

impl HelperManager {
    pub fn from_environment() -> Self {
        Self::new(
            Arc::new(StdProcessSpawner),
            None,
            None,
            SharedHelperAuth::new(),
            HelperTimeouts::default(),
        )
    }

    pub fn new(
        spawner: Arc<dyn ProcessSpawner>,
        binary_override: Option<PathBuf>,
        default_socket: Option<PathBuf>,
        auth: SharedHelperAuth,
        timeouts: HelperTimeouts,
    ) -> Self {
        Self {
            spawner,
            auth,
            timeouts,
            binary_override,
            default_socket,
            state: Mutex::new(ManagerState::default()),
            op_lock: Mutex::new(()),
        }
    }

    pub fn shared_auth(&self) -> SharedHelperAuth {
        self.auth.clone()
    }

    pub fn token_for_socket(&self, socket_path: &Path) -> Option<String> {
        let state = self.state.lock().ok()?;
        let owned = state.owned.as_ref()?;
        (owned.socket_path == socket_path).then(|| owned.token.clone())
    }

    fn lock_state(&self) -> MutexGuard<'_, ManagerState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn lock_op(&self) -> MutexGuard<'_, ()> {
        self.op_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn resolve_binary(&self) -> Result<PathBuf, String> {
        let env_value = std::env::var(HELPER_BINARY_ENV).ok();
        let current_exe = std::env::current_exe().ok();
        resolve_helper_binary(
            self.binary_override.as_deref(),
            env_value.as_deref(),
            current_exe.as_deref(),
        )
    }

    fn resolve_socket(&self, explicit: Option<&str>) -> Result<PathBuf, (&'static str, String)> {
        if explicit.is_some_and(|value| !value.trim().is_empty()) {
            return resolve_socket_path(explicit, None, None);
        }
        if let Some(default) = &self.default_socket {
            return Ok(default.clone());
        }
        let env_override = std::env::var(probe::HELPER_SOCKET_ENV).ok();
        let home = std::env::var_os("HOME").map(PathBuf::from);
        resolve_socket_path(None, env_override.as_deref(), home.as_deref())
    }

    fn preflight(&self) -> HelperPreflight {
        let tcc = permissions::permission_snapshot();
        match self.resolve_binary() {
            Ok(path) => preflight_binary(&path, Some(&tcc)),
            Err(error) => HelperPreflight {
                binary_path: String::new(),
                binary_exists: false,
                binary_executable: false,
                tcc_probed: tcc.probed,
                tcc_note: HELPER_TCC_NOTE.to_string(),
                accessibility: permission_flag(&tcc, "accessibility"),
                screen_recording: permission_flag(&tcc, "screenRecording"),
                input_monitoring: permission_flag(&tcc, "inputMonitoring"),
                issues: vec![error],
            },
        }
    }
}

/// Resolve the helper executable in priority order:
/// explicit constructor override, `GOLDENDIVE_HELPER_BIN`, a bundled sidecar
/// beside the current executable (`goldendive-helper` or `GoldendiveHelper`),
/// then the current executable itself for single-binary deployments.
pub(crate) fn resolve_helper_binary(
    binary_override: Option<&Path>,
    env_value: Option<&str>,
    current_exe: Option<&Path>,
) -> Result<PathBuf, String> {
    if let Some(path) = binary_override {
        return Ok(path.to_path_buf());
    }
    if let Some(raw) = env_value {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return Ok(PathBuf::from(trimmed));
        }
    }
    let current = current_exe.ok_or_else(|| "current executable unavailable".to_string())?;
    if let Some(parent) = current.parent() {
        for name in BUNDLED_HELPER_BINARY_NAMES {
            let candidate = parent.join(name);
            if is_executable_regular_file(&candidate) {
                return Ok(candidate);
            }
        }
    }
    Ok(current.to_path_buf())
}

fn is_executable_regular_file(path: &Path) -> bool {
    let Ok(metadata) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if !metadata.file_type().is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}
