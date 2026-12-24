//! Binary media header (`>BdI`, 13 bytes) and kind-4 display segment header (`>IIIBI`, 17 bytes).
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    ScreenFrame = 1,
    AudioIn = 2,
    VoiceOut = 3,
    DisplaySegment = 4,
}

impl MediaKind {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::ScreenFrame),
            2 => Some(Self::AudioIn),
            3 => Some(Self::VoiceOut),
            4 => Some(Self::DisplaySegment),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MediaHeader {
    pub kind: u8,
    pub ts_ns: f64,
    pub seq: u32,
}

impl MediaHeader {
    pub const LEN: usize = 13;
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < Self::LEN {
            return None;
        }
        Some(Self {
            kind: bytes[0],
            ts_ns: f64::from_be_bytes(bytes[1..9].try_into().ok()?),
            seq: u32::from_be_bytes(bytes[9..13].try_into().ok()?),
        })
    }
    pub fn encode(&self) -> [u8; Self::LEN] {
        let mut b = [0u8; Self::LEN];
        b[0] = self.kind;
        b[1..9].copy_from_slice(&self.ts_ns.to_be_bytes());
        b[9..13].copy_from_slice(&self.seq.to_be_bytes());
        b
    }
}

/// Display segment header appended after the 13-byte media header for kind 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplaySegmentHeader {
    pub display: u32,
    pub offset: u32,
    pub length: u32,
    pub priority: u8,
    pub source_seq: u32,
}

impl DisplaySegmentHeader {
    pub const LEN: usize = 17;
    pub const MAX_PACKET_BYTES: usize = 8192;
    pub const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;
    pub const MAX_META_BYTES: usize = 2048;
    pub const SHA_BYTES: usize = 32;
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < Self::LEN {
            return None;
        }
        Some(Self {
            display: u32::from_be_bytes(bytes[0..4].try_into().ok()?),
            offset: u32::from_be_bytes(bytes[4..8].try_into().ok()?),
            length: u32::from_be_bytes(bytes[8..12].try_into().ok()?),
            priority: bytes[12],
            source_seq: u32::from_be_bytes(bytes[13..17].try_into().ok()?),
        })
    }
    pub fn encode(&self) -> [u8; Self::LEN] {
        let mut b = [0u8; Self::LEN];
        b[0..4].copy_from_slice(&self.display.to_be_bytes());
        b[4..8].copy_from_slice(&self.offset.to_be_bytes());
        b[8..12].copy_from_slice(&self.length.to_be_bytes());
        b[12] = self.priority;
        b[13..17].copy_from_slice(&self.source_seq.to_be_bytes());
        b
    }
    pub fn validate(&self) -> bool {
        self.priority >= 2
            && self.priority <= 4
            && (1..=Self::MAX_PACKET_BYTES as u32).contains(&self.length)
            && (self.offset as usize) + (self.length as usize) <= Self::MAX_BODY_BYTES
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn media_header_roundtrip_and_bounds() {
        let h = MediaHeader {
            kind: 1,
            ts_ns: 1234.5,
            seq: 42,
        };
        let b = h.encode();
        assert_eq!(b.len(), 13);
        assert_eq!(MediaHeader::parse(&b), Some(h));
        assert_eq!(MediaHeader::parse(&b[..12]), None);
    }
    #[test]
    fn display_segment_header_roundtrip() {
        let h = DisplaySegmentHeader {
            display: 0,
            offset: 0,
            length: 4096,
            priority: 2,
            source_seq: 7,
        };
        let b = h.encode();
        assert_eq!(b.len(), 17);
        assert_eq!(DisplaySegmentHeader::parse(&b), Some(h));
        assert!(h.validate());
        assert!(!DisplaySegmentHeader { length: 0, ..h }.validate());
        assert!(!DisplaySegmentHeader { priority: 9, ..h }.validate());
    }
}
