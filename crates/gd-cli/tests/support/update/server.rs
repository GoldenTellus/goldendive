#![allow(dead_code)]
#![allow(unused_imports)]

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct RequestInfo {
    pub method: String,
    pub path: String,
    pub range: Option<String>,
    pub seq: usize,
}

pub struct ResponseSpec {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub chunked: bool,
    pub delay: Option<Duration>,
}

impl ResponseSpec {
    pub fn ok(body: Vec<u8>) -> Self {
        Self {
            status: 200,
            headers: Vec::new(),
            body,
            chunked: false,
            delay: None,
        }
    }

    pub fn status(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Vec::new(),
            chunked: false,
            delay: None,
        }
    }

    pub fn redirect(location: &str) -> Self {
        Self {
            status: 302,
            headers: vec![("Location".to_string(), location.to_string())],
            body: Vec::new(),
            chunked: false,
            delay: None,
        }
    }

    pub fn chunked(body: Vec<u8>) -> Self {
        Self {
            status: 200,
            headers: Vec::new(),
            body,
            chunked: true,
            delay: None,
        }
    }

    pub fn with_delay(mut self, delay: Duration) -> Self {
        self.delay = Some(delay);
        self
    }
}

pub fn range_response(body: &[u8], range: Option<&str>) -> ResponseSpec {
    let Some(header) = range else {
        return ResponseSpec::ok(body.to_vec());
    };
    let Some(rest) = header.strip_prefix("bytes=") else {
        return ResponseSpec::status(416);
    };
    let Some((start_text, end_text)) = rest.split_once('-') else {
        return ResponseSpec::status(416);
    };
    let Ok(start) = start_text.parse::<usize>() else {
        return ResponseSpec::status(416);
    };
    let end = if end_text.is_empty() {
        body.len().saturating_sub(1)
    } else {
        match end_text.parse::<usize>() {
            Ok(value) => value,
            Err(_) => return ResponseSpec::status(416),
        }
    };
    if start > end || end >= body.len() {
        return ResponseSpec::status(416);
    }
    ResponseSpec {
        status: 206,
        headers: vec![(
            "Content-Range".to_string(),
            format!("bytes {start}-{end}/{}", body.len()),
        )],
        body: body[start..=end].to_vec(),
        chunked: false,
        delay: None,
    }
}

pub struct TestServer {
    addr: SocketAddr,
    log: Arc<Mutex<Vec<RequestInfo>>>,
    active: Arc<AtomicUsize>,
    max_concurrent: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl TestServer {
    pub fn start<F>(handler: F) -> Self
    where
        F: Fn(&RequestInfo) -> ResponseSpec + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind test server");
        listener
            .set_nonblocking(true)
            .expect("nonblocking listener");
        let addr = listener.local_addr().expect("local addr");
        let log = Arc::new(Mutex::new(Vec::new()));
        let active = Arc::new(AtomicUsize::new(0));
        let max_concurrent = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let handler = Arc::new(handler);
        let log_thread = log.clone();
        let active_thread = active.clone();
        let max_thread = max_concurrent.clone();
        let stop_thread = stop.clone();
        let handle = thread::spawn(move || {
            while !stop_thread.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let handler = handler.clone();
                        let log = log_thread.clone();
                        let active = active_thread.clone();
                        let max = max_thread.clone();
                        thread::spawn(move || {
                            let _ = handle_connection(stream, handler, log, active, max);
                        });
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(3));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            addr,
            log,
            active,
            max_concurrent,
            stop,
            handle: Some(handle),
        }
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.addr)
    }

    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    pub fn requests(&self) -> Vec<RequestInfo> {
        self.log.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn max_concurrent(&self) -> usize {
        self.max_concurrent.load(Ordering::SeqCst)
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(50));
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        let _ = self.active.load(Ordering::SeqCst);
    }
}

fn handle_connection<F>(
    mut stream: TcpStream,
    handler: Arc<F>,
    log: Arc<Mutex<Vec<RequestInfo>>>,
    active: Arc<AtomicUsize>,
    max: Arc<AtomicUsize>,
) -> std::io::Result<()>
where
    F: Fn(&RequestInfo) -> ResponseSpec + Send + Sync + 'static,
{
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    let mut raw = Vec::new();
    let mut buffer = [0u8; 1024];
    while !raw.windows(4).any(|w| w == b"\r\n\r\n") && raw.len() < 32 * 1024 {
        let read = stream.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        raw.extend_from_slice(&buffer[..read]);
    }
    let text = String::from_utf8_lossy(&raw);
    let mut lines = text.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("/").to_string();
    let mut range = None;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("range") {
                range = Some(value.trim().to_string());
            }
        }
    }
    let info = {
        let mut guard = log.lock().unwrap_or_else(|e| e.into_inner());
        let seq = guard.len() + 1;
        let info = RequestInfo {
            method,
            path,
            range,
            seq,
        };
        guard.push(info.clone());
        info
    };
    let current = active.fetch_add(1, Ordering::SeqCst) + 1;
    max.fetch_max(current, Ordering::SeqCst);
    let response = handler(&info);
    if let Some(delay) = response.delay {
        thread::sleep(delay);
    }
    let reason = match response.status {
        200 => "OK",
        206 => "Partial Content",
        302 => "Found",
        400 => "Bad Request",
        404 => "Not Found",
        416 => "Range Not Satisfiable",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Status",
    };
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nConnection: close\r\n",
        response.status, reason
    );
    for (name, value) in &response.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    if response.chunked {
        head.push_str("Transfer-Encoding: chunked\r\n\r\n");
    } else {
        head.push_str(&format!("Content-Length: {}\r\n\r\n", response.body.len()));
    }
    let write_result = (|| -> std::io::Result<()> {
        stream.write_all(head.as_bytes())?;
        if response.chunked {
            for chunk in response.body.chunks(7) {
                stream.write_all(format!("{:x}\r\n", chunk.len()).as_bytes())?;
                stream.write_all(chunk)?;
                stream.write_all(b"\r\n")?;
            }
            stream.write_all(b"0\r\n\r\n")?;
        } else {
            stream.write_all(&response.body)?;
        }
        stream.flush()
    })();
    active.fetch_sub(1, Ordering::SeqCst);
    write_result
}
