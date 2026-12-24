/// Streaming delta from a provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delta {
    pub text: String,
    pub offset: usize,
    pub attempt: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardEvent {
    Accept(Delta),
    Duplicate,
    Gap { expected: usize, got: usize },
    Restart,
    Stale,
    Diverged { expected: String, got: String },
    CapReached,
}

/// StreamGuard: dedupe same-offset text, wait for out-of-order gaps, validate restarts,
/// and stop the turn on divergence (scope F-01 / StarDive brain/stream_guard.py).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct StreamGuard {
    attempt: u8,
    next_offset: usize,
    emitted: String,
}

impl StreamGuard {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn emitted(&self) -> &str {
        &self.emitted
    }
    pub fn next_offset(&self) -> usize {
        self.next_offset
    }

    pub fn feed(&mut self, delta: Delta) -> GuardEvent {
        if delta.attempt < self.attempt {
            return GuardEvent::Stale;
        }
        if delta.attempt > self.attempt {
            // A restart: new attempt must begin at offset 0; discard prior text.
            self.attempt = delta.attempt;
            self.next_offset = 0;
            self.emitted.clear();
            if delta.offset != 0 {
                return GuardEvent::Gap {
                    expected: 0,
                    got: delta.offset,
                };
            }
            self.next_offset = delta.text.len();
            self.emitted.push_str(&delta.text);
            return GuardEvent::Restart;
        }
        if delta.offset > self.next_offset {
            return GuardEvent::Gap {
                expected: self.next_offset,
                got: delta.offset,
            };
        }
        if delta.offset < self.next_offset {
            let end = delta.offset + delta.text.len();
            if end <= self.emitted.len() && self.emitted[delta.offset..end] == delta.text {
                return GuardEvent::Duplicate;
            }
            let expected = self.emitted.get(delta.offset..).unwrap_or("").to_string();
            return GuardEvent::Diverged {
                expected,
                got: delta.text,
            };
        }
        // offset == next_offset
        self.emitted.push_str(&delta.text);
        self.next_offset += delta.text.len();
        GuardEvent::Accept(delta)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str, offset: usize, attempt: u8) -> Delta {
        Delta {
            text: text.into(),
            offset,
            attempt,
        }
    }

    #[test]
    fn accepts_in_order_and_waits_for_gap() {
        let mut g = StreamGuard::new();
        assert_eq!(g.feed(d("hel", 0, 0)), GuardEvent::Accept(d("hel", 0, 0)));
        assert_eq!(g.feed(d("lo", 3, 0)), GuardEvent::Accept(d("lo", 3, 0)));
        assert_eq!(g.emitted(), "hello");
        assert_eq!(
            g.feed(d("!", 7, 0)),
            GuardEvent::Gap {
                expected: 5,
                got: 7
            }
        );
    }

    #[test]
    fn dedupes_same_offset_and_detects_divergence() {
        let mut g = StreamGuard::new();
        g.feed(d("abc", 0, 0));
        assert_eq!(g.feed(d("abc", 0, 0)), GuardEvent::Duplicate);
        assert_eq!(
            g.feed(d("abx", 0, 0)),
            GuardEvent::Diverged {
                expected: "abc".into(),
                got: "abx".into()
            }
        );
        assert_eq!(g.emitted(), "abc");
    }

    #[test]
    fn restart_resets_and_old_attempt_is_stale() {
        let mut g = StreamGuard::new();
        g.feed(d("old", 0, 0));
        assert_eq!(g.feed(d("new", 0, 1)), GuardEvent::Restart);
        assert_eq!(g.emitted(), "new");
        assert_eq!(g.feed(d("old", 3, 0)), GuardEvent::Stale);
        assert_eq!(g.feed(d("!", 3, 1)), GuardEvent::Accept(d("!", 3, 1)));
        assert_eq!(g.emitted(), "new!");
    }
}
