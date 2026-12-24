//! Shared helpers for the StarDive parity integration test.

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

pub fn assert_reason(actual: &str, expected: &Value) {
    if let Some(needle) = expected.get("reason_contains").and_then(Value::as_str) {
        assert!(
            actual.contains(needle),
            "reason {actual:?} should contain {needle:?}"
        );
    }
}

pub fn assert_decision(actual: &Decision, expected: &Value) {
    assert_eq!(actual.verdict, verdict_of(&expected["verdict"]).unwrap());
    if let Some(layer) = layer_of(&expected["layer"]) {
        assert_eq!(actual.layer, Some(layer));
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
