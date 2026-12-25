mod support;

use std::collections::HashMap;
use std::time::Duration;

use gd_model::secret::{redact_body_preview, redact_headers, redact_text, REDACTED};
use gd_model::{
    EgressError, EgressPolicy, HttpProviderClient, Message, ProviderClient, ProviderEndpoint,
    ProviderKind, ProviderOptions, SecretString, TransportError,
};
use reqwest::Url;
use support::*;

#[test]
fn egress_policy_enforces_provider_host_scheme_and_loopback_rules() {
    let openai = ProviderEndpoint::new(ProviderKind::OpenAi, "gpt-test");
    assert!(ProviderClient::new(
        openai.clone(),
        EgressPolicy::for_provider("openai"),
        SecretString::new("sk-test"),
        ProviderOptions::default(),
    )
    .is_ok());
    let err = ProviderClient::new(
        openai.clone(),
        EgressPolicy::strict(),
        SecretString::new("sk-test"),
        ProviderOptions::default(),
    )
    .unwrap_err();
    assert!(matches!(err, TransportError::EgressDenied(_)));

    let evil = openai.clone().with_base_url("https://evil.example/v1");
    let err = ProviderClient::new(
        evil.clone(),
        EgressPolicy::for_provider("openai"),
        SecretString::new("sk-test"),
        ProviderOptions::default(),
    )
    .unwrap_err();
    assert!(matches!(err, TransportError::EgressDenied(_)));
    assert!(ProviderClient::new(
        evil,
        EgressPolicy::for_provider("openai").with_host("evil.example"),
        SecretString::new("sk-test"),
        ProviderOptions::default(),
    )
    .is_ok());

    let plaintext = openai.with_base_url("http://api.openai.com/v1");
    assert!(matches!(
        ProviderClient::new(
            plaintext,
            EgressPolicy::for_provider("openai"),
            SecretString::new("sk-test"),
            ProviderOptions::default(),
        ),
        Err(TransportError::EgressDenied(_))
    ));

    let qwen = ProviderEndpoint::new(ProviderKind::Qwen, "qwen-plus");
    assert!(ProviderClient::new(
        qwen.clone(),
        EgressPolicy::for_provider("qwen"),
        SecretString::new("sk-test"),
        ProviderOptions::default(),
    )
    .is_ok());
    assert!(matches!(
        ProviderClient::new(
            qwen,
            EgressPolicy::for_provider("openai"),
            SecretString::new("sk-test"),
            ProviderOptions::default(),
        ),
        Err(TransportError::EgressDenied(_))
    ));

    let policy = EgressPolicy::for_provider("openai");
    let ws_err = policy
        .authorize_ws(
            Some("openai"),
            &Url::parse("ws://api.openai.com/ws").unwrap(),
        )
        .unwrap_err();
    assert_eq!(ws_err.code(), "egress_denied");
    assert!(policy
        .authorize_ws(
            Some("openai"),
            &Url::parse("wss://api.openai.com/ws").unwrap()
        )
        .is_ok());
    assert!(EgressPolicy::for_local_tests()
        .authorize_http(None, &Url::parse("http://127.0.0.1:8080/x").unwrap())
        .is_ok());
    assert!(EgressPolicy::strict()
        .authorize_http(None, &Url::parse("http://127.0.0.1:8080/x").unwrap())
        .is_err());
}

#[tokio::test]
async fn strict_client_denies_loopback_before_connecting() {
    let (listener, addr) = bind_local().await;
    let client = HttpProviderClient::new(Duration::from_secs(2)).unwrap();
    let err = client
        .post_json(
            &format!("http://{addr}/v1/chat/completions"),
            &[],
            &serde_json::json!({}),
        )
        .await
        .unwrap_err();
    assert!(matches!(err, TransportError::EgressDenied(_)), "{err:?}");
    assert!(
        tokio::time::timeout(Duration::from_millis(50), listener.accept())
            .await
            .is_err(),
        "denied request must not open a connection"
    );

    let err = gd_model::transport::connect_websocket_with_egress(
        &format!("ws://{addr}/ws"),
        &[],
        Some("openai"),
        &EgressPolicy::for_provider("openai"),
    )
    .await
    .unwrap_err();
    assert!(matches!(err, TransportError::EgressDenied(_)), "{err:?}");
}

#[tokio::test]
async fn secrets_from_source_are_injected_and_never_leaked_in_errors() {
    let (base, server) =
        serve_json_once(401, r#"{"error":{"message":"bad key sk-from-keychain"}}"#).await;
    let mut secrets = HashMap::new();
    secrets.insert("OPENAI_API_KEY".to_string(), "sk-from-keychain".to_string());
    let client = ProviderClient::from_secret_source(
        ProviderEndpoint::custom(ProviderKind::OpenAi, format!("{base}/v1"), "gpt-test"),
        EgressPolicy::for_local_tests(),
        &secrets,
    )
    .unwrap();
    let debug = format!("{client:?}");
    assert!(!debug.contains("sk-from-keychain"), "{debug}");
    assert!(debug.contains(REDACTED), "{debug}");

    let err = client
        .chat(&gd_model::ChatRequest::new([Message::user("hi")]))
        .await
        .unwrap_err();
    assert!(matches!(err, TransportError::HttpStatus { status: 401 }));
    let rendered = err.to_string();
    assert!(!rendered.contains("sk-from-keychain"), "{rendered}");
    let debug = format!("{err:?}");
    assert!(!debug.contains("sk-from-keychain"), "{debug}");

    let captured = server.await.unwrap();
    assert_eq!(
        captured.header("authorization"),
        Some("Bearer sk-from-keychain")
    );
}

#[tokio::test]
async fn env_injected_secret_is_used_without_persisting_it() {
    const ENV_NAME: &str = "GOLDENDIVE_TEST_PROVIDER_ENV_KEY_7F3A";
    std::env::set_var(ENV_NAME, "sk-env-secret");
    let (base, server) = serve_json_once(
        200,
        r#"{"choices":[{"message":{"content":"ok"},"finish_reason":"stop"}]}"#,
    )
    .await;
    let endpoint = ProviderEndpoint::custom(ProviderKind::OpenAi, format!("{base}/v1"), "gpt-test")
        .with_api_key_env(ENV_NAME);
    let client = ProviderClient::from_env(endpoint, EgressPolicy::for_local_tests()).unwrap();
    let response = client
        .chat(&gd_model::ChatRequest::new([Message::user("hi")]))
        .await
        .unwrap();
    assert_eq!(response.text, "ok");
    let captured = server.await.unwrap();
    assert_eq!(
        captured.header("authorization"),
        Some("Bearer sk-env-secret")
    );
    std::env::remove_var(ENV_NAME);
}

#[test]
fn missing_secret_and_bad_secret_chars_do_not_echo_values() {
    let endpoint =
        ProviderEndpoint::custom(ProviderKind::OpenAi, "http://127.0.0.1:1/v1", "gpt-test");
    let empty = HashMap::<String, String>::new();
    let err = ProviderClient::from_secret_source(
        endpoint.clone(),
        EgressPolicy::for_local_tests(),
        &empty,
    )
    .unwrap_err();
    match &err {
        TransportError::MissingSecret { env } => assert!(env.contains("OPENAI_API_KEY")),
        other => panic!("unexpected error: {other:?}"),
    }

    let custom = endpoint.clone().with_api_key_env("MY_KEY");
    let err = ProviderClient::from_secret_source(custom, EgressPolicy::for_local_tests(), &empty)
        .unwrap_err();
    match &err {
        TransportError::MissingSecret { env } => assert_eq!(env, "MY_KEY"),
        other => panic!("unexpected error: {other:?}"),
    }

    let err = ProviderClient::new(
        endpoint,
        EgressPolicy::for_local_tests(),
        SecretString::new("bad\nkey"),
        ProviderOptions::default(),
    )
    .unwrap_err();
    assert!(matches!(err, TransportError::InvalidRequest(_)));
    assert!(!err.to_string().contains("bad\nkey"));
}

#[test]
fn redaction_helpers_hide_headers_and_bound_body_previews() {
    assert_eq!(
        redact_text("token sk-secret and sk-secret", &["sk-secret"]),
        "token [REDACTED] and [REDACTED]"
    );
    let headers = redact_headers(&[
        ("authorization", "Bearer sk-secret"),
        ("x-goog-api-key", "sk-secret"),
        ("content-type", "application/json"),
    ]);
    assert_eq!(headers[0].1, REDACTED);
    assert_eq!(headers[1].1, REDACTED);
    assert_eq!(headers[2].1, "application/json");

    let preview = redact_body_preview("api key sk-secret rejected", &["sk-secret"], 10);
    assert!(!preview.contains("sk-secret"));
    assert!(preview.ends_with('…'));
    assert!(preview.chars().count() <= 11);
}

#[test]
fn egress_error_code_is_stable() {
    let err = EgressPolicy::strict()
        .authorize_http(None, &Url::parse("https://api.openai.com/v1").unwrap())
        .unwrap_err();
    assert_eq!(err.code(), "egress_denied");
    let EgressError::Denied { provider, host, .. } = &err;
    assert_eq!(provider, &None);
    assert_eq!(host, "api.openai.com");
}
