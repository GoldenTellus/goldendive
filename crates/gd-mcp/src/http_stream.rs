//! Chunked SSE response writer for `GET /mcp` streams.
use std::io::{self, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::endpoint::HttpStream;
use crate::http_wire::ChunkedWriter;
use crate::session::McpSessionStore;
use crate::session_stream::StreamRecv;
use crate::sse::KEEP_ALIVE_FRAME;

pub(crate) fn stream_sse(
    stream: &TcpStream,
    response: HttpStream,
    shutdown: Option<&AtomicBool>,
    sessions: &McpSessionStore,
) -> io::Result<()> {
    let mut writer = stream;
    writer.write_all(&stream_head(&response.headers))?;
    writer.flush()?;
    let mut chunks = ChunkedWriter::new(writer);
    let interval = response.keep_alive.max(Duration::from_millis(1));
    let tick = interval.min(Duration::from_millis(50));
    let session_id = response.source.session_id().map(str::to_string);
    let mut last_keep_alive = Instant::now();
    loop {
        if shutdown.is_some_and(|stop| stop.load(Ordering::Relaxed)) {
            break;
        }
        match response.source.recv_timeout(tick) {
            StreamRecv::Event(event) => {
                if let Ok(frame) = event.encode() {
                    chunks.write_chunk(frame.as_bytes())?;
                    last_keep_alive = Instant::now();
                }
            }
            StreamRecv::Timeout => {}
            StreamRecv::Closed => break,
        }
        let alive = match &session_id {
            Some(id) => sessions.validate(id).is_ok(),
            None => response.source.is_alive(),
        };
        if !alive {
            break;
        }
        if last_keep_alive.elapsed() >= interval {
            chunks.write_chunk(KEEP_ALIVE_FRAME.as_bytes())?;
            last_keep_alive = Instant::now();
        }
    }
    let _ = chunks.finish();
    Ok(())
}

fn stream_head(headers: &[(String, String)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"HTTP/1.1 200 OK\r\n");
    for (name, value) in headers {
        if name.eq_ignore_ascii_case("content-length")
            || name.eq_ignore_ascii_case("transfer-encoding")
        {
            continue;
        }
        out.extend(name.bytes().filter(|b| !matches!(b, b'\r' | b'\n')));
        out.extend_from_slice(b": ");
        out.extend(value.bytes().filter(|b| !matches!(b, b'\r' | b'\n')));
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(b"Transfer-Encoding: chunked\r\n\r\n");
    out
}
