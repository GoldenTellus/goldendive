//! `goldendive status [--json] [--home DIR] [--config PATH]`
#![forbid(unsafe_code)]

use std::path::PathBuf;

use gd_protocol::{PROTOCOL_ID, SESSION_PATH};
use serde_json::json;

use crate::args::{self, split_flag};
use crate::config;
use crate::CliError;

pub fn help() -> String {
    [
        "usage: goldendive status [--json] [--home DIR] [--config PATH]",
        "report local protocol/version, resolved paths, config summary and helper socket presence",
        "never contacts the helper or the network",
    ]
    .join("\n")
}

pub fn run(args: &[String]) -> Result<String, CliError> {
    let mut json = false;
    let mut home: Option<String> = None;
    let mut config_path: Option<String> = None;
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
                "--config" => {
                    config_path = Some(args::option_value(args, &mut i, inline, "--config")?);
                }
                other => return Err(CliError::InvalidArgs(format!("unknown flag {other}"))),
            }
        } else {
            return Err(CliError::InvalidArgs(format!("unexpected argument {arg}")));
        }
        i += 1;
    }
    let paths = config::resolve_paths(home.as_deref())?;
    let explicit = config_path.map(PathBuf::from);
    let (cfg, cfg_path, cfg_loaded) = config::load_config(explicit.as_deref(), &paths)?;
    let helper = helper_socket_info(&paths.helper_socket);
    let trace_dir = paths.state_dir.join("traces");
    let live_queue_dir = gd_core::QueueKind::Live.default_dir(&paths);
    let desk_dir = gd_core::QueueKind::Desk.default_dir(&paths);

    if json {
        let value = json!({
            "version": env!("CARGO_PKG_VERSION"),
            "protocol": PROTOCOL_ID,
            "session_path": SESSION_PATH,
            "status": "ready",
            "config_dir": paths.config_dir.display().to_string(),
            "config_path": cfg_path.display().to_string(),
            "config_loaded": cfg_loaded,
            "config_valid": true,
            "provider_count": cfg.providers.len(),
            "default_provider": cfg.provider,
            "state_dir": paths.state_dir.display().to_string(),
            "trace_dir": trace_dir.display().to_string(),
            "live_queue_dir": live_queue_dir.display().to_string(),
            "desk_queue_dir": desk_dir.display().to_string(),
            "helper_socket": helper.to_json(&paths),
        });
        return Ok(value.to_string());
    }

    Ok(format!(
        "protocol={PROTOCOL_ID} version={} config_dir={} config_loaded={cfg_loaded} providers={} helper_socket={} status=ready",
        env!("CARGO_PKG_VERSION"),
        paths.config_dir.display(),
        cfg.providers.len(),
        helper.describe(&paths)
    ))
}

struct HelperSocketInfo {
    present: bool,
    secure: bool,
    reason: Option<String>,
}

impl HelperSocketInfo {
    fn to_json(&self, paths: &gd_platform::StatePaths) -> serde_json::Value {
        json!({
            "path": paths.helper_socket.display().to_string(),
            "present": self.present,
            "secure": self.secure,
            "reason": self.reason,
        })
    }

    fn describe(&self, paths: &gd_platform::StatePaths) -> String {
        match &self.reason {
            None => format!(
                "{} (present={} secure={})",
                paths.helper_socket.display(),
                self.present,
                self.secure
            ),
            Some(reason) => format!("{} ({reason})", paths.helper_socket.display()),
        }
    }
}

fn helper_socket_info(path: &std::path::Path) -> HelperSocketInfo {
    match std::fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => HelperSocketInfo {
            present: false,
            secure: false,
            reason: Some("missing".into()),
        },
        Err(error) => HelperSocketInfo {
            present: false,
            secure: false,
            reason: Some(format!("stat failed: {}", error.kind())),
        },
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return HelperSocketInfo {
                    present: true,
                    secure: false,
                    reason: Some("symlink rejected".into()),
                };
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::{FileTypeExt, PermissionsExt};
                if !meta.file_type().is_socket() {
                    return HelperSocketInfo {
                        present: true,
                        secure: false,
                        reason: Some("not a socket".into()),
                    };
                }
                let mode = meta.permissions().mode() & 0o777;
                if mode & 0o077 != 0 {
                    return HelperSocketInfo {
                        present: true,
                        secure: false,
                        reason: Some(format!("permissions {mode:o} are not owner-only")),
                    };
                }
            }
            HelperSocketInfo {
                present: true,
                secure: true,
                reason: None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_home(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "gd-cli-status-{}-{}-{name}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn status_reports_paths_and_optional_json_without_creating_state() {
        let home = temp_home("basic");
        let out = run(&["--home".into(), home.to_string_lossy().into()]).unwrap();
        assert!(out.contains(PROTOCOL_ID));
        assert!(out.contains("config_loaded=false"));
        assert!(out.contains("helper_socket="));
        assert!(out.contains("missing"));
        let json = run(&[
            "--home".into(),
            home.to_string_lossy().into(),
            "--json".into(),
        ])
        .unwrap();
        let value: serde_json::Value = serde_json::from_str::<serde_json::Value>(&json).unwrap();
        assert_eq!(value["protocol"], PROTOCOL_ID);
        assert_eq!(value["config_loaded"], false);
        assert_eq!(value["helper_socket"]["present"], false);
        assert!(!home.join(".local/state/goldendive").exists());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn rejects_bad_flags() {
        assert!(matches!(
            run(&["--bogus".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&["--home".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&["data".into()]),
            Err(CliError::InvalidArgs(_))
        ));
    }
}
