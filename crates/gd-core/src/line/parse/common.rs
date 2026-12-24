use serde_json::Value;

use crate::line::types::{Command, ParsedLine, Rejected};

pub(super) const MAX_WAIT_MS: i64 = 10_000;
pub(super) const MIN_COPY_PX: i64 = 8;
pub(super) const MAX_TYPE_CHARS: usize = 2_000;
pub(super) const MAX_POINT_CHARS: usize = 200;
pub(super) const MAX_OPEN_CHARS: usize = 200;
pub(super) const MAX_LABEL_CHARS: usize = 120;
pub(super) const MAX_ELEMENT_ID: i64 = 100_000;

pub(super) const STRING_VERBS: &[&str] = &["type", "say", "done", "note", "point", "open"];

pub(super) const BASE_VERBS: &[&str] = &[
    "move", "click", "double", "drag", "scroll", "type", "press", "hold", "release", "wait",
    "inspect", "say", "done", "task", "note", "point", "focus", "open", "ink", "copy",
];

pub(super) const RECT_VERBS: &[&str] = &["inspect", "highlight", "copy"];

pub(super) const COORD_VERBS: &[&str] = &[
    "move",
    "click",
    "double",
    "drag",
    "scroll",
    "inspect",
    "point_at",
    "circle",
    "arrow",
    "highlight",
    "copy",
];

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Bounds {
    pub width: Option<i64>,
    pub height: Option<i64>,
}

impl Bounds {
    pub fn new(width: Option<u32>, height: Option<u32>) -> Self {
        Self {
            width: width.map(i64::from),
            height: height.map(i64::from),
        }
    }

    pub fn contains(&self, x: i64, y: i64) -> bool {
        if x < 0 || y < 0 {
            return false;
        }
        match (self.width, self.height) {
            (Some(w), Some(h)) => x < w && y < h,
            _ => true,
        }
    }
}

pub(super) fn command(verb: &str, args: Value, line: &str, index: usize) -> ParsedLine {
    ParsedLine::Command(Command {
        verb: verb.into(),
        args,
        line: line.into(),
        index,
    })
}

pub(super) fn reject(raw: &str, reason: impl Into<String>, index: usize) -> Option<ParsedLine> {
    Some(ParsedLine::Rejected(Rejected {
        raw: raw.into(),
        reason: reason.into(),
        index,
    }))
}

pub(super) fn first_upper(word: &str) -> bool {
    word.chars().next().is_some_and(|c| c.is_ascii_uppercase())
}
