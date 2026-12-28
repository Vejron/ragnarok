//! Where on a soldier's body a hit lands, and what comes off a dead one (SOLDIER.md#body-parts). A soldier has one
//! health, their `Health`: a round takes from it by what it goes through on its way (`part_hit`, `shared::anatomy`),
//! so any part can be the death of them. Nobody alive loses a limb. A body comes apart as it dies: a blast that kills
//! can take the limb nearest it (`limb_near`), and an ape the one it pulls (`tearing`). What is gone is kept in
//! `Torn`, for the clients to draw the body without it.

use super::life::{Body, body};
use crate::entities::Component;
use crate::game::{Player, World};
use shared::anatomy;
use shared::consts::*;
use shared::protocol::*;

/// The limbs (`LIMB_*`) a dead soldier lies without: absent while the body is whole.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Torn(pub u8);

/// Whether entity `id` has a soldier's body, with a head and limbs: a player, or a driver of the traffic
/// (TRAFFIC.md).
pub fn bodied(world: &World, id: u32) -> bool {
    world.entities.has::<Player>(id) || world.entities.has::<super::Driver>(id)
}

/// Which way the body of entity `id` faces, radians (0 faces -Z), and whether it lies prone.
pub(super) fn facing(world: &World, id: u32) -> Option<(f32, bool)> {
    match world.entities.get::<Player>(id) {
        Some(player) => Some((player.character.yaw, player.character.prone)),
        None => world.entities.get::<super::Driver>(id).and(world.entities.get::<crate::entities::Transform>(id)).map(|transform| (transform.yaw, false)),
    }
}

/// The `LIMB_*` on one side: the left (`-x` of its facing) or the right.
fn side(left: bool, arm: bool) -> u8 {
    match (arm, left) {
        (true, true) => LIMB_ARM_L,
        (true, false) => LIMB_ARM_R,
        (false, true) => LIMB_LEG_L,
        (false, false) => LIMB_LEG_R,
    }
}

/// `point` in the frame of a body centred at `centre` facing `yaw` (0 faces -Z): to its right, up, and
/// ahead of it.
fn local(centre: [f32; 3], yaw: f32, point: [f32; 3]) -> [f32; 3] {
    turned(yaw, std::array::from_fn(|i| point[i] - centre[i]))
}

/// The direction `v` as one who faces `yaw` has it: to their right, up, and ahead.
fn turned(yaw: f32, [x, y, z]: [f32; 3]) -> [f32; 3] {
    let (sin, cos) = yaw.sin_cos();
    [x * cos - z * sin, y, -x * sin - z * cos]
}

/// The limb at `point` on a soldier's body centred at `centre` facing `yaw`, if it is one: standing, a
/// leg below the hips and an arm out to the side of the chest; lying down, a leg in the back half of the
/// body and an arm out to the side of the front.
pub fn limb_at(centre: [f32; 3], yaw: f32, prone: bool, point: [f32; 3]) -> Option<u8> {
    let [x, y, ahead] = local(centre, yaw, point);
    let left = x < 0.0;
    if prone {
        return if ahead < -0.1 {
            Some(side(left, false))
        } else if x.abs() > ARM_ZONE_X {
            Some(side(left, true))
        } else {
            None
        };
    }
    if y < HIP_ZONE_Y {
        Some(side(left, false))
    } else if y < HEAD_ZONE_Y && x.abs() > ARM_ZONE_X {
        Some(side(left, true))
    } else {
        None
    }
}

/// How far a round is taken to go on through a body it meets, metres: out the other side of anyone.
pub const THROUGH: f32 = 3.0;

/// What of entity `victim`, as their body was `back` ticks ago, a round from `origin` along `dir` that meets it `t`
/// metres along goes through on its way to `far`: the deadliest part of a soldier in its way (`anatomy::struck`), or,
/// where it passes between them all, the zone it met the body in. An ape on its hands is a head and a body, and so
/// is a creature.
pub fn part_hit(world: &World, victim: u32, origin: [f32; 3], dir: [f32; 3], t: f32, far: f32, back: u32) -> u8 {
    let Some(body) = body(world, victim, back) else { return PART_TORSO };
    let point: [f32; 3] = shared::vec3::along(origin, dir, t);
    let zone = if body.is_head(point) { PART_HEAD } else { PART_TORSO };
    let ape = world.entities.get::<Player>(victim).is_some_and(|player| player.character.ape.is_some());
    let Some((yaw, _)) = facing(world, victim).filter(|_| !ape) else { return zone };
    // Whoever sits in a vehicle sits the way it faces.
    let yaw = body.vehicle.and_then(|vid| world.physics.car_pose(vid)).map_or(yaw, |pose| pose.yaw());
    let (from, along) = in_parts(&body, yaw, origin, dir);
    anatomy::struck(from, along, far).unwrap_or_else(|| {
        let limb = body.limb_at(yaw, point).filter(|_| zone == PART_TORSO && body.vehicle.is_none());
        limb.unwrap_or(zone)
    })
}

/// A ray from `origin` along `dir` in the frame `shared::anatomy` measures the parts of `body` in, facing `yaw`.
fn in_parts(body: &Body, yaw: f32, origin: [f32; 3], dir: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let (from, along) = (local(body.zones, body.lying.unwrap_or(yaw), origin), turned(body.lying.unwrap_or(yaw), dir));
    // On its front, the way the head lies is up along the body, and the ground is ahead of it.
    let laid = |[x, y, ahead]: [f32; 3]| if body.lying.is_some() { [x, ahead, -y] } else { [x, y, ahead] };
    (laid(from), laid(along))
}

/// The limb of soldier `victim` nearest a blast at `point`: a leg when it goes off below the hips (a
/// grenade at their feet), an arm otherwise; on the side it is on. None for anyone seated, or for an ape, which
/// there is nothing to draw without one.
pub(super) fn limb_near(world: &World, victim: u32, point: [f32; 3]) -> Option<u8> {
    let body = body(world, victim, 0).filter(|body| body.vehicle.is_none())?;
    if is_ape(world, victim) {
        return None;
    }
    let (yaw, prone) = facing(world, victim)?;
    // A body the server has lying (knocked down by this blast itself) is measured as it lies, as a
    // round's limb is (`Body::limb_at`): its zones are about the lying centre.
    let (yaw, prone) = body.lying.map_or((yaw, prone), |lying| (lying, true));
    let [x, y, _] = local(body.zones, yaw, point);
    Some(side(x < 0.0, !prone && y >= HIP_ZONE_Y))
}

/// Whether player `id` is an ape (APE.md), whose limbs stay on whatever is done to them.
pub(super) fn is_ape(world: &World, id: u32) -> bool {
    world.entities.get::<Player>(id).is_some_and(|player| player.ape)
}

/// The limbs the dead soldier `id` lies without (`LIMB_*`).
pub fn torn(world: &World, id: u32) -> u8 {
    world.entities.get::<Torn>(id).map_or(0, |torn| torn.0)
}

/// Makes soldier `id` whole, for a fresh life, and forgets the last hit.
pub fn restore(world: &mut World, id: u32) {
    world.entities.remove::<Torn>(id);
    world.entities.remove::<Struck>(id);
}

/// The last hit a soldier or a wild animal took this life (replicated as `struck`), so others see it
/// flinch and bleed.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Struck {
    /// Hits so far this life, modulo 256.
    pub count: u8,
    /// `PART_*`, or a limb's `LIMB_*`.
    pub part: u8,
    pub amount: u8,
    /// Where it came from, the bearing in the world (`combat::bearing`'s).
    pub yaw: i16,
    /// Where on the body it struck, cm from the point the soldier is drawn from (their head, in a
    /// seat); all zero when not known (a blast).
    pub at: [i16; 3],
}

/// Notes that player or wild animal `id` was struck in `part` (`PART_*`) for `amount`, from `from` if known, at
/// `offset` metres from the point they hang from if a round found the spot.
pub fn struck(world: &mut World, id: u32, part: u8, amount: u8, from: Option<[f32; 3]>, offset: Option<[f32; 3]>) {
    if !bodied(world, id) && !world.entities.has::<super::wildlife::Wild>(id) {
        return;
    }
    let count = world.entities.get::<Struck>(id).map_or(0, |struck| struck.count).wrapping_add(1);
    let at = super::life::mark(world, id);
    let yaw = from.map_or(0, |from| super::combat::bearing(at, from));
    let at = offset.map_or([0; 3], |offset| offset.map(|metres| (metres * 100.0).round().clamp(-32767.0, 32767.0) as i16));
    world.entities.insert(id, Struck { count, part, amount, yaw, at });
}

#[cfg(test)]
mod tests;
