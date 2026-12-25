//! Apply flow: verify, download, stage, verify signature, stop hooks, swap, record.
#![forbid(unsafe_code)]

use std::fs;
use std::path::Path;

use crate::CliError;

use super::download::{download_artifact, DownloadReport};
use super::engine::{load_signed_manifest, ApplyRequest, UpdateEngine, HOOK_WARNING};
use super::report::{ApplyReport, APPLY_STEPS};
use super::staging::{
    create_private_stage, ensure_private_dir, now_unix, read_state, remove_dir_private, unique_id,
    validate_install_dir, write_state, UpdateState,
};
use super::swap::CodeSignOutcome;
use super::tar::extract_tar;
use super::version::version_is_newer;

impl UpdateEngine {
    pub fn apply(&self, request: &ApplyRequest) -> Result<ApplyReport, CliError> {
        if !request.yes && !request.dry_run {
            return Err(CliError::InvalidArgs(
                "update apply mutates the install directory; pass --yes to consent or --dry-run"
                    .into(),
            ));
        }
        let manifest =
            load_signed_manifest(&request.manifest_source, self.verifier.as_ref(), &self.http)?;
        let update_dir = &request.update_dir;
        let install_dir = request
            .install_dir
            .clone()
            .unwrap_or_else(|| update_dir.join("install"));
        validate_install_dir(&install_dir, update_dir)?;
        let state = read_state(update_dir)?;
        let baseline = state
            .as_ref()
            .map(|s| s.current_version.clone())
            .unwrap_or_else(|| self.current_version.clone());
        let newer = version_is_newer(&baseline, &manifest.version).ok_or_else(|| {
            CliError::Conflict(
                "update manifest version is not comparable to current version".into(),
            )
        })?;
        if !newer && !request.force {
            return Err(CliError::Conflict(format!(
                "update version {} is not newer than recorded version {baseline}; pass --force to override",
                manifest.version
            )));
        }
        if request.dry_run {
            return Ok(dry_run_report(
                &manifest,
                &install_dir,
                update_dir,
                &baseline,
            ));
        }
        ensure_private_dir(update_dir)?;
        let staging_root = update_dir.join("staging");
        let backup_root = update_dir.join("backups");
        ensure_private_dir(&staging_root)?;
        ensure_private_dir(&backup_root)?;
        let stage = create_private_stage(&staging_root, "stage")?;
        let result = self.execute_apply(
            &manifest,
            update_dir,
            &install_dir,
            &baseline,
            &backup_root,
            &stage,
        );
        remove_dir_private(&stage);
        result
    }

    #[allow(clippy::too_many_arguments)]
    fn execute_apply(
        &self,
        manifest: &super::manifest::Manifest,
        update_dir: &Path,
        install_dir: &Path,
        baseline: &str,
        backup_root: &Path,
        stage: &Path,
    ) -> Result<ApplyReport, CliError> {
        let artifact = stage.join("artifact.tar");
        let download = download_artifact(
            &manifest.url,
            manifest.size,
            &manifest.sha256,
            &artifact,
            &self.http,
        )?;
        let payload = stage.join("payload");
        let _extracted = extract_tar(&artifact, &payload)?;
        let is_bundle = is_bundle_payload(&payload, install_dir);
        let code_outcome = self.code_sign.verify(&payload, is_bundle)?;
        let mut warnings = Vec::new();
        if let Some(warning) = code_outcome.warning() {
            warnings.push(warning.to_string());
        }
        warnings.push(HOOK_WARNING.to_string());
        self.stop_hooks()?;
        let outcome = self.swap_and_record(
            manifest,
            update_dir,
            install_dir,
            baseline,
            backup_root,
            stage,
            &payload,
            &download,
            code_outcome,
            warnings,
        );
        if outcome.is_err() {
            self.start_hooks_best_effort();
        }
        outcome
    }

    #[allow(clippy::too_many_arguments)]
    fn swap_and_record(
        &self,
        manifest: &super::manifest::Manifest,
        update_dir: &Path,
        install_dir: &Path,
        baseline: &str,
        backup_root: &Path,
        stage: &Path,
        payload: &Path,
        download: &DownloadReport,
        code_outcome: CodeSignOutcome,
        warnings: Vec<String>,
    ) -> Result<ApplyReport, CliError> {
        let had_existing = match fs::symlink_metadata(install_dir) {
            Ok(meta) => {
                if meta.file_type().is_symlink() || !meta.is_dir() {
                    return Err(CliError::Conflict(
                        "install dir changed into a symlink or non-directory".into(),
                    ));
                }
                true
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
            Err(error) => return Err(CliError::Io(format!("cannot inspect install dir: {error}"))),
        };
        if let Some(parent) = install_dir.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                CliError::Io(format!("cannot create install parent directory: {error}"))
            })?;
        }
        let backup_path = if had_existing {
            let path = backup_root.join(format!("{baseline}-{}", unique_id()));
            self.swap.rename(install_dir, &path)?;
            Some(path)
        } else {
            None
        };
        if let Err(error) = self.swap.rename(payload, install_dir) {
            if let Some(backup) = &backup_path {
                let _ = self.swap.rename(backup, install_dir);
            }
            return Err(error);
        }
        if let Err(error) = self.start_hooks() {
            self.revert_install(install_dir, stage, backup_path.as_deref());
            return Err(error);
        }
        let new_state = UpdateState {
            current_version: manifest.version.clone(),
            previous_version: had_existing.then(|| baseline.to_string()),
            install_dir: install_dir.display().to_string(),
            rollback_path: backup_path.as_ref().map(|p| p.display().to_string()),
            updated_at_unix: now_unix(),
            sha256: Some(manifest.sha256.clone()),
        };
        if let Err(error) = write_state(update_dir, &new_state) {
            self.revert_install(install_dir, stage, backup_path.as_deref());
            return Err(error);
        }
        Ok(report(
            manifest,
            update_dir,
            install_dir,
            baseline,
            &new_state,
            download,
            code_outcome,
            warnings,
        ))
    }

    fn revert_install(&self, install_dir: &Path, stage: &Path, backup: Option<&Path>) {
        let failed_new = stage.join(format!("failed-new-{}", unique_id()));
        let _ = self.swap.rename(install_dir, &failed_new);
        if let Some(backup) = backup {
            let _ = self.swap.rename(backup, install_dir);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn report(
    manifest: &super::manifest::Manifest,
    update_dir: &Path,
    install_dir: &Path,
    baseline: &str,
    state: &UpdateState,
    download: &DownloadReport,
    code_outcome: CodeSignOutcome,
    warnings: Vec<String>,
) -> ApplyReport {
    ApplyReport {
        command: "apply",
        executed: true,
        dry_run: false,
        requires_consent: true,
        current_version: baseline.to_string(),
        version: manifest.version.clone(),
        previous_version: state.previous_version.clone(),
        channel: manifest.channel.clone(),
        published_at: manifest.published_at.clone(),
        sha256: manifest.sha256.clone(),
        size: manifest.size,
        signature_verified: true,
        notes_present: !manifest.notes.is_empty(),
        install_dir: install_dir.display().to_string(),
        update_dir: update_dir.display().to_string(),
        staging_dir: update_dir.join("staging").display().to_string(),
        backup_dir: update_dir.join("backups").display().to_string(),
        rollback_path: state.rollback_path.clone(),
        download_method: Some(download.method),
        download_requests: download.requests,
        code_signature: code_outcome.as_str(),
        lifecycle_hook: "noop",
        warnings,
        steps: APPLY_STEPS.iter().map(|s| s.to_string()).collect(),
    }
}

fn dry_run_report(
    manifest: &super::manifest::Manifest,
    install_dir: &Path,
    update_dir: &Path,
    baseline: &str,
) -> ApplyReport {
    ApplyReport {
        command: "apply",
        executed: false,
        dry_run: true,
        requires_consent: true,
        current_version: baseline.to_string(),
        version: manifest.version.clone(),
        previous_version: None,
        channel: manifest.channel.clone(),
        published_at: manifest.published_at.clone(),
        sha256: manifest.sha256.clone(),
        size: manifest.size,
        signature_verified: true,
        notes_present: !manifest.notes.is_empty(),
        install_dir: install_dir.display().to_string(),
        update_dir: update_dir.display().to_string(),
        staging_dir: update_dir.join("staging").display().to_string(),
        backup_dir: update_dir.join("backups").display().to_string(),
        rollback_path: None,
        download_method: None,
        download_requests: 0,
        code_signature: "not_checked_dry_run",
        lifecycle_hook: "noop",
        warnings: vec![HOOK_WARNING.to_string()],
        steps: APPLY_STEPS.iter().map(|s| s.to_string()).collect(),
    }
}

fn is_bundle_payload(payload: &Path, install_dir: &Path) -> bool {
    let name = install_dir
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    name.ends_with(".app") || payload.join("Contents/Info.plist").is_file()
}
