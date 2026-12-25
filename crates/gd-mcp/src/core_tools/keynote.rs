//! `core.keynote`: update the active slide chart with readback.
use serde_json::{json, Map, Value};

use super::args::{action_arg, check_keys, require_object, required_str};
use super::error::{invalid, parse_json_output, readback_failed};
use super::{result_value, CoreToolsExecutor};
use crate::registry::ToolError;

const ACTION_ID: &str = "core.keynote";
const CHART_TYPES: [&str; 6] = ["bar", "column", "line", "pie", "area", "scatter"];

const UPDATE_SCRIPT: &str = r#"function run(argv) {
  try {
    var app = Application('Keynote');
    if (!app.documents || app.documents.length === 0) { return JSON.stringify({ok:false,error:'no_document'}); }
    var doc = app.documents[0];
    if (!doc.slides || doc.slides.length === 0) { return JSON.stringify({ok:false,error:'no_chart'}); }
    var slide = doc.slides[0];
    if (!slide.charts || slide.charts.length === 0) { return JSON.stringify({ok:false,error:'no_chart'}); }
    var chart = slide.charts[0];
    var names = {bar:'bar chart', column:'column chart', line:'line chart', pie:'pie chart', area:'area chart', scatter:'scatter chart'};
    chart.chartType = names[argv[0]];
    var legend = JSON.parse(argv[1]);
    if (typeof legend === 'boolean' || typeof legend === 'string') { chart.legend = legend; }
    return JSON.stringify({ok:true, chart_type: argv[0]});
  } catch (e) { return JSON.stringify({ok:false, error:String(e)}); }
}"#;

const READ_SCRIPT: &str = r#"function run(argv) {
  try {
    var app = Application('Keynote');
    if (!app.documents || app.documents.length === 0) { return JSON.stringify({ok:false,error:'no_document'}); }
    var doc = app.documents[0];
    if (!doc.slides || doc.slides.length === 0) { return JSON.stringify({ok:false,error:'no_chart'}); }
    var slide = doc.slides[0];
    if (!slide.charts || slide.charts.length === 0) { return JSON.stringify({ok:false,error:'no_chart'}); }
    var chart = slide.charts[0];
    return JSON.stringify({ok:true, chart_type: String(chart.chartType()), legend: chart.legend()});
  } catch (e) { return JSON.stringify({ok:false, error:String(e)}); }
}"#;

pub(crate) fn execute(exec: &CoreToolsExecutor, input: &Value) -> Result<Value, ToolError> {
    let input = require_object(input)?;
    action_arg(input, &["update_chart"], None)?;
    check_keys(input, &["action", "chart_type", "legend"])?;
    let chart_type = required_str(input, "chart_type", 16)?;
    if !CHART_TYPES.contains(&chart_type) {
        return Err(invalid(
            "input.chart_type: expected bar, column, line, pie, area or scatter",
        ));
    }
    let legend = parse_legend(input)?;
    let legend_json = serde_json::to_string(&legend).unwrap_or_else(|_| "null".into());
    let argv = vec![chart_type.to_string(), legend_json];
    let output = exec.run_jxa(
        UPDATE_SCRIPT,
        &argv,
        CoreToolsExecutor::default_timeout_ms(),
    )?;
    parse_json_output(&output, "core.keynote update_chart")?;
    let readback_output =
        exec.run_jxa(READ_SCRIPT, &[], CoreToolsExecutor::default_timeout_ms())?;
    let readback = parse_json_output(&readback_output, "core.keynote readback")?;
    let actual_type = readback
        .get("chart_type")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !chart_type_matches(chart_type, actual_type) {
        return Err(readback_failed(format!(
            "keynote readback chart type '{actual_type}' does not match '{chart_type}'"
        )));
    }
    let actual_legend = readback.get("legend").cloned().unwrap_or(Value::Null);
    if !legend.is_null() && !legend_matches(&legend, &actual_legend) {
        return Err(readback_failed(
            "keynote readback legend does not match the requested legend",
        ));
    }
    let mut value = result_value(
        ACTION_ID,
        "keynote",
        "update_chart",
        format!("updated chart to {chart_type} (readback confirmed)"),
        json!({
            "chart_type": actual_type,
            "legend": actual_legend,
            "verified": true,
        }),
    );
    value["chart_type"] = json!(chart_type);
    value["legend"] = legend;
    Ok(value)
}

fn parse_legend(input: &Map<String, Value>) -> Result<Value, ToolError> {
    match input.get("legend") {
        None | Some(Value::Null) => Ok(Value::Null),
        Some(Value::Bool(flag)) => Ok(Value::Bool(*flag)),
        Some(Value::String(text)) => {
            if text.chars().count() > 100 || text.chars().any(char::is_control) {
                return Err(invalid(
                    "input.legend: expected at most 100 plain characters",
                ));
            }
            Ok(Value::String(text.clone()))
        }
        Some(_) => Err(invalid("input.legend: expected a boolean or string")),
    }
}

fn chart_type_matches(expected: &str, actual: &str) -> bool {
    let actual = actual.to_ascii_lowercase();
    actual == expected || actual.contains(expected)
}

fn legend_matches(expected: &Value, actual: &Value) -> bool {
    match (expected, actual) {
        (Value::Bool(left), Value::Bool(right)) => left == right,
        (Value::String(left), Value::String(right)) => left == right,
        _ => false,
    }
}
