use std::path::Path;

use gd_config::{Config, ProcessEnv, SecretEnv};
use gd_platform::{helper_candidates, PlatformKind, StatePaths};

/// Build a local diagnostic report (no secrets printed) for a home + platform.
pub fn doctor_for(home: &Path, platform: PlatformKind) -> String {
    doctor_with_candidates(home, platform, helper_candidates(home, platform, None))
}

fn doctor_with_candidates(
    home: &Path,
    platform: PlatformKind,
    candidates: Vec<std::path::PathBuf>,
) -> String {
    let paths = StatePaths::for_home(home, platform);
    let mut lines = vec![
        format!("protocol={}", gd_protocol::PROTOCOL_ID),
        format!("platform={platform:?}"),
        format!("config_dir={}", paths.config_dir.display()),
        format!("state_dir={}", paths.state_dir.display()),
    ];
    let config_path = paths.config_dir.join("config.json");
    if config_path.is_file() {
        match Config::from_file(&config_path).map_err(|e| e.message().to_string()) {
            Ok(cfg) => {
                lines.push(format!(
                    "ok: config parsed ({} provider(s))",
                    cfg.providers.len()
                ));
                for provider in &cfg.providers {
                    let key = provider
                        .api_key_env
                        .as_deref()
                        .map(|name| ProcessEnv.get(name).is_some_and(|v| !v.trim().is_empty()))
                        .unwrap_or(false);
                    lines.push(format!(
                        "provider={} model={} key_configured={key}",
                        provider.name, provider.model
                    ));
                }
            }
            Err(e) => lines.push(format!("fail: config.json invalid: {e}")),
        }
    } else {
        lines.push(format!(
            "warn: no config at {} (defaults in use)",
            config_path.display()
        ));
    }
    let helper = candidates.into_iter().find(|p| p.is_file());
    match helper {
        Some(path) => lines.push(format!("ok: native helper found at {}", path.display())),
        None => lines.push("warn: native helper not installed".into()),
    }
    if paths.state_dir.is_dir() {
        lines.push("ok: state directory exists".into());
    } else {
        lines.push("warn: state directory missing (created on first run)".into());
    }
    lines.join("\n")
}

/// Diagnostic report for the current user/home.
pub fn report() -> String {
    let Some(paths) = StatePaths::current() else {
        return "doctor: cannot resolve home directory".into();
    };
    let home = paths
        .config_dir
        .parent()
        .and_then(|p| p.parent())
        .unwrap_or(Path::new("."))
        .to_path_buf();
    doctor_for(&home, PlatformKind::current())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn temp_home() -> PathBuf {
        let id = NEXT.fetch_add(1, Ordering::SeqCst);
        let p = std::env::temp_dir().join(format!("gd-cli-doctor-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn reports_missing_config_and_helper_as_warnings() {
        let home = temp_home();
        let out = doctor_with_candidates(&home, PlatformKind::Macos, Vec::new());
        assert!(out.contains("protocol=goldendive.protocol.v1"));
        assert!(out.contains("warn: no config"));
        assert!(out.contains("warn: native helper not installed"));
        assert!(out.contains("warn: state directory missing"));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn validates_config_and_never_prints_key_values() {
        let home = temp_home();
        let cfg_dir = home.join(".config/goldendive");
        fs::create_dir_all(&cfg_dir).unwrap();
        fs::write(
            cfg_dir.join("config.json"),
            r#"{"providers":[{"name":"demo","base_url":"https://example.test/v1","model":"m","api_key_env":"GD_TEST_UNSET_KEY_123"}]}"#,
        )
        .unwrap();
        let helper = home.join(
            "Applications/Goldendive.app/Contents/Helpers/GoldendiveNative.app/Contents/MacOS/GoldendiveNative",
        );
        fs::create_dir_all(helper.parent().unwrap()).unwrap();
        fs::write(&helper, b"bin").unwrap();
        std::env::set_var("GD_TEST_UNSET_KEY_123", "super-secret-value");
        let out = doctor_with_candidates(&home, PlatformKind::Macos, vec![helper.clone()]);
        std::env::remove_var("GD_TEST_UNSET_KEY_123");
        assert!(out.contains("ok: config parsed (1 provider(s))"));
        assert!(out.contains("provider=demo model=m key_configured=true"));
        assert!(!out.contains("super-secret-value"));
        assert!(out.contains("ok: native helper found"));
        fs::write(cfg_dir.join("config.json"), "{bad").unwrap();
        let bad = doctor_with_candidates(&home, PlatformKind::Macos, vec![helper]);
        assert!(bad.contains("fail: config.json invalid"));
        let _ = fs::remove_dir_all(&home);
    }
}
