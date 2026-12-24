//! SafetyGate contracts (Phase 0 skeleton; rule engine lands in PR3).
#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    Confirm,
    Deny,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateContext {
    pub mode: crate::ModeView,
    pub readonly: bool,
    pub held_keys: Vec<String>,
    pub typed_line: String,
}

/// Minimal structural view used by the skeleton; replaced by `gd-protocol::Mode` in PR2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeView {
    Guide,
    DryRun,
    Background,
    Drive,
}

pub trait RiskDecider: Send + Sync {
    fn score(&self, command: &str) -> Option<f32>;
}

/// Placeholder gate that fails closed until the real four-layer engine lands.
pub struct SafetyGate;

impl SafetyGate {
    pub fn evaluate(_command: &str, _ctx: &GateContext) -> Verdict {
        // Skeleton: fail closed; do not use for runtime decisions.
        Verdict::Confirm
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn skeleton_gate_fails_closed() {
        let ctx = GateContext {
            mode: ModeView::DryRun,
            readonly: false,
            held_keys: vec![],
            typed_line: String::new(),
        };
        assert_eq!(SafetyGate::evaluate("click 1 2", &ctx), Verdict::Confirm);
    }
}
