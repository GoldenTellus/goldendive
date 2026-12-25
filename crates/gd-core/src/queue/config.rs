//! Clock, process probe and configuration for the persistent queue.
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use super::{DEFAULT_CAPACITY, DEFAULT_TTL_MS};

pub trait HostProbe: Send + Sync {
    fn is_alive(&self, pid: u32) -> bool;
}

/// Never reaps unknown pids: safe default when no OS probe is wired.
pub struct ConservativeProbe;

impl HostProbe for ConservativeProbe {
    fn is_alive(&self, _pid: u32) -> bool {
        true
    }
}

/// Treats every pid as dead (used by recovery tests and explicit "reap all" flows).
pub struct DeadPidProbe;

impl HostProbe for DeadPidProbe {
    fn is_alive(&self, _pid: u32) -> bool {
        false
    }
}

/// Wall clock abstraction for deterministic TTL/order tests.
pub trait Clock: Send + Sync {
    fn now_ms(&self) -> u64;
}

/// System wall clock (ms since UNIX epoch).
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    }
}

/// Controllable clock for tests.
#[derive(Debug, Default)]
pub struct ManualClock {
    now: AtomicU64,
}

impl ManualClock {
    pub fn new(now_ms: u64) -> Self {
        Self {
            now: AtomicU64::new(now_ms),
        }
    }
    pub fn set(&self, now_ms: u64) {
        self.now.store(now_ms, Ordering::SeqCst);
    }
    pub fn advance(&self, delta_ms: u64) {
        self.now.fetch_add(delta_ms, Ordering::SeqCst);
    }
}

impl Clock for ManualClock {
    fn now_ms(&self) -> u64 {
        self.now.load(Ordering::SeqCst)
    }
}

/// Queue configuration (bounded capacity, TTL, clock and process probe).
#[derive(Clone)]
pub struct QueueConfig {
    pub capacity: usize,
    pub ttl_ms: u64,
    pub clock: Arc<dyn Clock>,
    pub probe: Arc<dyn HostProbe>,
}

impl Default for QueueConfig {
    fn default() -> Self {
        Self {
            capacity: DEFAULT_CAPACITY,
            ttl_ms: DEFAULT_TTL_MS,
            clock: Arc::new(SystemClock),
            probe: Arc::new(ConservativeProbe),
        }
    }
}
