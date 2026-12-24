use gd_safety::gate::{evaluate, ordered_verdict, typed_line_verdict};
use gd_safety::types::{
    DeciderOutcome, FieldInfo, GateContext, Layer, Platform, RiskDecider, Verdict,
};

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
