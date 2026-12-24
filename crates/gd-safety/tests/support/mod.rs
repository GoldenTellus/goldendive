//! Shared helpers for the StarDive parity integration test.

pub mod rank;

use gd_safety::types::{
    DeciderOutcome, Decision, FieldInfo, GateContext, Layer, Platform, RiskDecider, Verdict,
};
use serde_json::Value;

pub struct Fixed(pub DeciderOutcome);
impl RiskDecider for Fixed {
    fn decide(&self, _line: &str, _ctx: &GateContext) -> DeciderOutcome {
        self.0
    }
}

pub fn fixture() -> Value {
    let raw = include_str!("../fixtures/safety_parity.json");
    serde_json::from_str(raw).expect("valid parity fixture JSON")
}

pub fn platform_of(value: &Value) -> Platform {
    match value.as_str() {
        Some("windows") => Platform::Windows,
        Some("linux") => Platform::Linux,
        _ => Platform::Macos,
    }
}

pub fn context_of(ctx: &Value) -> GateContext {
    let field = ctx.get("field").cloned().unwrap_or(Value::Null);
    GateContext {
        readonly: ctx["readonly"].as_bool().unwrap_or(false),
        held_keys: ctx["held_keys"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        typed_line: ctx["typed_line"].as_str().unwrap_or("").to_string(),
        typed_overflow: ctx["typed_overflow"].as_bool().unwrap_or(false),
        platform: platform_of(&ctx["platform"]),
        field: FieldInfo {
            role: field["role"].as_str().unwrap_or("unknown").to_string(),
            label: field["label"].as_str().unwrap_or("").to_string(),
            is_plain_named: field["is_plain_named"].as_bool().unwrap_or(false),
            is_password: field["is_password"].as_bool().unwrap_or(false),
        },
        target_label: ctx["target_label"].as_str().map(str::to_string),
        dialog_text: ctx["dialog_text"].as_str().map(str::to_string),
        focus_known: ctx["focus_known"].as_bool().unwrap_or(true),
        app: ctx["app"].as_str().map(str::to_string),
        ..GateContext::default()
    }
}

pub fn verdict_of(value: &Value) -> Option<Verdict> {
    match value.as_str() {
        Some("allow") => Some(Verdict::Allow),
        Some("confirm") => Some(Verdict::Confirm),
        Some("deny") => Some(Verdict::Deny),
        _ => None,
    }
}

pub fn layer_of(value: &Value) -> Option<Layer> {
    match value.as_str() {
        Some("readonly") => Some(Layer::ReadOnly),
        Some("hard_deny") => Some(Layer::HardDeny),
        Some("must_confirm") => Some(Layer::MustConfirm),
        Some("risk_decider") => Some(Layer::RiskDecider),
        Some("fast_path") => Some(Layer::FastPath),
        Some("floor") => Some(Layer::Floor),
        _ => None,
    }
}

fn reason_class_needle(class: &str) -> &'static str {
    match class {
        "dangerous_shell_text" => "dangerous shell text",
        "agent_checks_off" => "starts another desktop agent with its checks off",
        "agent_confirm" => "starts another desktop agent",
        "quits_or_closes" => "quit/close shortcut",
        "delete_combo" => "delete shortcut",
        "send_combo" => "send shortcut",
        "system_combo" => "system shortcut",
        "held_keys" => "keys are held",
        "multiline_text" => "multiline",
        "escaped_command" => "escape codes",
        "defender_ask" => "Microsoft Defender",
        "return_may_send" => "Return may send",
        "floor_risky_target" => "dangerous control name",
        "risk_below_threshold" => "below threshold",
        "fast_path_allow" => "fast path",
        "fast_path_withdrawn_held" | "fast_path_withdrawn_floor" => "fast path withdrawn",
        "typed_line_hard_deny" => "typed line",
        "typed_line_agent_confirm" => "starts another desktop agent",
        "typed_line_newline" => "newline",
        "typed_line_overflow" => "4000",
        "typed_line_defender_ask" => "Microsoft Defender",
        other => panic!("unknown reason_class {other:?}"),
    }
}

pub fn assert_reason(actual: &str, expected: &Value) {
    if let Some(class) = expected.get("reason_class").and_then(Value::as_str) {
        let needle = reason_class_needle(class);
        assert!(
            actual.contains(needle),
            "reason {actual:?} for class {class:?} should contain {needle:?}"
        );
    }
    if let Some(needle) = expected.get("reason_contains").and_then(Value::as_str) {
        assert!(
            actual.contains(needle),
            "reason {actual:?} should contain {needle:?}"
        );
    }
}

pub fn assert_decision(actual: &Decision, expected: &Value) {
    assert_eq!(actual.verdict, verdict_of(&expected["verdict"]).unwrap());
    match expected.get("layer") {
        None | Some(Value::Null) => {}
        Some(Value::String(name)) => {
            let want = layer_of(&Value::String(name.clone()))
                .unwrap_or_else(|| panic!("unknown expected layer {name}"));
            assert_eq!(actual.layer, Some(want), "layer mismatch");
        }
        Some(other) => panic!("invalid expected layer {other}"),
    }
    assert_reason(&actual.reason, expected);
}

pub fn earlier_decision(value: &Value) -> Decision {
    Decision {
        verdict: verdict_of(&value["verdict"]).expect("earlier verdict"),
        layer: layer_of(&value["layer"]),
        reason: value["reason"].as_str().unwrap_or("").to_string(),
        risk: value["risk"].as_f64().map(|r| r as f32),
    }
}
