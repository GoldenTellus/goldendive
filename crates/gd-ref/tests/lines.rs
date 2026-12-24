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

fn read_json(reader: &mut impl BufRead) -> Value {
    let mut line = String::new();
    let n = reader.read_line(&mut line).unwrap();
    assert!(n > 0, "sidecar closed stdout unexpectedly");
    serde_json::from_str(line.trim()).unwrap()
}

fn call(
    reader: &mut impl BufRead,
    stdin: &mut impl Write,
    id: u64,
    op: &str,
    args: Value,
) -> Value {
    send(stdin, &json!({"v":"gd-ref.v1","id":id,"op":op,"args":args}));
    let resp = read_json(reader);
    assert_eq!(resp["ok"], true, "{resp}");
    resp["result"].clone()
}

#[test]
fn lines_parse_canonical_args_elements_and_clean_forms() {
    let (mut child, mut reader) = spawn();
    let mut stdin = child.stdin.take().unwrap();
    let _hello = read_json(&mut reader);

    let r = call(
        &mut reader,
        &mut stdin,
        1,
        "lines.parse",
        json!({"line":"click 5 6 right x2"}),
    );
    assert_eq!(r["command"]["verb"], "click");
    assert_eq!(
        r["command"]["args"],
        json!({"x":5,"y":6,"button":"right","count":2})
    );

    let r = call(
        &mut reader,
        &mut stdin,
        2,
        "lines.parse",
        json!({"line":"drag 1 2 3 4"}),
    );
    assert_eq!(r["command"]["args"], json!({"x1":1,"y1":2,"x2":3,"y2":4}));

    let r = call(
        &mut reader,
        &mut stdin,
        3,
        "lines.parse",
        json!({"line":"press cmd+shift+t"}),
    );
    assert_eq!(r["command"]["args"], json!({"keys":["cmd","shift","t"]}));

    let r = call(
        &mut reader,
        &mut stdin,
        4,
        "lines.parse",
        json!({"line":"rect 1 1 5 5 color=red keep @s"}),
    );
    assert_eq!(r["command"]["verb"], "box");
    assert_eq!(r["command"]["line"], "box 1 1 5 5 @s color=red keep");

    let r = call(
        &mut reader,
        &mut stdin,
        5,
        "lines.parse",
        json!({"line":"- click(10, 20)"}),
    );
    assert_eq!(r["command"]["args"]["x"], 10);
    assert_eq!(r["command"]["args"]["y"], 20);

    let elements = json!({
        "table":"t1",
        "items": {"2": {"n":2,"role":"AXButton","title":"Send","x":220,"y":10,"w":40,"h":20}}
    });
    let r = call(
        &mut reader,
        &mut stdin,
        6,
        "lines.parse",
        json!({"line":"click #2","elements":elements}),
    );
    assert_eq!(r["command"]["verb"], "el_press");
    assert_eq!(r["command"]["args"]["el"], 2);
    assert_eq!(r["command"]["args"]["table"], "t1");
    assert_eq!(r["command"]["args"]["element"]["title"], "Send");
    assert_eq!(r["command"]["line"], "press #2");

    let r = call(
        &mut reader,
        &mut stdin,
        7,
        "lines.parse",
        json!({"line":"press #2"}),
    );
    assert_eq!(r["kind"], "rejected");
    assert!(r["rejected"]["reason"]
        .as_str()
        .unwrap()
        .contains("no element table"));

    send(
        &mut stdin,
        &json!({"v":"gd-ref.v1","id":8,"op":"shutdown","args":{}}),
    );
    let bye = read_json(&mut reader);
    assert_eq!(bye["result"]["bye"], true);
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
fn lines_feed_fences_norm1000_and_errors() {
    let (mut child, mut reader) = spawn();
    let mut stdin = child.stdin.take().unwrap();
    let _hello = read_json(&mut reader);

    let r = call(
        &mut reader,
        &mut stdin,
        1,
        "lines.feed",
        json!({"chunks":["```json\nclick 1 2\nprose\n", "```\nclick 500 500\n"],"width":1000,"height":500}),
    );
    let events = r["events"].as_array().unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(
        events[0]["command"]["args"],
        json!({"x":1,"y":2,"button":"left","count":1})
    );
    assert_eq!(r["prose"], json!(["prose"]));
    assert_eq!(r["count"], 2);
    assert_eq!(r["in_fence"], false);

    let r = call(
        &mut reader,
        &mut stdin,
        2,
        "lines.feed",
        json!({"chunks":["click 500 500\nbox 100 100 200 200 \"x\"\n"],"width":1000,"height":500,"space":"norm1000"}),
    );
    assert_eq!(r["events"][0]["command"]["args"]["x"], 500);
    assert_eq!(r["events"][0]["command"]["args"]["y"], 250);
    assert_eq!(r["events"][0]["command"]["line"], "click 500 250 left");
    assert_eq!(r["events"][1]["command"]["args"]["w"], 200);

    send(
        &mut stdin,
        &json!({"v":"gd-ref.v1","id":3,"op":"lines.feed","args":{"chunks":["click 1 2\n"],"space":"norm1000"}}),
    );
    let no_dims = read_json(&mut reader);
    assert_eq!(no_dims["ok"], false);
    assert_eq!(no_dims["error"]["code"], "bad_request");

    send(
        &mut stdin,
        &json!({"v":"gd-ref.v1","id":4,"op":"lines.feed","args":{"chunks":["click 1 2\n"],"space":"grid"}}),
    );
    let bad_space = read_json(&mut reader);
    assert_eq!(bad_space["ok"], false);
    assert_eq!(bad_space["error"]["code"], "bad_request");

    send(
        &mut stdin,
        &json!({"v":"gd-ref.v1","id":5,"op":"shutdown","args":{}}),
    );
    let _bye = read_json(&mut reader);
    assert!(child.wait().unwrap().success());
}
