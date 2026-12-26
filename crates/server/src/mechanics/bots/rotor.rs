//! A bot at the stick of a helicopter in a battle (GAME-MODES.md#the-battle). Nothing in the rotor model flies it for
//! its pilot, so the pilot works the stick, the lever and the pedals as a person does: it leans the helicopter the way it
//! wants to go, holds a height over whatever is below and ahead, and turns the nose along its way. The `Director`
//! tells it where to: to land somewhere, or to circle over a place with the door gun, which is on the right, towards it.

use super::crew::controls;
use super::*;
use crate::game::Vehicle;
use shared::vehicles::Rotorcraft;
use sim::CarPose;

/// How fast it flies from one place to another, m/s, and how high over what is below, metres.
const CRUISE: f32 = 32.0;
const HIGH: f32 = 45.0;
/// How far out it circles, metres, how fast, m/s, and how high over the ground there: low and quick, as what stands about hides it
/// from the guns further off and those near by have to follow it.
const CIRCLE: f32 = 60.0;
const CIRCLES_AT: f32 = 18.0;
const CIRCLES_HIGH: f32 = 30.0;
/// It keeps this far over whatever stands below or ahead, metres, and looks this far ahead for it, seconds of flight.
const CLEARANCE: f32 = 14.0;
const AHEAD: f32 = 4.0;
const LOOKS: usize = 4;
/// Straight up from the ground it goes until it is this high, metres, and is under way in full this much higher.
const LIFTS_OFF: f32 = 7.0;
const UNDER_WAY: f32 = 8.0;
/// How it slows for where it lands, m/s², and how steep it comes down there: metres of height for each metre left to go.
const SLOWS: f32 = 1.6;
const GLIDE: f32 = 0.3;
/// Within this of the spot, metres, it comes straight down, no faster than this, m/s, and gently at the last. Any faster
/// and it would sink into its own downwash.
const OVER_SPOT: f32 = 4.0;
const SINKS: f32 = 3.0;
const TOUCHES: f32 = 1.0;
/// Its skids are on the ground this near it, metres.
const DOWN: f32 = 0.35;
/// How fast it climbs and sinks on its way at most, m/s, and how fast for each metre it is off the height it wants.
const CLIMBS: f32 = 5.0;
const CLIMB_GAIN: f32 = 0.5;
/// How far it leans for each m/s it goes other than it wants to, and at most, radians, and how fast it leans over, rad/s for each radian
/// it is off that.
const LEAN_PER_SPEED: f32 = 0.06;
const LEAN: f32 = 0.32;
const LEAN_GAIN: f32 = 1.6;
/// How far it moves its lever for each m/s its climb is off what it wants.
const LEVER_GAIN: f32 = 0.15;
/// Hit, it swings away towards its own side for this long after, seconds, this fast, m/s: well out of reach of the guns there, as one
/// that turns back at the edge of it is lost sooner and fires less.
const SWINGS_OUT: f32 = 15.0;
const SWINGS_AT: f32 = 32.0;
/// It gives way to an aircraft it is about to meet by climbing or sinking this fast, m/s.
const GIVES_WAY: f32 = 4.0;
/// The middle of its circle is at least this far in from the edge of the world, metres.
const EDGE: f32 = CIRCLE + 90.0;

/// Where a helicopter's pilot is told to go.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Course {
    /// To stay on the ground where it is, or in the air to hold still there.
    #[default]
    Stays,
    /// To fly to a spot and set down on it.
    Lands([f32; 2]),
    /// To circle over a place; `home` is where its own side is, which it swings away towards when it is hit.
    Circles { over: [f32; 2], home: [f32; 2] },
}

/// What a helicopter's pilot is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flight {
    pub course: Course,
    /// Ticks left of swinging away from whoever hit it.
    pub swings: u32,
}

/// How high its middle is over where it lands with `left` metres to go, coming in, metres.
pub fn glide(left: f32) -> f32 {
    5.0 + (GLIDE * (left - OVER_SPOT)).clamp(0.0, HIGH - 5.0)
}

/// How high its skids are over the ground, metres.
pub fn skids_over(world: &World, kind: u8, pose: &CarPose) -> f32 {
    let [x, y, z] = pose.position;
    y - vehicle_def(kind).spec.half_extents[1] - ground(world, x, z)
}

/// The ground or the water at a spot, metres.
fn ground(world: &World, x: f32, z: f32) -> f32 {
    world.map.ground.height_at(x, z).max(world.physics.water_level(x, z).unwrap_or(f32::MIN))
}

/// The top of whatever stands at a spot, metres, but for vehicles: a roof or a tree, or else the ground.
fn top(world: &World, vid: u32, x: f32, z: f32) -> f32 {
    const FROM: f32 = 80.0;
    let floor = ground(world, x, z);
    match world.physics.cast_ray_hit([x, floor + FROM, z], [0.0, -1.0, 0.0], FROM, vid) {
        Some((down, None)) => floor + FROM - down,
        _ => floor,
    }
}

/// How it is to move: over the ground east and south, m/s, with this much of a turn in it, m/s², upwards, and which way its nose goes.
struct Wish {
    velocity: [f32; 2],
    turn: [f32; 2],
    climb: f32,
    yaw: f32,
}

/// The input of whoever is at the stick of helicopter `vid`.
pub(super) fn fly(world: &World, bot: &mut Bot, vid: u32, rotor: &Rotorcraft, pose: &CarPose, idle: InputFrame) -> InputFrame {
    let Some(kind) = world.entities.get::<Vehicle>(vid).map(|vehicle| vehicle.kind) else { return idle };
    let [x, _, z] = pose.position;
    let up = skids_over(world, kind, pose);
    let stands = up < DOWN && vec3::length(pose.velocity) < 1.0;
    let flight = &mut bot.flight;
    flight.swings = if bot.hit_from.take().is_some() { (SWINGS_OUT * TICK_RATE as f32) as u32 } else { flight.swings.saturating_sub(1) };
    // The lever right down, and it stands on its skids.
    let rests = InputFrame { yaw: to_mrad(pose.yaw()), collective: 0, ..idle };
    let wish = match flight.course {
        Course::Stays if stands => return rests,
        Course::Stays => Wish { velocity: [0.0; 2], turn: [0.0; 2], climb: 0.0, yaw: pose.yaw() },
        Course::Lands([to_x, to_z]) => {
            let (dx, dz) = (to_x - x, to_z - z);
            let left = dx.hypot(dz);
            if stands && left < 2.0 * OVER_SPOT {
                return rests;
            }
            if left < OVER_SPOT {
                let sinks = if up < 2.5 { TOUCHES } else { (up * 0.35).clamp(TOUCHES, SINKS) };
                Wish { velocity: [dx * 0.4, dz * 0.4], turn: [0.0; 2], climb: -sinks, yaw: pose.yaw() }
            } else {
                let speed = (2.0 * SLOWS * (left - OVER_SPOT * 0.5)).sqrt().min(CRUISE).min(1.0 + left * 0.4);
                let velocity = [dx / left * speed, dz / left * speed];
                // Down along the glide, but over whatever is still in the way.
                let floor = ground(world, to_x, to_z) + glide(left);
                let tops = highest(world, vid, pose, velocity, left);
                let high = floor.max(tops + CLEARANCE.min(5.0 + left * 0.2));
                // Near by it keeps the heading it came in on.
                let yaw = if left < 15.0 { pose.yaw() } else { (-dx).atan2(-dz) };
                on_the_way(world, vid, pose, up, [tops, high], Wish { velocity, turn: [0.0; 2], climb: 0.0, yaw })
            }
        }
        Course::Circles { over, home } => {
            let half = world.map.half_extent as f32 / 100.0;
            let [mx, mz] = over.map(|v| v.clamp(-(half - EDGE).max(0.0), (half - EDGE).max(0.0)));
            let (velocity, turn, high) = if flight.swings > 0 {
                let (dx, dz) = (home[0] - x, home[1] - z);
                let off = dx.hypot(dz).max(1.0);
                let speed = SWINGS_AT.min(off * 0.5);
                ([dx / off * speed, dz / off * speed], [0.0; 2], CIRCLES_HIGH)
            } else {
                let (dx, dz) = (mx - x, mz - z);
                let out = dx.hypot(dz).max(1.0);
                // Towards the middle, and along the circle the way the clock goes, which has the middle on the right.
                let (rx, rz) = (dx / out, dz / out);
                let (tx, tz) = (rz, -rx);
                let inward = ((out - CIRCLE) / CIRCLE * 1.5).clamp(-0.8, 1.0);
                let round = 1.0 - inward * inward;
                let speed = lerp(CIRCLES_AT, CRUISE, ((out - 1.3 * CIRCLE) / CIRCLE).clamp(0.0, 1.0));
                let (hx, hz) = (rx * inward + tx * round, rz * inward + tz * round);
                let length = hx.hypot(hz).max(1e-3);
                let pull = CIRCLES_AT * CIRCLES_AT / CIRCLE * round;
                ([hx / length * speed, hz / length * speed], [rx * pull, rz * pull], if speed > CIRCLES_AT + 4.0 { HIGH } else { CIRCLES_HIGH })
            };
            let tops = highest(world, vid, pose, velocity, f32::MAX);
            let high = (ground(world, x, z).max(ground(world, mx, mz)) + high).max(tops + CLEARANCE);
            let yaw = (-velocity[0]).atan2(-velocity[1]);
            on_the_way(world, vid, pose, up, [tops, high], Wish { velocity, turn, climb: 0.0, yaw })
        }
    };
    works(rotor, pose, &wish, idle)
}

/// The top of the highest thing under it and ahead of it as it goes at `velocity`, no further than `most` metres off.
fn highest(world: &World, vid: u32, pose: &CarPose, velocity: [f32; 2], most: f32) -> f32 {
    let [x, _, z] = pose.position;
    let speed = velocity[0].hypot(velocity[1]).max(0.1);
    // The way it goes now, and the way it wants to.
    let ways = [[pose.velocity[0], pose.velocity[2]], velocity];
    let ahead = ways.into_iter().flat_map(|[vx, vz]| (1..=LOOKS).map(move |n| [vx, vz].map(|v| v * (AHEAD * n as f32 / LOOKS as f32).min(most / speed))));
    ahead.fold(top(world, vid, x, z), |highest, [dx, dz]| highest.max(top(world, vid, x + dx, z + dz)))
}

/// `wish` with the climb that takes it to the height `high`, and no faster over the ground than it may go from here: straight
/// up off the ground at first, and hardly on at all towards something whose top, the highest of which is at `tops`, it is not over yet.
fn on_the_way(world: &World, vid: u32, pose: &CarPose, up: f32, [tops, high]: [f32; 2], wish: Wish) -> Wish {
    let y = pose.position[1];
    // Going ahead through clean air it may sink faster than from a hover.
    let sinks = lerp(SINKS, CLIMBS, ((pose.forward_speed - CIRCLES_AT * 0.5) / CIRCLES_AT).clamp(0.0, 1.0));
    let climb = match super::pilot::gives_way(world, vid, pose) {
        Some(pitch) => GIVES_WAY.copysign(pitch).max(-sinks),
        None => ((high - y) * CLIMB_GAIN).clamp(-sinks, CLIMBS),
    };
    // Coming in to land it is low with every right to be.
    let off = if high - y > 2.0 { ((up - LIFTS_OFF) / UNDER_WAY).clamp(0.0, 1.0) } else { 1.0 };
    let clear = ((y - tops - 1.5) / 3.0).clamp(if up > LIFTS_OFF { 0.1 } else { 0.0 }, 1.0);
    let share = off.min(clear);
    Wish { velocity: wish.velocity.map(|v| v * share), turn: wish.turn.map(|v| v * share), climb, yaw: if up < 3.0 { pose.yaw() } else { wish.yaw } }
}

/// The stick, the lever and the pedals that have the helicopter move as in `wish`: as it flies itself with nobody at the
/// controls (`sim`'s `hover_hold`), but on its way somewhere.
fn works(rotor: &Rotorcraft, pose: &CarPose, wish: &Wish, idle: InputFrame) -> InputFrame {
    let nose = pose.world_dir([0.0, 0.0, -1.0]);
    let right = pose.world_dir([1.0, 0.0, 0.0]);
    let flat = nose[0].hypot(nose[2]).max(1e-3);
    // Ahead on the level, and to the right of that.
    let (ax, az) = (nose[0] / flat, nose[2] / flat);
    let excess = [pose.velocity[0] - wish.velocity[0], pose.velocity[2] - wish.velocity[1]];
    let (ahead, aside) = (excess[0] * ax + excess[1] * az, -excess[0] * az + excess[1] * ax);
    let (pulls_ahead, pulls_aside) = (wish.turn[0] * ax + wish.turn[1] * az, -wish.turn[0] * az + wish.turn[1] * ax);
    let lean = |speed: f32, pull: f32| (speed * LEAN_PER_SPEED - pull / CAR_GRAVITY).clamp(-LEAN, LEAN);
    let nose_up = nose[1].clamp(-1.0, 1.0).asin();
    let right_up = right[1].clamp(-1.0, 1.0).asin();
    let pitching = (lean(ahead, pulls_ahead) - nose_up) * LEAN_GAIN;
    // Fast ahead it banks by itself to bring its way round to where its nose is to go, and wants no help with that.
    let along = pose.velocity[0] * ax + pose.velocity[2] * az;
    let by_itself = ((along - rotor.coordinate_speed) / rotor.coordinate_speed).clamp(0.0, 1.0);
    let rolling = (lean(aside, pulls_aside) - right_up) * LEAN_GAIN * (1.0 - by_itself);
    // Its climb and its sinking change the air its blades meet, which the lever has to make up for.
    let lever = rotor.hover_lever / pose.up_y.max(0.7) + wish.climb / rotor.pitch_flow + (wish.climb - pose.velocity[1]) * LEVER_GAIN;
    InputFrame { yaw: to_mrad(wish.yaw), collective: (lever.clamp(0.0, 1.0) * 255.0).round() as u8, ..controls(-pitching / rotor.pitch_rate, -rolling / rotor.roll_rate, false, idle) }
}
