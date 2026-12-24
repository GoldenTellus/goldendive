use serde::{Deserialize, Serialize};

/// 4 modes in `goldendive.protocol.v1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Mode {
    #[serde(rename = "dry-run")]
    DryRun,
    #[serde(rename = "background")]
    Background,
    #[serde(rename = "drive")]
    Drive,
    #[serde(rename = "guide")]
    Guide,
}

impl Mode {
    pub const ALL: [Mode; 4] = [Mode::DryRun, Mode::Background, Mode::Drive, Mode::Guide];
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::DryRun => "dry-run",
            Mode::Background => "background",
            Mode::Drive => "drive",
            Mode::Guide => "guide",
        }
    }
}

/// Capability negotiation view: 21 schema baseline + macOS optional 2.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CapabilitySet {
    pub names: Vec<String>,
}

impl CapabilitySet {
    pub fn new(names: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            names: names.into_iter().map(Into::into).collect(),
        }
    }
    pub fn contains(&self, name: &str) -> bool {
        self.names.iter().any(|n| n == name)
    }
    pub fn is_valid(&self) -> bool {
        self.names.iter().all(|n| {
            crate::schema::BASE_CAPABILITIES.contains(&n.as_str())
                || crate::schema::MACOS_OPTIONAL_CAPABILITIES.contains(&n.as_str())
        })
    }
}

/// 15 client error codes from the frozen schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ClientError {
    #[serde(rename = "stale_target")]
    StaleTarget,
    #[serde(rename = "stale_context")]
    StaleContext,
    #[serde(rename = "readonly_mode")]
    ReadonlyMode,
    #[serde(rename = "strategy_frame_advanced")]
    StrategyFrameAdvanced,
    #[serde(rename = "read_only_display")]
    ReadOnlyDisplay,
    #[serde(rename = "no_frame_mapping")]
    NoFrameMapping,
    #[serde(rename = "no_target_app")]
    NoTargetApp,
    #[serde(rename = "off_target_window")]
    OffTargetWindow,
    #[serde(rename = "off_target_element")]
    OffTargetElement,
    #[serde(rename = "element_disabled")]
    ElementDisabled,
    #[serde(rename = "background_focus")]
    BackgroundFocus,
    #[serde(rename = "bad_command")]
    BadCommand,
    #[serde(rename = "draw_limit")]
    DrawLimit,
    #[serde(rename = "draw_secure_field")]
    DrawSecureField,
    #[serde(rename = "draw_paused")]
    DrawPaused,
}

impl ClientError {
    pub const ALL: [ClientError; 15] = [
        ClientError::StaleTarget,
        ClientError::StaleContext,
        ClientError::ReadonlyMode,
        ClientError::StrategyFrameAdvanced,
        ClientError::ReadOnlyDisplay,
        ClientError::NoFrameMapping,
        ClientError::NoTargetApp,
        ClientError::OffTargetWindow,
        ClientError::OffTargetElement,
        ClientError::ElementDisabled,
        ClientError::BackgroundFocus,
        ClientError::BadCommand,
        ClientError::DrawLimit,
        ClientError::DrawSecureField,
        ClientError::DrawPaused,
    ];
    pub fn as_str(self) -> &'static str {
        match self {
            ClientError::StaleTarget => "stale_target",
            ClientError::StaleContext => "stale_context",
            ClientError::ReadonlyMode => "readonly_mode",
            ClientError::StrategyFrameAdvanced => "strategy_frame_advanced",
            ClientError::ReadOnlyDisplay => "read_only_display",
            ClientError::NoFrameMapping => "no_frame_mapping",
            ClientError::NoTargetApp => "no_target_app",
            ClientError::OffTargetWindow => "off_target_window",
            ClientError::OffTargetElement => "off_target_element",
            ClientError::ElementDisabled => "element_disabled",
            ClientError::BackgroundFocus => "background_focus",
            ClientError::BadCommand => "bad_command",
            ClientError::DrawLimit => "draw_limit",
            ClientError::DrawSecureField => "draw_secure_field",
            ClientError::DrawPaused => "draw_paused",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorEvent {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speech_fallback: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_end_id: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn modes_match_schema() {
        let schema: serde_json::Value = serde_json::from_str(crate::schema::SCHEMA_JSON).unwrap();
        let mut a: Vec<String> = Mode::ALL.iter().map(|m| m.as_str().into()).collect();
        let mut b: Vec<String> = schema["x-modes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().into())
            .collect();
        a.sort();
        b.sort();
        assert_eq!(a, b);
    }
    #[test]
    fn client_errors_match_schema() {
        let schema: serde_json::Value = serde_json::from_str(crate::schema::SCHEMA_JSON).unwrap();
        let mut a: Vec<String> = ClientError::ALL.iter().map(|e| e.as_str().into()).collect();
        let mut b: Vec<String> = schema["x-client-errors"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().into())
            .collect();
        a.sort();
        b.sort();
        assert_eq!(a, b);
    }
    #[test]
    fn capability_set_validates() {
        assert!(CapabilitySet::new(["draw", "ax.query", "ax.controls"]).is_valid());
        assert!(!CapabilitySet::new(["unknown.capability"]).is_valid());
    }
}
