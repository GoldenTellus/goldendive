//! Small shared argument-parsing helpers for the CLI commands.
#![forbid(unsafe_code)]

use crate::CliError;

/// Split `--flag=value` and `--flag` forms. Returns `None` for positional args.
pub fn split_flag(arg: &str) -> Option<(&str, Option<&str>)> {
    if !arg.starts_with("--") || arg == "--" {
        return None;
    }
    match arg.split_once('=') {
        Some((flag, value)) => Some((flag, Some(value))),
        None => Some((arg, None)),
    }
}

/// Take a flag value from `--flag value` or `--flag=value`.
pub fn option_value(
    args: &[String],
    index: &mut usize,
    inline: Option<&str>,
    flag: &str,
) -> Result<String, CliError> {
    if let Some(value) = inline {
        return Ok(value.to_string());
    }
    *index += 1;
    args.get(*index)
        .cloned()
        .ok_or_else(|| CliError::InvalidArgs(format!("missing value for {flag}")))
}

pub fn is_help(arg: &str) -> bool {
    matches!(arg, "-h" | "--help")
}

pub fn parse_mode(value: &str) -> Result<gd_protocol::Mode, CliError> {
    match value {
        "dry-run" | "dry_run" | "dryrun" => Ok(gd_protocol::Mode::DryRun),
        "guide" => Ok(gd_protocol::Mode::Guide),
        "background" => Ok(gd_protocol::Mode::Background),
        "drive" => Ok(gd_protocol::Mode::Drive),
        other => Err(CliError::InvalidArgs(format!(
            "unknown mode '{other}' (expected dry-run, guide, background or drive)"
        ))),
    }
}

/// Parse a non-negative integer, rejecting negatives, overflow and junk.
pub fn parse_u64(value: &str, flag: &str) -> Result<u64, CliError> {
    value
        .parse::<u64>()
        .map_err(|_| CliError::InvalidArgs(format!("{flag} must be a non-negative integer")))
}

pub fn parse_u16(value: &str, flag: &str) -> Result<u16, CliError> {
    value
        .parse::<u16>()
        .map_err(|_| CliError::InvalidArgs(format!("{flag} must be a port number 0-65535")))
}

pub fn parse_usize(value: &str, flag: &str) -> Result<usize, CliError> {
    value
        .parse::<usize>()
        .map_err(|_| CliError::InvalidArgs(format!("{flag} must be a positive integer")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_flag_handles_both_forms_and_positionals() {
        assert_eq!(split_flag("--dir"), Some(("--dir", None)));
        assert_eq!(split_flag("--dir=/tmp/x"), Some(("--dir", Some("/tmp/x"))));
        assert_eq!(split_flag("--flag="), Some(("--flag", Some(""))));
        assert_eq!(split_flag("-v"), None);
        assert_eq!(split_flag("--"), None);
        assert_eq!(split_flag("foo"), None);
    }

    #[test]
    fn option_value_reads_inline_or_next() {
        let args: Vec<String> = vec!["--dir".into(), "/tmp/a".into()];
        let mut i = 0usize;
        assert_eq!(
            option_value(&args, &mut i, None, "--dir").unwrap(),
            "/tmp/a"
        );
        let mut i = 0usize;
        assert_eq!(
            option_value(&args, &mut i, Some("/tmp/b"), "--dir").unwrap(),
            "/tmp/b"
        );
        let mut i = 1usize;
        assert!(option_value(&args, &mut i, None, "--dir").is_err());
    }

    #[test]
    fn numeric_and_mode_parsers_reject_bad_input() {
        assert_eq!(parse_u16("0", "--port").unwrap(), 0);
        assert!(parse_u16("70000", "--port").is_err());
        assert!(parse_u16("-1", "--port").is_err());
        assert_eq!(parse_u64("5", "--max-turns").unwrap(), 5);
        assert!(parse_u64("x", "--max-turns").is_err());
        assert_eq!(parse_usize("50", "--lines").unwrap(), 50);
        assert!(parse_mode("bogus").is_err());
        assert_eq!(parse_mode("dry-run").unwrap(), gd_protocol::Mode::DryRun);
        assert_eq!(
            parse_mode("background").unwrap(),
            gd_protocol::Mode::Background
        );
        assert!(is_help("-h") && is_help("--help") && !is_help("help"));
    }
}
