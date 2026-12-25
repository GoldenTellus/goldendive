//! Receipt helpers shared by the engine, group runtime and adapters.

use serde_json::Value;

use crate::action_result::ActionResult;
use crate::ir::{ActionEffect, Receipt};
use crate::secret::SecretValue;

impl Receipt {
    pub fn partial(plan_id: impl Into<String>, step_id: impl Into<String>) -> Self {
        Self {
            ok: false,
            effect: ActionEffect::Partial,
            ..Self::confirmed(plan_id, step_id)
        }
    }

    pub fn suspected_noop(plan_id: impl Into<String>, step_id: impl Into<String>) -> Self {
        Self {
            ok: false,
            effect: ActionEffect::SuspectedNoop,
            ..Self::confirmed(plan_id, step_id)
        }
    }

    pub fn with_error_code(mut self, code: impl Into<String>) -> Self {
        let code = code.into();
        self.error_code = Some(code);
        self
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn with_evidence(mut self, evidence: Value) -> Self {
        self.evidence = Some(evidence);
        self
    }

    pub fn with_at_ms(mut self, at: f64) -> Self {
        self.at = Some(at);
        self
    }

    pub fn with_route_op(mut self, route: impl Into<String>) -> Self {
        self.route = Some(route.into());
        self
    }

    /// Build a receipt from an ActionResult (5-state effect + route/evidence/hint).
    pub fn from_action_result(
        plan_id: impl Into<String>,
        step_id: impl Into<String>,
        result: &ActionResult,
    ) -> Self {
        let effect = result.effect;
        Self {
            ok: matches!(effect, ActionEffect::Confirmed | ActionEffect::Unverifiable),
            effect,
            route: result.route.clone(),
            evidence: result.evidence.clone().map(Value::String),
            hint: result.hint.clone(),
            error_code: (effect == ActionEffect::Refused).then(|| "refused".to_string()),
            ..Self::confirmed(plan_id, step_id)
        }
    }

    /// Normalize ids and consistency: refused/partial/noop receipts cannot report `ok = true`.
    pub fn normalized(mut self, plan_id: &str, step_id: Option<&str>) -> Self {
        self.plan_id = plan_id.to_string();
        if let Some(step_id) = step_id {
            self.step_id = Some(step_id.to_string());
        }
        if matches!(
            self.effect,
            ActionEffect::Refused | ActionEffect::Partial | ActionEffect::SuspectedNoop
        ) {
            self.ok = false;
        }
        self
    }

    /// Redact a secret value from evidence/hint/error codes before returning/storing a receipt.
    pub fn redact_secret(mut self, secret: &SecretValue) -> Self {
        self.hint = self.hint.map(|h| secret.redact_text(&h));
        self.error_code = self.error_code.map(|c| secret.redact_text(&c));
        self.evidence = self.evidence.map(|v| secret.redact_json(&v));
        self
    }

    pub fn is_refused(&self) -> bool {
        self.effect == ActionEffect::Refused
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action_result::action_result;

    #[test]
    fn partial_and_refused_normalize_ok_false() {
        let p = Receipt::partial("p", "s").normalized("other", Some("t"));
        assert_eq!(p.plan_id, "other");
        assert_eq!(p.step_id.as_deref(), Some("t"));
        assert!(!p.ok);
        let mut r = Receipt::confirmed("p", "s");
        r.effect = ActionEffect::Refused;
        assert!(!r.normalized("p", None).ok);
    }

    #[test]
    fn action_result_and_redaction_roundtrip() {
        let result = action_result(ActionEffect::SuspectedNoop);
        let r = Receipt::from_action_result("p", "s", &result);
        assert_eq!(r.effect, ActionEffect::SuspectedNoop);
        assert!(!r.ok);
        let secret = SecretValue::new("abc123");
        let leaked = Receipt::confirmed("p", "s")
            .with_hint("typed abc123")
            .with_evidence(serde_json::json!({"readback": "abc123"}))
            .redact_secret(&secret);
        assert_eq!(leaked.hint.as_deref(), Some("typed [redacted]"));
        assert_eq!(leaked.evidence.unwrap()["readback"], "[redacted]");
    }
}
