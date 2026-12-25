# Virtual HID build / install / status scripts

Ported and adapted from **Skypro v0.0.6** (`155208f`), MIT License,
`Copyright (c) 2026 tu95` (`LICENSES/Skypro-MIT.txt`):
`scripts/install_vhid.sh`, `scripts/uninstall_vhid.sh`, and the bridge build
stanza in `build.sh`. Upstream was read only and not modified. Modifications:
goldendive names/paths/manifest, split libs, package cache, `--once` status
helper, per-install bridge auth token + audit, and stricter handling that never
touches Skypro/SkyDriver artifacts.

All system-modifying scripts require `sudo` and are **not** run by builds/tests.
This repository task never installed the driver or started LaunchDaemons.

## Scripts

| File | Purpose |
|---|---|
| `scripts/build_vhid.sh` | Compile `GoldendiveHIDBridge` (arm64 macOS 14+) and ad-hoc sign. Stages into `dist/local/Goldendive.app/Contents/MacOS/` when the app exists, otherwise `dist/local/GoldendiveHIDBridge`. No Tauri/Rust required. |
| `scripts/install_vhid.sh` | Root installer: verify/stage Karabiner v9 package, activate extension (unless `--skip-activate`), install UUID-randomized Karabiner + bridge LaunchDaemons, generate per-install 0600 bridge auth token, write manifest (`SDInstallTokenFile` included). |
| `scripts/uninstall_vhid.sh` | Root uninstaller: stop/remove only goldendive UUID artifacts; deactivate/remove/forget Karabiner only when goldendive installed it; clean per-user residue with dropped privileges. |
| `scripts/vhid_status.sh` | Non-root, read-only readiness check (manifest, LaunchDaemons, processes, endpoint/socket, extension list, logs). Never runs sudo or modifies anything. |
| `scripts/lib/vhid_common.sh` | Pinned constants, manifest reader, atomic root plist writer, UUID/path validators, bridge candidate lookup. |
| `scripts/lib/vhid_pkg.sh` | Local/cached/downloaded Karabiner package staging + SHA-256/signer verification + root-only cache. |
| `scripts/lib/vhid_cleanup.sh` | Removes only a previous goldendive UUID install. |
| `scripts/lib/vhid_launchd.sh` | LaunchDaemon and manifest plist writers. |
| `scripts/lib/vhid_uninstall_lib.sh` | Per-user `com.goldendive.app` log/preference cleanup via `sudo -H -u`. |
| `scripts/tests/test_vhid.py` | Static + CLI safety tests (bash -n, pinned constants, brand check, validators, candidate lookup). |
| `scripts/tests/test_vhid_bridge.py` | Compile + non-root protocol smoke (args, `--once`, 0600 socket/endpoint, 76/32 IPC). |

## Build before installing

```sh
./scripts/package-local.sh      # optional: creates dist/local/Goldendive.app + helper + relay worker
./scripts/build_vhid.sh         # compiles bridge; stages into app if present; ad-hoc signs
```

If the app is not built yet, `build_vhid.sh` writes only
`dist/local/GoldendiveHIDBridge`. `install_vhid.sh` also accepts a bridge at
`/Applications/Goldendive.app/Contents/MacOS/GoldendiveHIDBridge`,
`$DIR/../GoldendiveHIDBridge`, or `$DIR/GoldendiveHIDBridge`. If none is found it
exits with a clear "build it first" error.

Ad-hoc signing means macOS TCC may need re-granting/revalidation after rebuilds;
the bridge/driver themselves hold no TCC.

## Owner steps (manual, on a real desktop)

1. **Build** per above. Review `scripts/vhid_status.sh` before installing.
2. **Install driver + daemons** (admin):
   ```sh
   sudo ./scripts/install_vhid.sh
   ```
   - The package is resolved from: explicit local `.pkg` argument → `scripts/`
     dir → `../Resources` → repo root → `/Library/Caches/com.goldendive.app/` →
     download from the pinned URL.
   - It is copied into a root-only 0700 stage (0600), SHA-256-verified against
     `854caad5ccd5bbcd06614bb7421b2202f328816cc3a14cb0a7fbb80c680fcc24`, and
     signed-identity checked with `pkgutil --check-signature` for Developer ID
     Installer team `G43BCU2T37` before touching any previous install.
   - Useful flags: `--skip-activate` (activate later from GUI), `--reinstall-driver`,
     or pass a local `Karabiner-DriverKit-VirtualHIDDevice-9.0.0.pkg` path.
   - Every root path outside the app is UUID-randomized (support dir, bridge
     binary, endpoint, logs, LaunchDaemon labels/plists); the 8-key manifest is
     `/Library/Preferences/com.goldendive.app.plist`.
3. **Approve the driver extension** (admin, System Settings):
   System Settings → General → Login Items & Extensions → Driver Extensions →
   enable **Karabiner** / approve the extension as prompted by macOS.
4. **Grant TCC permissions** to the goldendive main app (not the bridge/driver):
   Screen Recording (restart to apply), Accessibility, Input Monitoring,
   Microphone. Confirm the TCC list shows goldendive, not Skypro/Tester.
5. **Verify readiness without sudo**:
   ```sh
   ./scripts/vhid_status.sh
   ```
   Expect `RESULT: READY` once the bridge process, valid 0600 endpoint/socket,
   and Karabiner daemon are present. For driver-level detail (root-only logs):
   ```sh
   sudo tail -n 80 "<log_dir from vhid_status.sh>"/*.log
   ```
   Look for `karabiner: driver_activated=1`, `driver_connected=1`,
   `virtual_hid_keyboard_ready=1`, `virtual_hid_pointing_ready=1`. If the
   extension is not approved yet, the log repeats `waiting for Karabiner daemon`.
6. **Run Spike 1/6 matrix** per `docs/audit/phase0.md` §1:
   P1–P6 (install, extension approval, TCC, `tccutil reset` recovery, physical
   baseline, uninstall/reinstall drills incl. `--driver-only` and preserving a
   standalone Karabiner install) and T1–T8 injection visibility/fail-safe tests.
   These are owner-executed; the scripts do not claim them done.

## Uninstall

```sh
sudo ./scripts/uninstall_vhid.sh [--skip-deactivate] [--driver-only]
```

- Removes only manifest-recorded goldendive UUID LaunchDaemons/support/logs/
  endpoint/socket and stops only `GoldendiveHIDBridge`.
- Deactivates/removes Karabiner files and runs `pkgutil --forget` **only** when
  `SDInstallKarabinerPkgInstalled=true` was recorded by goldendive. A standalone
  Karabiner install and receipt are left untouched.
- `--driver-only` keeps per-user app logs/prefs (in-app uninstall semantics).
- Never removes Skypro/SkyDriver paths, plists, or processes.

## Security model

- Pinned Karabiner v9 SHA-256 + Developer ID Installer team check; HTTPS-only
  download (`--proto =https --proto-redir =https`); root-only 0700/0600 staging
  and cache; verify before `installer` or cleanup.
- Bridge request-level auth: installer generates a fresh 64-hex token into a 0600 file owned by the console GUI uid (or root when no console user); the bridge refuses to start without `--auth-token-file` and rejects any connection that does not send `SD_BRIDGE_OP_AUTH` first; auth failures and every op are audit-logged.
- UUID paths validated against strict regexes before any `rm`/`unlink`;
  symlinked paths/files rejected; root plists written atomically via `mktemp` +
  `chown root:wheel` + `chmod 644` + `mv`, refusing symlink destinations.
- Bridge socket/endpoint `0600` owned by console UID via `--allow-uid`; bridge
  enforces `getpeereid()`; endpoint content is strictly validated before stale
  socket unlink; logs `O_NOFOLLOW` 0600.
- Per-user cleanup drops privileges (`sudo -H -u`) and checks symlinks before
  removing `~/Library/Logs/<uuid>` or `com.goldendive.app` preferences.
- The shared Karabiner daemon is never killed by name; an existing standalone
  `org.pqrs.service.daemon.Karabiner-VirtualHIDDevice-Daemon` is reused.

## Tests (non-root)

```sh
bash -n scripts/install_vhid.sh scripts/uninstall_vhid.sh scripts/build_vhid.sh scripts/vhid_status.sh scripts/lib/*.sh
python3 scripts/tests/test_vhid.py
python3 scripts/tests/test_vhid_bridge.py
```

## Deviations / gaps

- Manifest keys remain `SDInstall*` (scope C-08 names
  `SDInstallKarabinerPkgInstalled=true`), while the manifest file itself is
  goldendive-specific: `/Library/Preferences/com.goldendive.app.plist`.
- Per-user app residue uses `com.goldendive.app` preference `GDLogDirUUID`;
  the future app must use that key for uninstall cleanup to find its logs.
- App-side Rust client (`crates/gd-macos-client/src/vh_bridge.rs`) is delivered;
  event taps/queue/f42 tunnel/desktop wiring and real-driver T1–T8 remain.
- Manifest keys remain `SDInstall*` for compatibility with upstream scripts;
  token file is recorded as `SDInstallTokenFile`.
- Real driver/extension/TCC/T1–T8 execution remains owner-manual.
