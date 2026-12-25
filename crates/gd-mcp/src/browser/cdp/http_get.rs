//! Bounded plain-HTTP GET for loopback DevTools discovery (`/json/version`,
//! `/json/list`): loopback-only resolution, no redirects, connect/read/overall
//! timeouts and capped response sizes.
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::browser::error::BrowserError;

use super::http_parse::{decode_response, MAX_DISCOVERY_BYTES, MAX_HEADER_BYTES};
use super::loopback::LoopbackEndpoint;

const MAX_RAW_BYTES: usize = MAX_DISCOVERY_BYTES + MAX_HEADER_BYTES + 64 * 1024;

/// Bounded timeouts shared by discovery HTTP and CDP websocket calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CdpTimeouts {
    pub connect: Duration,
    pub read: Duration,
    pub overall: Duration,
}

impl Default for CdpTimeouts {
    fn default() -> Self {
        Self {
            connect: Duration::from_secs(1),
            read: Duration::from_secs(2),
            overall: Duration::from_secs(3),
        }
    }
}

impl CdpTimeouts {
    pub fn new(connect: Duration, read: Duration, overall: Duration) -> Self {
        Self {
            connect,
            read,
            overall,
        }
    }
}

/// GET one fixed JSON path from a loopback DevTools endpoint.
pub(crate) fn get_json(
    endpoint: &LoopbackEndpoint,
    path: &str,
    timeouts: CdpTimeouts,
) -> Result<Value, BrowserError> {
    if !path.starts_with('/') || path.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(BrowserError::new(
            "cdp_invalid_url",
            "invalid discovery path",
        ));
    }
    let addresses = resolve_loopback(&endpoint.host, endpoint.port)?;
    let deadline = Instant::now()
        .checked_add(timeouts.overall.max(Duration::from_millis(1)))
        .unwrap_or_else(Instant::now);
    let mut stream = connect_first(&addresses, deadline, timeouts.connect)?;
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nAccept: application/json\r\n\r\n",
        endpoint.host_header()
    );
    write_request(&mut stream, request.as_bytes(), deadline, timeouts.read)?;
    let raw = read_response(&mut stream, deadline, timeouts.read)?;
    serde_json::from_slice(&raw).map_err(|_| {
        BrowserError::new(
            "cdp_invalid_response",
            "DevTools discovery response is not valid JSON",
        )
    })
}

fn resolve_loopback(host: &str, port: u16) -> Result<Vec<SocketAddr>, BrowserError> {
    let target = if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    let addresses: Vec<SocketAddr> = target
        .to_socket_addrs()
        .map_err(|_| {
            BrowserError::new(
                "cdp_unavailable",
                "cannot resolve loopback DevTools endpoint",
            )
        })?
        .collect();
    if addresses.is_empty() {
        return Err(BrowserError::new(
            "cdp_unavailable",
            "loopback DevTools endpoint did not resolve",
        ));
    }
    if !addresses.iter().all(|addr| addr.ip().is_loopback()) {
        return Err(BrowserError::new(
            "cdp_loopback_required",
            "DevTools endpoint resolved to a non-loopback address",
        ));
    }
    Ok(addresses)
}

fn connect_first(
    addresses: &[SocketAddr],
    deadline: Instant,
    connect_timeout: Duration,
) -> Result<TcpStream, BrowserError> {
    let mut timed_out = false;
    for address in addresses {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            timed_out = true;
            break;
        }
        let wait = connect_timeout.max(Duration::from_millis(1)).min(remaining);
        match TcpStream::connect_timeout(address, wait) {
            Ok(stream) => return Ok(stream),
            Err(error) if error.kind() == ErrorKind::TimedOut => timed_out = true,
            Err(_) => {}
        }
    }
    if timed_out {
        Err(BrowserError::new(
            "cdp_timeout",
            "CDP discovery connection timed out",
        ))
    } else {
        Err(BrowserError::new(
            "cdp_unavailable",
            "CDP discovery connection failed",
        ))
    }
}

fn write_request(
    stream: &mut TcpStream,
    request: &[u8],
    deadline: Instant,
    read_timeout: Duration,
) -> Result<(), BrowserError> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(timeout_error());
    }
    let wait = read_timeout.max(Duration::from_millis(1)).min(remaining);
    stream
        .set_write_timeout(Some(wait))
        .map_err(|_| unavailable_error("cannot configure CDP discovery socket"))?;
    stream.write_all(request).map_err(|error| {
        if matches!(error.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) {
            timeout_error()
        } else {
            unavailable_error("cannot send CDP discovery request")
        }
    })
}

fn read_response(
    stream: &mut TcpStream,
    deadline: Instant,
    read_timeout: Duration,
) -> Result<Vec<u8>, BrowserError> {
    let mut raw = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        if let Some(body) = decode_response(&raw, false)? {
            return Ok(body);
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(timeout_error());
        }
        let wait = read_timeout.max(Duration::from_millis(1)).min(remaining);
        stream
            .set_read_timeout(Some(wait))
            .map_err(|_| unavailable_error("cannot configure CDP discovery socket"))?;
        match stream.read(&mut buffer) {
            Ok(0) => {
                return decode_response(&raw, true)?.ok_or_else(|| {
                    BrowserError::new(
                        "cdp_invalid_response",
                        "incomplete DevTools discovery response",
                    )
                });
            }
            Ok(count) => {
                if raw.len() + count > MAX_RAW_BYTES {
                    return Err(BrowserError::new(
                        "cdp_response_too_large",
                        "DevTools discovery response exceeds the size limit",
                    ));
                }
                raw.extend_from_slice(&buffer[..count]);
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) if matches!(error.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => {
                return Err(timeout_error());
            }
            Err(_) => return Err(unavailable_error("cannot read CDP discovery response")),
        }
    }
}

fn timeout_error() -> BrowserError {
    BrowserError::new("cdp_timeout", "CDP discovery timed out")
}

fn unavailable_error(message: &str) -> BrowserError {
    BrowserError::new("cdp_unavailable", message)
}
