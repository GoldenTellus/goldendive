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
    let parsed = read_json(&mut reader);
    assert_eq!(parsed["ok"], true);
    assert_eq!(parsed["result"]["kind"], "command");
    assert_eq!(parsed["result"]["command"]["verb"], "say");
    assert_eq!(parsed["result"]["command"]["args"]["text"], "hi");

    send(
        &mut stdin,
        &json!({"v":"gd-ref.v1","id":40,"op":"lines.parse","args":{"line":"click 2000 10","width":1280,"height":800}}),
    );
    let rejected = read_json(&mut reader);
    assert_eq!(rejected["ok"], true);
    assert_eq!(rejected["result"]["kind"], "rejected");

    send(
        &mut stdin,
        &json!({"v":"gd-ref.v1","id":41,"op":"lines.parse","args":{"line":"Some prose","width":1280,"height":800}}),
    );
    let none = read_json(&mut reader);
    assert_eq!(none["ok"], true);
    assert_eq!(none["result"]["kind"], "none");

    send(
        &mut stdin,
        &json!({"v":"gd-ref.v1","id":42,"op":"lines.parse","args":{}}),
    );
    let missing_line = read_json(&mut reader);
    assert_eq!(missing_line["ok"], false);
    assert_eq!(missing_line["error"]["code"], "bad_request");

    send(
        &mut stdin,
        &json!({"v":"gd-ref.v1","id":43,"op":"lines.feed","args":{"chunks":["click 1 2\nclick ", "3 4\nprose line\n"],"width":1280,"height":800}}),
    );
    let feed = read_json(&mut reader);
    assert_eq!(feed["ok"], true);
    assert_eq!(feed["result"]["events"].as_array().unwrap().len(), 2);
    assert_eq!(feed["result"]["events"][0]["command"]["verb"], "click");
    assert_eq!(feed["result"]["prose"], json!(["prose line"]));
    assert_eq!(feed["result"]["pending"], "");

    send(
        &mut stdin,
        &json!({"v":"gd-ref.v1","id":46,"op":"grounding.parse","args":{
            "text":"[250, 500]",
            "image":{"width":1280,"height":800},
            "convention":"norm1000"
        }}),
    );
    let grounding = read_json(&mut reader);
    assert_eq!(grounding["ok"], true);
    assert_eq!(
        grounding["result"]["points"][0],
        json!({"x": 320.0, "y": 400.0})
    );
    assert_eq!(grounding["result"]["pair"], json!({"x": 320.0, "y": 400.0}));

    send(
        &mut stdin,
        &json!({"v":"gd-ref.v1","id":47,"op":"grounding.parse","args":{
            "text":"x=10,y=20","image":{"width":100,"height":50},"convention":"bogus"
        }}),
    );
    let bad_grounding = read_json(&mut reader);
    assert_eq!(bad_grounding["ok"], false);
    assert_eq!(bad_grounding["error"]["code"], "bad_request");

    send(
        &mut stdin,
        &json!({"v":"gd-ref.v1","id":44,"op":"stream.feed","args":{"deltas":[
            {"text":"hel","offset":0},
            {"text":"hel","offset":0},
            {"text":"lo","offset":3},
            {"text":"ld","offset":2},
            {"text":"x","offset":7}
        ]}}),
    );
    let stream = read_json(&mut reader);
    assert_eq!(stream["ok"], true);
    assert_eq!(stream["result"]["events"][0]["kind"], "accept");
    assert_eq!(stream["result"]["events"][1]["kind"], "duplicate");
    assert_eq!(stream["result"]["events"][2]["kind"], "accept");
    assert_eq!(stream["result"]["events"][3]["kind"], "diverged");
    assert_eq!(stream["result"]["events"][4]["kind"], "gap");
    assert_eq!(stream["result"]["events"][4]["expected"], 5);
    assert_eq!(stream["result"]["events"][4]["got"], 7);
    assert_eq!(stream["result"]["emitted"], "hello");
    assert_eq!(stream["result"]["next_offset"], 5);

    send(
        &mut stdin,
        &json!({"v":"gd-ref.v1","id":45,"op":"stream.feed","args":{"deltas":[{"text":"x"}]}}),
    );
    let bad_delta = read_json(&mut reader);
    assert_eq!(bad_delta["ok"], false);
    assert_eq!(bad_delta["error"]["code"], "bad_request");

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
