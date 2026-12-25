//! `goldendive browsers`: inspect browser switches and mutate policy as the
//! local App/owner (MCP/plugin callers can never write browser policy).
#![forbid(unsafe_code)]

use gd_mcp::{BrowserError, BrowserId, BrowserPolicy, BrowserSource};
use serde_json::Value;

use crate::args::split_flag;
use crate::config;
use crate::CliError;

pub fn help() -> String {
    [
        "usage: goldendive browsers list [--json] [--home DIR]",
        "       goldendive browsers enable <browser>... [--json] [--home DIR]",
        "       goldendive browsers disable <browser>... [--json] [--home DIR]",
        "       goldendive browsers ack [--json] [--home DIR]",
        "       goldendive browsers grant-mcp [--json] [--home DIR]",
        "       goldendive browsers revoke-mcp-grant [--json] [--home DIR]",
        "manage state_dir/browsers.json (mode 0600): per-browser switches (default enabled),",
        "first-use acknowledgement and the global one-time mcpBrowserControl grant",
        "  browsers: chrome | chromium | edge | brave | arc | safari",
        "  --json      machine-readable status object",
        "  --home DIR  resolve state paths under DIR (default: user home)",
        "corrupt/unreadable config fails closed (all browsers disabled, MCP grant off)",
        "MCP/plugin actions require grant-mcp; command bar/delegate are exempt",
    ]
    .join("\n")
}

struct Parsed {
    action: Option<String>,
    browsers: Vec<String>,
    json: bool,
    home: Option<String>,
}

fn parse(args: &[String]) -> Result<Parsed, CliError> {
    let mut parsed = Parsed {
        action: None,
        browsers: Vec::new(),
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
            parsed.browsers.push(arg.clone());
        }
        i += 1;
    }
    Ok(parsed)
}

fn map_error(error: BrowserError) -> CliError {
    match error.code {
        "invalid_args" => CliError::InvalidArgs(error.message),
        "browser_config_corrupt" => CliError::Config(error.message),
        "browser_policy_app_only" => CliError::Unauthorized(error.message),
        _ => CliError::Io(error.message),
    }
}

fn parse_browsers(raw: &[String]) -> Result<Vec<BrowserId>, CliError> {
    if raw.is_empty() {
        return Err(CliError::InvalidArgs(
            "at least one browser is required (chrome, chromium, edge, brave, arc, safari)".into(),
        ));
    }
    raw.iter()
        .map(|value| {
            BrowserId::parse(value).ok_or_else(|| {
                CliError::InvalidArgs(format!(
                    "unknown browser '{value}' (expected chrome, chromium, edge, brave, arc or safari)"
                ))
            })
        })
        .collect()
}

fn render_text(status: &Value) -> String {
    let mut lines = Vec::new();
    if status["failClosed"].as_bool() == Some(true) {
        lines.push(format!(
            "config: fail-closed ({})",
            status["configError"].as_str().unwrap_or("unreadable")
        ));
    } else {
        lines.push("config: ok".into());
    }
    if let Some(browsers) = status["browsers"].as_array() {
        for browser in browsers {
            let id = browser["id"].as_str().unwrap_or("?");
            let state = if browser["enabled"].as_bool() == Some(true) {
                "enabled"
            } else {
                "disabled"
            };
            lines.push(format!("{id}: {state}"));
        }
    }
    let mcp = if status["mcpBrowserControl"]["granted"].as_bool() == Some(true) {
        "granted"
    } else {
        "off"
    };
    lines.push(format!("mcpBrowserControl: {mcp}"));
    lines.push(format!(
        "firstUseAck: {}",
        status["firstUseAck"].as_bool().unwrap_or(false)
    ));
    lines.join("\n")
}

pub fn run(args: &[String]) -> Result<String, CliError> {
    let parsed = parse(args)?;
    let action = parsed.action.as_deref().ok_or_else(|| {
        CliError::InvalidArgs(
            "usage: goldendive browsers list|enable|disable|ack|grant-mcp|revoke-mcp-grant ..."
                .into(),
        )
    })?;
    let paths = config::resolve_paths(parsed.home.as_deref())?;
    let policy = BrowserPolicy::for_state_paths(&paths);
    let source = BrowserSource::App;
    match action {
        "list" => {
            if !parsed.browsers.is_empty() {
                return Err(CliError::InvalidArgs(
                    "usage: goldendive browsers list [--json]".into(),
                ));
            }
        }
        "enable" | "disable" => {
            let browsers = parse_browsers(&parsed.browsers)?;
            for browser in browsers {
                if action == "enable" {
                    policy.enable(browser, source).map_err(map_error)?;
                } else {
                    policy.disable(browser, source).map_err(map_error)?;
                }
            }
        }
        "ack" => {
            require_no_browsers(&parsed, "ack")?;
            policy.ack_first_use(source).map_err(map_error)?;
        }
        "grant-mcp" => {
            require_no_browsers(&parsed, "grant-mcp")?;
            policy.mcp_grant(source).map_err(map_error)?;
        }
        "revoke-mcp-grant" => {
            require_no_browsers(&parsed, "revoke-mcp-grant")?;
            policy.revoke_mcp_grant(source).map_err(map_error)?;
        }
        other => {
            return Err(CliError::InvalidArgs(format!(
                "unknown browsers action '{other}'"
            )));
        }
    }
    let status = policy.status_json();
    if parsed.json {
        Ok(status.to_string())
    } else {
        Ok(render_text(&status))
    }
}

fn require_no_browsers(parsed: &Parsed, action: &str) -> Result<(), CliError> {
    if parsed.browsers.is_empty() {
        Ok(())
    } else {
        Err(CliError::InvalidArgs(format!(
            "usage: goldendive browsers {action} [--json]"
        )))
    }
}
