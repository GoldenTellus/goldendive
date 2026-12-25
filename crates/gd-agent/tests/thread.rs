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

#[test]
fn projection_report_merge_and_tool_messages() {
    let mut t = Thread::new();
    t.push(Message::system("rules").with_tokens(2));
    t.push(Message::user("old message").with_tokens(5));
    t.push(Message::user("new").with_tokens(1));
    let report = t.projection_report(4);
    assert_eq!(report.budget_tokens, 4);
    assert_eq!(report.used_tokens, 3);
    assert_eq!(report.dropped, 1);
    assert_eq!(report.messages.len(), 2);
    assert_eq!(report.messages[1].content, "new");

    let mut other = Thread::new();
    other.push_tool("call_1", "click", "{\"ok\":true}");
    other.push(
        Message::new(Role::Assistant, "calling").with_tool_calls(vec![gd_model::ToolCall::new(
            "call_1",
            "click",
            "{\"x\":1,\"y\":2}",
        )]),
    );
    let added = t.merge_from(&other);
    assert_eq!(added, 2);
    assert_eq!(t.messages().len(), 5);
    let tool = &t.messages()[3];
    assert_eq!(tool.role, Role::Tool);
    assert_eq!(tool.tool_call_id.as_deref(), Some("call_1"));
    assert_eq!(tool.name.as_deref(), Some("click"));
    let assistant = &t.messages()[4];
    assert_eq!(assistant.tool_calls.len(), 1);
    assert!(assistant.token_count() > Message::new(Role::Assistant, "calling").token_count());
}

#[test]
fn shared_session_handle_controls_abort_steer_and_nudges() {
    use gd_agent::SessionHandle;
    let handle = SessionHandle::new();
    handle.push_steer("one");
    handle.push_steer("two");
    assert_eq!(handle.steer_len(), 2);
    assert_eq!(handle.pop_steer().as_deref(), Some("one"));
    assert_eq!(handle.pop_steer().as_deref(), Some("two"));
    assert!(handle.pop_steer().is_none());
    assert_eq!(handle.check(), LoopControl::Continue);
    handle.request_abort();
    assert!(handle.is_aborted());
    assert_eq!(handle.check(), LoopControl::Aborted);
    assert_eq!(handle.request_continue(), LoopControl::Continue);
    assert!(!handle.is_aborted());
    assert!(handle.after_assistant("").is_some());
    assert!(handle.after_assistant("").is_some());
    assert!(handle.after_assistant("").is_none());
    assert!(handle.after_assistant("non-empty").is_none());
}
