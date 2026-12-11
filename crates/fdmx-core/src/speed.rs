use parking_lot::Mutex;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const SAMPLE_WINDOW: Duration = Duration::from_millis(2000);

struct Inner {
    start: Instant,
    samples: VecDeque<(Instant, u64)>,
    peak: f64,
    current: f64,
}

/// Measures real throughput from successfully received bytes with a rolling
/// window. It never fabricates values: when no bytes move, speed is zero.
pub struct SpeedMeter {
    inner: Mutex<Inner>,
}

impl SpeedMeter {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            inner: Mutex::new(Inner {
                start: now,
                samples: VecDeque::from([(now, 0)]),
                peak: 0.0,
                current: 0.0,
            }),
        }
    }

    pub fn reset(&self, bytes: u64) {
        let now = Instant::now();
        let mut inner = self.inner.lock();
        inner.start = now;
        inner.samples.clear();
        inner.samples.push_back((now, bytes));
        inner.current = 0.0;
        inner.peak = 0.0;
    }

    /// Feed the absolute number of received bytes; returns the measured bytes/s.
    pub fn observe(&self, total_bytes: u64, now: Instant) -> f64 {
        let mut inner = self.inner.lock();
        if let Some(&(_, last_bytes)) = inner.samples.back() {
            if total_bytes < last_bytes {
                inner.start = now;
                inner.samples.clear();
                inner.current = 0.0;
            } else if total_bytes == last_bytes {
                if inner.samples.len() == 1 {
                    if let Some(sample) = inner.samples.back_mut() {
                        sample.0 = now;
                    }
                }
                inner.current = 0.0;
                return 0.0;
            }
        }
        inner.samples.push_back((now, total_bytes));
        let cutoff = now.checked_sub(SAMPLE_WINDOW).unwrap_or(now);
        while inner.samples.len() > 2 {
            let second = inner.samples[1].0;
            if second <= cutoff {
                inner.samples.pop_front();
            } else {
                break;
            }
        }
        if inner.samples.len() >= 2 {
            let (first_t, first_b) = inner.samples.front().copied().unwrap();
            let (last_t, last_b) = inner.samples.back().copied().unwrap();
            let span = last_t.saturating_duration_since(first_t).as_secs_f64();
            if span >= 0.05 && last_b >= first_b {
                let bps = (last_b - first_b) as f64 / span;
                inner.current = bps;
                if bps > inner.peak {
                    inner.peak = bps;
                }
            } else if span > 0.0 {
                inner.current = 0.0;
            }
        }
        inner.current
    }

    pub fn current(&self) -> f64 {
        self.inner.lock().current
    }

    pub fn peak(&self) -> f64 {
        self.inner.lock().peak
    }

    pub fn average(&self, bytes: u64) -> f64 {
        let inner = self.inner.lock();
        let elapsed = inner.start.elapsed().as_secs_f64();
        if elapsed > 0.25 {
            bytes as f64 / elapsed
        } else {
            0.0
        }
    }

    pub fn elapsed(&self) -> Duration {
        self.inner.lock().start.elapsed()
    }

    /// Current speed if the meter has not received fresh samples recently.
    pub fn decayed_current(&self, now: Instant) -> f64 {
        let inner = self.inner.lock();
        match inner.samples.back() {
            Some(&(t, _)) if now.saturating_duration_since(t) > Duration::from_secs(1) => 0.0,
            _ => inner.current,
        }
    }
}

impl Default for SpeedMeter {
    fn default() -> Self {
        Self::new()
    }
}

struct Bucket {
    allowance: f64,
    last: Instant,
}

/// Async token-bucket bandwidth limiter. A rate of 0 means unlimited.
pub struct RateLimiter {
    rate: AtomicU64,
    bucket: Mutex<Bucket>,
}

impl RateLimiter {
    pub fn new(rate: u64) -> Self {
        Self {
            rate: AtomicU64::new(rate),
            bucket: Mutex::new(Bucket {
                allowance: 0.0,
                last: Instant::now(),
            }),
        }
    }

    pub fn rate(&self) -> u64 {
        self.rate.load(Ordering::Relaxed)
    }

    pub fn set_rate(&self, rate: u64) {
        let mut bucket = self.bucket.lock();
        bucket.last = Instant::now();
        bucket.allowance = 0.0;
        self.rate.store(rate, Ordering::Relaxed);
    }

    /// Waits until `bytes` may be transferred. Cancellation is the caller's
    /// responsibility (wrap in a select! against a cancellation token).
    pub async fn acquire(&self, bytes: u64) {
        loop {
            let rate = self.rate.load(Ordering::Relaxed);
            if rate == 0 || bytes == 0 {
                return;
            }
            let wait = {
                let mut bucket = self.bucket.lock();
                let now = Instant::now();
                let elapsed = now.saturating_duration_since(bucket.last).as_secs_f64();
                bucket.last = now;
                let cap = (rate as f64).max(bytes as f64) * 1.05;
                bucket.allowance = (bucket.allowance + elapsed * rate as f64).min(cap);
                if bucket.allowance >= bytes as f64 {
                    bucket.allowance -= bytes as f64;
                    return;
                }
                (bytes as f64 - bucket.allowance) / rate as f64
            };
            tokio::time::sleep(Duration::from_secs_f64(wait.clamp(0.005, 0.25))).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_is_computed_from_real_bytes() {
        let meter = SpeedMeter::new();
        let t0 = Instant::now();
        meter.observe(0, t0);
        meter.observe(1_000_000, t0 + Duration::from_secs(1));
        let bps = meter.observe(2_000_000, t0 + Duration::from_secs(2));
        assert!((bps - 1_000_000.0).abs() < 1.0, "got {bps}");
        assert!(meter.peak() >= bps - 1.0);
    }

    #[test]
    fn speed_is_zero_when_no_bytes_flow() {
        let meter = SpeedMeter::new();
        let t0 = Instant::now();
        meter.observe(500, t0);
        let bps = meter.observe(500, t0 + Duration::from_secs(1));
        assert_eq!(bps, 0.0);
        assert_eq!(meter.decayed_current(t0 + Duration::from_secs(5)), 0.0);
    }

    #[test]
    fn speed_decays_after_stall() {
        let meter = SpeedMeter::new();
        let t0 = Instant::now();
        meter.observe(0, t0);
        meter.observe(1_000_000, t0 + Duration::from_secs(1));
        assert!(meter.current() > 0.0);
        assert_eq!(meter.decayed_current(t0 + Duration::from_secs(4)), 0.0);
    }

    #[test]
    fn counter_reset_does_not_produce_negative_speed() {
        let meter = SpeedMeter::new();
        let t0 = Instant::now();
        meter.observe(10_000, t0);
        let bps = meter.observe(100, t0 + Duration::from_secs(1));
        assert!(bps >= 0.0);
    }

    #[tokio::test]
    async fn limiter_throttles_transfer() {
        let limiter = RateLimiter::new(100_000);
        let start = Instant::now();
        limiter.acquire(20_000).await;
        assert!(start.elapsed() >= Duration::from_millis(120));
    }

    #[tokio::test]
    async fn unlimited_limiter_is_instant() {
        let limiter = RateLimiter::new(0);
        let start = Instant::now();
        limiter.acquire(100_000_000).await;
        assert!(start.elapsed() < Duration::from_millis(50));
    }

    #[tokio::test]
    async fn rate_can_change_at_runtime() {
        let limiter = RateLimiter::new(0);
        limiter.set_rate(10_000_000);
        let start = Instant::now();
        limiter.acquire(10_000).await;
        assert!(start.elapsed() < Duration::from_millis(100));
        limiter.set_rate(0);
        let start = Instant::now();
        limiter.acquire(10_000).await;
        assert!(start.elapsed() < Duration::from_millis(20));
    }
}
