use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnerRole {
    App,
    Brain,
}

impl OwnerRole {
    pub fn label(self) -> &'static str {
        match self {
            OwnerRole::App => "goldendive owner app\n",
            OwnerRole::Brain => "goldendive owner brain\n",
        }
    }
}

/// HMAC-SHA256 (RFC 2104) using SHA-256.
pub fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    const BLOCK: usize = 64;
    let mut block = [0u8; BLOCK];
    if key.len() > BLOCK {
        let digest = Sha256::digest(key);
        block[..digest.len()].copy_from_slice(&digest);
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; BLOCK];
    let mut opad = [0x5cu8; BLOCK];
    for i in 0..BLOCK {
        ipad[i] ^= block[i];
        opad[i] ^= block[i];
    }
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(message);
    let inner_digest = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_digest);
    let out = outer.finalize();
    let mut result = [0u8; 32];
    result.copy_from_slice(&out);
    result
}

pub fn to_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(s, "{b:02x}");
    }
    s
}

/// Constant-time byte comparison for secret/proof verification.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// `owner_proof` from `goldendive.protocol.v1`: hex HMAC-SHA256(token, prefix + nonce).
pub fn owner_proof(token: &[u8], nonce: &str, role: OwnerRole) -> String {
    let mut msg = Vec::with_capacity(role.label().len() + nonce.len());
    msg.extend_from_slice(role.label().as_bytes());
    msg.extend_from_slice(nonce.as_bytes());
    to_hex(&hmac_sha256(token, &msg))
}

pub fn verify_owner_proof(token: &[u8], nonce: &str, role: OwnerRole, proof_hex: &str) -> bool {
    let expected = owner_proof(token, nonce, role);
    constant_time_eq(
        expected.as_bytes(),
        proof_hex.trim().to_ascii_lowercase().as_bytes(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_sha256_matches_rfc4231_case_1() {
        // RFC 4231 test case 1: key = 0x0b * 20, data = "Hi There".
        let out = hmac_sha256(&[0x0b; 20], b"Hi There");
        assert_eq!(
            to_hex(&out),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
    }

    #[test]
    fn owner_proof_matches_protocol_schema_shape_and_verifies() {
        let token = b"owner-token";
        let nonce = "abcdefghijklmnopqrstuvwxyz012345";
        let proof = owner_proof(token, nonce, OwnerRole::App);
        assert_eq!(proof.len(), 64);
        assert!(proof.chars().all(|c| c.is_ascii_hexdigit()));
        assert!(verify_owner_proof(token, nonce, OwnerRole::App, &proof));
        assert!(verify_owner_proof(
            token,
            nonce,
            OwnerRole::App,
            &proof.to_uppercase()
        ));
        assert!(!verify_owner_proof(token, nonce, OwnerRole::Brain, &proof));
        assert!(!verify_owner_proof(token, nonce, OwnerRole::App, "00"));
        assert!(!verify_owner_proof(b"other", nonce, OwnerRole::App, &proof));
        let mut tampered = proof.into_bytes();
        tampered[63] = if tampered[63] == b'0' { b'1' } else { b'0' };
        assert!(!verify_owner_proof(
            token,
            nonce,
            OwnerRole::App,
            std::str::from_utf8(&tampered).unwrap()
        ));
    }

    #[test]
    fn constant_time_eq_compares_lengths_and_bytes() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"abcd"));
        assert!(constant_time_eq(b"", b""));
    }
}
