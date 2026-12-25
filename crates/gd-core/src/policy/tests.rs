use super::*;

#[tokio::test]
async fn cancel_token_persists_reason_and_wakes_waiters() {
    let token = CancelToken::new();
    assert!(!token.is_cancelled());
    let waiter = {
        let token = &token;
        async move { token.cancelled().await }
    };
    let ((), ()) = tokio::join!(waiter, async {
        tokio::task::yield_now().await;
        token.cancel("steered");
    });
    assert!(token.is_cancelled());
    assert_eq!(token.reason().as_deref(), Some("steered"));
    token.cancel("second");
    assert_eq!(token.reason().as_deref(), Some("steered"));
}

#[test]
fn static_allowlist_is_case_insensitive_and_defaults_deny() {
    let list = StaticAllowlist::new(["Safari", " Calculator "]);
    assert!(list.allows("safari"));
    assert!(list.allows("CALCULATOR"));
    assert!(!list.allows("Terminal"));
    assert!(!DenyAllConsent.consent_plan(&ActionPlan::new("p", gd_protocol::Mode::Drive, vec![])));
}
