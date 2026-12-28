//! An airfield's apron (`shared::airfield`, GAME-MODES.md#the-front): an aircraft standing on it is seen to. Its bombs are hung again
//! (`Gunnery`) and its damage is mended, both within `SEEN_TO_SECONDS`. In a world with airfields bombs come from nowhere else.

use super::{Mechanic, mend};
use crate::entities::With;
use crate::game::{Burning, Vehicle, World};
use shared::airfield::Field;
use shared::consts::TICK_RATE;
use shared::protocol::PROJECTILE_BOMB;
use shared::mounts::{Ammo, Fire, MountDef, Refill};
use shared::vehicles::vehicle_def;
use sim::CarPose;

/// How long it takes for an aircraft that is as good as gone, seconds.
const SEEN_TO_SECONDS: f32 = 25.0;
/// It has to stand still, or as good as, m/s.
const STANDS: f32 = 1.0;

#[derive(Default)]
pub struct Apron;

impl Mechanic for Apron {
    fn on_tick(&mut self, world: &mut World, _dt: f32) {
        if world.map.airfields.is_empty() {
            return;
        }
        for vid in world.entities.ids::<With<Vehicle>>() {
            if seen_to(world, vid) && !world.entities.dead(vid) && !world.entities.has::<Burning>(vid) {
                mend::mend(world, vid, world.tick % (SEEN_TO_SECONDS * TICK_RATE as f32) as u32, SEEN_TO_SECONDS);
            }
        }
    }
}

/// Whether vehicle `vid` is an aircraft that stands on an apron.
fn seen_to(world: &World, vid: u32) -> bool {
    let flies = world.entities.get::<Vehicle>(vid).is_some_and(|vehicle| vehicle_def(vehicle.kind).body.flies);
    flies && world.physics.car_pose(vid).is_some_and(|pose| stands(world, &pose))
}

fn stands(world: &World, pose: &CarPose) -> bool {
    let [x, _, z] = pose.position;
    shared::vec3::length(pose.velocity) < STANDS && world.map.airfields.iter().any(|airfield| Field::of(airfield).on_apron([x, z]))
}

/// How mount `def` of the vehicle at `pose` gets more of what it can run out of: `None` for the bombs of an aircraft away from
/// the apron, in a world that has one.
pub(super) fn restocks(world: &World, def: &MountDef, ammo: Ammo, pose: &CarPose) -> Option<Refill> {
    if world.map.airfields.is_empty() || !matches!(def.fire, Fire::Drop { kind: PROJECTILE_BOMB, .. }) {
        return Some(ammo.refill);
    }
    stands(world, pose).then(|| Refill::Regrow((SEEN_TO_SECONDS * TICK_RATE as f32) as u32 / u32::from(ammo.full).max(1)))
}
