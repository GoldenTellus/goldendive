use gd_model::{
    provider_event_from_sse, BodyFraming, ChunkedDecoder, HeadParser, HttpLimits, ProviderEvent,
    SseEvent, SseParser,
};

fn ev(event: &str, data: &str) -> SseEvent {
    SseEvent {
        event: event.into(),
        data: data.into(),
        id: None,
    }
}

#[test]
fn maps_sse_events_to_provider_events() {
    assert_eq!(
        provider_event_from_sse(&ev("message", "[DONE]")),
        Some(ProviderEvent::Done)
    );
    assert_eq!(
        provider_event_from_sse(&ev("message", "  [DONE]  ")),
        Some(ProviderEvent::Done)
    );
    assert_eq!(
        provider_event_from_sse(&ev("message", "hello")),
        Some(ProviderEvent::Delta("hello".into()))
    );
    assert_eq!(
        provider_event_from_sse(&ev("error", "rate limited")),
        Some(ProviderEvent::Error("rate limited".into()))
    );
    assert_eq!(provider_event_from_sse(&ev("ping", "x")), None);
}

#[test]
fn head_chunked_and_sse_parsers_compose_incrementally() {
    let sse_body = b"event: message\ndata: hel\ndata: lo\n\n\
                     event: message\ndata: [DONE]\n\n";
    let chunk = format!("{:X}\r\n", sse_body.len());
    let mut raw = Vec::new();
    raw.extend_from_slice(
        b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\
          Transfer-Encoding: chunked\r\n\r\n",
    );
    raw.extend_from_slice(chunk.as_bytes());
    raw.extend_from_slice(sse_body);
    raw.extend_from_slice(b"\r\n0\r\n\r\n");

    let mut heads = HeadParser::new(HttpLimits::default());
    let mut chunked: Option<ChunkedDecoder> = None;
    let mut sse = SseParser::default();
    let mut provider_events = Vec::new();

    for piece in raw.chunks(7) {
        let mut body = Vec::new();
        if chunked.is_none() {
            if let Some(head) = heads.feed(piece).unwrap() {
                assert_eq!(head.framing().unwrap(), BodyFraming::Chunked);
                body.extend_from_slice(heads.leftover());
                chunked = Some(ChunkedDecoder::default());
            }
        } else {
            body.extend_from_slice(piece);
        }
        if let Some(decoder) = chunked.as_mut() {
            let out = decoder.feed(&body).unwrap();
            for event in sse.feed(&out.data).unwrap() {
                if let Some(mapped) = provider_event_from_sse(&event) {
                    provider_events.push(mapped);
                }
            }
        }
    }

    assert!(chunked.expect("decoder created").is_done());
    assert_eq!(
        provider_events,
        vec![ProviderEvent::Delta("hel\nlo".into()), ProviderEvent::Done,]
    );
}
