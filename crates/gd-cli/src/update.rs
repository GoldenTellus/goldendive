//! `goldendive update`: consent-safe local status, optional explicit network check,
//! and read-only update/rollback plan. Applying updates is intentionally not implemented.
#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::time::Duration;

use serde_json::{json, Value};

use crate::args::{self, split_flag};
use crate::config::resolve_paths_path;
use crate::CliError;

pub fn help() -> String {
    [
        "usage: goldendive update [status|check|plan|rollback|apply] [options]",
        "  status (default)  local version, paths, staging/backup dirs and manifest configuration",
        "  check             local consent check by default; --network performs an explicit fetch",
        "  plan              read-only update and rollback plan (stops services, verifies, swaps)",
        "  rollback          print the rollback plan without executing it",
        "  apply             not implemented (returns unavailable; no file changes are made)",
        "  --network         allow one network request (only with check; requires --manifest-url",
        "                    or GOLDENDIVE_UPDATE_MANIFEST_URL)",
        "  --manifest-url URL  https (or loopback http) update manifest URL; never printed verbatim",
        "  --home DIR / --config PATH  resolve local status paths",
        "  --json            machine-readable JSON output",
        "No network request happens unless --network is passed explicitly.",
    ]
    .join("\n")
}

const UPDATE_DIR: &str = "updates";

pub fn run(args: &[String]) -> Result<String, CliError> {
    let mut subcommand: Option<String> = None;
    let mut json_out = false;
    let mut home: Option<String> = None;
    let mut config_path: Option<String> = None;
    let mut network = false;
    let mut manifest_url: Option<String> = None;
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if let Some((flag, inline)) = split_flag(arg) {
            match flag {
                "--json" => {
                    if inline.is_some() {
                        return Err(CliError::InvalidArgs("--json takes no value".into()));
                    }
                    json_out = true;
                }
                "--home" => home = Some(args::option_value(args, &mut i, inline, "--home")?),
                "--config" => {
                    config_path = Some(args::option_value(args, &mut i, inline, "--config")?);
                }
                "--network" => {
                    if inline.is_some() {
                        return Err(CliError::InvalidArgs("--network takes no value".into()));
                    }
                    network = true;
                }
                "--manifest-url" => {
                    manifest_url =
                        Some(args::option_value(args, &mut i, inline, "--manifest-url")?);
                }
                "--check" if subcommand.is_none() => subcommand = Some("check".into()),
                "--plan" if subcommand.is_none() => subcommand = Some("plan".into()),
                other => return Err(CliError::InvalidArgs(format!("unknown flag {other}"))),
            }
        } else {
            match arg.as_str() {
                "status" | "check" | "plan" | "rollback" | "apply" if subcommand.is_none() => {
                    subcommand = Some(arg.clone());
                }
                other => {
                    return Err(CliError::InvalidArgs(format!(
                        "unexpected argument {other}"
                    )))
                }
            }
        }
        i += 1;
    }
    let command = subcommand.as_deref().unwrap_or("status");
    if network && command != "check" {
        return Err(CliError::InvalidArgs(
            "--network is only meaningful with 'update check'".into(),
        ));
    }
    let paths = resolve_paths_path(home.as_deref().map(PathBuf::from).as_deref())?;
    let config_path = config_path
        .map(PathBuf::from)
        .unwrap_or_else(|| paths.config_dir.join("config.json"));
    let manifest_url = manifest_url
        .or_else(|| std::env::var("GOLDENDIVE_UPDATE_MANIFEST_URL").ok())
        .filter(|value| !value.trim().is_empty());
    let update_dir = paths.state_dir.join(UPDATE_DIR);
    let staging_dir = update_dir.join("staging");
    let backup_dir = update_dir.join("backups");
    let current = env!("CARGO_PKG_VERSION");

    match command {
        "status" => {
            let value = json!({
                "command": "status",
                "current_version": current,
                "current_exe": std::env::current_exe().ok().map(|p| p.display().to_string()),
                "config_dir": paths.config_dir.display().to_string(),
                "config_path": config_path.display().to_string(),
                "state_dir": paths.state_dir.display().to_string(),
                "staging_dir": staging_dir.display().to_string(),
                "backup_dir": backup_dir.display().to_string(),
                "manifest_url_configured": manifest_url.is_some(),
                "network_attempted": false,
                "apply_supported": false,
            });
            if json_out {
                Ok(value.to_string())
            } else {
                Ok([
                    format!("update: current_version={current}"),
                    format!("config={}", config_path.display()),
                    format!("state_dir={}", paths.state_dir.display()),
                    format!("staging_dir={}", staging_dir.display()),
                    format!("backup_dir={}", backup_dir.display()),
                    format!(
                        "manifest_url_configured={} network_attempted=false apply_supported=false",
                        manifest_url.is_some()
                    ),
                ]
                .join("\n"))
            }
        }
        "check" if !network => {
            let value = json!({
                "command": "check",
                "mode": "local",
                "current_version": current,
                "network_attempted": false,
                "update_available": Value::Null,
                "manifest_url_configured": manifest_url.is_some(),
                "message": "network check requires explicit --network",
            });
            if json_out {
                Ok(value.to_string())
            } else {
                Ok(format!(
                    "update: current_version={current} mode=local network_attempted=false update_available=unknown (pass --network to enable a network check)"
                ))
            }
        }
        "check" => {
            let Some(url) = manifest_url else {
                return Err(CliError::Unavailable(
                    "update manifest URL is not configured; pass --manifest-url or set GOLDENDIVE_UPDATE_MANIFEST_URL".into(),
                ));
            };
            validate_manifest_url(&url)?;
            let manifest = fetch_manifest(&url, Duration::from_secs(5))?;
            let remote = manifest
                .get("version")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|version| !version.is_empty())
                .ok_or_else(|| CliError::Io("update manifest is missing a version".into()))?;
            let newer = version_is_newer(current, remote).ok_or_else(|| {
                CliError::Io("update manifest version is not comparable".into())
            })?;
            let value = json!({
                "command": "check",
                "mode": "network",
                "current_version": current,
                "latest_version": remote,
                "network_attempted": true,
                "update_available": newer,
                "manifest": {
                    "version": remote,
                    "url_configured": manifest.get("url").and_then(Value::as_str).is_some(),
                    "sha256_configured": manifest.get("sha256").and_then(Value::as_str).is_some(),
                    "notes_present": manifest.get("notes").and_then(Value::as_str).is_some(),
                },
            });
            if json_out {
                Ok(value.to_string())
            } else {
                Ok(format!(
                    "update: current_version={current} latest_version={remote} update_available={newer} network_attempted=true"
                ))
            }
        }
        "plan" => {
            let value = plan_json(current, &staging_dir, &backup_dir, manifest_url.is_some());
            if json_out {
                Ok(value.to_string())
            } else {
                Ok(plan_text(current, &staging_dir, &backup_dir, manifest_url.is_some()))
            }
        }
        "rollback" => {
            let steps = rollback_steps(&backup_dir);
            let value = json!({
                "command": "rollback",
                "executed": false,
                "current_version": current,
                "backup_dir": backup_dir.display().to_string(),
                "requires_consent": true,
                "steps": steps,
                "message": "rollback is a plan only in this build; no files were changed",
            });
            if json_out {
                Ok(value.to_string())
            } else {
                let mut out = vec![
                    format!("update rollback plan (executed=false, current_version={current})"),
                    format!("backup_dir={}", backup_dir.display()),
                ];
                for (index, step) in rollback_steps(&backup_dir).iter().enumerate() {
                    out.push(format!("{}. {}", index + 1, step));
                }
                Ok(out.join("\n"))
            }
        }
        "apply" => Err(CliError::Unavailable(
            "update apply is not implemented in this build; run 'goldendive update plan' and apply through the signed installer".into(),
        )),
        other => Err(CliError::InvalidArgs(format!(
            "unknown update command '{other}'"
        ))),
    }
}

fn plan_json(
    current: &str,
    staging: &std::path::Path,
    backup: &std::path::Path,
    configured: bool,
) -> Value {
    json!({
        "command": "plan",
        "current_version": current,
        "network_attempted": false,
        "requires_consent": true,
        "apply_supported": false,
        "manifest_url_configured": configured,
        "staging_dir": staging.display().to_string(),
        "backup_dir": backup.display().to_string(),
        "steps": [
            "confirm update consent and stop service/helper/bridge/tester processes",
            "download signed package into the staging directory with size/time bounds",
            "verify manifest SHA-256, code signature/notarization and version normalization",
            "swap atomically and restart service/helper only when idle",
            "verify health/version; on failure restore the backup directory and previous version",
        ],
        "rollback_steps": rollback_steps(backup),
    })
}

fn plan_text(
    current: &str,
    staging: &std::path::Path,
    backup: &std::path::Path,
    configured: bool,
) -> String {
    let steps = [
        "confirm update consent and stop service/helper/bridge/tester processes",
        "download signed package into the staging directory with size/time bounds",
        "verify manifest SHA-256, code signature/notarization and version normalization",
        "swap atomically and restart service/helper only when idle",
        "verify health/version; on failure restore the backup directory and previous version",
    ];
    let mut out = vec![
        format!("update plan (read-only, network_attempted=false, current_version={current})"),
        format!("staging_dir={}", staging.display()),
        format!("backup_dir={}", backup.display()),
        format!("manifest_url_configured={configured} apply_supported=false requires_consent=true"),
    ];
    for (index, step) in steps.iter().enumerate() {
        out.push(format!("{}. {}", index + 1, step));
    }
    out.join("\n")
}

fn rollback_steps(backup: &std::path::Path) -> Vec<String> {
    vec![
        "stop service/helper/bridge processes before touching installed files".into(),
        format!("verify backup contents and SHA-256 in {}", backup.display()),
        "restore the previous app/helper bundle atomically".into(),
        "restart service/helper and verify health/version matches the restored release".into(),
    ]
}

fn validate_manifest_url(raw: &str) -> Result<(), CliError> {
    let trimmed = raw.trim();
    if trimmed.starts_with("https://") && trimmed.len() > "https://".len() {
        return Ok(());
    }
    if gd_mcp::origin::is_loopback_origin(trimmed.trim_end_matches('/')) {
        return Ok(());
    }
    Err(CliError::InvalidArgs(
        "--manifest-url must be https:// (or a loopback http origin for local testing)".into(),
    ))
}

fn fetch_manifest(url: &str, timeout: Duration) -> Result<Value, CliError> {
    let url = url.trim().to_string();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| CliError::Io(format!("cannot build update HTTP runtime: {e}")))?;
    let (status, bytes) = runtime.block_on(async move {
        let client = reqwest::Client::builder()
            .timeout(timeout)
            .build()
            .map_err(|e| {
                CliError::Io(format!("cannot build update client: {}", e.without_url()))
            })?;
        let response = client
            .get(&url)
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|error| {
                if error.is_timeout() {
                    CliError::Unavailable("update manifest request timed out".into())
                } else if error.is_connect() {
                    CliError::Unavailable("update manifest host is not reachable".into())
                } else {
                    CliError::Io(format!(
                        "update manifest request failed: {}",
                        error.without_url()
                    ))
                }
            })?;
        let status = response.status().as_u16();
        let bytes = response.bytes().await.map_err(|error| {
            CliError::Io(format!(
                "failed to read update manifest: {}",
                error.without_url()
            ))
        })?;
        Ok::<_, CliError>((status, bytes))
    })?;
    if !(200..300).contains(&status) {
        return Err(CliError::Unavailable(format!(
            "update manifest returned HTTP {status}"
        )));
    }
    if bytes.len() > 256 * 1024 {
        return Err(CliError::Io("update manifest is too large".into()));
    }
    let value: Value = serde_json::from_slice(&bytes)
        .map_err(|_| CliError::Io("update manifest is not valid JSON".into()))?;
    if !value.is_object() {
        return Err(CliError::Io("update manifest must be a JSON object".into()));
    }
    Ok(value)
}

/// Compare dot-separated numeric versions; returns Some(remote > current).
fn version_is_newer(current: &str, remote: &str) -> Option<bool> {
    let parse = |text: &str| -> Option<Vec<u64>> {
        if text.trim().is_empty() {
            return None;
        }
        let mut parts = Vec::new();
        for piece in text.trim().trim_start_matches('v').split('.') {
            let core = piece.split(['-', '+']).next().unwrap_or(piece);
            if core.is_empty() || !core.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            parts.push(core.parse::<u64>().ok()?);
        }
        Some(parts)
    };
    let mut left = parse(current)?;
    let mut right = parse(remote)?;
    let len = left.len().max(right.len());
    left.resize(len, 0);
    right.resize(len, 0);
    Some(right > left)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_home(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "gd-cli-update-{}-{}-{name}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn version_comparison_is_conservative() {
        assert_eq!(version_is_newer("0.1.0", "0.2.0"), Some(true));
        assert_eq!(version_is_newer("0.1.0", "0.1.0"), Some(false));
        assert_eq!(version_is_newer("1.0.0", "0.9.9"), Some(false));
        assert_eq!(version_is_newer("0.1.0", "0.1.0.1"), Some(true));
        assert_eq!(version_is_newer("0.1.0", "v0.2.0"), Some(true));
        assert_eq!(version_is_newer("bad", "0.2.0"), None);
    }

    #[test]
    fn local_status_check_plan_and_rollback_do_not_touch_network() {
        let home = temp_home("local");
        let h = home.to_string_lossy().into_owned();
        let status = run(&["--home".into(), h.clone(), "--json".into()]).unwrap();
        let value: Value = serde_json::from_str(&status).unwrap();
        assert_eq!(value["command"], "status");
        assert_eq!(value["network_attempted"], false);
        assert_eq!(value["apply_supported"], false);
        let check = run(&["check".into(), "--home".into(), h.clone(), "--json".into()]).unwrap();
        let value: Value = serde_json::from_str(&check).unwrap();
        assert_eq!(value["mode"], "local");
        assert_eq!(value["network_attempted"], false);
        assert!(value["update_available"].is_null());
        let plan = run(&["plan".into(), "--home".into(), h.clone(), "--json".into()]).unwrap();
        let value: Value = serde_json::from_str(&plan).unwrap();
        assert_eq!(value["requires_consent"], true);
        assert_eq!(value["apply_supported"], false);
        assert!(value["steps"].as_array().unwrap().len() >= 4);
        let rollback = run(&[
            "rollback".into(),
            "--home".into(),
            h.clone(),
            "--json".into(),
        ])
        .unwrap();
        let value: Value = serde_json::from_str(&rollback).unwrap();
        assert_eq!(value["executed"], false);
        let text = run(&["check".into(), "--home".into(), h.clone()]).unwrap();
        assert!(text.contains("network_attempted=false"));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn apply_is_unavailable_and_network_requires_manifest() {
        let home = temp_home("net");
        let h = home.to_string_lossy().into_owned();
        let err = run(&["apply".into(), "--home".into(), h.clone()]).unwrap_err();
        assert_eq!(err.exit_code(), 3);
        let err = run(&[
            "check".into(),
            "--network".into(),
            "--home".into(),
            h.clone(),
        ])
        .unwrap_err();
        assert_eq!(err.exit_code(), 3);
        assert!(matches!(
            run(&[
                "check".into(),
                "--network".into(),
                "--manifest-url".into(),
                "http://evil.example/manifest.json".into(),
                "--home".into(),
                h.clone(),
            ]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&[
                "status".into(),
                "--network".into(),
                "--home".into(),
                h.clone()
            ]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&["bogus".into(), "--home".into(), h.clone()]),
            Err(CliError::InvalidArgs(_))
        ));
        let _ = fs::remove_dir_all(&home);
    }
}
