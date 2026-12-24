use gd_protocol::{validate_wire_command, WireCommand};

fn base(line: &str) -> WireCommand {
    WireCommand {
        cmd_id: "1".into(),
        line: line.into(),
        mode: None,
        target: None,
        element: None,
        seq: None,
        frame_seq: None,
        frame_ts: None,
        epoch: None,
        elapsed_credit_ms: None,
        readonly_mode: None,
        ax_only: None,
        single_window: None,
        after_click: None,
        private_click_seq: None,
        open_folder: None,
        image: None,
        plan_id: None,
        cursor: None,
        ir: None,
    }
}

#[test]
fn plain_commands_and_optional_ir_fields_remain_valid() {
    let mut c = base("click 10 20");
    assert!(validate_wire_command(&c).is_ok());
    c.mode = Some("background".into());
    c.target = Some(serde_json::json!({"x": 10, "y": 20}));
    c.plan_id = Some("p1".into());
    c.ir = Some(serde_json::json!({"op": "pointer.click"}));
    assert!(validate_wire_command(&c).is_ok());
}

#[test]
fn private_click_requires_full_shape_and_forbids_extras() {
    let mut c = base("click 10 20");
    c.private_click_seq = Some(3);
    assert!(validate_wire_command(&c).is_err());
    c.seq = Some(7);
    c.frame_seq = Some(7);
    c.mode = Some("background".into());
    assert!(validate_wire_command(&c).is_ok());

    let mut zero = c.clone();
    zero.private_click_seq = Some(0);
    assert!(validate_wire_command(&zero).is_err());
    let mut wrong_line = c.clone();
    wrong_line.line = "click 10 20 right".into();
    assert!(validate_wire_command(&wrong_line).is_err());
    let mut wrong_mode = c.clone();
    wrong_mode.mode = Some("drive".into());
    assert!(validate_wire_command(&wrong_mode).is_err());
    for mutate in [
        |c: &mut WireCommand| c.target = Some(serde_json::json!({})),
        |c: &mut WireCommand| c.element = Some(serde_json::json!({})),
        |c: &mut WireCommand| c.image = Some(serde_json::json!({})),
        |c: &mut WireCommand| c.open_folder = Some(serde_json::json!({})),
        |c: &mut WireCommand| c.after_click = Some("x".into()),
        |c: &mut WireCommand| c.ax_only = Some(true),
        |c: &mut WireCommand| c.frame_ts = Some(1.0),
        |c: &mut WireCommand| c.epoch = Some(1),
        |c: &mut WireCommand| c.elapsed_credit_ms = Some(1.0),
        |c: &mut WireCommand| c.readonly_mode = Some(false),
        |c: &mut WireCommand| c.single_window = Some(true),
    ] {
        let mut bad = c.clone();
        mutate(&mut bad);
        assert!(validate_wire_command(&bad).is_err());
    }
}

#[test]
fn single_window_requires_background_arrow_and_no_extras() {
    let mut c = base("press up");
    c.single_window = Some(true);
    assert!(validate_wire_command(&c).is_err());
    c.mode = Some("background".into());
    c.frame_seq = Some(9);
    assert!(validate_wire_command(&c).is_ok());
    for line in ["press left", "press right", "press down"] {
        c.line = line.into();
        assert!(validate_wire_command(&c).is_ok());
    }
    let mut bad_line = c.clone();
    bad_line.line = "press return".into();
    assert!(validate_wire_command(&bad_line).is_err());
    let mut false_flag = c.clone();
    false_flag.single_window = Some(false);
    assert!(validate_wire_command(&false_flag).is_err());
    let mut extra = c.clone();
    extra.target = Some(serde_json::json!({}));
    assert!(validate_wire_command(&extra).is_err());
    let mut both = c.clone();
    both.private_click_seq = Some(1);
    both.seq = Some(1);
    assert!(validate_wire_command(&both).is_err());
}
