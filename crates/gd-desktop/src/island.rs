#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandPhase {
    Hidden,
    Invitation,
    Ready,
    Typing,
    Listening,
    Processing,
    Working,
    Approval,
    Reply,
    Finished,
    Problem,
}

impl IslandPhase {
    pub const ALL: [IslandPhase; 11] = [
        Self::Hidden,
        Self::Invitation,
        Self::Ready,
        Self::Typing,
        Self::Listening,
        Self::Processing,
        Self::Working,
        Self::Approval,
        Self::Reply,
        Self::Finished,
        Self::Problem,
    ];
    /// Auto-timeout in ms (0 means no auto-timeout).
    pub fn timeout_ms(self) -> u64 {
        match self {
            Self::Invitation => 9_000,
            Self::Ready => 12_000,
            Self::Finished => 2_400,
            Self::Reply => 14_000,
            Self::Listening => 6_000,
            _ => 0,
        }
    }
    pub fn can_become_key(self) -> bool {
        matches!(self, Self::Typing | Self::Approval)
    }
    /// Higher priority wins when refreshing the island; ties resolved by enum order.
    pub fn priority(self) -> u8 {
        match self {
            Self::Approval => 9,
            Self::Invitation => 8,
            Self::Listening => 7,
            Self::Typing => 6,
            Self::Problem => 5,
            Self::Processing | Self::Working | Self::Reply => 4,
            Self::Finished | Self::Ready => 3,
            Self::Hidden => 0,
        }
    }
    pub fn pick_highest(candidates: &[IslandPhase]) -> IslandPhase {
        candidates
            .iter()
            .copied()
            .max_by_key(|p| p.priority())
            .unwrap_or(IslandPhase::Hidden)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn island_has_eleven_states_and_expected_timeouts() {
        assert_eq!(IslandPhase::ALL.len(), 11);
        assert_eq!(IslandPhase::Invitation.timeout_ms(), 9_000);
        assert_eq!(IslandPhase::Ready.timeout_ms(), 12_000);
        assert_eq!(IslandPhase::Finished.timeout_ms(), 2_400);
        assert_eq!(IslandPhase::Reply.timeout_ms(), 14_000);
        assert_eq!(IslandPhase::Listening.timeout_ms(), 6_000);
        assert_eq!(IslandPhase::Working.timeout_ms(), 0);
        assert!(IslandPhase::Typing.can_become_key());
        assert!(!IslandPhase::Listening.can_become_key());
    }
    #[test]
    fn priority_selects_decision_over_invitation_and_listening() {
        let picked = IslandPhase::pick_highest(&[
            IslandPhase::Listening,
            IslandPhase::Invitation,
            IslandPhase::Approval,
            IslandPhase::Working,
        ]);
        assert_eq!(picked, IslandPhase::Approval);
        assert_eq!(IslandPhase::pick_highest(&[]), IslandPhase::Hidden);
        assert_eq!(
            IslandPhase::pick_highest(&[IslandPhase::Typing, IslandPhase::Invitation]),
            IslandPhase::Invitation
        );
    }
}
