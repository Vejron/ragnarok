//! The game's day and night, which every client draws and the server's bots see by: one clock, the
//! server's tick, so everyone is at the same time of day.

use crate::consts::{DAY_SECONDS, DAY_START_PHASE, TICK_RATE};

/// How a world's days go, which the server's `Welcome` says. In whole numbers, so that every side
/// works out the very same time of day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Day {
    /// Where in the day tick 0 falls, thousandths of a day from midnight (500 is noon).
    pub start: u16,
    /// How long a whole day and night last, seconds.
    pub seconds: u16,
}

impl Day {
    /// The day of a world that says nothing else: an hour long, from the morning.
    pub const USUAL: Day = Day { start: (DAY_START_PHASE * 1000.0) as u16, seconds: DAY_SECONDS as u16 };

    /// The day in which it goes from `from` to `to`, 0 to 1 from midnight, in `seconds`.
    pub fn between([from, to]: [f32; 2], seconds: f32) -> Day {
        Day { start: (from * 1000.0).round() as u16, seconds: (seconds / (to - from)).round() as u16 }
    }

    /// Where in the day the server's `tick` falls, 0 to 1 from midnight (0.5 is noon). A tick may be a
    /// fraction, as a client draws between ticks. The browser's `dayPhase`.
    pub fn phase(self, tick: f64) -> f64 {
        (tick / f64::from(TICK_RATE) / f64::from(self.seconds) + f64::from(self.start) / 1000.0).rem_euclid(1.0)
    }
}

impl Default for Day {
    fn default() -> Self {
        Self::USUAL
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_day_starts_at_its_start_phase_and_comes_round_again_after_a_day() {
        let phase = |tick| Day::USUAL.phase(tick);
        let day = f64::from(DAY_SECONDS) * f64::from(TICK_RATE);
        assert!((phase(0.0) - f64::from(DAY_START_PHASE)).abs() < 1e-6);
        assert!((phase(day) - phase(0.0)).abs() < 1e-9);
        assert!((phase(day * 0.5) - (phase(0.0) + 0.5).fract()).abs() < 1e-9);
        // A tick before the first is still a time of day.
        assert!((0.0..1.0).contains(&phase(-1.0)));
    }

    #[test]
    fn a_day_that_goes_from_one_hour_to_another_is_there_when_its_time_is_up() {
        let day = Day::between([0.25, 0.78], 40.0 * 60.0);
        assert!((day.phase(0.0) - 0.25).abs() < 1e-9);
        assert!((day.phase(40.0 * 60.0 * f64::from(TICK_RATE)) - 0.78).abs() < 1e-3);
    }
}
