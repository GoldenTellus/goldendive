//! Fake runner and temp-home helpers for core tool tests.
#![allow(dead_code)]
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use gd_mcp::core_tools::{
    AppleScriptRunner, CommandOutput, CoreBackend, CoreToolsExecutor, RunnerError, RunnerRequest,
};
use gd_mcp::{dispatch, CoreToolHandler, ToolError, ToolResult};
use serde_json::Value;

type Handler = Arc<dyn Fn(&RunnerRequest) -> Result<CommandOutput, RunnerError> + Send + Sync>;

#[derive(Clone)]
pub struct FakeRunner {
    calls: Arc<Mutex<Vec<RunnerRequest>>>,
    responses: Arc<Mutex<VecDeque<Result<CommandOutput, RunnerError>>>>,
    handler: Option<Handler>,
}

impl FakeRunner {
    pub fn new(responses: Vec<Result<CommandOutput, RunnerError>>) -> Self {
        Self {
            calls: Arc::new(Mutex::new(Vec::new())),
            responses: Arc::new(Mutex::new(responses.into())),
            handler: None,
        }
    }

    pub fn outputs(outputs: Vec<CommandOutput>) -> Self {
        Self::new(outputs.into_iter().map(Ok).collect())
    }

    pub fn with_handler(
        handler: impl Fn(&RunnerRequest) -> Result<CommandOutput, RunnerError> + Send + Sync + 'static,
    ) -> Self {
        Self {
            calls: Arc::new(Mutex::new(Vec::new())),
            responses: Arc::new(Mutex::new(VecDeque::new())),
            handler: Some(Arc::new(handler)),
        }
    }

    pub fn push(&self, response: Result<CommandOutput, RunnerError>) {
        self.responses.lock().unwrap().push_back(response);
    }

    pub fn calls(&self) -> Vec<RunnerRequest> {
        self.calls.lock().unwrap().clone()
    }
}

impl AppleScriptRunner for FakeRunner {
    fn run(&self, request: &RunnerRequest) -> Result<CommandOutput, RunnerError> {
        self.calls.lock().unwrap().push(request.clone());
        if let Some(handler) = &self.handler {
            return handler(request);
        }
        self.responses
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| {
                panic!(
                    "unexpected runner call: program={} args={:?}",
                    request.program, request.args
                )
            })
    }
}

pub fn ok(stdout: &str) -> Result<CommandOutput, RunnerError> {
    Ok(CommandOutput::success(stdout))
}

pub fn fail(status: i32, stderr: &str) -> Result<CommandOutput, RunnerError> {
    Ok(CommandOutput::failure(status, stderr))
}

pub fn runner_error(error: RunnerError) -> Result<CommandOutput, RunnerError> {
    Err(error)
}

pub fn executor(runner: &FakeRunner, home: &Path) -> CoreToolsExecutor {
    CoreToolsExecutor::new(Arc::new(runner.clone())).with_home(home)
}

static HOME_SEQ: AtomicU64 = AtomicU64::new(0);

pub struct TempHome {
    pub home: PathBuf,
}

impl TempHome {
    pub fn new(label: &str) -> Self {
        let seq = HOME_SEQ.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "gd-core-tools-{label}-{}-{seq}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("Desktop")).unwrap();
        fs::create_dir_all(root.join("Documents")).unwrap();
        let home = fs::canonicalize(&root).unwrap_or(root);
        Self { home }
    }

    pub fn desktop(&self) -> PathBuf {
        self.home.join("Desktop")
    }

    pub fn documents(&self) -> PathBuf {
        self.home.join("Documents")
    }

    pub fn file(&self, path: &str, contents: &str) -> PathBuf {
        let target = self.home.join(path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&target, contents).unwrap();
        target
    }
}

impl Drop for TempHome {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.home);
    }
}

pub fn call(handler: &CoreToolHandler, name: &str, args: Value) -> ToolResult {
    dispatch(handler, name, &args)
}

pub fn error_code(result: &ToolResult) -> String {
    assert!(result.is_error, "expected error, got: {}", result.content);
    result.structured_content.as_ref().unwrap()["error"]["code"]
        .as_str()
        .unwrap()
        .to_string()
}

pub fn error_code_from_result(result: &Result<Value, ToolError>) -> &'static str {
    match result {
        Ok(value) => panic!("expected error, got: {value}"),
        Err(error) => error.code,
    }
}

pub fn execute(exec: &CoreToolsExecutor, action: &str, input: Value) -> Result<Value, ToolError> {
    CoreBackend::execute(exec, action, &input)
}

pub fn is_shell_program(program: &str) -> bool {
    let name = Path::new(program)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(program);
    matches!(
        name,
        "sh" | "bash" | "zsh" | "dash" | "fish" | "cmd" | "powershell"
    )
}

pub fn assert_static_argv_safe(calls: &[RunnerRequest]) {
    for call in calls {
        assert!(
            !is_shell_program(call.program),
            "shell program: {}",
            call.program
        );
        assert!(
            !call.args.iter().any(|arg| arg == "-c"),
            "shell -c flag in {:?}",
            call.args
        );
        assert!(
            matches!(
                call.program,
                "/usr/bin/osascript" | "/usr/bin/shortcuts" | "/usr/bin/mdls" | "/usr/bin/textutil"
            ),
            "unexpected program: {}",
            call.program
        );
        assert!(call.timeout_ms > 0);
        assert!(call.max_output_bytes > 0 && call.max_output_bytes <= 512 * 1024);
    }
}
