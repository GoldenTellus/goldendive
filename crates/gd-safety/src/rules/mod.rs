//! Pure rule layers ported from StarDive `src/freefall/safety/gate.py`
//! (Source: StarDive@4ac750f3, PolyForm Noncommercial 1.0.0).

mod agent;
mod agent_flags;
mod ansi_c;
mod combos;
mod fast;
mod floor;
mod mutating;
mod posix;
mod reader;
mod remote;
mod return_send;
mod risky_words;
mod sensitive;
mod text;
mod type_text;
mod typed_line;
mod windows;
mod windows_ask;
mod windows_cmd;
mod windows_norm;
mod windows_prose;
mod windows_ps;

pub use combos::{must_confirm, TYPE_TEXT_CAP};
pub use fast::{fast_name_ok, fast_path_decision, plain_line, FastPathInput};
pub use floor::{floor_confirms, risky, RISKY_WORDS, SAFE_WORDS};
pub use mutating::{is_mutating, readonly_allows};
pub use return_send::return_may_send;
pub use text::has_line_break;
pub use typed_line::{typed_line_verdict, TYPED_LINE_CAP};

use crate::types::Platform;
use agent::starts_freefall_agent;
use type_text::command_texts;

/// Existing normalized view of a command line (trim + ASCII lowercase).
pub fn normalize(line: &str) -> String {
    text::normalize_line(line)
}

/// Layer 1: hard deny (dangerous shell text, download-and-execute, obfuscated
/// PowerShell, typed agent with checks off, plus the existing stricter checks).
pub fn hard_deny(line: &str, platform: Platform) -> Option<&'static str> {
    let raw_low = line.trim().to_ascii_lowercase();
    if raw_low.contains("--disable-safety")
        || raw_low.contains("disable safety check")
        || raw_low.contains("关闭安全检查")
    {
        return Some("attempt to disable safety checks");
    }
    let texts = command_texts(line);
    for text in &texts {
        if posix::denies(text) || (platform == Platform::Windows && windows::windows_deny(text)) {
            return Some("dangerous shell text");
        }
        if starts_freefall_agent(text) == Some("deny") {
            return Some("starts another desktop agent with its checks off");
        }
    }
    // Kept stricter than upstream: these deny on every platform, not only Windows.
    let compact: String = raw_low.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.contains("rm-rf/") || compact.contains("rm-fr/") || compact.contains("rm-rf/*") {
        return Some("dangerous shell text");
    }
    if compact.contains("powershell")
        && (compact.contains("-enc")
            || compact.contains("iex")
            || compact.contains("invoke-expression"))
    {
        return Some("dangerous shell text");
    }
    if platform == Platform::Windows
        && compact.contains("cmd/c")
        && (compact.contains("del/") || compact.contains("format"))
    {
        return Some("dangerous shell text");
    }
    None
}

#[cfg(test)]
mod regressions;
#[cfg(test)]
mod tests;
