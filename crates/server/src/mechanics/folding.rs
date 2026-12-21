use super::Mechanic;
use super::vehicles::Stepping;
use crate::entities::{Component, With};
use crate::game::{Doomed, Mounts, Player, Seats, Vehicle, World, Wreck};
use shared::armor::Part;
use shared::consts::*;
use shared::vec3;
use shared::vehicles::vehicle_def;
use sim::CarControls;

/// Machines with two forms (`VehicleDef::folds`, VEHICLES.md#folding): the Skua, a jet that folds into
/// a walking robot. Its pilot's `BUTTON_FOLD`, on the press, swaps the vehicle for its other kind
/// where it is: the same entity, with whoever is aboard, its health, its harm and its fuel, and a new
/// body in the physics that keeps the old one's place and motion (`Physics::shift_car`). Each form
/// keeps its own weapons' rounds and heat for when it is folded back.
///
/// A fold is refused while the last one is still being drawn, while it goes faster than the kind's
/// `Fold::max_speed` lower over the ground than its `Fold::clear`, while it is not upright, once it is wrecked or has a wing or a leg shot away,
/// and where the other form would not be clear of buildings.
///
/// It runs before `Vehicles`, so the new form is driven by the same tick's input.
pub struct Folding;

/// What a folding vehicle carries beyond being a vehicle: a component on its entity.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct Folded {
    /// The kind it was placed as, which it is again when it is put back as new.
    pub placed: u8,
    /// Its pilot's `BUTTON_FOLD` was down last tick: holding it folds once.
    pub held: bool,
    /// Ticks until the fold being drawn is done.
    pub left: u32,
    /// The weapons of the form it is not in, as they were when it folded out of it.
    pub stowed: Option<Mounts>,
}

/// Puts a folding vehicle that has been taken home as new back in the form it was placed in.
pub(super) fn unfold(world: &mut World, vid: u32) {
    let Some(placed) = world.entities.get::<Folded>(vid).map(|folded| folded.placed) else { return };
    if world.entities.of::<Vehicle>(vid).kind == placed {
        return;
    }
    world.physics.replace_car(vid, placed);
    world.entities.of_mut::<Vehicle>(vid).kind = placed;
    world.entities.of_mut::<Folded>(vid).stowed = None;
    match Mounts::fresh(vehicle_def(placed).mounts) {
        Some(mounts) => world.entities.insert(vid, mounts),
        None => world.entities.remove::<(Mounts,)>(vid),
    }
}

/// Folds vehicle `vid` into its other form, if it may. Returns whether it did.
fn fold(world: &mut World, vid: u32) -> bool {
    let (kind, parts) = {
        let vehicle = world.entities.of::<Vehicle>(vid);
        (vehicle.kind, vehicle.parts)
    };
    let Some(fold) = vehicle_def(kind).folds else { return false };
    if world.entities.dead(vid) || world.entities.has::<Wreck>(vid) || world.entities.has::<Doomed>(vid) {
        return false;
    }
    // A wing or a leg that is gone is gone in both forms.
    let sides = [Part::WingLeft, Part::WingRight].map(|part| part.slot().map_or(1, |slot| parts[slot]));
    let Some(pose) = world.physics.car_pose(vid) else { return false };
    if sides.contains(&0) || pose.up_y < FOLD_UPRIGHT {
        return false;
    }
    // Fast, it folds only with the room under it that the other form needs to slow down in.
    if vec3::length(pose.velocity) > fold.max_speed && world.physics.car_height(vid).is_none_or(|height| height < fold.clear) {
        return false;
    }
    if !world.physics.shift_car(vid, fold.into) {
        return false;
    }
    {
        let mut vehicle = world.entities.of_mut::<Vehicle>(vid);
        vehicle.kind = fold.into;
        vehicle.controls = CarControls::default();
    }
    // Each form's weapons wait as they were left: a fold is not a way to reload.
    let was = world.entities.get::<Mounts>(vid).cloned();
    let now = world.entities.of_mut::<Folded>(vid).stowed.take().or_else(|| Mounts::fresh(vehicle_def(fold.into).mounts));
    match now {
        Some(mounts) => world.entities.insert(vid, mounts),
        None => world.entities.remove::<(Mounts,)>(vid),
    }
    let mut folded = world.entities.of_mut::<Folded>(vid);
    folded.stowed = was;
    folded.left = (fold.seconds * TICK_RATE as f32).ceil() as u32;
    tracing::debug!(vid, from = kind, into = fold.into, "folded");
    true
}

impl Mechanic for Folding {
    fn on_tick(&mut self, world: &mut World, _dt: f32) {
        let folding: Vec<u32> = world.entities.ids::<With<Vehicle>>().into_iter().filter(|&vid| vehicle_def(world.entities.of::<Vehicle>(vid).kind).folds.is_some()).collect();
        for vid in folding {
            if !world.entities.has::<Folded>(vid) {
                let placed = world.entities.of::<Vehicle>(vid).kind;
                world.entities.insert(vid, Folded { placed, held: false, left: 0, stowed: None });
            }
            // Its pilot, in their seat and not off flying a missile they sent up from it.
            let pilot = world.entities.of::<Seats>(vid).rider(0).filter(|&id| !world.entities.has::<Stepping>(id)).and_then(|id| world.entities.get::<Player>(id).map(|player| (player.seat, player.input)));
            let pressed = pilot.is_some_and(|(seat, input)| seat.is_some_and(|seat| seat.vehicle == vid && !seat.remote) && input.buttons() & BUTTON_FOLD != 0);
            let fresh = {
                let mut folded = world.entities.of_mut::<Folded>(vid);
                let fresh = pressed && !folded.held && folded.left == 0;
                folded.held = pressed;
                folded.left = folded.left.saturating_sub(1);
                fresh
            };
            if fresh {
                fold(world, vid);
            }
        }
    }
}

#[cfg(test)]
mod tests;
