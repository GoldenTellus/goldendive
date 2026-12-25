use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use gd_mcp::{BrowserId, BrowserPolicy, BrowserSource, BROWSERS_FILE};
use serde_json::Value;

static NEXT: AtomicU64 = AtomicU64::new(1);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(name: &str) -> Self {
        let id = NEXT.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "gd-mcp-browser-{}-{}-{name}",
            std::process::id(),
            id
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::symlink_metadata(path)
        .expect("metadata")
        .permissions()
        .mode()
        & 0o777
}

fn policy_path(dir: &TempDir) -> PathBuf {
    dir.path().join("state").join(BROWSERS_FILE)
}

#[test]
fn defaults_hot_reload_app_only_writes_and_source_rules() {
    let dir = TempDir::new("lifecycle");
    let path = policy_path(&dir);
    let policy = BrowserPolicy::load(path.clone());
    assert_eq!(policy.path(), path.as_path());
    for browser in BrowserId::ALL {
        assert!(policy.is_enabled(browser), "{browser:?} defaults on");
    }
    assert!(!policy.mcp_allowed());
    assert!(!policy.first_use_acknowledged());
    assert!(policy.needs_first_use_prompt());
    // Command bar and delegate are exempt from the MCP grant.
    for source in [
        BrowserSource::App,
        BrowserSource::CommandBar,
        BrowserSource::Delegate,
    ] {
        assert!(policy.check(BrowserId::Chrome, source).is_ok());
    }
    let error = policy
        .check(BrowserId::Chrome, BrowserSource::Mcp)
        .unwrap_err();
    assert_eq!(error.code, "mcp_browser_off");
    assert_eq!(
        policy
            .check(BrowserId::Chrome, BrowserSource::Plugin)
            .unwrap_err()
            .code,
        "mcp_browser_off"
    );

    // App disable writes atomically with 0600 file / 0700 parent.
    policy
        .disable(BrowserId::Chrome, BrowserSource::App)
        .unwrap();
    let raw = fs::read_to_string(&path).unwrap();
    let doc: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(doc["version"], 1);
    assert_eq!(doc["browsers"]["chrome"], false);
    assert_eq!(doc["browsers"]["safari"], true);
    assert_eq!(doc["firstUseAck"], false);
    assert_eq!(doc["mcpBrowserControl"]["granted"], false);
    #[cfg(unix)]
    {
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(path.parent().unwrap()), 0o700);
    }
    assert!(!policy.is_enabled(BrowserId::Chrome));
    assert!(policy.is_enabled(BrowserId::Safari));
    // Disabled browser is off for every source, including command bar/delegate.
    for source in [
        BrowserSource::App,
        BrowserSource::CommandBar,
        BrowserSource::Delegate,
        BrowserSource::Mcp,
    ] {
        let error = policy.check(BrowserId::Chrome, source).unwrap_err();
        assert_eq!(error.code, "browser_off", "{source:?}");
    }

    // Hot reload: a second handle sees the change immediately, and the first
    // handle sees writes made through the second handle.
    let reader = BrowserPolicy::new(path.clone());
    assert!(!reader.is_enabled(BrowserId::Chrome));
    reader
        .enable(BrowserId::Chrome, BrowserSource::App)
        .unwrap();
    assert!(policy.is_enabled(BrowserId::Chrome));

    // MCP/plugin/command-bar/delegate callers cannot mutate policy.
    let before_denied = fs::read_to_string(&path).unwrap();
    for (source, result) in [
        (
            BrowserSource::Mcp,
            policy.disable(BrowserId::Safari, BrowserSource::Mcp),
        ),
        (
            BrowserSource::Plugin,
            policy.enable(BrowserId::Safari, BrowserSource::Plugin),
        ),
        (
            BrowserSource::CommandBar,
            policy.ack_first_use(BrowserSource::CommandBar),
        ),
        (
            BrowserSource::Delegate,
            policy.mcp_grant(BrowserSource::Delegate),
        ),
        (
            BrowserSource::Mcp,
            policy.revoke_mcp_grant(BrowserSource::Mcp),
        ),
    ] {
        let error = result.unwrap_err();
        assert_eq!(error.code, "browser_policy_app_only", "{source:?}");
    }
    assert!(policy.is_enabled(BrowserId::Safari));
    assert!(!policy.mcp_allowed());
    assert!(!policy.first_use_acknowledged());
    assert_eq!(fs::read_to_string(&path).unwrap(), before_denied);

    // First-use ack is persisted and hot-reloaded.
    policy.ack_first_use(BrowserSource::App).unwrap();
    assert!(policy.first_use_acknowledged());
    assert!(!policy.needs_first_use_prompt());
    assert!(reader.first_use_acknowledged());

    // Global one-time MCP grant: App-only, persisted with timestamp, revocable.
    policy.mcp_grant(BrowserSource::App).unwrap();
    assert!(policy.mcp_allowed());
    assert!(policy.check(BrowserId::Chrome, BrowserSource::Mcp).is_ok());
    assert!(policy
        .check(BrowserId::Chrome, BrowserSource::Plugin)
        .is_ok());
    let granted: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(granted["mcpBrowserControl"]["granted"], true);
    assert!(granted["mcpBrowserControl"]["grantedAt"]
        .as_str()
        .unwrap()
        .ends_with('Z'));
    assert_eq!(granted["firstUseAck"], true);

    policy.revoke_mcp_grant(BrowserSource::App).unwrap();
    assert!(!policy.mcp_allowed());
    assert_eq!(
        policy
            .check(BrowserId::Chrome, BrowserSource::Mcp)
            .unwrap_err()
            .code,
        "mcp_browser_off"
    );
    assert!(policy
        .check(BrowserId::Chrome, BrowserSource::CommandBar)
        .is_ok());
    assert!(policy
        .check(BrowserId::Chrome, BrowserSource::Delegate)
        .is_ok());
    let revoked: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(revoked["mcpBrowserControl"]["granted"], false);
    assert!(revoked["mcpBrowserControl"].get("grantedAt").is_none());

    // Source enum parsing keeps command bar/delegate distinct from MCP.
    assert_eq!(BrowserSource::parse("app"), Some(BrowserSource::App));
    assert_eq!(
        BrowserSource::parse("command-bar"),
        Some(BrowserSource::CommandBar)
    );
    assert_eq!(
        BrowserSource::parse("delegate"),
        Some(BrowserSource::Delegate)
    );
    assert_eq!(BrowserSource::parse("MCP"), Some(BrowserSource::Mcp));
    assert_eq!(BrowserSource::parse("plugin"), Some(BrowserSource::Plugin));
    assert!(BrowserSource::App.can_write_config());
    assert!(!BrowserSource::Mcp.can_write_config());
    assert!(BrowserSource::Mcp.requires_mcp_grant());
    assert!(!BrowserSource::CommandBar.requires_mcp_grant());
    assert!(!BrowserSource::Delegate.requires_mcp_grant());
    assert!(BrowserId::parse("Google-Chrome") == Some(BrowserId::Chrome));
    assert!(BrowserId::parse("safari") == Some(BrowserId::Safari));
    assert!(BrowserId::parse("firefox").is_none());
}

#[test]
fn corrupt_unreadable_and_unsupported_config_turns_all_browsers_off() {
    let dir = TempDir::new("corrupt");
    let path = policy_path(&dir);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let policy = BrowserPolicy::load(path.clone());
    assert!(policy.is_enabled(BrowserId::Chrome));

    for bad in [
        "{not json",
        r#"{"version":2,"browsers":{}}"#,
        r#"{"version":1,"bogus":true}"#,
        r#"{"version":1,"browsers":{"chrome":"yes"}}"#,
        r#"{"version":1,"browsers":{"firefox":true}}"#,
        r#"{"version":1,"mcpBrowserControl":{"granted":true,"extra":1}}"#,
    ] {
        fs::write(&path, bad).unwrap();
        for browser in BrowserId::ALL {
            assert!(!policy.is_enabled(browser), "{bad}: {browser:?}");
            let error = policy
                .check(browser, BrowserSource::CommandBar)
                .unwrap_err();
            assert_eq!(error.code, "browser_off", "{bad}: {browser:?}");
        }
        assert!(!policy.mcp_allowed());
        assert!(!policy.first_use_acknowledged());
        let status = policy.status_json();
        assert_eq!(status["failClosed"], true, "{bad}");
        assert_eq!(status["configErrorCode"], "browser_config_corrupt", "{bad}");
        let browsers = status["browsers"].as_array().unwrap();
        assert_eq!(browsers.len(), 6);
        assert!(browsers
            .iter()
            .all(|browser| browser["enabled"].as_bool() == Some(false)));
        assert_eq!(status["mcpBrowserControl"]["granted"], false);
        // Writes refuse to overwrite corrupt config (stay fail-closed).
        let error = policy
            .enable(BrowserId::Chrome, BrowserSource::App)
            .unwrap_err();
        assert_eq!(error.code, "browser_config_corrupt");
        assert_eq!(fs::read_to_string(&path).unwrap(), bad);
    }

    // Unreadable/non-regular path (a directory) also fails closed.
    let _ = fs::remove_file(&path);
    fs::create_dir_all(&path).unwrap();
    for browser in BrowserId::ALL {
        assert!(!policy.is_enabled(browser));
        assert_eq!(
            policy.check(browser, BrowserSource::App).unwrap_err().code,
            "browser_off"
        );
    }
    let status = policy.status_json();
    assert_eq!(status["failClosed"], true);
    assert_eq!(status["configErrorCode"], "browser_config_io");
    assert_eq!(
        policy
            .enable(BrowserId::Chrome, BrowserSource::App)
            .unwrap_err()
            .code,
        "browser_config_io"
    );

    // Removing the unusable path restores defaults on the next read (hot reload).
    let _ = fs::remove_dir_all(&path);
    assert!(policy.is_enabled(BrowserId::Chrome));
    assert_eq!(policy.status_json()["failClosed"], false);
}

#[test]
fn high_risk_apps_and_bundles_are_rejected_for_browser_actions() {
    let dir = TempDir::new("highrisk");
    let policy = BrowserPolicy::load(policy_path(&dir));
    for denied in [
        "com.apple.Terminal",
        "com.googlecode.iterm2",
        "com.1password.1password",
        "com.bitwarden.desktop",
        "com.apple.Passwords",
        "Com.Apple.Terminal",
        "cmd.exe",
        "mstsc.exe",
        "anydesk.exe",
    ] {
        let error = policy.check_browser_app(denied).unwrap_err();
        assert_eq!(error.code, "app_not_allowed", "{denied}");
    }
    for allowed in [
        "com.google.Chrome",
        "org.chromium.Chromium",
        "com.microsoft.edgemac",
        "com.brave.Browser",
        "company.thebrowser.Browser",
        "com.apple.Safari",
        "com.apple.Notes",
    ] {
        assert!(policy.check_browser_app(allowed).is_ok(), "{allowed}");
    }
}

#[cfg(unix)]
#[test]
fn symlinked_config_and_parent_are_refused() {
    use std::os::unix::fs::symlink;

    let dir = TempDir::new("symlink");
    let path = policy_path(&dir);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let victim = dir.path().join("victim.json");
    fs::write(&victim, "{}").unwrap();
    symlink(&victim, &path).unwrap();
    let policy = BrowserPolicy::load(path.clone());
    assert!(!policy.is_enabled(BrowserId::Chrome));
    assert_eq!(
        policy
            .check(BrowserId::Chrome, BrowserSource::CommandBar)
            .unwrap_err()
            .code,
        "browser_off"
    );
    assert_eq!(policy.status_json()["failClosed"], true);
    assert_eq!(
        policy
            .enable(BrowserId::Chrome, BrowserSource::App)
            .unwrap_err()
            .code,
        "browser_config_io"
    );
    assert_eq!(fs::read_to_string(&victim).unwrap(), "{}");

    // Symlinked parent directory is refused too (never writes outside).
    let real_parent = dir.path().join("real");
    fs::create_dir_all(&real_parent).unwrap();
    let link_parent = dir.path().join("link");
    symlink(&real_parent, &link_parent).unwrap();
    let nested = BrowserPolicy::load(link_parent.join(BROWSERS_FILE));
    assert_eq!(
        nested
            .enable(BrowserId::Chrome, BrowserSource::App)
            .unwrap_err()
            .code,
        "browser_config_io"
    );
    assert!(!real_parent.join(BROWSERS_FILE).exists());
}
