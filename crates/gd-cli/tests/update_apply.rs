mod support;

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gd_cli::update::download::download_artifact;
use gd_cli::update::engine::{load_signed_manifest, ApplyRequest, ManifestSource, UpdateEngine};
use gd_cli::update::http::HttpOptions;
use gd_cli::update::staging::{
    create_private_file_new, create_private_stage, read_state, state_path,
};
use gd_cli::update::tar::extract_tar;
use gd_cli::update::{RingVerifier, SignatureVerifier};
use serde_json::{json, Value};
use support::update as u;
#[cfg(unix)]
use support::update::mode;
use support::update::{
    apply_cli, dl, fast_http, range_server, rollback_cli, seed_install, seed_state, update_cli,
    write_manifest,
};
use support::TempDir;

#[test]
fn manifest_signature_valid_tamper_and_missing_fails_closed() {
    let temp = TempDir::new("sig");
    let verifier = RingVerifier::new(u::test_keys());
    let fixture = u::ManifestFixture::new("0.2.0", b"artifact", "https://updates.example/a.tar");
    let path = temp.join("manifest.json");
    std::fs::write(&path, fixture.signed_json()).unwrap();
    let load = || {
        load_signed_manifest(
            &ManifestSource::File(path.clone()),
            &verifier,
            &HttpOptions::default(),
        )
    };
    assert_eq!(load().unwrap().version, "0.2.0");
    for (field, value) in [
        ("version", json!("0.3.0")),
        ("sha256", json!("f".repeat(64))),
        ("url", json!("https://updates.example/b.tar")),
        ("size", json!(1)),
    ] {
        std::fs::write(&path, fixture.tampered_json(field, value)).unwrap();
        assert_eq!(load().unwrap_err().exit_code(), 5, "{field}");
    }
    std::fs::write(&path, fixture.unsigned_json()).unwrap();
    assert_eq!(load().unwrap_err().exit_code(), 5);
    let mut bad: Value = serde_json::from_str(&fixture.signed_json()).unwrap();
    bad["signature"] = json!(u::base64_encode(&[0u8; 64]));
    std::fs::write(&path, bad.to_string()).unwrap();
    assert_eq!(load().unwrap_err().exit_code(), 5);
    let mut unknown =
        u::ManifestFixture::new("0.2.0", b"artifact", "https://updates.example/a.tar");
    unknown.key_id = "unknown".into();
    std::fs::write(&path, unknown.signed_json()).unwrap();
    assert_eq!(load().unwrap_err().exit_code(), 5);
    let public: [u8; 32] =
        u::hex_decode("d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a")
            .try_into()
            .unwrap();
    let signature = u::hex_decode(
        "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155\
        5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b",
    );
    let mut keys = std::collections::BTreeMap::new();
    keys.insert("rfc".to_string(), public);
    let rfc = RingVerifier::new(keys);
    assert!(rfc.verify("rfc", b"", &signature).is_ok());
    assert!(rfc.verify("rfc", b"tampered", &signature).is_err());
}

#[test]
fn apply_requires_yes_and_dry_run_makes_no_writes() {
    let temp = TempDir::new("dry");
    let (state, install) = (temp.join("state"), temp.join("install"));
    let manifest = write_manifest(
        &temp,
        "manifest.json",
        "0.2.0",
        b"unused",
        "https://updates.example/a.tar",
    );
    let keys = u::public_keys_env();
    let (code, out, err) = apply_cli(
        temp.path(),
        &manifest,
        &state,
        Some(&install),
        &["--dry-run", "--json"],
        Some(&keys),
    );
    assert_eq!(code, 0, "{err}");
    let value: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        (value["dry_run"].as_bool(), value["executed"].as_bool()),
        (Some(true), Some(false))
    );
    assert_eq!(value["signature_verified"], true);
    assert_eq!(value["version"], "0.2.0");
    assert_eq!(value["code_signature"], "not_checked_dry_run");
    assert!(!state.exists() && !install.exists());
    assert!(!out.contains("updates.example"));
    let (code, _, _) = apply_cli(
        temp.path(),
        &manifest,
        &state,
        Some(&install),
        &["--json"],
        Some(&keys),
    );
    assert_eq!(code, 2);
    assert!(!state.exists() && !install.exists());
    let missing = vec![
        "apply".to_string(),
        "--yes".into(),
        "--state-dir".into(),
        state.display().to_string(),
    ];
    assert_eq!(update_cli(temp.path(), &missing, Some(&keys)).0, 2);
    assert_eq!(
        apply_cli(temp.path(), &manifest, &state, None, &["--dry-run"], None).0,
        5
    );
}

#[test]
fn apply_range_download_swaps_and_rollback_restores_previous() {
    let temp = TempDir::new("apply");
    let (state, install) = (temp.join("state"), temp.join("install"));
    seed_install(&install);
    let artifact = u::tar_file("bin/app", b"version-two");
    let server = range_server(artifact.clone());
    let manifest = write_manifest(&temp, "m.json", "0.2.0", &artifact, &server.url("/v2.tar"));
    let keys = u::public_keys_env();
    let (code, out, err) = apply_cli(
        temp.path(),
        &manifest,
        &state,
        Some(&install),
        &["--yes", "--json"],
        Some(&keys),
    );
    assert_eq!(code, 0, "{err}");
    let value: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        (
            value["executed"].as_bool(),
            value["previous_version"].as_str()
        ),
        (Some(true), Some("0.1.0"))
    );
    assert_eq!(value["download_method"], "range");
    assert!(value["download_requests"].as_u64().unwrap() >= 6);
    #[cfg(target_os = "macos")]
    assert_eq!(value["code_signature"], "skipped_non_bundle");
    #[cfg(not(target_os = "macos"))]
    assert_eq!(value["code_signature"], "skipped_unsupported_platform");
    assert_eq!(
        std::fs::read(install.join("bin/app")).unwrap(),
        b"version-two"
    );
    let requests = server.requests();
    assert!(requests.len() >= 6);
    assert!(requests.iter().all(|r| r.range.is_some()));
    let recorded = read_state(&state).unwrap().unwrap();
    assert_eq!(
        (
            recorded.current_version.as_str(),
            recorded.previous_version.as_deref()
        ),
        ("0.2.0", Some("0.1.0"))
    );
    assert!(recorded.rollback_path.is_some());
    #[cfg(unix)]
    {
        assert_eq!(mode(&state_path(&state)), 0o600);
        assert_eq!(mode(&install.join("bin/app")), 0o600);
    }
    if state.join("staging").exists() {
        assert_eq!(std::fs::read_dir(state.join("staging")).unwrap().count(), 0);
    }
    let (code, out, _) = rollback_cli(temp.path(), &state, &["--json"]);
    assert_eq!(code, 0);
    let plan: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        (plan["executed"].as_bool(), plan["rollback_ready"].as_bool()),
        (Some(false), Some(true))
    );
    assert_eq!(
        std::fs::read(install.join("bin/app")).unwrap(),
        b"version-two"
    );
    let (code, out, err) = rollback_cli(temp.path(), &state, &["--yes", "--json"]);
    assert_eq!(code, 0, "{err}");
    let restored: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        (
            restored["executed"].as_bool(),
            restored["restored_version"].as_str()
        ),
        (Some(true), Some("0.1.0"))
    );
    assert_eq!(
        std::fs::read(install.join("bin/app")).unwrap(),
        b"version-one"
    );
    let after = read_state(&state).unwrap().unwrap();
    assert_eq!(
        (
            after.current_version.as_str(),
            after.rollback_path.is_none()
        ),
        ("0.1.0", true)
    );
}

#[test]
fn apply_rejects_unsigned_tampered_replay_and_honors_force() {
    let temp = TempDir::new("replay");
    let (state, install) = (temp.join("state"), temp.join("install"));
    seed_install(&install);
    let artifact = u::tar_file("bin/app", b"v2");
    let server = range_server(artifact.clone());
    let fixture = u::ManifestFixture::new("0.2.0", &artifact, &server.url("/v2.tar"));
    let manifest = temp.join("manifest.json");
    let keys = u::public_keys_env();
    std::fs::write(&manifest, fixture.unsigned_json()).unwrap();
    assert_eq!(
        apply_cli(
            temp.path(),
            &manifest,
            &state,
            Some(&install),
            &["--yes"],
            Some(&keys)
        )
        .0,
        5
    );
    std::fs::write(&manifest, fixture.tampered_json("version", json!("0.3.0"))).unwrap();
    assert_eq!(
        apply_cli(
            temp.path(),
            &manifest,
            &state,
            Some(&install),
            &["--yes"],
            Some(&keys)
        )
        .0,
        5
    );
    assert_eq!(
        std::fs::read(install.join("bin/app")).unwrap(),
        b"version-one"
    );
    std::fs::write(&manifest, fixture.signed_json()).unwrap();
    let (code, _, err) = apply_cli(
        temp.path(),
        &manifest,
        &state,
        Some(&install),
        &["--yes"],
        Some(&keys),
    );
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        apply_cli(
            temp.path(),
            &manifest,
            &state,
            Some(&install),
            &["--yes"],
            Some(&keys)
        )
        .0,
        4
    );
    let lower = u::ManifestFixture::new("0.1.0", &artifact, &server.url("/v2.tar"));
    std::fs::write(&manifest, lower.signed_json()).unwrap();
    assert_eq!(
        apply_cli(
            temp.path(),
            &manifest,
            &state,
            Some(&install),
            &["--yes"],
            Some(&keys)
        )
        .0,
        4
    );
    let (code, _, err) = apply_cli(
        temp.path(),
        &manifest,
        &state,
        Some(&install),
        &["--yes", "--force"],
        Some(&keys),
    );
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        read_state(&state).unwrap().unwrap().current_version,
        "0.1.0"
    );
}

#[test]
fn download_range_is_concurrent_and_falls_back_to_single_stream() {
    let temp = TempDir::new("dl");
    let body: Vec<u8> = (0..600u32).map(|i| (i % 251) as u8).collect();
    let sha = u::sha256_hex(&body);
    let delayed = Arc::new(body.clone());
    let server = u::TestServer::start(move |info| {
        u::range_response(delayed.as_slice(), info.range.as_deref())
            .with_delay(Duration::from_millis(50))
    });
    let dest = temp.join("range.bin");
    let report = dl(&server, body.len() as u64, &sha, &dest).unwrap();
    assert_eq!((report.method, report.requests), ("range", 6));
    assert!(
        server.max_concurrent() >= 2,
        "max={}",
        server.max_concurrent()
    );
    assert_eq!(std::fs::read(&dest).unwrap(), body);
    #[cfg(unix)]
    assert_eq!(mode(&dest), 0o600);
    let fallback_body = body.clone();
    let fallback = u::TestServer::start(move |_| u::ResponseSpec::ok(fallback_body.clone()));
    let report = dl(&fallback, body.len() as u64, &sha, &temp.join("single.bin")).unwrap();
    assert_eq!(report.method, "single");
    assert!(report.requests >= 2);
    let log = fallback.requests();
    assert!(log.iter().any(|r| r.range.is_some()) && log.iter().any(|r| r.range.is_none()));
}

#[test]
fn download_handles_chunked_redirect_limits_404_and_retries() {
    let temp = TempDir::new("dl2");
    let body = b"abcd";
    let sha = u::sha256_hex(body);
    let chunked = u::TestServer::start(move |_| u::ResponseSpec::chunked(body.to_vec()));
    let report = dl(&chunked, 4, &sha, &temp.join("c.bin")).unwrap();
    assert_eq!((report.method, report.requests), ("single", 1));
    let redirect_ok = u::TestServer::start(move |info| {
        if info.path == "/artifact.tar" {
            u::ResponseSpec::ok(body.to_vec())
        } else {
            u::ResponseSpec::redirect("/artifact.tar")
        }
    });
    assert!(download_artifact(
        &redirect_ok.url("/start"),
        4,
        &sha,
        &temp.join("r.bin"),
        &fast_http()
    )
    .is_ok());
    assert_eq!(redirect_ok.requests().len(), 2);
    let target = u::TestServer::start(move |_| u::ResponseSpec::ok(body.to_vec()));
    let target_url = target.url("/a.tar");
    let bad = u::TestServer::start(move |_| u::ResponseSpec::redirect(&target_url));
    let err = dl(&bad, 4, &sha, &temp.join("bad.bin")).unwrap_err();
    assert_eq!((err.exit_code(), target.requests().is_empty()), (3, true));
    let oversized = u::TestServer::start(|_| u::ResponseSpec::ok(vec![0u8; 20]));
    let err = dl(&oversized, 4, &"0".repeat(64), &temp.join("o.bin")).unwrap_err();
    assert_eq!(err.exit_code(), 1);
    assert!(err.to_string().contains("exceeds"));
    let ten_server = range_server(vec![1u8; 10]);
    let err = dl(&ten_server, 10, &"0".repeat(64), &temp.join("s.bin")).unwrap_err();
    assert_eq!(err.exit_code(), 1);
    assert!(err.to_string().contains("SHA-256") && !temp.join("s.bin").exists());
    let missing = u::TestServer::start(|_| u::ResponseSpec::status(404));
    let err = dl(&missing, 4, &sha, &temp.join("m.bin")).unwrap_err();
    assert_eq!(
        (err.exit_code(), err.to_string().contains("404")),
        (3, true)
    );
    let flaky = u::TestServer::start(move |info| {
        if info.seq <= 2 {
            u::ResponseSpec::status(503)
        } else {
            u::ResponseSpec::ok(body.to_vec())
        }
    });
    let report = dl(&flaky, 4, &sha, &temp.join("t.bin")).unwrap();
    assert_eq!((report.requests, flaky.requests().len()), (3, 3));
}

#[test]
fn staging_permissions_tar_safety_and_state_mode() {
    let temp = TempDir::new("stage");
    let stage = create_private_stage(&temp.join("staging"), "stage").unwrap();
    #[cfg(unix)]
    assert_eq!(mode(&stage), 0o700);
    let archive = stage.join("artifact.tar");
    create_private_file_new(
        &archive,
        &u::tar_entries(vec![u::TarEntry::file("bin/app", b"ok")]),
    )
    .unwrap();
    #[cfg(unix)]
    assert_eq!(mode(&archive), 0o600);
    let payload = stage.join("payload");
    let summary = extract_tar(&archive, &payload).unwrap();
    assert_eq!((summary.files, summary.dirs), (1, 0));
    assert_eq!(std::fs::read(payload.join("bin/app")).unwrap(), b"ok");
    #[cfg(unix)]
    {
        assert_eq!(mode(&payload), 0o700);
        assert_eq!(mode(&payload.join("bin")), 0o700);
        assert_eq!(mode(&payload.join("bin/app")), 0o600);
    }
    for (name, entry) in [
        ("symlink.tar", u::TarEntry::symlink("link", "/etc/passwd")),
        ("traversal.tar", u::TarEntry::file("../evil", b"x")),
        ("absolute.tar", u::TarEntry::file("/etc/evil", b"x")),
    ] {
        let path = stage.join(name);
        create_private_file_new(&path, &u::tar_entries(vec![entry])).unwrap();
        assert!(
            extract_tar(&path, &stage.join(format!("p-{name}"))).is_err(),
            "{name}"
        );
    }
    let state_dir = temp.join("state");
    seed_state(&state_dir, &temp.join("install"), "0.1.0");
    #[cfg(unix)]
    assert_eq!(mode(&state_path(&state_dir)), 0o600);
}

#[test]
fn apply_hook_order_and_simulated_swap_failure_restores_previous() {
    let temp = TempDir::new("hooks");
    let (state, install) = (temp.join("state"), temp.join("install"));
    seed_install(&install);
    seed_state(&state, &install, "0.1.0");
    let artifact = u::tar_file("bin/app", b"version-two");
    let server = range_server(artifact.clone());
    let manifest = write_manifest(
        &temp,
        "manifest.json",
        "0.2.0",
        &artifact,
        &server.url("/v2.tar"),
    );
    let hooks = Arc::new(Mutex::new(Vec::new()));
    let engine = UpdateEngine::new(Box::new(u::AllowAll))
        .with_hook(Box::new(u::RecordingHook(hooks.clone())))
        .with_code_sign(Box::new(u::NoCodeSign))
        .with_http(fast_http())
        .with_current_version("0.1.0");
    let request = |manifest: &Path, install: &Path, state: &Path| ApplyRequest {
        manifest_source: ManifestSource::File(manifest.to_path_buf()),
        yes: true,
        dry_run: false,
        force: false,
        install_dir: Some(install.to_path_buf()),
        update_dir: state.to_path_buf(),
    };
    let report = engine.apply(&request(&manifest, &install, &state)).unwrap();
    assert_eq!(
        (report.executed, report.previous_version.as_deref()),
        (true, Some("0.1.0"))
    );
    assert_eq!(report.download_method, Some("range"));
    assert_eq!(*hooks.lock().unwrap(), u::expected_hook_order());
    assert_eq!(
        std::fs::read(install.join("bin/app")).unwrap(),
        b"version-two"
    );
    let fail_root = TempDir::new("swapfail");
    let (fail_state, fail_install) = (fail_root.join("state"), fail_root.join("install"));
    seed_install(&fail_install);
    seed_state(&fail_state, &fail_install, "0.1.0");
    let before = std::fs::read(state_path(&fail_state)).unwrap();
    let fail_hooks = Arc::new(Mutex::new(Vec::new()));
    let failing = UpdateEngine::new(Box::new(u::AllowAll))
        .with_hook(Box::new(u::RecordingHook(fail_hooks.clone())))
        .with_swap(Box::new(u::FailOnceSwap {
            fail_call: 1,
            calls: Default::default(),
        }))
        .with_code_sign(Box::new(u::NoCodeSign))
        .with_http(fast_http())
        .with_current_version("0.1.0");
    let err = failing
        .apply(&request(&manifest, &fail_install, &fail_state))
        .unwrap_err();
    assert!(err.to_string().contains("simulated swap failure"));
    assert_eq!(
        std::fs::read(fail_install.join("bin/app")).unwrap(),
        b"version-one"
    );
    assert_eq!(std::fs::read(state_path(&fail_state)).unwrap(), before);
    assert_eq!(*fail_hooks.lock().unwrap(), u::expected_hook_order());
    assert_eq!(
        std::fs::read_dir(fail_state.join("backups"))
            .unwrap()
            .count(),
        0
    );
    assert_eq!(
        std::fs::read_dir(fail_state.join("staging"))
            .unwrap()
            .count(),
        0
    );
}
