use gd_model::{ChunkedDecoder, HttpError, HttpLimits};

fn feed_chunks(chunks: &[&[u8]]) -> (Vec<u8>, ChunkedDecoder) {
    let mut decoder = ChunkedDecoder::default();
    let mut body = Vec::new();
    for chunk in chunks {
        let out = decoder.feed(chunk).unwrap();
        body.extend_from_slice(&out.data);
    }
    (body, decoder)
}

#[test]
fn decodes_chunks_extensions_and_trailers() {
    let mut d = ChunkedDecoder::default();
    let out = d
        .feed(b"5;name=value\r\nhello\r\n6\r\n world\r\n0;last=1\r\nX-Sum: 7\r\n\r\n")
        .unwrap();
    assert_eq!(out.data, b"hello world");
    assert!(out.done);
    assert_eq!(out.trailers, vec![("x-sum".to_string(), "7".to_string())]);
    assert_eq!(d.trailers(), out.trailers.as_slice());
    assert!(d.is_done());
    d.finish().unwrap();
}

#[test]
fn decodes_byte_by_byte_and_across_feeds() {
    let raw: &[u8] = b"4;foo=bar\r\nWiki\r\n5\r\npedia\r\n0;z=1\r\n\r\n";
    let mut d = ChunkedDecoder::default();
    let mut body = Vec::new();
    for b in raw {
        let out = d.feed(std::slice::from_ref(b)).unwrap();
        body.extend_from_slice(&out.data);
        if out.done {
            assert_eq!(b, &b'\n');
        }
    }
    assert_eq!(body, b"Wikipedia");
    assert!(d.is_done());
    assert!(d.feed(b"").unwrap().done);
    assert_eq!(d.feed(b"x"), Err(HttpError::UnexpectedTrailingData));
}

#[test]
fn splits_data_crlf_and_trailers_at_every_boundary() {
    let raw = b"3\r\nabc\r\n2\r\nXY\r\n0\r\nA: 1\r\nB: 2\r\n\r\n";
    for cut in 0..raw.len() {
        let (body, decoder) = feed_chunks(&[&raw[..cut], &raw[cut..]]);
        assert_eq!(body, b"abcXY");
        assert!(decoder.is_done());
        assert_eq!(decoder.trailers().len(), 2);
    }
}

#[test]
fn rejects_malformed_chunk_framing() {
    fn err(raw: &[u8]) -> HttpError {
        ChunkedDecoder::default().feed(raw).unwrap_err()
    }
    assert_eq!(err(b"zz\r\n"), HttpError::InvalidChunkSize);
    assert_eq!(err(b"\r\n"), HttpError::InvalidChunkSize);
    assert_eq!(err(b"-1\r\n"), HttpError::InvalidChunkSize);
    assert_eq!(err(b"1\nx\r\n"), HttpError::MalformedChunkEnding);
    assert_eq!(err(b"1\r\nx\n"), HttpError::MalformedChunkEnding);
    assert_eq!(err(b"1\r\nx\rX"), HttpError::MalformedChunkEnding);
    assert_eq!(err(b"0\r\nBad\r\n\r\n"), HttpError::InvalidHeader);
    assert_eq!(err(b"0\r\n\r\njunk"), HttpError::UnexpectedTrailingData);
    assert_eq!(err(b"ffffffffffffffff\r\n"), HttpError::ChunkTooLarge);
}

#[test]
fn reports_incomplete_stream_on_finish() {
    let mut d = ChunkedDecoder::default();
    d.feed(b"4\r\nab").unwrap();
    assert_eq!(d.finish(), Err(HttpError::UnexpectedEof));
    d.feed(b"cd\r\n").unwrap();
    assert_eq!(d.finish(), Err(HttpError::UnexpectedEof));
    d.feed(b"0\r\n").unwrap();
    assert_eq!(d.finish(), Err(HttpError::UnexpectedEof));
    d.feed(b"\r\n").unwrap();
    assert_eq!(d.finish(), Ok(()));
}

#[test]
fn enforces_chunk_and_trailer_limits() {
    let base = HttpLimits {
        max_chunk_line_bytes: 4,
        max_chunk_size: 8,
        max_trailer_bytes: 64,
        max_trailers: 1,
        max_header_line_bytes: 4,
        ..HttpLimits::default()
    };
    let mut d = ChunkedDecoder::new(base);
    assert_eq!(d.feed(b"1;ext=xyz\r\n"), Err(HttpError::ChunkLineTooLong));

    let mut d = ChunkedDecoder::new(base);
    assert_eq!(d.feed(b"9\r\n"), Err(HttpError::ChunkTooLarge));

    let mut d = ChunkedDecoder::new(base);
    assert_eq!(
        d.feed(b"0\r\nVeryLong: 1\r\n\r\n"),
        Err(HttpError::HeaderLineTooLong)
    );

    let mut d = ChunkedDecoder::new(base);
    assert_eq!(
        d.feed(b"0\r\nA: 1\r\nB: 2\r\n\r\n"),
        Err(HttpError::TooManyTrailers)
    );

    let mut d = ChunkedDecoder::new(HttpLimits {
        max_trailer_bytes: 12,
        max_header_line_bytes: 64,
        ..base
    });
    assert_eq!(
        d.feed(b"0\r\nA: 1234567\r\nB: 1\r\n\r\n"),
        Err(HttpError::TrailerTooLarge)
    );
}

#[test]
fn accepts_final_chunk_with_extension_and_uppercase_hex() {
    let mut d = ChunkedDecoder::default();
    let out = d.feed(b"A\r\n0123456789\r\n0;done\r\n\r\n").unwrap();
    assert_eq!(out.data, b"0123456789");
    assert!(out.done);
}
