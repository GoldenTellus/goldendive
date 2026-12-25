use super::*;

fn base() -> serde_json::Value {
    serde_json::json!({
        "manifest_version": 1,
        "version": "0.2.0",
        "channel": "stable",
        "published_at": "2026-12-26T00:00:00Z",
        "sha256": "a".repeat(64),
        "size": 10,
        "url": "https://updates.example/app.tar",
        "notes": "notes",
        "signature": "A".repeat(86) + "==",
        "key_id": "release",
    })
}

fn parse(value: &serde_json::Value) -> Result<Manifest, CliError> {
    Manifest::parse(value.to_string().as_bytes())
}

#[test]
fn canonical_payload_is_sorted_and_excludes_signature() {
    let unsigned = ManifestUnsigned {
        manifest_version: 1,
        version: "0.2.0".into(),
        channel: "stable".into(),
        published_at: "2026-12-26T00:00:00Z".into(),
        sha256: "a".repeat(64),
        size: 10,
        url: "https://updates.example/app.tar".into(),
        notes: "n".into(),
        key_id: "release".into(),
    };
    let payload = String::from_utf8(unsigned.canonical_payload()).unwrap();
    assert!(payload.starts_with("{\"channel\":\"stable\",\"key_id\":\"release\""));
    assert!(payload.ends_with("\"version\":\"0.2.0\"}"));
    assert!(!payload.contains("signature"));
}

#[test]
fn rejects_unknown_fields_bad_values_and_unsigned_manifests() {
    let mut value = base();
    value["extra"] = serde_json::json!(true);
    assert_eq!(parse(&value).unwrap_err().exit_code(), 2);
    for (field, bad) in [
        ("manifest_version", serde_json::json!(2)),
        ("version", serde_json::json!("../x")),
        ("channel", serde_json::json!("bad channel")),
        ("published_at", serde_json::json!("yesterday")),
        ("sha256", serde_json::json!("abc")),
        ("size", serde_json::json!(0)),
        ("url", serde_json::json!("http://evil.example/a.tar")),
        (
            "url",
            serde_json::json!("https://u:p@updates.example/a.tar"),
        ),
        ("url", serde_json::json!("https://updates.example/../a")),
        ("key_id", serde_json::json!("bad key")),
    ] {
        let mut value = base();
        value[field] = bad;
        assert_eq!(parse(&value).unwrap_err().exit_code(), 2, "{field}");
    }
    let mut missing = base();
    missing.as_object_mut().unwrap().remove("signature");
    assert_eq!(parse(&missing).unwrap_err().exit_code(), 5);
    let mut bad_sig = base();
    bad_sig["signature"] = serde_json::json!("not-base64!");
    assert_eq!(parse(&bad_sig).unwrap_err().exit_code(), 5);
    assert!(parse(&base()).is_ok());
}

#[test]
fn notes_omitted_canonicalizes_as_empty_string() {
    let mut value = base();
    value.as_object_mut().unwrap().remove("notes");
    let manifest = parse(&value).unwrap();
    let payload = String::from_utf8(manifest.canonical_payload).unwrap();
    assert!(payload.contains("\"notes\":\"\""));
}
