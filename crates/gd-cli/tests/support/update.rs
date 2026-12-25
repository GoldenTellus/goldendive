#![allow(dead_code)]
#![allow(unused_imports)]

pub mod fakes;
pub mod harness;
pub mod server;
pub use fakes::{expected_hook_order, AllowAll, FailOnceSwap, NoCodeSign, RecordingHook};
#[cfg(unix)]
pub use harness::mode;
pub use harness::{
    apply_cli, dl, fast_http, range_server, rollback_cli, seed_install, seed_state, update_cli,
    write_manifest,
};
pub use server::{range_response, RequestInfo, ResponseSpec, TestServer};

use gd_cli::update::manifest::ManifestUnsigned;
use ring::signature::{Ed25519KeyPair, KeyPair};
use sha2::{Digest, Sha256};

pub const TEST_KEY_ID: &str = "test-key";
pub const TEST_SEED: [u8; 32] = [7u8; 32];

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn hex_decode(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

pub fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let value = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((value >> 18) & 63) as usize] as char);
        out.push(TABLE[((value >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((value >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(value & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

pub fn test_key_pair() -> Ed25519KeyPair {
    Ed25519KeyPair::from_seed_unchecked(&TEST_SEED).expect("fixed test seed")
}

pub fn test_keys() -> std::collections::BTreeMap<String, [u8; 32]> {
    let pair = test_key_pair();
    let mut keys = std::collections::BTreeMap::new();
    keys.insert(
        TEST_KEY_ID.to_string(),
        pair.public_key().as_ref().try_into().expect("32-byte key"),
    );
    keys
}

pub fn public_keys_env() -> String {
    let pair = test_key_pair();
    format!(
        "{{\"keys\":{{\"{TEST_KEY_ID}\":\"{}\"}}}}",
        base64_encode(pair.public_key().as_ref())
    )
}

pub struct ManifestFixture {
    pub manifest_version: u32,
    pub version: String,
    pub channel: String,
    pub published_at: String,
    pub sha256: String,
    pub size: u64,
    pub url: String,
    pub notes: String,
    pub key_id: String,
}

impl ManifestFixture {
    pub fn new(version: &str, artifact: &[u8], url: &str) -> Self {
        Self {
            manifest_version: 1,
            version: version.to_string(),
            channel: "stable".to_string(),
            published_at: "2026-12-26T00:00:00Z".to_string(),
            sha256: sha256_hex(artifact),
            size: artifact.len() as u64,
            url: url.to_string(),
            notes: "test release".to_string(),
            key_id: TEST_KEY_ID.to_string(),
        }
    }

    pub fn unsigned(&self) -> ManifestUnsigned {
        ManifestUnsigned {
            manifest_version: self.manifest_version,
            version: self.version.clone(),
            channel: self.channel.clone(),
            published_at: self.published_at.clone(),
            sha256: self.sha256.clone(),
            size: self.size,
            url: self.url.clone(),
            notes: self.notes.clone(),
            key_id: self.key_id.clone(),
        }
    }

    pub fn signed_json(&self) -> String {
        let payload = self.unsigned().canonical_payload();
        let signature = test_key_pair().sign(&payload);
        serde_json::json!({
            "manifest_version": self.manifest_version,
            "version": self.version,
            "channel": self.channel,
            "published_at": self.published_at,
            "sha256": self.sha256,
            "size": self.size,
            "url": self.url,
            "notes": self.notes,
            "key_id": self.key_id,
            "signature": base64_encode(signature.as_ref()),
        })
        .to_string()
    }

    pub fn unsigned_json(&self) -> String {
        serde_json::json!({
            "manifest_version": self.manifest_version,
            "version": self.version,
            "channel": self.channel,
            "published_at": self.published_at,
            "sha256": self.sha256,
            "size": self.size,
            "url": self.url,
            "notes": self.notes,
            "key_id": self.key_id,
        })
        .to_string()
    }

    pub fn tampered_json(&self, field: &str, value: serde_json::Value) -> String {
        let mut value_root: serde_json::Value =
            serde_json::from_str(&self.signed_json()).expect("manifest json");
        value_root[field] = value;
        value_root.to_string()
    }
}

pub struct TarEntry {
    pub name: String,
    pub kind: TarEntryKind,
    pub mode: u32,
}

pub enum TarEntryKind {
    File(Vec<u8>),
    Dir,
    Symlink(String),
}

impl TarEntry {
    pub fn file(name: &str, data: &[u8]) -> Self {
        Self {
            name: name.to_string(),
            kind: TarEntryKind::File(data.to_vec()),
            mode: 0o644,
        }
    }

    pub fn dir(name: &str) -> Self {
        Self {
            name: name.to_string(),
            kind: TarEntryKind::Dir,
            mode: 0o755,
        }
    }

    pub fn symlink(name: &str, target: &str) -> Self {
        Self {
            name: name.to_string(),
            kind: TarEntryKind::Symlink(target.to_string()),
            mode: 0o777,
        }
    }
}

pub fn tar_file(name: &str, data: &[u8]) -> Vec<u8> {
    tar_entries(vec![TarEntry::file(name, data)])
}

pub fn tar_entries(entries: Vec<TarEntry>) -> Vec<u8> {
    let mut out = Vec::new();
    for entry in entries {
        let (typeflag, data, link) = match &entry.kind {
            TarEntryKind::File(data) => (b'0', data.as_slice(), ""),
            TarEntryKind::Dir => (b'5', &[][..], ""),
            TarEntryKind::Symlink(target) => (b'2', &[][..], target.as_str()),
        };
        let mut header = [0u8; 512];
        copy_field(&mut header[0..100], entry.name.as_bytes());
        let mode = format!("{:07o}\0", entry.mode & 0o7777);
        header[100..108].copy_from_slice(mode.as_bytes());
        header[108..116].copy_from_slice(b"0000000\0");
        header[116..124].copy_from_slice(b"0000000\0");
        let size = format!("{:011o}\0", data.len());
        header[124..136].copy_from_slice(size.as_bytes());
        header[136..148].copy_from_slice(b"00000000000\0");
        header[148..156].copy_from_slice(b"        ");
        header[156] = typeflag;
        copy_field(&mut header[157..257], link.as_bytes());
        header[257..263].copy_from_slice(b"ustar\0");
        header[263..265].copy_from_slice(b"00");
        let sum: u32 = header.iter().map(|&byte| byte as u32).sum();
        let checksum = format!("{:06o}\0 ", sum);
        header[148..156].copy_from_slice(checksum.as_bytes());
        out.extend_from_slice(&header);
        out.extend_from_slice(data);
        let pad = (512 - data.len() % 512) % 512;
        out.extend(std::iter::repeat_n(0u8, pad));
    }
    out.extend(std::iter::repeat_n(0u8, 1024));
    out
}

fn copy_field(field: &mut [u8], bytes: &[u8]) {
    let len = bytes.len().min(field.len());
    field[..len].copy_from_slice(&bytes[..len]);
}
