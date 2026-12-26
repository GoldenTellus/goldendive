# GoldendiveNative — macOS native helper

Phase 0 native macOS helper (scope C-01, OS-06; audio/TTS slice of C-04/E-03).
It is **protocol-first and honest**: JSONL stdin/stdout envelope or owner-only
AF_UNIX socket envelope, request authentication, health/preflight reporting,
reset/shutdown, the read-only `ax` op, query/element/action ops, app and window
lifecycle, screen/display capture, synthetic input, real `AVAudioEngine`
microphone capture/playback and `AVSpeechSynthesizer` system-TTS fallback.
Every op validates arguments and fails closed on missing permissions;
unsupported sub-features return a structured error instead of faking success.

- Target: macOS 14+ Apple Silicon (arm64), Swift 6.3 / Xcode.
- Dependencies: Foundation, AppKit, ApplicationServices, CoreGraphics,
  ScreenCaptureKit, ImageIO, UniformTypeIdentifiers, Vision (optional via
  `#if canImport`), AVFoundation/AVFAudio (`AVAudioEngine`,
  `AVAudioPlayerNode`, `AVAudioConverter`, `AVSpeechSynthesizer`,
  `AVCaptureDevice`), Carbon/IOSurface keycodes, IOKit. No third-party packages,
  no private APIs, no network, no shelling out, no AppleScript for core ops.
- Executable: `GoldendiveNative`.

## Status / operations

All C-01 ops are implemented on real macOS APIs:

| Op | Behavior |
|---|---|
| `ping`, `health` | `ok:true` with `pid`, `version`, `accessibility`, `screenRecording`, `auth_required`, `session` (`active` / `locked` / `not-on-console` / `no-session`); `ping` adds `pong`. Read-only TCC preflight + IOKit/CGSession lock state. |
| `reset` | Clears transient in-memory state (AX capture tables, clicked-target state, request/auth counters). Returns `reset:true`, `reset_count`, `cleared_requests`, `cleared_auth_failures`. Monotonic `capture_id` sequence is retained. Optional `app` accepts string/null (state is cleared globally). |
| `shutdown`, `bye` | Replies `{"ok":true,"shutdown":true,"pid":N}` then exits 0. |
| `ax` | Read-only bounded AX tree; stores snapshot metadata for `element`/`act`/`click`/`scroll`. Secure fields/subtrees are never listed or read (`AXValue` is never read). See [`ax`](#ax-read-only). |
| `query` | Bounded AX read filtered by `role`, `title`, `label`, `id`, `text`/`query`, `match` (`contains` default / `exact`), `limit` (1–150, default 50). Returns matching existing snapshot indices and stores a capture. |
| `element` | Resolves an index/token from an `ax`/`query` capture (fresh AX re-walk with staleness check) or `want {id?, text?}`; returns live centre `x`/`y` (global points), `label`, `role`, `n`, `capture_id`, `table`. |
| `act` | Performs a whitelisted AX action (`AXPress`, `AXConfirm`, `AXShowMenu`, `AXShowDefaultUI`, `AXShowAlternateUI`, `AXPick`, `AXCancel`, `AXIncrement`, `AXDecrement`, `AXOpen`, `AXRaise`, `AXScroll*`, or `focus`) on a snapshot element. Menu bar items are refused. Consume/delete targets require a registered single-use authorization card (`auth_card_id`), never a selection ordinal. |
| `ax.directory` | Bounded Finder directory rows (`name`, `kind`, `path`, `n`, `token`) for the selected window with `dir_<UUID>` row/capture tokens bound to the current directory fingerprint + capture. Supports `window_id`/`window`/`wid`, `window_title`, `name`/`names` (1–3), `limit` (1–80, default 80). Secure rows are skipped. See [AX directory and controls](#ax-directory-folder-actions-and-controls). |
| `ax.directory.local` | Finder-only local ordinary directory scope: issues `dir_local-<UUID>` tokens. Rejects non-Finder apps and iCloud/CloudStorage/Drive/network paths (`directory_not_local`), path traversal/control characters (`invalid_args`), and validates row containment/existence/type; non-local rows are skipped with `truncated:true`. |
| `ax.directory.window` | Narrows a directory query by `app`, `window_id`/`window`/`wid`, `window_title`, `direction` (`left`/`right`/`top`/`bottom`, rows on that side of the window centre; rows without frames excluded when set), and `name`/`names` (1–3). Bounded (80 rows) and returns `scope:"window"`. |
| `open_folder` | Binds a directory row token (or `directory_token` + `row`/`name`) + gesture (`open` default / `double` / `shortcut`) + route (`background` default / `drive`). Revalidates the directory fingerprint + row before acting (fail-closed `stale`); consumes all tokens for the capture so nothing replays. Local rows open via native AX action/menu without activation; cloud/Drive rows may activate the app but must re-check frontmost (`needs_focus` on mismatch). Result unknown => `opened:false`, `directory_status:"pending"`, `effect:"unverifiable"`, `observed:true`, `replay:false`; never retries. |
| `ax.query`, `ax.controls` | Visible controls from a fresh AX snapshot (or an unconsumed `capture_id` with owner check), at most **3 candidates per turn**, 350 ms budget (`timeout` on exceed), 45 s candidate expiry. Candidates carry `pick_id` (`pick_<capture>-<n>`), `ordinal`, `n`, role/title/label/frame metadata; secrets/secure subtrees are never listed and `AXValue` is never read. Selection fields (`choice`/`pick_id`/`ordinal`/`candidate`) consume the turn/capture and require re-query; stale candidates/captures fail `stale`. |
| `ax.controls.table` | Bounded table metadata from the same snapshot path: tables with `role`, `title`, `row_count`, `column_count`, `headers`, and rows/cells metadata (`controls_table` `ui_<capture>`); secure fields/subtrees never listed, no `AXValue` reads. |
| `pid` | Frontmost app when `app` is omitted; otherwise the running app matching `app` (bundle id or name). Returns `pid`, `app`, `bundle_id`, `frontmost`. Never launches an app. |
| `windows` | Lists windows via `CGWindowListCopyWindowInfo`: default on-screen layer-0 windows ≥ 50×50 (`all:true` includes other layers/sizes, `onscreen:false` includes off-screen, optional `app` filter). Each row has `id`, `windowId`, `pid`, `app`, `title`, `x`, `y`, `width`, `height`, `layer`, `onscreen`, `alpha`, `scale`, `display_id`. |
| `window` | Explicit `window` id, or the main window of `app` (or frontmost when omitted). Returns the same fields as a `windows` row. |
| `quit` | `NSRunningApplication.terminate()` on a running app, waiting up to `timeout_ms` (500–15000, default 5000). Returns `state`: `quit` / `not-running` / `running`, plus `app`, `name`, `pid` where known. Refuses Finder/Dock/loginwindow/SystemUIServer/ControlCenter/NotificationCenter/WindowManager and the helper itself. Never launches or force-quits. |
| `open` | Opens `target` (alias `text`; 1–200 printable chars, no control chars; `background` ignored). URL schemes `http`/`https`/`mailto` open via `NSWorkspace` (web opens poll frontmost up to ~1.5 s and report `verified`); any other scheme is refused before launch with `code:"denied"` and error starting `denied: open_scheme_refused:`. Existing non-app paths (`~` expanded) open as `kind:"folder"` / `"file"`; missing path-like targets are `not_found`. `.app` paths, bundle ids and plain app names first resolve a running app via `RunningApps.resolve` (`kind:"app"`, `app`, `pid`, `bundle_id`), then fall back to `AppLocator` (LaunchServices bundle id, `.app` path, or case-insensitive name under `/Applications`, `/System/Applications`, `~/Applications`) and launch the non-running app via `NSWorkspace` (`kind:"app"`, `app`, `bundle_id`, `path`, `launched:true`, `state:"launched"`). Missing apps are `not_found`, ambiguous names are `ambiguous`. Returns `opened`, `kind`, `target`. Never quits anything. |
| `click` | AX action or pointer click. Target is a snapshot element (`target`/`index`/`token`) or coordinates (`target` `[x,y]`, or `x`,`y`). Supports `button` (`left`/`right`/`middle`), `count` 1–10, `hold_ms` 0–5000 (default 22), `modifiers` (`cmd`/`shift`/`alt`/`ctrl`/`fn`), `route` (`background` default, `foreground`/`hid`), `window`+`size`. Left single click prefers `AXPress` on elements; editable fields get `AXFocus`; right click prefers `AXShowMenu`; multi-click prefers `AXOpen`; otherwise falls back to a pointer click at the element centre. |
| `drag` | `from`/`to` points (`[x,y]` or `{x,y}`), optional `modifiers`, `window`+`size`, `steps` 2–64 (default 14; 14-step interpolation), `route`. |
| `scroll` | `target` snapshot element or coordinates, `direction` (`up`/`down`/`left`/`right`, default `down`), `pages` > 0 (clamped 0.1–10). Element targets try AX scroll actions on the element/ancestors first; otherwise wheel ticks (`360 px/page`, ≤60 px per tick, ≥14 ms apart). Supports `window`+`size`, `route`. |
| `type` | Unicode text (`\n`→Return, `\t`→Tab, CJK/emoji via UTF-16). Prefers non-secure editable target insertion via `AXSelectedText`/`AXValue` with readback, falling back to per-character CGEvent Unicode key events. Refuses secure focus/target and ambiguous multi-field targets. |
| `typetarget` | Read-only report: `found`, `fields`, `focused_role`, `secure`, `focus_secure`, `source` (`clicked`/`focused`/`only`/`clicked_focus`), `refusal`, `refused`, `role`, `label`, `multiline`, `window`. Secure focus returns `secure:true`/`focus_secure:true` with a refusal; no label/value is exposed. |
| `key` | xdotool-style key/chord (`Return`, `Escape`, `super+a`, `ctrl+shift+Tab`, keysym aliases), `repeat` 1–200. Sends to target in background via window-targeted CGEvent `postToPid`; `route:"foreground"` posts to HID. Refuses while a secure field has focus. |
| `frame` | Window capture with ScreenCaptureKit single-shot (`SCScreenshotManager`), `max_width`, `format` (`png` default / `jpeg`), `quality`, `ocr`, `path`/`output`, optional `window` id. Returns `png` or `jpeg` base64 (unless `path`), `width`, `height`, `scale`, `origin`, `window`/`windowId`, `hash`, `app`, `pid`, `display_id`, `format`, `mime`, `bytes`, optional OCR `text`. `stream:true` returns `unsupported`. |
| `hash` | FNV-1a 32-bit lowercase hex over the encoded PNG bytes of the window's current capture; returns `hash`, `width`, `height`, `window`, `app`, `pid`. |
| `screenshot` | Generic capture: region when region fields are present, display when `display`/`display_id` is present, window when `app`/`window` is present, else the main display. Same capture payload schema as `frame`/`fullscreen`/`region`. |
| `fullscreen`, `display_frame` | Capture a display (`display`/`display_id`, default main) via ScreenCaptureKit. Returns display metadata (`display_id`, `origin`, `scale`, `display_scale`, `rotation`, `display_name`) and image fields. |
| `region` | Capture a global-point rectangle (`region`/`rect` `[x,y,w,h]` or `{x,y,width,height}`, or `x`/`y`/`width`/`height`), optional `display`/`display_id`. The region must lie within one display. Returns `region`, `origin`, `display_id`, `origin`, `display_origin`, `scale`, `rotation`, `display_scale`, and image fields. |
| `displays` | CoreGraphics display inventory: `id`/`display_id`, `uuid`, `name`, `x`,`y`,`width`,`height`, `origin`, `size`, `pixel_width`,`pixel_height`, `pixel_size`, `scale`, `rotation`, `main`, `builtin`, `mirrored`, `mirror_of`, `mirror_group`, `online`, `active`, `asleep`; plus `main_display_id`, `coordinate_space`. No TCC permission required. |
| `mirror_status` | Mirror grouping from CoreGraphics: `mirrored`, `display_count`, `display_ids`, `mirror_groups:[{master, ids, mirrors}]`, `main_display_id`, `coordinate_space`. No TCC permission required. |
| `audio.status` | Read-only status: microphone permission (`granted`/`denied`/`undetermined`/`restricted`), format, capture state/queue/stats, playback state/mute/queue/last end, speech speaking/current utterance/last event/last `audio_end_id`/counters/voice count. Preflights TCC only; never prompts. |
| `audio.permission.request` | Explicit microphone permission request (owner/UI only; see [Audio capture, playback and system TTS](#audio-capture-playback-and-system-tts)). `timeout_ms` 100–60000 (default 15000); returns `microphone`, `granted`, `prompted`. Fails `timeout` if unresolved. |
| `audio.capture.start` | Start `AVAudioEngine` capture with optional `sample_rate`/`sample_rate_hz` (8000–192000, default 24000), `frame_ms` (1–1000, default 20), `max_queue_frames` (1–4096, default 64). Fail-closed `permission` (no prompt) / `screen_locked` / `busy`. |
| `audio.capture.stop` | Stop capture, flush the partial tail as one frame, keep queued frames for `read`. Returns `stopped`, `partial_samples_flushed`, state/stats. |
| `audio.capture.cancel` | Stop capture and discard queued plus partial frames. Returns `cancelled`, `was_active`, discarded counts. |
| `audio.capture.read` | Drain bounded PCM16 frames: `max_frames` 1–4096 (default 32), `max_bytes` 2–524288 (default 65536). Returns `frames:[{seq,timestamp_ms,sample_rate,samples,bytes,rms,pcm}]`, counts and remaining sizes. Frames are never split; oversized head frame yields 0 frames with `remaining_frames>0`. |
| `audio.play` | Enqueue base64 little-endian PCM16 (`pcm`/`pcm_base64`, max 256 KiB raw), optional `sample_rate` 8000–192000 (default 24000; must match active stream), `frame_ms` 1–1000 (default 20). Bounded queue (1024 frames / 240000 samples; overflow `busy`, atomic reject). Returns `play_id`, `audio_end_id`, counts, `state`. `denied` while muted. |
| `audio.stop` | Flush playback with reason `stop` (default), `interrupt` or `barge_in`; `barge_in:true` (or reason `barge_in`/`interrupt`) also stops speech. Returns flushed counts, ids, `state`, `speech_stopped`, `speaking`. |
| `audio.mute` | Requires boolean `muted`. Muting flushes playback (`mute`), stops speech (`mute`), and makes `audio.play`/`tts.speak` fail `denied`. Returns muted/changed/flush/speech fields. |
| `audio.barge_in` | Cancel active playback and speech (`barge_in`), flushing queues and emitting cancelled audio-end events. Returns ids/state. |
| `tts.speak` | System `AVSpeechSynthesizer` fallback. Non-empty `text` ≤2000 scalar chars; optional `voice` (id/name/language), `language`, `rate` multiplier 0.25–2.0 (default 1.0 → AV 0.5), `pitch` 0.5–2.0, `volume` 0–1. Replaces active speech. Returns `speech_fallback:true`, `utterance_id` (`speech-N`), `audio_end_id` (`system-N`), resolved voice/language, rate/pitch/volume, `speaking`, replaced ids. Text is never echoed or logged. |
| `tts.stop` | Stop speech with optional `reason` (`stop`/`interrupt`/`barge_in`/`mute`, default `stop`) and `boundary` (`immediate`/`word`, default `immediate`). Returns `stopped`, ids, reason/boundary, `speaking`, `speech_fallback:true`. |
| `tts.voices` | List system voices (`id`, `name`, `language`, `quality`), optional `language` exact/prefix filter and `limit` 1–200 (default 100). Returns `voices`, `count`, `total`, `limit`. |
| Any other op | `ok:false`, `code:"unsupported"`, `error:"unsupported: unknown op '<sanitized>'"`. |

### Error codes

`auth_failed`, `invalid_args`, `permission`, `not_found`, `ambiguous`,
`unimplemented`, `unsupported`, `failed`, `needs_focus`, `screen_locked`,
`timeout`, `denied`, `stale`, `busy`.

Error replies are `{"id":N,"ok":false,"code":"...","error":"<code>: ..."}`
with no payload fields. `error` is sanitized/bounded; the auth token and typed
text/password contents never appear in replies or errors.

## Coordinate and pixel conventions

- Global screen points: CoreGraphics top-left origin (`CGDisplayBounds`,
  `CGWindowList`). AX frames and `windows`/`window`/`element` are already in
  this space.
- Window capture pixels: `frame`/`hash` return `width`/`height` in captured
  pixels and `scale = width / windowFrame.width` (capture pixels per point,
  reduced by `max_width`). `origin` is the window frame's global points origin.
- Display capture: `displays` reports `bounds` in global points (`origin`,
  `size`), native `pixel_size`, and backing `scale`; `rotation` is degrees from
  `CGDisplayRotation`. `display_frame`/`fullscreen` return actual captured pixel
  `width`/`height` and `scale = width / displayBounds.width`.
- `click`/`drag`/`scroll` coordinates are **global screen points** by default.
  When `size` (`[w,h]` or `{width,height}`) is supplied, coordinates are in the
  pixel space of the window's captured frame (window from `window`/`window_id`/
  `wid`, else the app's main window), converted by
  `global = windowFrame.origin + pixel * windowFrame.size / size`.
- Element indices are 1-based snapshot indices. Pass `capture_id`, `token`
  (`"c7:17"`), or `target` (`17` or `"c7:17"`); omitting all uses the app's
  latest capture. A capture owned by another pid, a pruned capture id, or a
  live element that no longer matches the snapshot fails with `stale`.

## AX and actions

The read-only `ax` op resolves a running app (`app` = bundle id or
localized/display name) and returns a bounded tree (`text`, `elements`,
`capture_id`, `table`, `app`, `frame`, ...). It never launches or activates an
app. Tree source is `AXUIElementCreateApplication(pid)` main → focused → first
window → app element; only public read-only calls are used; 0.5 s per-element
AX messaging timeout; fail-closed gate reads only role/subrole/identifier first.
Bounds: 150 elements, depth 24, 1200 visited nodes, 80 children/node, 200-char
cleaned text. `x`/`y`/`w`/`h` are rounded global screen points.

Security boundary for AX: if **role, subrole or identifier** contains
`secure`, `password` or `passcode` (case-insensitive), the element and its
subtree are skipped fail-closed. `AXValue` is never read for `ax`; `value` is
never emitted. A missing/empty/errored gate attribute skips the node/subtree
and marks `truncated` (secure skips do not). `element`/`act`/`click`/`scroll`
re-walk the live tree with the same gate, verify the snapshot element is still
the same (role/title/label/placeholder/id/frame), and refuse secure elements.
Menu bar items (`AXMenuBarItem`, descendants of a menu bar) are refused by
`act`/`click`. `ax` success payload shape is unchanged from the scaffold
(`capture_id`/`table` share a monotonic per-process counter, not reset).

`query` uses the same bounded reader/builder and filter; it stores a capture so
returned `n` values can be used by `element`/`act`/`click`/`scroll`.
`element` with `want` scores live elements by `id` exact (3), label/title exact
(2), prefix (1).

`act` action names are canonicalized (`press` → `AXPress`, `focus` → special
`AXFocus`). Unknown actions are `invalid_args`; a missing AX action is `failed`.

## AX directory, folder actions and controls

### Directory rows and tokens (`ax.directory*`)

- `ax.directory` returns the first backend window matching `app` (default `Finder`),
  `window_id`/`window`/`wid`, `window_title`, optional `direction` only for
  `ax.directory.window`, optional name filter (`name` or `names` 1–3 exact
  case-insensitive) and `limit` 1–80 (default 80). Rows are validated path
  components (no `/`, `\`, control characters, `.`/`..`, blank), sorted in
  backend order and 1-based `n`. Secure rows are skipped before tokenization.
- Each query uses a monotonic directory capture (`capture_id` `dN`, `table`
  `tdN`) and returns:
  `scope` (`general`/`local`/`window`), `app`, `pid`, `window_id`,
  `window_title`, `path`, `path_scope`, `local_only`, `rows:[{n,name,kind,path,
  token,x?,y?,w?,h?}]`, `count`, `total`, `truncated`, `capture_id`, `table`,
  `directory_token`, `token_ttl_ms` (45 000) and optional `direction`/`names`.
- `directory_token` is the capture token; each row also has its own `token`.
  Tokens are `dir_<UUID>` for general/window queries and `dir_local-<UUID>` for
  `ax.directory.local`. Tokens expire after 45 s (configurable in tests) and are
  kept in a bounded store.
- `ax.directory.local` additionally requires the resolved app to be Finder
  (`directory_local_requires_finder`) and validates the directory with
  `AXLocalPathProbing`: absolute path, no control characters, no `.`/`..`
  components, no `//`/trailing slash/scheme; path scope must be `.local` (iCloud
  `Library/Mobile Documents`, `Library/CloudStorage`, Google Drive/OneDrive/
  Dropbox, `/Network` and non-local volumes are rejected with
  `denied: directory_not_local: ...`). Rows must remain contained in the
  directory; non-local/missing/type-mismatched rows are skipped and mark
  `truncated:true`. Directory must exist and be a directory; symlinks are
  rejected fail-closed.
- Row cap: source rows beyond 80 are ignored (matching AX list children cap) and
  `truncated:true`; all AX tree caps remain 150 elements/24 depth/1200 visited/
  80 children. Secure rows/subtrees and `AXValue` are never read or listed.

### Folder action (`open_folder`)

- Input: row `token` (preferred) or `directory_token` plus `row` (1-based) or
  `name`; `gesture` (`open` default, `double`, `shortcut`); `route`
  (`background` default, `drive`) or legacy `mode`. Row must be kind `folder`;
  secure rows are never tokenized or openable.
- Before acting, the helper re-reads the directory from the backend, revalidates
  window/path/title, recomputes the fingerprint over validated non-secure rows
  and re-checks the bound row + local scope. Any mismatch, unreadable directory,
  expired/unknown token or local scope change fails closed with `stale`.
- Tokens for the capture are consumed before the one action attempt, so a
  second call with the same row/capture token is `stale` (explicit no-replay).
- Local ordinary folders: one native AX action (`AXOpen` if available else
  `AXPress` on the row) — no pointer injection, no app activation.
- Cloud/Drive/network rows: the helper may activate the app, then polls
  frontmost up to 5×40 ms; if the target is not frontmost it returns
  `needs_focus` and never acts. If frontmost, it performs one native AX action.
- Result is always observation-first: `opened` (best-effort), `directory_status`
  (`opened`/`pending`), `effect:"unverifiable"`, `observed:true`, `replay:false`,
  `via` (`ax-menu` / `app-activate+ax-menu`), `row`, `path`, `path_scope`,
  `gesture`, `route`, `capture_id`, `table`, `token_consumed:true`. Unknown
  results return `opened:false`/`pending` and are never retried or replayed.

### Visible controls (`ax.query`, `ax.controls`, `ax.controls.table`)

- Query uses a fresh bounded AX snapshot (same reader/secure gate/no-`AXValue`
  path as `ax`) or an explicit unconsumed `capture_id` whose owner app matches
  (`app` resolves to the capture pid; unknown/foreign/consumed capture ->
  `stale`).
- Visible controls are control-role elements with non-zero frame; secure roles/
  identifiers and secure subtrees are excluded fail-closed. At most **3**
  candidates per turn are returned in deterministic `(y,x,n)` order with
  `pick_id` (`pick_<capture>-<n>`), `ordinal` 1–3, `n`, role/title/label/id/help,
  `enabled`, `x/y/w/h` and `dangerous` intent when detected. Response includes
  `query_id`/`turn_id`, `capture_id`, `table`, `controls_table` (`ui_<capture>`),
  `candidates`, schema-compatible `elements`, `count`, `total_controls`,
  `truncated`, `budget_ms:350`, `candidate_ttl_ms:45000`.
- Budget: the query is aborted with `timeout` when elapsed time exceeds 350 ms.
  Candidates expire after 45 s (`stale`). Selection (`choice`/`pick_id`/`pick`,
  `ordinal`/`candidate`, optional `turn_id`/`query_id`) consumes the turn and
  marks the capture consumed; any reuse or stale pick fails `stale` and the
  caller must re-query. A selection response includes `requery_required:true`
  and `selection_is_authorization:false`.
- `ax.controls.table` returns bounded table metadata (`role`, `title`,
  `row_count`, `column_count`, `headers`, `rows:[{n,title,label,cells:[...]}]`)
  using the same snapshot/budget/secure rules; tables/rows/cells are capped.
- **Selection is never authorization.** Consume/delete candidates (keyword
  detector over title/label, e.g. delete/remove/trash/删除/清空/consume/购买)
  require `auth_card_id` referencing a single-use card registered in-process by
  the trusted host/server (`HelperSession.registerAuthorizationCard`; there is
  no helper JSONL op to mint a card). A card must carry microphone evidence, a
  sentence-ending final transcript (`AXAuthorizationPolicy`), matching intent
  and target (`pick_id` for controls; `<capture_id>:<n>` for `act`), and is
  consumed atomically; reuse/expiry/mismatch fails `denied`
  (`auth_card_required` / `auth_card_reused` / `auth_card_expired` /
  `auth_card_mismatch`). Ordinal/pick/boolean claims alone always fail closed
  with an explicit `selection or ordinal is not authorization` refusal. `act`
  applies the same card check to dangerous targets.

### Limitations

- Real Finder directory/E2E/TCC validation remains owner-gated. The production
  `SystemAXDirectoryBackend` is best-effort: it derives rows from live `AXRow`
  elements, reads the window `AXDocument` URL string (not `AXValue`) for the
  folder path, and opens via native `AXOpen`/`AXPress` (no pointer, no retry).
  Complex Finder views, web/iframe controls, localized role heuristics, cloud
  provider sync state and activation timing beyond the bounded polls are not
  covered by automated tests.
- The helper has no microphone/STT access; production card minting must happen
  in the trusted server/UI path (final transcript + microphone evidence +
  sentence-ending) and register cards with the helper. Until that IPC hook is
  wired, dangerous targets fail closed by default.
- All new XCTest coverage uses fake AX/directory/probe/clock backends; no real
  TCC permission prompts, Finder launches or cloud activations occur in tests.

## Input semantics and safety

- All input ops validate arguments before touching OS state, then fail closed:
  `!AXIsProcessTrusted()` → `permission`; non-active session → `screen_locked`;
  `IsSecureEventInputEnabled()` → `denied`; targeting a secure focus/target →
  `denied`; wrong target for `route:"foreground"` → `needs_focus`.
- Background route (default) posts window-targeted `NSEvent`/CGEvent via
  `CGEventPostToPid`; foreground route (`"foreground"`/`"hid"`) requires the
  target app to be frontmost and posts to `.cghidEventTap`. `"skylight"` is
  not implemented in this public-API helper and returns `unsupported`.
- Pointer events never move the pointer in background route. Foreground scroll
  warps the pointer to the point (documented behavior).
- `type` target selection follows the upstream rules: clicked field → focused
  editable → clicked non-field focus (`clicked_focus`) → the window's only
  field; two or more fields with no click/focus is refused (`invalid_args`
  with a refusal message). Secure focus/target is refused (`denied`) and never
  contains the typed text. Non-secure editable targets try `AXSelectedText`
  (then `AXValue` append) with readback (`verified:true`, `effect:"confirmed"`)
  and otherwise post per-character Unicode key events (`verified:false`,
  `effect:"unverifiable"`). Unicode including Chinese and emoji uses
  `CGEvent.keyboardSetUnicodeString`; `\n`/`\t` become Return/Tab.
- `key` parses xdotool-style specs and keysym aliases, validates `repeat`
  1–200, and refuses while a secure field is focused. `click`/`drag`/`scroll`
  return `via` (`ax-press`/`ax-focus`/`ax-menu`/`ax-open`/`ax-scroll`/
  `pid-events`/`hid-events`) and `effect` (`unverifiable` unless AX readback
  proved a change).
- Focus guard for background `type`/`key`: captures the front app and target
  windows before input; if the target grabbed the front and no new CG window or
  on-screen panel appeared, the previous front app is re-activated. Replies
  include camelCase `focusTaken`, `focusMs`, `frontChanged`,
  `frontChangedReason` when relevant.
- `typetarget` always returns `secure`/`focus_secure` and a `refusal` for
  secure or ambiguous focus; it never returns a secure label/value. `type`
  re-checks and refuses with `denied` for secure focus, `invalid_args` for
  ambiguity.

## Capture semantics and permissions

- `frame`, `hash`, `screenshot`, `fullscreen`, `region`, `display_frame` fail
  closed with `permission` when `CGPreflightScreenCaptureAccess()` is false
  (message: `screen recording permission is not granted`).
- Window capture: `SCShareableContent` + `SCContentFilter(desktopIndependentWindow:)`
  + `SCScreenshotManager.captureImage`, with one 150 ms retry. Off-screen,
  hidden, or other-Space windows produce a `failed` error explaining that
  macOS is not rendering them. `max_width` scales the SCK capture; the
  returned `width`/`height` are the actual pixel dimensions. `scale` is the
  effective capture pixels per window point.
- Display capture: `SCContentFilter(display:excludingWindows:[])` +
  `SCScreenshotManager.captureImage`, one retry. Native capture size is
  `display.bounds * display.scale` (backing pixels; e.g. 1920×1080 pt @2x →
  3840×2160). Region capture takes the full display and crops using the
  display's global bounds and actual capture pixel size, then scales down for
  `max_width`.
- Base64 fields: PNG bytes under `png`, JPEG bytes under `jpeg`; always also
  `format`, `mime`, `width`, `height`, `bytes`, `hash`, and optional OCR
  `text:[{text,x,y,width,height,confidence}]` (Vision, zh-Hans/zh-Hant/en-US,
  top-left pixel coordinates). When `path` (or `output`) is given the file is
  written atomically and base64 is omitted; `path` must be absolute, must not
  contain `..`, must have an existing directory parent, and refuses overwriting
  a symlink or directory (`denied`/`invalid_args`/`failed`).
- `hash` = FNV-1a 32-bit lowercase hex (`String(hash, radix: 16)`) over the
  encoded PNG bytes of a fresh window capture.
- `frame` default format is PNG; `screenshot`/`fullscreen`/`region`/`display_frame`
  accept PNG/JPEG and `quality` 0–1. `max_width` is 1–8192.
- SecureFieldMask (scope B-04/B-05, SD-27): every op that returns frame bytes,
  a hash or OCR (`frame`, `hash`, `screenshot`, `fullscreen`, `region`,
  `display_frame`) runs an injectable `SecureMaskProbe` before capture. The
  production `SystemSecureMaskProbe` checks `IsSecureEventInputEnabled()`,
  requires `AXIsProcessTrusted()`, then bounded-traverses the focused element
  subtree for secure patterns (`AXSecurity` role/subrole/identifier). Focused
  secure bounds (global points) are mapped into captured pixels and filled
  black with 4pt padding/outward pixel rounding on the CGImage before
  `CaptureCodec` encodes, hashes or runs Vision OCR. Fail-closed cases — AX not
  trusted, AX error/probe failure, focused secure field without usable bounds,
  web/iframe or element node/depth/children budget exceeded, secure event
  input enabled, or a display capture with no frontmost app — withhold the
  whole frame with `code:"denied"` and error
  `denied: secure_frame_withheld: <reason>`; no pixels, hash, OCR or file are
  produced. AX trusted with no secure focused element returns the frame
  unchanged. Limitation: this is a focused-element probe with best-effort
  bounded subtree traversal (not a guarantee for background windows, and
  coordinate mapping assumes AX global frames match the captured window/display/
  region; rotated/occluded displays and focus changes between probe and capture
  are edge cases). Never logs pixel or secure-field content.

## Audio capture, playback and system TTS

Native audio lives in `GoldendiveNativeCore` (AVFoundation only, no third-party
dependencies): `AudioModels.swift`, `AudioRingBuffer.swift`, `AudioCapture.swift`,
`AudioPlayback.swift`, `SpeechSynthesis.swift`, `AVFoundationBackends.swift`
(real `AVAudioEngine` / `AVAudioPlayerNode` / `AVSpeechSynthesizer` backends)
and `AudioOps.swift` (`AudioService` + helper dispatch). The pure state
machines take injectable backends/permission/session probes; real AVFoundation
objects are created lazily on `start`/`speak`/`status` catalog queries and never
in tests.

### Capture (`audio.capture.*`)

- **Permission**: `audio.capture.start` only preflights
  `AVCaptureDevice.authorizationStatus(for: .audio)` and fails closed with
  `permission` without prompting. Only an explicit `audio.permission.request`
  (owner/UI path) calls `AVCaptureDevice.requestAccess(for: .audio)`, waits up
  to `timeout_ms` (default 15000 ms) and returns `prompted:true/false`
  (`false` when already determined). `audio.status` is also preflight-only.
- **Pipeline**: `AVAudioEngine` input tap (1024-frame buffers) → float32
  channel extraction → mono downmix → resample to the configured rate (real
  backend uses `AVAudioConverter`; pure fallback is linear interpolation) →
  PCM16 mono → fixed frames (default 24 kHz / 20 ms / 480 samples) with
  monotonic `seq` and `timestamp_ms = samples_emitted * 1000 / rate`.
  `sample_rate`: 8000–192000; `frame_ms`: 1–1000 and frame ≤ 96000 samples.
- **Bounded queue/backpressure**: default 64 frames with `drop_oldest` (oldest
  evicted, `frames_dropped` incremented); backends never block the tap. The
  Swift API also supports `drop_newest`/`reject`. `frames_captured` counts
  produced frames (including dropped), `samples_captured`/`bytes_captured`
  track produced PCM, and `duration_ms`-style timestamps stay monotonic.
- **Lifecycle**: `start` resets session counters/queue/assembler and fails
  `busy` if already running; `stop` flushes the partial tail as a short final
  frame and preserves queued frames; `cancel` drops queued and partial frames.
  `audio.capture.read` drains FIFO up to `max_frames`/`max_bytes` without
  splitting a frame (callers can request at least `remaining_bytes` next time).
- **Device/format changes**: on `AVAudioEngineConfigurationChange` the backend
  is stopped and restarted once with the same config (`device_changes`), or
  moves to `state:"failed"` with `last_error` if restart fails. `start` can be
  called again to recover.
- **Interruptions**: screen lock (`com.apple.screenIsLocked`, also checked via
  the session probe before start) and `NSWorkspace.willSleepNotification`
  stop the tap, flush the partial tail, set `state:"interrupted"`,
  increment `interruptions`, and **never auto-resume** — callers must call
  `audio.capture.start` explicitly after unlock/wake.
- **Errors**: no input device / engine failure maps to `failed` (`no audio
  input device is available` etc.); missing permission to `permission`; locked
  session to `screen_locked`; invalid config to `invalid_args`; running double
  start to `busy`. Missing devices/permission never crash the helper.

### Playback (`audio.play` / `audio.stop` / `audio.mute` / `audio.barge_in`)

- **Input**: base64 little-endian PCM16 mono, ≤ 256 KiB raw (≈5.46 s at
  24 kHz; helper request line limit 1 MiB also applies). Splits into frames
  (`play_id` `play-N`, `audio_end_id` `audioend-N`), schedules float32 buffers
  on `AVAudioPlayerNode` (`AVAudioEngine` converts to hardware output).
- **Bounded queue**: 1024 frames / 240000 samples by default; overflow fails
  `busy` atomically (no silent truncation) and does not touch the backend.
  Appending while active requires the same sample rate (else `busy`) and keeps
  the same play/audio-end ids. `audio.play` is `denied` while muted.
- **Audio-end callbacks**: per-frame `dataPlayedBack` completions decrement
  pending frames; when the stream drains, a completed `AudioPlaybackEnd`
  (`play_id`, `audio_end_id`, `frames`, `samples`, `cancelled:false`) is
  recorded (`playback.last_end`) and passed to the Swift `onAudioEnd` callback.
  Stop/mute/barge-in/interrupt/failure emit cancelled ends with the reason and
  flushed counts, invalidate the stream token so stale completions are ignored,
  and call `backend.stop()`.
- **Mute / barge-in**: `audio.mute {muted:true}` flushes playback (`mute`) and
  stops speech (`mute`), sets player volume 0, and rejects new playback/TTS
  with `denied`; unmuting restores the stored volume. `audio.barge_in` and
  `audio.stop {barge_in:true}` cancel playback + speech in one call.
  `tts.speak`/`audio.play` from a new turn should be preceded by barge-in or
  mute when the host wants half-duplex behavior.
- **No feedback loop by default**: captured frames are never routed into
  playback and playback never starts capture. There is **no AEC/echo
  cancellation** — hosts should mute capture consumers or barge-in TTS while
  speaking (see limitations).

### System TTS (`tts.*`, `AVSpeechSynthesizer`)

- **Voice selection**: `voice` matches identifier (exact/CI), name (CI),
  language exact, then language prefix; `language` alone resolves the first
  matching voice. Unknown voice/language → `unsupported` (`voice not
  available` / `language not available`), with bounded sanitized query text.
  `tts.voices` exposes the catalog (`id`, `name`, `language`, `quality`).
- **Parameters**: `text` required, trimmed non-empty, ≤ 2000 Unicode scalars
  (`invalid_args` with char count, never the text). `rate` is a multiplier
  over the system default (0.25–2.0, default 1.0 → AVSpeech rate 0.5, clamped
  0.0–1.0); `pitch` 0.5–2.0; `volume` 0–1.
- **Callbacks/lifecycle**: every `speak` allocates `utterance_id` `speech-N`
  and `audio_end_id` `system-N` (monotonic across resets) and returns
  `speech_fallback:true`. Backend delegate callbacks map to
  started/finished/cancelled/error events: Swift `onEvent` observers receive
  them, `audio.status.speech` exposes `speaking`, `current_utterance_id`,
  `last_event`, `last_audio_end_id`, `last_stop_reason`, counters and
  `last_error` (polled; no unsolicited JSONL events yet). `tts.stop`
  (`reason`/`boundary`) calls `AVSpeechSynthesizer.stopSpeaking(at:)` with
  `.immediate` or `.word`, records a cancelled event/`audio_end_id`, and
  ignores late stale delegate callbacks. A new `tts.speak` cancels the active
  utterance first (`interrupt`) and reports `replaced_*`.
- **Errors**: empty/too-long/invalid args → `invalid_args`; unavailable
  voice/language/backend unsupported → `unsupported`; backend failure →
  `failed`; muted output → `denied`. Unsupported/failed speaks leave no active
  utterance and can be retried. Spoken text and voice query contents are never
  echoed in replies or stderr diagnostics.

### Streaming / event protocol

JSONL stdio and the current AF_UNIX loop are request/reply; pushing audio
frames or utterance callbacks asynchronously would interleave with id-matched
replies on the same connection. The implemented contract is therefore bounded
polling:

1. `audio.capture.start` then poll `audio.capture.read` (`pcm` is base64
   little-endian PCM16, fixed 20 ms frames). `audio.capture.stop` flushes the
   tail; drain once more before `cancel`.
2. Playback completion and speech lifecycle via `audio.status` (`playback.last_end`,
   `speech.last_event`/`last_audio_end_id`) or the Swift callbacks
   (`AudioPlaybackService.onAudioEnd`, `SpeechService.onEvent`,
   `AudioCaptureService.onFrame`).

**Next socket-stream design (not implemented)**: keep JSONL request/reply for
control, add an opt-in `audio.stream`/`tts.events` subscription that emits
id-0 event lines (`{"id":0,"event":"audio.frame","seq":N,"timestamp_ms":...,"pcm":"..."}`,
`{"id":0,"event":"audio.end","audio_end_id":...}`,
`{"id":0,"event":"tts.event","kind":"started|finished|cancelled|error",...}`)
on the owning socket, with per-connection bounded queues, credit/ack
backpressure (e.g. max 4 unacked frames per client), the same 1 MiB frame cap
and auth check on subscribe. Stdio stays strictly request/reply. This requires a
protocol version bump before Rust integration.

### Permissions, bounds and security

- Microphone TCC belongs to the responsible process: use the signed
  `goldendive.app` (`Goldendive --helper`) whose Info.plist carries
  `NSMicrophoneUsageDescription`; a bare CLI binary may not be able to present
  the prompt, and explicit permission requests should come from the owner/UI
  path. No microphone/speaker/TCC changes are made by tests or smoke runs.
- Payload bounds: `audio.play` ≤ 256 KiB raw (base64 ≤ 349528 chars);
  `audio.capture.read` ≤ 512 KiB raw per call (default 64 KiB) and frame sizes
  ≤ 96000 samples; TTS ≤ 2000 chars; voice query ≤ 80 chars; error messages
  sanitized/bounded (`HelperText.sanitize`). Base64 PCM and spoken text are
  never logged or included in error replies.
- `audio.status`/`audio.capture.*`/`tts.*` are auth-gated exactly like every
  other helper op (`HelperSession` checks `auth` before dispatch); `reset`
  stops active capture/playback/speech and clears transient audio state, and
  `shutdown`/`bye` stops audio before replying. Utterance ids and capture
  sequence restart/reset rules are documented above (utterance ids stay
  monotonic across reset; capture seq restarts per capture session).

### Tests, real vs fake boundaries

- All 183 Swift tests run without hardware: the 48 new tests (9 PCM/queue/
  resampling, 11 capture state machine, 7 playback, 9 speech, 12 helper
  ops/auth/validation) use fake capture/playback/speech backends, fake
  permission/session probes and a fake speech synthesizer; no real microphone,
  speaker, `AVSpeechSynthesizer.speak`, or TCC request is invoked. Existing 135
  tests remain green.
- Real AVFoundation code (`AVAudioCaptureBackend`, `AVAudioPlaybackBackend`,
  `AVSpeechBackend`, `SystemAudioPermissionProbe`) is compiled/linked and
  exercised by the production helper only for read-only catalog/preflight
  queries in smoke (`audio.status`, `tts.voices`) and invalid-argument checks;
  actual mic capture, speaker playback and spoken utterances are **not**
  exercised in automated tests. Real-device validation remains owner-gated.
- `scripts/smoke.py` includes a non-hardware `scenario_audio_ops` (status,
  voices, validation, idle stop, shutdown) that never starts capture or speaks.

### Known audio limitations / gaps

- No acoustic echo cancellation, AGC, noise suppression, VAD or loopback
  protection; capture and playback are independent. Hosts must mute/barge-in
  to avoid TTS feedback.
- Output/input use the system default device; no device UID/selection op,
  sample-format negotiation beyond mono PCM16, or multi-channel capture.
- No audio file playback/recording, no cloud TTS, no `AVSpeech` pause/resume,
  no word-level progress events, no `audio.capture.read` after `cancel`.
- Interruptions cover sleep/screen-lock notifications and engine configuration
  changes; wake/unlock never auto-restarts capture or playback. The single
  helper loop blocks while `audio.permission.request` waits for the prompt and
  while `tts`/playback callbacks are handled; there is no async event push yet.
- Pure linear resampling is the fallback/test path; the real capture backend
  uses `AVAudioConverter`. `AVAudioEngine`/`AVAudioConverter`/`AVAudioPlayerNode`
  callback behavior on real hardware (device unplug, Bluetooth/AirPods route
  changes, sleep/wake) is not validated in CI.
- Rust bridge integration is still pending: `crates/gd-stt` keeps the
  fail-closed `AvSpeechBridge` placeholder, and `gd-platform`/helper client has
  no `audio.*`/`tts.*` op wiring or PCM frame pump. Docs needing follow-up:
  `docs/scope.md` C-04/E-03 status, `docs/acceptance.md` §2.5 evidence,
  `docs/feature-inventory.md` (SD-13/SD-17) and `docs/audit/*` (owner-gated
  real-device validation; not edited by this change).

## JSONL protocol

- Transports: stdin/stdout by default, and AF_UNIX socket mode via
  `--socket [PATH]` or `--serve-socket PATH` (also `--socket=PATH` /
  `--serve-socket=PATH`). With no socket flag, stdio behavior is unchanged.
  `Goldendive --helper` accepts the same flags (e.g.
  `Goldendive --helper --socket [PATH]`). In stdio mode stdout is protocol-only;
  in socket mode all protocol replies go to the socket and stdout is empty.
  Diagnostics always go to stderr only and never include tokens or request
  content.
- Default socket path follows `StatePaths`:
  `~/.local/state/goldendive/native.sock`. The parent directory is created with
  mode 0700; an existing owned parent is tightened to 0700. Symlinked parents,
  foreign-owned parents, non-directory parents, paths containing `.`/`..`/empty
  components, relative paths, and paths longer than 103 UTF-8 bytes are refused.
- Maximum request line: **1 MiB (1,048,576 bytes, excluding `\n`)**. Lines
  without a newline at EOF are accepted. Oversized lines are dropped until the
  next newline and receive one `id:0` error; the next line is processed.
- Malformed JSON, non-UTF-8 bytes, non-object JSON, missing/invalid `id`, or
  missing/invalid `op` are answered without crashing: `id:0` for malformed/
  non-UTF-8/invalid-id lines; a valid id is preserved for invalid-`op` errors.
  Blank/whitespace-only lines are ignored.
- Request: `{"id":N,"op":"...","auth":"<token>","app":"...",...}` where `id` is
  a non-negative integer (`u64`; floats, booleans, strings, and negatives are
  rejected).
- Reply: `{"id":N,"ok":bool,"code":"...","error":"...",<payload fields flattened>}`.
  `code`/`error` are omitted on success. Payload keys can never override
  `id`/`ok`/`code`/`error`.

Example exchange (development mode, no token configured):

```json
{"id":1,"op":"health"}
{"id":1,"ok":true,"pid":12345,"version":"0.1.0","accessibility":true,"screenRecording":true,"auth_required":false,"session":"active"}
{"id":2,"op":"displays"}
{"id":2,"ok":true,"display_count":1,"main_display_id":1,"coordinate_space":"global points, top-left origin (CGDisplayBounds)","displays":[...]}
{"id":3,"op":"shutdown"}
{"id":3,"ok":true,"shutdown":true,"pid":12345}
```

## Socket transport

- **Permissions**: bound socket is a real Unix socket (never a symlink or
  regular file) with mode **0600** and owner equal to the current effective UID.
  The server sets `umask(077)` around `bind` and verifies/chmods to 0600 before
  `listen`. The parent directory must be 0700 and owned by the current user.
- **Single instance**: `flock(LOCK_EX|LOCK_NB)` on `<socket>.lock` (regular file
  `0600`, `O_NOFOLLOW`). A second server for the same socket path fails with exit
  code 1 and leaves the running server untouched. The lock file may remain on
  disk (0600); the lock itself is released when the descriptor closes.
- **Stale sockets**: after acquiring the lock, an existing path is removed only
  when `lstat` shows a non-symlink Unix socket owned by the current UID with
  owner-only permissions, a connect probe is refused, and a re-`lstat` still
  matches the same device/inode/UID. Regular files, symlinks, foreign-owned
  entries, loose-permission sockets, and live listeners are rejected and never
  unlinked.
- **Peer check**: every accepted connection is validated with `getpeereid(2)`;
  only peers with the current effective UID are served (others are closed).
- **Concurrency / framing**: a single-threaded `poll(2)` loop serves the same
  `HelperSession`, allowing multiple sequential requests per connection and
  multiple clients, bounded to **16 concurrent clients** by default. Requests
  are processed one at a time in arrival order; a client above the bound is
  closed. Each connection has its own 1 MiB `LineFramer`; pending writes per
  client are bounded to 64 MiB (overflow closes that client). No server-side
  request timeout is imposed; each op keeps its own validation/timeout behavior.
- **Shutdown**: an authenticated `shutdown`/`bye` request replies on the socket,
  flushes pending replies (bounded wait), closes the listener, and removes the
  socket before exit 0. `SIGINT`/`SIGTERM` stop the loop and remove the socket.
  Cleanup unlinks only the socket inode this server bound; a replaced path is
  not removed. Unauthenticated shutdown is rejected with `auth_failed`.
- **Errors**: listener/setup failures exit 1; invalid CLI arguments exit 2; a
  clean shutdown or signal exits 0.

```sh
GOLDENDIVE_HELPER_TOKEN=dev-token .build/debug/GoldendiveNative \
  --socket /tmp/goldendive-test/native.sock
# or: Goldendive --helper --socket /tmp/goldendive-test/native.sock
```

## Authentication

- Token source: environment variable **`GOLDENDIVE_HELPER_TOKEN`** only. It is
  never accepted from argv/CLI flags and is never logged or included in
  replies.
- Token present and non-empty: **every request** (including `ping`, `health`,
  `reset`, `shutdown`, `bye`, and unknown ops) must include `"auth"` matching
  the token. Comparison is constant-time over UTF-8 bytes. Missing, non-string,
  or mismatched `auth` yields
  `{"id":N,"ok":false,"code":"auth_failed","error":"auth_failed: missing or invalid auth token"}`.
  Malformed/non-UTF-8 lines are answered `invalid_args` id 0 before auth is
  checked.
- Token absent or empty: stdio development mode only (stderr warning, `auth_required:false`). Socket mode requires `GOLDENDIVE_HELPER_TOKEN` and exits 2 before binding when missing or empty.
- Auth failure is counted and cleared by an authenticated `reset`.
- Socket boundary: socket permissions (0600), directory 0700, same-UID
  `getpeereid` checks, strict stale-socket validation, and single-instance
  locking are enforced for socket mode; every request over the socket requires
  the auth token, and a missing/empty `GOLDENDIVE_HELPER_TOKEN` is rejected before bind.

## Security / TCC notes

- No private APIs, no AppleScript, no shelling out, no network. The helper now
  calls real ScreenCaptureKit/CoreGraphics/AppKit/ApplicationServices/Vision
  APIs for capture, input, AX actions and app/window queries.
- Secure fields/password boxes: never read (`AXValue` never read; labels/
  titles not read for secure elements), never listed, never typed into. Secure
  AX traversal skips subtrees before properties/children. `type`/`key` fail
  closed on secure focus (`denied`); `typetarget` reports `secure`/
  `focus_secure` and a refusal; AX dump never emits secure values.
- Unknown/untrusted text is sanitized/bounded in error messages; typed text is
  never echoed. Window/display metadata and titles are returned only as normal
  query metadata.
- Microphone TCC is preflighted read-only by `audio.status`/`audio.capture.start`
  and requested only by `audio.permission.request`; no prompt occurs from
  status/start, tests or smoke. Microphone/speaker access is never performed in
  automated tests. No speaker permission exists on macOS.
- TCC (Accessibility / Screen Recording / Microphone) is owned by the responsible process.
  For real P0 validation the signed `goldendive.app` must spawn this helper so
  TCC attaches to goldendive, not Terminal. Stale builds/permission refresh and
  `tccutil` reset are out of scope for this helper scaffold.
- **P0 real-device validation remains owner-gated** (`docs/audit/user-actions.md`
  §1): signing/notarization, signed app bundling under
  `Contents/Helpers/GoldendiveNative.app`, TCC grants, input monitoring, driver
  installation, and T1–T8 real-device matrices are not performed here.

## Known gaps / honest limitations

- `frame {stream:true}` is not implemented (`unsupported`); poll `frame`.
- SkyLight/private background routes are not implemented (`route:"skylight"` →
  `unsupported`); background input uses public `CGEventPostToPid`, which may be
  ignored by some Electron/Chromium surfaces. Foreground `route:"foreground"`
  uses `CGEventPost(.cghidEventTap)` and requires the target to be frontmost.
- Background `scroll` relies on AX scroll actions first and then
  `CGEventPostToPid` wheel events; macOS may drop background wheel events on
  some versions. No public fallback is available without private SkyLight APIs.
- Focus guard detects new CG windows and on-screen panels, not AX `AXSheet`
  changes explicitly.
- `reset` clears capture and clicked-target state but does not send `AXCancel`
  to close context/pop-up menus opened by an earlier click; menu bar titles are
  always refused by `act`/`click`.
- Main-window selection uses `CGWindowList` (first on-screen layer-0 window
  ≥ 50×50, else first layer-0 off-screen); it does not use the private
  `_AXUIElementGetWindow` mapping.
- `displays`/`mirror_status` enumerate online displays; off-screen Spaces are
  reported only through window `onscreen:false` and capture failures for
  non-rendered windows.
- OCR uses Vision and returns line-level boxes; it is only run when `ocr:true`.
- Cross-UID peer rejection is implemented with `getpeereid`, but single-user CI
  cannot create a second UID; tests cover the same-UID accept path and the pure
  peer-policy decision. The socket loop is single-threaded, so a long-running op
  delays other clients' requests (ops retain their own deadlines/timeouts).
- Audio/TTS gaps: no AEC/echo cancellation or AGC; default system input/output
  only (no device selection); no async audio/event stream (poll `audio.capture.read`
  and `audio.status`); no audio file I/O; real `AVAudioEngine`/`AVAudioPlayerNode`/
  `AVSpeechSynthesizer` behavior on hardware routes, interruptions and permission
  prompts is owner-gated; Rust `gd-stt`/`gd-platform` integration not wired yet.
  See [Audio capture, playback and system TTS](#audio-capture-playback-and-system-tts).
- Signed bundle packaging is not part of this Swift package; `scripts/package-local.sh`
  embeds `GoldendiveNativeCore` into the ad-hoc `Goldendive --helper` app and
  smoke-tests `--helper --socket`.

## Build, run, test

Prerequisites: macOS 14+ arm64 and Xcode/Swift 6.3 (`swift --version`);
`make smoke` also uses `python3`.

```sh
cd native/macos-helper
make build          # swift build -> .build/debug/GoldendiveNative
make test           # swift test (235 unit tests)
make smoke          # builds + runs scripts/smoke.py against the binary
make release        # swift build -c release
```

Piped manual run:

```sh
printf '%s\n' '{"id":1,"op":"ping"}' '{"id":2,"op":"shutdown"}' \
  | .build/debug/GoldendiveNative
```

With auth configured:

```sh
printf '%s\n' '{"id":1,"op":"health","auth":"dev-token"}' \
  | GOLDENDIVE_HELPER_TOKEN=dev-token .build/debug/GoldendiveNative
```

`swift run GoldendiveNative` also works when run from this directory.

## Layout

- `Package.swift` — macOS 14+ package; library `GoldendiveNativeCore` +
  executable `GoldendiveNative`.
- `Sources/GoldendiveNativeCore/`
  - `LineIO.swift`, `Protocol.swift`, `RequestParser.swift`, `Auth.swift`,
    `HelperState.swift`, `Version.swift`, `HelperSession.swift` — envelope,
    framing, auth, counters, dispatcher.
  - `HelperSocketServer.swift`, `HelperEntry.swift` — launch flag parsing,
    owner-only AF_UNIX server (path/lock/stale/peer checks, bounded poll loop),
    shared stdio/socket entry point.
  - `Permissions.swift`, `SessionProbe.swift` — read-only TCC preflight and
    pure/injectable session lock detection (`screen_locked`).
  - `JSONSupport.swift`, `OpErrors.swift`, `Coordinates.swift` — strict JSON
    field parsing, sanitization, FNV-1a, structured errors, window/display/
    coordinate math.
  - `KeyMapping.swift`, `InputPlanning.swift` — xdotool/keysym mapping, Unicode
    text strokes, click/drag/scroll plans.
  - `AXModel.swift`, `AXText.swift`, `AXTreeBuilder.swift`, `AXReadBackend.swift`,
    `AXReader.swift`, `AXReaderWalk.swift`, `AXReadSupport.swift`,
    `AXOperation.swift`, `AXQueryOps.swift`, `AXSnapshotSupport.swift` — bounded
    read-only AX tree, secure gate, query/element store (`AXCaptureStore.swift`).
  - `AXDirectoryModels.swift`, `AXDirectoryBuilder.swift`,
    `AXDirectoryFilters.swift`, `AXDirectoryState.swift`,
    `AXDirectoryBackend.swift`, `AXDirectoryOps.swift`,
    `AXDirectoryActionOps.swift`, `AXDirectoryActionSupport.swift`,
    `AXLocalPathProbe.swift` — directory rows/tokens, local ordinary path
    classification, window narrowing, `open_folder` revalidation/no-replay.
  - `AXControlsModels.swift`, `AXControlsBuilder.swift`, `AXControlsState.swift`,
    `AXControlsOps.swift`, `AXControlsSelectionOps.swift`, `AXAuthorization.swift`,
    `AXAuthorizationRegistry.swift` — visible controls candidates/budget/expiry/
    table metadata, re-query selection and single-use authorization cards for
    consume/delete.
  - `AXActionParsing.swift` — snapshot index/token parsing helpers for
    `element`/`act`/`click`/`scroll`.
  - `HelperSessionSupport.swift` — reset/status/sanitize helpers extracted from
    the dispatcher.
  - `AppResolver.swift`, `AppBackends.swift`, `AppOps.swift`, `DisplayOps.swift`
    — app/window inventory, quit, CoreGraphics display/mirror metadata.
  - `AXLiveBackend.swift`, `SystemAXLiveHelpers.swift`, `AXActionOps.swift`,
    `AXElementOps.swift`, `InputState.swift` — live AX element re-walk,
    staleness check, `act`, clicked-target tracking.
  - `InputBackend.swift`, `SystemInputMouse.swift`, `InputRequest.swift`,
    `InputOps.swift`, `DragOps.swift`, `FocusGuardOps.swift`, `ScrollOps.swift`,
    `TypeOps.swift`, `KeyOps.swift`, `TypingTarget.swift` — CGEvent/AX input,
    secure/ambiguity refusal, focus guard.
  - `CaptureModels.swift`, `CaptureBackend.swift`, `CaptureCodec.swift`,
    `CaptureOps.swift`, `CaptureDisplayOps.swift`, `CaptureSecurePipeline.swift`,
    `SecureMaskModels.swift`, `SecureMaskGeometry.swift`, `SecureMaskImage.swift`,
    `SystemSecureMaskProbe.swift`, `SystemSecureMaskProbeAX.swift` —
    ScreenCaptureKit/CoreGraphics/ImageIO capture, CGImage secure-field masking
    before encode/hash/OCR, fail-closed AX probe, display/region ops, Vision
    OCR, path writing.
  - `AudioModels.swift`, `AudioRingBuffer.swift`, `AudioCapture.swift`,
    `AudioPlayback.swift`, `SpeechSynthesis.swift`, `AVFoundationBackends.swift`,
    `AudioOps.swift` — mono PCM16 models/validation, pure conversion/downmix/
    linear resample, bounded frame queue/assembler, capture state machine,
    playback queue/mute/barge-in, system TTS state machine/voice resolver,
    real AVFoundation backends, and `AudioService` + `audio.*`/`tts.*` op
    dispatch/validation.
- `Sources/GoldendiveNative/main.swift` — delegates to `runHelperEntry()`
  (stdio by default; socket with `--socket`/`--serve-socket`).
- `Tests/GoldendiveNativeTests/` — XCTest unit tests (235 total) covering
  framing, parsing, auth, replies, dispatch, AX builder/security/caps/query/
  element/act with fake backends, capture/display/region/window payloads with
  fake backends, SecureFieldMask pixel masking/withhold/probe tests with stub
  probes and fake AX backends (`SecureFieldMaskPipelineTests`,
  `SystemSecureMaskProbeTests`, `SecureMaskGeometryTests`), input plans/key
  mapping/typetarget/secure refusal/focus guard, path symlink/traversal
  refusal, socket launch/path/permissions/auth/stale/single-instance/oversized/
  concurrency/shutdown behavior, plus 48 audio/TTS tests
  (`AudioPcmTests`, `AudioCaptureServiceTests`, `AudioPlaybackServiceTests`,
  `SpeechServiceTests`, `AudioOpsTests`) using `AudioTestDoubles.swift` fakes
  (no hardware/TCC/speech access), plus directory/controls/auth card suites
  (`AXDirectoryTests`, `AXDirectoryLocalTests`, `AXDirectoryWindowTests`,
  `AXDirectoryOpenTests`, `AXControlsTests`, `AXControlsAuthTests`,
  `AXAuthCardTests`) with fake directory/probe/clock/AX backends.
- `scripts/smoke.py` — spawns the binary and asserts JSONL behavior
  end-to-end, including permission fail-closed, capture shape/max_width
  scaling, typetarget shape when granted, non-hardware audio status/voices/
  validation, and socket transport behavior (`--socket-only [--helper]` runs
  only socket checks).
