//! Draw lines: shapes, ink and the answer card (StarDive `draw.py::parse`).

mod format;
mod frame;
mod geometry;
mod mdlinks;
mod options;
mod parse;
mod secret;
mod text;
mod tokens;

use serde_json::Value;

pub(super) use format::format_line;
pub(super) use frame::to_frame;
#[cfg(test)]
pub(super) use mdlinks::strip_links;
pub(super) use parse::parse;
#[cfg(test)]
pub(super) use secret::asks_for_secret;

pub(super) const SHAPES: &[&str] = &[
    "box",
    "highlight",
    "circle",
    "ellipse",
    "line",
    "arrow",
    "stroke",
    "step",
    "label",
    "card",
    "text",
    "pen",
    "marker",
    "erase",
    "answer",
];

pub(super) const ELEMENT_SHAPES: &[&str] = &[
    "box",
    "highlight",
    "circle",
    "ellipse",
    "arrow",
    "step",
    "label",
    "card",
    "answer",
];

pub(super) const MAX_LABEL: usize = 120;
pub(super) const MAX_TEXT: usize = 120;
pub(super) const MAX_CARD: usize = 600;
pub(super) const MAX_ANSWER: usize = 4000;
pub(super) const MAX_STROKE_POINTS: usize = 48;
pub(super) const MAX_INK_MOVES: usize = 64;
pub(super) const MAX_STEP: i64 = 99;
pub(super) const MAX_WIDTH: i64 = 24;
pub(super) const MIN_SPEED: i64 = 50;
pub(super) const MAX_SPEED: i64 = 4000;
pub(super) const MIN_ALPHA: i64 = 0x40;

pub(super) const COLORS: &[&str] = &[
    "red", "orange", "yellow", "green", "mint", "teal", "cyan", "blue", "indigo", "purple", "pink",
    "brown", "gray", "white", "black",
];

pub(super) const REFUSED_ICONS: &[&str] = &["apple.logo", "applelogo"];

pub(super) const LABELED: &[&str] = &["box", "highlight", "circle", "ellipse", "arrow", "step"];

pub(super) const NEEDS_TEXT: &[&str] = &["label", "card", "text", "answer"];

pub(super) const WIDTHS: &[&str] = &[
    "line",
    "arrow",
    "stroke",
    "pen",
    "marker",
    "box",
    "highlight",
    "circle",
    "ellipse",
];

pub(super) const ICONS: &[&str] = &["label", "card", "step", "answer"];

pub(super) const PACED: &[&str] = &["stroke", "pen", "marker"];

pub(super) fn is_draw_verb(v: &str) -> bool {
    SHAPES.contains(&v) || v == "clear"
}

pub(super) fn is_any_draw_verb(v: &str) -> bool {
    is_draw_verb(v)
        || v.strip_prefix("el_")
            .is_some_and(|s| ELEMENT_SHAPES.contains(&s))
}

pub(super) fn num_count(verb: &str) -> Option<usize> {
    Some(match verb {
        "box" | "highlight" | "ellipse" | "line" | "arrow" => 4,
        "circle" => 3,
        "label" | "card" | "text" => 2,
        _ => return None,
    })
}

pub(super) fn needs(verb: &str) -> &'static str {
    match verb {
        "box" => "box needs X Y W H or #N",
        "highlight" => "highlight needs X Y W H",
        "ellipse" => "ellipse needs X Y W H or #N",
        "circle" => "circle needs X Y R",
        "line" => "line needs X1 Y1 X2 Y2",
        "arrow" => "arrow needs X1 Y1 X2 Y2",
        "label" => "label needs X Y \"text\" or #N \"text\"",
        "card" => "card needs X Y \"text\" or #N \"text\"",
        "text" => "text needs X Y \"text\"",
        "stroke" => "stroke needs 2-48 points: X1 Y1 X2 Y2 ...",
        "pen" => "pen needs X Y then moves DX DY",
        "marker" => "marker needs X Y then moves DX DY",
        "step" => "step needs K X Y or K #N",
        "erase" => "erase needs @id or X Y W H",
        "answer" => "answer needs \"text\" (answer \"...\", answer #N \"...\", answer X Y \"...\")",
        _ => "",
    }
}

pub(super) fn base_verb(verb: &str) -> &str {
    match verb.strip_prefix("el_") {
        Some(s) if ELEMENT_SHAPES.contains(&s) => s,
        _ => verb,
    }
}

pub(super) fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
        Some(Value::Bool(true)) => true,
    }
}
