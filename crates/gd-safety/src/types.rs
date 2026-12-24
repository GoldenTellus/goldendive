use gd_protocol::Mode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    Confirm,
    Deny,
}

impl Verdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Verdict::Allow => "allow",
            Verdict::Confirm => "confirm",
            Verdict::Deny => "deny",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    ReadOnly,
    HardDeny,
    MustConfirm,
    RiskDecider,
    FastPath,
    Floor,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    pub verdict: Verdict,
    pub layer: Option<Layer>,
    pub reason: String,
    pub risk: Option<f32>,
}

impl Decision {
    pub fn allow(layer: Layer, reason: impl Into<String>) -> Self {
        Self {
            verdict: Verdict::Allow,
            layer: Some(layer),
            reason: reason.into(),
            risk: None,
        }
    }
    pub fn confirm(layer: Layer, reason: impl Into<String>, risk: Option<f32>) -> Self {
        Self {
            verdict: Verdict::Confirm,
            layer: Some(layer),
            reason: reason.into(),
            risk,
        }
    }
    pub fn deny(layer: Layer, reason: impl Into<String>) -> Self {
        Self {
            verdict: Verdict::Deny,
            layer: Some(layer),
            reason: reason.into(),
            risk: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Macos,
    Windows,
    Linux,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldInfo {
    pub role: String,
    pub label: String,
    pub is_plain_named: bool,
    pub is_password: bool,
}

impl Default for FieldInfo {
    fn default() -> Self {
        Self {
            role: "unknown".into(),
            label: String::new(),
            is_plain_named: false,
            is_password: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct GateContext {
    pub mode: Mode,
    pub readonly: bool,
    pub held_keys: Vec<String>,
    pub typed_line: String,
    pub platform: Platform,
    pub field: FieldInfo,
    pub target_label: Option<String>,
    pub dialog_text: Option<String>,
    pub focus_known: bool,
    /// Bundle id of the app the line goes to, when known (Return-in-editor rules).
    pub app: Option<String>,
    /// The typed line exceeded `TYPED_LINE_CAP`; Return must ask (upstream line_check).
    pub typed_overflow: bool,
}

impl Default for GateContext {
    fn default() -> Self {
        Self {
            mode: Mode::Background,
            readonly: false,
            held_keys: Vec::new(),
            typed_line: String::new(),
            platform: Platform::Macos,
            field: FieldInfo::default(),
            target_label: None,
            dialog_text: None,
            focus_known: true,
            app: None,
            typed_overflow: false,
        }
    }
}

/// Result supplied by the risk decider; timeouts/errors/malformed values all fail closed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DeciderOutcome {
    Score(f32),
    NoScore,
    TimedOut,
    Error,
    Invalid,
}

pub trait RiskDecider: Send + Sync {
    fn decide(&self, line: &str, ctx: &GateContext) -> DeciderOutcome;
}

pub const RISK_THRESHOLD: f32 = 0.6;

/// Baseline rule decider used when the configured decider times out or errors.
#[derive(Debug, Default, Clone, Copy)]
pub struct LocalDecider;

impl RiskDecider for LocalDecider {
    fn decide(&self, line: &str, _ctx: &GateContext) -> DeciderOutcome {
        let low = line.to_ascii_lowercase();
        let high = [
            "pay",
            "delete",
            "send",
            "password",
            "send message",
            "转账",
            "支付",
            "删除",
            "发送",
        ];
        if high.iter().any(|k| low.contains(k)) {
            DeciderOutcome::Score(0.95)
        } else {
            DeciderOutcome::Score(0.1)
        }
    }
}
