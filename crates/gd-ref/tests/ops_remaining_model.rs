mod support;

use serde_json::{json, Value};
use support::Fake;

#[test]
fn brain_turn_and_provider_stream_are_scripted() {
    let mut f = Fake::start();
    let b = f.call("brain.turn", json!({
        "messages": [{"role": "user", "content": "hi"}],
        "tools": [{"type": "function", "function": {"name": "click"}}, "type_text"],
        "deltas": ["hel", "lo"],
        "calls": [
            {"name": "click", "args": {"x": 1, "y": 2}},
            {"id": "c9", "type": "function", "function": {"name": "type_text", "arguments": "{\"text\":\"hi\"}"}}
        ]
    }));
    assert_eq!(b["text"], "hello");
    assert_eq!(
        (b["ms"].as_u64(), b["firstTokenMs"].as_u64()),
        (Some(1), Some(1))
    );
    assert_eq!(b["source"], "gd-model-fake-provider-brain-diagnostic");
    assert_eq!(
        b["events"],
        json!([{"type": "delta", "text": "hel"}, {"type": "delta", "text": "lo"}, {"type": "done"}])
    );
    assert_eq!(b["toolCalls"][0]["id"], "call_1");
    assert_eq!(b["toolCalls"][0]["function"]["name"], "click");
    assert_eq!(
        b["toolCalls"][0]["function"]["arguments"],
        "{\"x\":1,\"y\":2}"
    );
    assert_eq!(b["toolCalls"][1]["id"], "c9");
    assert_eq!(
        b["toolCalls"][1]["function"]["arguments"],
        "{\"text\":\"hi\"}"
    );

    let calls_only = f.call(
        "brain.turn",
        json!({
            "messages": [{"role": "user", "content": "x"}], "calls": [{"name": "noop"}]
        }),
    );
    assert_eq!(
        (
            calls_only["text"].as_str(),
            calls_only["toolCalls"][0]["function"]["arguments"].as_str()
        ),
        (Some(""), Some("{}"))
    );
    assert_eq!(calls_only["events"], json!([{"type": "done"}]));

    let failed = f.call("brain.turn", json!({
        "messages": [{"role": "user", "content": "x"}], "fail": "busy", "calls": [{"name": "noop"}]
    }));
    assert_eq!(
        (failed["text"].as_str(), failed["error"].as_str()),
        (Some(""), Some("busy"))
    );
    assert_eq!(failed["toolCalls"], json!([]));
    assert_eq!(
        failed["events"],
        json!([{"type": "error", "message": "busy"}])
    );

    for bad in [
        json!({}),
        json!({"messages": "nope"}),
        json!({"messages": [1]}),
    ] {
        assert_eq!(f.fail("brain.turn", bad)["code"], "bad_request");
    }
    for bad in [
        json!({"messages": [], "calls": "x"}),
        json!({"messages": [], "calls": [{}]}),
        json!({"messages": [], "tools": [{}]}),
    ] {
        assert_eq!(f.fail("brain.turn", bad)["code"], "bad_request");
    }

    let p = f.call(
        "provider.stream",
        json!({"deltas": ["a", "b"], "prompt": "ignored"}),
    );
    assert_eq!(
        p["events"],
        json!([{"type": "delta", "text": "a"}, {"type": "delta", "text": "b"}, {"type": "done"}])
    );
    assert_eq!(
        (p["text"].as_str(), p["done"].as_bool()),
        (Some("ab"), Some(true))
    );
    assert_eq!(p["error"], Value::Null);
    assert_eq!(p["source"], "gd-model-fake-provider-diagnostic");
    let p2 = f.call("provider.stream", json!({"text": "abcdefgh", "chunk": 3}));
    assert_eq!(
        p2["events"],
        json!([
            {"type": "delta", "text": "abc"}, {"type": "delta", "text": "def"},
            {"type": "delta", "text": "gh"}, {"type": "done"}
        ])
    );
    let p3 = f.call("provider.stream", json!({"prompt": "hi"}));
    assert_eq!(
        p3["text"],
        "open \"Safari\"\nwait 500\ndone \"opened Safari (scripted)\"\n"
    );
    let pf = f.call("provider.stream", json!({"fail": "down"}));
    assert_eq!(pf["events"], json!([{"type": "error", "message": "down"}]));
    assert_eq!(
        (pf["done"].as_bool(), pf["error"].as_str()),
        (Some(false), Some("down"))
    );
    for bad in [
        json!({"deltas": "x"}),
        json!({"deltas": [1]}),
        json!({"text": 1}),
        json!({"chunk": 0}),
        json!({"chunk": "7"}),
        json!({"fail": 1}),
        json!({"prompt": 1}),
    ] {
        assert_eq!(f.fail("provider.stream", bad)["code"], "bad_request");
    }
    assert_eq!(f.fail("provider.stream", json!("x"))["code"], "bad_request");
    f.stop();
}
