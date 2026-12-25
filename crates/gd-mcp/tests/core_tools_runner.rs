mod support;

use gd_mcp::core_tools::{AppleScriptRunner, RunnerError, RunnerRequest, SystemRunner};

fn request(program: &'static str, args: &[&str], timeout_ms: u64, cap: usize) -> RunnerRequest {
    RunnerRequest {
        program,
        args: args.iter().map(|arg| (*arg).to_string()).collect(),
        timeout_ms,
        max_output_bytes: cap,
    }
}

#[test]
fn system_runner_passes_argv_without_shell_and_reports_spawn_errors() {
    let runner = SystemRunner;
    #[cfg(unix)]
    let (program, args) = ("/bin/echo", vec!["hello", "world"]);
    #[cfg(windows)]
    let (program, args) = ("cmd.exe", vec!["/C", "echo hello world"]);
    let output = runner
        .run(&request(program, &args, 5_000, 1024))
        .expect("echo");
    assert_eq!(output.status, 0);
    assert_eq!(output.stdout.trim(), "hello world");
    assert!(output.stderr.is_empty());
    assert!(!output.stdout_truncated && !output.stderr_truncated);

    #[cfg(unix)]
    let missing_program = "/nonexistent-gd-runner";
    #[cfg(windows)]
    let missing_program = "Z:\\nonexistent-gd-runner.exe";
    let missing = runner.run(&request(missing_program, &[], 5_000, 1024));
    assert!(matches!(missing, Err(RunnerError::Spawn(_))));
}

#[cfg(unix)]
#[test]
fn system_runner_enforces_timeout_and_output_cap() {
    let runner = SystemRunner;
    let timed = runner.run(&request("/bin/sleep", &["2"], 50, 1024));
    assert_eq!(timed, Err(RunnerError::Timeout));

    let big = "a".repeat(4096);
    let capped = runner.run(&request("/bin/echo", &[&big], 5_000, 64));
    assert_eq!(capped, Err(RunnerError::OutputLimit));

    let exact = runner.run(&request("/bin/echo", &["hello"], 5_000, 6));
    assert_eq!(exact.unwrap().stdout, "hello\n");
    let over = runner.run(&request("/bin/echo", &["hello"], 5_000, 5));
    assert_eq!(over, Err(RunnerError::OutputLimit));
    let fits = runner.run(&request("/bin/echo", &["hello"], 5_000, 64));
    assert_eq!(fits.unwrap().status, 0);
}
