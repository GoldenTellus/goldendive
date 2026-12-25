# GoldendiveHIDBridge

Root helper daemon bridging the goldendive app to
[Karabiner-DriverKit-VirtualHIDDevice v9.0.0](https://github.com/pqrs-org/Karabiner-DriverKit-VirtualHIDDevice)
(scope C-08, P0/Spike 1).

`Karabiner-VirtualHIDDevice-Daemon` exposes its Unix socket inside a root-only
directory (`/Library/Application Support/org.pqrs/tmp/rootonly/…`, 0700).
goldendive runs as the logged-in user, so `GoldendiveHIDBridge` runs as a root
`LaunchDaemon`, keeps a persistent session + 5s heartbeat with Karabiner, and
exposes a low-latency local binary socket at a UUID-randomized path recorded in
the per-install endpoint file for the goldendive app.

## Provenance

Ported and adapted from **Skypro v0.0.6** (`155208f`), MIT License,
`Copyright (c) 2026 tu95` (see `LICENSES/Skypro-MIT.txt`):

- `src/bridge/SkyProHIDBridge.c` → split modules under `src/`
- `src/common/sd_vhid_proto.h` → `include/goldendive_vhid_proto.h`

Upstream was read only and not modified. Modifications: goldendive binary/name/
log strings, module split, `--once` non-root smoke mode, strict unknown-option
handling, and the goldendive installer/profile naming. Wire constants and struct
layouts are unchanged.

## Build

Target: **macOS 14+ Apple Silicon (arm64)**, no third-party dependencies.

```sh
./scripts/build_vhid.sh              # compiles + ad-hoc signs; stages into dist/local/Goldendive.app if present
make -C native/vhid-bridge           # compile only to native/vhid-bridge/.build/GoldendiveHIDBridge
```

`scripts/build_vhid.sh` does not require Tauri, Rust, or the Swift helper. If the
app bundle is missing it compiles only `dist/local/GoldendiveHIDBridge`. Run
`scripts/package-local.sh` first, then `scripts/build_vhid.sh`, to stage
`dist/local/Goldendive.app/Contents/MacOS/GoldendiveHIDBridge` (the app is
re-signed ad-hoc afterwards).

## Wire ABI (Karabiner DriverKit v9.0.0)

Kept byte-for-byte compatible with Karabiner v9:

- UDS client protocol version `7` (`uint16_t` little-endian), 5s heartbeat.
- `sizeof(SDKarabinerKbdParams) == 24`, `sizeof(SDKarabinerPointingInput) == 8`,
  `sizeof(SDKarabinerKeyboardInput) == 67` (compile-time `_Static_assert`s).
- Local bridge IPC stays `76`-byte `SDBridgeRequest` / `32`-byte `SDBridgeReply`
  with magic `0x53445648` (`SDVH`, retained for wire compatibility).
- Ops: `STATUS` (1), `POINTING` (2), `KEYBOARD` (3), `RESET` (4).

## Runtime arguments

```text
GoldendiveHIDBridge [--karabiner-sock PATH] [--bridge-sock PATH]
                    [--endpoint-file PATH] [--log PATH] [--allow-uid UID] [--once]
```

- `--allow-uid`: only this uid may connect. Default when root is the owner of
  `/dev/console`; when non-root, the effective uid.
- `--bridge-sock`: explicit socket path (production: `<SUPPORT_DIR>/b.sock`).
  When omitted, a random `/tmp/.<uuidv4>.sock` is generated and stale endpoints
  are cleaned with strict path validation.
- `--endpoint-file`: atomically published endpoint file (0600, owned by the
  allowed uid), readable only by that uid.
- `--log`: log path; when omitted, `/Library/Logs/<uuid>/<uuid>.log` for root or
  `~/Library/Logs/<uuid>/<uuid>.log` for non-root (0700 dir / 0600 file).
- `--once`: non-root smoke mode. Initializes identity/logging, binds the socket,
  publishes the endpoint, prints a single `ok:` line, removes the socket/endpoint,
  and exits 0 without starting the Karabiner thread. Useful for local tests.

## Security

- Socket and endpoint are owner-only `0600`, created with `umask 0077`; mode is
  applied with `lchmod` before transferring ownership with `lchown` to the
  allowed console uid. The production socket lives in the root-owned 0755
  support directory (`b.sock`) so non-root users cannot squat the socket path.
- Every accepted connection is verified with `getpeereid()`; any uid other than
  the allowed uid is logged and closed. A stalled partial frame is evicted
  after 1.5s.
- Request-level auth: each connection must send a 76-byte `SD_BRIDGE_OP_AUTH`
  frame carrying the 32-byte per-install token (loaded from a root/allowed-uid
  owned 0600 non-symlink file via `--auth-token-file`; installer writes 64 hex
  chars and passes it to the LaunchDaemon) before any status/keyboard/pointing/
  reset op. Wrong token, non-zero tail bytes, or unauthenticated ops are
  rejected, logged, and the connection is closed. Token verification is
  constant-time; token contents are never logged.
- Audit log (`audit: auth ok/failed`, `audit: op=... ok=...`, rejected
  unauthenticated/bad-magic requests) is appended to the bridge log.
- Endpoint file content is untrusted: stale-socket cleanup accepts only the
  exact `/tmp/.<uuidv4>.sock` format and refuses symlinks/foreign-owned sockets.
- Log files are opened with `O_NOFOLLOW` and `0600`.
- The bridge never touches Skypro, SkyDriver, or unrelated Karabiner files, and
  never kills the shared Karabiner daemon by name.

### Known gaps (tracked by scope C-08)

- Request-level token auth + audit are implemented on the bridge; the Rust
  app-side client (`crates/gd-macos-client/src/vh_bridge.rs`) discovers paths
  from `SDInstallTokenFile`/`SDInstallEndpointFile`, sends `SD_BRIDGE_OP_AUTH`
  first, and exposes status/pointing/keyboard/reset. Event taps, the 256-slot
  queue, and the f42 tunnel are still not ported.
- The token is readable by the console GUI uid (0600) so the app can use it;
  same-uid processes could read it. This is layered with `getpeereid()` and is
  intended as defense-in-depth until app-side client identity checks land.
- Real-driver verification (P1–P6, T1–T8) requires the owner on a real desktop;
  see `scripts/README-vhid.md`.

## Non-root tests

```sh
python3 scripts/tests/test_vhid_bridge.py   # compiles arm64 bridge, checks args/token fail-closed/--once and authenticated 76/32 IPC in a temp dir
```

No driver installation, LaunchDaemon bootstrapping, or sudo is used by the test.
