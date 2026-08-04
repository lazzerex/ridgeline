use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

const CAPACITY: f64 = 10.0;
const WINDOW: Duration = Duration::from_secs(60);
const IDLE_TTL: Duration = Duration::from_secs(600);
const MAX_TRACKED: usize = 10_000;

/// token bucket per client, held as `app_context`
pub struct RateLimiter {
    buckets: Mutex<HashMap<String, Bucket>>,
}

struct Bucket {
    tokens: f64,
    updated: Instant,
}

impl RateLimiter {
    pub fn new() -> Self {
        Self {
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// `Err(retry_after_secs)` when the caller is over its limit.
    pub fn check(&self, key: &str) -> Result<(), u64> {
        let refill_per_sec = CAPACITY / WINDOW.as_secs_f64();
        let now = Instant::now();
        let mut buckets = self.buckets.lock().unwrap_or_else(PoisonError::into_inner);

        // an unbounded map is its own denial of service, so drop idle keys
        if buckets.len() >= MAX_TRACKED {
            buckets.retain(|_, bucket| now.duration_since(bucket.updated) < IDLE_TTL);
        }

        let bucket = buckets.entry(key.to_owned()).or_insert(Bucket {
            tokens: CAPACITY,
            updated: now,
        });

        let elapsed = now.duration_since(bucket.updated).as_secs_f64();
        bucket.tokens = (bucket.tokens + elapsed * refill_per_sec).min(CAPACITY);
        bucket.updated = now;

        if bucket.tokens >= 1.0 {
            bucket.tokens -= 1.0;
            return Ok(());
        }

        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let retry_after = ((1.0 - bucket.tokens) / refill_per_sec).ceil() as u64;
        Err(retry_after.max(1))
    }
}

/// Identifies the caller from `X-Forwarded-For`.
///
/// Takes the rightmost entry: a reverse proxy appends the address it actually
/// saw, so that entry is the only one it vouches for. The leftmost entry is
/// whatever the client sent and can be rotated freely to defeat the limit.
pub fn client_key(forwarded_for: Option<&str>) -> &str {
    forwarded_for
        .and_then(|value| value.rsplit(',').next())
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .unwrap_or("unknown")
}

#[cfg(test)]
mod tests {
    use super::{CAPACITY, RateLimiter, client_key};

    #[test]
    fn allows_up_to_capacity_then_refuses() {
        let limiter = RateLimiter::new();
        for i in 0..CAPACITY as u32 {
            assert!(limiter.check("1.2.3.4").is_ok(), "request {i} should pass");
        }
        let refused = limiter.check("1.2.3.4");
        assert!(refused.is_err());
        assert!(refused.unwrap_err() >= 1, "retry-after must be actionable");
    }

    #[test]
    fn buckets_are_per_client() {
        let limiter = RateLimiter::new();
        for _ in 0..CAPACITY as u32 {
            limiter.check("1.2.3.4").ok();
        }
        assert!(limiter.check("1.2.3.4").is_err());
        assert!(limiter.check("5.6.7.8").is_ok(), "other client unaffected");
    }

    #[test]
    fn trusts_the_rightmost_forwarded_entry() {
        // a client sending its own header must not be able to pick its own key
        assert_eq!(client_key(Some("1.1.1.1, 9.9.9.9")), "9.9.9.9");
        assert_eq!(client_key(Some("spoofed, 203.0.113.7")), "203.0.113.7");
        assert_eq!(client_key(Some("203.0.113.7")), "203.0.113.7");
        assert_eq!(client_key(Some("  203.0.113.7  ")), "203.0.113.7");
    }

    #[test]
    fn falls_back_when_the_header_is_absent_or_empty() {
        assert_eq!(client_key(None), "unknown");
        assert_eq!(client_key(Some("")), "unknown");
        assert_eq!(client_key(Some("1.1.1.1,   ")), "unknown");
    }

    #[test]
    fn spoofed_prefixes_share_one_bucket() {
        let limiter = RateLimiter::new();
        // same real client, rotating the part it controls
        for i in 0..CAPACITY as u32 {
            let header = format!("{i}.{i}.{i}.{i}, 203.0.113.7");
            assert!(limiter.check(client_key(Some(&header))).is_ok());
        }
        let header = "99.99.99.99, 203.0.113.7";
        assert!(limiter.check(client_key(Some(header))).is_err());
    }
}
