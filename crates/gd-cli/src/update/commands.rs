//! Update subcommand handlers and output formatting.
#![forbid(unsafe_code)]

use std::path::PathBuf;

use gd_platform::StatePaths;
use serde_json::{json, Value};

use crate::CliError;

use super::engine::{load_signed_manifest, ApplyRequest, ManifestSource, UpdateEngine};
use super::http::HttpOptions;
use super::rollback::RollbackRequest;
use super::signature::RingVerifier;
use super::staging::{read_state, safe_absolute_dir};
use super::version::version_is_newer;

pub(super) struct Context {
    pub command: String,
    pub json_out: bool,
    pub config_path: PathBuf,
    pub paths: StatePaths,
    pub network: bool,
    pub manifest_url: Option<String>,
    pub manifest: Option<String>,
    pub yes: bool,
    pub dry_run: bool,
    pub force: bool,
    pub install_dir: Option<String>,
    pub update_dir: PathBuf,
}

pub(super) fn dispatch(ctx: Context) -> Result<String, CliError> {
    let current = env!("CARGO_PKG_VERSION");
    let staging_dir = ctx.update_dir.join("staging");
    let backup_dir = ctx.update_dir.join("backups");
    match ctx.command.as_str() {
        "status" => status(&ctx, current, &staging_dir, &backup_dir),
        "check" if !ctx.network => check_local(&ctx, current),
        "check" => check_network(&ctx, current),
        "plan" => plan(&ctx, current, &staging_dir, &backup_dir),
        "rollback" => rollback(&ctx, current, &backup_dir),
        "apply" => apply(&ctx),
        other => Err(CliError::InvalidArgs(format!(
            "unknown update command '{other}'"
        ))),
    }
}

fn status(
    ctx: &Context,
    current: &str,
    staging_dir: &std::path::Path,
    backup_dir: &std::path::Path,
) -> Result<String, CliError> {
    let value = json!({
        "command": "status",
        "current_version": current,
        "current_exe": std::env::current_exe().ok().map(|p| p.display().to_string()),
        "config_dir": ctx.paths.config_dir.display().to_string(),
        "config_path": ctx.config_path.display().to_string(),
        "state_dir": ctx.paths.state_dir.display().to_string(),
        "update_dir": ctx.update_dir.display().to_string(),
        "staging_dir": staging_dir.display().to_string(),
        "backup_dir": backup_dir.display().to_string(),
        "manifest_url_configured": ctx.manifest_url.is_some(),
        "network_attempted": false,
        "apply_supported": true,
    });
    if ctx.json_out {
        Ok(value.to_string())
    } else {
        Ok([
            format!("update: current_version={current}"),
            format!("config={}", ctx.config_path.display()),
            format!("state_dir={}", ctx.paths.state_dir.display()),
            format!("update_dir={}", ctx.update_dir.display()),
            format!("staging_dir={}", staging_dir.display()),
            format!("backup_dir={}", backup_dir.display()),
            format!(
                "manifest_url_configured={} network_attempted=false apply_supported=true",
                ctx.manifest_url.is_some()
            ),
        ]
        .join("\n"))
    }
}

fn check_local(ctx: &Context, current: &str) -> Result<String, CliError> {
    let value = json!({
        "command": "check",
        "mode": "local",
        "current_version": current,
        "network_attempted": false,
        "update_available": Value::Null,
        "manifest_url_configured": ctx.manifest_url.is_some(),
        "message": "network check requires explicit --network",
    });
    if ctx.json_out {
        Ok(value.to_string())
    } else {
        Ok(format!(
            "update: current_version={current} mode=local network_attempted=false update_available=unknown (pass --network to enable a network check)"
        ))
    }
}

fn check_network(ctx: &Context, current: &str) -> Result<String, CliError> {
    let Some(url) = ctx.manifest_url.clone() else {
        return Err(CliError::Unavailable(
            "update manifest URL is not configured; pass --manifest-url or set GOLDENDIVE_UPDATE_MANIFEST_URL".into(),
        ));
    };
    let verifier = RingVerifier::load(&ctx.update_dir)?;
    let manifest = load_signed_manifest(
        &ManifestSource::Url(url),
        &verifier,
        &HttpOptions::default(),
    )?;
    let newer = version_is_newer(current, &manifest.version)
        .ok_or_else(|| CliError::Io("update manifest version is not comparable".into()))?;
    let value = json!({
        "command": "check",
        "mode": "network",
        "current_version": current,
        "latest_version": manifest.version,
        "network_attempted": true,
        "update_available": newer,
        "manifest": {
            "version": manifest.version,
            "channel": manifest.channel,
            "published_at": manifest.published_at,
            "url_configured": true,
            "sha256_configured": true,
            "notes_present": !manifest.notes.is_empty(),
            "signature_verified": true,
            "key_id": manifest.key_id,
        },
    });
    if ctx.json_out {
        Ok(value.to_string())
    } else {
        Ok(format!(
            "update: current_version={current} latest_version={} update_available={newer} network_attempted=true signature_verified=true",
            manifest.version
        ))
    }
}

fn plan(
    ctx: &Context,
    current: &str,
    staging_dir: &std::path::Path,
    backup_dir: &std::path::Path,
) -> Result<String, CliError> {
    let steps = super::report::APPLY_STEPS;
    let value = json!({
        "command": "plan",
        "current_version": current,
        "network_attempted": false,
        "requires_consent": true,
        "apply_supported": true,
        "manifest_url_configured": ctx.manifest_url.is_some(),
        "staging_dir": staging_dir.display().to_string(),
        "backup_dir": backup_dir.display().to_string(),
        "steps": steps,
        "rollback_steps": super::report::ROLLBACK_STEPS,
    });
    if ctx.json_out {
        return Ok(value.to_string());
    }
    let mut out = vec![
        format!("update plan (read-only, network_attempted=false, current_version={current})"),
        format!("staging_dir={}", staging_dir.display()),
        format!("backup_dir={}", backup_dir.display()),
        format!(
            "manifest_url_configured={} apply_supported=true requires_consent=true",
            ctx.manifest_url.is_some()
        ),
    ];
    for (index, step) in steps.iter().enumerate() {
        out.push(format!("{}. {}", index + 1, step));
    }
    Ok(out.join("\n"))
}

fn rollback(
    ctx: &Context,
    current: &str,
    backup_dir: &std::path::Path,
) -> Result<String, CliError> {
    if !ctx.yes && !ctx.dry_run {
        let state = read_state(&ctx.update_dir).ok().flatten();
        let ready = state
            .as_ref()
            .and_then(|s| s.rollback_path.as_deref())
            .map(|path| std::path::Path::new(path).is_dir())
            .unwrap_or(false);
        let value = json!({
            "command": "rollback",
            "executed": false,
            "current_version": current,
            "backup_dir": backup_dir.display().to_string(),
            "requires_consent": true,
            "rollback_ready": ready,
            "steps": super::report::ROLLBACK_STEPS,
            "message": "rollback requires --yes to execute; no files were changed",
        });
        if ctx.json_out {
            return Ok(value.to_string());
        }
        let mut out = vec![
            format!("update rollback plan (executed=false, current_version={current})"),
            format!("backup_dir={}", backup_dir.display()),
            format!("rollback_ready={ready}"),
        ];
        for (index, step) in super::report::ROLLBACK_STEPS.iter().enumerate() {
            out.push(format!("{}. {}", index + 1, step));
        }
        return Ok(out.join("\n"));
    }
    let engine = UpdateEngine::new(Box::new(RingVerifier::empty()));
    let install_dir = ctx
        .install_dir
        .as_deref()
        .map(|raw| safe_absolute_dir(raw, "--install-dir"))
        .transpose()?;
    let report = engine.rollback(&RollbackRequest {
        yes: ctx.yes,
        dry_run: ctx.dry_run,
        install_dir,
        update_dir: ctx.update_dir.clone(),
    })?;
    if ctx.json_out {
        Ok(report.to_json())
    } else {
        Ok(report.to_text())
    }
}

fn apply(ctx: &Context) -> Result<String, CliError> {
    let manifest_raw = ctx
        .manifest
        .clone()
        .ok_or_else(|| CliError::InvalidArgs("update apply requires --manifest URL|file".into()))?;
    if !ctx.yes && !ctx.dry_run {
        return Err(CliError::InvalidArgs(
            "update apply mutates the install directory; pass --yes to consent or --dry-run".into(),
        ));
    }
    let source = ManifestSource::parse(&manifest_raw)?;
    let install_dir = ctx
        .install_dir
        .as_deref()
        .map(|raw| safe_absolute_dir(raw, "--install-dir"))
        .transpose()?;
    let verifier = RingVerifier::load(&ctx.update_dir)?;
    let engine = UpdateEngine::new(Box::new(verifier));
    let report = engine.apply(&ApplyRequest {
        manifest_source: source,
        yes: ctx.yes,
        dry_run: ctx.dry_run,
        force: ctx.force,
        install_dir,
        update_dir: ctx.update_dir.clone(),
    })?;
    if ctx.json_out {
        Ok(report.to_json())
    } else {
        Ok(report.to_text())
    }
}
