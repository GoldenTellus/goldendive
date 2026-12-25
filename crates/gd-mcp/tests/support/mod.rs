//! Shared test support: minimal buffered HTTP/1.1 + chunked/SSE client.
#![allow(dead_code)]
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::time::Duration;

pub const IO_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone)]
pub struct Head {
    pub status: u16,
    pub headers: Vec<(String, String)>,
}

impl Head {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

pub struct Client {
    pub stream: TcpStream,
    buf: Vec<u8>,
}

impl Client {
    pub fn new(addr: SocketAddr) -> Self {
        let stream = TcpStream::connect(addr).expect("connect");
        stream.set_read_timeout(Some(IO_TIMEOUT)).unwrap();
        stream.set_write_timeout(Some(IO_TIMEOUT)).unwrap();
        Self {
            stream,
            buf: Vec::new(),
        }
    }

    pub fn send(&self, bytes: &[u8]) {
        let mut stream = &self.stream;
        stream.write_all(bytes).expect("write");
        stream.flush().expect("flush");
    }

    pub fn send_str(&self, text: &str) {
        self.send(text.as_bytes());
    }

    pub fn shutdown_write(&self) {
        let _ = self.stream.shutdown(Shutdown::Write);
    }

    fn fill(&mut self) -> usize {
        let mut tmp = [0u8; 4096];
        loop {
            match self.stream.read(&mut tmp) {
                Ok(0) => return 0,
                Ok(n) => {
                    self.buf.extend_from_slice(&tmp[..n]);
                    return n;
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => panic!("socket read failed: {e}"),
            }
        }
    }

    pub fn read_line(&mut self) -> Option<String> {
        loop {
            if let Some(pos) = self.buf.windows(2).position(|w| w == b"\r\n") {
                let line = String::from_utf8(self.buf[..pos].to_vec()).expect("utf8 line");
                self.buf.drain(..pos + 2);
                return Some(line);
            }
            if self.fill() == 0 {
                return None;
            }
        }
    }

    pub fn read_exact(&mut self, n: usize) -> Option<Vec<u8>> {
        loop {
            if self.buf.len() >= n {
                let out = self.buf[..n].to_vec();
                self.buf.drain(..n);
                return Some(out);
            }
            if self.fill() == 0 {
                return None;
            }
        }
    }

    pub fn read_head(&mut self) -> Option<Head> {
        loop {
            if let Some(pos) = self.buf.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = String::from_utf8(self.buf[..pos].to_vec()).expect("utf8 head");
                self.buf.drain(..pos + 4);
                let mut lines = head.split("\r\n");
                let status_line = lines.next().expect("status line");
                assert!(status_line.starts_with("HTTP/1.1 "), "{status_line}");
                let status = status_line.split(' ').nth(1).unwrap().parse().unwrap();
                let headers = lines
                    .map(|line| {
                        let (name, value) = line.split_once(':').expect("header colon");
                        (name.to_ascii_lowercase(), value.trim().to_string())
                    })
                    .collect();
                return Some(Head { status, headers });
            }
            if self.fill() == 0 {
                return None;
            }
        }
    }

    pub fn read_response(&mut self) -> Option<(Head, Vec<u8>)> {
        let head = self.read_head()?;
        let body = self.read_body(&head);
        Some((head, body))
    }

    pub fn read_body(&mut self, head: &Head) -> Vec<u8> {
        if head
            .header("transfer-encoding")
            .is_some_and(|value| value.to_ascii_lowercase().contains("chunked"))
        {
            let mut out = Vec::new();
            while let Some(chunk) = self.read_chunk() {
                out.extend_from_slice(&chunk);
            }
            return out;
        }
        let length = head
            .header("content-length")
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(0);
        self.read_exact(length).unwrap_or_default()
    }

    /// Read one chunked transfer chunk; `None` on the terminating zero chunk.
    pub fn read_chunk(&mut self) -> Option<Vec<u8>> {
        let line = self.read_line()?;
        let size_text = line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_text, 16).expect("chunk size");
        if size == 0 {
            while let Some(line) = self.read_line() {
                if line.is_empty() {
                    break;
                }
            }
            return None;
        }
        let data = self.read_exact(size).expect("chunk data");
        let crlf = self.read_exact(2).expect("chunk crlf");
        assert_eq!(crlf, b"\r\n");
        Some(data)
    }

    /// Read SSE chunks until a frame ending in a blank line is assembled.
    pub fn read_sse_frame(&mut self) -> Option<String> {
        let mut out = String::new();
        loop {
            let chunk = self.read_chunk()?;
            out.push_str(&String::from_utf8(chunk).expect("utf8 chunk"));
            if out.ends_with("\n\n") {
                return Some(out);
            }
        }
    }
}

pub fn post_raw(path: &str, body: &str, extra_headers: &str) -> String {
    format!(
        "POST {path} HTTP/1.1\r\nHost: localhost\r\n{extra_headers}Content-Length: {}\r\n\r\n{}",
        body.len(),
        body
    )
}

pub fn get_raw(path: &str, extra_headers: &str) -> String {
    format!("GET {path} HTTP/1.1\r\nHost: localhost\r\n{extra_headers}\r\n")
}

pub fn delete_raw(path: &str, extra_headers: &str) -> String {
    format!("DELETE {path} HTTP/1.1\r\nHost: localhost\r\n{extra_headers}\r\n")
}

pub fn initialize_body() -> &'static str {
    r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#
}

pub fn ping_body(id: u64) -> String {
    format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"ping"}}"#)
}

pub mod core_tools;
