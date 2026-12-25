use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use gd_config::Config;

use super::*;

static NEXT: AtomicU64 = AtomicU64::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let id = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "gd-provider-config-{}-{label}-{id}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn env_from(pairs: &[(&str, &str)]) -> EnvLookup {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    Arc::new(move |name| map.get(name).cloned())
}

fn input(providers: Vec<ProviderInput>, provider: Option<&str>) -> ProviderConfigSaveInput {
    ProviderConfigSaveInput {
        providers,
        provider: provider.map(str::to_string),
    }
}

fn provider(name: &str, base_url: &str, model: &str, env: Option<&str>) -> ProviderInput {
    ProviderInput {
        name: name.into(),
        base_url: base_url.into(),
        model: model.into(),
        api_key_env: env.map(str::to_string),
    }
}

#[test]
fn load_missing_and_save_reload_reports_env_presence_without_values() {
    let dir = temp_dir("roundtrip");
    let env = env_from(&[("OPENAI_API_KEY", "sk-super-secret-value")]);
    let service = ProviderConfigService::new(&dir, env);
    let missing = service.load().expect("load missing");
    assert_eq!(missing.state, "missing");
    assert!(!missing.exists);
    assert!(missing.providers.is_empty());
    assert!(!missing.simulated);

    let saved = service
        .save(input(
            vec![provider(
                "openai",
                "https://api.openai.com/v1",
                "gpt-4.1-mini",
                Some("OPENAI_API_KEY"),
            )],
            Some("openai"),
        ))
        .expect("save config");
    assert_eq!(saved.state, "ok");
    assert!(saved.exists);
    assert_eq!(saved.selected_provider.as_deref(), Some("openai"));
    let entry = &saved.providers[0];
    assert_eq!(entry.name, "openai");
    assert_eq!(entry.base_url, "https://api.openai.com/v1");
    assert_eq!(entry.model, "gpt-4.1-mini");
    assert_eq!(entry.api_key_env.as_deref(), Some("OPENAI_API_KEY"));
    assert!(entry.key_present);
    assert!(entry.stream);
    assert!(!entry.live);

    let path = dir.join("config.json");
    let text = std::fs::read_to_string(&path).expect("read config");
    assert!(text.contains("OPENAI_API_KEY"));
    assert!(!text.contains("sk-super-secret-value"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    let parsed = Config::from_file(&path).expect("gd-config parses saved file");
    assert_eq!(parsed.provider.as_deref(), Some("openai"));
    let reloaded = service.load().expect("reload");
    assert_eq!(reloaded, saved);

    // Env value is not serialized into the Tauri view either.
    let json = serde_json::to_string(&saved).expect("serialize view");
    assert!(!json.contains("sk-super-secret-value"));
    assert!(json.contains("\"keyPresent\":true"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn missing_env_reports_key_present_false() {
    let dir = temp_dir("keymissing");
    let service = ProviderConfigService::new(&dir, env_from(&[]));
    let saved = service
        .save(input(
            vec![provider(
                "local",
                "http://127.0.0.1:11434/v1",
                "llama",
                Some("LOCAL_KEY"),
            )],
            None,
        ))
        .expect("save");
    assert!(!saved.providers[0].key_present);
    assert_eq!(saved.selected_provider, None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn save_rejects_invalid_config_without_overwriting_existing_file() {
    let dir = temp_dir("invalid");
    let service = ProviderConfigService::new(&dir, env_from(&[]));
    let good = service
        .save(input(
            vec![provider("p", "https://example.test/v1", "model", None)],
            Some("p"),
        ))
        .expect("initial save");
    assert_eq!(good.state, "ok");
    let path = dir.join("config.json");
    let before = std::fs::read_to_string(&path).unwrap();

    let bad_url = service.save(input(
        vec![provider("p", "ftp://example.test", "model", None)],
        Some("p"),
    ));
    assert_eq!(bad_url.expect_err("bad url").code, "config_invalid");

    let duplicate = service.save(input(
        vec![
            provider("p", "https://a.test", "m", None),
            provider("p", "https://b.test", "m", None),
        ],
        Some("p"),
    ));
    assert_eq!(duplicate.expect_err("duplicate").code, "config_invalid");

    let missing_default = service.save(input(
        vec![provider("p", "https://a.test", "m", None)],
        Some("other"),
    ));
    assert_eq!(missing_default.expect_err("default").code, "config_invalid");

    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn save_rejects_raw_secret_values_and_unknown_key_fields() {
    let dir = temp_dir("secrets");
    let env = env_from(&[("MY_API_KEY", "sk-live-secret-value-123")]);
    let service = ProviderConfigService::new(&dir, env);

    let raw_env_name = service
        .save(input(
            vec![provider(
                "p",
                "https://example.test/v1",
                "m",
                Some("sk-live-secret-value-123"),
            )],
            Some("p"),
        ))
        .expect_err("raw key as env name rejected");
    assert_eq!(raw_env_name.code, "invalid_api_key_env");
    assert!(!raw_env_name.message.contains("sk-live-secret-value-123"));
    assert!(!dir.join("config.json").exists());

    // Unknown fields such as a raw `apiKey` are rejected at deserialization.
    let raw_input = serde_json::json!({
        "providers": [{
            "name": "p",
            "baseUrl": "https://example.test/v1",
            "model": "m",
            "apiKey": "sk-live-secret-value-123"
        }],
        "provider": "p"
    });
    assert!(serde_json::from_value::<ProviderConfigSaveInput>(raw_input).is_err());

    // A secret pasted into another field is rejected by the embedded-secret guard.
    let pasted = service
        .save(input(
            vec![provider(
                "p",
                "https://example.test/v1",
                "sk-live-secret-value-123",
                Some("MY_API_KEY"),
            )],
            Some("p"),
        ))
        .expect_err("pasted secret rejected");
    assert_eq!(pasted.code, "secret_value_rejected");
    assert!(!pasted.message.contains("sk-live-secret-value-123"));
    assert!(!dir.join("config.json").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn load_reports_invalid_existing_json_and_save_preserves_other_fields() {
    let dir = temp_dir("preserve");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.json");
    std::fs::write(&path, "{not json").unwrap();
    let service = ProviderConfigService::new(&dir, env_from(&[]));
    let invalid = service.load().expect("load invalid view");
    assert_eq!(invalid.state, "invalid");
    assert!(invalid.exists);
    assert!(invalid.error.is_some());
    assert!(invalid.providers.is_empty());

    let existing = r#"{
      "providers": [{"name":"p","base_url":"https://old.test","model":"old","api_key_env":"OLD_KEY","convention":"norm1000","stream":false,"live":true}],
      "provider": "p",
      "poll_ms": 500,
      "traces": true,
      "allowed_providers": ["p"],
      "allowed_deciders": ["p"]
    }"#;
    std::fs::write(&path, existing).unwrap();
    let saved = service
        .save(input(
            vec![provider(
                "p",
                "https://new.test",
                "new-model",
                Some("NEW_KEY"),
            )],
            Some("p"),
        ))
        .expect("save over existing");
    assert_eq!(saved.poll_ms, 500);
    assert!(saved.traces);
    assert_eq!(saved.allowed_providers, vec!["p"]);
    assert_eq!(saved.providers[0].convention, "norm1000");
    assert!(!saved.providers[0].stream);
    assert!(saved.providers[0].live);
    let parsed = Config::from_file(&path).unwrap();
    assert_eq!(parsed.providers[0].base_url, "https://new.test");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn service_without_config_dir_reports_unavailable() {
    let service = ProviderConfigService {
        config_dir: None,
        env: env_from(&[]),
    };
    let error = service.load().expect_err("no home");
    assert_eq!(error.status, 503);
    assert_eq!(error.code, "config_unavailable");
    let error = service.save(input(vec![], None)).expect_err("no home save");
    assert_eq!(error.code, "config_unavailable");
}

#[test]
fn env_name_validation_accepts_names_and_rejects_values() {
    assert!(is_valid_env_name("OPENAI_API_KEY"));
    assert!(is_valid_env_name("_LOCAL_KEY_2"));
    assert!(!is_valid_env_name(""));
    assert!(!is_valid_env_name("1KEY"));
    assert!(!is_valid_env_name("sk-abcdefghijklmnop"));
    assert!(!is_valid_env_name("KEY=VALUE"));
    assert!(!is_valid_env_name("has space"));
}
