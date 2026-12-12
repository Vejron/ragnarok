//! What a run found, added up over its players, and whether the server held.

use crate::player::Tally;
use crate::server::ServerLog;
use serde::Serialize;
use shared::consts::{SNAPSHOT_EVERY, TICK_RATE};
use std::fmt;

/// The slowest the server may tick, ticks a second, over any player's session.
pub const MIN_TICK_RATE: f64 = TICK_RATE as f64 - 1.0;
/// The longest 99 in 100 snapshots may come after the one before, milliseconds: three of them missed.
pub const MAX_P99_GAP_MS: f32 = 100.0;
/// What a tick of the server may take, milliseconds, which 99 in 100 must keep within.
pub const TICK_BUDGET_MS: f32 = 1000.0 / TICK_RATE as f32;

/// The middle, the 99th in 100 and the greatest of some measurements.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Spread {
    pub p50: f32,
    pub p99: f32,
    pub max: f32,
}

impl Spread {
    /// Of `values`, which it sorts. All nought of none.
    pub fn of(values: &mut [f32]) -> Self {
        if values.is_empty() {
            return Self::default();
        }
        values.sort_by(f32::total_cmp);
        let at = |share: usize| values[(values.len() * share).div_ceil(100).saturating_sub(1)];
        Self { p50: at(50), p99: at(99), max: values[values.len() - 1] }
    }
}

impl fmt::Display for Spread {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.1} / {:.1} / {:.1}", self.p50, self.p99, self.max)
    }
}

/// A run's findings.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Report {
    /// Players the run had, how long it played for once all were asked in, seconds, and the seed
    /// of their chance.
    pub players: usize,
    pub seconds: f64,
    pub seed: u64,
    /// Players that got into the game at all, and those in it at the end.
    pub joined: usize,
    pub playing: usize,
    /// Welcomes beyond each player's first: sessions that had to be made again.
    pub rejoins: u32,
    /// Why sessions ended before their players left, each reason with how many times.
    pub drops: Vec<(String, u32)>,
    /// Tries at a session that did not open.
    pub refused: u32,
    /// The server's ticks a second as the players' snapshots count them: the slowest and the middle
    /// of the sessions that lasted. Nought when none lasted long enough to say.
    pub tick_rate_min: f64,
    pub tick_rate: f64,
    /// Snapshots a second each player got, the middle of them; `TICK_RATE / SNAPSHOT_EVERY` are sent.
    pub snapshots_per_second: f64,
    /// Snapshots that could not be rebuilt, of all that came.
    pub unrebuilt: u64,
    pub snapshots: u64,
    /// The time from one snapshot to the next, milliseconds, over every player.
    pub gap_ms: Spread,
    /// A ping's trip there and back, milliseconds.
    pub rtt_ms: Spread,
    /// What a player sent and got a second, bytes, the mean of them.
    pub up_bytes_per_second: f64,
    pub down_bytes_per_second: f64,
    /// What the players did: rounds fired that fly, strikes and blasts of theirs, kills and deaths.
    pub rounds: u64,
    pub strikes: u64,
    pub kills: u32,
    pub deaths: u32,
    /// Players that fired anything, that drove, and that rode in another seat.
    pub shooters: usize,
    pub drivers: usize,
    pub riders: usize,
    /// How far they drove and walked in all, metres.
    pub drove_m: f64,
    pub walked_m: f64,
    /// What happened to the world meanwhile: buildings carved, craters dug, things brought down.
    pub carved: u64,
    pub craters: u64,
    pub destroyed: u64,
    /// What the last player to join was told had already happened to the world, the same three:
    /// all nought in a world as it starts.
    pub caught_up: [u64; 3],
    /// The lowest tick any player's current session began at: small in a world just made.
    pub first_tick: u32,
    /// What the server's own log said, for a server the run started itself.
    pub server: Option<ServerLog>,
}

impl Report {
    /// Adds up what each of the players saw over a run of `seconds`.
    pub fn of(tallies: &[Tally], seconds: f64, seed: u64, server: Option<ServerLog>) -> Self {
        let mut gaps: Vec<f32> = tallies.iter().flat_map(|tally| tally.gaps_ms.iter().copied()).collect();
        let mut rtts: Vec<f32> = tallies.iter().flat_map(|tally| tally.rtts_ms.iter().copied()).collect();
        let mut rates: Vec<f64> = tallies.iter().flat_map(|tally| tally.tick_rates.iter().copied()).collect();
        rates.sort_by(f64::total_cmp);
        // The first snapshot of a session starts its clock, so it is not one of those the clock counts.
        let mut per_second: Vec<f64> = tallies.iter().filter(|tally| tally.listened > 0.0).map(|tally| tally.snapshots.saturating_sub(u64::from(tally.joins)) as f64 / tally.listened).collect();
        per_second.sort_by(f64::total_cmp);
        let middle = |sorted: &[f64]| sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
        let mut drops: Vec<(String, u32)> = Vec::new();
        for reason in tallies.iter().flat_map(|tally| &tally.drops) {
            match drops.iter_mut().find(|(known, _)| known == reason) {
                Some((_, count)) => *count += 1,
                None => drops.push((reason.clone(), 1)),
            }
        }
        let count = tallies.len().max(1) as f64;
        let sum = |of: fn(&Tally) -> u64| tallies.iter().map(of).sum::<u64>();
        let most = |of: fn(&Tally) -> u64| tallies.iter().map(of).max().unwrap_or(0);
        Self {
            players: tallies.len(),
            seconds,
            seed,
            joined: tallies.iter().filter(|tally| tally.joins > 0).count(),
            playing: tallies.iter().filter(|tally| tally.playing).count(),
            rejoins: tallies.iter().map(|tally| tally.joins.saturating_sub(1)).sum(),
            drops,
            refused: tallies.iter().map(|tally| tally.refused).sum(),
            tick_rate_min: rates.first().copied().unwrap_or(0.0),
            tick_rate: middle(&rates),
            snapshots_per_second: middle(&per_second),
            unrebuilt: sum(|tally| tally.unrebuilt),
            snapshots: sum(|tally| tally.snapshots),
            gap_ms: Spread::of(&mut gaps),
            rtt_ms: Spread::of(&mut rtts),
            up_bytes_per_second: sum(|tally| tally.bytes_up) as f64 / count / seconds.max(1.0),
            down_bytes_per_second: sum(|tally| tally.bytes_down) as f64 / count / seconds.max(1.0),
            rounds: sum(|tally| tally.rounds),
            strikes: sum(|tally| tally.strikes),
            kills: tallies.iter().map(|tally| tally.kills).sum(),
            deaths: tallies.iter().map(|tally| tally.deaths).sum(),
            shooters: tallies.iter().filter(|tally| tally.rounds + tally.strikes > 0).count(),
            drivers: tallies.iter().filter(|tally| tally.drove_m > 1.0).count(),
            riders: tallies.iter().filter(|tally| tally.rode_ticks > 0).count(),
            drove_m: tallies.iter().map(|tally| tally.drove_m).sum(),
            walked_m: tallies.iter().map(|tally| tally.walked_m).sum(),
            // Everyone is told of each, so the one who saw most saw them all.
            carved: most(|tally| tally.carved),
            craters: most(|tally| tally.craters),
            destroyed: most(|tally| tally.destroyed),
            caught_up: tallies.iter().filter(|tally| tally.playing).max_by_key(|tally| tally.first_tick).map_or([0; 3], |tally| tally.caught_up),
            first_tick: tallies.iter().filter(|tally| tally.playing).map(|tally| tally.first_tick).min().unwrap_or(0),
            server,
        }
    }

    /// What was wrong with how the server held, one line each: none means it held.
    pub fn failures(&self) -> Vec<String> {
        let mut failures = Vec::new();
        if self.joined < self.players {
            failures.push(format!("{} of {} players never got in", self.players - self.joined, self.players));
        }
        if self.playing < self.players {
            failures.push(format!("{} of {} players were not in the game at the end", self.players - self.playing, self.players));
        }
        for (reason, count) in &self.drops {
            failures.push(format!("{count} sessions ended early: {reason}"));
        }
        if self.tick_rate_min > 0.0 && self.tick_rate_min < MIN_TICK_RATE {
            failures.push(format!("the server ticked at {:.1} a second for a player, under {MIN_TICK_RATE}", self.tick_rate_min));
        }
        if self.gap_ms.p99 > MAX_P99_GAP_MS {
            failures.push(format!("99 in 100 snapshots came within {:.0} ms of the last, over {MAX_P99_GAP_MS} ms", self.gap_ms.p99));
        }
        if let Some(server) = &self.server {
            if server.tick_p99_ms > TICK_BUDGET_MS {
                failures.push(format!("the server's ticks took up to {:.1} ms for 99 in 100, over the {TICK_BUDGET_MS:.1} ms a tick has", server.tick_p99_ms));
            }
            if server.outbox_drops > 0 {
                failures.push(format!("the server dropped {} players whose outbox was full", server.outbox_drops));
            }
        }
        failures
    }

    /// Whether the server held.
    pub fn held(&self) -> bool {
        self.failures().is_empty()
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{} players for {:.0} s (seed {})", self.players, self.seconds, self.seed)?;
        writeln!(f, "  joined {}, playing at the end {}, rejoins {}, sessions refused {}", self.joined, self.playing, self.rejoins, self.refused)?;
        for (reason, count) in &self.drops {
            writeln!(f, "  {count} sessions ended early: {reason}")?;
        }
        writeln!(f, "the server, from outside")?;
        writeln!(f, "  ticks a second          {:.2} (slowest for a player {:.2}; {TICK_RATE} when it keeps up)", self.tick_rate, self.tick_rate_min)?;
        writeln!(f, "  snapshots a second      {:.1} a player (of {}), {} of {} not rebuilt", self.snapshots_per_second, TICK_RATE / SNAPSHOT_EVERY, self.unrebuilt, self.snapshots)?;
        writeln!(f, "  between snapshots, ms   {} (middle / 99 in 100 / longest)", self.gap_ms)?;
        writeln!(f, "  ping there and back, ms {} (up to a tick of it the player's own, which looks sixty times a second)", self.rtt_ms)?;
        writeln!(f, "  a player's line         {:.1} kB/s up, {:.1} kB/s down", self.up_bytes_per_second / 1000.0, self.down_bytes_per_second / 1000.0)?;
        writeln!(f, "what the players did")?;
        writeln!(f, "  {} of them fired: {} rounds in flight, {} strikes and blasts, {} kills, {} deaths", self.shooters, self.rounds, self.strikes, self.kills, self.deaths)?;
        writeln!(f, "  {} drove {:.0} m in all, {} rode; {:.0} m walked", self.drivers, self.drove_m, self.riders, self.walked_m)?;
        writeln!(f, "  the world: {} buildings carved, {} craters, {} things brought down", self.carved, self.craters, self.destroyed)?;
        if let Some(server) = &self.server {
            writeln!(f, "the server, by its own log")?;
            writeln!(f, "  a tick, ms              mean {:.2}, 99 in 100 within {:.2}, longest {:.2} (a tick has {TICK_BUDGET_MS:.1}); {} ran over, in {} reports", server.tick_mean_ms, server.tick_p99_ms, server.tick_worst_ms, server.ticks_over, server.reports)?;
            writeln!(f, "  inputs shed {}, frames dropped {}, underruns {}, snapshots skipped {}, players dropped for a full outbox {}", server.inputs_shed, server.frames_dropped, server.underruns, server.snapshots_skipped, server.outbox_drops)?;
        }
        let failures = self.failures();
        if failures.is_empty() {
            write!(f, "HELD")
        } else {
            writeln!(f, "DID NOT HOLD")?;
            write!(f, "{}", failures.iter().map(|failure| format!("  {failure}")).collect::<Vec<_>>().join("\n"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steady() -> Tally {
        Tally { joins: 1, playing: true, snapshots: 301, listened: 10.0, gaps_ms: vec![33.3; 299], rtts_ms: vec![2.0; 10], tick_rates: vec![60.0], rounds: 12, drove_m: 40.0, ..Tally::default() }
    }

    #[test]
    fn a_spread_is_the_middle_the_99th_in_100_and_the_greatest() {
        let mut values: Vec<f32> = (1..=200).rev().map(|value| value as f32).collect();
        assert_eq!(Spread::of(&mut values), Spread { p50: 100.0, p99: 198.0, max: 200.0 });
        assert_eq!(Spread::of(&mut []), Spread::default());
    }

    #[test]
    fn players_that_all_stayed_at_a_steady_tick_mean_the_server_held() {
        let report = Report::of(&[steady(), steady()], 10.0, 1, None);
        assert!(report.held(), "{:?}", report.failures());
        assert_eq!((report.joined, report.playing, report.shooters, report.drivers), (2, 2, 2, 2));
        assert_eq!(report.snapshots_per_second, 30.0);
    }

    #[test]
    fn a_player_dropped_a_slow_tick_late_snapshots_and_a_long_server_tick_each_fail_the_run() {
        let dropped = Tally { drops: vec!["idle".into()], joins: 2, ..steady() };
        let report = Report::of(&[steady(), dropped], 10.0, 1, None);
        assert_eq!((report.rejoins, report.failures()), (1, vec!["1 sessions ended early: idle".to_owned()]));

        let never = Tally::default();
        assert_eq!(Report::of(&[steady(), never], 10.0, 1, None).failures().len(), 2, "never in, and not in at the end");

        let slow = Tally { tick_rates: vec![52.0], ..steady() };
        assert!(Report::of(&[slow], 10.0, 1, None).failures()[0].contains("52.0 a second"));

        let late = Tally { gaps_ms: vec![150.0; 299], ..steady() };
        assert!(Report::of(&[late], 10.0, 1, None).failures()[0].contains("150 ms"));

        let server = ServerLog { tick_p99_ms: 21.0, reports: 1, ..ServerLog::default() };
        assert!(Report::of(&[steady()], 10.0, 1, Some(server)).failures()[0].contains("21.0 ms"));
    }

    #[test]
    fn what_happened_to_the_world_is_counted_once_though_every_player_saw_it() {
        let saw = Tally { craters: 5, carved: 2, ..steady() };
        let report = Report::of(&[saw.clone(), saw], 10.0, 1, None);
        assert_eq!((report.craters, report.carved), (5, 2));
    }
}
