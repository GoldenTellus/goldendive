//! Read-only HTTP control-plane health payload (`GET /health`, `GET /status`).
use serde_json::{json, Value};

use crate::server::{DEFAULT_PROTOCOL_VERSION, SERVER_NAME, SERVER_VERSION};

/// Static, secret-free summary exposed by the local control plane.
#[derive(Debug, Clone, PartialEq)]
pub struct HealthInfo {
    pub model: Option<String>,
    pub lanes: Vec<String>,
    pub ax_trusted: bool,
    pub osa: bool,
    pub anti_detect: Value,
}

impl Default for HealthInfo {
    fn default() -> Self {
        Self {
            model: None,
            lanes: Vec::new(),
            ax_trusted: false,
            osa: false,
            anti_detect: json!({"enabled": false}),
        }
    }
}

impl HealthInfo {
    pub fn with_model(mut self, model: impl Into<String>) -> Self {
        self.model = Some(model.into());
        self
    }

    pub fn with_lanes(mut self, lanes: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.lanes = lanes.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_ax_trusted(mut self, trusted: bool) -> Self {
        self.ax_trusted = trusted;
        self
    }

    pub fn with_osa(mut self, osa: bool) -> Self {
        self.osa = osa;
        self
    }

    pub fn with_anti_detect(mut self, anti_detect: Value) -> Self {
        self.anti_detect = anti_detect;
        self
    }

    /// Build the health JSON. Never includes tokens, cookies or request headers.
    pub fn to_json(&self, sessions: usize, uptime_ms: u128) -> Value {
        json!({
            "status": "ok",
            "server": SERVER_NAME,
            "version": SERVER_VERSION,
            "protocolVersion": DEFAULT_PROTOCOL_VERSION,
            "model": self.model,
            "lanes": self.lanes,
            "ax_trusted": self.ax_trusted,
            "osa": self.osa,
            "anti_detect": self.anti_detect,
            "sessions": sessions,
            "uptime_ms": uptime_ms.min(u128::from(u64::MAX)) as u64,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_payload_has_required_summary_fields() {
        let info = HealthInfo::default()
            .with_model("test-model")
            .with_lanes(["shared", "exclusive"])
            .with_ax_trusted(true);
        let json = info.to_json(2, 1234);
        assert_eq!(json["status"], "ok");
        assert_eq!(json["version"], SERVER_VERSION);
        assert_eq!(json["model"], "test-model");
        assert_eq!(json["lanes"], json!(["shared", "exclusive"]));
        assert_eq!(json["ax_trusted"], true);
        assert_eq!(json["osa"], false);
        assert_eq!(json["anti_detect"]["enabled"], false);
        assert_eq!(json["sessions"], 2);
        assert_eq!(json["uptime_ms"], 1234);
    }
}
