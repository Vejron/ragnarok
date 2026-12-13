//! The client's half of delta compression (NETWORKING.md, "Delta snapshots and interest"), for both
//! clients through `entities::Entities`, which hands each scene rebuilt to the entity store that
//! draws it, on `shared::replicated::apply`, which is what the server diffs with.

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
    /// the server, seeing no acknowledgement of it, soon sends a whole one. `None` too for one so late
    /// that it is older than every snapshot held while as many are held as are kept: it would be the
    /// first to go, and nothing is made of it (the TypeScript replica the browser had before handed it
    /// on all the same).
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
    fn a_delta_leaves_its_baseline_as_it_was_and_removes_what_it_lists() {
        let mut replica = Replica::default();
        let first = vec![(1, soldier(100)), (2, soldier(200))];
        let (updates, removed) = diff::<Replicated, Replicated>(&[], &first);
        replica.receive(2, 0, &updates, &removed).unwrap();
        let second = vec![(1, soldier(110)), (2, soldier(200))];
        let (updates, removed) = diff(&first, &second);
        assert_eq!(replica.receive(4, 2, &updates, &removed).unwrap().scene, &second);
        assert_eq!(replica.held[&2], first, "the baseline is kept as it was, for the next snapshot built on it");
        let rebuilt = replica.receive(6, 4, &[], &[2]).unwrap();
        assert_eq!(rebuilt.scene.iter().map(|(id, _)| *id).collect::<Vec<_>>(), vec![1]);
    }

    #[test]
    fn a_reset_forgets_every_baseline() {
        let mut replica = Replica::default();
        replica.receive(2, 0, &[], &[]).unwrap();
        replica.reset();
        assert_eq!(replica.baseline(), 0);
        assert!(replica.receive(4, 2, &[], &[]).is_none());
    }

    #[test]
    fn a_whole_snapshot_older_than_every_one_held_while_they_fill_the_window_is_dropped() {
        let mut replica = Replica::default();
        for tick in 100..100 + BASELINE_WINDOW_CLIENT as u32 {
            replica.receive(tick, 0, &[], &[]).unwrap();
        }
        assert!(replica.receive(50, 0, &[], &[]).is_none(), "2 s late, it would be the first to go");
        assert_eq!(replica.baseline(), 99 + BASELINE_WINDOW_CLIENT as u32);
        assert!(!replica.receive(150, 0, &[], &[]).unwrap().latest, "one late but within the window is rebuilt");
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
