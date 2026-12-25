//! Optional encryption-at-rest hook for fastbrain memory payloads.
//!
//! Production Keychain-backed encryption is a follow-up; this module provides
//! the trait, a default [`NoopCipher`], and an authenticated header envelope so
//! a wrong cipher name/version is rejected before decryption.

use std::sync::Arc;

use super::error::MemoryError;

const MAGIC: &[u8] = b"GDMEMENC1";
const TEXT_PREFIX: &str = "GENC1:";

/// Cipher contract for sealing stored payloads. Implementations must make
/// `decrypt` fail (not silently return garbage) on a wrong key/corruption.
pub trait MemoryCipher: Send + Sync {
    /// Stable cipher identifier stored in the envelope.
    fn name(&self) -> &str;
    /// Cipher envelope version; defaults to `1`.
    fn version(&self) -> u32 {
        1
    }
    /// Seal plaintext bytes.
    fn encrypt(&self, plain: &[u8]) -> Result<Vec<u8>, MemoryError>;
    /// Authenticate and open sealed bytes.
    fn decrypt(&self, sealed: &[u8]) -> Result<Vec<u8>, MemoryError>;
}

/// Default platform-neutral pass-through cipher (used when no cipher is set).
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopCipher;

impl MemoryCipher for NoopCipher {
    fn name(&self) -> &str {
        "noop"
    }
    fn encrypt(&self, plain: &[u8]) -> Result<Vec<u8>, MemoryError> {
        Ok(plain.to_vec())
    }
    fn decrypt(&self, sealed: &[u8]) -> Result<Vec<u8>, MemoryError> {
        Ok(sealed.to_vec())
    }
}

struct Envelope<'a> {
    name: String,
    version: u32,
    body: &'a [u8],
}

pub(super) fn seal_bytes(
    cipher: Option<&Arc<dyn MemoryCipher>>,
    plain: &[u8],
) -> Result<Vec<u8>, MemoryError> {
    let Some(cipher) = cipher else {
        return Ok(plain.to_vec());
    };
    let name = cipher.name();
    if name.is_empty() || name.len() > u16::MAX as usize {
        return Err(MemoryError::Cipher("invalid cipher name".into()));
    }
    let sealed = cipher.encrypt(plain)?;
    let mut out = Vec::with_capacity(MAGIC.len() + 2 + name.len() + 4 + sealed.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&(name.len() as u16).to_be_bytes());
    out.extend_from_slice(name.as_bytes());
    out.extend_from_slice(&cipher.version().to_be_bytes());
    out.extend_from_slice(&sealed);
    Ok(out)
}

pub(super) fn open_bytes(
    cipher: Option<&Arc<dyn MemoryCipher>>,
    stored: &[u8],
) -> Result<Vec<u8>, MemoryError> {
    let Some(cipher) = cipher else {
        if stored.starts_with(MAGIC) {
            return Err(MemoryError::Cipher(
                "encrypted payload requires a configured cipher".into(),
            ));
        }
        return Ok(stored.to_vec());
    };
    if !stored.starts_with(MAGIC) {
        // Legacy unencrypted payloads stay readable after a cipher is enabled.
        return Ok(stored.to_vec());
    }
    let envelope = parse_envelope(stored)?;
    let current = format!("{}:v{}", cipher.name(), cipher.version());
    if envelope.name != cipher.name() || envelope.version != cipher.version() {
        return Err(MemoryError::CipherMismatch {
            stored: format!("{}:v{}", envelope.name, envelope.version),
            current,
        });
    }
    cipher.decrypt(envelope.body)
}

pub(super) fn seal_text(
    cipher: Option<&Arc<dyn MemoryCipher>>,
    text: &str,
) -> Result<String, MemoryError> {
    if cipher.is_none() {
        return Ok(text.to_string());
    }
    let sealed = seal_bytes(cipher, text.as_bytes())?;
    Ok(format!("{TEXT_PREFIX}{}", hex_encode(&sealed)))
}

pub(super) fn open_text(
    cipher: Option<&Arc<dyn MemoryCipher>>,
    stored: &str,
) -> Result<String, MemoryError> {
    let Some(encoded) = stored.strip_prefix(TEXT_PREFIX) else {
        return Ok(stored.to_string());
    };
    let Some(cipher) = cipher else {
        return Err(MemoryError::Cipher(
            "encrypted text requires a configured cipher".into(),
        ));
    };
    let sealed = hex_decode(encoded)?;
    let plain = open_bytes(Some(cipher), &sealed)?;
    String::from_utf8(plain).map_err(|err| MemoryError::Cipher(format!("invalid UTF-8: {err}")))
}

fn parse_envelope(stored: &[u8]) -> Result<Envelope<'_>, MemoryError> {
    if !stored.starts_with(MAGIC) {
        return Err(MemoryError::Cipher("missing encryption envelope".into()));
    }
    let rest = &stored[MAGIC.len()..];
    if rest.len() < 6 {
        return Err(MemoryError::Cipher("truncated encryption envelope".into()));
    }
    let name_len = usize::from(u16::from_be_bytes([rest[0], rest[1]]));
    let header_len = 2 + name_len + 4;
    if rest.len() < header_len {
        return Err(MemoryError::Cipher("truncated encryption envelope".into()));
    }
    let name = std::str::from_utf8(&rest[2..2 + name_len])
        .map_err(|_| MemoryError::Cipher("invalid cipher name in envelope".into()))?
        .to_string();
    let version = u32::from_be_bytes([
        rest[2 + name_len],
        rest[3 + name_len],
        rest[4 + name_len],
        rest[5 + name_len],
    ]);
    Ok(Envelope {
        name,
        version,
        body: &rest[header_len..],
    })
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[usize::from(byte >> 4)] as char);
        out.push(HEX[usize::from(byte & 0x0f)] as char);
    }
    out
}

fn hex_decode(text: &str) -> Result<Vec<u8>, MemoryError> {
    if text.len() % 2 != 0 {
        return Err(MemoryError::Cipher("odd hex length in sealed text".into()));
    }
    let mut out = Vec::with_capacity(text.len() / 2);
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let hi = hex_value(bytes[i])?;
        let lo = hex_value(bytes[i + 1])?;
        out.push((hi << 4) | lo);
        i += 2;
    }
    Ok(out)
}

fn hex_value(byte: u8) -> Result<u8, MemoryError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(MemoryError::Cipher("invalid hex in sealed text".into())),
    }
}
