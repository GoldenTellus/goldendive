//! Bounded retry/backoff policy for idempotent retryable transport failures.

use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    /// Total attempts including the first one (minimum 1).
    pub max_attempts: u32,
    pub base_delay: Duration,
    pub max_delay: Duration,
    pub max_elapsed: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self::none()
    }
}

impl RetryPolicy {
    /// Disable automatic retries (safe default; callers opt in explicitly).
    pub fn none() -> Self {
        Self {
            max_attempts: 1,
            base_delay: Duration::ZERO,
            max_delay: Duration::ZERO,
            max_elapsed: Duration::ZERO,
        }
    }

    pub fn bounded(
        max_attempts: u32,
        base_delay: Duration,
        max_delay: Duration,
        max_elapsed: Duration,
    ) -> Self {
        Self {
            max_attempts: max_attempts.max(1),
            base_delay,
            max_delay: max_delay.max(base_delay),
            max_elapsed,
        }
    }

    /// Delay before the next attempt after `failed_attempt` (1-based), or `None`
    /// when the elapsed-time budget is exhausted.
    pub fn delay_for(&self, failed_attempt: u32, elapsed: Duration) -> Option<Duration> {
        if failed_attempt == 0 || self.max_attempts <= 1 {
            return None;
        }
        let shift = failed_attempt.saturating_sub(1).min(31);
        let factor = 1u32.checked_shl(shift).unwrap_or(u32::MAX);
        let mut delay = self.base_delay.saturating_mul(factor);
        if delay > self.max_delay {
            delay = self.max_delay;
        }
        if elapsed > self.max_elapsed {
            return None;
        }
        let remaining = self.max_elapsed - elapsed;
        if delay > remaining {
            None
        } else {
            Some(delay)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn none_disables_retries_and_bounded_grows_exponentially_with_cap() {
        assert_eq!(RetryPolicy::none().delay_for(1, Duration::ZERO), None);
        let p = RetryPolicy::bounded(
            5,
            Duration::from_millis(10),
            Duration::from_millis(25),
            Duration::from_secs(1),
        );
        assert_eq!(
            p.delay_for(1, Duration::ZERO),
            Some(Duration::from_millis(10))
        );
        assert_eq!(
            p.delay_for(2, Duration::ZERO),
            Some(Duration::from_millis(20))
        );
        assert_eq!(
            p.delay_for(3, Duration::ZERO),
            Some(Duration::from_millis(25))
        );
        assert_eq!(p.delay_for(4, Duration::from_millis(990)), None);
    }

    #[test]
    fn zero_delay_budget_is_respected() {
        let p = RetryPolicy::bounded(3, Duration::ZERO, Duration::ZERO, Duration::ZERO);
        assert_eq!(p.delay_for(1, Duration::ZERO), Some(Duration::ZERO));
        assert_eq!(p.delay_for(1, Duration::from_millis(1)), None);
        assert_eq!(
            RetryPolicy::bounded(0, Duration::ZERO, Duration::ZERO, Duration::ZERO).max_attempts,
            1
        );
    }
}
