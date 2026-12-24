//! CLI argument handling (Phase 1 skeleton).
#![forbid(unsafe_code)]

pub mod doctor;
pub mod traces;
use gd_protocol::{PROTOCOL_ID, SESSION_PATH};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliError {
    UnknownCommand(String),
    NotImplemented(&'static str),
    InvalidArgs(String),
    Io(String),
}

impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CliError::UnknownCommand(c) => write!(f, "unknown command: {c}"),
            CliError::NotImplemented(c) => write!(f, "{c} is not implemented yet"),
            CliError::InvalidArgs(m) => write!(f, "invalid arguments: {m}"),
            CliError::Io(m) => write!(f, "io error: {m}"),
        }
    }
}

pub fn run(args: &[String]) -> Result<String, CliError> {
    let Some(cmd) = args.first().map(String::as_str) else {
        return Ok(usage());
    };
    match cmd {
        "-h" | "--help" | "help" => Ok(usage()),
        "-V" | "--version" => Ok(format!("goldendive {}", env!("CARGO_PKG_VERSION"))),
        "status" => Ok(format!(
            "protocol={PROTOCOL_ID} path={SESSION_PATH} status=phase1-skeleton"
        )),
        "doctor" => Ok(doctor::report()),
        "traces" => traces::run(&args[1..]),
        "serve" | "mcp" | "run" | "stop" | "queue" | "logs" | "models" | "update" => Err(
            CliError::NotImplemented(Box::leak(cmd.to_string().into_boxed_str())),
        ),
        other => Err(CliError::UnknownCommand(other.into())),
    }
}

pub fn usage() -> String {
    [
        "goldendive — unified desktop AI agent",
        "usage: goldendive <command>",
        "commands: status, doctor, serve, mcp, run, stop, traces, queue, logs, models, update",
        "         help, --version",
    ]
    .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_and_status_and_unknown() {
        assert!(run(&["--version".into()]).unwrap().contains("goldendive"));
        assert!(run(&["status".into()])
            .unwrap()
            .contains("goldendive.protocol.v1"));
        assert!(matches!(
            run(&["bogus".into()]),
            Err(CliError::UnknownCommand(_))
        ));
        assert!(matches!(
            run(&["serve".into()]),
            Err(CliError::NotImplemented(_))
        ));
        assert!(run(&[]).unwrap().contains("usage"));
    }
}
