//! goldendive.protocol.v1 constants and wire types (Phase 0 skeleton).
//! Source: StarDive freefall-protocol.v1 (PolyForm Noncommercial + Freefall MIT); see NOTICE.
#![forbid(unsafe_code)]

pub const PROTOCOL_ID: &str = "goldendive.protocol.v1";
pub const PROTOCOL_VERSION: u8 = 1;
pub const SESSION_PATH: &str = "/v1/session";

/// 21 baseline capability bits from the frozen protocol schema.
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

/// macOS optional capability bits (schema baseline + these = up to 23 announced).
pub const MACOS_OPTIONAL_CAPABILITIES: [&str; 2] = ["ax.controls", "ax.controls.confirm"];

/// The 35 protocol events (19 client->brain + 16 brain->client).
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

/// Client error codes from the frozen protocol schema.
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Guide,
    DryRun,
    Background,
    Drive,
}

impl Mode {
    pub const ALL: [Mode; 4] = [Mode::Guide, Mode::DryRun, Mode::Background, Mode::Drive];
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Guide => "guide",
            Mode::DryRun => "dry-run",
            Mode::Background => "background",
            Mode::Drive => "drive",
        }
    }
}

/// Media frame kinds in the 13-byte `>BdI` binary header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    ScreenFrame = 1,
    AudioIn = 2,
    VoiceOut = 3,
    DisplaySegment = 4,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MediaHeader {
    pub kind: u8,
    pub ts_ns: f64,
    pub seq: u32,
}

pub fn parse_media_header(bytes: &[u8; 13]) -> MediaHeader {
    MediaHeader {
        kind: bytes[0],
        ts_ns: f64::from_be_bytes(bytes[1..9].try_into().expect("8 bytes")),
        seq: u32::from_be_bytes(bytes[9..13].try_into().expect("4 bytes")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frozen_counts_match_schema() {
        assert_eq!(BASE_CAPABILITIES.len(), 21);
        assert_eq!(MACOS_OPTIONAL_CAPABILITIES.len(), 2);
        assert_eq!(EVENTS.len(), 35);
        assert_eq!(CLIENT_ERRORS.len(), 15);
        assert_eq!(Mode::ALL.len(), 4);
    }

    #[test]
    fn media_header_roundtrip() {
        let mut b = [0u8; 13];
        b[0] = MediaKind::ScreenFrame as u8;
        b[1..9].copy_from_slice(&1234.5f64.to_be_bytes());
        b[9..13].copy_from_slice(&42u32.to_be_bytes());
        let h = parse_media_header(&b);
        assert_eq!(h.kind, 1);
        assert_eq!(h.ts_ns, 1234.5);
        assert_eq!(h.seq, 42);
    }
}
