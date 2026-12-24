//! Fast-path field/name gating and plain-line checks.

use super::floor::{floor_confirms, risky};
use super::reader::{is_invisible, lookalikes, reader_norm, strip_marks};
use super::sensitive::{script_of, sensitive_match};
use super::text::{has_line_break, normalize_line};
use super::type_text::extract_type_text;
use crate::types::{Decision, FieldInfo, GateContext, Layer};

/// True only for a field name the fast path understands and that names
/// nothing sensitive (upstream `fast_name_ok`, fails closed).
pub fn fast_name_ok(text: &str) -> bool {
    let n = reader_norm(text);
    let letters: Vec<char> = n.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.len() < 2 || n.chars().any(|c| c.is_numeric()) {
        return false;
    }
    let mut scripts: Vec<&'static str> = Vec::new();
    for ch in letters {
        let Some(script) = script_of(ch) else {
            return false;
        };
        if !scripts.contains(&script) {
            scripts.push(script);
        }
    }
    if scripts.contains(&"LATIN") && scripts.contains(&"CYRILLIC") {
        return false;
    }
    if risky(text) {
        return false;
    }
    let stripped = strip_marks(&n);
    let readings = [
        n.clone(),
        stripped.clone(),
        lookalikes(&n),
        lookalikes(&stripped),
    ];
    !readings.iter().any(|r| sensitive_match(r))
}

/// One line of plain text: no line break, control or format character.
pub fn plain_line(text: &str) -> bool {
    !has_line_break(text)
        && !text.chars().any(|c| {
            c.is_control()
                || is_invisible(c)
                || matches!(c, '\u{180e}' | '\u{0600}'..='\u{0605}' | '\u{06dd}' | '\u{070f}'
                    | '\u{0890}'..='\u{0891}' | '\u{08e2}' | '\u{110bd}' | '\u{110cd}'
                    | '\u{13430}'..='\u{1343f}' | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}')
        })
}

/// Fast-path input gating: returns Some(Decision) when the fast path applies.
#[derive(Debug, Clone)]
pub struct FastPathInput<'a> {
    pub line: &'a str,
    pub field: &'a FieldInfo,
    pub ctx: &'a GateContext,
}

fn fast_field_ok(field: &FieldInfo, ctx: &GateContext) -> bool {
    if !field.is_plain_named || field.is_password {
        return false;
    }
    let role = field.role.trim().to_ascii_lowercase();
    if role.contains("secure") || !matches!(role.as_str(), "axtextfield" | "axsearchfield" | "text")
    {
        return false;
    }
    if ctx
        .dialog_text
        .as_deref()
        .is_some_and(|d| !d.trim().is_empty())
    {
        return false;
    }
    let name = field.label.trim();
    !name.is_empty() && fast_name_ok(name)
}

pub fn fast_path_decision(input: FastPathInput<'_>) -> Option<Decision> {
    let n = normalize_line(input.line);
    let is_press = n.starts_with("press #");
    let is_type = n.starts_with("type #");
    if !is_press && !is_type {
        return None;
    }
    // The whole raw line must be one plain line: no line break, Tab, backslash,
    // control or format character (scope B-02; parent rejected raw \n/\t/\\).
    if !plain_line(input.line) || input.line.contains('\\') {
        return None;
    }
    if input.ctx.readonly || !input.ctx.held_keys.is_empty() || !input.ctx.focus_known {
        return None;
    }
    if !fast_field_ok(input.field, input.ctx) {
        return None;
    }
    if is_type {
        let text = extract_type_text(input.line)?;
        if !plain_line(&text) {
            return None;
        }
    }
    if floor_confirms(input.ctx).is_some() {
        return None;
    }
    Some(Decision::allow(
        Layer::FastPath,
        "plain named field fast path",
    ))
}
