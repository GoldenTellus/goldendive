//! Risky control-name floor (`risky`, back-out words, `floor_confirms`).

use super::reader::{lookalikes, reader_norm};
use super::risky_words::{match_risky, strip_marked_safe};
use crate::types::GateContext;

/// Words that make a target/dialog risky even if the decider gives a low score.
pub const RISKY_WORDS: &[&str] = &[
    "send",
    "submit",
    "delete",
    "remove",
    "erase",
    "trash",
    "pay",
    "purchase",
    "buy",
    "checkout",
    "password",
    "sign in",
    "log in",
    "sign out",
    "logout",
    "unsubscribe",
    "terminate",
    "发送",
    "删除",
    "支付",
    "付款",
    "密码",
    "退出",
];

/// Safe exit words that are exempt from the dangerous-name floor.
pub const SAFE_WORDS: &[&str] = &["cancel", "no", "close", "取消", "否", "关闭"];

/// `risky`: a risk word in any of the four readings upstream checks.
pub fn risky(text: &str) -> bool {
    let n = reader_norm(text).replace('_', " ");
    let mut seen: Vec<String> = Vec::new();
    for t in [n.clone(), strip_marked_safe(&n)] {
        for reading in [t.clone(), lookalikes(&t)] {
            if !seen.contains(&reading) {
                seen.push(reading.clone());
                if match_risky(&reading) {
                    return true;
                }
            }
        }
    }
    false
}

/// Layer 4: dangerous control-name floor. Target, dialog and field labels are
/// checked independently (parent behavior); a risky dialog always asks, even
/// when the target button is Cancel or No.
pub fn floor_confirms(ctx: &GateContext) -> Option<&'static str> {
    if let Some(name) = ctx.target_label.as_deref().filter(|t| !t.trim().is_empty()) {
        if risky(name) {
            return Some("dangerous control name");
        }
    }
    if !ctx.field.label.trim().is_empty() && risky(&ctx.field.label) {
        return Some("dangerous control name");
    }
    if let Some(dialog) = ctx.dialog_text.as_deref().filter(|d| !d.trim().is_empty()) {
        if risky(dialog) {
            return Some("dangerous control name");
        }
    }
    None
}
