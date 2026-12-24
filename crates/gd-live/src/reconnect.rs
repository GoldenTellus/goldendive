/// Reconnect backoff sequence 1,2,4,8,16,32s capped at 32s; stable 30s resets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReconnectPolicy {
    pub base_ms: u64,
    pub max_ms: u64,
    pub stable_reset_ms: u64,
    pub attempts: u8,
    pub last_stable_at_ms: Option<u64>,
}

impl Default for ReconnectPolicy {
    fn default() -> Self {
        Self {
            base_ms: 1_000,
            max_ms: 32_000,
            stable_reset_ms: 30_000,
            attempts: 0,
            last_stable_at_ms: None,
        }
    }
}

impl ReconnectPolicy {
    pub fn new() -> Self {
        Self::default()
    }
    /// Returns the delay for the next attempt and increments attempts.
    pub fn next_delay(&mut self) -> u64 {
        let delay = next_backoff_ms(self.attempts as u32, self.base_ms, self.max_ms);
        self.attempts = self.attempts.saturating_add(1);
        delay
    }
    pub fn reset(&mut self) {
        self.attempts = 0;
    }
    pub fn note_stable(&mut self, now_ms: u64) {
        if let Some(prev) = self.last_stable_at_ms {
            if now_ms.saturating_sub(prev) >= self.stable_reset_ms {
                self.attempts = 0;
            }
        }
        self.last_stable_at_ms = Some(now_ms);
    }
}

pub fn next_backoff_ms(attempt: u32, base_ms: u64, max_ms: u64) -> u64 {
    let shift = attempt.min(63);
    let factor = 1u64.checked_shl(shift).unwrap_or(u64::MAX);
    base_ms.saturating_mul(factor).min(max_ms)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exponential_backoff_sequence_caps_at_32s() {
        let mut p = ReconnectPolicy::new();
        let delays: Vec<u64> = (0..8).map(|_| p.next_delay()).collect();
        assert_eq!(
            delays,
            vec![1_000, 2_000, 4_000, 8_000, 16_000, 32_000, 32_000, 32_000]
        );
    }
    #[test]
    fn stable_window_resets_attempts() {
        let mut p = ReconnectPolicy::new();
        p.next_delay();
        p.next_delay();
        assert_eq!(p.attempts, 2);
        p.note_stable(0);
        p.note_stable(30_000);
        assert_eq!(p.attempts, 0);
        assert_eq!(p.next_delay(), 1_000);
    }
}
