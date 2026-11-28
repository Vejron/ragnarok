//! Disc golf: how a thrown disc flies, and when a basket's chains catch it. The server steps every
//! disc with `step` (`mechanics/projectiles.rs`), and the client draws the aiming arc from `path`
//! (through `sim-wasm`), so the arc is the flight. The world is whatever `cast` says it is: a ray
//! from a point along a unit direction, at most so far, gives how far it went and the normal of what
//! it met.
//!
//! A disc is a wing. The faster it goes along the ground the more of its weight the air carries, so it
//! flies far and flat and then drops; thrown hard a driver turns to the right, and every disc fades
//! to the left as it slows (a right-hander's backhand). The throw is made on golf's swing meter
//! (`crate::golf::Meter`): let go early it leaves tilted to the left, a hyzer, and late to the right,
//! an anhyzer; a mishit wobbles and falls short.

use crate::consts::*;
use crate::golf::Strike;
use crate::items::Disc;
use crate::vec3;

/// A disc in the air or on the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flight {
    pub position: [f32; 3],
    /// m/s; all zero once it lies still.
    pub velocity: [f32; 3],
    /// How it was let go: -1 a full hyzer (it bends left), 1 a full anhyzer (right), 0 flat.
    pub curve: f32,
    /// Mishit: it wobbles, so its wing carries little and the air drags it.
    pub wobbling: bool,
    /// It has met a trunk or a wall: it no longer flies, only falls.
    pub tumbling: bool,
}

/// What a disc met in a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Met {
    /// Nothing: it flew, or slid on.
    Nothing,
    /// It landed.
    Ground,
    /// A trunk, a wall or anything else too steep to land on: it bounced off, and now tumbles.
    Obstacle,
    /// It lies still.
    Rest,
}

/// The steepest a throw leaves the hand, up or down, radians.
const MAX_PITCH: f32 = 1.5;

/// Faster than this into the ground (m/s), a disc is landing on it, not sliding along it.
const LANDING: f32 = 1.0;

/// The unit direction of `yaw` and `pitch`, radians: yaw 0 faces -Z and a larger one turns left.
fn look(yaw: f32, pitch: f32) -> [f32; 3] {
    [-yaw.sin() * pitch.cos(), pitch.sin(), -yaw.cos() * pitch.cos()]
}

/// The throw of `disc` by someone whose eye is at `eye`, looking along `yaw` and `pitch`, as the meter
/// struck it (`strike`), thrown high with `high`, and `spray` radians off line by chance. It leaves
/// the hand below the eye and a little out along the throw, nearer if something is in the way.
#[allow(clippy::too_many_arguments)]
pub fn release(disc: &Disc, eye: [f32; 3], yaw: f32, pitch: f32, strike: Strike, high: bool, spray: f32, cast: &impl Fn([f32; 3], [f32; 3], f32) -> Option<(f32, [f32; 3])>) -> Flight {
    let loft = if high { disc.high_loft } else { disc.loft } * if strike.mishit { DISC_WOBBLE_LOFT } else { 1.0 };
    let dir = look(yaw + spray, (pitch + loft).clamp(-MAX_PITCH, MAX_PITCH));
    let hand = [eye[0], eye[1] - DISC_RELEASE_DROP, eye[2]];
    let reach = cast(hand, dir, DISC_MUZZLE + DISC_CONTACT).map_or(DISC_MUZZLE, |(t, _)| (t - DISC_CONTACT).max(0.0));
    Flight {
        position: vec3::along(hand, dir, reach),
        velocity: dir.map(|v| v * disc.speed * strike.power),
        curve: if strike.mishit { 0.0 } else { strike.curve },
        wobbling: strike.mishit,
        tumbling: false,
    }
}

/// Moves `flight` on by `dt` seconds and says what it met.
pub fn step(disc: &Disc, flight: &mut Flight, dt: f32, cast: &impl Fn([f32; 3], [f32; 3], f32) -> Option<(f32, [f32; 3])>) -> Met {
    if flight.velocity == [0.0; 3] {
        return Met::Rest;
    }
    let gravity = GRAVITY * DISC_GRAVITY_SCALE;
    let below = cast(flight.position, [0.0, -1.0, 0.0], 2.0 * DISC_CONTACT).filter(|(_, normal)| normal[1] > 0.5);
    let mut met = Met::Nothing;
    if let Some((t, normal)) = below {
        // On the ground: it slides, held back by its weight on it, until it lies still.
        flight.velocity[1] -= gravity * dt;
        let into = vec3::dot(flight.velocity, normal);
        if into < -LANDING {
            // It came down on it this step: a skid off what it had along the ground.
            flight.velocity = std::array::from_fn(|i| (flight.velocity[i] - into * normal[i]) * DISC_SKID);
            met = Met::Ground;
        } else if into < 0.0 {
            flight.velocity = std::array::from_fn(|i| flight.velocity[i] - into * normal[i]);
        }
        flight.position[1] += DISC_CONTACT - t;
        let speed = vec3::length(flight.velocity);
        let slowed = (speed - DISC_SLIDE * gravity * normal[1] * dt).max(0.0);
        let tipped = (1.0 - normal[1] * normal[1]).max(0.0).sqrt() > DISC_SLIDE * normal[1];
        if slowed < DISC_REST_SPEED && !tipped {
            flight.velocity = [0.0; 3];
            return Met::Rest;
        }
        flight.velocity = flight.velocity.map(|v| v * slowed / speed.max(1e-6));
    } else {
        // In the air: the wing carries its weight by the square of its speed along the ground.
        let level = flight.velocity[0].hypot(flight.velocity[2]);
        let speed = vec3::length(flight.velocity);
        let carried = if flight.tumbling { 0.0 } else { (level / disc.float).powi(2).min(DISC_LIFT_MAX) * if flight.wobbling { DISC_WOBBLE_LIFT } else { 1.0 } };
        flight.velocity[1] -= gravity * (1.0 - carried) * dt;
        let drag = disc.drag * if flight.wobbling { DISC_WOBBLE_DRAG } else { 1.0 };
        let kept = (1.0 - drag * speed * dt).max(0.0);
        flight.velocity = flight.velocity.map(|v| v * kept);
        if !flight.tumbling {
            // To its right for a positive rate: turning while it is fast, fading as it slows.
            let share = speed / disc.speed;
            let rate = DISC_HYZER * flight.curve + disc.turn * ((share - DISC_TURN_FROM) / (1.0 - DISC_TURN_FROM)).max(0.0) - disc.fade * ((DISC_TURN_FROM - share) / DISC_TURN_FROM).max(0.0);
            let (sin, cos) = (rate * dt).sin_cos();
            let [vx, _, vz] = flight.velocity;
            flight.velocity[0] = vx * cos - vz * sin;
            flight.velocity[2] = vz * cos + vx * sin;
        }
    }
    let mut remaining = dt;
    // It can meet a surface more than once in a tick in a corner; three is plenty.
    for _ in 0..3 {
        let speed = vec3::length(flight.velocity);
        if speed < 1e-4 {
            break;
        }
        let dir = flight.velocity.map(|v| v / speed);
        let step = speed * remaining;
        let Some((t, normal)) = cast(flight.position, dir, step + DISC_CONTACT) else {
            flight.position = vec3::along(flight.position, dir, step);
            break;
        };
        let travel = (t - DISC_CONTACT).clamp(0.0, step);
        flight.position = vec3::along(flight.position, dir, travel);
        let into = vec3::dot(flight.velocity, normal);
        if into >= 0.0 {
            flight.position = vec3::along(flight.position, dir, step - travel);
            break;
        }
        if normal[1] > 0.5 {
            // Down on the ground: no bounce to speak of, and a skid off what it had along it.
            let landing = below.is_none();
            let keep = if landing { DISC_SKID } else { 1.0 };
            flight.velocity = std::array::from_fn(|i| (flight.velocity[i] - into * normal[i]) * keep);
            if landing && met == Met::Nothing {
                met = Met::Ground;
            }
        } else {
            flight.velocity = std::array::from_fn(|i| (flight.velocity[i] - 2.0 * into * normal[i]) * DISC_KICK);
            flight.tumbling = true;
            met = Met::Obstacle;
        }
        remaining *= 1.0 - travel / step.max(1e-6);
    }
    met
}

/// The whole of `flight` from now until it lies still, goes into open water (`water` gives the
/// surface's height over a point, where there is any) or `DISC_PATH_TICKS` have passed: where it is
/// every `every` ticks and at its end, and how many of those points come before it first lands or
/// meets something.
pub fn path(
    disc: &Disc,
    mut flight: Flight,
    cast: &impl Fn([f32; 3], [f32; 3], f32) -> Option<(f32, [f32; 3])>,
    water: &impl Fn(f32, f32) -> Option<f32>,
    every: u32,
) -> (Vec<[f32; 3]>, usize) {
    let mut points = vec![flight.position];
    let mut flying = None;
    for tick in 1..=DISC_PATH_TICKS {
        let met = step(disc, &mut flight, TICK_DT, cast);
        let wet = water(flight.position[0], flight.position[2]).is_some_and(|level| flight.position[1] < level);
        let ended = met == Met::Rest || wet || flight.position[1] < KILL_Y || tick == DISC_PATH_TICKS;
        if met != Met::Nothing && flying.is_none() {
            flying = Some(points.len());
        }
        if ended || tick.is_multiple_of(every.max(1)) {
            points.push(flight.position);
        }
        if ended {
            break;
        }
    }
    let flying = flying.unwrap_or(points.len());
    (points, flying)
}

/// Whether a disc going from `from` to `to` in a step meets the chains of the basket standing on
/// `foot`: the upright drum between its tray and its band.
pub fn chains_meet(foot: [f32; 3], from: [f32; 3], to: [f32; 3]) -> bool {
    let (dx, dz) = (to[0] - from[0], to[2] - from[2]);
    let (rx, rz) = (foot[0] - from[0], foot[2] - from[2]);
    let span = dx * dx + dz * dz;
    // Where along the step it passes nearest the pole.
    let nearest = if span < 1e-9 { 1.0 } else { ((rx * dx + rz * dz) / span).clamp(0.0, 1.0) };
    [nearest, 1.0].into_iter().any(|t| {
        let at = [from[0] + dx * t, from[1] + (to[1] - from[1]) * t, from[2] + dz * t];
        let height = at[1] - foot[1];
        (at[0] - foot[0]).hypot(at[2] - foot[2]) < BASKET_CHAINS_RADIUS && (BASKET_TRAY..BASKET_CHAINS_TOP).contains(&height)
    })
}

/// Where a disc caught by the basket on `foot` comes to lie: in the tray, on the side it came in from
/// (it was flying along `velocity`).
pub fn caught_at(foot: [f32; 3], velocity: [f32; 3]) -> [f32; 3] {
    let level = velocity[0].hypot(velocity[2]).max(1e-6);
    let out = (BASKET_RADIUS - DISC_RADIUS) * 0.6;
    [foot[0] - velocity[0] / level * out, foot[1] + BASKET_TRAY + DISC_CONTACT, foot[2] - velocity[2] / level * out]
}

#[cfg(test)]
mod tests;
