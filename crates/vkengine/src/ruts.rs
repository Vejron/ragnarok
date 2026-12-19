//! Ruts: the marks tyres and tracks leave on the ground, as strips of flat quads that fade away
//! (the browser's `skidmarks.ts`), as `looks::tyres` says they last and are laid.
//!
//! A wheel that is marking the ground says so each frame ([`Ruts::mark`]), and once it has moved far
//! enough a quad joins where it was to where it is. The quads are kept here in the world's own
//! metres, the oldest first, and a frame writes those still showing and near the eye into its own
//! buffer about its origin ([`Ruts::written`]), each with how much of it is left. Nothing of them
//! lives on the GPU between frames, so there is nothing to retire: a frame's list is its own.
//!
//! They are drawn in the eyes' pass after the ground and the roads, laid over them by their alpha,
//! lit as the ground under them is, and write no depth (`rut_vs` and `rut_fs` in `shaders/roads.slang`).

use looks::tyres::{MARK_JUMP, MARK_LIFE, MARK_LIFT, MARK_RANGE, MARK_STEP, MARKS_KEPT};
use std::collections::{HashMap, VecDeque};

/// The quads kept at most: the oldest gives way (`looks::tyres::MARKS_KEPT`, half the browser's).
pub const CAPACITY: usize = MARKS_KEPT.quest;
/// How long a mark takes to fade away, seconds.
pub const LIFE: f32 = MARK_LIFE;
/// The shortest piece of a mark, metres: a wheel lays a new quad once it has moved this far.
const MIN_STEP: f64 = MARK_STEP as f64;
/// A wheel that jumps further than this between marks starts a new strip, metres: a respawn.
const MAX_STEP: f64 = MARK_JUMP as f64;
/// How far over the ground a mark lies, metres.
const LIFT: f64 = MARK_LIFT as f64;
/// Marks further from the eye than this are not drawn, metres.
const RANGE: f64 = MARK_RANGE as f64;

/// A quad as the GPU reads it (`Rut` in `shaders/frame.slang`), four rows of four floats: a corner each,
/// metres about the frame's origin, with its colour, linear, in the first three rows' fourth float
/// and how much it hides in the last's.
pub type Record = [[f32; 4]; 4];

/// A wheel of a vehicle: the vehicle's id and which of its wheels.
pub type Wheel = (u32, u8);

/// A quad lying on the ground.
struct Laid {
    /// Its corners in the world, metres: where the wheel was, left and right, and where it came to.
    corners: [[f64; 3]; 4],
    /// Its colour, linear, and how much it hid when it was laid.
    colour: [f32; 3],
    alpha: f32,
    /// When it was laid, seconds by the ruts' clock.
    born: f64,
}

/// Where a wheel last marked the ground: the two edges of its mark and its middle, metres.
struct Track {
    left: [f64; 3],
    right: [f64; 3],
    centre: [f64; 3],
}

/// Every mark on the ground, and the wheels laying them.
#[derive(Default)]
pub struct Ruts {
    laid: VecDeque<Laid>,
    tracks: HashMap<Wheel, Track>,
    /// Seconds since the first frame.
    clock: f64,
}

/// A painted colour, 0xRRGGBB, as linear light: the shaders' own conversion.
fn linear(colour: u32) -> [f32; 3] {
    [16, 8, 0].map(|shift| (((colour >> shift) & 0xff) as f32 / 255.0).powf(2.2))
}

impl Ruts {
    /// Time passes, `seconds` of it, and the marks that have faded away are forgotten.
    pub fn advance(&mut self, seconds: f32) {
        self.clock += f64::from(seconds);
        while self.laid.front().is_some_and(|laid| self.clock - laid.born >= f64::from(LIFE)) {
            self.laid.pop_front();
        }
    }

    /// How many quads lie on the ground.
    pub fn lying(&self) -> usize {
        self.laid.len()
    }

    /// `wheel` is marking the ground at `centre`, metres in the world, `width` metres across along
    /// `side` (a unit vector), in `colour` (0xRRGGBB as painted) hiding `alpha` of the ground. It joins
    /// on to the wheel's last mark if it has one.
    pub fn mark(&mut self, wheel: Wheel, centre: [f64; 3], side: [f32; 3], width: f32, colour: u32, alpha: f32) {
        let edge = |sign: f64| -> [f64; 3] { std::array::from_fn(|k| centre[k] + sign * f64::from(side[k] * width) * 0.5 + if k == 1 { LIFT } else { 0.0 }) };
        let (left, right) = (edge(-1.0), edge(1.0));
        if let Some(last) = self.tracks.get(&wheel) {
            let step = (0..3).map(|k| (last.centre[k] - centre[k]).powi(2)).sum::<f64>().sqrt();
            if step < MIN_STEP {
                return;
            }
            if step <= MAX_STEP {
                if self.laid.len() == CAPACITY {
                    self.laid.pop_front();
                }
                self.laid.push_back(Laid { corners: [last.left, last.right, left, right], colour: linear(colour), alpha, born: self.clock });
            }
        }
        self.tracks.insert(wheel, Track { left, right, centre });
    }

    /// `wheel` stopped marking: its next mark starts a new strip.
    pub fn lift(&mut self, wheel: Wheel) {
        self.tracks.remove(&wheel);
    }

    /// Every wheel of the vehicles that `kept` does not name stops marking: they are gone.
    pub fn keep(&mut self, kept: impl Fn(u32) -> bool) {
        self.tracks.retain(|(id, _), _| kept(*id));
    }

    /// The quads to draw in a frame whose origin is `origin`, seen from `eye` (both metres in the
    /// world), into `out`: those within `RANGE`, each with what is left of it.
    pub fn written(&self, origin: [f64; 3], eye: [f64; 3], out: &mut Vec<Record>) {
        out.clear();
        for laid in &self.laid {
            let near = laid.corners[0];
            if (near[0] - eye[0]).powi(2) + (near[2] - eye[2]).powi(2) > RANGE * RANGE {
                continue;
            }
            let left = 1.0 - ((self.clock - laid.born) as f32 / LIFE).clamp(0.0, 1.0);
            let last = [laid.colour[0], laid.colour[1], laid.colour[2], laid.alpha * left];
            out.push(std::array::from_fn(|corner| {
                let at = laid.corners[corner];
                [(at[0] - origin[0]) as f32, (at[1] - origin[1]) as f32, (at[2] - origin[2]) as f32, last[corner]]
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIDE: [f32; 3] = [1.0, 0.0, 0.0];

    fn drawn(ruts: &Ruts) -> Vec<Record> {
        let mut out = Vec::new();
        ruts.written([0.0; 3], [0.0; 3], &mut out);
        out
    }

    #[test]
    fn a_wheel_lays_a_quad_once_it_has_moved_a_step_and_none_across_a_jump() {
        let mut ruts = Ruts::default();
        ruts.mark((1, 0), [0.0, 0.0, 0.0], SIDE, 0.4, 0x161616, 0.6);
        assert_eq!(ruts.lying(), 0, "one point is no mark yet");
        ruts.mark((1, 0), [0.0, 0.0, 0.2], SIDE, 0.4, 0x161616, 0.6);
        assert_eq!(ruts.lying(), 0, "nor is a step shorter than the shortest piece");
        ruts.mark((1, 0), [0.0, 0.0, 0.5], SIDE, 0.4, 0x161616, 0.6);
        assert_eq!(ruts.lying(), 1);
        let quad = drawn(&ruts)[0];
        // From where it first marked to where it is, as wide as the tyre and a little off the ground.
        assert!((quad[0][0] + 0.2).abs() < 1e-6 && (quad[1][0] - 0.2).abs() < 1e-6 && quad[0][2] == 0.0 && (quad[2][2] - 0.5).abs() < 1e-6);
        assert!((quad[0][1] - LIFT as f32).abs() < 1e-6);
        assert!((quad[3][3] - 0.6).abs() < 1e-6, "fresh, it hides all it was laid with");
        ruts.mark((1, 0), [0.0, 0.0, 30.0], SIDE, 0.4, 0x161616, 0.6);
        assert_eq!(ruts.lying(), 1, "a respawn joins nothing up");
        ruts.mark((1, 0), [0.0, 0.0, 31.0], SIDE, 0.4, 0x161616, 0.6);
        assert_eq!(ruts.lying(), 2, "and the strip goes on from where it came to");
    }

    #[test]
    fn a_lifted_wheel_starts_a_new_strip_and_another_wheel_has_its_own() {
        let mut ruts = Ruts::default();
        ruts.mark((1, 0), [0.0; 3], SIDE, 0.4, 0, 0.5);
        ruts.lift((1, 0));
        ruts.mark((1, 0), [0.0, 0.0, 1.0], SIDE, 0.4, 0, 0.5);
        ruts.mark((1, 1), [0.0, 0.0, 1.5], SIDE, 0.4, 0, 0.5);
        assert_eq!(ruts.lying(), 0);
        ruts.mark((1, 0), [0.0, 0.0, 2.0], SIDE, 0.4, 0, 0.5);
        assert_eq!(ruts.lying(), 1);
        ruts.keep(|id| id != 1);
        ruts.mark((1, 0), [0.0, 0.0, 3.0], SIDE, 0.4, 0, 0.5);
        assert_eq!(ruts.lying(), 1, "a vehicle that went away and came back starts afresh");
    }

    #[test]
    fn a_mark_fades_over_its_life_and_is_then_forgotten_and_a_far_one_is_not_drawn() {
        let mut ruts = Ruts::default();
        ruts.mark((1, 0), [0.0; 3], SIDE, 0.4, 0xffffff, 0.6);
        ruts.mark((1, 0), [0.0, 0.0, 1.0], SIDE, 0.4, 0xffffff, 0.6);
        ruts.advance(LIFE * 0.5);
        assert!((drawn(&ruts)[0][3][3] - 0.3).abs() < 1e-4);
        let mut far = Vec::new();
        ruts.written([0.0; 3], [RANGE + 5.0, 0.0, 0.0], &mut far);
        assert!(far.is_empty());
        ruts.advance(LIFE * 0.5);
        assert_eq!(ruts.lying(), 0);
    }

    #[test]
    fn the_oldest_mark_gives_way_when_there_are_too_many() {
        let mut ruts = Ruts::default();
        for step in 0..=CAPACITY + 10 {
            ruts.mark((1, 0), [0.0, 0.0, step as f64], SIDE, 0.4, 0, 0.5);
        }
        assert_eq!(ruts.lying(), CAPACITY);
        assert!((drawn(&ruts)[0][0][2] - 10.0).abs() < 1e-6);
    }
}
