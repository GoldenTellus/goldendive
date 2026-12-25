use super::*;

fn dims() -> FrameDims {
    FrameDims::new(1000, 500)
}

#[test]
fn norm1000_converts_to_frame_pixels() {
    let (x, y) = point_to_px(500.0, 200.0, CoordSpace::Norm1000, Some(dims())).unwrap();
    assert_eq!((x, y), (500.0, 100.0));
    let err = point_to_px(10.0, 10.0, CoordSpace::Norm1000, None).unwrap_err();
    assert_eq!(err.code, "stale_context");
    assert!(point_to_px(1001.0, 0.0, CoordSpace::Norm1000, Some(dims())).is_err());
}

#[test]
fn px_bounds_and_regions_validate() {
    assert_eq!(
        point_to_px(10.0, 20.0, CoordSpace::Px, Some(dims())).unwrap(),
        (10.0, 20.0)
    );
    assert!(point_to_px(1001.0, 20.0, CoordSpace::Px, Some(dims())).is_err());
    let (x, y, w, h) = region_to_px(
        100.0,
        100.0,
        200.0,
        100.0,
        CoordSpace::Norm1000,
        Some(dims()),
    )
    .unwrap();
    assert_eq!((x, y, w, h), (100.0, 50.0, 200.0, 50.0));
    assert!(region_to_px(0.0, 0.0, 0.0, 10.0, CoordSpace::Px, Some(dims())).is_err());
    assert!(region_to_px(900.0, 0.0, 200.0, 10.0, CoordSpace::Px, Some(dims())).is_err());
}

#[test]
fn snapshot_and_frame_freshness_fail_closed() {
    assert!(validate_element("c7", Some("c7")).is_ok());
    assert!(validate_element("table", Some("c7")).is_ok());
    let err = validate_element("c6", Some("c7")).unwrap_err();
    assert_eq!(err.code, "stale_target");
    let expected = FrameRef {
        seq: Some(1),
        capture_id: Some("c7".into()),
        display: None,
        width: Some(1000),
        height: Some(500),
        scale: None,
        ts: None,
    };
    let current = Frame {
        seq: 1,
        width: 1000,
        height: 500,
        hash: "h".into(),
        capture_id: Some("c7".into()),
    };
    assert!(validate_frame_ref(&expected, &current).is_ok());
    let stale = Frame {
        capture_id: Some("c8".into()),
        ..current.clone()
    };
    assert_eq!(
        validate_frame_ref(&expected, &stale).unwrap_err().code,
        "stale_context"
    );
    let stale_seq = Frame { seq: 2, ..current };
    assert_eq!(
        validate_frame_ref(&expected, &stale_seq).unwrap_err().code,
        "stale_context"
    );
}

#[test]
fn resolve_step_rewrites_norm1000_drag_end() {
    let step = Step::new("s", "pointer.drag")
        .with_target(Target::Point {
            x: 100.0,
            y: 100.0,
            space: CoordSpace::Norm1000,
        })
        .with_args(serde_json::json!({"x2": 500, "y2": 200}));
    let out = resolve_step(&step, Some(dims()), None).unwrap();
    assert_eq!(
        out.target,
        Some(Target::Point {
            x: 100.0,
            y: 50.0,
            space: CoordSpace::Px
        })
    );
    assert_eq!(out.args["x2"], 500.0);
    assert_eq!(out.args["y2"], 100.0);
}
