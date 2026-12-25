# macos-input-relay — P0 Spike 1 tap core + T1–T8 visibility probe

Production-oriented core of Skypro's event-tap / VHID relay pipeline with
goldendive security boundaries (`docs/scope.md` C-03/C-08), plus the
`macos-input-probe` executable for the T1–T8 visibility matrix.

Target: **macOS 14+ Apple Silicon (arm64)**, no third-party dependencies.

## Provenance

Ported/adapted from **Skypro v0.0.6** (`155208f`), MIT License,
`Copyright (c) 2026 tu95` (see `LICENSES/Skypro-MIT.txt`):

| Upstream | Goldendive |
|---|---|
| `src/app/sd_event_tap.m` (1445 lines) | `src/gd_shape.c`, `src/gd_input_filter.c`, `src/gd_tap_order.c`, `src/gd_f42_tunnel.c`, `src/gd_event_tap.c` |
| `src/app/sd_hid_relay.m` (766 lines) | `src/gd_relay_queue.c`, `src/gd_f42_tunnel.c`, `src/gd_lease.c` |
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
- **degraded.visibility**: structured reasons/counts for visibility fallbacks
  (`postToPid.*`, `skylight.*`, `slps`, `systemDefined`, `ime`,
  `backend_offline`, `tap.not_listening`).

## Layout

- `include/` — pure headers: `gd_event.h`, `gd_input_filter.h`, `gd_tap_order.h`,
  `gd_relay_queue.h`, `gd_f42_tunnel.h`, `gd_lease.h`, `gd_ime_cache.h`,
  `gd_degraded.h`, `gd_compat.h`, `gd_hid_keymap.h`, runtime/probe headers.
- `src/` — pure core (`gd_*.c`), runtime (`gd_sender_identity.c`,
  `gd_vhid_client.c`, `gd_vhid_paths.c`, `gd_event_tap.c`, `gd_skylight.c`,
  `gd_inject*.c`), probe CLI (`probe_*.c`, `probe_target.m`).
- `tests/` — C unit tests (5 binaries), CLI/matrix smoke test and mock-bridge
  socket test.
- `Makefile` — clang build for arm64 macOS 14+, `unit-test`, `test`.

## Build and test

```sh
cd native/macos-input-relay
make test          # builds probe + all tests; runs C unit tests, CLI matrix, mock bridge IPC
make unit-test     # pure C logic only (no TCC, no sockets, no driver)
make build         # .build/macos-input-probe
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

## Permissions / owner run steps (ZCode context)

| Path / test | Requirement |
|---|---|
| `make test`, `classify`, `matrix` offline | none (bridge STATUS only needs manifest/token readable by user) |
| `taps`, `matrix --execute` (listen taps) | Input Monitoring for the process context (ZCode/terminal); `CGPreflightListenEventAccess` |
| `cgevent.*`, `systemDefined` | Accessibility / Post Events (`CGPreflightPostEventAccess`) |
| `vhid.*` | installed Karabiner v9 + `GoldendiveHIDBridge` (root) + `/Library/Preferences/com.goldendive.app.plist` (see `scripts/README-vhid.md`) |
| `skylight.*`, `slps.record` | live WindowServer session + private symbols; best-effort via dlsym |
| full active relay (not yet wired) | Screen Recording + Accessibility + Input Monitoring on signed goldendive app; driver extension |

Recommended owner/ZCode sequence:

```sh
cd <goldendive checkout>/native/macos-input-relay
make test
./.build/macos-input-probe status --json
./.build/macos-input-probe matrix --json
./.build/macos-input-probe taps --json --duration-ms 2000
# limited live (spawns a disposable target; no global events unless flags added):
./.build/macos-input-probe matrix --json --execute --spawn-target
# only on a disposable desktop, with owner consent:
./.build/macos-input-probe matrix --json --execute --spawn-target --activate-target --allow-global
./.build/macos-input-probe matrix --json --execute --spawn-target --allow-skylight
```

Never run `inject` toward real apps while credentials/passwords may be focused;
VHID keyboard reports go to the current foreground app. T8 (disable mode, revoke
TCC, uninstall/reinstall, preserve standalone Karabiner) is owner-manual and is
reported as `manual_required`; this module never modifies TCC, drivers, daemons
or system settings.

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

The full upstream 5-tap **active** relay engine and 766-line relay worker are not
wired into the goldendive app yet. Ported as production-ready pure logic +
listen-only runtime:

- **Not ported**: active 5-tap create/consume/relay callbacks in an app process
  (HID/Session/Annotated head + Session/Annotated tail with live Mach port
  cohorts); relay worker thread emitting bridge reports; closed-loop cursor
  convergence, warp fallback and 1px micro-step (`sd_cursor_step.h`); hardware
  dev-ID learning and `sdVHIDMatches*DevID` live writes; mirror chrome drag
  handling; 200Hz physical mouse hot path; force-lock state machine; control
  socket/counters/audit log wiring; TCC dual-protection; license/installer
  flows; active SafetyGate password/secure-field/high-risk/lock-screen refusal
  integration (must be called by the Rust/app integrator before relay); real
  same-window detection for PostToPid mouse (probe currently requires explicit
  confirmation); pinned-URL Karabiner install and uninstall (see vhid scripts).
- **Not verified on this machine**: real IME sender injection, macOS 14/15/26
  matrix, full T1–T8 with `--allow-global`/`--allow-skylight`/VHID, P0–P6 driver/
  TCC drills. Only non-destructive offline tests + a limited live run
  (`matrix --execute --spawn-target`) were executed.
- Upstream `sd_macos_compat` SLS window-capture option policy is ported as pure
  policy; capture/mirror code itself is out of this module.

## Documentation updates needed (not edited here)

- `docs/audit/phase0.md` / `docs/audit/progress.md` / `docs/audit/user-actions.md`:
  record tap core module + probe commands/results and remaining active-relay gap.
- `docs/acceptance.md` §2.3/§2.9: map T1–T8 rows to this probe and note owner-manual
  T8/P5/P6.
- `docs/scope.md` C-08: optionally reference `native/macos-input-relay` as the
  tap-core/probe home and note sender whitelist identity source.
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
