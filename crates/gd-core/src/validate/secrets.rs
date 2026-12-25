//! SecretRef extraction helpers shared by validation and the engine.
use serde_json::Value;

use crate::ir::{Step, Target};

pub fn is_secret_op(op: &str) -> bool {
    matches!(
        op,
        "secret.fill" | "credential.fill_password" | "fill_password"
    )
}

/// Extract `(site, account)` for a secret step from target or args.
pub fn secret_request(step: &Step) -> Option<(String, Option<String>)> {
    if let Some(Target::Secret { site, account }) = &step.target {
        let site = site.trim();
        if !site.is_empty() {
            return Some((site.to_string(), account.clone()));
        }
    }
    let site = step.args.get("site").and_then(Value::as_str)?.trim();
    let account = step
        .args
        .get("account")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .map(str::to_string);
    (!site.is_empty()).then(|| (site.to_string(), account))
}

pub fn is_secret_step(step: &Step) -> bool {
    is_secret_op(&step.op) || matches!(step.target, Some(Target::Secret { .. }))
}
