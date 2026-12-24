use gd_core::{
    action_result, from_helper_reply, result_for_error, result_for_step, step_note,
    summarize_effects, ActionEffect, ActionResult,
};
use serde_json::{json, Value};

#[test]
fn helper_reply_normalization_covers_legacy_fields() {
    let r = from_helper_reply(
        "click",
        &json!({"effect": "partial", "route": "ax", "evidence": "e", "hint": "h"}),
    );
    assert_eq!(r.effect, ActionEffect::Partial);
    assert_eq!(r.route.as_deref(), Some("ax"));
    assert_eq!(r.evidence.as_deref(), Some("e"));
    assert_eq!(r.hint.as_deref(), Some("h"));

    let r = from_helper_reply("click", &json!({"covered": "Settings", "focusTaken": true}));
    assert_eq!(r.effect, ActionEffect::SuspectedNoop);
    assert_eq!(r.route.as_deref(), Some("brief-focus"));
    assert_eq!(r.evidence.as_deref(), Some("Settings"));
    assert!(r.hint.unwrap().contains("covered"));

    let r = from_helper_reply("click", &json!({"verified": true}));
    assert_eq!(r.effect, ActionEffect::Confirmed);
    assert_eq!(r.evidence.as_deref(), Some("ax readback matched"));

    let r = from_helper_reply("click", &json!({"chose": "Export"}));
    assert_eq!(r.effect, ActionEffect::Confirmed);
    assert_eq!(r.route.as_deref(), Some("ax"));
    assert_eq!(r.evidence.as_deref(), Some("chose \"Export\""));

    let r = from_helper_reply("click", &json!({"items": [{}, {}]}));
    assert_eq!(r.effect, ActionEffect::Confirmed);
    assert_eq!(r.evidence.as_deref(), Some("listed 2 menu item(s)"));

    let r = from_helper_reply("key", &json!({"focusTaken": true}));
    assert_eq!(r.effect, ActionEffect::Unverifiable);
    assert_eq!(r.route.as_deref(), Some("brief-focus"));
    assert!(r.hint.unwrap().contains("no readback"));
    let r = from_helper_reply("click", &json!({}));
    assert_eq!(r, action_result(ActionEffect::Unverifiable));
}

#[test]
fn step_classification_matches_upstream_routes() {
    let confirmed = |route: &str| {
        let r = result_for_step(&json!({}), None, None);
        assert_eq!(r.effect, ActionEffect::Unverifiable);
        route.to_string()
    };
    let _ = confirmed("unused");
    let r = result_for_step(&json!({"wait": 100}), Some("settled"), None);
    assert_eq!(r.effect, ActionEffect::Confirmed);
    assert_eq!(r.route.as_deref(), Some("wait"));
    assert_eq!(r.evidence.as_deref(), Some("settled"));

    let exec = ActionResult {
        effect: ActionEffect::Partial,
        route: Some("x".into()),
        evidence: None,
        hint: None,
    };
    let r = result_for_step(&json!({"quit": true}), Some("quit ok"), Some(&exec));
    assert_eq!(r, exec);

    let r = result_for_step(&json!({"quit": true}), Some("still running"), None);
    assert_eq!(r.effect, ActionEffect::Partial);
    assert_eq!(
        r.hint.as_deref(),
        Some("app may have a confirmation dialog open; observe it")
    );
    let r = result_for_step(&json!({"quit": true}), Some("closed"), None);
    assert_eq!(r.effect, ActionEffect::Confirmed);

    for (step, route) in [
        (json!({"draw": []}), "front-mouse"),
        (json!({"fill": {}}), "excel-script"),
        (json!({"write": {}}), "excel-script"),
        (json!({"chart": {}}), "excel-script"),
        (json!({"shift": {}}), "closed-loop"),
        (json!({"jianying": {}}), "closed-loop"),
    ] {
        let r = result_for_step(&step, Some("note"), None);
        assert_eq!(r.effect, ActionEffect::Confirmed);
        assert_eq!(r.route.as_deref(), Some(route));
        assert_eq!(r.evidence.as_deref(), Some("note"));
    }
    let r = result_for_step(&json!({"locate_click": "x"}), Some("late"), None);
    assert_eq!(r.effect, ActionEffect::Unverifiable);
    assert_eq!(r.route.as_deref(), Some("vision"));
    let r = result_for_step(&json!({}), None, None);
    assert_eq!(r.effect, ActionEffect::Unverifiable);
    assert!(r.route.is_none());
}

#[test]
fn error_classification_matches_upstream_effects_and_hints() {
    let r = result_for_error(&json!("needs-focus: field"), false, false);
    assert_eq!(r.effect, ActionEffect::Refused);
    assert_eq!(
        r.hint.as_deref(),
        Some("target requires foreground focus or an accessible control")
    );
    let r = result_for_error(&json!({"message": "permission missing"}), false, false);
    assert_eq!(r.effect, ActionEffect::Refused);
    let r = result_for_error(&json!("plain"), true, false);
    assert_eq!(r.effect, ActionEffect::Refused);

    let r = result_for_error(&json!("interrupted after 3 steps"), false, false);
    assert_eq!(r.effect, ActionEffect::Partial);
    assert_eq!(
        r.hint.as_deref(),
        Some("observe the app before retrying so partial input is not duplicated")
    );
    let r = result_for_error(&json!("plain"), false, true);
    assert_eq!(r.effect, ActionEffect::Partial);

    let r = result_for_error(&json!("nothing changed"), false, false);
    assert_eq!(r.effect, ActionEffect::SuspectedNoop);
    assert_eq!(
        r.hint.as_deref(),
        Some("check that the intended tool or control is active via observe")
    );
    let r = result_for_error(&json!("wait not met in 120 ms"), false, false);
    assert_eq!(r.effect, ActionEffect::SuspectedNoop);
    assert_eq!(
        r.hint.as_deref(),
        Some("observe the app to inspect current state before retrying")
    );
    let r = result_for_error(&json!("boom"), false, false);
    assert_eq!(r.effect, ActionEffect::Unverifiable);
    assert_eq!(r.evidence.as_deref(), Some("boom"));
}

#[test]
fn summaries_and_step_notes() {
    let ev = |e: &str| json!({"effect": e});
    assert_eq!(summarize_effects(&[]), ActionEffect::Confirmed);
    assert_eq!(
        summarize_effects(&[
            ev("unverifiable"),
            ev("suspected_noop"),
            ev("partial"),
            ev("refused")
        ]),
        ActionEffect::Refused
    );
    assert_eq!(
        summarize_effects(&[ev("confirmed"), ev("suspected_noop")]),
        ActionEffect::SuspectedNoop
    );
    assert_eq!(
        summarize_effects(&[ev("confirmed"), ev("unverifiable")]),
        ActionEffect::Confirmed
    );
    assert_eq!(
        summarize_effects(&[ev("unverifiable")]),
        ActionEffect::Unverifiable
    );

    let noop: Value =
        json!({"effect": "suspected_noop", "evidence": "same pixels", "hint": "observe"});
    assert_eq!(
        step_note(&noop, "clicked"),
        Some("clicked, but it had no effect: same pixels (observe)".into())
    );
    let chose = json!({"effect": "confirmed", "evidence": "chose the menu item Export"});
    assert_eq!(
        step_note(&chose, "pressed"),
        Some("pressed: chose the menu item Export".into())
    );
    assert_eq!(
        step_note(&json!({"effect": "confirmed"}), "pressed"),
        Some("pressed".into())
    );
}
