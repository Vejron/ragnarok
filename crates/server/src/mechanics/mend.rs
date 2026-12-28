//! Mending by oneself: a soldier who has gone `MEND_DELAY_SECONDS` without being hurt heals their torso and
//! their head evenly, from nothing to full in `MEND_SECONDS`. Limbs do not mend; that is a bandage's work.
//! Bots, the police among them, and zombies do not mend: once hurt, they stay hurt.
//!
//! In a battle a vehicle with a person in it mends as well, once it has gone `VEHICLE_DELAY` without being
//! hurt: its hull, its turret unless that has come off, and its parts, so a track or an engine shot to pieces
//! works again.

use super::{Mechanic, armor, is_zombie, limbs};
use crate::battle::favour;
use crate::entities::{Health, With};
use crate::game::{Bot, Burning, Player, Vehicle, World};
use shared::armor::PARTS;
use shared::consts::*;
use shared::protocol::{DAMAGE_TURRET, TURRET_GONE};
use shared::vehicles::vehicle_def;
use std::collections::HashMap;

/// What each soldier's healing has to go on: their torso's health and their head's damage as of the
/// last tick, to tell a fresh hurt by, and the ticks since that hurt.
#[derive(Default)]
pub struct Mend {
    seen: HashMap<u32, Seen>,
    /// The same for people's vehicles in a battle: what they had left in all, and the ticks unhurt.
    vehicles: HashMap<u32, (u32, u32)>,
}

/// How long a vehicle must go unhurt before it mends, and how long it takes from nothing to whole, seconds.
const VEHICLE_DELAY: f32 = 12.0;
const VEHICLE_SECONDS: f32 = 90.0;

#[derive(Clone, Copy)]
struct Seen {
    hp: u8,
    head: u8,
    /// Ticks unhurt.
    quiet: u32,
}

/// Whole points of `full` healed on the `quiet`th tick of mending that takes `seconds` in all, so a second's ticks add up to an even
/// share of it without keeping fractions.
fn share(full: u8, quiet: u32, seconds: f32) -> u8 {
    let per_tick = full as f32 / (seconds * TICK_RATE as f32);
    ((quiet + 1) as f32 * per_tick).floor() as u8 - (quiet as f32 * per_tick).floor() as u8
}

impl Mechanic for Mend {
    fn on_tick(&mut self, world: &mut World, _dt: f32) {
        let delay = (MEND_DELAY_SECONDS * TICK_RATE as f32) as u32;
        let mut seen = HashMap::with_capacity(self.seen.len());
        for id in world.entities.ids::<With<Player>>() {
            let Some(health) = world.entities.get::<Health>(id).copied() else { continue };
            if !health.alive() || world.entities.has::<Bot>(id) || is_zombie(world, id) {
                continue;
            }
            let head = limbs::head_taken(world, id);
            let quiet = match self.seen.get(&id) {
                Some(last) if health.hp >= last.hp && head <= last.head => last.quiet + 1,
                _ => 0,
            };
            if quiet > delay {
                let n = quiet - delay - 1;
                let torso = share(health.max, n, MEND_SECONDS);
                if torso > 0 && health.hp < health.max {
                    let mut health = world.entities.get_mut::<Health>(id).unwrap();
                    health.hp = health.hp.saturating_add(torso).min(health.max);
                }
                let heal = share(HEAD_HP, n, MEND_SECONDS);
                if heal > 0 && head > 0 {
                    limbs::heal_head(world, id, heal);
                }
            }
            let hp = world.entities.get::<Health>(id).map_or(0, |health| health.hp);
            seen.insert(id, Seen { hp, head: limbs::head_taken(world, id), quiet });
        }
        self.seen = seen;
        self.vehicles(world);
    }
}

impl Mend {
    fn vehicles(&mut self, world: &mut World) {
        if world.battle.is_none() {
            return;
        }
        let delay = (VEHICLE_DELAY * TICK_RATE as f32) as u32;
        let mut seen = HashMap::new();
        for vid in world.entities.ids::<With<Vehicle>>() {
            if world.entities.dead(vid) || !favour::favoured(world, vid) {
                continue;
            }
            let left = left_of(world, vid);
            let quiet = match self.vehicles.get(&vid) {
                Some(&(last, quiet)) if left >= last && !world.entities.has::<Burning>(vid) => quiet + 1,
                _ => 0,
            };
            if quiet > delay {
                mend(world, vid, quiet - delay - 1, VEHICLE_SECONDS);
            }
            seen.insert(vid, (left_of(world, vid), quiet));
        }
        self.vehicles = seen;
    }
}

/// What the hull, the turret and the parts of vehicle `vid` have left between them.
fn left_of(world: &World, vid: u32) -> u32 {
    let hull = world.entities.get::<Health>(vid).map_or(0, |health| u32::from(health.hp));
    world.entities.get::<Vehicle>(vid).map_or(hull, |vehicle| hull + u32::from(vehicle.turret_hp) + vehicle.parts.iter().map(|&part| u32::from(part)).sum::<u32>())
}

/// The `n`th tick of vehicle `vid`'s mending, which takes `seconds` for one with nothing left.
pub(super) fn mend(world: &mut World, vid: u32, n: u32, seconds: f32) {
    if let Some(mut health) = world.entities.get_mut::<Health>(vid)
        && health.hp < health.max
    {
        health.hp = health.hp.saturating_add(share(health.max, n, seconds)).min(health.max);
    }
    let Some(mut vehicle) = world.entities.get_mut::<Vehicle>(vid) else { return };
    let armor = &vehicle_def(vehicle.kind).armor;
    if vehicle.damage[DAMAGE_TURRET] != TURRET_GONE {
        vehicle.turret_hp = vehicle.turret_hp.saturating_add(share(TANK_TURRET_HP, n, seconds)).min(TANK_TURRET_HP);
    }
    let mut mended = false;
    for slot in 0..PARTS {
        let Some(module) = armor.module(slot) else { continue };
        let whole = vehicle.parts[slot].saturating_add(share(module.hp, n, seconds)).min(module.hp);
        mended |= whole != vehicle.parts[slot];
        vehicle.parts[slot] = whole;
    }
    if mended {
        armor::sync_parts(world, vid);
    }
}

#[cfg(test)]
mod tests;
