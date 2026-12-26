use std::sync::Arc;

use gd_core::FakeExecutor;

use super::*;
use crate::consent::DISCLOSURE_VERSION;
use crate::session::{SessionService, SubmitTaskRequest, TaskState};

#[test]
fn consent_rejects_invalid_recipients_and_wrong_disclosure_version() {
    let temp = TempDir::new("invalid-input");
    let service = service(&temp);
    let stale = service
        .record(vec!["api.openai.com".into()], 0)
        .unwrap_err();
    assert_eq!(stale.status, 400);
    assert_eq!(stale.code, "disclosure_version_mismatch");

    for bad in [
        vec!["".to_string()],
        vec!["bad host".to_string()],
        vec!["evil/path".to_string()],
        vec!["user@example.com".to_string()],
        vec!["*".to_string()],
        vec!["api..openai.com".to_string()],
        vec!["-bad.openai.com".to_string()],
        vec!["bad-.openai.com".to_string()],
        vec!["api.openai.com.".to_string()],
        vec!["api_openai.com".to_string()],
        vec!["api.openai.com:443".to_string()],
        vec!["x".repeat(254)],
        vec!["a".to_string(); 33],
    ] {
        let error = service.record(bad, DISCLOSURE_VERSION).unwrap_err();
        assert_eq!(error.code, "invalid_recipients", "error={error:?}");
    }
    assert!(!temp.consent_path().exists());
}

#[test]
fn session_submit_requires_consent_then_allows_recorded_consent() {
    let temp = TempDir::new("gate");
    let consent = Arc::new(service(&temp));
    let service =
        SessionService::from_executor(Arc::new(FakeExecutor::new())).with_consent(consent.clone());
    let request = SubmitTaskRequest {
        instruction: "click 10 20".into(),
        mode: Some("dry-run".into()),
        ..SubmitTaskRequest::default()
    };
    let blocked = service.submit_task(request.clone()).unwrap_err();
    assert_eq!(blocked.status, 403);
    assert_eq!(blocked.code, "consent_required");

    consent
        .record(vec!["api.openai.com".into()], DISCLOSURE_VERSION)
        .unwrap();
    let task = service.submit_task(request).unwrap();
    assert_eq!(task.status, TaskState::Done);
    assert_eq!(task.mode, "dry-run");

    std::fs::set_permissions(temp.consent_path(), std::fs::Permissions::from_mode(0o644)).unwrap();
    let blocked_tampered = service
        .submit_task(SubmitTaskRequest {
            instruction: "click 10 20".into(),
            mode: Some("dry-run".into()),
            ..SubmitTaskRequest::default()
        })
        .unwrap_err();
    assert_eq!(blocked_tampered.code, "consent_required");

    consent.revoke().unwrap();
    let blocked_again = service
        .submit_task(SubmitTaskRequest {
            instruction: "click 10 20".into(),
            mode: Some("dry-run".into()),
            ..SubmitTaskRequest::default()
        })
        .unwrap_err();
    assert_eq!(blocked_again.code, "consent_required");
}
