# goldendive.protocol.v1

`protocol/schema/goldendive.protocol.v1.json` is the frozen client↔brain protocol schema for goldendive 1.0.

- Derived from StarDive v0.0.22 (`4ac750f3`) `protocol/freefall-protocol.v1.json`; names renamed `freefall` → `goldendive`; provenance/license recorded in schema metadata and [../NOTICE.md](../NOTICE.md).
- 35 events (19 client→brain, 16 brain→client), 21 baseline capabilities (+ macOS optional `ax.controls`, `ax.controls.confirm` = 23), 4 modes, 13-byte media header `>BdI` (kind 1–4; kind 4 segments per `x-media`).
- Compatibility: v1 allows only new optional fields; breaking changes require `goldendive.protocol.v2` on a new path.
- Source of truth: schema wins over prose; Rust types live in `crates/gd-protocol`; four-end tests compare Rust constants/types against this schema.
- Validation harness and usage: [schema/README.md](schema/README.md). Golden cross-component fixtures and provenance: [contracts/README.md](contracts/README.md).
