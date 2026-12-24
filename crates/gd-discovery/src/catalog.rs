#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionSpec {
    pub id: &'static str,
    pub app: &'static str,
    pub summary: &'static str,
    pub guide: &'static str,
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
    pub fn apps(&self) -> Vec<&'static str> {
        let mut apps: Vec<&'static str> = self.entries.iter().map(|e| e.app).collect();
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
}

fn spec(
    id: &'static str,
    app: &'static str,
    summary: &'static str,
    guide: &'static str,
    mutating: bool,
) -> ActionSpec {
    ActionSpec {
        id,
        app,
        summary,
        guide,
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn core_catalog_has_core_canvas_desk_point_providers() {
        let c = default_catalog();
        assert!(c.entries().len() >= 17);
        assert!(c.apps().contains(&"canvas"));
        assert!(c.apps().contains(&"desk"));
        assert!(c.guide("core.files").is_some());
        assert!(c.guide("missing").is_none());
        assert!(!c.search("canvas").is_empty());
        let all = c.search("");
        assert_eq!(all.len(), c.entries().len());
    }
    #[test]
    fn register_dedupes_by_id() {
        let mut c = default_catalog();
        let before = c.entries().len();
        c.register([spec("core.files", "files", "duplicate", "dup", true)]);
        assert_eq!(c.entries().len(), before);
        c.register([spec(
            "plugin.excel.write",
            "excel",
            "Write cells",
            "cells",
            true,
        )]);
        assert_eq!(c.entries().len(), before + 1);
    }
}
