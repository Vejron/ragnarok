//! What bots hear. Shots, blasts, stomps and engines are noises everyone hears (`Noise`); footsteps are for soldiers on foot alone, and carry a few
//! metres, the further the faster whoever takes them goes. A house or a hill between muffles a sound: it carries less far, and is harder to place.
//!
//! One without orders goes to look where a shot was. At a footstep it stops and stares, and goes to look when it hears another a little later. One
//! under orders has somewhere to be: at an enemy's step, or a shot no further off than it sees, it stops for a moment, turns and looks, and then goes on.

use super::*;
use crate::mechanics::is_zombie;
use shared::consts::{CROUCH_SPEED, RUN_SPEED, TICK_DT, WALK_SPEED};
use std::cell::Cell;
use std::collections::HashMap;

/// How far the steps of somebody carry who runs, walks and walks crouched, metres. Someone who crawls makes no sound.
const RUNNING: f32 = 24.0;
const WALKING: f32 = 11.0;
const CROUCHED: f32 = 4.0;
/// Each is heard so often, ticks.
const STEP_EVERY: u32 = TICK_RATE / 2;
/// The share of its reach a sound has through a house or a hill, and a blast.
const MUFFLED: f32 = 0.5;
const MUFFLED_BLAST: f32 = 0.75;
/// How many sounds all the bots listen for a wall before in one tick. Beyond that they hear them as in the open.
const RAYS_PER_TICK: usize = 40;
/// A ray for that ends this far short of the sound, which may lie on the ground or against a wall, and this far over it, metres.
const SHORT: f32 = 0.6;
const OVER: f32 = 0.5;
/// A noise further off than this it hears only roughly, metres, off by this share of the distance; one that is muffled it does from nearer
/// on, and is off by more.
const EXACT: f32 = 15.0;
const ROUGH: f32 = 0.12;
const EXACT_MUFFLED: f32 = 5.0;
const ROUGH_MUFFLED: f32 = 0.25;
/// It looks there for so long, ticks, and does not turn to another sound before so long after it did.
const LOOKS_FOR: u32 = TICK_RATE + TICK_RATE / 5;
const HEEDS_AGAIN: u32 = 8 * TICK_RATE;

/// The steps to be heard in a tick, and how many more sounds may be listened for a wall before.
pub(super) struct Heard {
    steps: Vec<Noise>,
    rays: Cell<usize>,
}

impl Default for Heard {
    fn default() -> Self {
        Self { steps: Vec::new(), rays: Cell::new(RAYS_PER_TICK) }
    }
}

impl Heard {
    /// `stood` is where everyone on foot was at the step before this one, which tells how fast they go.
    pub fn of(world: &World, stood: &mut HashMap<u32, [f32; 3]>) -> Self {
        if world.tick.is_multiple_of(STEP_EVERY) {
            stood.retain(|&id, _| world.entities.get::<Player>(id).is_some_and(|player| player.seat.is_none()));
        }
        let mut steps = Vec::new();
        for (id, player) in world.entities.all::<Player>().filter(|(id, player)| player.seat.is_none() && (world.tick + id).is_multiple_of(STEP_EVERY)) {
            let body = &player.character;
            let Some(before) = stood.insert(id, body.position) else { continue };
            let pace = distance_2d(body.position, before) / (STEP_EVERY as f32 * TICK_DT);
            // Someone who lies, slides or is carried along takes no steps, and nobody runs so fast as one who has been set down elsewhere.
            let treads = body.grounded && body.down == 0 && body.ride == 0 && !body.prone && !body.skis && !body.swimming && !body.ghost && pace < 2.0 * RUN_SPEED;
            let reach = match pace {
                _ if !treads => continue,
                pace if pace > (WALK_SPEED + RUN_SPEED) / 2.0 => RUNNING,
                pace if pace > (CROUCH_SPEED + WALK_SPEED) / 2.0 => WALKING,
                pace if pace > CROUCH_SPEED / 4.0 => CROUCHED,
                _ => continue,
            };
            if world.entities.alive(id) && !is_zombie(world, id) && !left_alone(world, id, player) {
                steps.push(Noise { at: body.position, by: Some(id), reach, line: None });
            }
        }
        Self { steps, ..Self::default() }
    }

    /// Whether a sound at `from` reaches an ear at `ear` through something solid.
    fn muffled(&self, world: &World, ear: [f32; 3], from: [f32; 3]) -> bool {
        let to = vec3::sub([from[0], from[1] + OVER, from[2]], ear);
        let far = vec3::length(to);
        if far <= SHORT || self.rays.get() == 0 {
            return false;
        }
        self.rays.set(self.rays.get() - 1);
        world.physics.cast_ray_unbroken(ear, to.map(|v| v / far), far - SHORT).is_some()
    }

    /// The nearest of `noises` that is heard at `ear`, and whether it is muffled.
    fn nearest<'a>(&self, world: &World, ear: [f32; 3], noises: impl Iterator<Item = &'a Noise>) -> Option<(Noise, bool)> {
        let mut near: Vec<(&Noise, f32)> = noises.map(|noise| (noise, vec3::distance(noise.at, ear))).filter(|&(noise, far)| far <= noise.reach).collect();
        near.sort_by(|a, b| a.1.total_cmp(&b.1));
        near.into_iter().find_map(|(noise, far)| {
            let muffled = self.muffled(world, ear, noise.at);
            let carries = if !muffled { 1.0 } else if noise.reach >= HEAR_BLAST { MUFFLED_BLAST } else { MUFFLED };
            (far <= noise.reach * carries).then_some((*noise, muffled))
        })
    }
}

/// Whether bot `id` listens for whoever made `noise` at all. A police officer listens for the one they are after.
fn heeds(world: &World, id: u32, noise: &Noise) -> bool {
    noise.by != Some(id) && world.entities.get::<crate::mechanics::Officer>(id).is_none_or(|officer| noise.by == Some(officer.suspect))
}

/// Where the nearest of `noises` that bot `id` hears at `ear` and would go to look at seems to come from: not its own, and not so far from its route
/// that it would give up on the way. A teammate's gunfire counts: it goes to help. Their engine does not.
pub(super) fn hear(world: &World, id: u32, bot: &Bot, ear: [f32; 3], noises: &[Noise], heard: &Heard) -> Option<[f32; 3]> {
    let worth_it = |noise: &&Noise| {
        // An engine its own side drives is nothing to look at.
        let shot = noise.line.is_some() || noise.reach >= HEAR_BLAST;
        off_route(bot, noise.at) < LEASH && heeds(world, id, noise) && (shot || !noise.by.is_some_and(|by| same_team(world, id, by)))
    };
    let (noise, muffled) = heard.nearest(world, ear, noises.iter().filter(worth_it))?;
    Some(roughly(id, ear, noise.at, muffled))
}

/// What a soldier on foot makes of the enemy close by, `ear` being where they hear it: they turn to it (`Bot::turned_to`), or, without orders and hearing
/// a second step a little after the first, take it for somewhere to go and look, which is what comes back.
pub(super) fn listen(world: &World, id: u32, bot: &mut Bot, ear: [f32; 3], noises: &[Noise], heard: &Heard) -> Option<[f32; 3]> {
    if bot.mode != BotMode::Patrol || bot.medic || bot.sight.sees {
        return None;
    }
    let since = bot.turned_to.map(|(_, tick)| world.tick.wrapping_sub(tick));
    if since.is_some_and(|since| since < if bot.march { HEEDS_AGAIN } else { LOOKS_FOR }) {
        return None;
    }
    let foe = |noise: &&Noise| heeds(world, id, noise) && noise.by.is_some_and(|by| !same_team(world, id, by));
    let shots = noises.iter().filter(|noise| bot.march && noise.line.is_some() && vec3::distance(noise.at, ear) <= SIGHT_RANGE);
    let (noise, muffled) = heard.nearest(world, ear, heard.steps.iter().chain(shots).filter(foe))?;
    let from = roughly(id, ear, noise.at, muffled);
    let again = !bot.march && since.is_some_and(|since| since < HEEDS_AGAIN);
    bot.turned_to = (!again).then_some((from, world.tick));
    again.then_some(from)
}

/// Which way bot looks that has just turned to a sound, seen from `at`, while it does.
pub(super) fn looks(world: &World, bot: &Bot, at: [f32; 3]) -> Option<f32> {
    let (from, tick) = bot.turned_to?;
    (bot.mode == BotMode::Patrol && world.tick.wrapping_sub(tick) < LOOKS_FOR).then(|| heading(at, from))
}

/// Where bot `id`, at `at`, thinks a noise at `from` was: a little off, the further the more, and
/// always the same way off for one bot, so that a squad does not converge on one point.
fn roughly(id: u32, at: [f32; 3], from: [f32; 3], muffled: bool) -> [f32; 3] {
    let (exact, rough) = if muffled { (EXACT_MUFFLED, ROUGH_MUFFLED) } else { (EXACT, ROUGH) };
    let distance = distance_2d(at, from);
    if distance <= exact {
        return from;
    }
    let (sin, cos) = (id as f32 * 2.4).sin_cos();
    [from[0] + cos * distance * rough, from[1], from[2] + sin * distance * rough]
}
