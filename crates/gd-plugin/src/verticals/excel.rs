//! Excel plugin executor: CSV/TSV import/export without external dependencies
//! plus bounded `.xlsx` read/write through `calamine` and `rust_xlsxwriter`.
//!
//! `.xlsx` workbooks are never extracted to disk and formulas are never
//! evaluated: reads return cached/literal cell values only, and writes store
//! user strings as literal text cells (even when they start with `=`).
use std::collections::{BTreeSet, HashSet};
use std::io::{Cursor, Read, Seek};
use std::path::Path;

use calamine::{DataRef, Reader, Xlsx, XlsxError};
use rust_xlsxwriter::{Workbook, XlsxError as WriteError};
use serde_json::{json, Value};

use super::common::{
    check_confirmation, invalid, mutation_flags, optional_str, optional_u64, required_str,
};
use crate::manifest::{PluginAction, PluginError};
use crate::runtime::PluginExecutor;
use crate::safe_fs::SafeRoot;

/// Maximum CSV/TSV file size accepted on read or write (1 MiB).
pub const MAX_CSV_BYTES: u64 = 1024 * 1024;
pub const MAX_ROWS: usize = 10_000;
pub const MAX_COLS: usize = 256;
pub const MAX_CELL_CHARS: usize = 32_768;
pub const MAX_CELLS: usize = 100_000;

/// Maximum `.xlsx` container size accepted on read or write (16 MiB).
pub const MAX_XLSX_BYTES: u64 = 16 * 1024 * 1024;
/// Maximum total uncompressed size declared by the ZIP central directory.
pub const MAX_XLSX_UNCOMPRESSED_BYTES: u64 = 64 * 1024 * 1024;
/// Maximum declared uncompressed size of a single ZIP entry.
pub const MAX_XLSX_ZIP_ENTRY_BYTES: u64 = 32 * 1024 * 1024;
pub const MAX_XLSX_ZIP_ENTRIES: usize = 4096;
pub const MAX_SHEETS: usize = 256;
/// Excel's documented per-cell string limit.
pub const MAX_XLSX_CELL_CHARS: usize = 32_767;
/// Maximum total UTF-8 text bytes across cells in a write request or sheet read.
pub const MAX_XLSX_TEXT_BYTES: usize = 32 * 1024 * 1024;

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
            "excel.xlsx.read" => self.xlsx_read(args),
            "excel.xlsx.write" => self.xlsx_write(args),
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
    fn xlsx_read(&self, args: &Value) -> Result<Value, PluginError> {
        let path = required_str(args, "path")?;
        validate_xlsx_path(path)?;
        let sheet_filter = optional_str(args, "sheet")?;
        let max_rows =
            optional_u64(args, "max_rows", MAX_ROWS as u64, 1, MAX_ROWS as u64)? as usize;
        let max_cols =
            optional_u64(args, "max_cols", MAX_COLS as u64, 1, MAX_COLS as u64)? as usize;
        let max_cells =
            optional_u64(args, "max_cells", MAX_CELLS as u64, 1, MAX_CELLS as u64)? as usize;

        let bytes = self.root.read_bounded(path, MAX_XLSX_BYTES)?;
        validate_xlsx_container(&bytes)?;
        let mut workbook = Xlsx::new(Cursor::new(bytes.as_slice())).map_err(xlsx_open_error)?;
        let all_sheet_names = workbook.sheet_names();
        if all_sheet_names.len() > MAX_SHEETS {
            return Err(xlsx_parse(format!(
                "workbook has {} sheets, exceeding limit {MAX_SHEETS}",
                all_sheet_names.len()
            )));
        }
        for name in &all_sheet_names {
            if name.chars().count() > 256 {
                return Err(xlsx_parse("worksheet name exceeds 256 characters"));
            }
        }
        let selected_sheets: Vec<String> = match sheet_filter {
            Some(name) => {
                if !all_sheet_names.iter().any(|candidate| candidate == name) {
                    return Err(xlsx_parse(format!(
                        "worksheet {name:?} was not found in workbook"
                    )));
                }
                vec![name.to_string()]
            }
            None => all_sheet_names.clone(),
        };

        let mut state = XlsxReadState::default();
        let mut sheets = Vec::with_capacity(selected_sheets.len());
        let mut total_cells = 0usize;
        let mut max_column_count = 0usize;
        for name in &selected_sheets {
            let (rows, cell_count) = read_xlsx_sheet(
                &mut workbook,
                name,
                max_rows,
                max_cols,
                max_cells,
                &mut state,
            )?;
            let row_count = rows.len();
            let column_count = rows.iter().map(Vec::len).max().unwrap_or(0);
            total_cells += cell_count;
            max_column_count = max_column_count.max(column_count);
            sheets.push(json!({
                "name": name,
                "rows": rows,
                "row_count": row_count,
                "column_count": column_count,
                "cell_count": cell_count,
            }));
        }
        let sheet_count = sheets.len();
        let row_count = state.total_rows;
        Ok(json!({
            "action": "excel.xlsx.read",
            "path": path,
            "sheet_names": all_sheet_names,
            "sheet_count": sheet_count,
            "sheets": sheets,
            "row_count": row_count,
            "column_count": max_column_count,
            "cell_count": total_cells,
            "bytes": bytes.len(),
            "summary": format!("read {row_count} row(s) from {sheet_count} sheet(s) in {path}"),
        }))
    }

    fn xlsx_write(&self, args: &Value) -> Result<Value, PluginError> {
        let path = required_str(args, "path")?;
        validate_xlsx_path(path)?;
        let (dry_run, confirm) = mutation_flags(args)?;
        check_confirmation(dry_run, confirm)?;
        let sheets = parse_xlsx_sheets_arg(args)?;

        let mut workbook = Workbook::new();
        for sheet in &sheets {
            let worksheet = workbook.add_worksheet();
            worksheet
                .set_name(sheet.name.as_str())
                .map_err(xlsx_write_error)?;
            write_xlsx_sheet(worksheet, &sheet.rows).map_err(xlsx_write_error)?;
        }
        let buffer = workbook.save_to_buffer().map_err(xlsx_write_error)?;
        if buffer.len() as u64 > MAX_XLSX_BYTES {
            return Err(invalid(format!(
                "encoded xlsx exceeds {MAX_XLSX_BYTES} bytes"
            )));
        }
        validate_xlsx_container(&buffer).map_err(|error| {
            PluginError::Invalid(format!(
                "encoded xlsx failed container validation: {}",
                error.message()
            ))
        })?;
        if !dry_run {
            self.root.write_atomic(path, &buffer, MAX_XLSX_BYTES)?;
        }

        let row_count: usize = sheets.iter().map(|sheet| sheet.rows.len()).sum();
        let column_count = sheets
            .iter()
            .map(|sheet| sheet.rows.iter().map(Vec::len).max().unwrap_or(0))
            .max()
            .unwrap_or(0);
        let cell_count: usize = sheets.iter().map(|sheet| sheet.cell_count).sum();
        let sheet_names: Vec<&str> = sheets.iter().map(|sheet| sheet.name.as_str()).collect();
        Ok(json!({
            "action": "excel.xlsx.write",
            "dry_run": dry_run,
            "path": path,
            "sheet_names": sheet_names,
            "sheet_count": sheets.len(),
            "row_count": row_count,
            "column_count": column_count,
            "cell_count": cell_count,
            "bytes": buffer.len(),
            "summary": if dry_run {
                format!(
                    "would write {row_count} row(s) across {} sheet(s) to {path}",
                    sheets.len()
                )
            } else {
                format!(
                    "wrote {row_count} row(s) across {} sheet(s) to {path}",
                    sheets.len()
                )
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

#[derive(Debug, Clone)]
enum XlsxWriteCell {
    Empty,
    String(String),
    Number(f64),
    Bool(bool),
}

struct XlsxWriteSheet {
    name: String,
    rows: Vec<Vec<XlsxWriteCell>>,
    cell_count: usize,
}

#[derive(Default)]
struct XlsxWriteBudget {
    rows: usize,
    cells: usize,
    text_bytes: usize,
}

#[derive(Default)]
struct XlsxReadState {
    total_rows: usize,
    processed_cells: usize,
}

fn validate_xlsx_path(path: &str) -> Result<(), PluginError> {
    let extension = Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase);
    if extension.as_deref() == Some("xlsx") {
        Ok(())
    } else {
        Err(invalid("`path` extension must be .xlsx for xlsx actions"))
    }
}

fn xlsx_parse(message: impl Into<String>) -> PluginError {
    PluginError::Parse(format!("xlsx: {}", message.into()))
}

fn xlsx_open_error(error: XlsxError) -> PluginError {
    match error {
        XlsxError::Password => {
            xlsx_parse("workbook is password-protected/encrypted, which is not supported")
        }
        other => xlsx_parse(format!("failed to open workbook: {other}")),
    }
}

fn xlsx_sheet_error(sheet_name: &str, error: XlsxError) -> PluginError {
    match error {
        XlsxError::Password => {
            xlsx_parse("workbook is password-protected/encrypted, which is not supported")
        }
        other => xlsx_parse(format!("failed to read worksheet {sheet_name:?}: {other}")),
    }
}

fn xlsx_write_error(error: WriteError) -> PluginError {
    invalid(format!("xlsx write failed: {error}"))
}

fn validate_xlsx_sheet_name(name: &str) -> Result<(), PluginError> {
    let char_count = name.chars().count();
    if name.trim().is_empty() {
        return Err(invalid("sheet name must not be empty"));
    }
    if char_count > 31 {
        return Err(invalid("sheet name must be at most 31 characters"));
    }
    if name.starts_with('\'') || name.ends_with('\'') {
        return Err(invalid(
            "sheet name must not start or end with an apostrophe",
        ));
    }
    if name.contains(|ch: char| {
        matches!(ch, '[' | ']' | ':' | '*' | '?' | '/' | '\\') || ch.is_control()
    }) {
        return Err(invalid(
            "sheet name must not contain []:*?/\\ or control characters",
        ));
    }
    if name.eq_ignore_ascii_case("history") {
        return Err(invalid("sheet name \"History\" is reserved by Excel"));
    }
    Ok(())
}

fn parse_xlsx_sheets_arg(args: &Value) -> Result<Vec<XlsxWriteSheet>, PluginError> {
    match (args.get("sheets"), args.get("rows")) {
        (Some(_), Some(_)) => Err(invalid("pass either `sheets` or `rows`, not both")),
        (None, None) => Err(invalid("`sheets` or `rows` is required")),
        (Some(sheets), None) => parse_xlsx_multi_sheets(sheets),
        (None, Some(rows)) => {
            let name = optional_str(args, "sheet_name")?
                .unwrap_or("Sheet1")
                .to_string();
            validate_xlsx_sheet_name(&name)?;
            let mut budget = XlsxWriteBudget::default();
            let parsed_rows = parse_xlsx_rows(rows, "rows", &mut budget)?;
            let cell_count = parsed_rows.iter().map(Vec::len).sum();
            Ok(vec![XlsxWriteSheet {
                name,
                rows: parsed_rows,
                cell_count,
            }])
        }
    }
}

fn parse_xlsx_multi_sheets(sheets: &Value) -> Result<Vec<XlsxWriteSheet>, PluginError> {
    let sheets = sheets
        .as_array()
        .ok_or_else(|| invalid("`sheets` must be an array"))?;
    if sheets.is_empty() {
        return Err(invalid("`sheets` must contain at least one sheet"));
    }
    if sheets.len() > MAX_SHEETS {
        return Err(invalid(format!(
            "`sheets` must have at most {MAX_SHEETS} sheets"
        )));
    }
    let mut seen_names = BTreeSet::new();
    let mut budget = XlsxWriteBudget::default();
    let mut parsed_sheets = Vec::with_capacity(sheets.len());
    for (sheet_index, sheet) in sheets.iter().enumerate() {
        let object = sheet.as_object().ok_or_else(|| {
            invalid(format!(
                "`sheets[{sheet_index}]` must be an object with `name` and `rows`"
            ))
        })?;
        let name = object
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| invalid(format!("`sheets[{sheet_index}].name` is required")))?;
        validate_xlsx_sheet_name(name)?;
        if !seen_names.insert(name.to_lowercase()) {
            return Err(invalid(format!(
                "duplicate sheet name {name:?} (names are case-insensitive)"
            )));
        }
        let rows = object
            .get("rows")
            .ok_or_else(|| invalid(format!("`sheets[{sheet_index}].rows` is required")))?;
        let parsed_rows =
            parse_xlsx_rows(rows, &format!("sheets[{sheet_index}].rows"), &mut budget)?;
        let cell_count = parsed_rows.iter().map(Vec::len).sum();
        parsed_sheets.push(XlsxWriteSheet {
            name: name.to_string(),
            rows: parsed_rows,
            cell_count,
        });
    }
    Ok(parsed_sheets)
}

fn parse_xlsx_rows(
    value: &Value,
    context: &str,
    budget: &mut XlsxWriteBudget,
) -> Result<Vec<Vec<XlsxWriteCell>>, PluginError> {
    let rows = value
        .as_array()
        .ok_or_else(|| invalid(format!("`{context}` must be an array of arrays")))?;
    if rows.len() > MAX_ROWS {
        return Err(invalid(format!(
            "`{context}` must have at most {MAX_ROWS} rows"
        )));
    }
    budget.rows = budget
        .rows
        .checked_add(rows.len())
        .ok_or_else(|| invalid("row count overflow"))?;
    if budget.rows > MAX_ROWS {
        return Err(invalid(format!(
            "`rows` must have at most {MAX_ROWS} rows across all sheets"
        )));
    }
    let mut parsed_rows = Vec::with_capacity(rows.len());
    for (row_index, row) in rows.iter().enumerate() {
        let row = row
            .as_array()
            .ok_or_else(|| invalid(format!("`{context}[{row_index}]` must be an array")))?;
        if row.len() > MAX_COLS {
            return Err(invalid(format!(
                "`{context}[{row_index}]` must have at most {MAX_COLS} columns"
            )));
        }
        budget.cells = budget
            .cells
            .checked_add(row.len())
            .ok_or_else(|| invalid("cell count overflow"))?;
        if budget.cells > MAX_CELLS {
            return Err(invalid(format!(
                "`rows` must have at most {MAX_CELLS} cells across all sheets"
            )));
        }
        let mut cells = Vec::with_capacity(row.len());
        for (column_index, cell) in row.iter().enumerate() {
            let target = format!("{context}[{row_index}][{column_index}]");
            let parsed_cell = match cell {
                Value::String(text) => {
                    validate_xlsx_write_string(text, &target, budget)?;
                    XlsxWriteCell::String(text.clone())
                }
                Value::Number(number) => {
                    let number = number
                        .as_f64()
                        .filter(|n| n.is_finite())
                        .ok_or_else(|| invalid(format!("`{target}` must be a finite number")))?;
                    XlsxWriteCell::Number(number)
                }
                Value::Bool(flag) => XlsxWriteCell::Bool(*flag),
                Value::Null => XlsxWriteCell::Empty,
                Value::Array(_) | Value::Object(_) => {
                    return Err(invalid(format!(
                        "`{target}` must be a string, number, boolean or null"
                    )));
                }
            };
            cells.push(parsed_cell);
        }
        parsed_rows.push(cells);
    }
    Ok(parsed_rows)
}

fn validate_xlsx_write_string(
    text: &str,
    target: &str,
    budget: &mut XlsxWriteBudget,
) -> Result<(), PluginError> {
    if text.encode_utf16().count() > MAX_XLSX_CELL_CHARS {
        return Err(invalid(format!(
            "`{target}` exceeds {MAX_XLSX_CELL_CHARS} characters"
        )));
    }
    if let Some(invalid_char) = text.chars().find(|ch| is_invalid_xml_char(*ch)) {
        return Err(invalid(format!(
            "`{target}` contains XML-invalid control character U+{:04X}",
            u32::from(invalid_char)
        )));
    }
    budget.text_bytes = budget.text_bytes.saturating_add(text.len());
    if budget.text_bytes > MAX_XLSX_TEXT_BYTES {
        return Err(invalid(format!(
            "cell text exceeds {MAX_XLSX_TEXT_BYTES} bytes across workbook"
        )));
    }
    Ok(())
}

fn is_invalid_xml_char(ch: char) -> bool {
    matches!(
        u32::from(ch),
        0x0..=0x08 | 0x0B | 0x0C | 0x0E..=0x1F | 0xFFFE | 0xFFFF
    )
}

fn write_xlsx_sheet(
    worksheet: &mut rust_xlsxwriter::Worksheet,
    rows: &[Vec<XlsxWriteCell>],
) -> Result<(), WriteError> {
    for (row_index, row) in rows.iter().enumerate() {
        let row_number = row_index as u32;
        for (column_index, cell) in row.iter().enumerate() {
            let column_number = column_index as u16;
            match cell {
                XlsxWriteCell::Empty => {}
                XlsxWriteCell::String(text) => {
                    worksheet.write_string(row_number, column_number, text.as_str())?;
                }
                XlsxWriteCell::Number(number) => {
                    worksheet.write_number(row_number, column_number, *number)?;
                }
                XlsxWriteCell::Bool(flag) => {
                    worksheet.write_boolean(row_number, column_number, *flag)?;
                }
            }
        }
    }
    Ok(())
}

fn read_xlsx_sheet<RS: Read + Seek>(
    workbook: &mut Xlsx<RS>,
    sheet_name: &str,
    max_rows: usize,
    max_cols: usize,
    max_cells: usize,
    state: &mut XlsxReadState,
) -> Result<(Vec<Vec<Value>>, usize), PluginError> {
    let mut reader = workbook
        .worksheet_cells_reader(sheet_name)
        .map_err(|error| xlsx_sheet_error(sheet_name, error))?;
    let mut rows: Vec<Vec<Value>> = Vec::new();
    let mut cell_count = 0usize;
    loop {
        let cell = reader
            .next_cell()
            .map_err(|error| xlsx_sheet_error(sheet_name, error))?;
        let Some(cell) = cell else { break };
        state.processed_cells += 1;
        if state.processed_cells > max_cells {
            return Err(xlsx_parse(format!(
                "worksheet {sheet_name:?} exceeds max_cells {max_cells}"
            )));
        }
        let (row_index, column_index) = cell.get_position();
        let row_index = row_index as usize;
        let column_index = column_index as usize;
        if row_index >= max_rows {
            return Err(xlsx_parse(format!(
                "worksheet {sheet_name:?} row {} exceeds max_rows {max_rows}",
                row_index + 1
            )));
        }
        if column_index >= max_cols {
            return Err(xlsx_parse(format!(
                "worksheet {sheet_name:?} column {} exceeds max_cols {max_cols}",
                column_index + 1
            )));
        }
        let value = normalize_xlsx_cell(cell.get_value())?;
        if value.is_null() {
            continue;
        }
        let needed_rows = row_index + 1;
        if needed_rows > rows.len() {
            let added = needed_rows - rows.len();
            state.total_rows = state
                .total_rows
                .checked_add(added)
                .ok_or_else(|| xlsx_parse("row count overflow"))?;
            if state.total_rows > MAX_ROWS {
                return Err(xlsx_parse(format!(
                    "workbook exceeds total row limit {MAX_ROWS}"
                )));
            }
            rows.resize_with(needed_rows, Vec::new);
        }
        let row = &mut rows[row_index];
        if row.len() <= column_index {
            row.resize(column_index + 1, Value::Null);
        }
        row[column_index] = value;
        cell_count += 1;
    }
    Ok((rows, cell_count))
}

fn normalize_xlsx_cell(cell: &DataRef<'_>) -> Result<Value, PluginError> {
    match cell {
        DataRef::Empty => Ok(Value::Null),
        DataRef::Int(number) => Ok(Value::Number((*number).into())),
        DataRef::Float(number) => {
            if !number.is_finite() {
                return Err(xlsx_parse("cell contains a non-finite number"));
            }
            if number.fract() == 0.0
                && *number >= -9_007_199_254_740_991.0
                && *number <= 9_007_199_254_740_991.0
            {
                Ok(Value::Number((*number as i64).into()))
            } else {
                serde_json::Number::from_f64(*number)
                    .map(Value::Number)
                    .ok_or_else(|| xlsx_parse("cell contains a non-finite number"))
            }
        }
        DataRef::String(text) => normalize_xlsx_text(text),
        DataRef::SharedString(text) => normalize_xlsx_text(text),
        DataRef::Bool(flag) => Ok(Value::Bool(*flag)),
        DataRef::DateTime(datetime) => normalize_xlsx_datetime(datetime),
        DataRef::DateTimeIso(text) | DataRef::DurationIso(text) => normalize_xlsx_text(text),
        DataRef::Error(error) => normalize_xlsx_text(&error.to_string()),
    }
}

fn normalize_xlsx_text(text: &str) -> Result<Value, PluginError> {
    if text.chars().count() > MAX_XLSX_CELL_CHARS {
        return Err(xlsx_parse(format!(
            "cell string exceeds {MAX_XLSX_CELL_CHARS} characters"
        )));
    }
    if text.contains('\0') {
        return Err(xlsx_parse("cell string contains NUL"));
    }
    Ok(Value::String(text.to_string()))
}

fn normalize_xlsx_datetime(datetime: &calamine::ExcelDateTime) -> Result<Value, PluginError> {
    if datetime.is_duration() {
        let value = datetime.as_f64();
        if !value.is_finite() || value.abs() > 3_000_000.0 {
            return Err(xlsx_parse("cell contains an out-of-range duration"));
        }
        let total_ms = (value * 86_400_000.0).round() as i64;
        let sign = if total_ms < 0 { "-" } else { "" };
        let mut remainder = total_ms.unsigned_abs();
        let days = remainder / 86_400_000;
        remainder %= 86_400_000;
        let hours = remainder / 3_600_000;
        remainder %= 3_600_000;
        let minutes = remainder / 60_000;
        remainder %= 60_000;
        let seconds = remainder / 1_000;
        let millis = remainder % 1_000;
        let text = if millis == 0 {
            format!("{sign}P{days}DT{hours}H{minutes}M{seconds}S")
        } else {
            format!("{sign}P{days}DT{hours}H{minutes}M{seconds}.{millis:03}S")
        };
        Ok(Value::String(text))
    } else {
        let (year, month, day, hour, minute, second, millis) = datetime.to_ymd_hms_milli();
        let text = if millis == 0 {
            format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}")
        } else {
            format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}")
        };
        Ok(Value::String(text))
    }
}

const ZIP_EOCD_SIGNATURE: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];
const ZIP_CENTRAL_SIGNATURE: [u8; 4] = [0x50, 0x4b, 0x01, 0x02];
const ZIP_LOCAL_SIGNATURE: [u8; 4] = [0x50, 0x4b, 0x03, 0x04];
const CFB_SIGNATURE: [u8; 8] = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];

fn read_le_u16(bytes: &[u8], offset: usize) -> Option<u16> {
    let slice = bytes.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_le_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn validate_zip_entry_name(name: &str) -> Result<(), PluginError> {
    if name.is_empty() || name.len() > 1024 {
        return Err(xlsx_parse("ZIP entry name is empty or too long"));
    }
    if name.starts_with('/') || name.contains('\\') || name.contains(':') || name.contains('\0') {
        return Err(xlsx_parse(format!(
            "ZIP entry name {name:?} is not a safe relative path"
        )));
    }
    if name
        .split('/')
        .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err(xlsx_parse(format!(
            "ZIP entry name {name:?} contains an unsafe path component"
        )));
    }
    Ok(())
}

fn find_zip_eocd(bytes: &[u8]) -> Result<usize, PluginError> {
    const EOCD_BYTES: usize = 22;
    if bytes.len() < EOCD_BYTES {
        return Err(xlsx_parse("not a valid ZIP archive (too short)"));
    }
    let min_offset = bytes
        .len()
        .saturating_sub(EOCD_BYTES + usize::from(u16::MAX));
    for offset in (min_offset..=bytes.len() - EOCD_BYTES).rev() {
        if bytes[offset..].starts_with(&ZIP_EOCD_SIGNATURE) {
            if let Some(comment_len) = read_le_u16(bytes, offset + 20) {
                if offset + EOCD_BYTES + usize::from(comment_len) == bytes.len() {
                    return Ok(offset);
                }
            }
        }
    }
    Err(xlsx_parse(
        "not a valid ZIP archive (missing end-of-central-directory)",
    ))
}

/// Structural validation of the `.xlsx` ZIP container before handing the
/// bounded bytes to calamine. Enforces archive size/entry/expansion limits,
/// rejects encryption, ZIP64, unsafe/mismatched entry names and malformed
/// central-directory metadata.
fn validate_xlsx_container(bytes: &[u8]) -> Result<(), PluginError> {
    if bytes.starts_with(&CFB_SIGNATURE) {
        return Err(xlsx_parse(
            "encrypted or legacy OLE/CFB workbook is not supported; only .xlsx ZIP packages are accepted",
        ));
    }
    let eocd = find_zip_eocd(bytes)?;
    let disk_number = read_le_u16(bytes, eocd + 4)
        .ok_or_else(|| xlsx_parse("truncated ZIP end-of-central-directory"))?;
    let central_disk = read_le_u16(bytes, eocd + 6)
        .ok_or_else(|| xlsx_parse("truncated ZIP end-of-central-directory"))?;
    let entries_on_disk = read_le_u16(bytes, eocd + 8)
        .ok_or_else(|| xlsx_parse("truncated ZIP end-of-central-directory"))?;
    let total_entries = read_le_u16(bytes, eocd + 10)
        .ok_or_else(|| xlsx_parse("truncated ZIP end-of-central-directory"))?;
    let central_size = read_le_u32(bytes, eocd + 12)
        .ok_or_else(|| xlsx_parse("truncated ZIP end-of-central-directory"))?;
    let central_offset = read_le_u32(bytes, eocd + 16)
        .ok_or_else(|| xlsx_parse("truncated ZIP end-of-central-directory"))?;
    if disk_number != 0 || central_disk != 0 || entries_on_disk != total_entries {
        return Err(xlsx_parse("multi-disk ZIP archives are not supported"));
    }
    if total_entries == u16::MAX || central_size == u32::MAX || central_offset == u32::MAX {
        return Err(xlsx_parse("ZIP64 archives are not supported"));
    }
    let entry_count = usize::from(total_entries);
    if entry_count > MAX_XLSX_ZIP_ENTRIES {
        return Err(xlsx_parse(format!(
            "ZIP archive has too many entries ({entry_count}, max {MAX_XLSX_ZIP_ENTRIES})"
        )));
    }
    let central_offset = usize::try_from(central_offset)
        .map_err(|_| xlsx_parse("central directory offset is out of range"))?;
    let central_size = usize::try_from(central_size)
        .map_err(|_| xlsx_parse("central directory size is out of range"))?;
    let central_end = central_offset
        .checked_add(central_size)
        .ok_or_else(|| xlsx_parse("central directory size overflow"))?;
    if central_end > eocd || central_end > bytes.len() {
        return Err(xlsx_parse(
            "central directory is outside the archive bounds",
        ));
    }

    let mut cursor = central_offset;
    let mut total_uncompressed = 0u64;
    let mut seen_names = HashSet::with_capacity(entry_count);
    for index in 0..entry_count {
        let header_end = cursor
            .checked_add(46)
            .ok_or_else(|| xlsx_parse("central directory offset overflow"))?;
        if header_end > central_end {
            return Err(xlsx_parse("truncated ZIP central directory"));
        }
        if !bytes[cursor..].starts_with(&ZIP_CENTRAL_SIGNATURE) {
            return Err(xlsx_parse(format!(
                "invalid ZIP central directory entry {index}"
            )));
        }
        let flags = read_le_u16(bytes, cursor + 8)
            .ok_or_else(|| xlsx_parse("truncated ZIP central directory entry"))?;
        let method = read_le_u16(bytes, cursor + 10)
            .ok_or_else(|| xlsx_parse("truncated ZIP central directory entry"))?;
        let compressed_size = read_le_u32(bytes, cursor + 20)
            .ok_or_else(|| xlsx_parse("truncated ZIP central directory entry"))?;
        let uncompressed_size = read_le_u32(bytes, cursor + 24)
            .ok_or_else(|| xlsx_parse("truncated ZIP central directory entry"))?;
        let name_len = usize::from(
            read_le_u16(bytes, cursor + 28)
                .ok_or_else(|| xlsx_parse("truncated ZIP central directory entry"))?,
        );
        let extra_len = usize::from(
            read_le_u16(bytes, cursor + 30)
                .ok_or_else(|| xlsx_parse("truncated ZIP central directory entry"))?,
        );
        let comment_len = usize::from(
            read_le_u16(bytes, cursor + 32)
                .ok_or_else(|| xlsx_parse("truncated ZIP central directory entry"))?,
        );
        let disk_start = read_le_u16(bytes, cursor + 34)
            .ok_or_else(|| xlsx_parse("truncated ZIP central directory entry"))?;
        let local_offset = read_le_u32(bytes, cursor + 42)
            .ok_or_else(|| xlsx_parse("truncated ZIP central directory entry"))?;

        if flags & 0x0001 != 0 || flags & 0x0040 != 0 {
            return Err(xlsx_parse("encrypted XLSX/ZIP entries are not supported"));
        }
        if method != 0 && method != 8 {
            return Err(xlsx_parse(format!(
                "unsupported ZIP compression method {method} in entry {index}"
            )));
        }
        if disk_start != 0 {
            return Err(xlsx_parse("multi-disk ZIP archives are not supported"));
        }
        if compressed_size == u32::MAX || uncompressed_size == u32::MAX || local_offset == u32::MAX
        {
            return Err(xlsx_parse("ZIP64 archives are not supported"));
        }
        if u64::from(uncompressed_size) > MAX_XLSX_ZIP_ENTRY_BYTES {
            return Err(xlsx_parse(format!(
                "ZIP entry exceeds {MAX_XLSX_ZIP_ENTRY_BYTES} uncompressed bytes"
            )));
        }
        total_uncompressed = total_uncompressed
            .checked_add(u64::from(uncompressed_size))
            .ok_or_else(|| xlsx_parse("uncompressed size overflow"))?;
        if total_uncompressed > MAX_XLSX_UNCOMPRESSED_BYTES {
            return Err(xlsx_parse(format!(
                "workbook expands to more than {MAX_XLSX_UNCOMPRESSED_BYTES} uncompressed bytes"
            )));
        }

        let name_start = header_end;
        let name_end = name_start
            .checked_add(name_len)
            .ok_or_else(|| xlsx_parse("central directory entry overflow"))?;
        let entry_end = name_end
            .checked_add(extra_len)
            .and_then(|value| value.checked_add(comment_len))
            .ok_or_else(|| xlsx_parse("central directory entry overflow"))?;
        if entry_end > central_end {
            return Err(xlsx_parse("truncated ZIP central directory entry"));
        }
        let name_bytes = &bytes[name_start..name_end];
        let name = std::str::from_utf8(name_bytes)
            .map_err(|_| xlsx_parse("ZIP entry name is not valid UTF-8"))?;
        validate_zip_entry_name(name)?;
        if !seen_names.insert(name.to_string()) {
            return Err(xlsx_parse(format!("duplicate ZIP entry name {name:?}")));
        }

        let local_offset = usize::try_from(local_offset)
            .map_err(|_| xlsx_parse("ZIP local header offset is out of range"))?;
        let local_header_end = local_offset
            .checked_add(30)
            .ok_or_else(|| xlsx_parse("ZIP local header offset overflow"))?;
        if local_header_end > central_offset || local_header_end > bytes.len() {
            return Err(xlsx_parse(format!(
                "ZIP local header for {name:?} is outside the archive bounds"
            )));
        }
        if !bytes[local_offset..].starts_with(&ZIP_LOCAL_SIGNATURE) {
            return Err(xlsx_parse(format!("invalid ZIP local header for {name:?}")));
        }
        let local_flags = read_le_u16(bytes, local_offset + 6)
            .ok_or_else(|| xlsx_parse("truncated ZIP local header"))?;
        let local_method = read_le_u16(bytes, local_offset + 8)
            .ok_or_else(|| xlsx_parse("truncated ZIP local header"))?;
        if local_flags & 0x0001 != 0 || local_flags & 0x0040 != 0 {
            return Err(xlsx_parse("encrypted XLSX/ZIP entries are not supported"));
        }
        if local_method != method {
            return Err(xlsx_parse(format!(
                "ZIP local and central headers disagree for {name:?}"
            )));
        }
        let local_name_len = usize::from(
            read_le_u16(bytes, local_offset + 26)
                .ok_or_else(|| xlsx_parse("truncated ZIP local header"))?,
        );
        let local_extra_len = usize::from(
            read_le_u16(bytes, local_offset + 28)
                .ok_or_else(|| xlsx_parse("truncated ZIP local header"))?,
        );
        let local_name_start = local_header_end;
        let local_name_end = local_name_start
            .checked_add(local_name_len)
            .ok_or_else(|| xlsx_parse("ZIP local header overflow"))?;
        if local_name_end > bytes.len() || &bytes[local_name_start..local_name_end] != name_bytes {
            return Err(xlsx_parse(format!(
                "ZIP local header name mismatch for {name:?}"
            )));
        }
        let data_start = local_name_end
            .checked_add(local_extra_len)
            .ok_or_else(|| xlsx_parse("ZIP entry data offset overflow"))?;
        let compressed_size = usize::try_from(compressed_size)
            .map_err(|_| xlsx_parse("ZIP compressed size is out of range"))?;
        let data_end = data_start
            .checked_add(compressed_size)
            .ok_or_else(|| xlsx_parse("ZIP entry data size overflow"))?;
        if data_end > central_offset || data_end > bytes.len() {
            return Err(xlsx_parse(format!(
                "ZIP entry data for {name:?} is outside the archive bounds"
            )));
        }
        cursor = entry_end;
    }
    if cursor != central_end {
        return Err(xlsx_parse(
            "ZIP central directory size does not match its entries",
        ));
    }
    Ok(())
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

    struct TestZipEntry<'a> {
        name: &'a str,
        data: &'a [u8],
        flags: u16,
        declared_uncompressed: Option<u32>,
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for byte in data {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                let mask = if crc & 1 != 0 { 0xedb8_8320 } else { 0 };
                crc = (crc >> 1) ^ mask;
            }
        }
        !crc
    }

    fn test_zip_entry<'a>(name: &'a str, data: &'a [u8]) -> TestZipEntry<'a> {
        TestZipEntry {
            name,
            data,
            flags: 0,
            declared_uncompressed: None,
        }
    }

    fn stored_zip(entries: &[TestZipEntry<'_>]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for entry in entries {
            let local_offset = out.len() as u32;
            let name = entry.name.as_bytes();
            let crc = crc32(entry.data);
            let compressed_size = entry.data.len() as u32;
            let uncompressed_size = entry.declared_uncompressed.unwrap_or(compressed_size);
            out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&entry.flags.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&compressed_size.to_le_bytes());
            out.extend_from_slice(&uncompressed_size.to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name);
            out.extend_from_slice(entry.data);

            central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&entry.flags.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&compressed_size.to_le_bytes());
            central.extend_from_slice(&uncompressed_size.to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&local_offset.to_le_bytes());
            central.extend_from_slice(name);
        }
        let central_offset = out.len() as u32;
        let central_size = central.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&central_size.to_le_bytes());
        out.extend_from_slice(&central_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    fn minimal_xlsx(sheet_xml: &str) -> Vec<u8> {
        let content_types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>
</Types>"#;
        let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#;
        let workbook = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
<sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets>
</workbook>"#;
        let workbook_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
</Relationships>"#;
        let styles = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
<cellXfs count="3">
<xf numFmtId="0" fontId="0" fillId="0" borderId="0"></xf>
<xf numFmtId="14" fontId="0" fillId="0" borderId="0"></xf>
<xf numFmtId="46" fontId="0" fillId="0" borderId="0"></xf>
</cellXfs>
</styleSheet>"#;
        stored_zip(&[
            test_zip_entry("[Content_Types].xml", content_types.as_bytes()),
            test_zip_entry("_rels/.rels", root_rels.as_bytes()),
            test_zip_entry("xl/workbook.xml", workbook.as_bytes()),
            test_zip_entry("xl/_rels/workbook.xml.rels", workbook_rels.as_bytes()),
            test_zip_entry("xl/styles.xml", styles.as_bytes()),
            test_zip_entry("xl/worksheets/sheet1.xml", sheet_xml.as_bytes()),
        ])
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
    fn rejects_bad_csv_args_paths_symlinks() {
        let dir = temp_dir("safety");
        let outside = temp_dir("outside");
        let exec = ExcelExecutor::new(&dir).unwrap();
        fs::write(outside.join("secret.csv"), "a,b\n").unwrap();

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

    #[test]
    fn xlsx_roundtrip_multiple_sheets_types_unicode_empty_and_formula_literals() {
        let dir = temp_dir("xlsx-roundtrip");
        let exec = ExcelExecutor::new(&dir).unwrap();
        let sheets = json!([
            {
                "name": "Data",
                "rows": [
                    ["name", "score", "active", "note", "formula-ish"],
                    ["Ada", 10, true, null, "=1+1"],
                    ["李雷", 3.5, false, "", "+SUM(A1:A2)"],
                    ["emoji 😀", -2, true, "line1\nline2", "@cmd"]
                ]
            },
            {"name": "Empty", "rows": []},
            {"name": "Second", "rows": [["x", "y"], ["1", true]]}
        ]);

        let dry = exec
            .execute(
                &action("excel.xlsx.write", true),
                &json!({"path": "out/book.xlsx", "sheets": sheets}),
            )
            .unwrap();
        assert_eq!(dry["dry_run"], true);
        assert_eq!(dry["sheet_count"], 3);
        assert_eq!(dry["row_count"], 6);
        assert_eq!(dry["column_count"], 5);
        assert_eq!(dry["sheet_names"], json!(["Data", "Empty", "Second"]));
        assert!(dry["bytes"].as_u64().unwrap() > 0);
        assert!(!dir.join("out/book.xlsx").exists());

        let refused = exec
            .execute(
                &action("excel.xlsx.write", true),
                &json!({"path": "out/book.xlsx", "sheets": sheets, "dry_run": false}),
            )
            .unwrap_err();
        assert_eq!(refused.code(), "confirmation_required");
        assert!(!dir.join("out/book.xlsx").exists());

        let written = exec
            .execute(
                &action("excel.xlsx.write", true),
                &json!({"path": "out/book.xlsx", "sheets": sheets, "dry_run": false, "confirm": true}),
            )
            .unwrap();
        assert_eq!(written["dry_run"], false);
        assert_eq!(written["row_count"], 6);
        assert_eq!(written["cell_count"], 24);
        assert!(dir.join("out/book.xlsx").is_file());

        let read = exec
            .execute(
                &action("excel.xlsx.read", false),
                &json!({"path": "out/book.xlsx"}),
            )
            .unwrap();
        assert_eq!(read["sheet_count"], 3);
        assert_eq!(read["sheet_names"], json!(["Data", "Empty", "Second"]));
        assert_eq!(read["sheets"][0]["name"], "Data");
        assert_eq!(read["sheets"][0]["row_count"], 4);
        assert_eq!(read["sheets"][0]["column_count"], 5);
        let data_rows = read["sheets"][0]["rows"].as_array().unwrap();
        assert_eq!(data_rows[1][0], "Ada");
        assert_eq!(data_rows[1][1], 10);
        assert_eq!(data_rows[1][2], true);
        assert_eq!(data_rows[1][3], Value::Null);
        assert_eq!(data_rows[1][4], "=1+1");
        assert_eq!(data_rows[2][0], "李雷");
        assert_eq!(data_rows[2][1], 3.5);
        assert_eq!(data_rows[2][2], false);
        assert_eq!(data_rows[2][3], Value::Null);
        assert_eq!(data_rows[2][4], "+SUM(A1:A2)");
        assert_eq!(data_rows[3][0], "emoji 😀");
        assert_eq!(data_rows[3][1], -2);
        assert_eq!(data_rows[3][3], "line1\nline2");
        assert_eq!(data_rows[3][4], "@cmd");
        assert_eq!(read["sheets"][1]["row_count"], 0);
        assert_eq!(read["sheets"][2]["rows"][1][0], "1");
        assert_eq!(read["sheets"][2]["rows"][1][1], true);

        // Single-sheet convenience form and sheet filter.
        let filtered = exec
            .execute(
                &action("excel.xlsx.read", false),
                &json!({"path": "out/book.xlsx", "sheet": "Second"}),
            )
            .unwrap();
        assert_eq!(filtered["sheet_count"], 1);
        assert_eq!(filtered["sheets"][0]["name"], "Second");
        assert_eq!(filtered["sheet_names"], json!(["Data", "Empty", "Second"]));
        assert!(exec
            .execute(
                &action("excel.xlsx.read", false),
                &json!({"path": "out/book.xlsx", "sheet": "Missing"}),
            )
            .is_err());

        let single = exec
            .execute(
                &action("excel.xlsx.write", true),
                &json!({
                    "path": "out/single.xlsx",
                    "sheet_name": "One",
                    "rows": [["a", 1], ["b", false]],
                    "dry_run": false,
                    "confirm": true
                }),
            )
            .unwrap();
        assert_eq!(single["sheet_names"], json!(["One"]));
        let single_read = exec
            .execute(
                &action("excel.xlsx.read", false),
                &json!({"path": "out/single.xlsx"}),
            )
            .unwrap();
        assert_eq!(single_read["sheets"][0]["rows"][0][1], 1);
        assert_eq!(single_read["sheets"][0]["rows"][1][1], false);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn xlsx_read_normalizes_dates_errors_and_never_evaluates_formulas() {
        let dir = temp_dir("xlsx-types");
        let exec = ExcelExecutor::new(&dir).unwrap();
        let sheet_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
<sheetData>
<row r="1">
<c r="A1" t="e"><v>#DIV/0!</v></c>
<c r="B1" t="inlineStr"><is><t>hello 😀</t></is></c>
<c r="C1" s="1"><v>45293.5</v></c>
<c r="D1" t="b"><v>1</v></c>
<c r="E1" s="2"><v>1.5</v></c>
<c r="F1"><f>1+1</f></c>
</row>
<row r="2">
<c r="A2" s="1"><v>45293</v></c>
<c r="B2"><v>42</v></c>
</row>
</sheetData>
</worksheet>"#;
        fs::write(dir.join("types.xlsx"), minimal_xlsx(sheet_xml)).unwrap();
        let read = exec
            .execute(
                &action("excel.xlsx.read", false),
                &json!({"path": "types.xlsx"}),
            )
            .unwrap();
        let rows = read["sheets"][0]["rows"].as_array().unwrap();
        assert_eq!(rows[0][0], "#DIV/0!");
        assert_eq!(rows[0][1], "hello 😀");
        assert_eq!(rows[0][2], "2024-01-02T12:00:00");
        assert_eq!(rows[0][3], true);
        assert_eq!(rows[0][4], "P1DT12H0M0S");
        // Formula cell has no cached value and is never evaluated to 2.
        assert_eq!(rows[0].as_array().unwrap().len(), 5);
        assert_eq!(rows[1][0], "2024-01-02T00:00:00");
        assert_eq!(rows[1][1], 42);
        assert!(!read.to_string().contains("=1+1"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn xlsx_bounds_limits_and_arg_validation() {
        let dir = temp_dir("xlsx-bounds");
        let exec = ExcelExecutor::new(&dir).unwrap();
        exec.execute(
            &action("excel.xlsx.write", true),
            &json!({"path": "book.xlsx", "rows": [["a", "b"], ["c", "d"]], "dry_run": false, "confirm": true}),
        )
        .unwrap();

        for args in [
            json!({"path": "book.xlsx", "max_rows": 1}),
            json!({"path": "book.xlsx", "max_cols": 1}),
            json!({"path": "book.xlsx", "max_cells": 2}),
        ] {
            let err = exec
                .execute(&action("excel.xlsx.read", false), &args)
                .unwrap_err();
            assert_eq!(err.code(), "plugin_parse_error");
        }
        for args in [
            json!({"path": "book.xlsx", "max_rows": 0}),
            json!({"path": "book.xlsx", "max_rows": MAX_ROWS + 1}),
            json!({"path": "book.xlsx", "max_cols": MAX_COLS + 1}),
            json!({"path": "book.xlsx", "max_cells": MAX_CELLS + 1}),
        ] {
            let err = exec
                .execute(&action("excel.xlsx.read", false), &args)
                .unwrap_err();
            assert_eq!(err.code(), "plugin_invalid_args");
        }
        let configured = exec
            .execute(
                &action("excel.xlsx.read", false),
                &json!({"path": "book.xlsx", "max_rows": 2, "max_cols": 2, "max_cells": 4}),
            )
            .unwrap();
        assert_eq!(configured["row_count"], 2);

        let long = "x".repeat(MAX_XLSX_CELL_CHARS + 1);
        let many_rows: Vec<Vec<&str>> = (0..MAX_ROWS + 1).map(|_| vec!["x"]).collect();
        let wide = vec!["x"; MAX_COLS + 1];
        for args in [
            json!({"path": "bad.xlsx", "rows": [[long]], "dry_run": false, "confirm": true}),
            json!({"path": "bad.xlsx", "rows": many_rows, "dry_run": false, "confirm": true}),
            json!({"path": "bad.xlsx", "rows": [wide], "dry_run": false, "confirm": true}),
            json!({"path": "bad.xlsx", "rows": [[{"nested": 1}]], "dry_run": false, "confirm": true}),
            json!({"path": "bad.xlsx", "rows": [["bad\u{1}char"]], "dry_run": false, "confirm": true}),
            json!({"path": "bad.xlsx", "rows": [["a"]], "sheets": [{"name": "A", "rows": [["a"]]}], "dry_run": false, "confirm": true}),
            json!({"path": "bad.xlsx", "dry_run": false, "confirm": true}),
            json!({"path": "bad.xlsx", "sheets": [], "dry_run": false, "confirm": true}),
            json!({"path": "bad.xlsx", "sheets": [{"name": "", "rows": [["a"]]}], "dry_run": false, "confirm": true}),
            json!({"path": "bad.xlsx", "sheets": [{"name": "a".repeat(32), "rows": [["a"]]}], "dry_run": false, "confirm": true}),
            json!({"path": "bad.xlsx", "sheets": [{"name": "bad/name", "rows": [["a"]]}], "dry_run": false, "confirm": true}),
            json!({"path": "bad.xlsx", "sheets": [{"name": "'quoted'", "rows": [["a"]]}], "dry_run": false, "confirm": true}),
            json!({"path": "bad.xlsx", "sheets": [{"name": "History", "rows": [["a"]]}], "dry_run": false, "confirm": true}),
            json!({"path": "bad.xlsx", "sheets": [{"name": "Dup", "rows": [["a"]]}, {"name": "dup", "rows": [["b"]]}], "dry_run": false, "confirm": true}),
        ] {
            assert!(
                exec.execute(&action("excel.xlsx.write", true), &args)
                    .is_err(),
                "expected rejection for {args}"
            );
        }
        assert!(!dir.join("bad.xlsx").exists());

        let long_cell = "x".repeat(MAX_XLSX_CELL_CHARS + 1);
        let long_sheet = format!(
            r#"<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>{long_cell}</t></is></c></row></sheetData></worksheet>"#
        );
        fs::write(dir.join("long.xlsx"), minimal_xlsx(&long_sheet)).unwrap();
        let err = exec
            .execute(
                &action("excel.xlsx.read", false),
                &json!({"path": "long.xlsx"}),
            )
            .unwrap_err();
        assert_eq!(err.code(), "plugin_parse_error");

        fs::write(
            dir.join("huge.xlsx"),
            vec![b'a'; MAX_XLSX_BYTES as usize + 1],
        )
        .unwrap();
        let err = exec
            .execute(
                &action("excel.xlsx.read", false),
                &json!({"path": "huge.xlsx"}),
            )
            .unwrap_err();
        assert_eq!(err.code(), "plugin_invalid_args");

        // Total rows across sheets are bounded too.
        let half_sheet = vec![vec![json!("x")]; MAX_ROWS / 2 + 1];
        let too_many_total_rows = json!({
            "path": "bad.xlsx",
            "sheets": [
                {"name": "A", "rows": half_sheet},
                {"name": "B", "rows": half_sheet}
            ],
            "dry_run": false,
            "confirm": true
        });
        assert!(exec
            .execute(&action("excel.xlsx.write", true), &too_many_total_rows)
            .is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn xlsx_rejects_malformed_encrypted_zip_bombs_and_unsafe_entries() {
        let dir = temp_dir("xlsx-malformed");
        let exec = ExcelExecutor::new(&dir).unwrap();

        let cases: Vec<(&str, Vec<u8>, &str)> = vec![
            ("notzip.xlsx", b"not a zip".to_vec(), "zip"),
            (
                "cfb.xlsx",
                vec![0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1, 0, 0],
                "encrypted",
            ),
            (
                "encrypted.xlsx",
                stored_zip(&[TestZipEntry {
                    name: "xl/workbook.xml",
                    data: b"<workbook/>",
                    flags: 1,
                    declared_uncompressed: None,
                }]),
                "encrypted",
            ),
            (
                "unsafe.xlsx",
                stored_zip(&[test_zip_entry("../evil.xml", b"x")]),
                "unsafe",
            ),
            (
                "entrybomb.xlsx",
                stored_zip(&[TestZipEntry {
                    name: "xl/workbook.xml",
                    data: b"x",
                    flags: 0,
                    declared_uncompressed: Some((MAX_XLSX_ZIP_ENTRY_BYTES + 1) as u32),
                }]),
                "uncompressed",
            ),
            (
                "totalbomb.xlsx",
                stored_zip(&[
                    TestZipEntry {
                        name: "a",
                        data: b"",
                        flags: 0,
                        declared_uncompressed: Some(MAX_XLSX_ZIP_ENTRY_BYTES as u32),
                    },
                    TestZipEntry {
                        name: "b",
                        data: b"",
                        flags: 0,
                        declared_uncompressed: Some(MAX_XLSX_ZIP_ENTRY_BYTES as u32),
                    },
                    TestZipEntry {
                        name: "c",
                        data: b"",
                        flags: 0,
                        declared_uncompressed: Some(MAX_XLSX_ZIP_ENTRY_BYTES as u32),
                    },
                ]),
                "expands",
            ),
        ];
        for (name, bytes, expected) in cases {
            fs::write(dir.join(name), bytes).unwrap();
            let err = exec
                .execute(&action("excel.xlsx.read", false), &json!({"path": name}))
                .unwrap_err();
            assert_eq!(err.code(), "plugin_parse_error", "{name}: {err:?}");
            assert!(
                err.message().to_lowercase().contains(expected),
                "{name}: {}",
                err.message()
            );
        }

        // Valid ZIP that is not a workbook.
        fs::write(
            dir.join("other.xlsx"),
            stored_zip(&[test_zip_entry("hello.txt", b"hello")]),
        )
        .unwrap();
        assert!(exec
            .execute(
                &action("excel.xlsx.read", false),
                &json!({"path": "other.xlsx"}),
            )
            .is_err());

        // Truncated workbook and malformed sheet XML.
        let mut valid = minimal_xlsx("<worksheet/>");
        valid.truncate(valid.len() / 2);
        fs::write(dir.join("truncated.xlsx"), valid).unwrap();
        assert_eq!(
            exec.execute(
                &action("excel.xlsx.read", false),
                &json!({"path": "truncated.xlsx"})
            )
            .unwrap_err()
            .code(),
            "plugin_parse_error"
        );
        fs::write(
            dir.join("badxml.xlsx"),
            minimal_xlsx(
                r#"<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1"><v>1</v></c></row>"#,
            ),
        )
        .unwrap();
        assert_eq!(
            exec.execute(
                &action("excel.xlsx.read", false),
                &json!({"path": "badxml.xlsx"})
            )
            .unwrap_err()
            .code(),
            "plugin_parse_error"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn xlsx_rejects_traversal_absolute_symlinks_and_outside_root() {
        let dir = temp_dir("xlsx-safety");
        let outside = temp_dir("xlsx-outside");
        let exec = ExcelExecutor::new(&dir).unwrap();
        let valid = minimal_xlsx("<worksheet/>");
        fs::write(outside.join("secret.xlsx"), &valid).unwrap();
        fs::create_dir_all(dir.join("data")).unwrap();

        for args in [
            json!({"path": "../outside/secret.xlsx"}),
            json!({"path": outside.join("secret.xlsx").to_string_lossy()}),
            json!({"path": "data/file.csv"}),
            json!({"path": "missing.xlsx"}),
        ] {
            let err = exec
                .execute(&action("excel.xlsx.read", false), &args)
                .unwrap_err();
            assert_eq!(err.code(), "plugin_invalid_args", "{args}");
        }
        for args in [
            json!({"path": "../outside/new.xlsx", "rows": [["a"]], "dry_run": false, "confirm": true}),
            json!({"path": outside.join("new.xlsx").to_string_lossy(), "rows": [["a"]], "dry_run": false, "confirm": true}),
            json!({"path": "data/new.csv", "rows": [["a"]], "dry_run": false, "confirm": true}),
        ] {
            let err = exec
                .execute(&action("excel.xlsx.write", true), &args)
                .unwrap_err();
            assert_eq!(err.code(), "plugin_invalid_args", "{args}");
        }
        assert!(!outside.join("new.xlsx").exists());

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.join("secret.xlsx"), dir.join("link.xlsx")).unwrap();
            std::os::unix::fs::symlink(&outside, dir.join("linkdir")).unwrap();
            assert!(exec
                .execute(
                    &action("excel.xlsx.read", false),
                    &json!({"path": "link.xlsx"})
                )
                .is_err());
            assert!(exec
                .execute(
                    &action("excel.xlsx.write", true),
                    &json!({"path": "link.xlsx", "rows": [["a"]], "dry_run": false, "confirm": true})
                )
                .is_err());
            assert!(exec
                .execute(
                    &action("excel.xlsx.read", false),
                    &json!({"path": "linkdir/secret.xlsx"})
                )
                .is_err());
            assert!(exec
                .execute(
                    &action("excel.xlsx.write", true),
                    &json!({"path": "linkdir/new.xlsx", "rows": [["a"]], "dry_run": false, "confirm": true})
                )
                .is_err());
            assert!(!outside.join("new.xlsx").exists());
        }
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&outside);
    }
}
