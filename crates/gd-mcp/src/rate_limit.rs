//! Bounded token-bucket rate limiter for local MCP HTTP requests.
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimitConfig {
    /// Burst capacity in requests; `0` disables limiting.
    pub max_requests: u32,
    pub window: Duration,
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        Self {
            max_requests: 600,
            window: Duration::from_secs(1),
        }
    }
}

impl RateLimitConfig {
    pub const fn unlimited() -> Self {
        Self {
            max_requests: 0,
            window: Duration::from_secs(1),
        }
    }
}

#[derive(Debug)]
struct Bucket {
    tokens: f64,
    last: Instant,
}

/// Shared limiter. `try_acquire` returns `Err(retry_after)` when exhausted.
#[derive(Debug, Clone)]
pub struct RateLimiter {
    config: RateLimitConfig,
    bucket: Arc<Mutex<Bucket>>,
}

impl RateLimiter {
    pub fn new(config: RateLimitConfig) -> Self {
        let tokens = f64::from(config.max_requests);
        Self {
            config,
            bucket: Arc::new(Mutex::new(Bucket {
                tokens,
                last: Instant::now(),
            })),
        }
    }

    pub fn config(&self) -> RateLimitConfig {
        self.config
    }

    pub fn try_acquire(&self) -> Result<(), Duration> {
        self.try_acquire_at(Instant::now())
    }

    /// Deterministic variant used by tests and by callers with a shared clock.
    pub fn try_acquire_at(&self, now: Instant) -> Result<(), Duration> {
        if self.config.max_requests == 0 {
            return Ok(());
        }
        let capacity = f64::from(self.config.max_requests);
        let window_secs = self.config.window.as_secs_f64().max(0.001);
        let rate = capacity / window_secs;
        let mut bucket = self.bucket.lock().expect("rate limiter lock");
        if now > bucket.last {
            let elapsed = now.duration_since(bucket.last).as_secs_f64();
            bucket.tokens = (bucket.tokens + elapsed * rate).min(capacity);
            bucket.last = now;
        }
        if bucket.tokens >= 1.0 {
            bucket.tokens -= 1.0;
            Ok(())
        } else {
            let wait = (1.0 - bucket.tokens) / rate;
            Err(Duration::from_secs_f64(wait.max(0.001)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bucket_exhausts_and_refills() {
        let limiter = RateLimiter::new(RateLimitConfig {
            max_requests: 2,
            window: Duration::from_secs(1),
        });
        let t0 = Instant::now();
        assert!(limiter.try_acquire_at(t0).is_ok());
        assert!(limiter.try_acquire_at(t0).is_ok());
        let retry = limiter.try_acquire_at(t0).unwrap_err();
        assert!(retry <= Duration::from_secs(1));
        assert!(limiter.try_acquire_at(t0 + Duration::from_secs(1)).is_ok());
    }

    #[test]
    fn unlimited_never_blocks() {
        let limiter = RateLimiter::new(RateLimitConfig::unlimited());
        for _ in 0..1000 {
            assert!(limiter.try_acquire().is_ok());
        }
    }
}
