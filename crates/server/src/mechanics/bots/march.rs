//! Driving under orders in a battle (GAME-MODES.md#the-battle): down a route from its start to its end, once, and
//! then standing there. The gunner fights on the way, and the driver only slows for it: a column that
//! halted at every shot would never get anywhere.

use super::crew::{controls, gunner_of};
use super::*;
use crate::game::Walk;
use crate::mechanics::{disabled, steering};
use shared::quant::wrap_angle;
use sim::CarPose;

/// The fastest a column goes, m/s: about a tank's best, so that the quick ones do not arrive alone.
const TOP: f32 = 13.0;
/// The share of that it goes at while its gunner has someone in sight.
const FIGHTING: f32 = 0.75;
/// The share of it the head of a column goes at while the rest catch up.
const WAITING: f32 = 0.4;
/// How far behind the one before a vehicle in a column keeps, metres from middle to middle, and how much
/// faster it goes for every metre it is further back, m/s.
const COLUMN: f32 = 20.0;
const CATCHES_UP: f32 = 0.35;
/// Close enough to a point of the route to head for the next, metres, and this much more a m/s.
const REACHED: f32 = 5.0;
const REACHED_PER_SPEED: f32 = 0.4;
/// Stuck this near the end of the route, it has arrived: its friends are standing there, metres.
const NEAR_ENOUGH: f32 = 35.0;
/// A turn sharper than this between two legs is slowed for over this many metres, to this many m/s
/// for a right angle.
const SHARP: f32 = 0.35;
const SLOW_OVER: f32 = 25.0;
const CORNER: f32 = 4.0;
/// A tracked vehicle further than this off its heading turns on the spot, radians, and steers this
/// much a radian.
const PIVOT: f32 = 0.7;
const GAIN: f32 = 2.0;
/// Not `PROGRESS` metres nearer in `STALL` seconds it is stuck, or in `TURNS_BY` while it rolls round to face its way: it backs out for
/// `REVERSE` seconds, that much longer every time, and after `TRIES` of those makes for a point further on.
const PROGRESS: f32 = 3.0;
const STALL: f32 = 5.0;
const TURNS_BY: f32 = 10.0;
const REVERSE: f32 = 2.0;
const TRIES: u32 = 2;
/// Turning about in several goes (`steering::manoeuvre`), a move is done this near the end of it, metres, or for one on tracks turning on the spot
/// that much of a circle `ROUND` metres across from its middle. It looks this far ahead of itself meanwhile, and gives up on it after `GIVES_UP`
/// seconds with something in its way.
const DONE: f32 = 0.2;
const ROUND: f32 = 3.0;
const LOOKS: f32 = 1.5;
const GIVES_UP: f32 = 2.0;
const LOOKS_EVERY: u32 = 3;
/// How hard it plans to brake at the end of a move, m/s².
const EASES: f32 = 2.0;
/// Not even doing this, m/s, it is up against something: a second of that counts for `HELD` more.
const STANDS: f32 = 0.3;
const HELD: u32 = 2;
/// Faster than `ROLLS` m/s it is getting somewhere. It backs no faster than `BACKS`, and only with `BACK_ROOM` metres behind it.
const ROLLS: f32 = 1.0;
const BACKS: f32 = 4.0;
const BACK_ROOM: f32 = 1.0;
/// With no more than `NOSE` metres before it on any way it could take, it backs out at once. Up to there it goes no slower than `CREEPS` m/s.
const NOSE: f32 = 0.5;
const CREEPS: f32 = 1.5;
/// It backs as well to make room when the one it keeps behind does, this near, metres from middle to middle, for this many ticks.
const MAKES_ROOM: f32 = 15.0;
const MAKES_ROOM_FOR: u32 = TICK_RATE / 2;
/// It brakes when it goes this much faster than it may, m/s: for a bend, and for someone or something ahead of it.
const EASES_OFF: f32 = 2.0;
const BRAKES_AT: f32 = 0.3;
/// How many corners ahead it slows for, and how many points of its route it feels along.
const CORNERS: usize = 3;
const FEELS_ALONG: usize = 6;

pub(super) fn drive(world: &World, bot: &mut Bot, vid: u32, kind: u8, pose: &CarPose, idle: InputFrame) -> InputFrame {
    let at = pose.position;
    let halt = controls(0.0, 0.0, true, idle);
    if disabled(world, vid) {
        return stay(bot, halt);
    }
    let speed = pose.forward_speed;
    let reached = REACHED + REACHED_PER_SPEED * speed.abs();
    let far = |[x, z]: [f32; 2]| (x - at[0]).hypot(z - at[2]);
    let spec = &vehicle_def(kind).spec;
    // One built of two bends at its joint, and like wheels it turns only as it rolls.
    let wheels = steering::wheels(spec);
    let wheeled = wheels.is_some();
    // A point beside it that it cannot turn tightly enough to meet: inside the circle its wheels take it round.
    let inside_turn = |[x, z]: [f32; 2]| {
        let ([dx, dz], (sin, cos)) = ([x - at[0], z - at[2]], pose.yaw().sin_cos());
        let (ahead, aside) = (-sin * dx - cos * dz, (cos * dx - sin * dz).abs());
        let radius = steering::turns_in(spec, 0.0);
        wheeled && ahead.hypot(aside - radius) < radius
    };
    while bot.next < bot.route.len() && (far(bot.route[bot.next]) < reached || bot.next + 1 < bot.route.len() && inside_turn(bot.route[bot.next])) {
        bot.next += 1;
        // One that is stuck has not got anywhere by it.
        if speed > ROLLS {
            bot.walk.tries = 0;
        }
        new_goal(bot);
    }
    let Some(&goal) = bot.route.get(bot.next) else { return halt };
    if bot.drill.halt {
        // Told to stand, it is not stuck.
        new_goal(bot);
        return halt;
    }
    bot.stood = if speed.abs() < STANDS { bot.stood + 1 } else { 0 };
    let mut limit = TOP.min(spec.cruise_speed());
    let fights = gunner_of(world, vid, kind).and_then(|id| world.entities.get::<Bot>(id)).is_some_and(|gunner| gunner.sight.sees);
    if fights {
        limit *= FIGHTING;
    }
    if bot.drill.slow {
        limit *= WAITING;
    }
    let to = [goal[0], at[1], goal[1]];
    if let Some(input) = turn_about(world, bot, vid, kind, pose, idle) {
        return input;
    }
    if bot.walk.reverse_left > 0 {
        return back(world, bot, vid, kind, pose, idle);
    }
    // Behind another in a column it keeps its distance, and stops when that one does.
    if let Some((other, ahead)) = bot.drill.behind.and_then(|other| Some((other, world.physics.car_pose(other)?))) {
        let gap = distance_2d(at, ahead.position);
        if gap < COLUMN * 2.5 && wrap_angle(heading(at, ahead.position) - pose.yaw()).abs() < PI / 2.0 {
            limit = limit.min((ahead.forward_speed.max(0.0) + (gap - COLUMN) * CATCHES_UP).max(0.0));
            if limit < 0.5 {
                bot.felt = Some(steering::Felt::waiting(world, other));
                return wait(world, bot, other, gap, halt);
            }
        }
    }
    // Slower into every bend ahead, the sharper it is.
    let (mut from, mut off) = ([at[0], at[2]], -reached);
    for n in bot.next..(bot.next + CORNERS).min(bot.route.len().saturating_sub(1)) {
        let (corner, next) = (bot.route[n], bot.route[n + 1]);
        off += (corner[0] - from[0]).hypot(corner[1] - from[1]);
        let turn = wrap_angle(steering::yaw_to(corner, next) - steering::yaw_to(from, corner)).abs();
        if turn > SHARP {
            let slow = (2.0 * CORNER * (1.0 - turn / PI)).max(1.5);
            limit = limit.min(slow + (limit - slow).max(0.0) * (off.max(0.0) / SLOW_OVER).min(1.0));
        }
        from = corner;
    }
    let came = bot.next.checked_sub(1).map_or([at[0], at[2]], |last| bot.route[last]);
    let way: Vec<[f32; 2]> = bot.route[bot.next..].iter().copied().take(FEELS_ALONG).collect();
    let felt = steering::feel(world, vid, kind, pose, came, &way, bot);
    let off = wrap_angle(felt.yaw(heading(at, to)) - pose.yaw());
    limit = limit.min(felt.cap);
    if let Some(other) = felt.behind.filter(|_| limit < 0.5) {
        let gap = world.physics.car_pose(other).map_or(f32::MAX, |ahead| distance_2d(at, ahead.position));
        return wait(world, bot, other, gap, halt);
    }
    if felt.room < NOSE {
        limit = 0.0;
    } else if felt.behind.is_none() {
        limit = limit.max(CREEPS);
    }
    if wheeled {
        limit = limit.min(steering::turning(off, limit.max(5.0)));
    }
    // A positive steer turns the hull clockwise seen from above, which takes its yaw down. Wheels are
    // turned as for a point a few metres ahead that way, further the faster it goes.
    let steer = match wheels {
        Some((long, lock)) => {
            let ahead = ((1.3 * long).min(5.0) + 0.6 * speed.abs()).min(14.0);
            let side = if off.abs() > PI / 2.0 { off.signum() } else { off.sin() };
            -(2.0 * long * side / ahead).atan() / lock
        }
        None => -off * GAIN,
    };
    if speed.abs() < STANDS {
        bot.walk.stalled += HELD;
    }
    // Up against something whichever way it turns, it need not push to find out.
    let shut = felt.room < NOSE && speed.abs() < ROLLS;
    let turns = off.abs() > PIVOT && speed.abs() > ROLLS;
    if shut || stalled_by(bot, far(goal), PROGRESS, (if turns { TURNS_BY } else { STALL } * TICK_RATE as f32) as u32) {
        if bot.route.last().is_some_and(|&end| far(end) < NEAR_ENOUGH) {
            bot.next = bot.route.len();
            new_goal(bot);
            return halt;
        }
        if !get_out(world, bot, vid, kind, pose, goal) {
            (bot.next, bot.walk.tries) = (bot.next + 1, 0);
        }
        return halt;
    }
    let over = speed - limit;
    if over > 0.0 {
        return controls(0.0, steer, over > brakes_at(&felt, speed), idle);
    }
    let throttle = if wheeled {
        (-over).clamp(0.25, 1.0)
    } else if off.abs() > PIVOT {
        0.0
    } else {
        1.0 - 0.6 * off.abs() / PIVOT
    };
    controls(throttle, steer, false, idle)
}

/// A tick of a driver whose vehicle cannot move any more: it holds still, so that the gunner can fight on from it.
pub(super) fn stay(bot: &mut Bot, halt: InputFrame) -> InputFrame {
    bot.walk = Walk::default();
    (bot.felt, bot.stood) = (None, bot.stood.saturating_add(1));
    halt
}

/// How much faster than it may one that does `speed` m/s goes before it brakes, m/s. Easing off is enough for a bend, and not for what it
/// would run into.
pub(super) fn brakes_at(felt: &steering::Felt, speed: f32) -> f32 {
    if felt.behind.is_some() || felt.cap < speed { BRAKES_AT } else { EASES_OFF }
}

/// What a driver does who gets no further on its way to `goal`: it turns about, if there is a way to, or else backs straight out of what it is stuck on,
/// further every time. It does not when it has tried that `TRIES` times.
pub(super) fn get_out(world: &World, bot: &mut Bot, vid: u32, kind: u8, pose: &CarPose, goal: [f32; 2]) -> bool {
    new_goal(bot);
    bot.walk.tries += 1;
    if bot.walk.tries > TRIES {
        return false;
    }
    super::detour::shun(world, bot, kind, pose);
    bot.walk.turning = Some(Box::new(steering::manoeuvre::Search::new(*pose, goal)));
    look_to_turn(world, bot, vid, kind);
    true
}

/// A tick of looking for how to turn about. With no way to, it backs straight out.
fn look_to_turn(world: &World, bot: &mut Bot, vid: u32, kind: u8) {
    let Some(found) = bot.walk.turning.as_mut().and_then(|search| search.go_on(world, vid, kind)) else { return };
    (bot.walk.turning, bot.walk.moves) = (None, found);
    if bot.walk.moves.is_empty() {
        bot.walk.reverse_left = (REVERSE * bot.walk.tries as f32 * TICK_RATE as f32) as u32;
    }
}

/// Standing behind vehicle `other`, `gap` metres off, until that has moved on: that is not being stuck. When that one has to back
/// out of something, this one makes room for it.
pub(super) fn wait(world: &World, bot: &mut Bot, other: u32, gap: f32, halt: InputFrame) -> InputFrame {
    new_goal(bot);
    if gap < MAKES_ROOM && steering::driver_of(world, other).is_some_and(|(_, ahead)| ahead.walk.backs()) {
        bot.walk.reverse_left = MAKES_ROOM_FOR;
    }
    halt
}

/// A tick of turning about, one move of it after the other; `None` for a driver who is not, or has done so.
pub(super) fn turn_about(world: &World, bot: &mut Bot, vid: u32, kind: u8, pose: &CarPose, idle: InputFrame) -> Option<InputFrame> {
    if bot.walk.turning.is_some() {
        look_to_turn(world, bot, vid, kind);
        new_goal(bot);
        return Some(controls(0.0, 0.0, true, idle));
    }
    let made = *bot.walk.moves.first()?;
    let (spec, speed) = (&vehicle_def(kind).spec, pose.forward_speed);
    let (wheels, tight) = (steering::wheels(spec), steering::manoeuvre::bend_of(spec));
    let (sin, cos) = pose.yaw().sin_cos();
    let (off, way) = (wrap_angle(made.yaw - pose.yaw()), if made.back { -1.0 } else { 1.0 });
    let on_the_spot = wheels.is_none() && made.swing != 0.0;
    // How much of the move is left, metres.
    let left = if made.swing != 0.0 { off * made.swing * if on_the_spot { ROUND } else { tight } } else { way * ((pose.position[0] - made.to[0]) * sin + (pose.position[2] - made.to[1]) * cos) };
    let halt = controls(0.0, 0.0, true, idle);
    if left < DONE {
        bot.walk.moves.remove(0);
        new_goal(bot);
        return Some(halt);
    }
    bot.felt = None;
    if stalled_by(bot, left, DONE, (GIVES_UP * TICK_RATE as f32) as u32) {
        bot.walk.moves.clear();
        new_goal(bot);
        return Some(halt);
    }
    // Whoever has got in its way meanwhile is not driven into.
    if (world.tick + vid).is_multiple_of(LOOKS_EVERY) {
        bot.walk.blocked = !steering::manoeuvre::clear(world, vid, kind, pose, &made, left.min(LOOKS));
    }
    if bot.walk.blocked {
        return Some(halt);
    }
    // Its nose is kept on the way it is to point at the end when it goes straight; backing, wheels swing it the other way.
    let steer = match wheels {
        Some(_) if made.swing != 0.0 => -way * made.swing,
        Some(_) => -way * off * GAIN,
        None if on_the_spot => -made.swing,
        None => -off * GAIN,
    };
    if on_the_spot {
        return Some(controls(0.0, steer, false, idle));
    }
    let (most, goes) = (steering::manoeuvre::PACE.min((2.0 * EASES * left).sqrt()), way * speed);
    Some(controls(if goes < most { way * 0.8 } else { 0.0 }, steer, goes < -STANDS || goes > most + BRAKES_AT, idle))
}

/// A tick of backing straight out of what it is stuck on, as far as there is room.
pub(super) fn back(world: &World, bot: &mut Bot, vid: u32, kind: u8, pose: &CarPose, idle: InputFrame) -> InputFrame {
    bot.walk.reverse_left -= 1;
    let (room, who) = steering::room_behind(world, vid, kind, pose);
    let blocked = room < BACK_ROOM;
    // Whoever is behind it makes room; a wall does not.
    if bot.walk.reverse_left == 0 || blocked && who.is_none() {
        bot.walk.reverse_left = 0;
        new_goal(bot);
    }
    if blocked {
        return controls(0.0, 0.0, true, idle);
    }
    // No faster than it can stop in what room there is.
    let (speed, most) = (pose.forward_speed, BACKS.min((room - BACK_ROOM) + STANDS));
    controls(if speed > -most { -0.8 } else { 0.0 }, 0.0, speed < -most - BRAKES_AT, idle)
}

#[cfg(test)]
mod tests;
