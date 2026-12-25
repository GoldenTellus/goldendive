//! goldendive CLI command surface and shared error/exit-code contract.
#![forbid(unsafe_code)]

pub mod args;
pub mod bench;
pub mod browsers;
pub mod channel;
pub mod config;
pub mod doctor;
pub mod http_client;
pub mod logs;
pub mod mcp;
pub mod models;
pub mod queue;
pub mod run;
pub mod runtime;
pub mod serve;
pub mod status;
pub mod stop;
pub mod token;
pub mod traces;
pub mod trust;
pub mod update;

use serde_json::json;

/// Stable CLI error categories and process exit codes.
///
/// Exit codes: 0 ok, 1 runtime/IO error, 2 invalid arguments/unknown command,
/// 3 unavailable (helper/server/feature), 4 conflict, 5 unauthorized.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliError {
    UnknownCommand(String),
    NotImplemented(&'static str),
    InvalidArgs(String),
    Io(String),
    Config(String),
    Unavailable(String),
    Conflict(String),
    Unauthorized(String),
    Control {
        status: u16,
        code: String,
        message: String,
    },
    Domain {
        code: String,
        message: String,
    },
    /// A command produced a structured report but must still exit non-zero (e.g. no measurements).
    Report {
        exit_code: i32,
        code: String,
        message: String,
        output: String,
    },
}

impl CliError {
    pub fn exit_code(&self) -> i32 {
        match self {
            CliError::UnknownCommand(_) | CliError::InvalidArgs(_) => 2,
            CliError::Unavailable(_) | CliError::NotImplemented(_) => 3,
            CliError::Conflict(_) => 4,
            CliError::Unauthorized(_) => 5,
            CliError::Control { status, .. } => match status {
                400 | 422 => 2,
                401 | 403 => 5,
                409 => 4,
                404 | 501 | 503 => 3,
                _ => 1,
            },
            CliError::Domain { code, .. } => match code.as_str() {
                "invalid_args" => 2,
                "queue_full" | "duplicate_slot" => 4,
                _ => 1,
            },
            CliError::Io(_) | CliError::Config(_) => 1,
            CliError::Report { exit_code, .. } => *exit_code,
        }
    }

    pub fn code(&self) -> String {
        match self {
            CliError::UnknownCommand(_) => "unknown_command".into(),
            CliError::NotImplemented(_) => "not_implemented".into(),
            CliError::InvalidArgs(_) => "invalid_args".into(),
            CliError::Io(_) => "io".into(),
            CliError::Config(_) => "config".into(),
            CliError::Unavailable(_) => "unavailable".into(),
            CliError::Conflict(_) => "conflict".into(),
            CliError::Unauthorized(_) => "unauthorized".into(),
            CliError::Control { code, .. } => code.clone(),
            CliError::Domain { code, .. } => code.clone(),
            CliError::Report { code, .. } => code.clone(),
        }
    }

    /// Structured error line used by `--json` commands on stderr.
    pub fn to_json(&self) -> String {
        let value = json!({
            "error": {
                "code": self.code(),
                "message": self.to_string(),
                "exit_code": self.exit_code(),
            }
        });
        value.to_string()
    }

    pub fn control(status: u16, body: &serde_json::Value) -> Self {
        let code = body
            .pointer("/error/code")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("control_error")
            .to_string();
        let message = body
            .pointer("/error/message")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| format!("control plane returned HTTP {status}"));
        CliError::Control {
            status,
            code,
            message,
        }
    }

    pub fn domain(error: gd_core::CoreError) -> Self {
        CliError::Domain {
            code: error.code.to_string(),
            message: error.message,
        }
    }
}

impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CliError::UnknownCommand(c) => write!(f, "unknown command: {c}"),
            CliError::NotImplemented(c) => write!(f, "{c} is not implemented yet"),
            CliError::InvalidArgs(m) => write!(f, "invalid arguments: {m}"),
            CliError::Io(m) => write!(f, "io error: {m}"),
            CliError::Config(m) => write!(f, "config error: {m}"),
            CliError::Unavailable(m) => write!(f, "unavailable: {m}"),
            CliError::Conflict(m) => write!(f, "conflict: {m}"),
            CliError::Unauthorized(m) => write!(f, "unauthorized: {m}"),
            CliError::Control {
                status,
                code,
                message,
            } => write!(f, "control plane error (HTTP {status} {code}): {message}"),
            CliError::Domain { code, message } => write!(f, "{code}: {message}"),
            CliError::Report { message, .. } => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for CliError {}

pub fn run(args: &[String]) -> Result<String, CliError> {
    let Some(cmd) = args.first().map(String::as_str) else {
        return Ok(usage());
    };
    let rest = &args[1..];
    if rest.iter().any(|arg| args::is_help(arg)) {
        if let Some(help) = command_help(cmd) {
            return Ok(help);
        }
    }
    match cmd {
        "-h" | "--help" | "help" => {
            if let Some(topic) = rest.first() {
                command_help(topic).ok_or_else(|| CliError::UnknownCommand(topic.clone()))
            } else {
                Ok(usage())
            }
        }
        "-V" | "--version" | "version" => Ok(format!("goldendive {}", env!("CARGO_PKG_VERSION"))),
        "status" => status::run(rest),
        "doctor" => doctor::run(rest),
        "bench" => bench::run(rest),
        "traces" => traces::run(rest),
        "logs" => logs::run(rest),
        "models" => models::run(rest),
        "queue" => queue::run(rest),
        "serve" => serve::run(rest),
        "mcp" => mcp::run(rest),
        "run" => run::run(rest),
        "stop" => stop::run(rest),
        "token" => token::run(rest),
        "trust" => trust::run(rest),
        "channel" => channel::run(rest),
        "browsers" => browsers::run(rest),
        "update" => update::run(rest),
        other => Err(CliError::UnknownCommand(other.into())),
    }
}

fn command_help(topic: &str) -> Option<String> {
    Some(match topic {
        "status" => status::help(),
        "doctor" => doctor::help(),
        "bench" => bench::help(),
        "traces" => traces::help(),
        "logs" => logs::help(),
        "models" => models::help(),
        "queue" => queue::help(),
        "serve" => serve::help(),
        "mcp" => mcp::help(),
        "run" => run::help(),
        "stop" => stop::help(),
        "token" => token::help(),
        "trust" => trust::help(),
        "channel" => channel::help(),
        "browsers" => browsers::help(),
        "update" => update::help(),
        "help" | "--help" | "-h" => usage(),
        _ => return None,
    })
}

pub fn usage() -> String {
    [
        "goldendive — unified desktop AI agent",
        "usage: goldendive <command> [options]",
        "commands: status, doctor, bench, serve, mcp, run, stop, traces, logs, queue, models, token, trust, channel, browsers, update",
        "         help [command], version",
        "exit codes: 0 ok, 1 runtime/io, 2 invalid args, 3 unavailable, 4 conflict, 5 unauthorized",
        "all commands accept --json where applicable; use 'goldendive help <command>' for details",
    ]
    .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_level_version_status_help_and_unknown() {
        assert!(run(&["--version".into()]).unwrap().contains("goldendive"));
        assert!(run(&["version".into()]).unwrap().contains("goldendive"));
        assert!(run(&["status".into()])
            .unwrap()
            .contains(gd_protocol::PROTOCOL_ID));
        assert!(matches!(
            run(&["bogus".into()]),
            Err(CliError::UnknownCommand(_))
        ));
        assert!(run(&[]).unwrap().contains("usage"));
        assert!(run(&["help".into()]).unwrap().contains("usage"));
        assert!(run(&["help".into(), "queue".into()])
            .unwrap()
            .contains("queue"));
    }

    #[test]
    fn help_flag_works_for_every_command_and_exit_codes_are_stable() {
        for cmd in [
            "status", "doctor", "bench", "serve", "mcp", "run", "stop", "traces", "logs", "queue",
            "models", "token", "trust", "channel", "browsers", "update",
        ] {
            let out = run(&[cmd.into(), "--help".into()]).unwrap();
            assert!(out.contains("usage: goldendive"), "{cmd}: {out}");
        }
        assert_eq!(
            run(&["bogus".into()]).unwrap_err().exit_code(),
            2,
            "unknown command"
        );
        assert_eq!(
            run(&["queue".into(), "--bogus".into()])
                .unwrap_err()
                .exit_code(),
            2,
            "bad args"
        );
        assert_eq!(CliError::Unavailable("x".into()).exit_code(), 3);
        assert_eq!(CliError::Conflict("x".into()).exit_code(), 4);
        assert_eq!(CliError::Unauthorized("x".into()).exit_code(), 5);
        assert_eq!(CliError::Io("x".into()).exit_code(), 1);
        assert!(run(&["--bogus".into(), "--json".into()])
            .unwrap_err()
            .to_json()
            .contains("exit_code"));
    }
}
