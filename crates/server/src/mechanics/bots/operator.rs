//! A drone operator in a battle (GAME-MODES.md#the-battle): it keeps far behind the others, beside the mortars, and
//! flies one FPV drone after another at whoever its side has in sight: at someone on foot before anything else, at an
//! open vehicle, and now and then at a carrier. The drone goes over the houses and comes down on where its mark was
//! a moment ago, so whoever hears it and runs, or gets a roof over them, may get away.

use super::crew::{clear_shot, enemy_of};
use super::lob::known;
use super::*;
use crate::game::{Drone, Vehicle};
use crate::mechanics::combat::position_of;
use shared::items::{DRONE_RANGE, ITEM_DRONE};
use shared::protocol::KIND_PBV;
use shared::vehicles::drone::DRONE_SPEED;

/// It flies them from this near where it is to stand, metres, or on its way there with nobody its side has in sight nearer than that.
const AT_STAND: f32 = 6.0;
const FAR_BEHIND: f32 = 150.0;
/// How long it takes to get one ready once it has a mark, seconds.
const READIES: [f32; 2] = [1.5, 4.0];
/// It leaves alone who is nearer than this, metres, or nearer the end of the drone's reach than that.
const NEAREST: f32 = 40.0;
const SHORT_OF_RANGE: f32 = 25.0;
/// Nobody of its own side may be this near the mark, metres: well outside the blast.
const SPARES: f32 = 10.0;
/// It leaves alone a vehicle faster than this, m/s.
const TOO_FAST: f32 = 14.0;
/// How it weighs one mark against another, as points off: an open vehicle, a carrier when it fancies one, a person, for
/// every metre, and for it each other enemy, up to three, within `TOGETHER` metres.
const OPEN_VEHICLE: f32 = 40.0;
const CARRIER: f32 = -40.0;
const PERSON: f32 = 40.0;
const PER_METRE: f32 = 0.05;
const COMPANY: f32 = 15.0;
const TOGETHER: f32 = 6.0;
/// How often it fancies a carrier.
const CARRIER_CHANCE: f64 = 1.0 / 6.0;
/// A person its side has sent a drone at is left alone by all its drones this long, seconds.
const LEFT_ALONE: u32 = 60;
/// How high over the ground, and whoever it is after, it crosses, metres; and how far ahead it looks for something in the way.
const CROSSES: f32 = 35.0;
const AHEAD: f32 = 35.0;
/// It comes down from this near its mark on the map, metres, and no longer turns after them within that.
const DIVES_FROM: f32 = 60.0;
const COMMITTED: f32 = 12.0;
/// How far the drone sees its mark, metres, how near over them it goes by its own sight alone, and how far off it finds another by itself.
const SEES: f32 = 120.0;
const OVER: f32 = 25.0;
const FINDS: f32 = 60.0;
/// How long after losing sight of its mark it looks for another, seconds, and how long after that it is given up.
const LOST: f32 = 3.0;
const GIVES_UP: f32 = 8.0;
/// It takes on another only with this much left in the battery once it is there, seconds.
const TO_SPARE: f32 = 4.0;
/// How far off the mark it comes down, metres at the most, at skill 0 and at skill 1.
const WIDE_POOR: f32 = 2.4;
const WIDE_GOOD: f32 = 0.6;

/// What a drone operator is about.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Operator {
    /// Where it is to stand and fly from, as ordered.
    pub stand: Option<[f32; 2]>,
    /// Whom it is flying at, or getting a drone ready for.
    pub target: Option<u32>,
    /// Ticks until that one is ready.
    ready: u32,
    /// Where they were when last seen, how fast they were going, and at what tick that was.
    mark: [f32; 3],
    velocity: [f32; 3],
    seen: u32,
    /// How far off the mark it comes down, metres east and south.
    wide: [f32; 2],
    /// Whether the drone is on its way down, and whether it is only going to have a look where they were.
    dives: bool,
    lost: bool,
    /// The person it sent its last at, and until what tick they are left alone.
    spared: Option<(u32, u32)>,
}

/// The vehicle `id` rides in, not one flown from afar.
fn ridden(world: &World, id: u32) -> Option<u32> {
    world.entities.get::<Player>(id)?.seat.filter(|seat| !seat.remote).map(|seat| seat.vehicle)
}

/// Whether one of `id`'s side stands within a blast of `at`.
fn friends_near(world: &World, id: u32, at: [f32; 3]) -> bool {
    world.entities.all::<Player>().any(|(other, _)| other != id && world.entities.alive(other) && same_team(world, id, other) && position_of(world, other).is_some_and(|there| distance_2d(there, at) < SPARES))
}

/// Whom of `seen` operator `id` sends a drone at from `at`, those within `reach` metres of there; at a carrier only if it `fancies` one.
fn pick(world: &World, id: u32, own: &Operator, at: [f32; 3], seen: &[u32], reach: [f32; 2], fancies: bool) -> Option<(u32, [f32; 3])> {
    let marks: Vec<(u32, [f32; 3], f32)> = seen
        .iter()
        .filter_map(|&target| {
            world.entities.get::<Player>(target).filter(|player| enemy_of(world, id, target, player))?;
            let there = position_of(world, target)?;
            let points = match ridden(world, target) {
                None => 0.0,
                Some(vid) => {
                    let def = vehicle_def(world.entities.get::<Vehicle>(vid)?.kind);
                    if def.body.flies || vec3::length(world.physics.car_pose(vid)?.velocity) > TOO_FAST {
                        return None;
                    }
                    match def.crew.shut() {
                        false => OPEN_VEHICLE,
                        true if def.kind == KIND_PBV && fancies => CARRIER,
                        true => return None,
                    }
                }
            };
            Some((target, there, points))
        })
        .collect();
    // One drone at a time for each, and a person is left alone a while after one.
    let same = |a: u32, b: u32| a == b || ridden(world, a).is_some_and(|vid| ridden(world, b) == Some(vid));
    let others: Vec<Operator> = world.entities.all::<Bot>().filter(|&(other, _)| other != id && same_team(world, id, other)).filter_map(|(_, bot)| bot.operator).collect();
    let taken = |target: u32| {
        others.iter().any(|other| other.target.is_some_and(|theirs| same(theirs, target)))
            || others.iter().chain([own]).filter_map(|operator| operator.spared).any(|(person, until)| world.tick < until && same(person, target))
    };
    let points = |&(target, there, points): &(u32, [f32; 3], f32)| {
        let company = marks.iter().filter(|other| other.0 != target && distance_2d(other.1, there) < TOGETHER).count().min(3);
        points + if favour::person(world, target) { PERSON } else { 0.0 } + distance_2d(at, there) * PER_METRE - company as f32 * COMPANY
    };
    marks
        .iter()
        .filter(|&&(target, there, _)| (reach[0]..reach[1]).contains(&distance_2d(at, there)) && !taken(target) && !friends_near(world, id, there))
        .min_by(|a, b| points(a).total_cmp(&points(b)))
        .map(|&(target, there, _)| (target, there))
}

/// It goes for `target`, who is at `at`, from now on.
fn take_on(world: &mut World, operator: &mut Operator, skill: f32, target: u32, at: [f32; 3]) {
    let off = lerp(WIDE_POOR, WIDE_GOOD, skill) * world.rng.next_f64() as f32;
    let turn = world.rng.next_f64() as f32 * TAU;
    (operator.target, operator.mark, operator.velocity, operator.seen) = (Some(target), at, [0.0; 3], world.tick);
    (operator.wide, operator.dives, operator.lost) = ([off * turn.cos(), off * turn.sin()], false, false);
}

/// Whom operator `id` knows of: whoever its side has in sight, and those in the `place` it was sent to harry, if it was.
fn told(world: &World, id: u32, place: Option<([f32; 2], f32)>) -> Vec<u32> {
    let mut told = known(world, id);
    if let Some(([x, z], radius)) = place {
        let there = |other: u32| position_of(world, other).is_some_and(|at| (at[0] - x).hypot(at[2] - z) < radius);
        told.extend(world.entities.all::<Player>().filter(|&(other, player)| enemy_of(world, id, other, player) && there(other)).map(|(other, _)| other));
        told.sort_unstable();
        told.dedup();
    }
    told
}

/// One tick of operator `id` on its feet at `at` with nobody to fight: getting a drone ready and sending it up. `None` when it has
/// none, no one to send it at, or is too near the fighting.
pub(super) fn launch(world: &mut World, id: u32, bot: &mut Bot, at: [f32; 3], idle: InputFrame, dt: f32) -> Option<InputFrame> {
    let mut operator = bot.operator?;
    let slot = world.entities.get::<Player>(id)?.hands.hotbar.iter().position(|slot| slot.item == ITEM_DRONE && slot.count > 0);
    let Some(slot) = slot.filter(|_| bot.sight.aware < senses::SUSPICIOUS) else {
        bot.operator = Some(Operator { target: None, ..operator });
        return None;
    };
    if operator.target.is_none() {
        if !(world.tick + id).is_multiple_of(LOOK_EVERY) {
            return None;
        }
        let seen = told(world, id, bot.fires_on);
        let there = operator.stand.is_some_and(|[x, z]| distance_2d(at, [x, 0.0, z]) < AT_STAND);
        if !there && seen.iter().any(|&other| position_of(world, other).is_some_and(|other| distance_2d(at, other) < FAR_BEHIND)) {
            return None;
        }
        // Drawn only when there is anyone, so that a quiet battle's dice are left alone.
        let fancies = !seen.is_empty() && world.rng.next_f64() < CARRIER_CHANCE;
        let (target, mark) = pick(world, id, &operator, at, &seen, [NEAREST, DRONE_RANGE - SHORT_OF_RANGE], fancies)?;
        take_on(world, &mut operator, bot.aim.skill, target, mark);
        operator.ready = ticks_between(world, READIES).max(1);
    } else if operator.ready == 0 {
        // It did not go up: something is in the way of it. It starts again.
        bot.operator = Some(Operator { target: None, ..operator });
        return None;
    }
    operator.ready -= 1;
    let mut buttons = BUTTON_CROUCH;
    if operator.ready == 0 {
        buttons |= BUTTON_FIRE;
        if let Some(target) = operator.target.filter(|&target| favour::person(world, target)) {
            operator.spared = Some((target, world.tick + LEFT_ALONE * TICK_RATE));
        }
        tracing::debug!(bot = id, target = operator.target, "operator sends up a drone");
    }
    bot.yaw = turn_towards(bot.yaw, heading(at, operator.mark), TURN_RATE * dt);
    bot.operator = Some(operator);
    Some(InputFrame { yaw: to_mrad(bot.yaw), slot: slot as u8, buttons, ..idle })
}

/// What the drone of operator `id`, with `left` seconds in its battery, does about its mark at every look: keeps after them, finds
/// another, or, with no one left, gives up.
#[allow(clippy::too_many_arguments)]
fn look(world: &mut World, id: u32, operator: &mut Operator, skill: f32, place: Option<([f32; 2], f32)>, vid: u32, left: f32, at: [f32; 3], body: [f32; 3]) {
    if vec3::distance(at, operator.mark) < COMMITTED && operator.dives {
        return;
    }
    let sees = |world: &World, target: u32, there: [f32; 3]| clear_shot(world, at, there, vid, ridden(world, target));
    let mark = operator.target.filter(|&target| world.entities.get::<Player>(target).is_some_and(|player| enemy_of(world, id, target, player)));
    let mark = mark.and_then(|target| Some((target, position_of(world, target)?))).filter(|&(_, there)| distance_2d(body, there) < DRONE_RANGE && !friends_near(world, id, there));
    let since = world.tick.wrapping_sub(operator.seen) as f32 / TICK_RATE as f32;
    if let Some((target, there)) = mark {
        let near = distance_2d(at, there);
        if (near < SEES && sees(world, target, there)) || (near > OVER && told(world, id, place).contains(&target)) {
            let moved = vec3::sub(there, operator.mark).map(|v| v / since.max(1e-3));
            operator.velocity = if since < 1.0 && vec3::length(moved) < TOP_DRIVING { moved } else { [0.0; 3] };
            (operator.mark, operator.seen, operator.lost) = (there, world.tick, false);
            return;
        }
        if since < LOST {
            return;
        }
    }
    // Whoever its side sees, and whom the drone does.
    let told = told(world, id, place);
    let reach = ((left - TO_SPARE) * DRONE_SPEED).max(0.0);
    let about: Vec<u32> = world.entities.all::<Player>().filter_map(|(other, _)| Some((other, position_of(world, other)?))).filter(|&(other, there)| distance_2d(body, there) < DRONE_RANGE && (told.contains(&other) || (distance_2d(at, there) < FINDS && sees(world, other, there)))).map(|(other, _)| other).collect();
    match pick(world, id, operator, at, &about, [0.0, reach], false) {
        Some((target, there)) => {
            take_on(world, operator, skill, target, there);
            if favour::person(world, target) {
                operator.spared = Some((target, world.tick + LEFT_ALONE * TICK_RATE));
            }
        }
        None if since > GIVES_UP => operator.target = None,
        None => (operator.lost, operator.dives) = (true, false),
    }
}

/// One tick of operator `id` at the controls of drone `vid`.
pub(super) fn fly(world: &mut World, id: u32, bot: &mut Bot, vid: u32, idle: InputFrame) -> InputFrame {
    let Some(mut operator) = bot.operator else { return idle };
    let (Some(pose), Some(body)) = (world.physics.car_pose(vid), world.entities.get::<Player>(id).map(|player| player.character.position)) else { return idle };
    let Some(left) = world.entities.get::<Drone>(vid).map(|drone| drone.energy as f32 / TICK_RATE as f32) else { return idle };
    let at = pose.position;
    (bot.mode, bot.sight.sees) = (BotMode::Patrol, false);
    if (world.tick + id).is_multiple_of(LOOK_EVERY) {
        look(world, id, &mut operator, bot.aim.skill, bot.fires_on, vid, left, at, body);
    }
    let Some(target) = operator.target else {
        // Nobody to fly it at: it is given up, and the next is on its way.
        bot.operator = Some(operator);
        return InputFrame { buttons: BUTTON_USE, ..idle };
    };
    let lead = (vec3::distance(at, operator.mark) / DRONE_SPEED).min(1.0) * lerp(LEAD_POOR, 1.0, bot.aim.skill);
    let [x, y, z] = vec3::along(operator.mark, operator.velocity, lead);
    let aim = [x + operator.wide[0], y, z + operator.wide[1]];
    let off = distance_2d(at, aim);
    // Down on them once nothing is between, and over whatever is until then.
    if off < DIVES_FROM && !operator.lost && (world.tick + id).is_multiple_of(LOOK_EVERY) && vec3::distance(at, aim) > COMMITTED {
        operator.dives = clear_shot(world, at, [aim[0], aim[1] + 0.5, aim[2]], vid, ridden(world, target));
    }
    bot.operator = Some(operator);
    let yaw = heading(at, aim);
    bot.yaw = yaw;
    let fly = |pitch: f32, forward: i8, buttons: u32| InputFrame { yaw: to_mrad(yaw), pitch: to_mrad(pitch.clamp(-PITCH_LIMIT, PITCH_LIMIT)), forward, buttons, ..idle };
    if operator.dives {
        // It goes off on what it hits, the ground beside them if it missed.
        return fly((aim[1] - at[1]).atan2(off), 127, 0);
    }
    let ahead = [-yaw.sin(), 0.0, -yaw.cos()];
    if world.physics.cast_ray(at, ahead, AHEAD.min(off.max(3.0)), vid).is_some() {
        return fly(0.0, 0, BUTTON_JUMP);
    }
    let ground = |out: f32| world.map.ground.height_at(at[0] + ahead[0] * out, at[2] + ahead[2] * out);
    let high = ground(0.0).max(ground(AHEAD)).max(ground(2.0 * AHEAD)).max(aim[1]) + CROSSES;
    if off < OVER {
        // Over them, and something is still between: it waits there for a way down.
        return fly(0.0, 0, if at[1] < high { BUTTON_JUMP } else { 0 });
    }
    fly(((high - at[1]) / 20.0).clamp(-0.3, 1.1), 127, 0)
}

#[cfg(test)]
mod tests;
