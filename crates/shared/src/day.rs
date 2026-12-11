//! The game's day and night, which every client draws and the server's bots see by: one clock, the
//! server's tick, so everyone is at the same time of day.

use crate::consts::{DAY_SECONDS, DAY_START_PHASE, TICK_RATE};

/// Where in the day the server's `tick` falls, 0 to 1 from midnight (0.5 is noon). A tick may be a
/// fraction, as a client draws between ticks. The browser's `dayPhase`.
pub fn phase(tick: f64) -> f64 {
    (tick / f64::from(TICK_RATE) / f64::from(DAY_SECONDS) + f64::from(DAY_START_PHASE)).rem_euclid(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_day_starts_at_its_start_phase_and_comes_round_again_after_a_day() {
        let day = f64::from(DAY_SECONDS) * f64::from(TICK_RATE);
        assert!((phase(0.0) - f64::from(DAY_START_PHASE)).abs() < 1e-9);
        assert!((phase(day) - phase(0.0)).abs() < 1e-9);
        assert!((phase(day * 0.5) - (f64::from(DAY_START_PHASE) + 0.5).fract()).abs() < 1e-9);
        // A tick before the first is still a time of day.
        assert!((0.0..1.0).contains(&phase(-1.0)));
    }
}
