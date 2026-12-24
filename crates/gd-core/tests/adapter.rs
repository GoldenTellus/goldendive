use gd_core::{
    command_to_plan, command_to_step, is_guide_allowed, is_readonly_op, parse_line, parsed_to_plan,
    Command, CoordSpace, Element, ElementTable, FrameRef, MappingError, ParsedLine, Target,
};
use gd_protocol::Mode;
use serde_json::json;

fn cmd(line: &str) -> Command {
    match parse_line(line, Some(1280), Some(800), 0, None).expect("parsed") {
        ParsedLine::Command(c) => c,
        ParsedLine::Rejected(r) => panic!("rejected: {}", r.reason),
    }
}

#[test]
fn maps_pointer_and_input_verbs_to_ir() {
    let s = command_to_step("s1", &cmd("click 10 20 right x2")).unwrap();
    assert_eq!(s.op, "pointer.click");
    assert_eq!(
        s.target,
        Some(Target::Point {
            x: 10.0,
            y: 20.0,
            space: CoordSpace::Px
        })
    );
    assert_eq!(s.args["button"], "right");
    assert_eq!(s.args["count"], 2);

    let s = command_to_step("s1", &cmd("double 5 6")).unwrap();
    assert_eq!(s.op, "pointer.click");
    assert_eq!(s.args["count"], 2);

    let s = command_to_step("s1", &cmd("drag 1 2 3 4")).unwrap();
    assert_eq!(s.op, "pointer.drag");
    assert_eq!(s.args["x2"], 3);
    assert_eq!(
        s.target,
        Some(Target::Point {
            x: 1.0,
            y: 2.0,
            space: CoordSpace::Px
        })
    );

    let s = command_to_step("s1", &cmd("scroll 10 20 0 -5")).unwrap();
    assert_eq!(s.op, "pointer.scroll");
    assert_eq!(s.args["dy"], -5);

    let s = command_to_step("s1", &cmd("type \"hello\"")).unwrap();
    assert_eq!(s.op, "text.type");
    let s = command_to_step("s1", &cmd("press cmd+shift+a")).unwrap();
    assert_eq!(s.op, "key.chord");
    assert_eq!(s.args["keys"], json!(["cmd", "shift", "a"]));

    let s = command_to_step("s1", &cmd("hold mouse left")).unwrap();
    assert_eq!(s.op, "pointer.button");
    let s = command_to_step("s1", &cmd("hold shift")).unwrap();
    assert_eq!(s.op, "key.down");
    let s = command_to_step("s1", &cmd("release shift")).unwrap();
    assert_eq!(s.op, "key.up");
}

#[test]
fn maps_observe_control_draw_and_guide_readonly_flags() {
    let s = command_to_step("s1", &cmd("inspect 1 2 100 200")).unwrap();
    assert_eq!(s.op, "observe.region");
    assert!(is_readonly_op(&s.op));
    assert_eq!(
        s.target,
        Some(Target::Region {
            x: 1.0,
            y: 2.0,
            w: 100.0,
            h: 200.0,
            space: CoordSpace::Px
        })
    );
    assert_eq!(
        command_to_step("s1", &cmd("copy 1 2 100 200")).unwrap().op,
        "clipboard.copy"
    );
    assert_eq!(
        command_to_step("s1", &cmd("wait 500")).unwrap().op,
        "wait.duration"
    );
    assert_eq!(
        command_to_step("s1", &cmd("say \"hi\"")).unwrap().op,
        "control.say"
    );
    assert_eq!(
        command_to_step("s1", &cmd("done \"ok\"")).unwrap().op,
        "control.done"
    );
    assert_eq!(
        command_to_step("s1", &cmd("note \"n\"")).unwrap().op,
        "memory.note"
    );
    assert_eq!(
        command_to_step("s1", &cmd("open \"Safari\"")).unwrap().op,
        "app.open"
    );
    assert_eq!(
        command_to_step("s1", &cmd("task add \"do it\""))
            .unwrap()
            .op,
        "task.add"
    );

    let s = command_to_step("s1", &cmd("point 12 34 \"btn\"")).unwrap();
    assert_eq!(s.op, "overlay.point");
    assert!(is_guide_allowed(&s.op));

    let s = command_to_step("s1", &cmd("box 1 2 30 40 \"label\"")).unwrap();
    assert_eq!(s.op, "overlay.draw");
    assert_eq!(s.args["shape"], "box");
    assert!(is_guide_allowed(&s.op));

    let s = command_to_step("s1", &cmd("ink arrow 1 2 3 4")).unwrap();
    assert_eq!(s.op, "overlay.draw");
    assert_eq!(s.args["shape"], "arrow");
}

#[test]
fn maps_element_commands_and_plans() {
    let mut table = ElementTable::new().with_table("t1");
    table.insert(
        3,
        Element {
            id: 3,
            enabled: true,
            can_type: true,
        },
    );
    let parsed = parse_line("press #3", None, None, 0, Some(&table)).unwrap();
    let ParsedLine::Command(c) = parsed else {
        panic!()
    };
    let s = command_to_step("s1", &c).unwrap();
    assert_eq!(s.op, "element.press");
    assert_eq!(
        s.target,
        Some(Target::Element {
            snapshot_id: "t1".into(),
            index: 3
        })
    );
    assert_eq!(s.args["el"], 3);

    let frame = FrameRef {
        seq: Some(7),
        capture_id: Some("c7".into()),
        display: Some(1),
        width: Some(1280),
        height: Some(800),
        scale: Some(2.0),
        ts: Some(100),
    };
    let plan = command_to_plan(
        "p1",
        Mode::Background,
        "s1",
        &cmd("click 1 2"),
        Some(frame.clone()),
    )
    .unwrap();
    assert_eq!(plan.mode, Mode::Background);
    assert_eq!(plan.frame, Some(frame));
    assert_eq!(plan.steps.len(), 1);
}

#[test]
fn rejects_rejected_lines_and_unknown_verbs() {
    let bad = Command {
        verb: "nonsense".into(),
        args: json!({}),
        line: "nonsense".into(),
        index: 4,
    };
    assert!(matches!(
        command_to_step("s", &bad),
        Err(MappingError {
            command_index: Some(4),
            ..
        })
    ));

    let missing = Command {
        verb: "click".into(),
        args: json!({}),
        line: "click".into(),
        index: 1,
    };
    assert!(command_to_step("s", &missing).is_err());

    let rejected = ParsedLine::Rejected(gd_core::Rejected {
        raw: "click 9999 0".into(),
        reason: "outside".into(),
        index: 2,
    });
    let err = parsed_to_plan("p", Mode::DryRun, &[rejected], None).unwrap_err();
    assert_eq!(err.command_index, Some(2));
    let ok = parsed_to_plan(
        "p",
        Mode::DryRun,
        &[
            ParsedLine::Command(cmd("click 1 2")),
            ParsedLine::Command(cmd("wait 10")),
        ],
        None,
    )
    .unwrap();
    assert_eq!(ok.steps.len(), 2);
}
