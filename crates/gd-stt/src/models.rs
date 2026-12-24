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

/// In-memory registry mirroring local voice model install/cancel/delete/load operations.
#[derive(Debug, Default, Clone)]
pub struct ModelRegistry {
    models: Vec<LocalModel>,
    active_stt: Option<String>,
    active_tts: Option<String>,
}

impl ModelRegistry {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn list(&self) -> &[LocalModel] {
        &self.models
    }
    pub fn register(&mut self, id: impl Into<String>, kind: ModelKind) {
        self.models.push(LocalModel {
            id: id.into(),
            kind,
            installed: false,
            loaded: false,
        });
    }
    pub fn install(&mut self, id: &str) -> bool {
        if let Some(m) = self.models.iter_mut().find(|m| m.id == id) {
            m.installed = true;
            true
        } else {
            false
        }
    }
    pub fn load(&mut self, id: &str) -> bool {
        let Some(m) = self.models.iter_mut().find(|m| m.id == id) else {
            return false;
        };
        if !m.installed {
            return false;
        }
        m.loaded = true;
        match m.kind {
            ModelKind::Stt => self.active_stt = Some(m.id.clone()),
            ModelKind::Tts => self.active_tts = Some(m.id.clone()),
        }
        true
    }
    pub fn delete(&mut self, id: &str) -> bool {
        let before = self.models.len();
        self.models.retain(|m| m.id != id);
        if self.active_stt.as_deref() == Some(id) {
            self.active_stt = None;
        }
        if self.active_tts.as_deref() == Some(id) {
            self.active_tts = None;
        }
        self.models.len() != before
    }
    pub fn active(&self, kind: ModelKind) -> Option<&str> {
        match kind {
            ModelKind::Stt => self.active_stt.as_deref(),
            ModelKind::Tts => self.active_tts.as_deref(),
        }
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
}
