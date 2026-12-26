use super::*;
use crate::consent::DISCLOSURE_VERSION;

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
    assert!(recorded.agreed_at_ms.unwrap_or(0) > 0);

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
    let revoke_error = service.revoke().unwrap_err();
    assert_eq!(revoke_error.code, "insecure_state_dir");
    assert!(real.join("consent.json").exists());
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
