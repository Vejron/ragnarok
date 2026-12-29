//! Life and death for everything that can be hurt, whatever it is: where its body is, the one hit test,
//! the one damage path and the one blast gather for everything with a `Hurtbox` and `Health`, players
//! and creatures alike, and the count back to life for everything with a `Respawn` (at its `Home`, or
//! a player where `Combat` puts them).

use shared::{anatomy, vec3};
use super::Mechanic;
use crate::battle::favour;
use super::combat::{Blast, position_of, ray_capsule, same_team};
use crate::entities::{DropOnDeath, Health, Home, Hurtbox, NetId, Posture, Respawn, Respawned, Trail, Transform, With};
use crate::events;
use crate::game::{Bot, Damaged, Died, Player, World};
use shared::consts::{APE_EYE_HEIGHT, APE_HALF_HEIGHT, APE_HEAD_ZONE_Y, BLAST_TAKES_LIMB, CROUCH_DROP, HEAD_ZONE_Y, MAX_REWIND_TICKS, PRONE_CENTRE, PRONE_HURT_HALF_LENGTH, PRONE_HURT_RADIUS, SEATED_CENTRE_DROP, SEATED_HALF_HEIGHT, SEATED_HEAD_ZONE, SEATED_RADIUS, STAND_CENTRE};
use shared::protocol::{
    PART_HEAD, PART_NECK, PART_REGION, PART_TORSO, WEAPON_MORTAR, WEAPON_TEAR, WEAPON_TITAN, WEAPON_TORPEDO, DEATH_BLAST, DEATH_BLED, DEATH_BODY, DEATH_HEAD, DEATH_OVERKILL, DEATH_ROADKILL, WEAPON_AUTOCANNON, WEAPON_BOMB, WEAPON_DRONE, WEAPON_EGG, WEAPON_GRENADE, WEAPON_LOITER, WEAPON_ROTARY, WEAPON_MISSILE, WEAPON_GMLRS, WEAPON_ROADKILL, WEAPON_ROCKET,
    WEAPON_AP, WEAPON_SHELL, WEAPON_WRECK,
};

pub struct Life;

/// How high above where it died a dropped item floats, metres, as pickups do.
const DROP_FLOAT: f32 = 0.5;

/// Ground height at `x`, `z` if it is open ground (nothing, such as a roof, above it).
pub(crate) fn open_ground(world: &World, x: f32, z: f32) -> Option<f32> {
    if !world.map.is_inside((x * 100.0) as i32, (z * 100.0) as i32) {
        return None;
    }
    let ground = world.map.ground.height_at(x, z);
    let top = ground + 40.0;
    let floor = world.physics.cast_ray([x, top, z], [0.0, -1.0, 0.0], 80.0, 0).map(|t| top - t)?;
    ((floor - ground).abs() < 0.5).then_some(floor)
}

/// What a round or a blast can meet of a living entity, where it is (or was): a capsule (`half_height`
/// either way along `axis` from `centre`, plus `radius`), upright unless it is lying down, the head
/// past `head_y` along that axis if it has one, the point a hit on it is shown at, and the vehicle it
/// sits in, if it sits in one.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    /// The point it hangs from (see [`anchor`]): where a soldier is drawn from.
    pub anchor: [f32; 3],
    pub centre: [f32; 3],
    pub half_height: f32,
    pub radius: f32,
    pub axis: [f32; 3],
    /// Which way its head lies, when it lies down.
    pub lying: Option<f32>,
    pub head_y: Option<f32>,
    pub mark: [f32; 3],
    /// The middle of the standing body its parts are measured from (`shared::anatomy`): `centre`, or for a crouched
    /// soldier as low as the crouch took their hips and shoulders, or hung from the head of a seated one.
    pub zones: [f32; 3],
    pub vehicle: Option<u32>,
}

const UP: [f32; 3] = [0.0, 1.0, 0.0];

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Body {
    /// How far along the ray from `origin` it is first met, within `max`.
    pub fn ray(&self, origin: [f32; 3], dir: [f32; 3], max: f32) -> Option<f32> {
        if self.lying.is_none() {
            return ray_capsule(origin, dir, self.centre, self.half_height, self.radius, max);
        }
        // Seen in a frame where it stands up along y, it is the upright capsule at the origin.
        let side = [self.axis[2], 0.0, -self.axis[0]];
        let frame = |v: [f32; 3]| [dot(side, v), dot(self.axis, v), v[1]];
        let from: [f32; 3] = std::array::from_fn(|i| origin[i] - self.centre[i]);
        ray_capsule(frame(from), frame(dir), [0.0; 3], self.half_height, self.radius, max)
    }

    /// From the nearest point of the capsule's axis to `point`.
    pub fn off_axis(&self, point: [f32; 3]) -> [f32; 3] {
        let to: [f32; 3] = std::array::from_fn(|i| point[i] - self.centre[i]);
        let along = dot(to, self.axis).clamp(-self.half_height, self.half_height);
        std::array::from_fn(|i| to[i] - self.axis[i] * along)
    }

    /// Whether `point` is on its head, when it has one.
    pub fn is_head(&self, point: [f32; 3]) -> bool {
        self.head_y.is_some_and(|head| dot(point, self.axis) > head)
    }

    /// The limb at `point`, for a soldier now facing `yaw`, however it lay when it was struck.
    pub fn limb_at(&self, yaw: f32, point: [f32; 3]) -> Option<u8> {
        super::wounds::limb_at(self.zones, self.lying.unwrap_or(yaw), self.lying.is_some(), point)
    }
}

/// The point entity `id`'s body hangs from now, and the vehicle it sits in, if the body is out in the
/// world: a creature's feet (its `Transform`), a soldier's centre on foot (or standing over a drone's
/// controls), or their head in a seat whose crew show, as is that of a driver of the traffic at
/// their wheel. A soldier inside armour has none.
fn anchor(world: &World, id: u32, transform: Option<&Transform>, player: Option<&Player>) -> Option<([f32; 3], Option<u32>)> {
    match player {
        Some(player) if player.embodied() => Some((player.character.position, None)),
        Some(_) => world.seated_head(id).map(|(vehicle, head)| (head, Some(vehicle))),
        None => match world.entities.get::<super::Driver>(id).map(|driver| (driver.vehicle, driver.seat)) {
            // A driver of the traffic at the wheel: where the head of a player in that seat would be.
            Some((vehicle, seat)) => {
                let kind = world.entities.get::<crate::game::Vehicle>(vehicle)?.kind;
                let head = shared::vehicles::seat_head(kind, seat, 0.0)?;
                Some((world.physics.car_pose(vehicle)?.world_point(head), Some(vehicle)))
            }
            None => transform.map(|transform| (transform.position, None)),
        },
    }
}

/// Entity `id`'s body as it was `back` ticks ago, if a round can hit it now: alive, with a `Hurtbox`,
/// and out in the world (see [`anchor`]). Where it was comes from its `Trail`, and is where it is when
/// the trail does not go back that far, or had it seated then and standing now or the other way round.
/// Seated, it is the short capsule from the head down to the waist. Crouched, it is as low at the top
/// by `CROUCH_DROP`, with the feet where they were and the head and the hit mark lower with it. Lying
/// down, it is a capsule on its side, along the way the soldier faces, with the head at the front.
pub fn body(world: &World, id: u32, back: u32) -> Option<Body> {
    let hurtbox = world.entities.get::<Hurtbox>(id).filter(|_| world.entities.alive(id))?;
    body_of(world, id, hurtbox, world.entities.get::<Transform>(id), world.entities.get::<Player>(id), world.entities.get::<Trail>(id), back)
}

/// [`body`], with the living entity's components in hand.
fn body_of(world: &World, id: u32, hurtbox: &Hurtbox, transform: Option<&Transform>, player: Option<&Player>, trail: Option<&Trail>, back: u32) -> Option<Body> {
    let (now, vehicle) = anchor(world, id, transform, player)?;
    let then = trail.filter(|_| back > 0).and_then(|trail| trail.then(world.tick.wrapping_sub(back), vehicle.is_some()));
    let (at, posture) = then.unwrap_or((now, player.map_or(Posture::Upright, Player::posture)));
    Some(match vehicle {
        None => {
            let upright = hurtbox.centre(at);
            let flat = match posture {
                Posture::Lying { yaw } => Some((yaw, 0.0)),
                Posture::Down { yaw } => Some((yaw, STAND_CENTRE - PRONE_CENTRE)),
                _ => None,
            };
            if let Some((yaw, sink)) = flat {
                let axis = [-yaw.sin(), 0.0, -yaw.cos()];
                let (half_height, radius) = (PRONE_HURT_HALF_LENGTH, PRONE_HURT_RADIUS);
                let centre = [upright[0], upright[1] - sink, upright[2]];
                let head_y = hurtbox.head.map(|head| dot(centre, axis) + head);
                return Some(Body { anchor: at, centre, half_height, radius, axis, lying: Some(yaw), head_y, mark: [centre[0], centre[1] + radius, centre[2]], zones: centre, vehicle: None });
            }
            // On its hands an ape is its own shorter capsule, its head at the top of it.
            if player.is_some_and(|player| player.character.ape.is_some()) {
                let head_y = hurtbox.head.map(|_| upright[1] + APE_HEAD_ZONE_Y);
                return Some(Body { anchor: at, centre: upright, half_height: APE_HALF_HEIGHT, radius: hurtbox.radius, axis: UP, lying: None, head_y, mark: [upright[0], upright[1] + APE_EYE_HEIGHT, upright[2]], zones: upright, vehicle: None });
            }
            let drop = if posture == Posture::Crouched { CROUCH_DROP } else { 0.0 };
            let lowered = |by: f32| [upright[0], upright[1] - by, upright[2]];
            let (half_height, radius) = (hurtbox.half_height - drop / 2.0, hurtbox.radius);
            let zones = lowered(drop);
            Body { anchor: at, centre: lowered(drop / 2.0), half_height, radius, axis: UP, lying: None, head_y: hurtbox.head.map(|head| zones[1] + head), mark: [zones[0], zones[1] + hurtbox.mark_y, zones[2]], zones, vehicle: None }
        }
        Some(vehicle) => {
            let centre = [at[0], at[1] - SEATED_CENTRE_DROP, at[2]];
            Body { anchor: at, centre, half_height: SEATED_HALF_HEIGHT, radius: SEATED_RADIUS, axis: UP, lying: None, head_y: hurtbox.head.map(|_| at[1] - SEATED_HEAD_ZONE), mark: centre, zones: [at[0], at[1] - SEATED_HEAD_ZONE - HEAD_ZONE_Y, at[2]], vehicle: Some(vehicle) }
        }
    })
}

/// How far from the middle of a vehicle any of its crew may be, metres.
const CREW_REACH: f32 = 40.0;

/// The nearest living body the ray meets within `max`, and how far along it is: a soldier or a
/// creature, as it was `back` ticks ago, which is where a shooter with that much lag saw it. `ignore`
/// (the shooter) is passed through. A round that struck a glazed vehicle (`through`: the vehicle, and
/// how far the ray goes on behind its glass) also meets the crew sitting in it, out to there. Of two at
/// the same distance the lower id is hit, so the outcome does not hang on storage order.
pub fn first_hurtbox_hit(world: &World, origin: [f32; 3], dir: [f32; 3], max: f32, ignore: Option<u32>, back: u32, through: Option<(u32, f32)>) -> Option<(u32, f32)> {
    world.entities.scan::<(&NetId, &Hurtbox, &Health, Option<&Transform>, Option<&Player>, Option<&Trail>), (), _>(|living| {
        let mut best: Option<(u32, f32)> = None;
        for (&NetId(id), hurtbox, health, transform, player, trail) in living {
            if !health.alive() || Some(id) == ignore {
                continue;
            }
            // Those in a vehicle well off its way are not worked out. What it was a while ago is not known here.
            let seat = player.and_then(|player| player.seat).filter(|seat| back == 0 && !seat.remote);
            if seat.and_then(|seat| world.physics.car_off_ray(seat.vehicle, origin, dir, max.max(through.map_or(0.0, |(_, beyond)| beyond)))).is_some_and(|off| off > CREW_REACH) {
                continue;
            }
            let Some(body) = body_of(world, id, hurtbox, transform, player, trail, back) else { continue };
            let reach = match through {
                Some((car, beyond)) if body.vehicle == Some(car) => beyond,
                _ => max,
            };
            let limit = best.map_or(reach, |(_, t)| t.min(reach));
            if let Some(t) = body.ray(origin, dir, limit)
                && best.is_none_or(|(other, at)| t < at || (t == at && id < other))
            {
                best = Some((id, t));
            }
        }
        best
    })?
}

/// Notes where every living body is, once a tick has finished, in its `Trail`.
pub fn record_trails(world: &mut World) {
    let frames: Vec<(u32, [f32; 3], bool, Posture)> = world
        .entities
        .scan::<(&NetId, &Health, Option<&Transform>, Option<&Player>), With<Trail>, _>(|living| {
            living.filter(|(_, health, ..)| health.alive()).filter_map(|(&NetId(id), _, transform, player)| anchor(world, id, transform, player).map(|(at, vehicle)| (id, at, vehicle.is_some(), player.map_or(Posture::Upright, Player::posture)))).collect()
        })
        .unwrap_or_default();
    let tick = world.tick;
    for (id, at, seated, posture) in frames {
        if let Some(mut trail) = world.entities.get_mut::<Trail>(id) {
            trail.record(tick, at, seated, posture, MAX_REWIND_TICKS as usize);
        }
    }
}

/// Whether a living body out in the open (not in a seat) other than `ignore` has the axis of its
/// capsule within `proximity` of `point`: what sets off a proximity fuse.
pub fn hurtbox_near(world: &World, point: [f32; 3], proximity: f32, ignore: Option<u32>) -> bool {
    world
        .entities
        .scan::<(&NetId, &Hurtbox, &Health, Option<&Transform>, Option<&Player>), (), _>(|living| {
            living.filter(|&(&NetId(id), _, health, ..)| health.alive() && Some(id) != ignore).any(|(&NetId(id), hurtbox, _, transform, player)| {
                let Some(body) = body_of(world, id, hurtbox, transform, player, None, 0).filter(|body| body.vehicle.is_none()) else { return false };
                body.off_axis(point).iter().map(|v| v * v).sum::<f32>() < proximity * proximity
            })
        })
        .unwrap_or(false)
}

/// Where a hit on living entity `id` is shown (its body's `mark`), or, with no body out in the world,
/// where it is.
pub fn mark(world: &World, id: u32) -> [f32; 3] {
    body(world, id, 0).map(|body| body.mark).or_else(|| position_of(world, id)).unwrap_or_default()
}

/// How far short of a point of a body something may be met and still not cover it, metres: the body
/// leans on it, or lies in it.
const COVER_SLACK: f32 = 0.2;

/// How much of `body` a blast is open to that spreads from `from` (`Blast::heart`), 0 to 1: the share
/// of four points of it, one at each end and one at each side of the middle, with no ground, building,
/// placed cube, tree, rock or wall in the way. Vehicles and fences cover nobody, and nor does a wall
/// near enough to be blown open (`Blast::breach`), unless it is a bridge's.
pub fn exposure(world: &World, body: &Body, from: [f32; 3], breach: f32) -> f32 {
    let across = vec3::cross(body.axis, vec3::sub(body.centre, from));
    let wide = body.radius / vec3::length(across).max(1e-3);
    let points = [(body.axis, body.half_height), (body.axis, -body.half_height), (across, wide), (across, -wide)];
    let open = points.iter().filter(|&&(way, by)| {
        let to = vec3::sub(vec3::along(body.centre, way, by), from);
        let length = vec3::length(to);
        length <= COVER_SLACK || !world.physics.covered(from, to.map(|v| v / length), length - COVER_SLACK, breach, |id| world.is_bridge(id))
    });
    open.count() as f32 / points.len() as f32
}

/// The living bodies out in the open (not in a seat: a vehicle takes the blast for its crew) within
/// `blast`'s radius, measured to the capsule's centre, in id order, each with the damage that
/// reaches it: less the further off it is, and only the share its cover leaves open (`exposure`).
pub fn blasted(world: &World, blast: &Blast) -> Vec<(u32, u8)> {
    let &Blast { point, radius, damage, .. } = blast;
    let from = blast.heart(world);
    let mut reached = Vec::new();
    for id in world.entities.ids::<(With<Hurtbox>, With<Health>)>() {
        let Some(body) = body(world, id, 0).filter(|body| body.vehicle.is_none()) else { continue };
        let distance = vec3::distance(body.centre, point);
        if distance >= radius {
            continue;
        }
        let exposed = exposure(world, &body, from, blast.breach());
        if exposed > 0.0 {
            reached.push((id, (damage * (1.0 - distance / radius) * exposed).round().min(255.0) as u8));
        }
    }
    reached
}

/// Harm done to something: how much, by whom (if anyone) with what (`WEAPON_*`), where it came from if
/// not from where the attacker is (a blast's centre), and what of a soldier a round went through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Harm {
    pub amount: u8,
    pub attacker: Option<u32>,
    pub weapon: u8,
    pub from: Option<[f32; 3]>,
    /// What a round went through (`PART_*`, or a limb's `LIMB_*`), which decides what it does
    /// (`anatomy::dealt`), or what is torn off; none for a blast, a fall or a blow, which do their `amount`.
    pub part: Option<u8>,
    /// Where it struck, when a round did; the body's mark otherwise.
    pub at: Option<[f32; 3]>,
    /// That point less the point the body hangs from (`Body::anchor`) as it stood when struck, for
    /// the wound to be drawn on the body; none for a body in a seat.
    pub offset: Option<[f32; 3]>,
    /// Hurts the attacker's own side too: nothing spares the crew of a vehicle going up.
    pub unsparing: bool,
    /// The last of the blood of someone who has passed out (`faint`): there is no fresh hit to show, and the body
    /// stays where it lies.
    pub bled: bool,
}

impl Harm {
    pub fn new(amount: u8, attacker: Option<u32>, weapon: u8) -> Self {
        Harm { amount, attacker, weapon, from: None, part: None, at: None, offset: None, unsparing: false, bled: false }
    }

    /// The same, sparing no one.
    pub fn unsparing(self) -> Self {
        Harm { unsparing: true, ..self }
    }

    /// The same, bled out.
    pub fn bled(self) -> Self {
        Harm { bled: true, ..self }
    }

    /// The same, come from `point`.
    pub fn from(self, point: [f32; 3]) -> Self {
        Harm { from: Some(point), ..self }
    }

    /// The same, a round's through `part`.
    pub fn through(self, part: u8) -> Self {
        Harm { part: Some(part), ..self }
    }

    /// The same, struck at `point`, `offset` from where the body hangs.
    pub fn at(self, point: [f32; 3], offset: Option<[f32; 3]>) -> Self {
        Harm { at: Some(point), offset, ..self }
    }
}

/// The weapons whose kill throws the body down as a blast does.
const BLASTS: [u8; 15] = [
    WEAPON_ROCKET, WEAPON_SHELL, WEAPON_AP, WEAPON_WRECK, WEAPON_GRENADE, WEAPON_AUTOCANNON, WEAPON_BOMB, WEAPON_MORTAR, WEAPON_TORPEDO, WEAPON_DRONE, WEAPON_LOITER, WEAPON_MISSILE, WEAPON_GMLRS, WEAPON_EGG,
    WEAPON_ROTARY,
];

/// What `harm` does to entity `id`: its amount, but for a round through a soldier what the part it went through
/// makes of that (`anatomy::dealt`). A person takes less from a battle's bots, but for going up with a vehicle, and
/// is never killed outright by a bot's one round.
fn worth(world: &World, id: u32, harm: &Harm, other: Option<u32>) -> u8 {
    let amount = if harm.weapon == WEAPON_WRECK { harm.amount } else { favour::softened(harm.amount, favour::share_of_soldier(world, id, other, harm.part.is_some())) };
    match harm.part.filter(|_| harm.weapon != WEAPON_TEAR && super::wounds::bodied(world, id)) {
        Some(part) => {
            let spared = other.is_some_and(|by| world.entities.has::<Bot>(by)) && super::human(world, id);
            anatomy::dealt(part, amount, spared)
        }
        None => amount,
    }
}

/// How a body goes down (`DEATH_*`) that `amount` of `harm` killed with `before` health left, and the limb that comes
/// off it (`LIMB_*`): the one torn off, or the one `near` a blast that did enough to take it. A round to the
/// head takes the head, and only a blast or a Titan far past what was left bursts the body.
fn ending(harm: &Harm, amount: u8, before: u8, near: Option<u8>) -> (u8, Option<u8>) {
    let blast = BLASTS.contains(&harm.weapon);
    let region = harm.part.map_or(PART_TORSO, |part| part & PART_REGION);
    match harm.weapon {
        _ if harm.bled => (DEATH_BLED, None),
        WEAPON_ROADKILL => (DEATH_ROADKILL, None),
        _ if region == PART_HEAD && harm.part != Some(PART_NECK) && !blast => (DEATH_HEAD, None),
        WEAPON_TEAR => (DEATH_BODY, Some(region).filter(|&region| region != PART_TORSO)),
        _ if (blast || harm.weapon == WEAPON_TITAN) && amount > before.saturating_mul(2) => (DEATH_OVERKILL, None),
        _ if blast => (DEATH_BLAST, near.filter(|_| amount >= BLAST_TAKES_LIMB)),
        _ => (DEATH_BODY, None),
    }
}

/// The one place health goes down, for anything with `Health` and a body: takes `harm` off entity
/// `id`, and says so (`Damaged`). What a round takes off a soldier goes by what it went through (`worth`).
/// The attacker's own team is spared. At zero it dies (`Died`, crediting the attacker if it was anyone
/// other than itself): its `Respawn` starts counting and its `DropOnDeath` is left where it fell.
/// Returns whether this killed it; does nothing to the dead.
pub fn damage_entity(world: &mut World, id: u32, harm: Harm) -> bool {
    let Harm { attacker, weapon, from, part, at, offset, unsparing, bled, .. } = harm;
    let other = attacker.filter(|&by| by != id);
    // An officer's fire is for their suspect alone.
    if other.is_some_and(|by| super::emergency::misses(world, by, id)) {
        return false;
    }
    if (!unsparing && other.is_some_and(|by| same_team(world, by, id))) || harm.amount == 0 || !world.entities.alive(id) {
        return false;
    }
    let amount = worth(world, id, &harm, other);
    let from = from.or_else(|| other.filter(|_| !bled).and_then(|by| position_of(world, by)));
    let at = at.unwrap_or_else(|| mark(world, id));
    let soldier = super::wounds::bodied(world, id);
    let near = from.filter(|_| soldier).and_then(|from| super::wounds::limb_near(world, id, from));
    let Some(mut health) = world.entities.get_mut::<Health>(id) else { return false };
    let before = health.hp;
    health.hp = health.hp.saturating_sub(amount);
    let lost = before - health.hp;
    let killed = !health.alive();
    if lost == 0 {
        return false;
    }
    let struck = part.filter(|_| soldier).unwrap_or(PART_TORSO);
    if !bled {
        super::wounds::struck(world, id, struck, lost, from, offset);
    }
    events::damaged(world, Damaged { victim: id, lost, attacker, weapon, from, at, struck, killed, part: false, aboard: Vec::new() });
    if !killed {
        return false;
    }
    if let Some(mut respawn) = world.entities.get_mut::<Respawn>(id) {
        respawn.left = respawn.delay;
    }
    let drop = world.entities.get::<DropOnDeath>(id).copied();
    let feet = world.entities.get::<Transform>(id).map(|transform| transform.position);
    if let (Some(drop), Some([x, y, z])) = (drop, feet) {
        if drop.unique {
            world.remove_pickups(|p| !(p.dropped && p.item == drop.item));
        }
        let item = world.add_pickup([x, y + DROP_FLOAT, z], drop.item, drop.count, true);
        tracing::debug!(id, item, "dropped on death");
    }
    let (style, off) = ending(&harm, amount, before, near);
    if let Some(limb) = off {
        world.entities.insert(id, super::wounds::Torn(limb));
    }
    events::died(world, Died { victim: id, killer: other, weapon, style, from });
    tracing::debug!(id, killer = other, weapon, "killed");
    true
}

/// Puts entity `id` at its home on the ground, whole, and marks it `Respawned`.
pub fn place_at_home(world: &mut World, id: u32) {
    let Some(Home(home)) = world.entities.get::<Home>(id).copied() else { return };
    let y = open_ground(world, home[0], home[1]).unwrap_or_else(|| world.map.ground.height_at(home[0], home[1]));
    if let Some(mut transform) = world.entities.get_mut::<Transform>(id) {
        transform.position = [home[0], y, home[1]];
    }
    if let Some(mut health) = world.entities.get_mut::<Health>(id) {
        health.hp = health.max;
    }
    if let Some(mut respawn) = world.entities.get_mut::<Respawn>(id) {
        respawn.left = 0;
    }
    world.entities.insert(id, Respawned);
}

impl Mechanic for Life {
    fn on_tick(&mut self, world: &mut World, _dt: f32) {
        for id in world.entities.ids::<(With<Health>, With<Respawn>)>() {
            if world.entities.get::<Health>(id).is_none_or(Health::alive) {
                continue;
            }
            let Some(mut respawn) = world.entities.get_mut::<Respawn>(id) else { continue };
            respawn.left = respawn.left.saturating_sub(1);
            if respawn.left == 0 {
                place_at_home(world, id);
            }
        }
    }
}
