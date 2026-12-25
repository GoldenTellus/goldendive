//! `core.numbers`: create/read a table via static JXA with readback.
use serde_json::{json, Value};

use super::args::{action_arg, check_keys, require_object};
use super::error::{invalid, parse_json_output, readback_failed};
use super::{result_value, CoreToolsExecutor};
use crate::registry::ToolError;

const ACTION_ID: &str = "core.numbers";
const MAX_ROWS: usize = 100;
const MAX_COLS: usize = 50;
const MAX_CELLS: usize = 2000;
const MAX_CELL_CHARS: usize = 200;

const CREATE_SCRIPT: &str = r#"function run(argv) {
  try {
    var rows = JSON.parse(argv[0]);
    var app = Application('Numbers');
    var doc = app.make({new: 'document'});
    var table = doc.sheets[0].tables[0];
    var maxCols = 0;
    for (var r = 0; r < rows.length; r++) { if (rows[r].length > maxCols) maxCols = rows[r].length; }
    table.rowCount = rows.length;
    table.columnCount = maxCols;
    for (var i = 0; i < rows.length; i++) {
      for (var j = 0; j < rows[i].length; j++) { table.cells[i][j].value = rows[i][j]; }
    }
    return JSON.stringify({ok:true, name: String(doc.name()), row_count: rows.length, column_count: maxCols});
  } catch (e) { return JSON.stringify({ok:false, error:String(e)}); }
}"#;

const READ_SCRIPT: &str = r#"function run(argv) {
  try {
    var app = Application('Numbers');
    if (!app.documents || app.documents.length === 0) { return JSON.stringify({ok:false,error:'no_document'}); }
    var doc = app.documents[0];
    var table = doc.sheets[0].tables[0];
    var rowCount = Math.min(Number(table.rowCount), 200);
    var colCount = Math.min(Number(table.columnCount), 100);
    var rows = [];
    for (var i = 0; i < rowCount; i++) {
      var row = [];
      for (var j = 0; j < colCount; j++) {
        var value = table.cells[i][j].value();
        if (value === null || value === undefined) { value = ''; }
        else if (typeof value === 'object') { value = String(value); }
        row.push(value);
      }
      rows.push(row);
    }
    return JSON.stringify({ok:true, name: String(doc.name()), rows: rows, row_count: rowCount, column_count: colCount});
  } catch (e) { return JSON.stringify({ok:false, error:String(e)}); }
}"#;

pub(crate) fn execute(exec: &CoreToolsExecutor, input: &Value) -> Result<Value, ToolError> {
    let input = require_object(input)?;
    let action = action_arg(input, &["create_table", "read_table"], None)?;
    match action {
        "create_table" => create_table(exec, input),
        "read_table" => read_table(exec, input),
        _ => unreachable!("action_arg restricts values"),
    }
}

fn create_table(
    exec: &CoreToolsExecutor,
    input: &serde_json::Map<String, Value>,
) -> Result<Value, ToolError> {
    check_keys(input, &["action", "rows"])?;
    let rows_value = input
        .get("rows")
        .ok_or_else(|| invalid("input.rows: required"))?;
    let rows = validate_rows(rows_value)?;
    let encoded =
        serde_json::to_string(&rows).map_err(|_| invalid("input.rows: not serializable"))?;
    let output = exec.run_jxa(
        CREATE_SCRIPT,
        &[encoded],
        CoreToolsExecutor::default_timeout_ms(),
    )?;
    let created = parse_json_output(&output, "core.numbers create_table")?;
    let name = created
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let (readback_name, readback_rows) = read_table_payload(exec)?;
    let expected_rows = rows.len();
    let expected_cols = rows[0].len();
    if readback_rows.len() != expected_rows
        || readback_rows.iter().any(|row| row.len() != expected_cols)
        || !values_match(&rows, &readback_rows)
    {
        return Err(readback_failed(
            "numbers create_table readback does not match the written table",
        ));
    }
    let mut value = result_value(
        ACTION_ID,
        "numbers",
        "create_table",
        format!("created Numbers table ({expected_rows}x{expected_cols}, readback confirmed)"),
        json!({
            "row_count": expected_rows,
            "column_count": expected_cols,
            "verified": true,
        }),
    );
    value["name"] = json!(if readback_name.is_empty() {
        name
    } else {
        readback_name
    });
    value["row_count"] = json!(expected_rows);
    value["column_count"] = json!(expected_cols);
    Ok(value)
}

fn read_table(
    exec: &CoreToolsExecutor,
    input: &serde_json::Map<String, Value>,
) -> Result<Value, ToolError> {
    check_keys(input, &["action"])?;
    let (name, rows) = read_table_payload(exec)?;
    let row_count = rows.len();
    let column_count = rows.first().map_or(0, Vec::len);
    let mut value = result_value(
        ACTION_ID,
        "numbers",
        "read_table",
        format!("read Numbers table ({row_count}x{column_count})"),
        json!({
            "row_count": row_count,
            "column_count": column_count,
            "verified": true,
        }),
    );
    value["name"] = json!(name);
    value["rows"] = json!(rows);
    value["row_count"] = json!(row_count);
    value["column_count"] = json!(column_count);
    Ok(value)
}

fn read_table_payload(exec: &CoreToolsExecutor) -> Result<(String, Vec<Vec<Value>>), ToolError> {
    let output = exec.run_jxa(READ_SCRIPT, &[], CoreToolsExecutor::default_timeout_ms())?;
    let payload = parse_json_output(&output, "core.numbers read_table")?;
    let name = payload
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let rows_value = payload
        .get("rows")
        .and_then(Value::as_array)
        .ok_or_else(|| readback_failed("numbers readback returned no rows array"))?;
    let mut rows = Vec::with_capacity(rows_value.len());
    for row in rows_value {
        let cells = row
            .as_array()
            .ok_or_else(|| readback_failed("numbers readback returned a malformed row"))?;
        rows.push(cells.clone());
    }
    Ok((name, rows))
}

fn validate_rows(value: &Value) -> Result<Vec<Vec<Value>>, ToolError> {
    let rows = value
        .as_array()
        .filter(|rows| !rows.is_empty())
        .ok_or_else(|| invalid("input.rows: expected a non-empty 2D array"))?;
    if rows.len() > MAX_ROWS {
        return Err(invalid(format!(
            "input.rows: at most {MAX_ROWS} rows are allowed"
        )));
    }
    let mut width = None;
    let mut total = 0usize;
    let mut cleaned = Vec::with_capacity(rows.len());
    for (row_index, row) in rows.iter().enumerate() {
        let cells = row
            .as_array()
            .filter(|cells| !cells.is_empty())
            .ok_or_else(|| {
                invalid(format!(
                    "input.rows[{row_index}]: expected a non-empty array"
                ))
            })?;
        if cells.len() > MAX_COLS {
            return Err(invalid(format!(
                "input.rows[{row_index}]: at most {MAX_COLS} columns are allowed"
            )));
        }
        match width {
            None => width = Some(cells.len()),
            Some(expected) if expected != cells.len() => {
                return Err(invalid("input.rows: all rows must have the same length"));
            }
            _ => {}
        }
        total += cells.len();
        if total > MAX_CELLS {
            return Err(invalid(format!(
                "input.rows: at most {MAX_CELLS} cells are allowed"
            )));
        }
        let mut cleaned_row = Vec::with_capacity(cells.len());
        for (col_index, cell) in cells.iter().enumerate() {
            let cell = match cell {
                Value::String(text) => {
                    if text.chars().count() > MAX_CELL_CHARS {
                        return Err(invalid(format!(
                            "input.rows[{row_index}][{col_index}]: exceeds {MAX_CELL_CHARS} characters"
                        )));
                    }
                    Value::String(text.clone())
                }
                Value::Number(number) if number.as_f64().is_some_and(f64::is_finite) => {
                    Value::Number(number.clone())
                }
                Value::Bool(flag) => Value::Bool(*flag),
                _ => {
                    return Err(invalid(format!(
                        "input.rows[{row_index}][{col_index}]: expected a string, number or boolean"
                    )));
                }
            };
            cleaned_row.push(cell);
        }
        cleaned.push(cleaned_row);
    }
    Ok(cleaned)
}

fn values_match(expected: &[Vec<Value>], actual: &[Vec<Value>]) -> bool {
    expected
        .iter()
        .zip(actual)
        .all(|(expected_row, actual_row)| {
            expected_row.len() == actual_row.len()
                && expected_row
                    .iter()
                    .zip(actual_row)
                    .all(|(left, right)| match (left, right) {
                        (Value::Number(left), Value::Number(right)) => {
                            match (left.as_f64(), right.as_f64()) {
                                (Some(left), Some(right)) => (left - right).abs() < 1e-9,
                                _ => false,
                            }
                        }
                        _ => left == right || numeric_text_match(left, right),
                    })
        })
}

fn numeric_text_match(left: &Value, right: &Value) -> bool {
    match (
        left.as_str().and_then(|text| text.parse::<f64>().ok()),
        right.as_f64(),
    ) {
        (Some(left), Some(right)) => (left - right).abs() < 1e-9,
        _ => false,
    }
}
