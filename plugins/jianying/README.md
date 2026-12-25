# Jianying / CapCut Draft Plugin (goldendive 1.0 plugin package)

Optional vertical plugin package for local Jianying/CapCut-style draft authoring.
The package contains declarative metadata, guides, fixtures and documentation only;
all execution goes through the host's `PluginExecutor` binding
(`gd_plugin::JianyingExecutor`) inside the host's designated project directory.

## Provenance and license

- Source: original goldendive work (`source: "original"`); not copied from
  Skypro/OpenSkydive/StarDive or from proprietary ByteDance/CapCut/Jianying code.
- Not affiliated with or endorsed by ByteDance/Jianying/CapCut. The draft format is
  a documented, original goldendive JSON subset (`goldendive.jianying.draft.v1`),
  not a claim of full proprietary `draft_content.json` compatibility.
- License: PolyForm Noncommercial 1.0.0 (see `LICENSE` in this directory and the
  repository root `LICENSE`/`NOTICE.md`).
- API version: 1; catalog version: 2; minimum goldendive: 1.0.0.
- No bundled binary assets and no network access.

## Actions

All actions operate on paths relative to the host-provided project directory.
Mutating actions default to `dry_run: true` (validate/plan only, no writes); real
writes require **both** `dry_run: false` and `confirm: true`. Unconfirmed writes
fail with error code `confirmation_required`. Paths are validated component by
component: absolute paths, `.`/`..`, NUL bytes and symlinks anywhere in the path
are rejected. Writes are atomic (temp file + rename in the same directory) and
size-bounded.

| Action | Mutating | Args | Behavior |
|---|---|---|---|
| `jianying.draft.create` | yes | `name`, `width` 16..=7680 (1080), `height` (1920), `fps` 1..=120 (30), `duration_ms` (3000), `dry_run`, `confirm` | Creates `drafts/<name>/draft_content.json`; refuses existing drafts. |
| `jianying.draft.import` | yes | `source` (relative file, ≤2 MiB), `name`, `dry_run`, `confirm` | Validates a `goldendive.jianying.draft.v1` JSON file and copies it into `drafts/<name>/draft_content.json`; refuses existing drafts. |
| `jianying.draft.inspect` | no | `name` | Read-only summary of canvas, fps, duration and material counts. |
| `jianying.text.add` | yes | `name`, `text` (≤2000 chars), `start_ms` (0), `duration_ms` (3000), `font_size` 8..=512 (48), `dry_run`, `confirm` | Appends a text material and text track segment; extends draft duration if needed. |
| `jianying.transition.add` | yes | `name`, `effect` `fade|dissolve|slide|wipe|zoom`, `duration_ms` 100..=10000 (500), `at_ms` (0, ≤ draft duration), `dry_run`, `confirm` | Appends a transition material and video track transition. |
| `jianying.audio.add` | yes | `name`, `asset` (relative audio file under project dir), `start_ms` (0), `duration_ms` (3000), `volume` 0.0..=2.0 (1.0), `dry_run`, `confirm` | Validates asset path/extension/size (≤64 MiB, metadata only) and appends an audio material + audio track segment. |
| `jianying.draft.export` | yes | `name`, `target` (default `exports/<name>`), `dry_run`, `confirm` | Writes `draft_content.json` and `draft_summary.json` (`goldendive.jianying.export.v1`) under `target`. |

`name` is 1–64 letters/digits/`-`/`_` (no path separators or dots). Draft JSON
is limited to 2 MiB, 512 materials per kind, 32 tracks and 256 segments/transitions
per track. Missing files, malformed JSON, unsupported schema versions, bad
effects/extensions and oversize inputs return structured errors; no action
fakes success.

## Project directory layout

```
<project dir>/
  fixtures/sample_draft.json      # copy of bundled fixture for import tests
  assets/bgm.mp3                  # user-provided audio asset (not bundled)
  drafts/<name>/draft_content.json
  exports/<name>/draft_content.json
  exports/<name>/draft_summary.json
```

## Draft format (`goldendive.jianying.draft.v1`)

```json
{
  "format": "goldendive.jianying.draft.v1",
  "version": 1,
  "name": "sample",
  "canvas_config": {"width": 1080, "height": 1920, "ratio": "9:16"},
  "fps": 30,
  "duration_ms": 3000,
  "materials": {"texts": [], "audios": [], "transitions": []},
  "tracks": [
    {"type": "video", "segments": [], "transitions": []},
    {"type": "text", "segments": []},
    {"type": "audio", "segments": []}
  ]
}
```

See `fixtures/sample_draft.json` for the template. Imported files are validated
strictly against this shape.

## Host wiring

```rust
use std::sync::Arc;
use gd_plugin::{JianyingExecutor, PluginRegistry, PluginRuntime};

let mut registry = PluginRegistry::new();
registry.load_from_dir(std::path::Path::new("plugins/jianying"))?;
let runtime = PluginRuntime::new(
    registry,
    Arc::new(JianyingExecutor::new("/path/to/project-dir")?),
);
let out = runtime.execute(
    "jianying.draft.create",
    &serde_json::json!({"name": "intro", "dry_run": true}),
)?;
```

## Limits / not supported

- No real Jianying/CapCut application launch, UI automation, media encoding, or
  proprietary binary project files.
- No remote URLs, network downloads, arbitrary shell commands or foreground input.
- Audio assets are path/size/extension validated only; audio content is not decoded.
