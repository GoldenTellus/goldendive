//! Bounded HTTP/1.1 wire parsing for [`crate::http_server`].
//!
//! Reads one request from a blocking stream: CRLF line endings only, `HTTP/1.1`,
//! origin-form targets, token header names and a `Content-Length` body up to
//! the shared body limit. `Transfer-Encoding` (including chunked) is rejected.
use std::io::{self, Read};

use crate::http::{MAX_HTTP_BODY_BYTES, MAX_HTTP_HEADERS, MAX_HTTP_HEADER_BYTES};

const MAX_REQUEST_LINE_BYTES: usize = 8 * 1024;
const MAX_HEAD_BYTES: usize = MAX_HTTP_HEADER_BYTES + 16 * 1024;

pub(crate) struct WireRequest {
    pub(crate) method: String,
    pub(crate) target: String,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: Vec<u8>,
}

struct HeadBytes {
    head: Vec<u8>,
    leftover: Vec<u8>,
}

pub(crate) enum RequestError {
    BadRequest,
    HeaderTooLarge,
    TransferEncodingUnsupported,
    PayloadTooLarge,
    Io(io::Error),
}

impl RequestError {
    pub(crate) fn status(&self) -> u16 {
        match self {
            Self::BadRequest => 400,
            Self::HeaderTooLarge => 431,
            Self::TransferEncodingUnsupported => 501,
            Self::PayloadTooLarge => 413,
            Self::Io(_) => 500,
        }
    }
}

pub(crate) fn read_request(reader: &mut impl Read) -> Result<Option<WireRequest>, RequestError> {
    let Some(bytes) = read_head(reader)? else {
        return Ok(None);
    };
    let mut request = parse_head(&bytes.head)?;
    let length = content_length(&request.headers)?;
    request.body = read_body(reader, bytes.leftover, length)?;
    Ok(Some(request))
}

fn parse_head(head: &[u8]) -> Result<WireRequest, RequestError> {
    let text = std::str::from_utf8(head).map_err(|_| RequestError::BadRequest)?;
    let mut lines = text.split("\r\n");
    let request_line = lines.next().ok_or(RequestError::BadRequest)?;
    if request_line.len() > MAX_REQUEST_LINE_BYTES {
        return Err(RequestError::BadRequest);
    }
    let mut parts = request_line.split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(RequestError::BadRequest);
    };
    let valid_target =
        target.starts_with('/') && target.bytes().all(|b| (0x21..=0x7e).contains(&b));
    if method.is_empty() || !method.bytes().all(is_tchar) || !valid_target || version != "HTTP/1.1"
    {
        return Err(RequestError::BadRequest);
    }
    let mut headers = Vec::new();
    let mut total = 0usize;
    for line in lines {
        if line.starts_with(' ') || line.starts_with('\t') {
            return Err(RequestError::BadRequest);
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(RequestError::BadRequest);
        };
        let value = value.trim_matches([' ', '\t']);
        if name.is_empty() || !name.bytes().all(is_tchar) || !value.bytes().all(is_field_byte) {
            return Err(RequestError::BadRequest);
        }
        if headers.len() == MAX_HTTP_HEADERS {
            return Err(RequestError::HeaderTooLarge);
        }
        total = total.saturating_add(name.len()).saturating_add(value.len());
        if total > MAX_HTTP_HEADER_BYTES {
            return Err(RequestError::HeaderTooLarge);
        }
        headers.push((name.to_string(), value.to_string()));
    }
    Ok(WireRequest {
        method: method.to_string(),
        target: target.to_string(),
        headers,
        body: Vec::new(),
    })
}

fn content_length(headers: &[(String, String)]) -> Result<usize, RequestError> {
    if headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("transfer-encoding"))
    {
        return Err(RequestError::TransferEncodingUnsupported);
    }
    let mut values = headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .map(|(_, value)| value);
    let Some(value) = values.next() else {
        return Ok(0);
    };
    if values.next().is_some() {
        return Err(RequestError::BadRequest);
    }
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(RequestError::BadRequest);
    }
    let mut length = 0usize;
    for byte in value.bytes() {
        length = length
            .saturating_mul(10)
            .saturating_add(usize::from(byte - b'0'));
        if length > MAX_HTTP_BODY_BYTES {
            return Err(RequestError::PayloadTooLarge);
        }
    }
    Ok(length)
}

fn read_head(reader: &mut impl Read) -> Result<Option<HeadBytes>, RequestError> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            if pos > MAX_HEAD_BYTES {
                return Err(RequestError::HeaderTooLarge);
            }
            let leftover = buf[pos + 4..].to_vec();
            buf.truncate(pos);
            return Ok(Some(HeadBytes {
                head: buf,
                leftover,
            }));
        }
        if buf.len() >= MAX_HEAD_BYTES {
            return Err(RequestError::HeaderTooLarge);
        }
        match reader.read(&mut chunk) {
            Ok(0) if buf.is_empty() => return Ok(None),
            Ok(0) => return Err(RequestError::BadRequest),
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(RequestError::Io(e)),
        }
    }
}

fn read_body(
    reader: &mut impl Read,
    mut body: Vec<u8>,
    length: usize,
) -> Result<Vec<u8>, RequestError> {
    if body.len() >= length {
        body.truncate(length);
        return Ok(body);
    }
    let mut remaining = length - body.len();
    let mut chunk = [0u8; 8192];
    while remaining > 0 {
        let want = remaining.min(chunk.len());
        match reader.read(&mut chunk[..want]) {
            Ok(0) => return Err(RequestError::BadRequest),
            Ok(n) => {
                body.extend_from_slice(&chunk[..n]);
                remaining -= n;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(RequestError::Io(e)),
        }
    }
    Ok(body)
}

fn is_tchar(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte)
}

fn is_field_byte(byte: u8) -> bool {
    byte == b'\t' || (0x20..=0x7e).contains(&byte)
}
