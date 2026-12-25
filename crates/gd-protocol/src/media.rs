//! Binary media header (`>BdI`, 13 bytes) and kind-4 display segment header (`>IIIBI`, 17 bytes).
use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    ScreenFrame = 1,
    AudioIn = 2,
    VoiceOut = 3,
    DisplaySegment = 4,
}

impl MediaKind {
    pub const ALL: [MediaKind; 4] = [
        MediaKind::ScreenFrame,
        MediaKind::AudioIn,
        MediaKind::VoiceOut,
        MediaKind::DisplaySegment,
    ];

    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::ScreenFrame),
            2 => Some(Self::AudioIn),
            3 => Some(Self::VoiceOut),
            4 => Some(Self::DisplaySegment),
            _ => None,
        }
    }

    pub fn as_u8(self) -> u8 {
        self as u8
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::ScreenFrame => "screen_frame",
            Self::AudioIn => "audio_in",
            Self::VoiceOut => "voice_out",
            Self::DisplaySegment => "display_segment",
        }
    }

    pub fn direction(self) -> &'static str {
        match self {
            Self::ScreenFrame | Self::AudioIn | Self::DisplaySegment => "client-to-brain",
            Self::VoiceOut => "brain-to-client",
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

/// Reassembly/validation errors for kind-4 `display_segment` frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SegmentError {
    ShortFrame,
    InvalidKind,
    InvalidPacketLength,
    LengthMismatch,
    InvalidPriority,
    BodyTooLarge,
    Overlap,
    TooManyFragments,
    SequenceMismatch,
    FragmentMismatch,
    MissingFragmentStart,
    Gap,
    IncompleteBody,
    ShortBody,
    MetaTooLarge,
    HashMismatch,
    InvalidMetaJson,
    EmptyMaskedJpeg,
}

impl fmt::Display for SegmentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::ShortFrame => "kind-4 frame is shorter than the media + segment headers",
            Self::InvalidKind => "media header kind is not display_segment (4)",
            Self::InvalidPacketLength => "segment length is outside 1..8192 bytes",
            Self::LengthMismatch => "segment length does not match payload length",
            Self::InvalidPriority => "segment priority is outside 2..4",
            Self::BodyTooLarge => "segment body exceeds 4 MiB",
            Self::Overlap => "segment fragments overlap",
            Self::TooManyFragments => "too many segment fragments",
            Self::SequenceMismatch => "one image must use one media seq",
            Self::FragmentMismatch => "fragments disagree on display, source_seq or priority",
            Self::MissingFragmentStart => "segment does not start at offset 0",
            Self::Gap => "segment fragments have a gap",
            Self::IncompleteBody => "segment has no fragments",
            Self::ShortBody => "kind-4 body is too short for SHA-256 + metadata",
            Self::MetaTooLarge => "FrameMeta JSON exceeds 2048 bytes",
            Self::HashMismatch => "kind-4 body SHA-256 mismatch",
            Self::InvalidMetaJson => "FrameMeta is not valid JSON",
            Self::EmptyMaskedJpeg => "kind-4 body has no masked JPEG payload",
        };
        f.write_str(text)
    }
}

impl std::error::Error for SegmentError {}

/// Decoded kind-4 body: `SHA-256(rest) || >H meta_len || FrameMeta JSON || masked JPEG`.
///
/// The 32-byte digest is at offset 0 of the assembled segment stream and covers
/// every byte after it. Offsets in fragment headers index this stream.
#[derive(Debug, Clone, PartialEq)]
pub struct DisplaySegmentBody {
    pub sha256: [u8; 32],
    pub meta: Value,
    pub meta_json: Vec<u8>,
    pub masked_jpeg: Vec<u8>,
}

impl DisplaySegmentBody {
    /// Encode the documented kind-4 body: digest prefix + metadata length + FrameMeta + masked JPEG.
    pub fn encode(meta: &Value, masked_jpeg: &[u8]) -> Result<Vec<u8>, SegmentError> {
        let meta_json = serde_json::to_vec(meta).map_err(|_| SegmentError::InvalidMetaJson)?;
        if meta_json.len() > DisplaySegmentHeader::MAX_META_BYTES {
            return Err(SegmentError::MetaTooLarge);
        }
        if masked_jpeg.is_empty() {
            return Err(SegmentError::EmptyMaskedJpeg);
        }
        let rest_len = 2 + meta_json.len() + masked_jpeg.len();
        if DisplaySegmentHeader::SHA_BYTES + rest_len > DisplaySegmentHeader::MAX_BODY_BYTES {
            return Err(SegmentError::BodyTooLarge);
        }
        let mut rest = Vec::with_capacity(rest_len);
        rest.extend_from_slice(&(meta_json.len() as u16).to_be_bytes());
        rest.extend_from_slice(&meta_json);
        rest.extend_from_slice(masked_jpeg);
        let digest = Sha256::digest(&rest);
        let mut out = Vec::with_capacity(DisplaySegmentHeader::SHA_BYTES + rest.len());
        out.extend_from_slice(&digest);
        out.extend_from_slice(&rest);
        Ok(out)
    }

    /// Decode and verify one assembled kind-4 stream.
    pub fn decode(bytes: &[u8]) -> Result<Self, SegmentError> {
        if bytes.len() > DisplaySegmentHeader::MAX_BODY_BYTES {
            return Err(SegmentError::BodyTooLarge);
        }
        if bytes.len() < DisplaySegmentHeader::SHA_BYTES + 2 {
            return Err(SegmentError::ShortBody);
        }
        let mut sha256 = [0u8; 32];
        sha256.copy_from_slice(&bytes[..DisplaySegmentHeader::SHA_BYTES]);
        let rest = &bytes[DisplaySegmentHeader::SHA_BYTES..];
        let digest = Sha256::digest(rest);
        if digest.as_slice() != sha256 {
            return Err(SegmentError::HashMismatch);
        }
        let meta_len = u16::from_be_bytes([rest[0], rest[1]]) as usize;
        if meta_len > DisplaySegmentHeader::MAX_META_BYTES {
            return Err(SegmentError::MetaTooLarge);
        }
        let meta_end = 2usize
            .checked_add(meta_len)
            .ok_or(SegmentError::MetaTooLarge)?;
        if meta_end > rest.len() {
            return Err(SegmentError::ShortBody);
        }
        let meta_json = rest[2..meta_end].to_vec();
        let meta: Value =
            serde_json::from_slice(&meta_json).map_err(|_| SegmentError::InvalidMetaJson)?;
        let masked_jpeg = rest[meta_end..].to_vec();
        if masked_jpeg.is_empty() {
            return Err(SegmentError::EmptyMaskedJpeg);
        }
        Ok(Self {
            sha256,
            meta,
            meta_json,
            masked_jpeg,
        })
    }
}

const MAX_FRAGMENTS: usize = 65_536;

/// Bounded kind-4 reassembler enforcing header, fragment, SHA-256 and size rules.
#[derive(Debug, Default)]
pub struct DisplaySegmentAssembler {
    seq: Option<u32>,
    identity: Option<(u32, u32, u8)>,
    fragments: BTreeMap<u32, Vec<u8>>,
    total_bytes: usize,
}

impl DisplaySegmentAssembler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Parse one complete wire frame (`>BdI` + `>IIIBI` + payload) and append it.
    pub fn push_frame(&mut self, frame: &[u8]) -> Result<(), SegmentError> {
        if frame.len() < MediaHeader::LEN + DisplaySegmentHeader::LEN {
            return Err(SegmentError::ShortFrame);
        }
        let media = MediaHeader::parse(frame).ok_or(SegmentError::ShortFrame)?;
        let segment = DisplaySegmentHeader::parse(&frame[MediaHeader::LEN..])
            .ok_or(SegmentError::ShortFrame)?;
        let payload = &frame[MediaHeader::LEN + DisplaySegmentHeader::LEN..];
        self.push(media, segment, payload)
    }

    /// Append one already-parsed fragment. Fragments may arrive out of order as
    /// long as they cover `0..end` contiguously when [`Self::finish`] is called.
    pub fn push(
        &mut self,
        media: MediaHeader,
        segment: DisplaySegmentHeader,
        payload: &[u8],
    ) -> Result<(), SegmentError> {
        if MediaKind::from_u8(media.kind) != Some(MediaKind::DisplaySegment) {
            return Err(SegmentError::InvalidKind);
        }
        if !(2..=4).contains(&segment.priority) {
            return Err(SegmentError::InvalidPriority);
        }
        if segment.length == 0 || segment.length as usize > DisplaySegmentHeader::MAX_PACKET_BYTES {
            return Err(SegmentError::InvalidPacketLength);
        }
        let start = segment.offset as usize;
        let length = segment.length as usize;
        let end = start
            .checked_add(length)
            .ok_or(SegmentError::BodyTooLarge)?;
        if end > DisplaySegmentHeader::MAX_BODY_BYTES {
            return Err(SegmentError::BodyTooLarge);
        }
        if payload.len() != length {
            return Err(SegmentError::LengthMismatch);
        }
        match self.seq {
            Some(seq) if seq != media.seq => return Err(SegmentError::SequenceMismatch),
            None => self.seq = Some(media.seq),
            _ => {}
        }
        let identity = (segment.display, segment.source_seq, segment.priority);
        match self.identity {
            Some(existing) if existing != identity => return Err(SegmentError::FragmentMismatch),
            None => self.identity = Some(identity),
            _ => {}
        }
        if let Some((&previous_start, previous)) =
            self.fragments.range(..segment.offset).next_back()
        {
            if previous_start as usize + previous.len() > start {
                return Err(SegmentError::Overlap);
            }
        }
        if let Some((&next_start, _)) = self.fragments.range(segment.offset..).next() {
            if (next_start as usize) < end {
                return Err(SegmentError::Overlap);
            }
        }
        if self.fragments.len() >= MAX_FRAGMENTS {
            return Err(SegmentError::TooManyFragments);
        }
        if self.total_bytes.saturating_add(length) > DisplaySegmentHeader::MAX_BODY_BYTES {
            return Err(SegmentError::BodyTooLarge);
        }
        self.fragments.insert(segment.offset, payload.to_vec());
        self.total_bytes += length;
        Ok(())
    }

    /// Require a contiguous `0..end` body and decode its SHA-256 + FrameMeta + JPEG.
    pub fn finish(self) -> Result<DisplaySegmentBody, SegmentError> {
        if self.fragments.is_empty() {
            return Err(SegmentError::IncompleteBody);
        }
        if !self.fragments.contains_key(&0) {
            return Err(SegmentError::MissingFragmentStart);
        }
        let mut assembled = Vec::with_capacity(self.total_bytes);
        let mut expected = 0u32;
        for (offset, bytes) in &self.fragments {
            if *offset != expected {
                return Err(SegmentError::Gap);
            }
            assembled.extend_from_slice(bytes);
            expected = expected
                .checked_add(bytes.len() as u32)
                .ok_or(SegmentError::BodyTooLarge)?;
        }
        DisplaySegmentBody::decode(&assembled)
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

    #[test]
    fn kind4_body_roundtrip_and_hash_check() {
        let meta = serde_json::json!({"seq": 17, "width": 1280, "height": 800, "display": 0});
        let jpeg = b"masked-jpeg-bytes";
        let mut encoded = DisplaySegmentBody::encode(&meta, jpeg).unwrap();
        let body = DisplaySegmentBody::decode(&encoded).unwrap();
        assert_eq!(body.meta, meta);
        assert_eq!(body.masked_jpeg, jpeg);
        assert_eq!(body.meta_json, serde_json::to_vec(&meta).unwrap());
        encoded[40] ^= 0xff;
        assert_eq!(
            DisplaySegmentBody::decode(&encoded).unwrap_err(),
            SegmentError::HashMismatch
        );
    }

    #[test]
    fn kind4_assembler_joins_fragments_and_enforces_rules() {
        let meta = serde_json::json!({"seq": 17, "width": 64, "height": 32});
        let body = DisplaySegmentBody::encode(&meta, &[7u8; 100]).unwrap();
        let split = 50;
        let header = MediaHeader {
            kind: 4,
            ts_ns: 1234.5,
            seq: 99,
        };
        let make = |offset: usize, len: usize, priority: u8| DisplaySegmentHeader {
            display: 1,
            offset: offset as u32,
            length: len as u32,
            priority,
            source_seq: 5,
        };
        let mut assembler = DisplaySegmentAssembler::new();
        assembler
            .push(header, make(split, body.len() - split, 2), &body[split..])
            .unwrap();
        assembler
            .push(header, make(0, split, 2), &body[..split])
            .unwrap();
        let decoded = assembler.finish().unwrap();
        assert_eq!(decoded.meta, meta);
        assert_eq!(decoded.masked_jpeg, vec![7u8; 100]);

        let mut gap = DisplaySegmentAssembler::new();
        gap.push(header, make(0, split, 2), &body[..split]).unwrap();
        gap.push(
            header,
            make(split + 1, body.len() - split - 1, 2),
            &body[split + 1..],
        )
        .unwrap();
        assert_eq!(gap.finish().unwrap_err(), SegmentError::Gap);

        let mut overlap = DisplaySegmentAssembler::new();
        overlap
            .push(header, make(0, split, 2), &body[..split])
            .unwrap();
        assert_eq!(
            overlap
                .push(header, make(split - 1, 10, 2), &body[..10])
                .unwrap_err(),
            SegmentError::Overlap
        );

        let mut bad_priority = DisplaySegmentAssembler::new();
        assert_eq!(
            bad_priority
                .push(header, make(0, split, 5), &body[..split])
                .unwrap_err(),
            SegmentError::InvalidPriority
        );
        let mut bad_seq = DisplaySegmentAssembler::new();
        bad_seq
            .push(header, make(0, split, 2), &body[..split])
            .unwrap();
        assert_eq!(
            bad_seq
                .push(
                    MediaHeader { seq: 100, ..header },
                    make(split, body.len() - split, 2),
                    &body[split..]
                )
                .unwrap_err(),
            SegmentError::SequenceMismatch
        );
    }
}
