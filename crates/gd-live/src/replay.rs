#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplayConfig {
    pub enabled: bool,
    pub max_events: u64,
    pub max_bytes: u64,
}

impl Default for ReplayConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            max_events: 100_000,
            max_bytes: 256 * 1024 * 1024,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ReplayRecorder {
    cfg: ReplayConfig,
    events: u64,
    bytes: u64,
    stopped: bool,
}

impl ReplayRecorder {
    pub fn new(cfg: ReplayConfig) -> Self {
        Self {
            cfg,
            events: 0,
            bytes: 0,
            stopped: false,
        }
    }
    pub fn enabled(&self) -> bool {
        self.cfg.enabled && !self.stopped
    }
    /// Record one event; returns false if disabled or over limit (stops recording).
    pub fn record(&mut self, bytes: u64) -> bool {
        if !self.enabled() {
            return false;
        }
        if self.events + 1 > self.cfg.max_events
            || self.bytes.saturating_add(bytes) > self.cfg.max_bytes
        {
            self.stopped = true;
            return false;
        }
        self.events += 1;
        self.bytes = self.bytes.saturating_add(bytes);
        true
    }
    pub fn events(&self) -> u64 {
        self.events
    }
    pub fn bytes(&self) -> u64 {
        self.bytes
    }
    pub fn stop(&mut self) {
        self.stopped = true;
    }
    pub fn is_stopped(&self) -> bool {
        self.stopped
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replay_is_opt_in_and_capped() {
        let mut off = ReplayRecorder::new(ReplayConfig::default());
        assert!(!off.enabled());
        assert!(!off.record(10));
        let mut on = ReplayRecorder::new(ReplayConfig {
            enabled: true,
            max_events: 2,
            max_bytes: 100,
        });
        assert!(on.record(40));
        assert!(on.record(40));
        assert!(!on.record(40));
        assert!(on.is_stopped());
        assert_eq!(on.events(), 2);
        assert_eq!(on.bytes(), 80);
    }
}
