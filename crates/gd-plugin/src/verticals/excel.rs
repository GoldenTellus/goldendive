//! Excel plugin executor: CSV/TSV import/export with std-only parsing.
//!
//! Real `.xlsx` (ZIP/XML) support is intentionally not faked: `excel.xlsx.read`
//! and `excel.xlsx.write` return [`PluginError::Unsupported`] until a ZIP/XML
//! dependency is approved (see `plugins/excel/README.md`).
use std::path::Path;

use serde_json::{json, Value};

use super::common::{check_confirmation, invalid, mutation_flags, optional_str, required_str};
use crate::manifest::{PluginAction, PluginError};
use crate::runtime::PluginExecutor;
use crate::safe_fs::SafeRoot;

/// Maximum CSV/TSV file size accepted on read or write (1 MiB).
pub const MAX_CSV_BYTES: u64 = 1024 * 1024;
pub const MAX_ROWS: usize = 10_000;
pub const MAX_COLS: usize = 256;
pub const MAX_CELL_CHARS: usize = 32_768;
pub const MAX_CELLS: usize = 100_000;

/// Safe executor bound to a designated project directory.
#[derive(Debug, Clone)]
pub struct ExcelExecutor {
    root: SafeRoot,
}

impl ExcelExecutor {
    pub fn new(project_dir: impl AsRef<Path>) -> Result<Self, PluginError> {
        Ok(Self {
            root: SafeRoot::new(project_dir)?,
        })
    }

    pub fn root(&self) -> &Path {
        self.root.path()
    }
}

impl PluginExecutor for ExcelExecutor {
    fn execute(&self, action: &PluginAction, args: &Value) -> Result<Value, PluginError> {
        match action.id.as_str() {
            "excel.csv.read" => self.csv_read(args),
            "excel.csv.write" => self.csv_write(args),
            "excel.xlsx.read" | "excel.xlsx.write" => Err(PluginError::Unsupported(format!(
                "{} is not supported: .xlsx requires a ZIP/XML dependency that is not approved; \
                 use excel.csv.read/write with .csv or .tsv (see plugins/excel/README.md)",
                action.id
            ))),
            other => Err(PluginError::Unsupported(format!(
                "unsupported excel action {other}"
            ))),
        }
    }
}

impl ExcelExecutor {
    fn csv_read(&self, args: &Value) -> Result<Value, PluginError> {
        let path = required_str(args, "path")?;
        let delimiter = delimiter_for(args, path)?;
        let bytes = self.root.read_bounded(path, MAX_CSV_BYTES)?;
        let text = std::str::from_utf8(&bytes)
            .map_err(|_| PluginError::Parse("csv is not UTF-8".into()))?;
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let rows = parse_delimited(text, delimiter)?;
        let row_count = rows.len();
        let column_count = rows.iter().map(Vec::len).max().unwrap_or(0);
        Ok(json!({
            "action": "excel.csv.read",
            "path": path,
            "delimiter": delimiter.to_string(),
            "rows": rows,
            "row_count": row_count,
            "column_count": column_count,
            "bytes": bytes.len(),
            "summary": format!("read {row_count} row(s) from {path}"),
        }))
    }

    fn csv_write(&self, args: &Value) -> Result<Value, PluginError> {
        let path = required_str(args, "path")?;
        validate_csv_path(path)?;
        let delimiter = delimiter_for(args, path)?;
        let (dry_run, confirm) = mutation_flags(args)?;
        check_confirmation(dry_run, confirm)?;
        let rows = parse_rows_arg(args)?;
        let encoded = encode_rows(&rows, delimiter);
        if encoded.len() as u64 > MAX_CSV_BYTES {
            return Err(invalid(format!(
                "encoded csv exceeds {MAX_CSV_BYTES} bytes"
            )));
        }
        if !dry_run {
            self.root
                .write_atomic(path, encoded.as_bytes(), MAX_CSV_BYTES)?;
        }
        let column_count = rows.iter().map(Vec::len).max().unwrap_or(0);
        Ok(json!({
            "action": "excel.csv.write",
            "dry_run": dry_run,
            "path": path,
            "delimiter": delimiter.to_string(),
            "row_count": rows.len(),
            "column_count": column_count,
            "bytes": encoded.len(),
            "summary": if dry_run {
                format!("would write {} row(s) to {path}", rows.len())
            } else {
                format!("wrote {} row(s) to {path}", rows.len())
            },
        }))
    }
}

fn validate_csv_path(path: &str) -> Result<(), PluginError> {
    let extension = Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("csv") | Some("tsv") => Ok(()),
        _ => Err(invalid("`path` extension must be .csv or .tsv")),
    }
}

fn delimiter_for(args: &Value, path: &str) -> Result<char, PluginError> {
    validate_csv_path(path)?;
    match optional_str(args, "delimiter")? {
        Some(",") => Ok(','),
        Some("\\t") | Some("\t") => Ok('\t'),
        Some(_) => Err(invalid("`delimiter` must be ',' or '\\t'")),
        None => {
            let extension = Path::new(path)
                .extension()
                .and_then(|ext| ext.to_str())
                .map(str::to_ascii_lowercase);
            Ok(if extension.as_deref() == Some("tsv") {
                '\t'
            } else {
                ','
            })
        }
    }
}

fn parse_rows_arg(args: &Value) -> Result<Vec<Vec<String>>, PluginError> {
    let rows = args
        .get("rows")
        .ok_or_else(|| invalid("`rows` is required"))?
        .as_array()
        .ok_or_else(|| invalid("`rows` must be an array of arrays"))?;
    if rows.len() > MAX_ROWS {
        return Err(invalid(format!("`rows` must have at most {MAX_ROWS} rows")));
    }
    let mut total_cells = 0usize;
    let mut parsed = Vec::with_capacity(rows.len());
    for (row_index, row) in rows.iter().enumerate() {
        let row = row
            .as_array()
            .ok_or_else(|| invalid(format!("`rows[{row_index}]` must be an array")))?;
        if row.len() > MAX_COLS {
            return Err(invalid(format!(
                "`rows[{row_index}]` must have at most {MAX_COLS} columns"
            )));
        }
        total_cells += row.len();
        if total_cells > MAX_CELLS {
            return Err(invalid(format!(
                "`rows` must have at most {MAX_CELLS} cells"
            )));
        }
        let mut cells = Vec::with_capacity(row.len());
        for (column_index, cell) in row.iter().enumerate() {
            let text = match cell {
                Value::String(text) => text.clone(),
                Value::Number(number) => number.to_string(),
                Value::Bool(flag) => flag.to_string(),
                Value::Null => String::new(),
                Value::Array(_) | Value::Object(_) => {
                    return Err(invalid(format!(
                        "`rows[{row_index}][{column_index}]` must be a string, number, boolean or null"
                    )));
                }
            };
            if text.contains('\0') {
                return Err(invalid(format!(
                    "`rows[{row_index}][{column_index}]` must not contain NUL"
                )));
            }
            if text.chars().count() > MAX_CELL_CHARS {
                return Err(invalid(format!(
                    "`rows[{row_index}][{column_index}]` exceeds {MAX_CELL_CHARS} characters"
                )));
            }
            cells.push(text);
        }
        parsed.push(cells);
    }
    Ok(parsed)
}

fn encode_rows(rows: &[Vec<String>], delimiter: char) -> String {
    let mut output = String::new();
    for row in rows {
        for (index, field) in row.iter().enumerate() {
            if index > 0 {
                output.push(delimiter);
            }
            let needs_quotes = field.contains(delimiter)
                || field.contains('"')
                || field.contains('\n')
                || field.contains('\r');
            if needs_quotes {
                output.push('"');
                for ch in field.chars() {
                    if ch == '"' {
                        output.push('"');
                    }
                    output.push(ch);
                }
                output.push('"');
            } else {
                output.push_str(field);
            }
        }
        output.push('\n');
    }
    output
}

fn push_cell_char(
    field: &mut String,
    field_chars: &mut usize,
    ch: char,
) -> Result<(), PluginError> {
    *field_chars += 1;
    if *field_chars > MAX_CELL_CHARS {
        return Err(PluginError::Parse(format!(
            "csv cell exceeds {MAX_CELL_CHARS} characters"
        )));
    }
    field.push(ch);
    Ok(())
}

fn finish_field(
    row: &mut Vec<String>,
    field: &mut String,
    field_chars: &mut usize,
    cells: &mut usize,
) -> Result<(), PluginError> {
    if row.len() >= MAX_COLS {
        return Err(PluginError::Parse(format!(
            "csv row exceeds {MAX_COLS} columns"
        )));
    }
    *cells += 1;
    if *cells > MAX_CELLS {
        return Err(PluginError::Parse(format!("csv exceeds {MAX_CELLS} cells")));
    }
    row.push(std::mem::take(field));
    *field_chars = 0;
    Ok(())
}

fn finish_row(
    rows: &mut Vec<Vec<String>>,
    row: &mut Vec<String>,
    field: &mut String,
    field_chars: &mut usize,
    cells: &mut usize,
) -> Result<(), PluginError> {
    finish_field(row, field, field_chars, cells)?;
    if rows.len() >= MAX_ROWS {
        return Err(PluginError::Parse(format!("csv exceeds {MAX_ROWS} rows")));
    }
    rows.push(std::mem::take(row));
    Ok(())
}

/// RFC-4180-style parser with bounded rows/columns/cells, supporting `""`
/// escapes and quoted newlines. Delimiter must be `,` or `\t`.
fn parse_delimited(text: &str, delimiter: char) -> Result<Vec<Vec<String>>, PluginError> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut field_chars = 0usize;
    let mut cells = 0usize;
    let mut in_quotes = false;
    let mut after_quote = false;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    push_cell_char(&mut field, &mut field_chars, '"')?;
                } else {
                    in_quotes = false;
                    after_quote = true;
                }
            } else {
                push_cell_char(&mut field, &mut field_chars, ch)?;
            }
            continue;
        }
        if after_quote {
            if ch == delimiter {
                finish_field(&mut row, &mut field, &mut field_chars, &mut cells)?;
                after_quote = false;
            } else if ch == '\r' {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                finish_row(
                    &mut rows,
                    &mut row,
                    &mut field,
                    &mut field_chars,
                    &mut cells,
                )?;
                after_quote = false;
            } else if ch == '\n' {
                finish_row(
                    &mut rows,
                    &mut row,
                    &mut field,
                    &mut field_chars,
                    &mut cells,
                )?;
                after_quote = false;
            } else {
                return Err(PluginError::Parse(
                    "csv closing quote must be followed by a delimiter or newline".into(),
                ));
            }
            continue;
        }
        if ch == '"' {
            if field.is_empty() && field_chars == 0 {
                in_quotes = true;
            } else {
                return Err(PluginError::Parse(
                    "csv quote inside an unquoted field".into(),
                ));
            }
        } else if ch == delimiter {
            finish_field(&mut row, &mut field, &mut field_chars, &mut cells)?;
        } else if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            finish_row(
                &mut rows,
                &mut row,
                &mut field,
                &mut field_chars,
                &mut cells,
            )?;
        } else if ch == '\n' {
            finish_row(
                &mut rows,
                &mut row,
                &mut field,
                &mut field_chars,
                &mut cells,
            )?;
        } else {
            push_cell_char(&mut field, &mut field_chars, ch)?;
        }
    }
    if in_quotes {
        return Err(PluginError::Parse(
            "csv has an unterminated quoted field".into(),
        ));
    }
    if after_quote || !field.is_empty() || !row.is_empty() {
        finish_row(
            &mut rows,
            &mut row,
            &mut field,
            &mut field_chars,
            &mut cells,
        )?;
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(label: &str) -> PathBuf {
        let id = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir =
            std::env::temp_dir().join(format!("gd-excel-{label}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn action(id: &str, mutating: bool) -> PluginAction {
        PluginAction {
            id: id.into(),
            summary: "s".into(),
            guide: "g".into(),
            mutating,
        }
    }

    #[test]
    fn reads_csv_and_tsv_with_quotes_and_bounds() {
        let parsed = parse_delimited(
            "name,note\r\nAlice,\"a,b\"\r\nBob,\"line1\nline2\"\r\n",
            ',',
        )
        .unwrap();
        assert_eq!(
            parsed,
            vec![
                vec!["name".to_string(), "note".to_string()],
                vec!["Alice".to_string(), "a,b".to_string()],
                vec!["Bob".to_string(), "line1\nline2".to_string()],
            ]
        );
        assert!(parse_delimited("a,\"unterminated", ',').is_err());
        assert!(parse_delimited("a\"b,c", ',').is_err());
        assert!(parse_delimited("\"a\"x,b", ',').is_err());
        assert_eq!(parse_delimited("a\tb\n1\t2\n", '\t').unwrap().len(), 2);
        assert_eq!(parse_delimited("", ',').unwrap().len(), 0);

        let long = "x".repeat(MAX_CELL_CHARS + 1);
        assert!(parse_delimited(&long, ',').is_err());
        let wide = vec!["a"; MAX_COLS + 1].join(",");
        assert!(parse_delimited(&wide, ',').is_err());
        let tall = "row\n".repeat(MAX_ROWS + 1);
        assert!(parse_delimited(&tall, ',').is_err());
    }

    #[test]
    fn csv_read_write_roundtrip_with_dry_run_and_confirm() {
        let dir = temp_dir("csv");
        let exec = ExcelExecutor::new(&dir).unwrap();
        fs::create_dir_all(dir.join("data")).unwrap();
        fs::write(
            dir.join("data/sample.csv"),
            "name,score\n\"Ada, L\",10\nBob,9\n",
        )
        .unwrap();

        let read = exec
            .execute(
                &action("excel.csv.read", false),
                &json!({"path": "data/sample.csv"}),
            )
            .unwrap();
        assert_eq!(read["row_count"], 3);
        assert_eq!(read["column_count"], 2);
        assert_eq!(read["rows"][1][0], "Ada, L");
        assert_eq!(read["delimiter"], ",");

        let rows = json!([
            ["name", "note"],
            ["Ada, L", "said \"hi\""],
            ["Bob", "line1\nline2"],
            ["n", 12],
            ["flag", true],
            ["empty", null]
        ]);
        let dry = exec
            .execute(
                &action("excel.csv.write", true),
                &json!({"path": "out/report.csv", "rows": rows}),
            )
            .unwrap();
        assert_eq!(dry["dry_run"], true);
        assert!(!dir.join("out/report.csv").exists());

        let refused = exec
            .execute(
                &action("excel.csv.write", true),
                &json!({"path": "out/report.csv", "rows": rows, "dry_run": false}),
            )
            .unwrap_err();
        assert_eq!(refused.code(), "confirmation_required");
        assert!(!dir.join("out/report.csv").exists());

        let written = exec
            .execute(
                &action("excel.csv.write", true),
                &json!({"path": "out/report.csv", "rows": rows, "dry_run": false, "confirm": true}),
            )
            .unwrap();
        assert_eq!(written["dry_run"], false);
        assert_eq!(written["row_count"], 6);
        let reread = exec
            .execute(
                &action("excel.csv.read", false),
                &json!({"path": "out/report.csv"}),
            )
            .unwrap();
        assert_eq!(reread["rows"][1][1], "said \"hi\"");
        assert_eq!(reread["rows"][2][1], "line1\nline2");
        assert_eq!(reread["rows"][3][1], "12");
        assert_eq!(reread["rows"][5][1], "");

        // TSV defaults to tab delimiter.
        let tsv = exec
            .execute(
                &action("excel.csv.write", true),
                &json!({"path": "out/report.tsv", "rows": [["a", "b"], ["1", "2"]], "dry_run": false, "confirm": true}),
            )
            .unwrap();
        assert_eq!(tsv["delimiter"], "\t");
        let tsv_read = exec
            .execute(
                &action("excel.csv.read", false),
                &json!({"path": "out/report.tsv"}),
            )
            .unwrap();
        assert_eq!(tsv_read["rows"][1][0], "1");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn refuses_xlsx_honestly_and_rejects_bad_args_paths_symlinks() {
        let dir = temp_dir("safety");
        let outside = temp_dir("outside");
        let exec = ExcelExecutor::new(&dir).unwrap();
        fs::write(outside.join("secret.csv"), "a,b\n").unwrap();

        for id in ["excel.xlsx.read", "excel.xlsx.write"] {
            let err = exec
                .execute(
                    &action(id, id.ends_with("write")),
                    &json!({"path": "out/report.xlsx", "rows": [["a"]]}),
                )
                .unwrap_err();
            assert_eq!(err.code(), "plugin_unsupported");
            assert!(err.message().contains("not supported"));
            assert!(!dir.join("out/report.xlsx").exists());
        }

        // Traversal and extension validation.
        assert!(exec
            .execute(
                &action("excel.csv.read", false),
                &json!({"path": "../outside/secret.csv"})
            )
            .is_err());
        assert!(exec
            .execute(
                &action("excel.csv.read", false),
                &json!({"path": outside.join("secret.csv").to_string_lossy()})
            )
            .is_err());
        assert!(exec
            .execute(
                &action("excel.csv.read", false),
                &json!({"path": "data/file.txt"})
            )
            .is_err());
        assert!(exec
            .execute(
                &action("excel.csv.write", true),
                &json!({"path": "out/x.csv", "delimiter": ";", "rows": [["a"]], "dry_run": false, "confirm": true}),
            )
            .is_err());
        assert!(exec
            .execute(
                &action("excel.csv.write", true),
                &json!({"path": "out/x.csv", "rows": [[{"nested": 1}]], "dry_run": false, "confirm": true}),
            )
            .is_err());

        // Bounds: cell/rows/file size.
        let long = "x".repeat(MAX_CELL_CHARS + 1);
        assert!(exec
            .execute(
                &action("excel.csv.write", true),
                &json!({"path": "out/x.csv", "rows": [[long]], "dry_run": false, "confirm": true}),
            )
            .is_err());
        let many_rows: Vec<Vec<String>> =
            (0..MAX_ROWS + 1).map(|_| vec!["x".to_string()]).collect();
        assert!(exec
            .execute(
                &action("excel.csv.write", true),
                &json!({"path": "out/x.csv", "rows": many_rows, "dry_run": false, "confirm": true}),
            )
            .is_err());
        fs::write(dir.join("huge.csv"), vec![b'a'; MAX_CSV_BYTES as usize + 1]).unwrap();
        assert!(exec
            .execute(
                &action("excel.csv.read", false),
                &json!({"path": "huge.csv"})
            )
            .is_err());

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.join("secret.csv"), dir.join("link.csv")).unwrap();
            assert!(exec
                .execute(
                    &action("excel.csv.read", false),
                    &json!({"path": "link.csv"})
                )
                .is_err());
            assert!(exec
                .execute(
                    &action("excel.csv.write", true),
                    &json!({"path": "link.csv", "rows": [["a"]], "dry_run": false, "confirm": true}),
                )
                .is_err());
        }
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&outside);
    }
}
