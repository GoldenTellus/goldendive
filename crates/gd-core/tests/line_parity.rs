//! Parity fixture recorded from StarDive@4ac750f3 Python (`commands.parse_line`
//! and `draw.parse`). Compares verb/args/canonical line and rejected/none rules.

use gd_core::{parse_line, ElementTable, ParsedLine};
use serde_json::Value;

const FIXTURE: &str = include_str!("fixtures/line_parity.json");

fn table_from(doc: &Value, name: &str) -> ElementTable {
    let t = &doc["tables"][name];
    let mut table = ElementTable::new();
    if let Some(id) = t["table"].as_str() {
        table.set_table_id(Some(id.to_string()));
    }
    for (key, value) in t["items"].as_object().expect("table items") {
        let id: u32 = key.parse().expect("numeric element id");
        table.insert_value(id, value.clone());
    }
    table
}

#[test]
fn matches_upstream_stardive_lines() {
    let doc: Value = serde_json::from_str(FIXTURE).expect("fixture json");
    assert_eq!(doc["_provenance"]["source"], "StarDive@4ac750f3");
    let tables: Vec<(String, ElementTable)> = doc["tables"]
        .as_object()
        .expect("tables")
        .keys()
        .map(|name| (name.clone(), table_from(&doc, name)))
        .collect();
    let cases = doc["cases"].as_array().expect("cases");
    assert!(cases.len() >= 80);
    let mut failures = Vec::new();
    for case in cases {
        let line = case["line"].as_str().expect("line");
        let width = case
            .get("width")
            .and_then(Value::as_u64)
            .map(|v| u32::try_from(v).unwrap());
        let height = case
            .get("height")
            .and_then(Value::as_u64)
            .map(|v| u32::try_from(v).unwrap());
        let index = case.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
        let elements = case
            .get("table")
            .and_then(Value::as_str)
            .map(|name| &tables.iter().find(|(n, _)| n == name).expect("table").1);
        let parsed = parse_line(line, width, height, index, elements);
        let expected = &case["expected"];
        match (expected["kind"].as_str(), parsed) {
            (Some("none"), None) => {}
            (Some("rejected"), Some(ParsedLine::Rejected(r))) => {
                if r.raw != expected["raw"] || r.reason != expected["reason"] || r.index != index {
                    failures.push(format!("{line}: rejected {r:?} != {expected}"));
                }
            }
            (Some("command"), Some(ParsedLine::Command(c))) => {
                if c.verb != expected["verb"]
                    || c.args != expected["args"]
                    || c.line != expected["line"]
                    || c.index != index
                {
                    failures.push(format!("{line}: {c:?} != {expected}"));
                }
            }
            (_, other) => failures.push(format!("{line}: kind mismatch {other:?} vs {expected}")),
        }
    }
    assert!(
        failures.is_empty(),
        "{} parity failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
