//! Injectable lifecycle hooks, atomic rename operations and macOS code-sign checks.
#![forbid(unsafe_code)]

use std::path::Path;
use std::process::Command;

use crate::CliError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleStage {
    StopHelper,
    StopService,
    StopBridge,
    StartHelper,
    StartService,
    StartBridge,
}

impl LifecycleStage {
    pub const STOP: [LifecycleStage; 3] = [
        LifecycleStage::StopHelper,
        LifecycleStage::StopService,
        LifecycleStage::StopBridge,
    ];
    pub const START: [LifecycleStage; 3] = [
        LifecycleStage::StartHelper,
        LifecycleStage::StartService,
        LifecycleStage::StartBridge,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::StopHelper => "stop_helper",
            Self::StopService => "stop_service",
            Self::StopBridge => "stop_bridge",
            Self::StartHelper => "start_helper",
            Self::StartService => "start_service",
            Self::StartBridge => "start_bridge",
        }
    }

    pub fn matching_start(self) -> Option<LifecycleStage> {
        match self {
            Self::StopHelper => Some(Self::StartHelper),
            Self::StopService => Some(Self::StartService),
            Self::StopBridge => Some(Self::StartBridge),
            _ => None,
        }
    }
}

/// Injectable stop/start hook for helper, service and bridge processes.
pub trait LifecycleHook: Send + Sync {
    fn run(&self, stage: LifecycleStage) -> Result<(), CliError>;
}

/// Default hook: explicit no-op. It never signals or kills unrelated processes.
pub struct NoopLifecycleHook;

impl LifecycleHook for NoopLifecycleHook {
    fn run(&self, _stage: LifecycleStage) -> Result<(), CliError> {
        Ok(())
    }
}

/// Injectable atomic swap primitive (real implementation uses `rename`).
pub trait SwapOps: Send + Sync {
    fn rename(&self, from: &Path, to: &Path) -> Result<(), CliError>;
}

pub struct RealSwap;

impl SwapOps for RealSwap {
    fn rename(&self, from: &Path, to: &Path) -> Result<(), CliError> {
        std::fs::rename(from, to).map_err(|error| {
            CliError::Io(format!(
                "atomic rename failed (state and install dir must share a filesystem): {error}"
            ))
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeSignOutcome {
    Verified,
    SkippedNonBundle,
    SkippedUnsupportedPlatform,
}

impl CodeSignOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::SkippedNonBundle => "skipped_non_bundle",
            Self::SkippedUnsupportedPlatform => "skipped_unsupported_platform",
        }
    }

    pub fn warning(self) -> Option<&'static str> {
        match self {
            Self::Verified => None,
            Self::SkippedNonBundle => Some(
                "staged payload is not a macOS app bundle; code signature/notarization check skipped",
            ),
            Self::SkippedUnsupportedPlatform => {
                Some("code signature/notarization checks are only enforced on macOS bundles")
            }
        }
    }
}

/// Injectable code-signature/notarization verifier for staged payloads.
pub trait CodeSignVerifier: Send + Sync {
    fn verify(&self, staged_payload: &Path, is_bundle: bool) -> Result<CodeSignOutcome, CliError>;
}

pub struct MacCodeSignVerifier;

impl CodeSignVerifier for MacCodeSignVerifier {
    fn verify(&self, staged_payload: &Path, is_bundle: bool) -> Result<CodeSignOutcome, CliError> {
        if !cfg!(target_os = "macos") {
            return Ok(CodeSignOutcome::SkippedUnsupportedPlatform);
        }
        if !is_bundle {
            return Ok(CodeSignOutcome::SkippedNonBundle);
        }
        run_tool(
            "/usr/bin/codesign",
            &["--verify", "--deep", "--strict"],
            staged_payload,
            "codesign",
        )?;
        run_tool(
            "/usr/bin/spctl",
            &["--assess", "--type", "execute", "--verbose=2"],
            staged_payload,
            "spctl",
        )?;
        run_tool(
            "/usr/bin/xcrun",
            &["stapler", "validate"],
            staged_payload,
            "stapler",
        )?;
        Ok(CodeSignOutcome::Verified)
    }
}

fn run_tool(tool: &str, args: &[&str], path: &Path, label: &str) -> Result<(), CliError> {
    let output = Command::new(tool)
        .args(args)
        .arg(path)
        .output()
        .map_err(|error| CliError::Io(format!("cannot run {label}: {error}")))?;
    if !output.status.success() {
        return Err(CliError::Io(format!(
            "staged app {label} verification failed"
        )));
    }
    Ok(())
}
