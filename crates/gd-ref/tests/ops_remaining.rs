mod support;

use serde_json::json;
use support::Fake;

#[test]
fn safety_rules_summarizes_gd_safety_truthfully() {
    let mut f = Fake::start();
    let r = f.call("safety.rules", json!({}));
    assert_eq!(r["source"], "gd-safety-initial-diagnostic");
    assert_eq!(r["upstream_oracle"], false);
    assert_eq!(r["risk_threshold"], 0.6);
    assert_eq!(
        r["layers"]["order"],
        json!([
            "readonly",
            "hard_deny",
            "typed_line",
            "must_confirm",
            "fast_path",
            "risk_decider",
            "floor"
        ])
    );
    assert_eq!(
        r["rule_counts"]["risky_words"],
        gd_safety::rules::RISKY_WORDS.len()
    );
    assert_eq!(
        r["rule_counts"]["safe_words"],
        gd_safety::rules::SAFE_WORDS.len()
    );
    assert_eq!(r["rule_counts"]["readonly_verbs"], 12);
    assert_eq!(r["error_codes"], json!(["blocked_readonly"]));
    assert!(r["protocol_error_codes"]
        .as_array()
        .unwrap()
        .contains(&json!("bad_request")));
    for verb in r["rule_categories"]["readonly_verbs"].as_array().unwrap() {
        assert!(gd_safety::readonly_allows(verb.as_str().unwrap()));
    }
    assert_eq!(f.fail("safety.rules", json!("bad"))["code"], "bad_request");
    f.stop();
}

#[test]
fn exec_reads_are_deterministic_and_reset_clears_state() {
    let mut f = Fake::start();
    let o = f.call(
        "exec.observe",
        json!({"id": 91, "op": "observe", "app": "Calculator"}),
    );
    assert_eq!(o["id"], 91);
    assert_eq!(o["capture_id"], "c1");
    assert!(o["text"]
        .as_str()
        .unwrap()
        .contains("17 button Description: 5"));
    assert!(o.get("frame").is_none());
    assert_eq!(
        f.call("exec.observe", json!({"app": "Calculator"}))["capture_id"],
        "c2"
    );

    let fr = f.call(
        "exec.frame",
        json!({"id": 92, "op": "frame", "app": "Calculator"}),
    );
    assert_eq!(
        (fr["id"].as_u64(), fr["ok"].as_bool()),
        (Some(92), Some(true))
    );
    assert_eq!(
        (fr["width"].as_u64(), fr["height"].as_u64()),
        (Some(1), Some(1))
    );
    assert_eq!(
        (fr["scale"].as_u64(), fr["window"].as_u64()),
        (Some(2), Some(42))
    );
    assert_eq!(
        (fr["seq"].as_u64(), fr["hash"].as_str()),
        (Some(1), Some("abc123-1"))
    );
    assert!(!fr["png"].as_str().unwrap().is_empty());

    let shot = f.call(
        "exec.observe",
        json!({"app": "Calculator", "screenshot": true}),
    );
    assert_eq!(shot["capture_id"], "c3");
    assert_eq!(
        (
            shot["frame"]["seq"].as_u64(),
            shot["frame"]["hash"].as_str()
        ),
        (Some(2), Some("abc123-2"))
    );
    let h = f.call("exec.hash", json!({"app": "Calculator"}));
    assert_eq!(
        (h["hash"].as_str(), h["seq"].as_u64()),
        (Some("abc123-2"), Some(2))
    );
    let h2 = f.call("exec.hash", json!({"app": "Notes"}));
    assert_eq!(
        (h2["hash"].as_str(), h2["seq"].as_u64()),
        (Some("abc123"), Some(0))
    );

    let r = f.call("exec.reset", json!({"app": "Calculator"}));
    assert_eq!(
        (r["scope"].as_str(), r["cleared"].as_u64()),
        (Some("app"), Some(1))
    );
    let fr2 = f.call("exec.frame", json!({"app": "Calculator"}));
    assert_eq!(
        (fr2["seq"].as_u64(), fr2["hash"].as_str()),
        (Some(1), Some("abc123-1"))
    );
    assert_eq!(
        f.call("exec.observe", json!({"app": "Calculator"}))["capture_id"],
        "c1"
    );
    f.call("exec.frame", json!({"app": "Notes"}));
    let all = f.call("exec.reset", json!({}));
    assert_eq!(
        (all["scope"].as_str(), all["cleared"].as_u64()),
        (Some("all"), Some(2))
    );
    assert_eq!(
        f.call("exec.hash", json!({"app": "Calculator"}))["hash"],
        "abc123"
    );
    f.stop();
}
