//! Versioned update manifest parsing, strict validation and canonical bytes.
//!
//! Signed payload (canonical bytes): compact UTF-8 JSON object containing every
//! manifest field except `signature`, with keys in lexicographic order
//! (`channel`, `key_id`, `manifest_version`, `notes`, `published_at`, `sha256`,
//! `size`, `url`, `version`), no insignificant whitespace, and standard
//! `serde_json` string escaping. `notes` is canonicalized as `""` when omitted.
#![forbid(unsafe_code)]

use serde::Deserialize;

use crate::CliError;

use super::signature::base64_decode;
use super::url_policy::validate_update_url;
use super::version::valid_version;

pub const MANIFEST_VERSION: u32 = 1;
pub const MAX_MANIFEST_BYTES: usize = 256 * 1024;
pub const MAX_ARTIFACT_BYTES: u64 = 256 * 1024 * 1024;
pub const MAX_NOTES_CHARS: usize = 4096;
const MAX_URL_LEN: usize = 2048;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestUnsigned {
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

impl ManifestUnsigned {
    /// Canonical signed payload bytes (see module docs).
    pub fn canonical_payload(&self) -> Vec<u8> {
        fn quoted(text: &str) -> String {
            serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string())
        }
        let fields = [
            ("channel", quoted(&self.channel)),
            ("key_id", quoted(&self.key_id)),
            ("manifest_version", self.manifest_version.to_string()),
            ("notes", quoted(&self.notes)),
            ("published_at", quoted(&self.published_at)),
            ("sha256", quoted(&self.sha256)),
            ("size", self.size.to_string()),
            ("url", quoted(&self.url)),
            ("version", quoted(&self.version)),
        ];
        let mut out = String::from("{");
        for (index, (key, value)) in fields.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push('"');
            out.push_str(key);
            out.push_str("\":");
            out.push_str(value);
        }
        out.push('}');
        out.into_bytes()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub manifest_version: u32,
    pub version: String,
    pub channel: String,
    pub published_at: String,
    pub sha256: String,
    pub size: u64,
    pub url: String,
    pub notes: String,
    pub key_id: String,
    pub signature: Vec<u8>,
    pub canonical_payload: Vec<u8>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestWire {
    manifest_version: u32,
    version: String,
    channel: String,
    published_at: String,
    sha256: String,
    #[serde(default)]
    size: Option<u64>,
    url: String,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    signature: Option<String>,
    key_id: String,
}

impl Manifest {
    /// Parse and validate a manifest. Signature verification is separate.
    pub fn parse(raw: &[u8]) -> Result<Self, CliError> {
        if raw.len() > MAX_MANIFEST_BYTES {
            return Err(CliError::InvalidArgs("update manifest is too large".into()));
        }
        let wire: ManifestWire = serde_json::from_slice(raw)
            .map_err(|_| CliError::InvalidArgs("update manifest is not valid JSON".into()))?;
        let invalid = |message: &str| CliError::InvalidArgs(format!("update manifest: {message}"));
        if wire.manifest_version != MANIFEST_VERSION {
            return Err(invalid("unsupported manifest_version"));
        }
        if !valid_version(&wire.version) {
            return Err(invalid("invalid version"));
        }
        if wire.channel.is_empty()
            || wire.channel.len() > 32
            || !wire
                .channel
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        {
            return Err(invalid("invalid channel"));
        }
        if !valid_published_at(&wire.published_at) {
            return Err(invalid("published_at must be YYYY-MM-DDTHH:MM:SSZ"));
        }
        if wire.sha256.len() != 64
            || !wire
                .sha256
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(invalid("sha256 must be 64 lowercase hex characters"));
        }
        let sha256 = wire.sha256;
        let size = wire.size.ok_or_else(|| invalid("missing size"))?;
        if size == 0 || size > MAX_ARTIFACT_BYTES {
            return Err(invalid("size is out of bounds"));
        }
        if wire.url.len() > MAX_URL_LEN {
            return Err(invalid("url is too long"));
        }
        validate_update_url(&wire.url).map_err(|_| {
            invalid("url must be https or loopback http without credentials or traversal")
        })?;
        if wire.notes.chars().count() > MAX_NOTES_CHARS
            || wire
                .notes
                .chars()
                .any(|c| c.is_control() && c != '\n' && c != '\t')
        {
            return Err(invalid("notes are too long or contain control characters"));
        }
        if !super::signature::valid_key_id(&wire.key_id) {
            return Err(invalid("invalid key_id"));
        }
        let signature_text = wire
            .signature
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .ok_or_else(|| CliError::Unauthorized("update manifest is not signed".into()))?;
        let signature = base64_decode(signature_text)
            .ok_or_else(|| CliError::Unauthorized("update manifest signature is invalid".into()))?;
        if signature.len() != 64 {
            return Err(CliError::Unauthorized(
                "update manifest signature is invalid".into(),
            ));
        }
        let unsigned = ManifestUnsigned {
            manifest_version: wire.manifest_version,
            version: wire.version,
            channel: wire.channel,
            published_at: wire.published_at,
            sha256,
            size,
            url: wire.url,
            notes: wire.notes,
            key_id: wire.key_id,
        };
        let canonical_payload = unsigned.canonical_payload();
        Ok(Self {
            manifest_version: unsigned.manifest_version,
            version: unsigned.version,
            channel: unsigned.channel,
            published_at: unsigned.published_at,
            sha256: unsigned.sha256,
            size: unsigned.size,
            url: unsigned.url,
            notes: unsigned.notes,
            key_id: unsigned.key_id,
            signature,
            canonical_payload,
        })
    }
}

fn valid_published_at(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 20 {
        return false;
    }
    let digit = |i: usize| bytes[i].is_ascii_digit();
    let shape = bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[10] == b'T'
        && bytes[13] == b':'
        && bytes[16] == b':'
        && bytes[19] == b'Z'
        && [0, 1, 2, 3, 5, 6, 8, 9, 11, 12, 14, 15, 17, 18]
            .iter()
            .all(|&i| digit(i));
    if !shape {
        return false;
    }
    let number =
        |start: usize, len: usize| -> u32 { text[start..start + len].parse::<u32>().unwrap_or(99) };
    let month = number(5, 2);
    let day = number(8, 2);
    let hour = number(11, 2);
    let minute = number(14, 2);
    let second = number(17, 2);
    (1..=12).contains(&month) && (1..=31).contains(&day) && hour < 24 && minute < 60 && second <= 60
}

#[cfg(test)]
mod tests;
