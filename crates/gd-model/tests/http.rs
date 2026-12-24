use gd_model::{HeadParser, HttpError, HttpLimits, HttpVersion};

#[test]
fn parses_head_incrementally_and_preserves_leftover() {
    let mut parser = HeadParser::new(HttpLimits::default());
    let raw = b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\n\
                X-Test:  value \t\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n";
    let mut got = None;
    for (i, b) in raw.iter().enumerate() {
        if let Some(head) = parser.feed(std::slice::from_ref(b)).unwrap() {
            got = Some(head);
            parser.feed(&raw[i + 1..]).unwrap();
            break;
        }
    }
    let head = got.expect("head completes");
    assert_eq!(head.version, HttpVersion::Http11);
    assert_eq!(head.status, 200);
    assert_eq!(head.reason, "OK");
    assert_eq!(head.header("x-test"), Some("value"));
    assert_eq!(
        head.header("content-type"),
        Some("text/event-stream; charset=utf-8")
    );
    assert!(head.is_event_stream());
    assert!(head.is_chunked());
    assert_eq!(head.headers.len(), 3);
    assert_eq!(parser.leftover(), b"5\r\nhello\r\n");
}

#[test]
fn splits_head_and_body_leftover_across_feeds() {
    let mut parser = HeadParser::new(HttpLimits::default());
    let raw: &[u8] = b"HTTP/1.0 204 No Content\r\nX-A: 1\r\n\r\nBODY";
    assert!(parser.feed(&raw[..10]).unwrap().is_none());
    let head = parser.feed(&raw[10..]).unwrap().expect("head");
    assert_eq!(head.version, HttpVersion::Http10);
    assert_eq!(head.status, 204);
    assert_eq!(head.reason, "No Content");
    assert_eq!(parser.leftover(), b"BODY");
    assert!(parser.is_done());
    assert_eq!(parser.take_leftover(), b"BODY");
    parser.feed(b"more").unwrap();
    assert_eq!(parser.leftover(), b"more");
}

#[test]
fn accepts_empty_reason_and_bare_lf_lines() {
    let mut parser = HeadParser::new(HttpLimits::default());
    let head = parser
        .feed(b"HTTP/1.1 204\nX-Empty:\n\n")
        .unwrap()
        .expect("head");
    assert_eq!(head.status, 204);
    assert_eq!(head.reason, "");
    assert_eq!(head.header("x-empty"), Some(""));
}

#[test]
fn rejects_malformed_status_lines_and_headers() {
    fn err(raw: &[u8]) -> HttpError {
        let mut p = HeadParser::new(HttpLimits::default());
        p.feed(raw).unwrap_err()
    }
    assert_eq!(err(b"HTTP/2 200\r\n\r\n"), HttpError::UnsupportedVersion);
    assert_eq!(err(b"HTTP/1.1 20 OK\r\n\r\n"), HttpError::InvalidStatusLine);
    assert_eq!(
        err(b"HTTP/1.1 2xx OK\r\n\r\n"),
        HttpError::InvalidStatusLine
    );
    assert_eq!(
        err(b"HTTP/9.9 200 OK\r\n\r\n"),
        HttpError::UnsupportedVersion
    );
    assert_eq!(err(b"\r\n"), HttpError::InvalidStatusLine);
    assert_eq!(
        err(b"HTTP/1.1 200 OK\r\nBad Header: 1\r\n\r\n"),
        HttpError::InvalidHeader
    );
    assert_eq!(
        err(b"HTTP/1.1 200 OK\r\nNoColon\r\n\r\n"),
        HttpError::InvalidHeader
    );
    assert_eq!(
        err(b"HTTP/1.1 200 OK\r\nName: a\rb\r\n\r\n"),
        HttpError::InvalidHeader
    );
}

#[test]
fn enforces_head_size_and_count_limits() {
    let limits = HttpLimits {
        max_status_line_bytes: 16,
        max_header_line_bytes: 16,
        max_head_bytes: 64,
        max_headers: 2,
        ..HttpLimits::default()
    };
    let mut p = HeadParser::new(limits);
    assert_eq!(
        p.feed(b"HTTP/1.1 200 OK\r\nX-Long: 1234567890123456\r\n\r\n"),
        Err(HttpError::HeaderLineTooLong)
    );
    let mut p = HeadParser::new(limits);
    assert_eq!(
        p.feed(b"HTTP/1.1 200 VeryLongReason\r\n\r\n"),
        Err(HttpError::StatusLineTooLong)
    );
    let mut p = HeadParser::new(limits);
    assert_eq!(
        p.feed(b"HTTP/1.1 200 OK\r\nA: 1\r\nB: 2\r\nC: 3\r\n\r\n"),
        Err(HttpError::TooManyHeaders)
    );
    let mut p = HeadParser::new(HttpLimits {
        max_head_bytes: 20,
        ..HttpLimits::default()
    });
    assert_eq!(
        p.feed(b"HTTP/1.1 200 OK\r\nX: 1\r\nX: 2\r\nX: 3\r\n\r\n"),
        Err(HttpError::HeadTooLarge)
    );
}
