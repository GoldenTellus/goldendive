use gd_model::{SseEvent, SseParser};

fn feed_all(parser: &mut SseParser, chunks: &[&[u8]]) -> Vec<SseEvent> {
    let mut events = Vec::new();
    for chunk in chunks {
        events.extend(parser.feed(chunk).unwrap());
    }
    events
}

fn ev(event: &str, data: &str, id: Option<&str>) -> SseEvent {
    SseEvent {
        event: event.into(),
        data: data.into(),
        id: id.map(Into::into),
    }
}

#[test]
fn parses_fields_comments_and_multi_line_data() {
    let mut p = SseParser::default();
    let events = feed_all(
        &mut p,
        &[b": keep-alive\nretry: 3000\nid: 7\nevent: delta\ndata: hel\ndata: lo\n\n"],
    );
    assert_eq!(events, vec![ev("delta", "hel\nlo", Some("7"))]);
    assert_eq!(p.retry(), Some(3000));
    assert_eq!(p.last_event_id(), Some("7"));

    let events = p.feed(b"data: [DONE]\n\n").unwrap();
    assert_eq!(events, vec![ev("message", "[DONE]", Some("7"))]);
}

#[test]
fn field_value_rules_and_ignored_fields() {
    let mut p = SseParser::default();
    let events = feed_all(
        &mut p,
        &[
            b"data:  two spaces\nunknown: x\n:comment\n",
            b"data\n\n",
            b"event:\ndata: x\n\n",
        ],
    );
    assert_eq!(
        events,
        vec![
            ev("message", " two spaces\n", None),
            ev("message", "x", None),
        ]
    );

    let events = feed_all(&mut p, &[b"data:\ndata\ndata:a\n\n"]);
    assert_eq!(events, vec![ev("message", "\n\na", None)]);
}

#[test]
fn id_and_retry_edge_cases() {
    let mut p = SseParser::default();
    let events = feed_all(
        &mut p,
        &[
            b"id: bad\0id\nretry: -1\ndata: a\n\n",
            b"retry: 12x\nretry: 0\nid:\ndata: b\n\n",
        ],
    );
    assert_eq!(
        events,
        vec![ev("message", "a", None), ev("message", "b", Some(""))]
    );
    assert_eq!(p.retry(), Some(0));
    assert_eq!(p.last_event_id(), Some(""));
}

#[test]
fn handles_crlf_cr_and_mixed_line_endings() {
    let mut p = SseParser::default();
    let events = feed_all(
        &mut p,
        &[
            b"event: a\r\ndata: one\r\n\r\n",
            b"data: two\r\r",
            b"data: three\n\n",
        ],
    );
    assert_eq!(
        events,
        vec![
            ev("a", "one", None),
            ev("message", "two", None),
            ev("message", "three", None),
        ]
    );
}

#[test]
fn dispatches_event_with_only_id_but_no_data() {
    let mut p = SseParser::default();
    let events = p.feed(b"id: 42\n\n").unwrap();
    assert!(events.is_empty());
    assert_eq!(p.last_event_id(), Some("42"));
    let events = p.feed(b"data: ok\n\n").unwrap();
    assert_eq!(events, vec![ev("message", "ok", Some("42"))]);
}

#[test]
fn split_chunks_byte_by_byte_with_utf8_bom_and_crlf() {
    let stream = "\u{FEFF}event: message\r\ndata: h\u{e9}llo \u{4e16}\u{754c}\r\n\r\n\
                  id: 9\ndata: \u{1f600}\n\n";
    let bytes = stream.as_bytes();
    let mut p = SseParser::default();
    let mut events = Vec::new();
    for b in bytes {
        events.extend(p.feed(std::slice::from_ref(b)).unwrap());
    }
    assert_eq!(
        events,
        vec![
            ev("message", "h\u{e9}llo \u{4e16}\u{754c}", None),
            ev("message", "\u{1f600}", Some("9")),
        ]
    );
}

#[test]
fn split_crlf_between_chunks_and_event_type_reset() {
    let mut p = SseParser::default();
    let events = feed_all(
        &mut p,
        &[b"event: ping\r", b"\ndata: p\r", b"\n\r", b"\ndata: m\n\n"],
    );
    assert_eq!(
        events,
        vec![ev("ping", "p", None), ev("message", "m", None)]
    );
}

#[test]
fn flush_discards_incomplete_event_and_parser_continues() {
    let mut p = SseParser::default();
    let events = feed_all(&mut p, &[b"event: x\ndata: partial\n"]);
    assert!(events.is_empty());
    assert!(p.flush().unwrap().is_empty());
    assert_eq!(p.last_event_id(), None);

    let events = feed_all(&mut p, &[b"data: complete\n", b"\n"]);
    assert_eq!(events, vec![ev("message", "complete", None)]);
}

#[test]
fn partial_id_is_not_committed_without_dispatch() {
    let mut p = SseParser::default();
    p.feed(b"id: pending\n").unwrap();
    p.flush().unwrap();
    assert_eq!(p.last_event_id(), None);
}
