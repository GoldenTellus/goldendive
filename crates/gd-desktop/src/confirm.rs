#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmOutcome {
    Pending,
    Approved,
    Denied,
    TimedOut,
    Withdrawn,
}

/// Confirmation countdown state (UI default 3s; API can set up to 60s/300s).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfirmTimer {
    pub remaining_ms: u64,
    pub total_ms: u64,
    pub hover_paused: bool,
    pub manual_only: bool,
    pub outcome: ConfirmOutcome,
}

impl ConfirmTimer {
    /// UI default 3s (clamped 1–10s); API callers pass explicit total_ms.
    pub fn new_ui(seconds: u64, manual_only: bool) -> Self {
        let secs = seconds.clamp(1, 10);
        Self {
            remaining_ms: secs * 1000,
            total_ms: secs * 1000,
            hover_paused: false,
            manual_only,
            outcome: ConfirmOutcome::Pending,
        }
    }
    pub fn new_api(countdown_s: u64, manual_only: bool) -> Self {
        let ms = countdown_s.saturating_mul(1000);
        Self {
            remaining_ms: ms,
            total_ms: ms,
            hover_paused: false,
            manual_only,
            outcome: ConfirmOutcome::Pending,
        }
    }
    pub fn set_hover(&mut self, hovered: bool) {
        if !self.manual_only {
            self.hover_paused = hovered;
        }
    }
    pub fn tick(&mut self, elapsed_ms: u64) -> ConfirmOutcome {
        if self.outcome != ConfirmOutcome::Pending {
            return self.outcome;
        }
        if !self.hover_paused {
            self.remaining_ms = self.remaining_ms.saturating_sub(elapsed_ms);
            if self.remaining_ms == 0 {
                self.outcome = ConfirmOutcome::TimedOut;
            }
        }
        self.outcome
    }
    pub fn approve(&mut self) -> bool {
        if self.outcome == ConfirmOutcome::Pending && self.remaining_ms > 0 {
            self.outcome = ConfirmOutcome::Approved;
            true
        } else {
            false
        }
    }
    pub fn deny(&mut self) {
        if self.outcome == ConfirmOutcome::Pending {
            self.outcome = ConfirmOutcome::Denied;
        }
    }
    pub fn withdraw(&mut self) {
        if self.outcome == ConfirmOutcome::Pending {
            self.outcome = ConfirmOutcome::Withdrawn;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ui_default_is_three_seconds_and_clamped() {
        assert_eq!(ConfirmTimer::new_ui(3, false).total_ms, 3_000);
        assert_eq!(ConfirmTimer::new_ui(0, false).total_ms, 1_000);
        assert_eq!(ConfirmTimer::new_ui(50, false).total_ms, 10_000);
        assert_eq!(ConfirmTimer::new_api(60, false).total_ms, 60_000);
    }
    #[test]
    fn hover_pauses_unless_manual_only_and_timeout_denies() {
        let mut t = ConfirmTimer::new_ui(3, false);
        t.set_hover(true);
        assert_eq!(t.tick(5_000), ConfirmOutcome::Pending);
        t.set_hover(false);
        assert_eq!(t.tick(2_000), ConfirmOutcome::Pending);
        assert_eq!(t.tick(1_000), ConfirmOutcome::TimedOut);
        assert!(!t.approve());

        let mut m = ConfirmTimer::new_ui(3, true);
        m.set_hover(true);
        assert!(!m.hover_paused);
        assert_eq!(m.tick(3_000), ConfirmOutcome::TimedOut);
    }
    #[test]
    fn approve_deny_withdraw_only_while_pending() {
        let mut t = ConfirmTimer::new_api(60, false);
        assert!(t.approve());
        assert_eq!(t.outcome, ConfirmOutcome::Approved);
        let mut d = ConfirmTimer::new_api(60, false);
        d.deny();
        assert_eq!(d.outcome, ConfirmOutcome::Denied);
        let mut w = ConfirmTimer::new_api(60, false);
        w.withdraw();
        assert_eq!(w.outcome, ConfirmOutcome::Withdrawn);
    }
}
