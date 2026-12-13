//! A vehicle's gun rounds in flight, for both clients. The server never sends a machine gun's or an
//! autocannon's round: its gun counts them (`turret.shots`, `pintle.shots`, `arms.shots`), and a
//! client flies each one itself from the muzzle it draws, on the arc the server flies it on, at
//! `BULLET_SPEED` and falling as a hand gun's round does. Its arc is cast against the client's
//! physics once, as it is fired, so it is known from the start where it stops: on the first thing
//! it meets, where it sparks (unless it is an autocannon's, whose burst is a blast the server tells
//! of), or at the end of its gun's range. Only a round that hits something is told of (a `ShotEvent`
//! from its vehicle), and the round of that vehicle that is there is then cut short at that point. The Quest flies them in `quest/fire.rs`; the browser through `sim-wasm`'s
//! `Mounted` (`crates/sim-wasm/src/mounted.rs`), which `client/src/render/rounds.ts` draws.

use shared::consts::{BULLET_GRAVITY_SCALE, BULLET_SPEED, GRAVITY};
use shared::protocol::{WEAPON_AUTOCANNON, WEAPON_BLASTER};

/// How fast a round's fall grows, m/s².
const FALL: f32 = GRAVITY * BULLET_GRAVITY_SCALE;

/// How long each straight piece of a round's arc is that `arc` casts a ray along, seconds.
const ARC_STEP: f32 = 0.05;

/// The rounds flown at once at most: more are not drawn.
const MOST: usize = 512;

/// Of the rounds a gun counts between two frames, at most this many are fired, by both clients
/// (the browser's `MAX_ROUNDS` in `presenters/guns.ts`): more is a gap in the stream, such as a page
/// hidden for a while, not a burst.
pub const MOST_ROUNDS: u8 = 4;

/// How far from where the server says a round hit a round's arc may pass and still be that round,
/// metres, and how far from being abreast of it the round may be, seconds: the picture and the
/// server's word of the hit do not arrive together to the frame. A round that sparked where its own
/// arc stopped it is also kept this long, so that the server's word of the same hit sparks it no
/// second time.
const MISS: f64 = 1.5;
const EARLY: f32 = 0.15;

/// A round in flight.
#[derive(Clone, Copy, Debug)]
struct Round {
    /// What the client calls it: never 0.
    id: u32,
    /// The vehicle whose gun fired it.
    vehicle: u32,
    /// Where it left, metres, and the way it went, a unit vector.
    from: [f64; 3],
    heading: [f32; 3],
    /// How long it has flown, and how long it flies before it stops (at the first thing it meets, at
    /// the end of its gun's range, or where the server says it hit), seconds: summed in double
    /// precision, so that a flight of a whole number of frames ends on its last.
    flown: f64,
    time: f64,
    /// Whether it sparks where it stops.
    hit: bool,
    /// Whether the server has told of its hit: it stops where the server says, and that word is
    /// spent on it, so it is not kept as `Spent` when it stops, nor matched to a second hit.
    told: bool,
    bolt: bool,
}

/// A round as a frame draws it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flying {
    pub id: u32,
    /// Where it is, metres.
    pub position: [f64; 3],
    /// The way it is going, a unit vector.
    pub heading: [f32; 3],
    /// How far it has flown, metres.
    pub flown: f32,
    /// How fast it is going, m/s.
    pub speed: f32,
    /// Whether it is an Ion's bolt, not a bullet.
    pub bolt: bool,
}

/// A round that stopped in this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ended {
    pub id: u32,
    /// Where it stopped, metres.
    pub position: [f64; 3],
    /// The way it was going there, a unit vector.
    pub heading: [f32; 3],
    /// How far it flew, metres.
    pub flown: f32,
    /// How fast it was going there, m/s.
    pub speed: f32,
    /// Whether it is an Ion's bolt, not a bullet.
    pub bolt: bool,
    /// Whether it sparks there: it met something, not the end of its gun's range, water or an
    /// autocannon's burst.
    pub sparks: bool,
}

/// A round that stopped with a spark where its own arc met something, within the last `EARLY`
/// seconds, before the server told of its hit.
#[derive(Clone, Copy, Debug)]
struct Spent {
    vehicle: u32,
    /// Where it stopped, metres.
    at: [f64; 3],
    /// How long ago, seconds.
    age: f32,
}

/// Where a round that left `from` along `heading` is `t` seconds on, metres.
fn at(from: [f64; 3], heading: [f32; 3], t: f32) -> [f64; 3] {
    let run = BULLET_SPEED * t;
    [from[0] + f64::from(heading[0] * run), from[1] + f64::from(heading[1] * run - 0.5 * FALL * t * t), from[2] + f64::from(heading[2] * run)]
}

/// How fast a round that left along `heading` is going `t` seconds on, m/s, as a velocity.
fn velocity(heading: [f32; 3], t: f32) -> [f32; 3] {
    [heading[0] * BULLET_SPEED, heading[1] * BULLET_SPEED - FALL * t, heading[2] * BULLET_SPEED]
}

/// A velocity as the way it goes, a unit vector, and how fast, m/s.
fn heading_and_speed(velocity: [f32; 3]) -> ([f32; 3], f32) {
    let speed = velocity.iter().map(|v| v * v).sum::<f32>().sqrt();
    (velocity.map(|v| v / speed), speed)
}

/// How long a round from `from`, metres, along the unit `heading` flies before it meets something or
/// has gone `range` metres, seconds, and whether it met something. The arc is cast a straight piece of
/// `ARC_STEP` at a time: `cast` says how far along a ray from an origin, metres, along a unit
/// direction it meets something within a distance, metres, if it does.
pub fn arc(from: [f64; 3], heading: [f32; 3], range: f32, cast: impl Fn([f32; 3], [f32; 3], f32) -> Option<f32>) -> (f32, bool) {
    let end = range / BULLET_SPEED;
    let mut t = 0.0;
    while t < end {
        let next = end.min(t + ARC_STEP);
        let (a, b) = (at(from, heading, t), at(from, heading, next));
        let d: [f64; 3] = std::array::from_fn(|k| b[k] - a[k]);
        let length = d.iter().map(|c| c * c).sum::<f64>().sqrt();
        if length > 0.0
            && let Some(met) = cast(a.map(|c| c as f32), d.map(|c| (c / length) as f32), length as f32)
        {
            return (t + (next - t) * met / length as f32, true);
        }
        t += ARC_STEP;
    }
    (end, false)
}

/// Every mounted gun's rounds in flight, and those that sparked a moment ago.
#[derive(Default)]
pub struct Mounted {
    live: Vec<Round>,
    spent: Vec<Spent>,
    /// The id the last round fired was given.
    last: u32,
    /// The last `fly`'s answer, kept to be written over.
    flying: Vec<Flying>,
    ended: Vec<Ended>,
}

impl Mounted {
    /// `vehicle`'s gun fired a round from `from`, metres, along `heading`, a unit vector, that flies
    /// `range` metres unless it meets something in `physics` first (`Physics::cast_ray`, which passes
    /// through the firing vehicle, whether it is driven here or stands in for the server's). `weapon`
    /// is the gun's (`WEAPON_MG`, `WEAPON_BLASTER` for an Ion's bolt, `WEAPON_AUTOCANNON`, whose round
    /// stops on what it meets with no spark, its burst being a blast the server tells of). Its id, or
    /// none when it is not flown.
    pub fn fire(&mut self, physics: &sim::Physics, vehicle: u32, from: [f64; 3], heading: [f32; 3], range: f32, weapon: u8) -> Option<u32> {
        self.fire_with(vehicle, from, heading, range, weapon, |origin, direction, max| physics.cast_ray(origin, direction, max, vehicle))
    }

    /// `fire`, with `cast` for what the arc meets (as `arc` takes it). None for a gun with no range,
    /// when `MOST` are already in the air, or when the round meets something where it leaves (a muzzle
    /// inside a wall).
    pub fn fire_with(&mut self, vehicle: u32, from: [f64; 3], heading: [f32; 3], range: f32, weapon: u8, cast: impl Fn([f32; 3], [f32; 3], f32) -> Option<f32>) -> Option<u32> {
        if range <= 0.0 || self.live.len() >= MOST {
            return None;
        }
        let (time, met) = arc(from, heading, range, cast);
        if time <= 0.0 {
            return None;
        }
        self.last = self.last.checked_add(1).unwrap_or(1);
        let hit = met && weapon != WEAPON_AUTOCANNON;
        self.live.push(Round { id: self.last, vehicle, from, heading, flown: 0.0, time: f64::from(time), hit, told: false, bolt: weapon == WEAPON_BLASTER });
        Some(self.last)
    }

    /// The server says a round of `vehicle`'s hit at `point`, metres, where it `sparks` (not water, nor
    /// an autocannon's burst, which is a blast of its own). True when that is seen to already: a round
    /// of that vehicle's that sparked there a moment ago on its own arc, or one still on its way there,
    /// which now stops there and sparks as it arrives if it `sparks`. False when the caller is to
    /// spark there now: no round of that vehicle's is about there, or the one that is has already
    /// flown past the point, which ends where it is with no spark. A round already told of is not
    /// matched again, so each hit of a burst goes to a round of its own.
    pub fn struck(&mut self, vehicle: u32, point: [f64; 3], sparks: bool) -> bool {
        let near = |at: [f64; 3]| (0..3).map(|k| (at[k] - point[k]).powi(2)).sum::<f64>().sqrt() < MISS;
        if let Some(index) = self.spent.iter().position(|spent| spent.vehicle == vehicle && near(spent.at)) {
            self.spent.swap_remove(index);
            return true;
        }
        // Of a burst along one line every round passes the point: the one nearest it now is it.
        let mut best: Option<(usize, f64, f64)> = None;
        for (index, round) in self.live.iter().enumerate().filter(|(_, round)| round.vehicle == vehicle && !round.told) {
            let [dx, dy, dz] = round.heading;
            let across = dx.hypot(dz);
            // When it is abreast of the point, across the ground (or by its height, for a round
            // going straight up or down).
            let t = if across * BULLET_SPEED > 1.0 {
                ((point[0] - round.from[0]) * f64::from(dx) + (point[2] - round.from[2]) * f64::from(dz)) / f64::from(across * across * BULLET_SPEED)
            } else {
                (point[1] - round.from[1]) / f64::from(dy * BULLET_SPEED)
            };
            let off = (t - round.flown).abs();
            if t < 0.0 || off > f64::from(EARLY) || t > round.time + f64::from(1.0 / BULLET_SPEED) || !near(at(round.from, round.heading, t as f32)) {
                continue;
            }
            if best.is_none_or(|(_, least, _)| off < least) {
                best = Some((index, off, t));
            }
        }
        let Some((index, _, t)) = best else { return false };
        let round = &mut self.live[index];
        round.told = true;
        // Within a metre past the point it is still there; and one that stops within a metre short of
        // it, on what the client sees, stops there still.
        if t + f64::from(1.0 / BULLET_SPEED) >= round.flown {
            round.time = t.max(round.flown).min(round.time);
            round.hit = sparks;
            true
        } else {
            round.time = round.flown;
            round.hit = false;
            false
        }
    }

    /// Flies every round on `seconds` after the frame before: those still in the air, and those that
    /// stopped in this frame, at the end of their flight. Valid until the next call.
    pub fn fly(&mut self, seconds: f32) -> (&[Flying], &[Ended]) {
        let (flying, ended, spent) = (&mut self.flying, &mut self.ended, &mut self.spent);
        flying.clear();
        ended.clear();
        spent.retain_mut(|spent| {
            spent.age += seconds;
            spent.age <= EARLY
        });
        self.live.retain_mut(|round| {
            round.flown = round.time.min(round.flown + f64::from(seconds));
            let t = round.flown as f32;
            let position = at(round.from, round.heading, t);
            let (heading, speed) = heading_and_speed(velocity(round.heading, t));
            let flown = t * BULLET_SPEED;
            if round.flown < round.time {
                flying.push(Flying { id: round.id, position, heading, flown, speed, bolt: round.bolt });
                return true;
            }
            ended.push(Ended { id: round.id, position, heading, flown, speed, bolt: round.bolt, sparks: round.hit });
            // A round stopped where the server said has spent its word already.
            if round.hit && !round.told {
                spent.push(Spent { vehicle: round.vehicle, at: position, age: 0.0 });
            }
            false
        });
        (&self.flying, &self.ended)
    }

    /// How many rounds are in the air.
    pub fn len(&self) -> usize {
        self.live.len()
    }

    /// Whether no round is in the air.
    pub fn is_empty(&self) -> bool {
        self.live.is_empty()
    }

    /// Forgets every round: a new session.
    pub fn clear(&mut self) {
        self.live.clear();
        self.spent.clear();
        self.flying.clear();
        self.ended.clear();
    }
}

#[cfg(test)]
mod tests;
