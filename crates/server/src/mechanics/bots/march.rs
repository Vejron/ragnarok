//! Driving under orders in a battle (GAME-MODES.md#the-battle): down a route from its start to its end, once, and
//! then standing there. The gunner fights on the way, and the driver only slows for it: a column that
//! halted at every shot would never get anywhere.

use super::crew::{DRIVER, controls, gunner_seat};
use super::*;
use crate::game::Seats;
use crate::mechanics::steering;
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
/// Not `PROGRESS` metres nearer in `STALL` seconds it is stuck: it backs out for `REVERSE` seconds, that
/// much longer every time, and after `TRIES` of those makes for a point further on.
const PROGRESS: f32 = 3.0;
const STALL: f32 = 5.0;
const REVERSE: f32 = 2.0;
const TRIES: u32 = 2;
/// Not even doing this, m/s, it is up against something: a second of that counts for `HELD` more.
const STANDS: f32 = 0.3;
const HELD: u32 = 2;
/// Backing, wheels are kept straight until it rolls this fast, m/s: turned, they hold its side against the
/// trunk it is stuck on. It backs no faster than `BACKS`.
const ROLLS: f32 = 1.0;
const BACKS: f32 = 4.0;

pub(super) fn drive(world: &World, bot: &mut Bot, vid: u32, kind: u8, pose: &CarPose, idle: InputFrame) -> InputFrame {
    let at = pose.position;
    let halt = controls(0.0, 0.0, true, idle);
    let speed = pose.forward_speed;
    let reached = REACHED + REACHED_PER_SPEED * speed.abs();
    let far = |[x, z]: [f32; 2]| (x - at[0]).hypot(z - at[2]);
    let spec = &vehicle_def(kind).spec;
    // One built of two bends at its joint, and like wheels it turns only as it rolls.
    let wheeled = spec.steer_lock > 0.0 || spec.rear.is_some();
    let (wheelbase, lock) = match &spec.rear {
        Some(rear) => (rear.at[2], rear.bend),
        None => (spec.axles.iter().fold(f32::MIN, |high, &z| high.max(z)) - spec.axles.iter().fold(f32::MAX, |low, &z| low.min(z)), spec.steer_lock),
    };
    // A point beside it that it cannot turn tightly enough to meet: inside the circle its wheels take it round.
    let inside_turn = |[x, z]: [f32; 2]| {
        let ([dx, dz], (sin, cos)) = ([x - at[0], z - at[2]], pose.yaw().sin_cos());
        let (ahead, aside) = (-sin * dx - cos * dz, (cos * dx - sin * dz).abs());
        let radius = wheelbase / lock.tan();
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
    let mut limit = TOP.min(spec.cruise_speed());
    let fights = world.entities.get::<Seats>(vid).and_then(|seats| seats.rider(gunner_seat(kind).unwrap_or(DRIVER))).and_then(|id| world.entities.get::<Bot>(id)).is_some_and(|gunner| gunner.sight.sees);
    if fights {
        limit *= FIGHTING;
    }
    if bot.drill.slow {
        limit *= WAITING;
    }
    let to = [goal[0], at[1], goal[1]];
    // Behind another in a column it keeps its distance, and stops when that one does.
    if let Some(ahead) = bot.drill.behind.and_then(|other| world.physics.car_pose(other)) {
        let gap = distance_2d(at, ahead.position);
        if gap < COLUMN * 2.5 && wrap_angle(heading(at, ahead.position) - pose.yaw()).abs() < PI / 2.0 {
            limit = limit.min((ahead.forward_speed.max(0.0) + (gap - COLUMN) * CATCHES_UP).max(0.0));
            if limit < 0.5 {
                new_goal(bot);
                return halt;
            }
        }
    }
    let turn = bot.route.get(bot.next + 1).map_or(0.0, |&[x, z]| wrap_angle(heading(to, [x, at[1], z]) - heading(at, to)).abs());
    if turn > SHARP {
        let corner = (2.0 * CORNER * (1.0 - turn / PI)).max(1.5);
        limit = limit.min(corner + (limit - corner).max(0.0) * ((far(goal) - reached).max(0.0) / SLOW_OVER).min(1.0));
    }
    let (yaw, cap) = steering::feel(world, vid, kind, pose, heading(at, to), speed, bot);
    let off = wrap_angle(yaw - pose.yaw());
    limit = limit.min(cap.max(1.5));
    if wheeled {
        limit = limit.min(steering::turning(off, limit.max(5.0)));
    }
    // A positive steer turns the hull clockwise seen from above, which takes its yaw down. Wheels are
    // turned as for a point a few metres ahead that way, further the faster it goes.
    let steer = if wheeled {
        let ahead = (5.0 + 0.6 * speed.abs()).min(14.0);
        let side = if off.abs() > PI / 2.0 { off.signum() } else { off.sin() };
        -(2.0 * wheelbase * side / ahead).atan() / lock
    } else {
        -off * GAIN
    };
    if bot.walk.reverse_left > 0 {
        bot.walk.reverse_left -= 1;
        if bot.walk.reverse_left == 0 {
            new_goal(bot);
        }
        // Backing, wheels swing the nose the other way.
        let steer = match wheeled {
            true if speed > -ROLLS => 0.0,
            true => -steer,
            false => steer,
        };
        return controls(if speed > -BACKS { -0.8 } else { 0.0 }, steer, false, idle);
    }
    if speed.abs() < STANDS {
        bot.walk.stalled += HELD;
    }
    if stalled_by(bot, far(goal), PROGRESS, (STALL * TICK_RATE as f32) as u32) {
        new_goal(bot);
        if bot.route.last().is_some_and(|&end| far(end) < NEAR_ENOUGH) {
            bot.next = bot.route.len();
            return halt;
        }
        bot.walk.tries += 1;
        if bot.walk.tries > TRIES {
            (bot.next, bot.walk.tries) = (bot.next + 1, 0);
        } else {
            bot.walk.reverse_left = (REVERSE * bot.walk.tries as f32 * TICK_RATE as f32) as u32;
        }
        return halt;
    }
    let over = speed - limit;
    if over > 0.0 {
        return controls(0.0, steer, over > 2.0, idle);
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
