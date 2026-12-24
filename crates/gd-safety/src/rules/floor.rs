//! Risky control-name floor (`risky`, back-out words, `floor_confirms`).

use super::reader::{lookalikes, reader_norm};
use super::risky_words::{collapse_ws, match_risky, strip_marked_safe};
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

const BACK_OUT_EXACT: &[&str] = &[
    "cancel",
    "no",
    "not now",
    "close",
    "back",
    "dismiss",
    "never mind",
    "cancelar",
    "cerrar",
    "annuler",
    "fermer",
    "non",
    "abbrechen",
    "schließen",
    "nein",
    "fechar",
    "não",
    "отмена",
    "отменить",
    "закрыть",
    "нет",
    "إلغاء",
    "الغاء",
    "إغلاق",
    "اغلاق",
    "لا",
    "रद्द करें",
    "रद्द",
    "बंद करें",
    "नहीं",
    "取消",
    "关闭",
    "關閉",
    "否",
    "キャンセル",
    "閉じる",
    "いいえ",
    "취소",
    "닫기",
    "아니요",
    "아니오",
];

pub fn backs_out(name: &str) -> bool {
    let n = collapse_ws(&reader_norm(name));
    let n = n.trim().trim_end_matches(['.', '!', '?']);
    if BACK_OUT_EXACT.contains(&n) {
        return true;
    }
    for prefix in ["don't", "don’t", "dont", "keep"] {
        if let Some(rest) = n.strip_prefix(prefix) {
            if rest.is_empty() || rest.starts_with(char::is_whitespace) {
                return true;
            }
        }
    }
    false
}

/// Layer 4: dangerous control-name floor. A button that backs out of a risky
/// dialog (Cancel, No, Keep editing) is exempt; a risky target name itself is
/// never exempt ("Cancel subscription" still asks).
pub fn floor_confirms(ctx: &GateContext) -> Option<&'static str> {
    let target = ctx
        .target_label
        .as_deref()
        .filter(|t| !t.trim().is_empty())
        .or_else(|| {
            if ctx.field.label.trim().is_empty() {
                None
            } else {
                Some(ctx.field.label.as_str())
            }
        });
    if let Some(name) = target {
        if risky(name) {
            return Some("dangerous control name");
        }
    }
    if let Some(dialog) = &ctx.dialog_text {
        if risky(dialog) && !target.is_some_and(backs_out) {
            return Some("dangerous control name");
        }
    }
    None
}
