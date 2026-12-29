//! Drivers who look for a way round. One feels its own way past whatever stands before it (`steering`), but not round a wall longer
//! than it can feel along, and not out of a dead end. For that it looks on the vehicles' grid (`World::tracks`), as a platoon does before it sets
//! out, and here it knows more than the platoon did: which vehicles and wrecks stand there now, and where it has just got stuck.

use super::*;
use super::crew::controls;
use crate::battle::stands_on;
use crate::navigation::MAX_SEARCH;
use sim::CarPose;

/// Stuck on its way down a route, it looks for a way to go on from this far along it, metres, the nearest first.
const GOES_ON: [f32; 3] = [25.0, 50.0, 100.0];
/// It goes round the vehicles that stand with their middle this near, metres.
const STANDS_IN_THE_WAY: f32 = 60.0;
/// It keeps this far off a spot so far ahead of the bow it got stuck with, metres, for so many ticks.
const SHUNS: f32 = 3.0;
const SHUNS_AHEAD: f32 = 1.5;
const SHUNS_FOR: u32 = 30 * TICK_RATE;

/// Has the driver of a vehicle of `kind` at `pose`, which has got stuck, keep off what is ahead of it there and look for another way. Still stuck on
/// what it keeps off already, it does not look again: it would find the same.
pub(super) fn shun(world: &World, bot: &mut Bot, kind: u8, pose: &CarPose) {
    let [x, _, z] = pose.world_point([0.0, 0.0, -vehicle_def(kind).spec.half_extents[2] - SHUNS_AHEAD]);
    if bot.walk.shuns.is_some_and(|([a, b], until)| world.tick < until && (a - x).hypot(b - z) < SHUNS) {
        return;
    }
    bot.walk.shuns = Some(([x, z], world.tick + SHUNS_FOR));
    bot.walk.path.clear();
    bot.walk.seeks = Some(0);
}

/// The way for vehicle `vid` of `kind` from `pose` to `to`, round what it `shuns` and the vehicles that stand about. An error says whether it is
/// worth asking again the next tick. One driver a tick looks at more than is left of the `budget` that all bots share.
fn way(world: &mut World, vid: u32, kind: u8, pose: &CarPose, shuns: Option<[f32; 2]>, to: [f32; 2], budget: &mut usize) -> Result<Vec<[f32; 2]>, bool> {
    if *budget == 0 {
        return Err(true);
    }
    let (here, stands) = ([pose.position[0], pose.position[2]], stands_on(world, vid).unwrap_or(pose.position));
    let World { tracks, physics, map, entities, .. } = world;
    for car in physics.cars_within(here, STANDS_IN_THE_WAY).filter(|&car| car != vid) {
        let Some(kind) = entities.get::<Vehicle>(car).map(|vehicle| vehicle.kind) else { continue };
        tracks.keep_off(physics, map, car, kind, to);
    }
    if let Some(spot) = shuns {
        tracks.keep_off_spot(spot, SHUNS);
    }
    let mut looks = MAX_SEARCH.max(*budget);
    let most = looks;
    let height = tracks.level(physics, map, to).unwrap_or_else(|| map.ground.height_at(to[0], to[1]));
    let found = tracks.find_way(physics, map, stands, [to[0], height, to[1]], kind, &mut looks);
    tracks.keep_off_nothing();
    *budget = budget.saturating_sub(most - looks);
    found.ok_or(tracks.cut_short())
}

/// A tick of a driver under orders that has got stuck and is looking for a way round, which takes the place of that stretch of its route: `None`
/// once it has found one, or there is none.
pub(super) fn seek(world: &mut World, bot: &mut Bot, vid: u32, kind: u8, pose: &CarPose, idle: InputFrame, budget: &mut usize) -> Option<InputFrame> {
    let further = bot.walk.seeks.filter(|_| bot.walk.turning.is_none() && bot.walk.moves.is_empty() && bot.walk.reverse_left == 0)?;
    bot.walk.seeks = None;
    let (to, next) = along(&bot.route, bot.next, [pose.position[0], pose.position[2]], *GOES_ON.get(further)?)?;
    let shuns = bot.walk.shuns.filter(|&(_, until)| world.tick < until).map(|(spot, _)| spot);
    match way(world, vid, kind, pose, shuns, to, budget) {
        Ok(way) => {
            tracing::debug!(vid, ?to, "driver found a way round");
            bot.route.splice(bot.next..next, way);
            new_goal(bot);
            return None;
        }
        Err(again) => bot.walk.seeks = Some(if again { further } else { further + 1 }),
    }
    Some(controls(0.0, 0.0, true, idle))
}

/// The point `far` metres on from `at` by `route`, of which `next` is the next point, and the first point of the route after that.
/// Its end, if that is nearer.
fn along(route: &[[f32; 2]], next: usize, at: [f32; 2], far: f32) -> Option<([f32; 2], usize)> {
    let (mut from, mut left) = (at, far);
    for (n, &to) in route.iter().enumerate().skip(next) {
        let leg = (to[0] - from[0]).hypot(to[1] - from[1]);
        if leg > left {
            return Some((std::array::from_fn(|i| from[i] + (to[i] - from[i]) * left / leg), n));
        }
        (from, left) = (to, left - leg);
    }
    route.get(next..)?.last().map(|&end| (end, route.len()))
}

/// Where a driver heads for on its way to `goal` who has no orders and goes round its route: the next corner of a way there. It looks for one
/// when the goal has moved, and when it has got stuck. With none it heads straight there.
pub(super) fn towards(world: &mut World, bot: &mut Bot, vid: u32, kind: u8, pose: &CarPose, goal: [f32; 2], budget: &mut usize) -> [f32; 2] {
    let far = |[x, z]: [f32; 2]| (x - pose.position[0]).hypot(z - pose.position[2]);
    let moved = (goal[0] - bot.walk.path_to[0]).hypot(goal[1] - bot.walk.path_to[1]) > GOAL_MOVED;
    if bot.walk.path.is_empty() || moved {
        let shuns = bot.walk.shuns.filter(|&(_, until)| world.tick < until).map(|(spot, _)| spot);
        match way(world, vid, kind, pose, shuns, goal, budget) {
            Ok(way) => (bot.walk.path, bot.walk.path_to) = (way, goal),
            Err(false) => (bot.walk.path, bot.walk.path_to) = (vec![goal], goal),
            Err(true) => return goal,
        }
        new_goal(bot);
    }
    while bot.walk.path.len() > 1 && far(bot.walk.path[0]) < super::crew::WAYPOINT_REACHED {
        bot.walk.path.remove(0);
        new_goal(bot);
    }
    bot.walk.path[0]
}
