//! Circuit breaker: after `failures` consecutive errors the tier is skipped for `cooldown_ms`,
//! then one trial call is let through (half-open). Open means "use the deterministic fallback".

use std::sync::Mutex;
use std::time::{Duration, Instant};

use matchpay_core::platform::BreakerConfig;

#[derive(Debug, Default)]
struct State {
    failures: u32,
    open_until: Option<Instant>,
}

/// Thread-safe consecutive-failure breaker.
#[derive(Debug)]
pub struct Breaker {
    cfg: BreakerConfig,
    state: Mutex<State>,
}

impl Breaker {
    /// New closed breaker.
    pub fn new(cfg: BreakerConfig) -> Self {
        Self {
            cfg,
            state: Mutex::new(State::default()),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Whether a call may be attempted now (closed, or cooldown elapsed).
    pub fn allow(&self) -> bool {
        match self.lock().open_until {
            Some(until) => Instant::now() >= until,
            None => true,
        }
    }

    /// True while calls are being refused.
    pub fn is_open(&self) -> bool {
        !self.allow()
    }

    /// Record the outcome of an attempted call.
    pub fn record(&self, ok: bool) {
        let mut s = self.lock();
        if ok {
            *s = State::default();
            return;
        }
        s.failures += 1;
        if s.failures >= self.cfg.failures.max(1) {
            s.open_until = Some(Instant::now() + Duration::from_millis(self.cfg.cooldown_ms));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_after_threshold_and_half_opens_after_cooldown() {
        let b = Breaker::new(BreakerConfig {
            failures: 2,
            cooldown_ms: 30,
        });
        b.record(false);
        assert!(b.allow());
        b.record(false);
        assert!(b.is_open());
        std::thread::sleep(Duration::from_millis(40));
        assert!(b.allow());
        b.record(true);
        b.record(false);
        assert!(b.allow(), "success resets the failure count");
    }
}
