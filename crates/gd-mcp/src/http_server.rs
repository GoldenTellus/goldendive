//! Loopback-only HTTP/1.1 listener for MCP Streamable HTTP.
//!
//! `POST /mcp` is mapped through [`crate::http::handle_http_request`], so
//! responses match the stdio transport exactly. One request is served per
//! connection and the server always replies `Connection: close`: keep-alive,
//! SSE streams (`GET /mcp`), sessions and chunked bodies are not supported yet.
use std::io::{self, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crate::http::{handle_http_request, HttpResponse};
use crate::http_wire::{read_request, RequestError};
use crate::server::McpServer;

/// Default read/write timeout applied to each accepted connection.
pub const DEFAULT_HTTP_TIMEOUT: Duration = Duration::from_secs(5);
const POLL_INTERVAL: Duration = Duration::from_millis(10);

/// Loopback HTTP/1.1 server, bound to `127.0.0.1` only.
pub struct McpHttpServer {
    listener: TcpListener,
    addr: SocketAddr,
    timeout: Duration,
}

impl McpHttpServer {
    /// Bind `127.0.0.1:port`; pass `0` to pick an ephemeral port.
    pub fn bind_loopback(port: u16) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        let addr = listener.local_addr()?;
        Ok(Self {
            listener,
            addr,
            timeout: DEFAULT_HTTP_TIMEOUT,
        })
    }

    /// Override the per-connection socket read/write timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// The actual bound loopback address.
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    /// Accept until `shutdown` is set. Per-connection errors are logged by
    /// error kind only (never headers, bodies or tokens) and do not stop the loop.
    pub fn run_until(&self, server: &McpServer<'_>, shutdown: Arc<AtomicBool>) -> io::Result<()> {
        self.listener.set_nonblocking(true)?;
        while !shutdown.load(Ordering::Relaxed) {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    let result = stream
                        .set_nonblocking(false)
                        .and_then(|()| self.handle_connection(&stream, server));
                    if let Err(e) = result {
                        eprintln!("gd-mcp http connection error: {}", e.kind());
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    std::thread::sleep(POLL_INTERVAL);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => {
                    let _ = self.listener.set_nonblocking(false);
                    return Err(e);
                }
            }
        }
        let _ = self.listener.set_nonblocking(false);
        Ok(())
    }

    /// Run until a fatal accept error occurs (or the process exits).
    pub fn serve_blocking(&self, server: &McpServer<'_>) -> io::Result<()> {
        self.run_until(server, Arc::new(AtomicBool::new(false)))
    }

    /// Accept and serve exactly one connection.
    pub fn serve_one(&self, server: &McpServer<'_>) -> io::Result<()> {
        let (stream, _) = self.listener.accept()?;
        stream.set_nonblocking(false)?;
        self.handle_connection(&stream, server)
    }

    /// Read, dispatch and answer one request, then close the connection.
    pub fn handle_connection(&self, stream: &TcpStream, server: &McpServer<'_>) -> io::Result<()> {
        stream.set_read_timeout(Some(self.timeout))?;
        stream.set_write_timeout(Some(self.timeout))?;
        let mut reader = stream;
        let mut response = match read_request(&mut reader) {
            Ok(Some(request)) => handle_http_request(
                server,
                &request.method,
                &request.target,
                &request.headers,
                &request.body,
            ),
            Ok(None) => return Ok(()),
            Err(RequestError::Io(e)) => return Err(e),
            Err(e) => empty_response(e.status()),
        };
        if response.header("connection").is_none() {
            response.headers.push(("Connection".into(), "close".into()));
        }
        let mut writer = stream;
        writer.write_all(&response.to_bytes())?;
        writer.flush()
    }
}

fn empty_response(status: u16) -> HttpResponse {
    HttpResponse {
        status,
        headers: Vec::new(),
        body: Vec::new(),
    }
}
