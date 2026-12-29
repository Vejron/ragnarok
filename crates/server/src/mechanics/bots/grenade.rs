//! Hand grenades (BOTS.md): throwing them, and getting away from them.
//!
//! - **Throwing.** At someone on foot not far off who has just gone behind something, who stays where they are, who has another beside them, or whom
//!   only the others of its squad see.
//!   It stops, takes the grenade out, works out the throw by going through how the grenade will fly and bounce, over the wall if there is one, and
//!   throws only if that has it burst by its mark and well away from its own side. Only one is in the air for any one of them.
//! - **Running from one.** Whoever sees a grenade come down close by, whoever threw it, runs from it after a moment, or drops flat when there
//!   is no time left to.
//! - **At a person** in a battle they come further apart, and the first goes wide (`battle::favour`).

use super::*;
use crate::mechanics::{combat, projectiles};
use shared::items::{GRENADE_FUSE_TICKS, GRENADE_SPEED, ITEM_GRENADE, MAX_GRENADES};
use shared::protocol::PROJECTILE_GRENADE;
use shared::quant::from_mrad;

/// It throws at someone between these far off, metres.
const FROM: f32 = 10.0;
const TO: f32 = 27.0;
/// Someone who went out of its sight at least this long ago and at the most that, seconds, is behind something close to where they were.
const LOST: [f32; 2] = [0.4, 3.0];
/// Someone who has not left `ONE_SPOT` metres for `STAYS` seconds stays there. Two are together within `TOGETHER` metres.
const ONE_SPOT: f32 = 3.5;
const STAYS: f32 = 1.2;
const TOGETHER: f32 = 6.5;
/// It gets the grenade out for this long before it throws, seconds.
const READY: f32 = 0.5;
/// It waits this long between throws, seconds at the least and the most, and this long when it has found no throw.
const BETWEEN: [f32; 2] = [8.0, 15.0];
const NO_THROW: f32 = 2.0;
/// The first of its life is no sooner than this, seconds at the least and the most.
const FIRST: [f32; 2] = [3.0, 10.0];
/// So many throws are worked out in a tick, among all the bots: one takes about as long as everything else a battle does in it.
pub(super) const PER_TICK: usize = 1;
/// A throw has to burst within `BY` metres of its mark, `OWN` from anyone of its own side and `OFF` from itself.
const BY: f32 = 3.0;
const OWN: f32 = 8.0;
const OFF: f32 = 7.0;
/// How often it corrects a throw by how far that missed, and the rays it may look along for all of them.
const CORRECTS: usize = 3;
const RAYS: usize = 700;
/// So many of the grenades in the air may be bots'; the rest are left for people.
const MOST: usize = MAX_GRENADES / 2;
/// A person has this long between two thrown at them, seconds. The first after `QUIET` seconds with none goes `WIDE` metres wide.
const PERSON_BETWEEN: f32 = 15.0;
const QUIET: f32 = 45.0;
const WIDE: f32 = 7.0;
/// It gets away from a grenade within `NEAR` metres, and `HIGH` above or below. It sees one in front of it, or within `BESIDE` metres.
const NEAR: f32 = 7.0;
const HIGH: f32 = 3.0;
const BESIDE: f32 = 3.0;
/// It takes this long to, seconds, at skill 0 and at skill 1; and with less than `TOO_LATE` left it only drops flat.
const TAKES_IN: [f32; 2] = [1.0, 0.45];
const TOO_LATE: f32 = 0.5;

/// A soldier's grenades: when it may throw one, the throw it is making, and the one it is getting away from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Toss {
    /// Ticks until it may throw again; and for how many more it keeps down after it has.
    pub wait: u32,
    pub down: u32,
    pub throw: Option<Throw>,
    /// Whom it threw at last, and on which tick.
    pub last: Option<(u32, u32)>,
    /// Where whoever it is after has stayed, and since which tick.
    pub stays: Option<([f32; 3], u32)>,
    /// Ticks until it gets away from a grenade that it has seen.
    pub alarm: Option<u32>,
}

impl Toss {
    /// How bot `id` begins a life: some may throw sooner than others, by their ids, so that a squad does not throw as one.
    pub fn fresh(id: u32) -> Self {
        Self { wait: ticks(lerp(FIRST[0], FIRST[1], (id % 8) as f32 / 7.0)), ..Self::default() }
    }
}

/// A throw being made: at whom, where the grenade is to burst, ticks until it is ready, and the look to throw it along, `[yaw, pitch]`, once that
/// has been worked out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Throw {
    pub target: u32,
    pub mark: [f32; 3],
    pub left: u32,
    pub look: Option<[f32; 2]>,
}

fn ticks(seconds: f32) -> u32 {
    (seconds * TICK_RATE as f32) as u32
}

/// A live grenade: where it is and how many ticks it has left.
pub(super) type Live = ([f32; 3], u32);

/// The live grenades as the tick begins.
pub(super) fn live(world: &World) -> Vec<Live> {
    world.in_flight().into_values().filter(|flying| flying.kind == PROJECTILE_GRENADE).map(|flying| (flying.position, flying.ttl)).collect()
}

/// A tick of getting away from a grenade near bot at `at`, if there is one: the input for that.
pub(super) fn escape(world: &World, bot: &mut Bot, at: [f32; 3], grenades: &[Live], idle: InputFrame) -> Option<InputFrame> {
    let near = |&&(there, _): &&Live| distance_2d(at, there) < NEAR && (there[1] - at[1]).abs() < HIGH;
    let Some(&(there, left)) = grenades.iter().filter(near).min_by_key(|(_, left)| *left) else {
        bot.toss.alarm = None;
        return None;
    };
    let in_front = (there[0] - at[0]) * -bot.yaw.sin() + (there[2] - at[2]) * -bot.yaw.cos() > 0.0;
    if bot.toss.alarm.is_none() && !in_front && distance_2d(at, there) > BESIDE {
        return None;
    }
    let alarm = bot.toss.alarm.get_or_insert(ticks(lerp(TAKES_IN[0], TAKES_IN[1], bot.aim.skill)));
    if *alarm > 0 {
        *alarm -= 1;
        return None;
    }
    // Whatever it was about, it drops that.
    (bot.toss.throw, bot.toss.down) = (None, 0);
    if left < ticks(TOO_LATE) {
        return Some(InputFrame { buttons: BUTTON_PRONE, ..idle });
    }
    evade::start_dodge(bot, steer(world, at, heading(there, at)));
    bot.dodge = bot.dodge.min(left);
    None
}

/// A tick of throwing a grenade, or of keeping down once it is thrown: the input for that, or `None` for a bot that does something else. It
/// begins only when there is someone to throw one at. `searches` is how many throws may yet be worked out this tick.
#[allow(clippy::too_many_arguments)]
pub(super) fn throw(world: &mut World, id: u32, bot: &mut Bot, at: [f32; 3], hit: bool, dt: f32, searches: &mut usize, idle: InputFrame) -> Option<InputFrame> {
    let shaken = hit || nerve::broken(bot);
    keeps_an_eye(world, bot);
    bot.toss.wait = bot.toss.wait.saturating_sub(1);
    if bot.mode != BotMode::Pursue || shaken {
        (bot.toss.throw, bot.toss.down) = (None, 0);
        return None;
    }
    if bot.toss.down > 0 {
        // Until it has burst: whoever comes out from there it fires on.
        bot.toss.down = if bot.sight.sees { 0 } else { bot.toss.down - 1 };
        if bot.toss.down > 0 {
            bot.yaw = turn_towards(bot.yaw, heading(at, bot.sight.last_seen), TURN_RATE * dt);
            return Some(InputFrame { yaw: to_mrad(bot.yaw), buttons: BUTTON_CROUCH, ..idle });
        }
    }
    let slot = world.entities.get::<Player>(id)?.hands.hotbar.iter().position(|slot| slot.item == ITEM_GRENADE && slot.count > 0)? as u8;
    let mut making = match bot.toss.throw {
        Some(making) => making,
        None => begins(world, id, bot, at)?,
    };
    let idle = InputFrame { slot, ..idle };
    let facing = |bot: &Bot| InputFrame { yaw: to_mrad(bot.yaw), pitch: to_mrad(bot.pitch), ..idle };
    making.left = making.left.saturating_sub(1);
    bot.toss.throw = Some(making);
    let Some([yaw, pitch]) = making.look else {
        bot.yaw = turn_towards(bot.yaw, heading(at, making.mark), TURN_RATE * dt);
        // Once it stands still with the grenade in hand, and nobody else is working one out.
        if making.left == 0 && *searches > 0 {
            *searches -= 1;
            match works_out(world, id, making.mark) {
                Some(look) => bot.toss.throw = Some(Throw { look: Some(look), ..making }),
                None => (bot.toss.throw, bot.toss.wait) = (None, ticks(NO_THROW)),
            }
        }
        return Some(facing(bot));
    };
    (bot.yaw, bot.pitch) = (turn_towards(bot.yaw, yaw, TURN_RATE * dt), turn_towards(bot.pitch, pitch, TURN_RATE * dt));
    if (to_mrad(bot.yaw), to_mrad(bot.pitch)) != (to_mrad(yaw), to_mrad(pitch)) {
        return Some(facing(bot));
    }
    tracing::debug!(bot = id, target = making.target, "bot throws a grenade");
    (bot.toss.throw, bot.toss.last, bot.toss.wait) = (None, Some((making.target, world.tick)), ticks_between(world, BETWEEN));
    bot.toss.down = if bot.sight.sees { 0 } else { GRENADE_FUSE_TICKS };
    Some(InputFrame { buttons: BUTTON_FIRE, ..facing(bot) })
}

/// Keeps track of whether whoever `bot` is after stays where they are.
fn keeps_an_eye(world: &World, bot: &mut Bot) {
    if bot.mode != BotMode::Pursue || !bot.sight.sees {
        return;
    }
    let seen = bot.sight.last_seen;
    if bot.toss.stays.is_none_or(|(there, _)| distance_2d(there, seen) > ONE_SPOT) {
        bot.toss.stays = Some((seen, world.tick));
    }
}

/// The throw bot `id` at `at` begins, if there is someone to throw a grenade at.
fn begins(world: &World, id: u32, bot: &Bot, at: [f32; 3]) -> Option<Throw> {
    if bot.toss.wait > 0 || bot.medic || bot.sight.threat != Threat::Infantry || bot.sight.vehicle.is_some() {
        return None;
    }
    let target = bot.sight.target.filter(|&target| world.entities.alive(target))?;
    if world.entities.get::<Player>(target)?.seat.is_some() {
        return None;
    }
    let seen = bot.sight.last_seen;
    let since = world.tick.wrapping_sub(bot.sight.seen_tick);
    let mark = if bot.sight.sees {
        let stays = bot.toss.stays.is_some_and(|(there, from)| distance_2d(there, seen) < ONE_SPOT && world.tick.wrapping_sub(from) > ticks(STAYS));
        let beside = world.entities.all::<Player>().find(|&(other, player)| other != target && player.seat.is_none() && crew::enemy_of(world, id, other, player) && vec3::distance(player.character.position, seen) < TOGETHER);
        match beside {
            Some((_, player)) => std::array::from_fn(|i| (seen[i] + player.character.position[i]) / 2.0),
            None if stays => seen,
            None => return None,
        }
    } else if (ticks(LOST[0])..ticks(LOST[1])).contains(&since) {
        // On the way they were going.
        vec3::along(seen, bot.sight.velocity, LOST[0])
    } else {
        let squad = bot.squad?.id;
        world.entities.all::<Bot>().find(|(_, mate)| mate.squad.is_some_and(|other| other.id == squad) && mate.sight.sees && mate.sight.target == Some(target))?.1.sight.last_seen
    };
    if !(FROM..TO).contains(&distance_2d(at, mark)) || projectiles::grenades_left(&world.entities) == 0 {
        return None;
    }
    // One in the air, or about to be, for each of them; and people are given time between two.
    let bots = || world.entities.all::<Bot>();
    let last = bots().filter_map(|(_, other)| other.toss.last).chain(bot.toss.last).filter(|&(whom, _)| whom == target).map(|(_, tick)| world.tick.wrapping_sub(tick)).min();
    let person = favour::person(world, target);
    let apart = if person { ticks(PERSON_BETWEEN) } else { GRENADE_FUSE_TICKS };
    if last.is_some_and(|last| last < apart) || bots().any(|(other, bot)| other != id && bot.toss.throw.is_some_and(|throw| throw.target == target)) {
        return None;
    }
    let theirs = world.in_flight().into_values().filter(|flying| flying.kind == PROJECTILE_GRENADE && world.entities.has::<Bot>(flying.owner)).count();
    if theirs >= MOST {
        return None;
    }
    let mark = if person && last.is_none_or(|last| last > ticks(QUIET)) {
        // Past them to one side, on the side it stands to anyway.
        let (sin, cos) = heading(at, mark).sin_cos();
        let side = if id.is_multiple_of(2) { WIDE } else { -WIDE };
        [mark[0] + cos * side, mark[1], mark[2] - sin * side]
    } else {
        mark
    };
    Some(Throw { target, mark, left: ticks(READY), look: None })
}

/// The look along which bot `id` gets a grenade from where it stands to burst by `mark`, without hurting its own: a flat throw if that does it,
/// or else a high one over what is in between.
fn works_out(world: &World, id: u32, mark: [f32; 3]) -> Option<[f32; 2]> {
    // It throws on its feet, whatever it does now.
    let eye = world.entities.get::<Player>(id)?.eye_risen();
    let own = |burst: [f32; 3]| world.entities.all::<Player>().any(|(other, player)| other != id && player.seat.is_none() && world.entities.alive(other) && same_team(world, id, other) && vec3::distance(player.character.position, burst) < OWN);
    let mut rays = RAYS;
    for high in [false, true] {
        let mut aim = mark;
        for _ in 0..CORRECTS {
            let Some(look) = lay(vec3::sub(aim, eye), high) else { break };
            // As it is sent.
            let look = look.map(|v| from_mrad(to_mrad(v)));
            let (from, velocity) = combat::grenade_from(world, eye, look);
            let burst = projectiles::bursts_at(world, from, velocity, &mut rays)?;
            if vec3::distance(burst, mark) < BY {
                if own(burst) || vec3::distance(burst, eye) < OFF {
                    return None;
                }
                return Some(look);
            }
            (aim[0], aim[2]) = (aim[0] - (burst[0] - mark[0]), aim[2] - (burst[2] - mark[2]));
        }
    }
    None
}

/// The look, `[yaw, pitch]`, along which a grenade is thrown to come down at `to`, from the eye: the flatter of the two ways there, or the `high` one.
fn lay(to: [f32; 3], high: bool) -> Option<[f32; 2]> {
    let across = to[0].hypot(to[2]);
    let speed2 = GRENADE_SPEED * GRENADE_SPEED;
    let root = (speed2 * speed2 - GRAVITY * (GRAVITY * across * across + 2.0 * to[1] * speed2)).max(0.0).sqrt();
    let up = ((speed2 + if high { root } else { -root }) / (GRAVITY * across.max(0.1))).atan();
    (across < TO + WIDE).then_some([(-to[0]).atan2(-to[2]), up - shared::items::GRENADE_LOFT])
}
