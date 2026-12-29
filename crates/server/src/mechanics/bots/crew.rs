//! Crews: two bots in one vehicle with a gun, most often a tank. The driver (seat 0) drives it round its route, which is a
//! stretch of the nearest road unless it was given one. The gunner (seat 1) looks out all round
//! from the turret, and when it sees someone it lays the gun on them, allowing for the shell's fall
//! and their speed, and fires. What the gunner is doing decides where the driver goes: it halts
//! while the gunner fights, drives to where the gunner last saw or heard someone, and goes back to
//! its route once the gunner gives up. A driver that has stopped getting nearer to where it is
//! going backs out and tries again, and after a few tries it gives that waypoint up.
//!
//! Both write their input as a player in that seat would, so `Vehicles` and `Gunnery` drive the
//! real tank. A crewman on foot (respawned, or put out) walks back to its tank and gets in.
//!
//! One of them left alone does the work of both. A gunner takes the wheel once it has nobody to fight, and a driver who can reach
//! the gun from where it sits stops when it sees someone, fires (`stand_in`), and after a while drives on. A tank that
//! neither moves nor fires any more is no use to them, and they get out.

use shared::vec3;
use super::*;
use crate::battle::favour;
use crate::entities::NetId;
use crate::game::{Crew, Mounts, Player, Seats, Vehicle};
use crate::mechanics::combat::{armoured, position_of};
use crate::mechanics::gunnery::{lay, pivot};
use crate::mechanics::{alight, armor, disabled, human, steering};
use shared::armor::Part;
use shared::mounts::{Aim as Turning, Fire, MountDef, Need, Show};
use shared::vec3::along;
use crate::mechanics::vehicles::seat;
use sim::CarPose;
use shared::protocol::{DAMAGE_TURRET, TURRET_GONE};
use shared::quant::wrap_angle;
use shared::world::WorldFile;
use std::collections::HashMap;

/// The seat that drives, and the one that works a tank's gun (see [`gunner_seat`] for any vehicle's).
pub const DRIVER: usize = 0;
pub const GUNNER: usize = 1;
/// How far the gunner sees, metres. It sees all round, and people in vehicles too.
const TANK_SIGHT: f32 = 120.0;
/// The same in a battle (GAME-MODES.md#the-battle), where the ground is open and everyone is looking.
const BATTLE_SIGHT: f32 = 250.0;
/// Someone on foot is seen from this far in a battle, metres, and from this share of it crouched, lying down and
/// standing still.
const BATTLE_SIGHT_ON_FOOT: f32 = 120.0;
const CROUCHED: f32 = 0.7;
const LYING: f32 = 0.45;
const STILL: f32 = 0.8;
/// From a helicopter over them they are seen this many times further off.
const FROM_ABOVE: f32 = 2.0;
/// A cannon opens fire on a helicopter no further off than this in a battle, metres: one circles low over the same ground for minutes,
/// and would not last with every cannon at the front on it.
const HELICOPTERS_FROM: f32 = 100.0;
/// Someone it is firing at already it loses this many times further off than that.
const KNOWN: f32 = 1.5;
/// In a battle a gunner takes a vehicle before anyone on foot further off than this, metres, and stays with
/// the target it has unless another is nearer than this share of the way.
const ON_FOOT_CLOSE: f32 = 30.0;
const STAYS_WITH: f32 = 0.7;
/// A person's vehicle it has taken in it knows again while it is this much aware of it.
const KEEPS_NOTICE: f32 = 0.5;
/// No more gunners than this fire at one person on foot.
const GUNS_ON_ONE: usize = 2;
/// It takes this much longer to lay the gun on someone on foot, seconds, and the first rounds go this wide of them, metres,
/// one burst or shell after the other.
const FINDS_ON_FOOT: f32 = 0.6;
const WIDE: [f32; 4] = [2.0, 0.6, 0.2, 0.0];
/// A tank's shell for someone on foot is laid on the ground by their feet, this far under the chest, metres. Anything
/// for them is only this share as far off up and down as from side to side: a flat shot a little high lands far behind them.
const TO_THE_FEET: f32 = 1.1;
const UP_AND_DOWN: f32 = 0.3;
/// Every burst or shell at the same person takes this much off how far the next is laid from them, as a share of what is left.
const CLOSES_IN: f32 = 0.45;
/// It gets no nearer to a person's vehicle than after this many of those.
const MOST_CLOSED_IN: u32 = 2;
/// A gun that takes longer than this to load, ticks, is slow: a tank's.
const SLOW_GUN: u32 = TICK_RATE / 2;
/// The share of how far its rounds fly that a gunner opens fire within.
const WITHIN_REACH: f32 = 0.8;
/// A machine gun's heat, of 255, at which its gunner lets it cool, and to which.
const HOT: f32 = 215.0;
const COOLED: f32 = 90.0;
/// How far over the gun's pivot the gunner looks from, metres: just above the turret.
const EYE_OVER: f32 = 0.6;
/// How far out along the barrel it checks the way is clear from, metres.
const BARREL: f32 = 2.0;
/// How long it takes to fire on someone just seen, seconds, at skill 0 and at skill 1.
const TANK_REACT_POOR: f32 = 1.2;
const TANK_REACT_GOOD: f32 = 0.4;
/// How far off its laying is, radians, at skill 0 and at skill 1, once settled. A shell bursts
/// `EXPLOSION_RADIUS` wide, so this is looser than a rifle's.
const TANK_AIM_POOR: f32 = 0.04;
const TANK_AIM_GOOD: f32 = 0.004;
/// It fires once the gun lies within this of where it wants it, radians.
const LAID_WITHIN: f32 = 0.02;
/// It does not fire on anyone nearer than this, metres: the burst would reach its own tank.
const MIN_RANGE: f32 = 12.0;
/// Fastest it believes anything moves, m/s: cars are quick.
const TANK_TOP_SPEED: f32 = 40.0;
/// How long it keeps after someone it has lost before looking round, seconds.
const CHASE: f32 = 20.0;
/// How fast it sweeps the turret round while it looks, radians a second.
const SWEEP_RATE: f32 = 0.6;
/// The driver stops this near where the gunner last saw someone, metres.
const CHASE_STOP: f32 = 15.0;
/// Close enough to a waypoint to head for the next one, metres.
pub(super) const WAYPOINT_REACHED: f32 = 5.0;
/// Steering per radian off the heading it wants, and the error past which it turns on the spot.
const STEER_GAIN: f32 = 2.0;
const PIVOT: f32 = 0.7;
/// Coming up to a waypoint where the route turns by more than `SHARP` radians, it slows over the
/// last `SLOW_OVER` metres, so it does not run wide: to `CORNER_SPEED` m/s for a right angle, less
/// for a sharper turn, and to `HAIRPIN_SPEED` to turn right round on the spot.
const SHARP: f32 = 0.4;
const SLOW_OVER: f32 = 25.0;
const CORNER_SPEED: f32 = 3.0;
const HAIRPIN_SPEED: f32 = 0.5;
/// A goal it has not got `DRIVE_PROGRESS` metres nearer to in `DRIVE_STALL` seconds is a stuck
/// tank: it gets itself out (`march::get_out`), and gives the waypoint up when that has not helped. Turning round
/// on the spot takes about three seconds, so this is longer than on foot; and a tank shoving a car
/// along at a crawl is stuck too.
const DRIVE_PROGRESS: f32 = 3.0;
const DRIVE_STALL: f32 = 5.0;
const TRIES: u32 = 3;
/// Slower than this it stands still, m/s. Up to `NOSE` metres before whatever is in its way it goes no slower than `CREEPS`.
const STANDS: f32 = 0.3;
const CREEPS: f32 = 1.5;
const NOSE: f32 = 0.5;
/// How many waypoints past the next it feels along for what stands on its way.
const FEELS_ALONG: usize = 4;
/// A crewman on foot within this of its tank goes back to it, metres.
const BOARD_RANGE: f32 = 60.0;
/// It gets in from this far out from the vehicle's side, metres.
const BESIDE_IT: f32 = 0.6;
/// A driver alone in it fights from where it has stopped for so many ticks, and then drives on for so many whoever is in sight.
const STANDS_FOR: u32 = 20 * TICK_RATE;
const DRIVES_ON: u32 = 10 * TICK_RATE;
/// A route made along a road runs this far each way from the nearest point of it, metres, with
/// waypoints at least `ROAD_SPACING` apart.
const ROAD_REACH: f32 = 300.0;
const ROAD_SPACING: f32 = 8.0;

/// How a gunner fires in a battle: so many rounds in a burst, and then a pause, seconds.
struct Rhythm {
    rounds: [u32; 2],
    pause: [f32; 2],
}

/// What a gunner in a battle has in its sights, for how it fires on them.
#[derive(Clone, Copy, PartialEq)]
enum Mark {
    OnFoot,
    /// A vehicle with a person in it (`battle::favour`).
    Persons,
    /// One with bots alone.
    Bots,
}

/// The rhythm of a gun, a `slow` one or not, at `mark`. A tank could fire faster, but nobody on
/// foot would live through it. A door gunner `aloft` keeps up long bursts at whoever is on foot, most of which go by them.
fn rhythm(slow: bool, aloft: bool, mark: Mark) -> Rhythm {
    match (slow, mark) {
        (false, Mark::OnFoot) if aloft => Rhythm { rounds: [10, 16], pause: [1.5, 2.5] },
        (true, Mark::OnFoot) => Rhythm { rounds: [1, 1], pause: [6.0, 8.0] },
        (true, Mark::Persons) => Rhythm { rounds: [1, 1], pause: [5.0, 7.0] },
        (true, Mark::Bots) => Rhythm { rounds: [1, 1], pause: [3.0, 4.0] },
        (false, Mark::OnFoot | Mark::Persons) => Rhythm { rounds: [4, 6], pause: [2.5, 3.5] },
        (false, Mark::Bots) => Rhythm { rounds: [6, 10], pause: [1.2, 2.2] },
    }
}

/// The gun a crew works: the mount shown as its vehicle's turret, and how its rounds fly.
struct Gun {
    def: &'static MountDef,
    /// m/s, and what they fall at, m/s².
    speed: f32,
    gravity: f32,
    /// How far they fly, metres.
    reach: f32,
    /// The nearest it fires at anyone, metres.
    nearest: f32,
    /// How far down and up the barrel goes, radians.
    pitch: (f32, f32),
    /// The middle of its arc, radians from the nose (+ left), and how far it swings to either side of that: a door gun does not go all the way round.
    arc: Option<(f32, f32)>,
}

/// Where a gunner looks from and what for.
struct Lookout<'a> {
    eye: [f32; 3],
    pose: &'a CarPose,
    /// How far, metres.
    sight: f32,
    /// Whether the gun is a tank's, and its arc, as a [`Gun`]'s.
    slow: bool,
    arc: Option<(f32, f32)>,
    /// Whether it is in the air, over whoever is on the ground.
    aloft: bool,
    /// How far off it fires at a helicopter, metres.
    helicopters: f32,
}

impl Lookout<'_> {
    /// Whether the gun can be brought round to `mark`.
    fn reaches(&self, mark: [f32; 3]) -> bool {
        self.arc.is_none_or(|(middle, swings)| {
            let local = self.pose.local_dir(vec3::sub(mark, self.eye));
            wrap_angle((-local[0]).atan2(-local[2]) - middle).abs() < swings
        })
    }
}

fn gun_def(kind: u8) -> Option<&'static MountDef> {
    vehicle_def(kind).mounts.iter().find(|def| def.show == Show::Turret)
}

/// The seat that works the gun of a vehicle of `kind`, if it has one.
pub fn gunner_seat(kind: u8) -> Option<usize> {
    gun_def(kind).map(|def| def.seat)
}

/// Who works the gun of vehicle `vid` of `kind`: whoever sits at it, or whoever is alone at the wheel and works it from there.
pub fn gunner_of(world: &World, vid: u32, kind: u8) -> Option<u32> {
    let (def, seats) = (gun_def(kind)?, world.entities.get::<Seats>(vid)?);
    let stands_in = || def.stand_in.and_then(|seat| seats.rider(seat)).filter(|&driver| world.entities.get::<Bot>(driver).is_none_or(|bot| bot.at_gun));
    seats.rider(def.seat).or_else(stands_in)
}

/// Whether vehicle `vid` of `kind` has a gun and that is shot to pieces.
pub fn disarmed(world: &World, vid: u32, kind: u8) -> bool {
    let gone = |need: &Need| match need {
        Need::Turret => world.entities.get::<Vehicle>(vid).is_some_and(|vehicle| vehicle.damage[DAMAGE_TURRET] == TURRET_GONE),
        Need::Breech => armor::part_gone(world, vid, Part::Breech),
        _ => false,
    };
    gun_def(kind).is_some_and(|def| def.needs.iter().any(gone))
}

/// Whether the gun of a vehicle of `kind` is a mortar, whose crew fights from far behind the others.
pub fn lobs(kind: u8) -> bool {
    gun_def(kind).is_some_and(|def| matches!(def.aim, Turning::Lob { .. }))
}

impl Gun {
    fn of(kind: u8) -> Option<Self> {
        let def = gun_def(kind)?;
        let (speed, gravity, reach, nearest) = match def.fire {
            Fire::Shell { speed, .. } => (speed, GRAVITY, f32::MAX, MIN_RANGE),
            Fire::Bullet { range, .. } => (BULLET_SPEED, GRAVITY * BULLET_GRAVITY_SCALE, range, 0.0),
            _ => return None,
        };
        let pitch = match def.aim {
            Turning::Turret { pitch, .. } | Turning::Mount { pitch, .. } | Turning::Bore { pitch, .. } | Turning::Pintle { pitch, .. } => pitch,
            _ => return None,
        };
        let arc = match def.aim {
            Turning::Mount { centre, yaw_limit, .. } => yaw_limit.map(|limit| (centre, limit)),
            _ => None,
        };
        Some(Gun { def, speed, gravity, reach, nearest, pitch, arc })
    }

    /// The elevation, radians, that puts a round from `from` on `to`; out of reach, the 45° that goes furthest.
    fn elevation(&self, from: [f32; 3], to: [f32; 3]) -> f32 {
        lay(vec3::sub(to, from), self.speed, self.gravity).map_or(PI / 4.0, |dir| dir[1].clamp(-1.0, 1.0).asin())
    }
}

/// A route along the road nearest `at`: from `ROAD_REACH` metres one way along it to as far the
/// other, and back, as a loop. Roads that meet end to end, or share a point, are one network, and
/// at a junction it goes on along whichever road runs straightest on. Just `at` when the world has
/// no roads.
pub fn road_route(map: &WorldFile, at: [f32; 2]) -> Vec<[f32; 2]> {
    // The network: every point of every road, those within a metre of each other being one, and
    // the links between points that follow each other along a road.
    let mut index: HashMap<[i32; 2], usize> = HashMap::new();
    let mut points: Vec<[f32; 2]> = Vec::new();
    let mut links: Vec<Vec<usize>> = Vec::new();
    let mut node = |p: [i32; 2]| {
        let key = [p[0].div_euclid(100), p[1].div_euclid(100)];
        *index.entry(key).or_insert_with(|| {
            points.push([p[0] as f32 / 100.0, p[1] as f32 / 100.0]);
            links.push(Vec::new());
            points.len() - 1
        })
    };
    let mut pairs = Vec::new();
    for road in &map.roads {
        let nodes: Vec<usize> = road.points.iter().map(|&p| node(p)).collect();
        pairs.extend(nodes.windows(2).filter(|w| w[0] != w[1]).map(|w| (w[0], w[1])));
    }
    for (a, b) in pairs {
        if !links[a].contains(&b) {
            links[a].push(b);
            links[b].push(a);
        }
    }
    let far = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let Some(start) = (0..points.len()).min_by(|&a, &b| far(points[a], at).total_cmp(&far(points[b], at))) else { return vec![at] };
    let Some(&first) = links[start].first() else { return vec![points[start]] };
    let unit = |a: [f32; 2], b: [f32; 2]| {
        let d = far(a, b).max(1e-3);
        [(b[0] - a[0]) / d, (b[1] - a[1]) / d]
    };
    // The other way out of the start: the link most nearly opposite the first.
    let ahead = unit(points[start], points[first]);
    let back = links[start].iter().copied().filter(|&n| n != first).min_by(|&a, &b| {
        let dot = |n: usize| {
            let u = unit(points[start], points[n]);
            u[0] * ahead[0] + u[1] * ahead[1]
        };
        dot(a).total_cmp(&dot(b))
    });
    // Out along the network from the start through `via`, straightest on at every junction, never
    // coming back to a point it has passed, until `ROAD_REACH` or a dead end.
    let walk = |via: usize, taken: &[usize]| {
        let mut seen: Vec<usize> = taken.to_vec();
        let (mut previous, mut current, mut gone) = (start, via, far(points[start], points[via]));
        let mut kept = vec![current];
        seen.push(current);
        while gone < ROAD_REACH {
            let heading = unit(points[previous], points[current]);
            let next = links[current].iter().copied().filter(|n| !seen.contains(n)).max_by(|&a, &b| {
                let dot = |n: usize| {
                    let u = unit(points[current], points[n]);
                    u[0] * heading[0] + u[1] * heading[1]
                };
                dot(a).total_cmp(&dot(b))
            });
            let Some(next) = next else { break };
            gone += far(points[current], points[next]);
            (previous, current) = (current, next);
            seen.push(current);
            kept.push(current);
        }
        kept
    };
    let out = walk(first, &[start]);
    let home = match back {
        Some(back) => walk(back, &[&[start][..], &out].concat()),
        None => Vec::new(),
    };
    // One end to the other, a point every `ROAD_SPACING` at least, then back without doing either
    // end twice.
    let mut there: Vec<[f32; 2]> = Vec::new();
    for n in home.into_iter().rev().chain(std::iter::once(start)).chain(out) {
        if there.last().is_none_or(|&last| far(last, points[n]) >= ROAD_SPACING) {
            there.push(points[n]);
        }
    }
    let back_again: Vec<[f32; 2]> = there.iter().rev().skip(1).take(there.len().saturating_sub(2)).copied().collect();
    there.extend(back_again);
    there
}

/// The index of the waypoint of `route` nearest `at`.
pub fn nearest_waypoint(route: &[[f32; 2]], at: [f32; 2]) -> usize {
    (0..route.len()).min_by(|&a, &b| (route[a][0] - at[0]).hypot(route[a][1] - at[1]).total_cmp(&(route[b][0] - at[0]).hypot(route[b][1] - at[1]))).unwrap_or(0)
}

/// What a crewman on foot does about its tank.
pub(super) enum Boarding {
    /// It got in, this tick.
    Aboard,
    /// It is on its way to it, to here beside it.
    Walk([f32; 3]),
    /// It has no tank to go back to: wrecked, gone, too far, no use any more, or with others in both seats.
    No,
}

/// Whether crewman `id`, on foot at `at`, gets back into its tank, walks to it, or does without. When its mate has taken its seat meanwhile, it
/// takes its mate's.
pub(super) fn board(world: &mut World, id: u32, bot: &mut Bot, crew: Crew, at: [f32; 3]) -> Boarding {
    let (Some(seats), Some(kind)) = (world.entities.get::<Seats>(crew.vehicle), world.entities.get::<Vehicle>(crew.vehicle).map(|vehicle| vehicle.kind)) else { return Boarding::No };
    let mates = gunner_seat(kind).and_then(|gunner| if crew.seat == DRIVER { Some(gunner) } else { (crew.seat == gunner).then_some(DRIVER) });
    let Some(free) = std::iter::once(crew.seat).chain(mates).find(|&index| seats.rider(index).is_none()) else { return Boarding::No };
    if world.entities.dead(crew.vehicle) || done_for(world, crew.vehicle, kind) {
        return Boarding::No;
    }
    let crew = Crew { seat: free, ..crew };
    let Some(pose) = world.physics.car_pose(crew.vehicle) else { return Boarding::No };
    let distance = vec3::distance(pose.position, at);
    if distance <= ENTER_RADIUS - 0.5 && seat(world, id, crew.vehicle, crew.seat) {
        bot.crew = Some(crew);
        return Boarding::Aboard;
    }
    if distance > BOARD_RANGE {
        return Boarding::No;
    }
    // To the nearer side: from behind or in front of a long one it would come up against the hull, too far from its middle to get in.
    let out = vehicle_def(kind).spec.half_extents[0] + BESIDE_IT;
    let [left, right] = [-out, out].map(|x| pose.world_point([x, 0.0, 0.0]));
    Boarding::Walk(if vec3::distance(left, at) < vec3::distance(right, at) { left } else { right })
}

/// Whether vehicle `vid` of `kind` neither moves nor fires any more.
fn done_for(world: &World, vid: u32, kind: u8) -> bool {
    disabled(world, vid) && disarmed(world, vid, kind)
}

/// Whether whoever has seat `index` in the crew of vehicle `vid` is on their way back to it, or will be once they have come back to life.
fn comes_back(world: &World, vid: u32, index: usize, at: [f32; 3]) -> bool {
    let near = |id: u32| !world.entities.alive(id) || position_of(world, id).is_some_and(|there| vec3::distance(there, at) < BOARD_RANGE);
    world.entities.all::<Bot>().any(|(id, bot)| bot.crew.is_some_and(|crew| crew.vehicle == vid && crew.seat == index) && near(id))
}

/// One tick of crewman `id`'s work in seat `index` of vehicle `vid`: driving or gunnery.
#[allow(clippy::too_many_arguments)]
pub(super) fn work(world: &mut World, id: u32, bot: &mut Bot, vid: u32, index: usize, noises: &[Noise], scene: &Scene, budget: &mut usize, dt: f32) -> InputFrame {
    let idle = InputFrame { view: world.tick as u16, slot: bot.slot, ..Default::default() };
    let Some(pose) = world.physics.car_pose(vid) else { return idle };
    let Some(kind) = world.entities.get::<Vehicle>(vid).map(|vehicle| vehicle.kind) else { return idle };
    // Under orders their platoon sees to who sits where, and to whether they get out.
    if !bot.march && !vehicle_def(kind).body.flies {
        if done_for(world, vid, kind) && !world.entities.get::<Seats>(vid).is_some_and(|seats| seats.riders().any(|rider| human(world, rider))) {
            alight(world, id);
            return idle;
        }
        let nobody_drives = || world.entities.get::<Seats>(vid).is_some_and(|seats| seats.rider(DRIVER).is_none());
        if index != DRIVER && bot.mode == BotMode::Patrol && (world.tick + id).is_multiple_of(TICK_RATE) && nobody_drives() && !comes_back(world, vid, DRIVER, pose.position) {
            alight(world, id);
            if seat(world, id, vid, DRIVER) {
                bot.crew = Some(Crew { vehicle: vid, seat: DRIVER });
            }
            return idle;
        }
    }
    if index == DRIVER
        && let Some(input) = stand_in(world, id, bot, vid, kind, &pose, noises, scene, dt, idle)
    {
        return input;
    }
    if index == DRIVER {
        if let Some(rotor) = vehicle_def(kind).spec.rotor.as_ref().filter(|_| bot.march) {
            return super::rotor::fly(world, bot, vid, rotor, &pose, idle);
        }
        if bot.mission.is_some() && vehicle_def(kind).body.flies {
            return super::airfield::work(world, id, bot, vid, &pose, idle);
        }
        if bot.march && vehicle_def(kind).body.flies {
            return super::pilot::fly(world, id, bot, vid, &pose, idle);
        }
        if !bot.march {
            return drive(world, bot, vid, kind, &pose, budget, idle);
        }
        return super::detour::seek(world, bot, vid, kind, &pose, idle, budget).unwrap_or_else(|| super::march::drive(world, bot, vid, kind, &pose, idle));
    }
    if lobs(kind) {
        return match gun_def(kind) {
            Some(def) if def.seat == index => super::lob::lob(world, id, bot, vid, def, &pose, idle),
            _ => idle,
        };
    }
    match Gun::of(kind) {
        Some(weapon) if weapon.def.seat == index => gun(world, id, bot, vid, &weapon, &pose, noises, scene, dt, idle),
        // Who only rides along looks ahead, and keeps their own gun inside.
        _ => InputFrame { yaw: to_mrad(pose.yaw()), ..idle },
    }
}

/// A tick of a driver with nobody at the gun of vehicle `vid`, if it is one that the driver reaches from the wheel: it looks out as the gunner would,
/// and stops to fire on whom it sees. `None` while it drives.
#[allow(clippy::too_many_arguments)]
fn stand_in(world: &mut World, id: u32, bot: &mut Bot, vid: u32, kind: u8, pose: &CarPose, noises: &[Noise], scene: &Scene, dt: f32, idle: InputFrame) -> Option<InputFrame> {
    bot.at_gun = false;
    let weapon = Gun::of(kind).filter(|weapon| weapon.def.stand_in == Some(DRIVER))?;
    if world.entities.get::<Seats>(vid)?.rider(weapon.def.seat).is_some() || disarmed(world, vid, kind) {
        return None;
    }
    // Looking out leaves its way as it was. Whoever throws the smoke is not there.
    let (next, walk) = (bot.next, std::mem::take(&mut bot.walk));
    bot.screen = None;
    let fires = gun(world, id, bot, vid, &weapon, pose, noises, scene, dt, idle);
    (bot.next, bot.walk) = (next, walk);
    let stands = disabled(world, vid) || (world.tick + id * TICK_RATE) % (STANDS_FOR + DRIVES_ON) < STANDS_FOR;
    if !(bot.sight.sees && stands) {
        return None;
    }
    bot.at_gun = true;
    new_goal(bot);
    Some(InputFrame { buttons: fires.buttons | BUTTON_JUMP, ..fires })
}

/// Throttle and steering as a driver's axes, with the handbrake on when `halt`.
pub(super) fn controls(throttle: f32, steer: f32, halt: bool, idle: InputFrame) -> InputFrame {
    let axis = |v: f32| (v.clamp(-1.0, 1.0) * 127.0).round() as i8;
    InputFrame { forward: axis(throttle), strafe: axis(steer), buttons: if halt { BUTTON_JUMP } else { 0 }, ..idle }
}

/// The driver's tick: where the gunner's state sends it, then steering there.
fn drive(world: &mut World, bot: &mut Bot, vid: u32, kind: u8, pose: &CarPose, budget: &mut usize, idle: InputFrame) -> InputFrame {
    let at = pose.position;
    let halt = controls(0.0, 0.0, true, idle);
    if disabled(world, vid) {
        return super::march::stay(bot, halt);
    }
    let gunner = world.entities.get::<Seats>(vid).and_then(|seats| seats.rider(GUNNER)).and_then(|id| world.entities.get::<Bot>(id));
    // How fast it may go: full speed, unless it is coming up to a sharp turn.
    let mut limit = TANK_MAX_SPEED;
    let goal = match gunner.map(|g| (g.mode, g.sight.sees, g.sight.last_seen)) {
        // It holds still while the gunner fights, and while it looks round.
        Some((BotMode::Pursue, true, _)) | Some((BotMode::Search, ..)) => {
            bot.mode = BotMode::Pursue;
            return halt;
        }
        Some((BotMode::Pursue, false, seen)) => {
            if bot.mode != BotMode::Pursue || distance_2d(seen, bot.sight.last_seen) > GOAL_MOVED {
                bot.walk.tries = 0;
                new_goal(bot);
            }
            bot.mode = BotMode::Pursue;
            bot.sight.last_seen = seen;
            if distance_2d(at, seen) < CHASE_STOP || bot.walk.tries >= TRIES {
                return halt;
            }
            seen
        }
        _ => {
            if bot.mode != BotMode::Patrol {
                // Back to the route, at the waypoint nearest to where the chase left it.
                bot.mode = BotMode::Patrol;
                bot.next = nearest_waypoint(&bot.route, [at[0], at[2]]);
                bot.walk.tries = 0;
                new_goal(bot);
            }
            let Some(&[x, z]) = bot.route.get(bot.next) else { return halt };
            if distance_2d(at, [x, at[1], z]) < WAYPOINT_REACHED {
                next_waypoint(bot);
                if bot.route.len() <= 1 {
                    return halt;
                }
            }
            let [x, z] = bot.route[bot.next];
            let goal = [x, at[1], z];
            let [ax, az] = bot.route[(bot.next + 1) % bot.route.len()];
            let turn = wrap_angle(heading(goal, [ax, at[1], az]) - heading(at, goal)).abs();
            if turn > SHARP {
                let corner = (2.0 * CORNER_SPEED * (1.0 - turn / PI)).max(HAIRPIN_SPEED);
                limit = lerp(corner, TANK_MAX_SPEED, (distance_2d(at, goal) - WAYPOINT_REACHED).max(0.0) / SLOW_OVER).min(TANK_MAX_SPEED);
            }
            goal
        }
    };

    bot.stood = if pose.forward_speed.abs() < STANDS { bot.stood + 1 } else { 0 };
    if let Some(input) = super::march::turn_about(world, bot, vid, kind, pose, idle) {
        return input;
    }
    if bot.walk.reverse_left > 0 {
        return super::march::back(world, bot, vid, kind, pose, idle);
    }
    // By a way round walls, and past whatever else stands on it, and behind whoever of its own is on the move there.
    let [x, z] = super::detour::towards(world, bot, vid, kind, pose, [goal[0], goal[2]], budget);
    let (goal, want) = ([x, at[1], z], heading(at, [x, at[1], z]));
    let corners = bot.walk.path.iter().skip(1);
    let further = bot.route.iter().cycle().skip(bot.next + 1).take(if bot.mode == BotMode::Patrol { FEELS_ALONG.min(bot.route.len()) } else { 0 });
    let way: Vec<[f32; 2]> = std::iter::once([x, z]).chain(corners.chain(further).copied()).collect();
    let felt = steering::feel(world, vid, kind, pose, [at[0], at[2]], &way, bot);
    limit = limit.min(felt.cap);
    if let Some(other) = felt.behind.filter(|_| limit < 0.5) {
        let gap = world.physics.car_pose(other).map_or(f32::MAX, |ahead| distance_2d(at, ahead.position));
        return super::march::wait(world, bot, other, gap, halt);
    }
    if felt.room < NOSE {
        limit = 0.0;
    } else if felt.behind.is_none() {
        limit = limit.max(CREEPS);
    }
    let off = wrap_angle(felt.yaw(want) - pose.yaw());
    // A positive steer turns the hull clockwise seen from above, which takes its yaw down.
    let steer = -off * STEER_GAIN;
    if stalled_by(bot, distance_2d(at, goal), DRIVE_PROGRESS, (DRIVE_STALL * TICK_RATE as f32) as u32) || felt.room < NOSE && pose.forward_speed.abs() < STANDS {
        tracing::debug!(vid, tries = bot.walk.tries, "tank stuck; getting out");
        if !super::march::get_out(world, bot, vid, kind, pose, [goal[0], goal[2]]) && bot.mode == BotMode::Patrol {
            next_waypoint(bot);
        }
        return halt;
    }
    // Full ahead when facing the way, easing off as the heading is further out, and turning on the
    // spot when it is well off.
    let throttle = if off.abs() > PIVOT { 0.0 } else { 1.0 - 0.6 * off.abs() / PIVOT };
    // Too fast for the turn ahead: off the throttle, and on the brake when well over.
    let over = pose.forward_speed - limit;
    if over > 0.0 {
        return controls(0.0, steer, over > super::march::brakes_at(&felt, pose.forward_speed), idle);
    }
    controls(throttle, steer, false, idle)
}

fn next_waypoint(bot: &mut Bot) {
    bot.next = (bot.next + 1) % bot.route.len().max(1);
    bot.walk.tries = 0;
    new_goal(bot);
}

/// How much of [`BATTLE_SIGHT_ON_FOOT`] `player` is seen from.
fn shows(player: &Player) -> f32 {
    let still = player.input.forward == 0 && player.input.strafe == 0;
    let low = if player.character.prone { LYING } else if player.crouched() { CROUCHED } else { 1.0 };
    low * if still { STILL } else { 1.0 }
}

/// How many gunners other than `id` have player `other` in their sights.
fn guns_on(world: &World, id: u32, other: u32) -> usize {
    let on = |&(&NetId(gunner), bot): &(&NetId, &Bot)| gunner != id && bot.sight.sees && bot.sight.target == Some(other) && world.entities.get::<Player>(gunner).is_some_and(|player| player.seat.is_some());
    world.entities.scan::<(&NetId, &Bot), (), _>(|bots| bots.filter(on).count()).unwrap_or(0)
}

/// Whether as many as may already fire at vehicle `target` with a person in it, but for `id`: gunners, and soldiers
/// with something for armour in hand.
pub(super) fn enough_on(world: &World, id: u32, target: u32) -> bool {
    let on_it = |&(&NetId(other), bot): &(&NetId, &Bot)| {
        other != id
            && bot.sight.sees
            && bot.sight.vehicle == Some(target)
            && world.entities.alive(other)
            && world.entities.get::<Player>(other).is_some_and(|player| player.seat.is_some() || anti_tank(&player.hands.hotbar[(bot.slot as usize).min(HOTBAR_SLOTS - 1)]))
    };
    world.entities.scan::<(&NetId, &Bot), (), _>(|bots| bots.filter(on_it).count()).unwrap_or(0) >= favour::GUNS_ON_ONE
}

/// Someone, or a vehicle, a gunner has found, and where to lay the gun on them.
type Found = (u32, [f32; 3]);

/// The nearest living enemy the gunner can see from where they look out, as far round as the gun goes: on
/// foot, or in a vehicle (but not its own). With where to lay the gun on them. In a battle vehicles come
/// first, unless they are shut and the gunner is in a helicopter, whose gun does nothing to those, and `current`, whom it is firing at, before others about as near. A person's vehicle that is not
/// `noticed` is not taken: the nearest of those comes second, for the gunner to take in.
fn spot_from_turret(world: &World, people: &People, id: u32, vid: u32, from: &Lookout, current: Option<u32>, noticed: Option<u32>) -> (Option<Found>, Option<Found>) {
    let &Lookout { eye, sight, slow, aloft, .. } = from;
    let battle = world.battle.is_some();
    let mut best: Option<(u32, [f32; 3], f32)> = None;
    let mut unnoticed: Option<(u32, [f32; 3], f32)> = None;
    for (other, player) in people.about(world, id, eye, sight) {
        if left_alone(world, other, player) {
            continue;
        }
        let riding = player.seat.filter(|seat| !seat.remote).map(|seat| seat.vehicle);
        if riding == Some(vid) {
            continue;
        }
        // A cannon that takes seconds to load is no use against aircraft.
        if slow && riding.and_then(|ridden| world.entities.get::<Vehicle>(ridden)).is_some_and(|vehicle| vehicle_def(vehicle.kind).body.flies) {
            continue;
        }
        let Some(at) = position_of(world, other) else { continue };
        let [mark, head] = if riding.is_some() { [at; 2] } else { marks(player) };
        let distance = vec3::distance(mark, eye);
        if distance > from.helicopters && riding.and_then(|ridden| world.entities.get::<Vehicle>(ridden)).is_some_and(|vehicle| vehicle_def(vehicle.kind).spec.rotor.is_some()) {
            continue;
        }
        let on_foot = BATTLE_SIGHT_ON_FOOT * if aloft { FROM_ABOVE } else { 1.0 };
        if distance > sight || !from.reaches(mark) || (battle && riding.is_none() && distance > on_foot * (shows(player) * if current == Some(other) { KNOWN } else { 1.0 }).min(1.0)) {
            continue;
        }
        // How far off it counts as, for which of them it takes.
        let last = if aloft { armoured(world, other) } else { riding.is_none() };
        let counts = if battle { distance * if current == Some(other) { STAYS_WITH } else { 1.0 } + if last && distance > ON_FOOT_CLOSE { sight } else { 0.0 } } else { distance };
        let persons = riding.filter(|&ridden| favour::favoured(world, ridden));
        let found = if persons.is_some() && persons != noticed { &mut unnoticed } else { &mut best };
        if found.is_some_and(|(.., nearest)| counts >= nearest) {
            continue;
        }
        // Others are at them already.
        if distance > ON_FOOT_CLOSE && persons.is_some_and(|ridden| enough_on(world, id, ridden)) {
            continue;
        }
        // Someone a crop hides is not seen from a turret either, unless they are under its tracks.
        if distance > CLOSE_IN && senses::crop_cover(world, player, eye) <= 0.0 {
            continue;
        }
        // Nor through smoke.
        if distance > CLOSE_IN && senses::smoke_hides(world, eye, mark) {
            continue;
        }
        let clear = |mark: &[f32; 3]| clear_shot(world, eye, *mark, vid, riding);
        let open = Some(mark).filter(clear).or_else(|| Some(head).filter(|&head| head != mark).filter(clear));
        if let Some(mark) = open
            && !(battle && riding.is_none() && distance > ON_FOOT_CLOSE && guns_on(world, id, other) >= GUNS_ON_ONE)
        {
            *found = Some((other, mark, counts));
        }
    }
    let vehicle_of = |other: u32| world.entities.get::<Player>(other).and_then(|player| player.seat).map(|seat| seat.vehicle);
    (best.map(|(other, at, _)| (other, at)), unnoticed.and_then(|(other, at, _)| Some((vehicle_of(other)?, at))))
}

/// The person's vehicle the gunner has taken in, if one is.
fn noticed(bot: &Bot) -> Option<u32> {
    let (vid, aware) = bot.sight.noticing?;
    (aware >= 1.0 || (bot.sight.vehicle == Some(vid) && aware > KEEPS_NOTICE)).then_some(vid)
}

/// One look of the gunner's at people's vehicles: `taken` is the one it fires on, if it is one, and `unnoticed` the nearest it has
/// not taken in, with where that is. What it has once taken in it does not lose at once when it is out of sight.
fn take_notice(world: &World, bot: &mut Bot, taken: Option<u32>, unnoticed: Option<Found>, eye: [f32; 3], points: f32) {
    const LOOK: f32 = LOOK_EVERY as f32 / TICK_RATE as f32;
    let had = bot.sight.noticing;
    bot.sight.noticing = match (taken, unnoticed) {
        (Some(vid), _) => Some((vid, 1.0)),
        (None, Some((vid, at))) => {
            let aware = had.filter(|&(before, _)| before == vid).map_or(0.0, |(_, aware)| aware);
            let fired = world.entities.get::<Mounts>(vid).is_some_and(|mounts| mounts.state.iter().any(|mount| mount.cooldown > 0));
            let rate = favour::notices(vec3::distance(eye, at), wrap_angle(heading(eye, at) - points), fired);
            Some((vid, (aware + rate * LOOK).min(1.0)))
        }
        (None, None) => had.map(|(vid, aware)| (vid, aware - senses::FADE * LOOK)).filter(|&(_, aware)| aware > 0.0),
    };
}

/// Whether bot `id` fires on `other`, who is `player`: anyone living who is on another side, but for those
/// bots leave alone.
pub(super) fn enemy_of(world: &World, id: u32, other: u32, player: &Player) -> bool {
    other != id && world.entities.alive(other) && !same_team(world, id, other) && !left_alone(world, other, player)
}

/// Whether nothing stands between `from` and `to` but `own` (the tank looking) and `target` (the
/// vehicle at `to`, if it is one).
pub(super) fn clear_shot(world: &World, from: [f32; 3], to: [f32; 3], own: u32, target: Option<u32>) -> bool {
    let d: [f32; 3] = vec3::sub(to, from);
    let length = vec3::length(d);
    if length < 0.01 {
        return true;
    }
    match world.physics.cast_ray_hit(from, d.map(|v| v / length), length, own) {
        None => true,
        Some((t, hit)) => t >= length - 0.2 || (hit.is_some() && hit == target),
    }
}

/// How far off a person's vehicle `far` metres away the gun is laid, radians: the first shots pass on one side of it, however the
/// aim is off, and the next close in.
fn off_a_person(bot: &Bot, far: f32) -> [f32; 2] {
    let [yaw, pitch] = bot.aim.error;
    match favour::WIDE.get(bot.aim.walked as usize) {
        Some(wide) => {
            let wide = wide / far.max(1.0);
            [bot.aim.side[0] * (wide + yaw.abs().min(wide * 0.4)), pitch * UP_AND_DOWN]
        }
        None => {
            let nearer = (1.0 - CLOSES_IN).powi((bot.aim.walked - favour::WIDE.len() as u32).min(MOST_CLOSED_IN) as i32);
            [yaw * nearer, pitch * nearer]
        }
    }
}

/// Whether vehicle `target` at `at` shows from `eye`, its hull or its roof, with nothing solid and no smoke between; `own` is the vehicle
/// looked out of, or 0.
pub(crate) fn in_the_open(world: &World, eye: [f32; 3], own: u32, target: u32, at: [f32; 3]) -> bool {
    [0.0, 1.0].iter().any(|up| clear_shot(world, eye, [at[0], at[1] + up, at[2]], own, Some(target))) && !senses::smoke_hides(world, eye, at)
}

/// The gunner's tick: hearing, looking, then laying the gun and firing, or turning it to where it
/// is going to look, or sweeping it round.
#[allow(clippy::too_many_arguments)]
fn gun(world: &mut World, id: u32, bot: &mut Bot, vid: u32, weapon: &Gun, pose: &CarPose, noises: &[Noise], scene: &Scene, dt: f32, idle: InputFrame) -> InputFrame {
    let at = pose.position;
    let chase = (CHASE * TICK_RATE as f32) as u32;
    let Some(vehicle) = world.entities.get::<Vehicle>(vid) else { return idle };
    let turret = world.entities.get::<Mounts>(vid).and_then(Mounts::turret).copied().unwrap_or_default();
    let on = pivot(weapon.def.muzzle, &turret, turret.yaw);
    let eye = pose.world_point([on[0], on[1] + EYE_OVER, on[2]]);
    let sight = if world.battle.is_some() { BATTLE_SIGHT } else { TANK_SIGHT }.min(weapon.reach * WITHIN_REACH);
    let turret_on = vehicle.damage[DAMAGE_TURRET] != TURRET_GONE;
    let battle = world.battle.is_some();
    let slow = weapon.def.cooldown > SLOW_GUN;
    let aloft = vehicle_def(vehicle.kind).spec.rotor.is_some();
    let persons = battle && bot.sight.vehicle.is_some_and(|ridden| favour::favoured(world, ridden));

    // A hit on the tank, or a fight heard, sends it after where that came from.
    let heard = bot.hit_from.take().or_else(|| super::hearing::hear(world, id, bot, eye, noises, &scene.heard).filter(|&from| bot.mode != BotMode::Pursue || distance_2d(at, from) + NEARER_NOISE < distance_2d(at, bot.sight.last_seen)));
    if let Some(from) = heard
        && !(bot.mode == BotMode::Pursue && bot.sight.sees)
    {
        bot.mode = BotMode::Pursue;
        bot.sight.last_seen = from;
        bot.sight.sees = false;
        bot.mode_left = chase;
    }

    if (world.tick + id).is_multiple_of(LOOK_EVERY) {
        let helicopters = if world.battle.is_some() && matches!(weapon.def.fire, Fire::Shell { .. }) { HELICOPTERS_FROM } else { sight };
        let from = Lookout { eye, pose, sight, slow, arc: weapon.arc, aloft, helicopters };
        let (seen, unnoticed) = spot_from_turret(world, &scene.people, id, vid, &from, bot.sight.target.filter(|_| bot.sight.sees), noticed(bot));
        if battle {
            let ridden = seen.and_then(|(other, _)| world.entities.get::<Player>(other)?.seat).filter(|seat| !seat.remote).map(|seat| seat.vehicle);
            take_notice(world, bot, ridden.filter(|&ridden| favour::favoured(world, ridden)), unnoticed, eye, pose.yaw() + turret.yaw);
        }
        match seen {
            Some((other, seen_at)) => {
                bot.sight.vehicle = world.entities.get::<Player>(other).and_then(|player| player.seat).filter(|seat| !seat.remote).map(|seat| seat.vehicle);
                let same = bot.mode == BotMode::Pursue && bot.sight.target == Some(other);
                let since = world.tick.wrapping_sub(bot.sight.seen_tick) as f32 / TICK_RATE as f32;
                let moved: [f32; 3] = std::array::from_fn(|i| (seen_at[i] - bot.sight.last_seen[i]) / since.max(1e-3));
                let speed = vec3::length(moved);
                bot.sight.velocity = if same && bot.sight.sees && speed < TANK_TOP_SPEED { std::array::from_fn(|i| (bot.sight.velocity[i] + moved[i]) / 2.0) } else { [0.0; 3] };
                if !same || !bot.sight.sees {
                    tracing::debug!(bot = id, target = other, "tank gunner spotted someone");
                    let finds = if battle && bot.sight.vehicle.is_none() { FINDS_ON_FOOT } else { 0.0 };
                    bot.aim.react = ((lerp(TANK_REACT_POOR, TANK_REACT_GOOD, bot.aim.skill) + finds) * TICK_RATE as f32) as u32;
                    (bot.aim.tracked, bot.aim.walked) = (0, 0);
                    bot.aim.side = [if world.rng.next_f64() < 0.5 { -1.0 } else { 1.0 }, wobble(world) * 0.3];
                }
                let settled = 1.0 + UNSETTLED * (-(bot.aim.tracked as f32) / (SETTLE * TICK_RATE as f32)).exp();
                let off = lerp(TANK_AIM_POOR, TANK_AIM_GOOD, bot.aim.skill) * settled;
                bot.aim.error = [wobble(world) * off, wobble(world) * off];
                bot.mode = BotMode::Pursue;
                bot.sight.target = Some(other);
                bot.sight.last_seen = seen_at;
                bot.sight.seen_tick = world.tick;
                bot.sight.sees = true;
                bot.mode_left = chase;
            }
            None => bot.sight.sees = false,
        }
    }

    // Where it wants the gun, as a world heading and elevation.
    let (yaw, pitch, fire) = match bot.mode {
        BotMode::Pursue if bot.sight.sees => {
            bot.aim.tracked += 1;
            bot.aim.react = bot.aim.react.saturating_sub(1);
            let since = world.tick.wrapping_sub(bot.sight.seen_tick) as f32 / TICK_RATE as f32;
            let now: [f32; 3] = vec3::along(bot.sight.last_seen, bot.sight.velocity, since);
            let flight = vec3::distance(now, eye) / weapon.speed;
            // It learns how fast they go from where its rounds fall.
            let learnt = if battle { bot.aim.walked as f32 / WIDE.len() as f32 } else { 0.0 };
            let lead = lerp(lerp(LEAD_POOR, 1.0, bot.aim.skill), 1.0, learnt.min(1.0));
            let mut mark: [f32; 3] = vec3::along(now, bot.sight.velocity, flight * lead);
            let far_enough = distance_2d(at, mark) >= weapon.nearest;
            let mut off = bot.aim.error;
            if battle && bot.sight.vehicle.is_none() {
                // At someone on foot in a battle the first rounds go wide, to warn them, and the next close in.
                let wide = WIDE[(bot.aim.walked as usize).min(WIDE.len() - 1)] / vec3::distance(eye, mark).max(1.0);
                off = off.map(|v| v * (1.0 - CLOSES_IN).powi(bot.aim.walked.min(4) as i32));
                off = [off[0] + bot.aim.side[0] * wide, off[1] + bot.aim.side[1] * wide];
                off[1] *= UP_AND_DOWN;
                if slow {
                    mark[1] -= TO_THE_FEET;
                }
            } else if persons {
                off = off_a_person(bot, vec3::distance(eye, mark));
            }
            (heading(eye, mark) + off[0], weapon.elevation(eye, mark) + off[1], bot.aim.react == 0 && far_enough)
        }
        BotMode::Pursue => {
            bot.mode_left = bot.mode_left.saturating_sub(1);
            if off_route(bot, at) > LEASH {
                resume_patrol(bot, at);
            } else if bot.mode_left == 0 || distance_2d(at, bot.sight.last_seen) < CHASE_STOP {
                bot.mode = BotMode::Search;
                bot.mode_left = SEARCH_TICKS;
            }
            bot.yaw = heading(eye, bot.sight.last_seen);
            (bot.yaw, 0.0, false)
        }
        BotMode::Search | BotMode::Cover | BotMode::Surrender | BotMode::PlayDead | BotMode::Evade => {
            bot.mode_left = bot.mode_left.saturating_sub(1);
            if bot.mode_left == 0 {
                resume_patrol(bot, at);
            }
            bot.yaw = wrap_angle(bot.yaw + SWEEP_RATE * dt);
            (bot.yaw, 0.0, false)
        }
        BotMode::Patrol => {
            bot.yaw = pose.yaw();
            (bot.yaw, 0.0, false)
        }
    };

    // Smoke comes before the gun: the turret goes round to where that is wanted.
    let screen = screen::throw(world, bot, (vid, weapon.def.seat), eye, pose.yaw() + turret.yaw);
    let (yaw, pitch, fire) = screen.map_or((yaw, pitch, fire), |(yaw, _)| (yaw, 0.0, false));

    // The gun is laid in the hull's frame (see `Gunnery`): turn the world direction into it.
    let (sin, cos) = yaw.sin_cos();
    let local = pose.local_dir([-sin * pitch.cos(), pitch.sin(), -cos * pitch.cos()]);
    let local_yaw = (-local[0]).atan2(-local[2]);
    let local_pitch = local[1].clamp(-1.0, 1.0).asin();
    let laid = wrap_angle(turret.yaw - local_yaw).abs() < LAID_WITHIN && (turret.pitch - local_pitch.clamp(weapon.pitch.0, weapon.pitch.1)).abs() < LAID_WITHIN;
    let in_reach = (weapon.pitch.0..=weapon.pitch.1).contains(&local_pitch);
    // A gun that heats is let cool before it jams. In a battle it is fired in bursts, which hardly heat it.
    if battle {
        bot.aim.pause = if turret.heat > HOT { bot.aim.pause.max(TICK_RATE) } else { bot.aim.pause.saturating_sub(1) };
    } else if turret.heat > HOT {
        bot.aim.pause = 1;
    } else if turret.heat < COOLED {
        bot.aim.pause = 0;
    }
    let mut buttons = if screen.is_some_and(|(_, now)| now) { BUTTON_SMOKE } else { 0 };
    // Armour-piercing rounds are for armour, and high explosive for everything else. Outside a battle a slow gun
    // keeps what it has loaded.
    let ap = bot.sight.target.is_some_and(|target| armoured(world, target));
    let swaps = (battle || !slow) && bot.sight.sees && matches!(weapon.def.fire, Fire::Shell { kind, alt, .. } if alt != kind) && turret.alt == ap;
    if swaps && !turret.swapping {
        buttons |= BUTTON_AMMO;
    } else if fire && laid && in_reach && turret_on && turret.cooldown == 0 && bot.aim.pause == 0 {
        let (sin, cos) = turret.yaw.sin_cos();
        let muzzle = pose.world_point(along(on, [-sin * turret.pitch.cos(), turret.pitch.sin(), -cos * turret.pitch.cos()], BARREL));
        let target = bot.sight.target.and_then(|t| world.entities.get::<Player>(t)).and_then(|p| p.seat).filter(|s| !s.remote).map(|s| s.vehicle);
        if clear_shot(world, muzzle, bot.sight.last_seen, vid, target) {
            buttons |= BUTTON_FIRE;
            if battle {
                let mark = if bot.sight.vehicle.is_none() { Mark::OnFoot } else if persons { Mark::Persons } else { Mark::Bots };
                let Rhythm { rounds, pause } = rhythm(slow, aloft, mark);
                if bot.aim.burst == 0 {
                    bot.aim.burst = rounds[0] + (world.rng.next_f64() * f64::from(rounds[1] - rounds[0] + 1)) as u32;
                }
                bot.aim.burst -= 1;
                if bot.aim.burst == 0 {
                    bot.aim.pause = ticks_between(world, pause);
                    bot.aim.walked += 1;
                }
            }
        }
    }
    // The look is the gun's way in the world, which `Gunnery` sees from the hull itself.
    InputFrame { yaw: to_mrad(wrap_angle(yaw)), pitch: to_mrad(pitch.clamp(-1.5, 1.5)), buttons, ..idle }
}

#[cfg(test)]
mod tests;
