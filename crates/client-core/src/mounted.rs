//! A vehicle's gun rounds in flight. The server never sends a machine gun's or an autocannon's
//! round: its gun counts them (`turret.shots`, `pintle.shots`, `arms.shots`), and a client flies
//! each one itself from the muzzle it draws, on the arc the server flies it on, at `BULLET_SPEED`
//! and falling as a hand gun's round does. Only a round that hits something is told of (a
//! `ShotEvent` from its vehicle), and the round nearest there is then cut short. This is the
//! browser's `render/rounds.ts`.

use shared::consts::{BULLET_GRAVITY_SCALE, BULLET_SPEED, GRAVITY};

/// How fast a round's fall grows, m/s².
const FALL: f32 = GRAVITY * BULLET_GRAVITY_SCALE;

/// The rounds flown at once at most: more are not drawn.
const MOST: usize = 512;

/// How far from where the server says a round hit a round's arc may pass and still be that round,
/// metres, and how far from being abreast of it the round may be, seconds: the picture and the
/// server's word of the hit do not arrive together to the frame.
const MISS: f64 = 1.5;
const EARLY: f32 = 0.15;

/// A round in flight.
#[derive(Clone, Copy, Debug)]
struct Round {
    /// The vehicle whose gun fired it.
    vehicle: u32,
    /// Where it left, metres, and the way it went, a unit vector.
    from: [f64; 3],
    heading: [f32; 3],
    /// How long it has flown and how long it flies before its gun's range runs out, seconds.
    flown: f32,
    time: f32,
    bolt: bool,
}

/// A round as a frame draws it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flying {
    /// Where it is, metres.
    pub position: [f64; 3],
    /// The way it is going, a unit vector.
    pub heading: [f32; 3],
    /// How far it has flown, metres.
    pub flown: f32,
    /// Whether it is an Ion's bolt, not a bullet.
    pub bolt: bool,
}

/// Where a round that left `from` along `heading` is `t` seconds on, metres.
fn at(from: [f64; 3], heading: [f32; 3], t: f32) -> [f64; 3] {
    let run = BULLET_SPEED * t;
    [from[0] + f64::from(heading[0] * run), from[1] + f64::from(heading[1] * run - 0.5 * FALL * t * t), from[2] + f64::from(heading[2] * run)]
}

/// Every mounted gun's rounds in flight.
#[derive(Default)]
pub struct Mounted {
    live: Vec<Round>,
}

impl Mounted {
    /// `vehicle`'s gun fired a round from `from`, metres, along `heading`, a unit vector, that
    /// flies `range` metres; a `bolt` is an Ion's.
    pub fn fire(&mut self, vehicle: u32, from: [f64; 3], heading: [f32; 3], range: f32, bolt: bool) {
        if range > 0.0 && self.live.len() < MOST {
            self.live.push(Round { vehicle, from, heading, flown: 0.0, time: range / BULLET_SPEED, bolt });
        }
    }

    /// The server says a round of `vehicle`'s hit at `at`, metres: the round that is about there
    /// now, if there is one, is gone. Says whether one was.
    pub fn struck(&mut self, vehicle: u32, point: [f64; 3]) -> bool {
        // Of a burst along one line every round passes the point: the one nearest it now is it.
        let mut best: Option<(usize, f32)> = None;
        for (index, round) in self.live.iter().enumerate().filter(|(_, round)| round.vehicle == vehicle) {
            let [dx, dy, dz] = round.heading;
            let across = dx.hypot(dz);
            // When it is abreast of the point, across the ground (or by its height, for a round
            // going straight up or down).
            let t = if across * BULLET_SPEED > 1.0 {
                (((point[0] - round.from[0]) * f64::from(dx) + (point[2] - round.from[2]) * f64::from(dz)) / f64::from(across * across * BULLET_SPEED)) as f32
            } else {
                ((point[1] - round.from[1]) / f64::from(dy * BULLET_SPEED)) as f32
            };
            if t < 0.0 || (t - round.flown).abs() > EARLY {
                continue;
            }
            let on = at(round.from, round.heading, t);
            let miss = (0..3).map(|k| (on[k] - point[k]).powi(2)).sum::<f64>().sqrt();
            let off = (t - round.flown).abs();
            if miss < MISS && best.is_none_or(|(_, least)| off < least) {
                best = Some((index, off));
            }
        }
        best.map(|(index, _)| self.live.swap_remove(index)).is_some()
    }

    /// The rounds in the air `seconds` after the frame before. One past its gun's range is gone,
    /// and so is one that met the world on its way from where it was to where it is, both metres,
    /// which `met` says.
    pub fn fly(&mut self, seconds: f32, met: impl Fn([f64; 3], [f64; 3]) -> bool) -> Vec<Flying> {
        let mut flying = Vec::new();
        self.live.retain_mut(|round| {
            let before = at(round.from, round.heading, round.flown);
            round.flown += seconds;
            if round.flown >= round.time {
                return false;
            }
            let position = at(round.from, round.heading, round.flown);
            if seconds > 0.0 && met(before, position) {
                return false;
            }
            let [vx, vy, vz] = [round.heading[0] * BULLET_SPEED, round.heading[1] * BULLET_SPEED - FALL * round.flown, round.heading[2] * BULLET_SPEED];
            let speed = (vx * vx + vy * vy + vz * vz).sqrt();
            flying.push(Flying { position, heading: [vx / speed, vy / speed, vz / speed], flown: round.flown * BULLET_SPEED, bolt: round.bolt });
            true
        });
        flying
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO_GROUND: fn([f64; 3], [f64; 3]) -> bool = |_, _| false;
    const NORTH: [f32; 3] = [0.0, 0.0, -1.0];

    #[test]
    fn a_round_flies_from_its_muzzle_at_a_bullets_speed_and_falls() {
        let mut mounted = Mounted::default();
        mounted.fire(7, [0.0, 2.0, 0.0], NORTH, 400.0, false);
        let flying = mounted.fly(0.5, NO_GROUND);
        let [x, y, z] = flying[0].position;
        assert!(x.abs() < 1e-6 && (z + f64::from(BULLET_SPEED) * 0.5).abs() < 1e-3, "half a second along -z: {x}, {z}");
        assert!((y - (2.0 - 0.5 * f64::from(FALL) * 0.25)).abs() < 1e-4, "it has fallen: {y}");
        assert!(flying[0].heading[2] < -0.99 && flying[0].heading[1] < 0.0, "it heads the way it goes, a little down");
        assert!((flying[0].flown - BULLET_SPEED * 0.5).abs() < 1e-3);
    }

    #[test]
    fn a_round_is_gone_at_the_end_of_its_guns_range_and_where_it_meets_the_world() {
        let mut mounted = Mounted::default();
        mounted.fire(7, [0.0, 2.0, 0.0], NORTH, 400.0, false);
        assert_eq!(mounted.fly(399.0 / BULLET_SPEED, NO_GROUND).len(), 1);
        assert!(mounted.fly(2.0 / BULLET_SPEED, NO_GROUND).is_empty(), "past 400 m");
        mounted.fire(7, [0.0, 2.0, 0.0], [0.0, -0.6, -0.8], 400.0, false);
        let ground = |_: [f64; 3], to: [f64; 3]| to[1] < 0.0;
        assert_eq!(mounted.fly(0.005, ground).len(), 1, "still over the ground");
        assert!(mounted.fly(0.02, ground).is_empty(), "it went into the ground");
    }

    #[test]
    fn a_hit_takes_the_round_of_that_vehicle_that_is_there_and_no_other() {
        let mut mounted = Mounted::default();
        // Three rounds of one gun a tenth of a second apart, and another vehicle's beside them.
        for _ in 0..3 {
            mounted.fire(7, [0.0, 2.0, 0.0], NORTH, 400.0, true);
            mounted.fly(0.1, NO_GROUND);
        }
        mounted.fire(8, [0.5, 2.0, 0.0], NORTH, 400.0, false);
        mounted.fly(0.2, NO_GROUND);
        // The middle round is 0.4 s out.
        let point = at([0.0, 2.0, 0.0], NORTH, 0.4);
        assert!(!mounted.struck(9, point), "a vehicle with no round in the air");
        assert!(!mounted.struck(7, [30.0, 2.0, point[2]]), "nowhere near its line");
        assert!(mounted.struck(7, point));
        let left: Vec<f32> = mounted.fly(0.0, NO_GROUND).iter().map(|round| round.flown / BULLET_SPEED).collect();
        assert_eq!(left.len(), 3);
        assert!(left.iter().all(|t| (t - 0.4).abs() > 0.05), "the round that was there is the one gone: {left:?}");
    }
}
