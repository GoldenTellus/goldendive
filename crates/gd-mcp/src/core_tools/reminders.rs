//! `core.reminders`: add/list/complete via static JXA with readback fetch.
use serde_json::{json, Value};

use super::args::{
    action_arg, check_keys, optional_str, optional_text, require_object, required_str,
};
use super::error::{invalid, parse_json_output, readback_failed};
use super::{result_value, CoreToolsExecutor};
use crate::registry::ToolError;

const ACTION_ID: &str = "core.reminders";
const DEFAULT_LIST: &str = "Reminders";

const LIST_SCRIPT: &str = r#"function run(argv) {
  try {
    var app = Application('Reminders');
    var listName = argv[0];
    var lists = app.lists.whose({name: listName});
    if (!lists || lists.length === 0) { return JSON.stringify({ok:false,error:'not_found'}); }
    var reminders = lists[0].reminders();
    var out = [];
    for (var i = 0; i < reminders.length && i < 200; i++) {
      var r = reminders[i];
      var item = {id: String(r.id()), name: String(r.name()), completed: Boolean(r.completed())};
      try { var due = r.dueDate(); if (due) { item.due = due.toISOString(); } } catch (e) {}
      out.push(item);
    }
    return JSON.stringify({ok:true, reminders: out, count: out.length});
  } catch (e) { return JSON.stringify({ok:false, error:String(e)}); }
}"#;

const ADD_SCRIPT: &str = r#"function run(argv) {
  try {
    var app = Application('Reminders');
    var lists = app.lists.whose({name: argv[0]});
    if (!lists || lists.length === 0) { return JSON.stringify({ok:false,error:'not_found'}); }
    var props = {name: argv[1], body: argv[2]};
    if (argv[3]) {
      var due = new Date(argv[3]);
      if (!isNaN(due.getTime())) { props.dueDate = due; props.remindMeDate = due; }
    }
    var reminder = app.Reminder(props);
    lists[0].reminders.push(reminder);
    var matches = lists[0].reminders.whose({name: argv[1]})();
    if (!matches || matches.length === 0) { return JSON.stringify({ok:false,error:'readback_failed'}); }
    return JSON.stringify({ok:true, id: String(matches[0].id()), name: String(matches[0].name())});
  } catch (e) { return JSON.stringify({ok:false, error:String(e)}); }
}"#;

const COMPLETE_SCRIPT: &str = r#"function run(argv) {
  try {
    var app = Application('Reminders');
    var lists = app.lists.whose({name: argv[0]});
    if (!lists || lists.length === 0) { return JSON.stringify({ok:false,error:'not_found'}); }
    var matches = lists[0].reminders.whose({name: argv[1]})();
    if (!matches || matches.length === 0) { return JSON.stringify({ok:false,error:'not_found'}); }
    var target = matches[0];
    var id = String(target.id());
    target.completed = true;
    return JSON.stringify({ok:true, id: id, name: String(target.name())});
  } catch (e) { return JSON.stringify({ok:false, error:String(e)}); }
}"#;

pub(crate) fn execute(exec: &CoreToolsExecutor, input: &Value) -> Result<Value, ToolError> {
    let input = require_object(input)?;
    let action = action_arg(input, &["add", "list", "complete"], None)?;
    match action {
        "add" => add(exec, input),
        "list" => list(exec, input),
        "complete" => complete(exec, input),
        _ => unreachable!("action_arg restricts values"),
    }
}

fn add(
    exec: &CoreToolsExecutor,
    input: &serde_json::Map<String, Value>,
) -> Result<Value, ToolError> {
    check_keys(
        input,
        &["action", "title", "list", "notes", "due_date", "due_time"],
    )?;
    let title = required_str(input, "title", 200)?;
    let list = optional_str(input, "list", 100)?.unwrap_or(DEFAULT_LIST);
    let notes = optional_text(input, "notes", 2000)?.unwrap_or_default();
    let due_date = optional_str(input, "due_date", 10)?;
    let due_time = optional_str(input, "due_time", 5)?;
    if let Some(date) = due_date {
        validate_date(date)?;
    }
    if let Some(time) = due_time {
        if due_date.is_none() {
            return Err(invalid("input.due_time: requires due_date"));
        }
        validate_time(time)?;
    }
    let due = due_date.map(|date| {
        let time = due_time.unwrap_or("00:00");
        format!("{date}T{time}:00")
    });
    let argv = vec![
        list.to_string(),
        title.to_string(),
        notes.to_string(),
        due.clone().unwrap_or_default(),
    ];
    let output = exec.run_jxa(ADD_SCRIPT, &argv, CoreToolsExecutor::default_timeout_ms())?;
    let created = parse_json_output(&output, "core.reminders add")?;
    let id = string_field(&created, "id", "core.reminders add")?;
    let readback = fetch_list(exec, list)?;
    let found = readback
        .iter()
        .any(|item| item["id"].as_str() == Some(id.as_str()));
    if !found {
        return Err(readback_failed(
            "reminders add readback did not find the new item",
        ));
    }
    let mut value = result_value(
        ACTION_ID,
        "reminders",
        "add",
        format!("reminder added to {list} (readback confirmed)"),
        json!({"found": true, "id": id, "name": title, "verified": true}),
    );
    value["title"] = json!(title);
    value["list"] = json!(list);
    value["id"] = json!(id);
    value["due_date"] = json!(due_date);
    value["due_time"] = json!(due_time);
    value["notes_provided"] = json!(!notes.is_empty());
    Ok(value)
}

fn list(
    exec: &CoreToolsExecutor,
    input: &serde_json::Map<String, Value>,
) -> Result<Value, ToolError> {
    check_keys(input, &["action", "list"])?;
    let list = optional_str(input, "list", 100)?.unwrap_or(DEFAULT_LIST);
    let reminders = fetch_list(exec, list)?;
    let count = reminders.len();
    let mut value = result_value(
        ACTION_ID,
        "reminders",
        "list",
        format!("listed {count} reminder(s) in {list}"),
        json!({"count": count, "verified": true}),
    );
    value["list"] = json!(list);
    value["reminders"] = Value::Array(reminders);
    value["count"] = json!(count);
    Ok(value)
}

fn complete(
    exec: &CoreToolsExecutor,
    input: &serde_json::Map<String, Value>,
) -> Result<Value, ToolError> {
    check_keys(input, &["action", "title", "list"])?;
    let title = required_str(input, "title", 200)?;
    let list = optional_str(input, "list", 100)?.unwrap_or(DEFAULT_LIST);
    let argv = vec![list.to_string(), title.to_string()];
    let output = exec.run_jxa(
        COMPLETE_SCRIPT,
        &argv,
        CoreToolsExecutor::default_timeout_ms(),
    )?;
    let completed = parse_json_output(&output, "core.reminders complete")?;
    let id = string_field(&completed, "id", "core.reminders complete")?;
    let readback = fetch_list(exec, list)?;
    let item = readback
        .iter()
        .find(|item| item["id"].as_str() == Some(id.as_str()))
        .ok_or_else(|| readback_failed("reminders complete readback did not find the item"))?;
    if item["completed"].as_bool() != Some(true) {
        return Err(readback_failed(
            "reminders complete readback reports the item is still incomplete",
        ));
    }
    let mut value = result_value(
        ACTION_ID,
        "reminders",
        "complete",
        format!("reminder completed in {list} (readback confirmed)"),
        json!({"completed": true, "id": id, "verified": true}),
    );
    value["title"] = json!(title);
    value["list"] = json!(list);
    value["id"] = json!(id);
    value["completed"] = json!(true);
    Ok(value)
}

fn fetch_list(exec: &CoreToolsExecutor, list: &str) -> Result<Vec<Value>, ToolError> {
    let output = exec.run_jxa(
        LIST_SCRIPT,
        &[list.to_string()],
        CoreToolsExecutor::default_timeout_ms(),
    )?;
    let payload = parse_json_output(&output, "core.reminders readback")?;
    let reminders = payload
        .get("reminders")
        .and_then(Value::as_array)
        .ok_or_else(|| readback_failed("reminders readback returned no reminders array"))?;
    Ok(reminders.clone())
}

fn string_field(value: &Value, key: &str, what: &str) -> Result<String, ToolError> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| readback_failed(format!("{what}: missing {key} in readback")))
}

fn validate_date(date: &str) -> Result<(), ToolError> {
    let bytes = date.as_bytes();
    let shape_ok = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit());
    if !shape_ok {
        return Err(invalid("input.due_date: expected YYYY-MM-DD"));
    }
    let month = date[5..7].parse::<u32>().unwrap_or(0);
    let day = date[8..10].parse::<u32>().unwrap_or(0);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return Err(invalid("input.due_date: invalid calendar date"));
    }
    Ok(())
}

fn validate_time(time: &str) -> Result<(), ToolError> {
    let bytes = time.as_bytes();
    let shape_ok = bytes.len() == 5
        && bytes[2] == b':'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 2 || b.is_ascii_digit());
    if !shape_ok {
        return Err(invalid("input.due_time: expected HH:MM"));
    }
    let hour = time[0..2].parse::<u32>().unwrap_or(99);
    let minute = time[3..5].parse::<u32>().unwrap_or(99);
    if hour > 23 || minute > 59 {
        return Err(invalid("input.due_time: invalid time"));
    }
    Ok(())
}
