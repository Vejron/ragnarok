//! The server's tick as it arrives, and how far behind it to draw others (Quake 3 / Source style), and
//! the round trip from pings, for both clients: the browser's through `sim-wasm` (PARITY.md). Times
//! are seconds on the client's own monotonic clock.

use shared::consts::{SNAPSHOT_EVERY, TICK_RATE};
use std::collections::VecDeque;

/// Weight of each new offset sample. Small, so one late packet barely moves the clock.
const OFFSET_SMOOTHING: f64 = 0.05;
/// Late packets get a smaller weight than early ones: the clock should track the fastest path, not the average delay.
const LATE_SMOOTHING: f64 = 0.01;
const JITTER_SMOOTHING: f64 = 0.1;
/// Weight of each new offset sample while the server is falling behind our clock.
const DRIFT_SMOOTHING: f64 = 0.2;
/// Weight of each sample in the running average of signed deviation: about a second of snapshots.
const BIAS_SMOOTHING: f64 = 0.03;
/// Arrivals this many ticks late on average are not jitter but a server whose ticks do not keep pace.
const DRIFT_TICKS: f64 = SNAPSHOT_EVERY as f64;
/// Deviation beyond this many ticks means the server restarted or the client slept: resync.
const RESYNC_TICKS: f64 = 60.0;
/// Bounds of the interpolation delay, ticks.
const MIN_DELAY: f64 = SNAPSHOT_EVERY as f64 * 1.5;
const MAX_DELAY: f64 = 30.0;

/// Estimates the server tick "as currently arriving" from snapshot arrival times, and an adaptive
/// interpolation delay from their jitter.
#[derive(Default)]
pub struct ServerClock {
    /// `server tick ≈ seconds * TICK_RATE + offset`.
    offset: Option<f64>,
    /// Smoothed absolute deviation of arrivals, ticks.
    pub jitter: f64,
    /// Smoothed signed deviation of arrivals, ticks: negative when they keep coming late.
    bias: f64,
}

impl ServerClock {
    /// A snapshot of `server_tick` arrived at `seconds`.
    pub fn observe(&mut self, server_tick: u32, seconds: f64) {
        let sample = f64::from(server_tick) - seconds * f64::from(TICK_RATE);
        let Some(offset) = self.offset.filter(|offset| (sample - offset).abs() <= RESYNC_TICKS) else {
            *self = Self { offset: Some(sample), ..Self::default() };
            return;
        };
        let deviation = sample - offset;
        self.bias += (deviation - self.bias) * BIAS_SMOOTHING;
        let drifting = self.bias < -DRIFT_TICKS;
        let weight = if drifting { DRIFT_SMOOTHING } else if deviation > 0.0 { OFFSET_SMOOTHING } else { LATE_SMOOTHING };
        self.offset = Some(offset + deviation * weight);
        self.jitter += (deviation.abs() - self.jitter) * JITTER_SMOOTHING;
    }

    pub fn synced(&self) -> bool {
        self.offset.is_some()
    }

    /// The estimated newest server tick at `seconds`.
    pub fn tick_at(&self, seconds: f64) -> f64 {
        seconds * f64::from(TICK_RATE) + self.offset.unwrap_or(0.0)
    }

    /// How far behind `tick_at` to draw others, ticks: two snapshot intervals plus jitter.
    pub fn interp_delay(&self) -> f64 {
        (f64::from(SNAPSHOT_EVERY) * 2.0 + self.jitter * 2.0).clamp(MIN_DELAY, MAX_DELAY)
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Round-trip time from ping and pong, smoothed for display, seconds.
#[derive(Default)]
pub struct RttEstimator {
    sent: VecDeque<(u32, f64)>,
    nonce: u32,
    pub rtt: Option<f64>,
}

impl RttEstimator {
    /// The nonce of a ping sent at `seconds`.
    pub fn next(&mut self, seconds: f64) -> u32 {
        self.nonce = self.nonce.wrapping_add(1);
        self.sent.push_back((self.nonce, seconds));
        if self.sent.len() > 16 {
            self.sent.pop_front();
        }
        self.nonce
    }

    /// The pong of ping `nonce` arrived at `seconds`.
    pub fn pong(&mut self, nonce: u32, seconds: f64) {
        let Some(at) = self.sent.iter().position(|(sent, _)| *sent == nonce) else { return };
        let (_, sent_at) = self.sent.remove(at).expect("found above");
        let sample = seconds - sent_at;
        self.rtt = Some(self.rtt.map_or(sample, |rtt| rtt + (sample - rtt) * 0.3));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steady_snapshots_give_the_tick_and_the_least_delay() {
        let mut clock = ServerClock::default();
        for n in 0..200u32 {
            let seconds = f64::from(n) * f64::from(SNAPSHOT_EVERY) / f64::from(TICK_RATE);
            clock.observe(1000 + n * SNAPSHOT_EVERY, seconds);
        }
        let seconds = 199.0 * f64::from(SNAPSHOT_EVERY) / f64::from(TICK_RATE);
        assert!((clock.tick_at(seconds) - f64::from(1000 + 199 * SNAPSHOT_EVERY)).abs() < 0.01);
        assert!((clock.interp_delay() - f64::from(SNAPSHOT_EVERY) * 2.0).abs() < 0.01);
    }

    #[test]
    fn a_server_restart_resyncs_the_clock() {
        let mut clock = ServerClock::default();
        clock.observe(5000, 1.0);
        clock.observe(10, 1.1);
        assert!((clock.tick_at(1.1) - 10.0).abs() < 0.01);
    }

    /// Seconds a snapshot interval takes at the nominal tick rate.
    const INTERVAL: f64 = SNAPSHOT_EVERY as f64 / TICK_RATE as f64;

    #[test]
    fn jittery_arrivals_widen_the_delay() {
        let mut clock = ServerClock::default();
        let mut seed: u64 = 1;
        let mut random = || {
            seed = seed * 16807 % 2_147_483_647;
            seed as f64 / 2_147_483_647.0
        };
        for tick in (0..600).step_by(SNAPSHOT_EVERY as usize) {
            clock.observe(tick, f64::from(tick) / f64::from(TICK_RATE) + random() * 0.08);
        }
        assert!(clock.interp_delay() > f64::from(SNAPSHOT_EVERY) * 2.0 + 1.0, "{}", clock.interp_delay());
    }

    #[test]
    fn a_server_ticking_slower_than_nominal_is_followed_not_waited_for() {
        // A loaded server managing 50 of its 60 ticks a second.
        let mut clock = ServerClock::default();
        let interval = f64::from(SNAPSHOT_EVERY) / 50.0;
        for (n, tick) in (0..60 * 40).step_by(SNAPSHOT_EVERY as usize).enumerate() {
            clock.observe(tick, n as f64 * interval);
        }
        assert!(clock.interp_delay() <= f64::from(SNAPSHOT_EVERY) * 2.0 + 5.0, "{}", clock.interp_delay());
    }

    #[test]
    fn the_least_delay_comes_back_after_the_client_stalls() {
        let mut clock = ServerClock::default();
        let mut tick = 0;
        let mut seconds = 0.0;
        while tick < 600 {
            seconds = f64::from(tick) / f64::from(TICK_RATE);
            clock.observe(tick, seconds);
            tick += SNAPSHOT_EVERY;
        }
        // The client hangs for 400 ms, and the snapshots queued meanwhile are all handled at its end.
        seconds += 0.4;
        for _ in 0..12 {
            clock.observe(tick, seconds);
            tick += SNAPSHOT_EVERY;
        }
        for _ in 0..600 {
            seconds += INTERVAL;
            clock.observe(tick, seconds);
            tick += SNAPSHOT_EVERY;
        }
        assert!(clock.interp_delay() < f64::from(SNAPSHOT_EVERY) * 2.0 + 1.0, "{}", clock.interp_delay());
    }

    #[test]
    fn the_round_trip_is_the_pongs_delay() {
        let mut rtt = RttEstimator::default();
        let nonce = rtt.next(2.0);
        rtt.pong(nonce, 2.05);
        assert!((rtt.rtt.unwrap() - 0.05).abs() < 1e-9);
        rtt.pong(nonce, 3.0);
        assert!((rtt.rtt.unwrap() - 0.05).abs() < 1e-9, "a pong is taken once");
    }
}
