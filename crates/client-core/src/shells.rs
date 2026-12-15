//! Rockets, shells and bombs fired from the vehicle the player drives, drawn leaving its drawn barrel,
//! for both clients. A shot the server flies is drawn where it was a few ticks ago, at the moment
//! everyone else is drawn, but the vehicle one drives is drawn where one's own prediction has it now:
//! moving, the shell would show up a metre or two behind the barrel it left. So a shot first seen near
//! the vehicle one drives is drawn as though carried in that vehicle's frame, from the hull as drawn
//! at the picture's moment to the hull as drawn now, and the offset that makes is closed as it flies,
//! so that it bursts where the server says it did. A shot from anyone else is drawn where it is.
//!
//! The browser reaches it through `sim-wasm`'s `Others` (`carryShell`, `shellGone`), from
//! `client/src/entities/presenters/projectiles.ts`; the Quest in `quest/src/world.rs`.

use shared::quat::{rotate, undone};
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

/// How far a shot from one's own vehicle flies before it is drawn where the server has it, metres.
/// Its offset is a metre or two, so over this its line turns by well under a degree.
pub const CLOSES: f64 = 80.0;

/// How near the hull one drives a shot must be first seen to be taken as fired from it, metres: a
/// shell is first seen a tick or two out of the muzzle, a few metres past the barrel's end.
pub const NEAR: f64 = 20.0;

/// Where the vehicle one drives is: its chassis centre, metres, and its turn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub position: [f64; 3],
    pub rotation: [f32; 4],
}

/// The vehicle one drives, as it is drawn with everyone else at the picture's moment and as it is
/// drawn now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hull {
    pub sampled: Pose,
    pub drawn: Pose,
}

/// A shot seen: where it was first seen, and how far off it was drawn there.
#[derive(Clone, Copy, Debug)]
struct Carried {
    first: [f64; 3],
    offset: [f64; 3],
}

/// The shots in flight seen so far, by id.
#[derive(Default)]
pub struct Shells {
    seen: BTreeMap<u32, Carried>,
}

impl Shells {
    /// Where to draw shot `id`, which the picture has at `at`, metres. The first time it is asked
    /// for, a shot that near the hull one drives, `hull` (none while not driving), is taken as fired
    /// from it.
    pub fn drawn(&mut self, id: u32, at: [f64; 3], hull: Option<Hull>) -> [f64; 3] {
        let carried = *self.seen.entry(id).or_insert_with(|| Carried { first: at, offset: hull.map_or([0.0; 3], |hull| carried(hull, at)) });
        let keep = (1.0 - distance(at, carried.first) / CLOSES).max(0.0);
        std::array::from_fn(|k| at[k] + carried.offset[k] * keep)
    }

    /// Forgets shot `id`, gone.
    pub fn gone(&mut self, id: u32) {
        self.seen.remove(&id);
    }

    /// Forgets every shot but those `live` keeps.
    pub fn retain(&mut self, mut live: impl FnMut(u32) -> bool) {
        self.seen.retain(|id, _| live(*id));
    }

    /// Forgets every shot, for a new connection.
    pub fn clear(&mut self) {
        self.seen.clear();
    }
}

/// How far off a shot first seen at `at` is drawn: as though it were carried from the hull where it
/// is sampled to the hull where it is drawn. Nothing for one not near the hull.
fn carried(hull: Hull, at: [f64; 3]) -> [f64; 3] {
    let Hull { sampled, drawn } = hull;
    if distance(at, sampled.position) > NEAR {
        return [0.0; 3];
    }
    let local = rotate(undone(sampled.rotation), std::array::from_fn(|k| (at[k] - sampled.position[k]) as f32));
    let moved = rotate(drawn.rotation, local);
    std::array::from_fn(|k| drawn.position[k] + f64::from(moved[k]) - at[k])
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}
