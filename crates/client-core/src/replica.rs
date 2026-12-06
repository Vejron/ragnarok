//! The client's half of delta compression (NETWORKING.md, "Delta snapshots and interest"). Mirrors
//! `client/src/net/replica.ts`, on `shared::replicated::apply`, which is what the server diffs with.

use shared::consts::BASELINE_WINDOW_CLIENT;
use shared::replicated::{Scene, Update, apply};
use std::collections::BTreeMap;

/// The scenes rebuilt so far, by server tick, so each new snapshot can be applied to the one it names.
#[derive(Default)]
pub struct Replica {
    held: BTreeMap<u32, Scene>,
    newest: u32,
}

/// A snapshot rebuilt: its whole scene, and whether it is the newest so far (datagrams can arrive out of order).
pub struct Rebuilt<'a> {
    pub scene: &'a Scene,
    pub latest: bool,
}

impl Replica {
    /// The tick of the newest snapshot rebuilt, to acknowledge with every input: 0 until there is one.
    pub fn baseline(&self) -> u32 {
        self.newest
    }

    /// Rebuilds the scene of snapshot `tick` from `updates` and `removed` on top of snapshot `baseline`
    /// (0 for none), and keeps it. `None` when the baseline is not held: the snapshot is dropped, and
    /// the server, seeing no acknowledgement of it, soon sends a whole one.
    pub fn receive(&mut self, tick: u32, baseline: u32, updates: &[Update], removed: &[u32]) -> Option<Rebuilt<'_>> {
        let scene = match baseline {
            0 => apply(&[], updates, removed),
            _ => apply(self.held.get(&baseline)?, updates, removed),
        };
        let latest = tick > self.newest;
        if latest {
            self.newest = tick;
        }
        self.held.insert(tick, scene);
        while self.held.len() > BASELINE_WINDOW_CLIENT {
            self.held.pop_first();
        }
        self.held.get(&tick).map(|scene| Rebuilt { scene, latest })
    }

    /// The scene of the newest snapshot rebuilt.
    pub fn newest(&self) -> Option<&Scene> {
        self.held.get(&self.newest)
    }

    /// The two held scenes server tick `tick` falls between, how far from the first to the second it
    /// is, 0 to 1, and how many ticks apart they are: what others are drawn from, a little behind the
    /// newest. Before the oldest held or past the newest it is that one, twice, no ticks apart:
    /// nothing is guessed ahead.
    pub fn around(&self, tick: f64) -> Option<(&Scene, &Scene, f32, u32)> {
        let tick = tick.max(0.0);
        let before = self.held.range(..=tick.floor() as u32).next_back();
        let after = self.held.range(tick.ceil() as u32..).next();
        match (before, after) {
            (Some((&a, from)), Some((&b, to))) if b > a => Some((from, to, ((tick - f64::from(a)) / f64::from(b - a)) as f32, b - a)),
            (Some((_, scene)), _) | (None, Some((_, scene))) => Some((scene, scene, 0.0, 0)),
            (None, None) => None,
        }
    }

    /// Forgets everything, for a new connection: the server's ticks and baselines start over.
    pub fn reset(&mut self) {
        self.held.clear();
        self.newest = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::replicated::{Kind, Place, Replicated, diff};

    fn soldier(x: i32) -> Replicated {
        Replicated { place: Some(Place { x, y: 100, z: -50 }), kind: Some(Kind { kind: shared::consts::KIND_SOLDIER }), ..Default::default() }
    }

    #[test]
    fn a_delta_on_a_held_baseline_rebuilds_what_the_server_has() {
        let mut replica = Replica::default();
        let first = vec![(7, soldier(0)), (9, soldier(500))];
        let (updates, removed) = diff::<Replicated, Replicated>(&[], &first);
        assert_eq!(replica.receive(10, 0, &updates, &removed).unwrap().scene, &first);
        let second = vec![(7, soldier(25))];
        let (updates, removed) = diff(&first, &second);
        let rebuilt = replica.receive(12, 10, &updates, &removed).unwrap();
        assert!(rebuilt.latest);
        assert_eq!(rebuilt.scene, &second);
        assert_eq!(replica.baseline(), 12);
    }

    #[test]
    fn a_snapshot_on_a_baseline_not_held_is_dropped_and_an_old_one_is_not_latest() {
        let mut replica = Replica::default();
        assert!(replica.receive(20, 18, &[], &[]).is_none());
        replica.receive(30, 0, &[], &[]).unwrap();
        assert!(!replica.receive(28, 0, &[], &[]).unwrap().latest);
        assert_eq!(replica.baseline(), 30);
    }

    #[test]
    fn a_tick_between_two_snapshots_is_given_both_and_one_outside_them_the_nearest_twice() {
        let mut replica = Replica::default();
        assert!(replica.around(5.0).is_none());
        for (tick, x) in [(10, 0), (12, 100)] {
            let (updates, removed) = diff::<Replicated, Replicated>(&[], &[(7, soldier(x))]);
            replica.receive(tick, 0, &updates, &removed).unwrap();
        }
        let x = |scene: &Scene| scene[0].1.place.unwrap().x;
        let (from, to, share, _) = replica.around(10.5).unwrap();
        assert_eq!((x(from), x(to)), (0, 100));
        assert!((share - 0.25).abs() < 1e-6);
        let (from, to, share, _) = replica.around(12.0).unwrap();
        assert_eq!((x(from), x(to), share), (100, 100, 0.0));
        let (from, to, share, _) = replica.around(30.0).unwrap();
        assert_eq!((x(from), x(to), share), (100, 100, 0.0));
        let (from, to, share, _) = replica.around(3.0).unwrap();
        assert_eq!((x(from), x(to), share), (0, 0, 0.0));
    }

    #[test]
    fn only_the_newest_baselines_are_kept() {
        let mut replica = Replica::default();
        for tick in 1..=(BASELINE_WINDOW_CLIENT as u32 + 10) {
            replica.receive(tick, 0, &[], &[]).unwrap();
        }
        assert!(replica.receive(100, 1, &[], &[]).is_none(), "the oldest has gone");
        assert!(replica.receive(101, BASELINE_WINDOW_CLIENT as u32, &[], &[]).is_some());
    }
}
