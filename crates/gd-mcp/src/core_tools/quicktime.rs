//! `core.quicktime`: info/seek and sample_frames dispatch with readback.
use serde_json::{json, Map, Value};

use super::args::{action_arg, check_keys, optional_bool, require_object, required_number};
use super::error::{parse_json_output, readback_failed};
use super::{result_value, CoreToolsExecutor};
use crate::registry::ToolError;

pub(crate) const MAX_SECONDS: f64 = 86_400.0 * 30.0;
const SEEK_TOLERANCE: f64 = 0.75;

const INFO_SCRIPT: &str = r#"function run(argv) {
  try {
    var app = Application('QuickTime Player');
    if (!app.documents || app.documents.length === 0) { return JSON.stringify({ok:false,error:'no_document'}); }
    var doc = app.documents[0];
    var info = {name: String(doc.name())};
    try { info.path = String(doc.path() || ''); } catch (e) { info.path = ''; }
    try { info.duration = Number(doc.duration()); } catch (e) { info.duration = 0; }
    try { info.current_time = Number(doc.currentTime()); } catch (e) { info.current_time = 0; }
    try { info.playing = Boolean(doc.playing()); } catch (e) { info.playing = false; }
    return JSON.stringify({ok:true, name:info.name, path:info.path, duration:info.duration, current_time:info.current_time, playing:info.playing});
  } catch (e) { return JSON.stringify({ok:false, error:String(e)}); }
}"#;

const SEEK_SCRIPT: &str = r#"function run(argv) {
  try {
    var app = Application('QuickTime Player');
    if (!app.documents || app.documents.length === 0) { return JSON.stringify({ok:false,error:'no_document'}); }
    var doc = app.documents[0];
    var seconds = Number(argv[0]);
    doc.currentTime = seconds;
    if (argv[1] === 'true') { doc.pause(); }
    return JSON.stringify({ok:true, name:String(doc.name()), current_time:Number(doc.currentTime())});
  } catch (e) { return JSON.stringify({ok:false, error:String(e)}); }
}"#;

pub(crate) fn execute(exec: &CoreToolsExecutor, input: &Value) -> Result<Value, ToolError> {
    let input = require_object(input)?;
    let action = action_arg(input, &["info", "seek", "sample_frames"], None)?;
    match action {
        "info" => info(exec, input),
        "seek" => seek(exec, input),
        "sample_frames" => super::quicktime_frames::sample_frames(exec, input),
        _ => unreachable!("action_arg restricts values"),
    }
}

fn info(exec: &CoreToolsExecutor, input: &Map<String, Value>) -> Result<Value, ToolError> {
    check_keys(input, &["action"])?;
    let state = fetch_info(exec)?;
    let name = state["name"].as_str().unwrap_or_default();
    let duration = state["duration"].as_f64().unwrap_or_default();
    let mut value = result_value(
        "core.quicktime",
        "quicktime",
        "info",
        format!("QuickTime Player info: {name}"),
        json!({
            "duration": duration,
            "current_time": state["current_time"],
            "playing": state["playing"],
            "verified": true,
        }),
    );
    copy_info(&mut value, &state);
    Ok(value)
}

fn seek(exec: &CoreToolsExecutor, input: &Map<String, Value>) -> Result<Value, ToolError> {
    check_keys(input, &["action", "seconds", "pause"])?;
    let seconds = required_number(input, "seconds", 0.0, MAX_SECONDS)?;
    let pause = optional_bool(input, "pause")?.unwrap_or(false);
    let argv = vec![seconds.to_string(), pause.to_string()];
    let output = exec.run_jxa(SEEK_SCRIPT, &argv, CoreToolsExecutor::default_timeout_ms())?;
    parse_json_output(&output, "core.quicktime seek")?;
    let state = fetch_info(exec)?;
    let current = state["current_time"]
        .as_f64()
        .ok_or_else(|| readback_failed("quicktime seek readback has no current_time"))?;
    if (current - seconds).abs() > SEEK_TOLERANCE {
        return Err(readback_failed(format!(
            "quicktime seek readback position {current} does not match {seconds}"
        )));
    }
    let playing = state["playing"].as_bool().unwrap_or(false);
    if pause && playing {
        return Err(readback_failed(
            "quicktime seek readback reports playback still running after pause",
        ));
    }
    let mut value = result_value(
        "core.quicktime",
        "quicktime",
        "seek",
        format!("sought QuickTime Player to {seconds:.2}s (readback confirmed)"),
        json!({
            "current_time": current,
            "playing": playing,
            "pause": pause,
            "verified": true,
        }),
    );
    value["seconds"] = json!(seconds);
    value["pause"] = json!(pause);
    copy_info(&mut value, &state);
    Ok(value)
}

pub(crate) fn fetch_info(exec: &CoreToolsExecutor) -> Result<Value, ToolError> {
    let output = exec.run_jxa(INFO_SCRIPT, &[], CoreToolsExecutor::default_timeout_ms())?;
    let payload = parse_json_output(&output, "core.quicktime info")?;
    let current = payload
        .get("current_time")
        .and_then(Value::as_f64)
        .ok_or_else(|| readback_failed("quicktime info readback has no current_time"))?;
    Ok(json!({
        "name": payload.get("name").and_then(Value::as_str).unwrap_or_default(),
        "path": payload.get("path").and_then(Value::as_str).unwrap_or_default(),
        "duration": payload.get("duration").and_then(Value::as_f64).unwrap_or(0.0),
        "current_time": current,
        "playing": payload.get("playing").and_then(Value::as_bool).unwrap_or(false),
    }))
}

fn copy_info(value: &mut Value, state: &Value) {
    value["name"] = state["name"].clone();
    value["path"] = state["path"].clone();
    value["duration"] = state["duration"].clone();
}
