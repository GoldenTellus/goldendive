mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use common::{request, FakeHelper};
use gd_protocol::Mode;
use goldendive_desktop_lib::session::planner::ModelLinePlanner;
use goldendive_desktop_lib::session::{DesktopTaskRuntime, SessionService, TaskState};

struct FakeModelPlanner {
    result: Result<String, String>,
    calls: AtomicUsize,
}

impl FakeModelPlanner {
    fn new(result: Result<&str, &str>) -> Arc<Self> {
        Arc::new(Self {
            result: result.map(str::to_string).map_err(str::to_string),
            calls: AtomicUsize::new(0),
        })
    }
}

impl ModelLinePlanner for FakeModelPlanner {
    fn plan_lines(&self, _instruction: &str, _mode: Mode) -> Result<String, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.result.clone()
    }
}

#[test]
fn injected_model_planner_handles_prose_and_control_lines_are_filtered() {
    let helper = FakeHelper::start("model-ok");
    let planner = FakeModelPlanner::new(Ok("click 10 20\ndone \"summary\"\n"));
    let runtime = DesktopTaskRuntime::from_helper_socket(Some(helper.path()), None)
        .with_model_planner(planner.clone());
    let service = SessionService::new(runtime);
    let task = service
        .submit_task(request("please click the button", "dry-run"))
        .expect("model-planned task");
    assert_eq!(task.status, TaskState::Done);
    assert_eq!(task.steps.len(), 1);
    assert_eq!(task.steps[0].tool, "click");
    assert_eq!(planner.calls.load(Ordering::SeqCst), 1);
    assert_eq!(helper.ops(), vec!["health"]);
}

#[test]
fn deterministic_line_commands_do_not_call_the_model_planner() {
    let helper = FakeHelper::start("model-skip");
    let planner = FakeModelPlanner::new(Err("must not be called"));
    let runtime = DesktopTaskRuntime::from_helper_socket(Some(helper.path()), None)
        .with_model_planner(planner.clone());
    let service = SessionService::new(runtime);
    let task = service
        .submit_task(request("click 10 20", "dry-run"))
        .expect("line plan");
    assert_eq!(task.status, TaskState::Done);
    assert_eq!(planner.calls.load(Ordering::SeqCst), 0);
}

#[test]
fn model_failures_are_structured_503_planner_unavailable() {
    for result in [
        Err("provider unavailable"),
        Ok(""),
        Ok("click 10"),
        Ok("done \"nothing\""),
    ] {
        let helper = FakeHelper::start("model-fail");
        let planner = FakeModelPlanner::new(result);
        let runtime = DesktopTaskRuntime::from_helper_socket(Some(helper.path()), None)
            .with_model_planner(planner);
        let service = SessionService::new(runtime);
        let error = service
            .submit_task(request("please click the button", "dry-run"))
            .expect_err("model failure must not fabricate success");
        assert_eq!(error.status, 503, "{result:?}");
        assert_eq!(error.code, "planner_unavailable", "{result:?}");
        assert!(!error.message.is_empty());
        assert!(service.task_history().expect("history").entries.is_empty());
        assert!(helper.ops().iter().all(|op| op == "health"));
    }
}

#[test]
fn model_disallowed_command_is_rejected_not_executed() {
    let helper = FakeHelper::start("model-disallowed");
    let planner = FakeModelPlanner::new(Ok("drag 1 2 3 4"));
    let runtime = DesktopTaskRuntime::from_helper_socket(Some(helper.path()), None)
        .with_model_planner(planner);
    let service = SessionService::new(runtime);
    let error = service
        .submit_task(request("please drag the window", "background"))
        .expect_err("disallowed plan");
    assert_eq!(error.status, 400);
    assert_eq!(error.code, "invalid_args");
    assert!(!helper.ops().contains(&"drag".to_string()));
}

#[test]
fn missing_provider_config_or_key_is_planner_unavailable_without_network() {
    let missing =
        std::env::temp_dir().join(format!("gd-ds-missing-config-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&missing);
    let helper = FakeHelper::start("model-config-missing");
    let runtime = DesktopTaskRuntime::from_helper_socket(Some(helper.path()), None)
        .with_config_path(missing.clone());
    let service = SessionService::new(runtime);
    let error = service
        .submit_task(request("please click the button", "dry-run"))
        .expect_err("missing config");
    assert_eq!(error.status, 503);
    assert_eq!(error.code, "planner_unavailable");
    assert!(error.message.contains("provider config"));

    let dir = std::env::temp_dir().join(format!("gd-ds-config-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("config dir");
    let config = dir.join("config.json");
    let env_name = format!("GD_DESKTOP_TEST_MISSING_KEY_{}", std::process::id());
    std::fs::write(
        &config,
        format!(
            r#"{{"providers":[{{"name":"demo","base_url":"https://example.test/v1","model":"m","api_key_env":"{env_name}"}}],"provider":"demo"}}"#
        ),
    )
    .expect("write config");
    let helper = FakeHelper::start("model-config-nokey");
    let runtime =
        DesktopTaskRuntime::from_helper_socket(Some(helper.path()), None).with_config_path(config);
    let service = SessionService::new(runtime);
    let error = service
        .submit_task(request("please click the button", "dry-run"))
        .expect_err("missing key");
    assert_eq!(error.status, 503);
    assert_eq!(error.code, "planner_unavailable");
    assert!(error.message.contains(&env_name), "{}", error.message);
    let _ = std::fs::remove_dir_all(&dir);
}
