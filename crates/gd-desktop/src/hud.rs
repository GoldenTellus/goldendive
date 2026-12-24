#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudPhase {
    Idle,
    Running,
    Queued,
    Finished,
    Failed,
}

impl HudPhase {
    pub fn can_close_on_outside_click(self) -> bool {
        matches!(self, HudPhase::Idle)
    }
    pub fn is_active(self) -> bool {
        matches!(self, HudPhase::Running | HudPhase::Queued)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hud_phase_helpers() {
        assert!(HudPhase::Idle.can_close_on_outside_click());
        assert!(!HudPhase::Running.can_close_on_outside_click());
        assert!(HudPhase::Running.is_active());
        assert!(HudPhase::Queued.is_active());
        assert!(!HudPhase::Finished.is_active());
        assert!(!HudPhase::Failed.is_active());
    }
}
