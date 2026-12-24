use crate::http::{parse_header_line, HttpError, HttpLimits};

/// Result of feeding bytes into [`ChunkedDecoder`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChunkedOutput {
    /// Decoded chunk payload bytes produced by this feed call.
    pub data: Vec<u8>,
    /// True once the final chunk and trailers have been consumed.
    pub done: bool,
    /// Trailer headers, populated when `done` is true.
    pub trailers: Vec<(String, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChunkState {
    Size,
    Data,
    DataCrlf,
    Trailers,
    Done,
}

/// Incremental decoder for HTTP/1.1 `Transfer-Encoding: chunked` bodies.
#[derive(Debug, Clone)]
pub struct ChunkedDecoder {
    limits: HttpLimits,
    state: ChunkState,
    line: Vec<u8>,
    remaining: u64,
    crlf_stage: u8,
    trailer_bytes: usize,
    trailers: Vec<(String, String)>,
}

impl Default for ChunkedDecoder {
    fn default() -> Self {
        Self::new(HttpLimits::default())
    }
}

impl ChunkedDecoder {
    pub fn new(limits: HttpLimits) -> Self {
        Self {
            limits,
            state: ChunkState::Size,
            line: Vec::new(),
            remaining: 0,
            crlf_stage: 0,
            trailer_bytes: 0,
            trailers: Vec::new(),
        }
    }

    pub fn is_done(&self) -> bool {
        self.state == ChunkState::Done
    }

    pub fn trailers(&self) -> &[(String, String)] {
        &self.trailers
    }

    /// Signal end of stream; errors unless the final chunk was decoded.
    pub fn finish(&self) -> Result<(), HttpError> {
        if self.is_done() {
            Ok(())
        } else {
            Err(HttpError::UnexpectedEof)
        }
    }

    /// Feed raw body bytes, returning decoded data and completion state.
    pub fn feed(&mut self, input: &[u8]) -> Result<ChunkedOutput, HttpError> {
        let mut out = ChunkedOutput::default();
        if self.state == ChunkState::Done {
            if !input.is_empty() {
                return Err(HttpError::UnexpectedTrailingData);
            }
            out.done = true;
            out.trailers = self.trailers.clone();
            return Ok(out);
        }
        let mut idx = 0;
        while idx < input.len() {
            match self.state {
                ChunkState::Size => self.read_size_line(input, &mut idx)?,
                ChunkState::Data => self.read_data(input, &mut idx, &mut out.data),
                ChunkState::DataCrlf => self.read_data_crlf(input, &mut idx)?,
                ChunkState::Trailers => {
                    if self.read_trailer_line(input, &mut idx)? {
                        if idx < input.len() {
                            return Err(HttpError::UnexpectedTrailingData);
                        }
                        out.done = true;
                        out.trailers = self.trailers.clone();
                    }
                }
                ChunkState::Done => unreachable!(),
            }
        }
        Ok(out)
    }

    fn read_size_line(&mut self, input: &[u8], idx: &mut usize) -> Result<(), HttpError> {
        let b = input[*idx];
        *idx += 1;
        if b != b'\n' {
            if b != b'\r' && self.line.len() >= self.limits.max_chunk_line_bytes {
                return Err(HttpError::ChunkLineTooLong);
            }
            self.line.push(b);
            return Ok(());
        }
        if self.line.last() != Some(&b'\r') {
            return Err(HttpError::MalformedChunkEnding);
        }
        self.line.pop();
        let line = String::from_utf8_lossy(&self.line).into_owned();
        self.line.clear();
        let size = parse_chunk_size(&line, self.limits.max_chunk_size)?;
        if size == 0 {
            self.state = ChunkState::Trailers;
            self.trailer_bytes = 0;
            self.trailers.clear();
        } else {
            self.remaining = size;
            self.state = ChunkState::Data;
        }
        Ok(())
    }

    fn read_data(&mut self, input: &[u8], idx: &mut usize, data: &mut Vec<u8>) {
        let available = u64::try_from(input.len() - *idx).unwrap_or(u64::MAX);
        let take = self.remaining.min(available);
        let end = *idx + usize::try_from(take).unwrap_or(0);
        data.extend_from_slice(&input[*idx..end]);
        *idx = end;
        self.remaining -= take;
        if self.remaining == 0 {
            self.state = ChunkState::DataCrlf;
            self.crlf_stage = 0;
        }
    }

    fn read_data_crlf(&mut self, input: &[u8], idx: &mut usize) -> Result<(), HttpError> {
        let b = input[*idx];
        *idx += 1;
        match (self.crlf_stage, b) {
            (0, b'\r') => self.crlf_stage = 1,
            (1, b'\n') => self.state = ChunkState::Size,
            _ => return Err(HttpError::MalformedChunkEnding),
        }
        Ok(())
    }

    /// Reads one trailer line; returns true when the terminating empty line is seen.
    fn read_trailer_line(&mut self, input: &[u8], idx: &mut usize) -> Result<bool, HttpError> {
        let b = input[*idx];
        *idx += 1;
        self.trailer_bytes += 1;
        if self.trailer_bytes > self.limits.max_trailer_bytes {
            return Err(HttpError::TrailerTooLarge);
        }
        if b != b'\n' {
            if b != b'\r' && self.line.len() >= self.limits.max_header_line_bytes {
                return Err(HttpError::HeaderLineTooLong);
            }
            self.line.push(b);
            return Ok(false);
        }
        if self.line.last() != Some(&b'\r') {
            return Err(HttpError::MalformedChunkEnding);
        }
        self.line.pop();
        let line = String::from_utf8_lossy(&self.line).into_owned();
        self.line.clear();
        if line.is_empty() {
            self.state = ChunkState::Done;
            return Ok(true);
        }
        if self.trailers.len() >= self.limits.max_trailers {
            return Err(HttpError::TooManyTrailers);
        }
        self.trailers.push(parse_header_line(&line)?);
        Ok(false)
    }
}

fn parse_chunk_size(line: &str, max: u64) -> Result<u64, HttpError> {
    let size_part = line.split(';').next().unwrap_or("");
    let size_part = size_part.trim_end_matches([' ', '\t']);
    if size_part.is_empty() || !size_part.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(HttpError::InvalidChunkSize);
    }
    let size = u64::from_str_radix(size_part, 16).map_err(|_| HttpError::InvalidChunkSize)?;
    if size > max {
        return Err(HttpError::ChunkTooLarge);
    }
    Ok(size)
}
