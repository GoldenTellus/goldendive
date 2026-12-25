//! In-memory hot window kept for compatibility with the earlier `MemoryStore` API.

use super::types::MemoryBudget;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnRecord {
    pub seq: u64,
    pub text: String,
    pub bytes: u64,
}

#[derive(Debug, Default, Clone)]
pub struct MemoryStore {
    budget: MemoryBudget,
    turns: Vec<TurnRecord>,
    bytes: u64,
    next_seq: u64,
    checkpoint: Option<u64>,
}

impl MemoryStore {
    pub fn new(budget: MemoryBudget) -> Self {
        Self {
            budget,
            turns: Vec::new(),
            bytes: 0,
            next_seq: 1,
            checkpoint: None,
        }
    }
    pub fn push(&mut self, text: impl Into<String>, bytes: u64) -> u64 {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.bytes = self.bytes.saturating_add(bytes);
        self.turns.push(TurnRecord {
            seq,
            text: text.into(),
            bytes,
        });
        self.enforce_quota();
        seq
    }
    fn enforce_quota(&mut self) {
        while self.bytes > self.budget.max_bytes && !self.turns.is_empty() {
            let removed = self.turns.remove(0);
            self.bytes = self.bytes.saturating_sub(removed.bytes);
        }
    }
    pub fn recall(&self, seq: u64) -> Option<&TurnRecord> {
        self.turns.iter().find(|t| t.seq == seq)
    }
    pub fn checkpoint(&mut self) {
        self.checkpoint = self.turns.last().map(|t| t.seq);
    }
    pub fn checkpoint_seq(&self) -> Option<u64> {
        self.checkpoint
    }
    pub fn purge_all(&mut self) {
        self.turns.clear();
        self.bytes = 0;
        self.checkpoint = None;
    }
    pub fn len(&self) -> usize {
        self.turns.len()
    }
    pub fn is_empty(&self) -> bool {
        self.turns.is_empty()
    }
    pub fn bytes(&self) -> u64 {
        self.bytes
    }
}
