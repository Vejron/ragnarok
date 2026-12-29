//! What a transport plane drops (GAME-MODES.md#the-air-drop). On its run the pilot opens the ramp, its vehicles run out over it
//! with their crews in them, one after the other, and come down under canopies of their own (`sim`'s `canopy`), and the riflemen jump after them.
//! When, where to and with whom aboard is the staff's business (`battle::director::airdrop`).
//!
//! A vehicle under its canopies is neither driven nor fired from, and the ground it is set down on does not hurt it.

use super::*;
use super::vehicles::{add_vehicle, alight, drop_height, remove_vehicle, seat};
use crate::entities::Component;
use crate::game::{Seats, Vehicle};
use shared::consts::*;
use shared::protocol::WEAPON_WRECK;
use sim::{drop_drift, half_extents};

/// How long the ramp opens before the first of the load starts to run out, seconds.
pub const OPENS_FOR: f32 = CARGO_PLANE_RAMP_SECONDS + 0.5;
/// How hard a vehicle is pulled out of the hold, m/s², and how long after the one behind it the next is let go of, seconds.
const PULLED: f32 = 5.0;
const FOLLOWS: f32 = 0.6;
/// The end of the open ramp in the hull frame, metres back from its middle: past it a vehicle falls.
const LIP: f32 = CARGO_PLANE_HOLD[1] + CARGO_PLANE_RAMP_LENGTH;
/// The first rifleman jumps this long after the last vehicle is out, and the others this far apart, seconds. After the last the ramp stays
/// open a moment longer.
const JUMPS_AFTER: f32 = 0.7;
const JUMPS_APART: f32 = 0.55;
const SHUTS_AFTER: f32 = 1.0;
/// What is set down is not hurt by the ground for this long after it has touched it, seconds.
const SETTLES: f32 = 1.5;

/// A vehicle on its way down.
#[derive(Clone, Copy, Debug)]
struct Piece {
    vid: u32,
    /// Where it stands in the hold, its middle in the aeroplane's hull frame, and where it is to come down, metres.
    at: [f32; 3],
    to: [f32; 2],
}

/// The load of a transport plane that has begun to let go of it: a component on the aeroplane.
#[derive(Component, Clone, Debug)]
pub struct Load {
    /// The vehicles still aboard, the first out first, and those who are still to jump.
    pieces: Vec<Piece>,
    jumpers: Vec<u32>,
    /// How many vehicles have left.
    out: usize,
    /// Seconds until the first of it runs out, below 0 since then; and since the last of the vehicles, or whoever jumped last, was out.
    left: f32,
    since: f32,
    /// How far the ramp is open, 0 to 1.
    pub ramp: f32,
}

/// The canopies a vehicle hangs from: how far they have filled, 0 to 1, and the seconds since it stands on the ground.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Canopy {
    pub fill: f32,
    down: f32,
}

impl Canopy {
    /// Whether it still hangs from them.
    pub fn hangs(&self) -> bool {
        self.down == 0.0
    }
}

/// Where the vehicles of `kinds` stand in the hold, one before the other with their noses the way it flies, the first out hindmost.
fn stowed(kinds: &[u8]) -> Vec<[f32; 3]> {
    let mut back = CARGO_PLANE_HOLD[1];
    kinds.iter().map(|&kind| {
        let half = half_extents(kind)[2];
        let middle = back - half;
        back = middle - half - 0.2;
        [0.0, CARGO_PLANE_HOLD_FLOOR + drop_height(kind), middle]
    }).collect()
}

/// How long one that stands at `at` in the hold takes to run out of it, seconds, and how fast it is then, m/s.
fn runs_out(at: [f32; 3]) -> (f32, f32) {
    let took = (2.0 * (LIP - at[2]) / PULLED).sqrt();
    (took, PULLED * took)
}

/// How far on from where the first of them starts to run out each vehicle of `kinds` comes down, metres, and after how long, seconds, let go
/// of `height` metres over the ground by an aeroplane at `speed` m/s.
pub fn comes_down(kinds: &[u8], speed: f32, height: f32) -> Vec<(f32, f32)> {
    stowed(kinds).into_iter().enumerate().map(|(n, at)| {
        let (took, runs) = runs_out(at);
        let let_go = n as f32 * FOLLOWS + took;
        let (on, falls) = drop_drift(speed - runs, height + at[1]);
        (speed * let_go - LIP + on, let_go + falls)
    }).collect()
}

/// Has transport plane `plane` open its ramp and let go of a fresh vehicle of each of `kinds`, the first of which starts to run out in `left`
/// seconds and each of which comes down at its point of `to`, and then of `jumpers`, who sit in it. The vehicles, whose crews are still to be put in them.
pub fn let_go(world: &mut World, plane: u32, kinds: &[u8], to: &[[f32; 2]], jumpers: Vec<u32>, left: f32) -> Vec<u32> {
    let Some(pose) = world.physics.car_pose(plane) else { return Vec::new() };
    let pieces: Vec<Piece> = kinds.iter().zip(stowed(kinds)).zip(to).map(|((&kind, at), &to)| {
        let vid = add_vehicle(world, kind, pose.world_point(at), pose.yaw());
        world.physics.carry_car(vid, plane, at);
        // It is not put back as new once it is lost.
        world.entities.insert(vid, super::dealers::Bought);
        Piece { vid, at, to }
    }).collect();
    let vehicles = pieces.iter().map(|piece| piece.vid).collect();
    world.entities.insert(plane, Load { pieces, jumpers, out: 0, left, since: 0.0, ramp: 0.0 });
    vehicles
}

/// Whether transport plane `plane` is letting go of its load.
pub fn letting_go(world: &World, plane: u32) -> bool {
    world.entities.has::<Load>(plane)
}

/// Whether vehicle `vid` is still in the air: in the hold it is dropped from, or under its canopies.
pub fn in_the_air(world: &World, vid: u32) -> bool {
    world.physics.car_carried(vid) || world.entities.get::<Canopy>(vid).is_some_and(Canopy::hangs)
}

/// Vehicle `vid` goes down with the aeroplane it is in, and its crew with it.
fn lose(world: &mut World, vid: u32) {
    let crew: Vec<u32> = world.entities.get::<Seats>(vid).map(|seats| seats.riders().collect()).unwrap_or_default();
    remove_vehicle(world, vid);
    for id in crew {
        damage_entity(world, id, Harm::new(PLAYER_MAX_HP, None, WEAPON_WRECK).unsparing());
    }
}

/// One tick of the load of `plane`. Whether there is more to come.
fn goes_on(world: &mut World, plane: u32, load: &mut Load, dt: f32) -> bool {
    if world.entities.dead(plane) || world.physics.car_pose(plane).is_none() {
        for piece in load.pieces.drain(..) {
            lose(world, piece.vid);
        }
        return false;
    }
    load.left -= dt;
    load.since += dt;
    let shuts = load.pieces.is_empty() && load.jumpers.is_empty() && load.since > SHUTS_AFTER;
    load.ramp = (load.ramp + if shuts { -dt } else { dt } / CARGO_PLANE_RAMP_SECONDS).clamp(0.0, 1.0);
    let mut n = 0;
    while let Some(&Piece { vid, at, to }) = load.pieces.get(n) {
        let ran = (-load.left - (load.out + n) as f32 * FOLLOWS).max(0.0);
        let back = at[2] + PULLED * ran * ran / 2.0;
        world.physics.carry_car(vid, plane, [at[0], at[1], back]);
        if back < LIP {
            n += 1;
            continue;
        }
        world.physics.drop_car(vid, PULLED * ran, to);
        world.entities.insert(vid, Canopy::default());
        tracing::debug!(plane, vid, "vehicle dropped");
        load.pieces.remove(n);
        load.out += 1;
        load.since = 0.0;
    }
    if load.pieces.is_empty() && !load.jumpers.is_empty() && load.since > if load.out > 0 { JUMPS_AFTER } else { JUMPS_APART } {
        let id = load.jumpers.remove(0);
        (load.since, load.out) = (0.0, 0);
        // Whoever has left it or fallen by now does not.
        if world.entities.alive(id) && world.entities.get::<crate::game::Player>(id).and_then(|player| player.seat).is_some_and(|seat| seat.vehicle == plane) {
            alight(world, id);
        }
    }
    !(shuts && load.ramp == 0.0)
}

/// The ramps of the transport planes, their loads and the canopies those come down under.
pub struct Airdrop;

impl Mechanic for Airdrop {
    fn on_tick(&mut self, world: &mut World, dt: f32) {
        for plane in world.entities.ids::<crate::entities::With<Load>>() {
            let Some(mut load) = world.entities.get::<Load>(plane).cloned() else { continue };
            if goes_on(world, plane, &mut load, dt) { world.entities.insert(plane, load) } else { world.entities.remove::<Load>(plane) }
        }
        for vid in world.entities.ids::<crate::entities::With<Canopy>>() {
            let fill = world.physics.car_canopy(vid).filter(|_| !world.entities.dead(vid));
            let Some(mut canopy) = world.entities.get_mut::<Canopy>(vid) else { continue };
            match fill {
                Some(fill) => canopy.fill = fill,
                None => canopy.down += dt,
            }
            let settled = canopy.down > SETTLES;
            if settled {
                world.entities.remove::<Canopy>(vid);
            }
        }
    }
}

/// Seats bot `id` in seat `index` of `vid`, as one of its crew.
pub fn man(world: &mut World, id: u32, vid: u32, index: usize) -> bool {
    let sits = seat(world, id, vid, index);
    if let Some(mut bot) = world.entities.get_mut::<crate::game::Bot>(id).filter(|_| sits) {
        bot.crew = Some(crate::game::Crew { vehicle: vid, seat: index });
    }
    sits
}

/// Whether nobody but a bot takes seat `index` of `vid`: the pilot's of the transport plane of an army, who is on a course of their own.
pub(super) fn kept(world: &World, vid: u32, index: usize) -> bool {
    index == DRIVER && world.entities.has::<crate::battle::Enlisted>(vid) && world.entities.get::<Vehicle>(vid).is_some_and(|vehicle| vehicle.kind == KIND_CARGO_PLANE)
}
