//! `goldendive mcp`: stdio (JSONL) MCP bridge to the real handler and helper runtime.
#![forbid(unsafe_code)]

use std::io::{BufRead, Write};
use std::path::PathBuf;

use gd_mcp::{CoreToolHandler, McpServer, RuntimeBackend};
use gd_protocol::Mode;

use crate::args::{self, split_flag};
use crate::config::{self, load_config, resolve_paths_path};
use crate::runtime;
use crate::CliError;

pub fn help() -> String {
    [
        "usage: goldendive mcp [--helper-socket PATH] [--no-helper] [--mode MODE]",
        "       [--readonly] [--config PATH] [--home DIR]",
        "serve MCP JSON-RPC 2.0 over newline-delimited stdin/stdout (JSONL); stdout is protocol-only",
        "  --helper-socket PATH  native helper Unix socket (default: state_dir/native.sock)",
        "  --no-helper           run without a runtime backend (runtime tools return structured errors)",
        "  --mode MODE           dry-run (default) | guide | background | drive",
        "  --readonly            refuse mutating steps at the handler boundary",
        "  --config PATH         explicit config.json (default: config_dir/config.json)",
        "  --home DIR            resolve config/state paths under DIR",
        "A model planner is not wired into this binary; run_task returns capability_unavailable",
        "unless a planner is added by a higher-level runtime.",
    ]
    .join("\n")
}

#[derive(Clone)]
pub struct McpOptions {
    pub helper_socket: Option<PathBuf>,
    pub helper_disabled: bool,
    pub helper_token: Option<String>,
    pub mode: Mode,
    pub readonly: bool,
    pub config_path: Option<PathBuf>,
    pub home: Option<PathBuf>,
}

impl Default for McpOptions {
    fn default() -> Self {
        Self {
            helper_socket: None,
            helper_disabled: false,
            helper_token: None,
            mode: Mode::DryRun,
            readonly: false,
            config_path: None,
            home: None,
        }
    }
}

pub fn build_handler(options: &McpOptions) -> Result<CoreToolHandler, CliError> {
    let paths = resolve_paths_path(options.home.as_deref())?;
    let (cfg, _, _) = load_config(options.config_path.as_deref(), &paths)?;
    let probe = CoreToolHandler::new();
    let catalog = probe.catalog().clone();
    let mut handler = CoreToolHandler::from_config(catalog, &cfg)
        .with_mode(options.mode)
        .with_readonly(options.readonly)
        .with_browser_controller(std::sync::Arc::new(gd_mcp::BrowserController::new(
            gd_mcp::BrowserPolicy::for_state_paths(&paths),
        )));
    if !options.helper_disabled {
        let socket = options
            .helper_socket
            .clone()
            .or_else(|| config::helper_socket(None, &paths));
        if let Some(socket) = socket {
            let backend: std::sync::Arc<dyn RuntimeBackend> =
                std::sync::Arc::new(runtime::live_backend(&socket, options.helper_token.clone()));
            handler = handler.with_backend(backend);
        }
    }
    Ok(handler)
}

/// Serve JSONL MCP on an injected reader/writer (used by tests and the CLI).
pub fn serve_io<R: BufRead, W: Write>(
    options: &McpOptions,
    reader: R,
    writer: W,
) -> Result<(), CliError> {
    let handler = build_handler(options)?;
    let server = McpServer::new(&handler);
    gd_mcp::transport::serve_jsonl(&server, reader, writer)
        .map_err(|error| CliError::Io(format!("mcp stdio failed: {error}")))
}

pub fn parse_options(args: &[String]) -> Result<McpOptions, CliError> {
    let mut options = McpOptions::default();
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if let Some((flag, inline)) = split_flag(arg) {
            match flag {
                "--helper-socket" => {
                    options.helper_socket = Some(PathBuf::from(args::option_value(
                        args,
                        &mut i,
                        inline,
                        "--helper-socket",
                    )?));
                }
                "--no-helper" => {
                    if inline.is_some() {
                        return Err(CliError::InvalidArgs("--no-helper takes no value".into()));
                    }
                    options.helper_disabled = true;
                }
                "--mode" => {
                    let value = args::option_value(args, &mut i, inline, "--mode")?;
                    options.mode = args::parse_mode(&value)?;
                }
                "--readonly" => {
                    if inline.is_some() {
                        return Err(CliError::InvalidArgs("--readonly takes no value".into()));
                    }
                    options.readonly = true;
                }
                "--config" => {
                    options.config_path = Some(PathBuf::from(args::option_value(
                        args, &mut i, inline, "--config",
                    )?));
                }
                "--home" => {
                    options.home = Some(PathBuf::from(args::option_value(
                        args, &mut i, inline, "--home",
                    )?));
                }
                other => return Err(CliError::InvalidArgs(format!("unknown flag {other}"))),
            }
        } else {
            return Err(CliError::InvalidArgs(format!("unexpected argument {arg}")));
        }
        i += 1;
    }
    if options.helper_disabled && options.helper_socket.is_some() {
        return Err(CliError::InvalidArgs(
            "--helper-socket cannot be combined with --no-helper".into(),
        ));
    }
    Ok(options)
}

pub fn run(args: &[String]) -> Result<String, CliError> {
    let mut options = parse_options(args)?;
    let paths = resolve_paths_path(options.home.as_deref())?;
    if !options.helper_disabled && options.helper_socket.is_none() {
        options.helper_socket = config::helper_socket(None, &paths);
    }
    options.helper_token = config::helper_token();
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    serve_io(&options, stdin.lock(), stdout.lock())?;
    Ok(String::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::io::Cursor;
    use std::path::PathBuf;

    fn temp_home(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "gd-cli-mcp-{}-{}-{name}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn parse_lines(out: &[u8]) -> Vec<Value> {
        String::from_utf8(out.to_vec())
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    #[test]
    fn stdio_dispatch_without_helper_reports_unavailable_honestly() {
        let home = temp_home("nohelper");
        let options = McpOptions {
            helper_disabled: true,
            home: Some(home.clone()),
            ..McpOptions::default()
        };
        let input = concat!(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"status","arguments":{}}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"run_task","arguments":{"text":"click 1 2"}}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"list_apps","arguments":{}}}"#,
            "\n",
        );
        let mut out = Vec::new();
        serve_io(&options, Cursor::new(input.as_bytes()), &mut out).unwrap();
        let lines = parse_lines(&out);
        assert_eq!(lines.len(), 5);
        assert_eq!(lines[0]["result"]["serverInfo"]["name"], "goldendive");
        assert_eq!(lines[1]["result"]["tools"].as_array().unwrap().len(), 16);
        assert_eq!(lines[2]["result"]["isError"], true);
        assert_eq!(
            lines[2]["result"]["structuredContent"]["error"]["code"],
            "capability_unavailable"
        );
        assert_eq!(lines[3]["result"]["isError"], true);
        assert_eq!(
            lines[3]["result"]["structuredContent"]["error"]["code"],
            "capability_unavailable"
        );
        assert_eq!(lines[4]["result"]["isError"], false);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn option_parsing_and_errors() {
        let opts = parse_options(&[
            "--mode".into(),
            "guide".into(),
            "--readonly".into(),
            "--no-helper".into(),
        ])
        .unwrap();
        assert_eq!(opts.mode, Mode::Guide);
        assert!(opts.readonly);
        assert!(opts.helper_disabled);
        assert!(matches!(
            parse_options(&["--bogus".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            parse_options(&[
                "--helper-socket".into(),
                "/tmp/x".into(),
                "--no-helper".into()
            ]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            parse_options(&["--mode".into(), "bogus".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            parse_options(&["extra".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        let home = temp_home("config");
        let cfg = resolve_paths_path(Some(&home)).unwrap().config_dir;
        std::fs::create_dir_all(&cfg).unwrap();
        std::fs::write(cfg.join("config.json"), "{bad").unwrap();
        let err = build_handler(&McpOptions {
            helper_disabled: true,
            home: Some(home.clone()),
            ..McpOptions::default()
        })
        .err()
        .unwrap();
        assert!(matches!(err, CliError::Config(_)));
        assert!(!err.to_string().contains("{bad"));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn invalid_json_line_returns_protocol_error_and_continues() {
        let home = temp_home("badline");
        let options = McpOptions {
            helper_disabled: true,
            home: Some(home.clone()),
            ..McpOptions::default()
        };
        let input = concat!(
            "not json\n",
            r#"{"jsonrpc":"2.0","id":9,"method":"ping"}"#,
            "\n"
        );
        let mut out = Vec::new();
        serve_io(&options, Cursor::new(input.as_bytes()), &mut out).unwrap();
        let lines = parse_lines(&out);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["error"]["code"], gd_mcp::jsonrpc::PARSE_ERROR);
        assert_eq!(lines[1]["result"], json!({}));
        let _ = std::fs::remove_dir_all(&home);
    }
}
