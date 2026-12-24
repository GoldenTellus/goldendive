# GoldendiveNative — macOS helper scaffold

Phase 0 skeleton for the goldendive native macOS helper (scope C-01, OS-06).
It is **protocol-first and honest**: it implements the JSONL stdin/stdout
envelope, request authentication, health/preflight reporting, reset, and
shutdown. Native OS authority (AX trees, screen capture, input injection,
hashing) is **not implemented yet** and returns a structured `unimplemented`
error instead of pretending success.

- Target: macOS 14+ Apple Silicon (arm64), Swift 6.3 / Xcode.
- Dependencies: Foundation, ApplicationServices, CoreGraphics only (no
  third-party packages, no private APIs, no network).
- Executable: `GoldendiveNative`.

## Status / operations

| Op | Status | Behavior |
|---|---|---|
| `ping` | Implemented | `ok:true` with `pong`, `pid`, `version`, permission preflights, `auth_required`. |
| `health` | Implemented | `ok:true` with `pid`, `version`, `accessibility`, `screenRecording`, `auth_required`. |
| `reset` | Implemented | Clears transient in-memory counters; returns `reset:true`, `reset_count`, `cleared_requests`, `cleared_auth_failures`. Optional `app` accepts a string or null (no per-app state exists yet). |
| `shutdown`, `bye` | Implemented | Replies `{"ok":true,"shutdown":true,"pid":N}` then exits 0. |
| `ax`, `frame`, `act`, `query`, `hash` | Not implemented | `ok:false`, `code:"unimplemented"`, `error:"unimplemented: op '<op>' ..."`. |
| Other C-01 ops (`pid`, `quit`, `windows`, `window`, `element`, `click`, `drag`, `scroll`, `type`, `typetarget`, `key`, `screenshot`, `fullscreen`, `region`, `displays`, `display_frame`, `mirror_status`) | Not implemented | Same structured `unimplemented` error. |
| Any other op | Unknown | `ok:false`, `code:"unsupported"`, `error:"unsupported: unknown op '<sanitized>'"`. |

`ping`/`health` permissions come from read-only preflight calls:
`AXIsProcessTrusted()` and `CGPreflightScreenCaptureAccess()`. Neither prompts
the user, and neither grants authority for any action. Reported values reflect
the TCC responsible process (when launched from Terminal they belong to the
terminal, not a signed app bundle).

`reset` only clears the scaffold's counters because no AX tables, capture
caches, or input state exist yet. Future in-memory state must be cleared there.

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
- Implemented error codes now: `auth_failed`, `invalid_args`, `unimplemented`,
  `unsupported` (plus a `failed` fallback if reply encoding ever fails).

Example exchange (development mode, no token configured):

```json
{"id":1,"op":"health"}
{"id":1,"ok":true,"pid":12345,"version":"0.1.0","accessibility":false,"screenRecording":false,"auth_required":false}
{"id":2,"op":"ax","app":"Safari"}
{"id":2,"ok":false,"code":"unimplemented","error":"unimplemented: op 'ax' is not implemented in the native helper skeleton"}
{"id":3,"op":"shutdown"}
{"id":3,"ok":true,"shutdown":true,"pid":12345}
```

## Authentication

- Token source: environment variable **`GOLDENDIVE_HELPER_TOKEN`** only. It is
  never accepted from argv/CLI flags and is never logged or included in
  replies. (The helper does not parse `--token` or any token option.)
- Token present and non-empty: **every request** (including `ping`, `health`,
  `reset`, `shutdown`, `bye`, and unimplemented/unknown ops) must include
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
  private APIs are called. `health` performs read-only permission preflights.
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
make test           # swift test (37 unit tests)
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
- `Sources/GoldendiveNative/main.swift` — wiring, stdio loop, shutdown/EOF.
- `Tests/GoldendiveNativeTests/` — XCTest unit tests (framing, parsing, auth,
  replies, session dispatch, unimplemented ops).
- `scripts/smoke.py` — spawns the binary and asserts JSONL behavior end-to-end.

## Not in this scaffold / next steps

- AF_UNIX listener with 0600 socket/0700 directory, same-UID check, flock,
  concurrent request ids, stale-helper restart, and control socket.
- Real ops (`ax`/`frame`/`act`/`query`/`hash` and the rest of C-01/C-02/C-03),
  plus double-layer safety (high-risk app denylist, secure-field refusal).
- Signed app bundle packaging and real-device TCC/driver validation (owner-gated).
