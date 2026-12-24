//! Must-confirm rules: destructive/close/quit/send/system combos, multiline
//! text, Return-in-field, Windows Defender ask and typed-line bounds.

use super::agent::starts_freefall_agent;
use super::ansi_c::ansi_c_spells_command;
use super::return_send::return_may_send;
use super::text::{has_line_break, normalize_line};
use super::type_text::{command_texts, extract_type_text};
use super::windows::windows_asks;
use crate::types::{GateContext, Platform};

pub const TYPE_TEXT_CAP: usize = 2000;
use super::typed_line::TYPED_LINE_CAP;

fn norm_key(key: &str) -> String {
    let mut k = key.trim().to_ascii_lowercase();
    if let Some(rest) = k.strip_prefix("right") {
        if !rest.is_empty() && rest != "right" {
            k = rest.to_string();
        }
    }
    match k.as_str() {
        "command" | "super" | "win" => "cmd".into(),
        "ctrl" => "control".into(),
        "alt" => "option".into(),
        "enter" => "return".into(),
        _ => k,
    }
}

fn combo_has(keys: &[String], combo: &[&str]) -> bool {
    combo.iter().all(|want| keys.iter().any(|k| k == want))
}

fn combo_verdict(keys: &[String], platform: Platform) -> Option<&'static str> {
    let deletes: [&[&str]; 7] = [
        &["cmd", "delete"],
        &["cmd", "shift", "delete"],
        &["cmd", "option", "delete"],
        &["shift", "delete"],
        &["shift", "forwarddelete"],
        &["control", "delete"],
        &["cmd", "backspace"],
    ];
    if deletes.iter().any(|c| combo_has(keys, c)) {
        return Some("delete shortcut");
    }
    let closes: [&[&str]; 6] = [
        &["cmd", "q"],
        &["cmd", "w"],
        &["option", "f4"],
        &["control", "f4"],
        &["control", "w"],
        &["control", "q"],
    ];
    if closes.iter().any(|c| combo_has(keys, c)) {
        return Some("quit/close shortcut");
    }
    let sends: [&[&str]; 4] = [
        &["cmd", "return"],
        &["cmd", "shift", "d"],
        &["control", "return"],
        &["option", "s"],
    ];
    if sends.iter().any(|c| combo_has(keys, c)) {
        return Some("send shortcut");
    }
    if platform == Platform::Windows {
        let system: [&[&str]; 2] = [&["cmd", "r"], &["cmd", "l"]];
        if system.iter().any(|c| combo_has(keys, c)) {
            return Some("system shortcut");
        }
    }
    None
}

fn check_texts(line: &str, ctx: &GateContext) -> Option<&'static str> {
    for text in command_texts(line) {
        if has_line_break(&text) && text != line {
            return Some("multiline text presses Return");
        }
        if text.chars().count() > TYPE_TEXT_CAP && text != line {
            return Some("type text longer than 2000 chars");
        }
        if ctx.platform == Platform::Windows && windows_asks(&text) {
            return Some("changes Microsoft Defender's protection");
        }
        if ansi_c_spells_command(&text) {
            return Some("types text spelled in escape codes");
        }
        match starts_freefall_agent(&text) {
            Some("deny") => return Some("starts another desktop agent with its checks off"),
            Some(_) => return Some("starts another desktop agent"),
            None => {}
        }
    }
    // Raw (non-type) line text checks used when the API is called with raw text.
    let n = normalize_line(line);
    if ctx.platform == Platform::Windows && windows_asks(&n) {
        return Some("changes Microsoft Defender's protection");
    }
    if ansi_c_spells_command(line) {
        return Some("types text spelled in escape codes");
    }
    match starts_freefall_agent(line) {
        Some("deny") => Some("starts another desktop agent with its checks off"),
        Some(_) => Some("starts another desktop agent"),
        None => None,
    }
}

/// Layer 2: must confirm (system shortcuts, quit/close, multiline typing, Return with unknown focus, held keys).
pub fn must_confirm(line: &str, ctx: &GateContext) -> Option<&'static str> {
    if !ctx.held_keys.is_empty() {
        return Some("keys are held");
    }
    let n = normalize_line(line);
    if n == "quit" || n.starts_with("quit ") {
        return Some("quit/close shortcut");
    }
    if n.contains("press cmd+q") || n.contains("press cmd+w") || n.contains("press ctrl+w") {
        return Some("quit/close shortcut");
    }
    if let Some(rest) = n.strip_prefix("press ") {
        let keys: Vec<String> = rest
            .split('+')
            .map(norm_key)
            .filter(|k| !k.is_empty())
            .collect();
        if !keys.is_empty() {
            if let Some(reason) = combo_verdict(&keys, ctx.platform) {
                return Some(reason);
            }
            if keys.iter().any(|k| k == "return") && (!ctx.focus_known || return_may_send(ctx)) {
                return Some("Return may send");
            }
        }
    }
    if let Some(rest) = n.strip_prefix("hold ") {
        if norm_key(rest) == "return" && (!ctx.focus_known || return_may_send(ctx)) {
            return Some("Return may send");
        }
    }
    if n.starts_with("type ") {
        // Keep the parent raw-line check: a newline anywhere on the raw line
        // (including outside the quoted payload), or an escaped \n/\r, asks.
        if has_line_break(line) || line.contains("\\n") || line.contains("\\r") {
            return Some("multiline input is stored for typed_line check");
        }
        if let Some(text) = extract_type_text(line) {
            if has_line_break(&text) {
                return Some("multiline input is stored for typed_line check");
            }
        }
    }
    if ctx.typed_overflow || ctx.typed_line.chars().count() > TYPED_LINE_CAP {
        return Some("the typed line is over 4000 characters, too long to check");
    }
    if !ctx.typed_line.is_empty() && has_line_break(&ctx.typed_line) {
        return Some("typed line contains newline");
    }
    check_texts(line, ctx)
}
