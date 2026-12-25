#![allow(dead_code)]
#![allow(unused_imports)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use gd_cli::update::download::{download_artifact, DownloadReport};
use gd_cli::update::http::HttpOptions;
use gd_cli::update::staging::{state_path, write_state, UpdateState};
use gd_cli::update::SignatureVerifier;
use gd_cli::CliError;

use super::{range_response, ManifestFixture, TestServer};
use crate::support::TempDir;

pub fn update_cli(home: &Path, args: &[String], keys: Option<&str>) -> (i32, String, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_goldendive"));
    cmd.arg("update")
        .args(args)
        .arg("--home")
        .arg(home)
        .env_remove("GOLDENDIVE_UPDATE_PUBLIC_KEYS")
        .env_remove("GOLDENDIVE_UPDATE_MANIFEST_URL")
        .env_remove("GOLDENDIVE_MCP_TOKEN")
        .env_remove("GOLDENDIVE_HELPER_TOKEN");
    if let Some(keys) = keys {
        cmd.env("GOLDENDIVE_UPDATE_PUBLIC_KEYS", keys);
    }
    let out = cmd.output().expect("run goldendive");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

pub fn apply_cli(
    home: &Path,
    manifest: &Path,
    state: &Path,
    install: Option<&Path>,
    extra: &[&str],
    keys: Option<&str>,
) -> (i32, String, String) {
    let mut args: Vec<String> = vec![
        "apply".into(),
        "--manifest".into(),
        manifest.display().to_string(),
        "--state-dir".into(),
        state.display().to_string(),
    ];
    if let Some(install) = install {
        args.extend(["--install-dir".to_string(), install.display().to_string()]);
    }
    args.extend(extra.iter().map(|value| (*value).to_string()));
    update_cli(home, &args, keys)
}

pub fn rollback_cli(home: &Path, state: &Path, extra: &[&str]) -> (i32, String, String) {
    let mut args: Vec<String> = vec![
        "rollback".into(),
        "--state-dir".into(),
        state.display().to_string(),
    ];
    args.extend(extra.iter().map(|value| (*value).to_string()));
    update_cli(home, &args, None)
}

pub fn write_manifest(
    temp: &TempDir,
    name: &str,
    version: &str,
    artifact: &[u8],
    url: &str,
) -> PathBuf {
    let fixture = ManifestFixture::new(version, artifact, url);
    let path = temp.join(name);
    std::fs::write(&path, fixture.signed_json()).unwrap();
    path
}

pub fn seed_install(install: &Path) {
    std::fs::create_dir_all(install.join("bin")).unwrap();
    std::fs::write(install.join("bin/app"), b"version-one").unwrap();
}

pub fn seed_state(state_dir: &Path, install: &Path, version: &str) {
    write_state(
        state_dir,
        &UpdateState {
            current_version: version.into(),
            previous_version: None,
            install_dir: install.display().to_string(),
            rollback_path: None,
            updated_at_unix: 0,
            sha256: None,
        },
    )
    .unwrap();
}

pub fn fast_http() -> HttpOptions {
    HttpOptions {
        timeout: Duration::from_secs(5),
        connect_timeout: Duration::from_secs(2),
        max_attempts: 3,
        retry_backoff: Duration::from_millis(1),
    }
}

pub fn dl(
    server: &TestServer,
    size: u64,
    sha: &str,
    dest: &Path,
) -> Result<DownloadReport, CliError> {
    download_artifact(&server.url("/a.tar"), size, sha, dest, &fast_http())
}

pub fn range_server(body: Vec<u8>) -> TestServer {
    let body = std::sync::Arc::new(body);
    TestServer::start(move |info| range_response(body.as_slice(), info.range.as_deref()))
}

#[cfg(unix)]
pub fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}
