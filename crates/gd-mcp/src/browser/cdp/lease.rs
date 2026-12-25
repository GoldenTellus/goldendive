//! Single-owner tab leases with TTL, renewal, release and expiry/re-acquisition.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::browser::error::BrowserError;
use crate::clock::{Clock, SystemClock};

/// Default tab lease TTL (scope G-01: lease expiry).
pub const DEFAULT_LEASE_TTL: Duration = Duration::from_secs(30);
const MAX_OWNER_CHARS: usize = 128;
const MAX_TARGET_CHARS: usize = 256;

/// Active lease for one tab target.
#[derive(Debug, Clone, PartialEq)]
pub struct TabLease {
    pub target_id: String,
    pub owner: String,
    pub ttl: Duration,
    pub expires_at: Instant,
}

impl TabLease {
    pub fn remaining(&self) -> Duration {
        self.expires_at.saturating_duration_since(Instant::now())
    }
}

#[derive(Debug, Clone)]
struct LeaseRecord {
    owner: String,
    expires_at: Instant,
}

struct LeaseInner {
    ttl: Duration,
    clock: Arc<dyn Clock>,
    leases: Mutex<HashMap<String, LeaseRecord>>,
}

/// Thread-safe lease manager: at most one owner per tab target; expired
/// leases are reclaimed on the next operation.
#[derive(Clone)]
pub struct LeaseManager {
    inner: Arc<LeaseInner>,
}

impl std::fmt::Debug for LeaseManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LeaseManager")
            .field("ttl", &self.inner.ttl)
            .finish_non_exhaustive()
    }
}

impl LeaseManager {
    pub fn new(ttl: Duration) -> Self {
        Self::with_clock(ttl, Arc::new(SystemClock))
    }

    pub fn with_clock(ttl: Duration, clock: Arc<dyn Clock>) -> Self {
        Self {
            inner: Arc::new(LeaseInner {
                ttl: ttl.max(Duration::from_millis(1)),
                clock,
                leases: Mutex::new(HashMap::new()),
            }),
        }
    }

    pub fn ttl(&self) -> Duration {
        self.inner.ttl
    }

    /// Acquire or renew a tab lease for `owner`. Another active owner is
    /// denied with `cdp_lease_denied`; an expired lease is reclaimed.
    pub fn acquire(&self, target_id: &str, owner: &str) -> Result<TabLease, BrowserError> {
        let target_id = validate_target(target_id)?;
        let owner = validate_owner(owner)?;
        let now = self.inner.clock.now();
        let mut leases = self.lock();
        purge_expired(&mut leases, now);
        if let Some(record) = leases.get_mut(&target_id) {
            if record.owner != owner {
                return Err(BrowserError::new(
                    "cdp_lease_denied",
                    format!("tab {target_id} is leased by another owner"),
                ));
            }
            record.expires_at = now + self.inner.ttl;
            return Ok(lease(target_id, owner, self.inner.ttl, record.expires_at));
        }
        let expires_at = now + self.inner.ttl;
        leases.insert(
            target_id.clone(),
            LeaseRecord {
                owner: owner.clone(),
                expires_at,
            },
        );
        Ok(lease(target_id, owner, self.inner.ttl, expires_at))
    }

    /// Renew an active lease for the same owner.
    pub fn renew(&self, target_id: &str, owner: &str) -> Result<TabLease, BrowserError> {
        let target_id = validate_target(target_id)?;
        let owner = validate_owner(owner)?;
        let now = self.inner.clock.now();
        let mut leases = self.lock();
        purge_expired(&mut leases, now);
        let Some(record) = leases.get_mut(&target_id) else {
            return Err(BrowserError::new(
                "cdp_lease_expired",
                format!("tab {target_id} has no active lease"),
            ));
        };
        if record.owner != owner {
            return Err(BrowserError::new(
                "cdp_lease_denied",
                format!("tab {target_id} is leased by another owner"),
            ));
        }
        record.expires_at = now + self.inner.ttl;
        Ok(lease(target_id, owner, self.inner.ttl, record.expires_at))
    }

    /// Release a lease owned by `owner` (idempotent when already absent).
    pub fn release(&self, target_id: &str, owner: &str) -> Result<(), BrowserError> {
        let target_id = validate_target(target_id)?;
        let owner = validate_owner(owner)?;
        let now = self.inner.clock.now();
        let mut leases = self.lock();
        purge_expired(&mut leases, now);
        match leases.get(&target_id) {
            Some(record) if record.owner != owner => Err(BrowserError::new(
                "cdp_lease_denied",
                format!("tab {target_id} is leased by another owner"),
            )),
            Some(_) => {
                leases.remove(&target_id);
                Ok(())
            }
            None => Ok(()),
        }
    }

    /// Current owner of an unexpired tab lease, if any.
    pub fn holder(&self, target_id: &str) -> Option<String> {
        let target_id = target_id.trim();
        if target_id.is_empty() {
            return None;
        }
        let now = self.inner.clock.now();
        let mut leases = self.lock();
        purge_expired(&mut leases, now);
        leases.get(target_id).map(|record| record.owner.clone())
    }

    /// Snapshot of active (unexpired) leases.
    pub fn active_leases(&self) -> Vec<TabLease> {
        let now = self.inner.clock.now();
        let mut leases = self.lock();
        purge_expired(&mut leases, now);
        let mut out: Vec<TabLease> = leases
            .iter()
            .map(|(target_id, record)| {
                lease(
                    target_id.clone(),
                    record.owner.clone(),
                    self.inner.ttl,
                    record.expires_at,
                )
            })
            .collect();
        out.sort_by(|left, right| left.target_id.cmp(&right.target_id));
        out
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, LeaseRecord>> {
        self.inner
            .leases
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

fn lease(target_id: String, owner: String, ttl: Duration, expires_at: Instant) -> TabLease {
    TabLease {
        target_id,
        owner,
        ttl,
        expires_at,
    }
}

fn purge_expired(leases: &mut HashMap<String, LeaseRecord>, now: Instant) {
    leases.retain(|_, record| record.expires_at > now);
}

fn validate_target(raw: &str) -> Result<String, BrowserError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.chars().any(char::is_control)
        || trimmed.chars().count() > MAX_TARGET_CHARS
    {
        return Err(BrowserError::new(
            "invalid_args",
            "target id must be a non-empty bounded string",
        ));
    }
    Ok(trimmed.to_string())
}

fn validate_owner(raw: &str) -> Result<String, BrowserError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.chars().any(char::is_control)
        || trimmed.chars().count() > MAX_OWNER_CHARS
    {
        return Err(BrowserError::new(
            "invalid_args",
            "lease owner must be a non-empty bounded string",
        ));
    }
    Ok(trimmed.to_string())
}
