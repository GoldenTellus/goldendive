# Excel CSV/TSV/XLSX Plugin (goldendive 1.0 plugin package)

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
`.`/`..`, NUL bytes and symlinks are rejected. CSV/TSV files must use `.csv` or
`.tsv`; workbook files must use `.xlsx` (legacy `.xls`/`.xlsb`/`.ods` and
encrypted workbooks are rejected). Read-only actions never write. Mutating
actions default to `dry_run: true`; real writes require both `dry_run: false`
and `confirm: true` (otherwise `confirmation_required`), and are atomic
temp-file + rename writes.

| Action | Mutating | Args | Behavior |
|---|---|---|---|
| `excel.csv.read` | no | `path`, optional `delimiter` (`,` or `\t`, default from extension) | Reads UTF-8 CSV/TSV (max 1 MiB) and returns parsed rows. |
| `excel.csv.write` | yes | `path`, `rows`, optional `delimiter`, `dry_run`, `confirm` | Serializes rows to CSV/TSV under the project dir. |
| `excel.xlsx.read` | no | `path`, optional `sheet`, `max_rows`, `max_cols`, `max_cells` | Reads an `.xlsx` workbook (max 16 MiB file, bounded ZIP expansion/cells) into normalized JSON rows. |
| `excel.xlsx.write` | yes | `path`, `sheets` (or `rows` + optional `sheet_name`), `dry_run`, `confirm` | Writes a bounded `.xlsx` workbook under the project dir; strings are literal text cells. |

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

### `.xlsx` format semantics

Read (`excel.xlsx.read`):

- `path` is a relative `.xlsx` path resolved through `SafeRoot`; traversal,
  absolute paths, symlinks, non-regular files and files above **16 MiB** are
  rejected.
- Before calamine parses the workbook, the host validates the ZIP container from
  the bounded bytes: encrypted/OLE-CFB containers and ZIP-encrypted entries are
  rejected, ZIP64/multi-disk archives are rejected, entry count is capped at
  **4,096**, declared uncompressed size is capped at **64 MiB total / 32 MiB per
  entry**, only stored/deflate entries are accepted, entry names must be safe
  relative UTF-8 paths without duplicates, and local headers must match the
  central directory. Malformed/truncated archives fail with `plugin_parse_error`.
- All worksheets are read by default (capped at 256 sheets) or one worksheet via
  `sheet`. Rows are streamed cell-by-cell through calamine (`worksheet_cells_reader`)
  so a malicious worksheet dimensions attribute cannot force an unbounded range
  allocation.
- Bounds: `max_rows` defaults to 10,000 and may be lowered (max 10,000, applied
  per sheet; total materialized rows across the workbook capped at 10,000),
  `max_cols` defaults to 256 (max 256), `max_cells` defaults to 100,000 (max
  100,000). Cell strings are capped at **32,767 characters**. Content limits fail
  with `plugin_parse_error`; invalid arguments (`max_*` out of range, missing
  file, traversal, symlink) fail with `plugin_invalid_args`.
- Cells normalize to JSON: empty -> `null`, string -> string, integer/float ->
  number (integral floats in the exact IEEE-754 integer range become integers),
  boolean -> boolean, date/time/duration -> ISO 8601 string,
  error -> Excel error text (e.g. `#DIV/0!`). Dates use the workbook epoch and are
  rendered without a timezone.
- Formulas are never evaluated: only literal/cached cell values are returned.
  A formula cell without a cached value reads as an empty cell.
- Result shape: `sheet_names`, `sheet_count`, `sheets[{name, rows, row_count,
  column_count, cell_count}]`, aggregate `row_count`/`column_count`/`cell_count`,
  `bytes`, and `summary`.

Write (`excel.xlsx.write`):

- Accepts either `sheets: [{"name": "...", "rows": [[...]]}]` (one or more
  sheets) or a single-sheet `rows: [[...]]` with optional `sheet_name` (default
  `Sheet1`); passing both `sheets` and `rows` is rejected.
- Sheet names follow Excel rules: 1-31 characters, no `[]:*?/\` or control
  characters, no leading/trailing apostrophe, not `History`, and unique
  case-insensitively.
- Rows are arrays of strings, numbers, booleans or null (empty cells are skipped).
  Nested arrays/objects and XML-invalid control characters are rejected. Bounds:
  **16 MiB** encoded file, **10,000** rows total across sheets, **256** columns,
  **100,000** cells total, **32,767** UTF-16 code units per string, **32 MiB**
  total cell text.
- **Formula injection protection:** every user string is written with
  `write_string` as a literal text cell; no formula API is called and nothing is
  evaluated. Leading `=`, `+`, `-` and `@` remain literal text in the cell.
- Dry-run still validates and encodes the workbook (capped at 16 MiB) but writes
  nothing. Real writes require `dry_run: false` and `confirm: true`, then use
  `SafeRoot::write_atomic` (temp file in the target directory + rename); symlink
  targets and parent symlinks are rejected.

### Dependency and security audit notes

Approved dependencies added for real `.xlsx` support:

| crate | version | license | role |
|---|---|---|---|
| `calamine` | 0.41.0 (`default-features = false`) | MIT | bounded `.xlsx` reader |
| `rust_xlsxwriter` | 0.107.0 (`default-features = false`) | MIT OR Apache-2.0 | `.xlsx` writer |

Notable transitive crates resolved in `Cargo.lock`: `zip` 9.10.1 (MIT),
`quick-xml` 0.42.0 (MIT), `quick-xml`'s `encoding_rs` 0.8.44
((Apache-2.0 OR MIT) AND BSD-3-Clause), `zopfli` 0.8.4 (Apache-2.0),
`flate2` 1.1.11 / `zlib-rs` 0.6.10 (MIT OR Apache-2.0 / Zlib), `cfb` 0.17.0 (MIT),
`uuid` 1.30.0 (Apache-2.0 OR MIT) and support crates (`byteorder`/`memchr`
Unlicense OR MIT, `constant_time_eq` CC0-1.0 OR MIT-0 OR Apache-2.0); all are on
the `deny.toml` allowlist.

- `cargo deny check` passes `advisories ok, bans ok, licenses ok, sources ok`
  with these versions (calamine >= 0.39 and zip >= 9.0.5 are required by
  RUSTSEC-2026-0628 / RUSTSEC-2026-0548; older versions failed the advisory
  gate).
- calamine 0.41.0 and zip 9.10.1 require Rust **1.89**, so the workspace
  `rust-version` was raised from 1.85 to 1.89 (CI uses stable Rust). No extra
  direct dependencies were added beyond `calamine` and `rust_xlsxwriter`.
- Maintainer follow-up: update `docs/audit/dependencies.md` (direct dependency
  rows, transitive lock count and `cargo deny` result); that file is owned by
  maintainers and was intentionally not edited by this plugin change.

## Fixtures

- `fixtures/sample.csv` — quoted comma/tab note fixture.
- `fixtures/sample.tsv` — tab-delimited fixture.

## Known limitations

- No formula evaluation (cached/literal values only) and no formula-writing flag;
  formulas are never executed.
- No styles, number formats, merged cells, comments, hyperlinks, images, charts,
  pivot tables, tables, macros or data validation.
- Write supports strings/numbers/booleans/null; dates are not written as Excel
  date cells (read dates are normalized to ISO 8601 strings).
- Encrypted/password-protected workbooks, legacy `.xls`/`.xlsb`/`.ods`, ZIP64
  containers and workbooks beyond the bounds above are rejected rather than
  partially processed.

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
    "excel.xlsx.read",
    &serde_json::json!({"path": "out/report.xlsx"}),
)?;
```
