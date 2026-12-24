use super::parse_line;
use crate::line::types::{Command, Element, ElementTable, ParsedLine};

fn cmd(line: &str) -> Command {
    match parse_line(line, Some(1280), Some(800), 0, None).unwrap() {
        ParsedLine::Command(c) => c,
        ParsedLine::Rejected(r) => panic!("rejected: {}", r.reason),
    }
}

#[test]
fn parses_basic_verbs() {
    let c = cmd("click 10, 20 right x2");
    assert_eq!(c.verb, "click");
    assert_eq!(c.args["x"], 10);
    assert_eq!(c.args["button"], "right");
    assert_eq!(c.args["count"], 2);
    let c = cmd("double 5 6");
    assert_eq!(c.verb, "double");
    let c = cmd("drag 1 2 3 4");
    assert_eq!(c.args["from"], serde_json::json!([1, 2]));
    let c = cmd("scroll 10 20 0 -5");
    assert_eq!(c.args["dy"], -5);
    let c = cmd("wait 500");
    assert_eq!(c.args["ms"], 500);
    let c = cmd("inspect 1 2 100 200");
    assert_eq!(c.args["w"], 100);
    let c = cmd("copy 1 2 100 200");
    assert_eq!(c.verb, "copy");
    let c = cmd("press cmd+shift+a");
    assert_eq!(c.args["combo"], "cmd+shift+a");
    let c = cmd("type \"hello\\nworld\"");
    assert_eq!(c.args["text"], "hello\nworld");
    let c = cmd("say \"done\"");
    assert_eq!(c.verb, "say");
}

#[test]
fn aliases_and_prose_and_rejections() {
    assert_eq!(cmd("doubleclick 1 2").verb, "double");
    assert_eq!(cmd("sleep 10").verb, "wait");
    assert_eq!(cmd("hover 3 4").verb, "move");
    assert!(parse_line("Move the mouse to the file", Some(1280), Some(800), 0, None).is_none());
    match parse_line("wait 50000", Some(1280), Some(800), 0, None).unwrap() {
        ParsedLine::Rejected(r) => assert!(r.reason.contains("wait")),
        _ => panic!("expected reject"),
    }
    match parse_line("click 2000 10", Some(1280), Some(800), 0, None).unwrap() {
        ParsedLine::Rejected(_) => {}
        _ => panic!("expected bounds reject"),
    }
    assert!(parse_line("# a comment", None, None, 0, None).is_none());
    assert!(parse_line("Some prose line", None, None, 0, None).is_none());
}

#[test]
fn element_lines_need_table_and_enabled() {
    let mut table = ElementTable::new();
    table.insert(
        3,
        Element {
            id: 3,
            enabled: true,
            can_type: true,
        },
    );
    table.insert(
        4,
        Element {
            id: 4,
            enabled: false,
            can_type: false,
        },
    );
    let c = match parse_line("press #3", None, None, 0, Some(&table)).unwrap() {
        ParsedLine::Command(c) => c,
        _ => panic!(),
    };
    assert_eq!(c.verb, "el_press");
    assert_eq!(c.args["el"], 3);
    let t = match parse_line("type #3 \"hi\"", None, None, 0, Some(&table)).unwrap() {
        ParsedLine::Command(c) => c,
        _ => panic!(),
    };
    assert_eq!(t.verb, "el_type");
    assert_eq!(t.args["text"], "hi");
    assert!(matches!(
        parse_line("press #9", None, None, 0, Some(&table)).unwrap(),
        ParsedLine::Rejected(_)
    ));
    assert!(matches!(
        parse_line("click #4", None, None, 0, Some(&table)).unwrap(),
        ParsedLine::Rejected(_)
    ));
    assert!(matches!(
        parse_line("press #3", None, None, 0, None).unwrap(),
        ParsedLine::Rejected(_)
    ));
}

#[test]
fn draw_verbs_and_point() {
    let c = cmd("point 12 34 \"btn\"");
    assert_eq!(c.verb, "point_at");
    assert_eq!(c.args["label"], "btn");
    let c = cmd("ink box 1 2 3 4");
    assert_eq!(c.verb, "box");
    assert_eq!(c.args["w"], 3);
    let c = cmd("clear");
    assert_eq!(c.verb, "clear");
    let c = cmd("answer \"hello\"");
    assert_eq!(c.verb, "answer");
    let c = cmd("circle 10 20 30");
    assert_eq!(c.args["r"], 30);
}
