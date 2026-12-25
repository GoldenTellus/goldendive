//! Binary/TCC preflight builders and bounded process/output helpers.

use std::path::Path;
use std::time::{Duration, Instant};

use crate::helper::auth::redact_token;
use crate::helper::process::{CapturedOutput, ChildProcess, ProcessStatus};
use crate::permissions::{PermissionStateValue, PermissionStatus};

use super::{HelperPreflight, HelperTimeouts, HELPER_TCC_NOTE};

const MAX_OUTPUT_TAIL_CHARS: usize = 512;

pub fn preflight_binary(path: &Path, tcc: Option<&PermissionStatus>) -> HelperPreflight {
    let meta = std::fs::metadata(path).ok();
    let exists = meta.is_some();
    let is_file = meta.as_ref().is_some_and(|meta| meta.is_file());
    #[cfg(unix)]
    let executable = meta.as_ref().is_some_and(|meta| {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && (meta.permissions().mode() & 0o111 != 0)
    });
    #[cfg(not(unix))]
    let executable = is_file;
    preflight_parts(path, exists && is_file, executable, tcc)
}

pub fn preflight_parts(
    path: &Path,
    exists: bool,
    executable: bool,
    tcc: Option<&PermissionStatus>,
) -> HelperPreflight {
    let mut issues = Vec::new();
    if !exists {
        issues.push(format!("helper binary not found: {}", path.display()));
    } else if !executable {
        issues.push(format!(
            "helper binary is not executable: {}",
            path.display()
        ));
    }
    HelperPreflight {
        binary_path: path.display().to_string(),
        binary_exists: exists,
        binary_executable: executable,
        tcc_probed: tcc.is_some_and(|status| status.probed),
        tcc_note: HELPER_TCC_NOTE.to_string(),
        accessibility: tcc.and_then(|status| permission_flag(status, "accessibility")),
        screen_recording: tcc.and_then(|status| permission_flag(status, "screenRecording")),
        input_monitoring: tcc.and_then(|status| permission_flag(status, "inputMonitoring")),
        issues,
    }
}

pub(super) fn permission_flag(status: &PermissionStatus, id: &str) -> Option<bool> {
    let item = status.items.iter().find(|item| item.id == id)?;
    match item.state {
        PermissionStateValue::Granted => Some(true),
        PermissionStateValue::Denied
        | PermissionStateValue::NotGranted
        | PermissionStateValue::Restricted => Some(false),
        _ => None,
    }
}

pub(super) fn wait_for_exit(
    child: &mut dyn ChildProcess,
    timeout: Duration,
    poll: Duration,
) -> Result<Option<ProcessStatus>, String> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Ok(None);
        }
        std::thread::sleep(poll.min(remaining));
    }
}

pub(super) fn cleanup_child(child: &mut Box<dyn ChildProcess>, timeouts: &HelperTimeouts) {
    if matches!(child.try_wait(), Ok(Some(_))) {
        return;
    }
    let _ = child.terminate();
    if !matches!(
        wait_for_exit(child.as_mut(), timeouts.term_grace, timeouts.poll),
        Ok(Some(_))
    ) {
        let _ = child.kill();
        let _ = wait_for_exit(child.as_mut(), timeouts.kill_grace, timeouts.poll);
    }
}

pub(super) fn sanitize_output(output: CapturedOutput, token: &str) -> String {
    let combined = output.combined();
    let redacted = redact_token(&combined, token);
    let cleaned: String = redacted
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .take(MAX_OUTPUT_TAIL_CHARS)
        .collect();
    cleaned.trim().to_string()
}

pub(super) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}
