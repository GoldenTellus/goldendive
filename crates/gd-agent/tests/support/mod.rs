#![allow(dead_code)]

use std::io;
use std::net::SocketAddr;
use std::time::Duration;

use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

pub struct CapturedRequest {
    pub method: String,
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl CapturedRequest {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    pub fn body_json(&self) -> Value {
        serde_json::from_slice(&self.body).expect("request body is JSON")
    }
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|window| window == b"\r\n\r\n")
}

pub async fn read_request(stream: &mut TcpStream) -> io::Result<CapturedRequest> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 2048];
    let header_end = loop {
        let n = stream.read(&mut tmp).await?;
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "eof before request headers",
            ));
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = find_header_end(&buf) {
            break pos;
        }
        if buf.len() > 64 * 1024 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "request headers too large",
            ));
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.split("\r\n");
    let first = lines.next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("").to_string();
    let mut headers = Vec::new();
    let mut content_length = 0usize;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim().to_ascii_lowercase();
        let value = value.trim().to_string();
        if name == "content-length" {
            content_length = value.parse().unwrap_or(0);
        }
        headers.push((name, value));
    }
    let mut body = buf[header_end + 4..].to_vec();
    while body.len() < content_length {
        let n = stream.read(&mut tmp).await?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&tmp[..n]);
    }
    body.truncate(content_length);
    Ok(CapturedRequest {
        method,
        target,
        headers,
        body,
    })
}

fn status_line(status: u16) -> String {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Status",
    };
    format!("HTTP/1.1 {status} {reason}")
}

async fn write_response(
    stream: &mut TcpStream,
    status: u16,
    headers: &[(&str, &str)],
    body: &[u8],
) -> io::Result<()> {
    let mut head = format!(
        "{}\r\nContent-Length: {}\r\nConnection: close\r\n",
        status_line(status),
        body.len()
    );
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body).await?;
    stream.flush().await
}

async fn write_sse_start(stream: &mut TcpStream) -> io::Result<()> {
    stream
        .write_all(
            b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n\
              connection: close\r\ntransfer-encoding: chunked\r\n\r\n",
        )
        .await?;
    stream.flush().await
}

async fn write_sse_chunk(stream: &mut TcpStream, data: &str) -> io::Result<()> {
    let bytes = data.as_bytes();
    stream
        .write_all(format!("{:X}\r\n", bytes.len()).as_bytes())
        .await?;
    stream.write_all(bytes).await?;
    stream.write_all(b"\r\n").await?;
    stream.flush().await
}

async fn write_sse_end(stream: &mut TcpStream) -> io::Result<()> {
    stream.write_all(b"0\r\n\r\n").await?;
    stream.flush().await
}

pub fn sse_data(data: &str) -> String {
    format!("data: {data}\n\n")
}

pub fn sse_named(event: &str, data: &str) -> String {
    format!("event: {event}\ndata: {data}\n\n")
}

pub async fn bind_local() -> (TcpListener, SocketAddr) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    (listener, addr)
}

#[derive(Debug, Clone)]
pub enum MockReply {
    Json { status: u16, body: String },
    Sse { events: Vec<String>, delay_ms: u64 },
}

impl MockReply {
    pub fn json(body: impl Into<String>) -> Self {
        Self::Json {
            status: 200,
            body: body.into(),
        }
    }
    pub fn status(status: u16, body: impl Into<String>) -> Self {
        Self::Json {
            status,
            body: body.into(),
        }
    }
    pub fn sse(events: Vec<String>) -> Self {
        Self::Sse {
            events,
            delay_ms: 0,
        }
    }
    pub fn sse_delayed(events: Vec<String>, delay_ms: u64) -> Self {
        Self::Sse { events, delay_ms }
    }
}

/// Serve a scripted sequence of HTTP responses, one connection per reply.
pub fn spawn_server(replies: Vec<MockReply>) -> (String, JoinHandle<Vec<CapturedRequest>>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        let listener = TcpListener::from_std(listener).unwrap();
        let mut captured = Vec::new();
        for reply in replies {
            let (mut stream, _) = listener.accept().await.unwrap();
            let request = match read_request(&mut stream).await {
                Ok(request) => request,
                Err(_) => continue,
            };
            captured.push(request);
            match reply {
                MockReply::Json { status, body } => {
                    let _ = write_response(
                        &mut stream,
                        status,
                        &[("content-type", "application/json")],
                        body.as_bytes(),
                    )
                    .await;
                }
                MockReply::Sse { events, delay_ms } => {
                    if write_sse_start(&mut stream).await.is_err() {
                        continue;
                    }
                    for event in events {
                        if write_sse_chunk(&mut stream, &event).await.is_err() {
                            break;
                        }
                        if delay_ms > 0 {
                            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                        }
                    }
                    let _ = write_sse_end(&mut stream).await;
                }
            }
        }
        captured
    });
    (format!("http://{addr}"), handle)
}

pub fn serve_json_once(status: u16, body: &str) -> (String, JoinHandle<Vec<CapturedRequest>>) {
    spawn_server(vec![MockReply::status(status, body)])
}

pub fn serve_sse_once(events: Vec<String>) -> (String, JoinHandle<Vec<CapturedRequest>>) {
    spawn_server(vec![MockReply::sse(events)])
}
