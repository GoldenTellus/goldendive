use gd_agent::{
    LoopControl, Message, Role, RunControl, SteerInbox, Thread, DEFAULT_CONTEXT_TOKENS,
    DEFAULT_IMAGE_TOKENS,
};

#[test]
fn projection_respects_budget_and_keeps_system() {
    let mut t = Thread::new();
    t.push(Message::new(Role::System, "rules").with_tokens(10));
    t.push(Message::new(Role::User, "old").with_tokens(100));
    t.push(Message::new(Role::Assistant, "new").with_tokens(50));
    let p = t.projection(120);
    assert_eq!(p.len(), 2);
    assert_eq!(p[0].role, Role::System);
    assert_eq!(p[1].content, "new");
    let all = t.projection(DEFAULT_CONTEXT_TOKENS);
    assert_eq!(all.len(), 3);
    assert_eq!(DEFAULT_IMAGE_TOKENS, 1000);
    assert_eq!(Message::new(Role::User, "hello").token_count(), 2);
}

#[test]
fn steering_is_fifo_and_ignores_blank() {
    let mut s = SteerInbox::default();
    s.push("first");
    s.push("   ");
    s.push("second");
    assert_eq!(s.len(), 2);
    assert_eq!(s.pop().as_deref(), Some("first"));
    assert_eq!(s.pop().as_deref(), Some("second"));
    assert!(s.pop().is_none());
}

#[test]
fn abort_continue_and_empty_nudges() {
    let mut c = RunControl::default();
    assert_eq!(c.check(), LoopControl::Continue);
    c.request_abort();
    assert_eq!(c.check(), LoopControl::Aborted);
    assert_eq!(c.request_continue(), LoopControl::Continue);
    assert!(c.after_assistant("x").is_none());
    assert!(c.after_assistant("  ").is_some());
    assert!(c.after_assistant("").is_some());
    assert!(c.after_assistant("").is_none());
    assert!(c.after_assistant("done").is_none());
    assert!(c.after_assistant("").is_some());
}
