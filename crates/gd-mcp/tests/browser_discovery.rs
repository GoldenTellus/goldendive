use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::thread;
use std::time::Duration;

use gd_mcp::browser::cdp::{
    validate_devtools_ws_url, CdpTimeouts, DevtoolsEndpoint, MAX_DISCOVERY_BYTES,
};
use serde_json::json;

fn spawn_once(response: Vec<u8>) -> (SocketAddr, thread::JoinHandle<()>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let _ = stream.write_all(&response);
        }
    });
    (addr, handle)
}

fn endpoint_for(addr: SocketAddr) -> DevtoolsEndpoint {
    DevtoolsEndpoint::parse(&format!("127.0.0.1:{}", addr.port())).unwrap()
}

fn http_ok_json(body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    )
    .into_bytes()
}

#[test]
fn loopback_endpoint_parsing_accepts_only_loopback_authority() {
    for (raw, host, port, base) in [
        ("127.0.0.1:9222", "127.0.0.1", 9222, "http://127.0.0.1:9222"),
        (
            "http://127.0.0.1:9222/",
            "127.0.0.1",
            9222,
            "http://127.0.0.1:9222",
        ),
        ("localhost:9333", "localhost", 9333, "http://localhost:9333"),
        ("HTTP://127.0.0.1:9222", "HTTP", 0, ""),
        ("[::1]:9222", "::1", 9222, "http://[::1]:9222"),
        ("http://[::1]:9333", "::1", 9333, "http://[::1]:9333"),
    ] {
        if base.is_empty() {
            // Uppercase scheme is not accepted as an http endpoint prefix.
            let error = DevtoolsEndpoint::parse(raw).unwrap_err();
            assert!(
                error.code == "cdp_invalid_url" || error.code == "cdp_loopback_required",
                "{raw}: {error:?}"
            );
            continue;
        }
        let endpoint = DevtoolsEndpoint::parse(raw).unwrap_or_else(|e| panic!("{raw}: {e:?}"));
        assert_eq!(endpoint.host(), host, "{raw}");
        assert_eq!(endpoint.port(), port, "{raw}");
        assert_eq!(endpoint.base_url(), base, "{raw}");
    }

    for raw in [
        "192.168.1.2:9222",
        "10.0.0.1:9222",
        "example.com:9222",
        "127.0.0.1.evil:9222",
        "localhost.evil:9222",
        "evil-localhost:9222",
    ] {
        let error = DevtoolsEndpoint::parse(raw).unwrap_err();
        assert_eq!(error.code, "cdp_loopback_required", "{raw}");
    }
    for raw in ["user:pass@127.0.0.1:9222", "http://user@127.0.0.1:9222"] {
        let error = DevtoolsEndpoint::parse(raw).unwrap_err();
        assert_eq!(error.code, "cdp_credentials_rejected", "{raw}");
    }
    for raw in [
        "",
        "https://127.0.0.1:9222",
        "ws://127.0.0.1:9222",
        "127.0.0.1",
        "127.0.0.1:0",
        "127.0.0.1:abc",
        "127.0.0.1:70000",
        "127.0.0.1:9222/json",
        "127.0.0.1:9222?x=1",
        "127.0.0.1:9222#frag",
        " 127.0.0.1:9222 x",
        "[::1]",
        "[not-ip]:9222",
    ] {
        let error = DevtoolsEndpoint::parse(raw).unwrap_err();
        assert_eq!(error.code, "cdp_invalid_url", "{raw}: {error:?}");
    }
}

#[test]
fn devtools_ws_url_validation_enforces_loopback_page_endpoint() {
    assert_eq!(
        validate_devtools_ws_url("ws://127.0.0.1:9222/devtools/page/ABC123").unwrap(),
        "ws://127.0.0.1:9222/devtools/page/ABC123"
    );
    assert_eq!(
        validate_devtools_ws_url("ws://LOCALHOST:9222/devtools/page/a-b_c.d").unwrap(),
        "ws://localhost:9222/devtools/page/a-b_c.d"
    );
    assert_eq!(
        validate_devtools_ws_url("ws://[::1]:9333/devtools/page/ABC").unwrap(),
        "ws://[::1]:9333/devtools/page/ABC"
    );
    for (raw, code) in [
        ("wss://127.0.0.1:9222/devtools/page/A", "cdp_invalid_url"),
        ("http://127.0.0.1:9222/devtools/page/A", "cdp_invalid_url"),
        (
            "ws://user:pass@127.0.0.1:9222/devtools/page/A",
            "cdp_credentials_rejected",
        ),
        (
            "ws://10.0.0.5:9222/devtools/page/A",
            "cdp_loopback_required",
        ),
        (
            "ws://example.com:9222/devtools/page/A",
            "cdp_loopback_required",
        ),
        ("ws://127.0.0.1:9222/devtools/browser/A", "cdp_invalid_url"),
        ("ws://127.0.0.1:9222/devtools/page/", "cdp_invalid_url"),
        ("ws://127.0.0.1:9222/devtools/page/A?x=1", "cdp_invalid_url"),
        ("ws://127.0.0.1/devtools/page/A", "cdp_invalid_url"),
        ("ws://127.0.0.1:9222/other/A", "cdp_invalid_url"),
    ] {
        let error = validate_devtools_ws_url(raw).unwrap_err();
        assert_eq!(error.code, code, "{raw}: {error:?}");
    }
}

#[test]
fn version_and_target_discovery_use_bounded_loopback_http() {
    let (addr, handle) = spawn_once(http_ok_json(
        r#"{"Browser":"Chrome/130.0","Protocol-Version":"1.3"}"#,
    ));
    let version = endpoint_for(addr)
        .fetch_version(CdpTimeouts::default())
        .unwrap();
    assert_eq!(version["Browser"], "Chrome/130.0");
    handle.join().unwrap();

    let targets = json!([
        {
            "id": "PAGE1",
            "type": "page",
            "title": "Example",
            "url": "https://user:secret@example.test/path?x=1",
            "webSocketDebuggerUrl": "ws://127.0.0.1:9222/devtools/page/PAGE1"
        },
        {
            "id": "CHROME1",
            "type": "page",
            "title": "Settings",
            "url": "chrome://settings",
            "webSocketDebuggerUrl": "ws://127.0.0.1:9222/devtools/page/CHROME1"
        },
        {
            "id": "FILE1",
            "type": "page",
            "title": "File",
            "url": "file:///etc/passwd",
            "webSocketDebuggerUrl": "ws://127.0.0.1:9222/devtools/page/FILE1"
        },
        {
            "id": "WORKER1",
            "type": "service_worker",
            "title": "Worker",
            "url": "https://example.test/worker.js",
            "webSocketDebuggerUrl": "ws://127.0.0.1:9222/devtools/page/WORKER1"
        },
        {
            "id": "REMOTE1",
            "type": "page",
            "title": "Remote ws",
            "url": "https://example.test/",
            "webSocketDebuggerUrl": "ws://10.0.0.9:9222/devtools/page/REMOTE1"
        },
        {
            "id": "MISMATCH1",
            "type": "page",
            "title": "Mismatch",
            "url": "https://example.test/",
            "webSocketDebuggerUrl": "ws://127.0.0.1:9222/devtools/page/OTHER1"
        },
        {
            "id": "NOWEBSOCKET",
            "type": "page",
            "title": "No ws",
            "url": "https://example.test/"
        },
        {
            "id": "BLANK1",
            "type": "page",
            "title": "Blank",
            "url": "about:blank",
            "webSocketDebuggerUrl": "ws://127.0.0.1:9222/devtools/page/BLANK1"
        }
    ])
    .to_string();
    let (addr, handle) = spawn_once(http_ok_json(&targets));
    let pages = endpoint_for(addr)
        .page_targets(CdpTimeouts::default())
        .unwrap();
    handle.join().unwrap();
    let ids: Vec<&str> = pages.iter().map(|page| page.id.as_str()).collect();
    assert_eq!(ids, vec!["PAGE1", "BLANK1"]);
    assert_eq!(pages[0].title, "Example");
    assert_eq!(pages[0].url, "https://example.test/path?x=1");
    assert_eq!(pages[0].ws_url, "ws://127.0.0.1:9222/devtools/page/PAGE1");
}

#[test]
fn discovery_rejects_redirects_errors_oversized_and_bad_json() {
    let redirect = b"HTTP/1.1 302 Found\r\nLocation: http://evil.example/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec();
    let (addr, handle) = spawn_once(redirect);
    let error = endpoint_for(addr)
        .list_targets(CdpTimeouts::default())
        .unwrap_err();
    handle.join().unwrap();
    assert_eq!(error.code, "cdp_redirect_refused");

    let (addr, handle) = spawn_once(
        b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 2\r\nConnection: close\r\n\r\nno"
            .to_vec(),
    );
    let error = endpoint_for(addr)
        .fetch_version(CdpTimeouts::default())
        .unwrap_err();
    handle.join().unwrap();
    assert_eq!(error.code, "cdp_unavailable");

    let oversized = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        MAX_DISCOVERY_BYTES + 1
    );
    let (addr, handle) = spawn_once(oversized.into_bytes());
    let error = endpoint_for(addr)
        .list_targets(CdpTimeouts::default())
        .unwrap_err();
    handle.join().unwrap();
    assert_eq!(error.code, "cdp_response_too_large");

    let (addr, handle) = spawn_once(http_ok_json("not json"));
    let error = endpoint_for(addr)
        .list_targets(CdpTimeouts::default())
        .unwrap_err();
    handle.join().unwrap();
    assert_eq!(error.code, "cdp_invalid_response");

    let (addr, handle) = spawn_once(http_ok_json(r#"{"not":"an array"}"#));
    let error = endpoint_for(addr)
        .list_targets(CdpTimeouts::default())
        .unwrap_err();
    handle.join().unwrap();
    assert_eq!(error.code, "cdp_invalid_response");

    // Chunked transfer encoding is decoded under the same size cap.
    let body = r#"[{"id":"CHUNK1","type":"page","title":"Chunk","url":"https://example.test/","webSocketDebuggerUrl":"ws://127.0.0.1:9222/devtools/page/CHUNK1"}]"#;
    let chunked = format!(
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{:x}\r\n{}\r\n0\r\n\r\n",
        body.len(),
        body
    );
    let (addr, handle) = spawn_once(chunked.into_bytes());
    let pages = endpoint_for(addr)
        .page_targets(CdpTimeouts::default())
        .unwrap();
    handle.join().unwrap();
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].id, "CHUNK1");

    let (addr, handle) = spawn_once(http_ok_json("[]"));
    let error = endpoint_for(addr)
        .page_targets(CdpTimeouts::default())
        .unwrap_err();
    handle.join().unwrap();
    assert_eq!(error.code, "cdp_no_target");
}

#[test]
fn discovery_times_out_and_unavailable_port_reports_structured_error() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = thread::spawn(move || {
        if let Ok((stream, _)) = listener.accept() {
            thread::sleep(Duration::from_millis(200));
            drop(stream);
        }
    });
    let timeouts = CdpTimeouts::new(
        Duration::from_millis(150),
        Duration::from_millis(40),
        Duration::from_millis(120),
    );
    let error = endpoint_for(addr).fetch_version(timeouts).unwrap_err();
    assert_eq!(error.code, "cdp_timeout");
    handle.join().unwrap();

    // Port with no listener (bound then released) yields cdp_unavailable.
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let closed = listener.local_addr().unwrap();
    drop(listener);
    let error = endpoint_for(closed)
        .fetch_version(CdpTimeouts::new(
            Duration::from_millis(100),
            Duration::from_millis(100),
            Duration::from_millis(300),
        ))
        .unwrap_err();
    assert!(
        matches!(error.code, "cdp_unavailable" | "cdp_timeout"),
        "unexpected code: {}",
        error.code
    );
}
