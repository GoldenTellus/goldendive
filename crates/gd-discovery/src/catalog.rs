/// Discovery catalog schema version. Version 2 adds per-entry versioning,
/// the core `plugins.list` guide and plugin action metadata (`plugin`).
pub const CATALOG_VERSION: u32 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionSpec {
    pub id: String,
    pub app: String,
    pub summary: String,
    pub guide: String,
    pub mutating: bool,
    /// Entry/catalog version (1 = original core entries, 2 = plugin-aware entries).
    pub version: u32,
    /// Owning plugin id for actions registered from plugin manifests.
    pub plugin: Option<String>,
}
#[derive(Debug, Default, Clone)]
pub struct ActionCatalog {
    entries: Vec<ActionSpec>,
}
impl ActionCatalog {
    pub fn new(entries: Vec<ActionSpec>) -> Self {
        Self { entries }
    }
    /// Current catalog schema version.
    pub fn version(&self) -> u32 {
        CATALOG_VERSION
    }
    pub fn entries(&self) -> &[ActionSpec] {
        &self.entries
    }
    pub fn apps(&self) -> Vec<&str> {
        let mut apps: Vec<&str> = self.entries.iter().map(|e| e.app.as_str()).collect();
        apps.sort_unstable();
        apps.dedup();
        apps
    }
    /// Case-insensitive token search across id, app, summary, guide and plugin id;
    /// all whitespace-separated terms must match. An empty query returns all entries.
    pub fn search(&self, query: &str) -> Vec<&ActionSpec> {
        let terms: Vec<String> = query
            .split_whitespace()
            .map(|term| term.to_ascii_lowercase())
            .collect();
        if terms.is_empty() {
            return self.entries.iter().collect();
        }
        self.entries
            .iter()
            .filter(|entry| {
                let haystack = format!(
                    "{} {} {} {} {}",
                    entry.id,
                    entry.app,
                    entry.summary,
                    entry.guide,
                    entry.plugin.as_deref().unwrap_or("")
                )
                .to_ascii_lowercase();
                terms.iter().all(|term| haystack.contains(term))
            })
            .collect()
    }
    pub fn guide(&self, id: &str) -> Option<&ActionSpec> {
        self.entries.iter().find(|e| e.id == id)
    }
    /// Guide lookup paired with the catalog version that served it.
    pub fn guide_with_version(&self, id: &str) -> Option<(&ActionSpec, u32)> {
        self.guide(id).map(|entry| (entry, CATALOG_VERSION))
    }
    /// All actions belonging to one plugin id.
    pub fn plugin_actions(&self, plugin: &str) -> Vec<&ActionSpec> {
        self.entries
            .iter()
            .filter(|entry| entry.plugin.as_deref() == Some(plugin))
            .collect()
    }
    /// Register entries without overwriting existing ids. Entries with version 0
    /// or newer than the catalog schema version are ignored (forward compatible).
    pub fn register(&mut self, entries: impl IntoIterator<Item = ActionSpec>) {
        for entry in entries {
            if entry.version == 0 || entry.version > CATALOG_VERSION {
                continue;
            }
            if !self.entries.iter().any(|e| e.id == entry.id) {
                self.entries.push(entry);
            }
        }
    }
    /// Register plugin actions under the `plugins` app; existing ids never overwritten.
    pub fn register_plugins(&mut self, registry: &gd_plugin::PluginRegistry) -> usize {
        let entries: Vec<ActionSpec> = registry
            .action_entries()
            .into_iter()
            .map(|(plugin_id, action)| {
                let version = registry
                    .get(plugin_id)
                    .map(|manifest| manifest.catalog_version)
                    .unwrap_or(gd_plugin::DEFAULT_CATALOG_VERSION);
                ActionSpec {
                    id: action.id.clone(),
                    app: "plugins".into(),
                    summary: action.summary.clone(),
                    guide: action.guide.clone(),
                    mutating: action.mutating,
                    version,
                    plugin: Some(plugin_id.to_string()),
                }
            })
            .collect();
        let before = self.entries.len();
        self.register(entries);
        self.entries.len() - before
    }
}

fn spec_versioned(
    id: &str,
    app: &str,
    summary: &str,
    guide: &str,
    mutating: bool,
    version: u32,
) -> ActionSpec {
    ActionSpec {
        id: id.into(),
        app: app.into(),
        summary: summary.into(),
        guide: guide.into(),
        mutating,
        version,
        plugin: None,
    }
}

fn spec(id: &str, app: &str, summary: &str, guide: &str, mutating: bool) -> ActionSpec {
    spec_versioned(id, app, summary, guide, mutating, 1)
}

/// Core built-in catalogs shipped in 1.0 (core.*, canvas.*, desk.*, point, providers)
/// plus the plugin discovery guide (`plugins.list`). Vertical plugin actions are not
/// built into the core catalog; they join via [`ActionCatalog::register_plugins`].
pub fn default_catalog() -> ActionCatalog {
    ActionCatalog::new(vec![
        spec(
            "core.appearance",
            "system",
            "Set or toggle system appearance",
            "mode: dark|light|toggle; readback: appearance state",
            true,
        ),
        spec(
            "core.files",
            "files",
            "List, rename or read PDF files in home",
            "action: list|rename|read_pdf; path; renames [{from,to}]; relative paths resolve under ~/Desktop or ~/Documents (absolute must stay within home); forbidden segments .ssh/.gnupg/.aws/.kube/.config/Keychains/Library/Keychains; readback: list/rename/read_pdf",
            true,
        ),
        spec(
            "core.shortcuts",
            "shortcuts",
            "Create, list or run Apple Shortcuts",
            "action: create|list|run (sign is internal to create); name; actions [{type: show_result|show_alert|show_notification|speak_text|open_url|text, text/url/title/message/body}]; readback: create/list",
            true,
        ),
        spec(
            "core.reminders",
            "reminders",
            "Add, list or complete reminders",
            "action: add|list|complete; title; due_date; due_time; list; notes; readback: add/complete",
            true,
        ),
        spec(
            "core.quicktime",
            "quicktime",
            "Inspect, seek, sample frames or find color",
            "action: info|seek|sample_frames (find_color is a merged step); seconds; pause; start; end; count 4-25 default 16; readback: seek/find_color",
            false,
        ),
        spec(
            "core.textedit",
            "textedit",
            "Write a document in TextEdit",
            "action: write_document; text; save_path (guarded); open_with (merged); readback: write_document",
            true,
        ),
        spec(
            "core.pages",
            "pages",
            "Write a Pages document",
            "action: write_document; text; save_path (guarded); open_with (merged); readback: write_document",
            true,
        ),
        spec(
            "core.numbers",
            "numbers",
            "Create or read a Numbers table",
            "action: create_table|read_table; rows (2D array); readback: create_table/read_table",
            true,
        ),
        spec(
            "core.keynote",
            "keynote",
            "Update the chart on the active slide",
            "action: update_chart; chart_type: bar|column|line|pie|area|scatter; legend; readback: update_chart",
            true,
        ),
        spec(
            "core.hand_to_user",
            "system",
            "Pause for a human verification step",
            "action: pause|continue; reason; app; no external readback",
            false,
        ),
        spec(
            "canvas.detect",
            "canvas",
            "Find the largest solid-color rectangle",
            "region; color",
            false,
        ),
        spec(
            "canvas.draw",
            "canvas",
            "Draw with real mouse in the foreground",
            "strokes; fit; smooth",
            true,
        ),
        spec(
            "canvas.strokes",
            "canvas",
            "Draw strokes in the background",
            "strokes",
            true,
        ),
        spec(
            "desk.status",
            "desk",
            "Report lane/desk front-activity state",
            "no args",
            false,
        ),
        spec(
            "point.capture",
            "point",
            "Capture a point shot batch",
            "target; note",
            false,
        ),
        spec(
            "point.forward",
            "point",
            "Forward point shots to a target",
            "batch_id; target",
            true,
        ),
        spec(
            "providers.list",
            "providers",
            "List configured providers",
            "no args",
            false,
        ),
        spec_versioned(
            "plugins.list",
            "plugins",
            "List plugin actions registered in the discovery catalog",
            "no args; returns loaded plugin actions (id/app/summary/version). Plugin actions execute only through host plugin executors with dry-run/confirm and path safety; vertical actions (e.g. jianying.*, excel.*) are never part of the core catalog.",
            false,
            2,
        ),
        spec_versioned(
            "browser.list_tabs",
            "browser",
            "List open browser page tabs via loopback CDP",
            "input: browser (chrome|chromium|edge|brave|arc|safari); optional endpoint (loopback host:port), owner, target, app. Requires mcpBrowserControl grant; disabled browsers or unavailable CDP return a native fallback decision.",
            false,
            2,
        ),
        spec_versioned(
            "browser.click_text",
            "browser",
            "Click a visible element by its text or aria-label in a leased tab",
            "input: browser; text (<=256 chars); endpoint (loopback host:port); optional owner, target, app. Requires mcpBrowserControl grant; leases one tab (30s TTL) and refuses password fields.",
            true,
            2,
        ),
        spec_versioned(
            "browser.type",
            "browser",
            "Type text into the focused field of a leased tab",
            "input: browser; text (<=4096 chars); endpoint (loopback host:port); optional owner, target, app. Requires mcpBrowserControl grant; refuses password fields and returns only length.",
            true,
            2,
        ),
        spec_versioned(
            "browser.navigate",
            "browser",
            "Navigate a leased tab to an http/https URL",
            "input: browser; url (http/https only, no credentials); endpoint (loopback host:port); optional owner, target, app. Requires mcpBrowserControl grant; file:// and chrome:// are refused.",
            true,
            2,
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, app: &str, guide: &str, version: u32) -> ActionSpec {
        spec_versioned(id, app, "summary", guide, false, version)
    }

    #[test]
    fn versions_entries_and_filters_future_entries() {
        let mut catalog = ActionCatalog::new(vec![entry("core.a", "system", "g", 1)]);
        catalog.register([
            entry("core.future", "system", "g", CATALOG_VERSION + 1),
            entry("core.zero", "system", "g", 0),
            entry("core.b", "system", "g", CATALOG_VERSION),
        ]);
        assert!(catalog.guide("core.future").is_none());
        assert!(catalog.guide("core.zero").is_none());
        assert!(catalog.guide("core.b").is_some());
        assert_eq!(catalog.version(), CATALOG_VERSION);
        assert_eq!(
            catalog.guide_with_version("core.a").unwrap().1,
            CATALOG_VERSION
        );
    }

    #[test]
    fn search_matches_tokens_across_guides_and_plugins() {
        let mut catalog =
            ActionCatalog::new(vec![entry("core.a", "system", "toggle dark mode", 1)]);
        let mut plugin = entry("excel.csv.write", "plugins", "dry-run then confirm", 2);
        plugin.plugin = Some("excel".into());
        catalog.register([plugin]);
        assert_eq!(catalog.search("").len(), 2);
        assert_eq!(catalog.search("toggle dark").len(), 1);
        assert_eq!(catalog.search("dark toggle").len(), 1);
        assert_eq!(catalog.search("excel").len(), 1);
        assert_eq!(catalog.search("dry-run confirm").len(), 1);
        assert!(catalog.search("toggle excel").is_empty());
        assert_eq!(catalog.plugin_actions("excel").len(), 1);
        assert!(catalog.plugin_actions("missing").is_empty());
    }
}
