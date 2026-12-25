use std::sync::{Arc, Mutex};

use gd_core::FakeExecutor;
use goldendive_desktop_lib::session::{
    SessionEventSink, SessionService, SessionStepEvent, SubmitTaskRequest,
};

#[derive(Default)]
struct CollectSink {
    events: Mutex<Vec<SessionStepEvent>>,
}

impl CollectSink {
    fn events(&self) -> Vec<SessionStepEvent> {
        self.events.lock().expect("events lock").clone()
    }
}

impl SessionEventSink for CollectSink {
    fn emit(&self, event: &SessionStepEvent) {
        self.events.lock().expect("events lock").push(event.clone());
    }
}

fn request(instruction: &str, mode: &str) -> SubmitTaskRequest {
    SubmitTaskRequest {
        instruction: instruction.into(),
        apps: Some(vec!["Safari".into()]),
        mode: Some(mode.into()),
        ..Default::default()
    }
}

#[test]
fn dry_run_streams_plan_and_step_events_without_leaking_text() {
    let sink = Arc::new(CollectSink::default());
    let service = SessionService::from_executor(Arc::new(FakeExecutor::new()));
    service.set_event_sink(sink.clone());

    let task = service
        .submit_task(request("type \"s3cr3t-token\"\nclick 10 20", "dry-run"))
        .expect("dry-run submit");
    assert_eq!(task.status.as_str(), "done");

    let events = sink.events();
    let names: Vec<&str> = events.iter().map(|event| event.event.as_str()).collect();
    assert_eq!(names.first().copied(), Some("plan_started"));
    assert_eq!(names.last().copied(), Some("plan_finished"));
    assert_eq!(
        names.iter().filter(|name| **name == "step_started").count(),
        2
    );
    assert_eq!(
        names
            .iter()
            .filter(|name| **name == "step_finished")
            .count(),
        2
    );
    assert!(events.iter().all(|event| event.task_id == task.task_id));
    assert!(events
        .iter()
        .any(|event| event.event == "step_started" && event.op.as_deref() == Some("text.type")));

    let serialized = serde_json::to_string(&events).expect("serialize events");
    assert!(!serialized.contains("s3cr3t-token"));
    assert!(!serialized.contains("10,20"));
}

#[test]
fn background_streams_confirmed_step_finished_events() {
    let sink = Arc::new(CollectSink::default());
    let service = SessionService::from_executor(Arc::new(FakeExecutor::new()));
    service.set_event_sink(sink.clone());

    let task = service
        .submit_task(request("click 10 20", "background"))
        .expect("background submit");
    assert_eq!(task.status.as_str(), "done");

    let events = sink.events();
    let finished: Vec<&SessionStepEvent> = events
        .iter()
        .filter(|event| event.event == "step_finished")
        .collect();
    assert_eq!(finished.len(), 1);
    assert_eq!(finished[0].effect.as_deref(), Some("confirmed"));
    assert_eq!(finished[0].ok, Some(true));
    assert_eq!(finished[0].index, Some(0));

    let plan = events
        .iter()
        .find(|event| event.event == "plan_finished")
        .expect("plan_finished");
    assert_eq!(plan.steps_run, Some(1));
    assert_eq!(plan.task_id, task.task_id);
}

#[test]
fn service_without_sink_still_executes() {
    let service = SessionService::from_executor(Arc::new(FakeExecutor::new()));
    let task = service
        .submit_task(request("click 10 20", "dry-run"))
        .expect("dry-run submit");
    assert_eq!(task.status.as_str(), "done");
}
