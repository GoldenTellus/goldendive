//! The accumulated typed line checked on Return (`line_check`).

use super::agent::starts_freefall_agent;
use super::ansi_c::ansi_c_spells_command;
use super::floor::floor_confirms;
use super::text::has_line_break;
use super::windows;
use crate::types::{GateContext, Platform, Verdict};

pub const TYPED_LINE_CAP: usize = 4000;

/// Returns Some((Verdict, reason)) if the accumulated typed_line itself is
/// dangerous or needs review. Bounds (`TYPED_LINE_CAP`) fail closed.
pub fn typed_line_verdict(typed_line: &str, ctx: &GateContext) -> Option<(Verdict, &'static str)> {
    if typed_line.trim().is_empty() && !ctx.typed_overflow {
        return None;
    }
    // All Layer-1 checks also apply to the accumulated typed line (parent
    // behavior): shell/Windows deny, disabled safety checks, agent checks off
    // and the all-platform PowerShell obfuscation patterns.
    if super::hard_deny(typed_line, ctx.platform).is_some() {
        return Some((Verdict::Deny, "typed line contains hard-denied content"));
    }
    match starts_freefall_agent(typed_line) {
        Some("deny") => {
            return Some((Verdict::Deny, "typed line contains hard-denied content"));
        }
        Some(_) => {
            return Some((
                Verdict::Confirm,
                "starts another desktop agent (the whole typed line)",
            ));
        }
        None => {}
    }
    if ctx.platform == Platform::Windows && windows::windows_asks(typed_line) {
        return Some((
            Verdict::Confirm,
            "changes Microsoft Defender's protection (the whole typed line)",
        ));
    }
    if ansi_c_spells_command(typed_line) {
        return Some((
            Verdict::Confirm,
            "types text spelled in escape codes (the whole typed line)",
        ));
    }
    if has_line_break(typed_line) {
        return Some((Verdict::Confirm, "typed line contains newline"));
    }
    if ctx.typed_overflow || typed_line.chars().count() > TYPED_LINE_CAP {
        return Some((
            Verdict::Confirm,
            "the typed line is over 4000 characters, too long to check",
        ));
    }
    floor_confirms(&GateContext {
        target_label: Some(typed_line.to_string()),
        ..ctx.clone()
    })
    .map(|r| (Verdict::Confirm, r))
}
