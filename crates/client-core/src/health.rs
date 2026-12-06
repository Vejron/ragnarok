//! Whether a session is dead or out of step with the server (NETWORKING.md, "Healing"). Mirrors
//! `client/src/net/health.ts`. Times are seconds on the client's own monotonic clock.

use shared::consts::{TICK_DT, WHY_CORRECTED, WHY_SNAPPED, WHY_UNACKED, WHY_UNREBUILT};
use std::collections::VecDeque;

/// No `welcome` this long after the session opened means the server never took us in, seconds.
const WELCOME_WITHIN: f64 = 10.0;
/// Nothing at all from the server for this long means the session is dead, seconds.
const SILENCE: f64 = 5.0;
/// A check this much later than the last means the client was not running: what was queued is read first, seconds.
const LATE_CHECK: f64 = 2.0;
/// How far back corrections are judged, seconds.
const WINDOW: f64 = 4.0;
/// Time after the welcome before anything is judged, seconds.
const SETTLE: f64 = 3.0;
/// A correction bigger than this, metres, is not an ordinary misprediction.
const BIG_CORRECTION: f32 = 0.5;
/// A correction bigger than this, metres, is a snap (`predict::SNAP_DISTANCE`).
const SNAP: f32 = 3.0;
/// For something moving, a correction is big past this many ticks of its travel, and a snap past
/// this many, when that is more than the fixed sizes: a fast vehicle is put right by a metre or
/// more whenever the server repeats a late input.
const BIG_TICKS: f32 = 2.0;
const SNAP_TICKS: f32 = 6.0;
/// Corrections in the window before they are judged.
const MIN_CORRECTIONS: usize = 40;
/// The share of the window's corrections that must be big for the soldier to be out of step.
const BIG_SHARE: f64 = 0.6;
/// Snaps in the window that are the server and the client disagreeing, not a respawn.
const MOST_SNAPS: usize = 4;
/// An input sent this long ago and not acknowledged, while snapshots arrive, has not reached the server, seconds.
const ACK_STALL: f64 = 3.0;
/// Snapshots arriving but none rebuilt for this long is a replica that cannot catch up, seconds.
const UNREBUILT: f64 = 3.0;
/// A resync waits this long after the last one, seconds.
const RESYNC_GAP: f64 = 30.0;
/// Resyncs within `RESYNC_SPAN` that mean rejoining does not help.
const MOST_RESYNCS: usize = 3;
const RESYNC_SPAN: f64 = 180.0;
/// Unacknowledged inputs remembered at most: ten seconds of ticks.
const MOST_UNACKED: usize = 600;

/// What to do about a session.
#[derive(Clone, Debug, PartialEq)]
pub enum Trouble {
    /// The server has stopped talking: close the session and connect again.
    Silent(String),
    /// It talks, but the client and the server no longer agree: rejoin afresh. With what was found
    /// wrong, `WHY_*`, for the server's log.
    Resync(String, u8),
    /// Rejoining has not helped: stop.
    GiveUp(String),
}

#[derive(Default)]
pub struct ConnectionHealth {
    connected_at: Option<f64>,
    welcomed_at: Option<f64>,
    last_heard: f64,
    last_check: Option<f64>,
    last_snapshot: f64,
    last_rebuilt: f64,
    /// Each correction in the window: when, and whether it was big and whether it was a snap.
    corrections: VecDeque<(f64, bool, bool)>,
    unacked: VecDeque<(u32, f64)>,
    /// When the client last rejoined to resync, kept across sessions.
    resyncs: Vec<f64>,
    gave_up: bool,
}

impl ConnectionHealth {
    pub fn connected(&mut self, now: f64) {
        self.forget();
        self.connected_at = Some(now);
        self.last_heard = now;
    }

    pub fn disconnected(&mut self) {
        self.forget();
    }

    pub fn welcomed(&mut self, now: f64) {
        self.welcomed_at = Some(now);
        self.last_rebuilt = now;
    }

    /// Any message from the server.
    pub fn heard(&mut self, now: f64) {
        self.last_heard = now;
    }

    /// Input frame `seq` went out.
    pub fn sent(&mut self, seq: u32, now: f64) {
        self.unacked.push_back((seq, now));
        if self.unacked.len() > MOST_UNACKED {
            self.unacked.pop_front();
        }
    }

    /// A snapshot arrived; `rebuilt` when its baseline was held, acknowledging inputs up to `ack`.
    pub fn snapshot(&mut self, now: f64, rebuilt: bool, ack: u32) {
        self.last_snapshot = now;
        if !rebuilt {
            return;
        }
        self.last_rebuilt = now;
        while self.unacked.front().is_some_and(|(seq, _)| *seq <= ack) {
            self.unacked.pop_front();
        }
    }

    /// The predicted soldier, or the vehicle they drive, was put right by `metres` while going at
    /// `speed`, m/s.
    pub fn corrected(&mut self, metres: f32, now: f64, speed: f32) {
        let (big, snap) = (BIG_CORRECTION.max(speed * BIG_TICKS * TICK_DT), SNAP.max(speed * SNAP_TICKS * TICK_DT));
        self.corrections.push_back((now, metres > big, metres > snap));
        while self.corrections.front().is_some_and(|(at, ..)| *at < now - WINDOW) {
            self.corrections.pop_front();
        }
    }

    /// What, if anything, should be done about the session now. Asked about once a second.
    pub fn check(&mut self, now: f64) -> Option<Trouble> {
        let late = self.last_check.is_some_and(|last| now - last > LATE_CHECK);
        self.last_check = Some(now);
        let connected_at = self.connected_at?;
        if late {
            self.last_heard = self.last_heard.max(now - SILENCE / 2.0);
            return None;
        }
        let Some(welcomed_at) = self.welcomed_at else {
            return (now - connected_at > WELCOME_WITHIN).then(|| Trouble::Silent("the server never welcomed us".into()));
        };
        if now - self.last_heard > SILENCE {
            return Some(Trouble::Silent(format!("nothing from the server for {:.0} s", now - self.last_heard)));
        }
        if now - welcomed_at < SETTLE {
            return None;
        }
        let (reason, why) = self.out_of_step(now)?;
        if self.gave_up {
            return None;
        }
        self.resyncs.retain(|at| *at > now - RESYNC_SPAN);
        if self.resyncs.last().is_some_and(|last| now - last < RESYNC_GAP) {
            return None;
        }
        if self.resyncs.len() >= MOST_RESYNCS {
            self.gave_up = true;
            return Some(Trouble::GiveUp(reason.into()));
        }
        self.resyncs.push(now);
        Some(Trouble::Resync(reason.into(), why))
    }

    fn out_of_step(&self, now: f64) -> Option<(&'static str, u8)> {
        let recent: Vec<(bool, bool)> = self.corrections.iter().filter(|(at, ..)| *at >= now - WINDOW).map(|&(_, big, snap)| (big, snap)).collect();
        let big = recent.iter().filter(|(big, _)| *big).count();
        if recent.len() >= MIN_CORRECTIONS && big as f64 >= recent.len() as f64 * BIG_SHARE {
            return Some(("corrected all the time", WHY_CORRECTED));
        }
        if recent.iter().filter(|(_, snap)| *snap).count() >= MOST_SNAPS {
            return Some(("snapped back again and again", WHY_SNAPPED));
        }
        if self.unacked.front().is_some_and(|(_, at)| *at < now - ACK_STALL) && now - self.last_rebuilt < 1.0 {
            return Some(("inputs not acknowledged", WHY_UNACKED));
        }
        if now - self.last_snapshot < 1.0 && now - self.last_rebuilt > UNREBUILT {
            return Some(("snapshots not rebuilt", WHY_UNREBUILT));
        }
        None
    }

    fn forget(&mut self) {
        self.connected_at = None;
        self.welcomed_at = None;
        self.last_check = None;
        self.corrections.clear();
        self.unacked.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_that_never_welcomes_is_silent() {
        let mut health = ConnectionHealth::default();
        health.connected(0.0);
        for second in 1..=10 {
            assert_eq!(health.check(f64::from(second)), None);
        }
        assert!(matches!(health.check(11.0), Some(Trouble::Silent(_))));
    }

    #[test]
    fn inputs_never_acknowledged_while_snapshots_arrive_call_for_a_resync() {
        let mut health = ConnectionHealth::default();
        health.connected(0.0);
        health.welcomed(0.0);
        // Settling for the first 3 s, then the first input has gone 3 s unacknowledged.
        for n in 0..=240u32 {
            let now = f64::from(n) / 60.0;
            health.sent(n + 1, now);
            health.heard(now);
            health.snapshot(now, true, 0);
            if n % 60 == 0 && n < 240 {
                assert_eq!(health.check(now), None, "at {now}");
            }
        }
        assert_eq!(health.check(4.0), Some(Trouble::Resync("inputs not acknowledged".into(), WHY_UNACKED)));
    }

    #[test]
    fn acknowledged_inputs_keep_it_healthy() {
        let mut health = ConnectionHealth::default();
        health.connected(0.0);
        health.welcomed(0.0);
        for n in 0..600u32 {
            let now = f64::from(n) / 60.0;
            health.sent(n + 1, now);
            health.heard(now);
            health.snapshot(now, true, n.saturating_sub(6));
            health.corrected(0.01, now, 0.0);
            if n % 60 == 0 {
                assert_eq!(health.check(now), None, "at {now}");
            }
        }
    }
}
