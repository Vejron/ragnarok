//! A bot at the stick of a plane in a battle (GAME-MODES.md#the-battle). The plane flies itself towards where its
//! pilot looks (`sim`'s autopilot), as it does for a person, so all there is to decide is where to
//! look, how much throttle to give and when to fire: it circles over the ground its side is fighting
//! for, comes down with its cannon on someone in the open or flies over armour to bomb it, and climbs away
//! to come round again.

use super::crew::{controls, enemy_of};
use super::*;
use crate::game::{Mounts, Vehicle};
use crate::mechanics::combat::position_of;
use shared::mounts::Fire;
use sim::CarPose;

/// How far out it circles, metres, and how high over the highest ground round there: one of `LEVELS`
/// heights this far apart, so that those over the same ground pass over and under each other.
const CIRCLE: f32 = 260.0;
const CRUISE: f32 = 65.0;
const LEVELS: u32 = 6;
const LEVEL: f32 = 12.0;
/// It gives way to another aircraft that would pass within this of it, metres, in the next few seconds:
/// the upper of the two goes over, and the lower under, this steep, radians.
const PASSES: f32 = 22.0;
const GIVES_WAY_FOR: f32 = 3.0;
const GIVES_WAY: f32 = 0.35;
/// Lower than this over the ground, metres, it only ever goes over.
const LOW: f32 = 55.0;
/// It looks for someone within this of the middle of its circle, metres, once this far from them, and
/// goes in on them if its nose is within this of the way there, radians.
const HUNTS: f32 = 200.0;
const RUN_FROM: f32 = 220.0;
const RUN_WITHIN: f32 = 1.0;
/// The same for armour to bomb, which it turns in on from its circle, with the fighting out to its side.
const BOMB_HUNTS: f32 = 280.0;
const BOMB_RUN_WITHIN: f32 = 1.7;
/// It breaks off this near its target, or this low over the ground, metres, and climbs away this steep
/// for this long, radians and seconds.
const BREAK_NEAR: f32 = 110.0;
const BREAK_LOW: f32 = 28.0;
const CLIMB: f32 = 0.5;
const CLIMB_STEEPEST: f32 = 0.75;
const CLIMB_FOR: f32 = 4.0;
/// How far its cannon are fired from, metres, and how near the nose must be to the mark, radians.
const FIRES_WITHIN: f32 = 380.0;
const ON_THE_MARK: f32 = 0.045;
/// A bomb is let go as the place it would land passes the target, within this of it to the side and along the way, metres,
/// and a run over armour is over this near above it.
const BOMB_ASIDE: f32 = 6.0;
const BOMB_ALONG: f32 = 2.0;
const PASSED: f32 = 14.0;
/// It flies over armour this high to bomb it, metres, a little lower or higher as it can.
const BOMBS_FROM: f32 = 50.0;
/// It looks this far ahead for ground and buildings, seconds of flight, and wants to clear them by this, metres.
const AHEAD: f32 = 4.0;
const CLEARANCE: f32 = 25.0;
/// The middle of its circle is at least this far in from the edge of the world, metres, and heading out
/// nearer to the edge than the second it turns back.
const EDGE: f32 = CIRCLE + 80.0;
const TURNS_BACK: f32 = 190.0;
/// One sent to bomb a place flies over it this high, metres, each of `LEVELS` a little higher than the next, and lets a stick of so many bombs go on
/// each run, the second of them on its mark, if it comes this near over that to one side, metres.
const RAIDS_FROM: f32 = 75.0;
const RAIDS_APART: f32 = 7.0;
const STICK: f32 = 4.0;
const STICK_ASIDE: f32 = 5.0;
/// Its mark is whoever of the enemy within this of the place has the most of them within `CROWD` metres, a vehicle counting for as many as
/// `VEHICLE` on foot, and none of its own side within `SPARES`.
const MARKS: f32 = 110.0;
const CROWD: f32 = 9.0;
const VEHICLE: usize = 4;
const SPARES: f32 = 22.0;
/// An aircraft slower than this stands or taxies, m/s.
const FLIES_AT: f32 = 10.0;
/// It goes on straight over its mark until it is this far past it, metres, before it turns round for the next stick.
const COMES_ROUND: f32 = 430.0;
/// How long it goes after one target at most, seconds, and after armour, which it has to line up on.
const RUN_FOR: f32 = 12.0;
const BOMB_RUN_FOR: f32 = 20.0;
/// How long after one bomb it goes in with the next, seconds: with four on the rack it could drop them all in a row.
const NEXT_BOMB: f32 = 30.0;

/// What a pilot is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sortie {
    /// Whom it is coming down on, if anyone.
    pub target: Option<u32>,
    /// Ticks left of that, or of the climb away from it.
    pub left: u32,
    /// Which way round it circles: +1 or -1, set as it breaks off.
    pub turn: f32,
    /// Ticks until it bombs again.
    pub spares: u32,
    /// Whether it is on its way out from the place it bombs, to come round again.
    pub away: bool,
}

/// The angle between two directions, radians.
fn angle(a: [f32; 3], b: [f32; 3]) -> f32 {
    (vec3::dot(a, b) / (vec3::length(a) * vec3::length(b)).max(1e-6)).clamp(-1.0, 1.0).acos()
}

/// The pitch, radians, that keeps the plane clear of what is ahead of it, if it has to climb for that.
pub(super) fn pulls_up(world: &World, vid: u32, pose: &CarPose) -> Option<f32> {
    let [x, y, z] = pose.position;
    let v = pose.velocity;
    let speed = vec3::length(v).max(1.0);
    let low = (1..=8).any(|n| {
        let t = AHEAD * n as f32 / 8.0;
        let (px, pz) = (x + v[0] * t, z + v[2] * t);
        // What is far ahead may be flown at for a while yet: only near by is all the clearance wanted.
        let sinks = y + v[1] * t.min(1.8);
        sinks - world.map.ground.height_at(px, pz).max(world.physics.water_level(px, pz).unwrap_or(f32::MIN)) < CLEARANCE * (1.0 - 0.5 * t / AHEAD)
    });
    let blocked = world.physics.cast_ray(pose.position, v.map(|c| c / speed), speed * 2.5, vid).is_some();
    (low || blocked).then_some(CLIMB_STEEPEST)
}

/// The pitch, radians, that takes an aircraft over or under another aircraft it is about to meet.
pub(super) fn gives_way(world: &World, vid: u32, pose: &CarPose) -> Option<f32> {
    let mut soonest: Option<(f32, f32)> = None;
    for (other, vehicle) in world.entities.all::<Vehicle>() {
        if other == vid || !vehicle_def(vehicle.kind).body.flies {
            continue;
        }
        let Some(theirs) = world.physics.car_pose(other) else { continue };
        let apart = vec3::sub(theirs.position, pose.position);
        let closing = vec3::sub(theirs.velocity, pose.velocity);
        let speed = vec3::dot(closing, closing);
        // Only one in the air is in the way.
        if vec3::length(theirs.velocity) < 10.0 || speed < 1.0 {
            continue;
        }
        let at = (-vec3::dot(apart, closing) / speed).clamp(0.0, GIVES_WAY_FOR);
        if vec3::length(vec3::along(apart, closing, at)) < PASSES && soonest.is_none_or(|(first, _)| at < first) {
            let above = pose.position[1] - world.map.ground.height_at(pose.position[0], pose.position[2]) < LOW
                || if apart[1].abs() > 0.5 { apart[1] < 0.0 } else { vid > other };
            soonest = Some((at, if above { GIVES_WAY } else { -GIVES_WAY }));
        }
    }
    soonest.map(|(_, pitch)| pitch)
}

/// `over`, or the nearest place to it that is far enough from the edge of the world to circle.
fn clear_of_edge(world: &World, over: [f32; 2]) -> [f32; 2] {
    let near = world.physics.near_edge(over, EDGE);
    [over[0] - near[0] * EDGE, over[1] - near[1] * EDGE]
}

/// Whether it is near the edge of the world and heading out over it.
fn leaves(world: &World, pose: &CarPose) -> bool {
    let near = world.physics.near_edge([pose.position[0], pose.position[2]], TURNS_BACK);
    near[0] * pose.velocity[0] + near[1] * pose.velocity[2] > 0.0
}

/// How fast the vehicle `player` is in goes, and which way, m/s: nothing for one on foot.
fn rides(world: &World, player: &Player) -> [f32; 3] {
    player.seat.filter(|seat| !seat.remote).and_then(|seat| world.physics.car_pose(seat.vehicle)).map_or([0.0; 3], |pose| pose.velocity)
}

/// Whom the pilot `id` who is to bomb the place `target` lays the next stick of bombs across. None if nobody is there, or their own side is too near them.
fn mark(world: &World, id: u32, target: [f32; 2]) -> Option<u32> {
    let near = |at: [f32; 3], other: [f32; 3], within: f32| distance_2d(at, other) < within;
    let there: Vec<(u32, [f32; 3], bool, usize)> = world
        .entities
        .all::<Player>()
        .filter(|&(other, _)| other != id && world.entities.alive(other))
        .filter_map(|(other, player)| {
            let at = position_of(world, other).filter(|&at| near(at, [target[0], 0.0, target[1]], MARKS + SPARES))?;
            let flies = |seat: crate::game::Seat| world.entities.get::<Vehicle>(seat.vehicle).is_some_and(|vehicle| vehicle_def(vehicle.kind).body.flies) && vec3::length(rides(world, player)) > FLIES_AT;
            (!player.seat.is_some_and(flies)).then(|| (other, at, enemy_of(world, id, other, player), if player.seat.is_some_and(|seat| seat.index == DRIVER) { VEHICLE } else { 1 }))
        })
        .collect();
    let crowd = |at: [f32; 3]| there.iter().filter(|&&(_, other, theirs, _)| theirs && near(at, other, CROWD)).map(|&(.., counts)| counts).sum::<usize>();
    let spared = |at: [f32; 3]| there.iter().any(|&(_, other, theirs, _)| !theirs && near(at, other, SPARES));
    let marks = there.iter().filter(|&&(_, at, theirs, _)| theirs && near(at, [target[0], 0.0, target[1]], MARKS) && !spared(at));
    marks.max_by_key(|&&(other, at, ..)| (crowd(at), std::cmp::Reverse(other))).map(|&(other, ..)| other)
}

/// The input of the pilot `id` of plane `vid`, who is to bomb the place `target`, whoever is there: level over their mark in it, or over the middle of it with
/// nobody to be seen, a stick of bombs across that, on until it is well past and round again for the next.
pub(super) fn raid(world: &World, id: u32, bot: &mut Bot, vid: u32, pose: &CarPose, target: [f32; 2], idle: InputFrame) -> InputFrame {
    let at = pose.position;
    let sortie = &mut bot.sortie;
    let pace = pose.velocity[0].hypot(pose.velocity[2]).max(1.0);
    if !sortie.away && sortie.target.is_none_or(|target| !world.entities.alive(target)) && (world.tick + id).is_multiple_of(LOOK_EVERY) {
        sortie.target = mark(world, id, target);
    }
    // Where they will be by the time it is over them.
    let marked = sortie.target.and_then(|target| {
        let there = position_of(world, target)?;
        Some(vec3::along(there, rides(world, world.entities.get::<Player>(target)?), distance_2d(at, there) / pace))
    });
    let [x, z] = marked.map_or(target, |[x, _, z]| [x, z]);
    let ground = world.map.ground.height_at(x, z);
    let to = [x, ground, z];
    let far = distance_2d(at, to);
    let along = (-pose.velocity[0]).atan2(-pose.velocity[2]);
    let past = (to[0] - at[0]) * pose.velocity[0] + (to[2] - at[2]) * pose.velocity[2] < 0.0;
    let turned_back = leaves(world, pose);
    if sortie.away && (far > COMES_ROUND || turned_back) {
        // Each run has a mark of its own.
        (sortie.away, sortie.target) = (false, None);
    } else if !sortie.away && past && far < COMES_ROUND {
        sortie.away = true;
    }
    let (sin, cos) = along.sin_cos();
    // How far two bombs of a stick come down from each other.
    let every = world.entities.get::<Vehicle>(vid).and_then(|vehicle| vehicle_def(vehicle.kind).mounts.iter().filter(|def| matches!(def.fire, Fire::Drop { .. })).map(|def| def.cooldown).min());
    let apart = pace * every.unwrap_or(TICK_RATE) as f32 / TICK_RATE as f32;
    let spares = || !world.entities.all::<Player>().any(|(other, player)| other != id && world.entities.alive(other) && !enemy_of(world, id, other, player) && position_of(world, other).is_some_and(|there| distance_2d(there, to) < SPARES));
    let drops = lands(pose, ground).is_some_and(|(spot, _)| {
        let off = vec3::sub(to, spot);
        // How far short of the mark it would fall, along the way it flies.
        let short = -(off[0] * sin + off[2] * cos);
        (off[0] * cos - off[2] * sin).abs() < STICK_ASIDE && (-(STICK - 1.5) * apart..=apart).contains(&short) && spares()
    });
    let bombs = if drops { BUTTON_CROUCH } else { 0 };
    let yaw = if sortie.away { along } else { heading(at, to) };
    let high = ground + RAIDS_FROM + RAIDS_APART * (id % LEVELS) as f32;
    let climb = pulls_up(world, vid, pose).or_else(|| gives_way(world, vid, pose));
    let pitch = climb.unwrap_or(((high - at[1]) / 90.0).clamp(-0.3, 0.4));
    let full = climb.is_some() || at[1] < high - 15.0;
    InputFrame { yaw: to_mrad(yaw), pitch: to_mrad(pitch), buttons: bombs | if full { BUTTON_JUMP } else { 0 }, ..controls(0.0, 0.0, false, idle) }
}

/// The input of the pilot `id` of plane `vid`: over `bot.route`'s last point, or its home.
pub(super) fn fly(world: &World, id: u32, bot: &mut Bot, vid: u32, pose: &CarPose, idle: InputFrame) -> InputFrame {
    let at = pose.position;
    // The whole of its circle, and the turns out of it, stay inside the world.
    let over = clear_of_edge(world, bot.route.last().copied().unwrap_or(bot.home));
    let nose = pose.world_dir([0.0, 0.0, -1.0]);
    let away = |to: [f32; 3]| angle(nose, vec3::sub(to, at));
    let sortie = &mut bot.sortie;
    if sortie.turn == 0.0 {
        sortie.turn = if id.is_multiple_of(2) { 1.0 } else { -1.0 };
    }
    sortie.left = sortie.left.saturating_sub(1);
    sortie.spares = sortie.spares.saturating_sub(1);
    let mark = |target: u32| {
        let seat = world.entities.get::<Player>(target).filter(|_| world.entities.alive(target))?.seat;
        let to = position_of(world, target)?;
        let velocity = seat.and_then(|seat| world.physics.car_pose(seat.vehicle)).map_or([0.0; 3], |pose| pose.velocity);
        Some((to, velocity))
    };

    // A cannon does nothing to a shut vehicle: only a bomb does.
    let loaded = sortie.spares == 0 && world.entities.get::<Mounts>(vid).is_some_and(|mounts| mounts.state.iter().any(|mount| mount.ammo > 0));
    let shut = |target: u32| {
        let seat = world.entities.get::<Player>(target).and_then(|player| player.seat);
        seat.and_then(|seat| world.entities.get::<Vehicle>(seat.vehicle)).is_some_and(|vehicle| vehicle_def(vehicle.kind).crew.shut())
    };

    let safe = pulls_up(world, vid, pose);
    if let Some(target) = sortie.target {
        // Over armour it clears a hill and goes on.
        let spent = sortie.left == 0 || (safe.is_some() && !shut(target));
        let near = mark(target).is_none_or(|(to, _)| away(to) > if shut(target) { 2.0 } else { 1.6 } || if shut(target) { !loaded || distance_2d(to, at) < PASSED } else { vec3::distance(to, at) < BREAK_NEAR });
        if spent || near || at[1] - world.map.ground.height_at(at[0], at[2]) < BREAK_LOW {
            (sortie.target, sortie.left, sortie.turn) = (None, (CLIMB_FOR * TICK_RATE as f32) as u32, -sortie.turn);
        }
    } else if sortie.left == 0 && (world.tick + id).is_multiple_of(LOOK_EVERY) {
        // Whoever is nearest the nose of those worth it, armour first while it has a bomb: far enough off to come down on.
        let prey = world.entities.all::<Player>().filter(|&(other, player)| enemy_of(world, id, other, player));
        // One plane at a time goes for a person in armour.
        let vehicle_of = |other: u32| world.entities.get::<Player>(other).and_then(|player| player.seat).map(|seat| seat.vehicle);
        let taken = |other: u32| {
            vehicle_of(other).is_some_and(|ridden| crate::battle::favour::favoured(world, ridden) && world.entities.all::<Bot>().any(|(pilot, bot)| pilot != id && bot.sortie.target.and_then(vehicle_of) == Some(ridden)))
        };
        let best = prey
            .filter(|&(other, _)| if shut(other) { loaded && !taken(other) } else { true })
            .filter_map(|(other, _)| Some((other, position_of(world, other)?)))
            .filter(|&(other, to)| {
                let (hunts, within) = if shut(other) { (BOMB_HUNTS, BOMB_RUN_WITHIN) } else { (HUNTS, RUN_WITHIN) };
                distance_2d([over[0], 0.0, over[1]], to) < hunts && vec3::distance(to, at) > RUN_FROM && away(to) < within
            })
            .min_by(|a, b| shut(b.0).cmp(&shut(a.0)).then(away(a.1).total_cmp(&away(b.1))));
        if let Some((other, _)) = best {
            (sortie.target, sortie.left) = (Some(other), (if shut(other) { BOMB_RUN_FOR } else { RUN_FOR } * TICK_RATE as f32) as u32);
        }
    }

    let leaves = leaves(world, pose);
    let look = |yaw: f32, pitch: f32, throttle: f32, buttons: u32| InputFrame {
        yaw: to_mrad(if leaves { heading(at, [over[0], at[1], over[1]]) } else { yaw }),
        pitch: to_mrad(pitch),
        // The stick is left alone, as it would take over from where the pilot looks.
        buttons: buttons | if throttle > 0.0 { BUTTON_JUMP } else { 0 },
        ..controls(0.0, 0.0, false, idle)
    };
    let level = |yaw: f32, pitch: f32, throttle: f32| look(yaw, pitch, throttle, 0);
    let along = (-pose.velocity[0]).atan2(-pose.velocity[2]);
    let prey = sortie.target.and_then(mark);
    let bombs = loaded && prey.and_then(|(to, velocity)| Some((to, velocity, lands(pose, to[1])?))).is_some_and(|(to, velocity, (spot, time))| {
        let off = vec3::sub(vec3::along(to, velocity, time), spot);
        let (sin, cos) = along.sin_cos();
        (off[0] * cos - off[2] * sin).abs() < BOMB_ASIDE && (off[0] * sin + off[2] * cos).abs() < BOMB_ALONG
    });
    if bombs {
        sortie.spares = (NEXT_BOMB * TICK_RATE as f32) as u32;
    }
    let drops = if bombs { BUTTON_CROUCH } else { 0 };
    if let Some(pitch) = safe.or_else(|| gives_way(world, vid, pose)) {
        return look(along, pitch, 1.0, drops);
    }
    if let Some((to, velocity)) = prey {
        if sortie.target.is_some_and(shut) {
            // Level over where it will be, so that what falls from the plane falls on it.
            let there = vec3::along(to, velocity, distance_2d(at, to) / vec3::length(pose.velocity).max(1.0));
            let high = to[1] + BOMBS_FROM;
            return look(heading(at, there), ((high - at[1]) / 90.0).clamp(-0.3, 0.3), 0.0, drops);
        }
        let far = vec3::distance(to, at);
        let ahead = vec3::along(to, velocity, far / BULLET_SPEED);
        let d = vec3::sub(ahead, at);
        let (yaw, pitch) = ((-d[0]).atan2(-d[2]), d[1].atan2(d[0].hypot(d[2])));
        let mut buttons = drops;
        if far < FIRES_WITHIN && angle(nose, d) < ON_THE_MARK {
            buttons |= BUTTON_FIRE;
        }
        return look(yaw, pitch, 0.0, buttons);
    }
    if sortie.left > 0 {
        return level(along, CLIMB, 1.0);
    }
    // Round the middle: along the circle, and in or out towards it.
    let (dx, dz) = (over[0] - at[0], over[1] - at[2]);
    let out = dx.hypot(dz).max(1.0);
    let inward = ((out - CIRCLE) / CIRCLE).clamp(-1.0, 1.0);
    let (rx, rz) = (dx / out, dz / out);
    let (tx, tz) = (-rz * sortie.turn, rx * sortie.turn);
    let (hx, hz) = (rx * inward + tx * (1.0 - inward.abs()), rz * inward + tz * (1.0 - inward.abs()));
    let high = world.map.ground.height_at(over[0], over[1]).max(world.map.ground.height_at(at[0], at[2])) + CRUISE + LEVEL * (id % LEVELS) as f32;
    level((-hx).atan2(-hz), ((high - at[1]) / 90.0).clamp(-0.3, 0.45), if at[1] < high - 15.0 { 1.0 } else { 0.0 })
}

/// Where a bomb let go now would land, at the height `floor`, and how many seconds it falls.
fn lands(pose: &CarPose, floor: f32) -> Option<([f32; 3], f32)> {
    let [x, y, z] = pose.position;
    let v = pose.velocity;
    let drop = y - floor;
    let time = (v[1] + (v[1] * v[1] + 2.0 * GRAVITY * drop.max(0.0)).sqrt()) / GRAVITY;
    (drop > 0.0).then(|| ([x + v[0] * time, floor, z + v[2] * time], time))
}
