//! Resident follow-up gate: only direction + amount after a `{shift}` edit.
use std::time::Duration;

use crate::channel::types::{ChannelConfig, ChannelError, ChannelType, ResidentFollowup};

pub const MAX_FOLLOWUP_CHARS: usize = 80;
pub const MAX_FOLLOWUP_AMOUNT: f64 = 3600.0;

/// Recorded `{shift}` edit that opens the resident window.
#[derive(Debug, Clone, PartialEq)]
pub struct ShiftEdit {
    pub app: Option<String>,
    pub direction: i8,
    pub amount: f64,
    pub deadline: Option<std::time::Instant>,
}

impl ShiftEdit {
    pub fn new(app: Option<String>, direction: i8, amount: f64) -> Self {
        Self {
            app: app
                .map(|value| sanitize_label(&value, 64))
                .filter(|v| !v.is_empty()),
            direction: direction.signum(),
            amount,
            deadline: None,
        }
    }
}

/// Parse a follow-up that contains only a direction and an amount
/// (`"back 5 seconds"`, `"再往后 5 秒"`, `"forward 10s"`). Anything else is
/// rejected so non-trivial wording still goes to the deciding agent.
pub fn parse_followup(text: &str) -> Option<ResidentFollowup> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_FOLLOWUP_CHARS {
        return None;
    }
    let lower = trimmed.to_lowercase();
    if let Some((direction, rest)) = split_direction_prefix(&lower) {
        if let Some((amount, unit)) = parse_amount(rest) {
            return Some(ResidentFollowup {
                direction,
                amount,
                unit,
            });
        }
    }
    // Also accept "5 seconds back".
    let (amount, unit, rest) = parse_amount_prefix(&lower)?;
    let (direction, tail) = split_direction_prefix(rest.trim())?;
    if !tail.trim().is_empty() {
        return None;
    }
    Some(ResidentFollowup {
        direction,
        amount,
        unit,
    })
}

fn split_direction_prefix(text: &str) -> Option<(i8, &str)> {
    const FORWARD: &[&str] = &["forward", "fwd", "right", "later", "再往后", "往后", "向后"];
    const BACK: &[&str] = &[
        "backward",
        "backwards",
        "back",
        "left",
        "earlier",
        "向前",
        "往前",
    ];
    for token in FORWARD {
        if let Some(rest) = text.strip_prefix(token) {
            return Some((1, rest));
        }
    }
    for token in BACK {
        if let Some(rest) = text.strip_prefix(token) {
            return Some((-1, rest));
        }
    }
    None
}

fn parse_amount(text: &str) -> Option<(f64, crate::channel::types::FollowupUnit)> {
    let (amount, unit, rest) = parse_amount_prefix(text.trim())?;
    if !rest.trim().is_empty() {
        return None;
    }
    Some((amount, unit))
}

fn parse_amount_prefix(text: &str) -> Option<(f64, crate::channel::types::FollowupUnit, &str)> {
    let trimmed = text.trim();
    let mut end = 0usize;
    let mut dot = false;
    for (idx, ch) in trimmed.char_indices() {
        if ch.is_ascii_digit() {
            end = idx + ch.len_utf8();
        } else if ch == '.' && !dot {
            dot = true;
            end = idx + ch.len_utf8();
        } else {
            break;
        }
    }
    if end == 0 {
        return None;
    }
    let amount: f64 = trimmed[..end].parse().ok()?;
    if !amount.is_finite() || amount <= 0.0 || amount > MAX_FOLLOWUP_AMOUNT {
        return None;
    }
    let rest = trimmed[end..].trim_start();
    let (unit, rest) = match parse_unit_prefix(rest) {
        Some((unit, rest)) => (unit, rest),
        None => (crate::channel::types::FollowupUnit::Seconds, rest),
    };
    Some((amount, unit, rest.trim_start()))
}

fn parse_unit_prefix(text: &str) -> Option<(crate::channel::types::FollowupUnit, &str)> {
    let text = text.trim_start();
    const FRAMES: &[&str] = &["frames", "frame", "帧"];
    const SECONDS: &[&str] = &["seconds", "second", "secs", "sec", "s", "秒"];
    for unit in FRAMES {
        if let Some(rest) = text.strip_prefix(unit) {
            return Some((crate::channel::types::FollowupUnit::Frames, rest));
        }
    }
    for unit in SECONDS {
        if let Some(rest) = text.strip_prefix(unit) {
            return Some((crate::channel::types::FollowupUnit::Seconds, rest));
        }
    }
    None
}

/// Whether a channel/decider name is a built-in channel decider. Only
/// Claude Code and Antigravity are built-in; OpenCode/Codex are external MCP
/// clients and are rejected here.
pub fn decider_channel_type(name: &str) -> Result<ChannelType, ChannelError> {
    match name.trim() {
        "claude-code" | "claude" => Ok(ChannelType::ClaudeCode),
        "antigravity" | "agy" => Ok(ChannelType::Antigravity),
        _ => Err(ChannelError::invalid(
            "decider must be a built-in channel decider: claude-code or antigravity",
        )),
    }
}

/// Resident window duration from config (15 minutes by default).
pub fn resident_timeout(config: &ChannelConfig) -> Duration {
    config.resident_timeout
}

pub(crate) fn sanitize_label(value: &str, limit: usize) -> String {
    value
        .chars()
        .filter(|c| !c.is_control())
        .take(limit)
        .collect()
}
