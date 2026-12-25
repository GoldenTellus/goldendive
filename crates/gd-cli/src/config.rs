//! Local config/state path resolution shared by CLI commands.
#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

use gd_config::Config;
use gd_platform::{PlatformKind, StatePaths};

use crate::CliError;

/// Resolve paths for an explicit `--home` or the current user's home.
pub fn resolve_paths(home: Option<&str>) -> Result<StatePaths, CliError> {
    resolve_paths_path(home.map(Path::new))
}

pub fn resolve_paths_path(home: Option<&Path>) -> Result<StatePaths, CliError> {
    match home {
        Some(home) => Ok(StatePaths::for_home(home, PlatformKind::current())),
        None => StatePaths::current()
            .ok_or_else(|| CliError::Unavailable("cannot resolve home directory".into())),
    }
}

/// Load config from an explicit path, or the default config path when present.
/// Returns `(config, path, loaded_from_file)`.
pub fn load_config(
    explicit: Option<&Path>,
    paths: &StatePaths,
) -> Result<(Config, PathBuf, bool), CliError> {
    if let Some(path) = explicit {
        let cfg = Config::from_file(path)
            .map_err(|e| CliError::Config(format!("{}: {}", path.display(), e.message())))?;
        return Ok((cfg, path.to_path_buf(), true));
    }
    let path = paths.config_dir.join("config.json");
    if !path.exists() {
        return Ok((Config::default(), path, false));
    }
    let cfg = Config::from_file(&path)
        .map_err(|e| CliError::Config(format!("{}: {}", path.display(), e.message())))?;
    Ok((cfg, path, true))
}

/// Resolve helper socket: explicit flag, `GOLDENDIVE_HELPER_SOCKET`, or state path.
pub fn helper_socket(explicit: Option<&str>, paths: &StatePaths) -> Option<PathBuf> {
    if let Some(path) = explicit.filter(|p| !p.trim().is_empty()) {
        return Some(PathBuf::from(path));
    }
    if let Ok(path) = std::env::var("GOLDENDIVE_HELPER_SOCKET") {
        if !path.trim().is_empty() {
            return Some(PathBuf::from(path));
        }
    }
    Some(paths.helper_socket.clone())
}

pub fn helper_token() -> Option<String> {
    std::env::var(gd_mcp::HELPER_TOKEN_ENV)
        .ok()
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_home(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "gd-cli-config-{}-{}-{name}",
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
    fn missing_default_config_uses_defaults_but_explicit_must_exist() {
        let home = temp_home("missing");
        let paths = resolve_paths(Some(home.to_str().unwrap())).unwrap();
        let (cfg, path, loaded) = load_config(None, &paths).unwrap();
        assert!(cfg.providers.is_empty());
        assert!(!loaded);
        assert_eq!(path, paths.config_dir.join("config.json"));
        let explicit = home.join("nope.json");
        assert!(matches!(
            load_config(Some(&explicit), &paths),
            Err(CliError::Config(_))
        ));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn parses_valid_config_and_rejects_invalid() {
        let home = temp_home("valid");
        let paths = resolve_paths(Some(home.to_str().unwrap())).unwrap();
        fs::create_dir_all(&paths.config_dir).unwrap();
        fs::write(
            paths.config_dir.join("config.json"),
            r#"{"providers":[{"name":"demo","base_url":"https://example.test/v1","model":"m","api_key_env":"GD_TEST_KEY"}]}"#,
        )
        .unwrap();
        let (cfg, _, loaded) = load_config(None, &paths).unwrap();
        assert!(loaded);
        assert_eq!(cfg.providers.len(), 1);
        fs::write(paths.config_dir.join("config.json"), "{bad").unwrap();
        assert!(matches!(
            load_config(None, &paths),
            Err(CliError::Config(_))
        ));
        let _ = fs::remove_dir_all(&home);
    }
}
