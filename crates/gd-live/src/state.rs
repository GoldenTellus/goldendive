#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LivePhase {
    Idle,
    Connecting,
    Streaming,
    Playing,
    Acting,
    Reconnecting,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveSessionState {
    phase: LivePhase,
    reconnect_attempts: u8,
    last_stable_at_ms: Option<u64>,
}

impl Default for LiveSessionState {
    fn default() -> Self {
        Self {
            phase: LivePhase::Idle,
            reconnect_attempts: 0,
            last_stable_at_ms: None,
        }
    }
}

impl LiveSessionState {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn phase(&self) -> LivePhase {
        self.phase
    }
    pub fn attempts(&self) -> u8 {
        self.reconnect_attempts
    }
    pub fn connect(&mut self) -> bool {
        if self.phase == LivePhase::Stopped {
            return false;
        }
        self.phase = LivePhase::Connecting;
        true
    }
    pub fn connected(&mut self) {
        self.phase = LivePhase::Streaming;
        self.reconnect_attempts = 0;
    }
    pub fn play(&mut self) {
        if self.phase == LivePhase::Streaming || self.phase == LivePhase::Acting {
            self.phase = LivePhase::Playing;
        }
    }
    pub fn act(&mut self) {
        if matches!(self.phase, LivePhase::Streaming | LivePhase::Playing) {
            self.phase = LivePhase::Acting;
        }
    }
    pub fn dropped(&mut self) -> bool {
        if self.phase == LivePhase::Stopped {
            return false;
        }
        self.reconnect_attempts = self.reconnect_attempts.saturating_add(1);
        self.phase = LivePhase::Reconnecting;
        true
    }
    /// Stable for 30s resets the reconnect attempt counter.
    pub fn note_stable(&mut self, now_ms: u64) {
        if let Some(prev) = self.last_stable_at_ms {
            if now_ms.saturating_sub(prev) >= 30_000 {
                self.reconnect_attempts = 0;
            }
        }
        self.last_stable_at_ms = Some(now_ms);
    }
    pub fn stop(&mut self) {
        self.phase = LivePhase::Stopped;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn phases_transition_and_reconnect_counts() {
        let mut s = LiveSessionState::new();
        assert!(s.connect());
        s.connected();
        assert_eq!(s.phase(), LivePhase::Streaming);
        s.play();
        assert_eq!(s.phase(), LivePhase::Playing);
        s.act();
        assert_eq!(s.phase(), LivePhase::Acting);
        assert!(s.dropped());
        assert_eq!(s.phase(), LivePhase::Reconnecting);
        assert_eq!(s.attempts(), 1);
        s.connected();
        assert_eq!(s.attempts(), 0);
        s.stop();
        assert_eq!(s.phase(), LivePhase::Stopped);
        assert!(!s.connect());
        assert!(!s.dropped());
    }
    #[test]
    fn stable_30s_resets_attempts() {
        let mut s = LiveSessionState::new();
        s.dropped();
        s.dropped();
        assert_eq!(s.attempts(), 2);
        s.note_stable(1_000);
        s.note_stable(31_000);
        assert_eq!(s.attempts(), 0);
        s.dropped();
        assert_eq!(s.attempts(), 1);
    }
}
