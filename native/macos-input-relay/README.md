# macos-input-relay — active 5-tap relay runtime + T1–T8 visibility probe

Production-oriented core of Skypro's event-tap / VHID relay pipeline with
goldendive security boundaries (`docs/scope.md` C-03/C-08), the
`macos-input-relay-worker` active 5-tap consume/relay worker, and the
`macos-input-probe` executable for the T1–T8 visibility matrix.

Target: **macOS 14+ Apple Silicon (arm64)**, no third-party dependencies.

## Provenance

Ported/adapted from **Skypro v0.0.6** (`155208f`), MIT License,
`Copyright (c) 2026 tu95` (see `LICENSES/Skypro-MIT.txt`):

| Upstream | Goldendive |
|---|---|
| `src/app/sd_event_tap.m` (1445 lines) | `src/gd_shape.c`, `src/gd_input_filter.c`, `src/gd_tap_order.c`, `src/gd_f42_tunnel.c`, `src/gd_event_tap.c`, active taps `src/gd_active_taps*.c` |
| `src/app/sd_hid_relay.m` (766 lines) | `src/gd_relay_queue.c`, `src/gd_f42_tunnel.c`, `src/gd_lease.c`, active engine `src/gd_active*.c`, cursor convergence `src/gd_cursor.c` |
| `src/common/sd_input_filter.h` | `gd_is_input_method_path` in `src/gd_input_filter.c` |
| `src/common/sd_tap_order.h` | `src/gd_tap_order.c` (+ own listen-only tap registry) |
| `src/common/sd_hid_keymap.h` | `include/gd_hid_keymap.h` |
| `src/common/sd_macos_compat.*` | `src/gd_compat.c` |
| `src/app/sd_vhid_client.*` | native bridge client (`src/gd_vhid_client.c`, `src/gd_vhid_paths.c`); app-side Rust client is `crates/gd-macos-client` (owned elsewhere) |

SkyLight/SLPS dlsym signatures follow OpenSkydive's
`native/Sources/OSDNative/Pointer/SkyLight.swift` (credits trycua/cua, MIT).
Upstream was read only and never modified. Goldendive deltas are marked in
file headers; wire ABI comes from `native/vhid-bridge/include/goldendive_vhid_proto.h`.

## Goldendive security boundaries (vs upstream defaults)

- **No default "all `f41>0`" or pre-spoofed `f41==0 && f87==0` relay.** Synthetic
  events relay only after sender identity whitelist (PID + start time + SecCode
  identifier / optional Team ID) and event-shape whitelist match.
- **Event shape whitelist**: non-IME, non-SystemDefined, online (VHID ready), no
  `f40/f51/f91/f92` directed fields on foreground HID path; pointer/wheel checked
  the same as keyboard. Mouse `PostToPid` may use HID only when target PID equals
  foreground PID and same-window is confirmed; otherwise passthrough. All
  `PostToPid` keyboard events stay native passthrough.
- **IME bypass** precedes whitelist/shape checks and is keyed by PID + start
  time (16-entry cache) to survive PID reuse.
- **SystemDefined (type 14)** is excluded from the Annotated tap on macOS 14+,
  deferred from HID to Session, normalized there, and never relayed.
- **f42 tunnel**: 1.5s TTL, 450ms watchdog re-arm, `f101` lock-bit clear helper,
  stamp at HID/Session and strip at exit tap (SystemDefined exits at Session).
- **Lease/watchdog**: explicit `hold_ms` lease clamped 0–5000ms, renewal capped
  at start+5000ms; default mouse watchdog 1.5s / keyboard 3s; physical non-VHID
  mouse button or Esc while VHID state held triggers immediate ResetAll; offline
  backend is fail-open and never swallows input.
- **Own listen-only taps** are registered and ignored by foreign-tap ordering
  detection, so probe/voice/pointer monitors never trigger reseat.
- **Exit assertion** `f41==0 && f87!=0 && f42==0 && f45==1` with normalization.
- **Bridge auth**: manifest endpoint/token files validated as regular 0600
  non-symlink files, peer UID must be root (unless explicit mock-test flag),
  AUTH frame sent first; token bytes are never logged.
- **Active engine** (`gd_active_engine`): relays only whitelisted/eligible
  synthetic events; enqueues into the 256-slot coalescing queue and emits VHID
  keyboard/pointing/reset reports through a sink (real `gd_vhid_client` or mock).
  Reset-all barriers are emitted on queue overflow, physical takeover, offline
  fail-open with held state, force-lock, bridge failure recovery and exit.
  Non-whitelisted/pre-spoofed/IME/SystemDefined/offline events default to
  native passthrough; force-lock never swallows input.
- **Active SafetyGate hook** (`gd_safety_policy`): small fail-closed policy
  interface refusing relay while a password/secure field is focused, secure
  event input is on, the screen is locked, or high-risk/unconfirmed state is
  reported. High-risk relay fails closed: unconfirmed high-risk candidates are
  denied (`deny_high_risk`); a one-shot confirmation permits the single
  candidate it was issued for. Runtime reads focused-element role/subrole
  metadata only (never `kAXValueAttribute`/text); missing AX metadata is treated
  as unavailable and denies relay (confirmation never makes unavailable input
  allow). Live OS queries never fabricate confirmation. Explicit `--no-safety`
  is an owner test opt-out only.
- **Force-lock state machine** (`gd_force_lock`): hooks for physical takeover,
  offline/watchdog, SafetyGate and owner control; relay stays blocked until a
  reset acknowledgement, with explicit release or transient timeout.
- **Cursor convergence** (`gd_cursor`): closed-loop relative steps capped at
  28px → 2px → 1px micro-steps, 40-step cap, 8ms pacing (125Hz, below the
  200Hz physical hot-path ceiling), warp fallback for far targets or failed
  convergence; physical events take the fast passthrough path with no cursor or
  safety queries.
- **Same-window/device learning**: PostToPid mouse confirmation uses the pure
  fail-closed window policy plus runtime `CGWindowListCopyWindowInfo` foreground
  PID/window; VHID registry IDs come from IOKit and real hardware IDs are
  learned from physical events (bounded, two-observation replacement).
- **Control/counters/audit**: owner-only control socket (0600, same-UID peer,
  single instance, bounded line JSON `status|disarm|resume|reset|quit|
  high-risk on|off|require-confirmation on|off|confirm`), status/counter JSON
  (including live SafetyGate policy/confirmation state), and bounded 0600 JSONL
  audit (metadata/field numbers only — no key characters, Unicode text,
  passwords or tokens). Live `--run` fails closed if the audit log cannot be
  opened/validated.
- **degraded.visibility**: structured reasons/counts for visibility fallbacks
  (`postToPid.*`, `skylight.*`, `slps`, `systemDefined`, `ime`,
  `backend_offline`, `tap.not_listening`).

## Layout

- `include/` — pure headers: `gd_event.h`, `gd_input_filter.h`, `gd_tap_order.h`,
  `gd_relay_queue.h`, `gd_f42_tunnel.h`, `gd_lease.h`, `gd_ime_cache.h`,
  `gd_degraded.h`, `gd_compat.h`, `gd_hid_keymap.h`, active engine headers
  (`gd_active.h`, `gd_cursor.h`, `gd_force_lock.h`, `gd_same_window.h`,
  `gd_dev_learn.h`, `gd_safety_policy.h`, `gd_audit.h`), runtime/bridge headers
  (`gd_bridge_client.h`, `gd_runtime.h`, `gd_event_extract.h`,
  `gd_active_taps.h`, `gd_control.h`, `gd_status.h`), probe headers.
- `src/` — pure core (`gd_*.c`), active engine (`gd_active*.c`, `gd_cursor.c`,
  `gd_force_lock.c`, `gd_same_window.c`, `gd_dev_learn.c`,
  `gd_safety_policy.c`, `gd_audit.c`), runtime (`gd_bridge_client.c`,
  `gd_dry_sink.c`, `gd_event_extract.c`, `gd_runtime*.c`,
  `gd_active_taps*.c`, `gd_active_run.c`, `gd_control.c`, `gd_status.c`,
  `gd_sender_identity.c`, `gd_vhid_client.c`, `gd_vhid_paths.c`,
  `gd_event_tap.c`, `gd_skylight.c`, `gd_inject*.c`), worker CLI
  (`gd_worker_*.c`), probe CLI (`probe_*.c`, `probe_target.m`).
- `tests/` — C unit tests (7 binaries: pure policies, active engine with mocked
  bridge sink, plus existing core tests), probe CLI/matrix smoke test,
  mock-bridge socket test, and worker CLI/mock-bridge integration test.
- `Makefile` — clang build for arm64 macOS 14+, `unit-test`, `test`, `worker`.

## Build and test

```sh
cd native/macos-input-relay
make test          # builds probe + worker + all tests; runs C unit tests, probe CLI/matrix, mock bridge IPC, worker CLI/mock bridge
make unit-test     # pure C logic / active engine / control+audit only (no TCC, no real input, no driver)
make build         # .build/macos-input-probe + .build/macos-input-relay-worker
make worker        # .build/macos-input-relay-worker only
```

No TCC, driver install, LaunchDaemon, or system setting is modified by builds or
tests. The mock bridge test uses a private `/tmp/gdmock*` Unix socket and
`--allow-same-uid`; production path still requires peer UID 0.

## Probe CLI

```sh
P=./.build/macos-input-probe

$P status --json                      # macOS/macOS policy, preflights, SkyLight symbols, bridge STATUS
$P classify --json --type keydown --f41 4242 --whitelist-ok --tap-id 3
$P taps --json --duration-ms 2000     # listen-only HID + Session + Annotated taps
$P inject --path cgevent.postToPid --type keydown --keycode 0x00 --target-pid PID --json
$P inject --path cgevent.systemDefined --post-location 0 --f42 0x54550001 --json
$P inject --path vhid.pointing --dx 0 --dy 0 --buttons 0 --json
$P inject --path skylight.mouse --type mousemove --x 400 --y 300 --target-pid PID --json
$P inject --path slps.record --window-id WID --target-pid PID --json
$P matrix --json                      # offline T1–T8 rows (classifier + pure/identity/policy)
$P matrix --json --execute --spawn-target            # limited live rows, disposable target window
$P matrix --json --execute --spawn-target --activate-target --allow-global
$P matrix --json --execute --spawn-target --allow-skylight
$P target --seconds 10 --log /tmp/gd-target.jsonl [--activate]  # internal disposable target
```

Injection paths: `cgevent.{hid,session,annotated,postToPid,systemDefined}`,
`vhid.{keyboard,pointing}`, `skylight.{keyboard,mouse,scroll}`, `slps.record`,
`ime.note` (explicit skip; no IME process is synthesized). Event fields
`f40/f41/f42/f45/f51/f87/f91/f92/f101`, keycode/usage, coordinates and scroll
deltas are recorded; **Unicode text, characters, clipboard and passwords are
never read or logged**. The target window logs only event type/keycode/coords.

### Matrix flags

- Default `matrix --json`: non-destructive offline rows for T1–T8, including
  classifier decisions, self SecCode whitelist match/PID-reuse test, watchdog
  and lease simulations, five-tap policy, degraded state.
- `--execute`: register listen-only taps and execute only permitted paths.
  Without `--allow-global`, `--allow-skylight`, only `PostToPid` target-based
  rows run; T1/T3/T5 global rows are `skipped` with a note.
- `--spawn-target`: starts the disposable AppKit target window; `--activate-target`
  makes it frontmost (changes focus; use only intentionally). `--target-pid PID`
  attaches to an existing disposable target.
- `--allow-global`: allows CGEventPost to HID/Session/Annotated (moves pointer
  for T1 mouse-move; only use with a disposable target foreground).
- `--allow-vhid`: reserved for VHID matrix execution (probe `inject` always
  supports VHID; matrix does not send VHID key/pointer reports by default).
- `--allow-skylight`: allows private SkyLight/SLPS attempts to the disposable
  target; missing symbols become `unavailable` + `degraded.*`, never abort.

## Active relay runtime + worker CLI

`macos-input-relay-worker` runs the active mode. It is a separate binary so
the probe CLI stays read-only/visible by default. The single-binary app also
exposes the same worker CLI in-process as
`Goldendive.app/Contents/MacOS/Goldendive --relay-worker ...` (same bundle/TCC
identity, dispatched before AppKit initializes).

### Active pipeline

- **5 consuming taps** (`gd_active_taps*.c`): HID head, Session head/tail,
  Annotated head/tail (`kCGEventTapOptionDefault`, head/tail placement).
  Annotated taps exclude SystemDefined on macOS 14+. All five must be created
  or all are released (`5-tap or rollback`); incomplete sets retry every 1s;
  health checks run at 5s (ready) / 1s (not ready).
- **Own listen-only registry**: current-process listen-only taps are registered
  and ignored by foreign-tap ordering (`gd_own_tap_registry`), so voice/pointer/
  probe monitors never trigger reseat. Newer foreign taps trigger a reseat
  limited by `100ms` minimum gap, 8 per 2s, then 2s backoff.
- **Generation barrier**: rebuild/suspend bumps the engine generation; any
  in-flight callback from a retired slot returns the event untouched.
- **Prerequisite gate**: consuming taps are suspended (released) unless
  Screen Recording + Accessibility + VHID bridge ready are all present; a
  missing prerequisite is fail-open (`backend_offline` / `tap.not_listening`
  degraded counts) and retried every 1s.
- **Event flow**: tap callback -> `gd_event_from_cg` (integer fields/keycode/
  coords only; no Unicode reads) -> runtime resolves sender identity (PID +
  start time + SecCode) and IME cache -> `gd_active_process` classifies with
  the existing whitelist/shape/IME/SystemDefined/offline rules -> relay
  decisions enqueue into the 256-slot queue and flush VHID reports through
  `gd_vhid_client` (AUTH first, STATUS heartbeat, KEYBOARD/POINTING/RESET);
  passthrough decisions write back normalized fields or leave the event
  untouched.
- **Relay output**: 6KRO + explicit/effective modifiers; mouse buttons/scroll
  (14ms wheel budget with deferred coalescing); relative cursor convergence
  (28→2→1px, 40 steps, 8ms pacing, warp fallback); f42 tunnel token stamped at
  HID/Session and stripped at the exit tap; `f101` lock bit cleared; `hold_ms`
  lease (0–5000ms, renewal capped at start+5s) coordinated with 1.5s mouse /
  3s keyboard watchdogs. Overflow/takeover/offline-with-held-state/force-lock/
  exit emit `RESET_ALL` (epoch barrier), and bridge failures fail open with a
  deferred recovery reset.
- **Force-lock**: physical mouse button/Esc takeover, owner `disarm`, SafetyGate
  or control hooks lock relay while native passthrough remains intact; release
  and transient timeout also require a reset acknowledgement.
- **Same-window + dev learning**: PostToPid mouse relay requires target PID ==
  foreground PID and window evidence matching the foreground window from
  `CGWindowListCopyWindowInfo`; VHID registry IDs come from IOKit and physical
  hardware IDs are learned from physical events (bounded candidate history).
- **SafetyGate hook**: policy interface evaluated before every relay. Runtime
  queries `IsSecureEventInputEnabled`, session lock/console state and AX focused
  element role/subrole metadata only (never AXValue/text). Unavailable metadata
  fails closed. Live OS SafetyGate input is always unconfirmed
  (`action_confirmed=0`); only an explicit control-plane `confirm` overlays
  confirmation onto the next whitelisted relay candidate. Password, secure
  field, secure event input, screen lock and unavailable-gate denials always
  precede and cannot be overridden by high-risk/confirm. `--no-safety`
  disables the policy only for explicit owner diagnostics.
- **High-risk confirmation control plane**: `--require-confirmation` (default
  off) makes every whitelisted relay candidate require confirmation and deny
  with `deny_unconfirmed` until confirmed; `--high-risk` (default off) marks
  every whitelisted relay candidate high-risk and denies with
  `deny_high_risk` until confirmed. Both can be toggled live via control
  commands `require-confirmation on|off` and `high-risk on|off` (alias
  `set-risk on|off`). `confirm` arms a one-shot confirmation with a 3000ms TTL:
  the next whitelisted relay candidate checked by SafetyGate receives
  `action_confirmed=1` and consumes the confirmation; an unused confirmation
  expires without allowing anything. `disarm` and `reset` (and `quit`) clear
  any pending confirmation; `disarm` also force-locks relay. High-risk/confirm
  only affect whitelisted relay candidates; physical/non-whitelisted
  passthrough and other non-relay decisions are unchanged. Missing/unavailable
  gate input always denies `deny_gate_unavailable` and never consumes or
  fabricates confirmation.
  - Status JSON exposes `engine.safety.require_confirmation`,
    `engine.safety.high_risk`, `engine.safety.confirmation_pending`,
    `engine.safety.confirmation_remaining_ms` and `last`.
  - Simulation semantics: `--simulate-safety` defaults `available=1,confirmed=1`
    for backwards compatibility; pass `confirmed=0` with `--require-confirmation`
    to simulate a deny. `--high-risk` in dry-run defaults to unconfirmed unless
    the safety spec explicitly contains `confirmed=`.
- **Control/counters/audit**: default control socket
  `$TMPDIR/goldendive-input-relay-<uid>.sock` (override
  `GOLDENDIVE_INPUT_RELAY_SOCK` or `--control-socket`), mode 0600, same-UID
  peer check, single instance, bounded newline JSON commands
  `status|disarm|resume|reset|quit|high-risk on|off|require-confirmation on|off|confirm`.
  Audit JSONL defaults in live mode to
  `$TMPDIR/goldendive-input-relay-<uid>.jsonl` (0600, bounded 1MiB, no key
  characters/token/text/password). `--audit PATH --audit-max-bytes N` overrides.
  Live `--run` fails closed (`audit_open_failed`) when the audit file cannot be
  opened/validated as 0600 owner-only (unless explicit `--no-audit`).
  `--no-taps` runs the live control/audit loop without creating event taps for
  diagnostics/tests only; it never arms input.

### Commands

```sh
W=./.build/macos-input-relay-worker

$W --status --json [--manifest PATH] [--allow-same-uid]   # preflight, compat, bridge STATUS, safety/audit/control
$W --run --once --dry-run --json ...                     # safe dry-plan / simulated events, no taps/bridge/OS input
$W --run --once --mock-bridge --json ...                 # same with mock bridge kind

# Simulated whitelisted keyboard/mouse through dry-run (no OS input):
$W --run --once --dry-run --json \
  --whitelist 'pid=4242,start_sec=1,start_usec=2,id=com.example.sender' \
  --cursor-x 0 --cursor-y 0 \
  --simulate 'type=keydown,tap=3,f41=4242,keycode=0x00,sender_pid=4242,sender_start_sec=1,sender_start_usec=2,sender_id=com.example.sender' \
  --simulate 'type=keyup,tap=3,f41=4242,keycode=0x00,sender_pid=4242,sender_start_sec=1,sender_start_usec=2,sender_id=com.example.sender'

# Real active worker (owner run; consumes events only when SR+AX+VHID ready):
$W --run --json --duration-ms 30000 \
  --audit /tmp/gd-relay-audit.jsonl --control-socket /tmp/gd-relay.sock
```

`--simulate` event keys: `type` (`keydown/keyup/flags/mousemove/leftdown/.../
scroll/sysdef`), `tap`, `gen`, `keycode`, `f40/f41/f42/f45/f51/f87/f91/f92/
f101`, `flags`, `x/y`, `scroll_dy/scroll_dx`, `hold_ms`, `ime`, `unicode`,
`ts_usec`, plus optional `sender_pid/sender_start_sec/sender_start_usec/
sender_id/sender_team/sender_flags` (identity is still matched against the
whitelist; missing/mismatched sender is rejected). `--whitelist-self` (default
on; disable with `--no-whitelist-self`) queries the current process identity
via `gd_sender_identity_query(getpid(), ...)` (PID + start time + SecCode
identifier/Team ID/flags) and adds it to the whitelist for self-relay/T1.
`--simulate-safety` accepts
`available,secure_input,password,secure_field,locked,high_risk,confirmed`.
Other flags: `--foreground-pid`, `--front-most-window`, `--cursor-x/y`,
`--converge-sync`/`--async-cursor`, `--no-warp`, `--warp-threshold`,
`--generation`, `--audit-max-bytes`, `--allow-simulate-inject`,
`--require-confirmation`, `--high-risk`, `--no-taps`, `--no-safety`,
`--no-audit`, `--no-control`.

Live control socket commands (one JSON line per request, replies are one line):

```sh
# status/disarm/resume/reset/quit plus:
{"cmd":"high-risk on"}             # deny whitelisted relay until confirm
{"cmd":"high-risk off"}
{"cmd":"set-risk on"}              # alias for high-risk on
{"cmd":"require-confirmation on"}  # require confirmation for every relay
{"cmd":"require-confirmation off"}
{"cmd":"confirm"}                  # one-shot, 3s TTL, cleared by disarm/reset
```

Inside the single-binary app, pass the same options after `--relay-worker`:

```sh
/Applications/Goldendive.app/Contents/MacOS/Goldendive --relay-worker --status --json
/Applications/Goldendive.app/Contents/MacOS/Goldendive --relay-worker --run --once --dry-run --json ...
/Applications/Goldendive.app/Contents/MacOS/Goldendive --relay-worker --run --json --duration-ms 30000
```

The app passes its own `argv[0]` and the remaining args after `--relay-worker`
to `gd_worker_entry_main()`. `--helper` and normal app launch are unchanged;
`--relay-worker` runs before `NSApplication.shared`/AppKit initialization.

Safety guard: non-dry `--simulate` opens the real bridge and requires
`--allow-simulate-inject`; use it only with a mock socket/manifest. Never run
injection toward real apps while credentials/passwords may be focused. `--run`
without `--dry-run`/`--simulate` requires Input Monitoring + Accessibility +
Screen Recording + VHID bridge ready; if any is missing it does not arm
consuming taps and retries every 1s.

### Wiring into the app

The worker is linked into the single-binary app as a static library:

1. `make -C native/macos-input-relay worker-lib` builds
   `libGoldendiveWorker.a` from the same `WORKER_SRCS` list with
   `-DGD_WORKER_NO_MAIN`; `gd_worker_entry_main()` is exported from
   `include/gd_worker_entry.h` and no second `main` symbol is linked.
2. `scripts/package-local.sh` compiles/links that archive into
   `Goldendive.app/Contents/MacOS/Goldendive` for the host architecture
   (override with `ARCH=...`), preserving ad-hoc signing, Info.plist and the
   no-`Contents/Helpers` check.
3. `native/macos-app-harness/main.swift` imports the header and, when
   `--relay-worker` is present, builds worker argv from its own `argv[0]` plus
   the arguments after `--relay-worker`, calls `gd_worker_entry_main()`, and
   exits with its code before `NSApplication.shared` is touched. Normal launch
   still shows the harness; `--helper` is unchanged.
4. The harness UI includes a read-only "Check relay worker" button that spawns
   this executable with `--relay-worker --status --json`; live relay remains
   default-off (nothing auto-arms consuming taps at app launch).

### Harness live-relay UI opt-in, confirmation and disarm hooks

The P0 AppKit harness now exposes an explicit live-relay opt-in while keeping
default-off behavior:

- **Enable live relay (anti-detect)** checkbox (default off, no auto-arm at
  launch). Turning it on first checks TCC preflight (Input Monitoring,
  Accessibility, Screen Recording, Post Events) and probes the VHID bridge via
  `--relay-worker --status --json`; missing permissions or an unready bridge
  refuses to start with an alert. It then requires an explicit NSAlert
  confirmation explaining that whitelisted goldendive synthetic events may be
  relayed via VHID while physical input stays passthrough, the TCC/bridge
  requirements, and that lock/permission loss disarms and stops the worker.
- Starting spawns the app's own executable via `Process` with
  `--relay-worker --run --json --whitelist-self --audit
  ~/Library/Logs/Goldendive/relay-audit.jsonl --control-socket
  $TMPDIR/goldendive-input-relay-<uid>.sock` (plus `--high-risk` when the
  high-risk checkbox is checked). The log directory is created/validated 0700
  and the audit file 0600; the socket is per-user under `$TMPDIR` (or
  `~/Library/Application Support/Goldendive/relay-<uid>.sock` fallback when the
  TMPDIR path is too long for `sockaddr_un`), never a fixed `/tmp` path.
- Live status shows running/stopped/blocked, worker PID, control-socket status
  summary (mode/detail/bridge/taps/force-lock/safety/counters/permissions) and
  errors from unexpected worker exit or status queries. Stop unchecks the box,
  sends `disarm` then `quit` to the control socket, waits briefly, then
  terminates/SIGKILLs if needed. `applicationWillTerminate` performs a bounded
  synchronous disarm/quit/terminate shutdown.
- **Require confirmation for high-risk relay** checkbox sends live control
  `high-risk on|off` while running (and passes `--high-risk` at start).
  **Confirm next relay** sends `confirm` (one-shot, 3s TTL). The control
  socket also supports `require-confirmation on|off`.
- **Lock/sleep/TCC revocation hooks**: the harness observes distributed
  `com.apple.screenIsLocked`/`com.apple.screenIsUnlocked`, workspace
  `sessionDidResignActive`, `screensDidSleep`, `willSleep`, and runs a 1s
  periodic check while running/starting (`CGSessionCopyCurrentDictionary`
  lock/console state plus all four TCC preflights). On lock/session resign/
  sleep or loss of any required permission it immediately sends `disarm`,
  stops the worker, updates the UI to `STOPPED (BLOCKED)`, and requires explicit
  re-opt-in. Unlock/wake never auto-resumes; the UI reminds that live relay
  remains off. Worker-side SafetyGate also denies locked-screen/secure-input
  relay and suspends taps when prerequisites disappear; the harness additionally
  owns stop + re-opt-in.
- Shared path/control helpers live in `GoldendiveNativeCore`
  (`RelayPaths.swift`, `RelayControl.swift`) and are covered by
  `swift test --package-path native/macos-helper` (`RelaySupportTests`). The
  harness itself is compiled/smoke-tested by `scripts/package-local.sh`;
  interactive lock/sleep/TCC UI behavior still requires owner live verification.

Still to wire for a shipped live relay UI:

1. App-owned bridge transport ownership (`gd_bridge_sink` heartbeats/off-hot-path
   emission) and formal Tauri UI integration (current opt-in is the P0 AppKit
   harness); keep the worker's `gd_bridge_client` path or replace it with the
   app transport.
2. Owner T1–T8 live checks under the app's TCC identity and UI opt-in before
   changing the default-off live relay policy; the probe and worker never
   modify TCC, drivers, daemons or settings. Verify lock/screen-sleep/TCC
   revocation and per-user log permissions on the target machine.

## Permissions / owner run steps (ZCode context)

| Path / test | Requirement |
|---|---|
| `make test`, `classify`, `matrix` offline | none (bridge STATUS only needs manifest/token readable by user) |
| `taps`, `matrix --execute` (listen taps) | Input Monitoring for the process context (ZCode/terminal); `CGPreflightListenEventAccess` |
| `cgevent.*`, `systemDefined` | Accessibility / Post Events (`CGPreflightPostEventAccess`) |
| `vhid.*` | installed Karabiner v9 + `GoldendiveHIDBridge` (root) + `/Library/Preferences/com.goldendive.app.plist` (see `scripts/README-vhid.md`) |
| `skylight.*`, `slps.record` | live WindowServer session + private symbols; best-effort via dlsym |
| `worker --status` / `--dry-run` / `--simulate` (mock) | none beyond readable manifest/token for status; never creates consuming taps or OS input |
| `worker --run` (active 5-tap) | Screen Recording (`CGPreflightScreenCaptureAccess`) + Accessibility (`CGPreflightPostEventAccess`) + Input Monitoring (`CGPreflightListenEventAccess`) + VHID bridge ready + AX metadata access for the SafetyGate (`AXIsProcessTrusted`/focused role metadata); if unavailable, taps are not armed / relay fails closed. Harness Start additionally requires Post Events preflight and bridge ready, and stops on lock/Loss of any of the four TCC permissions. |
| `worker --run --no-taps` | control/audit-loop diagnostics only; never creates taps; still requires bridge/audit; used by live/mock control tests |
| `harness live-relay UI` | TCC permissions are reported for the harness app's bundle identity (`Goldendive.app`); ad-hoc rebuild may require re-granting. Start alert + preflight check runs before spawning; stop/lock hooks send disarm/quit. |
| `worker --run --once --simulate --allow-simulate-inject` | explicit test-only guard; only with a mock bridge socket/manifest (never a real app/foreground credentials) |

Recommended owner/ZCode sequence:

```sh
cd <goldendive checkout>/native/macos-input-relay
make test
./.build/macos-input-relay-worker --status --json       # preflight + bridge STATUS
./.build/macos-input-relay-worker --run --once --dry-run --json \
  --whitelist 'pid=4242,start_sec=1,start_usec=2,id=com.example.sender' \
  --simulate 'type=keydown,tap=3,f41=4242,keycode=0x00,sender_pid=4242,sender_start_sec=1,sender_start_usec=2,sender_id=com.example.sender'
./.build/macos-input-probe status --json
./.build/macos-input-probe matrix --json
./.build/macos-input-probe taps --json --duration-ms 2000
# limited live (spawns a disposable target; no global events unless flags added):
./.build/macos-input-probe matrix --json --execute --spawn-target
# only on a disposable desktop, with owner consent:
./.build/macos-input-probe matrix --json --execute --spawn-target --activate-target --allow-global
./.build/macos-input-probe matrix --json --execute --spawn-target --allow-skylight
# active worker (owner consent; consumes input only after SR+AX+VHID ready):
./.build/macos-input-relay-worker --run --json --duration-ms 30000 \
  --audit /tmp/gd-relay-audit.jsonl
```

Never run `inject`/`--simulate` (non-dry) toward real apps while credentials/
passwords may be focused; VHID keyboard reports go to the current foreground
app. T8 (disable mode, revoke TCC, uninstall/reinstall, preserve standalone
Karabiner) is owner-manual and is reported as `manual_required`; this module
never modifies TCC, drivers, daemons or system settings.

## T1–T8 matrix rows

- **T1** `T1` self-process HID foreground → `relay` offline; execute requires
  `--allow-global` + target.
- **T2** `T2.fg_keyboard`, `T2.bg_keyboard` (passthrough), `T2.bg_mouse`
  (passthrough), `T2.fg_mouse` (relay only same-window confirmed),
  `T2.fg_mouse_unconfirmed` (passthrough).
- **T3** `T3.skylight_keyboard/mouse/scroll/slps` → shape classification offline;
  live visibility requires `--allow-skylight` + target.
- **T4** `T4.ime` bypass + `T4.ime_cache` PID/start cache; live IME injection
  explicitly skipped (would need an IME sender process).
- **T5** `T5.hid/session/annotated/postpid` SystemDefined defer/normalize/pass.
- **T6** non-whitelisted, pre-spoofed, fake `f40/f51/f91/f92`, same-window
  exception, f42 tunnel exit, self SecCode whitelist + PID-reuse/Team-ID policy.
- **T7** physical Esc/mouse takeover, offline fail-open, 1.5s/3s watchdogs,
  hold_ms lease (max 5000ms), renewal cap, failsafe helpers.
- **T8** offline fail-open, incomplete-tap 1s retry, five-tap health/rebuild,
  and `manual_required` disabled/revoked/uninstall drill.

## Explicitly unimplemented from upstream (honest scope)

The active 5-tap consume/relay engine, worker CLI, cursor convergence, device-ID
learning, same-window detection, force-lock, control/counters/audit and
SafetyGate policy hook are now implemented in this module and covered by
pure/mocked tests. Remaining gaps:

- **Partially wired into the app**: the single-binary app embeds the worker as
  `Goldendive --relay-worker ...` (in-process, before AppKit) and the P0 AppKit
  harness now has default-off live-relay opt-in, NSAlert confirmation, high-risk
  confirmation control (`high-risk`/`require-confirmation`/`confirm`), lock/
  session-sleep/TCC-loss disarm+stop hooks with explicit re-opt-in, and
  per-user 0700 log/0600 audit paths. Remaining: app-owned bridge transport
  ownership, formal Tauri UI, and owner live T1–T8/lock/TCC verification under
  the app identity; live relay remains default-off.
- **Not ported**: mirror chrome drag handling; full 200Hz physical hot-path
  benchmark (E/P core split, pointer-check median/p95, sleep assertion); TCC
  dual-protection; license/installer flows; pinned-URL Karabiner install and
  uninstall (see vhid scripts); app-side IR/plan integration.
- **Not verified on this machine**: live active 5-tap consume/relay against real
  apps/VHID injection (only mocked bridge + dry-run simulation were executed);
  real IME sender injection; real hardware dev-ID learning and CGWindowList
  same-window behavior against live target windows; macOS 14/15 regression;
  full T1–T8 with `--allow-global`/`--allow-skylight`/VHID and P0–P6 driver/TCC
  drills. The active worker's SafetyGate needs AX focused-metadata access; when
  unavailable it fails closed and refuses relay.
- Upstream `sd_macos_compat` SLS window-capture option policy is ported as pure
  policy; capture/mirror code itself is out of this module.
- `sd_cursor_step.h` upstream numbers (`28→2/40 步/8ms`) are implemented as
  documented constants in `gd_cursor.h`; exact parity against upstream live
  pointer behavior needs the owner 200Hz/click-error check.

## Documentation updates needed (not edited here)

- `docs/audit/phase0.md` / `docs/audit/progress.md` / `docs/audit/user-actions.md`:
  record item 3 harness live-relay UI opt-in, high-risk/confirm control
  semantics, lock/TCC disarm hooks, per-user log/audit permissions, test
  results, and remaining owner live verification (do not edit per path
  ownership).
- `docs/acceptance.md` §2.3/§2.9: map SKY-01/02/03/05/06/07/09/23/26 and
  anti-detect E2E/security rows to the new engine/worker/harness tests and note
  owner-manual live T1–T8/P5/P6 plus lock-screen/TCC-revocation UI drill.
- `docs/scope.md` C-08: reference `native/macos-input-relay` as the active-relay
  home (5-tap engine, SafetyGate policy hook, control/audit, high-risk/confirm
  control plane) and the harness opt-in/disarm policy.
- `docs/feature-inventory.md` SKY-23: update status/evidence for harness
  opt-in, high-risk confirmation, lock/TCC hooks (default-off preserved).
- `NOTICE.md` / provenance ledger: add native module provenance entry if desired
  (headers already carry `Source`/MIT references).

## Limited local evidence (2026-12-25, arm64 macOS 26.5)

Non-destructive runs only; no global CGEventPost, no VHID key/pointer reports, no
TCC/driver/system changes. A disposable probe target window was spawned.

- `status --json`: `listen_access=true`, `post_access=true`,
  `skylight="available(post=1 auth=1 slps=1)"`, `sls_capture_opts=5`,
  `sysdef_excluded_from_annotated=1`; installed bridge manifest/endpoint/token
  opened, AUTH succeeded, `connected=kbd_ready=pointing_ready=true`
  (`driver_activated=driver_connected=true`).
- `matrix --json` (offline): 39 rows, 0 failures; `T6.whitelist_self=pass`
  (ad-hoc signed probe, no Team ID), `T8.disabled_revoked_uninstall=manual_required`.
- `matrix --json --execute --spawn-target`: listen-only taps created for
  HID/Session/Annotated (`listen_created_mask=7`); background `postToPid`
  keyboard (`count=2`) and mouse (`count=1`) observed on the Annotated tap;
  `postToPid` SystemDefined observed on Annotated; foreground rows skipped
  because target was not frontmost; T1/T3/T5-global skipped (flags not granted).
- `matrix --json --execute --spawn-target --allow-skylight`: SkyLight
  keyboard (`count=2`), mouse (`count=1`) and scroll (`count=1`) observed on the
  Annotated tap; `SLPSPostEventRecordTo` delivered but not observed by CGEvent
  taps → `degraded.slps` (`slps.invisible`), matching expectation.
- Not run: IME sender injection, `--allow-global` / `--activate-target`,
  VHID key/pointing injection toward a real app, P4–P6/T8 owner drills, macOS
  14/15 regression.
- Active relay runtime tests (2026-12-25, non-destructive): `test_active_policy`
  (cursor 28→2→1px/8ms/40-step warp, force-lock, same-window policy, dev-ID
  learning, SafetyGate fail-closed, audit 0600/bounded/no key-or-token, control
  0600/peer-uid/single-instance/symlink reject), `test_active_engine` (mocked
  bridge sink: keyboard/6KRO, sender/shape/IME/SystemDefined/generation
  rejection, queue overflow reset barrier, f42 stamp/keep/strip/expiry/f101,
  lease/watchdog 1.5s/3s/5s cap, takeover+force-lock, SafetyGate denial, cursor
  convergence/warp, same-window fallback, offline/reset/recovery, 14ms scroll
  budget), `test_worker_cli.py` (status JSON, dry-run/mock, sender/shape
  rejection, cursor/same-window/safety, audit file mode, mock bridge
  AUTH/STATUS/KEYBOARD/POINTING/RESET + wrong-token fail-closed). `make test`
  passed; no real taps or VHID reports were sent toward user apps.
