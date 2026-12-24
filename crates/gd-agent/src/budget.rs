use gd_model::Speed;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunLimits {
    pub max_turns: u8,
    pub stall_turns: u8,
    pub cycle_len: usize,
    pub cycle_repeats: u8,
    pub skip_closing: bool,
    pub merge_steps: bool,
}

impl RunLimits {
    pub fn from_speed(speed: Speed) -> Self {
        Self {
            max_turns: speed.max_turns(),
            stall_turns: 5,
            cycle_len: 12,
            cycle_repeats: 3,
            skip_closing: true,
            merge_steps: true,
        }
    }
}

impl Default for RunLimits {
    fn default() -> Self {
        Self::from_speed(Speed::Fast)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetState {
    Continue,
    Stall,
    Cycle,
    TurnLimit,
}

/// Tracks turns, stall/cycle signatures and the hard turn cap.
#[derive(Debug, Clone)]
pub struct AgentBudget {
    limits: RunLimits,
    turns: u8,
    repeats_without_progress: u8,
    recent: Vec<String>,
    cycle_hits: u8,
}

impl AgentBudget {
    pub fn new(limits: RunLimits) -> Self {
        Self {
            limits,
            turns: 0,
            repeats_without_progress: 0,
            recent: Vec::new(),
            cycle_hits: 0,
        }
    }
    pub fn turns_used(&self) -> u8 {
        self.turns
    }
    /// Record one turn. `signature` is the normalized action signature (None means progress).
    pub fn record_turn(&mut self, signature: Option<&str>) -> BudgetState {
        self.turns = self.turns.saturating_add(1);
        if self.turns >= self.limits.max_turns {
            return BudgetState::TurnLimit;
        }
        let Some(sig) = signature else {
            self.repeats_without_progress = 0;
            self.recent.clear();
            self.cycle_hits = 0;
            return BudgetState::Continue;
        };
        self.repeats_without_progress = self.repeats_without_progress.saturating_add(1);
        if self.limits.stall_turns > 0 && self.repeats_without_progress >= self.limits.stall_turns {
            return BudgetState::Stall;
        }
        self.recent.push(sig.to_string());
        if self.recent.len() >= self.limits.cycle_len {
            let tail = &self.recent[self.recent.len() - self.limits.cycle_len..];
            let first = &self.recent[self.recent.len() - self.limits.cycle_len * 2..].to_vec();
            let _ = first;
            if tail.iter().all(|s| s == &tail[0]) {
                self.cycle_hits = self.cycle_hits.saturating_add(1);
            }
        }
        if self.cycle_hits >= self.limits.cycle_repeats {
            return BudgetState::Cycle;
        }
        if self.recent.len() > self.limits.cycle_len * 4 {
            self.recent
                .drain(0..self.recent.len() - self.limits.cycle_len * 4);
        }
        BudgetState::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn speed_limits_and_stall() {
        let mut b = AgentBudget::new(RunLimits::from_speed(Speed::Fast));
        for _ in 0..4 {
            assert_eq!(b.record_turn(Some("click 1 2")), BudgetState::Continue);
        }
        assert_eq!(b.record_turn(Some("click 1 2")), BudgetState::Stall);
        assert_eq!(b.record_turn(None), BudgetState::Continue);
    }
    #[test]
    fn turn_limit_respected() {
        let mut limits = RunLimits::from_speed(Speed::Fast);
        limits.max_turns = 3;
        let mut b = AgentBudget::new(limits);
        assert_eq!(b.record_turn(None), BudgetState::Continue);
        assert_eq!(b.record_turn(None), BudgetState::Continue);
        assert_eq!(b.record_turn(None), BudgetState::TurnLimit);
    }
}
