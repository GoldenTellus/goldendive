//! `safety.rules` diagnostic summary of the current `gd-safety` implementation.
//!
//! This is a truthful snapshot of the local initial SafetyGate subset, not an upstream
//! parity oracle (source `gd-safety-initial-diagnostic`). Fields mirror the current code:
//! `layers` is the evaluation order in `gd-safety/src/gate.rs`; `rule_counts` and
//! `rule_categories` describe the initial rule tables; `error_codes` lists the readonly
//! refusal reason and `protocol_error_codes` the gd-ref.v1 error codes.
use gd_safety::rules::{RISKY_WORDS, SAFE_WORDS};
use gd_safety::RISK_THRESHOLD;
use serde_json::{json, Value};

use crate::ops::common::err;
use crate::protocol::RefError;

/// Diagnostic source, also used by `safety.check`.
pub const SOURCE: &str = "gd-safety-initial-diagnostic";

const LAYERS: &[&str] = &[
    "readonly",
    "hard_deny",
    "typed_line",
    "must_confirm",
    "fast_path",
    "risk_decider",
    "floor",
];
const LAYER_VARIANTS: &[&str] = &[
    "readonly",
    "hard_deny",
    "must_confirm",
    "risk_decider",
    "fast_path",
    "floor",
];
const READONLY_VERBS: &[&str] = &[
    "say", "done", "note", "task", "wait", "inspect", "point", "draw", "answer", "clear", "erase",
    "ask",
];
const FAST_PATH_PREFIXES: &[&str] = &["press #", "type #"];
const HARD_DENY_CATEGORIES: &[&str] = &[
    "destructive_recursive_delete",
    "download_and_execute_pipeline",
    "obfuscated_powershell",
    "disable_safety_checks",
    "dangerous_windows_command",
];
const MUST_CONFIRM_CATEGORIES: &[&str] = &[
    "held_keys",
    "quit_close_shortcut",
    "system_shortcut",
    "return_may_send",
    "multiline_input",
    "typed_line_newline",
];
const LOCAL_DECIDER_HIGH_KEYWORDS: &[&str] = &[
    "pay",
    "delete",
    "send",
    "password",
    "send message",
    "转账",
    "支付",
    "删除",
    "发送",
];
const SAFETY_ERROR_CODES: &[&str] = &["blocked_readonly"];
const PROTOCOL_ERROR_CODES: &[&str] = &[
    "bad_request",
    "bad_version",
    "unsupported_op",
    "not_implemented",
    "line_too_long",
];

/// Return a truthful summary of gd-safety's current initial layers/rule tables/threshold.
pub fn rules(args: &Value) -> Result<Value, RefError> {
    if !args.is_null() && !args.is_object() {
        return Err(err("bad_request", "safety.rules args must be an object"));
    }
    // f32 -> f64 carries binary noise; round so JSON reports the threshold as 0.6.
    let risk_threshold = (f64::from(RISK_THRESHOLD) * 1_000_000.0).round() / 1_000_000.0;
    Ok(json!({
        "source": SOURCE,
        "upstream_oracle": false,
        "layers": {
            "order": LAYERS,
            "variants": LAYER_VARIANTS
        },
        "risk_threshold": risk_threshold,
        "error_codes": SAFETY_ERROR_CODES,
        "protocol_error_codes": PROTOCOL_ERROR_CODES,
        "platforms": ["macos", "windows", "linux"],
        "rule_counts": {
            "risky_words": RISKY_WORDS.len(),
            "safe_words": SAFE_WORDS.len(),
            "readonly_verbs": READONLY_VERBS.len(),
            "hard_deny_categories": HARD_DENY_CATEGORIES.len(),
            "must_confirm_categories": MUST_CONFIRM_CATEGORIES.len(),
            "fast_path_prefixes": FAST_PATH_PREFIXES.len(),
            "local_decider_high_keywords": LOCAL_DECIDER_HIGH_KEYWORDS.len()
        },
        "rule_categories": {
            "readonly_verbs": READONLY_VERBS,
            "risky_words": RISKY_WORDS,
            "safe_words": SAFE_WORDS,
            "hard_deny": HARD_DENY_CATEGORIES,
            "must_confirm": MUST_CONFIRM_CATEGORIES,
            "fast_path": FAST_PATH_PREFIXES,
            "local_decider_high_keywords": LOCAL_DECIDER_HIGH_KEYWORDS
        },
        "local_decider": {
            "low_score": 0.1,
            "high_score": 0.95
        }
    }))
}
