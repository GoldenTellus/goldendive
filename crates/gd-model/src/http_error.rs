use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpError {
    StatusLineTooLong,
    HeaderLineTooLong,
    HeadTooLarge,
    TooManyHeaders,
    InvalidStatusLine,
    UnsupportedVersion,
    InvalidHeader,
    InvalidContentLength,
    ConflictingContentLength,
    InvalidTransferEncoding,
    ChunkLineTooLong,
    InvalidChunkSize,
    ChunkTooLarge,
    MalformedChunkEnding,
    TrailerTooLarge,
    TooManyTrailers,
    UnexpectedTrailingData,
    UnexpectedEof,
}

impl fmt::Display for HttpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let msg = match self {
            Self::StatusLineTooLong => "HTTP status line too long",
            Self::HeaderLineTooLong => "HTTP header line too long",
            Self::HeadTooLarge => "HTTP response head too large",
            Self::TooManyHeaders => "too many HTTP headers",
            Self::InvalidStatusLine => "invalid HTTP status line",
            Self::UnsupportedVersion => "unsupported HTTP version",
            Self::InvalidHeader => "invalid HTTP header",
            Self::InvalidContentLength => "invalid Content-Length",
            Self::ConflictingContentLength => "conflicting Content-Length values",
            Self::InvalidTransferEncoding => "invalid Transfer-Encoding",
            Self::ChunkLineTooLong => "HTTP chunk size line too long",
            Self::InvalidChunkSize => "invalid HTTP chunk size",
            Self::ChunkTooLarge => "HTTP chunk exceeds configured limit",
            Self::MalformedChunkEnding => "malformed HTTP chunk line ending",
            Self::TrailerTooLarge => "HTTP trailers too large",
            Self::TooManyTrailers => "too many HTTP trailers",
            Self::UnexpectedTrailingData => "unexpected data after final HTTP chunk",
            Self::UnexpectedEof => "unexpected end of chunked HTTP body",
        };
        f.write_str(msg)
    }
}

impl std::error::Error for HttpError {}
