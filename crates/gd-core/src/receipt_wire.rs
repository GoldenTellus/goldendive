//! Map Action IR receipts to protocol `CommandResult` wire payloads.

use gd_protocol::CommandResult;

use crate::ir::{ActionEffect, Receipt};

/// Convert one IR receipt into the protocol CommandResult shape.
pub fn receipt_to_result(receipt: &Receipt, cmd_id: impl Into<String>) -> CommandResult {
    CommandResult {
        cmd_id: cmd_id.into(),
        ok: receipt.ok,
        at: receipt.at.unwrap_or(0.0),
        error: if receipt.ok {
            None
        } else {
            Some(
                receipt
                    .error_code
                    .clone()
                    .unwrap_or_else(|| "refused".into()),
            )
        },
        observed: receipt.evidence.clone(),
        effect: Some(receipt.effect),
        route: receipt.route.clone(),
        hint: receipt.hint.clone(),
        error_code: receipt.error_code.clone(),
        plan_id: Some(receipt.plan_id.clone()),
        step_id: receipt.step_id.clone(),
    }
}

/// Convert a batch of receipts into protocol results (one per receipt).
pub fn receipts_to_results(
    receipts: &[Receipt],
    cmd_ids: &[impl AsRef<str>],
) -> Vec<CommandResult> {
    receipts
        .iter()
        .zip(cmd_ids.iter())
        .map(|(r, id)| receipt_to_result(r, id.as_ref()))
        .collect()
}

/// Pick the wire effect for a receipt (same enum, kept for explicit adapter boundary).
pub fn wire_effect(receipt: &Receipt) -> ActionEffect {
    receipt.effect
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn maps_success_and_refusal_fields() {
        let mut r = Receipt::confirmed("p1", "s1");
        r.route = Some("ax".into());
        r.evidence = Some(json!({"readback": true}));
        r.at = Some(12.5);
        let out = receipt_to_result(&r, "c1");
        assert_eq!(out.cmd_id, "c1");
        assert!(out.ok);
        assert_eq!(out.at, 12.5);
        assert_eq!(out.effect, Some(ActionEffect::Confirmed));
        assert_eq!(out.route.as_deref(), Some("ax"));
        assert_eq!(out.plan_id.as_deref(), Some("p1"));
        assert_eq!(out.step_id.as_deref(), Some("s1"));
        assert_eq!(out.observed, Some(json!({"readback": true})));
        assert!(out.error.is_none());

        let bad = Receipt::refused("p1", "s2", "blocked_readonly");
        let out = receipt_to_result(&bad, "c2");
        assert!(!out.ok);
        assert_eq!(out.effect, Some(ActionEffect::Refused));
        assert_eq!(out.error.as_deref(), Some("blocked_readonly"));
        assert_eq!(out.error_code.as_deref(), Some("blocked_readonly"));
        assert_eq!(out.at, 0.0);
        assert_eq!(wire_effect(&bad), ActionEffect::Refused);
    }

    #[test]
    fn maps_receipt_batches_by_cmd_id() {
        let receipts = vec![
            Receipt::confirmed("p", "s1").with_effect(ActionEffect::Partial),
            Receipt::refused("p", "s2", "stale_target"),
        ];
        let out = receipts_to_results(&receipts, &["a", "b"]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].cmd_id, "a");
        assert_eq!(out[0].effect, Some(ActionEffect::Partial));
        assert_eq!(out[1].cmd_id, "b");
        assert_eq!(out[1].error_code.as_deref(), Some("stale_target"));
    }
}
