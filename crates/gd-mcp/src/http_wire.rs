//! Bounded HTTP/1.1 wire parsing and chunked writing for [`crate::http_server`].
//!
//! Reads strict CRLF HTTP/1.1 requests with a persistent connection buffer,
//! `Content-Length` or `Transfer-Encoding: chunked` bodies, and header/body
//! limits shared with [`crate::http`]. Malformed framing is rejected rather
//! than repaired.
use std::io::{self, Read, Write};

use crate::http::{MAX_HTTP_BODY_BYTES, MAX_HTTP_HEADER_BYTES};
use crate::http_head::{is_field_byte, is_tchar, parse_head};

const MAX_HEAD_BYTES: usize = MAX_HTTP_HEADER_BYTES + 16 * 1024;
const MAX_CHUNK_LINE_BYTES: usize = 1024;
const MAX_TRAILERS: usize = 64;
const MAX_TRAILER_BYTES: usize = 16 * 1024;

pub(crate) struct WireRequest {
    pub(crate) method: String,
    pub(crate) target: String,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: Vec<u8>,
    pub(crate) keep_alive: bool,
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

/// Buffered connection reader that retains bytes beyond the current request
/// (keep-alive/pipelining boundaries) without unbounded growth.
pub(crate) struct ConnReader<R: Read> {
    reader: R,
    buf: Vec<u8>,
    pos: usize,
    eof: bool,
}

impl<R: Read> ConnReader<R> {
    pub(crate) fn new(reader: R) -> Self {
        Self {
            reader,
            buf: Vec::new(),
            pos: 0,
            eof: false,
        }
    }

    fn available(&self) -> &[u8] {
        &self.buf[self.pos..]
    }

    fn consume(&mut self, n: usize) {
        self.pos += n;
        if self.pos == self.buf.len() {
            self.buf.clear();
            self.pos = 0;
        } else if self.pos >= 8192 {
            self.buf.drain(..self.pos);
            self.pos = 0;
        }
    }

    fn fill(&mut self) -> Result<usize, RequestError> {
        if self.pos > 0 {
            self.buf.drain(..self.pos);
            self.pos = 0;
        }
        let mut chunk = [0u8; 8192];
        loop {
            match self.reader.read(&mut chunk) {
                Ok(0) => {
                    self.eof = true;
                    return Ok(0);
                }
                Ok(n) => {
                    self.buf.extend_from_slice(&chunk[..n]);
                    return Ok(n);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(RequestError::Io(e)),
            }
        }
    }

    pub(crate) fn read_request(&mut self) -> Result<Option<WireRequest>, RequestError> {
        let Some(head) = self.read_head()? else {
            return Ok(None);
        };
        let parsed = parse_head(&head)?;
        let body = if parsed.chunked {
            self.read_chunked_body()?
        } else {
            self.read_exact_bytes(parsed.content_length.unwrap_or(0))?
        };
        Ok(Some(WireRequest {
            method: parsed.method,
            target: parsed.target,
            headers: parsed.headers,
            body,
            keep_alive: parsed.keep_alive,
        }))
    }

    fn read_head(&mut self) -> Result<Option<Vec<u8>>, RequestError> {
        loop {
            if let Some(pos) = find_head_end(self.available()) {
                if pos > MAX_HEAD_BYTES {
                    return Err(RequestError::HeaderTooLarge);
                }
                let head = self.available()[..pos].to_vec();
                self.consume(pos + 4);
                return Ok(Some(head));
            }
            if self.available().len() >= MAX_HEAD_BYTES {
                return Err(RequestError::HeaderTooLarge);
            }
            if self.eof {
                return if self.available().is_empty() {
                    Ok(None)
                } else {
                    Err(RequestError::BadRequest)
                };
            }
            self.fill()?;
        }
    }

    fn read_line(&mut self, limit: usize) -> Result<Vec<u8>, RequestError> {
        loop {
            if let Some(pos) = self.available().windows(2).position(|w| w == b"\r\n") {
                if pos > limit {
                    return Err(RequestError::BadRequest);
                }
                let line = self.available()[..pos].to_vec();
                self.consume(pos + 2);
                return Ok(line);
            }
            if self.available().len() > limit + 1 || self.eof {
                return Err(RequestError::BadRequest);
            }
            self.fill()?;
        }
    }

    fn read_exact_bytes(&mut self, len: usize) -> Result<Vec<u8>, RequestError> {
        if len > MAX_HTTP_BODY_BYTES {
            return Err(RequestError::PayloadTooLarge);
        }
        let mut out = Vec::with_capacity(len.min(64 * 1024));
        while out.len() < len {
            let avail = self.available();
            if !avail.is_empty() {
                let take = (len - out.len()).min(avail.len());
                out.extend_from_slice(&avail[..take]);
                self.consume(take);
                continue;
            }
            if self.eof {
                return Err(RequestError::BadRequest);
            }
            self.fill()?;
        }
        Ok(out)
    }

    fn read_chunked_body(&mut self) -> Result<Vec<u8>, RequestError> {
        let mut body = Vec::new();
        loop {
            let line = self.read_line(MAX_CHUNK_LINE_BYTES)?;
            let text = std::str::from_utf8(&line).map_err(|_| RequestError::BadRequest)?;
            if text.bytes().any(|b| !(0x20..=0x7e).contains(&b)) {
                return Err(RequestError::BadRequest);
            }
            let size_text = text.split(';').next().unwrap_or("").trim();
            if size_text.is_empty()
                || size_text.len() > 16
                || !size_text.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err(RequestError::BadRequest);
            }
            let size =
                usize::from_str_radix(size_text, 16).map_err(|_| RequestError::BadRequest)?;
            if size == 0 {
                self.read_trailers()?;
                return Ok(body);
            }
            if body.len().saturating_add(size) > MAX_HTTP_BODY_BYTES {
                return Err(RequestError::PayloadTooLarge);
            }
            let chunk = self.read_exact_bytes(size)?;
            body.extend_from_slice(&chunk);
            if self.read_exact_bytes(2)? != b"\r\n" {
                return Err(RequestError::BadRequest);
            }
        }
    }

    fn read_trailers(&mut self) -> Result<(), RequestError> {
        let mut count = 0usize;
        let mut total = 0usize;
        loop {
            let line = self.read_line(MAX_CHUNK_LINE_BYTES)?;
            if line.is_empty() {
                return Ok(());
            }
            count += 1;
            total = total.saturating_add(line.len());
            if count > MAX_TRAILERS || total > MAX_TRAILER_BYTES {
                return Err(RequestError::HeaderTooLarge);
            }
            let text = std::str::from_utf8(&line).map_err(|_| RequestError::BadRequest)?;
            let Some((name, value)) = text.split_once(':') else {
                return Err(RequestError::BadRequest);
            };
            let value = value.trim_matches([' ', '\t']);
            if name.is_empty() || !name.bytes().all(is_tchar) || !value.bytes().all(is_field_byte) {
                return Err(RequestError::BadRequest);
            }
        }
    }
}

fn find_head_end(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|w| w == b"\r\n\r\n")
}

/// Writes HTTP/1.1 chunked response bodies (used for SSE streams).
pub(crate) struct ChunkedWriter<W: Write> {
    inner: W,
}

impl<W: Write> ChunkedWriter<W> {
    pub(crate) fn new(inner: W) -> Self {
        Self { inner }
    }

    pub(crate) fn write_chunk(&mut self, data: &[u8]) -> io::Result<()> {
        if data.is_empty() {
            return Ok(());
        }
        write!(self.inner, "{:x}\r\n", data.len())?;
        self.inner.write_all(data)?;
        self.inner.write_all(b"\r\n")?;
        self.inner.flush()
    }

    pub(crate) fn finish(&mut self) -> io::Result<()> {
        self.inner.write_all(b"0\r\n\r\n")?;
        self.inner.flush()
    }
}
