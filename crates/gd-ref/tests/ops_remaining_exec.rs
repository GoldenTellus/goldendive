mod support;

use serde_json::json;
use support::{helper_error, Fake};

#[test]
fn exec_query_and_read_validation() {
    let mut f = Fake::start();
    let w = f.call("exec.query", json!({"app": "Calculator"}));
    assert_eq!(w["op"], "window");
    assert_eq!(
        (w["x"].as_i64(), w["width"].as_u64()),
        (Some(10), Some(300))
    );
    let e = f.call(
        "exec.query",
        json!({"op": "element", "app": "A", "index": 17}),
    );
    assert_eq!((e["x"].as_i64(), e["y"].as_i64()), (Some(55), Some(66)));
    assert_eq!(e["label"], "5");
    let e2 = f.call(
        "exec.query",
        json!({"op": "element", "app": "A", "want": {"text": "Save"}}),
    );
    assert_eq!(e2["label"], "Save");
    assert_eq!(
        f.call("exec.query", json!({"op": "pid", "app": "A"}))["pid"],
        1234
    );
    let health = f.call("exec.query", json!({"op": "health"}));
    assert_eq!(
        (health["pid"].as_u64(), health["session"].as_str()),
        (Some(1234), Some("active"))
    );

    helper_error(
        &f.call("exec.query", json!({})),
        "invalid_args",
        "app is required",
    );
    helper_error(
        &f.call("exec.query", json!({"op": "element", "app": "A"})),
        "invalid_args",
        "element requires",
    );
    helper_error(
        &f.call("exec.query", json!({"op": "bogus", "app": "A"})),
        "invalid_args",
        "unknown op: bogus",
    );
    assert_eq!(f.fail("exec.query", json!("x"))["code"], "bad_request");

    helper_error(
        &f.call("exec.observe", json!({})),
        "invalid_args",
        "app is required",
    );
    helper_error(
        &f.call("exec.observe", json!({"op": "frame", "app": "A"})),
        "invalid_args",
        "unknown op: frame",
    );
    helper_error(
        &f.call("exec.observe", json!({"app": "A", "screenshot": "yes"})),
        "invalid_args",
        "screenshot",
    );
    let stream = f.call("exec.frame", json!({"app": "A", "stream": true}));
    helper_error(&stream, "unimplemented", "unimplemented:");
    helper_error(
        &f.call("exec.frame", json!({"app": "A", "op": "hash"})),
        "invalid_args",
        "unknown op: hash",
    );
    helper_error(
        &f.call("exec.hash", json!({})),
        "invalid_args",
        "app is required",
    );
    helper_error(
        &f.call("exec.reset", json!({"app": 5})),
        "invalid_args",
        "non-empty string",
    );
    helper_error(
        &f.call("exec.reset", json!({"app": "A", "op": "frame"})),
        "invalid_args",
        "unknown op: frame",
    );
    for op in ["exec.observe", "exec.frame", "exec.hash", "exec.reset"] {
        assert_eq!(f.fail(op, json!("bad"))["code"], "bad_request");
    }
    assert_eq!(
        f.fail("exec.frame", json!({"id": "nope", "app": "A"}))["code"],
        "bad_request"
    );
    f.stop();
}

#[test]
fn exec_act_validates_and_never_injects() {
    let mut f = Fake::start();
    let c = f.call(
        "exec.act",
        json!({"id": 5, "op": "click", "app": "A", "target": 17}),
    );
    assert_eq!((c["id"].as_u64(), c["ok"].as_bool()), (Some(5), Some(true)));
    assert_eq!(
        (c["effect"].as_str(), c["route"].as_str()),
        (Some("unverifiable"), Some("fake"))
    );
    assert_eq!(c["target"], 17);
    assert_eq!(
        f.call(
            "exec.act",
            json!({"op": "click", "app": "A", "target": [12, 34]})
        )["ok"],
        true
    );
    let t = f.call(
        "exec.act",
        json!({"op": "type", "app": "A", "text": "你好 🙂\n"}),
    );
    assert_eq!(t["chars"], 5);
    let k = f.call(
        "exec.act",
        json!({"op": "key", "app": "A", "key": "super+a", "repeat": 3}),
    );
    assert_eq!(
        (k["key"].as_str(), k["pressed"].as_u64()),
        (Some("super+a"), Some(3))
    );
    let d = f.call(
        "exec.act",
        json!({"op": "drag", "app": "A", "from": [1, 2], "to": [3, 4]}),
    );
    assert_eq!(d["ok"], true);
    let s = f.call(
        "exec.act",
        json!({"op": "scroll", "app": "A", "target": 5, "direction": "up", "pages": 2}),
    );
    assert_eq!(
        (s["direction"].as_str(), s["pages"].as_u64()),
        (Some("up"), Some(2))
    );

    helper_error(
        &f.call("exec.act", json!({"op": "click", "target": 1})),
        "invalid_args",
        "app is required",
    );
    helper_error(
        &f.call("exec.act", json!({"op": "click", "app": "A"})),
        "invalid_args",
        "click requires target",
    );
    helper_error(
        &f.call("exec.act", json!({"op": "type", "app": "A"})),
        "invalid_args",
        "type requires",
    );
    helper_error(
        &f.call(
            "exec.act",
            json!({"op": "key", "app": "A", "key": "x", "repeat": 0}),
        ),
        "invalid_args",
        "repeat",
    );
    helper_error(
        &f.call("exec.act", json!({"op": "drag", "app": "A", "from": [1]})),
        "invalid_args",
        "drag requires",
    );
    helper_error(
        &f.call("exec.act", json!({"op": "quit", "app": "A"})),
        "invalid_args",
        "unknown op: quit",
    );
    assert_eq!(
        f.fail("exec.act", json!({"app": "A"}))["code"],
        "bad_request"
    );
    assert_eq!(f.fail("exec.act", json!("bad"))["code"], "bad_request");
    f.stop();
}
