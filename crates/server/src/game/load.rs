//! How long the game's ticks take, said in the log every ten seconds of play (SERVER-PERFORMANCE.md):
//! the one number that tells whether the room keeps up with the players in it.

use shared::consts::TICK_RATE;
use std::time::Duration;

/// Ticks a report covers: ten seconds of them.
const WINDOW: usize = 10 * TICK_RATE as usize;
/// What a tick may take before the next is late, milliseconds.
const BUDGET_MS: f32 = 1000.0 / TICK_RATE as f32;

/// The ticks timed since the last report, milliseconds each.
#[derive(Default)]
pub struct TickLoad {
    took: Vec<f32>,
    /// The longest of them, and the part of it that took most: its name and its own time.
    worst: Option<(f32, &'static str, f32)>,
}

/// What `WINDOW` ticks took, milliseconds: their mean, the time 99 in 100 of them kept within, the
/// longest, and how many ran past the budget of a tick, each of which made the next one late.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Report {
    pub mean_ms: f32,
    pub p99_ms: f32,
    pub worst_ms: f32,
    pub over: usize,
    /// The part of the longest that took most (`Game::parts`), and what that took.
    pub worst_in: &'static str,
    pub worst_in_ms: f32,
}

impl TickLoad {
    /// Notes that a tick took `time`, most of it in `dearest`, and gives the report it completes, one in every
    /// `WINDOW`.
    pub fn took(&mut self, time: Duration, dearest: (&'static str, Duration)) -> Option<Report> {
        let ms = |time: Duration| time.as_secs_f32() * 1000.0;
        self.took.push(ms(time));
        if self.worst.is_none_or(|(worst, ..)| ms(time) > worst) {
            self.worst = Some((ms(time), dearest.0, ms(dearest.1)));
        }
        if self.took.len() < WINDOW {
            return None;
        }
        let TickLoad { mut took, worst } = std::mem::take(self);
        let (_, part, in_ms) = worst?;
        Some(Report { worst_in: part, worst_in_ms: in_ms, ..summed(&mut took) })
    }
}

/// The report of the ticks that took `times`, milliseconds each, which it sorts. At least one.
fn summed(times: &mut [f32]) -> Report {
    times.sort_by(f32::total_cmp);
    let count = times.len();
    Report {
        mean_ms: times.iter().sum::<f32>() / count as f32,
        p99_ms: times[(count * 99).div_ceil(100).saturating_sub(1)],
        worst_ms: times[count - 1],
        over: times.iter().filter(|&&time| time > BUDGET_MS).count(),
        worst_in: "",
        worst_in_ms: 0.0,
    }
}

impl Report {
    /// Says it in the log, as a warning when a tick ran over: `players` are connected.
    pub fn log(&self, players: usize) {
        let Report { mean_ms, p99_ms, worst_ms, over, worst_in, worst_in_ms } = *self;
        let [mean_ms, p99_ms, worst_ms, worst_in_ms] = [mean_ms, p99_ms, worst_ms, worst_in_ms].map(round);
        if over > 0 {
            tracing::warn!(players, mean_ms, p99_ms, worst_ms, over, worst_in, worst_in_ms, "tick load");
        } else {
            tracing::info!(players, mean_ms, p99_ms, worst_ms, over, worst_in, worst_in_ms, "tick load");
        }
    }
}

/// `ms` to a hundredth, for the log.
fn round(ms: f32) -> f32 {
    (ms * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tick_load_report_gives_the_mean_the_99th_in_100_the_worst_and_the_ticks_over_budget() {
        // 1 to 100 ms, out of order: 99 in 100 are within 99 ms, and 84 are past 16.7 ms.
        let mut times: Vec<f32> = (1..=100).rev().map(|ms| ms as f32).collect();
        let report = summed(&mut times);
        assert_eq!((report.mean_ms, report.p99_ms, report.worst_ms, report.over), (50.5, 99.0, 100.0, 84));
    }

    #[test]
    fn a_report_names_what_took_most_of_its_worst_tick_and_the_next_starts_afresh() {
        let mut load = TickLoad::default();
        let ms = Duration::from_millis;
        for slow in ["Combat", "Vehicles"] {
            for tick in 1..WINDOW {
                assert_eq!(load.took(ms(2), ("Movement", ms(1))), None, "{tick}");
            }
            let report = load.took(ms(40), (slow, ms(30))).expect("a full window");
            assert_eq!((report.worst_in, report.worst_in_ms, report.over), (slow, 30.0, 1));
        }
    }
}
