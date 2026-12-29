//! Coming down under a parachute (BOTS.md#bailing-out). A bot who falls free, out of a burning aircraft or off anything
//! as high, opens its canopy once it is clear and steers for where it was going, away from water. Both its hands are
//! on the lines, so it does nothing else until it is down. Too low, or knocked down in the air, it just falls.

use super::*;

/// It opens its canopy after falling for this long, seconds, at the least and the most: each bot has its own nerve.
const OPENS_AFTER: [f32; 2] = [0.5, 1.0];
/// With less than this under it, metres, there is no time left for one to fill.
const ROOM: f32 = 10.0;
/// It looks this far down for what it will land on, metres.
const LOOK_DOWN: f32 = 300.0;
/// This near the ground, metres, or this near over where it was going, it stops gliding on.
const FLARE: f32 = 8.0;
const OVER: f32 = 15.0;
/// How fast it turns, radians a second.
const TURN: f32 = 1.2;
/// How far to either side of where it was going it looks for dry land to come down on, radians.
const ASIDE: [f32; 8] = [0.0, 0.5, -0.5, 1.1, -1.1, 1.8, -1.8, PI];

/// How long bot `id` falls before it opens its canopy, seconds.
fn opens_after(id: u32) -> f32 {
    lerp(OPENS_AFTER[0], OPENS_AFTER[1], (id as f32 * 0.618).fract())
}

/// What bot `id` does in the air, if it is falling or under its canopy: nothing else has its hands or its mind.
pub(super) fn descend(world: &World, id: u32, bot: &mut Bot, dt: f32, idle: InputFrame) -> Option<InputFrame> {
    let character = world.entities.get::<Player>(id)?.character;
    let falling = -character.vy / GRAVITY >= opens_after(id);
    if character.grounded || character.swimming || character.down > 0 || !(character.chute || falling) {
        return None;
    }
    let at = character.position;
    let height = world.physics.cast_ray(at, [0.0, -1.0, 0.0], LOOK_DOWN, 0).unwrap_or(LOOK_DOWN);
    if !character.chute {
        return (height > ROOM).then_some(InputFrame { buttons: BUTTON_CHUTE, ..idle });
    }
    let to = bot.route.get(bot.next).copied().unwrap_or(bot.home);
    let want = heading(at, [to[0], at[1], to[1]]);
    // Where it would come down gliding each way, and the first of them that is dry.
    let carries = height / CHUTE_DESCENT * CHUTE_FORWARD;
    let dry = |yaw: f32| world.physics.water_level(at[0] - yaw.sin() * carries, at[2] - yaw.cos() * carries).is_none();
    let yaw = ASIDE.map(|aside| want + aside).into_iter().find(|&yaw| dry(yaw)).unwrap_or(want);
    bot.yaw = turn_towards(bot.yaw, yaw, TURN * dt);
    bot.pitch = 0.0;
    let there = distance_2d(at, [to[0], at[1], to[1]]) < OVER;
    let over_water = world.physics.water_level(at[0], at[2]).is_some();
    let glides = over_water || !(there || height < FLARE);
    Some(InputFrame { forward: if glides { 127 } else { 0 }, yaw: to_mrad(bot.yaw), pitch: 0, ..idle })
}
