use gd_core::{
    is_guide_allowed, is_mutating_op, is_readonly_op, ActionEffect, ActionPlan, PlanGroup, Receipt,
};
use gd_protocol::Mode;

#[test]
fn guide_and_readonly_classification() {
    assert!(is_guide_allowed("say"));
    assert!(is_guide_allowed("overlay.draw"));
    assert!(is_guide_allowed("memory.note"));
    assert!(!is_guide_allowed("pointer.click"));
    assert!(is_readonly_op("observe.region"));
    assert!(is_readonly_op("vision.locate_click"));
    assert!(is_mutating_op("pointer.click"));
    assert!(is_mutating_op("type"));
}

#[test]
fn plan_group_validates_size_and_cursor() {
    let mut a = ActionPlan::new("a", Mode::Background, vec![]);
    let mut b = ActionPlan::new("b", Mode::Background, vec![]);
    a.cursor = Some("left".into());
    b.cursor = Some("right".into());
    assert!(PlanGroup::new(vec![a.clone(), b.clone()]).is_ok());
    assert!(PlanGroup::new(vec![a.clone()]).is_err());
    assert!(PlanGroup::new(vec![
        a.clone(),
        a.clone(),
        a.clone(),
        a.clone(),
        a.clone(),
        a
    ])
    .is_err());
    let mut no_cursor = b;
    no_cursor.cursor = None;
    assert!(PlanGroup::new(vec![
        ActionPlan {
            cursor: Some("x".into()),
            ..ActionPlan::new("x", Mode::Background, vec![])
        },
        no_cursor
    ])
    .is_err());
}

#[test]
fn receipt_helpers() {
    let r = Receipt::unverifiable("p", "s", "dry-run");
    assert_eq!(r.effect, ActionEffect::Unverifiable);
    assert_eq!(r.route.as_deref(), Some("dry-run"));
    let refused = Receipt::refused("p", "s", "blocked_readonly");
    assert!(!refused.ok);
    assert_eq!(refused.error_code.as_deref(), Some("blocked_readonly"));
}
