//! Local voice model registry: install/cancel/delete/load operations plus
//! explicit lifecycle states and permission/SHA error reporting.
//!
//! This is an in-memory contract mirroring `/voice/models/*`; actual download,
//! runtime hosting and OS permission prompts are host concerns.

use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelKind {
    Stt,
    Tts,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalModel {
    pub id: String,
    pub kind: ModelKind,
    pub installed: bool,
    pub loaded: bool,
}

/// Explicit model lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelState {
    NotInstalled,
    Installing,
    Installed,
    Loading,
    Loaded,
    Failed,
}

impl ModelState {
    pub fn id(self) -> &'static str {
        match self {
            Self::NotInstalled => "not_installed",
            Self::Installing => "installing",
            Self::Installed => "installed",
            Self::Loading => "loading",
            Self::Loaded => "loaded",
            Self::Failed => "failed",
        }
    }
}

/// Permission decision for privileged model operations (disk/runtime/mic hooks).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelPermission {
    Granted,
    Denied,
}

impl ModelPermission {
    pub fn granted() -> Self {
        Self::Granted
    }

    pub fn denied() -> Self {
        Self::Denied
    }
}

/// Typed errors for model lifecycle operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelError {
    NotFound(String),
    NotInstalled(String),
    NotInstalling(String),
    NotLoading(String),
    Busy(String),
    PermissionDenied {
        id: String,
        capability: &'static str,
    },
    ShaMismatch {
        id: String,
        expected: String,
        actual: String,
    },
    LoadFailed {
        id: String,
        reason: String,
    },
}

impl std::fmt::Display for ModelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound(id) => write!(f, "model not found: {id}"),
            Self::NotInstalled(id) => write!(f, "model not installed: {id}"),
            Self::NotInstalling(id) => write!(f, "model is not installing: {id}"),
            Self::NotLoading(id) => write!(f, "model is not loading: {id}"),
            Self::Busy(id) => write!(f, "model operation already in progress: {id}"),
            Self::PermissionDenied { id, capability } => {
                write!(f, "permission denied for {capability} on model {id}")
            }
            Self::ShaMismatch {
                id,
                expected,
                actual,
            } => write!(
                f,
                "sha mismatch for model {id}: expected {expected}, got {actual}"
            ),
            Self::LoadFailed { id, reason } => write!(f, "model {id} failed to load: {reason}"),
        }
    }
}

impl std::error::Error for ModelError {}

/// In-memory registry mirroring local voice model install/cancel/delete/load operations.
#[derive(Debug, Default, Clone)]
pub struct ModelRegistry {
    models: Vec<LocalModel>,
    active_stt: Option<String>,
    active_tts: Option<String>,
    states: HashMap<String, ModelState>,
    errors: HashMap<String, String>,
}

impl ModelRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn list(&self) -> &[LocalModel] {
        &self.models
    }

    fn index_of(&self, id: &str) -> Option<usize> {
        self.models.iter().position(|m| m.id == id)
    }

    fn clear_active(&mut self, id: &str) {
        if self.active_stt.as_deref() == Some(id) {
            self.active_stt = None;
        }
        if self.active_tts.as_deref() == Some(id) {
            self.active_tts = None;
        }
    }

    pub fn register(&mut self, id: impl Into<String>, kind: ModelKind) {
        let id = id.into();
        self.models.push(LocalModel {
            id: id.clone(),
            kind,
            installed: false,
            loaded: false,
        });
        self.states.insert(id.clone(), ModelState::NotInstalled);
        self.errors.remove(&id);
    }

    /// Explicit lifecycle state for a registered model.
    pub fn state(&self, id: &str) -> Option<ModelState> {
        if let Some(state) = self.states.get(id) {
            return Some(*state);
        }
        self.models.iter().find(|m| m.id == id).map(|m| {
            if m.loaded {
                ModelState::Loaded
            } else if m.installed {
                ModelState::Installed
            } else {
                ModelState::NotInstalled
            }
        })
    }

    /// Last load/install failure reason, if any.
    pub fn last_error(&self, id: &str) -> Option<&str> {
        self.errors.get(id).map(String::as_str)
    }

    /// Synchronous install shortcut (kept for existing callers).
    pub fn install(&mut self, id: &str) -> bool {
        let Some(index) = self.index_of(id) else {
            return false;
        };
        self.models[index].installed = true;
        self.states.insert(id.to_string(), ModelState::Installed);
        self.errors.remove(id);
        true
    }

    /// Mark installation started.
    pub fn begin_install(&mut self, id: &str) -> Result<(), ModelError> {
        let Some(index) = self.index_of(id) else {
            return Err(ModelError::NotFound(id.to_string()));
        };
        if self.state(id) == Some(ModelState::Installing) {
            return Err(ModelError::Busy(id.to_string()));
        }
        if self.models[index].loaded {
            self.clear_active(id);
        }
        self.models[index].installed = false;
        self.models[index].loaded = false;
        self.states.insert(id.to_string(), ModelState::Installing);
        self.errors.remove(id);
        Ok(())
    }

    /// Cancel an in-flight install; the model returns to `NotInstalled`.
    pub fn cancel_install(&mut self, id: &str) -> Result<(), ModelError> {
        if self.index_of(id).is_none() {
            return Err(ModelError::NotFound(id.to_string()));
        }
        if self.state(id) != Some(ModelState::Installing) {
            return Err(ModelError::NotInstalling(id.to_string()));
        }
        self.states.insert(id.to_string(), ModelState::NotInstalled);
        self.errors.remove(id);
        Ok(())
    }

    /// Complete installation, optionally verifying an expected SHA-256 digest.
    pub fn complete_install(
        &mut self,
        id: &str,
        sha256: Option<&str>,
        expected_sha256: Option<&str>,
    ) -> Result<(), ModelError> {
        let Some(index) = self.index_of(id) else {
            return Err(ModelError::NotFound(id.to_string()));
        };
        if self.state(id) != Some(ModelState::Installing) {
            return Err(ModelError::NotInstalling(id.to_string()));
        }
        if let Some(expected) = expected_sha256 {
            let actual = sha256.unwrap_or("");
            if !actual.eq_ignore_ascii_case(expected) {
                self.models[index].installed = false;
                self.models[index].loaded = false;
                self.states.insert(id.to_string(), ModelState::Failed);
                let reason = "sha256 mismatch".to_string();
                self.errors.insert(id.to_string(), reason);
                return Err(ModelError::ShaMismatch {
                    id: id.to_string(),
                    expected: expected.to_string(),
                    actual: actual.to_string(),
                });
            }
        }
        self.models[index].installed = true;
        self.models[index].loaded = false;
        self.states.insert(id.to_string(), ModelState::Installed);
        self.errors.remove(id);
        Ok(())
    }

    /// Begin loading an installed model after checking permission.
    pub fn begin_load(&mut self, id: &str, permission: ModelPermission) -> Result<(), ModelError> {
        let Some(index) = self.index_of(id) else {
            return Err(ModelError::NotFound(id.to_string()));
        };
        if permission == ModelPermission::Denied {
            let reason = "permission denied".to_string();
            self.errors.insert(id.to_string(), reason);
            return Err(ModelError::PermissionDenied {
                id: id.to_string(),
                capability: "model_load",
            });
        }
        match self.state(id) {
            Some(ModelState::Loading) => return Err(ModelError::Busy(id.to_string())),
            Some(ModelState::NotInstalled) | None if !self.models[index].installed => {
                return Err(ModelError::NotInstalled(id.to_string()));
            }
            _ => {}
        }
        if !self.models[index].installed {
            return Err(ModelError::NotInstalled(id.to_string()));
        }
        self.models[index].loaded = false;
        self.states.insert(id.to_string(), ModelState::Loading);
        self.errors.remove(id);
        Ok(())
    }

    /// Finish loading: mark active for its kind.
    pub fn finish_load(&mut self, id: &str) -> Result<(), ModelError> {
        let Some(index) = self.index_of(id) else {
            return Err(ModelError::NotFound(id.to_string()));
        };
        if self.state(id) != Some(ModelState::Loading) {
            return Err(ModelError::NotLoading(id.to_string()));
        }
        self.models[index].loaded = true;
        self.states.insert(id.to_string(), ModelState::Loaded);
        match self.models[index].kind {
            ModelKind::Stt => self.active_stt = Some(id.to_string()),
            ModelKind::Tts => self.active_tts = Some(id.to_string()),
        }
        self.errors.remove(id);
        Ok(())
    }

    /// Fail an in-flight load and record the reason.
    pub fn fail_load(&mut self, id: &str, reason: impl Into<String>) -> Result<(), ModelError> {
        let Some(index) = self.index_of(id) else {
            return Err(ModelError::NotFound(id.to_string()));
        };
        if self.state(id) != Some(ModelState::Loading) {
            return Err(ModelError::NotLoading(id.to_string()));
        }
        let reason = reason.into();
        self.models[index].loaded = false;
        self.states.insert(id.to_string(), ModelState::Failed);
        self.errors.insert(id.to_string(), reason.clone());
        self.clear_active(id);
        Err(ModelError::LoadFailed {
            id: id.to_string(),
            reason,
        })
    }

    /// Unload a loaded/loading model (back to `Installed`).
    pub fn unload(&mut self, id: &str) -> Result<(), ModelError> {
        let Some(index) = self.index_of(id) else {
            return Err(ModelError::NotFound(id.to_string()));
        };
        self.models[index].loaded = false;
        self.clear_active(id);
        let next = if self.models[index].installed {
            ModelState::Installed
        } else {
            ModelState::NotInstalled
        };
        self.states.insert(id.to_string(), next);
        Ok(())
    }

    /// Synchronous load shortcut (kept for existing callers).
    pub fn load(&mut self, id: &str) -> bool {
        let Some(index) = self.index_of(id) else {
            return false;
        };
        if !self.models[index].installed {
            return false;
        }
        self.models[index].loaded = true;
        self.states.insert(id.to_string(), ModelState::Loaded);
        self.errors.remove(id);
        match self.models[index].kind {
            ModelKind::Stt => self.active_stt = Some(id.to_string()),
            ModelKind::Tts => self.active_tts = Some(id.to_string()),
        }
        true
    }

    pub fn delete(&mut self, id: &str) -> bool {
        let before = self.models.len();
        self.models.retain(|m| m.id != id);
        self.clear_active(id);
        self.states.remove(id);
        self.errors.remove(id);
        self.models.len() != before
    }

    pub fn active(&self, kind: ModelKind) -> Option<&str> {
        match kind {
            ModelKind::Stt => self.active_stt.as_deref(),
            ModelKind::Tts => self.active_tts.as_deref(),
        }
    }

    pub fn kind(&self, id: &str) -> Option<ModelKind> {
        self.models.iter().find(|m| m.id == id).map(|m| m.kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_load_delete_flow() {
        let mut r = ModelRegistry::new();
        r.register("sensevoice", ModelKind::Stt);
        assert!(!r.load("sensevoice"));
        assert!(r.install("sensevoice"));
        assert!(r.load("sensevoice"));
        assert_eq!(r.active(ModelKind::Stt), Some("sensevoice"));
        assert!(r.delete("sensevoice"));
        assert_eq!(r.active(ModelKind::Stt), None);
        assert!(!r.delete("missing"));
    }

    #[test]
    fn state_machine_install_sha_and_cancel() {
        let mut r = ModelRegistry::new();
        r.register("whisper", ModelKind::Stt);
        assert_eq!(r.state("whisper"), Some(ModelState::NotInstalled));
        assert!(matches!(
            r.begin_load("whisper", ModelPermission::Granted),
            Err(ModelError::NotInstalled(_))
        ));
        r.begin_install("whisper").unwrap();
        assert_eq!(r.state("whisper"), Some(ModelState::Installing));
        assert!(matches!(
            r.begin_install("whisper"),
            Err(ModelError::Busy(_))
        ));
        r.cancel_install("whisper").unwrap();
        assert_eq!(r.state("whisper"), Some(ModelState::NotInstalled));
        assert!(matches!(
            r.cancel_install("whisper"),
            Err(ModelError::NotInstalling(_))
        ));

        r.begin_install("whisper").unwrap();
        let err = r
            .complete_install("whisper", Some("abc"), Some("def"))
            .unwrap_err();
        assert!(matches!(err, ModelError::ShaMismatch { .. }));
        assert_eq!(r.state("whisper"), Some(ModelState::Failed));
        assert!(r.last_error("whisper").is_some());

        r.begin_install("whisper").unwrap();
        r.complete_install("whisper", Some("abc"), Some("ABC"))
            .unwrap();
        assert_eq!(r.state("whisper"), Some(ModelState::Installed));
        assert!(r.last_error("whisper").is_none());
    }

    #[test]
    fn load_permission_busy_finish_fail_unload() {
        let mut r = ModelRegistry::new();
        r.register("qwen3-asr", ModelKind::Stt);
        r.install("qwen3-asr");
        let err = r
            .begin_load("qwen3-asr", ModelPermission::Denied)
            .unwrap_err();
        assert!(matches!(
            err,
            ModelError::PermissionDenied {
                capability: "model_load",
                ..
            }
        ));
        assert_eq!(r.state("qwen3-asr"), Some(ModelState::Installed));
        r.begin_load("qwen3-asr", ModelPermission::Granted).unwrap();
        assert_eq!(r.state("qwen3-asr"), Some(ModelState::Loading));
        assert!(matches!(
            r.begin_load("qwen3-asr", ModelPermission::Granted),
            Err(ModelError::Busy(_))
        ));
        r.finish_load("qwen3-asr").unwrap();
        assert_eq!(r.state("qwen3-asr"), Some(ModelState::Loaded));
        assert_eq!(r.active(ModelKind::Stt), Some("qwen3-asr"));
        r.unload("qwen3-asr").unwrap();
        assert_eq!(r.state("qwen3-asr"), Some(ModelState::Installed));
        assert_eq!(r.active(ModelKind::Stt), None);

        r.begin_load("qwen3-asr", ModelPermission::Granted).unwrap();
        let err = r.fail_load("qwen3-asr", "runtime crashed").unwrap_err();
        assert!(matches!(err, ModelError::LoadFailed { .. }));
        assert_eq!(r.state("qwen3-asr"), Some(ModelState::Failed));
        assert_eq!(r.last_error("qwen3-asr"), Some("runtime crashed"));
        assert!(matches!(
            r.finish_load("qwen3-asr"),
            Err(ModelError::NotLoading(_))
        ));
        assert_eq!(r.kind("qwen3-asr"), Some(ModelKind::Stt));
        assert!(matches!(
            r.begin_install("missing"),
            Err(ModelError::NotFound(_))
        ));
    }
}
