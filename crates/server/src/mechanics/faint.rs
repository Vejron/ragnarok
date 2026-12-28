//! Bots who pass out (BOTS.md#passing-out). A bot on foot that a hit leaves with little health may drop where it
//! stands: the likelier the less it has left, and likelier still when it was hit in the head, the neck, a lung or the
//! liver. It lies there as anyone knocked down does (`Character::lying`), knows nothing, holds no ground, and the other
//! bots leave it alone. Most bleed to death, to the credit of whoever shot them; the rest come round, shaken. An
//! ambulance beside one in time stops the bleeding and wakes it (`tend`).

use super::civilians::LIES_ON;
use super::life::{Harm, damage_entity};
use super::{Mechanic, is_zombie};
use crate::entities::{Component, Health, With};
use crate::events::Hooks;
use crate::game::{Bot, Damaged, Player, World};
use shared::consts::*;
use shared::protocol::*;

/// A hit that leaves more than this much health knocks nobody out. One that leaves none to speak of does it with a chance of
/// `MOST`, and in between it goes evenly by what is left.
pub const BELOW: u8 = 50;
const MOST: f32 = 0.5;
/// So many times likelier when it was one of the parts nobody stays on their feet with.
const GRAVE: f32 = 1.5;
/// The share of them who bleed to death, and how long that takes, seconds.
const BLEEDS: f32 = 0.65;
const BLEEDS_FOR: [f32; 2] = [20.0, 40.0];
/// How long the others are out, seconds, and the nerve they come round with, at the most.
const OUT_FOR: [f32; 2] = [10.0, 20.0];
const WOKEN_NERVE: f32 = 0.5;

/// A bot that has passed out.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Unconscious {
    /// Ticks until it is over, one way or the other.
    left: u32,
    /// Whether it dies then, and else it wakes.
    bleeds: bool,
    /// Whoever knocked it out, and with what (`WEAPON_*`).
    by: Option<u32>,
    weapon: u8,
}

/// Whether `id` has passed out.
pub fn unconscious(world: &World, id: u32) -> bool {
    world.entities.has::<Unconscious>(id)
}

/// The chance that a hit in `part` which leaves a bot `hp` health knocks it out.
fn chance(hp: u8, part: u8) -> f32 {
    let left = (f32::from(hp) / f32::from(BELOW)).min(1.0);
    let grave = part & PART_REGION == PART_HEAD || matches!(part, PART_HEART | PART_LUNGS | PART_LIVER);
    MOST * (1.0 - left) * if grave { GRAVE } else { 1.0 }
}

/// Whether bot `id` is in a state to drop where it stands: on its own feet, on land.
fn stands(world: &World, id: u32) -> bool {
    let Some(player) = world.entities.get::<Player>(id).filter(|_| world.entities.has::<Bot>(id) && !is_zombie(world, id)) else { return false };
    let loose = player.seat.is_none() && player.lift.is_none() && player.held.is_none() && player.gripped.is_none();
    loose && !player.character.swimming && !player.character.chute && player.character.ape.is_none()
}

/// A bot hurt badly enough may pass out.
fn drop_down(world: &mut World, damaged: &Damaged) {
    let id = damaged.victim;
    if damaged.killed || unconscious(world, id) || !stands(world, id) {
        return;
    }
    let chance = chance(world.entities.get::<Health>(id).map_or(u8::MAX, |health| health.hp), damaged.struck);
    if chance <= 0.0 || world.rng.next_f64() as f32 >= chance {
        return;
    }
    let bleeds = (world.rng.next_f64() as f32) < BLEEDS;
    let [least, most] = if bleeds { BLEEDS_FOR } else { OUT_FOR };
    let seconds = least + (most - least) * world.rng.next_f64() as f32;
    let left = (seconds * TICK_RATE as f32) as u32;
    tracing::debug!(id, bleeds, seconds, "passed out");
    knock_out(world, id, Unconscious { left, bleeds, by: damaged.attacker.filter(|&by| by != id), weapon: damaged.weapon });
}

fn knock_out(world: &mut World, id: u32, out: Unconscious) {
    {
        let mut player = world.entities.of_mut::<Player>(id);
        world.physics.knock_down(&mut player.character, KNOCKDOWN_MIN_TICKS);
        player.interrupt();
    }
    world.entities.insert(id, out);
}

/// It comes round, and gets up.
fn wake(world: &mut World, id: u32) {
    world.entities.remove::<Unconscious>(id);
    if let Some(mut player) = world.entities.get_mut::<Player>(id) {
        player.character.down = player.character.down.min(LIES_ON);
    }
    if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
        bot.nerve = bot.nerve.min(WOKEN_NERVE);
    }
    tracing::debug!(id, "came round");
}

/// An ambulance treats soldier `id`: if they have passed out they bleed no more, and come round once they have more
/// health than a hit knocks anyone out at. Whether they did.
pub fn tend(world: &mut World, id: u32) -> bool {
    let recovered = world.entities.get::<Health>(id).is_some_and(|health| health.hp > BELOW);
    match world.entities.get_mut::<Unconscious>(id) {
        Some(mut out) => out.bleeds = false,
        None => return false,
    }
    if recovered {
        wake(world, id);
    }
    recovered
}

/// It has bled to death.
fn bleed_out(world: &mut World, id: u32, out: Unconscious) {
    let hp = world.entities.get::<Health>(id).map_or(0, |health| health.hp);
    // Whoever it was may have left since, or changed sides.
    let by = out.by.filter(|&by| world.entities.has::<Player>(by));
    let harm = Harm::new(hp, by, out.weapon).unsparing().bled();
    if !damage_entity(world, id, harm) {
        damage_entity(world, id, Harm { attacker: None, ..harm });
    }
}

pub struct Faint;

impl Mechanic for Faint {
    fn hooks(&self, hooks: &mut Hooks) {
        hooks.damaged.push(drop_down);
    }

    fn on_tick(&mut self, world: &mut World, _dt: f32) {
        for id in world.entities.ids::<With<Unconscious>>() {
            if !world.entities.alive(id) {
                world.entities.remove::<Unconscious>(id);
                continue;
            }
            // Water in the face, or someone's hands, bring anyone round.
            if !stands(world, id) {
                wake(world, id);
                continue;
            }
            let out = {
                let mut out = world.entities.of_mut::<Unconscious>(id);
                out.left = out.left.saturating_sub(1);
                *out
            };
            match (out.left, out.bleeds) {
                (0, true) => bleed_out(world, id, out),
                (0, false) => wake(world, id),
                _ => {
                    let mut player = world.entities.of_mut::<Player>(id);
                    player.character.down = player.character.down.max(LIES_ON);
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod for_tests {
    use super::*;

    /// Knocks bot `id` out, to bleed to death in `seconds`.
    pub fn knock_out(world: &mut World, id: u32, seconds: u32) {
        super::knock_out(world, id, Unconscious { left: seconds * TICK_RATE, bleeds: true, by: None, weapon: WEAPON_RIFLE });
    }
}

#[cfg(test)]
mod tests;
