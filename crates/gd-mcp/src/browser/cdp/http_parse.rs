//! Bounded HTTP/1.1 response parsing for loopback DevTools discovery.
use crate::browser::error::BrowserError;

/// Maximum decoded discovery response body.
pub const MAX_DISCOVERY_BYTES: usize = 1024 * 1024;
pub(crate) const MAX_HEADER_BYTES: usize = 16 * 1024;

/// Decode a raw loopback discovery response; `Ok(None)` means more bytes are
/// needed. Non-200 statuses (including redirects) and oversized bodies error.
pub(crate) fn decode_response(raw: &[u8], eof: bool) -> Result<Option<Vec<u8>>, BrowserError> {
    let Some(header_end) = find_bytes(raw, b"\r\n\r\n") else {
        if raw.len() > MAX_HEADER_BYTES {
            return Err(BrowserError::new(
                "cdp_invalid_response",
                "DevTools discovery headers are too large",
            ));
        }
        if eof {
            return Err(invalid_response());
        }
        return Ok(None);
    };
    if header_end > MAX_HEADER_BYTES {
        return Err(BrowserError::new(
            "cdp_invalid_response",
            "DevTools discovery headers are too large",
        ));
    }
    let header_text = std::str::from_utf8(&raw[..header_end]).map_err(|_| invalid_response())?;
    let mut lines = header_text.split("\r\n");
    let status_line = lines.next().ok_or_else(invalid_response)?;
    let mut status_parts = status_line.split_whitespace();
    let version = status_parts.next().unwrap_or("");
    if !version.starts_with("HTTP/1.") {
        return Err(invalid_response());
    }
    let status: u16 = status_parts
        .next()
        .and_then(|value| value.parse().ok())
        .ok_or_else(invalid_response)?;
    if (300..400).contains(&status) {
        return Err(BrowserError::new(
            "cdp_redirect_refused",
            "DevTools discovery redirects are refused",
        ));
    }
    if status != 200 {
        return Err(BrowserError::new(
            "cdp_unavailable",
            format!("DevTools discovery returned HTTP {status}"),
        ));
    }
    let mut chunked = false;
    let mut content_length: Option<usize> = None;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            return Err(invalid_response());
        };
        let name = name.trim().to_ascii_lowercase();
        let value = value.trim();
        if name == "transfer-encoding" && value.to_ascii_lowercase().contains("chunked") {
            chunked = true;
        } else if name == "content-length" {
            let length: usize = value.parse().map_err(|_| invalid_response())?;
            if length > MAX_DISCOVERY_BYTES {
                return Err(too_large_error());
            }
            content_length = Some(length);
        }
    }
    let body = &raw[header_end + 4..];
    if chunked {
        return decode_chunked(body, eof);
    }
    if let Some(length) = content_length {
        if body.len() >= length {
            return Ok(Some(body[..length].to_vec()));
        }
        if eof {
            return Err(invalid_response());
        }
        return Ok(None);
    }
    if eof {
        if body.len() > MAX_DISCOVERY_BYTES {
            return Err(too_large_error());
        }
        return Ok(Some(body.to_vec()));
    }
    Ok(None)
}

fn decode_chunked(body: &[u8], eof: bool) -> Result<Option<Vec<u8>>, BrowserError> {
    let mut out = Vec::new();
    let mut position = 0usize;
    loop {
        let Some(line_end) = find_bytes(&body[position..], b"\r\n") else {
            if eof {
                return Err(invalid_response());
            }
            return Ok(None);
        };
        let line = std::str::from_utf8(&body[position..position + line_end])
            .map_err(|_| invalid_response())?;
        let size_text = line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_text, 16).map_err(|_| invalid_response())?;
        position += line_end + 2;
        if size == 0 {
            return Ok(Some(out));
        }
        if out.len() + size > MAX_DISCOVERY_BYTES {
            return Err(too_large_error());
        }
        if body.len() < position + size + 2 {
            if eof {
                return Err(invalid_response());
            }
            return Ok(None);
        }
        out.extend_from_slice(&body[position..position + size]);
        if &body[position + size..position + size + 2] != b"\r\n" {
            return Err(invalid_response());
        }
        position += size + 2;
    }
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn invalid_response() -> BrowserError {
    BrowserError::new(
        "cdp_invalid_response",
        "invalid DevTools discovery response",
    )
}

fn too_large_error() -> BrowserError {
    BrowserError::new(
        "cdp_response_too_large",
        "DevTools discovery response exceeds the size limit",
    )
}
