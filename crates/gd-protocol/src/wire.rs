use serde::{Deserialize, Serialize};

/// Optional IR and evidence fields are additive v1 extensions per ADR-0005.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WireCommand {
    pub cmd_id: String,
    pub line: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seq: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_seq: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_ts: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub epoch: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elapsed_credit_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub readonly_mode: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ax_only: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub single_window: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_click: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub private_click_seq: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open_folder: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ir: Option<serde_json::Value>,
}

/// ActionResult 5-state effect (OpenSkydive action-result.js, ADR-0005).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommandEffect {
    #[serde(rename = "confirmed")]
    Confirmed,
    #[serde(rename = "partial")]
    Partial,
    #[serde(rename = "unverifiable")]
    Unverifiable,
    #[serde(rename = "suspected_noop")]
    SuspectedNoop,
    #[serde(rename = "refused")]
    Refused,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommandResult {
    pub cmd_id: String,
    pub ok: bool,
    pub at: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub observed: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effect: Option<CommandEffect>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step_id: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wire_command_omits_none_and_roundtrips() {
        let c = WireCommand {
            cmd_id: "1".into(),
            line: "click 10 20".into(),
            mode: Some("background".into()),
            target: None,
            element: None,
            seq: Some(3),
            frame_seq: Some(3),
            frame_ts: None,
            epoch: None,
            elapsed_credit_ms: None,
            readonly_mode: None,
            ax_only: None,
            single_window: None,
            after_click: None,
            private_click_seq: None,
            open_folder: None,
            image: None,
            plan_id: Some("p1".into()),
            cursor: None,
            ir: None,
        };
        let s = serde_json::to_string(&c).unwrap();
        assert!(!s.contains("after_click"));
        let back: WireCommand = serde_json::from_str(&s).unwrap();
        assert_eq!(back, c);
    }
    #[test]
    fn command_result_effect_roundtrips() {
        let r = CommandResult {
            cmd_id: "1".into(),
            ok: true,
            at: 1.5,
            error: None,
            observed: None,
            effect: Some(CommandEffect::Unverifiable),
            route: Some("dry-run".into()),
            hint: None,
            error_code: None,
            plan_id: None,
            step_id: None,
        };
        let s = serde_json::to_string(&r).unwrap();
        assert!(s.contains("unverifiable"));
        let back: CommandResult = serde_json::from_str(&s).unwrap();
        assert_eq!(back, r);
    }
}
