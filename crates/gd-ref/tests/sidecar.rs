use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdout, Command, Stdio};

use serde_json::{json, Value};

fn spawn() -> (Child, BufReader<ChildStdout>) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_gd-ref-fake"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn fake sidecar");
    let stdout = child.stdout.take().expect("stdout");
    (child, BufReader::new(stdout))
}

fn send(stdin: &mut impl Write, value: &Value) {
    writeln!(stdin, "{}", serde_json::to_string(value).unwrap()).unwrap();
    stdin.flush().unwrap();
}

fn send_raw(stdin: &mut impl Write, line: &str) {
    writeln!(stdin, "{line}").unwrap();
    stdin.flush().unwrap();
}

fn read_json(reader: &mut impl BufRead) -> Value {
    let mut line = String::new();
    let n = reader.read_line(&mut line).unwrap();
    assert!(n > 0, "sidecar closed stdout unexpectedly");
    serde_json::from_str(line.trim()).unwrap()
}

#[test]
fn handshake_ping_safety_and_errors() {
    let (mut child, mut reader) = spawn();
    let mut stdin = child.stdin.take().unwrap();

    let hello = read_json(&mut reader);
    assert_eq!(hello["v"], "gd-ref.v1");
    assert_eq!(hello["event"], "hello");
    assert_eq!(
        hello["schema_digest"].as_str().unwrap(),
        gd_protocol::schema_sha256()
    );

    send(
        &mut stdin,
        &json!({"v":"gd-ref.v1","id":1,"op":"ping","args":{}}),
    );
    let pong = read_json(&mut reader);
    assert_eq!(pong["ok"], true);
    assert_eq!(pong["result"]["pong"], true);

    send(
        &mut stdin,
        &json!({"v":"gd-ref.v1","id":2,"op":"safety.check","args":{"command":"rm -rf /"}}),
    );
    let safety = read_json(&mut reader);
    assert_eq!(safety["ok"], true);
    assert_eq!(safety["result"]["verdict"], "deny");
    assert_eq!(safety["result"]["source"], "gd-safety-initial-diagnostic");

    send(
        &mut stdin,
        &json!({"v":"gd-ref.v1","id":3,"op":"safety.check","args":{}}),
    );
    let missing = read_json(&mut reader);
    assert_eq!(missing["ok"], false);
    assert_eq!(missing["error"]["code"], "bad_request");

    send(
        &mut stdin,
        &json!({"v":"gd-ref.v1","id":4,"op":"lines.parse","args":{"line":"say hi"}}),
    );
    let stub = read_json(&mut reader);
    assert_eq!(stub["ok"], false);
    assert_eq!(stub["error"]["code"], "not_implemented");

    send(
        &mut stdin,
        &json!({"v":"gd-ref.v1","id":5,"op":"cancel","args":{"target":2}}),
    );
    let cancel = read_json(&mut reader);
    assert_eq!(cancel["ok"], true);
    assert_eq!(cancel["result"]["stub"], true);

    send(
        &mut stdin,
        &json!({"v":"gd-ref.v1","id":6,"op":"unknown.op","args":{}}),
    );
    let unknown = read_json(&mut reader);
    assert_eq!(unknown["ok"], false);
    assert_eq!(unknown["error"]["code"], "unsupported_op");

    send_raw(&mut stdin, "not json");
    let malformed = read_json(&mut reader);
    assert_eq!(malformed["ok"], false);
    assert_eq!(malformed["error"]["code"], "bad_request");
    assert_eq!(malformed["id"], 0);

    send(
        &mut stdin,
        &json!({"v":"gd-ref.v1","id":7,"op":"shutdown","args":{}}),
    );
    let bye = read_json(&mut reader);
    assert_eq!(bye["ok"], true);
    assert_eq!(bye["result"]["bye"], true);
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
fn eof_closes_cleanly_without_shutdown() {
    let (mut child, mut reader) = spawn();
    let stdin = child.stdin.take().unwrap();
    let hello = read_json(&mut reader);
    assert_eq!(hello["event"], "hello");
    drop(stdin);
    let status = child.wait().unwrap();
    assert!(status.success());
}

#[test]
fn bad_version_and_non_utf8_are_rejected() {
    let (mut child, mut reader) = spawn();
    let mut stdin = child.stdin.take().unwrap();
    let _hello = read_json(&mut reader);

    send(&mut stdin, &json!({"v":"na","id":9,"op":"ping","args":{}}));
    let resp = read_json(&mut reader);
    assert_eq!(resp["ok"], false);
    assert_eq!(resp["error"]["code"], "bad_version");

    let bad = [0xffu8, 0xfe, b'\n'];
    stdin.write_all(&bad).unwrap();
    stdin.flush().unwrap();
    let resp = read_json(&mut reader);
    assert_eq!(resp["ok"], false);
    assert_eq!(resp["error"]["code"], "bad_request");

    drop(stdin);
    assert!(child.wait().unwrap().success());
}
