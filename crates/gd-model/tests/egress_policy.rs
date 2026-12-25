use gd_model::EgressPolicy;
use reqwest::Url;

fn url(raw: &str) -> Url {
    Url::parse(raw).unwrap()
}

#[test]
fn enforces_provider_and_host_allowlists() {
    let policy = EgressPolicy::for_provider("openai");
    assert!(policy
        .authorize_http(Some("openai"), &url("https://api.openai.com/v1/chat"))
        .is_ok());
    assert!(policy
        .authorize_http(Some("openai"), &url("https://evil.example/v1/chat"))
        .is_err());
    assert!(policy
        .authorize_http(
            Some("anthropic"),
            &url("https://api.anthropic.com/v1/messages")
        )
        .is_err());
    assert!(EgressPolicy::strict()
        .authorize_http(Some("openai"), &url("https://api.openai.com/v1"))
        .is_err());
    assert!(policy
        .authorize_http(Some("openai"), &url("http://api.openai.com/v1"))
        .is_err());
}

#[test]
fn custom_host_requires_explicit_approval_and_no_userinfo() {
    let policy = EgressPolicy::for_provider("openai").with_host("proxy.internal");
    assert!(policy
        .authorize_http(Some("openai"), &url("https://proxy.internal/v1"))
        .is_ok());
    assert!(policy
        .authorize_http(None, &url("https://proxy.internal/v1"))
        .is_ok());
    assert!(policy
        .authorize_http(Some("openai"), &url("https://user:pass@proxy.internal/v1"))
        .is_err());
}

#[test]
fn loopback_http_and_ws_require_explicit_test_policy() {
    let strict = EgressPolicy::strict();
    assert!(strict
        .authorize_http(None, &url("http://127.0.0.1:8080/x"))
        .is_err());
    let local = EgressPolicy::for_local_tests();
    assert!(local
        .authorize_http(None, &url("http://127.0.0.1:8080/x"))
        .is_ok());
    assert!(local
        .authorize_http(None, &url("http://localhost:8080/x"))
        .is_ok());
    assert!(local
        .authorize_http(None, &url("http://[::1]:8080/x"))
        .is_ok());
    assert!(local
        .authorize_http(None, &url("http://example.com/x"))
        .is_err());
    assert!(local
        .authorize_ws(None, &url("ws://127.0.0.1:9000/ws"))
        .is_ok());
    assert!(local
        .authorize_ws(None, &url("wss://api.openai.com/ws"))
        .is_err());
}

#[test]
fn qwen_dashscope_default_hosts_and_error_code() {
    let policy = EgressPolicy::for_provider("qwen");
    assert!(policy
        .authorize_http(
            Some("qwen"),
            &url("https://dashscope.aliyuncs.com/compatible-mode/v1")
        )
        .is_ok());
    assert!(policy
        .authorize_http(
            Some("qwen"),
            &url("https://dashscope-intl.aliyuncs.com/compatible-mode/v1")
        )
        .is_ok());
    let err = policy
        .authorize_http(Some("qwen"), &url("https://evil.example/v1"))
        .unwrap_err();
    assert_eq!(err.code(), "egress_denied");
}
