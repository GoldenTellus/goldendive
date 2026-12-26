//! Desktop Skills settings bridge: read-only local playbook/skill discovery
//! (`config_dir/playbooks/*.md` + `synced/*.md`) and plugin manifest discovery
//! (`config_dir/plugins`). No account sync, import, edit, plugin execution or
//! builtin skill rows are fabricated here.

pub mod commands;
pub mod playbooks;
pub mod plugins;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

use gd_discovery::default_catalog;
use gd_platform::StatePaths;
use serde::Serialize;

pub use commands::{skills_settings_get, skills_settings_read};

pub const SKILLS_NOTE: &str = "Read-only local discovery: local/synced Markdown playbooks and plugin manifests only. Account sync, import, editing, plugin execution and bundled builtin skills are not wired yet; invalid or unsafe entries are reported, never silently repaired.";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkillRowView {
    pub id: String,
    pub name: String,
    pub description: String,
    /// local | synced
    pub source: String,
    pub triggers: Vec<String>,
    pub overridden: bool,
    pub chars: usize,
    pub file: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlaybookErrorView {
    pub file: String,
    pub code: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlaybooksView {
    pub dir: String,
    pub exists: bool,
    /// ok | missing | invalid | unavailable
    pub state: String,
    pub skills: Vec<SkillRowView>,
    pub errors: Vec<PlaybookErrorView>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PluginActionView {
    pub id: String,
    pub summary: String,
    pub mutating: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PluginPermissionsView {
    pub apps: Vec<String>,
    pub needs_foreground: bool,
    pub writes_files: bool,
    pub network: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PluginRowView {
    pub dir_name: String,
    pub valid: bool,
    pub id: Option<String>,
    pub name: Option<String>,
    pub version: Option<String>,
    pub license: Option<String>,
    pub source: Option<String>,
    pub catalog_version: Option<u32>,
    pub actions: Vec<PluginActionView>,
    pub permissions: Option<PluginPermissionsView>,
    pub error: Option<String>,
    pub error_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PluginsView {
    pub dir: String,
    pub exists: bool,
    /// ok | missing | invalid | unavailable
    pub state: String,
    pub plugins: Vec<PluginRowView>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CatalogSummaryView {
    pub version: u32,
    pub core_entries: usize,
    pub plugin_actions: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkillsSettingsView {
    pub playbooks: PlaybooksView,
    pub plugins: PluginsView,
    pub catalog: CatalogSummaryView,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkillDetailView {
    pub id: String,
    pub name: String,
    pub description: String,
    pub source: String,
    pub triggers: Vec<String>,
    pub file: String,
    pub chars: usize,
    pub truncated: bool,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkillsSettingsError {
    pub status: u16,
    pub code: String,
    pub message: String,
}

impl SkillsSettingsError {
    fn new(status: u16, code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            status,
            code: code.into(),
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SkillsSettingsService {
    playbooks_dir: Option<PathBuf>,
    plugins_dir: Option<PathBuf>,
}

impl SkillsSettingsService {
    pub fn from_environment() -> Self {
        let Some(paths) = StatePaths::current() else {
            return Self::default();
        };
        Self::with_dirs(
            paths.config_dir.join("playbooks"),
            paths.config_dir.join("plugins"),
        )
    }

    pub fn with_dirs(playbooks_dir: impl Into<PathBuf>, plugins_dir: impl Into<PathBuf>) -> Self {
        Self {
            playbooks_dir: Some(playbooks_dir.into()),
            plugins_dir: Some(plugins_dir.into()),
        }
    }

    pub fn view(&self) -> SkillsSettingsView {
        let playbooks = self.playbooks_view();
        let plugins = plugins::scan_plugins(self.plugins_dir.as_deref());
        let plugin_actions: usize = plugins
            .plugins
            .iter()
            .filter(|plugin| plugin.valid)
            .map(|plugin| plugin.actions.len())
            .sum();
        let catalog = default_catalog();
        SkillsSettingsView {
            playbooks,
            plugins,
            catalog: CatalogSummaryView {
                version: catalog.version(),
                core_entries: catalog.entries().len(),
                plugin_actions,
            },
            note: SKILLS_NOTE.to_string(),
        }
    }

    fn playbooks_view(&self) -> PlaybooksView {
        let Some(dir) = &self.playbooks_dir else {
            return PlaybooksView {
                dir: String::new(),
                exists: false,
                state: "unavailable".into(),
                skills: Vec::new(),
                errors: Vec::new(),
                error: Some("config directory unavailable".into()),
            };
        };
        let display = dir.display().to_string();
        match playbooks::scan_playbooks(dir) {
            Ok(None) => PlaybooksView {
                dir: display,
                exists: false,
                state: "missing".into(),
                skills: Vec::new(),
                errors: Vec::new(),
                error: None,
            },
            Ok(Some(result)) => PlaybooksView {
                dir: display,
                exists: true,
                state: "ok".into(),
                skills: playbooks::skill_rows(&result.skills),
                errors: result.errors,
                error: None,
            },
            Err(error) => PlaybooksView {
                dir: display,
                exists: true,
                state: "invalid".into(),
                skills: Vec::new(),
                errors: Vec::new(),
                error: Some(error),
            },
        }
    }

    pub fn read(&self, id: &str) -> Result<SkillDetailView, SkillsSettingsError> {
        let Some((source, stem)) = id.split_once(':') else {
            return Err(SkillsSettingsError::new(
                400,
                "invalid_skill_id",
                "skill id must be local:<stem> or synced:<stem>",
            ));
        };
        if !matches!(source, "local" | "synced")
            || stem.is_empty()
            || stem.len() > 128
            || stem.contains(['/', '\\', ':'])
            || stem == "."
            || stem == ".."
        {
            return Err(SkillsSettingsError::new(
                400,
                "invalid_skill_id",
                "invalid skill id",
            ));
        }
        let Some(dir) = &self.playbooks_dir else {
            return Err(SkillsSettingsError::new(
                503,
                "skills_settings_unavailable",
                "cannot resolve the per-user config directory (HOME is not set)",
            ));
        };
        let scan = playbooks::scan_playbooks(dir)
            .map_err(|error| SkillsSettingsError::new(500, "playbooks_unreadable", error))?;
        let Some(scan) = scan else {
            return Err(SkillsSettingsError::new(
                404,
                "skill_not_found",
                "playbooks directory does not exist",
            ));
        };
        let Some(skill) = scan.skills.into_iter().find(|skill| skill.id == id) else {
            return Err(SkillsSettingsError::new(
                404,
                "skill_not_found",
                "skill not found",
            ));
        };
        Ok(SkillDetailView {
            id: skill.id,
            name: skill.name,
            description: skill.description,
            source: skill.source,
            triggers: skill.triggers,
            file: skill.file,
            chars: skill.chars,
            truncated: skill.truncated,
            body: skill.body,
        })
    }
}
