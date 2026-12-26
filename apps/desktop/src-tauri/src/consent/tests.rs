use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use gd_core::FakeExecutor;
use serde_json::json;

use super::{ConsentService, DISCLOSURE_VERSION};
use crate::session::{SessionService, SubmitTaskRequest, TaskState};

static NEXT_TEMP: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let id = NEXT_TEMP.fetch_add(1, Ordering::SeqCst);
        let path = PathBuf::from(format!(
            "/tmp/gd-consent-{}-{label}-{id}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        Self(path)
    }

    fn consent_path(&self) -> PathBuf {
        self.0.join("state").join("consent.json")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn service(temp: &TempDir) -> ConsentService {
    ConsentService::with_path(temp.consent_path())
}

fn write_raw(path: &Path, value: &serde_json::Value, mode: u32) {
    let dir = path.parent().unwrap();
    std::fs::create_dir_all(dir).unwrap();
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    let text = format!("{}\n", serde_json::to_string_pretty(value).unwrap());
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn missing_and_recorded_consent_status_and_revoke() {
    let temp = TempDir::new("status");
    let service = service(&temp);
    let missing = service.status();
    assert!(!missing.recorded && !missing.valid);
    assert_eq!(missing.state, "missing");

    let recorded = service
        .record(
            vec![
                "DashScope.Aliyuncs.com".into(),
                "dashscope.aliyuncs.com".into(),
                "api.openai.com".into(),
            ],
            DISCLOSURE_VERSION,
        )
        .unwrap();
    assert!(recorded.recorded && recorded.valid);
    assert_eq!(recorded.state, "ok");
    assert_eq!(
        recorded.recipients,
        vec!["api.openai.com", "dashscope.aliyuncs.com"]
    );
    assert_eq!(recorded.disclosure_version, DISCLOSURE_VERSION);
    assert_eq!(
        recorded.agreed_at_ms,
        recorded.agreed_at_ms.map(|v| v.max(1))
    );

    let mode = std::fs::metadata(temp.consent_path())
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600);

    let revoked = service.revoke().unwrap();
    assert_eq!(revoked.state, "missing");
    assert!(!revoked.valid);
    assert!(!temp.consent_path().exists());
    assert_eq!(service.revoke().unwrap().state, "missing");
}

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
fn consent_file_fail_closed_on_symlink_loose_permissions_and_tamper() {
    let temp = TempDir::new("tamper");
    let service = service(&temp);
    let path = temp.consent_path();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::set_permissions(
        path.parent().unwrap(),
        std::fs::Permissions::from_mode(0o700),
    )
    .unwrap();
    let real = temp.0.join("real.json");
    write_raw(
        &real,
        &json!({
            "schemaVersion": 1,
            "acknowledged": true,
            "disclosureVersion": 1,
            "recipients": [],
            "agreedAtMs": 1
        }),
        0o600,
    );
    std::os::unix::fs::symlink(&real, &path).unwrap();
    let view = service.status();
    assert!(!view.valid);
    assert_eq!(view.state, "invalid");
    assert!(view.error.unwrap_or_default().contains("symlink"));
    let error = service.record(vec![], DISCLOSURE_VERSION).unwrap_err();
    assert_eq!(error.code, "insecure_consent_file");
    std::fs::remove_file(&path).unwrap();

    write_raw(
        &path,
        &json!({
            "schemaVersion": 1,
            "acknowledged": true,
            "disclosureVersion": 1,
            "recipients": ["api.openai.com"],
            "agreedAtMs": 1
        }),
        0o644,
    );
    let view = service.status();
    assert!(!view.valid);
    assert_eq!(view.state, "invalid");
    assert!(view.error.unwrap_or_default().contains("owner-only"));

    write_raw(
        &path,
        &json!({
            "schemaVersion": 1,
            "acknowledged": true,
            "disclosureVersion": 1,
            "recipients": ["api.openai.com"],
            "agreedAtMs": 1,
            "extra": true
        }),
        0o600,
    );
    let view = service.status();
    assert!(!view.valid);
    assert_eq!(view.state, "invalid");
    assert!(view
        .error
        .unwrap_or_default()
        .contains("invalid consent JSON"));

    write_raw(
        &path,
        &json!({
            "schemaVersion": 1,
            "acknowledged": true,
            "disclosureVersion": 0,
            "recipients": [],
            "agreedAtMs": 1
        }),
        0o600,
    );
    let view = service.status();
    assert!(!view.valid);
    assert_eq!(view.state, "stale_version");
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

#[test]
fn consent_state_dir_fail_closed_when_symlink_or_loose() {
    let temp = TempDir::new("state-dir");
    let real = temp.0.join("real-state");
    std::fs::create_dir_all(&real).unwrap();
    std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o700)).unwrap();
    write_raw(
        &real.join("consent.json"),
        &json!({
            "schemaVersion": 1,
            "acknowledged": true,
            "disclosureVersion": 1,
            "recipients": [],
            "agreedAtMs": 1
        }),
        0o600,
    );
    let state = temp.0.join("state");
    std::os::unix::fs::symlink(&real, &state).unwrap();
    let service = ConsentService::with_path(state.join("consent.json"));
    let view = service.status();
    assert!(!view.valid);
    assert_eq!(view.state, "invalid");
    assert!(view.error.unwrap_or_default().contains("symlink"));
    let error = service.record(vec![], DISCLOSURE_VERSION).unwrap_err();
    assert_eq!(error.code, "insecure_state_dir");
    std::fs::remove_file(&state).unwrap();

    std::fs::create_dir_all(&state).unwrap();
    std::fs::set_permissions(&state, std::fs::Permissions::from_mode(0o755)).unwrap();
    write_raw(
        &state.join("consent.json"),
        &json!({
            "schemaVersion": 1,
            "acknowledged": true,
            "disclosureVersion": 1,
            "recipients": [],
            "agreedAtMs": 1
        }),
        0o600,
    );
    std::fs::set_permissions(&state, std::fs::Permissions::from_mode(0o755)).unwrap();
    let view = service.status();
    assert!(!view.valid);
    assert_eq!(view.state, "invalid");
    assert!(view.error.unwrap_or_default().contains("owner-only"));
    let error = service.record(vec![], DISCLOSURE_VERSION).unwrap_err();
    assert_eq!(error.code, "insecure_state_dir");
}

#[test]
fn revoke_removes_unsafe_symlink_without_following_target() {
    let temp = TempDir::new("revoke-symlink");
    let service = service(&temp);
    let path = temp.consent_path();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::set_permissions(
        path.parent().unwrap(),
        std::fs::Permissions::from_mode(0o700),
    )
    .unwrap();
    let target = temp.0.join("target.json");
    write_raw(&target, &json!({"keep": true}), 0o600);
    std::os::unix::fs::symlink(&target, &path).unwrap();
    let revoked = service.revoke().unwrap();
    assert_eq!(revoked.state, "missing");
    assert!(!path.exists());
    assert!(target.exists());
}
