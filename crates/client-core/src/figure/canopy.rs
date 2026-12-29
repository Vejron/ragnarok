//! The parachute over a soldier or an ape ([SOLDIER.md#falling-and-the-parachute](../../../../docs/SOLDIER.md#falling-and-the-parachute)),
//! for both clients: which part of `parachute.glb` is drawn, where, how it is turned and at what size.
//!
//! The wing is built in the stages it fills through (`tools/vehicles/build_parachute.py`), each about
//! where the risers leave the shoulders, and one is shown at a time. Opened, the bundle streams up over
//! its lines and fills a stage at a time. Flying, it leads into a glide and banks into a turn, with whoever
//! hangs from it swinging under it by the same turn (`swing`), so that the toggles stay in the hands;
//! and it comes round after the look rather than with it (`facing`). Cut away in the air, it empties and is left
//! behind. Landed, it falls back over the shoulders, lies in a heap and sinks into the ground.

use super::gait::{Turn, about, times};
#[cfg(test)]
use super::gait::rotate;
use shared::consts::{CHUTE_FORWARD, CHUTE_HARNESS, STAND_CENTRE};

/// Where the risers leave a soldier's shoulders over the middle of its capsule, metres, and an ape's over its feet
/// (`SHOULDER_Z` in `build_ape.py`).
pub const HARNESS: f64 = CHUTE_HARNESS as f64 - STAND_CENTRE as f64;
pub const APE_SHOULDERS: f64 = 1.12;

/// The stages the wing fills through, from the bundle out of its pack to the whole of it, by the number
/// in their nodes' names (`stage_0`, `lines_0`), and after them the cloth on the ground (`heap`).
pub const STAGES: usize = 4;
pub const HEAP: usize = STAGES;
const FULL: usize = STAGES - 1;

/// When each stage after the first shows, seconds after the canopy is opened.
const FILLS: [f64; STAGES - 1] = [0.26, 0.42, 0.58];
/// The size a stage comes up at, as a share of its own, and how fast it is there, 1/s.
const COMES_AT: f64 = 0.9;
const COMES_RATE: f64 = 9.0;
/// The bundle comes out of the pack this small.
const PACKED: f64 = 0.12;

/// The wing leads by this much in a full glide, radians, and by this much for each m/s² it speeds up or
/// turns by, no more than so far.
const TRIM: f64 = 0.1;
const LEADS: f64 = 1.0 / 42.0;
const LEADS_MOST: f64 = 0.42;
/// How quickly a change of speed is taken for one, 1/s.
const PULL_RATE: f64 = 4.0;
/// The swing under the wing: how fast, radians a second, and how much of it is lost.
const SWING: f64 = 2.7;
const DAMPING: f64 = 0.42;
/// The jolt of the canopy opening, radians a second back.
const JOLT: f64 = 1.1;
/// How quickly the wing comes round to where whoever hangs from it looks, 1/s.
const COMES_ROUND: f64 = 2.6;

/// Cut away, the seconds it takes to empty through its stages and be gone, and how fast it sinks, m/s.
const EMPTIES: [f64; STAGES - 1] = [0.25, 0.6, 1.0];
const GONE: f64 = 1.8;
const SINKS: f64 = 2.5;
/// Landed, the seconds it takes to fall back and to the ground, and how far it turns back over doing it, radians;
/// how far behind the shoulders the heap lies, metres; and when that begins to sink away and is gone.
const FALLS: f64 = 0.85;
const FALLS_BACK: f64 = 1.72;
const EMPTY_FALLING: [f64; STAGES - 1] = [0.3, 0.52, 0.7];
const HEAP_BACK: f64 = 4.3;
const HEAP_KEEPS: f64 = 1.5;
const HEAP_GONE: f64 = 2.3;
const HEAP_DEEP: f64 = 0.5;

/// What is seen of whoever may hang from the canopy.
#[derive(Clone, Copy, Debug)]
pub struct Under {
    /// Where their harness is, metres, where they look, radians (0 faces -z), and how fast they go, m/s.
    pub at: [f64; 3],
    pub yaw: f64,
    pub velocity: [f64; 3],
    /// Hanging from it now; and if not, how high what they came down on is, if they did: the ground, or water (`afloat`).
    pub hung: bool,
    pub ground: Option<f64>,
    pub afloat: bool,
}

/// A part of the parachute as it is drawn: its number (`STAGES`, `HEAP`), where, metres, how it is
/// turned, and at what size. A stage's lines are drawn with it, turned and sized alike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    pub part: usize,
    pub at: [f64; 3],
    pub turn: Turn,
    pub scale: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Packed,
    /// Open for so many seconds.
    Open(f64),
    /// Cut away so many seconds ago, and drifting at so many m/s.
    Cut(f64, [f64; 3]),
    /// Landed under so many seconds ago, the ground there so high, or on water.
    Landed(f64, f64, bool),
}

/// A soldier's or an ape's parachute.
#[derive(Clone, Debug)]
pub struct Canopy {
    state: State,
    /// Whether anything has been seen of whoever has it: one first seen hanging has been for a while.
    seen: bool,
    at: [f64; 3],
    yaw: f64,
    /// The velocity followed, whose lag behind the real one is how hard it speeds up, m/s.
    follows: [f64; 2],
    /// How far the wing leads ahead and to the right of whoever hangs from it, radians, and how fast that changes.
    lead: [f64; 2],
    rate: [f64; 2],
    clock: f64,
}

impl Default for Canopy {
    fn default() -> Self {
        Self { state: State::Packed, seen: false, at: [0.0; 3], yaw: 0.0, follows: [0.0; 2], lead: [0.0; 2], rate: [0.0; 2], clock: 0.0 }
    }
}

fn wrap(angle: f64) -> f64 {
    angle.sin().atan2(angle.cos())
}

/// Which stage shows `time` seconds in, when the ones after the first show at `at`, and since when.
fn stage(time: f64, at: &[f64; STAGES - 1]) -> (usize, f64) {
    let stage = at.iter().filter(|&&from| time >= from).count();
    (stage, time - if stage == 0 { 0.0 } else { at[stage - 1] })
}

impl Canopy {
    /// Moves it on by `dt` seconds to what is seen of whoever has it.
    pub fn update(&mut self, under: &Under, dt: f64) {
        self.clock += dt;
        if under.hung {
            if let State::Open(time) = self.state {
                self.state = State::Open(time + dt);
            } else {
                self.state = State::Open(if self.seen { 0.0 } else { FILLS[FULL - 1] + 1.0 });
                self.yaw = under.yaw;
                self.follows = [under.velocity[0], under.velocity[2]];
                (self.lead, self.rate) = ([0.0; 2], [if self.seen { -JOLT } else { 0.0 }, 0.0]);
            }
            self.at = under.at;
            self.fly(under, dt);
        } else {
            self.state = match self.state {
                State::Open(_) => match under.ground {
                    Some(ground) => State::Landed(0.0, ground, under.afloat),
                    None => State::Cut(0.0, under.velocity),
                },
                State::Cut(time, mut velocity) if time + dt < GONE => {
                    let slows = 1.0 - (-2.0 * dt).exp();
                    for (v, to) in velocity.iter_mut().zip([0.0, -SINKS, 0.0]) {
                        *v += (to - *v) * slows;
                    }
                    self.at = std::array::from_fn(|k| self.at[k] + velocity[k] * dt);
                    State::Cut(time + dt, velocity)
                }
                State::Landed(time, ground, afloat) if time + dt < HEAP_GONE => State::Landed(time + dt, ground, afloat),
                _ => State::Packed,
            };
        }
        self.seen = true;
    }

    /// Glides and turns with whoever hangs from it.
    fn fly(&mut self, under: &Under, dt: f64) {
        self.yaw += wrap(under.yaw - self.yaw) * (1.0 - (-COMES_ROUND * dt).exp());
        let velocity = [under.velocity[0], under.velocity[2]];
        let pull: [f64; 2] = std::array::from_fn(|k| (velocity[k] - self.follows[k]) * PULL_RATE);
        for (follows, pull) in self.follows.iter_mut().zip(pull) {
            *follows += pull / PULL_RATE * (1.0 - (-PULL_RATE * dt).exp());
        }
        // Ahead and to the right, as the wing faces.
        let along = |v: [f64; 2]| [-v[0] * self.yaw.sin() - v[1] * self.yaw.cos(), v[0] * self.yaw.cos() - v[1] * self.yaw.sin()];
        let (goes, pulled) = (along(velocity), along(pull));
        // A swing of its own as the air has it, slow and never quite the same.
        let gusts = [0.012 * (self.clock * 1.31).sin() + 0.008 * (self.clock * 2.17).sin(), 0.016 * (self.clock * 0.93).sin() + 0.008 * (self.clock * 1.79).sin()];
        let to: [f64; 2] = std::array::from_fn(|k| (goes[k] / f64::from(CHUTE_FORWARD) * TRIM + pulled[k] * LEADS).clamp(-LEADS_MOST, LEADS_MOST) + gusts[k]);
        let steps = (dt / 0.02).ceil().clamp(1.0, 20.0);
        let step = (dt / steps).min(0.05);
        for _ in 0..steps as usize {
            for ((lead, rate), to) in self.lead.iter_mut().zip(&mut self.rate).zip(to) {
                *rate += ((to - *lead) * SWING * SWING - 2.0 * DAMPING * SWING * *rate) * step;
                *lead += *rate * step;
            }
        }
    }

    /// Where the wing faces, radians (0 faces -z), while someone hangs from it.
    pub fn facing(&self) -> Option<f64> {
        matches!(self.state, State::Open(_)).then_some(self.yaw)
    }

    /// How far the wing leads ahead and to the right, radians: the body under it is turned by it about its harness.
    pub fn swing(&self) -> [f64; 2] {
        self.lead
    }

    /// Where it falls to the ground, x and z, metres, once landed under: a client that knows the ground there says
    /// how high it is (`lies_on`). None on water, where it floats.
    pub fn falls_to(&self) -> Option<[f64; 2]> {
        matches!(self.state, State::Landed(_, _, false)).then(|| self.behind())
    }

    pub fn lies_on(&mut self, height: f64) {
        if let State::Landed(_, ground, _) = &mut self.state {
            *ground = height;
        }
    }

    fn behind(&self) -> [f64; 2] {
        [self.at[0] + self.yaw.sin() * HEAP_BACK, self.at[2] + self.yaw.cos() * HEAP_BACK]
    }

    /// What is drawn of it, if anything.
    pub fn shown(&self) -> Option<Shown> {
        let half = self.yaw / 2.0;
        let about_y: Turn = [0.0, half.sin(), 0.0, half.cos()];
        // The wing faces -z: leading ahead tips its top to -z, and to the right to +x.
        let tipped = |ahead: f64, right: f64| times(times(about_y, about([1.0, 0.0, 0.0], -ahead)), about([0.0, 0.0, 1.0], -right));
        let [ahead, right] = self.lead;
        let comes = |since: f64| 1.0 - (1.0 - COMES_AT) * (-COMES_RATE * since).exp();
        Some(match self.state {
            State::Packed => return None,
            State::Open(time) => {
                let (part, since) = stage(time, &FILLS);
                let scale = if part == 0 { PACKED + (1.0 - PACKED) * (time / FILLS[0]).sqrt() } else { comes(since) };
                // The cloth breathes a little.
                let breath = 0.006 * (self.clock * 3.4).sin() + 0.003 * (self.clock * 7.9).sin();
                Shown { part, at: self.at, turn: tipped(ahead, right), scale: scale * (1.0 + breath) }
            }
            State::Cut(time, _) => {
                let (emptied, _) = stage(time, &EMPTIES);
                let left = 1.0 - ((time - EMPTIES[FULL - 1]) / (GONE - EMPTIES[FULL - 1])).clamp(0.0, 1.0);
                Shown { part: FULL - emptied, at: self.at, turn: tipped(ahead - 0.5 * time, right), scale: 0.3 + 0.7 * left }
            }
            State::Landed(time, ..) if time < FALLS => {
                let (emptied, _) = stage(time, &EMPTY_FALLING);
                let fallen = (time / FALLS).powi(2);
                Shown { part: FULL - emptied, at: self.at, turn: tipped(ahead * (1.0 - fallen) - FALLS_BACK * fallen, right * (1.0 - fallen)), scale: 1.0 }
            }
            State::Landed(time, ground, _) => {
                let sunk = ((time - HEAP_KEEPS) / (HEAP_GONE - HEAP_KEEPS)).clamp(0.0, 1.0);
                let [x, z] = self.behind();
                Shown { part: HEAP, at: [x, ground - HEAP_DEEP * sunk * sunk, z], turn: about_y, scale: comes(time - FALLS) }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    const DT: f64 = 1.0 / 60.0;

    fn hanging(yaw: f64, velocity: [f64; 3]) -> Under {
        Under { at: [0.0, 50.0, 0.0], yaw, velocity, hung: true, ground: None, afloat: false }
    }

    fn run(canopy: &mut Canopy, under: &Under, seconds: f64) -> Vec<Option<Shown>> {
        (0..(seconds / DT).round() as usize)
            .map(|_| {
                canopy.update(under, DT);
                canopy.shown()
            })
            .collect()
    }

    #[test]
    fn a_canopy_fills_through_its_stages_and_one_first_seen_open_is_whole_at_once() {
        let mut canopy = Canopy::default();
        assert_eq!(run(&mut canopy, &Under { hung: false, ..hanging(0.0, [0.0; 3]) }, 0.5).last(), Some(&None));
        let filling = run(&mut canopy, &hanging(0.0, [0.0, -5.0, 0.0]), 1.0);
        let parts: Vec<_> = filling.iter().map(|shown| shown.unwrap().part).collect();
        assert!(parts.is_sorted() && (0..STAGES).all(|stage| parts.contains(&stage)), "{parts:?}");
        assert!(filling[0].unwrap().scale < 0.5, "out of its pack it is small");
        let mut other = Canopy::default();
        other.update(&hanging(0.0, [0.0, -5.0, 0.0]), DT);
        assert_eq!(other.shown().unwrap().part, FULL);
    }

    /// Which way the wing is from the harness, a unit vector.
    fn up(canopy: &Canopy) -> [f64; 3] {
        rotate([0.0, 1.0, 0.0], canopy.shown().unwrap().turn)
    }

    #[test]
    fn the_wing_leads_a_glide_banks_into_a_turn_and_comes_round_after_the_look() {
        let mut canopy = Canopy::default();
        run(&mut canopy, &hanging(0.0, [0.0, -5.0, 0.0]), 2.0);
        // Speeding up to -z, where yaw 0 looks.
        run(&mut canopy, &hanging(0.0, [0.0, -5.0, -15.0]), 0.5);
        assert!(up(&canopy)[2] < -0.1, "{:?}", up(&canopy));
        // Turning left, to -x, where yaw a quarter of a turn looks.
        run(&mut canopy, &hanging(0.0, [0.0, -5.0, -15.0]), 6.0);
        for step in 0..60 {
            let yaw = f64::from(step) / 60.0 * PI / 2.0;
            canopy.update(&hanging(yaw, [-15.0 * yaw.sin(), -5.0, -15.0 * yaw.cos()]), DT);
        }
        assert!(canopy.swing()[1] < -0.1, "to its left: {:?}", canopy.swing());
        let facing = canopy.facing().unwrap();
        assert!((0.5..PI / 2.0 - 0.1).contains(&facing), "on its way round: {facing}");
    }

    #[test]
    fn landed_the_canopy_falls_behind_to_the_ground_and_is_gone_and_cut_it_is_left_where_it_was() {
        let mut canopy = Canopy::default();
        run(&mut canopy, &hanging(0.0, [0.0, -5.0, -10.0]), 2.0);
        let landed = Under { hung: false, ground: Some(48.6), ..hanging(0.0, [0.0; 3]) };
        let fell = run(&mut canopy, &landed, 3.0);
        let heap = fell.iter().flatten().find(|shown| shown.part == HEAP).expect("it lies on the ground");
        assert!(heap.at[2] > 3.0 && (heap.at[1] - 48.6).abs() < 1e-6, "{heap:?}");
        assert_eq!(fell.last(), Some(&None));

        let mut canopy = Canopy::default();
        run(&mut canopy, &hanging(0.0, [0.0, -5.0, 0.0]), 2.0);
        let cut = run(&mut canopy, &Under { hung: false, at: [0.0, 10.0, 0.0], ..hanging(0.0, [0.0, -30.0, 0.0]) }, 3.0);
        assert!(cut.iter().flatten().all(|shown| shown.at[1] > 25.0), "it does not fall with whoever cut it");
        assert_eq!(cut.last(), Some(&None));
    }
}
