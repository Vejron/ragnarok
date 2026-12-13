//! Delays between reconnect attempts, for both clients: the browser makes them through `sim-wasm` (PARITY.md).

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
        // Mixed once (SplitMix64's finaliser), so that seeds close together, as small ones or the bits of
        // two nearby floats are, spread apart from the first delay.
        let mut mixed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^= mixed >> 31;
        Self { base, max, attempts: 0, seed: mixed | 1 }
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

/// Seeded from the system's clock, which a browser's WASM has not: there the caller passes a seed to `new`.
#[cfg(feature = "native")]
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

    #[test]
    fn a_server_away_for_a_long_time_is_tried_at_the_cap_and_never_overflows() {
        let mut backoff = Backoff::new(Duration::from_secs(1), Duration::from_secs(30), 7);
        for _ in 0..100 {
            backoff.next_delay();
        }
        let delay = backoff.next_delay().as_secs_f64();
        assert!((22.5..=37.5).contains(&delay), "{delay}");
    }

    #[test]
    fn clients_seeded_apart_come_back_apart() {
        let first = |seed| Backoff::new(Duration::from_secs(1), Duration::from_secs(30), seed).next_delay();
        assert_ne!(first(1), first(2));
        assert_ne!(first(0.25f64.to_bits()), first(0.75f64.to_bits()));
    }
}
