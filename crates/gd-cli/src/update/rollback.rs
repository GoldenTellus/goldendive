//! Atomic rollback to the snapshot recorded by a successful apply.
#![forbid(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};

use crate::CliError;

use super::engine::{UpdateEngine, HOOK_WARNING};
use super::report::{RollbackReport, ROLLBACK_STEPS};
use super::staging::{
    now_unix, read_state, remove_dir_private, unique_id, validate_install_dir, write_state,
    UpdateState,
};

#[derive(Debug, Clone)]
pub struct RollbackRequest {
    pub yes: bool,
    pub dry_run: bool,
    pub install_dir: Option<PathBuf>,
    pub update_dir: PathBuf,
}

impl UpdateEngine {
    pub fn rollback(&self, request: &RollbackRequest) -> Result<RollbackReport, CliError> {
        if !request.yes && !request.dry_run {
            return Err(CliError::InvalidArgs(
                "update rollback mutates the install directory; pass --yes or --dry-run".into(),
            ));
        }
        let update_dir = &request.update_dir;
        let state = read_state(update_dir)?
            .ok_or_else(|| CliError::Unavailable("no update state recorded".into()))?;
        let rollback_raw = state
            .rollback_path
            .as_deref()
            .ok_or_else(|| CliError::Unavailable("no rollback snapshot recorded".into()))?;
        let rollback_path = PathBuf::from(rollback_raw);
        let backup_root = update_dir.join("backups");
        if !rollback_path.starts_with(&backup_root) {
            return Err(CliError::Io(
                "recorded rollback path is outside the update backup directory".into(),
            ));
        }
        let install_dir = PathBuf::from(&state.install_dir);
        if let Some(explicit) = &request.install_dir {
            if explicit != &install_dir {
                return Err(CliError::InvalidArgs(
                    "--install-dir does not match recorded update state".into(),
                ));
            }
        }
        validate_install_dir(&install_dir, update_dir)?;
        let meta = fs::symlink_metadata(&rollback_path)
            .map_err(|_| CliError::Io("rollback snapshot is missing".into()))?;
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err(CliError::Io(
                "rollback snapshot must be a real directory".into(),
            ));
        }
        if request.dry_run {
            return Ok(report(
                false,
                true,
                Some(state.current_version.clone()),
                state.previous_version.clone(),
                &install_dir,
                Some(rollback_path.display().to_string()),
                Vec::new(),
                true,
            ));
        }
        self.stop_hooks()?;
        let outcome = self.restore_snapshot(
            &state,
            &install_dir,
            &rollback_path,
            update_dir,
            &backup_root,
        );
        if outcome.is_err() {
            self.start_hooks_best_effort();
        }
        outcome
    }

    fn restore_snapshot(
        &self,
        state: &UpdateState,
        install_dir: &Path,
        rollback_path: &Path,
        update_dir: &Path,
        backup_root: &Path,
    ) -> Result<RollbackReport, CliError> {
        let aside = match fs::symlink_metadata(install_dir) {
            Ok(meta) => {
                if meta.file_type().is_symlink() || !meta.is_dir() {
                    return Err(CliError::Conflict(
                        "install dir changed into a symlink or non-directory".into(),
                    ));
                }
                let aside = backup_root.join(format!("rolled-back-{}", unique_id()));
                self.swap.rename(install_dir, &aside)?;
                Some(aside)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(CliError::Io(format!("cannot inspect install dir: {error}"))),
        };
        if let Err(error) = self.swap.rename(rollback_path, install_dir) {
            if let Some(aside) = &aside {
                let _ = self.swap.rename(aside, install_dir);
            }
            return Err(error);
        }
        if let Err(error) = self.start_hooks() {
            self.revert_rollback(install_dir, rollback_path, aside.as_deref());
            return Err(error);
        }
        let restored_version = state.previous_version.clone();
        let new_state = UpdateState {
            current_version: restored_version
                .clone()
                .unwrap_or_else(|| state.current_version.clone()),
            previous_version: None,
            install_dir: state.install_dir.clone(),
            rollback_path: None,
            updated_at_unix: now_unix(),
            sha256: None,
        };
        if let Err(error) = write_state(update_dir, &new_state) {
            self.revert_rollback(install_dir, rollback_path, aside.as_deref());
            return Err(error);
        }
        if let Some(aside) = aside {
            remove_dir_private(&aside);
        }
        Ok(report(
            true,
            false,
            Some(state.current_version.clone()),
            restored_version,
            install_dir,
            Some(rollback_path.display().to_string()),
            vec![HOOK_WARNING.to_string()],
            false,
        ))
    }

    fn revert_rollback(&self, install_dir: &Path, rollback_path: &Path, aside: Option<&Path>) {
        let _ = self.swap.rename(install_dir, rollback_path);
        if let Some(aside) = aside {
            let _ = self.swap.rename(aside, install_dir);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn report(
    executed: bool,
    dry_run: bool,
    current_version: Option<String>,
    restored_version: Option<String>,
    install_dir: &Path,
    rollback_path: Option<String>,
    warnings: Vec<String>,
    include_steps: bool,
) -> RollbackReport {
    RollbackReport {
        command: "rollback",
        executed,
        dry_run,
        current_version,
        restored_version,
        install_dir: Some(install_dir.display().to_string()),
        rollback_path,
        lifecycle_hook: "noop",
        warnings,
        steps: if include_steps {
            ROLLBACK_STEPS.iter().map(|s| s.to_string()).collect()
        } else {
            Vec::new()
        },
    }
}
