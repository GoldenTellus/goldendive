use gd_platform::{parse_reply_line, HelperRequest};
use serde_json::{json, Value};

const CONTRACT: &str = include_str!("../../../protocol/contracts/helper_contract.json");

fn contract() -> Value {
    serde_json::from_str(CONTRACT).expect("helper contract fixture")
}

#[test]
fn helper_request_encoding_matches_shared_fixture() {
    let fixture = contract();
    let cases = fixture["requests"].as_array().unwrap();
    assert!(cases.len() >= 3);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let mut request =
            HelperRequest::new(case["id"].as_u64().unwrap(), case["op"].as_str().unwrap());
        for (key, value) in case["args"].as_object().unwrap() {
            request = request.with_arg(key.clone(), value.clone());
        }
        if let Some(auth) = case.get("auth").and_then(Value::as_str) {
            request = request.with_arg("auth", json!(auth));
        }
        let actual: Value = serde_json::from_str(&request.to_line()).unwrap();
        let expected: Value = serde_json::from_str(case["line"].as_str().unwrap()).unwrap();
        assert_eq!(actual, expected, "{name}");
    }

    // Reserved envelope keys win over caller args.
    let reserved = HelperRequest::new(1, "health")
        .with_arg("id", json!(99))
        .with_arg("op", json!("evil"));
    let value: Value = serde_json::from_str(&reserved.to_line()).unwrap();
    assert_eq!(value["id"], 1);
    assert_eq!(value["op"], "health");
}

#[test]
fn helper_reply_parsing_matches_shared_fixture() {
    let fixture = contract();
    let replies = fixture["replies"].as_array().unwrap();
    assert!(replies.len() >= 4);
    for case in replies {
        let name = case["name"].as_str().unwrap();
        let reply = parse_reply_line(case["line"].as_str().unwrap())
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(reply.id, case["id"].as_u64().unwrap(), "{name}");
        assert_eq!(reply.ok, case["ok"].as_bool().unwrap(), "{name}");
        assert_eq!(reply.code.as_deref(), case["code"].as_str(), "{name}");
        assert_eq!(reply.error.as_deref(), case["error"].as_str(), "{name}");
        let expected_payload = case["payload"].as_object().unwrap();
        assert_eq!(reply.payload.len(), expected_payload.len(), "{name}");
        for (key, value) in expected_payload {
            assert_eq!(&reply.payload[key], value, "{name}.{key}");
        }
        assert!(!reply.payload.contains_key("id"), "{name}");
        assert!(!reply.payload.contains_key("ok"), "{name}");
        assert!(!reply.payload.contains_key("code"), "{name}");
        assert!(!reply.payload.contains_key("error"), "{name}");
    }

    let reserved = fixture["transport"]["reserved_keys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap().to_string())
        .collect::<Vec<_>>();
    assert_eq!(reserved, ["id", "ok", "code", "error"]);

    let codes: Vec<&str> = fixture["helper_error_codes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap())
        .collect();
    for code in ["auth_failed", "invalid_args", "needs_focus", "permission"] {
        assert!(codes.contains(&code), "fixture missing helper code {code}");
    }
    let shared = fixture["shared_error_codes"].as_object().unwrap();
    assert!(shared.contains_key("invalid_args"));
    assert!(shared.contains_key("auth_failed"));
}

#[test]
fn malformed_replies_remain_protocol_errors() {
    assert_eq!(parse_reply_line("not json").unwrap_err().code(), "protocol");
    assert_eq!(
        parse_reply_line(r#"{"ok":true}"#).unwrap_err().code(),
        "protocol"
    );
    assert_eq!(
        parse_reply_line(r#"{"id":1}"#).unwrap_err().code(),
        "protocol"
    );
}
