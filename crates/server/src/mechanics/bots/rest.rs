//! Rest (BOTS.md): a soldier told to stay where they are (`Bot::rest`) does nothing at all while all is
//! quiet. They neither think (`Bots`) nor take a step (`Movement`), so the many who man posts that
//! nobody is near cost the server next to nothing.
//!
//! It is quiet with no enemy within `ENEMY_WITHIN`, no person within `PERSON_WITHIN`, to whom they
//! would look like statues, and nothing driving close by. A hit, a noise or a car that runs into them
//! wakes them at once, and keeps them awake for a while.

use super::evade::Mover;
use super::*;
use crate::game::Rest;

/// How near an enemy keeps them awake, metres: further than any gun of theirs would open fire from.
const ENEMY_WITHIN: f32 = 450.0;
/// How near a person of either side does, metres.
const PERSON_WITHIN: f32 = 250.0;
/// How near a vehicle does that goes fast enough to have to get out of the way of (`evade`), metres.
const MOVER_WITHIN: f32 = 60.0;
/// How often each looks whether it is quiet, ticks.
const EVERY: u32 = TICK_RATE / 2;
/// How long a hit or a noise keeps them awake, ticks.
const STARTLED_FOR: u32 = 10 * TICK_RATE;

/// Someone who may keep the soldiers of a side awake.
struct Other {
    team: u8,
    at: [f32; 3],
    person: bool,
}

/// Puts those of `ids` who are told to stay where they are to rest, or wakes them, by what they heard
/// (`noises`), what drives about (`movers`) and who is near.
pub(super) fn settle(world: &mut World, ids: &[u32], noises: &[Noise], movers: &[Mover]) {
    let told: Vec<(u32, Rest)> = ids.iter().filter_map(|&id| Some((id, world.entities.get::<Bot>(id)?.rest))).filter(|&(_, rest)| rest != Rest::Never).collect();
    if told.is_empty() {
        return;
    }
    let others: Vec<Other> = world
        .entities
        .ids::<With<Player>>()
        .into_iter()
        .filter(|&id| world.entities.alive(id))
        .filter_map(|id| Some(Other { team: world.entities.of::<Player>(id).team, at: super::super::position_of(world, id)?, person: !world.entities.has::<Bot>(id) }))
        .collect();
    for (id, rest) in told {
        let Some(at) = super::super::position_of(world, id) else { continue };
        let startled = world.entities.of::<Bot>(id).hit_from.is_some() || noises.iter().any(|noise| noise.by != Some(id) && vec3::distance(noise.at, at) <= noise.reach);
        let next = if startled || !world.entities.alive(id) {
            Rest::Awake(world.tick + STARTLED_FOR)
        } else if !(world.tick + id).is_multiple_of(EVERY) {
            continue;
        } else if !quiet(world.entities.of::<Player>(id).team, at, &others, movers) {
            Rest::Awake(world.tick)
        } else {
            match rest {
                Rest::Awake(until) if until <= world.tick && at_ease(world, id) => Rest::Resting,
                _ => continue,
            }
        };
        world.entities.of_mut::<Bot>(id).rest = next;
        if next == Rest::Resting {
            // They let go of everything, and keep looking the way they did.
            let mut player = world.entities.of_mut::<Player>(id);
            player.input = InputFrame { strafe: 0, forward: 0, buttons: 0, collective: 0, ..player.input };
        }
    }
}

/// Wakes soldier `id`, if they are told to stay where they are: something has pushed at them.
pub(in crate::mechanics) fn startle(world: &mut World, id: u32) {
    let until = world.tick + STARTLED_FOR;
    if let Some(mut bot) = world.entities.get_mut::<Bot>(id).filter(|bot| bot.rest != Rest::Never) {
        bot.rest = Rest::Awake(until);
    }
}

/// Whether nothing near `at` keeps a soldier of `team` awake.
fn quiet(team: u8, at: [f32; 3], others: &[Other], movers: &[Mover]) -> bool {
    let near = |other: &Other| distance_2d(other.at, at) < if other.team != team { ENEMY_WITHIN } else if other.person { PERSON_WITHIN } else { 0.0 };
    !others.iter().any(near) && !movers.iter().any(|mover| distance_2d(mover.at, at) < MOVER_WITHIN)
}

/// Whether soldier `id` stands still where they are to be, with nobody they are after: at ease, or at
/// their place in a vehicle that stands.
fn at_ease(world: &World, id: u32) -> bool {
    let (bot, player) = (world.entities.of::<Bot>(id), world.entities.of::<Player>(id));
    let still = match player.seat {
        Some(seat) => world.physics.car_pose(seat.vehicle).is_some_and(|pose| vec3::length(pose.velocity) < 0.2),
        None => player.character.grounded && player.input.forward == 0 && player.input.strafe == 0 && player.character.knock == [0.0; 2],
    };
    still && bot.mode == BotMode::Patrol && bot.dodge == 0
}
