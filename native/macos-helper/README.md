# GoldendiveNative — macOS helper scaffold

Phase 0 native macOS helper (scope C-01, OS-06). It is **protocol-first and
honest**: it implements the JSONL stdin/stdout envelope, request authentication,
health/preflight reporting, reset, shutdown, and the **read-only `ax`** op
(bounded accessibility tree). Screen capture, input injection, AX actions,
hashing, and the remaining C-01 ops are **not implemented yet** and return a
structured `unimplemented` error instead of pretending success.

- Target: macOS 14+ Apple Silicon (arm64), Swift 6.3 / Xcode.
- Dependencies: Foundation, AppKit, ApplicationServices, CoreGraphics only (no
  third-party packages, no private APIs, no network).
- Executable: `GoldendiveNative`.

## Status / operations

| Op | Status | Behavior |
|---|---|---|
| `ping` | Implemented | `ok:true` with `pong`, `pid`, `version`, permission preflights, `auth_required`. |
| `health` | Implemented | `ok:true` with `pid`, `version`, `accessibility`, `screenRecording`, `auth_required`. |
| `reset` | Implemented | Clears transient in-memory counters; returns `reset:true`, `reset_count`, `cleared_requests`, `cleared_auth_failures`. Optional `app` accepts a string or null (no per-app state exists yet). |
| `shutdown`, `bye` | Implemented | Replies `{"ok":true,"shutdown":true,"pid":N}` then exits 0. |
| `ax` | Implemented (read-only) | Resolves a running app (`app` = bundle id or localized/display name) and returns a bounded accessibility tree (`text`, `elements`, `capture_id`, `table`, `app`, `frame`, ...). See [`ax`](#ax-read-only) below. |
| `frame`, `act`, `query`, `hash` | Not implemented | `ok:false`, `code:"unimplemented"`, `error:"unimplemented: op '<op>' ..."`. |
| Other C-01 ops (`pid`, `quit`, `windows`, `window`, `element`, `click`, `drag`, `scroll`, `type`, `typetarget`, `key`, `screenshot`, `fullscreen`, `region`, `displays`, `display_frame`, `mirror_status`) | Not implemented | Same structured `unimplemented` error. |
| Any other op | Unknown | `ok:false`, `code:"unsupported"`, `error:"unsupported: unknown op '<sanitized>'"`. |

`ping`/`health` permissions come from read-only preflight calls:
`AXIsProcessTrusted()` and `CGPreflightScreenCaptureAccess()`. Neither prompts
the user, and neither grants authority for any action. Reported values reflect
the TCC responsible process (when launched from Terminal they belong to the
terminal, not a signed app bundle).

`reset` only clears the scaffold's counters because no AX action tables, capture
caches, or input state exist yet. The monotonic `ax` capture counter is kept
across `reset` (scope C-02 stale-id monotonicity); future in-memory state must be
cleared there.

### `ax` (read-only)

Request: `{"id":N,"op":"ax","auth":"<token>","app":"<bundle id or name>"}`. `app`
must be a non-empty JSON string (whitespace trimmed); auth is enforced before the
op runs. The helper **never launches or activates** an app.

- Resolution uses `NSRunningApplication` via `NSWorkspace.shared.runningApplications`:
  exact `bundleIdentifier` first, then exact case-insensitive `localizedName` or
  bundle `CFBundleDisplayName`/`CFBundleName`. Multiple matching PIDs are
  ambiguous (no guessing/instance pick); helper processes with the same name
  count. No match returns `not_found`.
- Permission is fail-closed and checked before resolution/app reads:
  `!AXIsProcessTrusted()` returns `{"ok":false,"code":"permission","error":"permission: accessibility permission is not granted"}`
  without prompting.
- Tree source: `AXUIElementCreateApplication(pid)`, then main window →
  focused window → first window → app element fallback. Only public read-only
  calls are used: `AXUIElementCopyAttributeValue` and
  `AXUIElementCopyMultipleAttributeValues`. A 0.5 s AX messaging timeout is set
  on the application element and on **each element before its first attribute
  read**; this is per-element, not a global wall-clock deadline (caps bound total
  work).
- Fail-closed security gate (before any other attribute or children): only
  **role, subrole and identifier** are read first. `attributeUnsupported` and
  `noValue` for subrole/identifier are treated as absent; any other error
  (`cannotComplete`, `apiDisabled`, timeout, `invalidUIElement`, `failure`, …)
  skips that node **and its subtree** and marks `truncated:true`. A missing,
  empty, non-string or errored role also skips the node/subtree fail-closed.
  Only after the gate passes are title/description/placeholder/help/enabled/
  position/size read; post-gate property errors are ignored (optional fields
  omitted) and do not mark truncation. Children are requested last, after the
  gate and secure checks.
- Bounds: at most **150 elements** (`AXElements.elements.maxItems`), depth **24**,
  **1200 visited nodes**, **80 children per node**; single-line text fields and
  `role` are cleaned and capped at **200 chars** (+ `…`, humanized/capped after
  cleaning). Traversal stops at the caps. `truncated:true` is set when the reader
  hits depth/visited/children caps or drops nodes/subtrees due to gate/children
  read errors (secure skips and cycle/duplicate skips are intentional and do not
  set truncation), OR when the builder caps elements/depth/children; the reader
  and builder truncation flags are OR-ed into the payload. Cycles/duplicate
  elements are suppressed with CFHash+CFEqual in the reader and identity checks
  in the builder.
- Coordinates: `x`/`y`/`w`/`h` are rounded `AXPosition`/`AXSize` global screen
  points. If an element exposes no frame they are `0` (documented sentinel, never
  fabricated coordinates); `frame` is omitted when no window frame is available.
- Element fields mirror protocol `AXElement` where practical: `n` (1-based,
  sequential), `role` (humanized AX role, e.g. `text field`/`button`), `title`,
  `label` (AXDescription), `placeholder`, `id` (AXIdentifier), `help`, `enabled`,
  `can_type` (`true` for editable text roles unless disabled, `false` otherwise),
  `ancestor` (nearest named non-window ancestor, only for unnamed elements),
  `dialog` (nearest sheet/dialog/alert ancestor title + description — never
  descendant text), `layer` (nearest `menu`/`popover`/`sheet`/`dialog` ancestor),
  and `x`/`y`/`w`/`h`. **`value` is intentionally never read or emitted**, and
  secure fields are never listed.
- `text` format is OpenSkydive-like and deterministic: header
  `Window: "<title>", App: <app>.` (or `App: <app>.` with no window title), then
  one line per element `<n> <role> ...` indented by tab per depth with optional
  `(disabled)`, `Description:`, `Placeholder:`, `Help:`, `ID:`, `Layer:`,
  `Dialog:`, `Ancestor:` attributes.

Success payload (fields flattened into the normal reply envelope):

```json
{
  "id": 1, "ok": true,
  "text": "Window: \"Main\", App: Demo App.\n1 window Main\n\t2 button Search",
  "capture_id": "c1", "table": "t1",
  "app": "Demo App", "bundle_id": "com.example.demo", "pid": 123,
  "frame": [640, 480],
  "elements": [
    {"n": 1, "role": "window", "title": "Main", "x": 10, "y": 20, "w": 640, "h": 480},
    {"n": 2, "role": "button", "title": "Search", "enabled": true, "can_type": false, "x": 700, "y": 130, "w": 68, "h": 28}
  ],
  "element_count": 2, "truncated": false
}
```

`capture_id` = `c<N>` and `table` = `t<N>` from the same monotonic per-process
counter (incremented once per successful `ax`; deterministic for a given request
sequence; not reset by `reset`). `frame` is `[width, height]`; `bundle_id`,
`frame`, and empty optional element fields are omitted. This is a helper JSONL
payload, not an `ax.result`/`ax.elements` event emission; no index/action table
is retained (so stale-index actions do not exist yet).

Error codes for `ax` (always `{"id":N,"ok":false,"code":"...","error":"<code>: ..."}`
with no payload fields):

| code | when |
|---|---|
| `invalid_args` | missing/non-string/empty `app` (validated before permission). |
| `permission` | accessibility not trusted (no prompt, no app/AX reads). |
| `not_found` | no running app matches the query. |
| `ambiguous` | more than one running PID matches (`error` includes count). |
| `failed` | AX read failed for another reason (message sanitized/bounded). |
| `auth_failed` | token configured and missing/mismatched (checked before `ax`). |

## JSONL protocol

- Transport now: stdin/stdout, one JSON object per line (JSONL). stdout is
  protocol-only; diagnostics go to stderr. A future phase adds AF_UNIX
  `~/.local/state/goldendive/native.sock` (0600, dir 0700, flock single
  instance); those socket/peer checks are **not** part of this scaffold.
- Maximum request line: **1 MiB (1,048,576 bytes, excluding `\n`)**. Lines
  without a newline at EOF are accepted. Oversized lines are dropped until the
  next newline and receive one `id:0` error; the next line is processed.
- Malformed JSON, non-UTF-8 bytes, non-object JSON, missing/invalid `id`, or
  missing/invalid `op` are answered without crashing: `id:0` for malformed/
  non-UTF-8/invalid-id lines; a valid id is preserved for invalid-`op` errors.
  Blank/whitespace-only lines are ignored.
- Request: `{"id":N,"op":"...","auth":"<token>","app":"...",...}` where `id` is
  a non-negative integer (`u64`; floats, booleans, strings, and negatives are
  rejected). Extra fields (`app`, etc.) are passed to the dispatcher.
- Reply: `{"id":N,"ok":bool,"code":"...","error":"...",<payload fields flattened>}`.
  `code`/`error` are omitted on success. `error` is prefixed with the code
  (`"<code>: <message>"`) for compatibility with helper error text conventions.
  Payload keys from the caller can never override `id`/`ok`/`code`/`error`.
- Implemented error codes now: `auth_failed`, `invalid_args`, `permission`,
  `not_found`, `ambiguous`, `unimplemented`, `unsupported`, `failed` (also the
  fallback if reply encoding ever fails).

Example exchange (development mode, no token configured):

```json
{"id":1,"op":"health"}
{"id":1,"ok":true,"pid":12345,"version":"0.1.0","accessibility":false,"screenRecording":false,"auth_required":false}
{"id":2,"op":"ax","app":"Safari"}
{"id":2,"ok":false,"code":"permission","error":"permission: accessibility permission is not granted"}
{"id":3,"op":"shutdown"}
{"id":3,"ok":true,"shutdown":true,"pid":12345}
```

## Authentication

- Token source: environment variable **`GOLDENDIVE_HELPER_TOKEN`** only. It is
  never accepted from argv/CLI flags and is never logged or included in
  replies. (The helper does not parse `--token` or any token option.)
- Token present and non-empty: **every request** (including `ping`, `health`,
  `reset`, `ax`, `shutdown`, `bye`, and unimplemented/unknown ops) must include
  `"auth"` matching the token. Comparison is constant-time over UTF-8 bytes.
  Missing, non-string, or mismatched `auth` yields
  `{"id":N,"ok":false,"code":"auth_failed","error":"auth_failed: missing or invalid auth token"}`.
  Malformed/non-UTF-8 lines are answered `invalid_args` id 0 before auth is
  checked (they carry no request id/op).
- Token absent or empty: development mode. The helper starts, prints a warning
  to stderr, and `health` reports `"auth_required": false`. Requests need no
  `auth`. This is intended only for local piped smoke tests/dev usage; do not
  expose a no-token helper to other processes.
- Auth failure is counted and cleared by an authenticated `reset`; rejected
  `reset` requests never clear state.
- Local-only boundary: this scaffold uses stdio only. Socket file permissions
  (0600), directory 0700, same-UID peer checks, and single-instance locking from
  C-01/B-06 remain to be implemented with the socket transport.

## Security / TCC notes

- No input injection, no CGEvent/AX UI actions, no screen capture, and no
  private APIs are called. `health` performs read-only permission preflights;
  `ax` performs only read-only AX queries and never prompts.
- `ax` hard security boundary: the secure-field heuristic is explicit and
  case-insensitive — if **role, subrole or identifier** contains `secure`,
  `password` or `passcode`, the element is treated as secure. This can
  false-positive (e.g. an identifier containing `secure`) and intentionally
  skips the element/subtree fail-closed. The gate reads only role/subrole/
  identifier first: role-subrole-secure fields stop before identifier/props/
  children; identifier-secure fields stop before title/description/placeholder/
  help/enabled/position/size and before children are requested. Their subtrees
  never appear or get traversed; `AXValue` is never read for any element
  (`value` never emitted). A missing/empty/errored gate attribute skips the node
  and subtree fail-closed. No text content that may be a credential is returned
  beyond normal non-secure titles/labels/placeholders/help. Errors echo only a
  sanitized/bounded `app` query or system message; auth tokens and `auth` values
  never appear in replies, errors, or logs.
- The token must come from env/Keychain of the spawning process; do not put it
  in scripts committed to the repo or in argv. Same-user processes can read the
  environment of a process they can inspect; the real socket transport will add
  file permissions and peer checks.
- TCC (Accessibility / Screen Recording) is owned by the responsible process.
  For real P0 validation the signed `goldendive.app` must spawn this helper so
  TCC attaches to goldendive, not Terminal. Stale builds/permission refresh and
  `tccutil` reset are out of scope for this scaffold.
- **P0 real-device validation remains owner-gated** (`docs/audit/user-actions.md`
  §1): signing/notarization, signed app bundling under
  `Contents/Helpers/GoldendiveNative.app`, TCC grants, input monitoring, driver
  installation, and T1–T8 real-device matrices are not performed by this
  scaffold.

## Build, run, test

Prerequisites: macOS 14+ arm64 and Xcode/Swift 6.3 (`swift --version`);
`make smoke` also uses `python3`.

```sh
cd native/macos-helper
make build          # swift build -> .build/debug/GoldendiveNative
make test           # swift test (78 unit tests)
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
  - `LineIO.swift` — 1 MiB newline framer, stdin reader, stdout/stderr writer.
  - `Protocol.swift` — `Reply` envelope and flattened JSONL encoding.
  - `RequestParser.swift` — JSON/UTF-8/id/op validation.
  - `Auth.swift` — env token resolution and constant-time comparison.
  - `Permissions.swift` — read-only AX/Screen Recording preflight.
  - `HelperState.swift` — minimal in-memory counter state cleared by `reset`.
  - `HelperSession.swift` — protocol dispatcher.
  - `Version.swift` — helper version string.
  - `AXModel.swift` / `AXText.swift` — AX raw/snapshot/element models, bounds,
    secure-field detection, role and single-line text helpers.
  - `AXTreeBuilder.swift` — pure bounded tree builder, secure subtree skipping,
    caps/cycle handling, deterministic indices and text rendering.
  - `AXReadBackend.swift` — injectable AX attribute read layer and public
    ApplicationServices backend mapping `attributeUnsupported`/`noValue` to
    absent and other errors to fail-closed outcomes.
  - `AXReader.swift` / `AXReaderWalk.swift` / `AXReadSupport.swift` — read-only
    AX tree reader with fail-closed role/subrole/identifier gate, per-element
    timeout, CFHash+CFEqual cycle tracking, caps and truncation reporting.
  - `AppResolver.swift` — running-app resolution (`NSRunningApplication`) and pure
    bundle-id/localized-name selection with `not_found`/`ambiguous`.
  - `AXOperation.swift` — `ax` op validation, permission gate, error mapping and
    flat response payload.
- `Sources/GoldendiveNative/main.swift` — wiring, stdio loop, shutdown/EOF.
- `Tests/GoldendiveNativeTests/` — XCTest unit tests (framing, parsing, auth,
  replies, session dispatch, unimplemented ops, AX builder/security/caps,
  reader gate ordering/errors/truncation via fake backend, app selection,
  `ax` op payload/error/auth/permission).
- `scripts/smoke.py` — spawns the binary and asserts JSONL behavior end-to-end,
  including `ax` permission fail-closed and bounded-shape checks when granted.

## Not in this scaffold / next steps

- AF_UNIX listener with 0600 socket/0700 directory, same-UID check, flock,
  concurrent request ids, stale-helper restart, and control socket.
- AX actions/reads beyond the read-only tree (`act`/`query`/`hash`, click/type/
  key, element index table/stale capture verification, owner-index conflict,
  menu guard, typetarget, Electron `AXManualAccessibility`, media annotations,
  `ax.directory`/`ax.controls` and table IDs for actions), `frame`/screenshot
  ops, and the rest of C-01/C-02/C-03; `ax` does not yet emit `ax.result`/
  `ax.elements` protocol events (only its JSONL payload).
- Double-layer safety in the helper (high-risk app denylist and secure-field
  action refusal; read-only `ax` already skips secure fields).
- Signed app bundle packaging and real-device TCC/driver validation (owner-gated).
