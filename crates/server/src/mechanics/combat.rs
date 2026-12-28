use shared::vec3;
use super::Mechanic;
use super::armor::Outcome;
use super::bots::{HEAR_BLAST, make_noise, make_shot};
use super::life::{Harm, blasted, body, damage_entity, exposure, first_hurtbox_hit};
use super::spawn;
use crate::battle::favour;
use super::projectiles::{self, Flying, Stage};
use crate::entities::{Health, HurtBy, Respawn, With};
use crate::events::Hooks;
use crate::game::{Bot, Damaged, Died, Doomed, Drone, Felled, Hands, Player, Seats, TEAM_NONE, Vehicle, World, Wreck};
use sim::Obj;
use shared::consts::*;
use shared::armor::Pen;
use shared::items::*;
use shared::vehicles::{Exposure, Fall, crew_gun, vehicle_def};
use shared::protocol::{BulletSpawn, ClientAim, ItemSlot, LIMB_ARMS, PROJECTILE_BULLET, PROJECTILE_FLARE, PROJECTILE_GRENADE, PROJECTILE_ROCKET, ShotEvent, WEAPON_FLARE, WEAPON_GLASS, WEAPON_PELLET, WEAPON_RIFLE, WEAPON_WRECK};
use shared::world::GRAVE_HP;
use shared::quant::{from_cm, from_cm_i16, from_mrad, from_tenth_mrad, to_cm, to_cm_i16, to_mrad};

/// Health, death, the items in the hotbar and what blasts do to people and vehicles.
///
/// Players live by `Health`, hurt through `life::damage_entity` as everything is. A dead player lies
/// where they fell, can be neither hit nor hurt, and comes back at a spawn point when their `Respawn`
/// has counted down, with full health and a fresh loadout.
///
/// What `BUTTON_FIRE` does depends on the item in the selected hotbar slot: a gun is a hitscan
/// from the eye along the look direction, a grenade is thrown, a bandage is applied. Seated
/// players use nothing (a gunner's trigger belongs to the gun) except a car's passengers, who fire
/// their own guns from their seat.
pub struct Combat;

/// Hop given to a soldier at the centre of a blast; it fades with distance.
const BLAST_HOP: f32 = 7.0;
const BLAST_HOP_MIN: f32 = 3.0;
/// A blast throws soldiers out to this many times the radius it hurts them in, and the push fades
/// gently, as `1 - (distance / reach)²`: well outside where it hurts it still knocks them down.
const BLAST_PUSH_REACH: f32 = 2.0;

/// How hard (m/s) a blast with `knock` at its centre and pushing out to `reach` throws a soldier
/// `distance` from it, at most `KNOCK_MAX_SPEED`; and the share of its full force that is.
pub fn blast_push(knock: f32, reach: f32, distance: f32) -> (f32, f32) {
    let falloff = (1.0 - (distance / reach).powi(2)).max(0.0);
    ((knock * falloff).min(KNOCK_MAX_SPEED), falloff)
}

/// Pitch beyond this is not a thing a client can send; clamp so a forged frame can't aim at the sky's far side.
pub(super) const MAX_PITCH: f32 = 1.5;

/// Unit look direction for a soldier facing `yaw` and looking `pitch` (+ is up). Yaw 0 faces -Z.
pub fn look(yaw: f32, pitch: f32) -> [f32; 3] {
    [-yaw.sin() * pitch.cos(), pitch.sin(), -yaw.cos() * pitch.cos()]
}

/// Distance along a unit-direction ray at which it first enters a vertical capsule, if within
/// `max`. The capsule's centre is `centre`; it spans `half_height` above and below it, plus `radius`.
pub fn ray_capsule(origin: [f32; 3], dir: [f32; 3], centre: [f32; 3], half_height: f32, radius: f32, max: f32) -> Option<f32> {
    let rel = [origin[0] - centre[0], origin[1] - centre[1], origin[2] - centre[2]];
    let mut best: Option<f32> = None;
    let mut consider = |t: f32| {
        if t >= 0.0 && t <= max && best.is_none_or(|b| t < b) {
            best = Some(t);
        }
    };
    // Already inside: the shot starts in the body.
    let (inside_y, flat) = (rel[1].abs() <= half_height, rel[0].hypot(rel[2]));
    if inside_y && flat <= radius {
        return Some(0.0);
    }
    // The cylinder wall: a circle in the XZ plane, limited to the straight section.
    let a = dir[0] * dir[0] + dir[2] * dir[2];
    if a > 1e-9 {
        let b = rel[0] * dir[0] + rel[2] * dir[2];
        let c = rel[0] * rel[0] + rel[2] * rel[2] - radius * radius;
        let disc = b * b - a * c;
        if disc >= 0.0 {
            let t = (-b - disc.sqrt()) / a;
            if (rel[1] + dir[1] * t).abs() <= half_height {
                consider(t);
            }
        }
    }
    // The two end caps.
    for cap in [half_height, -half_height] {
        let to = [rel[0], rel[1] - cap, rel[2]];
        let b = to[0] * dir[0] + to[1] * dir[1] + to[2] * dir[2];
        let c = to[0] * to[0] + to[1] * to[1] + to[2] * to[2] - radius * radius;
        let disc = b * b - c;
        if disc >= 0.0 {
            let t = -b - disc.sqrt();
            // Only the outer half of the sphere is a cap; the rest is inside the cylinder.
            if (rel[1] + dir[1] * t - cap) * cap.signum() >= 0.0 {
                consider(t);
            }
        }
    }
    best
}

/// How many ticks back a shooter whose frame showed server tick `view` was looking, as the server
/// sees it at tick `now`: never forwards, and never more than `MAX_REWIND_TICKS`.
pub fn rewind_ticks(now: u32, view: u16) -> u32 {
    let back = (now as u16).wrapping_sub(view) as i16;
    (back.max(0) as u32).min(MAX_REWIND_TICKS)
}

/// Whether player `id` sits inside armour: in a seat of a vehicle whose crew is sealed in, a tank
/// or the like, where small arms cannot reach them.
pub fn armoured(world: &World, id: u32) -> bool {
    let seat = world.entities.get::<Player>(id).and_then(|player| player.seat).filter(|seat| !seat.remote);
    seat.and_then(|seat| world.entities.get::<crate::game::Vehicle>(seat.vehicle)).is_some_and(|vehicle| shared::vehicles::vehicle_def(vehicle.kind).crew.shut())
}

/// Where player `id` is: on foot (or flying a drone) where they stand, seated where their vehicle is.
pub fn position_of(world: &World, id: u32) -> Option<[f32; 3]> {
    let player = world.entities.get::<Player>(id)?;
    match player.seat {
        Some(seat) if !seat.remote => world.physics.car_pose(seat.vehicle).map(|pose| pose.position),
        _ => Some(player.character.position),
    }
}

/// Whether players `a` and `b` are on the same team, which spares each other. `TEAM_NONE` is no team.
pub fn same_team(world: &World, a: u32, b: u32) -> bool {
    let team = |id| world.entities.get::<Player>(id).map_or(TEAM_NONE, |p: &Player| p.team);
    team(a) != TEAM_NONE && team(a) == team(b)
}

/// Yaw (0 faces -Z, as for a look) from `at` towards `from`, in milliradians.
pub fn bearing(at: [f32; 3], from: [f32; 3]) -> i16 {
    to_mrad((-(from[0] - at[0])).atan2(-(from[2] - at[2])))
}

/// Whether a round that reaches `t` along `dir` from `origin` hits `victim` (where it stood `back`
/// ticks ago) in the head.
pub(super) fn is_headshot(world: &World, victim: u32, origin: [f32; 3], dir: [f32; 3], t: f32, back: u32) -> bool {
    body(world, victim, back).is_some_and(|body| body.is_head(vec3::along(origin, dir, t)))
}

/// What a blast does where it lands.
pub struct Blast {
    pub point: [f32; 3],
    pub radius: f32,
    /// Damage at the centre, falling off linearly to zero at `radius`.
    pub damage: f32,
    /// Knockback speed at the centre, m/s.
    pub knock: f32,
    /// Where it came from. A soldier right on the point is thrown along this.
    pub dir: [f32; 3],
    pub attacker: Option<u32>,
    pub weapon: u8,
}

/// How far off the surface it struck a blast is taken to spread from, metres, and how far over that
/// again, where there is room: a dip in the ground or a kerb is no cover.
const BLAST_OFF_SURFACE: f32 = 0.1;
const BLAST_LIFT: f32 = 0.3;

impl Blast {
    /// Where it spreads from, to what it can reach past cover (`life::exposure`): a little back the way
    /// its shell came, clear of what that struck, or over where a charge lay (`dir` straight up), and up.
    pub fn heart(&self, world: &World) -> [f32; 3] {
        let back = if self.dir[1] >= 1.0 { BLAST_OFF_SURFACE } else { -BLAST_OFF_SURFACE };
        let from = vec3::along(self.point, self.dir, back);
        let up = [0.0, 1.0, 0.0];
        let room = world.physics.cast_ray_static(from, up, BLAST_LIFT + BLAST_OFF_SURFACE).map_or(BLAST_LIFT, |t| (t - BLAST_OFF_SURFACE).max(0.0));
        vec3::along(from, up, room)
    }

    /// How near a house's wall or a placed cube has to be for it to be blown open, metres, and so to
    /// cover nobody: 0 for a blast too small to bite (`bite_building`).
    pub fn breach(&self) -> f32 {
        // Where the bite, which shrinks with the distance to the wall, is as big as that distance.
        let reach = self.radius * CARVE_REACH / (1.0 + CARVE_REACH / 2.0);
        if reach < CARVE_MIN_RADIUS { 0.0 } else { reach }
    }
}

/// A vehicle the blast's shell struck directly: what it struck (`on`) takes `DIRECT_SHARE` of the
/// damage times `scale` (what its armor made of the shot: nothing when the plate stopped it). Struck on
/// the hull, that is instead of the damage its distance from the centre would give; struck on a turret
/// or a part outside the hull, the part takes it alone and the hull only the splash that reaches it.
#[derive(Clone, Copy)]
pub struct Direct {
    pub vehicle: u32,
    pub scale: f32,
    pub on: Struck,
}

/// What on a vehicle a shell struck.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Struck {
    Hull,
    Turret,
    /// A frail part outside the hull (`Part::frail`), by its slot.
    Part(usize),
}

/// Throws and hurts the people in reach, as far as their cover leaves them open to it
/// (`life::exposure`), and shoves and hurts the vehicles.
pub fn blast(world: &mut World, blast: Blast) {
    blast_at(world, blast, None);
}

/// [`blast`], for a shell that struck vehicle `direct.vehicle` itself.
pub fn blast_at(world: &mut World, blast: Blast, direct: Option<Direct>) {
    burst(world, blast, direct, None);
}

/// [`blast`], for one that vehicle `spare` makes itself and does not feel (a Titan's landing): neither
/// it nor a soldier it holds in a fist is hurt or thrown.
pub fn blast_sparing(world: &mut World, blast: Blast, spare: u32) {
    burst(world, blast, None, Some(spare));
}

fn burst(world: &mut World, blast: Blast, direct: Option<Direct>, spare: Option<u32>) {
    make_noise(world, blast.point, blast.attacker, HEAR_BLAST);
    let spared = |world: &World, id: u32| spare.is_some() && world.entities.get::<Player>(id).and_then(|player| player.held).map(|fist| fist.titan) == spare;
    // As they stood when it went off: being knocked flat by it does not bring them nearer.
    let mut bodies = blasted(world, &blast);
    bodies.retain(|&(id, _)| !spared(world, id));
    let heart = blast.heart(world);
    // Soldiers are thrown; everything in the open is hurt, below.
    for id in world.entities.ids::<With<Player>>() {
        if !world.entities.alive(id) || spared(world, id) {
            continue;
        }
        let player = world.entities.of::<Player>(id);
        if !player.embodied() {
            continue;
        }
        let away: [f32; 3] = vec3::sub(player.character.position, blast.point);
        let distance = vec3::length(away);
        let reach = blast.radius * BLAST_PUSH_REACH;
        if distance >= reach || blast.knock <= 0.0 {
            continue;
        }
        let exposed = body(world, id, 0).map_or(1.0, |body| exposure(world, &body, heart, blast.breach()));
        if exposed <= 0.0 {
            continue;
        }
        let (power, falloff) = blast_push(blast.knock, reach, distance);
        let (power, falloff) = (power * exposed, falloff * exposed);
        // Hard enough, it knocks them down: thrown, then lying there until they get up (SOLDIER.md#knockdown).
        let down = super::lies_for(world, id, power);
        let mut player = world.entities.of_mut::<Player>(id);
        let c = &mut player.character;
        let flat = away[0].hypot(away[2]);
        // Right on the blast there is no "away": follow where it came from instead.
        let (dx, dz) = if flat > 0.1 { (away[0] / flat, away[2] / flat) } else { (blast.dir[0], blast.dir[2]) };
        c.knock = [dx * power, dz * power];
        c.vy = BLAST_HOP_MIN + (BLAST_HOP - BLAST_HOP_MIN) * falloff;
        c.grounded = false;
        c.ride = 0;
        if down > 0 {
            world.physics.knock_down(c, down);
            player.interrupt();
        }
        tracing::debug!(distance, power, down, "player blasted");
    }
    // The limb nearest it first: a blast that kills still takes off the limb it used up.
    for (id, amount) in bodies {
        super::limbs::blasted(world, id, blast.point, amount, blast.attacker);
        damage_entity(world, id, Harm::new(amount, blast.attacker, blast.weapon).from(blast.point));
    }
    let mut reached = world.physics.blast_cars(blast.point, blast.radius, spare);
    // A shell that struck a vehicle's edge may burst further from its centre than the blast reaches.
    if let Some(direct) = direct.filter(|direct| !reached.iter().any(|&(vid, _)| vid == direct.vehicle)) {
        reached.push((direct.vehicle, 0.0));
    }
    for (vid, falloff) in reached {
        let direct = direct.filter(|direct| direct.vehicle == vid);
        // A turret or a part outside the hull that the shell struck takes the direct hit itself...
        if let Some(direct) = direct.filter(|direct| direct.on != Struck::Hull)
            && !spares(world, vid, blast.attacker)
        {
            let amount = (blast.damage * super::armor::DIRECT_SHARE * direct.scale).round().min(255.0) as u8;
            match direct.on {
                Struck::Turret => super::armor::damage_turret(world, vid, amount, blast.attacker),
                Struck::Part(slot) => {
                    super::armor::hit_part(world, vid, slot, f32::from(amount), blast.attacker, false);
                }
                Struck::Hull => {}
            }
            part_struck(world, vid, amount, blast.attacker, blast.point);
        }
        // ...and the hull only what reaches it.
        let hull_direct = direct.filter(|direct| direct.on == Struck::Hull);
        let dealt = match hull_direct {
            Some(direct) => blast.damage * super::armor::DIRECT_SHARE * direct.scale,
            // Splash is mostly turned by armour plate.
            None if super::armor::armoured(world, vid) => blast.damage * falloff * super::armor::SPLASH_ARMOURED,
            None => blast.damage * falloff,
        };
        let amount = dealt.round().min(255.0) as u8;
        // A shell that struck the vehicle has had its say about the tracks and parts already.
        if direct.is_none() {
            super::armor::blast_parts(world, vid, blast.point, blast.damage * falloff.max(0.0), blast.attacker);
        }
        // A shell that struck it shows its number where it burst; splash, in the vehicle's middle.
        damage_vehicle_at(world, vid, amount, blast.attacker, hull_direct.map(|_| blast.point));
        super::vehicles::shoot_wheels(world, vid, blast.point, dealt, super::vehicles::WHEEL_REACH);
        super::vehicles::doors::blast_doors(world, vid, blast.point, dealt, blast.radius);
    }
    for object in world.physics.objects_near(blast.point, blast.radius) {
        let (distance, scale) = match object {
            Obj::Tree(id) => {
                let Some(tree) = world.tree(id) else { continue };
                let at = [tree.x as f32 / 100.0, tree.base as f32 / 100.0 + tree.trunk_height() as f32 / 200.0, tree.z as f32 / 100.0];
                (vec3::distance(at, blast.point), BLAST_TREE_SCALE)
            }
            // A wall takes the blast at its nearest face, not from the middle of the house.
            Obj::Building(id) => match distance_to_building(world, id, blast.point) {
                Some(distance) => (distance, 1.0),
                None => continue,
            },
            // A piece of a fence or wall, from the nearest point of its line: wire and posts go as a
            // tree does, stone as a house's wall.
            Obj::Line(id) => match world.line_piece(id) {
                Some(piece) => (piece.distance(blast.point), if piece.def.wall { 1.0 } else { BLAST_TREE_SCALE }),
                None => continue,
            },
            Obj::Grave(id) => {
                let Some(grave) = world.grave(id) else { continue };
                (vec3::distance([grave.x, grave.base, grave.z].map(from_cm), blast.point), BLAST_TREE_SCALE)
            }
        };
        let falloff = (1.0 - distance / blast.radius).max(0.0);
        // A bridge has no health of its own to lose: only what is bitten or worn out of it counts.
        if let Obj::Building(id) = object
            && world.is_bridge(id)
        {
            blast_bridge(world, id, &blast, falloff);
            continue;
        }
        damage_object(world, object, (blast.damage * falloff * scale).round().min(u16::MAX as f32) as u16, blast.point, blast.attacker);
        if let Obj::Building(id) = object {
            bite_building(world, id, &blast, falloff);
        }
    }
    // Placed cubes are bitten as far as a wall would be.
    world.blast_cubes(blast.point, blast.radius * CARVE_REACH);
}

/// How much of a blast's radius is a bite out of a wall: the rest is heat and noise. A tank's HE
/// shell (7 m) bites 3.2 m. Lowered from 0.6 so it takes more shells to bring a house down.
pub(crate) const CARVE_REACH: f32 = 0.45;
/// A bite smaller than this, metres, is not worth a collider: splash from far away.
const CARVE_MIN_RADIUS: f32 = 0.8;

/// How much of a blast's damage a bridge's concrete takes without a mark: past it, a blast too weak to
/// bite (`BRIDGE_BITE_DAMAGE`) wears the cell nearest it down (`BRIDGE_CELL_HP`). A 40 mm HE round
/// (42 at its middle) wears 22, so a dozen break one cell; small arms never reach a bridge at all.
const BRIDGE_SHRUG: f32 = 20.0;
/// The least damage, where it reaches a bridge, that bites a piece out of it: a tank's HE shell, a
/// rocket or a mortar bomb, but not the 40 mm.
const BRIDGE_BITE_DAMAGE: f32 = 60.0;
/// How much of a blast's radius bites out of a bridge, where a house loses `CARVE_REACH` of it: a
/// tank's HE shell takes 1.4 m of a deck that would have lost 3.2 m of a house's wall.
const BRIDGE_CARVE_REACH: f32 = 0.2;

/// What `blast` does to bridge section `id`, `falloff` (0..1) of its strength reaching it: a bite of
/// it if strong enough (`BRIDGE_BITE_DAMAGE`), else wear on the cell nearest the blast.
fn blast_bridge(world: &mut World, id: shared::world::ObjId, blast: &Blast, falloff: f32) {
    let force = blast.damage * falloff;
    let radius = blast.radius * BRIDGE_CARVE_REACH * (0.5 + 0.5 * falloff);
    if force >= BRIDGE_BITE_DAMAGE && radius >= CARVE_MIN_RADIUS {
        take_bite(world, id, blast.point, radius);
    } else if force > BRIDGE_SHRUG {
        chip_building(world, id, blast.point, (force - BRIDGE_SHRUG).min(255.0) as u8);
    }
}

/// The least speed, m/s, at which a Titan's fist bites a bridge: a punch, not a hand laid on it.
const BRIDGE_PUNCH_SPEED: f32 = 10.0;
/// The bite a Titan's fist takes of a bridge at `BRIDGE_PUNCH_SPEED`, metres, and how much more for
/// each m/s past it, up to the fist's own size: 1.8 m at 30 m/s.
const BRIDGE_PUNCH_BITE: f32 = 0.8;
const BRIDGE_PUNCH_BITE_PER_SPEED: f32 = 0.05;

/// A Titan's fist, `reach` metres round, hits bridge section `id` at `point` at `speed` m/s: what
/// nothing that drives can do, it bites the concrete out (a slower knock does nothing).
pub fn punch_bridge(world: &mut World, id: shared::world::ObjId, point: [f32; 3], reach: f32, speed: f32) {
    if speed < BRIDGE_PUNCH_SPEED {
        return;
    }
    let radius = (BRIDGE_PUNCH_BITE + (speed - BRIDGE_PUNCH_SPEED) * BRIDGE_PUNCH_BITE_PER_SPEED).min(reach);
    take_bite(world, id, point, radius);
}

/// Takes a bite out of standing building `id` where `blast` landed. A blast that was weak by the time it reached the wall bites less.
fn bite_building(world: &mut World, id: shared::world::ObjId, blast: &Blast, falloff: f32) {
    let radius = blast.radius * CARVE_REACH * (0.5 + 0.5 * falloff);
    if radius < CARVE_MIN_RADIUS {
        return;
    }
    take_bite(world, id, blast.point, radius);
}

/// A round of `damage` lands on standing building `id` at `point`.
fn chip_building(world: &mut World, id: shared::world::ObjId, point: [f32; 3], damage: u8) {
    world.chip(id, point, damage);
}

/// Cuts `radius` metres of standing building `id` away around `point`.
fn take_bite(world: &mut World, id: shared::world::ObjId, point: [f32; 3], radius: f32) {
    world.carve(id, point, radius);
}

/// A vehicle of `kind` drives into standing building `id` at `point`, `dv` m/s of speed taken out of
/// it in one step: the piece of wall it hit breaks out, and a hard enough hit breaks a hole
/// (`sim::breach`). Returns the share of its speed the vehicle goes on through the hole with, for a
/// kind that does and a wall that broke.
pub fn ram_building(world: &mut World, id: shared::world::ObjId, point: [f32; 3], dv: f32, kind: u8) -> Option<f32> {
    // Nothing that drives breaks a bridge; a Titan's fist does (`punch_bridge`).
    if world.is_bridge(id) {
        return None;
    }
    let weighed = dv * vehicle_def(kind).body.ram;
    chip_building(world, id, point, (weighed * RAM_CHIP_PER_DV).min(255.0) as u8);
    let breach = sim::breach(kind, dv);
    let broke = breach.is_some_and(|breach| world.carve(id, point, breach.radius).is_some());
    damage_object(world, Obj::Building(id), (weighed * RAM_HP_PER_DV) as u16, point, None);
    breach.filter(|_| broke).and_then(|breach| breach.keep)
}

/// A vehicle drives into placed cubes at `point`, `dv` m/s of speed taken out of it in one step, as
/// into a wall (`ram_building`): the cube it hit takes the knock, and a hard enough hit takes a bite.
pub fn ram_cubes(world: &mut World, point: [f32; 3], dv: f32, kind: u8) {
    // The contact is on the cube's face: its middle is half a cube in.
    if let Some(pos) = world.construct.nearest(point.map(to_cm), shared::carve::CELL) {
        world.chip_cube(pos, (dv * vehicle_def(kind).body.ram * RAM_CHIP_PER_DV).min(255.0) as u8);
    }
    if let Some(breach) = sim::breach(kind, dv) {
        world.blast_cubes(point, breach.radius);
    }
}

/// Cell damage per m/s a vehicle loses to a wall: a cell has 40, so a hit of 5 m/s breaks one out.
const RAM_CHIP_PER_DV: f32 = 8.0;
/// Building health taken per m/s.
const RAM_HP_PER_DV: f32 = 12.0;

/// What a blast's centre damage becomes against a tree: they are tougher than people to
/// a rifle but not to a rocket.
const BLAST_TREE_SCALE: f32 = 4.0;

/// A bullet does this much less to a building than its damage: rifles chip walls, they don't fell them.
const BULLET_BUILDING_DIVISOR: u16 = 3;

/// `Destroyed` force of a killing blow that is exactly the object's health.
const FORCE_PER_HEALTH: f32 = 64.0;

/// Takes `amount` health off a building, a tree, a piece of a fence or wall or a tombstone. Any of them but a building at
/// zero is destroyed: its collider goes, and everyone is told, with the way it falls (away from
/// `from`, where the damage came from). A
/// building never comes down: its health stops at 1, the worst damage stage, which it shows by colour.
/// Returns whether this destroyed it.
pub fn damage_object(world: &mut World, object: Obj, amount: u16, from: [f32; 3], by: Option<u32>) -> bool {
    // A young tree growing back (DESTRUCTION.md#regrowth) stands, and can be felled again.
    let young = world.felled.contains(&object) && world.destroyed.iter().any(|felled| felled.object == object && felled.stage == GROWN_YOUNG);
    if amount == 0 || (world.felled.contains(&object) && !young) {
        return false;
    }
    // Full health and where it stands, in metres.
    let (full, at) = match object {
        Obj::Tree(id) => match world.tree(id) {
            Some(tree) if young => (((f32::from(tree.hp()) * TREE_YOUNG_SCALE) as u16).max(1), [tree.x as f32 / 100.0, tree.z as f32 / 100.0]),
            Some(tree) => (tree.hp(), [tree.x as f32 / 100.0, tree.z as f32 / 100.0]),
            None => return false,
        },
        Obj::Building(id) => match world.building(id) {
            Some(building) => {
                let [x, z] = building.centre();
                (building.hp(), [x as f32 / 100.0, z as f32 / 100.0])
            }
            None => return false,
        },
        Obj::Line(id) => match world.line_piece(id) {
            Some(piece) => {
                let [x, _, z] = piece.centre();
                (piece.def.hp, [x, z])
            }
            None => return false,
        },
        Obj::Grave(id) => match world.grave(id) {
            Some(grave) => (GRAVE_HP, [grave.x, grave.z].map(from_cm)),
            None => return false,
        },
    };
    let before = world.damage_stage(object);
    let left = world.object_hp.get(&object).copied().unwrap_or(full).saturating_sub(amount);
    let left = if matches!(object, Obj::Building(_)) { left.max(1) } else { left };
    if left > 0 {
        world.object_hp.insert(object, left);
        // Buildings show it: a worse stage, or a blast big enough to leave a mark.
        if let Obj::Building(id) = object {
            let stage = world.damage_stage(object).unwrap_or(0);
            let worse = before.is_some_and(|before| stage > before);
            let marked = amount >= DAMAGE_MARK_MIN;
            if worse || marked {
                world.fresh.damaged.push((id, stage, marked.then_some(from)));
            }
        }
        return false;
    }
    world.object_hp.remove(&object);
    if !world.physics.destroy(object) {
        return false;
    }
    // `look`'s convention: yaw 0 faces -Z.
    let yaw = to_mrad((-(at[0] - from[0])).atan2(-(at[1] - from[2])));
    let felled = Felled { object, yaw, since: world.tick, stage: GROWN_LOG, for_good: false };
    match world.destroyed.iter_mut().find(|felled| felled.object == object) {
        // A young tree felled again starts over.
        Some(again) => *again = felled,
        None => world.destroyed.push(felled),
    }
    world.felled.insert(object);
    if let (Obj::Tree(_), Some(by)) = (object, by) {
        super::credit(world, by, |stats| stats.trees += 1);
    }
    // How hard it was hit, for the way it falls: a killing blow of its own health is 64, and
    // four times that or more is the most violent a client shows.
    let force = (amount as f32 / full.max(1) as f32 * FORCE_PER_HEALTH).min(255.0) as u8;
    world.fresh.destroyed.push((object, yaw, force));
    true
}

/// How close `point` is to building `id`'s bounding box, metres: 0 inside it.
fn distance_to_building(world: &World, id: shared::world::ObjId, point: [f32; 3]) -> Option<f32> {
    let building = world.building(id)?;
    let [min_x, min_z, max_x, max_z] = building.bounds();
    let (bottom, top) = (building.base as f32 / 100.0, (building.base + building.height) as f32 / 100.0);
    let outside = |lo: f32, hi: f32, v: f32| (lo - v).max(v - hi).max(0.0);
    let (dx, dy, dz) = (outside(min_x as f32 / 100.0, max_x as f32 / 100.0, point[0]), outside(bottom, top, point[1]), outside(min_z as f32 / 100.0, max_z as f32 / 100.0, point[2]));
    Some((dx * dx + dy * dy + dz * dz).sqrt())
}

/// Takes `amount` health off vehicle `vid`, and says so (`Damaged`, with who was aboard), as struck in
/// its middle. Wrecks it at zero.
pub fn damage_vehicle(world: &mut World, vid: u32, amount: u8, attacker: Option<u32>) {
    damage_vehicle_at(world, vid, amount, attacker, None);
}

/// `damage_vehicle`, struck at world point `point` (metres) when it is known, as a round or a shell
/// that landed on it is: the shooter's number shows there rather than in the vehicle's middle.
pub fn damage_vehicle_at(world: &mut World, vid: u32, amount: u8, attacker: Option<u32>, point: Option<[f32; 3]>) {
    let amount = favour::softened(amount, favour::share_of_vehicle(world, vid, attacker));
    wear_vehicle(world, vid, amount, attacker, point);
}

/// The same with nothing softened (`battle::favour`).
fn wear_vehicle(world: &mut World, vid: u32, amount: u8, attacker: Option<u32>, point: Option<[f32; 3]>) {
    let Some(seated) = world.entities.get::<Seats>(vid).map(|seats| seats.riders().collect::<Vec<u32>>()) else { return };
    if spares(world, vid, attacker) {
        return;
    }
    // What is left of the hit on a kind built to take it (`Body::tough`): nothing at all, of a small one.
    let tough = world.entities.get::<Vehicle>(vid).map_or(1.0, |vehicle| shared::vehicles::vehicle_def(vehicle.kind).body.tough);
    let amount = if tough < 1.0 { (f32::from(amount) * tough).round() as u8 } else { amount };
    let Some(mut health) = world.entities.get_mut::<Health>(vid) else { return };
    if !health.alive() || amount == 0 {
        return;
    }
    let before = health.hp;
    health.hp = health.hp.saturating_sub(amount);
    let lost = before - health.hp;
    let wrecked = !health.alive();
    if let Some(id) = attacker {
        world.entities.insert(vid, HurtBy(id));
    }
    let at = world.physics.car_pose(vid).map(|pose| pose.position);
    let from = attacker.and_then(|id| position_of(world, id));
    let struck = point.or_else(|| at.map(|p| [p[0], p[1] + 0.8, p[2]])).unwrap_or([0.0; 3]);
    crate::events::damaged(world, Damaged { victim: vid, lost, attacker, weapon: 0, from, at: struck, head: false, killed: wrecked, part: false, aboard: seated });
    if wrecked {
        // The way the blow went: from whoever struck it, or else from where it landed, to the hull.
        let away = at.and_then(|hull| {
            let source = from.unwrap_or(struck);
            flat([hull[0] - source[0], hull[2] - source[2]])
        });
        doom(world, vid, away);
    }
}

/// Whether `attacker`'s harm passes vehicle `vid` by: a crew's own side spares it, as it spares them on
/// foot, and an officer's fire is for the vehicle their suspect is in alone.
pub fn spares(world: &World, vid: u32, attacker: Option<u32>) -> bool {
    let Some(by) = attacker else { return false };
    // An army's own vehicle with nobody in it is spared too.
    let ours = world.entities.get::<crate::battle::Enlisted>(vid).is_some_and(|enlisted| world.entities.get::<Player>(by).is_some_and(|player| player.team == enlisted.0)) && world.entities.get::<Seats>(vid).is_some_and(Seats::vacant);
    let crewed_by_friends = world.entities.get::<Seats>(vid).is_some_and(|seats| seats.riders().any(|rider| rider != by && same_team(world, by, rider)));
    ours || crewed_by_friends || super::emergency::misses(world, by, vid)
}

/// A part of vehicle `vid` (a wing, a leg, a tail rotor, a turret) lost `lost` to a strike at world
/// point `point`: the shooter sees the hit and its number and those aboard feel it, as for a hit on the
/// hull, but the hull's own health is not touched.
pub fn part_struck(world: &mut World, vid: u32, lost: u8, attacker: Option<u32>, point: [f32; 3]) {
    if lost == 0 {
        return;
    }
    let aboard = world.entities.get::<Seats>(vid).map(|seats| seats.riders().collect::<Vec<u32>>()).unwrap_or_default();
    let from = attacker.and_then(|id| position_of(world, id));
    crate::events::damaged(world, Damaged { victim: vid, lost, attacker, weapon: 0, from, at: point, head: false, killed: false, part: true, aboard });
}

/// Vehicle `vid`'s ammunition goes up: it is a wreck at once, with nobody given the time to get out.
pub fn cook_off(world: &mut World, vid: u32, attacker: Option<u32>) {
    wear_vehicle(world, vid, u8::MAX, attacker, None);
    if world.entities.has::<Doomed>(vid) {
        wreck(world, vid);
    }
}

/// `[x, z]` made a unit vector, or `None` when it is too short to have a way.
fn flat(v: [f32; 2]) -> Option<[f32; 2]> {
    let length = v[0].hypot(v[1]);
    (length > 1e-3).then(|| [v[0] / length, v[1] / length])
}

/// Vehicle `vid`'s health is gone: it can no longer be driven, and burns for `DOOM_TICKS` while its
/// crew gets out (`Vehicles` then calls `wreck`). One on legs loses them at once, and is pushed over
/// along `away`, the way the blow that finished it went (x, z), or backwards when nothing says.
fn doom(world: &mut World, vid: u32, away: Option<[f32; 2]>) {
    // A drone shot down only pops, and its pilot is back in their own body.
    if world.entities.has::<Drone>(vid) {
        super::drones::pop(world, vid);
        return;
    }
    let Some(pose) = world.physics.car_pose(vid) else { return };
    let Some(mut vehicle) = world.entities.get_mut::<Vehicle>(vid) else { return };
    vehicle.controls = Default::default();
    let def = vehicle_def(vehicle.kind);
    let back = pose.world_dir([0.0, 0.0, 1.0]);
    let away = away.or_else(|| flat([back[0], back[2]])).unwrap_or([0.0, 1.0]);
    world.entities.insert(vid, Doomed { ticks: 0, away });
    if def.body.fall == Fall::Topples && !def.spec.lift.afloat() {
        // About the level axis square to `away`, so that its top goes that way.
        let axis = pose.local_dir([away[1], 0.0, -away[0]]);
        world.physics.spin_car(vid, axis.map(|a| a * WRECK_TOPPLE_SPIN));
    }
    tracing::debug!(vid, "vehicle doomed");
}

/// A vehicle's last moment: everyone still inside dies, and it goes up in a blast that can take the
/// next one with it. A light one is thrown into the air as it does; a heavy one, or one lying where
/// it fell, goes up where it is.
pub(crate) fn wreck(world: &mut World, vid: u32) {
    world.entities.remove::<Doomed>(vid);
    // A drone shot down only pops, and its pilot is back in their own body.
    if world.entities.has::<Drone>(vid) {
        super::drones::pop(world, vid);
        return;
    }
    let Some(pose) = world.physics.car_pose(vid) else { return };
    let attacker = world.entities.get::<HurtBy>(vid).map(|by| by.0);
    world.entities.insert(vid, Wreck { left: WRECK_TICKS });
    let Some(mut vehicle) = world.entities.get_mut::<Vehicle>(vid) else { return };
    vehicle.controls = Default::default();
    let crew = world.entities.get_mut::<Seats>(vid).map(|mut seats| seats.take_all()).unwrap_or_default();
    for id in crew {
        if let Some(mut player) = world.entities.get_mut::<Player>(id) {
            player.seat = None;
            player.character.position = pose.position;
        }
        damage_entity(world, id, Harm::new(PLAYER_MAX_HP, attacker, WEAPON_WRECK).unsparing());
    }
    let [x, y, z] = pose.position.map(to_cm);
    world.shots.push(ShotEvent { shooter: attacker.unwrap_or(0), weapon: WEAPON_WRECK, x, y, z, yaw: SHOT_NO_YAW, dip: SHOT_NO_DIP });
    // A submarine or a boat is not thrown: it fills and goes down where it is (`sim`'s `dive` and
    // `boat`).
    let lift = world.entities.get::<Vehicle>(vid).map(|vehicle| shared::vehicles::vehicle_def(vehicle.kind).spec.lift);
    if lift.is_some_and(shared::vehicles::Lift::afloat) {
        blast(world, Blast { point: pose.position, radius: WRECK_BLAST_RADIUS, damage: WRECK_BLAST_DAMAGE, knock: WRECK_BLAST_KNOCK, dir: [0.0, 1.0, 0.0], attacker, weapon: WEAPON_WRECK });
        tracing::debug!(vid, "hull wrecked");
        return;
    }
    let fall = world.entities.get::<Vehicle>(vid).map_or(Fall::Thrown, |vehicle| vehicle_def(vehicle.kind).body.fall);
    match fall {
        Fall::Thrown => {
            // Thrown up a little, so it is plainly not a parked car any more.
            world.physics.kick_car(vid, [0.0, 9.0, 0.0]);
            // ...and tumbling: a roll or a somersault, either way round, picked by the vehicle's id and
            // where it stood so that two wrecks do not turn alike.
            let seed = (vid as f32 * 12.9898 + pose.position[0] * 78.233 + pose.position[2] * 37.719).sin() * 43758.547;
            let pick = seed - seed.floor();
            let rate = WRECK_SPIN * (0.7 + 0.6 * ((pick * 7.0) - (pick * 7.0).floor()));
            let sign = if pick < 0.5 { -1.0 } else { 1.0 };
            let spin = if ((pick * 4.0) as u32).is_multiple_of(2) { [0.0, 0.0, sign * rate] } else { [sign * rate, 0.0, 0.0] };
            world.physics.spin_car(vid, spin);
        }
        // Jolted where it stands, and burns there.
        Fall::Settles => world.physics.kick_car(vid, [0.0, WRECK_JOLT, 0.0]),
        // It has fallen already, and goes up where it lies.
        Fall::Topples => {}
    }
    let blast_of = Blast { point: pose.position, radius: WRECK_BLAST_RADIUS, damage: WRECK_BLAST_DAMAGE, knock: WRECK_BLAST_KNOCK, dir: [0.0, 1.0, 0.0], attacker, weapon: WEAPON_WRECK };
    // A light one is thrown by its own blast as much as by anything; a heavy one does not feel it.
    if fall == Fall::Thrown {
        blast(world, blast_of);
    } else {
        blast_sparing(world, blast_of, vid);
    }
    tracing::debug!(vid, "vehicle wrecked");
}

/// Fires a rocket from player `id`'s launcher `launcher` (an `ITEM_*`), from the eye towards what the
/// crosshair is on (along the look down its sight). The launch is a shot event of the launcher's weapon
/// where the rocket leaves, and the blast is as hard as the launcher's damage.
fn fire_rocket(world: &mut World, id: u32, launcher: u8) {
    let Some(item) = def(launcher) else { return };
    let Some(Aim { origin: eye, dir, .. }) = aim(world, id, item) else { return };
    // Up against a wall it bursts right there instead of starting on its far side.
    let reach = world.physics.cast_ray(eye, dir, ROCKET_MUZZLE, 0);
    let start: [f32; 3] = vec3::along(eye, dir, reach.unwrap_or(ROCKET_MUZZLE));
    let [x, y, z] = start.map(to_cm);
    world.shots.push(ShotEvent { shooter: id, weapon: item.weapon, x, y, z, yaw: SHOT_NO_YAW, dip: SHOT_NO_DIP });
    make_noise(world, eye, Some(id), HEAR_BLAST);
    if reach.is_some() {
        projectiles::burst_at(world, PROJECTILE_ROCKET, launcher, id, start, dir);
        return;
    }
    world.launch(Flying::new(PROJECTILE_ROCKET, id, start, dir.map(|v| v * ROCKET_SPEED), ROCKET_TTL_TICKS).of(launcher));
}

/// A unit vector `spread` radians at most from `dir`, uniformly in a cone.
pub fn scatter(world: &mut World, dir: [f32; 3], spread: f32) -> [f32; 3] {
    if spread <= 0.0 {
        return dir;
    }
    // Two unit vectors at right angles to `dir`.
    let up = if dir[1].abs() > 0.99 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let norm = |v: [f32; 3]| {
        let n = v.iter().map(|c| c * c).sum::<f32>().sqrt();
        v.map(|c| c / n)
    };
    let right = norm(cross(dir, up));
    let above = cross(right, dir);
    let angle = world.rng.next_f64() as f32 * std::f32::consts::TAU;
    let radius = (world.rng.next_f64() as f32).sqrt() * spread;
    let (a, b) = (radius * angle.cos(), radius * angle.sin());
    norm(std::array::from_fn(|i| dir[i] + right[i] * a + above[i] * b))
}

/// The direction from `eye` to what the over-the-shoulder camera's crosshair is on: a wall, a creature
/// or a player (as `shooter` saw them `back` ticks ago) within `range`, else the far end of its line, as
/// seen from the camera's `pivot` (vehicle `ignore`, the shooter's own, is not in the way). The camera
/// is a function of the pivot, yaw and pitch alone, so the server finds the same ray the player sees.
/// Falls back to `look_dir` when the camera ray starts inside geometry or the point would send the
/// shot sideways.
#[allow(clippy::too_many_arguments)]
fn crosshair_dir(world: &World, shooter: u32, back: u32, pivot: [f32; 3], eye: [f32; 3], look_dir: [f32; 3], range: f32, ignore: u32) -> [f32; 3] {
    let wall = world.physics.cast_ray(pivot, look_dir, range, ignore).unwrap_or(range);
    let t = first_hurtbox_hit(world, pivot, look_dir, wall, Some(shooter), back, None).map_or(wall, |(_, t)| t);
    let to: [f32; 3] = std::array::from_fn(|i| pivot[i] + look_dir[i] * t - eye[i]);
    let len = vec3::length(to);
    if len < 1e-3 {
        return look_dir;
    }
    let dir = to.map(|v| v / len);
    let along: f32 = vec3::dot(dir, look_dir);
    if along < 0.5 { look_dir } else { dir }
}

/// Where a round leaves to follow the crosshair exactly: the point of the camera's ray from `pivot`
/// abreast of `eye`, so nothing is off by the width of a shoulder up close. `None` when a wall stands
/// between the eye and that point (vehicle `ignore` is not in the way): the shot cannot leave there.
fn crosshair_muzzle(world: &World, pivot: [f32; 3], eye: [f32; 3], look_dir: [f32; 3], ignore: u32) -> Option<[f32; 3]> {
    let abreast = vec3::dot(vec3::sub(eye, pivot), look_dir);
    let muzzle = vec3::along(pivot, look_dir, abreast);
    let to = vec3::sub(muzzle, eye);
    let len = vec3::length(to);
    (len < 1e-3 || world.physics.cast_ray(eye, to.map(|v| v / len), len, ignore).is_none()).then_some(muzzle)
}

/// The cone a bot's shot of `item`, or a shotgun's further pellets, are scattered over: aim held
/// (`BUTTON_ALT`) tightens it, unless the gun is held in `one_arm`, which widens it by `ONE_ARM_SPREAD`
/// and can steady it no more.
pub(crate) fn effective_spread(item: &ItemDef, buttons: u32, one_arm: bool) -> f32 {
    if one_arm {
        item.spread + ONE_ARM_SPREAD
    } else if buttons & BUTTON_ALT != 0 {
        item.spread * AIM_SPREAD_SCALE
    } else {
        item.spread
    }
}

/// Whether player `id` has an arm left and no more.
fn one_armed(world: &World, id: u32) -> bool {
    super::limbs::lost(world, id) & LIMB_ARMS != 0
}

/// A round that ended in the world: damages the building, tree, wall or placed cube it struck, if it was one.
pub(super) fn hit_object(world: &mut World, origin: [f32; 3], dir: [f32; 3], reach: f32, damage: u8, by: Option<u32>) {
    // The ray stops at the surface; look a hair past it to be inside the collider.
    if let Some((_, Some(object))) = world.physics.cast_ray_object(origin, dir, reach + 0.05) {
        // A round does nothing to a bridge's concrete.
        if let Obj::Building(id) = object
            && world.is_bridge(id)
        {
            return;
        }
        // Bullets only chip a wall: a third of what they do to a tree, and never nothing.
        let amount = match object {
            Obj::Tree(_) | Obj::Grave(_) => damage as u16,
            // A wall is chipped as a house's is. (A round never meets a fence: it goes through.)
            Obj::Building(_) | Obj::Line(_) => (damage as u16 / BULLET_BUILDING_DIVISOR).max(1),
        };
        damage_object(world, object, amount, origin, by);
        if let Obj::Building(id) = object {
            // The piece of wall it struck takes the round's full damage and breaks out at zero.
            let point = [0, 1, 2].map(|i| origin[i] + dir[i] * (reach + 0.1));
            chip_building(world, id, point, damage);
        }
    } else if world.physics.ray_meets_construct(origin, dir, reach + 0.05) {
        // A placed cube is no building or tree, but takes a round as a piece of wall does.
        let point = [0, 1, 2].map(|i| origin[i] + dir[i] * (reach + 0.1));
        world.chip_cube(shared::construct::cell_at(point), damage);
    }
}

/// Whether player `id`'s reload goes to the gun in their hands: they sit in a car's passenger seat
/// holding one that is not full. Otherwise reload in a seat moves them to the next one.
pub fn reloads_in_seat(world: &World, id: u32) -> bool {
    let Some(player) = world.entities.get::<Player>(id) else { return false };
    let Some(seat) = player.seat.filter(|seat| !seat.remote) else { return false };
    let held = player.held();
    world.entities.get::<Vehicle>(seat.vehicle).is_some_and(|vehicle| crew_gun(vehicle.kind, seat.index))
        && def(held.item).is_some_and(|item| item.kind == ItemKind::Gun && held.ammo < item.mag)
}

/// Where a shot from a player's hands leaves, which way it goes, the vehicle it is fired from (or 0),
/// and how many ticks back the shooter saw the world.
struct Aim {
    origin: [f32; 3],
    dir: [f32; 3],
    vehicle: u32,
    back: u32,
    /// How far along it the first wall or soldier stands, metres, if anything does within range.
    reach: Option<f32>,
}

/// A gun held in the player's own hands is believed no further from their eye than this, metres: an
/// arm and the longest barrel. A muzzle said to be further out is taken as this far along the same line.
pub(super) const BARREL_REACH: f32 = 2.0;
/// Where a player holds their gun is forgotten when nothing has said so for this many ticks: they
/// aim by their look again.
pub(super) const BARREL_STALE_TICKS: u32 = TICK_RATE / 2;

/// Where a gun held in the player's own hands (`ClientAim`) fires from and which way, for a soldier
/// whose capsule's middle is `centre` and whose eye is `eye`: its muzzle, no further from the eye than
/// `BARREL_REACH`, or the eye when something solid stands between the two, so nobody shoots from the
/// far side of a wall they have put their arm through.
fn held_barrel(world: &World, centre: [f32; 3], eye: [f32; 3], barrel: &ClientAim) -> ([f32; 3], [f32; 3]) {
    let said = [barrel.x, barrel.y, barrel.z].map(from_cm_i16);
    let out = vec3::sub(vec3::along(centre, said, 1.0), eye);
    let far = vec3::length(out);
    let dir = look(from_tenth_mrad(barrel.yaw), from_tenth_mrad(barrel.pitch).clamp(-MAX_PITCH, MAX_PITCH));
    if far < 1e-3 {
        return (eye, dir);
    }
    let (way, reach) = (out.map(|v| v / far), far.min(BARREL_REACH));
    let origin = if world.physics.cast_ray(eye, way, reach, 0).is_some() { eye } else { vec3::along(eye, way, reach) };
    (origin, dir)
}

/// How player `id` aims `item`: along the crosshair's own line, or from their eye (their head, in a seat)
/// towards what it is on if a wall is in the way of that; or, looking down its scope, straight along
/// the look. In first person the camera is the eye, so the crosshair's line is the eye's: the shot goes
/// along the look from there. On foot with the gun in their own hands (`Player::barrel`, in a headset)
/// the shot leaves its muzzle along its barrel. A player's shot goes true, its recoil climbing the aim
/// for the next, and the clients draw it from the gun towards where it ends (`Aim::reach`). A bot has
/// no camera: it aims its look from the eye itself, scattered over the item's cone
/// (`effective_spread`), its hands being unsteady.
fn aim(world: &mut World, id: u32, item: &ItemDef) -> Option<Aim> {
    let player = world.entities.get::<Player>(id)?;
    let input = player.input;
    let pitch = from_mrad(input.pitch()).clamp(-MAX_PITCH, MAX_PITCH);
    let yaw = from_mrad(input.yaw);
    let look_dir = look(yaw, pitch);
    let back = rewind_ticks(world.tick, input.view());
    // The camera's pivot is to the right of the body, which is (cos yaw, 0, -sin yaw): of the capsule
    // on foot, of the head in a seat. A seated round leaves from the head and through the vehicle.
    let right = [yaw.cos(), 0.0, -yaw.sin()];
    let (origin, pivot, vehicle) = match world.seated_head(id) {
        Some((vehicle, head)) => (head, [head[0] + right[0] * PASSENGER_SHOULDER, head[1] + PASSENGER_HEIGHT, head[2] + right[2] * PASSENGER_SHOULDER], vehicle),
        None => (player.eye(), player.pivot(), 0),
    };
    let scoped = item.scope && input.buttons() & BUTTON_ALT != 0;
    let bot = world.entities.has::<Bot>(id);
    // A bot has no camera: it aims its look from the eye itself. In first person the camera is the eye.
    let eye_line = scoped || player.first_person() || bot;
    let barrel = player.barrel.filter(|_| vehicle == 0);
    let centre = player.character.position;
    let (origin, aim) = match (barrel, crosshair_muzzle(world, pivot, origin, look_dir, vehicle).filter(|_| !eye_line)) {
        (Some(barrel), _) => held_barrel(world, centre, origin, &barrel),
        (None, Some(muzzle)) => (muzzle, look_dir),
        (None, None) if eye_line => (origin, look_dir),
        (None, None) => (origin, crosshair_dir(world, id, back, pivot, origin, look_dir, item.range, vehicle)),
    };
    let dir = if bot { scatter(world, aim, effective_spread(item, input.buttons(), one_armed(world, id))) } else { aim };
    let reach = sight(world, id, back, origin, dir, item.range, vehicle);
    Some(Aim { origin, dir, vehicle, back, reach })
}

/// How far along the unit `dir` from `origin` the first wall or soldier is (as they stood `back` ticks
/// ago, `shooter` and vehicle `ignore` not in the way), within `range` metres: where a round fired
/// there now is likely to end. `None` when nothing is.
fn sight(world: &World, shooter: u32, back: u32, origin: [f32; 3], dir: [f32; 3], range: f32, ignore: u32) -> Option<f32> {
    let wall = world.physics.cast_ray(origin, dir, range, ignore);
    let met = first_hurtbox_hit(world, origin, dir, wall.unwrap_or(range), Some(shooter), back, None).map(|(_, t)| t);
    met.or(wall)
}

/// Fires gun `gun` (`ITEM_*`) from player `id`'s gun (their head, in a seat), towards what the crosshair is on.
fn fire_gun(world: &mut World, id: u32, gun: u8) {
    let Some(item) = def(gun) else { return };
    let Some(Aim { origin, dir, vehicle, back, reach }) = aim(world, id, item) else { return };
    let buttons = world.entities.get::<Player>(id).map_or(0, |player| player.input.buttons());
    make_shot(world, origin, Some(id), dir);

    if item.projectile {
        // The round leaves the gun and flies on its own, so it takes time to arrive and drops a little.
        let velocity = dir.map(|v| v * BULLET_SPEED);
        let bullet_id = world.launch(Flying::new(PROJECTILE_BULLET, id, origin, velocity, (item.range / BULLET_SPEED * TICK_RATE as f32).ceil() as u32).aboard(vehicle).of(gun).rewound(back));
        // Clients fly it themselves from this: where, which way, how fast, and when.
        let [x, y, z] = origin.map(to_cm);
        let [vx, vy, vz] = velocity.map(to_cm_i16);
        world.bullets.push(BulletSpawn { id: bullet_id, shooter: id, item: gun, x, y, z, vx, vy, vz, tick: world.tick, reach: reach.map_or(0, |reach| (reach * 10.0).round().clamp(1.0, f32::from(u16::MAX)) as u16) });
        return;
    }
    // A nuisance to a vehicle, not a way to kill one.
    let chip = (item.damage / 4).max(1);
    let round = Round { damage: item.damage, vehicle: chip, plane: chip, weapon: item.weapon, range: item.range, falloff: item.falloff, pen: item.pen };
    // Every pellet is its own ray through the same rewound world. The first goes along the aim as it
    // is (scattered once, above), the rest are scattered around it. Each is announced where it ended,
    // so a client can show where a spread landed; only the first carries the gun's own weapon id.
    let spread = effective_spread(item, buttons, one_armed(world, id));
    for pellet in 0..item.pellets {
        let ray = if pellet == 0 { dir } else { scatter(world, dir, spread) };
        let (end, _) = hitscan(world, id, origin, ray, &round, vehicle, back);
        let point: [i32; 3] = std::array::from_fn(|i| to_cm(origin[i] + ray[i] * end));
        let weapon = if pellet == 0 { item.weapon } else { WEAPON_PELLET };
        world.shots.push(ShotEvent { shooter: id, weapon, x: point[0], y: point[1], z: point[2], yaw: SHOT_NO_YAW, dip: SHOT_NO_DIP });
    }
}

/// What one round does: to a soldier or a rooster, to a vehicle, and to a plane, which is all wood and
/// canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Round {
    pub damage: u8,
    pub vehicle: u8,
    pub plane: u8,
    pub weapon: u8,
    pub range: f32,
    /// How the damage of a hit on a soldier or a rooster shrinks with how far the round flew.
    pub falloff: Falloff,
    /// How much armour it goes through, and how that shrinks with how far it flew.
    pub pen: Pen,
}

/// Fires one round for `shooter` from `origin` along the unit `dir`, through vehicle `ignore` (the one
/// it is fired from, or 0), at soldiers where they stood `back` ticks ago. It hurts the first thing it
/// meets (see [`land`]). Returns how far it went, and whether it met anything at all before the end of
/// its range.
pub fn hitscan(world: &mut World, shooter: u32, origin: [f32; 3], dir: [f32; 3], round: &Round, ignore: u32, back: u32) -> (f32, bool) {
    let wall = world.physics.cast_round(origin, dir, round.range, ignore);
    let flight = Flight { origin, dir, shooter: Some(shooter), attacker: Some(shooter), back, flown: 0.0 };
    let met = strike(world, &flight, wall, round.range);
    land(world, &flight, &met, round);
    break_glass(world, shooter, origin, dir, met.end);
    (met.end, met.any())
}

/// A round from `origin` went `reach` metres along the unit `dir`: the windows are holes in the walls
/// it is collided with, so it flew through any pane on its way; every client is told where
/// (`WEAPON_GLASS` shot events), to break that pane.
pub(super) fn break_glass(world: &mut World, shooter: u32, origin: [f32; 3], dir: [f32; 3], reach: f32) {
    let end = vec3::along(origin, dir, reach);
    let lo: [f32; 3] = std::array::from_fn(|i| origin[i].min(end[i]) - 0.5);
    let hi: [f32; 3] = std::array::from_fn(|i| origin[i].max(end[i]) + 0.5);
    let mut panes = Vec::new();
    for index in world.glazed.near([lo[0], lo[2]], [hi[0], hi[2]]) {
        let (look, building) = (&world.map.looks[index], &world.map.buildings[index]);
        let [x0, z0, x1, z1] = building.bounds().map(|v| v as f32 / 100.0);
        let (y0, y1) = (building.base as f32 / 100.0, (building.base + building.height) as f32 / 100.0);
        if x1 < lo[0] || x0 > hi[0] || z1 < lo[2] || z0 > hi[2] || y1 < lo[1] || y0 > hi[1] {
            continue;
        }
        panes.extend(shared::windows::crossed(&look.windows, origin, dir, reach));
    }
    for [x, y, z] in panes {
        world.shots.push(ShotEvent { shooter, weapon: WEAPON_GLASS, x: to_cm(x), y: to_cm(y), z: to_cm(z), yaw: SHOT_NO_YAW, dip: SHOT_NO_DIP });
    }
}

/// The rays round a beam's middle, as (share of its radius, how many): close enough that a soldier cannot
/// stand between two of them at the edge of the tupp's.
const BEAM_RINGS: [(f32, u32); 2] = [(0.5, 6), (1.0, 12)];
/// A beam's edge reaches this much further than its middle, metres: past where the middle ended is behind
/// what stopped it, unless it was only the ground just short of the target.
const BEAM_SLACK: f32 = 4.0;

/// Fires a beam of `radius` metres for `shooter`, as [`hitscan`] does a round. If its middle meets no
/// soldier and no vehicle, it strikes the nearest one in the rays round it, each stopped by walls and the
/// ground as a round is, so a beam never reaches round a corner. One target a stroke. Returns where it
/// ended, and whether it met anything at all.
#[allow(clippy::too_many_arguments)]
pub fn beam(world: &mut World, shooter: u32, origin: [f32; 3], dir: [f32; 3], round: &Round, ignore: u32, back: u32, radius: f32) -> ([f32; 3], bool) {
    let flight = |origin| Flight { origin, dir, shooter: Some(shooter), attacker: Some(shooter), back, flown: 0.0 };
    let meet = |world: &World, origin| strike(world, &flight(origin), world.physics.cast_round(origin, dir, round.range, ignore), round.range);
    let (mut from, mut met) = (origin, meet(world, origin));
    if !met.target() {
        let mut nearest = met.end + BEAM_SLACK;
        // Two directions square to the beam, and each ray's start along them.
        let flat = dir[0].hypot(dir[2]);
        let side = if flat > 1e-4 { [-dir[2] / flat, 0.0, dir[0] / flat] } else { [1.0, 0.0, 0.0] };
        let up = [dir[1] * side[2] - dir[2] * side[1], dir[2] * side[0] - dir[0] * side[2], dir[0] * side[1] - dir[1] * side[0]];
        let rays = BEAM_RINGS.into_iter().flat_map(|(share, count)| (0..count).map(move |k| (share, k as f32 * std::f32::consts::TAU / count as f32)));
        for (share, angle) in rays {
            let out: [f32; 3] = std::array::from_fn(|i| side[i] * angle.cos() + up[i] * angle.sin());
            let reach = radius * share;
            // The eyes must see where the ray starts, or it starts on the far side of a wall.
            if world.physics.cast_ray(origin, out, reach, ignore).is_some() {
                continue;
            }
            let start = vec3::along(origin, out, reach);
            let edge = meet(world, start);
            if edge.target() && edge.end <= nearest {
                nearest = edge.end;
                (from, met) = (start, edge);
            }
        }
    }
    land(world, &flight(from), &met, round);
    (vec3::along(from, dir, met.end), met.any())
}

/// A round on its way, for [`strike`] and [`land`]: where it is and which way it goes, whose it is,
/// and how far it has come.
pub struct Flight {
    pub origin: [f32; 3],
    pub dir: [f32; 3],
    /// Never hit by their own round.
    pub shooter: Option<u32>,
    /// Credited with what it does; `None` once they have left.
    pub attacker: Option<u32>,
    /// Soldiers are tested where they stood this many ticks ago.
    pub back: u32,
    /// Metres flown before `origin`, for the damage falloff.
    pub flown: f32,
}

/// What a round's last stretch meets, found by [`strike`] before [`land`] does anything about it.
pub struct Strike {
    /// The world the ray met first: how far, and the vehicle if it was one.
    wall: Option<(f32, Option<u32>)>,
    /// How far the stretch goes: to the wall, or the whole range.
    reach: f32,
    /// The body met (a soldier, a rooster), and how far along.
    hit: Option<(u32, f32)>,
    /// Where it stops.
    pub end: f32,
    /// Whether the water stopped it, at `end`, before it met anything.
    pub wet: bool,
}

impl Strike {
    /// Whether it met anything at all, the water included.
    pub fn any(&self) -> bool {
        self.hit.is_some() || self.wall.is_some() || self.wet
    }

    /// Whether it met something a beam should burn: a body or a vehicle, not a wall or the ground.
    fn target(&self) -> bool {
        self.hit.is_some() || self.wall.is_some_and(|(_, car)| car.is_some())
    }
}

/// What a round flying `range` metres along `flight` meets, `wall` being what the world's ray met: the
/// first of a body (a soldier, a rooster), a vehicle, a building or a tree. A round that strikes a
/// glazed vehicle (`Exposure::Glazed`) goes on through the glass to its crew, as far as whatever is
/// behind them.
pub fn strike(world: &World, flight: &Flight, wall: Option<(f32, Option<u32>)>, range: f32) -> Strike {
    let Flight { origin, dir, shooter, back, .. } = *flight;
    // Into open water, it goes a little way under and stops there, unless it meets something first.
    let stop = water_stop(world, origin, dir, range, ROUND_WATER_DEPTH, ROUND_WATER_PATH).map(|(_, stop)| stop);
    let wet = stop.is_some_and(|stop| stop < range && wall.is_none_or(|(t, _)| stop < t));
    let (wall, range) = if wet { (None, stop.unwrap_or(range)) } else { (wall, range) };
    let reach = wall.map_or(range, |(t, _)| t);
    let glazed = wall.and_then(|(_, car)| car).filter(|car| world.entities.get::<Vehicle>(*car).is_some_and(|vehicle| vehicle_def(vehicle.kind).crew == Exposure::Glazed));
    let through = glazed.map(|car| (car, world.physics.cast_round(origin, dir, range, car).map_or(range, |(t, _)| t)));
    let hit = first_hurtbox_hit(world, origin, dir, reach, shooter, back, through);
    let wet = wet && hit.is_none();
    Strike { wall, reach, hit, end: hit.map_or(reach, |(_, t)| t), wet }
}

/// How far apart, metres, the water under a ray is looked up, in [`water_stop`].
const WATER_SAMPLE: f32 = 1.0;

/// Where a round from `origin` along the unit `dir` goes into open water within `range` (at its still
/// level; at once if it starts under it), and where the water has stopped it: `depth` metres under that
/// level, or `path` metres on through the water, whichever comes first. Either may lie past `range`.
/// `None` if it goes into no water within `range`.
pub fn water_stop(world: &World, origin: [f32; 3], dir: [f32; 3], range: f32, depth: f32, path: f32) -> Option<(f32, f32)> {
    // How far under the still water it is `t` metres along, negative above it; `None` where it is dry.
    let under = |t: f32| {
        let p: [f32; 3] = vec3::along(origin, dir, t);
        world.physics.water_level(p[0], p[2]).map(|level| level - p[1])
    };
    let (entry, deep) = match under(0.0) {
        Some(deep) if deep > 0.0 => (0.0, deep),
        // Level or climbing above the water, it never goes into it.
        _ if dir[1] >= 0.0 => return None,
        before => {
            let mut before = before.map(|deep| (0.0, deep));
            let mut t = 0.0;
            loop {
                if t >= range {
                    return None;
                }
                t = (t + WATER_SAMPLE).min(range);
                match under(t) {
                    // Between the last sample above it and this one under it, where it crosses the level.
                    Some(deep) if deep >= 0.0 => {
                        let entry = before.map_or(t, |(t0, d0)| t0 + (t - t0) * -d0 / (deep - d0));
                        break (entry, 0.0);
                    }
                    above => before = above.map(|deep| (t, deep)),
                }
            }
        }
    };
    let down = (-dir[1]).max(1e-3);
    Some((entry, entry + path.min((depth - deep).max(0.0) / down)))
}

/// Hurts what `met` says the round met, by `round`'s damage less what the distance flown takes off. A
/// hitscan round and a bullet in flight both end here.
pub fn land(world: &mut World, flight: &Flight, met: &Strike, round: &Round) {
    let Flight { origin, dir, attacker, back, flown, .. } = *flight;
    let &Strike { wall, reach, hit, end, .. } = met;
    let dealt = round.falloff.apply(round.damage, flown + end);
    if let Some((victim, t)) = hit {
        let head = is_headshot(world, victim, origin, dir, t, back);
        let point = vec3::along(origin, dir, t);
        let limb = if head { None } else { super::limbs::limb_struck(world, victim, point, back) };
        // Where on the body, for the wound to be drawn there: from a seated rider's head, as they are drawn from too.
        let offset = body(world, victim, back).map(|body| vec3::sub(point, body.anchor));
        damage_entity(world, victim, Harm::new(dealt, attacker, round.weapon).head(head).limb(limb).at(point, offset));
        // Met beyond the vehicle it struck first, it went in through a car's glass (or its skin) to
        // whoever sits there: it leaves its hole where it went in, and does the car no other harm.
        if let Some((_, Some(car))) = wall
            && reach < t
            && let Some(outcome @ Outcome::Pierced { .. }) = super::armor::armor_of(world, car, origin, dir, reach, round.pen.at(flown + reach))
        {
            super::armor::report(world, car, &outcome, vec3::along(origin, dir, reach), dir, round.pen.calibre, Default::default(), attacker);
        }
    } else if let Some((_, Some(car))) = wall {
        let canvas = world.entities.get::<Vehicle>(car).is_some_and(|vehicle| vehicle_def(vehicle.kind).armor.canvas);
        let point = vec3::along(origin, dir, reach);
        // A round that does not get through the plate only strikes sparks off it.
        match super::armor::armor_of(world, car, origin, dir, reach, round.pen.at(flown + reach)) {
            Some(outcome @ (Outcome::Ricochet { .. } | Outcome::Blocked { .. })) => super::armor::report(world, car, &outcome, point, dir, round.pen.calibre, Default::default(), attacker),
            struck => {
                let scale = if let Some(Outcome::Pierced { scale, .. }) = struck { scale } else { 1.0 };
                let base = if canvas { round.plane } else { round.vehicle };
                let amount = (f32::from(base) * scale).round().max(1.0);
                // A wing, a leg or a tail rotor it lands on takes it, and the hull none of it.
                let outside = super::armor::struck_outside(world, car, point, amount, attacker);
                // Through a slit or a thin plate, it goes on to whoever and whatever is behind.
                if let (Some(outcome @ Outcome::Pierced { residual, slit, at, .. }), Some(pose)) = (struck, world.physics.car_pose(car)) {
                    let entry = super::armor::Entry { at, dir: pose.local_dir(dir), residual, calibre: round.pen.calibre, kind: round.pen.kind, slit, spall: true, crew: dealt, weapon: round.weapon, attacker };
                    let mut done = super::armor::inside(world, car, entry);
                    done.add(outside.unwrap_or_default());
                    super::armor::report(world, car, &outcome, point, dir, round.pen.calibre, done, attacker);
                    // Through a gap, it never touched the vehicle itself.
                    if slit {
                        return;
                    }
                }
                if outside.is_some() {
                    part_struck(world, car, amount as u8, attacker, point);
                } else if struck.is_some_and(|outcome| outcome.turret()) && super::armor::turret_on(world, car) {
                    // A turret takes its own hits.
                    if !spares(world, car, attacker) {
                        super::armor::damage_turret(world, car, amount as u8, attacker);
                        part_struck(world, car, amount as u8, attacker, point);
                    }
                } else {
                    damage_vehicle_at(world, car, amount as u8, attacker, Some(point));
                    super::vehicles::shoot_wheels(world, car, point, f32::from(round.damage), super::vehicles::BULLET_WHEEL_REACH);
                    super::vehicles::doors::shoot_doors(world, car, point, f32::from(round.damage));
                }
            }
        }
    } else if wall.is_some() {
        hit_object(world, origin, dir, reach, round.damage, attacker);
    }
}

/// Where a thing lobbed by player `id` starts and which way it goes (`lob_from` their eye).
fn lob(world: &World, id: u32, loft: f32, muzzle: f32, radius: f32) -> Option<([f32; 3], [f32; 3])> {
    let player = world.entities.get::<Player>(id)?;
    let input = player.input;
    Some(lob_from(world, player.eye(), [from_mrad(input.yaw), from_mrad(input.pitch())], loft, muzzle, radius))
}

/// Where a thing lobbed from `eye` along the look `[yaw, pitch]` starts and which way it goes: `loft` radians above
/// that look and `muzzle` metres out, or at the wall if one is nearer, its `radius` clear of it.
fn lob_from(world: &World, eye: [f32; 3], [yaw, pitch]: [f32; 2], loft: f32, muzzle: f32, radius: f32) -> ([f32; 3], [f32; 3]) {
    let dir = look(yaw, (pitch + loft).clamp(-MAX_PITCH, MAX_PITCH));
    let reach = world.physics.cast_ray(eye, dir, muzzle + radius, 0).map_or(muzzle, |t| (t - radius).max(0.0));
    (vec3::along(eye, dir, reach), dir)
}

/// Where a grenade thrown from `eye` along the look `[yaw, pitch]` leaves the hand, and how fast it goes which way, m/s.
pub(super) fn grenade_from(world: &World, eye: [f32; 3], look: [f32; 2]) -> ([f32; 3], [f32; 3]) {
    let (position, dir) = lob_from(world, eye, look, GRENADE_LOFT, GRENADE_MUZZLE, GRENADE_RADIUS);
    (position, dir.map(|v| v * GRENADE_SPEED))
}

/// Where a thing let go of from player `id`'s own hand (`Player::barrel`, a headset's) starts, which
/// way it goes and how fast it is said to leave the hand, m/s: from the hand, or the eye if a wall is
/// between the two. `None` for a player on foot who says nothing of their hands.
fn from_the_hand(world: &World, id: u32) -> Option<([f32; 3], [f32; 3], f32)> {
    let player = world.entities.get::<Player>(id)?;
    let barrel = player.barrel?;
    let (origin, dir) = held_barrel(world, player.character.position, player.eye(), &barrel);
    Some((origin, dir, f32::from(barrel.speed) / 100.0))
}

/// Throws a grenade from player `id`'s eye, a little above where they look so it arcs; or from their
/// hand, the way and as fast as the hand moves as it lets go (no faster than `GRENADE_THROW_MAX`), so
/// a hand that only opens drops it.
fn throw_grenade(world: &mut World, id: u32) {
    let (position, velocity) = match from_the_hand(world, id) {
        Some((position, dir, speed)) => (position, dir.map(|v| v * speed.min(GRENADE_THROW_MAX))),
        None => {
            let Some(player) = world.entities.get::<Player>(id) else { return };
            grenade_from(world, player.eye(), [from_mrad(player.input.yaw), from_mrad(player.input.pitch())])
        }
    };
    world.launch(Flying::new(PROJECTILE_GRENADE, id, position, velocity, GRENADE_FUSE_TICKS));
}

/// Fires a flare from player `id`'s eye, well above where they look so it goes up; or from the muzzle of
/// the pistol in their hand, along its barrel.
fn fire_flare(world: &mut World, id: u32) {
    let lobbed = from_the_hand(world, id).map(|(position, dir, _)| (position, dir)).or_else(|| lob(world, id, FLARE_LOFT, FLARE_MUZZLE, FLARE_RADIUS));
    let Some((position, dir)) = lobbed else { return };
    let [x, y, z] = position.map(to_cm);
    world.shots.push(ShotEvent { shooter: id, weapon: WEAPON_FLARE, x, y, z, yaw: SHOT_NO_YAW, dip: SHOT_NO_DIP });
    world.launch(Flying::new(PROJECTILE_FLARE, id, position, dir.map(|v| v * FLARE_SPEED), FLARE_BURN_TICKS));
}

/// The slot in hand after it has been used once: one fewer, and empty when none are left.
fn spend(slot: &mut ItemSlot) {
    slot.count = slot.count.saturating_sub(1);
    if slot.count == 0 {
        *slot = ItemSlot { item: ITEM_NONE, count: 0, ammo: 0 };
    }
}

/// Every drone on its way back says how many seconds it still takes, and is there when it takes none.
fn await_drone(hands: &mut Hands) {
    for slot in hands.hotbar.iter_mut().filter(|slot| slot.item == ITEM_DRONE && slot.count == 0) {
        slot.ammo = hands.drone_back.div_ceil(TICK_RATE) as u8;
        slot.count = u8::from(hands.drone_back == 0);
    }
}

/// One tick of item use for a living player, standing or in a car's passenger seat: switching,
/// reloading, and what fire does.
fn use_item(world: &mut World, id: u32) {
    let Some(seat) = world.entities.get::<Player>(id).map(|player| player.seat) else { return };
    let hp = world.entities.get::<Health>(id).map_or(0, |health| health.hp);
    let lost = super::limbs::lost(world, id);
    let hurt = super::limbs::hurt(world, id);
    let passenger = seat.is_some_and(|seat| !seat.remote && world.entities.get::<Vehicle>(seat.vehicle).is_some_and(|vehicle| crew_gun(vehicle.kind, seat.index)));
    let mut player = world.entities.of_mut::<Player>(id);
    let buttons = player.input.buttons();
    let slot = hotbar_index(player.input.slot());
    if slot != player.hands.selected {
        player.hands.selected = slot;
        player.interrupt();
    }
    let pressed = buttons & BUTTON_FIRE != 0;
    let fresh = pressed && !player.hands.trigger_held;
    player.hands.trigger_held = pressed;
    let held = player.held();
    // In a seat only a car's passengers use anything, and only their guns.
    if seat.is_some() && (!passenger || def(held.item).is_none_or(|item| item.kind != ItemKind::Gun)) {
        player.interrupt();
        return;
    }
    let (Some(slot), Some(item)) = (slot, def(held.item).copied()) else {
        player.interrupt();
        return;
    };
    // With no arms there is nothing to hold a gun with; a bandage can still be got on somehow. Knocked
    // down or swimming, nothing at all: the gun is put away in the water.
    if (lost & LIMB_ARMS == LIMB_ARMS && item.kind != ItemKind::Heal) || player.character.down > 0 || (seat.is_none() && player.character.swimming) {
        player.interrupt();
        return;
    }
    match item.kind {
        ItemKind::Gun => {
            if player.hands.reload_left > 0 {
                player.hands.reload_left -= 1;
                if player.hands.reload_left == 0 {
                    player.hands.hotbar[slot].ammo = item.mag;
                }
                return;
            }
            let empty = held.ammo == 0;
            let wants_reload = buttons & BUTTON_RELOAD != 0 || (empty && (pressed));
            if wants_reload && held.ammo < item.mag {
                player.hands.reload_left = item.reload_ticks * if lost & LIMB_ARMS != 0 { ONE_ARM_RELOAD } else { 1 };
                return;
            }
            let trigger = if item.auto { pressed } else { fresh };
            if trigger && player.hands.fire_cooldown == 0 && !empty {
                player.hands.fire_cooldown = item.cooldown_ticks;
                player.hands.hotbar[slot].ammo -= 1;
                fire_gun(world, id, held.item);
            }
        }
        ItemKind::Grenade | ItemKind::Launcher | ItemKind::Flare => {
            let ready = fresh && player.hands.fire_cooldown == 0;
            let room = match item.kind {
                ItemKind::Grenade => projectiles::grenades_left(&world.entities) > 0,
                ItemKind::Launcher => projectiles::count(&world.entities, Some(PROJECTILE_ROCKET)) < MAX_ROCKETS,
                _ => projectiles::count(&world.entities, Some(PROJECTILE_FLARE)) < MAX_FLARES,
            };
            if ready && room {
                let mut player = world.entities.of_mut::<Player>(id);
                player.hands.fire_cooldown = item.cooldown_ticks;
                spend(&mut player.hands.hotbar[slot]);
                match item.kind {
                    ItemKind::Grenade => throw_grenade(world, id),
                    ItemKind::Launcher => fire_rocket(world, id, held.item),
                    _ => fire_flare(world, id),
                }
            }
        }
        ItemKind::Drone(kind) => {
            if fresh && player.hands.fire_cooldown == 0 && held.count > 0 && super::drones::launch(world, id, kind) {
                let comes_back = world.battle.is_some() && held.item == ITEM_DRONE;
                let mut player = world.entities.get_mut::<Player>(id).expect("checked above");
                player.hands.fire_cooldown = item.cooldown_ticks;
                if comes_back {
                    player.hands.drone_back = DRONE_BACK_TICKS;
                    player.hands.hotbar[slot].count = 0;
                    await_drone(&mut player.hands);
                } else {
                    spend(&mut player.hands.hotbar[slot]);
                }
            }
        }
        ItemKind::Build => {
            if pressed && player.hands.fire_cooldown == 0 {
                player.hands.fire_cooldown = item.cooldown_ticks;
                super::building::use_bricks(world, id, buttons & BUTTON_ALT != 0);
            }
        }
        ItemKind::Club | ItemKind::Disc => {
            // The swing meter counts the golfer's own input frames, not ticks: a frame repeated for one
            // that is late neither lets go of a swing nor runs its marker on. A disc is thrown on the
            // same meter.
            let seq = player.input.seq();
            if seq != player.hands.golf_seen {
                player.hands.golf_seen = seq;
                if let Some(strike) = player.hands.golf.step(pressed) {
                    let high = buttons & BUTTON_ALT != 0;
                    if item.kind == ItemKind::Disc {
                        super::disc_golf::throw(world, id, held.item, strike, high);
                    } else {
                        super::golf::swing(world, id, held.item, strike, high);
                    }
                }
            }
        }
        ItemKind::Heal => {
            if player.hands.channel_left > 0 {
                player.hands.channel_left -= 1;
                if player.hands.channel_left == 0 {
                    spend(&mut player.hands.hotbar[slot]);
                    {
                        let mut health = world.entities.of_mut::<Health>(id);
                        health.hp = health.hp.saturating_add(item.damage).min(PLAYER_MAX_HP);
                    }
                    super::limbs::heal(world, id, item.damage);
                    super::limbs::bandaged(world, id);
                }
            } else if fresh && (hp < PLAYER_MAX_HP || hurt) {
                player.hands.channel_left = BANDAGE_TICKS;
            }
        }
    }
}

/// A bandage needs a steady hand: any hurt spoils one being put on.
fn spoil_bandage(world: &mut World, damaged: &Damaged) {
    if let Some(mut player) = world.entities.get_mut::<Player>(damaged.victim) {
        player.hands.channel_left = 0;
    }
}

/// The dead let go of what they held: a reload or a bandage half done, and the wait to fire again.
fn let_go(world: &mut World, died: &Died) {
    if let Some(mut player) = world.entities.get_mut::<Player>(died.victim) {
        player.hands.fire_cooldown = 0;
        player.interrupt();
    }
}

impl Mechanic for Combat {
    fn hooks(&self, hooks: &mut Hooks) {
        hooks.damaged.push(spoil_bandage);
        hooks.died.push(let_go);
    }

    fn on_tick(&mut self, world: &mut World, dt: f32) {
        let ids = world.entities.ids::<With<Player>>();
        for id in ids {
            let alive = world.entities.alive(id);
            // `Life` counts a dead player's `Respawn` down; at zero they come back here: a player as a
            // ghost (`Ghosts` sees to the rest), anyone else at a spawn point. A ghost is not due again.
            let due = !alive && world.entities.get::<Respawn>(id).is_some_and(|respawn| respawn.left == 0) && !world.entities.has::<super::Ghost>(id);
            if due && super::ghosts::haunts(world, id) {
                super::ghosts::rise(world, id);
                continue;
            }
            let Some(mut player) = world.entities.get_mut::<Player>(id) else { continue };
            player.hands.fire_cooldown = player.hands.fire_cooldown.saturating_sub(1);
            // The next drone is on its way once the last is gone, or no longer theirs.
            if player.seat.is_none_or(|seat| !seat.remote) {
                player.hands.drone_back = player.hands.drone_back.saturating_sub(1);
                await_drone(&mut player.hands);
            }
            // A gun held in the hands is where it was last said to be, for a while.
            player.barrel_age += 1;
            if player.barrel_age > BARREL_STALE_TICKS {
                player.barrel = None;
            }
            if !alive {
                if due {
                    // A fresh life starts with the player's own loadout.
                    player.hands.hotbar = player.hands.loadout;
                    player.interrupt();
                    if let Some(mut health) = world.entities.get_mut::<Health>(id) {
                        health.hp = health.max;
                    }
                    spawn::place(world, id);
                }
                continue;
            }
            if player.character.position[1] < KILL_Y {
                damage_entity(world, id, Harm::new(PLAYER_MAX_HP, None, WEAPON_RIFLE));
                continue;
            }
            use_item(world, id);
        }
        projectiles::step(world, dt, Stage::Hands);
    }
}

#[cfg(test)]
mod tests;
