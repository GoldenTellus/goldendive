# Protocol Golden Contracts

This directory contains deterministic golden fixtures shared by the
`goldendive.protocol.v1` schema, the Rust protocol/core/MCP/helper crates, the
macOS helper JSONL client, and the schema validation tests.

No network, Node.js, or Python is required to run the tests: every fixture is a
plain JSON file checked in with the repository and consumed by `cargo test`.

## Provenance

| File | Source | License / notes |
|---|---|---|
| `schema_contract.json` | Generated from `protocol/schema/goldendive.protocol.v1.json` plus `docs/scope.md`, `docs/acceptance.md`, and `docs/adr/0005-action-ir.md` | PolyForm Noncommercial 1.0.0 (same repository); includes the frozen schema SHA-256, 35-event manifest, definitions/examples snapshot, metadata lists, and 67 hand-curated conditional/limit edge cases |
| `media_frames.json` | Generated from the textual rules in schema `x-media` / `x-display-segments` and `docs/scope.md` | PolyForm Noncommercial 1.0.0; deterministic big-endian headers (`>BdI`, `>IIIBI`), SHA-256 over the bytes after the 32-byte digest, no CRC field in v1 |
| `core_contract.json` | Curated from `crates/gd-core/src/receipt_wire.rs`, `crates/gd-protocol/src/wire.rs`, and ADR-0005 | PolyForm Noncommercial 1.0.0 |
| `mcp_contract.json` | Curated from `crates/gd-mcp/src/{jsonrpc,server,http,sse,health,control_plane,live}.rs` and acceptance A-04/A-05 | PolyForm Noncommercial 1.0.0; shared identifiers mirror the protocol schema |
| `helper_contract.json` | Curated from `crates/gd-platform/src/helper.rs`, `crates/gd-macos-client/src/client.rs`, `native/macos-helper/Sources/GoldendiveNativeCore/{Protocol,RequestParser,AXDirectoryOps,AXControlsOps}.swift`, and `apps/desktop/src-tauri/src/probe.rs` | PolyForm Noncommercial 1.0.0; includes `ax.directory` / `ax.controls` request-reply fixtures |

These fixtures are derived from repository-owned sources only; no upstream
binary or downloaded archive is included.

## Consumers and drift detection

- `crates/gd-protocol/tests/schema_draft202012.rs` validates the full schema
  with the dependency-free Draft 2020-12 subset validator, checks the schema
  SHA-256 and every metadata list against `schema_contract.json`, and validates
  every schema example + generated edge fixture for all 35 events.
- `crates/gd-protocol/tests/media_contract.rs` exercises `MediaHeader`,
  `DisplaySegmentHeader`, `DisplaySegmentBody` and `DisplaySegmentAssembler`
  against `media_frames.json` (headers, kind-4 fragments, reassembly, SHA-256,
  size boundaries).
- `crates/gd-core/tests/protocol_contract.rs` round-trips real `Receipt` values
  through `receipt_to_result` and real `WireCommand` values against
  `core_contract.json`, validating each result against the protocol schema.
- `crates/gd-mcp/tests/protocol_contract.rs` checks JSON-RPC, HTTP status
  mappings, SSE framing, control-plane errors and mode/client-error identifiers
  against `mcp_contract.json`.
- `crates/gd-mcp/src/live.rs` unit tests check the protocol client errors that
  pass through MCP live error mapping.
- `crates/gd-platform/tests/helper_contract.rs` checks helper request encoding
  and reply parsing against `helper_contract.json`.
- `crates/gd-macos-client/tests/helper_contract.rs` drives the real
  `MacosHelperClient` over a fake transport using the same helper fixtures.

The schema SHA-256 in `schema_contract.json` makes any schema edit fail the
protocol test until the fixture is intentionally refreshed. Event names,
definitions, examples, modes, capabilities, client errors, media metadata and
the component serialization vectors are all compared directly, so drift in
schema, fixtures, or Rust/helper/MCP types fails fast.

## Updating fixtures

When a protocol change is intentional (v1 additive optional fields only):

1. Update `protocol/schema/goldendive.protocol.v1.json` (and matching Rust
   types/constants).
2. Refresh `schema_contract.json`: recompute `protocol.schema_sha256`, refresh
   the `events` / `definitions` / metadata sections from the schema, and add or
   update edge cases for new conditionals/limits.
3. Refresh `media_frames.json` bytes/hashes if `x-media` changes, and update
   `core_contract.json` / `mcp_contract.json` / `helper_contract.json` only
   when the component wire shape changes.
4. Run `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
   `cargo test -p gd-protocol`, and `cargo test --workspace --all-targets`.

Do not regenerate fixtures with an ad-hoc validator from another language and
assume they match; the Rust harness explicitly rejects unsupported keywords,
formats and pattern constructs.
