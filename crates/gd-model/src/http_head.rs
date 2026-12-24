use crate::http::{parse_header_line, HttpError, HttpLimits, HttpVersion, ResponseHead};

/// Incremental parser for the status line and headers of one HTTP/1.1 response.
#[derive(Debug, Clone, Default)]
pub struct HeadParser {
    limits: HttpLimits,
    line: Vec<u8>,
    total: usize,
    version: Option<HttpVersion>,
    status: u16,
    reason: String,
    headers: Vec<(String, String)>,
    done: bool,
    leftover: Vec<u8>,
}

impl HeadParser {
    pub fn new(limits: HttpLimits) -> Self {
        Self {
            limits,
            ..Self::default()
        }
    }

    pub fn is_done(&self) -> bool {
        self.done
    }

    /// Bytes received after the head terminator (body start).
    pub fn leftover(&self) -> &[u8] {
        &self.leftover
    }

    pub fn take_leftover(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.leftover)
    }

    pub fn feed(&mut self, bytes: &[u8]) -> Result<Option<ResponseHead>, HttpError> {
        if self.done {
            self.leftover.extend_from_slice(bytes);
            return Ok(None);
        }
        for (i, &b) in bytes.iter().enumerate() {
            self.total += 1;
            if self.total > self.limits.max_head_bytes {
                return Err(HttpError::HeadTooLarge);
            }
            if b != b'\n' {
                let in_status = self.version.is_none();
                let limit = if in_status {
                    self.limits.max_status_line_bytes
                } else {
                    self.limits.max_header_line_bytes
                };
                if b != b'\r' && self.line.len() >= limit {
                    return Err(if in_status {
                        HttpError::StatusLineTooLong
                    } else {
                        HttpError::HeaderLineTooLong
                    });
                }
                self.line.push(b);
                continue;
            }
            if self.line.last() == Some(&b'\r') {
                self.line.pop();
            }
            let line = String::from_utf8_lossy(&self.line).into_owned();
            self.line.clear();
            if self.version.is_none() {
                let (version, status, reason) = parse_status_line(&line)?;
                self.version = Some(version);
                self.status = status;
                self.reason = reason;
                continue;
            }
            if line.is_empty() {
                self.done = true;
                self.leftover.extend_from_slice(&bytes[i + 1..]);
                return Ok(Some(ResponseHead {
                    version: self.version.unwrap_or(HttpVersion::Http11),
                    status: self.status,
                    reason: std::mem::take(&mut self.reason),
                    headers: std::mem::take(&mut self.headers),
                }));
            }
            if self.headers.len() >= self.limits.max_headers {
                return Err(HttpError::TooManyHeaders);
            }
            self.headers.push(parse_header_line(&line)?);
        }
        Ok(None)
    }
}

fn parse_status_line(line: &str) -> Result<(HttpVersion, u16, String), HttpError> {
    let (version_token, rest) = line.split_once(' ').ok_or(HttpError::InvalidStatusLine)?;
    let version = match version_token {
        "HTTP/1.1" => HttpVersion::Http11,
        "HTTP/1.0" => HttpVersion::Http10,
        _ => return Err(HttpError::UnsupportedVersion),
    };
    let (code, reason) = rest.split_once(' ').unwrap_or((rest, ""));
    if code.len() != 3 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return Err(HttpError::InvalidStatusLine);
    }
    let status = code
        .parse::<u16>()
        .map_err(|_| HttpError::InvalidStatusLine)?;
    Ok((version, status, reason.to_string()))
}
