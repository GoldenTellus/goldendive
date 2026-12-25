use gd_protocol::{CommandEffect, Mode};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub type ActionEffect = CommandEffect;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Receipt {
    pub plan_id: String,
    pub step_id: Option<String>,
    pub cmd_id: Option<String>,
    pub ok: bool,
    pub effect: ActionEffect,
    pub route: Option<String>,
    pub evidence: Option<Value>,
    pub hint: Option<String>,
    pub error_code: Option<String>,
    pub at: Option<f64>,
}

impl Receipt {
    pub fn confirmed(plan_id: impl Into<String>, step_id: impl Into<String>) -> Self {
        Self {
            plan_id: plan_id.into(),
            step_id: Some(step_id.into()),
            cmd_id: None,
            ok: true,
            effect: ActionEffect::Confirmed,
            route: None,
            evidence: None,
            hint: None,
            error_code: None,
            at: None,
        }
    }
    pub fn unverifiable(
        plan_id: impl Into<String>,
        step_id: impl Into<String>,
        route: impl Into<String>,
    ) -> Self {
        Self {
            route: Some(route.into()),
            ..Self::confirmed(plan_id, step_id)
        }
        .with_effect(ActionEffect::Unverifiable)
    }
    pub fn refused(
        plan_id: impl Into<String>,
        step_id: impl Into<String>,
        error_code: impl Into<String>,
    ) -> Self {
        Self {
            ok: false,
            error_code: Some(error_code.into()),
            ..Self::confirmed(plan_id, step_id).with_effect(ActionEffect::Refused)
        }
    }
    pub fn with_effect(mut self, effect: ActionEffect) -> Self {
        self.effect = effect;
        self
    }
    pub fn with_route(mut self, route: impl Into<String>) -> Self {
        self.route = Some(route.into());
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameRef {
    pub seq: Option<u32>,
    pub capture_id: Option<String>,
    pub display: Option<u32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub scale: Option<f32>,
    pub ts: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoordSpace {
    Px,
    Norm1000,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Target {
    Point {
        x: f32,
        y: f32,
        space: CoordSpace,
    },
    Region {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        space: CoordSpace,
    },
    Element {
        snapshot_id: String,
        index: u32,
    },
    App {
        app: String,
    },
    Secret {
        site: String,
        account: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Condition {
    AxContains(String),
    AxAbsent(String),
    ScreenChanged,
    Vision(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub step_id: String,
    pub op: String,
    pub target: Option<Target>,
    pub args: Value,
    /// Optional per-step timeout in milliseconds (1..=600_000); overrides plan wait defaults.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
}

impl Step {
    pub fn new(step_id: impl Into<String>, op: impl Into<String>) -> Self {
        Self {
            step_id: step_id.into(),
            op: op.into(),
            target: None,
            args: Value::Null,
            timeout_ms: None,
        }
    }
    pub fn with_target(mut self, target: Target) -> Self {
        self.target = Some(target);
        self
    }
    pub fn with_args(mut self, args: Value) -> Self {
        self.args = args;
        self
    }
    pub fn with_timeout_ms(mut self, timeout_ms: u64) -> Self {
        self.timeout_ms = Some(timeout_ms);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionPlan {
    pub plan_id: String,
    pub cursor: Option<String>,
    pub mode: Mode,
    pub readonly: bool,
    pub app: Option<String>,
    pub frame: Option<FrameRef>,
    pub epoch: Option<u32>,
    pub steps: Vec<Step>,
    pub until: Option<Condition>,
    pub timeout_ms: Option<u64>,
    /// Plan-level metadata preserved across adapters (never secrets; bounded by callers).
    #[serde(default)]
    pub policy: Value,
}

impl ActionPlan {
    pub fn new(plan_id: impl Into<String>, mode: Mode, steps: Vec<Step>) -> Self {
        Self {
            plan_id: plan_id.into(),
            cursor: None,
            mode,
            readonly: false,
            app: None,
            frame: None,
            epoch: None,
            steps,
            until: None,
            timeout_ms: None,
            policy: Value::Null,
        }
    }
    pub fn with_app(mut self, app: impl Into<String>) -> Self {
        self.app = Some(app.into());
        self
    }
    pub fn with_frame(mut self, frame: FrameRef) -> Self {
        self.frame = Some(frame);
        self
    }
    pub fn with_policy(mut self, policy: Value) -> Self {
        self.policy = policy;
        self
    }
}

/// `act_together`: 2–5 plans with named cursors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanGroup {
    pub plans: Vec<ActionPlan>,
}

impl PlanGroup {
    pub fn new(plans: Vec<ActionPlan>) -> Result<Self, &'static str> {
        if !(2..=5).contains(&plans.len()) {
            return Err("plans must contain 2-5 act plans");
        }
        let mut cursors = std::collections::HashSet::new();
        for plan in &plans {
            let cursor = plan.cursor.as_deref().unwrap_or("").trim();
            if cursor.is_empty() {
                return Err("each plan needs a non-empty cursor name");
            }
            if !cursors.insert(cursor) {
                return Err("each plan needs a unique cursor name");
            }
        }
        Ok(Self { plans })
    }
}

const GUIDE_PREFIXES: &[&str] = &[
    "say",
    "done",
    "note",
    "task",
    "wait",
    "inspect",
    "point",
    "draw",
    "clear",
    "erase",
    "answer",
    "overlay",
    "control",
    "memory.note",
];
const READONLY_PREFIXES: &[&str] = &[
    "say",
    "done",
    "note",
    "task",
    "wait",
    "inspect",
    "point",
    "draw",
    "clear",
    "erase",
    "answer",
    "overlay",
    "control",
    "memory.note",
    "observe",
    "vision",
];

fn matches_prefix(op: &str, prefixes: &[&str]) -> bool {
    prefixes
        .iter()
        .any(|p| op == *p || op.starts_with(&format!("{p}.")) || op.starts_with(&format!("{p}_")))
}

pub fn is_guide_allowed(op: &str) -> bool {
    matches_prefix(op, GUIDE_PREFIXES)
}

pub fn is_readonly_op(op: &str) -> bool {
    matches_prefix(op, READONLY_PREFIXES)
}

pub fn is_mutating_op(op: &str) -> bool {
    !is_readonly_op(op)
}
