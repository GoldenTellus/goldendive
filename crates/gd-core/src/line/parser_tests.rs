use super::*;

#[test]
fn streams_lines_across_chunks() {
    let mut p = LineParser::new(Some(1280), Some(800));
    assert_eq!(p.feed("click 1 2\nclick ", None).len(), 1);
    let out = p.feed("3 4\nhello world\nclick 5 6", None);
    assert_eq!(out.len(), 1);
    assert_eq!(p.prose(), &["hello world".to_string()]);
    assert_eq!(p.buffer(), "click 5 6");
    assert_eq!(p.flush(None).len(), 1);
    assert!(p.buffer().is_empty());
}

#[test]
fn fences_prose_and_indices() {
    let mut p = LineParser::new(None, None);
    let out = p.feed("```\nclick 1 2\npress return\n```\ndone \"ok\"\n", None);
    assert_eq!(out.len(), 3);
    assert_eq!(p.count(), 3);
    assert!(!p.in_fence());
    let mut p = LineParser::new(None, None);
    let out = p.feed("```json\nsome prose\n```\n", None);
    assert!(out.is_empty());
    assert!(!p.in_fence());
    assert_eq!(p.prose(), &["some prose".to_string()]);
}

#[test]
fn norm1000_scales_and_round_trips() {
    let mut p = LineParser::new_norm1000(1000, 500);
    let out = p.feed(
        "click 500 500\nbox 100 100 200 200 \"x\"\nline 100 100 100 101\n",
        None,
    );
    assert_eq!(out.len(), 3);
    match &out[0] {
        ParsedLine::Command(c) => {
            assert_eq!(c.verb, "click");
            assert_eq!(c.args["x"], 500);
            assert_eq!(c.args["y"], 250);
            assert_eq!(c.line, "click 500 250 left");
        }
        other => panic!("{other:?}"),
    }
    match &out[1] {
        ParsedLine::Command(c) => assert_eq!(c.args["w"], 200),
        other => panic!("{other:?}"),
    }
    match &out[2] {
        ParsedLine::Rejected(r) => assert!(r.reason.contains("different points")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn norm1000_needs_frame_size() {
    assert!(LineParser::with_space(None, Some(10), LineSpace::Norm1000).is_err());
    assert!(LineParser::with_space(Some(0), Some(10), LineSpace::Norm1000).is_err());
    assert!(LineParser::with_space(Some(10), Some(10), LineSpace::Pixels).is_ok());
}

#[test]
fn flush_handles_blank_tail() {
    let mut p = LineParser::new(None, None);
    assert!(p.flush(None).is_empty());
    assert!(p.feed("say hi", None).is_empty());
    assert_eq!(p.buffer(), "say hi");
    let out = p.flush(None);
    assert_eq!(out.len(), 1);
    assert_eq!(p.count(), 1);
}
