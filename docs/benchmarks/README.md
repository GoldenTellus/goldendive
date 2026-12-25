# goldendive Benchmarks & KPI Methodology

Scope: I-03 (benchmarks & regression), I-04 (acceptance KPI), SD-34 (KPI layering), X-09 (benchmark method), X-28 (performance budget). This document defines how measurements are produced and recorded; it never contains fabricated results. Real owner-device results live under [`results/`](results/) and stay `pending_owner_device` until the owner records them.

## 1. Two separate measurement classes

Never mix these in one report or compare them as if they were the same:

| Class | Command | Label in JSON | What it is |
|---|---|---|---|
| Real helper round-trip | `goldendive bench` (default) / `./scripts/bench/run-helper.sh` | `mode: helper`, `simulated: false`, `source: real_helper_roundtrip` | Wall-clock latency measured by the client around real JSONL helper calls over the owner-only Unix socket. |
| Offline/simulated | `goldendive bench --offline` | `mode: offline/simulated`, `simulated: true`, `source: simulated` | Deterministic `gd_core::FakeExecutor` plan loop with real timings for simulated work. Never a real device/helper number. |
| KPI checklist only | `goldendive bench kpi --dry-run` | `kind: kpi_plan`, `status: pending_owner_device` | Structured acceptance §1 plan with zero results recorded. Never emits fake metrics. |

No command silently falls back from real helper to simulated numbers. `--offline` is the only way to get simulated output.

## 2. Helper latency benchmark

Build and run:

```sh
cargo build -p gd-cli --bin goldendive
./scripts/bench/run-helper.sh --json --out docs/benchmarks/results/helper-$(date -u +%Y%m%dT%H%M%SZ).json
# or directly:
goldendive bench --json --reps 20 --warmup 3 --timeout-ms 5000 \
  --socket ~/.local/state/goldendive/native.sock --out helper.json
```

- Operations: `ping`, `health`, `ax`, `frame` (warm; `ax` and `frame` target `Finder`; recorded as `parameters.target_app`).
- Flags: `--json`, `--reps N` (default 20, 1..1000), `--warmup N` (default 3, 0..1000), `--socket PATH`, `--token-env VAR` (default `GOLDENDIVE_HELPER_TOKEN`), `--timeout-ms N` (default 5000, 1..600000), `--helper-only` (explicit default; no simulated mixing), `--offline`, `--out FILE`, `--help`.
- Socket resolution: `--socket`, else `GOLDENDIVE_HELPER_SOCKET`, else platform state `native.sock` (`~/.local/state/goldendive/native.sock` on macOS). Socket validation is inherited from `gd-macos-client::UnixTransport`: real socket, owner-only mode (`0600`), symlinks rejected.
- Auth: the token is read from `--token-env` (default `GOLDENDIVE_HELPER_TOKEN`) and sent as the JSONL `auth` field. The token value is never printed, recorded in JSON/human output, or written to `--out`; error reasons are sanitized (`[REDACTED]`) if a helper echoes it.
- One connection per operation is opened for its warmup + measured calls; each measured sample wraps the client send-to-reply call with `Instant`, i.e. independent wall-clock readback, not the helper's self-report. The helper must return `ok: true`; an error reply is a skip/failure, never a synthetic success.
- Warmup calls are excluded from stats. Each report records raw `samples_ms` plus `count`, `min_ms`, `median_ms`, `p50_ms`, `p95_ms`, `max_ms`.

### Skip / failure rules

- Missing socket, insecure socket (loose permissions/symlink/non-socket), connect/read/write failure, auth failure, timeout, or helper `ok: false` -> operation `status: skipped` with structured `code` and `reason`. No zero-filled timing is substituted.
- If some measurements exist and another op is skipped/failed -> top-level `status: partial`; exit code is `0` (measurements are real and present). `frame` commonly skips when Screen Recording permission is not granted.
- If no measurements exist at all -> top-level `status: unavailable`, structured `code`/`reason`, exit code `3`. `--out FILE` still receives the honest JSON report.
- Invalid flags/bounds -> exit code `2`. Successful helper/offline measurement -> exit code `0`.
- Non-Unix hosts report `unsupported_platform` / unavailable (exit `3`); helper socket transport is macOS/Unix only in 1.0.

### Statistics definition

For `n` sorted samples, percentiles use linear interpolation (R-7 / NumPy default): `rank = (p/100) * (n - 1)`. `median_ms` and `p50_ms` are the same value (`p = 50`); `p95_ms` uses `p = 95`. Values are rounded to 3 decimals (microsecond resolution) in output while raw samples remain in `samples_ms`.

### Machine/version metadata

Every report includes `schema` (`goldendive.bench.v1`), `schema_version` (`1`), UTC `timestamp`, `timestamp_unix_ms`, `platform`, `arch`, `version` (binary crate version), `protocol` (`goldendive.protocol.v1`), `machine` (`os`, `arch`, `cpu_count`), `reps`, `warmup`, and `parameters` (`socket` path, `token_env` name, `auth: env|none`, `timeout_ms`, `target_app`, measurement description). Secrets are never included.

### Performance budgets to compare against (acceptance §1 / I-03)

- `ping`/`health`: warm P50 <= 50 ms, P95 <= 150 ms.
- `ax`/`frame`: warm P50 <= 300 ms, P95 <= 800 ms.
- Cold start to HUD ready <= 3 s; idle RSS <= 300 MB; overlay >= 30 fps; regression deviation <= 10 %; pointer-check median/P95 delta vs `vhid-off` with >= 100 samples per mode.
- This helper benchmark currently measures `ping`/`health`/`ax`/`frame` only. Cold start, RSS, overlay fps, pointer-check, 32 anti-detection E2E, and voice/planner KD metrics need the owner-device steps below and must not be invented here.

## 3. Offline / simulated benchmark

```sh
goldendive bench --offline --json --reps 20 --warmup 3
```

Runs a deterministic 3-step `FakeExecutor` plan (`pointer.click`, `type`, `pointer.click`) through `gd_core::Engine` with real client-side timings. Output is always `mode: offline/simulated`, `simulated: true`, and cannot satisfy real-device KPI gates. Use it for harness smoke checks and regression plumbing only.

## 4. Owner-device KPI sampling (acceptance §1 / SD-34)

Generate the checklist first:

```sh
goldendive bench kpi --dry-run --json
```

The plan emits exactly 7 combos with `required_samples: 100` each and `status: pending_owner_device`:

1. `full/guide` (zero dispatch required)
2. `full/dry-run` (zero dispatch required)
3. `full/drive`
4. `private/guide` (zero dispatch required)
5. `private/dry-run` (zero dispatch required)
6. `private/background`
7. `private/drive`

`full/background` is excluded because background mode acts only on a bound private target app (consistent with the seven-combo acceptance split); confirm with the owner if an eighth full-screen background combo is ever required.

Owner steps (on the real macOS device, signed test client, isolated config/state directory):

1. Run at least 100 valid real-device samples for every combo; keep offline/simulated runs in separate files.
2. Verify `guide`/`dry-run` produced **zero dispatched inputs** using independent readback (not helper/agent self-report).
3. Report six latency segments per combo with P50/P95 (ms): `voice_end_to_final`, `final_to_first_instruction`, `first_instruction_to_first_input`, `first_input_to_app_response`, `app_response_to_feedback`, `feedback_to_next_instruction`.
4. Meet release gates: success rate >= 95 %, explicit first-action P50 <= 1.0 s / P95 <= 2.0 s, ambiguous misoperations = 0, duplicate dispatches = 0.
5. Run the 32 anti-detection E2E checks (require 32/32; f42 leak = 0, stuck keys = 0, hardware events passed >= 60, orphan press not stuck).
6. Run pointer-check with >= 100 samples per mode (`vhid_on`, `vhid_off`), reporting median/P95 and the delta vs `vhid-off`.
7. Record results under `docs/benchmarks/results/` by copying [`results/TEMPLATE.json`](results/TEMPLATE.json) to `<YYYY-MM-DD>-<machine>-kpi.json`. Fill only what was actually measured; leave `null`/`pending_owner_device` where missing. Never fill gaps with upstream numbers or simulated timings.

Do not use upstream (Skypro/OpenSkydive/StarDive) README or benchmark numbers as goldendive numbers. Only goldendive measurements on the stated build/machine count.

## 5. Schema summary

Versioned schema `goldendive.bench.v1` (`schema_version: 1`):

- Helper/offline reports: `schema`, `schema_version`, `kind`, `mode`, `source`, `simulated`, `status` (`ok`/`partial`/`unavailable`), `code`, `reason`, timestamp/platform/arch/version/protocol/machine, `reps`, `warmup`, `parameters`, `results[]` (`op`, `status`, `count`, `min_ms`, `median_ms`, `p50_ms`, `p95_ms`, `max_ms`, `samples_ms`, `code`, `reason`), `totals` (`measurements`, `measured_ops`, `skipped_ops`).
- KPI plan: `kind: kpi_plan`, `dry_run: true`, `no_fabricated_results: true`, `status: pending_owner_device`, `combos[]`, `latency_segments[]` (6), `anti_detection_e2e`, `pointer_check`, `thresholds`, `reporting_rules`, `workflow[]`, `results: []`.

## 6. Limitations (honest)

- Real owner-device KPI sampling, pointer-check, and 32 anti-detection E2E are still owner-run; this harness only provides the reproducible helper/offline measurement path and the structured KPI checklist.
- Helper `ax`/`frame` target `Finder` and require the real helper/socket and macOS permissions (Accessibility/Screen Recording); they are skipped with code/reason when unavailable.
- No provider/voice/planner/model, RSS, cold-start, or overlay-fps measurements are fabricated by `bench`; those remain separate owner-device measurements to be added when instrumented.
- The offline mode uses `FakeExecutor`; its timings reflect the harness path only and are never device performance evidence.
