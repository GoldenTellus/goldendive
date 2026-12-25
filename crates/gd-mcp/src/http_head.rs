//! Strict HTTP/1.1 request-head parsing for [`crate::http_wire`].
use crate::http::{MAX_HTTP_BODY_BYTES, MAX_HTTP_HEADERS, MAX_HTTP_HEADER_BYTES};
use crate::http_wire::RequestError;

const MAX_REQUEST_LINE_BYTES: usize = 8 * 1024;

pub(crate) struct ParsedHead {
    pub(crate) method: String,
    pub(crate) target: String,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) keep_alive: bool,
    pub(crate) content_length: Option<usize>,
    pub(crate) chunked: bool,
}

pub(crate) fn parse_head(head: &[u8]) -> Result<ParsedHead, RequestError> {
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
    let (chunked, content_length) = framing(&headers)?;
    let keep_alive = connection_keep_alive(&headers);
    Ok(ParsedHead {
        method: method.to_string(),
        target: target.to_string(),
        headers,
        keep_alive,
        content_length,
        chunked,
    })
}

fn connection_keep_alive(headers: &[(String, String)]) -> bool {
    let mut keep_alive = true;
    for (name, value) in headers {
        if !name.eq_ignore_ascii_case("connection") {
            continue;
        }
        for token in value.split(',') {
            if token.trim().eq_ignore_ascii_case("close") {
                keep_alive = false;
            }
        }
    }
    keep_alive
}

fn framing(headers: &[(String, String)]) -> Result<(bool, Option<usize>), RequestError> {
    let mut transfer_tokens = Vec::new();
    for (name, value) in headers {
        if name.eq_ignore_ascii_case("transfer-encoding") {
            for token in value.split(',') {
                let token = token.trim().to_ascii_lowercase();
                if !token.is_empty() {
                    transfer_tokens.push(token);
                }
            }
        }
    }
    let mut lengths = headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .map(|(_, value)| value);
    let length = match lengths.next() {
        None => None,
        Some(value) => {
            if lengths.next().is_some() {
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
            Some(length)
        }
    };
    if !transfer_tokens.is_empty() {
        if length.is_some() {
            return Err(RequestError::BadRequest);
        }
        if transfer_tokens.as_slice() == ["chunked"] {
            return Ok((true, None));
        }
        return Err(RequestError::TransferEncodingUnsupported);
    }
    Ok((false, length))
}

pub(crate) fn is_tchar(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte)
}

pub(crate) fn is_field_byte(byte: u8) -> bool {
    byte == b'\t' || (0x20..=0x7e).contains(&byte)
}
