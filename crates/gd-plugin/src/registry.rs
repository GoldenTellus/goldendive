use crate::manifest::{Manifest, PluginAction, PluginError};

#[derive(Debug, Default, Clone)]
pub struct PluginRegistry {
    manifests: Vec<Manifest>,
}

impl PluginRegistry {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn load_from_json(&mut self, text: &str) -> Result<&Manifest, PluginError> {
        let manifest = Manifest::from_json(text)?;
        if self.manifests.iter().any(|m| m.id == manifest.id) {
            return Err(PluginError::Invalid(format!(
                "plugin {} already loaded",
                manifest.id
            )));
        }
        self.manifests.push(manifest);
        Ok(self.manifests.last().expect("just pushed"))
    }
    /// Load `<dir>/manifest.json` through the safe filesystem loader.
    pub fn load_from_dir(&mut self, dir: &std::path::Path) -> Result<&Manifest, PluginError> {
        let manifest = crate::loader::load_manifest_dir(dir)?;
        if self.manifests.iter().any(|m| m.id == manifest.id) {
            return Err(PluginError::Invalid(format!(
                "plugin {} already loaded",
                manifest.id
            )));
        }
        self.manifests.push(manifest);
        Ok(self.manifests.last().expect("just pushed"))
    }
    pub fn manifests(&self) -> &[Manifest] {
        &self.manifests
    }
    pub fn unload(&mut self, id: &str) -> bool {
        let before = self.manifests.len();
        self.manifests.retain(|m| m.id != id);
        self.manifests.len() != before
    }
    pub fn actions(&self) -> Vec<&PluginAction> {
        self.manifests
            .iter()
            .flat_map(|m| m.actions.iter())
            .collect()
    }
    /// Actions paired with their owning plugin id (used by discovery catalogs).
    pub fn action_entries(&self) -> Vec<(&str, &PluginAction)> {
        self.manifests
            .iter()
            .flat_map(|m| m.actions.iter().map(move |action| (m.id.as_str(), action)))
            .collect()
    }
    /// Manifest for one plugin id, if loaded.
    pub fn get(&self, id: &str) -> Option<&Manifest> {
        self.manifests.iter().find(|m| m.id == id)
    }
    pub fn find_action(&self, id: &str) -> Option<&PluginAction> {
        self.actions().into_iter().find(|a| a.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{PluginPermissions, API_VERSION};

    fn json(id: &str, action: &str) -> String {
        let m = Manifest {
            id: id.into(),
            name: "P".into(),
            version: "0.1.0".into(),
            api_version: API_VERSION,
            min_goldendive: "1.0.0".into(),
            license: "MIT".into(),
            source: "original".into(),
            catalog_version: crate::manifest::DEFAULT_CATALOG_VERSION,
            actions: vec![PluginAction {
                id: action.into(),
                summary: "s".into(),
                guide: "g".into(),
                mutating: false,
            }],
            permissions: PluginPermissions::default(),
        };
        serde_json::to_string(&m).unwrap()
    }

    #[test]
    fn loads_lists_actions_and_dedupes_ids() {
        let mut r = PluginRegistry::new();
        assert!(r.load_from_json(&json("sample", "sample.action")).is_ok());
        assert!(r.load_from_json(&json("sample", "sample.other")).is_err());
        assert_eq!(r.manifests().len(), 1);
        assert!(r.find_action("sample.action").is_some());
        assert!(r.unload("sample"));
        assert!(r.actions().is_empty());
        assert!(!r.unload("sample"));
    }
}
