use super::*;

#[test]
fn labels_are_bounded_and_ids_validated() {
    let label = format!("  hello\nworld\t{}", "x".repeat(300));
    let safe = sanitize_label(&label);
    assert!(!safe.contains('\n'));
    assert_eq!(safe.chars().count(), MAX_LABEL_CHARS);
    assert_eq!(sanitize_label("   \n\t "), "task");
    assert!(validate_id("task-1_a.b").is_ok());
    assert!(validate_id("bad/id").is_err());
    assert!(validate_id("").is_err());
    assert!(validate_id(&"x".repeat(MAX_ID_CHARS + 1)).is_err());
}

#[test]
fn ordering_is_priority_then_fifo_and_manual_clock_advances() {
    let mk = |id: &str, priority, seq| QueueSlot {
        id: id.into(),
        label: id.into(),
        priority,
        seq,
        kind: QueueKind::Live,
        app: None,
        cursor: None,
        state: SlotState::Queued,
        created_at_ms: 0,
    };
    let mut slots = vec![
        mk("low", Priority::Low, 0),
        mk("normal2", Priority::Normal, 2),
        mk("high", Priority::High, 5),
        mk("normal1", Priority::Normal, 1),
    ];
    sort_slots(&mut slots);
    assert_eq!(
        slots.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        vec!["high", "normal1", "normal2", "low"]
    );
    let clock = ManualClock::new(10);
    assert_eq!(clock.now_ms(), 10);
    clock.advance(5);
    clock.set(99);
    assert_eq!(clock.now_ms(), 99);
}
