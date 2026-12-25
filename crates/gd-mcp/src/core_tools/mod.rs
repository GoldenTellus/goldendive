//! Real `core.*` action execution (scope F-04 / OS-20).
//!
//! Each tool validates its own input, performs static-argv Apple Events /
//! filesystem work and verifies a readback before reporting success. Tests
//! inject a fake [`AppleScriptRunner`] or [`CoreBackend`].
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::Value;

use crate::registry::ToolError;

mod appearance;
mod args;
mod documents;
mod error;
mod files;
mod files_rename;
mod hand_to_user;
mod keynote;
mod numbers;
mod paths;
mod pdf;
mod quicktime;
mod quicktime_frames;
mod reminders;
mod runner;
mod shortcut_plist;
mod shortcuts;

pub use hand_to_user::HandToUserState;
pub use runner::{AppleScriptRunner, CommandOutput, RunnerError, RunnerRequest, SystemRunner};

use error::{map_runner_error, not_found};
use hand_to_user::HandState;
use paths::PathGuard;

const DEFAULT_TIMEOUT_MS: u64 = 15_000;
const LONG_TIMEOUT_MS: u64 = 30_000;
const MAX_OUTPUT_BYTES: usize = 512 * 1024;

/// High-level injectable boundary used by `LiveRuntimeBackend` and MCP tests.
pub trait CoreBackend: Send + Sync {
    fn execute(&self, action_id: &str, input: &Value) -> Result<Value, ToolError>;
}

/// Real core tool executor backed by a static-argv process runner.
pub struct CoreToolsExecutor {
    runner: Arc<dyn AppleScriptRunner>,
    paths: PathGuard,
    hand: Arc<Mutex<HandState>>,
}

impl CoreToolsExecutor {
    pub fn new(runner: impl AppleScriptRunner + 'static) -> Self {
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from);
        Self {
            runner: Arc::new(runner),
            paths: PathGuard::new(home),
            hand: Arc::new(Mutex::new(HandState::default())),
        }
    }

    pub fn real() -> Self {
        Self::new(SystemRunner)
    }

    /// Override the home directory used by path guards (tests/temp home).
    pub fn with_home(mut self, home: impl Into<PathBuf>) -> Self {
        self.paths = PathGuard::new(Some(home.into()));
        self
    }

    pub fn hand_to_user_state(&self) -> HandToUserState {
        self.hand
            .lock()
            .map(|state| state.snapshot())
            .unwrap_or_default()
    }

    pub(crate) fn paths(&self) -> &PathGuard {
        &self.paths
    }

    fn run_raw(
        &self,
        program: &'static str,
        args: Vec<String>,
        timeout_ms: u64,
    ) -> Result<CommandOutput, ToolError> {
        let request = RunnerRequest {
            program,
            args,
            timeout_ms,
            max_output_bytes: MAX_OUTPUT_BYTES,
        };
        self.runner
            .run(&request)
            .map_err(|error| map_runner_error(error, program))
    }

    pub(crate) fn run_osascript(
        &self,
        script: &str,
        argv: &[String],
    ) -> Result<CommandOutput, ToolError> {
        let mut args = vec!["-e".to_string(), script.to_string(), "--".to_string()];
        args.extend(argv.iter().cloned());
        self.run_raw("/usr/bin/osascript", args, DEFAULT_TIMEOUT_MS)
    }

    pub(crate) fn run_jxa(
        &self,
        script: &str,
        argv: &[String],
        timeout_ms: u64,
    ) -> Result<CommandOutput, ToolError> {
        let mut args = vec![
            "-l".to_string(),
            "JavaScript".to_string(),
            "-e".to_string(),
            script.to_string(),
            "--".to_string(),
        ];
        args.extend(argv.iter().cloned());
        self.run_raw("/usr/bin/osascript", args, timeout_ms)
    }

    pub(crate) fn run_shortcuts(
        &self,
        argv: &[String],
        timeout_ms: u64,
    ) -> Result<CommandOutput, ToolError> {
        self.run_raw("/usr/bin/shortcuts", argv.to_vec(), timeout_ms)
    }

    pub(crate) fn run_command(
        &self,
        program: &'static str,
        argv: &[String],
        timeout_ms: u64,
    ) -> Result<CommandOutput, ToolError> {
        self.run_raw(program, argv.to_vec(), timeout_ms)
    }

    pub(crate) fn default_timeout_ms() -> u64 {
        DEFAULT_TIMEOUT_MS
    }

    pub(crate) fn long_timeout_ms() -> u64 {
        LONG_TIMEOUT_MS
    }
}

impl CoreBackend for CoreToolsExecutor {
    fn execute(&self, action_id: &str, input: &Value) -> Result<Value, ToolError> {
        match action_id {
            "core.appearance" => appearance::execute(self, input),
            "core.files" => files::execute(self, input),
            "core.reminders" => reminders::execute(self, input),
            "core.shortcuts" => shortcuts::execute(self, input),
            "core.numbers" => numbers::execute(self, input),
            "core.pages" => documents::execute(self, input, documents::DocumentApp::Pages),
            "core.textedit" => documents::execute(self, input, documents::DocumentApp::TextEdit),
            "core.quicktime" => quicktime::execute(self, input),
            "core.keynote" => keynote::execute(self, input),
            "core.hand_to_user" => hand_to_user::execute(self, input),
            other => Err(not_found(format!("unknown core action: {other}"))),
        }
    }
}

pub fn is_core_action_id(action_id: &str) -> bool {
    action_id.starts_with("core.")
}

pub(crate) fn result_value(
    action_id: &str,
    tool: &str,
    action: &str,
    summary: impl Into<String>,
    readback: Value,
) -> Value {
    serde_json::json!({
        "action_id": action_id,
        "tool": tool,
        "action": action,
        "ok": true,
        "confirmed": true,
        "summary": summary.into(),
        "readback": readback,
    })
}
