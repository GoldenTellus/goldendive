#![cfg(unix)]
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use gd_macos_client::{HelperTransport, MacosHelperClient, UnixTransport};
use gd_platform::PlatformError;
use serde_json::{Map, Value};

fn temp_socket(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("gd-mac-client-{name}-{}.sock", std::process::id()))
}

#[test]
fn connects_over_owner_only_socket_with_timeout() {
    let path = temp_socket("ok");
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert_eq!(line.trim(), r#"{"id":1,"op":"ping"}"#);
        writeln!(stream.try_clone().unwrap(), r#"{{"id":1,"ok":true}}"#).unwrap();
    });
    let mut t = UnixTransport::connect_with_timeout(&path, Duration::from_secs(2)).unwrap();
    t.send_line(r#"{"id":1,"op":"ping"}"#).unwrap();
    assert_eq!(t.recv_line().unwrap(), r#"{"id":1,"ok":true}"#);
    server.join().unwrap();
    let _ = std::fs::remove_file(&path);
}

#[test]
fn rejects_loose_permissions_and_symlinks() {
    let path = temp_socket("loose");
    let _ = std::fs::remove_file(&path);
    let _listener = UnixListener::bind(&path).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o666)).unwrap();
    let err = match UnixTransport::connect(&path) {
        Ok(_) => panic!("loose permissions accepted"),
        Err(e) => e,
    };
    assert!(matches!(err, PlatformError::Protocol(_)));

    let link = temp_socket("link");
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(&path, &link).unwrap();
    assert!(UnixTransport::connect(&link).is_err());
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(&link);
}

#[test]
fn rejects_oversized_and_non_utf8_replies() {
    let check = |payload: Vec<u8>| -> PlatformError {
        let path = temp_socket(&format!("bad-{}", payload.len()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut s = stream.try_clone().unwrap();
            s.write_all(&payload).unwrap();
        });
        let mut t = UnixTransport::connect_with_timeout(&path, Duration::from_secs(2)).unwrap();
        t.send_line("{}").unwrap();
        let err = t.recv_line().unwrap_err();
        server.join().unwrap();
        let _ = std::fs::remove_file(&path);
        err
    };
    let too_long = check(vec![
        b'x';
        gd_macos_client::transport::MAX_HELPER_LINE_BYTES + 10
    ]);
    assert!(matches!(too_long, PlatformError::Protocol(_)));
    let bad_utf8 = check(vec![0xff, 0xfe, b'\n']);
    assert!(matches!(bad_utf8, PlatformError::Protocol(_)));
}

#[test]
fn client_round_trips_sequential_requests_over_unix_socket() {
    let path = temp_socket("client-seq");
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut writer = stream.try_clone().unwrap();
        for (id, op) in [(1u64, "health"), (2, "ping"), (3, "ax")] {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let request: Value = serde_json::from_str(line.trim()).unwrap();
            assert_eq!(request["id"].as_u64(), Some(id));
            assert_eq!(request["op"].as_str(), Some(op));
            assert_eq!(request["auth"].as_str(), Some("socket-token"));
            match op {
                "health" => writeln!(writer, r#"{{"id":{id},"ok":true,"pid":4242}}"#).unwrap(),
                "ping" => writeln!(writer, r#"{{"id":{id},"ok":true,"pong":true}}"#).unwrap(),
                "ax" => writeln!(
                    writer,
                    r#"{{"id":{id},"ok":false,"code":"not_found","error":"not_found: nope"}}"#
                )
                .unwrap(),
                _ => unreachable!(),
            }
        }
        let mut eof = String::new();
        assert_eq!(reader.read_line(&mut eof).unwrap(), 0);
    });

    let transport = UnixTransport::connect_with_timeout(&path, Duration::from_secs(2)).unwrap();
    let mut client = MacosHelperClient::new(transport).with_auth("socket-token");
    let health = client.health().unwrap();
    assert!(health.ok);
    assert_eq!(health.payload["pid"], 4242);
    let ping = client.call("ping", Map::new()).unwrap();
    assert!(ping.ok);
    assert_eq!(ping.payload["pong"], true);
    let mut args = Map::new();
    args.insert("app".into(), Value::String("NoSuchApp".into()));
    let ax = client.call("ax", args).unwrap();
    assert!(!ax.ok);
    assert_eq!(ax.code.as_deref(), Some("not_found"));
    drop(client);
    server.join().unwrap();
    let _ = std::fs::remove_file(&path);
}

#[test]
fn client_surfaces_read_timeout() {
    let path = temp_socket("timeout");
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        thread::sleep(Duration::from_millis(300));
    });

    let transport = UnixTransport::connect_with_timeout(&path, Duration::from_millis(100)).unwrap();
    let mut client = MacosHelperClient::new(transport);
    let err = client.call("health", Map::new()).unwrap_err();
    assert!(
        matches!(err, PlatformError::Io(_)),
        "expected read timeout io error, got {err:?}"
    );
    server.join().unwrap();
    let _ = std::fs::remove_file(&path);
}

#[test]
fn client_surfaces_closed_connection() {
    let path = temp_socket("closed");
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        drop(reader);
        drop(stream);
    });

    let transport = UnixTransport::connect_with_timeout(&path, Duration::from_secs(2)).unwrap();
    let mut client = MacosHelperClient::new(transport);
    let err = client.call("health", Map::new()).unwrap_err();
    assert!(
        matches!(err, PlatformError::Io(_)),
        "expected closed connection io error, got {err:?}"
    );
    server.join().unwrap();
    let _ = std::fs::remove_file(&path);
}
