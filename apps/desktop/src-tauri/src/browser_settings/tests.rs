use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::BrowserSettingsService;

static NEXT_TEMP: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let id = NEXT_TEMP.fetch_add(1, Ordering::SeqCst);
        let path = PathBuf::from(format!(
            "/tmp/gd-browser-settings-{}-{label}-{id}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        Self(path)
    }

    fn path(&self) -> PathBuf {
        self.0.join("browsers.json")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn service(temp: &TempDir) -> BrowserSettingsService {
    BrowserSettingsService::with_path(temp.path())
}

fn browsers(view: &serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
    view["browsers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| (entry["id"].as_str().unwrap().to_string(), entry.clone()))
        .collect()
}

#[test]
fn defaults_all_enabled_and_roundtrips_switches() {
    let temp = TempDir::new("defaults");
    let service = service(&temp);
    let view = service.view().unwrap();
    assert_eq!(view["failClosed"], false);
    assert_eq!(view["browsers"].as_array().unwrap().len(), 6);
    assert!(view["browsers"]
        .as_array()
        .unwrap()
        .iter()
        .all(|entry| entry["enabled"] == true));
    assert_eq!(view["firstUseAck"], false);
    assert_eq!(view["firstUsePrompt"], true);
    assert_eq!(view["mcpBrowserControl"]["granted"], false);

    let updated = service.set_browser("chrome", false).unwrap();
    assert_eq!(browsers(&updated)["chrome"]["enabled"], false);
    assert_eq!(browsers(&updated)["safari"]["enabled"], true);
    let mode = std::fs::metadata(temp.path()).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);

    let reloaded = service.view().unwrap();
    assert_eq!(browsers(&reloaded)["chrome"]["enabled"], false);
    let reenabled = service.set_browser("chrome", true).unwrap();
    assert_eq!(browsers(&reenabled)["chrome"]["enabled"], true);
}

#[test]
fn first_use_and_mcp_grant_are_app_source_writes() {
    let temp = TempDir::new("grant");
    let service = service(&temp);
    let acked = service.acknowledge_first_use().unwrap();
    assert_eq!(acked["firstUseAck"], true);
    assert_eq!(acked["firstUsePrompt"], false);
    let granted = service.set_mcp_grant(true).unwrap();
    assert_eq!(granted["mcpBrowserControl"]["granted"], true);
    assert!(granted["mcpBrowserControl"]["grantedAt"].as_str().is_some());
    let revoked = service.set_mcp_grant(false).unwrap();
    assert_eq!(revoked["mcpBrowserControl"]["granted"], false);
    assert_eq!(
        revoked["mcpBrowserControl"]["grantedAt"],
        serde_json::Value::Null
    );
}

#[test]
fn invalid_browser_and_corrupt_config_fail_closed() {
    let temp = TempDir::new("invalid");
    let service = service(&temp);
    let error = service.set_browser("netscape", true).unwrap_err();
    assert_eq!(error.status, 400);
    assert_eq!(error.code, "invalid_browser");

    std::fs::write(temp.path(), b"{not json").unwrap();
    std::fs::set_permissions(temp.path(), std::fs::Permissions::from_mode(0o600)).unwrap();
    let view = service.view().unwrap();
    assert_eq!(view["failClosed"], true);
    assert_eq!(view["firstUsePrompt"], true);
    assert_eq!(view["mcpBrowserControl"]["granted"], false);
    assert!(view["configError"].as_str().unwrap().contains("invalid"));
    assert!(view["browsers"]
        .as_array()
        .unwrap()
        .iter()
        .all(|entry| entry["enabled"] == false));
    let error = service.set_browser("safari", true).unwrap_err();
    assert_eq!(error.code, "browser_config_corrupt");
    assert_eq!(error.status, 500);
    let ack_error = service.acknowledge_first_use().unwrap_err();
    assert_eq!(ack_error.code, "browser_config_corrupt");
    let grant_error = service.set_mcp_grant(true).unwrap_err();
    assert_eq!(grant_error.code, "browser_config_corrupt");
}

#[test]
fn missing_state_path_returns_structured_unavailable_error() {
    let service = BrowserSettingsService::without_path();
    let error = service.view().unwrap_err();
    assert_eq!(error.status, 503);
    assert_eq!(error.code, "browser_settings_unavailable");
}
