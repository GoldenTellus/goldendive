use super::*;
use crate::ir::Condition;
use crate::ir::Target;
use serde_json::json;

#[test]
fn validates_gesture_units_and_polylines() {
    let bad_hold = Step::new("s", "pointer.click").with_args(json!({"hold_ms": 5001}));
    assert_eq!(validate_step(&bad_hold).unwrap_err().code, "invalid_args");
    let bad_count = Step::new("s", "pointer.click").with_args(json!({"count": 3}));
    assert!(validate_step(&bad_count).is_err());
    let bad_scroll = Step::new("s", "pointer.scroll").with_args(json!({"direction": "down"}));
    assert!(validate_step(&bad_scroll).is_err());
    let ok_scroll = Step::new("s", "pointer.scroll")
        .with_args(json!({"direction": "down", "pages": 2, "unit": "pages"}));
    assert!(validate_step(&ok_scroll).is_ok());
    let bad_unit = Step::new("s", "pointer.scroll")
        .with_args(json!({"direction": "down", "pages": 2, "unit": "notches"}));
    assert!(validate_step(&bad_unit).is_err());
    let bad_draw = Step::new("s", "canvas.draw").with_args(json!({"polylines": [[[0.0, 0.0]]]}));
    assert!(validate_step(&bad_draw).is_err());
    let ok_draw =
        Step::new("s", "canvas.draw").with_args(json!({"polylines": [[[0.0, 0.0], [1.0, 1.0]]]}));
    assert!(validate_step(&ok_draw).is_ok());
}

#[test]
fn conditions_parse_strictly_and_serialize() {
    assert_eq!(
        condition_from_json(&json!({"ax_contains": "Saved"})),
        Some(Condition::AxContains("Saved".into()))
    );
    assert_eq!(
        condition_from_json(&json!({"screen_changed": true})),
        Some(Condition::ScreenChanged)
    );
    assert!(condition_from_json(&json!({"ax_contains": "a", "vision": "b"})).is_none());
    assert!(condition_from_json(&json!({"screen_changed": false})).is_none());
    assert_eq!(
        condition_to_json(&Condition::Vision("dialog".into())),
        json!({"vision": "dialog"})
    );
}

#[test]
fn secret_steps_never_accept_plaintext() {
    let step = Step::new("s", "secret.fill")
        .with_target(Target::Secret {
            site: "example.com".into(),
            account: None,
        })
        .with_args(json!({"password": "nope"}));
    let err = validate_step(&step).unwrap_err();
    assert_eq!(err.code, "invalid_args");
    assert!(!err.message.contains("nope"));
    assert_eq!(
        secret_request(&step),
        Some(("example.com".to_string(), None))
    );
    let line = safety_line(&step);
    assert_eq!(line, "type #password");
}

#[test]
fn option_requires_element_target() {
    let step = Step::new("s", "pointer.click")
        .with_target(Target::Point {
            x: 1.0,
            y: 2.0,
            space: crate::ir::CoordSpace::Px,
        })
        .with_args(json!({"option": "Delete"}));
    assert!(validate_step(&step).is_err());
}
