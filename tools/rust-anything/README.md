# rust-anything pilot (dev-only)

This directory holds dev-only, rust-anything-generated bridge/parity artifacts. **Not part of the goldendive release workspace/binaries.**

## Pilot: OpenSkydive `action-result.js`

- Source: OpenSkydive v0.1.53 (`d4d9796d`) `src/action-result.js` (MIT)
- Target: `action-result-rs` (napi-rs bridge, dev-only)
- Recorded cases: 118 curated + upstream test calls (`inputs.jsonl` + `--from-tests`), line coverage 111/111 (100%)
- Result (2026-12-25): `diff` 118/118 exact; `fuzz` 910/910 fresh cases match; `gate` passed (fmt/clippy/tests/held-out/behavior/coverage); `contract --check` passed
- Contract SHA-256: `14ca0212498615c17beaf5b48500a9649ee316d0335e83f68acb38dee24040f5`

⚠️ These bindings (PyO3/napi/wasm) must never be linked into a release binary. When behavior is accepted, port the logic/provenance into the target `gd-*` crate (e.g. `gd-core::Receipt`/action-result) instead of shipping this crate.

Re-run (requires `rust-anything` CLI; `npm install`/node available):

```sh
cd tools/rust-anything/action-result-rs
rust-anything record . --count 0 --inputs inputs.jsonl --from-tests -- node --test test/action-result.test.js
rust-anything build .
rust-anything diff .
rust-anything fuzz . --cases 100
rust-anything gate .
rust-anything contract . --json
```
