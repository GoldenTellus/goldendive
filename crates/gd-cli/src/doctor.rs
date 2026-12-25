//! `goldendive doctor` local diagnostics (no secrets printed).
#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

use gd_config::{Config, ProcessEnv, SecretEnv};
use gd_platform::{helper_candidates, PlatformKind, StatePaths};
use serde_json::json;

use crate::args::{self, split_flag};
use crate::CliError;

pub fn help() -> String {
    [
        "usage: goldendive doctor [--json] [--home DIR]",
        "report protocol, platform, config validation, provider key presence (never values),",
        "native helper discovery and state directory presence; no network or helper calls",
    ]
    .join("\n")
}

pub fn run(args: &[String]) -> Result<String, CliError> {
    let mut json = false;
    let mut home: Option<String> = None;
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if let Some((flag, inline)) = split_flag(arg) {
            match flag {
                "--json" => {
                    if inline.is_some() {
                        return Err(CliError::InvalidArgs("--json takes no value".into()));
                    }
                    json = true;
                }
                "--home" => home = Some(args::option_value(args, &mut i, inline, "--home")?),
                other => return Err(CliError::InvalidArgs(format!("unknown flag {other}"))),
            }
        } else {
            return Err(CliError::InvalidArgs(format!("unexpected argument {arg}")));
        }
        i += 1;
    }
    if let Some(home) = home {
        let home = PathBuf::from(home);
        let candidates = helper_candidates(&home, PlatformKind::current(), None);
        let diag = diagnose(&home, PlatformKind::current(), candidates);
        return Ok(if json {
            diag.to_json().to_string()
        } else {
            diag.to_text()
        });
    }
    let Some(paths) = StatePaths::current() else {
        let message = "doctor: cannot resolve home directory";
        return Ok(if json {
            json!({"error": {"code": "unavailable", "message": message}}).to_string()
        } else {
            message.to_string()
        });
    };
    let home = paths
        .config_dir
        .parent()
        .and_then(|p| p.parent())
        .unwrap_or(Path::new("."))
        .to_path_buf();
    let diag = diagnose(
        &home,
        PlatformKind::current(),
        helper_candidates(&home, PlatformKind::current(), None),
    );
    Ok(if json {
        diag.to_json().to_string()
    } else {
        diag.to_text()
    })
}

/// Build a local diagnostic report (no secrets printed) for a home + platform.
pub fn doctor_for(home: &Path, platform: PlatformKind) -> String {
    diagnose(home, platform, helper_candidates(home, platform, None)).to_text()
}

/// Diagnostic for the current user/home.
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

struct ProviderDiag {
    name: String,
    model: String,
    base_url: String,
    key_configured: bool,
}

enum ConfigDiag {
    Missing(PathBuf),
    Ok {
        path: PathBuf,
        providers: Vec<ProviderDiag>,
    },
    Invalid {
        path: PathBuf,
        message: String,
    },
}

struct Diagnosis {
    protocol: String,
    platform: PlatformKind,
    paths: StatePaths,
    config: ConfigDiag,
    helper: Option<PathBuf>,
    state_dir_exists: bool,
}

impl Diagnosis {
    fn to_text(&self) -> String {
        let mut lines = vec![
            format!("protocol={}", self.protocol),
            format!("platform={:?}", self.platform),
            format!("config_dir={}", self.paths.config_dir.display()),
            format!("state_dir={}", self.paths.state_dir.display()),
        ];
        match &self.config {
            ConfigDiag::Ok { providers, .. } => {
                lines.push(format!(
                    "ok: config parsed ({} provider(s))",
                    providers.len()
                ));
                for provider in providers {
                    lines.push(format!(
                        "provider={} model={} key_configured={}",
                        provider.name, provider.model, provider.key_configured
                    ));
                }
            }
            ConfigDiag::Invalid { message, .. } => {
                lines.push(format!("fail: config.json invalid: {message}"));
            }
            ConfigDiag::Missing(path) => {
                lines.push(format!(
                    "warn: no config at {} (defaults in use)",
                    path.display()
                ));
            }
        }
        match &self.helper {
            Some(path) => lines.push(format!("ok: native helper found at {}", path.display())),
            None => lines.push("warn: native helper not installed".into()),
        }
        if self.state_dir_exists {
            lines.push("ok: state directory exists".into());
        } else {
            lines.push("warn: state directory missing (created on first run)".into());
        }
        lines.join("\n")
    }

    fn to_json(&self) -> serde_json::Value {
        let config = match &self.config {
            ConfigDiag::Ok { path, providers } => json!({
                "status": "ok",
                "path": path.display().to_string(),
                "provider_count": providers.len(),
                "providers": providers.iter().map(|p| json!({
                    "name": p.name,
                    "model": p.model,
                    "base_url": p.base_url,
                    "key_configured": p.key_configured,
                })).collect::<Vec<_>>(),
            }),
            ConfigDiag::Invalid { path, message } => json!({
                "status": "invalid",
                "path": path.display().to_string(),
                "message": message,
            }),
            ConfigDiag::Missing(path) => json!({
                "status": "missing",
                "path": path.display().to_string(),
                "message": "defaults in use",
            }),
        };
        json!({
            "protocol": self.protocol,
            "platform": format!("{:?}", self.platform),
            "config_dir": self.paths.config_dir.display().to_string(),
            "state_dir": self.paths.state_dir.display().to_string(),
            "config": config,
            "helper": {
                "found": self.helper.is_some(),
                "path": self.helper.as_ref().map(|p| p.display().to_string()),
            },
            "state_dir_exists": self.state_dir_exists,
        })
    }
}

fn diagnose(home: &Path, platform: PlatformKind, candidates: Vec<PathBuf>) -> Diagnosis {
    let paths = StatePaths::for_home(home, platform);
    let config_path = paths.config_dir.join("config.json");
    let config = if config_path.is_file() {
        match Config::from_file(&config_path) {
            Ok(cfg) => ConfigDiag::Ok {
                path: config_path.clone(),
                providers: cfg
                    .providers
                    .iter()
                    .map(|provider| ProviderDiag {
                        name: provider.name.clone(),
                        model: provider.model.clone(),
                        base_url: provider.base_url.clone(),
                        key_configured: provider
                            .api_key_env
                            .as_deref()
                            .map(|name| ProcessEnv.get(name).is_some_and(|v| !v.trim().is_empty()))
                            .unwrap_or(false),
                    })
                    .collect(),
            },
            Err(error) => ConfigDiag::Invalid {
                path: config_path.clone(),
                message: error.message().to_string(),
            },
        }
    } else {
        ConfigDiag::Missing(config_path)
    };
    let helper = candidates.into_iter().find(|p| p.is_file());
    let state_dir_exists = paths.state_dir.is_dir();
    Diagnosis {
        protocol: gd_protocol::PROTOCOL_ID.to_string(),
        platform,
        paths,
        config,
        helper,
        state_dir_exists,
    }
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
        let json_out = diagnose(&home, PlatformKind::Macos, vec![helper.clone()])
            .to_json()
            .to_string();
        std::env::remove_var("GD_TEST_UNSET_KEY_123");
        assert!(out.contains("ok: config parsed (1 provider(s))"));
        assert!(out.contains("provider=demo model=m key_configured=true"));
        assert!(!out.contains("super-secret-value"));
        assert!(out.contains("ok: native helper found"));
        assert!(!json_out.contains("super-secret-value"));
        assert!(json_out.contains("\"key_configured\":true"));
        fs::write(cfg_dir.join("config.json"), "{bad").unwrap();
        let bad = doctor_with_candidates(&home, PlatformKind::Macos, vec![helper]);
        assert!(bad.contains("fail: config.json invalid"));
        let _ = fs::remove_dir_all(&home);
    }

    fn doctor_with_candidates(
        home: &Path,
        platform: PlatformKind,
        candidates: Vec<PathBuf>,
    ) -> String {
        diagnose(home, platform, candidates).to_text()
    }

    #[test]
    fn doctor_flag_parsing() {
        let home = temp_home();
        let out = run(&[
            "--home".into(),
            home.to_string_lossy().into(),
            "--json".into(),
        ])
        .unwrap();
        let value: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(value["protocol"], "goldendive.protocol.v1");
        assert!(matches!(
            run(&["--nope".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&["extra".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        let _ = fs::remove_dir_all(&home);
    }
}
