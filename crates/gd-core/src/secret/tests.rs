use super::*;

#[test]
fn secret_value_debug_display_are_redacted() {
    let s = SecretValue::new("hunter2");
    assert_eq!(format!("{s:?}"), "SecretValue([redacted])");
    assert_eq!(format!("{s}"), SECRET_REDACTED);
    assert_eq!(s.expose(), "hunter2");
    assert_eq!(s.redact_text("pw=hunter2"), "pw=[redacted]");
}

#[test]
fn env_names_and_missing_errors_do_not_leak_values() {
    assert_eq!(
        env_var_name("GOLDENDIVE_SECRET_", "example.com", Some("me")),
        Some("GOLDENDIVE_SECRET_EXAMPLE_COM_ME".into())
    );
    assert_eq!(
        env_var_name("X_", "env:MY_KEY", None),
        Some("MY_KEY".into())
    );
    assert_eq!(env_var_name("X_", "  ", None), None);
    let map = HashMap::from([("X_EXAMPLE_COM".to_string(), "s3cr3t".to_string())]);
    let env = EnvSecretSource {
        prefix: "X_".into(),
        values: Some(map),
    };
    assert_eq!(env.resolve("example.com", None).unwrap().expose(), "s3cr3t");
    let err = env.resolve("missing.com", None).unwrap_err();
    assert_eq!(err.code, "secret_unavailable");
    assert!(!err.message.contains("s3cr3t"));
}

#[test]
fn keychain_and_chain_sources_resolve() {
    struct Fake(Option<&'static str>);
    impl KeychainBackend for Fake {
        fn find_password(&self, _site: &str, _account: Option<&str>) -> Option<String> {
            self.0.map(str::to_string)
        }
    }
    let backend = Fake(Some("kc-secret"));
    let kc = KeychainSecretSource::new(&backend);
    assert_eq!(kc.resolve("a.com", None).unwrap().expose(), "kc-secret");
    let map = MapSecretSource::new([("a.com", "map-secret")]);
    let chain = ChainSecretSource::new([&kc as &dyn SecretSource, &map]);
    assert_eq!(chain.resolve("a.com", None).unwrap().expose(), "kc-secret");
    assert_token_not_leaked();
}

fn assert_token_not_leaked() {
    let map = MapSecretSource::new([("x.com/me", "tok")]);
    assert_eq!(map.resolve("x.com", Some("me")).unwrap().expose(), "tok");
    let s = SecretValue::new("top-secret");
    let redacted = redact_secrets("evidence top-secret", &[&s]);
    assert_eq!(redacted, "evidence [redacted]");
}
