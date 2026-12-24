//! Rust port of `src/action-result.js`.
//!
//! Ported from OpenSkydive `src/action-result.js` (MIT, d4d9796d); behavior is checked by
//! rust-anything `diff` / `gate` against recorded cases.

#![forbid(unsafe_code)]

use serde_json::{Map, Value};

use crate::js;

type R = Result<Value, String>;

const EFFECTS: &str = "confirmed|partial|unverifiable|suspected_noop|refused";
const WORDS: &str = "needs-focus|permission|screen-locked|high-risk|refused|not opened";
const NOOP_WORDS: &str = "nothing changed|did not accept|no change";
const ABORT_WORDS: &str = "interrupted after |partial/corrupted|landed partial";
const COVERED_HINT: &str =
    "target point was covered by another window; verify with observe or uncover the window";
const KEY_HINT: &str = "keys have no readback; verify with a wait or observe";
const PARTIAL_HINT: &str = "observe the app before retrying so partial input is not duplicated";
const QUIT_HINT: &str = "app may have a confirmation dialog open; observe it";
const NOT_MET_HINT: &str = "observe the app to inspect current state before retrying";

fn undef(v: &Value) -> bool {
    js::is_undefined(v)
}

fn nullish(v: &Value) -> bool {
    v.is_null() || undef(v)
}

fn vs(text: &str) -> Value {
    Value::String(text.into())
}

fn s(text: &str) -> Option<Value> {
    Some(vs(text))
}

/// A JS object's own properties, unwrapping `$object`. Primitives and arrays have none.
fn inner_map(o: &Map<String, Value>) -> Option<&Map<String, Value>> {
    o.get("$object")
        .filter(|_| o.len() == 1)
        .and_then(Value::as_object)
}

fn obj_map(v: &Value) -> Option<&Map<String, Value>> {
    let o = v.as_object()?;
    if let Some(inner) = inner_map(o) {
        return Some(inner);
    }
    (o.len() != 1 || !(undef(v) || o.contains_key("$num"))).then_some(o)
}

fn num_str(v: &Value) -> Option<String> {
    let int = v.as_i64().map(|x| x.to_string());
    let uint = v.as_u64().map(|x| x.to_string());
    let float = v.as_f64().map(js::number_to_string);
    int.or(uint)
        .or(float)
        .or_else(|| js::as_number(v).map(js::number_to_string))
}

fn eq_str(v: &Value, text: &str) -> bool {
    v.as_str() == Some(text)
}

fn effect_of(v: &Value) -> Option<&'static str> {
    let text = v.as_str()?;
    EFFECTS.split('|').find(|name| *name == text)
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) => true,
        Value::Object(_) if undef(v) => false,
        Value::Object(_) => js::as_number(v).is_none_or(|x| x != 0.0 && !x.is_nan()),
    }
}

fn js_text_or_empty(v: &Value) -> String {
    if nullish(v) { String::new() } else { js_str(v) }
}

/// JS `String(value)`.
fn js_str(v: &Value) -> String {
    if undef(v) {
        return "undefined".into();
    }
    if v.is_null() {
        return "null".into();
    }
    if let Some(number) = num_str(v) {
        return number;
    }
    match v {
        Value::Bool(b) => b.to_string(),
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .map(js_text_or_empty)
            .collect::<Vec<_>>()
            .join(","),
        _ => "[object Object]".into(),
    }
}

/// JS `JSON.stringify(value)`; `None` is `undefined`.
fn json_item(v: &Value) -> String {
    json_write(v).unwrap_or_else(|| "null".into())
}

fn json_write(v: &Value) -> Option<String> {
    if undef(v) {
        return None;
    }
    if let Some(number) = num_str(v) {
        let finite = js::as_number(v).is_some_and(f64::is_finite);
        return Some(if finite { number } else { "null".into() });
    }
    Some(match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::String(s) => serde_json::to_string(s).unwrap_or_default(),
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(json_item).collect();
            format!("[{}]", parts.join(","))
        }
        Value::Object(o) => {
            let m = inner_map(o).unwrap_or(o);
            let parts: Vec<String> = m
                .iter()
                .filter_map(|(k, x)| {
                    let k = serde_json::to_string(k).unwrap_or_default();
                    json_write(x).map(|w| format!("{k}:{w}"))
                })
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        _ => "null".into(),
    })
}

fn prop(v: &Value, key: &str) -> R {
    if nullish(v) {
        return Err("TypeError: cannot read property".into());
    }
    let value = match v {
        Value::String(s) if key == "length" => Some(Value::from(s.encode_utf16().count())),
        Value::Array(a) if key == "length" => Some(Value::from(a.len())),
        _ => obj_map(v).and_then(|o| o.get(key)).cloned(),
    };
    Ok(value.unwrap_or_else(js::undefined))
}

/// `v?.[key]`: `None` when `v` is null or undefined.
fn opt_prop(v: &Value, key: &str) -> Result<Option<Value>, String> {
    if nullish(v) {
        return Ok(None);
    }
    prop(v, key).map(Some)
}

fn has_prop(v: &Value, key: &str) -> Result<bool, String> {
    match v {
        _ if nullish(v) => Err("TypeError: cannot use in".into()),
        Value::Array(_) => Ok(key == "fill" || key == "shift"),
        _ => match obj_map(v) {
            Some(o) => Ok(o.contains_key(key)),
            None => Err("TypeError: cannot use in".into()),
        },
    }
}

fn mk(effect: &str, route: Option<Value>, ev: Option<Value>, hint: Option<Value>) -> Value {
    let mut out = Map::new();
    out.insert("effect".into(), Value::String(effect.into()));
    for (key, value) in [("route", route), ("evidence", ev), ("hint", hint)] {
        if let Some(v) = value.filter(truthy) {
            out.insert(key.into(), Value::String(js_str(&v)));
        }
    }
    Value::Object(out)
}

fn word_any(lower: &str, words: &str) -> bool {
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    words.split('|').any(|w| {
        lower.match_indices(w).any(|(i, _)| {
            (i == 0 || !is_word(lower.as_bytes()[i - 1]))
                && (i + w.len() == lower.len() || !is_word(lower.as_bytes()[i + w.len()]))
        })
    })
}

fn not_met_ms(lower: &str) -> bool {
    lower.match_indices("not met in ").any(|(i, _)| {
        let rest = &lower[i + "not met in ".len()..];
        let digits = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
        digits > 0 && rest[digits..].starts_with(" ms")
    })
}

fn has_any(haystack: &str, patterns: &str) -> bool {
    patterns.split('|').any(|p| haystack.contains(p))
}

fn hint_for_error(lower: &str) -> Option<&'static str> {
    const HINTS: [&str; 4] = [
        "needs-focus:target requires foreground focus or an accessible control",
        "permission:grant the required OS permission in OpenSkydive onboarding/settings",
        "screen-locked:unlock the desktop session before acting",
        "nothing changed:check that the intended tool or control is active via observe",
    ];
    let hit = HINTS.iter().find_map(|h| {
        let (key, hint) = h.split_once(':')?;
        lower.contains(key).then_some(hint)
    });
    hit.or_else(|| not_met_ms(lower).then_some(NOT_MET_HINT))
}

/// Port of `actionResult` (`src/action-result.js:9`).
pub fn action_result(arg0: Value) -> R {
    if arg0.is_null() {
        return Err("TypeError: cannot destructure null".into());
    }
    let empty = Map::new();
    let m = obj_map(&arg0).unwrap_or(&empty);
    let effect = m.get("effect");
    let effect = effect.and_then(effect_of).unwrap_or("unverifiable");
    let route = m.get("route").cloned();
    let ev = m.get("evidence").cloned();
    let hint = m.get("hint").cloned();
    Ok(mk(effect, route, ev, hint))
}

/// Port of `fromHelperReply` (`src/action-result.js:19`).
pub fn from_helper_reply(op: Value, r: Option<Value>) -> R {
    let empty = Map::new();
    let m = match &r {
        None => &empty,
        Some(v) if nullish(v) => &empty,
        Some(v) => obj_map(v).unwrap_or(&empty),
    };
    let route = match m.get("route") {
        Some(v) if !nullish(v) => Some(v.clone()),
        _ if m.get("focusTaken").is_some_and(truthy) => Some(vs("brief-focus")),
        _ => None,
    };
    if let Some(eff) = m.get("effect").and_then(effect_of) {
        let ev = m.get("evidence").cloned();
        let hint = m.get("hint").cloned();
        return Ok(mk(eff, route, ev, hint));
    }
    if let Some(covered) = m.get("covered").filter(|v| truthy(v)) {
        let ev = s(&js_str(covered));
        return Ok(mk("suspected_noop", route, ev, s(COVERED_HINT)));
    }
    if m.get("verified") == Some(&Value::Bool(true)) {
        return Ok(mk("confirmed", route, s("ax readback matched"), None));
    }
    if let Some(chose) = m.get("chose").filter(|v| truthy(v)) {
        let rendered = json_write(chose).unwrap_or_else(|| "undefined".into());
        let route = route.or_else(|| s("ax"));
        let ev = s(&format!("chose {rendered}"));
        return Ok(mk("confirmed", route, ev, None));
    }
    if let Some(Value::Array(items)) = m.get("items") {
        let ev = format!("listed {} menu item(s)", items.len());
        return Ok(mk("confirmed", route.or_else(|| s("ax")), s(&ev), None));
    }
    if eq_str(&op, "key") {
        return Ok(mk("unverifiable", route, None, s(KEY_HINT)));
    }
    Ok(mk("unverifiable", route, None, None))
}

/// Port of `resultForStep` (`src/action-result.js:52`).
pub fn result_for_step(step: Value, note: Value, exec_result: Value) -> R {
    if truthy(&prop(&step, "wait")?) {
        return Ok(mk("confirmed", s("wait"), Some(note), None));
    }
    if truthy(&exec_result) && effect_of(&prop(&exec_result, "effect")?).is_some() {
        return Ok(exec_result);
    }
    if has_prop(&step, "quit")? {
        let text = note.as_str().unwrap_or("");
        let running = text.to_ascii_lowercase().contains("still running");
        let hint = running.then(|| vs(QUIT_HINT));
        let effect = if running { "partial" } else { "confirmed" };
        return Ok(mk(effect, s("quit"), Some(note), hint));
    }
    if has_prop(&step, "draw")? {
        return Ok(mk("confirmed", s("front-mouse"), Some(note), None));
    }
    for key in ["fill", "write", "chart", "note", "icon"] {
        if has_prop(&step, key)? {
            return Ok(mk("confirmed", s("excel-script"), Some(note), None));
        }
    }
    for key in ["shift", "jianying"] {
        if has_prop(&step, key)? {
            return Ok(mk("confirmed", s("closed-loop"), Some(note), None));
        }
    }
    if has_prop(&step, "locate_click")? {
        let route = opt_prop(&exec_result, "route")?;
        let route = route
            .filter(|v| !nullish(v))
            .unwrap_or_else(|| vs("vision"));
        return Ok(mk("unverifiable", Some(route), Some(note), None));
    }
    let route = opt_prop(&exec_result, "route")?;
    Ok(mk("unverifiable", route, None, None))
}

/// Port of `resultForError` (`src/action-result.js:78`).
pub fn result_for_error(err: Value, arg1: Value) -> R {
    if arg1.is_null() {
        return Err("TypeError: cannot destructure null".into());
    }
    let opts = if undef(&arg1) { None } else { obj_map(&arg1) };
    let refused = opts.and_then(|m| m.get("refused")).is_some_and(truthy);
    let aborted = opts.and_then(|m| m.get("aborted")).is_some_and(truthy);
    let msg = if nullish(&err) {
        String::new()
    } else {
        let text = prop(&err, "message")?;
        js_str(if nullish(&text) { &err } else { &text })
    };
    let lower = msg.to_ascii_lowercase();
    let hint = hint_for_error(&lower).and_then(s);
    let ev = Some(vs(&msg));
    if refused || word_any(&lower, WORDS) {
        return Ok(mk("refused", None, ev, hint));
    }
    if aborted || has_any(&lower, ABORT_WORDS) {
        return Ok(mk("partial", None, ev, s(PARTIAL_HINT)));
    }
    if has_any(&lower, NOOP_WORDS) || not_met_ms(&lower) {
        return Ok(mk("suspected_noop", None, ev, hint));
    }
    Ok(mk("unverifiable", None, ev, None))
}

/// Port of `summarizeEffects` (`src/action-result.js:102`).
pub fn summarize_effects(events: Value) -> R {
    if undef(&events) || !truthy(&prop(&events, "length")?) {
        return Ok(vs("confirmed"));
    }
    let Value::Array(items) = &events else {
        return Err("TypeError: events.map is not a function".into());
    };
    let effects = items
        .iter()
        .map(|e| prop(e, "effect"))
        .collect::<Result<Vec<_>, _>>()?;
    for effect in ["refused", "partial", "suspected_noop", "confirmed"] {
        if effects.iter().any(|v| eq_str(v, effect)) {
            return Ok(vs(effect));
        }
    }
    Ok(vs("unverifiable"))
}

/// Port of `stepNote` (`src/action-result.js:115`).
pub fn step_note(e: Value) -> R {
    if nullish(&e) {
        return Ok(js::undefined());
    }
    let effect = prop(&e, "effect")?;
    let ev = prop(&e, "evidence")?;
    if eq_str(&effect, "suspected_noop") && truthy(&ev) {
        let note = prop(&e, "note")?;
        let hint = prop(&e, "hint")?;
        let mut out = format!("{}, but it had no effect: {}", js_str(&note), js_str(&ev));
        if truthy(&hint) {
            out.push_str(&format!(" ({})", js_str(&hint)));
        }
        return Ok(vs(&out));
    }
    if eq_str(&effect, "confirmed") && js_text_or_empty(&ev).starts_with("chose the menu item") {
        let note = prop(&e, "note")?;
        return Ok(vs(&format!("{}: {}", js_str(&note), js_str(&ev))));
    }
    prop(&e, "note")
}
