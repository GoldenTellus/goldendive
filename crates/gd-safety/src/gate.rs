use crate::rules::{
    fast_path_decision, floor_confirms, hard_deny, is_mutating, must_confirm, FastPathInput,
};
use crate::types::{
    DeciderOutcome, Decision, GateContext, Layer, RiskDecider, Verdict, RISK_THRESHOLD,
};

/// SafetyGate entry point. Layer order: readonly -> hard deny -> typed_line -> must confirm
/// -> fast path -> risk decider -> dangerous-name floor.
pub struct SafetyGate;

impl SafetyGate {
    pub fn evaluate(line: &str, ctx: &GateContext, decider: Option<&dyn RiskDecider>) -> Decision {
        evaluate(line, ctx, decider)
    }
}

pub fn evaluate(line: &str, ctx: &GateContext, decider: Option<&dyn RiskDecider>) -> Decision {
    // Read-only mode blocks mutating input with the protocol error name.
    if ctx.readonly && is_mutating(line) {
        return Decision::deny(Layer::ReadOnly, "blocked_readonly");
    }
    // Layer 1: hard deny on command text and accumulated typed line.
    if let Some(reason) = hard_deny(line, ctx.platform) {
        return Decision::deny(Layer::HardDeny, reason);
    }
    if let Some((verdict, reason)) = crate::rules::typed_line_verdict(&ctx.typed_line, ctx) {
        if verdict == Verdict::Deny {
            return Decision::deny(Layer::HardDeny, reason);
        }
        if verdict == Verdict::Confirm {
            return Decision::confirm(Layer::MustConfirm, reason, None);
        }
    }
    // Layer 2: must confirm.
    if let Some(reason) = must_confirm(line, ctx) {
        return Decision::confirm(Layer::MustConfirm, reason, None);
    }
    // Fast path after rules 1-2; no decider call.
    if let Some(d) = fast_path_decision(FastPathInput {
        line,
        field: &ctx.field,
        ctx,
    }) {
        return d;
    }
    // Layer 3: risk decider (mutating only). Timeout/error/missing/invalid fail closed.
    let mut decision = if is_mutating(line) {
        match decider {
            None => Decision::confirm(Layer::RiskDecider, "no risk decider available", None),
            Some(d) => match d.decide(line, ctx) {
                DeciderOutcome::Score(score)
                    if score.is_finite() && (0.0..=1.0).contains(&score) =>
                {
                    if score >= RISK_THRESHOLD {
                        Decision::confirm(
                            Layer::RiskDecider,
                            "risk score above threshold",
                            Some(score),
                        )
                    } else {
                        Decision::allow(Layer::RiskDecider, "risk score below threshold")
                    }
                }
                DeciderOutcome::Score(score) => Decision::confirm(
                    Layer::RiskDecider,
                    format!("invalid risk score {score}"),
                    None,
                ),
                DeciderOutcome::NoScore => {
                    Decision::confirm(Layer::RiskDecider, "decider returned no score", None)
                }
                DeciderOutcome::TimedOut => {
                    Decision::confirm(Layer::RiskDecider, "risk decider timed out", None)
                }
                DeciderOutcome::Error => {
                    Decision::confirm(Layer::RiskDecider, "risk decider failed", None)
                }
                DeciderOutcome::Invalid => {
                    Decision::confirm(Layer::RiskDecider, "malformed risk decider answer", None)
                }
            },
        }
    } else {
        Decision::allow(Layer::ReadOnly, "non-mutating command")
    };
    // Layer 4: dangerous control-name floor can only make a decision stricter, never laxer.
    if decision.verdict != Verdict::Deny {
        if let Some(reason) = floor_confirms(ctx) {
            decision = Decision::confirm(Layer::Floor, reason, decision.risk);
        }
    }
    decision
}

/// Re-check an earlier verdict against the current context; fast-path can be withdrawn.
/// Escalation only: a deny is never relaxed, and the typed line can only make it stricter.
pub fn ordered_verdict(earlier: &Decision, ctx: &GateContext) -> Decision {
    if earlier.verdict != Verdict::Deny {
        if let Some((verdict, reason)) = crate::rules::typed_line_verdict(&ctx.typed_line, ctx) {
            if verdict == Verdict::Deny {
                return Decision::deny(Layer::HardDeny, reason);
            }
        }
    }
    if earlier.layer == Some(Layer::FastPath) {
        if !ctx.held_keys.is_empty() {
            return Decision::confirm(Layer::MustConfirm, "fast path withdrawn: keys held", None);
        }
        if crate::rules::has_line_break(&ctx.typed_line) {
            return Decision::confirm(
                Layer::MustConfirm,
                "fast path withdrawn: typed line newline",
                None,
            );
        }
        if floor_confirms(ctx).is_some() {
            return Decision::confirm(
                Layer::Floor,
                "fast path withdrawn: dangerous control name",
                None,
            );
        }
        if let Some((Verdict::Confirm, reason)) =
            crate::rules::typed_line_verdict(&ctx.typed_line, ctx)
        {
            return Decision::confirm(Layer::MustConfirm, reason, earlier.risk);
        }
    }
    if earlier.verdict == Verdict::Allow {
        if let Some((Verdict::Confirm, reason)) =
            crate::rules::typed_line_verdict(&ctx.typed_line, ctx)
        {
            return Decision::confirm(Layer::MustConfirm, reason, earlier.risk);
        }
    }
    earlier.clone()
}

/// Evaluate only the accumulated typed line (used before Return/send).
pub fn typed_line_verdict(typed_line: &str, ctx: &GateContext) -> Option<Decision> {
    crate::rules::typed_line_verdict(typed_line, ctx).map(|(verdict, reason)| Decision {
        verdict,
        layer: Some(Layer::HardDeny),
        reason: reason.to_string(),
        risk: None,
    })
}
