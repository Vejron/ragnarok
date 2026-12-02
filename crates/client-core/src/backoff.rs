//! Delays between reconnect attempts. Mirrors `client/src/net/backoff.ts`.

use std::time::Duration;

/// Doubling from `base` up to `max`, each spread by up to 25 per cent either way so that clients
/// dropped together (a server restart) do not come back together. `reset` after a connection has worked.
pub struct Backoff {
    base: Duration,
    max: Duration,
    attempts: u32,
    /// A small generator for the spread, seeded per client.
    seed: u64,
}

impl Backoff {
    pub fn new(base: Duration, max: Duration, seed: u64) -> Self {
        Self { base, max, attempts: 0, seed: seed | 1 }
    }

    /// The wait before the next attempt.
    pub fn next_delay(&mut self) -> Duration {
        let delay = self.max.min(self.base.saturating_mul(1 << self.attempts.min(16)));
        self.attempts = (self.attempts + 1).min(16);
        // xorshift64: the spread needs to differ between clients, nothing more.
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        let unit = (self.seed >> 11) as f64 / (1u64 << 53) as f64;
        delay.mul_f64(0.75 + unit * 0.5)
    }

    pub fn reset(&mut self) {
        self.attempts = 0;
    }
}

impl Default for Backoff {
    fn default() -> Self {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |t| t.as_nanos() as u64);
        Self::new(Duration::from_secs(1), Duration::from_secs(30), seed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delays_double_to_the_cap_within_a_quarter_either_way_and_reset() {
        let mut backoff = Backoff::new(Duration::from_secs(1), Duration::from_secs(30), 7);
        for nominal in [1.0, 2.0, 4.0, 8.0, 16.0, 30.0, 30.0] {
            let delay = backoff.next_delay().as_secs_f64();
            assert!(delay >= nominal * 0.75 && delay <= nominal * 1.25, "{delay} for {nominal}");
        }
        backoff.reset();
        assert!(backoff.next_delay() <= Duration::from_millis(1250));
    }
}
