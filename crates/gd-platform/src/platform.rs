use std::path::{Path, PathBuf};

use crate::helper::helper_candidates;
use crate::paths::{PlatformKind, StatePaths};

/// Platform surface used by clients/helpers to resolve paths and helper executables.
pub trait Platform: Send + Sync {
    fn kind(&self) -> PlatformKind;
    fn paths(&self) -> StatePaths;
    fn helper_candidates(&self, app_dir: Option<&Path>) -> Vec<PathBuf>;
}

/// Filesystem-based desktop platform implementation (paths derived from a home directory).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopPlatform {
    pub home: PathBuf,
    pub kind: PlatformKind,
}

impl DesktopPlatform {
    pub fn new(home: impl Into<PathBuf>, kind: PlatformKind) -> Self {
        Self {
            home: home.into(),
            kind,
        }
    }
}

impl Platform for DesktopPlatform {
    fn kind(&self) -> PlatformKind {
        self.kind
    }
    fn paths(&self) -> StatePaths {
        StatePaths::for_home(&self.home, self.kind)
    }
    fn helper_candidates(&self, app_dir: Option<&Path>) -> Vec<PathBuf> {
        helper_candidates(&self.home, self.kind, app_dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn desktop_platform_exposes_paths_and_candidates() {
        let p = DesktopPlatform::new("/Users/alice", PlatformKind::Macos);
        assert_eq!(p.kind(), PlatformKind::Macos);
        assert!(p.paths().helper_socket.ends_with("native.sock"));
        assert_eq!(p.helper_candidates(None).len(), 3);
    }
}
