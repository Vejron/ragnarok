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
}

/// What `WINDOW` ticks took, milliseconds: their mean, the time 99 in 100 of them kept within, the
/// longest, and how many ran past the budget of a tick, each of which made the next one late.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Report {
    pub mean_ms: f32,
    pub p99_ms: f32,
    pub worst_ms: f32,
    pub over: usize,
}

impl TickLoad {
    /// Notes that a tick took `time`, and gives the report it completes, one in every `WINDOW`.
    pub fn took(&mut self, time: Duration) -> Option<Report> {
        self.took.push(time.as_secs_f32() * 1000.0);
        (self.took.len() >= WINDOW).then(|| summed(&mut std::mem::take(&mut self.took)))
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
    }
}

impl Report {
    /// Says it in the log, as a warning when a tick ran over: `players` are connected.
    pub fn log(&self, players: usize) {
        let Report { mean_ms, p99_ms, worst_ms, over } = *self;
        let (mean_ms, p99_ms, worst_ms) = (round(mean_ms), round(p99_ms), round(worst_ms));
        if over > 0 {
            tracing::warn!(players, mean_ms, p99_ms, worst_ms, over, "tick load");
        } else {
            tracing::info!(players, mean_ms, p99_ms, worst_ms, over, "tick load");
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
        assert_eq!(report, Report { mean_ms: 50.5, p99_ms: 99.0, worst_ms: 100.0, over: 84 });
        assert_eq!(summed(&mut [3.0]), Report { mean_ms: 3.0, p99_ms: 3.0, worst_ms: 3.0, over: 0 });
    }

    #[test]
    fn a_tick_load_report_comes_once_every_ten_seconds_of_ticks() {
        let mut load = TickLoad::default();
        let reports = (0..2 * WINDOW).filter_map(|_| load.took(Duration::from_millis(2))).count();
        assert_eq!(reports, 2);
    }
}
