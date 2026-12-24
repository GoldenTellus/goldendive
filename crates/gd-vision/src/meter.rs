#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TokenMeter {
    pub used: u64,
    pub limit: Option<u64>,
}

impl TokenMeter {
    pub fn new(limit: Option<u64>) -> Self {
        Self { used: 0, limit }
    }
    pub fn record(&mut self, tokens: u64) {
        self.used = self.used.saturating_add(tokens);
    }
    pub fn remaining(&self) -> Option<u64> {
        self.limit.map(|l| l.saturating_sub(self.used))
    }
    pub fn over_limit(&self) -> bool {
        self.limit.is_some_and(|l| self.used > l)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tracks_usage_and_limit() {
        let mut m = TokenMeter::new(Some(1000));
        m.record(400);
        assert_eq!(m.remaining(), Some(600));
        assert!(!m.over_limit());
        m.record(700);
        assert!(m.over_limit());
        assert_eq!(m.remaining(), Some(0));
        let mut unlimited = TokenMeter::default();
        unlimited.record(10);
        assert_eq!(unlimited.remaining(), None);
    }
}
