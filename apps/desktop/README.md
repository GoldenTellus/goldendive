# goldendive desktop shell (`apps/desktop`)

Formal macOS desktop app shell for **goldendive 1.0**, promoted from
`spikes/tauri-glisse-poc` into the real app. It is a runnable Tauri 2 + React 19 +
TypeScript + Vite + Glisse 1.0.2 project with a typed Rust bridge, dark Glisse UI,
the onboarding/consent and permission flows, and behavior demos/tests for the
ADR-0001 UI invariants.

> This shell is honest about boundaries: native macOS panels, persistent
> task/history stores, voice/keychain wiring and multi-turn agent sessions are
> **not** implemented yet. Helper health and relay worker status are read-only
> Unix-socket probes (live-or-unavailable; no relay arming). Helper process
> lifecycle commands (`helper_status` / `helper_start` / `helper_stop`) are
> explicit-only (never auto-started): start preflights the helper binary/TCC,
> spawns the bundled `goldendive-helper` sidecar (falling back to the current
> executable for single-binary builds) with safe argv `[--helper, --socket, PATH]`,
> passes a generated auth token only through the child env and keeps it in memory
> (never logged/disk), waits for readiness, respects foreign/live sockets and
> cleans up on failure; stop is authenticated `shutdown` → SIGTERM → SIGKILL with
> bounded timeouts and never stops an external helper. The in-process session
> service wires `session_status` / `submit_task` / `approve_task` / `stop_task` /
> `task_status` / `task_history` / `list_pending_approval` through gd-mcp
> ControlPlane + LiveRuntimeBackend to the helper socket and shares the in-memory
> token when this app started the helper. BYOK settings edit `config.json`
> (`provider_config_get` / `provider_config_save`) with gd-config validation,
> `api_key_env` names only and env-presence booleans — no raw API keys are accepted
> or persisted. Dry-run is the default and never dispatches OS input; background
> is explicit; drive requires explicit consent plus an Allow confirmation; a
> missing helper/planner returns a structured 503. Every stubbed or demo surface is
> labeled in the UI and in the tables below.

## Backend consent gate

First-use disclosure consent is persisted by the Rust backend, not only the
webview: `consent_status` / `consent_record` / `consent_revoke` manage
`StatePaths.state_dir/consent.json` (schema version 1, required current
disclosure version 1, normalized DNS recipient hosts, atomic 0600 write in a
0700 state dir; symlinks, loose file/dir permissions, unknown fields, weak host
names and stale versions fail closed). `SessionService::submit_task` and
`voice_start` reject with `403 consent_required` before planning/dispatch or
microphone capture when no valid backend consent exists. The onboarding consent
step reads backend status on mount, records/revokes through the bridge, exposes
a re-record action when local consent is valid but backend consent is missing or
invalid; the app shell also fetches backend status and shows a global re-record
banner for upgraded users on any screen, and revokes backend consent (surfacing
failures) when a model/recipient change invalidates local consent. Limitation: the backend enforces acknowledgement and
disclosure version; recomputing the recipient set from model/config selection
and comparing it on submit is still UI/orchestration-enforced (the next step is
passing the computed recipient set into the backend gate). In web preview the
mock notice is shown explicitly; local onboarding state remains a demo and is
not backend persistence.

## Provenance

- Source: `spikes/tauri-glisse-poc` on `main` (`5738c6c`), the approved Tauri 2 +
  React 19 + TS + Vite + Glisse 1.0.2 PoC.
- Retained from the PoC: Tauri config/build skeleton (`src-tauri/`), `index.html`,
  `tsconfig.json`, `vite.config.ts`, dependency versions and starter icon set.
- Starter icons under `src-tauri/icons/` are inherited Tauri PoC placeholders and
  **must be replaced with original goldendive assets** before release (scope N-06).
- No Skypro / OpenSkydive / StarDive brand assets or source files are copied here.
- Glisse is MIT; Tauri/React/Vite/TypeScript licenses apply as usual. No new npm
  packages were added beyond the PoC dependency set.

## Requirements

- Node.js 20+ (tested with Node 24), npm 10+.
- Rust 1.85+ (tested with 1.101); Xcode Command Line Tools on macOS (linker +
  ApplicationServices/CoreGraphics/AVFoundation frameworks for the permission probe).
- Target: macOS 14+ Apple Silicon for the native app. The frontend and `src-tauri`
  compile on other platforms; macOS-only probes return explicit `unsupported` states.

`src-tauri` is its own Cargo workspace with its own `Cargo.lock`; it depends by
path on `gd-desktop` (specs) plus the existing workspace crates `gd-mcp`,
`gd-core`, `gd-agent`, `gd-model`, `gd-config`, `gd-safety`, `gd-platform` and
`gd-protocol` for the in-process session service. No new external crates or npm
packages were added.

## Commands

Run from `apps/desktop`:

```sh
npm ci                 # or: npm install (uses package-lock.json)
npm run dev            # Vite web preview (mock bridge; no Tauri runtime)
npm test               # Vitest: pure state machines + SSR component smoke tests
npm run build          # tsc + vite build -> dist/
npx tauri dev          # Tauri dev window (GUI; manual)
npx tauri build --debug --no-bundle
npx tauri build --debug --bundles app
```

Local ad-hoc packaging of the real Tauri app with its bundled native helper
sidecar (from repository root):

```sh
./scripts/package-desktop.sh --debug     # faster local build -> dist/desktop/Goldendive.app
./scripts/package-desktop.sh             # release build -> dist/desktop/Goldendive.app
open dist/desktop/Goldendive.app
```

The script builds `native/macos-helper` product `GoldendiveNative`, builds the
React frontend + Tauri `.app` bundle, copies the helper to
`Contents/MacOS/goldendive-helper`, adds the macOS microphone/Apple Events usage
descriptions from `src-tauri/Info.plist`, ad-hoc signs both binaries, and smoke
tests helper stdio health + AF_UNIX socket mode. It is a local ad-hoc package
(no Developer ID/notarization); rebuilding may require re-granting TCC.

Rust backend tests (from `apps/desktop/src-tauri`):

```sh
cargo check
cargo test --all-targets
cargo clippy --all-targets -- -D warnings
cargo fmt -- --check
```

### Verified in this change

- `npx vitest run`: **23 test files, 160 tests passed** (pure-state/helper suites,
  session bridge mapping, helper lifecycle/BYOK config helpers, lifecycle/provider
  bridge mapping and error states, SSR helper/BYOK UI states, SSR Session / Run
  panel, live Task board/Output/History rendering and the existing shell smoke
  tests). No new test dependency was added: Vitest + React DOM server rendering
  under Node (`@testing-library`/jsdom were not in the PoC).
- `npm run build`: `tsc` + Vite succeeded (105 modules, `dist/index.html`,
  `dist/assets/*.css`, `dist/assets/*.js`). Vite reports a >500 kB chunk warning
  for the single app chunk (informational; not a failure).
- `cargo test --all-targets`: **97 Rust tests passed** (76 lib/unit + 21 hermetic
  session integration tests). Helper lifecycle tests use an injected
  `ProcessSpawner`/`ChildProcess` and a fake owner-only Unix helper server (no
  real app/helper process) to cover token generation/scoping/redaction, safe
  argv/env, preflight failures, readiness timeout, early exit, spawn failure,
  single-instance/external/auth-required detection, graceful shutdown/SIGTERM/
  SIGKILL fallback, stop timeout, cleanup and app-exit ownership; provider config
  tests cover gd-config validation, atomic 0600 save/reload, env-presence booleans
  and rejection of raw/embedded secrets. Session integration tests use a fake
  owner-only Unix helper socket in `/tmp` and/or `FakeExecutor`/injected planner;
  they cover submit→steps→receipts→history, approval allow/deny, drive consent,
  stop pending and running tasks, invalid args, helper-unavailable 503,
  planner-unavailable 503, bounded history and secret redaction. No real
  helper/relay process, TCC, driver or live input is used.
- `cargo clippy --all-targets -- -D warnings` and `cargo fmt -- --check`: clean.
- `cargo check --all-targets` (inside `apps/desktop/src-tauri`): succeeded with
  only the existing Tauri/workspace crates (path deps + existing `tokio`).
- No GUI window was launched automatically during verification (avoids blocking);
  no TCC prompts, driver installs, `tccutil` calls or system changes were executed.

## What is implemented

### Navigation shell

Sidebar navigation with seven screens (`src/lib/screens.ts`):

| Screen | Contents |
|---|---|
| Home / HUD | Session / Run panel (instruction line DSL, mode, submit, live task/steps/receipts, pending approval Allow/Deny, Stop, bounded history), Session readiness, three questions, consent gate, HUD controls, confirmation semantics demo, Esc matrix, overlay/sharingType/private/model-visible controls |
| Task board | Real session tasks + current task detail when Tauri session data is present; web preview keeps the 4-row demo board with +N overflow, 6s/20s simulation, six clocks and output-card timer demo |
| History | Real local in-memory session history (redacted, bounded, search) when Tauri session data is present; web preview keeps the approved-only demo history with Today/Yesterday/Earlier groups, Up/Down selection and 2s copy feedback |
| Settings | Searchable sections: General, Safety & Privacy, Voice, Skills (read-only playbooks + plugin manifests), Shortcuts, Point overlay, Windows & panels, Helper process (status/socket/Start/Stop + TCC note), BYOK Providers (config.json edit/validate/reload), Model & Service, Connected Agents (12 upstream presets + loopback health probe), Permissions, Memory, Browsers, History/Traces, Service, Support, About; persisted locally |
| Permissions & onboarding | 7-step onboarding flow with required gates; Permissions tab with 4 TCC items + Karabiner driver extension status and owner steps |
| Point overlay | Point overlay controls (default off, pointer context, ring 2–30s, 3s mark fade demo) and explicit panel invariants |
| About & diagnostics | Version/runtime, backend source boundary, live/unavailable helper + relay probe details (state, code, socket, safety/bridge/taps/counters), diagnostics refresh, Tauri command surface, remaining gaps |

Dark Glisse styling (`data-theme="dark"`, `--lg-*` variables, Glisse components:
`Glass`, `Button`, `Switch`, `Slider`, `SegmentedControl`, `Select`, `Checkbox`,
`Input`/`SearchField`, `Progress`). No Tailwind/shadcn/other UI kit; no handwritten
`backdrop-filter`.

### Behavior invariants (ADR-0001 / acceptance §2.7) implemented as testable modules + UI demos

- **Explicit panel/overlay state model** (`src/lib/panels.ts`, Rust `panel_specs.rs`
  backed by `gd_desktop::spec_for`): all 10 window kinds with level, nonactivating,
  click-through, key policy and sharing. Overlay phases (`hidden/passive/confirmPill/
  drawing/pointing`); only the confirm pill becomes key/takes clicks.
- **Model-visible rule**: model can see the draw layer only when
  `captureMode === "screen" && !privateWindow && toggle`; draw sharing switches
  between `.none` and `.readOnly`, and a change flags “window list resend” per ADR.
  Private windows never include the draw layer. HUD/output sharing is labeled
  **PoC-pending** and kept conservative `.readOnly`; other overlays are explicit `.none`.
- **Confirmation** (`src/lib/confirm.ts` + `ConfirmCard`): UI default 3s, range 1–10s,
  API default 60s, `/agent/task` approval_seconds 5–900 (default 300), timeout=deny
  and rejection counted, hover pause (disabled by `manualOnly`, request-window
  expiry non-pausable), click/keyboard approval only, injected and too-early
  approvals ignored, voice confirmation unavailable hint, Return/Esc default cancel
  (Allow once has no Return shortcut), VoiceOver countdown announcement.
- **Esc matrix** (`src/lib/esc.ts` + `EscMatrixPanel`): single user Esc stops speech
  and clears ink without swallowing normal Esc or stopping listening/task; a second
  Esc within 1s triggers killAll (task/approval/capture stopped, label → paused,
  live voice → listeningPaused); confirm Esc = deny; text input/dialog owns Esc;
  injected Esc ignored; HUD order stop listening → stop run → close.
- **HUD** (`src/lib/hud.ts` + `HudPanel`): idle/running/queued/finished/failed
  independent of listening; fresh/steer/continueLast; scale 70–160% in 10% steps with
  ⌘= / ⌘+ / ⌘− / ⌘0 / ⌘N; drag threshold ≥3pt; key only on click; outside click
  closes only idle; floating nonactivating spec.
- **Six clocks** (`src/lib/clocks.ts` + `TaskBoardPanel`): see/send/think/act/app/check
  on every task row; totalMs sums the six primary clocks; `act-waiting` and `waiting`
  are shown as separate split columns and are not double-counted. Display locations
  are documented in the module and shown on the Task board screen.
- **Task board** (`src/lib/taskBoard.ts` + `TaskBoardPanel`): max 4 visible rows,
  6s without steps → completed, 20s → removed, overflow `+N`; details panel for the
  selected task; simulated clock controls for demonstration.
- **Output card** (`src/lib/outputCard.ts` + `OutputCardPanel`): default 20s (2–60s),
  hover pauses and leaving resets from full, held/pinned never fade, persistent
  reasons (sign-in/allow/transcript/key/queued) never fade.
- **History** (`src/lib/history.ts` + `HistoryScreen`): search only title/result/app,
  approved-only recording, failed steps reduced to the action vocabulary, no raw
  commands/inputs, Today/Yesterday/Earlier groups, Up/Down selection, 2s copy feedback.
- **Point overlay** (`src/lib/point.ts` + `PointOverlayScreen`): default off / user
  request only, screenSaver nonactivating click-through `.none` spec, 3s mark fade,
  ring 2–30s default 6s, 10-minute batch, pointer context skips own ignore-mouse
  windows.
- **Voice settings** (`src/lib/voice.ts`): five keys + Off (Left Control default),
  pause 1–4s in 0.5s steps (default 2s), STABLE_MS 600 kept separate, noise floor
  ~10s, PTT retired in realtime/Skydive modes.
- **Onboarding 7 steps** (`src/lib/onboarding*.ts`, `src/screens/OnboardingScreen.tsx`):
  welcome → first disclosure/recipient consent → BYOK model → local model →
  permissions (4 + driver extension) → voice → shortcuts. Consent and permissions
  are required gates and cannot be skipped; every page change is saved to
  `localStorage`; restart restores progress but never implies consent; legacy/stale
  stored consent is invalidated; consent covers the current recipient set (union of
  planner/live/STT/decider/key providers, loopback/local excluded) and any recipient
  change forces re-consent; before consent the UI reports zero session / zero frames.
- **Permissions** (`src/components/permissions/PermissionsPanel.tsx`): four TCC items
  in ADR order **Accessibility → Screen Recording → Microphone → Input Monitoring**
  plus Karabiner driver extension, with probe state/method/detail and explicit owner
  steps. Refresh calls the Tauri `permission_status` command.
- **Settings persistence** (`src/lib/settings.ts`): confirmation seconds/manualOnly,
  capture mode/private/model-visible, output card timeout, voice settings, point
  settings; clamped and sanitized on load.
- **Panel live content** (`src/components/panels/PanelLiveBody.tsx`): HUD panel
  renders the live session/task detail, approval card and `session://step` list;
  TaskBoard renders `LiveTaskBoardPanel` + live steps; Output renders
  `OutputCardLive` with persisted output settings. Draw/Point remain explicit
  placeholders until ink/point executors exist.
- **Browser control settings** (`src/components/settings/BrowserSettingsPanel.tsx`
  + `src-tauri/src/browser_settings/`): reads/writes the shared gd-mcp
  `BrowserPolicy` (`state_dir/browsers.json`) through App-only Tauri commands:
  per-browser switches (Chrome/Chromium/Edge/Brave/Arc/Safari), first-use
  acknowledgement and `mcpBrowserControl` grant/revoke; corrupt config is shown
  fail-closed and all writes are disabled while fail-closed. Web preview shows
  the explicit mock notice.
- **Fastbrain memory settings** (`src/components/settings/MemorySettingsPanel.tsx`
  + `src-tauri/src/memory_settings/`): real `memory_settings_get/gc/clear`
  wrapping the shared `gd_live::memory::MemorySettingsService` / `SqliteMemoryStore` on `state_dir/fastbrain-memory.sqlite`
  (four-table stats, TTL/quota policy, explicit GC, explicit confirmation before
  clear; missing DB is read-only and not created on view; symlink DB fails
  closed). Web preview remains an explicit mock.
- **Service & Support settings** (`src/components/settings/ServiceSupportPanels.tsx`):
  `ServicePanel` renders the real Tauri backend snapshot (version/build,
  helper/relay/session/permission probes, registered command count, explicit
  refresh); `SupportPanel` shows the same snapshot plus consent/session gate and
  a local copy-only diagnostics summary that omits keys, tokens, transcripts and
  prompts. No upload or telemetry; the Support panel can export the same redacted summary to a local 0600 JSON file under `state_dir/diagnostics` (64 KiB cap, symlink-safe dir, local only).
- **Local trace diagnostics** (`src/components/settings/TraceSettingsPanel.tsx`
  + `src-tauri/src/traces_settings/`): read-only `traces_settings_get` over
  `state_dir/traces/traces*.jsonl` (file sizes, active-file tail capped at 256 KiB
  and ≤100 newest events, redacted via gd-trace; symlink dir/file fail closed;
  no export/clear). Web preview remains an explicit mock.
- **Connected Agents settings** (`src/components/settings/ConnectedAgentsPanel.tsx`
  + `src-tauri/src/connected_agents/`): read-only `connected_agents_get` returns
  the frozen 12-client preset catalog ported from OpenSkydive (IDs/order/aliases/
  paths/commands; server label and `?client=<id>` loopback URL point at
  goldendive; `verifiedUpstream` is upstream-guide provenance only; Cursor is not
  part of the frozen upstream 12) plus a bounded 750 ms / 64 KiB loopback
  `127.0.0.1:18790/health` probe. Presets are copy-only (prompt/snippet/endpoint);
  the app never edits client configs and does not host `/mcp`. Client usage comes
  only from the bounded local log written by `goldendive serve`
  (`state_dir/mcp-clients.jsonl`: ts/client/op/ok only, no params/tokens, 0600,
  1 MiB rotation; desktop reads a 2 MiB tail with preset/alias matching,
  `detects=false` ignored, symlink fail-closed, missing log = empty) — never a
  fabricated Connected state. Web preview remains an explicit mock.
- **Skills settings** (`src/components/settings/SkillsSettingsPanel.tsx` +
  `src-tauri/src/skills_settings/`): read-only `skills_settings_get` scans
  `config_dir/playbooks/*.md` + `synced/*.md` (frontmatter name/description/
  triggers, 8000-char body cap, synced shadowed by local marked `overridden`,
  symlink/oversize/non-UTF-8/invalid entries surfaced explicitly) and
  `config_dir/plugins` via the shared gd-plugin symlink-safe scanner (valid
  manifests plus invalid rows/error codes), with a `gd-discovery` catalog summary.
  `skills_settings_read(id)` returns one capped body for a validated
  `local:<stem>` / `synced:<stem>` id. No sync/import/edit, no plugin execution,
  no claimed builtin skills; missing dirs stay read-only and are not created.
- **Panel monitor selection** (`src/components/panels/NativePanelsPanel.tsx`):
  calls Tauri `panel_monitors` in the Tauri runtime, shows a primary/auto plus
  per-monitor selector (name/primary/geometry/scale) and passes the validated monitor
  index to `open_panel`; web preview leaves the selector unavailable and claims no OS
  monitor list.

## Real vs mock / stub boundaries

| Surface | Status | Notes |
|---|---|---|
| App/version/build/TAURI version | **Real** | Compile-time metadata from Rust |
| `permission_status` on macOS | **Real (read-only)** | `AXIsProcessTrusted()`, `CGPreflightScreenCaptureAccess()`, `CGPreflightListenEventAccess()`, `AVCaptureDevice.authorizationStatus(.audio)` via ObjC runtime; Karabiner file-path detection. No prompt/request APIs. |
| `permission_status` on non-macOS | **Unsupported** | Compiles, returns explicit `unsupported` / `probed: false`; no fake booleans |
| `permission_status` in web preview | **Mock** | All items `unknown`, `probed: false`, `simulated: true`; UI says so |
| `panel_specs` | **Real spec, no live probe** | Serialized from `gd_desktop::spec_for`; `liveProbe: false`; `source` says spec; open windows can be read back via `panel_native_probe` |
| `helper_health` | **Real read-only probe (live or unavailable)** | JSONL `{"id":1,"op":"health"}` over the helper Unix socket; `auth` comes from the in-memory token only when this app started the helper at that exact socket, else `GOLDENDIVE_HELPER_TOKEN`; `simulated:false`, `liveProbe:true`; structured `unavailable`/`degraded` + `code` on missing/refused/insecure/timeout/malformed/auth failure. Never starts the helper. |
| `helper_status` | **Real lifecycle + probe** | Reports `running` (started by this app) / `external` / `auth_required` / `degraded` / `unavailable` / `stopped` / `error`, owned flag, socket path, pid, preflight (binary/TCC read-only), `tokenInMemory` boolean only (token never serialized). External helpers with missing auth report `auth_required`/`auth_failed` honestly. |
| `helper_start` | **Real explicit lifecycle start (no auto-start)** | Preflights binary/TCC; refuses invalid/insecure/live foreign sockets; spawns current app executable with safe argv `["--helper","--socket",PATH]` (no shell), random 256-bit token via child env only; 0700 socket parent; waits for authenticated health readiness with bounded timeout; reports already-running instead of duplicating; cleans up child/socket/state on failure. External auth-required helper is never replaced. |
| `helper_stop` | **Real bounded stop (owned only)** | Sends authenticated JSONL `shutdown`, waits grace, then SIGTERM, then SIGKILL with bounded timeouts; removes only the socket inode it observed; clears in-memory token/state; reports `stop_timeout` honestly and never stops external helpers. App exit stops only a helper started by this app. |
| `provider_config_get` | **Real config.json read/validation** | Reads `StatePaths.config_dir/config.json`, validates with gd-config, returns providers (name/base_url/model/api_key_env, key-present booleans only), selected provider and invalid/missing state; never returns env values. |
| `provider_config_save` | **Real validated atomic save + reload** | Accepts only name/baseUrl/model/apiKeyEnv + selected provider (unknown fields such as raw keys rejected), validates env-var-name shape, rejects embedded env secret values, validates with gd-config, writes atomic 0600 file in a 0700 config dir, reloads and returns the validated view. |
| `relay_state` | **Real read-only probe (live or unavailable)** | Control-socket `{"cmd":"status"}` over the per-user relay control socket; parses `safety`/`counters`/`bridge`/`taps`/`forceLock`; `simulated:false`, `liveProbe:true`; structured `unavailable`/`error` + `code` if the worker is not running or the reply is invalid. Never arms the relay. |
| `backend_status` | **Real metadata + live probes; session ready/blocked** | Compile metadata + concurrent helper/relay probes (`simulated:false`, `liveProbe:true`); `session.state` is `ready` when the helper is available, else `blocked` (or `unsupported` on non-Unix), with `simulated:false`. |
| `session_status` | **Real helper probe + session summary** | Helper health over the Unix socket, socket path, default/current mode, active task, queue/approval summary, bounded history count and limitations; `simulated:false`, `liveProbe:true` on Unix. |
| `submit_task` / `approve_task` / `stop_task` / `task_status` / `task_history` / `list_pending_approval` | **Real in-process session service** | Tauri commands → gd-mcp `ControlPlane` (`/agent/task`, approve/stop) → `LiveRuntimeBackend`/`HelperExecutor` → helper Unix socket. Deterministic line-DSL planner; optional one-shot gd-agent `ModelPlanner` only when provider config + key exist. Dry-run default never dispatches OS input; background explicit; drive needs explicit consent + Allow confirmation. Missing helper/planner returns structured 503; invalid args 400; task history is in-memory, bounded (32), redacted and cleared on exit. |
| `backend_status` / `app_version` / probes on Tauri IPC rejection | **Structured unavailable** | Bridge returns `source: "tauri"`, an `error`, and `simulated:false`, `liveProbe:false`, `code:"ipc_error"` payloads — not mock data. Session commands preserve `errorCode`/`errorStatus` from structured `SessionError` responses. |
| `backend_status` / `app_version` in web preview | **Mock fallback (web preview only)** | `mockBridge` reports `source: "mock"`, `simulated:true`, `liveProbe:false`, `code:"mock"` and the UI labels it “Web preview mock”. Session submit/approve/stop return `null` + an explicit preview error; no task is fabricated. |
| Session / frame capture | **UI consent gate + backend session** | UI consent blocks session/frame capture until recorded; the backend session service still requires a reachable helper (structured 503 otherwise) and runs dry-run by default. No frame capture/media path is wired yet. |
| Task board, history, output card, confirmation timer, HUD/overlay/point demos | **Real session data when present; demo only in preview** | Tauri Task board/Output/History render live session tasks/results/history; web preview keeps the labeled demo timers/clocks. Confirmation card remains a semantics demo; real approvals use Session / Run. No native TaskStore/DB or OS input in demos. |
| Onboarding/consent/settings storage | **Real local persistence** | `localStorage` keys `goldendive.onboarding.v1` / `goldendive.settings.v1`; Rust/SafetyGate is authoritative for task confirmations/drive consent. |
| Tauri commands | **40 registered** | See `TAURI_COMMANDS` in `src/lib/bridgeTypes.ts` and `AboutScreen.tsx` command notes: probes/panels/session/helper/provider/consent/browser settings/voice commands. Custom Tauri commands are callable by app webviews; policy layers (e.g. `BrowserSource::App`) remain authoritative. |

No network requests, telemetry, Keychain access, passwords/keys or upstream brand
assets are included in this shell.

## Helper / relay probe semantics

Both probes are read-only, best-effort and bounded (750 ms default timeout); they
validate that the socket path is a real Unix socket owned by the current UID with
owner-only permissions before connecting. Helper start/stop is explicit-only via
`helper_start`/`helper_stop` (never on launch); nothing arms the relay;
TCC/drivers/LaunchDaemons/`/Applications` are untouched.

- **Helper health** (`helper_health`, `backend_status.helper`)
  - Socket: explicit `socketPath` command arg, else `GOLDENDIVE_HELPER_SOCKET`,
    else `$HOME/.local/state/goldendive/native.sock` (matching `gd-platform`
    `StatePaths`).
  - Request: one JSONL line `{"id":1,"op":"health"}`; includes `"auth":"<token>"`
    from the in-memory token when this app started the helper at that exact socket,
    otherwise only when `GOLDENDIVE_HELPER_TOKEN` is set and non-empty. The token is
    scoped to the started socket, never logged or included in errors/details.
  - Reply: matches `id:1` (unrelated reply ids are skipped up to a bounded line
    count); parses `pid`, `version`, `accessibility`, `screenRecording`,
    `auth_required`, `session`. `ok:false` (e.g. `auth_failed`) → `state:
    "degraded"`, `available:false`, `code:<helper code>`.
  - Outcomes: `ok` (`state:"ok"`, `available:true`), `degraded` (reply `ok:false`),
    or `unavailable` with `code` `unavailable` (missing/refused/closed), `timeout`,
    `malformed_reply`, `invalid_socket`, `insecure_socket`, `unsupported` (non-Unix).
    Every result carries `simulated:false` and `liveProbe:true` on Unix.
- **Relay state** (`relay_state`, `backend_status.relay`)
  - Socket: explicit `socketPath` command arg, else `GOLDENDIVE_INPUT_RELAY_SOCK`
    (absolute, <100 bytes), else `$TMPDIR/goldendive-input-relay-<uid>.sock`
    (matching `gd_control_path_default`/`RelayPaths`), falling back to
    `~/Library/Application Support/Goldendive/relay-<uid>.sock` / `/tmp/...` when
    the path is too long.
  - Request: `{"cmd":"status"}\n`; expects one JSON line with schema
    `goldendive.input-relay.status.v1` and `ok:true`.
  - Parses `safety` (`enabled`, `fail_closed`, `require_confirmation`, `high_risk`,
    `confirmation_pending`, `confirmation_remaining_ms`, `last`), `counters`
    (full `gd_active_counters` set), `bridge` (`kind`, readiness flags, pid,
    reports, detail), `taps` (`created_mask`, `complete`, `prereqs_ready`,
    `rebuilds`, `disabled_count`) and `force_lock`. `state:"running"` for
    `mode:"run"`, `"configured"` for another valid mode.
  - If the worker is not running (missing/refused socket) the result is
    `state:"unavailable"`, `available:false`, `code:"unavailable"`; `ok:false` is
    `state:"error"` / `code:"worker_error"`; timeouts/malformed/insecure/non-Unix
    use the corresponding codes. No arm/disarm/confirm/quit command is sent.
- **Backend status** (`backend_status`) runs helper + relay probes concurrently;
  `simulated:false`, `liveProbe` is true when a real probe was attempted, and
  `session` is `ready`/`blocked` based on helper availability (`simulated:false`).
- **Session service** (`session/*`): `SessionService` wraps `ControlPlane` and
  `DesktopTaskRuntime`. `submit_task` validates ranges via
  `parse_task_request` (apps 1–8 default `desktop`, instruction ≤8192, max_turns
  1–40, max_seconds 10–900, approve acts|none, approval_seconds 5–900), requires
  helper availability, plans line-DSL (or one-shot model prose when configured),
  evaluates SafetyGate for confirmations, and suspends with a pending approval
  instead of dispatching mutating work. Approve runs with `Engine::run_with` and
  the real approval/consent hooks; deny returns `confirmation_denied` /
  `drive_consent_denied`; timeout on approve returns `confirmation_timeout`.
  `task_status` mirrors up to 30 steps/receipts; `task_history` keeps 32 redacted
  in-memory entries with no raw instruction/typed text. Task events are emitted as
  `session://state`. `open_app` is dry-run only (helper transport has no open op;
  background returns 503 `capability_unavailable`). The multi-turn gd-agent
  `Session` loop is not wired.
- **Frontend**: Tauri dispatches `helper_health`/`relay_state`/`backend_status`
  and displays state, `code`, `detail`, socket path, relay safety/bridge/taps,
  and refresh errors. Helper lifecycle and BYOK views call the dedicated bridge
  commands and show structured IPC/validation errors; `mockBridge` is used only
  for the web preview (clearly labelled mock, `simulated:true`; lifecycle start/
  stop and config save return explicit preview errors, never fake success). IPC
  rejection returns structured unavailable payloads (`code:"ipc_error"`).
- **Helper process lifecycle design**:
  - Token: 32 random bytes from `/dev/urandom` → 64 hex chars; passed only via
    child env `GOLDENDIVE_HELPER_TOKEN`; shared with probes/session from process
    memory (`SharedHelperAuth`, scoped to the started socket); errors/details/
    status JSON/logs never include it; bounded child output is redacted.
  - Spawn: `Command` with argv `["--helper", "--socket", PATH]` (no shell), stdin
    null, bounded stdout/stderr capture. Resolution order: constructor override →
    `GOLDENDIVE_HELPER_BIN` → sibling bundled `goldendive-helper`/`GoldendiveHelper`
    beside the current executable → current executable (single-binary builds). The
    Tauri shell's own `--helper` guard exits with a clear diagnostic (exit 2)
    instead of launching a second GUI; packaged builds bundle the sidecar via
    `scripts/package-desktop.sh`.
  - Socket path: command argument → `GOLDENDIVE_HELPER_SOCKET` → `StatePaths`
    default `~/.local/state/goldendive/native.sock`; absolute, ≤103 bytes, parent
    created/validated owner-only 0700; never follows symlinks; existing invalid/
    insecure sockets refused.
  - Readiness/single instance: polls authenticated health against a bounded budget
    while checking child exit; reports a live foreign helper instead of spawning
    a duplicate; reports `auth_required` for external token-gated helpers; stale
    owner-only refused sockets are left to the helper's safe lock/stale protocol.
  - Stop/exit: authenticated `shutdown` request → SIGTERM → SIGKILL bounded
    fallback; removes only the socket inode observed at start; clears token/state;
    app exit calls `stop_on_exit` only when this app owns the helper.
  - UI: Home card + Settings “Helper process” section show status, socket path,
    binary/TCC preflight, explicit TCC-identity/permission note, Start/Stop
    buttons (disabled for mock/external stop) and auth/error states. No auto-start.
- **BYOK provider config**: `ProviderConfigService` reads/writes
  `StatePaths.config_dir/config.json`; `provider_config_get` returns an `ok` /
  `missing` / `invalid` view with `keyPresent` booleans via `ProcessEnv` (same
  semantics as `goldendive doctor`, never values). `provider_config_save` accepts
  only `providers[{name, baseUrl, model, apiKeyEnv}]` + selected `provider`
  (`deny_unknown_fields` rejects raw key fields), validates `api_key_env` as an
  env-var name, rejects values matching configured env secrets, preserves other
  existing config fields and matching provider convention/stream/live, validates
  with gd-config before and after serialization, writes atomically with mode 0600
  in a 0700 config dir, then reloads. Settings “BYOK Providers” section edits the
  draft, chooses default provider, shows env presence, displays gd-config
  validation errors and only claims save success after a confirmed `ok` reload;
  web preview is labelled mock with controls disabled and no fake success. The
  session runtime re-reads the config path on each model-plan attempt and redacts
  configured env key values dynamically.

## Permissions notes (owner steps)

The app **never** triggers system permission prompts, installs/removes drivers, or
runs `tccutil`. The Permissions screen shows read-only preflight results on macOS and
lists owner steps:

1. **Accessibility** — System Settings → Privacy & Security → Accessibility → enable
   goldendive (`AXIsProcessTrusted()`).
2. **Screen Recording** — System Settings → Privacy & Security → Screen & System
   Audio Recording → enable goldendive; quit and reopen after granting
   (`CGPreflightScreenCaptureAccess()`).
3. **Microphone** — System Settings → Privacy & Security → Microphone → enable
   goldendive (`AVCaptureDevice.authorizationStatus(.audio)`; no prompt).
4. **Input Monitoring** — System Settings → Privacy & Security → Input Monitoring →
   enable goldendive (`CGPreflightListenEventAccess()`). Explicit fourth TCC item,
   separate from Accessibility.
5. **Karabiner driver extension (optional)** — install Karabiner-DriverKit-
   VirtualHIDDevice v9 + goldendive bridge via `scripts/install_vhid.sh`, then
   approve the extension in System Settings → General → Login Items & Extensions →
   Driver Extensions. The shell only detects standard daemon/manager paths; it does
   not verify approval, install, remove, deactivate or delete any standalone
   Karabiner installation.

Notes:

- Bundle id is `com.goldendive.app` (matching the existing P0 packaging harness).
- Ad-hoc/local builds can change the TCC responsible process; expect to re-grant
  after rebuilds. The shell does not run destructive `tccutil` resets; owners may
  use documented `tccutil reset` commands manually only as an explicit recovery step.
- In web preview (`npm run dev` outside Tauri), preflight is not available and is
  clearly labeled mock; permission state is not claimed.

## Testing map

- `src/lib/*.test.ts`: confirm, esc, panels, hud, clocks, taskBoard, outputCard,
  onboarding, history, point, voice, settings, bridge (live/unavailable/timeout/
  malformed probe payload mapping, IPC-rejection structured errors, mock-preview
  honesty; deterministic, no OS changes), `session.test.ts` (validation/mocks),
  `sessionBridge.test.ts` (session commands, structured 503 error mapping,
  `session://state` subscription), `helperLifecycle.test.ts` (states, mock/IPC
  honesty, TCC note), `providerConfig.test.ts` (draft/input mapping, env presence,
  mock/unavailable) and `lifecycleBridge.test.ts` (helper lifecycle + BYOK command
  mapping, structured validation errors, IPC fallback, mock preview honesty).
- `src/helperByokUi.test.tsx`: server-rendered helper lifecycle card/panel states
  (owned running, external, auth_required, mock, error/preflight/output) and BYOK
  provider editor states (ok/present/missing env, validation error, invalid config,
  saved success, mock disabled) plus Settings section presence.
- `src/session*.test.tsx`: server-rendered Session / Run panel (pending approval
  Allow/Deny, steps/receipts, helper-unavailable/503, mock preview, drive consent,
  expired approval) and live Task board/Output/History rendering vs preview demos.
- `src/shell.test.tsx`: server-rendered smoke tests for the App shell, every screen,
  onboarding gates/consent UI, permissions ordering/mock honesty, live helper/relay
  details, unavailable/timeout/malformed states, and sharing / model-visible states.
- `src-tauri` tests: helper/relay probe success, missing/refused/insecure sockets,
  timeout, malformed reply, auth failure, relay safety/counters/bridge/taps
  parsing, path resolution, status composition, version metadata, panel spec
  conversion and invariants, permission DTOs/owner steps, driver path
  classification, macOS probe shape/order, helper lifecycle manager tests
  (`helper/manager_tests.rs`) with an injected `ProcessSpawner`/`ChildProcess` and
  fake owner-only Unix helper server (token/argv/preflight/timeouts/early exit/
  single-instance/external/auth/stop shrink paths/cleanup/app-exit/session in-memory
  auth), provider config service tests (validation, atomic 0600 save/reload, env
  presence, no-secret persistence, unknown key-field rejection), plus hermetic
  session integration tests (`tests/session_{flow,approval,safety,planner}.rs`)
  using a fake owner-only `UnixListener` helper socket and/or injected
  `FakeExecutor`/model planner. No real helper/relay processes, TCC, drivers or
  live input are required.

## Known gaps / next wiring steps

1. **Native macOS panels** (`native/macos-panel` + Tauri window commands/events):
   Native NSWindow layer now applies/reads exact level, collectionBehavior and sharingType
   (`panel_native` / `panel_native_probe`); still pending: NSPanel nonactivating, click-through hit rects, multi-Space
   and multi-display coordinates (Draw/Point now open one full-screen window per display when no monitor is selected), `sharingType` runtime probes, NSVisualEffectView.
   Display-arrangement changes while overlays are open still require close/reopen.
   This shell only creates the normal Dashboard window. Production CSP is strict
   (`default-src 'self'`, `script-src 'self'`, `object-src/frame-src/base-uri/form-action 'none'`,
   `connect-src ipc: http://ipc.localhost`); dev CSP additionally allows the loopback
   Vite/WS origin `http://127.0.0.1:1420`/`ws://127.0.0.1:1420` and `'unsafe-eval'` only
   for development. `index.html` ships no inline scripts.
2. **Backend wiring**: helper health/relay status are read-only socket probes and
   the in-process session service now wires `/agent/task` through gd-mcp
   ControlPlane + LiveRuntimeBackend to the helper socket (dry-run default;
   approvals/consent/stop/history/status; structured 503 on helper/planner
   unavailability); helper lifecycle start/stop/status and BYOK config.json
   edit/validate/reload are wired in the shell. The helper sidecar is bundled by
  `scripts/package-desktop.sh` (`Contents/MacOS/goldendive-helper`); still pending:
  signed/notarized Tauri release, verifying sidecar/app TCC grants after ad-hoc
  rebuilds on real devices, relay arm/disarm/confirm from the UI (deliberately
  stays in the harness/worker opt-in for now), multi-turn gd-agent Session loop,
  per-step live progress/event
   streaming while a blocking task runs, approval auto-expiry timer (expiry is
   enforced when `approve_task` runs and shown as remaining/expired), persisted
   TaskStore/history (currently in-memory bounded 32), ClockReport stream and
   additional event subscriptions (`state://`, `confirm://`, etc.).
3. **Security wiring**: Keychain key entry and provider key injection (current
   BYOK UI stores only env-var names and checks env presence; no raw keys), egress
   allowlist enforcement, SecurityGate verdicts surfaced in UI, real high-risk
   confirmation decisions.
4. **Voice**: global voice key/hotkey, microphone capture/STT/TTS/waveform/barge-in,
   pause semantics; local model download/install/cancel.
5. **Point/overlay/draw**: real per-display Point panels, canvas ink, draw elements,
   overlay windows, mark/ring rendering and forward flow.
6. **UI completeness**: shortcut recording/conflict detection, VoiceOver/keyboard/reduced-motion/contrast audit, screenshot/behavior regression, Tester self-check panel, offline diagnostics export, and Connected Agents client-usage tracking (no persistent MCP request log yet).
7. **Packaging/CI**: replace placeholder icons with original assets, signing/notar-
   ization, bundle metadata/entitlements, and add the `apps/desktop` job to CI
   (npm test/build + src-tauri cargo test/check). Re-audit npm dependencies (the PoC
   noted 3 audit findings) and record license/provenance updates.

## Repo docs to update (not edited by this change)

These live outside `apps/desktop` and were intentionally left untouched (including
`docs/audit/*`):

- `docs/adr/0001-windows-ui.md`: record that `apps/desktop` is now the real shell;
  update the PoC status section with the shell scope and the remaining native-panel /
  sharingType / performance / glass experiments.
- `docs/adr/0006-rust-workspace.md`: replace “`apps/desktop` 空壳（计划；尚未创建）”
  with the real shell; note `src-tauri` is a standalone Cargo workspace with a path
  dependency on `gd-desktop`.
- `docs/acceptance.md` §2.7/§2.9 and `docs/feature-inventory.md` H-01..H-04 /
  SD-49 / OS-32: record implemented shell invariants + tests vs pending native /
  backend wiring; add the app test commands and map helper lifecycle/BYOK config
  tests to the relevant inventory/scope entries.
- `docs/scope.md` I-01 / H-02: note `apps/desktop` exists and what remains.
- `AGENTS.md` §4 Frontend: add `cd apps/desktop && npm test && npm run build` and
  `cd apps/desktop/src-tauri && cargo test`.
- `.github/workflows/ci.yml`: add a desktop job (npm test/build + src-tauri
  cargo test/check; macOS runner for preflight tests).
- `NOTICE.md` / dependency audit: confirm Glisse 1.0.2 MIT and Tauri/React/Vite
  dependency license/audit notes; record the PoC’s 3 npm audit findings and their
  resolution before release. `docs/audit/*` reports should be updated by the owner
  or a follow-up task, not this one.
