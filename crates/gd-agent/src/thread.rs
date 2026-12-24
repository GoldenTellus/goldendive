//! Agent thread, context projection, steering inbox and empty-reply nudge (OS-16).

use std::collections::VecDeque;

pub const DEFAULT_CONTEXT_TOKENS: usize = 32_768;
pub const DEFAULT_IMAGE_TOKENS: usize = 1_000;
pub const DEFAULT_EMPTY_NUDGES: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub role: Role,
    pub content: String,
    /// Explicit token count; None estimates `chars / 4` (rounded up).
    pub tokens: Option<usize>,
}

impl Message {
    pub fn new(role: Role, content: impl Into<String>) -> Self {
        Self {
            role,
            content: content.into(),
            tokens: None,
        }
    }
    pub fn with_tokens(mut self, tokens: usize) -> Self {
        self.tokens = Some(tokens);
        self
    }
    pub fn token_count(&self) -> usize {
        self.tokens
            .unwrap_or_else(|| self.content.chars().count().div_ceil(4))
    }
}

/// Append-only conversation thread with image-token accounting and projection.
#[derive(Debug, Clone)]
pub struct Thread {
    pub max_context_tokens: usize,
    pub image_tokens: usize,
    messages: Vec<Message>,
}

impl Default for Thread {
    fn default() -> Self {
        Self::new()
    }
}

impl Thread {
    pub fn new() -> Self {
        Self {
            max_context_tokens: DEFAULT_CONTEXT_TOKENS,
            image_tokens: DEFAULT_IMAGE_TOKENS,
            messages: Vec::new(),
        }
    }
    pub fn push(&mut self, message: Message) {
        self.messages.push(message);
    }
    pub fn messages(&self) -> &[Message] {
        &self.messages
    }
    pub fn total_tokens(&self) -> usize {
        self.messages.iter().map(Message::token_count).sum()
    }

    /// Project messages within a token budget: system messages are kept first,
    /// then newest messages in order; result preserves original order.
    pub fn projection(&self, budget_tokens: usize) -> Vec<Message> {
        let mut kept: Vec<Option<Message>> = vec![None; self.messages.len()];
        let mut used = 0usize;
        for (i, m) in self.messages.iter().enumerate() {
            if m.role == Role::System {
                let n = m.token_count();
                if used + n <= budget_tokens {
                    used += n;
                    kept[i] = Some(m.clone());
                }
            }
        }
        for i in (0..self.messages.len()).rev() {
            if kept[i].is_some() {
                continue;
            }
            let n = self.messages[i].token_count();
            if used + n > budget_tokens {
                continue;
            }
            used += n;
            kept[i] = Some(self.messages[i].clone());
        }
        kept.into_iter().flatten().collect()
    }
}

/// Steering inputs never overwrite the primary goal; consumed FIFO by the loop.
#[derive(Debug, Default, Clone)]
pub struct SteerInbox {
    queued: VecDeque<String>,
}

impl SteerInbox {
    pub fn push(&mut self, text: impl Into<String>) {
        let text = text.into();
        if !text.trim().is_empty() {
            self.queued.push_back(text);
        }
    }
    pub fn pop(&mut self) -> Option<String> {
        self.queued.pop_front()
    }
    pub fn len(&self) -> usize {
        self.queued.len()
    }
    pub fn is_empty(&self) -> bool {
        self.queued.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopControl {
    Continue,
    Aborted,
}

/// Abort/continue/empty-reply nudge state.
#[derive(Debug, Clone)]
pub struct RunControl {
    abort_requested: bool,
    empty_nudges: u8,
    max_empty_nudges: u8,
}

impl Default for RunControl {
    fn default() -> Self {
        Self::new(DEFAULT_EMPTY_NUDGES)
    }
}

impl RunControl {
    pub fn new(max_empty_nudges: u8) -> Self {
        Self {
            abort_requested: false,
            empty_nudges: 0,
            max_empty_nudges,
        }
    }
    pub fn request_abort(&mut self) {
        self.abort_requested = true;
    }
    /// Continue resumes a paused/aborted run (state is cleared).
    pub fn request_continue(&mut self) -> LoopControl {
        self.abort_requested = false;
        LoopControl::Continue
    }
    pub fn check(&self) -> LoopControl {
        if self.abort_requested {
            LoopControl::Aborted
        } else {
            LoopControl::Continue
        }
    }
    /// Record one assistant text; empty -> returns a nudge while under cap.
    pub fn after_assistant(&mut self, text: &str) -> Option<String> {
        if !text.trim().is_empty() {
            self.empty_nudges = 0;
            return None;
        }
        if self.empty_nudges >= self.max_empty_nudges {
            return None;
        }
        self.empty_nudges += 1;
        Some("Your previous reply was empty. Continue the task with a command or done.".into())
    }
}
