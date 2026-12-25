use gd_stt::{api_key_from_env, OpenAiCompatibleStt, Stt, SttConfig};

const RATE: u32 = 24_000;
const KEY: &str = "sk-config-secret-key-456";

fn valid_config() -> SttConfig {
    SttConfig::new("https://api.openai.com/v1", "whisper-1", KEY)
}

#[test]
fn endpoint_and_config_validation() {
    for bad in [
        "http://api.openai.com/v1",
        "ftp://api.example.com/v1",
        "https://user:pass@api.example.com/v1",
        "https://api.example.com/v1?key=x",
        "https://api.example.com/v1#frag",
        "",
    ] {
        let result = OpenAiCompatibleStt::new(SttConfig::new(bad, "whisper-1", KEY));
        assert!(result.is_err(), "endpoint should be rejected: {bad:?}");
    }
    for ok in [
        "http://127.0.0.1:1",
        "http://localhost:1/v1",
        "http://[::1]:1/v1",
        "https://api.example.com/v1",
    ] {
        let result = OpenAiCompatibleStt::new(SttConfig::new(ok, "whisper-1", KEY));
        assert!(result.is_ok(), "endpoint should be accepted: {ok}");
    }
    assert!(
        OpenAiCompatibleStt::new(SttConfig::new("https://api.example.com/v1", "  ", KEY)).is_err()
    );
    assert!(OpenAiCompatibleStt::new(SttConfig::new(
        "https://api.example.com/v1",
        "whisper-1",
        "  "
    ))
    .is_err());
    assert!(OpenAiCompatibleStt::new(SttConfig::new(
        "https://api.example.com/v1",
        "bad\nmodel",
        KEY
    ))
    .is_err());
    assert!(OpenAiCompatibleStt::new(SttConfig::new(
        "https://api.example.com/v1",
        "whisper-1",
        "bad\nkey"
    ))
    .is_err());
    for config in [
        valid_config().with_timeout_ms(0),
        valid_config().with_max_response_bytes(0),
        valid_config().with_max_audio_ms(0),
    ] {
        let err = OpenAiCompatibleStt::new(config).unwrap_err();
        assert!(!err.contains(KEY), "{err}");
    }
}

#[test]
fn endpoint_normalization_keeps_single_transcriptions_path() {
    let stt = OpenAiCompatibleStt::new(valid_config()).unwrap();
    assert_eq!(
        stt.endpoint(),
        "https://api.openai.com/v1/audio/transcriptions"
    );
    let full = "https://api.openai.com/v1/audio/transcriptions/";
    let stt = OpenAiCompatibleStt::new(SttConfig::new(full, "whisper-1", KEY)).unwrap();
    assert_eq!(
        stt.endpoint(),
        "https://api.openai.com/v1/audio/transcriptions"
    );
    let root = "https://api.groq.com/openai/v1/";
    let stt = OpenAiCompatibleStt::new(SttConfig::new(root, "whisper-large-v3", KEY)).unwrap();
    assert_eq!(
        stt.endpoint(),
        "https://api.groq.com/openai/v1/audio/transcriptions"
    );
}

#[test]
fn transcribe_rejects_invalid_audio_before_network() {
    let stt = OpenAiCompatibleStt::new(valid_config().with_max_audio_ms(10)).unwrap();
    assert!(stt.transcribe(&[], RATE).unwrap_err().contains("empty"));
    assert!(stt
        .transcribe(&[1i16], 0)
        .unwrap_err()
        .contains("sample rate"));
    let err = stt.transcribe(&vec![1i16; 241], RATE).unwrap_err();
    assert!(err.contains("exceeds"), "{err}");
    assert!(!err.contains(KEY), "{err}");
}

#[test]
fn debug_redacts_secret_and_env_helper_resolves_key() {
    let config = valid_config();
    let stt = OpenAiCompatibleStt::new(config.clone()).unwrap();
    for debug in [format!("{config:?}"), format!("{stt:?}")] {
        assert!(debug.contains("redacted"), "{debug}");
        assert!(!debug.contains(KEY), "{debug}");
    }
    let stt = stt.with_language("zh");
    assert!(!format!("{stt:?}").contains(KEY));

    let env_name = format!("GD_STT_TEST_API_KEY_{}", std::process::id());
    std::env::set_var(&env_name, format!("  {KEY}  "));
    assert_eq!(api_key_from_env(&env_name).unwrap(), KEY);
    let from_env =
        OpenAiCompatibleStt::from_env("https://api.example.com/v1", "whisper-1", &env_name)
            .unwrap();
    assert!(!format!("{from_env:?}").contains(KEY));
    std::env::remove_var(&env_name);
    assert!(api_key_from_env(&env_name).is_err());
    let missing = api_key_from_env("GD_STT_TEST_DEFINITELY_MISSING_KEY").unwrap_err();
    assert!(missing.contains("not set"), "{missing}");
}

#[test]
fn adapter_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<OpenAiCompatibleStt>();
    assert_send_sync::<SttConfig>();
}
