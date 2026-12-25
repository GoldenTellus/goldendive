//! `goldendive token`: create/list/grant/revoke-app/revoke per-client MCP tokens.
#![forbid(unsafe_code)]

use gd_mcp::{TokenError, TokenStore};
use serde_json::json;

use crate::args::split_flag;
use crate::config;
use crate::CliError;

pub fn help() -> String {
    [
        "usage: goldendive token create <label> [--app APP]... [--json] [--home DIR]",
        "       goldendive token list [--json] [--home DIR]",
        "       goldendive token grant <id|name> <app>... [--app APP]... [--json] [--home DIR]",
        "       goldendive token revoke-app <id|name> <app>... [--app APP]... [--json] [--home DIR]",
        "       goldendive token revoke <id|name> [--json] [--home DIR]",
        "manage per-client bearer tokens for /mcp with explicit app allowlists",
        "  --app APP   app identifier to allow (repeatable; wildcards and high-risk apps refused)",
        "  --json      machine-readable output (create includes the one-time secret field)",
        "  --home DIR  resolve state paths under DIR (default: user home)",
        "secrets are printed once on create; tokens.json stores only SHA-256 hashes (0600)",
        "list never prints secrets or hashes; empty allowlists deny all apps",
    ]
    .join("\n")
}

struct Parsed {
    action: Option<String>,
    pos: Vec<String>,
    apps: Vec<String>,
    json: bool,
    home: Option<String>,
}

fn parse(args: &[String]) -> Result<Parsed, CliError> {
    let mut parsed = Parsed {
        action: None,
        pos: Vec::new(),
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
                other => {
                    return Err(CliError::InvalidArgs(format!("unknown flag {other}")));
                }
            }
        } else if arg.starts_with('-') && arg != "-" {
            return Err(CliError::InvalidArgs(format!("unknown option: {arg}")));
        } else if parsed.action.is_none() {
            parsed.action = Some(arg.clone());
        } else {
            parsed.pos.push(arg.clone());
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

fn apps_display(apps: &[String]) -> String {
    if apps.is_empty() {
        "(none)".into()
    } else {
        apps.join(", ")
    }
}

fn usage_error() -> CliError {
    CliError::InvalidArgs("usage: goldendive token create|list|grant|revoke-app|revoke ...".into())
}

pub fn run(args: &[String]) -> Result<String, CliError> {
    let parsed = parse(args)?;
    let action = parsed.action.as_deref().ok_or_else(usage_error)?;
    let paths = config::resolve_paths(parsed.home.as_deref())?;
    let store = TokenStore::for_state_paths(&paths);
    let json_out = parsed.json;
    match action {
        "create" => {
            if parsed.pos.len() != 1 {
                return Err(CliError::InvalidArgs(
                    "usage: goldendive token create <label> [--app APP]... [--json]".into(),
                ));
            }
            let created = store
                .create(&parsed.pos[0], &parsed.apps)
                .map_err(map_error)?;
            if json_out {
                return Ok(json!({
                    "token": created.token,
                    "id": created.record.id,
                    "name": created.record.name,
                    "allowedApps": created.record.allowed_apps,
                    "createdAt": created.record.created_at,
                })
                .to_string());
            }
            Ok(format!(
                "created: {} ({})\ntoken:   {}\napps:    {}",
                created.record.id,
                created.record.name,
                created.token,
                apps_display(&created.record.allowed_apps)
            ))
        }
        "list" => {
            if !parsed.pos.is_empty() || !parsed.apps.is_empty() {
                return Err(CliError::InvalidArgs(
                    "usage: goldendive token list [--json]".into(),
                ));
            }
            let list = store.list().map_err(map_error)?;
            if json_out {
                return serde_json::to_string(&list)
                    .map_err(|error| CliError::Io(format!("serialize failed: {error}")));
            }
            if list.is_empty() {
                return Ok("(no tokens)".into());
            }
            Ok(list
                .iter()
                .map(|token| {
                    format!(
                        "{}  {}  apps=[{}]  created={}",
                        token.id,
                        token.name,
                        apps_display(&token.allowed_apps),
                        token.created_at
                    )
                })
                .collect::<Vec<_>>()
                .join("\n"))
        }
        "grant" | "revoke-app" => {
            if parsed.pos.is_empty() {
                return Err(CliError::InvalidArgs(format!(
                    "usage: goldendive token {action} <id|name> <app>... [--app APP]..."
                )));
            }
            let token_ref = parsed.pos[0].clone();
            let mut apps: Vec<String> = parsed.pos[1..].to_vec();
            apps.extend(parsed.apps.iter().cloned());
            if apps.is_empty() {
                return Err(CliError::InvalidArgs(
                    "at least one app identifier is required".into(),
                ));
            }
            let updated = if action == "grant" {
                store.grant(&token_ref, &apps)
            } else {
                store.revoke_app(&token_ref, &apps)
            }
            .map_err(map_error)?;
            if json_out {
                return serde_json::to_string(&updated)
                    .map_err(|error| CliError::Io(format!("serialize failed: {error}")));
            }
            Ok(format!(
                "updated: {} ({}) apps=[{}]",
                updated.id,
                updated.name,
                apps_display(&updated.allowed_apps)
            ))
        }
        "revoke" => {
            if parsed.pos.len() != 1 || !parsed.apps.is_empty() {
                return Err(CliError::InvalidArgs(
                    "usage: goldendive token revoke <id|name>".into(),
                ));
            }
            let revoked = store.revoke(&parsed.pos[0]).map_err(map_error)?;
            if json_out {
                return Ok(json!({
                    "revoked": revoked.revoked,
                    "id": revoked.id,
                    "name": revoked.name,
                })
                .to_string());
            }
            if revoked.revoked {
                Ok(format!(
                    "revoked: {} ({})",
                    revoked.id,
                    revoked.name.unwrap_or_default()
                ))
            } else {
                Ok(format!(
                    "revoked: {} (not found; nothing to do)",
                    revoked.id
                ))
            }
        }
        other => Err(CliError::InvalidArgs(format!(
            "unknown token action '{other}'"
        ))),
    }
}
