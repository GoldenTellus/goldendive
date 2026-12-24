//! Incremental HTTP/1.1 response framing helpers for provider streams.

pub use crate::http_chunk::{ChunkedDecoder, ChunkedOutput};
pub use crate::http_error::HttpError;
pub use crate::http_head::HeadParser;

/// Size and count limits enforced while parsing response heads and chunked bodies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HttpLimits {
    pub max_status_line_bytes: usize,
    pub max_header_line_bytes: usize,
    pub max_head_bytes: usize,
    pub max_headers: usize,
    pub max_chunk_line_bytes: usize,
    pub max_chunk_size: u64,
    pub max_trailer_bytes: usize,
    pub max_trailers: usize,
}

impl Default for HttpLimits {
    fn default() -> Self {
        Self {
            max_status_line_bytes: 8 * 1024,
            max_header_line_bytes: 8 * 1024,
            max_head_bytes: 64 * 1024,
            max_headers: 128,
            max_chunk_line_bytes: 1024,
            max_chunk_size: 16 * 1024 * 1024,
            max_trailer_bytes: 16 * 1024,
            max_trailers: 64,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpVersion {
    Http10,
    Http11,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponseHead {
    pub version: HttpVersion,
    pub status: u16,
    pub reason: String,
    /// Header names are stored lowercase; values are trimmed.
    pub headers: Vec<(String, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyFraming {
    ContentLength(u64),
    Chunked,
    EventStream,
    CloseDelimited,
}

impl ResponseHead {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn content_length(&self) -> Result<Option<u64>, HttpError> {
        let mut len = None;
        for (name, value) in &self.headers {
            if !name.eq_ignore_ascii_case("content-length") {
                continue;
            }
            for part in value.split(',') {
                let part = part.trim();
                if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(HttpError::InvalidContentLength);
                }
                let parsed = part
                    .parse::<u64>()
                    .map_err(|_| HttpError::InvalidContentLength)?;
                match len {
                    Some(prev) if prev != parsed => {
                        return Err(HttpError::ConflictingContentLength)
                    }
                    _ => len = Some(parsed),
                }
            }
        }
        Ok(len)
    }

    pub fn is_chunked(&self) -> bool {
        self.transfer_encoding_tokens()
            .last()
            .is_some_and(|t| t == "chunked")
    }

    pub fn is_event_stream(&self) -> bool {
        self.header("content-type").is_some_and(|value| {
            value
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .eq_ignore_ascii_case("text/event-stream")
        })
    }

    /// Select body framing: chunked, Content-Length, SSE, or close-delimited.
    pub fn framing(&self) -> Result<BodyFraming, HttpError> {
        let tokens = self.transfer_encoding_tokens();
        if !tokens.is_empty() {
            let chunked = tokens.iter().filter(|t| *t == "chunked").count();
            if chunked > 0 && (chunked > 1 || !self.is_chunked()) {
                return Err(HttpError::InvalidTransferEncoding);
            }
            if chunked == 1 {
                return Ok(BodyFraming::Chunked);
            }
            return Ok(if self.is_event_stream() {
                BodyFraming::EventStream
            } else {
                BodyFraming::CloseDelimited
            });
        }
        if let Some(len) = self.content_length()? {
            return Ok(BodyFraming::ContentLength(len));
        }
        Ok(if self.is_event_stream() {
            BodyFraming::EventStream
        } else {
            BodyFraming::CloseDelimited
        })
    }

    fn transfer_encoding_tokens(&self) -> Vec<String> {
        let mut tokens = Vec::new();
        for (name, value) in &self.headers {
            if name.eq_ignore_ascii_case("transfer-encoding") {
                for token in value.split(',') {
                    let token = token.trim().to_ascii_lowercase();
                    if !token.is_empty() {
                        tokens.push(token);
                    }
                }
            }
        }
        tokens
    }
}

pub(crate) fn parse_header_line(line: &str) -> Result<(String, String), HttpError> {
    let (name, value) = line.split_once(':').ok_or(HttpError::InvalidHeader)?;
    if name.is_empty() || !name.bytes().all(is_token_byte) {
        return Err(HttpError::InvalidHeader);
    }
    let value = value.trim_matches([' ', '\t']);
    if value.bytes().any(|b| (b < 0x20 && b != b'\t') || b == 0x7f) {
        return Err(HttpError::InvalidHeader);
    }
    Ok((name.to_ascii_lowercase(), value.to_string()))
}

fn is_token_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric()
        || matches!(
            b,
            b'!' | b'#'
                | b'$'
                | b'%'
                | b'&'
                | b'\''
                | b'*'
                | b'+'
                | b'-'
                | b'.'
                | b'^'
                | b'_'
                | b'`'
                | b'|'
                | b'~'
        )
}
