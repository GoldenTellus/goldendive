//! Small connection-loop helpers for [`crate::http_server`].
use std::io::{self, Write};
use std::net::TcpStream;
use std::thread;

use crate::http::HttpResponse;

pub(crate) fn reap_finished(handles: &mut Vec<thread::ScopedJoinHandle<'_, ()>>) {
    let mut alive = Vec::with_capacity(handles.len());
    for handle in handles.drain(..) {
        if handle.is_finished() {
            let _ = handle.join();
        } else {
            alive.push(handle);
        }
    }
    *handles = alive;
}

pub(crate) fn is_disconnect(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::TimedOut
            | io::ErrorKind::WouldBlock
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::BrokenPipe
            | io::ErrorKind::UnexpectedEof
    )
}

pub(crate) fn log_io(what: &str, err: &io::Error) {
    eprintln!("gd-mcp http {what} error: {}", err.kind());
}

pub(crate) fn empty_status(status: u16) -> HttpResponse {
    HttpResponse {
        status,
        headers: vec![("Content-Length".into(), "0".into())],
        body: Vec::new(),
    }
}

pub(crate) fn write_response(stream: &TcpStream, response: &HttpResponse) -> io::Result<()> {
    let mut writer = stream;
    writer.write_all(&response.to_bytes())?;
    writer.flush()
}

pub(crate) fn write_busy(stream: &TcpStream) -> io::Result<()> {
    let response = HttpResponse {
        status: 503,
        headers: vec![
            ("Content-Length".into(), "0".into()),
            ("Connection".into(), "close".into()),
        ],
        body: Vec::new(),
    };
    write_response(stream, &response)
}
