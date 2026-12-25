//! Jianying / CapCut draft plugin executor.
//!
//! Works on a documented goldendive JSON draft subset (`goldendive.jianying.draft.v1`)
//! inside a designated project directory. No proprietary binary formats, no
//! arbitrary shell/application control and no network access.
use std::path::Path;

use serde_json::{json, Value};

use super::common::{
    check_confirmation, invalid, mutation_flags, optional_f64, optional_str, optional_u64,
    required_str,
};
use crate::manifest::{PluginAction, PluginError};
use crate::runtime::PluginExecutor;
use crate::safe_fs::{validate_relative_path, SafeRoot};

pub const DRAFT_FORMAT: &str = "goldendive.jianying.draft.v1";
pub const EXPORT_FORMAT: &str = "goldendive.jianying.export.v1";
/// Maximum draft JSON size accepted on read or write (2 MiB).
pub const MAX_DRAFT_BYTES: u64 = 2 * 1024 * 1024;
/// Maximum referenced audio asset size (64 MiB, metadata check only).
pub const MAX_ASSET_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_DURATION_MS: u64 = 86_400_000;
const MAX_NAME_CHARS: usize = 64;
const MAX_TEXT_CHARS: usize = 2000;
const MAX_MATERIALS: usize = 512;
const MAX_TRACK_ITEMS: usize = 256;
const MAX_TRACKS: usize = 32;
const TRANSITION_EFFECTS: [&str; 5] = ["fade", "dissolve", "slide", "wipe", "zoom"];
const AUDIO_EXTENSIONS: [&str; 6] = ["mp3", "wav", "m4a", "aac", "flac", "ogg"];

/// Safe executor bound to a designated project directory.
#[derive(Debug, Clone)]
pub struct JianyingExecutor {
    root: SafeRoot,
}

impl JianyingExecutor {
    pub fn new(project_dir: impl AsRef<Path>) -> Result<Self, PluginError> {
        Ok(Self {
            root: SafeRoot::new(project_dir)?,
        })
    }

    pub fn root(&self) -> &Path {
        self.root.path()
    }
}

impl PluginExecutor for JianyingExecutor {
    fn execute(&self, action: &PluginAction, args: &Value) -> Result<Value, PluginError> {
        match action.id.as_str() {
            "jianying.draft.create" => self.draft_create(args),
            "jianying.draft.import" => self.draft_import(args),
            "jianying.draft.inspect" => self.draft_inspect(args),
            "jianying.draft.export" => self.draft_export(args),
            "jianying.text.add" => self.text_add(args),
            "jianying.transition.add" => self.transition_add(args),
            "jianying.audio.add" => self.audio_add(args),
            other => Err(PluginError::Unsupported(format!(
                "unsupported jianying action {other}"
            ))),
        }
    }
}

impl JianyingExecutor {
    fn draft_create(&self, args: &Value) -> Result<Value, PluginError> {
        let name = required_str(args, "name")?;
        validate_name(name)?;
        let width = optional_u64(args, "width", 1080, 16, 7680)?;
        let height = optional_u64(args, "height", 1920, 16, 7680)?;
        let fps = optional_u64(args, "fps", 30, 1, 120)?;
        let duration_ms = optional_u64(args, "duration_ms", 3000, 0, MAX_DURATION_MS)?;
        let (dry_run, confirm) = mutation_flags(args)?;
        check_confirmation(dry_run, confirm)?;
        let rel = draft_rel(name)?;
        if self.root.lstat(&rel)?.is_some() {
            return Err(invalid(format!("draft already exists: {rel}")));
        }
        let draft = json!({
            "format": DRAFT_FORMAT,
            "version": 1,
            "name": name,
            "canvas_config": {"width": width, "height": height, "ratio": ratio(width, height)},
            "fps": fps,
            "duration_ms": duration_ms,
            "materials": {"texts": [], "audios": [], "transitions": []},
            "tracks": [
                {"type": "video", "segments": [], "transitions": []},
                {"type": "text", "segments": []},
                {"type": "audio", "segments": []}
            ]
        });
        validate_draft(&draft)?;
        let summary = draft_summary(&draft, &rel);
        let bytes = draft_bytes(&draft)?;
        if !dry_run {
            self.root.write_atomic(&rel, &bytes, MAX_DRAFT_BYTES)?;
        }
        Ok(json!({
            "action": "jianying.draft.create",
            "dry_run": dry_run,
            "path": rel.clone(),
            "bytes": bytes.len(),
            "draft": summary,
            "summary": if dry_run {
                format!("would create draft {rel}")
            } else {
                format!("created draft {rel}")
            },
        }))
    }

    fn draft_import(&self, args: &Value) -> Result<Value, PluginError> {
        let name = required_str(args, "name")?;
        validate_name(name)?;
        let source = required_str(args, "source")?;
        let (dry_run, confirm) = mutation_flags(args)?;
        check_confirmation(dry_run, confirm)?;
        let rel = draft_rel(name)?;
        if self.root.lstat(&rel)?.is_some() {
            return Err(invalid(format!("draft already exists: {rel}")));
        }
        let bytes = self.root.read_bounded(source, MAX_DRAFT_BYTES)?;
        let text = std::str::from_utf8(&bytes)
            .map_err(|_| PluginError::Parse("draft source is not UTF-8".into()))?;
        let draft: Value = serde_json::from_str(text)
            .map_err(|e| PluginError::Parse(format!("draft json invalid: {e}")))?;
        validate_draft(&draft)?;
        let summary = draft_summary(&draft, &rel);
        if !dry_run {
            self.root.write_atomic(&rel, &bytes, MAX_DRAFT_BYTES)?;
        }
        Ok(json!({
            "action": "jianying.draft.import",
            "dry_run": dry_run,
            "source": source,
            "path": rel.clone(),
            "bytes": bytes.len(),
            "draft": summary,
            "summary": if dry_run {
                format!("would import draft into {rel}")
            } else {
                format!("imported draft into {rel}")
            },
        }))
    }

    fn draft_inspect(&self, args: &Value) -> Result<Value, PluginError> {
        let name = required_str(args, "name")?;
        validate_name(name)?;
        let (draft, rel) = load_draft(&self.root, name)?;
        let summary = draft_summary(&draft, &rel);
        Ok(json!({
            "action": "jianying.draft.inspect",
            "path": rel.clone(),
            "draft": summary,
            "summary": format!("draft {rel} inspected"),
        }))
    }

    fn text_add(&self, args: &Value) -> Result<Value, PluginError> {
        let name = required_str(args, "name")?;
        validate_name(name)?;
        let text = required_str(args, "text")?;
        if text.chars().count() > MAX_TEXT_CHARS {
            return Err(invalid(format!(
                "`text` must be at most {MAX_TEXT_CHARS} characters"
            )));
        }
        let start_ms = optional_u64(args, "start_ms", 0, 0, MAX_DURATION_MS)?;
        let duration_ms = optional_u64(args, "duration_ms", 3000, 1, MAX_DURATION_MS)?;
        let font_size = optional_u64(args, "font_size", 48, 8, 512)?;
        let end_ms = start_ms
            .checked_add(duration_ms)
            .filter(|end| *end <= MAX_DURATION_MS)
            .ok_or_else(|| invalid(format!("text end must be <= {MAX_DURATION_MS} ms")))?;
        let (dry_run, confirm) = mutation_flags(args)?;
        check_confirmation(dry_run, confirm)?;
        let (mut draft, rel) = load_draft(&self.root, name)?;

        let (material_id, material_count) = {
            let materials = draft
                .get_mut("materials")
                .and_then(Value::as_object_mut)
                .ok_or_else(|| draft_error("materials must be an object"))?;
            let texts = materials
                .get_mut("texts")
                .and_then(Value::as_array_mut)
                .ok_or_else(|| draft_error("materials.texts must be an array"))?;
            if texts.len() >= MAX_MATERIALS {
                return Err(invalid(format!(
                    "draft already has the maximum of {MAX_MATERIALS} materials"
                )));
            }
            let id = next_id("text-material", texts);
            texts.push(json!({
                "id": id.clone(),
                "type": "text",
                "content": text,
                "font_size": font_size,
            }));
            (id, texts.len())
        };
        let (segment_id, segment_count) = {
            let tracks = draft
                .get_mut("tracks")
                .and_then(Value::as_array_mut)
                .ok_or_else(|| draft_error("tracks must be an array"))?;
            let index = match tracks
                .iter()
                .position(|track| track.get("type").and_then(Value::as_str) == Some("text"))
            {
                Some(index) => index,
                None => {
                    if tracks.len() >= MAX_TRACKS {
                        return Err(invalid(format!(
                            "draft has too many tracks (max {MAX_TRACKS})"
                        )));
                    }
                    tracks.push(json!({"type": "text", "segments": []}));
                    tracks.len() - 1
                }
            };
            let segments = tracks[index]
                .get_mut("segments")
                .and_then(Value::as_array_mut)
                .ok_or_else(|| draft_error("text track segments must be an array"))?;
            if segments.len() >= MAX_TRACK_ITEMS {
                return Err(invalid(format!(
                    "text track already has the maximum of {MAX_TRACK_ITEMS} segments"
                )));
            }
            let id = next_id("text-segment", segments);
            segments.push(json!({
                "id": id.clone(),
                "material_id": material_id.clone(),
                "start_ms": start_ms,
                "duration_ms": duration_ms,
            }));
            (id, segments.len())
        };
        let current_duration = draft
            .get("duration_ms")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        if end_ms > current_duration {
            draft["duration_ms"] = json!(end_ms);
        }
        let new_duration = draft
            .get("duration_ms")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let bytes = if dry_run {
            draft_bytes(&draft)?.len()
        } else {
            persist_draft(&self.root, &rel, &draft)?
        };
        Ok(json!({
            "action": "jianying.text.add",
            "dry_run": dry_run,
            "path": rel.clone(),
            "material_id": material_id,
            "segment_id": segment_id,
            "material_count": material_count,
            "segment_count": segment_count,
            "duration_ms": new_duration,
            "bytes": bytes,
            "summary": if dry_run {
                format!("would add text segment to {rel}")
            } else {
                format!("added text segment to {rel}")
            },
        }))
    }

    fn transition_add(&self, args: &Value) -> Result<Value, PluginError> {
        let name = required_str(args, "name")?;
        validate_name(name)?;
        let effect = required_str(args, "effect")?;
        if !TRANSITION_EFFECTS.contains(&effect) {
            return Err(invalid(format!(
                "`effect` must be one of: {}",
                TRANSITION_EFFECTS.join(", ")
            )));
        }
        let duration_ms = optional_u64(args, "duration_ms", 500, 100, 10_000)?;
        let at_ms = optional_u64(args, "at_ms", 0, 0, MAX_DURATION_MS)?;
        let (dry_run, confirm) = mutation_flags(args)?;
        check_confirmation(dry_run, confirm)?;
        let (mut draft, rel) = load_draft(&self.root, name)?;
        let draft_duration = draft
            .get("duration_ms")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        if at_ms > draft_duration {
            return Err(invalid(format!(
                "`at_ms` must be <= draft duration_ms {draft_duration}"
            )));
        }
        let (material_id, transition_count) = {
            let materials = draft
                .get_mut("materials")
                .and_then(Value::as_object_mut)
                .ok_or_else(|| draft_error("materials must be an object"))?;
            let transitions = materials
                .get_mut("transitions")
                .and_then(Value::as_array_mut)
                .ok_or_else(|| draft_error("materials.transitions must be an array"))?;
            if transitions.len() >= MAX_MATERIALS {
                return Err(invalid(format!(
                    "draft already has the maximum of {MAX_MATERIALS} materials"
                )));
            }
            let id = next_id("transition-material", transitions);
            transitions.push(json!({
                "id": id.clone(),
                "type": "transition",
                "effect": effect,
                "duration_ms": duration_ms,
                "at_ms": at_ms,
            }));
            (id, transitions.len())
        };
        let (segment_id, track_transition_count) = {
            let tracks = draft
                .get_mut("tracks")
                .and_then(Value::as_array_mut)
                .ok_or_else(|| draft_error("tracks must be an array"))?;
            let index = match tracks
                .iter()
                .position(|track| track.get("type").and_then(Value::as_str) == Some("video"))
            {
                Some(index) => index,
                None => {
                    if tracks.len() >= MAX_TRACKS {
                        return Err(invalid(format!(
                            "draft has too many tracks (max {MAX_TRACKS})"
                        )));
                    }
                    tracks.push(json!({"type": "video", "segments": [], "transitions": []}));
                    tracks.len() - 1
                }
            };
            let track = tracks[index]
                .as_object_mut()
                .ok_or_else(|| draft_error("video track must be an object"))?;
            if !track.contains_key("transitions") {
                track.insert("transitions".into(), json!([]));
            }
            let transitions = track
                .get_mut("transitions")
                .and_then(Value::as_array_mut)
                .ok_or_else(|| draft_error("video track transitions must be an array"))?;
            if transitions.len() >= MAX_TRACK_ITEMS {
                return Err(invalid(format!(
                    "video track already has the maximum of {MAX_TRACK_ITEMS} transitions"
                )));
            }
            let id = next_id("transition-segment", transitions);
            transitions.push(json!({
                "id": id.clone(),
                "material_id": material_id.clone(),
                "effect": effect,
                "duration_ms": duration_ms,
                "at_ms": at_ms,
            }));
            (id, transitions.len())
        };
        let bytes = if dry_run {
            draft_bytes(&draft)?.len()
        } else {
            persist_draft(&self.root, &rel, &draft)?
        };
        Ok(json!({
            "action": "jianying.transition.add",
            "dry_run": dry_run,
            "path": rel.clone(),
            "material_id": material_id,
            "track_item_id": segment_id,
            "effect": effect,
            "duration_ms": duration_ms,
            "at_ms": at_ms,
            "transition_count": transition_count,
            "track_transition_count": track_transition_count,
            "bytes": bytes,
            "summary": if dry_run {
                format!("would add transition to {rel}")
            } else {
                format!("added transition to {rel}")
            },
        }))
    }

    fn audio_add(&self, args: &Value) -> Result<Value, PluginError> {
        let name = required_str(args, "name")?;
        validate_name(name)?;
        let asset = required_str(args, "asset")?;
        let asset_path = validate_relative_path(asset)?;
        let asset_display = asset_path.to_string_lossy().replace('\\', "/");
        let extension = asset_path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if !AUDIO_EXTENSIONS.contains(&extension.as_str()) {
            return Err(invalid(format!(
                "`asset` extension must be one of: {}",
                AUDIO_EXTENSIONS.join(", ")
            )));
        }
        let (_, meta) = self.root.file_metadata(&asset_display, MAX_ASSET_BYTES)?;
        let start_ms = optional_u64(args, "start_ms", 0, 0, MAX_DURATION_MS)?;
        let duration_ms = optional_u64(args, "duration_ms", 3000, 1, MAX_DURATION_MS)?;
        let volume = optional_f64(args, "volume", 1.0, 0.0, 2.0)?;
        let end_ms = start_ms
            .checked_add(duration_ms)
            .filter(|end| *end <= MAX_DURATION_MS)
            .ok_or_else(|| invalid(format!("audio end must be <= {MAX_DURATION_MS} ms")))?;
        let (dry_run, confirm) = mutation_flags(args)?;
        check_confirmation(dry_run, confirm)?;
        let (mut draft, rel) = load_draft(&self.root, name)?;
        let (material_id, material_count) = {
            let materials = draft
                .get_mut("materials")
                .and_then(Value::as_object_mut)
                .ok_or_else(|| draft_error("materials must be an object"))?;
            let audios = materials
                .get_mut("audios")
                .and_then(Value::as_array_mut)
                .ok_or_else(|| draft_error("materials.audios must be an array"))?;
            if audios.len() >= MAX_MATERIALS {
                return Err(invalid(format!(
                    "draft already has the maximum of {MAX_MATERIALS} materials"
                )));
            }
            let id = next_id("audio-material", audios);
            audios.push(json!({
                "id": id.clone(),
                "type": "audio",
                "path": asset_display.clone(),
                "duration_ms": duration_ms,
                "size_bytes": meta.len(),
            }));
            (id, audios.len())
        };
        let (segment_id, segment_count) = {
            let tracks = draft
                .get_mut("tracks")
                .and_then(Value::as_array_mut)
                .ok_or_else(|| draft_error("tracks must be an array"))?;
            let index = match tracks
                .iter()
                .position(|track| track.get("type").and_then(Value::as_str) == Some("audio"))
            {
                Some(index) => index,
                None => {
                    if tracks.len() >= MAX_TRACKS {
                        return Err(invalid(format!(
                            "draft has too many tracks (max {MAX_TRACKS})"
                        )));
                    }
                    tracks.push(json!({"type": "audio", "segments": []}));
                    tracks.len() - 1
                }
            };
            let segments = tracks[index]
                .get_mut("segments")
                .and_then(Value::as_array_mut)
                .ok_or_else(|| draft_error("audio track segments must be an array"))?;
            if segments.len() >= MAX_TRACK_ITEMS {
                return Err(invalid(format!(
                    "audio track already has the maximum of {MAX_TRACK_ITEMS} segments"
                )));
            }
            let id = next_id("audio-segment", segments);
            segments.push(json!({
                "id": id.clone(),
                "material_id": material_id.clone(),
                "start_ms": start_ms,
                "duration_ms": duration_ms,
                "volume": volume,
            }));
            (id, segments.len())
        };
        let current_duration = draft
            .get("duration_ms")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        if end_ms > current_duration {
            draft["duration_ms"] = json!(end_ms);
        }
        let new_duration = draft
            .get("duration_ms")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let bytes = if dry_run {
            draft_bytes(&draft)?.len()
        } else {
            persist_draft(&self.root, &rel, &draft)?
        };
        Ok(json!({
            "action": "jianying.audio.add",
            "dry_run": dry_run,
            "path": rel.clone(),
            "asset": asset_display,
            "asset_bytes": meta.len(),
            "material_id": material_id,
            "segment_id": segment_id,
            "material_count": material_count,
            "segment_count": segment_count,
            "duration_ms": new_duration,
            "bytes": bytes,
            "summary": if dry_run {
                format!("would add audio segment to {rel}")
            } else {
                format!("added audio segment to {rel}")
            },
        }))
    }

    fn draft_export(&self, args: &Value) -> Result<Value, PluginError> {
        let name = required_str(args, "name")?;
        validate_name(name)?;
        let target = match optional_str(args, "target")? {
            Some(target) => validate_relative_path(target)?
                .to_string_lossy()
                .replace('\\', "/"),
            None => format!("exports/{name}"),
        };
        let (dry_run, confirm) = mutation_flags(args)?;
        check_confirmation(dry_run, confirm)?;
        let (draft, source_rel) = load_draft(&self.root, name)?;
        let draft_out = format!("{target}/draft_content.json");
        let summary_out = format!("{target}/draft_summary.json");
        let draft_bytes = draft_bytes(&draft)?;
        let summary = draft_summary(&draft, &source_rel);
        let summary_doc = json!({
            "format": EXPORT_FORMAT,
            "version": 1,
            "source": source_rel.clone(),
            "draft": summary.clone(),
            "files": ["draft_content.json", "draft_summary.json"],
        });
        let summary_bytes = serde_json::to_vec_pretty(&summary_doc)
            .map_err(|e| PluginError::Parse(format!("export summary json invalid: {e}")))?;
        if summary_bytes.len() as u64 > MAX_DRAFT_BYTES {
            return Err(PluginError::Invalid(format!(
                "export summary exceeds {MAX_DRAFT_BYTES} bytes"
            )));
        }
        if !dry_run {
            self.root
                .write_atomic(&draft_out, &draft_bytes, MAX_DRAFT_BYTES)?;
            self.root
                .write_atomic(&summary_out, &summary_bytes, MAX_DRAFT_BYTES)?;
        }
        Ok(json!({
            "action": "jianying.draft.export",
            "dry_run": dry_run,
            "target": target.clone(),
            "source": source_rel,
            "files": [draft_out, summary_out],
            "bytes": draft_bytes.len() + summary_bytes.len(),
            "draft": summary,
            "summary": if dry_run {
                format!("would export draft {name} to {target}")
            } else {
                format!("exported draft {name} to {target}")
            },
        }))
    }
}

fn draft_error(message: impl Into<String>) -> PluginError {
    PluginError::Parse(format!("draft_invalid: {}", message.into()))
}

fn validate_name(name: &str) -> Result<(), PluginError> {
    let count = name.chars().count();
    if count == 0 || count > MAX_NAME_CHARS {
        return Err(invalid(format!(
            "`name` must be 1..={MAX_NAME_CHARS} characters"
        )));
    }
    if name
        .chars()
        .any(|c| !(c.is_alphanumeric() || c == '-' || c == '_'))
    {
        return Err(invalid(
            "`name` may only contain letters, digits, '-' and '_'",
        ));
    }
    Ok(())
}

fn draft_rel(name: &str) -> Result<String, PluginError> {
    validate_name(name)?;
    Ok(format!("drafts/{name}/draft_content.json"))
}

fn ratio(width: u64, height: u64) -> String {
    fn gcd(mut a: u64, mut b: u64) -> u64 {
        while b != 0 {
            let rest = a % b;
            a = b;
            b = rest;
        }
        a.max(1)
    }
    let divisor = gcd(width, height);
    format!("{}:{}", width / divisor, height / divisor)
}

fn validate_draft(value: &Value) -> Result<(), PluginError> {
    let object = value
        .as_object()
        .ok_or_else(|| draft_error("root must be an object"))?;
    if object.get("format").and_then(Value::as_str) != Some(DRAFT_FORMAT) {
        return Err(draft_error(format!("format must be {DRAFT_FORMAT}")));
    }
    if object.get("version").and_then(Value::as_u64) != Some(1) {
        return Err(draft_error("version must be 1"));
    }
    let canvas = object
        .get("canvas_config")
        .and_then(Value::as_object)
        .ok_or_else(|| draft_error("canvas_config must be an object"))?;
    let width = canvas
        .get("width")
        .and_then(Value::as_u64)
        .ok_or_else(|| draft_error("canvas_config.width must be an integer"))?;
    let height = canvas
        .get("height")
        .and_then(Value::as_u64)
        .ok_or_else(|| draft_error("canvas_config.height must be an integer"))?;
    if !(16..=7680).contains(&width) || !(16..=7680).contains(&height) {
        return Err(draft_error("canvas width/height must be in 16..=7680"));
    }
    let fps = object
        .get("fps")
        .and_then(Value::as_u64)
        .ok_or_else(|| draft_error("fps must be an integer"))?;
    if !(1..=120).contains(&fps) {
        return Err(draft_error("fps must be in 1..=120"));
    }
    let duration_ms = object
        .get("duration_ms")
        .and_then(Value::as_u64)
        .ok_or_else(|| draft_error("duration_ms must be an integer"))?;
    if duration_ms > MAX_DURATION_MS {
        return Err(draft_error(format!(
            "duration_ms must be <= {MAX_DURATION_MS}"
        )));
    }
    let materials = object
        .get("materials")
        .and_then(Value::as_object)
        .ok_or_else(|| draft_error("materials must be an object"))?;
    for key in ["texts", "audios", "transitions"] {
        let items = materials
            .get(key)
            .and_then(Value::as_array)
            .ok_or_else(|| draft_error(format!("materials.{key} must be an array")))?;
        if items.len() > MAX_MATERIALS {
            return Err(draft_error(format!(
                "materials.{key} exceeds {MAX_MATERIALS} items"
            )));
        }
    }
    let tracks = object
        .get("tracks")
        .and_then(Value::as_array)
        .ok_or_else(|| draft_error("tracks must be an array"))?;
    if tracks.len() > MAX_TRACKS {
        return Err(draft_error(format!("tracks exceeds {MAX_TRACKS} items")));
    }
    for track in tracks {
        let track = track
            .as_object()
            .ok_or_else(|| draft_error("each track must be an object"))?;
        let kind = track
            .get("type")
            .and_then(Value::as_str)
            .filter(|kind| !kind.is_empty())
            .ok_or_else(|| draft_error("track type is required"))?;
        let segments = track
            .get("segments")
            .and_then(Value::as_array)
            .ok_or_else(|| draft_error(format!("track {kind} segments must be an array")))?;
        if segments.len() > MAX_TRACK_ITEMS {
            return Err(draft_error(format!(
                "track {kind} segments exceeds {MAX_TRACK_ITEMS} items"
            )));
        }
        if let Some(transitions) = track.get("transitions") {
            let transitions = transitions
                .as_array()
                .ok_or_else(|| draft_error(format!("track {kind} transitions must be an array")))?;
            if transitions.len() > MAX_TRACK_ITEMS {
                return Err(draft_error(format!(
                    "track {kind} transitions exceeds {MAX_TRACK_ITEMS} items"
                )));
            }
        }
    }
    if serde_json::to_vec(value)
        .map(|bytes| bytes.len() as u64)
        .unwrap_or(u64::MAX)
        > MAX_DRAFT_BYTES
    {
        return Err(PluginError::Invalid(format!(
            "draft exceeds {MAX_DRAFT_BYTES} bytes"
        )));
    }
    Ok(())
}

fn load_draft(root: &SafeRoot, name: &str) -> Result<(Value, String), PluginError> {
    let rel = draft_rel(name)?;
    let bytes = root.read_bounded(&rel, MAX_DRAFT_BYTES)?;
    let text =
        std::str::from_utf8(&bytes).map_err(|_| PluginError::Parse("draft is not UTF-8".into()))?;
    let draft: Value = serde_json::from_str(text)
        .map_err(|e| PluginError::Parse(format!("draft json invalid: {e}")))?;
    validate_draft(&draft)?;
    Ok((draft, rel))
}

fn draft_bytes(draft: &Value) -> Result<Vec<u8>, PluginError> {
    let bytes = serde_json::to_vec_pretty(draft)
        .map_err(|e| PluginError::Parse(format!("draft json invalid: {e}")))?;
    if bytes.len() as u64 > MAX_DRAFT_BYTES {
        return Err(PluginError::Invalid(format!(
            "draft exceeds {MAX_DRAFT_BYTES} bytes"
        )));
    }
    Ok(bytes)
}

fn persist_draft(root: &SafeRoot, rel: &str, draft: &Value) -> Result<usize, PluginError> {
    let bytes = draft_bytes(draft)?;
    root.write_atomic(rel, &bytes, MAX_DRAFT_BYTES)?;
    Ok(bytes.len())
}

fn next_id(prefix: &str, items: &[Value]) -> String {
    let mut index = items.len() + 1;
    loop {
        let candidate = format!("{prefix}-{index}");
        let exists = items
            .iter()
            .any(|item| item.get("id").and_then(Value::as_str) == Some(candidate.as_str()));
        if !exists {
            return candidate;
        }
        index += 1;
    }
}

fn draft_summary(draft: &Value, rel: &str) -> Value {
    let material_count = |key: &str| {
        draft
            .get("materials")
            .and_then(|materials| materials.get(key))
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0)
    };
    let canvas = draft.get("canvas_config").cloned().unwrap_or(Value::Null);
    json!({
        "path": rel,
        "format": draft.get("format").cloned().unwrap_or(Value::Null),
        "version": draft.get("version").cloned().unwrap_or(Value::Null),
        "name": draft.get("name").cloned().unwrap_or(Value::Null),
        "canvas": canvas,
        "width": draft.pointer("/canvas_config/width").cloned().unwrap_or(Value::Null),
        "height": draft.pointer("/canvas_config/height").cloned().unwrap_or(Value::Null),
        "fps": draft.get("fps").cloned().unwrap_or(Value::Null),
        "duration_ms": draft.get("duration_ms").cloned().unwrap_or(Value::Null),
        "texts": material_count("texts"),
        "audios": material_count("audios"),
        "transitions": material_count("transitions"),
        "tracks": draft
            .get("tracks")
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::API_VERSION;
    use serde_json::json;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(label: &str) -> PathBuf {
        let id = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir =
            std::env::temp_dir().join(format!("gd-jianying-{label}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn action(id: &str) -> PluginAction {
        PluginAction {
            id: id.into(),
            summary: "s".into(),
            guide: "g".into(),
            mutating: true,
        }
    }

    fn fixture_draft() -> Value {
        json!({
            "format": DRAFT_FORMAT,
            "version": 1,
            "name": "fixture",
            "canvas_config": {"width": 1080, "height": 1920, "ratio": "9:16"},
            "fps": 30,
            "duration_ms": 3000,
            "materials": {"texts": [], "audios": [], "transitions": []},
            "tracks": [
                {"type": "video", "segments": [], "transitions": []},
                {"type": "text", "segments": []},
                {"type": "audio", "segments": []}
            ]
        })
    }

    #[test]
    fn create_dry_run_confirm_and_inspect_flow() {
        let dir = temp_dir("create");
        let exec = JianyingExecutor::new(&dir).unwrap();

        // Dry-run is the default and writes nothing.
        let dry = exec
            .execute(
                &action("jianying.draft.create"),
                &json!({"name": "intro", "width": 1280, "height": 720}),
            )
            .unwrap();
        assert_eq!(dry["dry_run"], true);
        assert!(!dir.join("drafts/intro/draft_content.json").exists());

        // Real mutation requires confirm=true.
        let refused = exec
            .execute(
                &action("jianying.draft.create"),
                &json!({"name": "intro", "dry_run": false}),
            )
            .unwrap_err();
        assert_eq!(refused.code(), "confirmation_required");
        assert!(!dir.join("drafts/intro/draft_content.json").exists());

        let created = exec
            .execute(
                &action("jianying.draft.create"),
                &json!({"name": "intro", "width": 1280, "height": 720, "dry_run": false, "confirm": true}),
            )
            .unwrap();
        assert_eq!(created["dry_run"], false);
        let path = dir.join("drafts/intro/draft_content.json");
        assert!(path.is_file());
        let draft: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        validate_draft(&draft).unwrap();
        assert_eq!(draft["canvas_config"]["ratio"], "16:9");

        // Second create refuses to overwrite.
        assert!(exec
            .execute(
                &action("jianying.draft.create"),
                &json!({"name": "intro", "dry_run": false, "confirm": true}),
            )
            .is_err());

        let inspected = exec
            .execute(&action("jianying.draft.inspect"), &json!({"name": "intro"}))
            .unwrap();
        assert_eq!(inspected["draft"]["width"], 1280);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_and_add_text_transition_audio_then_export() {
        let dir = temp_dir("flow");
        let exec = JianyingExecutor::new(&dir).unwrap();
        fs::create_dir_all(dir.join("fixtures")).unwrap();
        fs::write(
            dir.join("fixtures/sample.json"),
            serde_json::to_vec_pretty(&fixture_draft()).unwrap(),
        )
        .unwrap();
        fs::create_dir_all(dir.join("assets")).unwrap();
        fs::write(dir.join("assets/bgm.mp3"), b"not-real-audio-but-bounded").unwrap();

        // Import dry-run first, then commit.
        let dry_import = exec
            .execute(
                &action("jianying.draft.import"),
                &json!({"source": "fixtures/sample.json", "name": "demo"}),
            )
            .unwrap();
        assert_eq!(dry_import["dry_run"], true);
        assert!(!dir.join("drafts/demo/draft_content.json").exists());
        exec.execute(
            &action("jianying.draft.import"),
            &json!({"source": "fixtures/sample.json", "name": "demo", "dry_run": false, "confirm": true}),
        )
        .unwrap();

        // Text add: dry-run does not persist, real add does.
        let before = fs::read(dir.join("drafts/demo/draft_content.json")).unwrap();
        let text_dry = exec
            .execute(
                &action("jianying.text.add"),
                &json!({"name": "demo", "text": "Hello 剪映", "start_ms": 100, "duration_ms": 1500}),
            )
            .unwrap();
        assert_eq!(text_dry["dry_run"], true);
        assert_eq!(
            fs::read(dir.join("drafts/demo/draft_content.json")).unwrap(),
            before
        );

        let text_done = exec
            .execute(
                &action("jianying.text.add"),
                &json!({"name": "demo", "text": "Hello 剪映", "start_ms": 100, "duration_ms": 1500, "dry_run": false, "confirm": true}),
            )
            .unwrap();
        assert_eq!(text_done["material_count"], 1);
        assert_eq!(text_done["segment_count"], 1);
        assert_ne!(
            fs::read(dir.join("drafts/demo/draft_content.json")).unwrap(),
            before
        );

        let transition = exec
            .execute(
                &action("jianying.transition.add"),
                &json!({"name": "demo", "effect": "fade", "duration_ms": 800, "at_ms": 500, "dry_run": false, "confirm": true}),
            )
            .unwrap();
        assert_eq!(transition["effect"], "fade");
        assert!(exec
            .execute(
                &action("jianying.transition.add"),
                &json!({"name": "demo", "effect": "explode", "dry_run": false, "confirm": true}),
            )
            .is_err());
        assert!(exec
            .execute(
                &action("jianying.transition.add"),
                &json!({"name": "demo", "effect": "fade", "at_ms": 999999}),
            )
            .is_err());

        let audio = exec
            .execute(
                &action("jianying.audio.add"),
                &json!({"name": "demo", "asset": "assets/bgm.mp3", "start_ms": 0, "duration_ms": 3400, "volume": 0.8, "dry_run": false, "confirm": true}),
            )
            .unwrap();
        assert_eq!(audio["asset"], "assets/bgm.mp3");
        assert_eq!(audio["material_count"], 1);
        assert!(exec
            .execute(
                &action("jianying.audio.add"),
                &json!({"name": "demo", "asset": "assets/missing.mp3"}),
            )
            .is_err());

        let inspected = exec
            .execute(&action("jianying.draft.inspect"), &json!({"name": "demo"}))
            .unwrap();
        assert_eq!(inspected["draft"]["texts"], 1);
        assert_eq!(inspected["draft"]["audios"], 1);
        assert_eq!(inspected["draft"]["transitions"], 1);
        assert_eq!(inspected["draft"]["duration_ms"], 3400);

        let export_dry = exec
            .execute(&action("jianying.draft.export"), &json!({"name": "demo"}))
            .unwrap();
        assert_eq!(export_dry["dry_run"], true);
        assert!(!dir.join("exports/demo").exists());
        let exported = exec
            .execute(
                &action("jianying.draft.export"),
                &json!({"name": "demo", "dry_run": false, "confirm": true}),
            )
            .unwrap();
        assert_eq!(exported["dry_run"], false);
        assert!(dir.join("exports/demo/draft_content.json").is_file());
        let summary: Value =
            serde_json::from_slice(&fs::read(dir.join("exports/demo/draft_summary.json")).unwrap())
                .unwrap();
        assert_eq!(summary["format"], EXPORT_FORMAT);
        assert_eq!(summary["draft"]["texts"], 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_traversal_symlinks_oversize_and_bad_schemas() {
        let dir = temp_dir("unsafe");
        let outside = temp_dir("outside");
        let exec = JianyingExecutor::new(&dir).unwrap();
        fs::write(
            outside.join("draft.json"),
            serde_json::to_vec(&fixture_draft()).unwrap(),
        )
        .unwrap();

        // Traversal / absolute paths.
        assert!(exec
            .execute(
                &action("jianying.draft.import"),
                &json!({"source": "../outside/draft.json", "name": "x"}),
            )
            .is_err());
        assert!(exec
            .execute(
                &action("jianying.draft.import"),
                &json!({"source": outside.join("draft.json").to_string_lossy(), "name": "x"}),
            )
            .is_err());
        assert!(exec
            .execute(
                &action("jianying.draft.create"),
                &json!({"name": "../escape"})
            )
            .is_err());

        // Symlinked fixture escaping root.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.join("draft.json"), dir.join("linked.json"))
                .unwrap();
            assert!(exec
                .execute(
                    &action("jianying.draft.import"),
                    &json!({"source": "linked.json", "name": "x"}),
                )
                .is_err());
        }

        // Invalid JSON and invalid schema.
        fs::write(dir.join("bad.json"), b"{").unwrap();
        assert!(exec
            .execute(
                &action("jianying.draft.import"),
                &json!({"source": "bad.json", "name": "x"})
            )
            .is_err());
        let mut bad_schema = fixture_draft();
        bad_schema["format"] = json!("other.format");
        fs::write(
            dir.join("bad-schema.json"),
            serde_json::to_vec(&bad_schema).unwrap(),
        )
        .unwrap();
        assert!(exec
            .execute(
                &action("jianying.draft.import"),
                &json!({"source": "bad-schema.json", "name": "x"})
            )
            .is_err());

        // Oversize source read is bounded.
        fs::write(
            dir.join("huge.json"),
            vec![b' '; MAX_DRAFT_BYTES as usize + 1],
        )
        .unwrap();
        assert!(exec
            .execute(
                &action("jianying.draft.import"),
                &json!({"source": "huge.json", "name": "x"})
            )
            .is_err());

        // Oversize text / invalid asset extension.
        exec.execute(
            &action("jianying.draft.create"),
            &json!({"name": "ok", "dry_run": false, "confirm": true}),
        )
        .unwrap();
        let long_text = "x".repeat(MAX_TEXT_CHARS + 1);
        assert!(exec
            .execute(
                &action("jianying.text.add"),
                &json!({"name": "ok", "text": long_text}),
            )
            .is_err());
        fs::write(dir.join("bad.txt"), b"x").unwrap();
        assert!(exec
            .execute(
                &action("jianying.audio.add"),
                &json!({"name": "ok", "asset": "bad.txt"}),
            )
            .is_err());
        assert!(exec
            .execute(&action("jianying.unknown"), &json!({}))
            .is_err());
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&outside);
    }

    #[test]
    fn draft_has_expected_versioned_shape() {
        let draft = fixture_draft();
        validate_draft(&draft).unwrap();
        assert_eq!(API_VERSION, 1);
        assert_eq!(DRAFT_FORMAT, "goldendive.jianying.draft.v1");
    }
}
