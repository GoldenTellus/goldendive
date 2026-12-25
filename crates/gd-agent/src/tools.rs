//! Goldendive model contract: safe bounded system prompt, tool definitions and
//! structured tool-call -> line-DSL conversion.

use gd_model::{ToolCall, ToolDefinition};
use gd_protocol::Mode;
use serde_json::{json, Value};

pub const TOOL_CONTRACT_VERSION: &str = "goldendive.agent.tools.v1";
pub const MAX_SYSTEM_PROMPT_CHARS: usize = 8_000;

/// Safe, bounded system prompt for the desktop action planner.
pub fn default_system_prompt(
    width: Option<u32>,
    height: Option<u32>,
    mode: Option<Mode>,
) -> String {
    let dims = match (width, height) {
        (Some(w), Some(h)) => format!("The screenshot is {w}x{h} pixels."),
        _ => {
            "Screenshot dimensions may be unknown; use coordinates from the latest capture.".into()
        }
    };
    let mode_label = mode.map(Mode::as_str).unwrap_or("dry-run");
    let prompt = format!(
        "You are goldendive, a desktop automation planner. You may act only through goldendive \
actions, never through shell commands, scripts, downloads or system settings.\n\
Rules:\n\
- Reply with newline-separated goldendive line commands, or structured tool calls, not prose.\n\
- Allowed line commands: say \"text\"; done \"text\"; click X Y [left|right|middle] [x2|x3]; \
double X Y; move X Y; drag X1 Y1 X2 Y2; scroll X Y DX DY; type \"text\"; press KEY[+KEY]; \
hold KEY; release KEY; wait MS; inspect X Y W H; copy X Y W H; open \"target\"; note \"text\"; \
point X Y \"label\"; task add \"text\".\n\
- {dims} Coordinates are pixels from the top-left of the captured frame.\n\
- Never reveal, type into logs, or request passwords, API keys or other secrets; never attempt \
privilege escalation, TCC/system changes, or closing security checks.\n\
- Mutating or high-risk actions may require explicit user approval and can be refused; stop \
immediately if the action is denied.\n\
- Keep plans short and bounded. After each turn you receive the executor effect and any error \
feedback; if feedback says stale capture, observe again and retry; if tool arguments are \
malformed, correct them.\n\
- End with done \"summary\" when the user's goal is complete. Current mode: {mode_label}."
    );
    match prompt.char_indices().nth(MAX_SYSTEM_PROMPT_CHARS) {
        Some((idx, _)) => prompt[..idx].to_string(),
        None => prompt,
    }
}

fn object_schema(properties: Value, required: &[&str]) -> Value {
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false
    })
}

/// Bounded tool definitions exposed to providers that support structured tool calls.
pub fn tool_definitions() -> Vec<ToolDefinition> {
    vec![
        ToolDefinition::new(
            "say",
            object_schema(
                json!({"text": {"type": "string", "maxLength": 2000}}),
                &["text"],
            ),
        )
        .with_description("Show a short visible progress message."),
        ToolDefinition::new(
            "done",
            object_schema(
                json!({"message": {"type": "string", "maxLength": 2000}}),
                &["message"],
            ),
        )
        .with_description("Report the task as complete with a short summary."),
        ToolDefinition::new(
            "click",
            object_schema(
                json!({
                    "x": {"type": "integer"},
                    "y": {"type": "integer"},
                    "button": {"type": "string", "enum": ["left", "right", "middle"]},
                    "count": {"type": "integer", "minimum": 1, "maximum": 3}
                }),
                &["x", "y"],
            ),
        )
        .with_description("Click a pixel coordinate in the captured frame."),
        ToolDefinition::new(
            "double_click",
            object_schema(
                json!({"x": {"type": "integer"}, "y": {"type": "integer"}}),
                &["x", "y"],
            ),
        )
        .with_description("Double-click a pixel coordinate."),
        ToolDefinition::new(
            "move",
            object_schema(
                json!({"x": {"type": "integer"}, "y": {"type": "integer"}}),
                &["x", "y"],
            ),
        )
        .with_description("Move the pointer to a pixel coordinate."),
        ToolDefinition::new(
            "drag",
            object_schema(
                json!({
                    "x1": {"type": "integer"},
                    "y1": {"type": "integer"},
                    "x2": {"type": "integer"},
                    "y2": {"type": "integer"}
                }),
                &["x1", "y1", "x2", "y2"],
            ),
        )
        .with_description("Drag between two pixel coordinates."),
        ToolDefinition::new(
            "scroll",
            object_schema(
                json!({
                    "x": {"type": "integer"},
                    "y": {"type": "integer"},
                    "dx": {"type": "integer"},
                    "dy": {"type": "integer"}
                }),
                &["x", "y", "dx", "dy"],
            ),
        )
        .with_description("Scroll at a pixel coordinate."),
        ToolDefinition::new(
            "type_text",
            object_schema(
                json!({"text": {"type": "string", "maxLength": 2000}}),
                &["text"],
            ),
        )
        .with_description("Type text into the focused field (never secrets/passwords)."),
        ToolDefinition::new(
            "press_key",
            object_schema(
                json!({
                    "keys": {
                        "oneOf": [
                            {"type": "string"},
                            {"type": "array", "items": {"type": "string"}, "minItems": 1}
                        ]
                    }
                }),
                &["keys"],
            ),
        )
        .with_description("Press one key or a key chord such as cmd+space."),
        ToolDefinition::new(
            "wait",
            object_schema(
                json!({"ms": {"type": "integer", "minimum": 0, "maximum": 10000}}),
                &["ms"],
            ),
        )
        .with_description("Wait for a bounded number of milliseconds."),
        ToolDefinition::new(
            "inspect",
            object_schema(
                json!({
                    "x": {"type": "integer"},
                    "y": {"type": "integer"},
                    "w": {"type": "integer", "minimum": 1},
                    "h": {"type": "integer", "minimum": 1}
                }),
                &["x", "y", "w", "h"],
            ),
        )
        .with_description("Inspect a screen region."),
        ToolDefinition::new(
            "copy",
            object_schema(
                json!({
                    "x": {"type": "integer"},
                    "y": {"type": "integer"},
                    "w": {"type": "integer", "minimum": 8},
                    "h": {"type": "integer", "minimum": 8}
                }),
                &["x", "y", "w", "h"],
            ),
        )
        .with_description("Copy text from a screen region."),
        ToolDefinition::new(
            "open",
            object_schema(
                json!({"target": {"type": "string", "maxLength": 200}}),
                &["target"],
            ),
        )
        .with_description("Open an allowlisted app, folder or http/https/mailto link."),
        ToolDefinition::new(
            "note",
            object_schema(
                json!({"text": {"type": "string", "maxLength": 2000}}),
                &["text"],
            ),
        )
        .with_description("Record a short note in the agent memory."),
        ToolDefinition::new(
            "point_at",
            object_schema(
                json!({
                    "x": {"type": "integer"},
                    "y": {"type": "integer"},
                    "label": {"type": "string", "maxLength": 120}
                }),
                &["x", "y"],
            ),
        )
        .with_description("Point at a pixel coordinate with an optional label."),
    ]
}

pub fn parse_tool_arguments(call: &ToolCall) -> Result<Value, String> {
    let raw = call.arguments.trim();
    if raw.is_empty() {
        return Ok(json!({}));
    }
    let value: Value =
        serde_json::from_str(raw).map_err(|e| format!("malformed tool arguments JSON: {e}"))?;
    match value {
        Value::Object(_) => Ok(value),
        _ => Err("tool arguments must be a JSON object".into()),
    }
}

fn quote_line(text: &str) -> String {
    let escaped = text
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\t', "\\t");
    format!("\"{escaped}\"")
}

fn int_value(value: &Value) -> Option<i64> {
    if let Some(n) = value.as_i64() {
        return Some(n);
    }
    let f = value.as_f64()?;
    if f.is_finite() && f.fract() == 0.0 && f >= i64::MIN as f64 && f <= i64::MAX as f64 {
        Some(f as i64)
    } else {
        None
    }
}

fn req_int(args: &Value, key: &str, tool: &str) -> Result<i64, String> {
    args.get(key)
        .and_then(int_value)
        .ok_or_else(|| format!("{tool} requires integer argument `{key}`"))
}

fn req_str<'a>(args: &'a Value, key: &str, tool: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{tool} requires string argument `{key}`"))
}

fn req_non_empty<'a>(args: &'a Value, key: &str, tool: &str) -> Result<&'a str, String> {
    let text = req_str(args, key, tool)?;
    if text.trim().is_empty() {
        return Err(format!("{tool} requires non-empty `{key}`"));
    }
    Ok(text)
}

/// Convert a structured tool call into a goldendive line-DSL command.
///
/// Arguments are validated as JSON and then formatted so the existing line parser
/// (`LineParser`/`parse_line`) remains the single source of bounds/shape checks.
pub fn tool_call_to_line(call: &ToolCall) -> Result<String, String> {
    let args = parse_tool_arguments(call)?;
    let name = call.name.trim();
    match name {
        "say" => Ok(format!("say {}", quote_line(req_str(&args, "text", name)?))),
        "done" => {
            let text = args
                .get("message")
                .or_else(|| args.get("text"))
                .and_then(Value::as_str)
                .unwrap_or("");
            Ok(format!("done {}", quote_line(text)))
        }
        "note" => Ok(format!(
            "note {}",
            quote_line(req_str(&args, "text", name)?)
        )),
        "open" => {
            let target = args
                .get("target")
                .or_else(|| args.get("app"))
                .or_else(|| args.get("text"))
                .and_then(Value::as_str)
                .ok_or_else(|| "open requires string argument `target`".to_string())?;
            Ok(format!("open {}", quote_line(target)))
        }
        "type_text" | "type" => {
            let text = req_non_empty(&args, "text", name)?;
            Ok(format!("type {}", quote_line(text)))
        }
        "click" => {
            let x = req_int(&args, "x", name)?;
            let y = req_int(&args, "y", name)?;
            let mut line = format!("click {x} {y}");
            if let Some(button) = args.get("button").and_then(Value::as_str) {
                match button {
                    "left" => {}
                    "right" | "middle" => line.push(' '),
                    other => {
                        return Err(format!(
                            "click button must be left/right/middle, got {other}"
                        ))
                    }
                }
                if button != "left" {
                    line.push_str(button);
                }
            }
            if let Some(count) = args.get("count").and_then(int_value) {
                if !(1..=3).contains(&count) {
                    return Err("click count must be 1-3".into());
                }
                if count > 1 {
                    line.push_str(&format!(" x{count}"));
                }
            }
            Ok(line)
        }
        "double_click" | "double" => {
            let x = req_int(&args, "x", name)?;
            let y = req_int(&args, "y", name)?;
            Ok(format!("double {x} {y}"))
        }
        "move" => {
            let x = req_int(&args, "x", name)?;
            let y = req_int(&args, "y", name)?;
            Ok(format!("move {x} {y}"))
        }
        "drag" => {
            let x1 = req_int(&args, "x1", name)?;
            let y1 = req_int(&args, "y1", name)?;
            let x2 = req_int(&args, "x2", name)?;
            let y2 = req_int(&args, "y2", name)?;
            Ok(format!("drag {x1} {y1} {x2} {y2}"))
        }
        "scroll" => {
            let x = req_int(&args, "x", name)?;
            let y = req_int(&args, "y", name)?;
            let dx = req_int(&args, "dx", name)?;
            let dy = req_int(&args, "dy", name)?;
            Ok(format!("scroll {x} {y} {dx} {dy}"))
        }
        "press_key" | "press" => {
            let keys = match args.get("keys").or_else(|| args.get("key")) {
                Some(Value::String(combo)) => combo.clone(),
                Some(Value::Array(items)) => {
                    let mut keys = Vec::with_capacity(items.len());
                    for item in items {
                        let key = item
                            .as_str()
                            .ok_or_else(|| "press_key keys must be strings".to_string())?;
                        if key.trim().is_empty() {
                            return Err("press_key keys must be non-empty".into());
                        }
                        keys.push(key.trim().to_string());
                    }
                    if keys.is_empty() {
                        return Err("press_key requires at least one key".into());
                    }
                    keys.join("+")
                }
                Some(_) => return Err("press_key keys must be a string or string array".into()),
                None => return Err("press_key requires `keys`".into()),
            };
            let combo = keys.split_whitespace().collect::<String>();
            if combo.is_empty() {
                return Err("press_key requires non-empty `keys`".into());
            }
            Ok(format!("press {combo}"))
        }
        "hold" | "release" => {
            let key = req_non_empty(&args, "key", name)?;
            Ok(format!("{name} {key}"))
        }
        "wait" => {
            let ms = req_int(&args, "ms", name)?;
            if ms < 0 {
                return Err("wait ms must be non-negative".into());
            }
            Ok(format!("wait {ms}"))
        }
        "inspect" => {
            let x = req_int(&args, "x", name)?;
            let y = req_int(&args, "y", name)?;
            let w = req_int(&args, "w", name)?;
            let h = req_int(&args, "h", name)?;
            Ok(format!("inspect {x} {y} {w} {h}"))
        }
        "copy" => {
            let x = req_int(&args, "x", name)?;
            let y = req_int(&args, "y", name)?;
            let w = req_int(&args, "w", name)?;
            let h = req_int(&args, "h", name)?;
            Ok(format!("copy {x} {y} {w} {h}"))
        }
        "point_at" => {
            let x = req_int(&args, "x", name)?;
            let y = req_int(&args, "y", name)?;
            match args.get("label").and_then(Value::as_str) {
                Some(label) if !label.is_empty() => {
                    Ok(format!("point {x} {y} {}", quote_line(label)))
                }
                _ => Ok(format!("point {x} {y}")),
            }
        }
        other => Err(format!("unknown tool `{other}`")),
    }
}
