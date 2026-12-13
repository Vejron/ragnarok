//! Whether a session is dead or out of step with the server (NETWORKING.md, "Healing"), for both
//! clients: the browser's through `sim-wasm` (PARITY.md). Times are seconds on the client's own
//! monotonic clock.

use shared::consts::{TICK_DT, WHY_CORRECTED, WHY_SILENT, WHY_SNAPPED, WHY_UNACKED, WHY_UNREBUILT};
use std::collections::VecDeque;

/// No `welcome` this long after the session opened means the server never took us in, seconds.
const WELCOME_WITHIN: f64 = 10.0;
/// Nothing at all from the server for this long (snapshots come 30 times a second, pongs once) means
/// the session is dead, seconds.
const SILENCE: f64 = 5.0;
/// A check this much later than the last means the client was not running (a blocked main thread, a
/// tab put away, a headset taken off): what was queued meanwhile is read before anything is judged, seconds.
const LATE_CHECK: f64 = 2.0;
/// How far back corrections and acknowledgements are judged, seconds.
const WINDOW: f64 = 4.0;
/// Time after the welcome before anything is judged: the catch-up and the first snapshots settle the
/// soldier where the server has them, seconds.
const SETTLE: f64 = 3.0;
/// A correction bigger than this, metres, is not the few centimetres of an ordinary misprediction.
const BIG_CORRECTION: f32 = 0.5;
/// A correction bigger than this, metres, is a snap (`predict::SNAP_DISTANCE`).
const SNAP: f32 = 3.0;
/// Ticks of travel a correction of something moving may be before it is big, and before it is a
/// snap. A late input makes the server repeat the last one (`jitter.rs`), which puts it a tick ahead
/// of the client: at an Ion's 70 m/s that is 1.2 m, and nothing out of step.
const BIG_TICKS: f32 = 2.0;
const SNAP_TICKS: f32 = 6.0;
/// Reconciles in the window before their corrections are judged: about a second and a half of snapshots.
const MIN_CORRECTIONS: usize = 40;
/// The share of the window's reconciles that must be big for the soldier to be out of step.
const BIG_SHARE: f64 = 0.6;
/// Snaps in the window that are not a respawn or a knock but the server and the client disagreeing.
const MOST_SNAPS: usize = 4;
/// An input sent this long ago and still not acknowledged, while snapshots arrive, has not reached
/// the server, seconds.
const ACK_STALL: f64 = 3.0;
/// Snapshots arriving but none of them rebuilt for this long (their baselines are not held) is a
/// replica that cannot catch up, seconds.
const UNREBUILT: f64 = 3.0;
/// A resync waits this long after the last one, seconds.
const RESYNC_GAP: f64 = 30.0;
/// Resyncs within `RESYNC_SPAN` that mean rejoining does not help.
const MOST_RESYNCS: usize = 3;
const RESYNC_SPAN: f64 = 180.0;
/// Unacknowledged inputs remembered at most: ten seconds of ticks.
const MOST_UNACKED: usize = 600;

/// Something wrong with the session that rejoining fixes, with why for the server's log (`WHY_*`,
/// `Bye::why`). Corrections alone never give up: starting over predicts no better.
#[derive(Clone, Debug, PartialEq)]
pub enum Trouble {
    /// The server has stopped talking: close the session and connect again.
    Silent(String),
    /// The soldier or their vehicle is corrected all the time: start the prediction afresh from the
    /// next snapshot, with nothing kept of what it had made, and keep the session.
    Reseed(String, u8),
    /// It talks, but the client and the server no longer agree (the corrections go on after a
    /// reseed, inputs go unacknowledged, snapshots cannot be rebuilt): rejoin afresh.
    Resync(String, u8),
    /// Rejoining has not helped the replica: stop, or in the browser reload the page.
    GiveUp(String, u8),
}

impl Trouble {
    /// What is wrong, in words.
    pub fn reason(&self) -> &str {
        match self {
            Self::Silent(reason) | Self::Reseed(reason, _) | Self::Resync(reason, _) | Self::GiveUp(reason, _) => reason,
        }
    }

    /// Why, `WHY_*`, for the server's log.
    pub fn why(&self) -> u8 {
        match self {
            Self::Silent(_) => WHY_SILENT,
            Self::Reseed(_, why) | Self::Resync(_, why) | Self::GiveUp(_, why) => *why,
        }
    }
}

/// The size past which a correction of something moving at `speed`, m/s, is big, and past which it is
/// a snap, metres: the fixed sizes, or a few ticks of its travel when that is more.
pub fn correction_limits(speed: f32) -> (f32, f32) {
    (BIG_CORRECTION.max(speed * BIG_TICKS * TICK_DT), SNAP.max(speed * SNAP_TICKS * TICK_DT))
}

/// The client's and the server's predictions disagree, which reseeding or rejoining may fix but
/// starting over will not.
fn corrective(why: u8) -> bool {
    why == WHY_CORRECTED || why == WHY_SNAPPED
}

/// A correction made: when, by how far, metres, and whether it was big and a snap for how fast it went.
#[derive(Clone, Copy)]
struct Correction {
    at: f64,
    metres: f32,
    big: bool,
    snap: bool,
}

/// What the window's corrections came to, for a log when the session is in trouble.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Summary {
    pub corrections: usize,
    pub big: usize,
    pub snaps: usize,
    /// The largest, metres.
    pub largest: f32,
}

/// Watches a session for being dead or out of step with the server. The client tells it what
/// happens and asks `check` about once a second.
pub struct ConnectionHealth {
    connected_at: Option<f64>,
    welcomed_at: Option<f64>,
    last_heard: f64,
    last_check: Option<f64>,
    last_snapshot: f64,
    last_rebuilt: f64,
    corrections: VecDeque<Correction>,
    /// When this session's prediction was last reseeded. Corrections before it are not judged.
    reseeded_at: Option<f64>,
    unacked: VecDeque<(u32, f64)>,
    /// When the client last rejoined to resync, kept across sessions.
    resyncs: Vec<f64>,
    /// Set after giving up: no more resyncs.
    gave_up: bool,
    /// What the last check made of it, for the HUD: `offline`, `joining`, `ok`, or what is wrong.
    pub state: &'static str,
}

impl Default for ConnectionHealth {
    fn default() -> Self {
        Self {
            connected_at: None,
            welcomed_at: None,
            last_heard: 0.0,
            last_check: None,
            last_snapshot: 0.0,
            last_rebuilt: 0.0,
            corrections: VecDeque::new(),
            reseeded_at: None,
            unacked: VecDeque::new(),
            resyncs: Vec::new(),
            gave_up: false,
            state: "offline",
        }
    }
}

impl ConnectionHealth {
    /// The session opened.
    pub fn connected(&mut self, now: f64) {
        self.forget();
        self.connected_at = Some(now);
        self.last_heard = now;
        self.state = "joining";
    }

    /// The session closed.
    pub fn disconnected(&mut self) {
        self.forget();
        self.state = "offline";
    }

    pub fn welcomed(&mut self, now: f64) {
        self.welcomed_at = Some(now);
        self.last_rebuilt = now;
        self.state = "ok";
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
        let (big, snap) = correction_limits(speed);
        self.corrections.push_back(Correction { at: now, metres, big: metres > big, snap: metres > snap });
        while self.corrections.front().is_some_and(|correction| correction.at < now - WINDOW) {
            self.corrections.pop_front();
        }
    }

    /// What, if anything, should be done about the session now.
    pub fn check(&mut self, now: f64) -> Option<Trouble> {
        let late = self.last_check.is_some_and(|last| now - last > LATE_CHECK);
        self.last_check = Some(now);
        let connected_at = self.connected_at?;
        if late {
            // The client was not running: give what came meanwhile its chance to be read.
            self.last_heard = self.last_heard.max(now - SILENCE / 2.0);
            return None;
        }
        let Some(welcomed_at) = self.welcomed_at else {
            if now - connected_at <= WELCOME_WITHIN {
                return None;
            }
            self.state = "no welcome";
            return Some(Trouble::Silent("the server never welcomed us".into()));
        };
        if now - self.last_heard > SILENCE {
            self.state = "silent";
            return Some(Trouble::Silent(format!("nothing from the server for {:.0} s", now - self.last_heard)));
        }
        let found = if now - welcomed_at < SETTLE { None } else { self.out_of_step(now) };
        let Some((reason, why)) = found else {
            self.state = "ok";
            return None;
        };
        self.state = reason;
        // The prediction is started afresh first, which keeps the session; the corrections are
        // judged again only on a full window after it.
        if corrective(why) && self.reseeded_at.is_none() {
            self.reseeded_at = Some(now);
            return Some(Trouble::Reseed(reason.into(), why));
        }
        if self.gave_up {
            return None;
        }
        self.resyncs.retain(|at| *at > now - RESYNC_SPAN);
        if self.resyncs.last().is_some_and(|last| now - last < RESYNC_GAP) {
            return None;
        }
        if self.resyncs.len() >= MOST_RESYNCS {
            // Rejoining does not keep the prediction in step, and starting over would predict no
            // better: play on with the corrections, and rejoin again once the old rejoins are out
            // of the span.
            if corrective(why) {
                return None;
            }
            self.gave_up = true;
            return Some(Trouble::GiveUp(reason.into(), why));
        }
        self.resyncs.push(now);
        Some(Trouble::Resync(reason.into(), why))
    }

    /// What the window's corrections came to.
    pub fn summary(&self, now: f64) -> Summary {
        self.judged(now).fold(Summary::default(), |sum, correction| Summary {
            corrections: sum.corrections + 1,
            big: sum.big + usize::from(correction.big),
            snaps: sum.snaps + usize::from(correction.snap),
            largest: sum.largest.max(correction.metres),
        })
    }

    /// The corrections judged now: the window's, and none from before the prediction was reseeded.
    fn judged(&self, now: f64) -> impl Iterator<Item = &Correction> {
        let from = self.reseeded_at.map_or(now - WINDOW, |reseeded| reseeded.max(now - WINDOW));
        self.corrections.iter().filter(move |correction| correction.at >= from)
    }

    /// Why the client and the server no longer agree, if they do not.
    fn out_of_step(&self, now: f64) -> Option<(&'static str, u8)> {
        // After a reseed the corrections are judged only on a full window of new ones.
        let settled = self.reseeded_at.is_none_or(|reseeded| now - reseeded >= WINDOW);
        let recent = if settled { self.summary(now) } else { Summary::default() };
        if recent.corrections >= MIN_CORRECTIONS && recent.big as f64 >= recent.corrections as f64 * BIG_SHARE {
            return Some(("corrected all the time", WHY_CORRECTED));
        }
        if recent.snaps >= MOST_SNAPS {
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
        self.reseeded_at = None;
        self.unacked.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A session joined at 0 s and played normally up to `until`, seconds, each reconcile putting
    /// right `metres` at `speed`, m/s, as `client/src/__tests__/health.spec.ts` plays it.
    fn playing(until: f64, metres: f32, speed: f32) -> ConnectionHealth {
        let mut health = ConnectionHealth::default();
        health.connected(0.0);
        health.welcomed(0.1);
        let mut seq = 0;
        let mut t = 0.1;
        while t <= until {
            seq += 1;
            health.sent(seq, t);
            health.heard(t);
            if ((t * 30.0).round() as u32).is_multiple_of(2) {
                health.snapshot(t, true, seq.saturating_sub(6));
                health.corrected(metres, t, speed);
            }
            t += 1.0 / 60.0;
        }
        health
    }

    /// Checks once a second from `from` to `to`, seconds: the first trouble found and when.
    fn first_trouble(health: &mut ConnectionHealth, from: f64, to: f64) -> Option<(f64, Trouble)> {
        let mut t = from;
        while t <= to {
            if let Some(trouble) = health.check(t) {
                return Some((t, trouble));
            }
            t += 1.0;
        }
        None
    }

    #[test]
    fn a_soldier_corrected_all_the_time_is_reseeded_first_and_resynced_only_if_that_does_not_help() {
        let mut health = playing(15.0, 1.2, 0.0);
        let (at, first) = first_trouble(&mut health, 1.0, 15.0).expect("out of step");
        assert_eq!(first, Trouble::Reseed("corrected all the time".into(), WHY_CORRECTED));
        let (again, second) = first_trouble(&mut health, at + 1.0, 15.0).expect("still out of step");
        assert_eq!(second, Trouble::Resync("corrected all the time".into(), WHY_CORRECTED));
        assert!(again - at >= WINDOW, "judged again only on a full window after the reseed");
    }

    #[test]
    fn a_fighter_put_right_by_a_tick_of_its_travel_is_in_step_and_by_far_more_is_not() {
        let mut steady = playing(20.0, 1.2, 70.0);
        assert_eq!(first_trouble(&mut steady, 1.0, 20.0), None);
        assert_eq!(steady.state, "ok");
        let mut off = playing(10.0, 4.0, 70.0);
        assert!(matches!(first_trouble(&mut off, 1.0, 10.0), Some((_, Trouble::Reseed(..)))));
    }

    #[test]
    fn corrections_alone_rejoin_now_and_then_but_never_give_up() {
        let mut health = ConnectionHealth::default();
        let mut resyncs = Vec::new();
        for session in 0..40 {
            let start = f64::from(session) * 10.0;
            health.connected(start);
            health.welcomed(start);
            let mut t = start;
            while t < start + 10.0 {
                health.heard(t);
                health.snapshot(t, true, 0);
                health.corrected(1.5, t, 0.0);
                t += 1.0 / 30.0;
            }
            for second in 1..=9 {
                let now = start + f64::from(second);
                match health.check(now) {
                    Some(Trouble::GiveUp(..)) => panic!("gave up at {now}"),
                    Some(Trouble::Resync(..)) => resyncs.push(now),
                    _ => {}
                }
            }
            health.disconnected();
        }
        assert!(resyncs.len() > MOST_RESYNCS, "{resyncs:?}");
        assert!(resyncs.windows(MOST_RESYNCS + 1).all(|four| four[MOST_RESYNCS] - four[0] >= RESYNC_SPAN), "{resyncs:?}");
    }

    #[test]
    fn snapshots_never_rebuilt_are_resynced_three_times_spaced_out_and_then_given_up() {
        let mut health = ConnectionHealth::default();
        let mut kinds = Vec::new();
        for session in 0..20 {
            let start = f64::from(session) * 10.0;
            health.connected(start);
            health.welcomed(start);
            let mut t = start;
            while t < start + 10.0 {
                health.heard(t);
                health.snapshot(t, false, 0);
                t += 1.0 / 30.0;
            }
            if let Some((_, trouble)) = first_trouble(&mut health, start + 1.0, start + 9.0) {
                let kind = match trouble {
                    Trouble::Silent(_) => "silent",
                    Trouble::Reseed(..) => "reseed",
                    Trouble::Resync(..) => "resync",
                    Trouble::GiveUp(..) => "give up",
                };
                kinds.push(format!("{kind} at {}", session * 10));
            }
            health.disconnected();
        }
        assert_eq!(kinds, ["resync at 0", "resync at 30", "resync at 60", "give up at 90"]);
    }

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
