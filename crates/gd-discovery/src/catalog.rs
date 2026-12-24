pub const CATALOG_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionSpec {
    pub id: String,
    pub app: String,
    pub summary: String,
    pub guide: String,
    pub mutating: bool,
}
#[derive(Debug, Default, Clone)]
pub struct ActionCatalog {
    entries: Vec<ActionSpec>,
}
impl ActionCatalog {
    pub fn new(entries: Vec<ActionSpec>) -> Self {
        Self { entries }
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
    pub fn search(&self, query: &str) -> Vec<&ActionSpec> {
        let q = query.trim().to_ascii_lowercase();
        self.entries
            .iter()
            .filter(|e| {
                q.is_empty()
                    || e.id.to_ascii_lowercase().contains(&q)
                    || e.app.to_ascii_lowercase().contains(&q)
                    || e.summary.to_ascii_lowercase().contains(&q)
            })
            .collect()
    }
    pub fn guide(&self, id: &str) -> Option<&ActionSpec> {
        self.entries.iter().find(|e| e.id == id)
    }
    pub fn register(&mut self, entries: impl IntoIterator<Item = ActionSpec>) {
        for entry in entries {
            if !self.entries.iter().any(|e| e.id == entry.id) {
                self.entries.push(entry);
            }
        }
    }
    /// Register plugin actions under `plugin`; existing ids never overwritten.
    pub fn register_plugins(&mut self, registry: &gd_plugin::PluginRegistry) -> usize {
        let entries: Vec<ActionSpec> = registry
            .actions()
            .into_iter()
            .map(|a| ActionSpec {
                id: a.id.clone(),
                app: "plugin".into(),
                summary: a.summary.clone(),
                guide: a.guide.clone(),
                mutating: a.mutating,
            })
            .collect();
        let before = self.entries.len();
        self.register(entries);
        self.entries.len() - before
    }
}

fn spec(id: &str, app: &str, summary: &str, guide: &str, mutating: bool) -> ActionSpec {
    ActionSpec {
        id: id.into(),
        app: app.into(),
        summary: summary.into(),
        guide: guide.into(),
        mutating,
    }
}

/// Core built-in catalogs shipped in 1.0 (core.*, canvas.*, desk.*, point, providers).
pub fn default_catalog() -> ActionCatalog {
    ActionCatalog::new(vec![
        spec(
            "core.appearance",
            "system",
            "Set or toggle system appearance",
            "mode: dark|light|toggle",
            true,
        ),
        spec(
            "core.files",
            "files",
            "List, rename or read PDF files in home",
            "action: list|rename|read_pdf; path; renames",
            true,
        ),
        spec(
            "core.shortcuts",
            "shortcuts",
            "Create, list or run Apple Shortcuts",
            "action: create|list|run; name; actions",
            true,
        ),
        spec(
            "core.reminders",
            "reminders",
            "Add, list or complete reminders",
            "action: add|list|complete; title",
            true,
        ),
        spec(
            "core.quicktime",
            "quicktime",
            "Inspect, seek, sample frames or find color",
            "action: info|seek|sample_frames",
            false,
        ),
        spec(
            "core.textedit",
            "textedit",
            "Write a document in TextEdit",
            "action: write_document; text; save_path",
            true,
        ),
        spec(
            "core.pages",
            "pages",
            "Write a Pages document",
            "action: write_document; text",
            true,
        ),
        spec(
            "core.numbers",
            "numbers",
            "Create or read a Numbers table",
            "action: create_table|read_table; rows",
            true,
        ),
        spec(
            "core.keynote",
            "keynote",
            "Update the chart on the active slide",
            "action: update_chart; chart_type; legend",
            true,
        ),
        spec(
            "core.hand_to_user",
            "system",
            "Pause for a human verification step",
            "reason; app",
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
    ])
}
