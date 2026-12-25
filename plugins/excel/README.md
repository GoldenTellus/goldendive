# Excel CSV/TSV Plugin (goldendive 1.0 plugin package)

Optional vertical plugin package for bounded spreadsheet-compatible table I/O.
The package contains declarative metadata, guides, fixtures and documentation only;
all execution goes through the host's `PluginExecutor` binding
(`gd_plugin::ExcelExecutor`) inside the host's designated project directory.

## Provenance and license

- Source: original goldendive work (`source: "original"`); not copied from
  Skypro/OpenSkydive/StarDive or from Microsoft/Excel code. Not affiliated with
  Microsoft.
- License: PolyForm Noncommercial 1.0.0 (see `LICENSE` in this directory and the
  repository root `LICENSE`/`NOTICE.md`).
- API version: 1; catalog version: 2; minimum goldendive: 1.0.0.
- No bundled binary assets, no macros, no formula evaluation, no network access.

## Actions

Paths are relative to the host-provided project directory; absolute paths,
`.`/`..`, NUL bytes and symlinks are rejected. Files must use `.csv` or `.tsv`
extensions (`.xlsx` paths are only accepted by the explicitly unsupported actions).
Read-only actions never write. Mutating actions default to `dry_run: true`; real
writes require both `dry_run: false` and `confirm: true` (otherwise
`confirmation_required`), and are atomic temp-file + rename writes.

| Action | Mutating | Args | Behavior |
|---|---|---|---|
| `excel.csv.read` | no | `path`, optional `delimiter` (`,` or `\t`, default from extension) | Reads UTF-8 CSV/TSV (max 1 MiB) and returns parsed rows. |
| `excel.csv.write` | yes | `path`, `rows`, optional `delimiter`, `dry_run`, `confirm` | Serializes rows to CSV/TSV under the project dir. |
| `excel.xlsx.read` | no | — | **Not supported**; returns structured `plugin_unsupported` error and touches nothing. |
| `excel.xlsx.write` | yes | — | **Not supported**; returns structured `plugin_unsupported` error and writes nothing. |

### CSV/TSV format semantics

- UTF-8 text; a leading UTF-8 BOM is accepted on read and stripped.
- Delimiter is `,` for `.csv` and `\t` for `.tsv`, or explicit `","` / `"\t"`.
- RFC-4180-style quoting: fields may be quoted with `"`, embedded quotes are
  doubled (`""`), quoted fields may contain delimiters and `\n`/`\r\n` newlines.
  Closing quotes must be followed by a delimiter, newline or EOF. Unquoted quotes,
  unterminated quotes and text after a closing quote are rejected.
- `rows` on write are arrays of arrays; cells may be strings, numbers, booleans or
  null (null becomes an empty field). Nested arrays/objects are rejected.
- Bounds (both read and write): 1 MiB encoded/file size, 10,000 rows, 256 columns,
  100,000 cells total, 32,768 characters per cell. Oversize inputs fail explicitly.
- No type coercion, formulas, styles, sheets, merged cells or binary workbook
  features are modeled.

## Fixtures

- `fixtures/sample.csv` — quoted comma/tab note fixture.
- `fixtures/sample.tsv` — tab-delimited fixture.

## Real `.xlsx` dependency decision needed

True `.xlsx` is an OOXML ZIP container of XML parts. Implementing it safely
requires at least ZIP + XML (or an established spreadsheet crate), which the
1.0 scope intentionally does not add without approval:

- Read options: `calamine` (MIT) or `zip` + `quick-xml` (MIT/Apache-2.0).
- Write options: `rust_xlsxwriter` (MIT/Apache-2.0) or `zip` + `quick-xml`.
- Any addition needs the normal dependency/license audit (`docs/audit/dependencies.md`
  is owned by maintainers and not edited by this plugin work), plus tests for
  ZIP-bomb/expansion limits, XML entity/path limits, formula handling and size caps.

Until that decision is approved, `excel.xlsx.read` and `excel.xlsx.write` remain
declared in the manifest for discoverability but always fail with
`plugin_unsupported`; they never report success and never create files.

## Host wiring

```rust
use std::sync::Arc;
use gd_plugin::{ExcelExecutor, PluginRegistry, PluginRuntime};

let mut registry = PluginRegistry::new();
registry.load_from_dir(std::path::Path::new("plugins/excel"))?;
let runtime = PluginRuntime::new(
    registry,
    Arc::new(ExcelExecutor::new("/path/to/project-dir")?),
);
let out = runtime.execute(
    "excel.csv.read",
    &serde_json::json!({"path": "fixtures/sample.csv"}),
)?;
```
