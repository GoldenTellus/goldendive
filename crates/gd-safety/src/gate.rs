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
pub fn ordered_verdict(earlier: &Decision, ctx: &GateContext) -> Decision {
    if earlier.layer == Some(Layer::FastPath) {
        if !ctx.held_keys.is_empty() {
            return Decision::confirm(Layer::MustConfirm, "fast path withdrawn: keys held", None);
        }
        if ctx.typed_line.contains('\n') || ctx.typed_line.contains('\r') {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{DeciderOutcome, FieldInfo, GateContext, Platform, RiskDecider};

    struct Fixed(DeciderOutcome);
    impl RiskDecider for Fixed {
        fn decide(&self, _line: &str, _ctx: &GateContext) -> DeciderOutcome {
            self.0
        }
    }

    fn plain_field_ctx() -> GateContext {
        GateContext {
            field: FieldInfo {
                role: "text".into(),
                label: "First name".into(),
                is_plain_named: true,
                is_password: false,
            },
            ..Default::default()
        }
    }

    #[test]
    fn hard_deny_wins_over_everything() {
        let ctx = GateContext::default();
        let d = evaluate("rm -rf /", &ctx, Some(&Fixed(DeciderOutcome::Score(0.0))));
        assert_eq!(d.verdict, Verdict::Deny);
        assert_eq!(d.layer, Some(Layer::HardDeny));
    }

    #[test]
    fn readonly_blocks_mutating_but_allows_inspect_draw() {
        let ctx = GateContext {
            readonly: true,
            ..Default::default()
        };
        let deny = evaluate(
            "click 10 20",
            &ctx,
            Some(&Fixed(DeciderOutcome::Score(0.0))),
        );
        assert_eq!(deny.verdict, Verdict::Deny);
        assert_eq!(deny.reason, "blocked_readonly");
        let allow = evaluate(
            "inspect 0 0 100 100",
            &ctx,
            Some(&Fixed(DeciderOutcome::Score(0.0))),
        );
        assert_eq!(allow.verdict, Verdict::Allow);
        let draw = evaluate(
            "draw box 1 2 3 4",
            &ctx,
            Some(&Fixed(DeciderOutcome::Score(0.0))),
        );
        assert_eq!(draw.verdict, Verdict::Allow);
    }

    #[test]
    fn must_confirm_before_decider() {
        let ctx = GateContext::default();
        let d = evaluate(
            "press cmd+q",
            &ctx,
            Some(&Fixed(DeciderOutcome::Score(0.0))),
        );
        assert_eq!(d.verdict, Verdict::Confirm);
        assert_eq!(d.layer, Some(Layer::MustConfirm));
    }

    #[test]
    fn decider_failures_fail_closed() {
        let ctx = GateContext::default();
        for out in [
            DeciderOutcome::NoScore,
            DeciderOutcome::TimedOut,
            DeciderOutcome::Error,
            DeciderOutcome::Invalid,
            DeciderOutcome::Score(f32::NAN),
            DeciderOutcome::Score(2.0),
        ] {
            let d = evaluate("click 10 20", &ctx, Some(&Fixed(out)));
            assert_eq!(d.verdict, Verdict::Confirm, "outcome {out:?}");
        }
        let low = evaluate(
            "click 10 20",
            &ctx,
            Some(&Fixed(DeciderOutcome::Score(0.1))),
        );
        assert_eq!(low.verdict, Verdict::Allow);
        let high = evaluate(
            "click 10 20",
            &ctx,
            Some(&Fixed(DeciderOutcome::Score(0.9))),
        );
        assert_eq!(high.verdict, Verdict::Confirm);
    }

    #[test]
    fn floor_overrides_low_score_and_never_relaxes() {
        let ctx = GateContext {
            target_label: Some("Send".into()),
            ..Default::default()
        };
        let d = evaluate(
            "click 10 20",
            &ctx,
            Some(&Fixed(DeciderOutcome::Score(0.0))),
        );
        assert_eq!(d.verdict, Verdict::Confirm);
        assert_eq!(d.layer, Some(Layer::Floor));
        let cancel = GateContext {
            target_label: Some("Cancel".into()),
            ..Default::default()
        };
        let d = evaluate(
            "click 10 20",
            &cancel,
            Some(&Fixed(DeciderOutcome::Score(0.0))),
        );
        assert_eq!(d.verdict, Verdict::Allow);
    }

    #[test]
    fn fast_path_plain_field_skips_decider() {
        let ctx = plain_field_ctx();
        let d = evaluate("press #3", &ctx, None);
        assert_eq!(d.verdict, Verdict::Allow);
        assert_eq!(d.layer, Some(Layer::FastPath));
        let high = evaluate("press #3", &ctx, Some(&Fixed(DeciderOutcome::Score(0.99))));
        assert_eq!(high.layer, Some(Layer::FastPath));
    }

    #[test]
    fn fast_path_withdrawn_when_held() {
        let ctx = plain_field_ctx();
        let allow = evaluate("press #3", &ctx, None);
        let now = GateContext {
            held_keys: vec!["cmd".into()],
            ..ctx
        };
        let d = ordered_verdict(&allow, &now);
        assert_eq!(d.verdict, Verdict::Confirm);
        assert_eq!(d.layer, Some(Layer::MustConfirm));
    }

    #[test]
    fn typed_line_blocks_smuggled_hard_deny() {
        let hidden = GateContext {
            typed_line: "rm -rf /".into(),
            ..Default::default()
        };
        let d = typed_line_verdict(&hidden.typed_line, &hidden).unwrap();
        assert_eq!(d.verdict, Verdict::Deny);
        let multiline = GateContext {
            typed_line: "hello\nworld".into(),
            ..Default::default()
        };
        let d = typed_line_verdict(&multiline.typed_line, &multiline).unwrap();
        assert_eq!(d.verdict, Verdict::Confirm);
    }

    #[test]
    fn platform_rule_windows() {
        let ctx = GateContext {
            platform: Platform::Windows,
            ..Default::default()
        };
        let d = evaluate("cmd /c del /s C:\\", &ctx, None);
        assert_eq!(d.verdict, Verdict::Deny);
        assert_eq!(d.layer, Some(Layer::HardDeny));
    }
}
