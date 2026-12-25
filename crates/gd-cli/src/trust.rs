//! `goldendive trust`: allow, revoke or list host-wide trusted apps.
#![forbid(unsafe_code)]

use gd_mcp::{TokenError, TrustStore};
use serde_json::json;

use crate::args::split_flag;
use crate::config;
use crate::CliError;

pub fn help() -> String {
    [
        "usage: goldendive trust allow <app>... [--json] [--home DIR]",
        "       goldendive trust revoke <app>... [--json] [--home DIR]",
        "       goldendive trust list [--json] [--home DIR]",
        "manage the host-wide app trust list (state_dir/trust.json, mode 0600)",
        "  --app APP   app identifier (repeatable; positional apps also accepted)",
        "  --json      machine-readable output (list prints a JSON array of app ids)",
        "  --home DIR  resolve state paths under DIR (default: user home)",
        "high-risk apps (password managers, terminals, mirroring/remote control) are refused",
        "host trust is independent of per-client token allowedApps; both are fail-closed",
    ]
    .join("\n")
}

struct Parsed {
    action: Option<String>,
    apps: Vec<String>,
    json: bool,
    home: Option<String>,
}

fn parse(args: &[String]) -> Result<Parsed, CliError> {
    let mut parsed = Parsed {
        action: None,
        apps: Vec::new(),
        json: false,
        home: None,
    };
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if let Some((flag, inline)) = split_flag(arg) {
            match flag {
                "--json" => {
                    if inline.is_some() {
                        return Err(CliError::InvalidArgs("--json takes no value".into()));
                    }
                    parsed.json = true;
                }
                "--app" => {
                    let value = if let Some(value) = inline {
                        value.to_string()
                    } else {
                        i += 1;
                        args.get(i).cloned().ok_or_else(|| {
                            CliError::InvalidArgs("--app requires an app identifier".into())
                        })?
                    };
                    parsed.apps.push(value);
                }
                "--home" => {
                    let value = if let Some(value) = inline {
                        value.to_string()
                    } else {
                        i += 1;
                        args.get(i).cloned().ok_or_else(|| {
                            CliError::InvalidArgs("missing value for --home".into())
                        })?
                    };
                    parsed.home = Some(value);
                }
                other => return Err(CliError::InvalidArgs(format!("unknown flag {other}"))),
            }
        } else if arg.starts_with('-') && arg != "-" {
            return Err(CliError::InvalidArgs(format!("unknown option: {arg}")));
        } else if parsed.action.is_none() {
            parsed.action = Some(arg.clone());
        } else {
            parsed.apps.push(arg.clone());
        }
        i += 1;
    }
    Ok(parsed)
}

fn map_error(error: TokenError) -> CliError {
    match error {
        TokenError::InvalidArgs(message)
        | TokenError::HighRisk(message)
        | TokenError::NotFound(message)
        | TokenError::Limit(message) => CliError::InvalidArgs(message),
        other => CliError::Io(other.to_string()),
    }
}

fn has_case_insensitive(list: &[String], app: &str) -> bool {
    list.iter().any(|item| item.eq_ignore_ascii_case(app))
}

pub fn run(args: &[String]) -> Result<String, CliError> {
    let parsed = parse(args)?;
    let action = parsed.action.as_deref().ok_or_else(|| {
        CliError::InvalidArgs("usage: goldendive trust allow|revoke|list ...".into())
    })?;
    let paths = config::resolve_paths(parsed.home.as_deref())?;
    let store = TrustStore::for_state_paths(&paths);
    let json_out = parsed.json;
    match action {
        "list" => {
            if !parsed.apps.is_empty() {
                return Err(CliError::InvalidArgs(
                    "usage: goldendive trust list [--json]".into(),
                ));
            }
            let apps = store.list().map_err(map_error)?;
            if json_out {
                return serde_json::to_string(&apps)
                    .map_err(|error| CliError::Io(format!("serialize failed: {error}")));
            }
            if apps.is_empty() {
                return Ok("(no trusted apps)".into());
            }
            Ok(apps.join("\n"))
        }
        "allow" => {
            if parsed.apps.is_empty() {
                return Err(CliError::InvalidArgs(
                    "usage: goldendive trust allow <app>...".into(),
                ));
            }
            let update = store.allow(&parsed.apps).map_err(map_error)?;
            if json_out {
                return Ok(json!({
                    "allowed": update.input,
                    "trustedApps": update.trusted,
                })
                .to_string());
            }
            Ok(update
                .input
                .iter()
                .map(|app| format!("allowed: {app}"))
                .collect::<Vec<_>>()
                .join("\n"))
        }
        "revoke" => {
            if parsed.apps.is_empty() {
                return Err(CliError::InvalidArgs(
                    "usage: goldendive trust revoke <app>...".into(),
                ));
            }
            let update = store.revoke(&parsed.apps).map_err(map_error)?;
            if json_out {
                return Ok(json!({
                    "revoked": update.removed,
                    "requested": update.input,
                    "trustedApps": update.trusted,
                })
                .to_string());
            }
            Ok(update
                .input
                .iter()
                .map(|app| {
                    if has_case_insensitive(&update.removed, app) {
                        format!("revoked: {app}")
                    } else {
                        format!("{app} was not allowed")
                    }
                })
                .collect::<Vec<_>>()
                .join("\n"))
        }
        other => Err(CliError::InvalidArgs(format!(
            "unknown trust action '{other}'"
        ))),
    }
}
