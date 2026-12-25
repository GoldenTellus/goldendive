use gd_core::{receipt_to_result, receipts_to_results, wire_effect, Receipt};
use gd_protocol::{
    schema, validate_wire_command, Envelope, EventPayload, EventType, SchemaValidator, WireCommand,
    CLIENT_ERRORS,
};
use serde_json::{json, Value};

const CONTRACT: &str = include_str!("../../../protocol/contracts/core_contract.json");

fn contract() -> Value {
    serde_json::from_str(CONTRACT).expect("core contract fixture")
}

fn validator() -> SchemaValidator {
    SchemaValidator::from_json(schema::SCHEMA_JSON).expect("protocol schema validator")
}

#[test]
fn wire_command_fixtures_match_schema_and_validator() {
    let fixture = contract();
    let validator = validator();
    let cases = fixture["wire_commands"].as_array().unwrap();
    assert!(cases.len() >= 5);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let value = &case["json"];
        let schema_valid = case["schema_valid"].as_bool().unwrap();
        let wire_valid = case["validate_wire_command_valid"].as_bool().unwrap();
        let schema_result = validator.validate_ref("#/$defs/WireCommand", value);
        assert_eq!(
            schema_result.is_ok(),
            schema_valid,
            "{name} schema result: {schema_result:?}"
        );
        let command: WireCommand =
            serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{name} decode: {e}"));
        let encoded = serde_json::to_value(&command).unwrap();
        assert_eq!(&encoded, value, "{name} re-encode");
        assert_eq!(
            validate_wire_command(&command).is_ok(),
            wire_valid,
            "{name} wire validator"
        );
    }
}

#[test]
fn receipt_fixtures_roundtrip_through_protocol_command_results() {
    let fixture = contract();
    let validator = validator();
    let cases = fixture["command_results"].as_array().unwrap();
    assert!(cases.len() >= 2);
    let mut receipts = Vec::new();
    let mut cmd_ids = Vec::new();
    let mut expected_values = Vec::new();
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let receipt: Receipt = serde_json::from_value(case["receipt"].clone())
            .unwrap_or_else(|e| panic!("{name} receipt decode: {e}"));
        assert_eq!(wire_effect(&receipt), receipt.effect);
        let cmd_id = case["cmd_id"].as_str().unwrap();
        let result = receipt_to_result(&receipt, cmd_id);
        let value = serde_json::to_value(&result).unwrap();
        assert_eq!(value, case["expected"], "{name} serialized result");
        validator
            .validate_ref("#/$defs/CommandResult", &value)
            .unwrap_or_else(|e| panic!("{name} schema: {e}"));
        if let Some(code) = value["error_code"].as_str() {
            assert!(
                CLIENT_ERRORS.contains(&code),
                "{name}: error_code {code} is not a protocol client error"
            );
        }

        let payload = EventPayload::from_value(
            EventType::ComputerCommandResults,
            json!({"results": [value]}),
        )
        .unwrap_or_else(|e| panic!("{name} payload decode: {e}"));
        let encoded = payload.to_value().unwrap();
        let again =
            EventPayload::from_value(EventType::ComputerCommandResults, encoded.clone()).unwrap();
        assert_eq!(payload, again, "{name} payload roundtrip");
        let envelope = Envelope {
            event_type: EventType::ComputerCommandResults,
            id: Some("e1".into()),
            session: Some("s1".into()),
            ts: Some(1.0),
            data: encoded,
        };
        let envelope_value = serde_json::to_value(&envelope).unwrap();
        validator
            .validate(&envelope_value)
            .unwrap_or_else(|e| panic!("{name} envelope schema: {e}"));

        receipts.push(receipt);
        cmd_ids.push(cmd_id.to_string());
        expected_values.push(case["expected"].clone());
    }

    let batch = receipts_to_results(&receipts, &cmd_ids);
    let batch_values: Vec<Value> = batch
        .iter()
        .map(|result| serde_json::to_value(result).unwrap())
        .collect();
    assert_eq!(batch_values, expected_values);
}
