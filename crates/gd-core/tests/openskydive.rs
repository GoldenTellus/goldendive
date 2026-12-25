//! Fixture-driven OpenSkydive step DSL -> IR adapter tests.
//! Fixture provenance: OpenSkydive@d4d9796d (v0.1.53), MIT; see `fixtures/openskydive_dsl.json`.

use gd_core::{
    group_from_value, outcome_from_result, plan_from_value, AxElement, Condition, CoordSpace,
    FrameRef, MappingClass, MappingError, OpenSkydiveContext, Target,
};
use gd_protocol::Mode;
use serde_json::{json, Value};

const FIXTURE: &str = include_str!("fixtures/openskydive_dsl.json");

fn fixture() -> Value {
    serde_json::from_str(FIXTURE).expect("fixture json")
}

fn frame(value: &Value) -> Option<FrameRef> {
    let object = value.as_object()?;
    Some(FrameRef {
        seq: object.get("seq").and_then(Value::as_u64).map(|v| v as u32),
        capture_id: object
            .get("capture_id")
            .and_then(Value::as_str)
            .map(str::to_string),
        display: object
            .get("display")
            .and_then(Value::as_u64)
            .map(|v| v as u32),
        width: object
            .get("width")
            .and_then(Value::as_u64)
            .map(|v| v as u32),
        height: object
            .get("height")
            .and_then(Value::as_u64)
            .map(|v| v as u32),
        scale: object
            .get("scale")
            .and_then(Value::as_f64)
            .map(|v| v as f32),
        ts: object.get("ts").and_then(Value::as_u64),
    })
}

fn context<'a>(doc: &'a Value, case: &'a Value) -> OpenSkydiveContext<'a> {
    let dump_name = case.get("ax_dump").and_then(Value::as_str);
    OpenSkydiveContext {
        frame: case.get("frame").and_then(frame),
        capture_id: case
            .get("capture_id")
            .and_then(Value::as_str)
            .map(str::to_string),
        current_capture_id: case
            .get("current_capture_id")
            .and_then(Value::as_str)
            .map(str::to_string),
        ax_dump: dump_name.and_then(|name| doc["ax_dumps"][name].as_str()),
    }
}

fn class_from_name(name: &str) -> MappingClass {
    match name {
        "coordinate_space" => MappingClass::CoordinateSpace,
        "stateful_gesture" => MappingClass::StatefulGesture,
        "units" => MappingClass::Units,
        "draw_target" => MappingClass::DrawTarget,
        "missing_verb" => MappingClass::MissingVerb,
        "receipt" => MappingClass::Receipt,
        "snapshot" => MappingClass::Snapshot,
        "element_target" => MappingClass::ElementTarget,
        "validation" => MappingClass::Validation,
        other => panic!("unknown class {other}"),
    }
}

fn assert_err_class(
    result: Result<impl std::fmt::Debug, MappingError>,
    class: MappingClass,
    name: &str,
) {
    let err = result.expect_err(name);
    assert_eq!(err.class, Some(class), "{name}: {err:?}");
    assert!(!err.reason.is_empty(), "{name}: empty reason");
}

#[test]
fn fixture_carries_upstream_provenance() {
    let doc = fixture();
    assert_eq!(doc["_provenance"]["source"], "OpenSkydive@d4d9796d");
    assert_eq!(doc["_provenance"]["license"], "MIT");
}

#[test]
fn maps_fixture_plan_cases_to_ir() {
    let doc = fixture();
    let cases = doc["plan_cases"].as_array().expect("plan cases");
    assert!(cases.len() >= 2);

    let calc = &cases[0];
    let ctx = context(&doc, calc);
    let plan = plan_from_value("calc", Mode::Background, &calc["plan"], &ctx).expect("map calc");
    let ops: Vec<&str> = plan.steps.iter().map(|s| s.op.as_str()).collect();
    assert_eq!(
        ops,
        calc["expected"]["ops"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect::<Vec<_>>()
    );
    assert_eq!(plan.app.as_deref(), Some("calculatorapp.exe"));
    assert_eq!(plan.timeout_ms, Some(8000));
    assert_eq!(plan.until, Some(Condition::AxContains("42".into())));
    assert_eq!(plan.steps[0].step_id, "s0");
    for (step, expected_index) in plan.steps[..3].iter().zip([34, 35, 28]) {
        assert_eq!(
            step.target,
            Some(Target::Element {
                snapshot_id: "c7".into(),
                index: expected_index
            })
        );
    }
    assert_eq!(
        plan.steps[3].target,
        Some(Target::Element {
            snapshot_id: "c7".into(),
            index: 10
        })
    );
    assert_eq!(plan.steps[3].args["direction"], "down");
    assert_eq!(plan.steps[3].args["pages"], 1.0);
    assert_eq!(plan.steps[3].args["unit"], "pages");
    // AX element lookup consumed the tree and kept the resolved index in args too.
    assert_eq!(plan.steps[0].args["click"], "num1Button");

    let gestures = &cases[1];
    let ctx = context(&doc, gestures);
    let plan =
        plan_from_value("g", Mode::Background, &gestures["plan"], &ctx).expect("map gestures");
    let expected_ops: Vec<&str> = gestures["expected"]["ops"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(
        plan.steps.iter().map(|s| s.op.as_str()).collect::<Vec<_>>(),
        expected_ops
    );
    assert_eq!(
        plan.steps[0].target,
        Some(Target::Point {
            x: 10.0,
            y: 20.0,
            space: CoordSpace::Px
        })
    );
    assert_eq!(plan.steps[0].args["hold_ms"], 5000);
    assert_eq!(plan.steps[0].args["count"], 2);
    assert_eq!(plan.steps[0].args["modifiers"], json!(["cmd", "shift"]));
    assert_eq!(plan.steps[1].args["text"], "hello world");
    assert_eq!(plan.steps[1].args["to"], "Stitch");
    assert_eq!(plan.steps[2].args["key"], "Return");
    assert_eq!(plan.steps[2].args["repeat"], 3);
    assert_eq!(plan.steps[3].args["modifiers"], json!(["alt"]));
    assert_eq!(
        plan.steps[3].target,
        Some(Target::Point {
            x: 1.0,
            y: 2.0,
            space: CoordSpace::Px
        })
    );
    assert_eq!(
        plan.steps[4].args["condition"],
        json!({"ax_contains": "Saved"})
    );
    assert_eq!(plan.steps[4].args["timeout_ms"], 1500);
    assert_eq!(plan.steps[5].args["ms"], 250.0);
    assert_eq!(plan.steps[5].args["unit"], "ms");
    assert_eq!(plan.steps[6].args["description"], "Send button");
    assert_eq!(
        plan.steps[8].target,
        Some(Target::Secret {
            site: "example.com".into(),
            account: Some("me".into())
        })
    );
    assert_eq!(plan.steps[8].args["site"], "example.com");
    assert!(plan.steps[8].args.get("password").is_none());
    assert_eq!(plan.steps[9].args["axis"], "x");
    assert_eq!(plan.steps[9].args["unit"], "s");
    assert_eq!(plan.steps[10].args["draw_target"], "background");
    assert_eq!(plan.steps[11].args["draw_target"], "front-mouse");
}

#[test]
fn fixture_error_classes_are_structured() {
    let doc = fixture();
    for case in doc["error_cases"].as_array().expect("error cases") {
        if case.get("skip").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let name = case["name"].as_str().unwrap();
        let ctx = context(&doc, case);
        let class = class_from_name(case["class"].as_str().unwrap());
        let result = plan_from_value("err", Mode::Background, &case["plan"], &ctx);
        assert_err_class(result, class, name);
    }
}

#[test]
fn group_mapping_handles_cursors_and_invalid_lists() {
    let doc = fixture();
    let groups = &doc["group_cases"];
    let ctx = OpenSkydiveContext::default();
    let group =
        group_from_value("g", Mode::Background, &groups["valid"], &ctx).expect("valid group");
    assert_eq!(group.plans.len(), 2);
    assert_eq!(group.plans[0].cursor.as_deref(), Some("left"));
    assert_eq!(group.plans[0].plan_id, "g-left");
    assert_eq!(group.plans[1].cursor.as_deref(), Some("right"));

    let auto = group_from_value("g", Mode::Background, &groups["auto_cursor"], &ctx).unwrap();
    assert_eq!(auto.plans[0].cursor.as_deref(), Some("1"));
    assert_eq!(auto.plans[1].cursor.as_deref(), Some("2"));

    let err =
        group_from_value("g", Mode::Background, &groups["duplicate_cursor"], &ctx).unwrap_err();
    assert_eq!(err.class, Some(MappingClass::Validation));
    let err = group_from_value("g", Mode::Background, &groups["too_few"], &ctx).unwrap_err();
    assert_eq!(err.class, Some(MappingClass::Validation));
}

#[test]
fn fixture_result_cases_map_to_receipts_and_errors() {
    let doc = fixture();
    let cases = doc["result_cases"].as_array().expect("result cases");
    let ctx = OpenSkydiveContext::default();
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let plan = plan_from_value("res", Mode::Background, &case["plan"], &ctx)
            .unwrap_or_else(|e| panic!("{name}: plan map failed: {e:?}"));
        if let Some(error_class) = case.get("error_class").and_then(Value::as_str) {
            let err = outcome_from_result(&plan, &case["result"]).expect_err(name);
            assert_eq!(
                err.class,
                Some(class_from_name(error_class)),
                "{name}: {err:?}"
            );
            continue;
        }
        let mapped = outcome_from_result(&plan, &case["result"])
            .unwrap_or_else(|e| panic!("{name}: result map failed: {e:?}"));
        match name {
            "success_with_until" => {
                assert_eq!(mapped.outcome.effect, gd_core::ActionEffect::Confirmed);
                assert_eq!(mapped.outcome.receipts.len(), 3);
                assert_eq!(mapped.outcome.receipts[0].step_id.as_deref(), Some("s0"));
                assert_eq!(mapped.outcome.receipts[1].step_id.as_deref(), Some("s1"));
                assert_eq!(mapped.outcome.receipts[2].step_id.as_deref(), Some("until"));
                assert_eq!(
                    mapped.outcome.receipts[0].route.as_deref(),
                    Some("skylight")
                );
                assert_eq!(
                    mapped.outcome.receipts[0].evidence,
                    Some(json!("ax readback matched"))
                );
                assert_eq!(
                    mapped.outcome.receipts[1].effect,
                    gd_core::ActionEffect::Unverifiable
                );
                assert!(mapped.outcome.receipts[1].ok);
                assert_eq!(mapped.outcome.receipts[2].route.as_deref(), Some("wait"));
                assert_eq!(mapped.capture_id.as_deref(), Some("c7"));
                assert!(mapped.timing.is_some());
                assert!(!mapped.outcome.timed_out);
            }
            "refused_needs_focus" => {
                assert_eq!(mapped.outcome.effect, gd_core::ActionEffect::Refused);
                assert!(!mapped.outcome.receipts[0].ok);
                assert_eq!(
                    mapped.outcome.receipts[0].error_code.as_deref(),
                    Some("refused")
                );
                assert!(mapped.outcome.receipts[0].hint.is_some());
                assert!(mapped.failed.is_some());
            }
            "until_wait_timeout" => {
                assert_eq!(mapped.outcome.effect, gd_core::ActionEffect::SuspectedNoop);
                assert!(mapped.outcome.timed_out);
                assert_eq!(mapped.outcome.receipts[1].step_id.as_deref(), Some("until"));
                assert_eq!(
                    mapped.outcome.receipts[1].error_code.as_deref(),
                    Some("wait_timeout")
                );
            }
            "aborted_partial" => {
                assert_eq!(mapped.outcome.effect, gd_core::ActionEffect::Partial);
                assert!(mapped.outcome.aborted);
                assert_eq!(
                    mapped.outcome.receipts[0].error_code.as_deref(),
                    Some("aborted")
                );
            }
            "suspected_noop_covered" => {
                assert_eq!(mapped.outcome.effect, gd_core::ActionEffect::SuspectedNoop);
                assert!(mapped.outcome.receipts[0].ok);
            }
            "unverifiable_only" => {
                assert_eq!(mapped.outcome.effect, gd_core::ActionEffect::Unverifiable);
                assert!(mapped.outcome.receipts[0].ok);
                assert_eq!(
                    mapped.outcome.receipts[0].route.as_deref(),
                    Some("skylight")
                );
            }
            other => panic!("unexpected result case {other}"),
        }
    }
}

#[test]
fn capture_tokens_and_freshness_match_upstream() {
    assert_eq!(
        gd_core::parse_capture_token(" c42:17 "),
        Some(("c42".to_string(), 17))
    );
    assert_eq!(gd_core::parse_capture_token("17"), None);
    assert_eq!(gd_core::parse_capture_token("c:17"), None);
    assert_eq!(gd_core::format_capture_token("c7", 17), "c7:17");

    let ctx = OpenSkydiveContext {
        current_capture_id: Some("c7".into()),
        ..Default::default()
    };
    let plan = plan_from_value(
        "p",
        Mode::Background,
        &json!({"app": "Calc", "steps": [{"click": "c7:17"}]}),
        &ctx,
    )
    .unwrap();
    assert_eq!(
        plan.steps[0].target,
        Some(Target::Element {
            snapshot_id: "c7".into(),
            index: 17
        })
    );
    assert_eq!(
        plan.frame.as_ref().and_then(|f| f.capture_id.as_deref()),
        Some("c7")
    );

    let stale = plan_from_value(
        "p",
        Mode::Background,
        &json!({"app": "Calc", "steps": [{"click": "c6:17"}]}),
        &ctx,
    )
    .unwrap_err();
    assert_eq!(stale.class, Some(MappingClass::Snapshot));
    assert!(stale.reason.contains("stale snapshot target"));
}

#[tokio::test]
async fn mapped_plan_executes_through_engine_fake() {
    use gd_core::{ActionEffect, Engine, FakeExecutor};
    let ctx = OpenSkydiveContext::default();
    let plan = plan_from_value(
        "e2e",
        Mode::Background,
        &json!({
            "app": "Notes",
            "steps": [{"type": "hello"}, {"key": "Return"}],
            "until": {"ax_contains": "hello"},
            "timeout_ms": 100
        }),
        &ctx,
    )
    .unwrap();
    let exec = FakeExecutor::new();
    let out = Engine::run(&plan, &exec).await.unwrap();
    assert_eq!(out.effect, ActionEffect::Confirmed);
    assert_eq!(out.receipts.len(), 2);
    assert_eq!(out.receipts[0].step_id.as_deref(), Some("s0"));
    assert_eq!(exec.dispatched_ops(), vec!["text.type", "key.chord"]);
    assert_eq!(
        exec.conditions(),
        vec![Condition::AxContains("hello".into())]
    );
}

#[test]
fn ax_dump_fixture_lists_expected_elements() {
    let doc = fixture();
    let els: Vec<AxElement> = gd_core::ax_elements(doc["ax_dumps"]["calc"].as_str().unwrap());
    assert_eq!(els.len(), 6);
}
