use crate::judge::Verdict;

#[derive(Debug, Clone)]
pub struct Verifier {
    asks: u8,
    verdicts: u8,
    max_asks: u8,
    max_verdicts: u8,
    last: Option<Verdict>,
}

impl Default for Verifier {
    fn default() -> Self {
        Self {
            asks: 0,
            verdicts: 0,
            max_asks: 2,
            max_verdicts: 2,
            last: None,
        }
    }
}

impl Verifier {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn can_ask(&self) -> bool {
        self.asks < self.max_asks
    }
    pub fn record_ask(&mut self) -> bool {
        if self.can_ask() {
            self.asks += 1;
            true
        } else {
            false
        }
    }
    pub fn can_review(&self) -> bool {
        self.verdicts < self.max_verdicts
    }
    pub fn record_verdict(&mut self, verdict: Verdict) -> bool {
        if !self.can_review() {
            return false;
        }
        self.verdicts += 1;
        self.last = Some(verdict);
        true
    }
    pub fn last_verdict(&self) -> Option<Verdict> {
        self.last
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn caps_asks_and_verdicts_at_two() {
        let mut v = Verifier::new();
        assert!(v.record_ask());
        assert!(v.record_ask());
        assert!(!v.record_ask());
        assert!(!v.can_ask());
        assert!(v.record_verdict(Verdict::Unknown));
        assert!(v.record_verdict(Verdict::Done));
        assert!(!v.record_verdict(Verdict::NotDone));
        assert_eq!(v.last_verdict(), Some(Verdict::Done));
    }
}
