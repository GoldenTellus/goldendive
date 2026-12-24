//! Core execution contracts and unified Action IR (ADR-0005, Phase 0 skeleton).
#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionEffect {
    Confirmed,
    Partial,
    Unverifiable,
    SuspectedNoop,
    Refused,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    pub plan_id: String,
    pub step_id: String,
    pub ok: bool,
    pub effect: ActionEffect,
    pub error_code: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FrameRef {
    pub seq: Option<u32>,
    pub capture_id: Option<String>,
    pub display: Option<u32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub scale: Option<f32>,
    pub ts: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoordSpace {
    Px,
    Norm1000,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Point {
        x: f32,
        y: f32,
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

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub step_id: String,
    pub op: String,
    pub target: Option<Target>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ActionPlan {
    pub plan_id: String,
    pub cursor: Option<String>,
    pub readonly: bool,
    pub frame: Option<FrameRef>,
    pub steps: Vec<Step>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn action_ir_skeleton_roundtrip_constructs() {
        let plan = ActionPlan {
            plan_id: "p1".into(),
            cursor: None,
            readonly: false,
            frame: Some(FrameRef {
                seq: Some(1),
                capture_id: Some("c1".into()),
                display: None,
                width: Some(1280),
                height: Some(800),
                scale: Some(2.0),
                ts: None,
            }),
            steps: vec![Step {
                step_id: "s1".into(),
                op: "pointer.click".into(),
                target: Some(Target::Point {
                    x: 10.0,
                    y: 20.0,
                    space: CoordSpace::Px,
                }),
            }],
        };
        assert_eq!(plan.steps[0].op, "pointer.click");
        let r = Receipt {
            plan_id: plan.plan_id.clone(),
            step_id: "s1".into(),
            ok: true,
            effect: ActionEffect::Confirmed,
            error_code: None,
        };
        assert_eq!(r.effect, ActionEffect::Confirmed);
    }
}
