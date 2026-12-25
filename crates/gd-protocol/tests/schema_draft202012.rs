use std::collections::BTreeSet;

use gd_protocol::{
    schema, CapabilitySet, ClientError, Envelope, EventPayload, EventType, MediaHeader, MediaKind,
    Mode, SchemaValidator, BASE_CAPABILITIES, CLIENT_ERRORS, EVENTS, MACOS_OPTIONAL_CAPABILITIES,
    PROTOCOL_ID, PROTOCOL_VERSION, SESSION_PATH,
};
use serde_json::{json, Value};

const CONTRACT: &str = include_str!("../../../protocol/contracts/schema_contract.json");
const MEDIA: &str = include_str!("../../../protocol/contracts/media_frames.json");

fn contract() -> Value {
    serde_json::from_str(CONTRACT).expect("schema contract fixture")
}

fn media_fixture() -> Value {
    serde_json::from_str(MEDIA).expect("media fixture")
}

fn protocol_validator() -> SchemaValidator {
    SchemaValidator::from_json(schema::SCHEMA_JSON)
        .expect("protocol schema validates as Draft 2020-12 with supported keywords")
}

fn event_type(name: &str) -> EventType {
    *EventType::ALL
        .iter()
        .find(|event| event.as_str() == name)
        .unwrap_or_else(|| panic!("unknown event {name}"))
}

fn string_list(value: &Value) -> Vec<String> {
    value
        .as_array()
        .expect("array")
        .iter()
        .map(|item| item.as_str().expect("string").to_string())
        .collect()
}

#[test]
fn schema_is_supported_draft_202012_and_matches_fixture() {
    let schema: Value = serde_json::from_str(schema::SCHEMA_JSON).unwrap();
    let _validator = protocol_validator();
    let fixture = contract();
    let protocol = &fixture["protocol"];

    assert_eq!(schema["$schema"], protocol["draft"]);
    assert_eq!(schema["$id"], protocol["schema_id"]);
    assert_eq!(schema["x-version"], protocol["version"]);
    assert_eq!(schema["x-endpoint"]["path"], protocol["session_path"]);
    assert_eq!(schema["x-endpoint"]["default_url"], protocol["default_url"]);
    assert_eq!(protocol["session_path"], SESSION_PATH);
    assert_eq!(protocol["schema_id"], "urn:goldendive:protocol:v1");
    assert_eq!(protocol["version"], PROTOCOL_VERSION);
    assert_eq!(protocol["id"], PROTOCOL_ID);
    assert_eq!(schema::schema_sha256(), protocol["schema_sha256"]);

    assert_eq!(
        string_list(&schema["x-modes"]),
        string_list(&fixture["modes"])
    );
    assert_eq!(
        string_list(&schema["x-capabilities"]),
        string_list(&fixture["base_capabilities"])
    );
    assert_eq!(
        string_list(&schema["x-client-errors"]),
        string_list(&fixture["client_errors"])
    );
    assert_eq!(
        string_list(&schema["x-observed-via"]),
        string_list(&fixture["observed_via"])
    );
    assert_eq!(
        BASE_CAPABILITIES.to_vec(),
        string_list(&fixture["base_capabilities"])
    );
    assert_eq!(
        MACOS_OPTIONAL_CAPABILITIES.to_vec(),
        string_list(&fixture["macos_optional_capabilities"])
    );
    assert_eq!(
        CLIENT_ERRORS.to_vec(),
        string_list(&fixture["client_errors"])
    );

    assert_eq!(BASE_CAPABILITIES.len(), 21);
    assert_eq!(MACOS_OPTIONAL_CAPABILITIES.len(), 2);
    assert_eq!(Mode::ALL.len(), 4);
    assert_eq!(CLIENT_ERRORS.len(), 15);
    assert_eq!(
        Mode::ALL.map(Mode::as_str).to_vec(),
        string_list(&fixture["modes"])
    );
    assert_eq!(
        ClientError::ALL.map(ClientError::as_str).to_vec(),
        string_list(&fixture["client_errors"])
    );

    let mut all_caps = BASE_CAPABILITIES.to_vec();
    all_caps.extend(MACOS_OPTIONAL_CAPABILITIES);
    assert_eq!(all_caps.len(), 23);
    assert!(CapabilitySet::new(all_caps.clone()).is_valid());
    assert!(!CapabilitySet::new(["unknown.capability"]).is_valid());
    assert!(!CapabilitySet::new(["ax.controls"]).contains("draw"));
    let mut unique = all_caps;
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), 23, "capabilities must be unique");

    // Modes are enforced by the schema where clients/brain send them.
    assert!(protocol_validator()
        .validate_def(
            "SessionCreate",
            &json!({"mode": "drive", "modes": ["dry-run", "drive"]})
        )
        .is_ok());
    assert!(protocol_validator()
        .validate_def(
            "SessionCreate",
            &json!({"mode": "turbo", "modes": ["dry-run"]})
        )
        .is_err());
    assert!(protocol_validator()
        .validate_def(
            "SessionCreate",
            &json!({"mode": "drive", "modes": ["turbo"]})
        )
        .is_err());
}

#[test]
fn event_metadata_definitions_and_media_metadata_match_fixture() {
    let schema: Value = serde_json::from_str(schema::SCHEMA_JSON).unwrap();
    let fixture = contract();
    let validator = protocol_validator();

    let schema_names = string_list(&schema["$defs"]["Envelope"]["properties"]["type"]["enum"]);
    let fixture_names: Vec<String> = fixture["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|event| event["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(schema_names, fixture_names);
    assert_eq!(fixture_names.len(), 35);
    assert_eq!(EVENTS.to_vec(), fixture_names);
    assert_eq!(
        EventType::ALL.map(EventType::as_str).to_vec(),
        fixture_names
    );
    assert_eq!(
        EventType::ALL
            .iter()
            .map(|e| e.as_str())
            .collect::<BTreeSet<_>>()
            .len(),
        35
    );

    let mut directions = (0, 0);
    for entry in fixture["events"].as_array().unwrap() {
        let name = entry["name"].as_str().unwrap();
        let def = entry["def"].as_str().unwrap();
        let direction = entry["direction"].as_str().unwrap();
        match direction {
            "client-to-brain" => directions.0 += 1,
            "brain-to-client" => directions.1 += 1,
            other => panic!("unexpected direction {other}"),
        }
        let def_schema = &schema["$defs"][def];
        let def_events = string_list(&def_schema["x-events"]);
        assert!(
            def_events.contains(&name.to_string()),
            "{name} not in {def}"
        );
        assert_eq!(def_schema["x-direction"], direction);
    }
    assert_eq!(directions, (19, 16), "19 c2b + 16 b2c events");

    let fixture_defs = fixture["definitions"].as_object().unwrap();
    let schema_defs = schema["$defs"].as_object().unwrap();
    assert_eq!(fixture_defs.len(), schema_defs.len());
    assert_eq!(fixture_defs.len(), 44);
    for (name, def_schema) in schema_defs {
        let entry = fixture_defs
            .get(name)
            .unwrap_or_else(|| panic!("definition {name} missing from contract"));
        let schema_events = def_schema
            .get("x-events")
            .map(string_list)
            .unwrap_or_default();
        assert_eq!(string_list(&entry["events"]), schema_events);
        let schema_examples = def_schema
            .get("examples")
            .cloned()
            .unwrap_or_else(|| Value::Array(Vec::new()));
        assert_eq!(
            entry["examples"], schema_examples,
            "examples drift for {name}"
        );
        assert_eq!(
            entry["direction"],
            def_schema
                .get("x-direction")
                .cloned()
                .unwrap_or(Value::Null),
            "direction drift for {name}"
        );
        for example in schema_examples.as_array().unwrap() {
            validator
                .validate_def(name, example)
                .unwrap_or_else(|e| panic!("{name} example invalid: {e}"));
        }
    }

    // Media metadata is part of the same frozen schema contract.
    let media = &fixture["media"];
    assert_eq!(media["header_struct"], schema["x-media"]["header_struct"]);
    assert_eq!(media["header_bytes"], schema["x-media"]["header_bytes"]);
    assert_eq!(media["header_bytes"], MediaHeader::LEN);
    assert_eq!(media["header_fields"], schema["x-media"]["header_fields"]);
    assert_eq!(media["byte_order"], schema["x-media"]["byte_order"]);
    assert_eq!(media["kinds"], schema["x-media"]["kinds"]);
    assert_eq!(
        media["frame_meta_event"],
        schema["x-media"]["frame_meta_event"]
    );
    assert_eq!(MediaKind::ALL.len(), 4);
    for (index, kind) in MediaKind::ALL.iter().enumerate() {
        let number = index + 1;
        let entry = &schema["x-media"]["kinds"][number.to_string()];
        assert_eq!(kind.as_u8(), number as u8);
        assert_eq!(kind.name(), entry["name"]);
        assert_eq!(kind.direction(), entry["direction"]);
    }
    let display = &media["display_segment"];
    assert_eq!(
        display["header_bytes"],
        gd_protocol::DisplaySegmentHeader::LEN
    );
    assert_eq!(display["packet_min_bytes"], 1);
    assert_eq!(
        display["packet_max_bytes"],
        gd_protocol::DisplaySegmentHeader::MAX_PACKET_BYTES
    );
    assert_eq!(
        display["body_max_bytes"],
        gd_protocol::DisplaySegmentHeader::MAX_BODY_BYTES
    );
    assert_eq!(
        display["meta_max_bytes"],
        gd_protocol::DisplaySegmentHeader::MAX_META_BYTES
    );
    assert_eq!(
        display["sha256_bytes"],
        gd_protocol::DisplaySegmentHeader::SHA_BYTES
    );

    let media_fixture = media_fixture();
    assert_eq!(
        media_fixture["control_frames"]["envelope_fixture"],
        json!({"type": "say", "id": "e1", "session": "s1", "ts": 1.0, "data": {"text": "This is a dry run."}})
    );
    protocol_validator()
        .validate(&media_fixture["control_frames"]["envelope_fixture"])
        .expect("control frame fixture validates against Envelope");
}

#[test]
fn every_schema_example_decodes_validates_and_reencodes() {
    let schema: Value = serde_json::from_str(schema::SCHEMA_JSON).unwrap();
    let fixture = contract();
    let validator = protocol_validator();
    let mut checked_events = 0usize;
    let mut checked_examples = 0usize;

    for entry in fixture["events"].as_array().unwrap() {
        let name = entry["name"].as_str().unwrap();
        let def = entry["def"].as_str().unwrap();
        let event = event_type(name);
        let examples = schema["$defs"][def]["examples"]
            .as_array()
            .unwrap_or_else(|| panic!("{name} ({def}) has no examples"));
        assert!(!examples.is_empty(), "{name} ({def}) has no examples");

        for example in examples {
            validator
                .validate_def(def, example)
                .unwrap_or_else(|e| panic!("{name} raw example invalid: {e}"));
            let envelope = Envelope {
                event_type: event,
                id: Some("e1".into()),
                session: Some("s1".into()),
                ts: Some(1.0),
                data: example.clone(),
            };
            let envelope_value = serde_json::to_value(&envelope).unwrap();
            validator
                .validate(&envelope_value)
                .unwrap_or_else(|e| panic!("{name} envelope invalid: {e}"));

            let payload = EventPayload::from_value(event, example.clone())
                .unwrap_or_else(|e| panic!("{name} decode: {e}"));
            let reencoded = payload.to_value().unwrap();
            let again = EventPayload::from_value(event, reencoded.clone())
                .unwrap_or_else(|e| panic!("{name} redecode: {e}"));
            assert_eq!(payload, again, "{name} roundtrip");
            validator
                .validate_def(def, &reencoded)
                .unwrap_or_else(|e| panic!("{name} reencoded invalid: {e}"));
            validator
                .validate(&json!({
                    "type": name,
                    "id": "e2",
                    "session": "s2",
                    "ts": 2.0,
                    "data": reencoded,
                }))
                .unwrap_or_else(|e| panic!("{name} reencoded envelope invalid: {e}"));
            checked_examples += 1;
        }
        checked_events += 1;
    }
    assert_eq!(checked_events, 35);
    assert!(
        checked_examples >= 60,
        "checked only {checked_examples} examples"
    );
}

#[test]
fn edge_cases_cover_conditionals_combinations_and_limits() {
    let validator = protocol_validator();
    let fixture = contract();
    let cases = fixture["edge_cases"].as_array().unwrap();
    assert!(cases.len() >= 60);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let schema_ref = case["schema"].as_str().unwrap();
        let value = &case["value"];
        let valid = case["valid"].as_bool().unwrap();
        let result = if schema_ref == "#" {
            validator.validate(value)
        } else {
            validator.validate_ref(schema_ref, value)
        };
        match (valid, result) {
            (true, Ok(())) => {}
            (true, Err(e)) => panic!("{name} expected valid, got: {e}"),
            (false, Ok(())) => panic!("{name} expected invalid, but passed"),
            (false, Err(_)) => {}
        }
    }
}

#[test]
fn generated_edge_fixtures_fail_for_all_35_events() {
    let schema: Value = serde_json::from_str(schema::SCHEMA_JSON).unwrap();
    let fixture = contract();
    let validator = protocol_validator();
    let mut total_mutations = 0usize;
    let mut constraint_mutations = 0usize;

    for entry in fixture["events"].as_array().unwrap() {
        let name = entry["name"].as_str().unwrap();
        let def = entry["def"].as_str().unwrap();
        let def_schema = &schema["$defs"][def];
        let example = &def_schema["examples"][0];
        let mut cases: Vec<(String, Value)> = Vec::new();

        if let Some(required) = def_schema["required"].as_array() {
            if let Some(key) = required.first().and_then(Value::as_str) {
                let mut mutated = example.clone();
                if let Some(object) = mutated.as_object_mut() {
                    object.remove(key);
                    cases.push((format!("missing.{key}"), mutated));
                }
            }
        }

        assert_eq!(
            def_schema["additionalProperties"],
            Value::Bool(false),
            "{def} must be a closed object"
        );
        let mut unknown = example.clone();
        if let Some(object) = unknown.as_object_mut() {
            object.insert("__contract_unknown__".into(), json!(true));
            cases.push(("unknown_field".into(), unknown));
        }

        if let Some(wrong) = wrong_type_value(&def_schema["type"]) {
            cases.push(("wrong_type".into(), wrong));
        }

        let mut walked = Vec::new();
        collect_mutations(
            &schema,
            def_schema,
            example,
            example,
            &mut Vec::new(),
            &mut walked,
            0,
        );
        let mut seen = BTreeSet::new();
        for (label, mutated) in walked {
            if mutated != *example && seen.insert(mutated.to_string()) {
                if !label.starts_with("type:") {
                    constraint_mutations += 1;
                }
                cases.push((format!("mutation:{label}"), mutated));
            }
        }
        assert!(
            cases.len() >= 2,
            "{name}: generated too few edge cases ({})",
            cases.len()
        );
        for (label, mutated) in &cases {
            assert!(
                validator.validate_def(def, mutated).is_err(),
                "{name} {label} unexpectedly validated"
            );
        }
        total_mutations += cases.len();
    }
    assert!(
        total_mutations >= 200,
        "only {total_mutations} generated mutations"
    );
    assert!(
        constraint_mutations >= 80,
        "only {constraint_mutations} constraint mutations"
    );
}

fn wrong_type_value(type_schema: &Value) -> Option<Value> {
    let allowed: Vec<&str> = match type_schema {
        Value::String(name) => vec![name.as_str()],
        Value::Array(names) => names.iter().filter_map(Value::as_str).collect(),
        _ => return None,
    };
    let candidates = [
        ("array", json!([])),
        ("object", json!({})),
        ("string", json!("wrong-type")),
        ("number", json!(1)),
        ("boolean", json!(true)),
        ("null", Value::Null),
    ];
    candidates
        .into_iter()
        .find(|(name, _)| !allowed.contains(name))
        .map(|(_, value)| value)
}

#[derive(Clone, Debug)]
enum PathSegment {
    Key(String),
    Index(usize),
}

fn set_at_path(root: &mut Value, path: &[PathSegment], replacement: Value) {
    apply_at_path(root, path, &mut |slot| *slot = replacement.clone());
}

fn apply_at_path(root: &mut Value, path: &[PathSegment], apply: &mut dyn FnMut(&mut Value)) {
    let Some((first, rest)) = path.split_first() else {
        apply(root);
        return;
    };
    match first {
        PathSegment::Key(key) => {
            if let Some(child) = root.get_mut(key) {
                apply_at_path(child, rest, apply);
            }
        }
        PathSegment::Index(index) => {
            if let Some(child) = root.get_mut(*index) {
                apply_at_path(child, rest, apply);
            }
        }
    }
}

fn resolve_ref<'a>(root: &'a Value, reference: &str) -> Option<&'a Value> {
    let pointer = reference.strip_prefix("#/")?;
    let mut current = root;
    for token in pointer.split('/') {
        let token = token.replace("~1", "/").replace("~0", "~");
        current = match current {
            Value::Object(map) => map.get(&token)?,
            Value::Array(items) => items.get(token.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(current)
}

fn display_path(path: &[PathSegment]) -> String {
    let mut out = String::from("$");
    for segment in path {
        match segment {
            PathSegment::Key(key) => {
                out.push('.');
                out.push_str(key);
            }
            PathSegment::Index(index) => out.push_str(&format!("[{index}]")),
        }
    }
    out
}

fn replace_at(root_example: &Value, path: &[PathSegment], value: Value) -> Value {
    let mut out = root_example.clone();
    set_at_path(&mut out, path, value);
    out
}

fn remove_at(root_example: &Value, path: &[PathSegment], key: &str) -> Value {
    let mut out = root_example.clone();
    apply_at_path(&mut out, path, &mut |slot| {
        if let Some(object) = slot.as_object_mut() {
            object.remove(key);
        }
    });
    out
}

#[allow(clippy::too_many_arguments)]
fn collect_mutations(
    root_schema: &Value,
    schema: &Value,
    root_example: &Value,
    instance: &Value,
    path: &mut Vec<PathSegment>,
    out: &mut Vec<(String, Value)>,
    depth: usize,
) {
    if depth > 64 {
        return;
    }
    let Some(map) = schema.as_object() else {
        return;
    };
    if let Some(reference) = map.get("$ref").and_then(Value::as_str) {
        if let Some(target) = resolve_ref(root_schema, reference) {
            collect_mutations(
                root_schema,
                target,
                root_example,
                instance,
                path,
                out,
                depth + 1,
            );
        }
    }

    if let Some(type_schema) = map.get("type") {
        if let Some(wrong) = wrong_type_value(type_schema) {
            out.push((
                format!("type:{}", display_path(path)),
                replace_at(root_example, path, wrong),
            ));
        }
    }
    if let Some(options) = map.get("enum").and_then(Value::as_array) {
        for candidate in [
            json!("__invalid_enum__"),
            json!(-999_999),
            json!(false),
            Value::Null,
        ] {
            if !options.contains(&candidate) {
                out.push((
                    format!("enum:{}", display_path(path)),
                    replace_at(root_example, path, candidate),
                ));
                break;
            }
        }
    }
    if let Some(expected) = map.get("const") {
        for candidate in [
            json!("__invalid_const__"),
            json!(false),
            json!(true),
            Value::Null,
            json!(0),
        ] {
            if candidate != *expected {
                out.push((
                    format!("const:{}", display_path(path)),
                    replace_at(root_example, path, candidate),
                ));
                break;
            }
        }
    }
    if instance.is_number() {
        for (keyword, bound) in [
            ("minimum", map.get("minimum").and_then(Value::as_f64)),
            ("maximum", map.get("maximum").and_then(Value::as_f64)),
            (
                "exclusiveMinimum",
                map.get("exclusiveMinimum").and_then(Value::as_f64),
            ),
            (
                "exclusiveMaximum",
                map.get("exclusiveMaximum").and_then(Value::as_f64),
            ),
        ] {
            let Some(bound) = bound else { continue };
            let violation = match keyword {
                "minimum" => bound - 1.0,
                "maximum" => bound + 1.0,
                "exclusiveMinimum" | "exclusiveMaximum" => bound,
                _ => continue,
            };
            let integer_schema = map.get("type").is_some_and(|types| match types {
                Value::String(name) => name == "integer",
                Value::Array(names) => names.iter().any(|name| name == "integer"),
                _ => false,
            });
            let replacement = if integer_schema && violation.fract() == 0.0 {
                json!(violation as i64)
            } else {
                json!(violation)
            };
            out.push((
                format!("{keyword}:{}", display_path(path)),
                replace_at(root_example, path, replacement),
            ));
        }
    }
    if let Some(text) = instance.as_str() {
        if let Some(min) = map.get("minLength").and_then(Value::as_u64) {
            if min > 0 {
                out.push((
                    format!("minLength:{}", display_path(path)),
                    replace_at(root_example, path, json!("")),
                ));
            }
        }
        if let Some(max) = map.get("maxLength").and_then(Value::as_u64) {
            if max <= 8192 {
                out.push((
                    format!("maxLength:{}", display_path(path)),
                    replace_at(root_example, path, json!("a".repeat(max as usize + 1))),
                ));
            }
        }
        if map.get("pattern").is_some() {
            if let Some(candidate) = ["!", " ", "__invalid__", ""]
                .into_iter()
                .find(|candidate| *candidate != text)
            {
                out.push((
                    format!("pattern:{}", display_path(path)),
                    replace_at(root_example, path, json!(candidate)),
                ));
            }
        }
    }
    if let Some(items) = instance.as_array() {
        if let Some(min) = map.get("minItems").and_then(Value::as_u64) {
            if min > 0 {
                out.push((
                    format!("minItems:{}", display_path(path)),
                    replace_at(root_example, path, json!([])),
                ));
            }
        }
        if let Some(max) = map.get("maxItems").and_then(Value::as_u64) {
            if max <= 512 {
                out.push((
                    format!("maxItems:{}", display_path(path)),
                    replace_at(
                        root_example,
                        path,
                        Value::Array(vec![Value::Null; max as usize + 1]),
                    ),
                ));
            }
        }
        if let Some(prefix) = map.get("prefixItems").and_then(Value::as_array) {
            for (index, (subschema, item)) in prefix.iter().zip(items).enumerate() {
                path.push(PathSegment::Index(index));
                collect_mutations(
                    root_schema,
                    subschema,
                    root_example,
                    item,
                    path,
                    out,
                    depth + 1,
                );
                path.pop();
            }
        }
        if let Some(item_schema) = map.get("items") {
            for (index, item) in items.iter().enumerate().take(8) {
                path.push(PathSegment::Index(index));
                collect_mutations(
                    root_schema,
                    item_schema,
                    root_example,
                    item,
                    path,
                    out,
                    depth + 1,
                );
                path.pop();
            }
        }
    }
    if let Some(object) = instance.as_object() {
        if let Some(required) = map.get("required").and_then(Value::as_array) {
            for key in required.iter().filter_map(Value::as_str) {
                if object.contains_key(key) {
                    out.push((
                        format!("required.{key}:{}", display_path(path)),
                        remove_at(root_example, path, key),
                    ));
                }
            }
        }
        if let Some(properties) = map.get("properties").and_then(Value::as_object) {
            for (key, subschema) in properties {
                if let Some(child) = object.get(key) {
                    path.push(PathSegment::Key(key.clone()));
                    collect_mutations(
                        root_schema,
                        subschema,
                        root_example,
                        child,
                        path,
                        out,
                        depth + 1,
                    );
                    path.pop();
                }
            }
        }
    }
}
