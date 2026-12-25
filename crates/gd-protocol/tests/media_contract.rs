use gd_protocol::{
    schema, DisplaySegmentAssembler, DisplaySegmentBody, DisplaySegmentHeader, MediaHeader,
    MediaKind, SchemaValidator, SegmentError,
};
use serde_json::Value;

const MEDIA: &str = include_str!("../../../protocol/contracts/media_frames.json");

fn fixture() -> Value {
    serde_json::from_str(MEDIA).expect("media fixture")
}

fn hex_bytes(text: &str) -> Vec<u8> {
    assert!(text.len() % 2 == 0, "odd hex length");
    (0..text.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&text[index..index + 2], 16).expect("hex byte"))
        .collect()
}

fn segment_error_by_name(name: &str) -> Option<SegmentError> {
    Some(match name {
        "ShortFrame" => SegmentError::ShortFrame,
        "InvalidKind" => SegmentError::InvalidKind,
        "InvalidPacketLength" => SegmentError::InvalidPacketLength,
        "LengthMismatch" => SegmentError::LengthMismatch,
        "InvalidPriority" => SegmentError::InvalidPriority,
        "BodyTooLarge" => SegmentError::BodyTooLarge,
        "Overlap" => SegmentError::Overlap,
        "TooManyFragments" => SegmentError::TooManyFragments,
        "SequenceMismatch" => SegmentError::SequenceMismatch,
        "FragmentMismatch" => SegmentError::FragmentMismatch,
        "MissingFragmentStart" => SegmentError::MissingFragmentStart,
        "Gap" => SegmentError::Gap,
        "IncompleteBody" => SegmentError::IncompleteBody,
        "ShortBody" => SegmentError::ShortBody,
        "MetaTooLarge" => SegmentError::MetaTooLarge,
        "HashMismatch" => SegmentError::HashMismatch,
        "InvalidMetaJson" => SegmentError::InvalidMetaJson,
        "EmptyMaskedJpeg" => SegmentError::EmptyMaskedJpeg,
        _ => return None,
    })
}

fn media_header_from(value: &Value) -> MediaHeader {
    MediaHeader {
        kind: value["kind"].as_u64().unwrap() as u8,
        ts_ns: value["ts"].as_f64().unwrap(),
        seq: value["seq"].as_u64().unwrap() as u32,
    }
}

fn fragment_frame(media: &MediaHeader, fragment: &Value) -> Vec<u8> {
    let seq = fragment
        .get("seq")
        .and_then(Value::as_u64)
        .map(|seq| seq as u32)
        .unwrap_or(media.seq);
    let payload = hex_bytes(fragment["payload_hex"].as_str().unwrap());
    let segment = DisplaySegmentHeader {
        display: fragment["display"].as_u64().unwrap() as u32,
        offset: fragment["offset"].as_u64().unwrap() as u32,
        length: fragment["length"].as_u64().unwrap() as u32,
        priority: fragment["priority"].as_u64().unwrap() as u8,
        source_seq: fragment["source_seq"].as_u64().unwrap() as u32,
    };
    let mut frame = Vec::new();
    frame.extend_from_slice(&MediaHeader { seq, ..*media }.encode());
    frame.extend_from_slice(&segment.encode());
    frame.extend_from_slice(&payload);
    frame
}

#[test]
fn media_headers_match_documented_struct_and_kinds() {
    let media = fixture();
    let header = &media["header"];
    assert_eq!(header["struct"], ">BdI");
    assert_eq!(header["bytes"], MediaHeader::LEN);
    assert_eq!(header["bytes"], 13);

    for case in media["header_frames"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let header_bytes = hex_bytes(case["header_hex"].as_str().unwrap());
        let payload = hex_bytes(case["payload_hex"].as_str().unwrap());
        assert_eq!(header_bytes.len(), MediaHeader::LEN, "{name}");
        let mut full = header_bytes.clone();
        full.extend_from_slice(&payload);
        let parsed = MediaHeader::parse(&full).unwrap_or_else(|| panic!("{name} parse"));
        assert_eq!(parsed.kind as u64, case["kind"].as_u64().unwrap(), "{name}");
        assert_eq!(parsed.ts_ns, case["ts"].as_f64().unwrap(), "{name}");
        assert_eq!(parsed.seq as u64, case["seq"].as_u64().unwrap(), "{name}");
        assert_eq!(
            parsed.encode().as_slice(),
            header_bytes.as_slice(),
            "{name}"
        );
        let kind = MediaKind::from_u8(parsed.kind).unwrap();
        assert_eq!(kind.name(), case["kind_name"].as_str().unwrap());
        assert_eq!(kind.direction(), case["direction"].as_str().unwrap());
        let kind_entry = &header["kinds"][parsed.kind.to_string()];
        assert_eq!(kind.name(), kind_entry["name"]);
        assert_eq!(kind.direction(), kind_entry["direction"]);
    }

    for case in media["header_invalid"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        match case["expected_error"].as_str().unwrap() {
            "short" => {
                let bytes = hex_bytes(case["hex"].as_str().unwrap());
                assert!(bytes.len() < MediaHeader::LEN);
                assert!(MediaHeader::parse(&bytes).is_none(), "{name}");
            }
            "unknown_kind" => {
                let kind = case["kind"].as_u64().unwrap() as u8;
                assert!(MediaKind::from_u8(kind).is_none(), "{name}");
            }
            other => panic!("unknown header error {other}"),
        }
    }
}

#[test]
fn kind4_valid_fixtures_reassemble_and_validate_frame_meta() {
    let media = fixture();
    let limits = &media["kind4"]["limits"];
    assert_eq!(limits["header_struct"], ">IIIBI");
    assert_eq!(limits["header_bytes"], DisplaySegmentHeader::LEN);
    assert_eq!(limits["sha256_bytes"], DisplaySegmentHeader::SHA_BYTES);
    assert_eq!(
        limits["packet_max_bytes"],
        DisplaySegmentHeader::MAX_PACKET_BYTES
    );
    assert_eq!(
        limits["body_max_bytes"],
        DisplaySegmentHeader::MAX_BODY_BYTES
    );
    assert_eq!(
        limits["meta_max_bytes"],
        DisplaySegmentHeader::MAX_META_BYTES
    );
    let validator =
        SchemaValidator::from_json(schema::SCHEMA_JSON).expect("protocol schema validator");

    for case in media["kind4"]["valid"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let media_header = media_header_from(&case["media"]);
        let mut assembler = DisplaySegmentAssembler::new();
        for fragment in case["fragments"].as_array().unwrap() {
            assembler
                .push_frame(&fragment_frame(&media_header, fragment))
                .unwrap_or_else(|e| panic!("{name} push: {e}"));
        }
        let body = assembler
            .finish()
            .unwrap_or_else(|e| panic!("{name} finish: {e}"));
        let expected = &case["expected"];
        assert_eq!(body.meta, expected["meta"], "{name} meta");
        assert_eq!(
            body.masked_jpeg,
            hex_bytes(expected["masked_jpeg_hex"].as_str().unwrap()),
            "{name} jpeg"
        );
        assert_eq!(
            body.meta_json,
            hex_bytes(expected["meta_json_hex"].as_str().unwrap()),
            "{name} meta_json"
        );
        assert_eq!(
            body.sha256.to_vec(),
            hex_bytes(expected["sha256"].as_str().unwrap()),
            "{name} sha256"
        );
        let encoded = DisplaySegmentBody::encode(&body.meta, &body.masked_jpeg).unwrap();
        assert_eq!(
            encoded,
            hex_bytes(expected["assembled_hex"].as_str().unwrap()),
            "{name} canonical encode"
        );
        validator
            .validate_def("FrameMeta", &body.meta)
            .unwrap_or_else(|e| panic!("{name} FrameMeta: {e}"));
    }
}

#[test]
fn kind4_invalid_fixtures_report_documented_errors() {
    let media = fixture();
    for case in media["kind4"]["invalid"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let expected_name = case["expected_error"].as_str().unwrap();
        let expected = segment_error_by_name(expected_name)
            .unwrap_or_else(|| panic!("{name}: unknown expected error {expected_name}"));
        let mut actual = None;
        if let Some(raw) = case.get("raw_frame_hex") {
            let mut assembler = DisplaySegmentAssembler::new();
            if let Err(error) = assembler.push_frame(&hex_bytes(raw.as_str().unwrap())) {
                actual = Some(error);
            } else if let Err(error) = assembler.finish() {
                actual = Some(error);
            }
        } else {
            let media_header = media_header_from(&case["media"]);
            let mut assembler = DisplaySegmentAssembler::new();
            for fragment in case["fragments"].as_array().unwrap() {
                if let Err(error) = assembler.push_frame(&fragment_frame(&media_header, fragment)) {
                    actual = Some(error);
                    break;
                }
            }
            if actual.is_none() {
                if let Err(error) = assembler.finish() {
                    actual = Some(error);
                }
            }
        }
        assert_eq!(actual, Some(expected), "{name}");
        assert!(!expected.to_string().is_empty());
    }
}

#[test]
fn kind4_size_boundaries_are_enforced() {
    let max_packet = DisplaySegmentHeader::MAX_PACKET_BYTES;
    let max_body = DisplaySegmentHeader::MAX_BODY_BYTES;
    let meta = serde_json::json!({"seq": 1, "width": 64, "height": 32});
    let jpeg = vec![0x5au8; max_packet + 64];
    let body = DisplaySegmentBody::encode(&meta, &jpeg).unwrap();
    assert!(body.len() > max_packet);
    let media = MediaHeader {
        kind: 4,
        ts_ns: 1.0,
        seq: 1,
    };
    let mut assembler = DisplaySegmentAssembler::new();
    let first = DisplaySegmentHeader {
        display: 0,
        offset: 0,
        length: max_packet as u32,
        priority: 2,
        source_seq: 1,
    };
    assembler
        .push(media, first, &body[..max_packet])
        .expect("max-sized packet fits");
    let rest_len = body.len() - max_packet;
    let second = DisplaySegmentHeader {
        display: 0,
        offset: max_packet as u32,
        length: rest_len as u32,
        priority: 2,
        source_seq: 1,
    };
    assembler
        .push(media, second, &body[max_packet..])
        .expect("remainder fits");
    let decoded = assembler.finish().unwrap();
    assert_eq!(decoded.masked_jpeg, jpeg);

    assert!(!DisplaySegmentHeader {
        length: (max_packet + 1) as u32,
        ..first
    }
    .validate());

    let mut beyond = DisplaySegmentAssembler::new();
    let overflow = DisplaySegmentHeader {
        offset: max_body as u32,
        length: 1,
        ..first
    };
    assert_eq!(
        beyond.push(media, overflow, &[0u8]).unwrap_err(),
        SegmentError::BodyTooLarge
    );
    let last = DisplaySegmentHeader {
        offset: (max_body - 1) as u32,
        length: 1,
        ..first
    };
    beyond
        .push(media, last, &[0u8])
        .expect("last legal body byte");
    assert_eq!(
        DisplaySegmentAssembler::new().finish().unwrap_err(),
        SegmentError::IncompleteBody
    );
    assert_eq!(
        DisplaySegmentBody::decode(&vec![0u8; max_body + 1]).unwrap_err(),
        SegmentError::BodyTooLarge
    );
    assert_eq!(
        DisplaySegmentBody::encode(&meta, &vec![0u8; max_body]).unwrap_err(),
        SegmentError::BodyTooLarge
    );
    // Header validation is the pre-check used by callers.
    assert!(!DisplaySegmentHeader {
        offset: max_body as u32,
        length: 1,
        ..first
    }
    .validate());
    assert!(!DisplaySegmentHeader {
        priority: 1,
        ..first
    }
    .validate());
    assert!(!DisplaySegmentHeader {
        priority: 5,
        ..first
    }
    .validate());
    assert!(!DisplaySegmentHeader { length: 0, ..first }.validate());
}

#[test]
fn kind4_meta_boundary_and_digest_rules() {
    let max_meta = DisplaySegmentHeader::MAX_META_BYTES;
    let exact = Value::String("a".repeat(max_meta - 2));
    assert_eq!(serde_json::to_vec(&exact).unwrap().len(), max_meta);
    let body = DisplaySegmentBody::encode(&exact, b"jpeg").expect("meta at 2048 fits");
    let decoded = DisplaySegmentBody::decode(&body).unwrap();
    assert_eq!(decoded.meta, exact);

    let too_big = Value::String("a".repeat(max_meta - 1));
    assert_eq!(serde_json::to_vec(&too_big).unwrap().len(), max_meta + 1);
    assert_eq!(
        DisplaySegmentBody::encode(&too_big, b"jpeg").unwrap_err(),
        SegmentError::MetaTooLarge
    );

    let meta = serde_json::json!({"seq": 17});
    let encoded = DisplaySegmentBody::encode(&meta, b"masked").unwrap();
    let mut tampered = encoded.clone();
    let last = tampered.len() - 1;
    tampered[last] ^= 0x01;
    assert_eq!(
        DisplaySegmentBody::decode(&tampered).unwrap_err(),
        SegmentError::HashMismatch
    );
    assert_eq!(
        DisplaySegmentBody::encode(&meta, b"").unwrap_err(),
        SegmentError::EmptyMaskedJpeg
    );
    // The documented format has a SHA-256 digest, not a CRC field.
    let media = fixture();
    assert_eq!(
        media["control_frames"]["checksum"],
        "no CRC in protocol v1; kind 4 uses offset-0 SHA-256"
    );
    assert!(media["provenance"]["description"]
        .as_str()
        .unwrap()
        .contains("no CRC"));
}
