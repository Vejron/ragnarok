//! A mortar's gunner (`Aim::Lob`: the AMV's): it fires over everything at whoever its side has in sight, from far
//! behind them. It sees nobody itself. It lays the tube by its elevation, as a person does from above
//! (`BUTTON_ALT`), and fires a pair at a time with a long pause between, the first pair wide and the next closer,
//! so that whoever is on foot has time to get away. One told to shell a place (`Bot::fires_on`) does so with nobody in sight as well, a pair
//! here and a pair there all over it.

use super::crew::{enemy_of, lobs};
use super::*;
use crate::game::{Mounts, Vehicle};
use crate::mechanics::combat::position_of;
use crate::mechanics::gunnery::{angles, pivot};
use shared::mounts::{Aim as Turning, Dial, Fire, MountDef};
use shared::protocol::{DAMAGE_TURRET, TURRET_GONE};
use shared::quant::wrap_angle;
use sim::CarPose;

/// It fires only standing as good as still, m/s.
const STANDS: f32 = 0.5;
/// Nobody of its own side may be this near where the bombs come down, metres: a little outside their burst and how wide they go.
const SPARES: f32 = 18.0;
/// It leaves alone what moves faster than this, m/s: it would be elsewhere when the bombs land.
const TOO_FAST: f32 = 7.0;
/// How it weighs one mark against another, as points off: someone on foot, each m/s it moves, and for it each other
/// enemy within `TOGETHER` metres and being the one it fires at already.
const ON_FOOT: f32 = 60.0;
const MOVING: f32 = 12.0;
const COMPANY: f32 = 20.0;
const TOGETHER: f32 = 10.0;
const KEEPS: f32 = 45.0;
/// And for a person's vehicle (`battle::favour`).
const PERSONS: f32 = 60.0;
/// How far from the mark each pair in turn comes down, metres, at skill 0.5.
const WIDE: [f32; 4] = [12.0, 7.0, 4.0, 2.5];
/// How long the word of a new mark takes to reach it, seconds, and its pause after a pair.
const WORD: [f32; 2] = [2.0, 3.5];
const PAUSE: [f32; 2] = [9.0, 13.0];
const PAIR: u32 = 2;
/// It fires once the tube lies within this of where it wants it, radians.
const LAID: f32 = 0.006;
/// The way out of the tube must be clear this far, metres.
const CLEAR: f32 = 30.0;

/// One tick of mortar gunner `id` in vehicle `vid`, at mount `def`.
pub(super) fn lob(world: &mut World, id: u32, bot: &mut Bot, vid: u32, def: &MountDef, pose: &CarPose, idle: InputFrame) -> InputFrame {
    let (Turning::Lob { dial, .. }, Fire::Shell { speed, length, .. }) = (def.aim, def.fire) else { return idle };
    // At rest the tubes stay where the hull points.
    let rest = InputFrame { yaw: to_mrad(pose.yaw()), pitch: to_mrad(dial.pitch(dial.start)), buttons: BUTTON_ALT, ..idle };
    bot.hit_from = None;
    let Some(turret) = world.entities.get::<Mounts>(vid).and_then(Mounts::turret).copied() else { return rest };
    if world.entities.get::<Vehicle>(vid).is_none_or(|vehicle| vehicle.damage[DAMAGE_TURRET] == TURRET_GONE) || vec3::length(pose.velocity) > STANDS {
        (bot.mode, bot.sight.sees) = (BotMode::Patrol, false);
        return rest;
    }
    let on = pose.world_point(pivot(def.muzzle, &turret, turret.yaw));
    if (world.tick + id).is_multiple_of(LOOK_EVERY) {
        let current = bot.sight.target.filter(|_| bot.sight.sees);
        match mark(world, id, on, &dial, speed, current) {
            Some((target, at)) => {
                if current != Some(target) {
                    tracing::debug!(bot = id, target, "mortar gunner is told of someone");
                    (bot.aim.react, bot.aim.walked, bot.aim.burst) = (ticks_between(world, WORD), 0, 0);
                    bot.aim.error = wide(world, bot);
                }
                (bot.mode, bot.sight.sees, bot.sight.target) = (BotMode::Pursue, true, Some(target));
                (bot.sight.last_seen, bot.sight.seen_tick) = (at, world.tick);
                bot.mode_left = SEARCH_TICKS;
            }
            None => match bot.fires_on {
                Some(([x, z], radius)) => {
                    let begins = !bot.sight.sees || bot.sight.target.is_some();
                    if begins {
                        (bot.aim.react, bot.aim.burst) = (ticks_between(world, WORD), 0);
                    }
                    let friends = |[off_x, off_z]: [f32; 2]| world.entities.all::<Player>().any(|(other, _)| world.entities.alive(other) && same_team(world, id, other) && position_of(world, other).is_some_and(|there| (there[0] - x - off_x).hypot(there[2] - z - off_z) < SPARES));
                    let near = friends(bot.aim.error);
                    (bot.mode, bot.sight.sees, bot.sight.target) = (BotMode::Pursue, true, None);
                    (bot.sight.last_seen, bot.sight.seen_tick) = ([x, world.map.ground.height_at(x, z), z], world.tick);
                    if begins || near {
                        bot.aim.error = about(world, radius);
                    }
                    bot.mode_left = SEARCH_TICKS;
                }
                None => (bot.mode, bot.sight.sees) = (BotMode::Patrol, false),
            },
        }
    }
    bot.aim.pause = bot.aim.pause.saturating_sub(1);
    if !bot.sight.sees {
        return rest;
    }
    bot.aim.react = bot.aim.react.saturating_sub(1);
    let [x, y, z] = bot.sight.last_seen;
    let mark = [x + bot.aim.error[0], y, z + bot.aim.error[1]];
    let Some(dir) = high(on, mark, speed, length) else { return rest };
    // `Gunnery` turns the mount by the hull's heading alone, so what the hull leans is taken off here.
    let (yaw, pitch) = angles(pose.local_dir(dir));
    let (flattest, steepest) = dial.pitches();
    let laid = wrap_angle(turret.yaw - yaw).abs() < LAID && (turret.pitch - pitch).abs() < LAID && (flattest..=steepest).contains(&pitch);
    let mut buttons = BUTTON_ALT;
    if laid && bot.aim.react == 0 && bot.aim.pause == 0 && turret.cooldown == 0 && turret.ammo > 0 && world.physics.cast_ray(on, dir, CLEAR, vid).is_none() {
        buttons |= BUTTON_FIRE;
        if bot.aim.burst == 0 {
            bot.aim.burst = PAIR;
        }
        bot.aim.burst -= 1;
        if bot.aim.burst == 0 {
            bot.aim.pause = ticks_between(world, PAUSE);
            bot.aim.walked += 1;
            bot.aim.error = match bot.fires_on.filter(|_| bot.sight.target.is_none()) {
                Some((_, radius)) => about(world, radius),
                None => wide(world, bot),
            };
        }
    }
    InputFrame { yaw: to_mrad(wrap_angle(yaw + pose.yaw())), pitch: to_mrad(pitch), buttons, ..idle }
}

/// How far off the mark the next pair comes down, metres east and south.
fn wide(world: &mut World, bot: &Bot) -> [f32; 2] {
    let off = WIDE[(bot.aim.walked as usize).min(WIDE.len() - 1)] * (1.5 - bot.aim.skill) * (0.6 + 0.4 * world.rng.next_f64() as f32);
    let turn = world.rng.next_f64() as f32 * TAU;
    [off * turn.cos(), off * turn.sin()]
}

/// Somewhere in a place `radius` metres wide, metres east and south of its middle.
fn about(world: &mut World, radius: f32) -> [f32; 2] {
    let (off, turn) = (radius * 0.8 * (world.rng.next_f64() as f32).sqrt(), world.rng.next_f64() as f32 * TAU);
    [off * turn.cos(), off * turn.sin()]
}

/// The way a bomb leaves a tube `length` metres long on a mount at `on` to come down on `to` at `speed` by the
/// steeper of its two arcs. `None` when it is out of reach.
fn high(on: [f32; 3], to: [f32; 3], speed: f32, length: f32) -> Option<[f32; 3]> {
    let across = distance_2d(on, to);
    if across < 1.0 {
        return None;
    }
    let mut pitch = PI / 3.0;
    // The muzzle is a tube's length out, and moves as the tube rises.
    for _ in 0..4 {
        let (out, up) = (across - pitch.cos() * length, to[1] - on[1] - pitch.sin() * length);
        let v2 = speed * speed;
        let root = v2 * v2 - GRAVITY * (GRAVITY * out * out + 2.0 * up * v2);
        if root < 0.0 {
            return None;
        }
        pitch = ((v2 + root.sqrt()) / (GRAVITY * out.max(0.1))).atan();
    }
    let (sin, cos) = pitch.sin_cos();
    Some([(to[0] - on[0]) / across * cos, sin, (to[2] - on[2]) / across * cos])
}

/// Whom someone of `id`'s side, other than `id`, has in sight.
pub(super) fn known(world: &World, id: u32) -> Vec<u32> {
    let mut seen: Vec<u32> = world
        .entities
        .all::<Bot>()
        .filter(|&(spotter, bot)| spotter != id && bot.sight.sees && same_team(world, id, spotter) && world.entities.alive(spotter))
        // Not whom another mortar only fires at.
        .filter(|&(spotter, _)| !world.entities.get::<Player>(spotter).and_then(|player| player.seat).and_then(|seat| world.entities.get::<Vehicle>(seat.vehicle)).is_some_and(|vehicle| lobs(vehicle.kind)))
        .filter_map(|(_, bot)| bot.sight.target)
        .collect();
    seen.sort_unstable();
    seen.dedup();
    seen
}

/// The best mark for the mortar of gunner `id` at `on`: an enemy on the ground whom someone of its side has in sight, and
/// where they will be when the bombs land; `current` is the one it fires at.
fn mark(world: &World, id: u32, on: [f32; 3], dial: &Dial, speed: f32, current: Option<u32>) -> Option<(u32, [f32; 3])> {
    let marks: Vec<(u32, [f32; 3], f32, bool)> = known(world, id)
        .into_iter()
        .filter_map(|target| {
            let player = world.entities.get::<Player>(target).filter(|player| enemy_of(world, id, target, player))?;
            let at = position_of(world, target)?;
            let ground = [at[0], world.map.ground.height_at(at[0], at[2]), at[2]];
            let Some(ridden) = player.seat.filter(|seat| !seat.remote).map(|seat| seat.vehicle) else { return Some((target, ground, 0.0, true)) };
            if vehicle_def(world.entities.get::<Vehicle>(ridden)?.kind).body.flies {
                return None;
            }
            let pose = world.physics.car_pose(ridden)?;
            let pace = pose.velocity[0].hypot(pose.velocity[2]);
            if pace > TOO_FAST {
                return None;
            }
            // Up for as long as a lob of that range takes to come down.
            let flight = 2.0 * speed * dial.pitch(distance_2d(on, ground)).sin() / GRAVITY;
            let (x, z) = (at[0] + pose.velocity[0] * flight, at[2] + pose.velocity[2] * flight);
            Some((target, [x, world.map.ground.height_at(x, z), z], pace, false))
        })
        .filter(|(_, at, ..)| (dial.min + 5.0..dial.max - 5.0).contains(&distance_2d(on, *at)))
        .collect();
    let friends: Vec<[f32; 3]> = world.entities.all::<Player>().filter(|&(other, _)| world.entities.alive(other) && same_team(world, id, other)).filter_map(|(other, _)| position_of(world, other)).collect();
    let points = |&(target, at, pace, on_foot): &(u32, [f32; 3], f32, bool)| {
        let company = marks.iter().filter(|other| other.0 != target && distance_2d(other.1, at) < TOGETHER).count().min(3);
        let persons = world.entities.get::<Player>(target).and_then(|player| player.seat).is_some_and(|seat| crate::battle::favour::favoured(world, seat.vehicle));
        pace * MOVING + if persons { PERSONS } else { 0.0 } + if on_foot { ON_FOOT } else { 0.0 } - company as f32 * COMPANY - if current == Some(target) { KEEPS } else { 0.0 }
    };
    marks.iter().filter(|(_, at, ..)| friends.iter().all(|&friend| distance_2d(friend, *at) > SPARES)).min_by(|a, b| points(a).total_cmp(&points(b))).map(|&(target, at, ..)| (target, at))
}
