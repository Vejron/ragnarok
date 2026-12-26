use shared::vec3;
use crate::entities::{Health, HurtBy, Hurtbox, Transform, With};
use super::Mechanic;
use crate::game::{Autopilot, Bot, Burning, Died, Doomed, Mounts, Player, Seat, Seats, Vehicle, World, Wreck};
use sim::{CarCondition, CarControls, CarImpact, CarPose, Character, Obj, half_extents};
use shared::consts::*;
use shared::vehicles::vehicle_def;
use shared::protocol::{
    DAMAGE_FRONT, DAMAGE_LEFT, DAMAGE_REAR, DAMAGE_RIGHT, DAMAGE_WHEELS, KIND_JEEP, KIND_TANK, ShotEvent, WEAPON_CRASH, is_drone,
    WEAPON_ROADKILL, WEAPON_SCRAPE, vehicle_hp,
};
use shared::quant::to_cm;
use std::collections::BTreeMap;

pub mod doors;
#[cfg(test)]
mod sheet;
pub use doors::{Stepping, step_byte, stepped_out, stepping};

/// Vehicles the map editor placed, seats, and driving them.
///
/// `BUTTON_USE` is one press per input frame: it boards the nearest vehicle with a free seat, or
/// leaves the one the player sits in. A driver's axes and `BUTTON_JUMP` (handbrake) steer the car;
/// passengers only ride, except the gunner of a tank or a helicopter (see `Gunnery`). A helicopter's pilot leans it with the axes and climbs on `BUTTON_JUMP`,
/// sinks on `BUTTON_RUN`. Cars are dynamic bodies stepped here, once per tick, after all input
/// is in. `BUTTON_RELOAD` moves a seated player to a free seat of the same vehicle.
pub struct Vehicles;

/// Cars at least this fast (or any overlap at all) hurl a standing player away.
/// Knockback speed is the car's speed times this, within the limits below.
const KNOCK_SPEED_FACTOR: f32 = 1.1;
const KNOCK_MIN_PUSH: f32 = 2.5;
/// Hop given to a player who is hit: `KNOCK_HOP + KNOCK_HOP_PER_SPEED * speed`, at most `KNOCK_HOP_MAX`.
const KNOCK_HOP: f32 = 2.0;
const KNOCK_HOP_PER_SPEED: f32 = 0.25;
const KNOCK_HOP_MAX: f32 = 8.0;
/// A car slower than this (m/s) only shoves a soldier. Faster, it hurts more and more steeply, and
/// takes all a soldier has at `ROADKILL_LETHAL_SPEED` (90 km/h): below it they are mostly tossed.
const ROADKILL_MIN_SPEED: f32 = 3.0;
const ROADKILL_LETHAL_SPEED: f32 = 25.0;
/// A car at least this fast (m/s) knocks a soldier down, however slow: tossed, they lie a moment.
const CAR_KNOCKDOWN_SPEED: f32 = 2.0;
/// Ticks before the same player can be hit again, so one pass is one hit.
const HIT_COOLDOWN: u32 = 12;
/// A car on its side or roof this long, and not moving, is set back on its wheels.
const UNFLIP_TICKS: u32 = 3 * TICK_RATE;
/// A floating hull (a boat or a submarine) slower than this, m/s, does not knock anyone over.
const HULL_KNOCK_SPEED: f32 = 4.0;

/// How high above the ground a fresh vehicle of `kind` starts, at its chassis centre.
pub(super) fn drop_height(kind: u8) -> f32 {
    vehicle_def(kind).body.drop_y
}

/// Vehicle `vid` put back as new: whole, restocked and, once its wreck has burnt out, `HurtBy` no one.
pub(super) fn restore(world: &mut World, vid: u32, burnt: bool) {
    let mut health = world.entities.of_mut::<Health>(vid);
    health.hp = health.max;
    if burnt {
        world.entities.remove::<(Wreck, HurtBy)>(vid);
    }
    world.entities.remove::<(Burning, Doomed)>(vid);
    if let Some(mut mounts) = world.entities.get_mut::<Mounts>(vid) {
        mounts.restock();
    }
    // A machine with two forms comes back in the one it was placed in.
    super::folding::unfold(world, vid);
}

pub(super) fn add_vehicle(world: &mut World, kind: u8, position: [f32; 3], yaw: f32) -> u32 {
    let id = world.alloc_id();
    world.physics.add_car(id, kind, position, yaw);
    world.entities.spawn(
        id,
        (Vehicle {
            kind,
            controls: CarControls::default(),
            home: (position, yaw),
            stuck_ticks: 0,
            turret_hp: TANK_TURRET_HP,
            damage: [0; shared::protocol::DAMAGE_SLOTS],
            parts: Vehicle::fresh_parts(kind),
            scrape_in: 0,
            lamp: false,
            lamp_held: false,
            siren: false,
            siren_held: false,
            doors: Default::default(),
            fuel: 1.0,
            dry_ticks: 0,
        },
        Health::full(vehicle_hp(kind)),
        Seats::empty(vehicle_def(kind).seats),
    ));
    if let Some(mounts) = Mounts::fresh(vehicle_def(kind).mounts) {
        world.entities.insert(id, mounts);
    }
    id
}

/// Where a fresh vehicle of `kind` starts over `(x, z)`: its chassis centre `drop_height` over the
/// ground, or over the water for a submarine or a boat, which only float (`None` where there is no
/// open water). A seaplane starts afloat where there is open water and on its wheels where there is not.
fn start_position(world: &World, kind: u8, x: f32, z: f32) -> Option<[f32; 3]> {
    let spec = &vehicle_def(kind).spec;
    if spec.lift.afloat() {
        return Some([x, world.physics.water_level(x, z)? + drop_height(kind), z]);
    }
    if let Some(floats) = spec.airframe.and_then(|airframe| airframe.floats)
        && let Some(level) = world.physics.water_level(x, z)
    {
        return Some([x, level + floats.keel - floats.draft, z]);
    }
    Some([x, world.map.ground.height_at(x, z) + drop_height(kind), z])
}

/// Horizontal unit vectors `(right, back)` for a heading.
fn axes(yaw: f32) -> ([f32; 2], [f32; 2]) {
    let (sin, cos) = yaw.sin_cos();
    ([cos, -sin], [sin, cos])
}

/// The standing spot next to a car for a player leaving `seat`, or above it when it is boxed in.
pub(super) fn exit_position(world: &World, kind: u8, pose: &CarPose, seat: usize) -> [f32; 3] {
    let half = half_extents(kind);
    // One built of two is left from whichever of its cars the seat is in: the rear one by its door.
    let in_rear = vehicle_def(kind).spec.rear.is_some_and(|rear| seat >= rear.first_seat);
    let one_body = pose.bend.is_none();
    let car = pose.rear().filter(|_| in_rear).unwrap_or(*pose);
    let (right, back) = axes(car.yaw());
    // Whoever leaves a boat or a gun steps back onto its deck or behind it.
    if let Some(exit) = vehicle_def(kind).exit.filter(|_| one_body || in_rear) {
        let spot = pose.world_point(exit);
        // A Titan's is a leg's length under its hull, which is under the ground when it crouches or
        // leans: nobody is set down lower than standing on the ground, there or, where its
        // lowered body is in the way, as far behind it or out to a side of it.
        let ground = |[x, _, z]: [f32; 3]| world.map.ground.height_at(x, z) + STAND_CENTRE + 0.1;
        if spot[1] >= ground(spot) {
            if world.physics.character_fits(spot) {
                return spot;
            }
        } else {
            let [ex, ey, ez] = exit;
            let reach = ex.hypot(ez);
            for around in [[ex, ey, ez], [-ex, ey, -ez], [-reach, ey, 0.0], [reach, ey, 0.0], [-2.0 * reach, ey, 0.0], [2.0 * reach, ey, 0.0]] {
                let [x, _, z] = pose.world_point(around);
                let spot = [x, ground([x, 0.0, z]), z];
                if world.physics.character_fits(spot) {
                    return spot;
                }
            }
        }
    }
    let side = if seat.is_multiple_of(2) { -1.0 } else { 1.0 };
    let reach_side = half[0] + CAPSULE_RADIUS + 0.6;
    let reach_end = half[2] + CAPSULE_RADIUS + 0.6;
    let y = car.position[1] + 0.3;
    let around = [(side * reach_side, 0.0), (-side * reach_side, 0.0), (0.0, reach_end), (0.0, -reach_end)];
    for (lx, lz) in around {
        let spot = [car.position[0] + right[0] * lx + back[0] * lz, y, car.position[2] + right[1] * lx + back[1] * lz];
        if world.physics.character_fits(spot) {
            return spot;
        }
    }
    [car.position[0], car.position[1] + 2.5, car.position[2]]
}

/// Hitches the free towed gun (a mortar, a Pak) within `HITCH_REACH` of the car its driver drives, or lets
/// go of the one that car tows. Both need the car at a near standstill, and a gun with no one aboard it.
fn hitch(world: &mut World, id: u32) {
    let Some(seat) = world.entities.get::<Player>(id).and_then(|player| player.seat) else { return };
    let car = seat.vehicle;
    if seat.index != 0 || world.entities.get::<Vehicle>(car).is_none_or(|vehicle| world.entities.dead(car) || !vehicle_def(vehicle.kind).car_wheels) {
        return;
    }
    let Some(pose) = world.physics.car_pose(car) else { return };
    let speed = vec3::length(pose.velocity);
    if speed > HITCH_MAX_SPEED {
        return;
    }
    if let Some(mortar) = world.physics.towing(car) {
        world.physics.unhitch(mortar);
        tracing::debug!(id, car, mortar, "unhitched");
        return;
    }
    let nearest = world.entities.all::<Vehicle>()
        .filter(|&(mortar, vehicle)| vehicle_def(vehicle.kind).body.towed && !world.entities.dead(mortar) && world.entities.get::<Seats>(mortar).is_none_or(Seats::vacant))
        .filter_map(|(mortar, _)| world.physics.tow_reach(car, mortar).map(|reach| (reach, mortar)))
        .filter(|&(reach, mortar)| reach <= HITCH_REACH && world.physics.towed_by(mortar).is_none())
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, mortar)) = nearest {
        world.physics.hitch(car, mortar);
        tracing::debug!(id, car, mortar, "hitched");
    }
}

/// Where a vehicle of `kind` is boarded from: its hull, but a legged one's from between its feet, a
/// leg's length below its hull, which is out of reach above a soldier's head, and a gun's behind its
/// breech (`VehicleDef::board`). Mirrored in `game.ts`.
fn boarding_point(kind: u8, pose: &CarPose) -> [f32; 3] {
    let def = vehicle_def(kind);
    if let Some(board) = def.board {
        return pose.world_point(board);
    }
    let [x, y, z] = pose.position;
    [x, y - def.body.legs, z]
}

/// The last seat of `seats` with a bot in it that gives it up for player `id`, one of its own side.
fn yielding(world: &World, seats: &Seats, id: u32) -> Option<usize> {
    if world.entities.has::<Bot>(id) {
        return None;
    }
    (0..seats.len()).rev().find(|&index| seats[index].is_some_and(|rider| world.entities.has::<Bot>(rider) && super::combat::same_team(world, id, rider)))
}

pub fn board(world: &mut World, id: u32) {
    let Some(player) = world.entities.get::<Player>(id) else { return };
    // Knocked down, they cannot climb aboard until they are up.
    if player.character.down > 0 {
        return;
    }
    let here = player.character.position;
    let away = |from: [f32; 3]| vec3::distance(from, here);
    let mut nearest: Option<(f32, u32, usize)> = None;
    for (vid, vehicle) in world.entities.all::<Vehicle>() {
        // A towed mortar is being pulled, and no one climbs on while it is. A drone is flown from afar.
        if world.entities.dead(vid) || world.physics.towed_by(vid).is_some() || is_drone(vehicle.kind) {
            continue;
        }
        // In a battle nobody climbs in with an enemy crew.
        if world.battle.is_some() && world.entities.get::<Seats>(vid).is_some_and(|seats| seats.riders().any(|rider| !super::combat::same_team(world, id, rider))) {
            continue;
        }
        let Some(free) = world.entities.get::<Seats>(vid).and_then(|seats| seats.free().or_else(|| yielding(world, seats, id))) else { continue };
        let Some(pose) = world.physics.car_pose(vid) else { continue };
        // A car of the traffic has its driver in it, who is dragged out: not while it is driving.
        if world.entities.has::<super::traffic::TrafficCar>(vid) && pose.forward_speed.abs() > super::traffic::DRAG_SPEED {
            continue;
        }
        // A police car or an ambulance with its crew in it is theirs: nobody drags an officer out.
        if super::traffic::crewed(world, vid) {
            continue;
        }
        let mut distance = away(boarding_point(vehicle.kind, &pose));
        let mut free = free;
        // One built of two is boarded from either car, and by the rear one into a seat there if one is free.
        if let (Some(rear), Some(car)) = (vehicle_def(vehicle.kind).spec.rear, pose.rear())
            && away(car.position) < distance
        {
            distance = away(car.position);
            free = world.entities.of::<Seats>(vid).free_from(rear.first_seat).unwrap_or(free);
        }
        if distance <= ENTER_RADIUS && nearest.is_none_or(|(best, ..)| distance < best) {
            nearest = Some((distance, vid, free));
        }
    }
    let Some((_, vehicle, free)) = nearest else { return };
    // Full, but for a bot who gets out for them.
    if let Some(bot) = world.entities.of::<Seats>(vehicle).rider(free) {
        alight(world, bot);
    }
    // By the door of a free seat, they take that one.
    let index = doors::door_within(world, vehicle, here, DOOR_REACH).map_or(free, |(seat, _)| seat);
    // The driver of a car of the traffic still at its wheel gets out by the same door first.
    let wait = if index == 0 && world.entities.all::<super::traffic::Driver>().any(|(_, driver)| driver.vehicle == vehicle && driver.seat == 0) { doors::out_ticks() } else { 0 };
    if seat(world, id, vehicle, index) {
        doors::start_in(world, id, vehicle, index, wait);
    }
}

/// How near where a door is got out of someone must stand to get in by it rather than by whichever
/// seat is free first, metres.
const DOOR_REACH: f32 = 1.6;

/// Player `id` leaves the seat they sit in: by its door, if it has one, while the car is slow
/// enough; bailing out of a car that is going too fast; and otherwise at once.
fn leave(world: &mut World, id: u32) {
    let Some(seat) = world.entities.get::<Player>(id).and_then(|player| player.seat) else { return };
    let Some(pose) = world.physics.car_pose(seat.vehicle) else {
        alight(world, id);
        return;
    };
    let def = vehicle_def(world.entities.get::<Vehicle>(seat.vehicle).map_or(KIND_JEEP, |vehicle| vehicle.kind));
    if seat.remote {
        alight(world, id);
    } else if (def.car_wheels || !def.doors.is_empty()) && vec3::length(pose.velocity) > BAIL_SPEED {
        doors::bail(world, id);
    } else if !doors::start_out(world, id, seat.vehicle, seat.index, true) {
        alight(world, id);
    }
}

/// Sits player `id` in seat `index` of `vehicle`, if it is free. A bot of a crew takes its own seat
/// this way, where `BUTTON_USE` would take the first one free.
pub fn seat(world: &mut World, id: u32, vehicle: u32, index: usize) -> bool {
    if world.entities.dead(vehicle) {
        return false;
    }
    let free = world.entities.get::<Seats>(vehicle).is_some_and(|seats| index < seats.len() && seats[index].is_none());
    if !free || world.entities.get::<Player>(id).is_none_or(|player| player.seat.is_some()) {
        return false;
    }
    world.entities.of_mut::<Seats>(vehicle)[index] = Some(id);
    let mut player = world.entities.of_mut::<Player>(id);
    player.seat = Some(Seat { vehicle, index, remote: false, from: None });
    // Nobody sits on their hands: an ape in a seat is in ape movement again when it gets out.
    player.character.end_ape();
    player.character.vy = 0.0;
    player.character.ride = 0;
    tracing::debug!(id, vehicle, index, "boarded");
    true
}

/// Parks a fresh tank at `[x, z]` facing `yaw`, unless there are `MAX_VEHICLES` already or it does
/// not fit there.
pub fn add_tank(world: &mut World, [x, z]: [f32; 2], yaw: f32) -> Option<u32> {
    let position = [x, world.map.ground.height_at(x, z) + drop_height(KIND_TANK), z];
    if world.entities.count::<Vehicle>() >= MAX_VEHICLES || !world.physics.car_fits(KIND_TANK, position, yaw) {
        return None;
    }
    Some(add_vehicle(world, KIND_TANK, position, yaw))
}

/// Parks a fresh vehicle of `kind` at `[x, z]` facing `yaw`, as one placed in the map editor is,
/// unless there are `MAX_VEHICLES` already, it does not fit there, or it floats and there is no
/// open water.
pub fn park(world: &mut World, kind: u8, [x, z]: [f32; 2], yaw: f32) -> Option<u32> {
    let position = start_position(world, kind, x, z)?;
    if world.entities.count::<Vehicle>() + 1 > MAX_VEHICLES || !world.physics.car_fits(kind, position, yaw) {
        return None;
    }
    Some(add_vehicle(world, kind, position, yaw))
}

/// Takes vehicle `vid` out of the world. Anyone aboard is set down beside it first.
pub fn remove_vehicle(world: &mut World, vid: u32) {
    let aboard: Vec<u32> = world.entities.get::<Seats>(vid).map(|seats| seats.riders().collect()).unwrap_or_default();
    for id in aboard {
        alight(world, id);
    }
    world.physics.detach(vid);
    world.entities.despawn(vid);
    world.physics.remove_car(vid);
}

/// Empties the player's seat. Returns where they sat.
fn vacate(world: &mut World, id: u32) -> Option<Seat> {
    let seat = world.entities.get_mut::<Player>(id)?.seat.take()?;
    if let Some(mut seats) = world.entities.get_mut::<Seats>(seat.vehicle) {
        seats.take(seat.index);
    }
    if seat.index == 0 && let Some(mut vehicle) = world.entities.get_mut::<Vehicle>(seat.vehicle) {
        vehicle.controls = CarControls::default();
    }
    Some(seat)
}

/// Moves a seated player to the next seat of the same vehicle that is free or has a bot of their own
/// side in it, who takes theirs, if there is one. Seat 0
/// drives and a tank's seat 1 works the gun, so a lone crewman can take either job.
fn switch_seat(world: &mut World, id: u32) {
    let Some(seat) = world.entities.get::<Player>(id).and_then(|player| player.seat) else { return };
    let Some(seats) = world.entities.get::<Seats>(seat.vehicle) else { return };
    let count = seats.len();
    let person = !world.entities.has::<Bot>(id);
    let gives_up = |rider: u32| person && world.entities.has::<Bot>(rider) && !world.entities.has::<Stepping>(rider) && super::combat::same_team(world, id, rider);
    let Some(free) = (1..count).map(|step| (seat.index + step) % count).find(|&index| seats[index].is_none_or(gives_up)) else { return };
    let swapped = seats[free];
    {
        let mut seats = world.entities.of_mut::<Seats>(seat.vehicle);
        seats[seat.index] = swapped;
        seats[free] = Some(id);
    }
    if let Some(mut bot) = swapped.and_then(|bot| world.entities.get_mut::<Player>(bot)) {
        bot.seat = Some(Seat { vehicle: seat.vehicle, index: seat.index, remote: false, from: None });
    }
    if let Some(mut player) = world.entities.get_mut::<Player>(id) {
        player.seat = Some(Seat { vehicle: seat.vehicle, index: free, remote: false, from: None });
    }
    tracing::debug!(id, vehicle = seat.vehicle, from = seat.index, to = free, "switched seat");
}

/// Takes player `id` out of their seat and stands them beside the vehicle.
pub fn alight(world: &mut World, id: u32) {
    alight_at(world, id, None);
}

/// Takes player `id` out of their seat and stands them at `at` (the middle of a standing soldier),
/// or with `None` beside the vehicle, wherever there is room.
fn alight_at(world: &mut World, id: u32, at: Option<[f32; 3]>) {
    world.entities.remove::<Stepping>(id);
    let Some(seat) = vacate(world, id) else { return };
    let Some(pose) = world.physics.car_pose(seat.vehicle) else { return };
    let kind = world.entities.get::<Vehicle>(seat.vehicle).map_or(KIND_JEEP, |vehicle| vehicle.kind);
    let position = at.unwrap_or_else(|| exit_position(world, kind, &pose, seat.index));
    if let Some(mut player) = world.entities.get_mut::<Player>(id) {
        // Stamina keeps what it was when they got in: a ride is no rest.
        let Character { spent, winded, skis, .. } = player.character;
        player.character = Character { position, yaw: pose.yaw(), spent, winded, skis, ..Default::default() };
    }
    tracing::debug!(id, vehicle = seat.vehicle, "alighted");
}

/// A car slower than this (m/s) only nudges a tree.
const TREE_RAM_MIN_SPEED: f32 = 4.0;
/// A tank barely has to be moving to push a tree over.
const TANK_TREE_RAM_MIN_SPEED: f32 = 0.3;
/// Tree damage per m/s of speed at the moment of impact: ten m/s fells a sapling, a broad trunk wants a run-up.
const TREE_RAM_DAMAGE_PER_SPEED: f32 = 6.0;
/// A tank's weight against a tree: even a broad trunk goes over in one hit at a walking pace.
const TANK_TREE_FACTOR: f32 = 5.0;
/// Share of its speed a car keeps through a tree it fells, as the trunk gives way.
const CAR_PLOW_KEEP: f32 = 0.6;
/// How far (metres) past its hull a tank reaches for a trunk: beyond its nose and tail, and out past its sides.
const TANK_PLOW_PAST_END: f32 = 0.6;
const TANK_PLOW_PAST_SIDE: f32 = 0.5;

/// Share of its speed a light vehicle keeps through the fence it breaks: wire and posts barely slow it.
const FENCE_KEEP: f32 = 0.95;

/// Fells the trees and breaks the walls a car is driving into. Speed is taken from before the step, as the impact
/// itself has already slowed the car by now; a tree that goes down gives some of it back.
/// A piece of a wall or guard rail is broken by the blow it takes instead: the speed it took out of
/// the car this tick. A car scraping along one, or leaning on it as it turns, loses little to it and
/// slides on, where its own speed would knock the piece out and catch its nose on the next.
/// (A heavy vehicle never touches a tree: see `plow_trees`.)
fn run_down_trees(world: &mut World, before: &BTreeMap<u32, CarPose>) {
    let mut blows: std::collections::HashMap<(u32, Obj), f32> = std::collections::HashMap::new();
    for impact in world.physics.car_impacts() {
        if let Some(object @ Obj::Line(_)) = impact.object {
            let blow = blows.entry((impact.car, object)).or_default();
            *blow = blow.max(impact.dv);
        }
    }
    for (vid, object) in world.physics.car_tree_contacts() {
        let (Some(pose), Some(vehicle)) = (before.get(&vid), world.entities.get::<Vehicle>(vid)) else { continue };
        let speed = match object {
            Obj::Line(_) => blows.get(&(vid, object)).copied().unwrap_or(0.0),
            _ => pose.velocity[0].hypot(pose.velocity[2]),
        };
        let (kind, wrecked) = (vehicle.kind, world.entities.dead(vid));
        if speed < TREE_RAM_MIN_SPEED || wrecked || is_drone(kind) {
            continue;
        }
        let amount = (speed * TREE_RAM_DAMAGE_PER_SPEED) as u16;
        let driver = world.entities.get::<Seats>(vid).and_then(|seats| seats.rider(0));
        if super::combat::damage_object(world, object, amount, pose.position, driver) && !vehicle_def(kind).body.flies {
            // Only what the trunk took off the ground speed; falling and climbing are left to the physics.
            let now = world.physics.car_pose(vid).map_or(pose.velocity, |now| now.velocity);
            let kept = [pose.velocity[0] * CAR_PLOW_KEEP, now[1], pose.velocity[2] * CAR_PLOW_KEEP];
            if now[0].hypot(now[2]) < kept[0].hypot(kept[2]) {
                world.physics.set_car_velocity(vid, kept);
            }
        }
    }
}

/// A heavy vehicle (a tank, a Strv or an AMV) drives through destructible trunks and walls without being slowed (they are not in
/// what its hull touches, and the client's prediction leaves them out the same way), and fells every
/// one its hull overlaps, hard, in proportion to its speed.
///
/// A fence is in nothing's way but a soldier's (`sim::fences`): every vehicle goes through it, and the
/// pieces its hull overlaps break outright, taking a little off a light one's speed.
fn plow_trees(world: &mut World, before: &BTreeMap<u32, CarPose>) {
    let moving: Vec<(u32, u8)> = world.entities.all::<Vehicle>().filter(|&(vid, vehicle)| !is_drone(vehicle.kind) && !world.entities.dead(vid)).map(|(vid, vehicle)| (vid, vehicle.kind)).collect();
    for (vid, kind) in moving {
        let (Some(was), Some(now)) = (before.get(&vid), world.physics.car_pose(vid)) else { continue };
        let speed = was.velocity[0].hypot(was.velocity[2]);
        // A car on rails keeps to its lane, where there is nothing to drive through.
        if speed < TANK_TREE_RAM_MIN_SPEED || world.physics.car_on_rails(vid) {
            continue;
        }
        let heavy = vehicle_def(kind).body.heavy;
        // The hull is long: look at its middle and a point towards each end. A tank reaches a little
        // past its hull; anything else is taken at its own size. Each car of one built of two is looked at.
        let [hx, _, hz] = sim::half_extents(kind);
        let (reach, spread) = if heavy { ((hz + TANK_PLOW_PAST_END - hx - TANK_PLOW_PAST_SIDE).max(0.0), hx + TANK_PLOW_PAST_SIDE) } else { ((hz - hx).max(0.0), hx + 0.1) };
        let along = |car: CarPose| [-reach, 0.0, reach].map(|along| [car.position[0] - car.yaw().sin() * along, car.position[1], car.position[2] - car.yaw().cos() * along]);
        let mut found: Vec<Obj> = std::iter::once(now).chain(now.rear()).flat_map(along).flat_map(|at| world.physics.objects_near(at, spread)).collect();
        found.sort_by_key(|object| match *object {
            Obj::Building(id) => (0, id),
            Obj::Tree(id) => (1, id),
            Obj::Line(id) => (2, id),
        });
        found.dedup();
        let amount = (speed * TREE_RAM_DAMAGE_PER_SPEED * TANK_TREE_FACTOR) as u16;
        let driver = world.entities.get::<Seats>(vid).and_then(|seats| seats.rider(0));
        let mut fences = 0;
        for object in found {
            match object {
                Obj::Building(_) => {}
                Obj::Tree(_) if heavy => {
                    super::combat::damage_object(world, object, amount, now.position, driver);
                }
                Obj::Tree(_) => {}
                Obj::Line(id) => {
                    let Some(def) = world.line_piece(id).map(|piece| piece.def) else { continue };
                    if def.wall && heavy {
                        super::combat::damage_object(world, object, amount, now.position, None);
                    } else if !def.wall && super::combat::damage_object(world, object, def.hp, now.position, None) {
                        fences += 1;
                    }
                }
            }
        }
        if fences > 0 && !heavy && !vehicle_def(kind).body.flies {
            let velocity = world.physics.car_pose(vid).map_or(now.velocity, |pose| pose.velocity);
            world.physics.set_car_velocity(vid, [velocity[0] * FENCE_KEEP, velocity[1], velocity[2] * FENCE_KEEP]);
        }
    }
}

/// Speed (m/s) a contact must take out of a vehicle in one tick to break a wall.
const RAM_MIN_DV: f32 = 2.5;
/// Speed (m/s) a contact must take out of a vehicle in one tick to hurt it.
const CRASH_MIN_DV: f32 = 5.0;
/// Health lost per m/s over that: a head-on hit into a wall at 25 m/s wrecks a jeep.
const CRASH_HP_PER_DV: f32 = 5.0;
/// Damage to the side that took the hit, and to a wheel right at it, per m/s over the threshold.
const CRASH_DENT_PER_DV: f32 = 12.0;
const CRASH_WHEEL_PER_DV: f32 = 28.0;
/// How near (metres) a hit must be to a wheel to hurt it.
pub const WHEEL_REACH: f32 = 1.8;
/// Wheel damage per point of weapon damage, right on the wheel: a few revolver rounds or two
/// sniper rounds take one off.
const SHOT_WHEEL_PER_DAMAGE: f32 = 1.8;
/// How near a bullet must land to a wheel to hurt it; a blast uses `WHEEL_REACH`.
pub const BULLET_WHEEL_REACH: f32 = 1.0;
/// The share of a contact's push that must be up along the vehicle's own up axis for it to be a blow
/// from below: within about 40° of straight up through its floor.
const FROM_BELOW: f32 = 0.75;
/// A tree gives way, so hitting one hurts half as much.
const TREE_CRASH_FACTOR: f32 = 0.5;
/// A lighter contact than a crash throws sparks if the vehicle is this fast (m/s), at most every few ticks.
const SCRAPE_MIN_DV: f32 = 0.03;
const SCRAPE_SPEED: f32 = 4.0;
const SCRAPE_EVERY: u8 = 4;

/// Whether a vehicle of `kind` has a car's four wheels, which can be bent and lost.
fn has_car_wheels(kind: u8) -> bool {
    vehicle_def(kind).car_wheels
}

/// Where a car's wheels touch, in its own frame (`x`, `z`): front left, front right, rear left, rear right.
fn wheel_spots(kind: u8) -> [[f32; 2]; 4] {
    let def = vehicle_def(kind);
    let (track, axle) = (def.track_half(), def.axle_z());
    [[-track, -axle], [track, -axle], [-track, axle], [track, axle]]
}

/// Adds the damage of a hit `over` m/s past the threshold at `local` (the vehicle's frame) to
/// `damage`: mostly to the side it came from, shared at a corner, and to any wheel near it.
fn dent(kind: u8, damage: &mut [u8; shared::protocol::DAMAGE_SLOTS], local: [f32; 3], over: f32) {
    let [hx, ..] = half_extents(kind);
    // Its front end to its back end, the rear car's on one built of two.
    let [front, back] = vehicle_def(kind).spec.span();
    let (nx, nz) = (local[0] / hx, (2.0 * local[2] - front - back) / (back - front));
    let sides = [(DAMAGE_FRONT, -nz), (DAMAGE_REAR, nz), (DAMAGE_LEFT, -nx), (DAMAGE_RIGHT, nx)].map(|(side, toward)| (side, toward.max(0.0).powi(2)));
    let total: f32 = sides.iter().map(|(_, weight)| weight).sum();
    let add = |value: &mut u8, amount: f32| *value = (f32::from(*value) + amount).round().min(255.0) as u8;
    if total > 0.0 {
        for (side, weight) in sides {
            add(&mut damage[side], over * CRASH_DENT_PER_DV * weight / total);
        }
    }
    if !has_car_wheels(kind) {
        return;
    }
    hurt_wheels(kind, damage, local, over * CRASH_WHEEL_PER_DV, WHEEL_REACH);
}

/// Adds up to `amount` damage to each wheel within `reach` metres of `local` (the vehicle's frame),
/// scaled by how close it is. A tank, a helicopter and a plane have no wheels to lose.
fn hurt_wheels(kind: u8, damage: &mut [u8; shared::protocol::DAMAGE_SLOTS], local: [f32; 3], amount: f32, reach: f32) {
    if !has_car_wheels(kind) {
        return;
    }
    for (wheel, [x, z]) in wheel_spots(kind).into_iter().enumerate() {
        let near = 1.0 - (local[0] - x).hypot(local[2] - z) / reach;
        if near > 0.0 {
            let value = &mut damage[DAMAGE_WHEELS + wheel];
            *value = (f32::from(*value) + amount * near).round().min(255.0) as u8;
        }
    }
}

/// Weapons fire at vehicle `vid` that hit at `point` (world) for `damage` points of weapon damage:
/// bends or knocks off a wheel it landed near. The hull's own health is handled by the caller.
pub fn shoot_wheels(world: &mut World, vid: u32, point: [f32; 3], damage: f32, reach: f32) {
    let Some(pose) = world.physics.car_pose(vid) else { return };
    if world.entities.dead(vid) {
        return;
    }
    let Some(mut vehicle) = world.entities.get_mut::<Vehicle>(vid) else { return };
    let offset = vec3::sub(point, pose.position);
    hurt_wheels(vehicle.kind, &mut vehicle.damage, pose.local_dir(offset), damage * SHOT_WHEEL_PER_DAMAGE, reach);
}

/// Hurts every vehicle that hit something hard in the last step, and makes sparks fly from those
/// grinding along something. Each vehicle counts its hardest contact.
fn crash(world: &mut World, before: &BTreeMap<u32, CarPose>) {
    let mut hardest: BTreeMap<u32, (f32, CarImpact)> = BTreeMap::new();
    for impact in world.physics.car_impacts() {
        let Some(vehicle) = world.entities.get::<Vehicle>(impact.car) else { continue };
        let dv = severity(vehicle.kind, &impact);
        if hardest.get(&impact.car).is_none_or(|&(known, _)| dv > known) {
            hardest.insert(impact.car, (dv, impact));
        }
    }
    for vid in world.entities.ids::<With<Vehicle>>() {
        let mut vehicle = world.entities.of_mut::<Vehicle>(vid);
        vehicle.scrape_in = vehicle.scrape_in.saturating_sub(1);
    }
    // Every wall it hit gives way, not just the hardest contact.
    let rams: Vec<_> = world.physics.car_impacts().into_iter().filter(|i| i.dv > RAM_MIN_DV).collect();
    for impact in rams {
        let Some(vehicle) = world.entities.get::<Vehicle>(impact.car) else { continue };
        if world.entities.dead(impact.car) || is_drone(vehicle.kind) {
            continue;
        }
        let kind = vehicle.kind;
        match impact.object {
            Some(Obj::Building(id)) => {
                // Through the hole it broke, it goes on with part of the speed it came in with.
                let keep = super::combat::ram_building(world, id, impact.point, impact.dv, kind);
                if let (Some(keep), Some(pose), Some(now)) = (keep, before.get(&impact.car), world.physics.car_pose(impact.car)) {
                    world.physics.set_car_velocity(impact.car, sim::breach_velocity(pose.velocity, now.velocity, keep));
                }
            }
            // Placed cubes give way like a wall.
            None if impact.construct => super::combat::ram_cubes(world, impact.point, impact.dv, kind),
            _ => {}
        }
    }
    for (vid, (dv, impact)) in hardest {
        // A drone's own collisions are what set it off (see `Drones`).
        if world.entities.dead(vid) {
            continue;
        }
        let Some(mut vehicle) = world.entities.get_mut::<Vehicle>(vid) else { continue };
        if is_drone(vehicle.kind) {
            continue;
        }
        let [x, y, z] = impact.point.map(to_cm);
        let mut over = dv - CRASH_MIN_DV;
        if over <= 0.0 {
            let speed = before.get(&vid).map_or(0.0, |pose| vec3::length(pose.velocity));
            if dv > SCRAPE_MIN_DV && speed > SCRAPE_SPEED && vehicle.scrape_in == 0 {
                vehicle.scrape_in = SCRAPE_EVERY;
                world.shots.push(ShotEvent { shooter: vid, weapon: WEAPON_SCRAPE, x, y, z, yaw: SHOT_NO_YAW, dip: SHOT_NO_DIP });
            }
            continue;
        }
        over *= vehicle_def(vehicle.kind).body.crash;
        if matches!(impact.object, Some(Obj::Tree(_))) {
            over *= TREE_CRASH_FACTOR;
        }
        dent(vehicle.kind, &mut vehicle.damage, impact.local, over);
        doors::crash_doors(world, vid, impact.local, over);
        // Whoever drove the other vehicle into it is to blame, should it go up.
        let attacker = impact.other_car.and_then(|other| world.entities.get::<Seats>(other)?.rider(0));
        world.shots.push(ShotEvent { shooter: vid, weapon: WEAPON_CRASH, x, y, z, yaw: SHOT_NO_YAW, dip: SHOT_NO_DIP });
        super::combat::damage_vehicle(world, vid, (over * CRASH_HP_PER_DV).round().min(255.0) as u8, attacker);
    }
}

/// How hard `impact` hit a vehicle of `kind`, m/s. A sled (a kind whose hull has a swept `nose`) is
/// built to be slammed up and down by the ground under its skis and belly, so only the part of a
/// ground hit that stopped it counts: running fast onto a slope does not hurt it, into a bank does.
/// For every other kind a blow from below (a landing, a bump or a kerb it bottomed out on) is taken
/// by its wheels and underbody up to its `Body::belly`, and only what is over that counts. A ram into
/// a wall or another vehicle, and a dive onto its nose, count in full.
fn severity(kind: u8, impact: &CarImpact) -> f32 {
    let def = vehicle_def(kind);
    if impact.ground && def.spec.nose > 0.0 {
        return impact.stopped;
    }
    if impact.lift < impact.dv * FROM_BELOW {
        return impact.dv;
    }
    (impact.dv - def.body.belly).max(0.0)
}

/// Runs down every living creature (a rooster) a car overlaps fast enough to run a soldier down, by the
/// same amount; whoever drives sees the hit. A creature is not thrown: it has no momentum to give.
fn run_down_creatures(world: &mut World) {
    let mut run_down = Vec::new();
    for id in world.entities.ids::<(With<Transform>, With<Hurtbox>, With<Health>)>() {
        // A driver of the traffic is at the wheel of a car, not under one.
        if world.entities.dead(id) || world.entities.has::<super::Driver>(id) {
            continue;
        }
        let (transform, hurtbox) = (world.entities.of::<Transform>(id), world.entities.of::<Hurtbox>(id));
        let Some(hit) = world.physics.car_hit_capsule(hurtbox.centre(transform.position), hurtbox.half_height, hurtbox.radius) else { continue };
        let speed = hit.velocity[0].hypot(hit.velocity[2]);
        if speed > ROADKILL_MIN_SPEED && !world.entities.get::<Vehicle>(hit.car).is_some_and(|vehicle| is_drone(vehicle.kind)) {
            run_down.push((id, roadkill_damage(speed), hit.car));
        }
    }
    for (id, amount, car) in run_down {
        let driver = world.entities.get::<Seats>(car).and_then(|seats| seats.rider(0)).filter(|&driver| world.entities.has::<Player>(driver));
        super::life::damage_entity(world, id, super::life::Harm::new(amount, driver, WEAPON_ROADKILL));
    }
}

/// What being run down at `speed` m/s takes off a soldier or a creature: the share of a soldier's
/// health rising with the square of the speed over `ROADKILL_MIN_SPEED`, all of it at `ROADKILL_LETHAL_SPEED`.
fn roadkill_damage(speed: f32) -> u8 {
    let share = ((speed - ROADKILL_MIN_SPEED) / (ROADKILL_LETHAL_SPEED - ROADKILL_MIN_SPEED)).clamp(0.0, 1.0);
    (share * share * f32::from(PLAYER_MAX_HP)).round() as u8
}

/// How a car at `car` going at `velocity` throws someone at `at` it hits: their knock (`[x, z]`, m/s),
/// how fast up, and the ticks they are knocked down. The direction leans on the car's heading with a
/// little outward push; hit by a car that is going at all, they are knocked down, as a blast would (SOLDIER.md#knockdown).
fn car_throw(car: [f32; 3], velocity: [f32; 3], at: [f32; 3]) -> ([f32; 2], f32, u8) {
    let speed = velocity[0].hypot(velocity[2]);
    let unit = |v: [f32; 2]| {
        let length = v[0].hypot(v[1]);
        if length < 1e-4 { [0.0, 0.0] } else { [v[0] / length, v[1] / length] }
    };
    let (outward, ahead) = (unit([at[0] - car[0], at[2] - car[2]]), unit([velocity[0], velocity[2]]));
    let direction = if speed > 1.0 { unit([ahead[0] * 0.75 + outward[0] * 0.25, ahead[1] * 0.75 + outward[1] * 0.25]) } else { outward };
    let power = (speed * KNOCK_SPEED_FACTOR).clamp(KNOCK_MIN_PUSH, KNOCK_MAX_SPEED);
    let vy = (KNOCK_HOP + KNOCK_HOP_PER_SPEED * speed).min(KNOCK_HOP_MAX);
    let down = if speed >= CAR_KNOCKDOWN_SPEED { shared::movement::knockdown_ticks(power.max(KNOCKDOWN_POWER)) } else { 0 };
    ([direction[0] * power, direction[1] * power], vy, down)
}

/// Throws every standing player a car overlaps. The direction leans on the car's heading with a
/// little outward push, so a car drives a player ahead of it and off to the side.
fn knock_players(world: &mut World) {
    let mut run_down = Vec::new();
    for id in world.entities.ids::<With<Player>>() {
        let alive = world.entities.alive(id);
        let mut player = world.entities.of_mut::<Player>(id);
        player.hit_cooldown = player.hit_cooldown.saturating_sub(1);
        if !player.embodied() || !alive || player.character.ride != 0 || player.hit_cooldown > 0 {
            continue;
        }
        let Some(hit) = world.physics.car_hit(player.character.position) else { continue };
        // A drone is too light to throw anyone; it goes off instead (see `Drones`). A boat drifting
        // alongside only nudges a swimmer away, as the water would.
        let slow_hull = world.entities.get::<Vehicle>(hit.car).is_some_and(|vehicle| vehicle_def(vehicle.kind).spec.lift.afloat()) && vec3::length(hit.velocity) < HULL_KNOCK_SPEED;
        if world.entities.get::<Vehicle>(hit.car).is_some_and(|vehicle| is_drone(vehicle.kind)) || slow_hull {
            continue;
        }
        let mut player = world.entities.of_mut::<Player>(id);
        let speed = hit.velocity[0].hypot(hit.velocity[2]);
        let (knock, vy, down) = car_throw(hit.position, hit.velocity, player.character.position);
        let character = &mut player.character;
        character.knock = knock;
        character.vy = vy;
        character.grounded = false;
        if down > 0 {
            world.physics.knock_down(character, down);
            player.interrupt();
        }
        player.hit_cooldown = HIT_COOLDOWN;
        tracing::debug!(player = ?player.character.position, car = hit.car, speed, "player knocked");
        if speed > ROADKILL_MIN_SPEED {
            let amount = roadkill_damage(speed);
            run_down.push((id, amount, hit.car, hit.position));
        }
    }
    // Whoever is driving is to blame.
    for (id, amount, car, at) in run_down {
        // A police car or an ambulance on its way knocks people over, and takes no health for it.
        if super::emergency::spares(world, car, id) {
            continue;
        }
        let driver = world.entities.get::<Seats>(car).and_then(|seats| seats.rider(0));
        super::life::damage_entity(world, id, super::life::Harm::new(amount, driver, WEAPON_ROADKILL).from(at));
    }
}

/// Shot in their seat, a rider falls out of the vehicle beside it, dead.
fn fall_out(world: &mut World, died: &Died) {
    if world.entities.get::<Player>(died.victim).and_then(|player| player.seat).is_some_and(|seat| !seat.remote) {
        alight(world, died.victim);
    }
}

impl Mechanic for Vehicles {
    fn hooks(&self, hooks: &mut crate::events::Hooks) {
        hooks.died.push(fall_out);
    }

    fn on_start(&mut self, world: &mut World) {
        let mut placed = 0;
        for spot in world.map.placed_vehicles.clone() {
            let (x, z) = (spot.at[0] as f32 / 100.0, spot.at[1] as f32 / 100.0);
            // A boat needs open water: none on land, nor on a frozen lake.
            let Some(position) = start_position(world, spot.kind, x, z) else {
                tracing::info!(kind = spot.kind, x, z, "placed boat is not on open water; skipped");
                continue;
            };
            if world.entities.count::<Vehicle>() + 1 > MAX_VEHICLES {
                tracing::warn!(kind = spot.kind, x, z, max = MAX_VEHICLES, "too many placed vehicles; skipped");
            } else if world.physics.car_fits(spot.kind, position, spot.yaw) {
                add_vehicle(world, spot.kind, position, spot.yaw);
                placed += 1;
            } else {
                tracing::warn!(kind = spot.kind, x, z, "placed vehicle does not fit; skipped");
            }
        }
        tracing::info!(vehicles = placed, "vehicles placed from the editor");
    }

    fn on_leave(&mut self, world: &mut World, id: u32) {
        vacate(world, id);
    }

    fn on_tick(&mut self, world: &mut World, dt: f32) {
        super::armor::burn(world);
        // Getting in and out by the doors, and the doors themselves. Whoever is at it does nothing else.
        doors::step(world);
        doors::swing(world, dt);
        for id in world.entities.ids::<With<Stepping>>() {
            if let Some(mut player) = world.entities.get_mut::<Player>(id) {
                player.input.buttons = 0;
            }
        }
        // Boarding and leaving.
        let pressed = world.entities.ids_where::<Player>(|id, player| world.entities.alive(id) && player.input.buttons() & BUTTON_USE != 0);
        for id in pressed {
            let seated = world.entities.of::<Player>(id).seat.is_some();
            if seated {
                leave(world, id);
            } else {
                board(world, id);
            }
            // A press that got someone in or out is spent: it does not also work the gate they stand at (`Gates`).
            if world.entities.get::<Player>(id).is_some_and(|player| player.seat.is_some() != seated) {
                world.entities.of_mut::<Player>(id).input.buttons &= !BUTTON_USE;
            }
        }
        // A driver hitches or unhitches the mortar behind the car.
        let hitching = world.entities.ids_where::<Player>(|id, player| world.entities.alive(id) && player.input.buttons() & BUTTON_HITCH != 0);
        for id in hitching {
            hitch(world, id);
        }
        // Reload moves to the other seat, unless it is a passenger's to reload their own gun with.
        let switching = world.entities.ids_where::<Player>(|id, player| {
            world.entities.alive(id) && player.seat.is_some() && player.input.buttons() & (BUTTON_RELOAD | BUTTON_USE) == BUTTON_RELOAD && !super::combat::reloads_in_seat(world, id)
        });
        for id in switching {
            switch_seat(world, id);
        }

        // The driver's input becomes the car's controls; an empty car holds its handbrake, as does one whose
        // driver is away flying a missile they sent up from it (a Titan's pilot).
        // The emergency services' own vehicles, whose sirens their calls switch.
        let fleet: Vec<u32> = world.fleet.units.iter().filter_map(|unit| unit.vid).collect();
        for vid in world.entities.ids::<With<Vehicle>>() {
            let hp = world.entities.of::<Health>(vid).hp;
            // A driver still climbing in or out has nothing in hand yet.
            let driver = world.entities.of::<Seats>(vid).rider(0).filter(|&driver| !world.entities.has::<Stepping>(driver)).and_then(|driver| world.entities.get::<Player>(driver)).filter(|driver| driver.seat.is_none_or(|seat| seat.vehicle == vid)).map(|driver| driver.input);
            let occupied = world.entities.of::<Seats>(vid).rider(0).is_some();
            let autopilot = world.entities.get::<Autopilot>(vid).map(|autopilot| autopilot.0);
            // Fuel is a player's to run out of: a bot, a bus driver or the traffic drives on with none.
            let at_wheel = world.entities.of::<Seats>(vid).rider(0);
            let human = at_wheel.is_some_and(|id| super::human(world, id));
            let spared = autopilot.is_some() || (at_wheel.is_some() && !human);
            let crewed = world.entities.of::<Seats>(vid).riders().next().is_some();
            // Someone aboard a helicopter with nobody at its controls: it holds a hover for them.
            let kind = world.entities.of::<Vehicle>(vid).kind;
            let hovering = driver.is_none() && autopilot.is_none() && crewed && vehicle_def(kind).spec.rotor.is_some();
            let player_aboard = world.entities.of::<Seats>(vid).riders().any(|id| super::human(world, id));
            let boosting = world.physics.car_thrust(vid).is_some_and(|(_, flags)| flags & shared::protocol::THRUST_BOOST != 0);
            let at_station = world.physics.car_pose(vid).is_some_and(|pose| super::fuel::at_station(&world.map.fuel_stations, pose.position));
            let mut vehicle = world.entities.of_mut::<Vehicle>(vid);
            // The driver switches the lamps; they go out when the seat is left or the vehicle is wrecked.
            let pressed = driver.is_some_and(|input| input.buttons() & BUTTON_LAMP != 0);
            vehicle.lamp = occupied && hp > 0 && (vehicle.lamp ^ (pressed && !vehicle.lamp_held));
            vehicle.lamp_held = pressed;
            // A player at the wheel of a vehicle with a siren switches it; it stays on while a player is
            // aboard, whoever is at the wheel, and goes off once none is, unless it is the emergency
            // services' own, whose calls switch it (`Fleet`).
            if shared::vehicles::has_siren(vehicle.kind) {
                let pressed = human && driver.is_some_and(|input| input.buttons() & BUTTON_SIREN != 0);
                if pressed && !vehicle.siren_held {
                    vehicle.siren = !vehicle.siren;
                }
                vehicle.siren_held = pressed;
                if (!player_aboard || hp == 0) && !fleet.contains(&vid) {
                    vehicle.siren = false;
                }
            }
            let towed = world.physics.towed_by(vid).is_some();
            vehicle.controls = if vehicle_def(vehicle.kind).body.towed {
                // Nothing drives a mortar: it rolls when towed, and holds its brake when it is not.
                CarControls { handbrake: !towed, ..Default::default() }
            } else {
                match driver {
                    // A vehicle whose health is gone answers to nobody: it rolls on until it goes up.
                    _ if hp == 0 => CarControls::default(),
                    Some(input) => CarControls::driven(vehicle.kind, &input),
                    // A helicopter whose pilot has moved to another seat, or is gone with others still
                    // aboard, flies itself into a hover; left empty, its engine stops.
                    None if hovering => CarControls { powered: true, hover: true, ..Default::default() },
                    // Nobody at the wheel: what drives it by itself, or its handbrake.
                    None => autopilot.unwrap_or(CarControls { handbrake: true, ..Default::default() }),
                }
            };
            // A player at the wheel burns its fuel, and so does one aboard a helicopter flying itself.
            let burning = ((human || hovering && player_aboard) && hp > 0).then_some(super::fuel::Burn { controls: vehicle.controls, boosting });
            let dry = super::fuel::step(&mut vehicle, burning, at_station, crewed, dt) && !spared;
            let condition = CarCondition::of(vehicle.kind, hp, vehicle.damage);
            world.physics.set_car_condition(vid, if dry { condition.dry() } else { condition });
            world.physics.drive_car(vid, vehicle.controls, dt);
        }
        let before: BTreeMap<u32, CarPose> = world.entities.ids::<With<Vehicle>>().into_iter().filter_map(|vid| Some((vid, world.physics.car_pose(vid)?))).collect();
        // The waves on open water run on the server's tick, which the client's prediction knows too.
        world.physics.set_tick(world.tick);
        world.physics.step_cars(dt);
        // Riders keep their place on the roof as it moves.
        for id in world.entities.ids::<With<Player>>() {
            let mut player = world.entities.of_mut::<Player>(id);
            if player.seat.is_some() || player.character.ride == 0 {
                continue;
            }
            let ride = player.character.ride;
            if let (Some(old), Some(new)) = (before.get(&ride), world.physics.car_pose(ride)) {
                player.character.position = old.carry(&new, player.character.position);
            }
        }
        knock_players(world);
        run_down_creatures(world);
        run_down_trees(world, &before);
        plow_trees(world, &before);
        crash(world, &before);

        doomed(world);

        // Riders travel with their car; stuck or fallen cars are put right. A bought one is not put
        // back as new: it goes once burnt out or fallen out of the world.
        let mut gone = Vec::new();
        for vid in world.entities.ids::<With<Vehicle>>() {
            let Some(pose) = world.physics.car_pose(vid) else { continue };
            // A wreck burns where it lies, then the room puts a fresh one back.
            let wrecked = world.entities.dead(vid);
            let burnt = wrecked
                && !world.entities.has::<Doomed>(vid)
                && world.entities.get_mut::<Wreck>(vid).is_none_or(|mut wreck| {
                    wreck.left = wreck.left.saturating_sub(1);
                    wreck.left == 0
                });
            let bought = world.entities.has::<super::dealers::Bought>(vid);
            let mut vehicle = world.entities.of_mut::<Vehicle>(vid);
            // Put back as new: its weapons are restocked once it is let go of.
            let mut fresh = false;
            let [x, y, z] = pose.position;
            let slow = pose.forward_speed.abs() < 1.5;
            vehicle.stuck_ticks = if pose.up_y < 0.2 && slow { vehicle.stuck_ticks + 1 } else { 0 };
            if bought && ((wrecked && burnt) || (!wrecked && y < KILL_Y)) {
                gone.push(vid);
                continue;
            }
            if wrecked {
                // A wreck lets go of whatever it tows, and whatever tows it.
                world.physics.detach(vid);
                if burnt {
                    vehicle.renew();
                    fresh = true;
                    world.physics.reset_car(vid, vehicle.home.0, vehicle.home.1);
                }
            } else if y < KILL_Y {
                // Fallen out of the world: a fresh one at home.
                vehicle.renew();
                fresh = true;
                world.physics.reset_car(vid, vehicle.home.0, vehicle.home.1);
            } else if vehicle.stuck_ticks >= UNFLIP_TICKS {
                // A walker or a hen is put back on its feet: its hull is as high as its legs, and its leg
                // boxes would be buried if it were set down a car's height above where it lies.
                let rise = if vehicle_def(vehicle.kind).body.legs > 0.0 {
                    world.map.ground.height_at(x, z) + drop_height(vehicle.kind) - y
                } else {
                    1.2
                };
                world.physics.reset_car(vid, [x, y + rise, z], pose.yaw());
                vehicle.stuck_ticks = 0;
            }
            // A drone's pilot stays where they stood.
            if !is_drone(vehicle.kind) {
                let riders: Vec<u32> = world.entities.of::<Seats>(vid).riders().collect();
                for rider in riders {
                    if let Some(mut player) = world.entities.get_mut::<Player>(rider) {
                        player.character.position = [x, y, z];
                        player.character.yaw = pose.yaw();
                        player.character.grounded = true;
                    }
                }
            }
            if fresh {
                restore(world, vid, burnt);
            }
        }
        for vid in gone {
            remove_vehicle(world, vid);
        }
        engines(world);
    }
}

/// Takes home, whole and with a full tank, every vehicle that has stood out of fuel with nobody aboard
/// for `FUEL_STRANDED_SECONDS` and has no player's `eyes` (`[x, z]`, metres) within `HEAL_CLEAR` of
/// it: nobody sees it go. A car of the traffic or a bus that a player drove off is not taken home:
/// the traffic and the buses clear away their own. One bought at a dealer has no home to go to, and
/// is taken away.
pub(crate) fn reclaim_stranded(world: &mut World, eyes: &[[f32; 2]]) {
    for vid in world.entities.ids::<With<Vehicle>>() {
        let stranded = world.entities.of::<Vehicle>(vid).dry_ticks >= FUEL_STRANDED_SECONDS * TICK_RATE;
        if !stranded || world.entities.dead(vid) || world.entities.has::<super::traffic::Abandoned>(vid) || world.entities.has::<super::buses::Strayed>(vid) {
            continue;
        }
        let Some(pose) = world.physics.car_pose(vid) else { continue };
        let [x, _, z] = pose.position;
        if eyes.iter().any(|eye| (eye[0] - x).hypot(eye[1] - z) < HEAL_CLEAR) {
            continue;
        }
        if world.entities.has::<super::dealers::Bought>(vid) {
            remove_vehicle(world, vid);
            continue;
        }
        take_home(world, vid);
    }
}

/// Puts vehicle `vid`, which nobody is in, back where it started, whole and with a full tank.
pub fn take_home(world: &mut World, vid: u32) {
    world.physics.detach(vid);
    let home = {
        let mut vehicle = world.entities.of_mut::<Vehicle>(vid);
        vehicle.renew();
        vehicle.home
    };
    world.physics.reset_car(vid, home.0, home.1);
    restore(world, vid, false);
}

/// One tick of the vehicles whose health is gone: the bots aboard get out, as a player would, and
/// each that has burnt for `DOOM_TICKS` goes up with whoever is still in it; one on legs, once it has
/// come down (or `WRECK_TOPPLE_TICKS` after that at the latest).
fn doomed(world: &mut World) {
    for vid in world.entities.ids::<With<Doomed>>() {
        let bots: Vec<u32> = world
            .entities
            .of::<Seats>(vid)
            .riders()
            .filter(|&id| world.entities.has::<Bot>(id) && !world.entities.has::<Stepping>(id) && world.entities.alive(id))
            .collect();
        for bot in bots {
            leave(world, bot);
        }
        let ticks = {
            let mut doomed = world.entities.of_mut::<Doomed>(vid);
            doomed.ticks += 1;
            doomed.ticks
        };
        let topples = world.entities.get::<Vehicle>(vid).is_some_and(|vehicle| vehicle_def(vehicle.kind).body.fall == shared::vehicles::Fall::Topples);
        let lies = !topples || world.physics.car_pose(vid).is_none_or(|pose| pose.up_y <= WRECK_LIES_UP);
        if ticks >= DOOM_TICKS && (lies || ticks >= DOOM_TICKS + WRECK_TOPPLE_TICKS) {
            super::combat::wreck(world, vid);
        }
    }
}

/// A vehicle someone drives faster than this is heard, m/s.
const ENGINE_HEARD: f32 = 3.0;
/// How far its engine carries, metres: a tank's tracks and diesel, and anything else.
const ENGINE_TANK: f32 = 90.0;
const ENGINE: f32 = 40.0;

/// The engines of the vehicles people drive make noise, once a second each, for bots to hear and
/// go to look (`bots::hear`). The traffic's are not listened for.
fn engines(world: &mut World) {
    let mut heard = Vec::new();
    for vid in world.entities.ids::<With<Vehicle>>() {
        if !(world.tick + vid).is_multiple_of(TICK_RATE) {
            continue;
        }
        // An army's ambulance is nobody's to go after.
        if super::aid::is_ambulance(world, vid) {
            continue;
        }
        let Some(driver) = world.entities.get::<Seats>(vid).and_then(|seats| seats.rider(0)) else { continue };
        let Some(pose) = world.physics.car_pose(vid).filter(|pose| pose.forward_speed.abs() > ENGINE_HEARD) else { continue };
        let kind = world.entities.of::<Vehicle>(vid).kind;
        let reach = if vehicle_def(kind).crew.shut() { ENGINE_TANK } else { ENGINE };
        heard.push((pose.position, driver, reach));
    }
    for (at, driver, reach) in heard {
        super::bots::make_noise(world, at, Some(driver), reach);
    }
}

#[cfg(test)]
mod tests;
