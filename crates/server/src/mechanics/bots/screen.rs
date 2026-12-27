//! Smoke. In a battle the gunner of a vehicle with dischargers, a tank, hides it from the enemy once it has been hit hard, and when what is left of its
//! platoon falls back (`Director`): it turns the turret that way and throws a salvo between the two.

use super::*;
use crate::game::{Mounts, Vehicle};
use shared::mounts::Fire;
use shared::quant::wrap_angle;
use shared::vehicles::vehicle_def;

/// A hit is hard when it costs the vehicle this share of its full health.
const HARD: f32 = 0.2;
/// It has so long to get the turret round in, ticks, to within this of the way, radians: the salvo fans out wider than that.
const IN_TIME: u32 = 5 * TICK_RATE;
const ABOUT_THERE: f32 = 0.3;

/// Smoke a gunner is to throw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    /// Where the enemy is; whoever it is fighting or has just lost, if this does not say.
    from: Option<[f32; 3]>,
    left: u32,
}

impl Screen {
    pub fn against(from: Option<[f32; 3]>) -> Self {
        Self { from, left: IN_TIME }
    }
}

/// Whether losing `lost` at once was a hard hit for vehicle `vid`.
pub(super) fn hit_hard(world: &World, vid: u32, lost: u8) -> bool {
    world.entities.get::<Vehicle>(vid).is_some_and(|vehicle| f32::from(lost) >= HARD * f32::from(vehicle_def(vehicle.kind).hp))
}

/// Whether whoever has seat `seat` of vehicle `vid` has a salvo of smoke ready.
fn loaded(world: &World, vid: u32, seat: usize) -> bool {
    let ready = |mounts: &Mounts| mounts.defs.iter().zip(&mounts.state).any(|(def, mount)| def.seat == seat && matches!(def.fire, Fire::Salvo { .. }) && mount.ammo > 0 && mount.cooldown == 0);
    world.entities.get::<Mounts>(vid).is_some_and(ready)
}

/// The heading gunner `bot`, in `seat` of vehicle `vid` with its eye at `eye`, turns the turret to for the smoke it is to throw, if any, and
/// whether it throws it now, with the turret at heading `turret`.
pub(super) fn throw(world: &World, bot: &mut Bot, (vid, seat): (u32, usize), eye: [f32; 3], turret: f32) -> Option<(f32, bool)> {
    let screen = bot.screen.take().filter(|screen| screen.left > 0 && loaded(world, vid, seat))?;
    let rest = Screen { left: screen.left - 1, ..screen };
    let Some(from) = screen.from.or((bot.mode == BotMode::Pursue).then_some(bot.sight.last_seen)) else {
        bot.screen = Some(rest);
        return None;
    };
    if senses::smoke_hides(world, eye, from) {
        return None;
    }
    let yaw = heading(eye, from);
    let there = wrap_angle(turret - yaw).abs() < ABOUT_THERE;
    bot.screen = (!there).then_some(rest);
    Some((yaw, there))
}
