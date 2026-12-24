//! Expected vs upstream strictness ranks for the parity fixture.

use serde_json::Value;

pub fn verdict_rank(value: &Value) -> Option<u8> {
    match value.as_str() {
        Some("allow") => Some(0),
        Some("confirm") => Some(1),
        Some("deny") => Some(2),
        _ => None,
    }
}

fn action_rank(action: Option<&str>) -> Option<u8> {
    match action {
        None | Some("allow") => Some(0),
        Some("confirm") => Some(1),
        Some("deny") => Some(2),
        _ => None,
    }
}

pub fn expected_rank(case: &Value) -> Option<u8> {
    match case["api"].as_str()? {
        "hard_deny" => case["expected"]["value"]
            .as_bool()
            .map(|b| if b { 2 } else { 0 }),
        "must_confirm" => case["expected"]["value"]
            .as_bool()
            .map(|b| if b { 1 } else { 0 }),
        "typed_line_verdict" | "ordered_verdict" | "evaluate" => {
            let verdict = case["expected"].get("verdict")?;
            if verdict.is_null() {
                Some(0)
            } else {
                verdict_rank(verdict)
            }
        }
        _ => None,
    }
}

pub fn upstream_rank(case: &Value) -> Option<u8> {
    let result = &case["upstream"]["result"];
    match case["api"].as_str()? {
        "hard_deny" => {
            if result.is_null() {
                Some(0)
            } else if let Some(deny) = result.as_bool() {
                Some(if deny { 2 } else { 0 })
            } else {
                result
                    .as_str()
                    .map(|action| if action == "deny" { 2 } else { 0 })
            }
        }
        "must_confirm" => {
            if result.is_null() {
                Some(0)
            } else if let Some(confirm) = result.as_bool() {
                Some(if confirm { 1 } else { 0 })
            } else {
                action_rank(result["action"].as_str())
            }
        }
        "typed_line_verdict" | "ordered_verdict" => {
            if result.is_null() {
                Some(0)
            } else {
                action_rank(result["action"].as_str())
            }
        }
        "evaluate" => {
            if case["expected"]["layer"].as_str() == Some("floor") {
                result
                    .as_str()
                    .map(|reason| if reason.is_empty() { 0 } else { 1 })
            } else {
                None
            }
        }
        _ => None,
    }
}
