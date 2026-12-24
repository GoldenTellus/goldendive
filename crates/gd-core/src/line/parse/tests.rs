use super::parse_line;
use crate::line::types::{Element, ElementTable, ParsedLine};
use serde_json::json;

fn cmd(line: &str) -> crate::line::types::Command {
    match parse_line(line, Some(1280), Some(800), 0, None).unwrap() {
        ParsedLine::Command(c) => c,
        ParsedLine::Rejected(r) => panic!("rejected: {}", r.reason),
    }
}

#[test]
fn parses_basic_verbs_canonically() {
    let c = cmd("click 10, 20 right x2");
    assert_eq!(c.verb, "click");
    assert_eq!(
        c.args,
        json!({"x": 10, "y": 20, "button": "right", "count": 2})
    );
    assert_eq!(cmd("double 5 6").args, json!({"x": 5, "y": 6}));
    assert_eq!(
        cmd("drag 1 2 3 4").args,
        json!({"x1": 1, "y1": 2, "x2": 3, "y2": 4})
    );
    assert_eq!(cmd("scroll 10 20 0 -5").args["dy"], -5);
    assert_eq!(cmd("wait 500").args, json!({"ms": 500}));
    assert_eq!(cmd("inspect 1 2 100 200").args["w"], 100);
    assert_eq!(cmd("copy 1 2 100 200").verb, "copy");
    assert_eq!(
        cmd("press cmd+shift+a").args,
        json!({"keys": ["cmd", "shift", "a"]})
    );
    assert_eq!(cmd("type \"hello\\nworld\"").args["text"], "hello\nworld");
    assert_eq!(cmd("say \"done\"").verb, "say");
    assert_eq!(
        cmd("task add \"buy milk\"").args,
        json!({"op": "add", "text": "buy milk"})
    );
    assert_eq!(
        cmd("task activate 3").args,
        json!({"op": "activate", "id": 3})
    );
}

#[test]
fn aliases_prose_and_rejections() {
    assert_eq!(cmd("doubleclick 1 2").verb, "double");
    assert_eq!(cmd("sleep 10").verb, "wait");
    assert_eq!(cmd("hover 3 4").verb, "move");
    assert_eq!(cmd("finish \"ok\"").verb, "done");
    assert_eq!(cmd("write \"x\"").verb, "type");
    assert_eq!(cmd("press Enter").args["keys"], json!(["return"]));
    assert_eq!(
        cmd("hold shift").args,
        json!({"key": "shift", "modifier": true})
    );
    assert_eq!(cmd("release all").args, json!({"key": "all"}));
    assert_eq!(
        cmd("hold mouse right").args,
        json!({"key": "mouse", "button": "right", "modifier": false})
    );
    assert_eq!(cmd("move 2.5 3.5").args, json!({"x": 2, "y": 4}));
    assert_eq!(cmd("- click 10, 20").args["x"], 10);
    assert_eq!(cmd("1. click(10, 20)").args["y"], 20);
    assert_eq!(cmd("`press cmd+l`").args["keys"], json!(["cmd", "l"]));
    assert_eq!(cmd("type “smart quotes”").args["text"], "smart quotes");
    assert_eq!(
        cmd("answer “已在必应学术搜索“核废水 论文””").args["text"],
        "已在必应学术搜索“核废水 论文”"
    );
    for prose in [
        "Move the mouse to the file",
        "Type the query into the box",
        "Some prose line",
        "# a comment",
        "// comment",
        "clear the field first",
        "Label the field",
        "Step 1: open settings",
    ] {
        assert!(
            parse_line(prose, Some(1280), Some(800), 0, None).is_none(),
            "{prose}"
        );
    }
    for bad in [
        "wait 50000",
        "click 2000 10",
        "click 1 2 sideways",
        "task activate abc",
        "type \"\"",
        "type \"cut off",
        "press cmd+notakey",
    ] {
        assert!(
            matches!(
                parse_line(bad, Some(1280), Some(800), 0, None),
                Some(ParsedLine::Rejected(_))
            ),
            "{bad}"
        );
    }
}

#[test]
fn element_lines_rewrite_and_check_table() {
    let mut table = ElementTable::new().with_table("t1");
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
    table.insert_value(
        5,
        json!({"n": 5, "role": "AXTextField", "title": "Search", "can_type": true}),
    );
    let c = match parse_line("click #3", None, None, 0, Some(&table)).unwrap() {
        ParsedLine::Command(c) => c,
        other => panic!("{other:?}"),
    };
    assert_eq!(c.verb, "el_press");
    assert_eq!(c.args["el"], 3);
    assert_eq!(c.args["table"], "t1");
    assert_eq!(c.line, "press #3");
    let t = match parse_line("type #5 \"hi\"", None, None, 0, Some(&table)).unwrap() {
        ParsedLine::Command(c) => c,
        other => panic!("{other:?}"),
    };
    assert_eq!(t.verb, "el_type");
    assert_eq!(t.args["text"], "hi");
    assert_eq!(t.line, "type #5 \"hi\"");
    let p = match parse_line("point #5", None, None, 0, Some(&table)).unwrap() {
        ParsedLine::Command(c) => c,
        other => panic!("{other:?}"),
    };
    assert_eq!(p.args["label"], "Search");
    assert_eq!(p.line, "point #5");
    for line in ["press #9", "click #4", "type #4 \"x\"", "rightclick #3"] {
        assert!(
            matches!(
                parse_line(line, None, None, 0, Some(&table)),
                Some(ParsedLine::Rejected(_))
            ),
            "{line}"
        );
    }
    assert!(matches!(
        parse_line("press #3", None, None, 0, None),
        Some(ParsedLine::Rejected(_))
    ));
    assert!(parse_line("Focus on the search field", None, None, 0, None).is_none());
}
