//! Loopback-only HTTP/1.1 listener for MCP Streamable HTTP.
//!
//! Serves `POST /mcp` (JSON-RPC, chunked bodies and keep-alive), `GET /mcp`
//! (SSE stream with replay/keep-alive), `DELETE /mcp` (session termination),
//! and the read-only `/health` + `/status` control plane. Concurrent
//! connections run on scoped worker threads; connections, bodies, headers and
//! SSE streams are bounded and all socket errors are logged by kind only.
use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use crate::endpoint::{handle_http_action, HttpAction, HttpState};
use crate::health::HealthInfo;
use crate::http_server_io::{
    empty_status, is_disconnect, log_io, reap_finished, write_busy, write_response,
};
use crate::http_stream::stream_sse;
use crate::http_wire::{ConnReader, RequestError};
use crate::policy::{HttpPolicy, SessionPolicy};
use crate::server::McpServer;
use crate::session::{McpSessionStore, SessionError};

/// Default read/write timeout applied to each accepted connection.
pub const DEFAULT_HTTP_TIMEOUT: Duration = Duration::from_secs(5);
const POLL_INTERVAL: Duration = Duration::from_millis(10);
/// The transport is intentionally plaintext loopback only; TLS is not negotiated.
pub const TLS_SUPPORTED: bool = false;

/// Loopback HTTP/1.1 server, bound to a loopback address only.
pub struct McpHttpServer {
    listener: TcpListener,
    addr: SocketAddr,
    timeout: Duration,
    state: HttpState,
}

impl std::fmt::Debug for McpHttpServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("McpHttpServer")
            .field("addr", &self.addr)
            .field("timeout", &self.timeout)
            .finish_non_exhaustive()
    }
}

impl McpHttpServer {
    /// Bind `127.0.0.1:port`; pass `0` to pick an ephemeral port.
    pub fn bind_loopback(port: u16) -> io::Result<Self> {
        Self::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))
    }

    /// Bind a loopback address; non-loopback addresses are explicitly refused.
    pub fn bind(addr: SocketAddr) -> io::Result<Self> {
        if !addr.ip().is_loopback() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "refusing non-loopback bind: MCP HTTP is loopback-only",
            ));
        }
        let listener = TcpListener::bind(addr)?;
        let addr = listener.local_addr()?;
        Ok(Self {
            listener,
            addr,
            timeout: DEFAULT_HTTP_TIMEOUT,
            state: HttpState::default(),
        })
    }

    /// Explicitly reject TLS negotiation (no TLS transport is implemented).
    pub fn bind_tls(addr: SocketAddr) -> io::Result<Self> {
        let _ = addr;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "TLS is not supported: MCP HTTP is loopback plaintext only",
        ))
    }

    /// Override the per-connection socket read/write timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn with_policy(mut self, policy: HttpPolicy) -> Self {
        self.state = self.state.with_policy(policy);
        self
    }

    /// Enable per-client bearer tokens from a hot-reloading token store.
    pub fn with_client_tokens(self, tokens: crate::client_tokens::TokenStore) -> Self {
        let policy = self.state.policy.clone().with_client_tokens(tokens);
        self.with_policy(policy)
    }

    /// Apply `GOLDENDIVE_MCP_TOKEN` bearer auth (fail-closed if set but invalid).
    pub fn with_env_token(self) -> Result<Self, crate::policy::AuthPolicyError> {
        let auth = crate::policy::AuthPolicy::from_env()?;
        let policy = self.state.policy.clone().with_auth(auth);
        Ok(self.with_policy(policy))
    }

    pub fn with_state(mut self, state: HttpState) -> Self {
        self.state = state;
        self
    }

    pub fn with_sessions(mut self, sessions: McpSessionStore) -> Self {
        self.state = self.state.with_sessions(sessions);
        self
    }

    pub fn with_health(mut self, health: HealthInfo) -> Self {
        self.state = self.state.with_health(health);
        self
    }

    pub fn with_control_plane(mut self, control: crate::control_plane::ControlPlane) -> Self {
        self.state = self.state.with_control_plane(control);
        self
    }

    /// Record bounded MCP client usage records to `usage`.
    pub fn with_client_usage(
        mut self,
        usage: std::sync::Arc<crate::client_usage::ClientUsageLog>,
    ) -> Self {
        self.state = self.state.with_client_usage(usage);
        self
    }

    /// Shared session/event handle (publish notifications or inspect counts).
    pub fn sessions(&self) -> McpSessionStore {
        self.state.sessions.clone()
    }

    pub fn session_store(&self) -> &McpSessionStore {
        &self.state.sessions
    }

    /// Publish a JSON-RPC notification to one session or broadcast to all.
    pub fn notify(
        &self,
        session_id: Option<&str>,
        method: &str,
        params: Option<serde_json::Value>,
    ) -> Result<usize, SessionError> {
        self.state
            .sessions
            .publish_notification(session_id, method, params)
    }

    /// The actual bound loopback address.
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    /// Accept until `shutdown` is set; connections are served concurrently on
    /// scoped threads (bounded by `HttpPolicy::max_connections`).
    pub fn run_until(&self, server: &McpServer<'_>, shutdown: Arc<AtomicBool>) -> io::Result<()> {
        self.listener.set_nonblocking(true)?;
        let result = thread::scope(|scope| -> io::Result<()> {
            let mut handles: Vec<thread::ScopedJoinHandle<'_, ()>> = Vec::new();
            while !shutdown.load(Ordering::Relaxed) {
                reap_finished(&mut handles);
                match self.listener.accept() {
                    Ok((stream, _)) => {
                        if let Err(e) = stream.set_nonblocking(false) {
                            log_io("connection setup", &e);
                            continue;
                        }
                        if handles.len() >= self.state.policy.max_connections {
                            let _ = write_busy(&stream);
                            continue;
                        }
                        let stop = shutdown.clone();
                        let handle = scope.spawn(move || {
                            if let Err(e) = self.serve_connection(&stream, server, Some(&stop)) {
                                log_io("connection", &e);
                            }
                        });
                        handles.push(handle);
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(POLL_INTERVAL);
                    }
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(e) => {
                        let _ = self.listener.set_nonblocking(false);
                        return Err(e);
                    }
                }
            }
            for handle in handles {
                let _ = handle.join();
            }
            Ok(())
        });
        let _ = self.listener.set_nonblocking(false);
        result
    }

    /// Run until a fatal accept error occurs (or the process exits).
    pub fn serve_blocking(&self, server: &McpServer<'_>) -> io::Result<()> {
        self.run_until(server, Arc::new(AtomicBool::new(false)))
    }

    /// Accept and serve exactly one connection.
    pub fn serve_one(&self, server: &McpServer<'_>) -> io::Result<()> {
        let (stream, _) = self.listener.accept()?;
        stream.set_nonblocking(false)?;
        self.serve_connection(&stream, server, None)
    }

    /// Read, dispatch and answer requests on one connection (keep-alive aware).
    pub fn handle_connection(&self, stream: &TcpStream, server: &McpServer<'_>) -> io::Result<()> {
        self.serve_connection(stream, server, None)
    }

    fn serve_connection(
        &self,
        stream: &TcpStream,
        server: &McpServer<'_>,
        shutdown: Option<&AtomicBool>,
    ) -> io::Result<()> {
        stream.set_read_timeout(Some(self.timeout))?;
        stream.set_write_timeout(Some(self.timeout))?;
        let reader_stream = stream.try_clone()?;
        let mut reader = ConnReader::new(reader_stream);
        let max_requests = self.state.policy.max_requests_per_connection;
        let mut served = 0usize;
        loop {
            if shutdown.is_some_and(|stop| stop.load(Ordering::Relaxed)) {
                return Ok(());
            }
            let request = match reader.read_request() {
                Ok(Some(request)) => request,
                Ok(None) => return Ok(()),
                Err(RequestError::Io(e)) if is_disconnect(&e) => return Ok(()),
                Err(RequestError::Io(e)) => return Err(e),
                Err(err) => {
                    let mut response = empty_status(err.status());
                    response.headers.push(("Connection".into(), "close".into()));
                    write_response(stream, &response)?;
                    return Ok(());
                }
            };
            served += 1;
            let keep_alive =
                self.state.policy.keep_alive && request.keep_alive && served < max_requests;
            let action = handle_http_action(
                server,
                &self.state,
                &request.method,
                &request.target,
                &request.headers,
                &request.body,
            );
            match action {
                HttpAction::Response(mut response) => {
                    if response.header("connection").is_none() {
                        response.headers.push((
                            "Connection".into(),
                            if keep_alive { "keep-alive" } else { "close" }.into(),
                        ));
                    }
                    write_response(stream, &response)?;
                    if !keep_alive {
                        return Ok(());
                    }
                }
                HttpAction::Stream(stream_response) => {
                    return stream_sse(stream, *stream_response, shutdown, &self.state.sessions);
                }
            }
        }
    }
}

/// Helper for the policy's default session behaviour.
pub fn session_policy_is_stateful(policy: SessionPolicy) -> bool {
    !matches!(policy, SessionPolicy::Stateless)
}
