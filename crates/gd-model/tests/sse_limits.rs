use gd_model::{SseError, SseLimits, SseParser};

fn parser(max_line_bytes: usize, max_event_bytes: usize) -> SseParser {
    SseParser::new(SseLimits {
        max_line_bytes,
        max_event_bytes,
    })
}

#[test]
fn line_limit_accepts_exact_boundary_and_rejects_overflow() {
    let mut p = parser(8, 1024);
    let events = p.feed(b"data:123\n\n").unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].data, "123");

    let mut p = parser(8, 1024);
    assert_eq!(
        p.feed(b"data:1234\n\n"),
        Err(SseError::LineTooLong { limit: 8 })
    );
}

#[test]
fn line_limit_applies_before_terminator_across_chunks() {
    let mut p = parser(4, 1024);
    assert!(p.feed(b"data").unwrap().is_empty());
    assert_eq!(p.feed(b":x"), Err(SseError::LineTooLong { limit: 4 }));
}

#[test]
fn event_limit_counts_data_separator_and_event_field() {
    let mut p = parser(1024, 8);
    let events = p.feed(b"data:1234567\n\n").unwrap();
    assert_eq!(events[0].data, "1234567");

    let mut p = parser(1024, 8);
    assert_eq!(
        p.feed(b"data:12345\ndata:67\n\n"),
        Err(SseError::EventTooLong { limit: 8 })
    );

    let mut p = parser(1024, 8);
    assert_eq!(
        p.feed(b"event:abcdef\ndata:123\n\n"),
        Err(SseError::EventTooLong { limit: 8 })
    );
}

#[test]
fn event_limit_resets_after_dispatch() {
    let mut p = parser(1024, 8);
    let events = p.feed(b"data:1234567\n\ndata:89\n\n").unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].data, "1234567");
    assert_eq!(events[1].data, "89");
}

#[test]
fn flush_clears_pending_event_budget() {
    let mut p = parser(1024, 4);
    assert!(p.feed(b"data:123").is_ok());
    p.flush().unwrap();
    let events = p.feed(b"data:12\n\n").unwrap();
    assert_eq!(events[0].data, "12");
}

#[test]
fn id_and_event_fields_share_event_budget() {
    let mut p = parser(1024, 8);
    assert_eq!(
        p.feed(b"event:abcdef\nid:ghij\n"),
        Err(SseError::EventTooLong { limit: 8 })
    );
}

#[test]
fn zero_limits_reject_any_payload() {
    let mut p = parser(0, 0);
    assert_eq!(p.feed(b"\n"), Ok(Vec::new()));
    assert_eq!(
        p.feed(b"data: x\n\n"),
        Err(SseError::LineTooLong { limit: 0 })
    );
}
