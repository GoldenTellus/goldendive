# goldendive.protocol.v1 Schema

`goldendive.protocol.v1.json` is the frozen client↔brain protocol schema. It
declares `"$schema": "https://json-schema.org/draft/2020-12/schema"` and covers
35 events (19 client-to-brain, 16 brain-to-client), 21 baseline capabilities
(+ 2 macOS optional `ax.controls`, `ax.controls.confirm` = 23), 4 modes, the
13-byte `>BdI` media header, and the kind-4 `display_segment` extension.

## Draft 2020-12 validation harness

The test harness lives in `crates/gd-protocol/src/schema_validate.rs`
(`gd_protocol::SchemaValidator`) and uses only existing dependencies
(`serde_json`); no external JSON Schema or regex crate is added.

```rust
let validator = gd_protocol::SchemaValidator::from_json(gd_protocol::schema::SCHEMA_JSON)?;
validator.validate(&envelope)?;
validator.validate_def("WireCommand", &command)?;
```

Construction pre-scans the whole schema and fails explicitly for:

- unknown validation keywords (for example `contains`, `patternProperties`,
  `unevaluatedProperties`, `dependentRequired`, `$dynamicRef`);
- non-local `$ref`s (only `#/...` local JSON pointers are accepted);
- an unsupported declared `type`, or unsupported `format` values;
- malformed or unsupported `pattern` constructs.

Supported keywords: `$schema`, `$id`, `$defs`, `$ref`, `type`, `enum`,
`const`, `properties`, `required`, `additionalProperties`, `items`,
`prefixItems`, `oneOf`, `anyOf`, `allOf`, `not`, `if`/`then`/`else`,
`dependentSchemas`, `minimum`, `maximum`, `exclusiveMinimum`,
`exclusiveMaximum`, `minLength`, `maxLength`, `pattern`, `minItems`,
`maxItems`, `uniqueItems`, `minProperties`, `maxProperties`, and `format`.
Annotation keywords (`title`, `description`, `default`, `examples`,
`$comment`, `deprecated`, `readOnly`, `writeOnly`, and `x-*`) are accepted and
ignored. Boolean schemas (`true`/`false`) are supported.

Structural `format` checks implemented: `date-time`, `email`, `hostname`,
`ipv4`, `regex`, `uri`, `uuid`. The protocol schema does not currently use
`format`, but the harness rejects unknown formats instead of silently passing.

The `pattern` engine is a bounded regex subset: literals, `.`, character
classes (ranges, negation, `\d`/`\w`/`\s` and negations), groups, alternation,
anchors `^`/`$`, and greedy `*`, `+`, `?`, `{n}`, `{n,}`, `{n,m}`. Lookaround,
lazy quantifiers, backreferences, named groups and other escapes fail at schema
load time. Matching is bounded by a deterministic step budget.

The validator is intentionally a bounded subset, not a general-purpose JSON
Schema implementation. On the current schema it supports every keyword used;
unsupported future keywords fail loudly rather than validating vacuously.

## Tests

Run the focused protocol suite (cross-platform, `cargo test` only):

```sh
cargo test -p gd-protocol
```

Relevant tests:

- `crates/gd-protocol/src/schema_validate.rs` unit tests cover each supported
  keyword, combinators, dependencies, `prefixItems`, patterns, formats, boolean
  schemas, and explicit unsupported-keyword/format/reference failures.
- `crates/gd-protocol/tests/schema_draft202012.rs` validates all schema
  examples and generated edge fixtures (missing required fields, unknown fields,
  wrong types, constraints) for all 35 events, plus capabilities/modes/media
  metadata and conditional edge cases.
- `crates/gd-protocol/tests/media_contract.rs` checks `>BdI` / `>IIIBI`
  headers and kind-4 reassembly: packet bounds 1..8192 bytes, body ≤ 4 MiB,
  offset-0 SHA-256, `>H` metadata length, `FrameMeta` ≤ 2048 JSON bytes,
  masked JPEG presence, fragment continuity/identity/sequence rules.
- `protocol/contracts/README.md` documents the golden fixtures shared with
  gd-core, gd-mcp, gd-platform, and gd-macos-client.

Full workspace verification:

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p gd-protocol
cargo test --workspace --all-targets
```

## v1 additive extensions

ADR-0005 specifies additive optional IR/evidence fields for v1. The schema now
allows these optional properties so real component output validates without
weakening `additionalProperties: false`:

- `WireCommand`: `plan_id`, `cursor`, `ir`
- `Commands`: `plan_id`, `cursor`, `capture_id`
- `CommandResult`: `effect`, `route`, `hint`, `error_code`, `plan_id`, `step_id`

These are additive and optional; existing examples and clients remain valid.

## Notes and follow-ups

- `x-media` / `docs/scope.md` define a 32-byte SHA-256 prefix for kind-4
  bodies, not a CRC; no CRC field exists in v1. The kind-4 codec in
  `crates/gd-protocol/src/media.rs` implements the SHA-256 rule and the body
  layout `SHA-256(rest) || >H meta_len || FrameMeta JSON || masked JPEG`.
- The kind-4 completion rule is not marked by a final-frame flag in v1; the
  current assembler requires contiguous fragments on `finish()` and verifies
  the SHA-256. If wire framing later adds an end marker or total length, update
  the codec and `protocol/contracts/media_frames.json` together.
- Update `docs/acceptance.md` §2.1/§2.9 status text (currently says Draft 2020-12
  validation and four-end contract tests are pending) once this harness lands;
  `docs/audit/*` is intentionally untouched.
