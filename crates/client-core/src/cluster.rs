//! The canopies a vehicle dropped from an aeroplane comes down under (VEHICLES.md#dropped-by-parachute), for both clients: which part of
//! `cargo_chute.glb` each of them shows, where, how it is turned and at what size.
//!
//! There are three, on straps that meet over the vehicle. They stream out behind it as it leaves the ramp, swing up over it as they slow it and lean
//! apart as they fill, a stage at a time as the server says. Once it stands they fall away from it, each to its own side, lie in a heap and
//! sink into the ground.

use crate::figure::canopy::{HEAP, STAGES, Shown};
use crate::figure::gait::{Turn, about, rotate, times};
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

/// How many canopies there are.
pub const CANOPIES: usize = 3;
/// The straps from the vehicle's roof to where the canopies' lines meet: a part of its own, after the heap.
pub const SLING: usize = HEAP + 1;

/// How high over a vehicle's middle the straps meet, metres.
const MEET: f64 = 3.0;
/// How far the canopies have filled when each stage after the first shows, 0 to 1.
const FILLS: [f64; STAGES - 1] = [0.12, 0.42, 0.78];
/// A bundle comes out this small, and streams to its length in this long, seconds.
const PACKED: f64 = 0.15;
const STREAMS: f64 = 0.5;
/// How far each leans out from the middle when full, radians, and how much it sways, and how quickly.
const LEANS: f64 = 0.53;
const SWAYS: f64 = 0.035;
const SWAY_RATE: f64 = 1.1;
/// How quickly they come round to where the air blows them, 1/s, which below this speed, m/s, is up.
const COMES_ROUND: f64 = 2.6;
const STILL: f64 = 2.0;
/// Set down, the seconds they take to empty through their stages and to fall to the ground, how far out the heaps lie, metres, and when those begin to
/// sink away and are gone.
const EMPTIES: [f64; STAGES - 1] = [0.35, 0.8, 1.2];
const FALLS: f64 = 1.5;
const HEAP_OUT: f64 = 8.5;
const HEAP_KEEPS: f64 = 5.0;
const HEAP_GONE: f64 = 7.0;
const HEAP_DEEP: f64 = 0.9;
/// Higher over the ground than this when they are let go of, metres, they do not fall to it but crumple where they are.
const UP: f64 = 8.0;

/// The canopies of one vehicle.
#[derive(Clone, Debug)]
struct Cluster {
    /// Where the straps meet, how the vehicle is turned, how fast it goes, m/s, and the way from it to the canopies, a unit vector.
    at: [f64; 3],
    turn: Turn,
    velocity: [f64; 3],
    axis: [f64; 3],
    fill: f64,
    /// Seconds since it was first seen, and since it was let go of; and whether it has been seen this frame.
    time: f64,
    loose: Option<f64>,
    seen: bool,
    /// Whether they were high up when they were let go of.
    up: bool,
}

/// Those of every vehicle.
#[derive(Clone, Debug, Default)]
pub struct Clusters {
    all: HashMap<u32, Cluster>,
}

fn unit(v: [f64; 3]) -> [f64; 3] {
    let long = v.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-9);
    v.map(|x| x / long)
}

/// The turn that takes up to `to`, a unit vector.
fn upright_to(to: [f64; 3]) -> Turn {
    let [x, y, z] = to;
    if y < -0.9999 {
        return about([1.0, 0.0, 0.0], PI);
    }
    about(unit([z + 1e-12, 0.0, -x]), y.clamp(-1.0, 1.0).acos())
}

/// Which stage shows of `at`, the thresholds of those after the first, at `value`.
fn stage(value: f64, at: &[f64; STAGES - 1]) -> usize {
    at.iter().filter(|&&from| value >= from).count()
}

impl Clusters {
    /// Vehicle `id` hangs this frame with its middle at `at`, metres, turned by `turn`, from canopies that have filled so far, 0 to 1.
    pub fn hang(&mut self, id: u32, at: [f64; 3], turn: Turn, fill: f64) {
        let over = rotate([0.0, MEET, 0.0], turn);
        let at = std::array::from_fn(|k| at[k] + over[k]);
        // One first seen with them open has hung there for a while.
        let known = self.all.entry(id).or_insert_with(|| Cluster { at, turn, velocity: [0.0; 3], axis: [0.0, 1.0, 0.0], fill, time: if fill > 0.0 { STREAMS } else { 0.0 }, loose: None, seen: false, up: false });
        if known.loose.is_some() {
            (known.loose, known.time) = (None, 0.0);
        }
        // The way it has come since the last frame, over that frame's time in `frame`.
        known.velocity = std::array::from_fn(|k| at[k] - known.at[k]);
        (known.at, known.turn, known.fill, known.seen) = (at, turn, fill, true);
    }

    /// A frame of `dt` seconds: what is drawn of them all, with whose they are. `ground` is the height of the ground under (x, z), metres, if it is known.
    pub fn frame(&mut self, dt: f64, ground: impl Fn(f64, f64) -> Option<f64>) -> Vec<(u32, Shown)> {
        self.all.retain(|_, cluster| {
            cluster.time += dt;
            if std::mem::take(&mut cluster.seen) {
                let velocity = cluster.velocity.map(|moved| moved / dt.max(1e-4));
                let fast = velocity.iter().map(|v| v * v).sum::<f64>().sqrt();
                let to = if fast < STILL { [0.0, 1.0, 0.0] } else { velocity.map(|v| -v / fast) };
                let share = 1.0 - (-COMES_ROUND * dt).exp();
                cluster.axis = unit(std::array::from_fn(|k| cluster.axis[k] + (to[k] - cluster.axis[k]) * share));
                return true;
            }
            if cluster.loose.is_none() {
                cluster.up = ground(cluster.at[0], cluster.at[2]).is_some_and(|floor| cluster.at[1] - floor > UP);
            }
            let loose = cluster.loose.unwrap_or(0.0) + dt;
            cluster.loose = Some(loose);
            loose < if cluster.up { FALLS } else { HEAP_GONE }
        });
        let mut shown: Vec<(u32, Shown)> = self.all.iter().flat_map(|(&id, cluster)| cluster.shown(&ground).into_iter().map(move |part| (id, part))).collect();
        shown.sort_by_key(|&(id, _)| id);
        shown
    }
}

impl Cluster {
    fn shown(&self, ground: impl Fn(f64, f64) -> Option<f64>) -> Vec<Shown> {
        let mut all: Vec<Shown> = (0..CANOPIES).map(|n| {
            let way = TAU * n as f64 / CANOPIES as f64 + 0.4;
            let lean = |angle: f64| about([way.cos(), 0.0, way.sin()], angle);
            // Leaning about that, its top goes this way.
            let out = [-way.sin(), way.cos()];
            let sway = SWAYS * (self.time * SWAY_RATE + 2.1 * n as f64).sin() * self.fill;
            let hangs = |angle: f64| times(upright_to(self.axis), lean(angle));
            let Some(loose) = self.loose else {
                let part = stage(self.fill, &FILLS);
                let from = if part == 0 { 0.0 } else { FILLS[part - 1] };
                let next = FILLS.get(part).copied().unwrap_or(1.0);
                let within = ((self.fill - from) / (next - from)).clamp(0.0, 1.0);
                // A bundle streams out, and each stage grows a little into the next.
                let scale = if part == 0 { PACKED + (1.0 - PACKED) * (self.time / STREAMS).clamp(0.0, 1.0) } else { 0.92 + 0.08 * within };
                return Shown { part, at: self.at, turn: hangs(LEANS * self.fill + sway), scale };
            };
            let part = STAGES - 1 - stage(loose, &EMPTIES);
            if self.up {
                return Shown { part, at: self.at, turn: hangs(LEANS), scale: (1.0 - loose / FALLS).max(0.05) };
            }
            if loose < FALLS {
                let fallen = (loose / FALLS).powi(2);
                return Shown { part, at: self.at, turn: hangs(LEANS + (PI / 2.0 - LEANS) * fallen), scale: 1.0 };
            }
            let sunk = ((loose - HEAP_KEEPS) / (HEAP_GONE - HEAP_KEEPS)).clamp(0.0, 1.0);
            let [x, z] = [self.at[0] + out[0] * HEAP_OUT, self.at[2] + out[1] * HEAP_OUT];
            let floor = ground(x, z).unwrap_or(self.at[1] - MEET);
            Shown { part: HEAP, at: [x, floor - HEAP_DEEP * sunk * sunk, z], turn: about([0.0, 1.0, 0.0], -way), scale: 1.0 }
        }).collect();
        if self.loose.is_none() {
            all.push(Shown { part: SLING, at: self.at, turn: self.turn, scale: 1.0 });
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 1.0 / 60.0;
    const LEVEL: Turn = [0.0, 0.0, 0.0, 1.0];

    /// Which way each canopy is from where the straps meet, and how far along it is.
    fn ways(shown: &[(u32, Shown)]) -> Vec<[f64; 3]> {
        shown.iter().filter(|(_, shown)| shown.part < HEAP).map(|(_, shown)| rotate([0.0, 1.0, 0.0], shown.turn)).collect()
    }

    #[test]
    fn a_dropped_vehicles_canopies_trail_behind_it_lean_apart_over_it_and_fall_to_the_ground_round_it() {
        let mut clusters = Clusters::default();
        let ground = |_: f64, _: f64| Some(0.0);
        let (mut at, mut stages) = ([0.0, 80.0, 0.0], Vec::new());
        // Out of an aeroplane that flies to -z.
        for _ in 0..30 {
            at[2] -= 25.0 * DT;
            clusters.hang(7, at, LEVEL, 0.0);
            clusters.frame(DT, ground);
        }
        clusters.hang(7, [at[0], at[1], at[2] - 25.0 * DT], LEVEL, 0.0);
        assert!(ways(&clusters.frame(DT, ground)).iter().all(|way| way[2] > 0.6), "they stream out behind it");
        for tick in 0..360 {
            at[1] -= 6.0 * DT;
            clusters.hang(7, at, LEVEL, (f64::from(tick) / 110.0).min(1.0));
            let shown = clusters.frame(DT, ground);
            stages.push(shown[0].1.part);
        }
        assert!(stages.is_sorted() && (0..STAGES).all(|stage| stages.contains(&stage)), "{stages:?}");
        clusters.hang(7, at, LEVEL, 1.0);
        let shown = clusters.frame(DT, ground);
        let ways = ways(&shown);
        assert!(shown.len() == CANOPIES + 1 && ways.iter().all(|way| way[1] > 0.8), "over it: {ways:?}");
        // Nine metres across, ten metres up, they do not stand in each other.
        for (n, a) in ways.iter().enumerate() {
            let b = ways[(n + 1) % CANOPIES];
            assert!((0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt() * 11.0 > 8.0, "{ways:?}");
        }
        // Down on the ground, nobody says any more that it hangs.
        clusters.hang(7, [at[0], 1.1, at[2]], LEVEL, 1.0);
        let fell: Vec<Vec<(u32, Shown)>> = (0..480).map(|_| clusters.frame(DT, ground)).collect();
        let heaps: Vec<&Shown> = fell[200].iter().map(|(_, shown)| shown).collect();
        assert!(heaps.len() == CANOPIES && heaps.iter().all(|heap| heap.part == HEAP && heap.at[1] == 0.0 && (heap.at[0] - at[0]).hypot(heap.at[2] - at[2]) > 5.0), "{heaps:?}");
        assert!(fell.last().unwrap().is_empty());
    }
}
