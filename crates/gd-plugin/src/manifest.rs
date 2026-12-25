use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

pub const API_VERSION: u32 = 1;
/// Default catalog schema version for manifests written before versioning.
pub const DEFAULT_CATALOG_VERSION: u32 = 1;

fn default_catalog_version() -> u32 {
    DEFAULT_CATALOG_VERSION
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginAction {
    pub id: String,
    pub summary: String,
    pub guide: String,
    #[serde(default)]
    pub mutating: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginPermissions {
    #[serde(default)]
    pub apps: Vec<String>,
    #[serde(default)]
    pub needs_foreground: bool,
    #[serde(default)]
    pub writes_files: bool,
    #[serde(default)]
    pub network: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub api_version: u32,
    pub min_goldendive: String,
    pub license: String,
    #[serde(default)]
    pub source: String,
    /// Discovery catalog schema version this plugin's action guides target.
    #[serde(default = "default_catalog_version")]
    pub catalog_version: u32,
    pub actions: Vec<PluginAction>,
    #[serde(default)]
    pub permissions: PluginPermissions,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginError {
    Parse(String),
    Invalid(String),
    /// Action/format is declared but intentionally unavailable (e.g. xlsx without
    /// a ZIP/XML dependency). Never reported as success.
    Unsupported(String),
}

impl PluginError {
    pub fn message(&self) -> &str {
        match self {
            PluginError::Parse(m) | PluginError::Invalid(m) | PluginError::Unsupported(m) => m,
        }
    }

    /// Stable error code for host/MCP mapping.
    pub fn code(&self) -> &'static str {
        match self {
            PluginError::Parse(_) => "plugin_parse_error",
            PluginError::Invalid(message) if message.starts_with("confirmation_required") => {
                "confirmation_required"
            }
            PluginError::Invalid(_) => "plugin_invalid_args",
            PluginError::Unsupported(_) => "plugin_unsupported",
        }
    }
}

impl Manifest {
    pub fn from_json(text: &str) -> Result<Self, PluginError> {
        let manifest: Manifest =
            serde_json::from_str(text).map_err(|e| PluginError::Parse(e.to_string()))?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&self) -> Result<(), PluginError> {
        if self.id.trim().is_empty()
            || self.name.trim().is_empty()
            || self.version.trim().is_empty()
        {
            return Err(PluginError::Invalid(
                "id, name and version are required".into(),
            ));
        }
        if self.api_version != API_VERSION {
            return Err(PluginError::Invalid(format!(
                "unsupported api_version {}, expected {API_VERSION}",
                self.api_version
            )));
        }
        if self.min_goldendive.trim().is_empty() {
            return Err(PluginError::Invalid("min_goldendive is required".into()));
        }
        if self.catalog_version == 0 {
            return Err(PluginError::Invalid("catalog_version must be >= 1".into()));
        }
        if self.license.trim().is_empty() {
            return Err(PluginError::Invalid("license is required".into()));
        }
        if self.actions.is_empty() {
            return Err(PluginError::Invalid(
                "at least one action is required".into(),
            ));
        }
        let mut ids = BTreeSet::new();
        for action in &self.actions {
            if action.id.trim().is_empty()
                || action.summary.trim().is_empty()
                || action.guide.trim().is_empty()
            {
                return Err(PluginError::Invalid(
                    "action id, summary and guide are required".into(),
                ));
            }
            if !ids.insert(action.id.as_str()) {
                return Err(PluginError::Invalid(format!(
                    "duplicate action id {}",
                    action.id
                )));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn valid() -> Manifest {
        Manifest {
            id: "sample.excel".into(),
            name: "Sample Excel Plugin".into(),
            version: "0.1.0".into(),
            api_version: API_VERSION,
            min_goldendive: "1.0.0".into(),
            license: "MIT".into(),
            source: "original".into(),
            catalog_version: DEFAULT_CATALOG_VERSION,
            actions: vec![PluginAction {
                id: "excel.write".into(),
                summary: "Write cells".into(),
                guide: "cells".into(),
                mutating: true,
            }],
            permissions: PluginPermissions {
                apps: vec!["Excel".into()],
                writes_files: true,
                ..Default::default()
            },
        }
    }

    #[test]
    fn parses_valid_manifest_and_rejects_bad_ones() {
        let m = valid();
        let text = serde_json::to_string(&m).unwrap();
        let parsed = Manifest::from_json(&text).unwrap();
        assert_eq!(parsed, m);

        let mut bad = valid();
        bad.api_version = 2;
        assert!(matches!(bad.validate(), Err(PluginError::Invalid(_))));

        let mut dup = valid();
        dup.actions.push(dup.actions[0].clone());
        assert!(dup.validate().is_err());

        let empty = serde_json::to_string(&json!({"id":"x","name":"x","version":"1","api_version":1,"min_goldendive":"1","license":"MIT","actions":[]})).unwrap();
        assert!(Manifest::from_json(&empty).is_err());
        assert!(matches!(
            Manifest::from_json("not json"),
            Err(PluginError::Parse(_))
        ));

        // catalog_version defaults to 1 for older manifests and rejects 0.
        let minimal = r#"{"id":"x","name":"x","version":"1","api_version":1,"min_goldendive":"1","license":"MIT","actions":[{"id":"a","summary":"s","guide":"g"}]}"#;
        let parsed = Manifest::from_json(minimal).unwrap();
        assert_eq!(parsed.catalog_version, DEFAULT_CATALOG_VERSION);
        let zero = r#"{"id":"x","name":"x","version":"1","api_version":1,"min_goldendive":"1","license":"MIT","catalog_version":0,"actions":[{"id":"a","summary":"s","guide":"g"}]}"#;
        assert!(matches!(
            Manifest::from_json(zero),
            Err(PluginError::Invalid(_))
        ));
        let no_guide = r#"{"id":"x","name":"x","version":"1","api_version":1,"min_goldendive":"1","license":"MIT","actions":[{"id":"a","summary":"s","guide":""}]}"#;
        assert!(Manifest::from_json(no_guide).is_err());
        let no_min = r#"{"id":"x","name":"x","version":"1","api_version":1,"min_goldendive":"","license":"MIT","actions":[{"id":"a","summary":"s","guide":"g"}]}"#;
        assert!(Manifest::from_json(no_min).is_err());
    }
}
