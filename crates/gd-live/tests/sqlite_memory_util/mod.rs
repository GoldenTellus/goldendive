#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use gd_live::{MemoryCipher, MemoryError};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "goldendive-fastbrain-{tag}-{}-{nanos}-{seq}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn join(&self, rel: impl AsRef<Path>) -> PathBuf {
        self.path.join(rel)
    }

    pub fn db_path(&self) -> PathBuf {
        self.join("fastbrain.sqlite")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

pub fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs_f64())
        .unwrap_or(0.0)
}

/// Fake authenticated XOR cipher for tests (not for production use).
pub struct XorCipher {
    key: u8,
    name: &'static str,
}

impl XorCipher {
    pub fn new(key: u8) -> Self {
        Self {
            key,
            name: "xor-test",
        }
    }
    pub fn named(key: u8, name: &'static str) -> Self {
        Self { key, name }
    }
    fn tag(&self) -> [u8; 4] {
        [
            self.key ^ 0x5A,
            self.key.wrapping_add(1) ^ 0xA5,
            self.key.wrapping_mul(3) ^ 0x3C,
            self.key.wrapping_add(7) ^ 0x77,
        ]
    }
}

impl MemoryCipher for XorCipher {
    fn name(&self) -> &str {
        self.name
    }
    fn encrypt(&self, plain: &[u8]) -> Result<Vec<u8>, MemoryError> {
        let mut out = Vec::with_capacity(plain.len() + 4);
        out.extend_from_slice(&self.tag());
        out.extend(plain.iter().map(|byte| byte ^ self.key));
        Ok(out)
    }
    fn decrypt(&self, sealed: &[u8]) -> Result<Vec<u8>, MemoryError> {
        if sealed.len() < 4 || sealed[..4] != self.tag()[..] {
            return Err(MemoryError::Cipher("bad xor key".into()));
        }
        Ok(sealed[4..].iter().map(|byte| byte ^ self.key).collect())
    }
}
