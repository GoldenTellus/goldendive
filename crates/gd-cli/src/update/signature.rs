//! Ed25519 manifest signature verification and trusted key loading.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::CliError;

pub const PUBLIC_KEYS_ENV: &str = "GOLDENDIVE_UPDATE_PUBLIC_KEYS";
pub const KEYS_FILE: &str = "keys.json";
const MAX_KEYS_BYTES: usize = 64 * 1024;
const MAX_KEY_ID_LEN: usize = 64;

/// Injectable signature verifier. Implementations must fail closed.
pub trait SignatureVerifier: Send + Sync {
    fn verify(&self, key_id: &str, payload: &[u8], signature: &[u8]) -> Result<(), CliError>;
}

/// Default verifier backed by `ring`'s Ed25519 implementation.
pub struct RingVerifier {
    keys: BTreeMap<String, [u8; 32]>,
}

impl RingVerifier {
    pub fn new(keys: BTreeMap<String, [u8; 32]>) -> Self {
        Self { keys }
    }

    pub fn empty() -> Self {
        Self {
            keys: BTreeMap::new(),
        }
    }

    /// Load trusted keys from `GOLDENDIVE_UPDATE_PUBLIC_KEYS` or `<update_dir>/keys.json`.
    /// Schema: `{"keys": {"<key_id>": "<base64 raw 32-byte Ed25519 public key>"}}`.
    pub fn load(update_dir: &Path) -> Result<Self, CliError> {
        if let Ok(raw) = std::env::var(PUBLIC_KEYS_ENV) {
            if !raw.trim().is_empty() {
                return Self::parse_document(raw.as_bytes(), "GOLDENDIVE_UPDATE_PUBLIC_KEYS");
            }
        }
        let path = update_dir.join(KEYS_FILE);
        match std::fs::symlink_metadata(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::empty()),
            Err(_) => Err(CliError::Io(
                "cannot inspect trusted update keys file".into(),
            )),
            Ok(meta) => {
                if meta.file_type().is_symlink() || !meta.is_file() {
                    return Err(CliError::Io(
                        "trusted update keys path must be a regular file".into(),
                    ));
                }
                let bytes = super::staging::read_bounded_regular_file(&path, MAX_KEYS_BYTES)?;
                Self::parse_document(&bytes, "trusted update keys file")
            }
        }
    }

    fn parse_document(raw: &[u8], label: &str) -> Result<Self, CliError> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Doc {
            keys: BTreeMap<String, String>,
        }
        let doc: Doc = serde_json::from_slice(raw)
            .map_err(|_| CliError::InvalidArgs(format!("{label} is not valid JSON")))?;
        let mut keys = BTreeMap::new();
        for (key_id, encoded) in doc.keys {
            if !valid_key_id(&key_id) {
                return Err(CliError::InvalidArgs(format!(
                    "{label} contains an invalid key id"
                )));
            }
            let bytes = base64_decode(encoded.trim())
                .ok_or_else(|| CliError::InvalidArgs(format!("{label} has an invalid key")))?;
            let key: [u8; 32] = bytes
                .try_into()
                .map_err(|_| CliError::InvalidArgs(format!("{label} has an invalid key")))?;
            keys.insert(key_id, key);
        }
        Ok(Self { keys })
    }
}

impl SignatureVerifier for RingVerifier {
    fn verify(&self, key_id: &str, payload: &[u8], signature: &[u8]) -> Result<(), CliError> {
        if self.keys.is_empty() {
            return Err(CliError::Unauthorized(
                "no trusted update signing keys are configured; refusing an unverifiable update"
                    .into(),
            ));
        }
        let key = self.keys.get(key_id).ok_or_else(|| {
            CliError::Unauthorized("update manifest key_id is not trusted".into())
        })?;
        if signature.len() != 64 {
            return Err(CliError::Unauthorized(
                "update manifest signature is invalid".into(),
            ));
        }
        ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key)
            .verify(payload, signature)
            .map_err(|_| {
                CliError::Unauthorized("update manifest signature verification failed".into())
            })
    }
}

pub fn valid_key_id(key_id: &str) -> bool {
    !key_id.is_empty()
        && key_id.len() <= MAX_KEY_ID_LEN
        && key_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// Strict standard-base64 decoder (padding required; no whitespace).
pub(super) fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    if bytes.is_empty() || bytes.len() % 4 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for (index, chunk) in bytes.chunks(4).enumerate() {
        let last = index + 1 == bytes.len() / 4;
        let mut values = [0u8; 4];
        let mut padding = 0usize;
        for (i, &byte) in chunk.iter().enumerate() {
            values[i] = match byte {
                b'A'..=b'Z' => byte - b'A',
                b'a'..=b'z' => byte - b'a' + 26,
                b'0'..=b'9' => byte - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                b'=' if last && i >= 2 => {
                    padding += 1;
                    0
                }
                _ => return None,
            };
        }
        if padding == 1 && chunk[3] != b'=' || padding == 2 && chunk[2] != b'=' {
            return None;
        }
        if padding > 0 && chunk[..4 - padding].contains(&b'=') {
            return None;
        }
        // Reject non-zero unused bits so encodings are canonical.
        if padding == 1 && values[2] & 0x03 != 0 {
            return None;
        }
        if padding == 2 && values[1] & 0x0f != 0 {
            return None;
        }
        out.push((values[0] << 2) | (values[1] >> 4));
        if padding < 2 {
            out.push((values[1] << 4) | (values[2] >> 2));
        }
        if padding == 0 {
            out.push((values[2] << 6) | values[3]);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn rfc8032_test_vector_verifies_and_rejects_tampering() {
        let public = hex("d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a");
        let signature = hex(
            "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155\
             5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b",
        );
        let mut keys = BTreeMap::new();
        keys.insert("rfc8032".to_string(), public.try_into().unwrap());
        let verifier = RingVerifier::new(keys);
        assert!(verifier.verify("rfc8032", b"", &signature).is_ok());
        assert!(verifier.verify("rfc8032", b"x", &signature).is_err());
        assert!(verifier.verify("other", b"", &signature).is_err());
        let mut bad = signature.clone();
        bad[0] ^= 0xff;
        assert!(verifier.verify("rfc8032", b"", &bad).is_err());
        assert!(RingVerifier::empty()
            .verify("rfc8032", b"", &signature)
            .is_err());
    }

    #[test]
    fn base64_decoder_is_strict() {
        assert_eq!(base64_decode("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(base64_decode("YQ==").unwrap(), b"a");
        for bad in [
            "", "abc", "a===", "=aaa", "aGVs!!==", "aGVsbG8", "ab=c", "YR==",
        ] {
            assert!(base64_decode(bad).is_none(), "{bad}");
        }
    }
}
