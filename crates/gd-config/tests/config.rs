use gd_config::{Config, ConfigError, ProcessEnv, ProviderConfig, SecretEnv};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

#[test]
fn defaults_and_valid_config() {
    let d = Config::default();
    assert_eq!(d.poll_ms, 250);
    assert!(!d.traces);
    assert!(d.validate().is_ok());
    let json = r#"{"providers":[{"name":"openai","base_url":"https://api.openai.com/v1","model":"gpt","api_key_env":"OPENAI_API_KEY","convention":"norm1000"}],"provider":"openai","poll_ms":250}"#;
    let cfg = Config::from_json(json).unwrap();
    assert!(cfg.provider("openai").unwrap().stream);
    assert!(cfg.provider("missing").is_none());
}

#[test]
fn invalid_config_cases() {
    let dup = Config {
        providers: vec![
            ProviderConfig {
                name: "a".into(),
                base_url: "http://x".into(),
                model: "m".into(),
                api_key_env: None,
                convention: String::new(),
                stream: true,
                live: false,
            },
            ProviderConfig {
                name: "a".into(),
                base_url: "http://y".into(),
                model: "m".into(),
                api_key_env: None,
                convention: String::new(),
                stream: true,
                live: false,
            },
        ],
        ..Default::default()
    };
    assert!(matches!(dup.validate(), Err(ConfigError::Invalid(_))));
    let bad_url = Config {
        providers: vec![ProviderConfig {
            name: "a".into(),
            base_url: "ftp://x".into(),
            model: "m".into(),
            api_key_env: None,
            convention: String::new(),
            stream: true,
            live: false,
        }],
        ..Default::default()
    };
    assert!(bad_url.validate().is_err());
    let bad_poll = Config {
        poll_ms: 10,
        ..Default::default()
    };
    assert!(bad_poll.validate().is_err());
    let bad_default = Config {
        provider: Some("missing".into()),
        ..Default::default()
    };
    assert!(bad_default.validate().is_err());
    let bad_conv = Config {
        providers: vec![ProviderConfig {
            name: "a".into(),
            base_url: "http://x".into(),
            model: "m".into(),
            api_key_env: None,
            convention: "bogus".into(),
            stream: true,
            live: false,
        }],
        ..Default::default()
    };
    assert!(bad_conv.validate().is_err());
}

#[test]
fn resolves_keys_only_from_env_and_errors_clearly() {
    let cfg = Config::from_json(
        r#"{"providers":[{"name":"p","base_url":"http://x","model":"m","api_key_env":"P_KEY"}]}"#,
    )
    .unwrap();
    let mut env = HashMap::new();
    env.insert("P_KEY".to_string(), "secret".to_string());
    assert_eq!(cfg.resolve_key("p", &env).unwrap(), "secret");
    assert!(matches!(
        cfg.resolve_key("missing", &env),
        Err(ConfigError::Invalid(_))
    ));
    assert!(matches!(
        cfg.resolve_key("p", &HashMap::new()),
        Err(ConfigError::MissingKey(_))
    ));
}

#[test]
fn process_env_reads_only_named_variable() {
    let name = "GD_CONFIG_TEST_ENV_SECRET_98765";
    assert!(ProcessEnv.get(name).is_none());
    std::env::set_var(name, "value");
    assert_eq!(ProcessEnv.get(name).as_deref(), Some("value"));
    std::env::remove_var(name);
    assert!(ProcessEnv.get(name).is_none());
}

static NEXT_FILE: AtomicU64 = AtomicU64::new(0);

#[test]
fn from_file_validates_size_utf8_and_json() {
    let id = NEXT_FILE.fetch_add(1, Ordering::SeqCst);
    let path: PathBuf =
        std::env::temp_dir().join(format!("gd-cfg-{}-{id}.json", std::process::id()));
    std::fs::write(&path, r#"{"poll_ms":250}"#).unwrap();
    assert_eq!(Config::from_file(&path).unwrap().poll_ms, 250);
    std::fs::write(&path, vec![b' '; gd_config::MAX_CONFIG_BYTES + 1]).unwrap();
    assert!(matches!(
        Config::from_file(&path),
        Err(ConfigError::Invalid(_))
    ));
    std::fs::write(&path, [0xff, 0xfe]).unwrap();
    assert!(matches!(
        Config::from_file(&path),
        Err(ConfigError::Parse(_))
    ));
    std::fs::write(&path, "{bad").unwrap();
    assert!(matches!(
        Config::from_file(&path),
        Err(ConfigError::Parse(_))
    ));
    std::fs::remove_file(&path).unwrap();
    assert!(matches!(
        Config::from_file(&path),
        Err(ConfigError::Parse(_))
    ));
}
