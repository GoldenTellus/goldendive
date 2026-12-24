use gd_model::{BodyFraming, HttpError, HttpVersion, ResponseHead};

fn head(headers: &[(&str, &str)]) -> ResponseHead {
    ResponseHead {
        version: HttpVersion::Http11,
        status: 200,
        reason: "OK".into(),
        headers: headers
            .iter()
            .map(|(n, v)| (n.to_string(), v.to_string()))
            .collect(),
    }
}

#[test]
fn content_length_parsing_validates_duplicates() {
    assert_eq!(
        head(&[("Content-Length", "42")]).content_length().unwrap(),
        Some(42)
    );
    assert_eq!(
        head(&[("Content-Length", " 5 , 5 ")])
            .content_length()
            .unwrap(),
        Some(5)
    );
    assert_eq!(
        head(&[("Content-Length", "5"), ("content-length", "5")])
            .content_length()
            .unwrap(),
        Some(5)
    );
    assert_eq!(
        head(&[("Content-Length", "5"), ("Content-Length", "6")]).content_length(),
        Err(HttpError::ConflictingContentLength)
    );
    assert_eq!(
        head(&[("Content-Length", "5x")]).content_length(),
        Err(HttpError::InvalidContentLength)
    );
    assert_eq!(
        head(&[("Content-Length", "+5")]).content_length(),
        Err(HttpError::InvalidContentLength)
    );
    assert_eq!(
        head(&[("Content-Length", "")]).content_length(),
        Err(HttpError::InvalidContentLength)
    );
}

#[test]
fn detects_body_framing_modes() {
    assert_eq!(
        head(&[("Content-Length", "12")]).framing().unwrap(),
        BodyFraming::ContentLength(12)
    );
    assert_eq!(
        head(&[("Transfer-Encoding", "gzip, Chunked")])
            .framing()
            .unwrap(),
        BodyFraming::Chunked
    );
    assert_eq!(
        head(&[("Transfer-Encoding", "chunked"), ("Content-Length", "1")])
            .framing()
            .unwrap(),
        BodyFraming::Chunked
    );
    assert_eq!(
        head(&[("Content-Type", "Text/Event-Stream; charset=utf-8")])
            .framing()
            .unwrap(),
        BodyFraming::EventStream
    );
    assert_eq!(
        head(&[
            ("Content-Type", "text/event-stream"),
            ("Content-Length", "3")
        ])
        .framing()
        .unwrap(),
        BodyFraming::ContentLength(3)
    );
    assert_eq!(head(&[]).framing().unwrap(), BodyFraming::CloseDelimited);
    assert_eq!(
        head(&[("Transfer-Encoding", "chunked, gzip")]).framing(),
        Err(HttpError::InvalidTransferEncoding)
    );
    assert_eq!(
        head(&[("Transfer-Encoding", "chunked, chunked")]).framing(),
        Err(HttpError::InvalidTransferEncoding)
    );
}
