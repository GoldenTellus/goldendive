use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformKind {
    Macos,
    Windows,
    Linux,
}

impl PlatformKind {
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Macos
        } else if cfg!(target_os = "windows") {
            Self::Windows
        } else {
            Self::Linux
        }
    }
}

/// Resolved config/state/socket paths for a platform and home directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatePaths {
    pub config_dir: PathBuf,
    pub state_dir: PathBuf,
    pub helper_socket: PathBuf,
    pub control_socket: PathBuf,
}

impl StatePaths {
    pub fn for_home(home: &Path, platform: PlatformKind) -> Self {
        match platform {
            PlatformKind::Macos => {
                let state = home.join(".local/state/goldendive");
                Self {
                    config_dir: home.join(".config/goldendive"),
                    helper_socket: state.join("native.sock"),
                    control_socket: state.join("control.sock"),
                    state_dir: state,
                }
            }
            PlatformKind::Linux => {
                let state = home.join(".local/state/goldendive");
                Self {
                    config_dir: home.join(".config/goldendive"),
                    helper_socket: state.join("native.sock"),
                    control_socket: state.join("control.sock"),
                    state_dir: state,
                }
            }
            PlatformKind::Windows => {
                let state = home.join("AppData/Local/Goldendive/state");
                Self {
                    config_dir: home.join("AppData/Roaming/Goldendive"),
                    helper_socket: PathBuf::from(r"\\.\pipe\goldendive-native"),
                    control_socket: state.join("control.sock"),
                    state_dir: state,
                }
            }
        }
    }

    /// Resolve from HOME (or USERPROFILE on Windows) for the current platform.
    pub fn current() -> Option<Self> {
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)?;
        Some(Self::for_home(&home, PlatformKind::current()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn macos_paths_are_under_home() {
        let p = StatePaths::for_home(Path::new("/Users/alice"), PlatformKind::Macos);
        assert_eq!(
            p.config_dir,
            PathBuf::from("/Users/alice/.config/goldendive")
        );
        assert_eq!(
            p.helper_socket,
            PathBuf::from("/Users/alice/.local/state/goldendive/native.sock")
        );
        assert_eq!(
            p.control_socket,
            PathBuf::from("/Users/alice/.local/state/goldendive/control.sock")
        );
    }
    #[test]
    fn windows_uses_named_pipe_and_appdata() {
        let p = StatePaths::for_home(Path::new(r"C:\Users\bob"), PlatformKind::Windows);
        assert_eq!(
            p.helper_socket,
            PathBuf::from(r"\\.\pipe\goldendive-native")
        );
        assert!(p
            .state_dir
            .to_string_lossy()
            .contains("AppData/Local/Goldendive/state"));
        assert!(p
            .config_dir
            .to_string_lossy()
            .contains("AppData/Roaming/Goldendive"));
    }
}
