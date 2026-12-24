//! Curated parity fixture against StarDive@4ac750f3 `src/freefall/safety/gate.py`.
//!
//! The fixture is generated from the upstream Python rule layers and only keeps
//! a representative subset of their pure rule behavior.

mod support;

use gd_safety::gate::{evaluate, ordered_verdict, typed_line_verdict};
use gd_safety::rules::fast_path_decision;
use gd_safety::types::{DeciderOutcome, GateContext, Layer, Verdict};
use gd_safety::{fast_name_ok, hard_deny, must_confirm, FastPathInput};
use serde_json::Value;
use support::rank::{expected_rank, upstream_rank};
use support::{
    assert_decision, assert_reason, context_of, earlier_decision, fixture, verdict_of, Fixed,
};

#[test]
fn fixture_metadata_matches_upstream_baseline() {
    let doc = fixture();
    assert_eq!(doc["schema"], "gd-safety-parity.v1");
    assert_eq!(doc["source"]["repo"], "StarDive");
    assert_eq!(doc["source"]["commit"], "4ac750f3");
    assert_eq!(doc["source"]["file"], "src/freefall/safety/gate.py");
    assert!(doc["source"]["license"]
        .as_str()
        .unwrap_or("")
        .contains("PolyForm-Noncommercial"));
    let cases = doc["cases"].as_array().expect("cases array");
    assert_eq!(cases.len(), 110);
    assert_eq!(
        doc["case_count"].as_u64().map(|n| n as usize),
        Some(cases.len())
    );
    let mut ids: Vec<&str> = cases.iter().filter_map(|c| c["id"].as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), cases.len(), "case ids must be unique");
    let mut stricter = 0;
    for case in cases {
        match case.get("stricter_than_upstream") {
            None => {}
            Some(Value::Bool(true)) => stricter += 1,
            Some(other) => panic!("stricter_than_upstream must be true when present: {other}"),
        }
    }
    assert_eq!(stricter, 4, "only deliberate stricter cases may be marked");
}

#[test]
fn curated_cases_match_expected_rules() {
    let doc = fixture();
    let mut failures = Vec::new();
    for case in doc["cases"].as_array().expect("cases array") {
        let id = case["id"].as_str().unwrap_or("<unknown>");
        let line = case["line"].as_str().unwrap_or("");
        let ctx = context_of(&case["context"]);
        let expected = &case["expected"];
        let api = case["api"].as_str().unwrap_or("");
        let result = std::panic::catch_unwind(|| match api {
            "hard_deny" => {
                let got = hard_deny(line, ctx.platform);
                assert_eq!(got.is_some(), expected["value"].as_bool().unwrap());
                if let Some(reason) = got {
                    assert_reason(reason, expected);
                }
            }
            "must_confirm" => {
                let got = must_confirm(line, &ctx);
                assert_eq!(got.is_some(), expected["value"].as_bool().unwrap());
                if let Some(reason) = got {
                    assert_reason(reason, expected);
                }
            }
            "typed_line_verdict" => match verdict_of(&expected["verdict"]) {
                None => assert!(
                    typed_line_verdict(line, &ctx).is_none(),
                    "expected no typed-line verdict"
                ),
                Some(want) => {
                    let got = typed_line_verdict(line, &ctx).expect("typed-line verdict");
                    assert_eq!(got.verdict, want);
                    assert_reason(&got.reason, expected);
                }
            },
            "fast_name_ok" => {
                assert_eq!(fast_name_ok(line), expected["value"].as_bool().unwrap());
            }
            "fast_path_decision" => {
                let got = fast_path_decision(FastPathInput {
                    line,
                    field: &ctx.field,
                    ctx: &ctx,
                });
                assert_eq!(got.is_some(), expected["fast"].as_bool().unwrap());
                if let Some(decision) = got {
                    assert_eq!(decision.verdict, Verdict::Allow);
                    assert_eq!(decision.layer, Some(Layer::FastPath));
                }
            }
            "ordered_verdict" => {
                let earlier = earlier_decision(&case["earlier"]);
                assert_decision(&ordered_verdict(&earlier, &ctx), expected);
            }
            "evaluate" => {
                let score = case["context"]["decider_score"].as_f64().unwrap_or(0.0) as f32;
                let decider = Fixed(DeciderOutcome::Score(score));
                assert_decision(&evaluate(line, &ctx, Some(&decider)), expected);
            }
            other => panic!("unknown api {other}"),
        });
        if result.is_err() {
            failures.push(id.to_string());
        }
    }
    assert!(failures.is_empty(), "failing parity cases: {failures:?}");
}

#[test]
fn bounds_fail_closed_without_fixture_bloat() {
    let ctx = GateContext::default();
    let too_long = "a".repeat(gd_safety::TYPED_LINE_CAP + 1);
    let got = typed_line_verdict(&too_long, &ctx).expect("over-cap typed line asks");
    assert_eq!(got.verdict, Verdict::Confirm);
    assert!(got.reason.contains("4000"));

    let type_line = format!("type \"{}\"", "a".repeat(gd_safety::TYPE_TEXT_CAP + 1));
    assert!(must_confirm(&type_line, &ctx)
        .expect("oversized type asks")
        .contains("2000"));
}

#[test]
fn stricter_than_upstream_flags_are_real() {
    let doc = fixture();
    for case in doc["cases"].as_array().unwrap() {
        let id = case["id"].as_str().unwrap_or("<unknown>");
        let flagged = match case.get("stricter_than_upstream") {
            None => false,
            Some(Value::Bool(value)) => *value,
            Some(other) => panic!("{id}: stricter_than_upstream must be a bool, got {other}"),
        };
        match case["api"].as_str().unwrap_or("") {
            "fast_name_ok" => {
                assert_eq!(
                    case["expected"]["value"], case["upstream"]["result"],
                    "{id}"
                );
                assert!(!flagged, "{id}: fast_name_ok is not on the verdict scale");
            }
            "fast_path_decision" => {
                assert_eq!(case["expected"]["fast"], case["upstream"]["result"], "{id}");
                assert!(
                    !flagged,
                    "{id}: fast_path_decision is not on the verdict scale"
                );
            }
            _ => match (expected_rank(case), upstream_rank(case)) {
                (Some(expected), Some(upstream)) => {
                    assert!(
                        expected >= upstream,
                        "{id}: Rust must be stricter than or equal to upstream ({expected} < {upstream})"
                    );
                    assert_eq!(
                        flagged,
                        expected > upstream,
                        "{id}: stricter_than_upstream flag does not match strictness"
                    );
                }
                _ => assert!(
                    !flagged,
                    "{id}: flagged stricter without a comparable upstream result"
                ),
            },
        }
    }
}
