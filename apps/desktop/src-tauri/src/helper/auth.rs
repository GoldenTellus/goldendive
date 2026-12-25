//! Helper auth token lifecycle and in-memory auth sharing.

use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Pair of socket path + token for a helper started by this app.
///
/// `Debug` deliberately redacts the token so it cannot leak through logs or
/// panic messages.
#[derive(Clone, PartialEq, Eq)]
pub struct HelperAuth {
    pub socket_path: PathBuf,
    pub token: String,
}

impl fmt::Debug for HelperAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HelperAuth")
            .field("socket_path", &self.socket_path)
            .field("token", &"[REDACTED]")
            .finish()
    }
}

/// Shared in-memory auth for the helper started by this desktop app.
///
/// Empty when the app did not start the helper; probes then fall back to env
/// auth/default socket and report external helpers honestly.
#[derive(Clone, Default)]
pub struct SharedHelperAuth {
    inner: Arc<Mutex<Option<HelperAuth>>>,
}

impl SharedHelperAuth {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&self, socket_path: PathBuf, token: String) {
        if let Ok(mut guard) = self.inner.lock() {
            *guard = Some(HelperAuth {
                socket_path,
                token: token.trim().to_string(),
            });
        }
    }

    pub fn clear(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            *guard = None;
        }
    }

    pub fn snapshot(&self) -> Option<HelperAuth> {
        self.inner
            .lock()
            .ok()
            .and_then(|guard| guard.clone())
            .filter(|auth| !auth.socket_path.as_os_str().is_empty() && !auth.token.is_empty())
    }

    /// Return the token only for the exact socket this app started.
    pub fn token_for_socket(&self, socket_path: &Path) -> Option<String> {
        self.snapshot()
            .filter(|auth| auth.socket_path == socket_path)
            .map(|auth| auth.token)
    }

    pub fn has_token(&self) -> bool {
        self.snapshot().is_some()
    }
}

impl fmt::Debug for SharedHelperAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SharedHelperAuth")
            .field("has_token", &self.has_token())
            .finish()
    }
}

/// Generate a 256-bit random token encoded as 64 lowercase hex characters.
///
/// Reads `/dev/urandom` directly on Unix; fails closed on other platforms or
/// read errors instead of falling back to predictable values.
pub fn generate_token() -> Result<String, String> {
    #[cfg(unix)]
    {
        let mut bytes = [0u8; 32];
        let mut file = std::fs::File::open("/dev/urandom")
            .map_err(|error| format!("open urandom: {error}"))?;
        file.read_exact(&mut bytes)
            .map_err(|error| format!("read urandom: {error}"))?;
        let mut token = String::with_capacity(bytes.len() * 2);
        for byte in bytes {
            use std::fmt::Write as _;
            let _ = write!(&mut token, "{byte:02x}");
        }
        if token.len() != 64 {
            return Err("token generator produced an unexpected length".into());
        }
        Ok(token)
    }
    #[cfg(not(unix))]
    {
        Err("secure helper token generation is only implemented on Unix".into())
    }
}

/// Replace any literal occurrence of the token in bounded diagnostic text.
pub fn redact_token(text: &str, token: &str) -> String {
    if token.len() >= 8 && text.contains(token) {
        text.replace(token, "[REDACTED]")
    } else {
        text.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_is_256_bit_hex_and_unique() {
        let first = generate_token().expect("token");
        let second = generate_token().expect("token");
        assert_eq!(first.len(), 64);
        assert!(first.chars().all(|ch| ch.is_ascii_hexdigit()));
        assert_eq!(first, first.to_ascii_lowercase());
        assert_ne!(first, second);
    }

    #[test]
    fn shared_auth_scopes_token_to_started_socket() {
        let shared = SharedHelperAuth::new();
        assert!(!shared.has_token());
        assert!(shared.snapshot().is_none());
        shared.set(PathBuf::from("/tmp/a.sock"), "secret-token-value".into());
        assert!(shared.has_token());
        assert_eq!(
            shared.token_for_socket(Path::new("/tmp/a.sock")).as_deref(),
            Some("secret-token-value")
        );
        assert!(shared.token_for_socket(Path::new("/tmp/b.sock")).is_none());
        let debug = format!("{shared:?}");
        assert!(!debug.contains("secret-token-value"));
        let auth = shared.snapshot().expect("auth");
        let auth_debug = format!("{auth:?}");
        assert!(!auth_debug.contains("secret-token-value"));
        assert!(auth_debug.contains("REDACTED"));
        shared.clear();
        assert!(shared.snapshot().is_none());
    }

    #[test]
    fn redact_token_removes_literal_token_only() {
        let token = "abc123def456";
        let out = redact_token(&format!("stderr token={token} end"), token);
        assert!(!out.contains(token));
        assert!(out.contains("[REDACTED]"));
        assert_eq!(redact_token("short ab", "ab"), "short ab");
    }
}
