//! The ambulances of a battle (GAME-MODES.md#the-ambulance). An army's Bv 206 heals the soldiers of its own side:
//! those on foot beside it while it stands still, and faster whoever sits in it, on the move too. The torso,
//! the head and the limbs heal together, and a lost limb comes back whole every few seconds, legs first. Nobody
//! heals while the fighting is still on them.
//!
//! Bots aim at nobody in an ambulance, nor at the crew of one put out of it (`protected`). What goes off near it
//! hurts it as it does anything.

use super::{Ghost, Mechanic, limbs, position_of};
use crate::battle::Enlisted;
use crate::entities::{Health, With};
use crate::events::Treated;
use crate::game::{Bot, Player, Seats, Vehicle, World};
use shared::consts::*;
use shared::vec3;
use std::collections::HashMap;

/// How near either of its cars' middles a soldier on foot must be, metres, and how slowly it must go, m/s.
pub const AID_REACH: f32 = 8.0;
const AID_STILL: f32 = 0.5;
/// Health given back a second: beside it, and in it.
const AID_BESIDE: f32 = 8.0;
const AID_ABOARD: f32 = 15.0;
/// How long a lost limb takes beside it, seconds, and how many times as fast it goes in it.
const AID_LIMB: u32 = 6;
const AID_LIMB_ABOARD: u32 = 2;
/// How long a soldier must have gone unhurt, seconds.
const AID_DELAY: u32 = 3;

/// How a soldier has been getting on.
#[derive(Clone, Copy, Default)]
struct Patient {
    /// Their torso's health and what their head and limbs had taken, as of the last tick, to tell a fresh hurt by.
    hp: u8,
    taken: u32,
    /// Ticks unhurt.
    quiet: u32,
    /// Health due to them that is not a whole point yet.
    owed: f32,
    /// How far the next lost limb has come, ticks beside an ambulance.
    limb: u32,
}

/// Each soldier of the two armies who is hurt.
#[derive(Default)]
pub struct Aid {
    patients: HashMap<u32, Patient>,
}

/// Whether vehicle `vid` is an army's ambulance.
pub fn is_ambulance(world: &World, vid: u32) -> bool {
    world.battle.is_some() && world.entities.has::<Enlisted>(vid) && world.entities.get::<Vehicle>(vid).is_some_and(|vehicle| vehicle.kind == KIND_BV206)
}

/// Whether `id`, who is `player`, is one bots do not aim at and who takes no ground: in an ambulance, or of its crew.
pub fn protected(world: &World, id: u32, player: &Player) -> bool {
    world.battle.is_some() && (player.seat.is_some_and(|seat| !seat.remote && is_ambulance(world, seat.vehicle)) || world.entities.get::<Bot>(id).is_some_and(|bot| bot.medic))
}

/// Whether soldier `id` has anything for an ambulance to do.
pub fn ails(world: &World, id: u32) -> bool {
    world.entities.get::<Health>(id).is_some_and(|health| health.hp < health.max) || limbs::hurt(world, id)
}

/// How far `at` is from ambulance `vid`, metres: from the middle of the nearer of its cars.
pub fn off(world: &World, vid: u32, at: [f32; 3]) -> Option<f32> {
    let pose = world.physics.car_pose(vid)?;
    let front = vec3::distance(pose.position, at);
    Some(pose.rear().map_or(front, |rear| front.min(vec3::distance(rear.position, at))))
}

/// Whether ambulance `vid` stands whole and still, so that soldiers beside it are treated. By its speed over the ground:
/// one at rest that nobody drives has the push of its springs for an upward speed.
pub fn stands(world: &World, vid: u32) -> bool {
    !world.entities.dead(vid) && world.physics.car_pose(vid).is_some_and(|pose| pose.velocity[0].hypot(pose.velocity[2]) < AID_STILL)
}

impl Mechanic for Aid {
    fn on_tick(&mut self, world: &mut World, _dt: f32) {
        if world.battle.is_none() {
            self.patients.clear();
            return;
        }
        // Each whole ambulance, its side, whether it stands, and who is at its wheel.
        let ambulances: Vec<(u32, u8, bool, Option<u32>)> = world
            .entities
            .all::<Enlisted>()
            .filter(|&(vid, _)| is_ambulance(world, vid) && !world.entities.dead(vid))
            .map(|(vid, side)| (vid, side.0, stands(world, vid), world.entities.get::<Seats>(vid).and_then(|seats| seats.rider(super::DRIVER))))
            .collect();
        let mut patients = HashMap::with_capacity(self.patients.len());
        for id in world.entities.ids::<With<Player>>() {
            if !world.entities.alive(id) || world.entities.has::<Ghost>(id) || !ails(world, id) {
                continue;
            }
            let was = self.patients.get(&id).copied();
            let mut patient = was.unwrap_or_default();
            let (hp, taken) = state(world, id);
            // Whoever is hurt for the first time was hurt just now.
            patient.quiet = if was.is_some_and(|was| hp >= was.hp && taken <= was.taken) { patient.quiet + 1 } else { 0 };
            let by = if patient.quiet >= AID_DELAY * TICK_RATE { treated_by(world, id, &ambulances) } else { None };
            match by {
                Some((wheel, aboard)) => treat(world, id, &mut patient, wheel, aboard),
                None => (patient.owed, patient.limb) = (0.0, 0),
            }
            (patient.hp, patient.taken) = state(world, id);
            patients.insert(id, patient);
        }
        self.patients = patients;
    }
}

/// The torso's health of soldier `id`, and what their other parts have taken in all.
fn state(world: &World, id: u32) -> (u8, u32) {
    let taken = world.entities.get::<limbs::Wounds>(id).map_or(0, |wounds| wounds.taken.iter().map(|&taken| u32::from(taken)).sum::<u32>() + wounds.lost.count_ones() * u32::from(LIMB_HP));
    (world.entities.get::<Health>(id).map_or(0, |health| health.hp), taken)
}

/// Who is at the wheel of the ambulance that treats soldier `id`, if one does, and whether they are in it.
fn treated_by(world: &World, id: u32, ambulances: &[(u32, u8, bool, Option<u32>)]) -> Option<(Option<u32>, bool)> {
    let player = world.entities.get::<Player>(id)?;
    let mut own = ambulances.iter().filter(|&&(_, side, ..)| side == player.team);
    if let Some(seat) = player.seat.filter(|seat| !seat.remote) {
        return own.find(|&&(vid, ..)| vid == seat.vehicle).map(|&(.., wheel)| (wheel, true));
    }
    let at = position_of(world, id)?;
    own.find(|&&(vid, _, stands, _)| stands && off(world, vid, at).is_some_and(|off| off < AID_REACH)).map(|&(.., wheel)| (wheel, false))
}

/// One tick of care for soldier `id`, who sits in the ambulance if `aboard`.
fn treat(world: &mut World, id: u32, patient: &mut Patient, by: Option<u32>, aboard: bool) {
    patient.owed += if aboard { AID_ABOARD } else { AID_BESIDE } / TICK_RATE as f32;
    let whole = patient.owed.floor();
    patient.owed -= whole;
    let mut health = 0;
    if whole > 0.0 {
        if let Some(mut torso) = world.entities.get_mut::<Health>(id) {
            health = (whole as u8).min(torso.max - torso.hp);
            torso.hp += health;
        }
        limbs::heal(world, id, whole as u8);
    }
    let mut limb = false;
    if limbs::lost(world, id) != 0 {
        patient.limb += if aboard { AID_LIMB_ABOARD } else { 1 };
        if patient.limb >= AID_LIMB * TICK_RATE {
            patient.limb = 0;
            limbs::bandaged(world, id);
            limb = true;
        }
    }
    if health > 0 || limb {
        world.send(Treated { by, victim: id, health, limb });
    }
}

#[cfg(test)]
mod tests;
