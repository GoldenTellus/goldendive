use sha2::{Digest, Sha256};

pub const SCHEMA_JSON: &str = include_str!("../../../protocol/schema/goldendive.protocol.v1.json");
pub const PROTOCOL_ID: &str = "goldendive.protocol.v1";
pub const PROTOCOL_VERSION: u8 = 1;
pub const SESSION_PATH: &str = "/v1/session";

pub const BASE_CAPABILITIES: [&str; 21] = [
    "ax.query",
    "ax.directory",
    "ax.directory.local",
    "ax.directory.window",
    "ax.elements",
    "frame.inspect",
    "vision.tile_grid",
    "live",
    "live.shared-displays",
    "screen.segments.v1",
    "voice.out",
    "draw",
    "draw.visible",
    "ink.norm1000",
    "routines",
    "seed.direct",
    "seed.jev",
    "input.single_window",
    "input.private_click",
    "input.bound_type",
    "audio.fallback_id",
];
pub const MACOS_OPTIONAL_CAPABILITIES: [&str; 2] = ["ax.controls", "ax.controls.confirm"];
pub const EVENTS: [&str; 35] = [
    "session.create",
    "input.text.append",
    "input.audio.end",
    "computer.command.results",
    "computer.input.nack",
    "task.activate",
    "task.dismiss",
    "task.finish",
    "confirm.reply",
    "client.state",
    "media.frame.meta",
    "live.start",
    "live.stop",
    "ax.result",
    "ax.elements",
    "memory.set",
    "answer.insert",
    "draw.event",
    "routines.set",
    "session.created",
    "computer.label.updated",
    "computer.commands",
    "computer.safety.started",
    "computer.safety.finished",
    "confirm.request",
    "ink.draw",
    "say",
    "task.updated",
    "clock.report",
    "error",
    "live.state",
    "live.transcript",
    "live.activity",
    "ax.query",
    "frame.request",
];
pub const CLIENT_ERRORS: [&str; 15] = [
    "stale_target",
    "stale_context",
    "readonly_mode",
    "strategy_frame_advanced",
    "read_only_display",
    "no_frame_mapping",
    "no_target_app",
    "off_target_window",
    "off_target_element",
    "element_disabled",
    "background_focus",
    "bad_command",
    "draw_limit",
    "draw_secure_field",
    "draw_paused",
];

pub fn schema_sha256() -> String {
    // Hash canonical LF line endings so Windows checkouts with CRLF produce
    // the same protocol digest as macOS/Linux.
    let canonical = SCHEMA_JSON.replace("\r\n", "\n");
    let mut h = Sha256::new();
    h.update(canonical.as_bytes());
    format!("{:x}", h.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schema_metadata_matches_constants() {
        let v: serde_json::Value = serde_json::from_str(SCHEMA_JSON).unwrap();
        assert_eq!(v["$id"], "urn:goldendive:protocol:v1");
        assert_eq!(v["x-version"], 1);
        assert_eq!(v["x-endpoint"]["path"], SESSION_PATH);
        assert_eq!(v["x-modes"].as_array().unwrap().len(), 4);
        let caps: Vec<String> = v["x-capabilities"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().into())
            .collect();
        assert_eq!(caps, BASE_CAPABILITIES);
        assert_eq!(
            v["$defs"]["Envelope"]["properties"]["type"]["enum"]
                .as_array()
                .unwrap()
                .len(),
            EVENTS.len()
        );
        assert_eq!(
            v["x-client-errors"].as_array().unwrap().len(),
            CLIENT_ERRORS.len()
        );
        assert_eq!(schema_sha256().len(), 64);
    }
}
