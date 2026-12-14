//! Vehicles rocking from the blows that land on them, as both clients draw them
//! ([VEHICLES.md#scars-and-the-blow](../../../docs/VEHICLES.md#scars-and-the-blow)): the Quest's `world.rs` and the browser's
//! `render/rocking.ts`, through `sim-wasm`'s `Flinch`. The server pushes a struck vehicle too, but its
//! push reaches the picture a snapshot later and is slight on a heavy one: this is the blow as it
//! lands. Each vehicle is a damped spring about a point on the ground under it, kicked by each round
//! that marks it and each blast that soots it, about the line square to where it was struck and the
//! way the blow went, with a short jolt of the metal on top. How hard a blow is comes from
//! `looks::hull` (`Hit::strength`, `SOOT_STRENGTH`). The spring lives in the vehicle's own frame, so it
//! rocks with the vehicle as it drives and turns.

use shared::quat::{rotate, times};
use std::collections::HashMap;

/// How fast a vehicle of size 1 (a tank) rocks back from a blow, Hz, and how much of each swing is
/// lost (0 none, 1 none comes back).
const FREQUENCY: f32 = 3.0;
const DAMPING: f32 = 0.3;
/// How fast the rocking dies down on a bigger vehicle: frequency over size to this power.
const SIZE_SLOWS: f32 = 0.6;
/// The rocking speed a full blow (a shell through it) gives a vehicle of size 1, rad/s; less on a
/// bigger one, as size to `SIZE_STEADIES`.
const KICK: f32 = 0.28;
const SIZE_STEADIES: f32 = 0.5;
/// How fast a full blow shoves it along the round's way, m/s, at size 1.
const SHOVE: f32 = 0.35;
/// The jolt a blow sends through the metal: how far it shakes at size 1, metres, how fast, Hz, and
/// how soon it dies, seconds.
const SHIVER: f32 = 0.025;
const SHIVER_HZ: f32 = 24.0;
const SHIVER_LIFE: f32 = 0.07;
/// The furthest it is ever tipped by blows, radians, however many land at once.
const MOST: f32 = 0.05;
/// The longest step the spring is moved on by at once, seconds, and the most of them a frame.
const STEP: f32 = 1.0 / 120.0;
const STEPS: f32 = 8.0;

/// One vehicle's rocking, in its own frame.
#[derive(Clone, Copy, Debug, Default)]
struct Spring {
    /// Tipped about this axis by its length, radians, and how fast that changes, rad/s.
    tilt: [f32; 3],
    spin: [f32; 3],
    /// Shoved this far, metres, and how fast, m/s.
    offset: [f32; 3],
    velocity: [f32; 3],
    /// The jolt: its size, metres, its way, and the time since it came, seconds.
    shiver: f32,
    shiver_way: [f32; 3],
    shiver_age: f32,
    /// How big the vehicle is, 1 a tank, and the point on the ground under it it rocks about.
    size: f32,
    pivot: [f32; 3],
}

/// Every vehicle rocking.
#[derive(Default)]
pub struct Flinch {
    springs: HashMap<u32, Spring>,
}

fn length(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

impl Flinch {
    /// A blow on vehicle `id`, of `size` (1 a tank), at `at` in its model's frame, from a round going
    /// along `way` (unit, the same frame), rocking it about `pivot`, the point on the ground under
    /// it in that frame. `strength` is 1 for a shell through it and less for anything less.
    pub fn hit(&mut self, id: u32, size: f32, pivot: [f32; 3], at: [f32; 3], way: [f32; 3], strength: f32) {
        let spring = self.springs.entry(id).or_default();
        spring.size = size;
        spring.pivot = pivot;
        let arm: [f32; 3] = std::array::from_fn(|k| at[k] - pivot[k]);
        let reach = length(arm);
        if reach > 1e-3 {
            // About the line square to the arm and the round's way: struck high on its side, it tips away.
            let axis = [arm[1] * way[2] - arm[2] * way[1], arm[2] * way[0] - arm[0] * way[2], arm[0] * way[1] - arm[1] * way[0]];
            let kick = KICK * strength / size.powf(SIZE_STEADIES) / reach;
            for (spin, axis) in spring.spin.iter_mut().zip(axis) {
                *spin += axis * kick;
            }
        }
        for (velocity, way) in spring.velocity.iter_mut().zip(way) {
            *velocity += way * SHOVE * strength / size;
        }
        spring.shiver = (spring.shiver * (-spring.shiver_age / SHIVER_LIFE).exp()).max(SHIVER * strength * size.sqrt());
        spring.shiver_way = way;
        spring.shiver_age = 0.0;
    }

    /// Vehicle `id`'s model drawn at `position`, turned by `orientation`, as its rocking moves it
    /// after `seconds` more. Unrocked, they come back as they were.
    pub fn pose(&mut self, id: u32, position: [f64; 3], orientation: [f32; 4], seconds: f32) -> ([f64; 3], [f32; 4]) {
        self.rocked(id, position, orientation, seconds).unwrap_or((position, orientation))
    }

    /// As `pose`, but `None` once vehicle `id` is not rocking: never struck, or come to rest in this
    /// step, when it is forgotten.
    pub fn rocked(&mut self, id: u32, position: [f64; 3], orientation: [f32; 4], seconds: f32) -> Option<([f64; 3], [f32; 4])> {
        let spring = self.springs.get_mut(&id)?;
        let w = std::f32::consts::TAU * FREQUENCY / spring.size.max(0.1).powf(SIZE_SLOWS);
        // A step longer than a frame or two is taken in pieces, so a slow frame never throws it.
        let steps = (seconds / STEP).ceil().clamp(1.0, STEPS);
        let h = seconds.min(0.1) / steps;
        let keep = 1.0 - 2.0 * DAMPING * w * h;
        for _ in 0..steps as usize {
            for k in 0..3 {
                spring.spin[k] = (spring.spin[k] - spring.tilt[k] * w * w * h) * keep;
                spring.tilt[k] += spring.spin[k] * h;
                spring.velocity[k] = (spring.velocity[k] - spring.offset[k] * w * w * h) * keep;
                spring.offset[k] += spring.velocity[k] * h;
            }
        }
        let angle = length(spring.tilt);
        if angle > MOST {
            spring.tilt = spring.tilt.map(|k| k * MOST / angle);
        }
        spring.shiver_age += seconds;
        let settled = [spring.tilt, spring.spin, spring.offset, spring.velocity].iter().all(|v| length(*v) < 1e-5) && spring.shiver_age > SHIVER_LIFE * 6.0;
        if settled {
            self.springs.remove(&id);
            return None;
        }
        let jolt = spring.shiver * (-spring.shiver_age / SHIVER_LIFE).exp() * (std::f32::consts::TAU * SHIVER_HZ * spring.shiver_age).sin();
        let angle = length(spring.tilt);
        let turn = if angle > 1e-6 {
            let s = (angle * 0.5).sin() / angle;
            [spring.tilt[0] * s, spring.tilt[1] * s, spring.tilt[2] * s, (angle * 0.5).cos()]
        } else {
            [0.0, 0.0, 0.0, 1.0]
        };
        // The model's origin turned about the pivot, then shoved and jolted, all in its own frame.
        let pivot = spring.pivot;
        let swung = rotate(turn, pivot.map(|k| -k));
        let moved: [f32; 3] = std::array::from_fn(|k| swung[k] + pivot[k] + spring.offset[k] + spring.shiver_way[k] * jolt);
        let moved = rotate(orientation, moved);
        Some((std::array::from_fn(|k| position[k] + f64::from(moved[k])), times(orientation, turn)))
    }

    /// Forgets the vehicles not `kept`: those not drawn this frame.
    pub fn sweep(&mut self, kept: impl Fn(u32) -> bool) {
        self.springs.retain(|id, _| kept(*id));
    }

    /// Forgets vehicle `id`: it is gone.
    pub fn forget(&mut self, id: u32) {
        self.springs.remove(&id);
    }

    /// Forgets every vehicle: a new session.
    pub fn clear(&mut self) {
        self.springs.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEVEL: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

    /// How far the vehicle's up leans from straight up, radians.
    fn lean(orientation: [f32; 4]) -> f32 {
        rotate(orientation, [0.0, 1.0, 0.0])[1].clamp(-1.0, 1.0).acos()
    }

    #[test]
    fn a_shell_high_on_a_tanks_side_tips_it_away_from_the_blow_and_it_settles_back_level() {
        let mut flinch = Flinch::default();
        // Struck 2 m up on its left (-x) side by a shell going +x.
        flinch.hit(1, 1.0, [0.0; 3], [-1.5, 2.0, 0.0], [1.0, 0.0, 0.0], looks::hull::hit(shared::protocol::MARK_PIERCED).strength);
        let mut most = 0.0_f32;
        let mut top_x = 0.0_f32;
        for _ in 0..9 {
            let (_, turned) = flinch.pose(1, [0.0; 3], LEVEL, 1.0 / 90.0);
            if lean(turned) > most {
                most = lean(turned);
                top_x = rotate(turned, [0.0, 1.0, 0.0])[0];
            }
        }
        assert!(most > 0.005 && most <= MOST + 1e-4, "it tips, but never past the most: {most}");
        assert!(top_x > 0.0, "its top goes the way the round went");
        for _ in 0..900 {
            flinch.pose(1, [0.0; 3], LEVEL, 1.0 / 90.0);
        }
        assert_eq!(flinch.pose(1, [5.0, 1.0, 2.0], LEVEL, 1.0 / 90.0), ([5.0, 1.0, 2.0], LEVEL), "settled, it is drawn as it is");
        assert!(flinch.springs.is_empty());
    }

    #[test]
    fn a_bigger_vehicle_rocks_more_slowly_from_the_same_blow_and_a_bullet_barely_moves_it() {
        // The most it leans, and the frame it leans most at, over a second.
        let rocked = |size: f32, strength: f32| {
            let mut flinch = Flinch::default();
            flinch.hit(1, size, [0.0; 3], [-1.0, 1.5, 0.0], [1.0, 0.0, 0.0], strength);
            let (mut most, mut when) = (0.0_f32, 0);
            for frame in 0..90 {
                let (_, turned) = flinch.pose(1, [0.0; 3], LEVEL, 1.0 / 90.0);
                if lean(turned) > most {
                    (most, when) = (lean(turned), frame);
                }
            }
            (most, when)
        };
        let (tank, big) = (rocked(1.0, 0.35), rocked(2.0, 0.35));
        assert!(big.1 > tank.1, "it takes longer to lean its furthest: {tank:?} {big:?}");
        assert!(rocked(1.0, looks::hull::hit(shared::protocol::MARK_GLANCE).strength).0 < tank.0 * 0.2);
    }

    #[test]
    fn a_rocking_vehicle_rocks_about_the_ground_under_it_in_its_own_frame_as_it_is_turned() {
        // Facing east (a quarter turn about +y), struck along its own +x, about a pivot 1 m under its origin.
        let east = [0.0, std::f32::consts::FRAC_PI_4.sin(), 0.0, std::f32::consts::FRAC_PI_4.cos()];
        let mut flinch = Flinch::default();
        flinch.hit(1, 1.0, [0.0, -1.0, 0.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0], 1.0);
        let mut drawn = ([0.0; 3], east);
        for _ in 0..6 {
            drawn = flinch.pose(1, [0.0; 3], east, 1.0 / 90.0);
        }
        // Its own +x is the world's -z: it was shoved and tipped that way, not along the world's +x.
        let (at, turned) = drawn;
        assert!(at[2] < -1e-3 && at[0].abs() < at[2].abs() * 0.2, "{at:?}");
        assert!(rotate(turned, [0.0, 1.0, 0.0])[2] < 0.0);
    }

    /// How far vehicle 1 is tipped from upright, radians, at each of `seconds`, rocking from one full
    /// blow high on its front, the round going back along +z, drawn upright `2 * size` metres over the
    /// ground at 60 frames a second (as the browser's `flinch.spec.ts` had it).
    fn tipped(size: f32, seconds: &[f32]) -> Vec<f32> {
        let mut flinch = Flinch::default();
        flinch.hit(1, size, [0.0, -2.0 * size, 0.0], [0.0, 8.0 * size, -2.0], [0.0, 0.0, 1.0], 1.0);
        let mut t = 0.0;
        let mut turned = LEVEL;
        seconds
            .iter()
            .map(|&at| {
                while t < at {
                    turned = flinch.pose(1, [0.0, f64::from(2.0 * size), 0.0], LEVEL, 1.0 / 60.0).1;
                    t += 1.0 / 60.0;
                }
                2.0 * length([turned[0], turned[1], turned[2]]).min(1.0).asin()
            })
            .collect()
    }

    #[test]
    fn a_struck_vehicle_rocks_back_from_the_blow_and_comes_to_rest() {
        let tipped = tipped(1.0, &[0.08, 1.0, 4.0]);
        assert!(tipped[0] > 0.005, "{tipped:?}");
        assert!(tipped[2] < 0.0005, "{tipped:?}");
    }

    #[test]
    fn a_titan_sways_where_a_tank_jolts() {
        let (tank, titan) = (tipped(1.0, &[0.05])[0], tipped(2.6, &[0.05])[0]);
        assert!(titan < tank && titan > 0.0, "{tank} {titan}");
    }

    #[test]
    fn a_vehicle_turned_a_quarter_mid_rock_keeps_rocking_about_its_own_axis() {
        // One vehicle stays facing north; the other, struck the same, turns to face east after five frames.
        let east = [0.0, std::f32::consts::FRAC_PI_4.sin(), 0.0, std::f32::consts::FRAC_PI_4.cos()];
        let (mut still, mut turning) = (Flinch::default(), Flinch::default());
        for flinch in [&mut still, &mut turning] {
            flinch.hit(1, 1.0, [0.0, -1.0, 0.0], [-1.5, 1.0, 0.0], [1.0, 0.0, 0.0], 1.0);
        }
        for frame in 0..30 {
            let facing = if frame < 5 { LEVEL } else { east };
            let (_, level) = still.pose(1, [0.0; 3], LEVEL, 1.0 / 60.0);
            let (_, turned) = turning.pose(1, [0.0; 3], facing, 1.0 / 60.0);
            // Its rocking, taken out of the way it faces, is the one that never turned.
            let own = times([-facing[0], -facing[1], -facing[2], facing[3]], turned);
            assert!((0..4).all(|k| (own[k] - level[k]).abs() < 1e-6), "frame {frame}: {own:?} {level:?}");
            if frame == 5 {
                // Struck along its own +x, its top leans that way: the world's -z once it faces east.
                let top = rotate(turned, [0.0, 1.0, 0.0]);
                assert!(top[2] < -1e-3 && top[0].abs() < top[2].abs() * 0.2, "{top:?}");
            }
        }
    }
}
