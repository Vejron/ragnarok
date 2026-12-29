//! Who the armies are and what they do: brings them on, gives every crew and soldier its orders, lets
//! people take bots' places, and sees that crews and their vehicles find each other again. The vehicles fight
//! in platoons ([`platoon`]), the soldiers on foot in squads ([`squad`]), a helicopter brings one of those to the front ([`lift`]), and the wounded
//! are seen to by an ambulance ([`aid`]).
//!
//! The armies of a front ([`front`]) wait at their airfields until their staff ([`staff`]) sends some of them out, which it calls
//! out to its side ([`calls`]), man their checkpoints ([`garrison`]) and fly from their strips ([`wings`]). Once in a battle a squad comes by
//! parachute ([`airdrop`]).

mod aid;
mod airdrop;
mod calls;
mod country;
mod front;
mod garrison;
mod lift;
mod platoon;
mod squad;
mod staff;
mod wings;

pub use garrison::garrisoned;

use front::Front;
use platoon::Platoon;

use super::{Battle, Enlisted, Place, SIDES, Told, count, counter, merit, spotting};
use crate::entities::{Respawn, With};
use crate::game::{Bot, Crew, Drill, Game, Player, Rest, Seats, Vehicle, World, anti_tank_hotbar, k98_hotbar, marksman_hotbar, medic_hotbar, rifle_hotbar, shotgun_hotbar, starting_hotbar};
use crate::mechanics::{DRIVER, GUNNER, Graph, Screen, alight, disabled, disarmed, gunner_of, gunner_seat, human, lobs, park, position_of, road_graph, road_way, seat, spawn_usable, take_home};
use shared::consts::{AMV_RANGE_MAX, BLUE_COLOR, KIND_AMV, KIND_ARMY_JEEP, KIND_BV206, KIND_HIMARS, KIND_HUEY, KIND_PBV, KIND_PLANE, KIND_SPITFIRE, KIND_STRF, KIND_TANK, KIND_RG32, RED_COLOR, TICK_RATE};
use shared::protocol::NOTICE_SAY;
use shared::quant::to_cm;
use shared::vec3;
use shared::vehicles::vehicle_def;
use shared::world::WorldFile;
use sim::Obj;

/// What each side has. Two bots crew a vehicle, and two more ride in the back of a troop carrier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Army {
    /// The kinds of vehicle in each platoon, the one that leads it first.
    pub platoons: Vec<Vec<u8>>,
    /// Planes flown by bots; one more stands in the base for people, and so does a rocket launcher.
    pub planes: usize,
    /// Soldiers on foot.
    pub infantry: usize,
    /// Drone operators, who fly theirs from beside the mortars.
    pub drones: usize,
    /// Ambulances, which stand by the mortars as well.
    pub ambulances: usize,
    /// Helicopters, each with a squad of riflemen aboard besides its crew.
    pub helicopters: usize,
}

/// The vehicles a platoon can have, by the names `scenario.json` gives them.
pub const KINDS: [(&str, u8); 5] = [("tank", KIND_TANK), ("strf", KIND_STRF), ("pbv", KIND_PBV), ("rg32", KIND_RG32), ("amv", KIND_AMV)];

/// One in this many of the soldiers on foot carries a Carl Gustaf, the first of them always; and so does one of the
/// troops of each carrier and helicopter.
const FOOT_SQUAD: usize = 4;

/// Whether troops ride in the back of a vehicle of `kind`: one they get out of by a door or a ramp there. A mortar
/// carrier takes nobody along, as it stays away from the fight.
fn carries(kind: u8) -> bool {
    let def = vehicle_def(kind);
    !lobs(kind) && def.exit.is_some() && def.seats > 2 && gunner_seat(kind).is_some()
}

/// Whether whoever has seat `index` of a vehicle of `kind` only rides along: they neither drive it nor work its gun, which an RG-32 has a back seat for.
fn along_for_the_ride(kind: u8, index: usize) -> bool {
    index != DRIVER && index != gunner_seat(kind).unwrap_or(GUNNER)
}

/// What the troop in seat `index` of a carrier or a helicopter carries: the first of them a Carl Gustaf, and the second a K98 where `k98` says so.
fn rifles(index: usize, k98: bool) -> Kit {
    match index {
        2 => Kit::AntiTank,
        3 if k98 => Kit::K98,
        _ => Kit::Rifle,
    }
}

/// The posts of the crew of vehicle `unit`, and of the troops who ride in it if any do, for one parked at `spot` facing `yaw`: they are beside
/// it, clear of its hull. `number` tells it from the others of its kind.
fn crewed(unit: &Unit, index: usize, number: usize, spot: [f32; 2], yaw: f32) -> (Vec<Post>, Vec<Post>) {
    let medic = unit.kind == KIND_BV206;
    let name = if medic { "Ambulance" } else { vehicle_def(unit.kind).name };
    let (sin, cos) = yaw.sin_cos();
    let home = |back: f32| [spot[0] + cos * 3.6 + sin * back, spot[1] - sin * 3.6 + cos * back];
    let post = |what: &str, seat: usize| Post { medic, kit: if medic { Kit::Bandages } else { Kit::Rifle }, ..Post::new(format!("{name} {number} {what}"), home(1.5 * seat as f32), Some((index, seat))) };
    let gunner = Post { home: home(1.5), ..post(if medic { "medic" } else { "gunner" }, gunner_seat(unit.kind).unwrap_or(1)) };
    let troops = if unit.troops { (0..vehicle_def(unit.kind).seats).filter(|&seat| along_for_the_ride(unit.kind, seat)).map(|seat| Post { kit: rifles(seat, number.is_multiple_of(2)), ..post("rifle", seat) }).collect() } else { Vec::new() };
    (vec![post("driver", DRIVER), gunner], troops)
}

/// A time from `least` to `most` seconds, in ticks.
fn between(rng: &mut crate::rng::Rng, [least, most]: [f32; 2]) -> u32 {
    ((least + (most - least) * rng.next_f64() as f32) * TICK_RATE as f32) as u32
}

impl Army {
    /// How many soldiers it is, crews and all.
    pub fn soldiers(&self) -> usize {
        self.platoons.iter().flatten().map(|&kind| if carries(kind) { vehicle_def(kind).seats } else { 2 }).sum::<usize>() + self.planes + self.infantry + self.drones + 2 * self.ambulances + self.helicopters * vehicle_def(KIND_HUEY).seats
    }
}

/// What a soldier carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kit {
    Rifle,
    /// A K98 in place of the AK5.
    K98,
    /// A Carl Gustaf beside the rifle.
    AntiTank,
    Marksman,
    Shotgun,
    Drones,
    Bandages,
}

impl Kit {
    fn hotbar(self) -> [shared::protocol::ItemSlot; shared::items::HOTBAR_SLOTS] {
        match self {
            Kit::Rifle => rifle_hotbar(),
            Kit::K98 => k98_hotbar(),
            Kit::AntiTank => anti_tank_hotbar(),
            Kit::Marksman => marksman_hotbar(),
            Kit::Shotgun => shotgun_hotbar(),
            Kit::Drones => starting_hotbar(),
            Kit::Bandages => medic_hotbar(),
        }
    }
}

/// What a side is doing, for how fast its bots and vehicles come back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Posture {
    /// Two thirds go on and a third hold what was taken last.
    Even,
    /// Everyone goes on, and what is lost is made good at once.
    Offensive,
    /// The other side is on the offensive: half hold what was taken last.
    Defensive,
    /// Every point lost, and not on the offensive: everyone holds the base, and what is lost is slow to come back.
    AtBay,
    /// On a front, where what is lost comes back at the airfield, a long way from the fighting.
    Front,
}

impl Posture {
    /// How long a fallen bot is out of it, seconds.
    fn soldier_back(self) -> u32 {
        match self {
            Posture::Even => 10,
            Posture::Offensive => 6,
            Posture::Defensive => 16,
            Posture::AtBay => 40,
            Posture::Front => 25,
        }
    }

    /// How long a vehicle is, seconds: at least the time its wreck burns.
    fn vehicle_back(self) -> u32 {
        match self {
            Posture::Even => 30,
            Posture::Offensive => 12,
            Posture::Defensive => 45,
            Posture::AtBay => 75,
            Posture::Front => 60,
        }
    }

    /// How good a shot its soldiers are: those who attack have the heart for it.
    fn skill(self) -> f32 {
        match self {
            Posture::Even | Posture::Front => 0.45,
            Posture::Offensive => 0.65,
            Posture::Defensive | Posture::AtBay => 0.3,
        }
    }

    /// How long a platoon waits for the last of its vehicles before it goes without, seconds.
    fn makes_ready(self) -> u32 {
        match self {
            Posture::Even | Posture::Front => 30,
            Posture::Offensive => 15,
            Posture::Defensive => 40,
            Posture::AtBay => 60,
        }
    }

    /// How often soldiers on foot who have come back set out, seconds, at least and at most.
    fn forms_up(self) -> [f32; 2] {
        match self {
            Posture::Offensive => [22.0, 32.0],
            _ => [35.0, 55.0],
        }
    }
}

/// How long a crew waits at the base for its vehicle, or a driver for its gunner, seconds.
const WAIT: u32 = 45;
/// Within this of its vehicle a crewman climbs in, metres, and from this far it walks back to it.
const BESIDE: f32 = 50.0;
const WALK_BACK: f32 = 600.0;
/// Further than this from their vehicle, metres, the crew of one that has been taken home to an airfield are taken along, once nobody is near enough to see them go.
const LONG_WALK: f32 = 400.0;
const SEEN_FROM: f32 = 200.0;
const WAIT_FOR_GUNNER: u32 = 12;
/// How long a vehicle may stand empty away from the base before it is taken home, seconds, and how
/// far from any player it must be, metres.
const ABANDONED: u32 = 20;
const UNSEEN: f32 = 60.0;
/// Everyone is told how the front stands, and where the enemy has been seen, every this many ticks.
const TOLD_EVERY: u32 = TICK_RATE / 2;
/// The orders are gone over every this many ticks.
const EVERY: u32 = 30;
/// Within this of the base a vehicle, or a soldier, counts as there, metres past its edge.
const HOME: f32 = 25.0;
/// Nobody takes the seat of a crewman who is on foot within so many metres of the vehicle: they are about to climb back in.
const CLIMBS_BACK: f32 = 40.0;
/// The troops get out once their carrier has stopped, or as good as, m/s.
const DISMOUNT: f32 = 2.0;
/// How far apart the points of a route are, metres: driven, and on foot, where each leg is searched.
const LEG: f32 = 12.0;
const LEG_ON_FOOT: f32 = 36.0;
/// How far apart vehicles, and soldiers, are set out in the base, metres.
const PARKING: f32 = 9.0;
/// How far a helicopter in the base keeps from every other vehicle there, metres, so that it can take off between them, how far from
/// the edge of a road, and how far soldiers on foot start from it.
const PAD: f32 = 16.0;
const PAD_VERGE: f32 = 7.0;
const PAD_ON_FOOT: f32 = 10.5;
/// How far the rocket launcher and the jeep in the base keep from the edge of a road, metres: about half the launcher's length.
const LAUNCHER_VERGE: f32 = 4.0;
/// A platoon stands together in the base, and this far from the next, metres, where there is room.
const BETWEEN: f32 = 30.0;
const RANKS: f32 = 3.0;
/// How far past the edge of a point enemies keep a side's losses from coming back there, metres.
const TOO_HOT: f32 = 30.0;
/// How much room a vehicle needs to come back, metres from the next vehicle and from anyone on foot.
const CLEAR_OF_VEHICLES: f32 = 8.0;
const CLEAR_OF_PEOPLE: f32 = 5.0;
/// The first offensive starts this long into the battle, one lasts this long, and it is this long from
/// the end of one to the start of the next, seconds, at least and at most. Two equal armies that
/// both went forward all the time would stand at the same point all day.
const FIRST_OFFENSIVE: f32 = 200.0;
const OFFENSIVE: [f32; 2] = [270.0, 340.0];
/// A point taken on the offensive keeps it going for at least this long more, seconds, so that it can roll on.
const ROLLS_ON: f32 = 200.0;
const LULL: [f32; 2] = [15.0, 35.0];
/// How often the side that did not have the last offensive has the next.
const TURNS: f64 = 0.65;
/// Those who have come back form up where they did and set out together, for this long at a time, seconds:
/// one by one they would be shot one by one.
const SETS_OUT: f32 = 8.0;
/// Planes start this high over the ground at this speed, metres and m/s.
const SENT_UP_AT: (f32, f32) = (80.0, 42.0);
/// The ground made ready for walking round each place before it starts, metres past its edge, and that made ready for
/// driving a little at a time in its first minute.
const PREPARED: f32 = 50.0;
const PLANNED: f32 = 200.0;
/// How far from the edge of a road vehicles park, metres, so that others get past, and how much room they have round them.
const VERGE: f32 = 2.5;
const TURNS_ROUND: f32 = 4.0;
/// The lane cleared of trees for the Spitfire to take off along, from where it stands towards the enemy's
/// base, metres: it needs about 80 m to leave the ground, and the rest to climb over what stands past the end.
const LANE_WIDTH: f32 = 30.0;
const LANE_LENGTH: f32 = 200.0;

/// A vehicle of an army.
struct Unit {
    vid: u32,
    kind: u8,
    /// Ticks it has stood empty away from the base, and until it may set out again.
    empty: u32,
    held: u32,
    /// Ticks its driver has waited for a gunner.
    waited: u32,
    /// Whether it is out with its platoon, rather than at the rally or on its way back there as a wreck.
    out: bool,
    /// Whether its crew have left it for good where it stands: it goes nowhere from there.
    left: bool,
    /// Where in the platoon's line it is to stand.
    spot: Option<[f32; 2]>,
    /// Who was at its wheel when it was last told the way.
    wheel: Option<u32>,
    /// Ticks it has stood still, and where it was at the last look.
    still: u32,
    was: [f32; 2],
    /// Ticks it has got nowhere on its way, however much it rocks to and fro, and where it was when it last did.
    nowhere: u32,
    got_to: [f32; 2],
    /// Ticks it still waits for its troops to climb in, and to get out.
    boards: u32,
    unloads: u32,
    /// Whom it is out to fetch, if it is an ambulance, and whom it has just given up.
    fetch: Option<aid::Fetch>,
    gave_up: Option<(u32, u32)>,
    /// What it is about, if it is a helicopter; on a front the place it is to set a team down by, by its number in [`Battle::places`],
    /// and where it has set one down.
    lift: Option<lift::Lift>,
    raids: Option<usize>,
    set_down: Option<[f32; 2]>,
    /// Whether troops ride in the back of it.
    troops: bool,
    /// Its stand at the airfield of its side, by its number in `airfield::STANDS`, if it is an aircraft of a front.
    stand: Option<usize>,
    /// Whether it came by parachute ([`airdrop`]): lost, it does not come back, and nobody takes it home.
    dropped: bool,
}

impl Unit {
    fn new(vid: u32, kind: u8) -> Self {
        let lift = vehicle_def(kind).spec.rotor.is_some().then_some(lift::Lift::Boards);
        Self { vid, kind, empty: 0, held: 0, waited: 0, out: false, left: false, spot: None, wheel: None, still: 0, was: [0.0; 2], nowhere: 0, got_to: [0.0; 2], boards: 0, unloads: 0, fetch: None, gave_up: None, lift, raids: None, set_down: None, troops: carries(kind), stand: None, dropped: false }
    }

    fn flies(&self) -> bool {
        vehicle_def(self.kind).body.flies
    }

    /// Whether it is a helicopter, which takes off from where it stands with its crew and a squad aboard. A plane is sent up in the air.
    fn hovers(&self) -> bool {
        self.lift.is_some()
    }

    /// Whether whoever has seat `index` is one of the troops it takes along, who fight on foot once they are out.
    fn takes_along(&self, index: usize) -> bool {
        along_for_the_ride(self.kind, index) && (self.troops || self.hovers())
    }

    /// Whether it belongs in the base and comes back there alone, wherever the front is: a plane or a helicopter, which needs the room
    /// to take off, the rocket launcher, which reaches the front from there, and the jeep, which people fetch there.
    fn based(&self) -> bool {
        self.flies() || matches!(self.kind, KIND_HIMARS | KIND_ARMY_JEEP)
    }
}

/// One of the places in an army that a bot fills while no person does.
struct Post {
    name: String,
    home: [f32; 2],
    /// The unit it belongs to, and its seat there.
    unit: Option<(usize, usize)>,
    /// Its place in a squad, for one who fights on foot.
    member: Option<squad::Member>,
    /// Who fills it.
    bot: Option<u32>,
    /// The place it was last sent to, and whether by vehicle, until it needs sending again.
    sent: Option<(Place, bool)>,
    /// Ticks it has waited at the base for its vehicle.
    waited: u32,
    /// Whether its man fell in the enemy's offensive that is on.
    fell: bool,
    /// Whether its man rides in the back of the carrier, rather than fighting on foot.
    rides: bool,
    /// What its man carries.
    kit: Kit,
    /// Whether its man is a drone operator.
    operator: bool,
    /// Whether its man is of the crew of an ambulance.
    medic: bool,
    /// Ticks since its man went off to the ambulance, while he is there or on his way, and until he may go again.
    care: Option<u32>,
    cared: u32,
    /// The garrison of a front its man is of, for one who has no vehicle there.
    garrison: Option<usize>,
    /// Where its man is to be all the while, for a guard of the airfield or an officer: one place, or a round of them.
    beat: Vec<[f32; 2]>,
    /// The officer who has it, by their number in `ranks::OFFICERS`: nobody takes their place once they have fallen.
    officer: Option<usize>,
    /// Whether its man came by parachute ([`airdrop`]), or is to: nobody takes his place, once he has fallen or before.
    dropped: bool,
}

impl Post {
    fn new(name: String, home: [f32; 2], unit: Option<(usize, usize)>) -> Self {
        Self { name, home, unit, member: None, bot: None, sent: None, waited: 0, fell: false, rides: true, kit: Kit::Rifle, operator: false, medic: false, care: None, cared: 0, garrison: None, beat: Vec::new(), officer: None, dropped: false }
    }
}

pub struct Director {
    army: Army,
    roads: Graph,
    units: [Vec<Unit>; 2],
    platoons: [Vec<Platoon>; 2],
    /// The first are filled first.
    posts: [Vec<Post>; 2],
    /// Where each side's losses come back: the furthest place it holds with no enemy near.
    rally: [Place; 2],
    /// The side on the offensive, if one is, the side that was last, and the ticks until that changes.
    offensive: Option<usize>,
    /// Which sides have only their base left.
    at_bay: [bool; 2],
    last: usize,
    turn: u32,
    /// Ticks until each side's next wave of soldiers on foot has set out, and until its next platoon may.
    wave: [u32; 2],
    gate: [u32; 2],
    /// Which way round each side's first platoon to go round a place goes, by chance, drawn anew as the front moves.
    first_wing: [platoon::Wing; 2],
    /// Where vehicles can stand in each place without being in the way: the middle of the place, and the ground there.
    parking: Vec<([f32; 2], Vec<[f32; 2]>)>,
    /// What only a front has.
    front: Option<Front>,
    /// How far each side's air drop has come, and how long the battle has gone on, ticks.
    drops: [airdrop::State; 2],
    fought: u32,
}

pub(super) fn far(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Where player or vehicle `id` is on the map.
pub(super) fn flat(world: &World, id: u32) -> Option<[f32; 2]> {
    let at = world.physics.car_pose(id).map(|pose| pose.position).or_else(|| position_of(world, id))?;
    Some([at[0], at[2]])
}

/// `spot` on the ground there.
pub(super) fn on_ground(world: &World, [x, z]: [f32; 2]) -> [f32; 3] {
    [x, world.map.ground.height_at(x, z), z]
}

/// Where vehicle `vid` stands, on the ground or on a bridge.
pub(crate) fn stands_on(world: &World, vid: u32) -> Option<[f32; 3]> {
    const UNDER: f32 = 4.0;
    let [x, y, z] = world.physics.car_pose(vid)?.position;
    Some([x, world.physics.cast_ray_static([x, y, z], [0.0, -1.0, 0.0], UNDER).map_or(world.map.ground.height_at(x, z), |fall| y - fall), z])
}

/// Open ground in the circle, a grid of `step` metres, nearest its middle first.
pub(super) fn spots(world: &World, place: &Place, step: f32) -> Vec<[f32; 2]> {
    let n = (place.radius / step).floor() as i32;
    let mut found: Vec<[f32; 2]> = (-n..=n)
        .flat_map(|i| (-n..=n).map(move |j| [i as f32 * step, j as f32 * step]))
        .map(|[x, z]| [place.at[0] + x, place.at[1] + z])
        .filter(|&spot| place.holds(spot) && spawn_usable(world, spot.map(to_cm)))
        .collect();
    found.sort_by(|&a, &b| far(a, place.at).total_cmp(&far(b, place.at)));
    found
}

/// How far apart the places tried for a flagpole are, metres.
const POLES: f32 = 4.0;
/// How far a flagpole keeps from the edge of a road, and from an army's vehicle, metres.
const POLE_VERGE: f32 = 2.0;
const POLE_PARKED: f32 = 7.0;
/// How far it keeps from the crown of a tree as tall as its flag hangs, metres: the flag's length and a little.
const POLE_CROWN: f32 = 4.0;
const POLE_TREE: f32 = 4.0;

/// A tree: where it stands, how far its crown reaches and how tall it is, metres.
type Tree = ([f32; 2], f32, f32);

/// The trees that stand within `reach` metres of `from`, by the edge of their crowns.
fn trees(world: &World, from: [f32; 2], reach: f32) -> Vec<Tree> {
    let standing = |index: usize| !world.map.tree_ids.get(index).is_some_and(|&id| world.felled.contains(&Obj::Tree(id)));
    // A world has very many, nearly all of them far off: this settles most.
    let beside = |at: [f32; 2], crown: f32| (at[0] - from[0]).abs() < reach + crown && (at[1] - from[1]).abs() < reach + crown;
    let size = |tree: &shared::world::Tree| ([tree.x, tree.z].map(|v| v as f32 / 100.0), tree.crown as f32 / 100.0, tree.height as f32 / 100.0);
    world.map.trees.iter().enumerate().map(|(index, tree)| (index, size(tree))).filter(|&(index, (at, crown, _))| beside(at, crown) && far(at, from) < reach + crown && standing(index)).map(|(_, tree)| tree).collect()
}

/// Where the flagpole of `place` stands: the open ground nearest its middle that is beside the roads and clear of
/// the armies' vehicles, and of trees that would hide its flag; failing that among the trees, or on any open
/// ground there.
pub(super) fn pole(world: &World, place: &Place) -> [f32; 2] {
    let parked: Vec<[f32; 2]> = world.entities.all::<Enlisted>().filter_map(|(vid, _)| flat(world, vid)).collect();
    let open = spots(world, place, POLES);
    let clear = |spot: &&[f32; 2]| off_roads(&world.map, **spot) > POLE_VERGE && parked.iter().all(|&at| far(at, **spot) > POLE_PARKED);
    let trees = trees(world, place.at, place.radius + POLE_CROWN);
    let seen = |spot: &&[f32; 2]| clear(spot) && trees.iter().filter(|&&(.., height)| height > POLE_TREE).all(|&(at, crown, _)| far(at, **spot) > crown + POLE_CROWN);
    open.iter().find(seen).or_else(|| open.iter().find(clear)).or(open.first()).copied().unwrap_or(place.at)
}

/// How far `at` is from the edge of the nearest road or path, metres: less than 0 on one.
pub(super) fn off_roads(map: &WorldFile, at: [f32; 2]) -> f32 {
    legs(map).map(|leg| leg.off(at)).fold(f32::INFINITY, f32::min)
}

/// A straight piece of a road or path: its ends, and half its width, metres.
struct Leg {
    ends: [[f32; 2]; 2],
    half: f32,
}

impl Leg {
    /// How far `at` is from its edge, metres: less than 0 on it.
    fn off(&self, at: [f32; 2]) -> f32 {
        let [a, b] = self.ends;
        let along = [b[0] - a[0], b[1] - a[1]];
        let length = (along[0] * along[0] + along[1] * along[1]).max(1e-6);
        let t = (((at[0] - a[0]) * along[0] + (at[1] - a[1]) * along[1]) / length).clamp(0.0, 1.0);
        far(at, [a[0] + along[0] * t, a[1] + along[1] * t]) - self.half
    }
}

fn legs(map: &WorldFile) -> impl Iterator<Item = Leg> {
    map.roads.iter().flat_map(|road| road.points.windows(2).map(|ends| Leg { ends: [ends[0], ends[1]].map(|p| p.map(|v| v as f32 / 100.0)), half: road.width as f32 / 200.0 }))
}

/// Where vehicles can stand in the circle without being in the way of those on its roads, with room to turn, nearest its middle first; or
/// anywhere open if there is hardly such ground.
fn parking(world: &mut World, place: &Place) -> Vec<[f32; 2]> {
    let open = spots(world, place, PARKING);
    let near: Vec<Leg> = legs(&world.map).filter(|leg| leg.off(place.at) < place.radius + VERGE).collect();
    let World { tracks, physics, map, .. } = world;
    let beside: Vec<[f32; 2]> = open.iter().copied().filter(|&spot| near.iter().all(|leg| leg.off(spot) > VERGE) && tracks.room(physics, map, spot, TURNS_ROUND)).collect();
    if beside.len() * 3 > open.len() { beside } else { open }
}

/// Whether `at` is in the lane a plane standing at `from`, facing `yaw`, takes off along.
fn in_lane(from: [f32; 2], yaw: f32, at: [f32; 2]) -> bool {
    let (sin, cos) = yaw.sin_cos();
    let [x, z] = [at[0] - from[0], at[1] - from[1]];
    // Yaw 0 faces -Z.
    let (ahead, aside) = (-x * sin - z * cos, x * cos - z * sin);
    (0.0..=LANE_LENGTH).contains(&ahead) && aside.abs() <= LANE_WIDTH / 2.0
}

/// The `n`-th of many places to stand in the circle, spread through it.
fn stand(world: &World, place: &Place, n: usize) -> [f32; 2] {
    // The golden angle, which never lines two up.
    let turn = |k: usize| k as f32 * 2.399_963;
    (n..n + 24)
        .map(|k| {
            let out = place.radius * 0.75 * ((k % 24) as f32 / 24.0).sqrt();
            [place.at[0] + out * turn(k).cos(), place.at[1] + out * turn(k).sin()]
        })
        .find(|&spot| spawn_usable(world, spot.map(to_cm)))
        .unwrap_or(place.at)
}

impl Director {
    /// Brings the armies of `battle` on.
    pub fn muster(game: &mut Game, battle: &Battle, army: Army) -> Self {
        let front = Front::between(&mut game.world, battle);
        // The bases are open ground, so that planes can take off and vehicles find room. An airfield is as it was built.
        if front.is_none() {
            game.world.clear_trees(|foot| battle.bases.iter().any(|base| base.holds(foot)));
        }
        for place in battle.bases.iter().chain(&battle.points) {
            game.world.nav.prepare(&game.world.physics, &game.world.map, place.at, place.radius + PREPARED);
            game.world.tracks.plan(place.at, place.radius + PLANNED);
        }
        // They drive off the ground of the bases at once.
        for base in &battle.bases {
            game.world.tracks.prepare(&game.world.physics, &game.world.map, base.at, base.radius);
        }
        let mut parking: Vec<([f32; 2], Vec<[f32; 2]>)> = battle.bases.iter().chain(&battle.points).map(|place| (place.at, parking(&mut game.world, place))).collect();
        let mut rally = battle.bases.clone();
        if let Some(front) = &front {
            // Not on a slope, where there is other ground.
            for (_, ground) in &mut parking {
                let level: Vec<[f32; 2]> = ground.iter().copied().filter(|&spot| front.country.level(&game.world.map.ground, spot)).collect();
                if level.len() * 3 > ground.len() {
                    *ground = level;
                }
            }
            rally = [0, 1].map(|side| front.yard(battle, side));
            parking.extend([0, 1].map(|side| (rally[side].at, front.places(side))));
        }
        let mut director = Self { army, roads: road_graph(&game.world), units: [Vec::new(), Vec::new()], platoons: [Vec::new(), Vec::new()], posts: [Vec::new(), Vec::new()], rally, offensive: None, at_bay: [false; 2], last: usize::from(game.world.rng.next_f64() < 0.5), turn: (FIRST_OFFENSIVE * TICK_RATE as f32) as u32, wave: [(SETS_OUT * TICK_RATE as f32) as u32; 2], gate: [0; 2], first_wing: [platoon::Wing::Left; 2], parking, front, drops: Default::default(), fought: 0 };
        director.draw_wings(&mut game.world);
        for side in [0, 1] {
            if director.front.is_some() { director.enlist_front(game, battle, side) } else { director.enlist(game, battle, side) }
        }
        director.fill(game);
        // They start in their vehicles, but for the pilots of a line, who are sent up as they are told where to go.
        for side in [0, 1] {
            for post in &director.posts[side] {
                if let (Some(id), Some((unit, index))) = (post.bot, post.unit)
                    && (!director.units[side][unit].flies() || director.units[side][unit].hovers() || director.front.is_some())
                {
                    let vid = director.units[side][unit].vid;
                    seat(&mut game.world, id, vid, index);
                    if let Some(mut bot) = game.world.entities.get_mut::<Bot>(id) {
                        bot.crew = Some(Crew { vehicle: vid, seat: index });
                    }
                }
            }
        }
        director
    }

    /// Parks `side`'s vehicles in its base and lists its posts.
    fn enlist(&mut self, game: &mut Game, battle: &Battle, side: usize) {
        let base = &battle.bases[side];
        let (enemy, team) = (battle.bases[1 - side].at, SIDES[side]);
        let yaw = (-(enemy[0] - base.at[0])).atan2(-(enemy[1] - base.at[1]));
        let mut ground = self.parking(base).to_vec();
        let mut stood: Vec<[f32; 2]> = Vec::new();
        // The helicopters' ground is set aside before anything else takes it: at the back, out of the way of those who set out.
        let mut pads: Vec<[f32; 2]> = Vec::new();
        let mut back = ground.clone();
        back.sort_by(|a, b| far(*b, enemy).total_cmp(&far(*a, enemy)));
        for _ in 0..self.army.helicopters {
            let free = |spot: &[f32; 2]| pads.iter().all(|&at| far(at, *spot) > 2.0 * PAD) && off_roads(&game.world.map, *spot) > PAD_VERGE && lift::room(&game.world, 0, *spot);
            let Some(pad) = back.iter().copied().find(free) else {
                tracing::warn!(side, "no room in the base for every helicopter");
                break;
            };
            ground.retain(|&spot| far(spot, pad) > PAD);
            pads.push(pad);
        }
        let (mut crews, mut troops) = (Vec::new(), Vec::new());
        let mut numbers = std::collections::HashMap::new();
        // An ambulance is a platoon by itself, after the others, whose orders go by where they are in the list.
        let ambulances = std::iter::repeat_n(vec![KIND_BV206], self.army.ambulances);
        for kinds in self.army.platoons.clone().into_iter().chain(ambulances) {
            // The nearest ground to the middle that is clear of the platoons before, and the rest round it.
            let middle = ground.iter().copied().find(|&spot| stood.iter().all(|&at| far(at, spot) > BETWEEN)).or(ground.first().copied()).unwrap_or(base.at);
            let mut units = Vec::new();
            for kind in kinds {
                ground.sort_by(|&a, &b| far(a, middle).total_cmp(&far(b, middle)));
                let Some((vid, spot)) = ground.iter().find_map(|&spot| Some((park(&mut game.world, kind, spot, yaw)?, spot))) else {
                    tracing::warn!(side, name = vehicle_def(kind).name, "no room in the base for every vehicle");
                    continue;
                };
                ground.retain(|&other| far(other, spot) > PARKING * 0.9);
                game.world.entities.insert(vid, Enlisted(team));
                stood.push(spot);
                let unit = Unit::new(vid, kind);
                let number = numbers.entry(kind).or_insert(0);
                *number += 1;
                let (crew, riders) = crewed(&unit, self.units[side].len(), *number, spot, yaw);
                crews.extend(crew);
                troops.extend(riders);
                units.push(self.units[side].len());
                self.units[side].push(unit);
            }
            self.platoons[side].push(Platoon::new(units));
            // Back to the nearest to the middle of the base first.
            ground.sort_by(|&a, &b| far(a, base.at).total_cmp(&far(b, base.at)));
        }
        let mut ground = ground.into_iter();
        let mut pilots = Vec::new();
        let mut runway = base.at;
        for n in 0..=self.army.planes {
            // The last is a Spitfire for whoever wants to fly it, and has no post.
            let kind = if n < self.army.planes { KIND_PLANE } else { KIND_SPITFIRE };
            let clear = |spot: &[f32; 2]| kind != KIND_SPITFIRE || pads.iter().all(|&pad| !in_lane(*spot, yaw, pad));
            let Some((vid, spot)) = ground.by_ref().filter(clear).find_map(|spot| Some((park(&mut game.world, kind, spot, yaw)?, spot))) else { break };
            game.world.entities.insert(vid, Enlisted(team));
            stood.push(spot);
            if n == self.army.planes {
                runway = spot;
            }
            if n < self.army.planes {
                pilots.push(Post::new(format!("Pilot {}", n + 1), stand(&game.world, base, n), Some((self.units[side].len(), DRIVER))));
            }
            self.units[side].push(Unit::new(vid, kind));
        }
        game.world.clear_trees(|foot| in_lane(runway, yaw, foot));
        for (n, &pad) in pads.iter().enumerate() {
            let Some(vid) = park(&mut game.world, KIND_HUEY, pad, yaw) else { continue };
            game.world.entities.insert(vid, Enlisted(team));
            let unit = self.units[side].len();
            self.units[side].push(Unit::new(vid, KIND_HUEY));
            let post = |what: &str, index: usize| Post { kit: rifles(index, true), ..Post::new(format!("{} {} {what}", vehicle_def(KIND_HUEY).name, n + 1), stand(&game.world, base, n + index), Some((unit, index))) };
            pilots.extend([post("pilot", DRIVER), post("gunner", gunner_seat(KIND_HUEY).unwrap_or(1))]);
            troops.extend((2..vehicle_def(KIND_HUEY).seats).map(|index| post("rifle", index)));
        }
        // A rocket launcher and a jeep for whoever wants them, which have no post either. They stand furthest back, off
        // the roads, since nobody moves them out of the way of those who set out.
        let mut back: Vec<[f32; 2]> = ground.filter(|&spot| off_roads(&game.world.map, spot) > LAUNCHER_VERGE).collect();
        back.sort_by(|a, b| far(*b, enemy).total_cmp(&far(*a, enemy)));
        let mut back = back.into_iter();
        for kind in [KIND_HIMARS, KIND_ARMY_JEEP] {
            let Some((vid, spot)) = back.by_ref().find_map(|spot| Some((park(&mut game.world, kind, spot, yaw)?, spot))) else {
                tracing::warn!(side, kind = vehicle_def(kind).name, "no room in the base");
                continue;
            };
            game.world.entities.insert(vid, Enlisted(team));
            stood.push(spot);
            self.units[side].push(Unit::new(vid, kind));
        }
        let clear: Vec<[f32; 2]> = spots(&game.world, base, RANKS).into_iter().filter(|&spot| stood.iter().all(|&at| far(at, spot) > 6.0) && pads.iter().all(|&at| far(at, spot) > PAD_ON_FOOT)).take(self.army.infantry + self.army.drones).collect();
        let mut clear = clear.into_iter();
        let operators: Vec<Post> = clear.by_ref().take(self.army.drones).enumerate().map(|(n, home)| Post { operator: true, kit: Kit::Drones, ..Post::new(format!("Drone operator {}", n + 1), home, None) }).collect();
        let foot = clear.enumerate().map(|(n, home)| Post { kit: rifles(2 + n % FOOT_SQUAD, true), ..Post::new(format!("Rifleman {}", n + 1), home, None) });
        self.posts[side] = crews.into_iter().chain(pilots).chain(troops).chain(operators).chain(foot).collect();
        squad::muster(&mut self.posts[side], &self.units[side]);
        tracing::info!(side, vehicles = self.units[side].len(), soldiers = self.posts[side].len(), "army mustered");
    }

    /// Where vehicles can stand in `place` without being in the way, nearest its middle first.
    fn parking(&self, place: &Place) -> &[[f32; 2]] {
        self.parking.iter().find(|(at, _)| *at == place.at).map_or(&[], |(_, ground)| ground)
    }

    /// Keeps each side at strength: bots in the first posts, as many as there are more posts than people.
    fn fill(&mut self, game: &mut Game) {
        for side in [0, 1] {
            let people = game.world.entities.ids::<With<Player>>().into_iter().filter(|&id| human(&game.world, id) && game.world.entities.get::<Player>(id).is_some_and(|player| player.team == SIDES[side])).count();
            // Those who came by parachute stand last, and are nobody's to replace.
            let bots = self.posts[side].iter().filter(|post| !post.dropped).count().saturating_sub(people);
            let mut posts = std::mem::take(&mut self.posts[side]);
            for (n, post) in posts.iter_mut().enumerate() {
                if post.bot.is_some_and(|id| !game.world.entities.has::<Bot>(id)) {
                    post.bot = None;
                }
                match post.bot {
                    Some(id) if n >= bots && !post.dropped => {
                        game.remove_bot(id);
                        post.bot = None;
                    }
                    None if n < bots => self.come_on(game, side, post),
                    _ => {}
                }
            }
            self.posts[side] = posts;
        }
    }

    /// Brings on a bot for `post` of `side`.
    fn come_on(&self, game: &mut Game, side: usize, post: &mut Post) {
        let Some(id) = game.add_bot_as(post.name.clone(), post.home, SIDES[side], vec![post.home]) else { return };
        if let Some(mut respawn) = game.world.entities.get_mut::<Respawn>(id) {
            respawn.delay = self.posture(side).soldier_back() * TICK_RATE;
        }
        if let Some(mut bot) = game.world.entities.get_mut::<Bot>(id) {
            // One with rounds to walk takes their time over them.
            (bot.march, bot.aim.skill, bot.operator, bot.medic) = (post.beat.len() < 2, self.posture(side).skill(), post.operator.then(Default::default), post.medic);
        }
        if post.officer.is_some() || post.dropped {
            // Nobody takes their place.
            game.world.entities.remove::<Respawn>(id);
        }
        if let Some(grade) = post.officer {
            game.world.entities.insert(id, Commander(grade));
        }
        if let Some(mut player) = game.world.entities.get_mut::<Player>(id) {
            let hotbar = post.kit.hotbar();
            (player.hands.hotbar, player.hands.loadout) = (hotbar, hotbar);
        }
        (post.bot, post.sent) = (Some(id), None);
    }

    /// One tick: the dead are counted, the front moves, and now and then everyone is told where to go.
    pub fn tick(&mut self, game: &mut Game) {
        let Some(mut battle) = game.world.battle.take() else { return };
        game.world.tracks.build_planned(&game.world.physics, &game.world.map);
        let mut earnings = merit::Earnings::default();
        for (side, grade) in merit::count(&mut game.world, &mut battle, &mut earnings) {
            self.beheaded(game, &battle, side, grade);
        }
        let before = (battle.held, battle.ended.is_some());
        let front = self.front.is_some();
        let feats = battle.step(counter(&game.world));
        merit::reward(&mut game.world, &battle, &feats, &mut earnings);
        earnings.pay(game);
        if let (false, Some((outcome, _))) = (before.1, battle.ended) {
            merit::settle(&mut game.world, outcome);
        }
        if feats.iter().any(|feat| feat.taken) || (battle.held, battle.ended.is_some()) != before {
            game.battle_news(&battle, &feats, &self.told(&game.world, &battle));
            let was = std::mem::replace(&mut self.at_bay, [0, 1].map(|side| battle.at_bay(side)));
            for side in [0, 1] {
                if was[side] || !self.at_bay[side] || battle.ended.is_some() {
                    continue;
                }
                let base = &battle.bases[side].name;
                self.call(1 - side, false, format!("{base} lies open: take it to win"));
                self.call(side, true, format!("{base} lies open: hold it"));
            }
            self.draw_wings(&mut game.world);
            self.steady(&mut game.world);
            if self.offensive.is_some_and(|side| battle.held[side] > before.0[side]) {
                self.turn = self.turn.max((ROLLS_ON * TICK_RATE as f32) as u32);
            }
        }
        if game.world.tick.is_multiple_of(TOLD_EVERY) {
            spotting::look(&mut game.world);
            game.send_front(&battle, &self.told(&game.world, &battle));
        }
        game.world.battle = Some(battle.clone());
        self.look_over(&mut game.world);
        if game.world.tick.is_multiple_of(EVERY) {
            self.fill(game);
            if front { self.plan(game, &battle) } else { self.turn(game, &battle) }
            for side in [0, 1] {
                self.command(&mut game.world, &battle, side);
                self.recover(&mut game.world, &battle, side);
                if front { self.man_aircraft(&mut game.world, side) } else { self.air(&mut game.world, &battle, side) }
                self.lift(&mut game.world, &battle, side);
                self.follow(game, &battle, side);
            }
        }
        for side in [0, 1] {
            if front {
                self.airdrop(game, &battle, side);
            }
            self.order(&mut game.world, &battle, side);
            // Each platoon on a tick of its own, since finding a way by road for all of them at once would be felt.
            for p in 0..self.platoons[side].len() {
                if game.world.tick % EVERY == ((2 * p + side) as u32 * 2 + 1) % EVERY && !self.in_the_air(&game.world, side, p) {
                    self.lead(&mut game.world, &battle, side, p);
                }
            }
        }
    }

    /// The planes: a pilot with a plane whole and on the ground there
    /// started in the air over it. None of them lands, and one that has come down whole is fetched home.
    fn air(&mut self, world: &mut World, battle: &Battle, side: usize) {
        let base = &battle.bases[side];
        let ahead = battle.target(side).at;
        for u in 0..self.units[side].len() {
            let unit = &mut self.units[side][u];
            if !unit.flies() || unit.hovers() || world.entities.dead(unit.vid) {
                continue;
            }
            let Some(pose) = world.physics.car_pose(unit.vid) else { continue };
            let Some(n) = self.posts[side].iter().position(|post| post.unit == Some((u, DRIVER))) else { continue };
            let Some(id) = self.posts[side][n].bot.filter(|&id| world.entities.alive(id)) else { continue };
            let aboard = world.entities.get::<Player>(id).is_some_and(|player| player.seat.is_some_and(|seat| seat.vehicle == unit.vid));
            // Down, but not wrecked: it will not get up again by itself.
            let down = aboard && vec3::length(pose.velocity) < 4.0;
            if aboard && !down {
                unit.waited = 0;
                if let Some(mut bot) = world.entities.get_mut::<Bot>(id).filter(|bot| bot.route.last() != Some(&ahead)) {
                    bot.route = vec![ahead];
                }
                continue;
            }
            if down {
                unit.waited += EVERY;
                if unit.waited < WAIT_FOR_GUNNER * TICK_RATE {
                    continue;
                }
                alight(world, id);
                if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
                    bot.crew = None;
                }
                take_home(world, unit.vid);
                unit.waited = 0;
                unit.held = Posture::Even.vehicle_back() * TICK_RATE;
            }
            let vacant = world.entities.get::<Seats>(unit.vid).is_some_and(Seats::vacant);
            if unit.held > 0 || !vacant {
                continue;
            }
            seat(world, id, unit.vid, DRIVER);
            let (dx, dz) = (ahead[0] - base.at[0], ahead[1] - base.at[1]);
            let (yaw, out) = ((-dx).atan2(-dz), dx.hypot(dz).max(1.0));
            // Side by side, so that those sent up at once do not meet.
            let aside = (u as f32 % 4.0 - 1.5) * 25.0;
            let (x, z) = (base.at[0] - dz / out * aside, base.at[1] + dx / out * aside);
            world.physics.set_car_dive(unit.vid, [x, world.map.ground.height_at(x, z) + SENT_UP_AT.0, z], yaw, 0.0, SENT_UP_AT.1);
            if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
                (bot.crew, bot.route, bot.sortie) = (Some(Crew { vehicle: unit.vid, seat: DRIVER }), vec![ahead], Default::default());
            }
        }
    }

    /// Draws which way round each side's first flanking platoon goes from now on.
    fn draw_wings(&mut self, world: &mut World) {
        self.first_wing = [0, 1].map(|_| if world.rng.next_f64() < 0.5 { platoon::Wing::Left } else { platoon::Wing::Right });
    }

    fn posture(&self, side: usize) -> Posture {
        match self.offensive {
            _ if self.front.is_some() => Posture::Front,
            Some(on) if on == side => Posture::Offensive,
            _ if self.at_bay[side] => Posture::AtBay,
            None => Posture::Even,
            Some(_) => Posture::Defensive,
        }
    }

    /// Everyone may go back to the front again, as it has moved or an offensive has started or ended; and
    /// how fast the losses come back, and how they shoot, is as it now stands.
    fn steady(&mut self, world: &mut World) {
        for side in [0, 1] {
            let (delay, skill) = (self.posture(side).soldier_back() * TICK_RATE, self.posture(side).skill());
            for platoon in &mut self.platoons[side] {
                platoon.fell = false;
            }
            for post in &mut self.posts[side] {
                post.fell = false;
                let Some(id) = post.bot else { continue };
                if let Some(mut respawn) = world.entities.get_mut::<Respawn>(id) {
                    respawn.delay = delay;
                }
                if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
                    bot.aim.skill = skill;
                }
            }
        }
    }

    /// Starts an offensive, or ends one, when it is time.
    fn turn(&mut self, game: &mut Game, battle: &Battle) {
        self.turn = self.turn.saturating_sub(EVERY);
        if self.turn > 0 {
            return;
        }
        self.offensive = match self.offensive {
            Some(_) => None,
            None => {
                self.last = if game.world.rng.next_f64() < TURNS { 1 - self.last } else { self.last };
                game.notice(NOTICE_SAY, &format!("{} goes on the offensive", battle.names[self.last]));
                Some(self.last)
            }
        };
        self.turn = between(&mut game.world.rng, if self.offensive.is_some() { OFFENSIVE } else { LULL });
        self.steady(&mut game.world);
    }

    /// Where `side`'s losses gather, and when those who have go: one place further back while it is on
    /// the defensive, since what comes back onto the point itself could never be driven off it.
    fn command(&mut self, world: &mut World, battle: &Battle, side: usize) {
        // Those of a front come back at their airfield, wherever it stands.
        if self.front.is_none() {
            let quiet = |place: &&Place| count(world, &Place { radius: place.radius + TOO_HOT, ..(*place).clone() })[1 - side] == 0;
            let held = battle.held[side];
            let points: Vec<&Place> = if side == 0 { battle.points[..held].iter().rev().collect() } else { battle.points[battle.points.len() - held..].iter().collect() };
            let skipped = usize::from(self.posture(side) == Posture::Defensive);
            self.rally[side] = points.into_iter().skip(skipped).find(quiet).unwrap_or(&battle.bases[side]).clone();
        }
        self.wave[side] = self.wave[side].saturating_sub(EVERY);
        if self.wave[side] == 0 {
            self.wave[side] = between(&mut world.rng, self.posture(side).forms_up());
        }
        self.gate[side] = self.gate[side].saturating_sub(EVERY);
    }

    /// Sees that vehicle `vid` comes back in its side's rally, on that of the `ground` there nothing stands on, as near `middle`, where its
    /// platoon gathers, as may be, and facing `nose` if they all face one way there.
    fn bring_back(world: &mut World, rally: &Place, ground: &[[f32; 2]], middle: [f32; 2], nose: Option<f32>, vid: u32) {
        let others = || world.entities.ids::<With<Vehicle>>().into_iter().filter(|&other| other != vid);
        // Another that is lost as well stands where it burns, and is to come back too.
        let comes_back = others().filter(|&other| world.entities.dead(other)).filter_map(|other| world.entities.get::<Vehicle>(other)).map(|vehicle| [vehicle.home.0[0], vehicle.home.0[2]]);
        let vehicles: Vec<[f32; 2]> = others().filter_map(|other| flat(world, other)).chain(comes_back).collect();
        let people: Vec<[f32; 2]> = world.entities.all::<Player>().filter(|(_, player)| player.seat.is_none()).map(|(_, player)| [player.character.position[0], player.character.position[2]]).collect();
        let clear = |spot: [f32; 2]| vehicles.iter().all(|&at| far(at, spot) > CLEAR_OF_VEHICLES) && people.iter().all(|&at| far(at, spot) > CLEAR_OF_PEOPLE);
        let Some((was, yaw)) = world.entities.get::<Vehicle>(vid).map(|vehicle| vehicle.home) else { return };
        if rally.holds([was[0], was[2]]) && clear([was[0], was[2]]) {
            return;
        }
        let free = ground.iter().copied().filter(|&spot| spawn_usable(world, spot.map(to_cm)) && clear(spot));
        let Some([x, z]) = free.min_by(|&a, &b| far(a, middle).total_cmp(&far(b, middle))) else { return };
        let over = was[1] - world.map.ground.height_at(was[0], was[2]);
        let home = ([x, world.map.ground.height_at(x, z) + over, z], nose.unwrap_or(yaw));
        world.entities.of_mut::<Vehicle>(vid).home = home;
    }

    /// Vehicles wrecked, or left standing by their crews: back at the rally, and held there a while. The fallen come
    /// back there too, or by their own vehicle where that stands out of the enemy's way: a driver whose
    /// gunner falls goes on, and need not turn back against the rest of the column.
    fn recover(&mut self, world: &mut World, battle: &Battle, side: usize) {
        let (rally, posture) = (self.rally[side].clone(), self.posture(side));
        let ground = self.parking(&rally).to_vec();
        let nose = self.front.as_ref().map(|front| front.nose(side));
        let middles: Vec<[f32; 2]> = (0..self.units[side].len()).map(|u| self.platoon_of(side, u).map_or(rally.at, |p| self.assembly(side, p))).collect();
        for (unit, middle) in self.units[side].iter_mut().zip(middles) {
            unit.held = unit.held.saturating_sub(EVERY);
            if unit.dropped {
                if world.entities.dead(unit.vid) || !world.entities.has::<Vehicle>(unit.vid) {
                    (unit.out, unit.left, unit.spot) = (false, true, None);
                }
                continue;
            }
            let Some(at) = flat(world, unit.vid) else { continue };
            if world.entities.dead(unit.vid) {
                // It is put back where it started once it has burnt out (`Vehicles`), and waits out the rest there.
                unit.held = posture.vehicle_back() * TICK_RATE - shared::consts::WRECK_TICKS;
                (unit.empty, unit.out, unit.left, unit.spot) = (0, false, false, None);
                if !unit.based() {
                    Self::bring_back(world, &rally, &ground, middle, nose, unit.vid);
                }
                continue;
            }
            let vacant = world.entities.get::<Seats>(unit.vid).is_some_and(Seats::vacant);
            let base = &battle.bases[side];
            if unit.based() && far(at, base.at) < base.radius + HOME {
                unit.empty = 0;
                continue;
            }
            if !vacant || far(at, rally.at) < rally.radius + HOME {
                unit.empty = 0;
                continue;
            }
            unit.empty += EVERY;
            let watched = world.entities.all::<Player>().any(|(id, player)| human(world, id) && far([player.character.position[0], player.character.position[2]], at) < UNSEEN);
            if unit.empty >= ABANDONED * TICK_RATE && !watched {
                if !unit.based() {
                    Self::bring_back(world, &rally, &ground, middle, nose, unit.vid);
                }
                take_home(world, unit.vid);
                (unit.empty, unit.out, unit.left, unit.spot) = (0, false, false, None);
            }
        }
        for n in 0..self.posts[side].len() {
            let post = &self.posts[side][n];
            let Some(id) = post.bot.filter(|&id| !post.dropped && !world.entities.alive(id)) else { continue };
            let fell = posture == Posture::Defensive;
            // The squad of a helicopter that is up goes on fighting on foot; the next one takes them along again.
            let up = post.unit.map(|(unit, _)| &self.units[side][unit]).filter(|unit| unit.hovers());
            let squad = post.unit.is_some_and(|(_, index)| up.is_some_and(|unit| unit.takes_along(index) && unit.lift != Some(lift::Lift::Boards)));
            let beside = post.unit.filter(|_| up.is_none()).and_then(|(unit, index)| {
                let vid = self.units[side][unit].vid;
                let (home, facing) = world.entities.get::<Vehicle>(vid)?.home;
                // Where it stands, out in the field too, or where it will be put back.
                let (at, yaw) = if world.entities.dead(vid) { (home, facing) } else { world.physics.car_pose(vid).map(|pose| (pose.position, pose.yaw()))? };
                let [x, _, z] = at;
                let (sin, cos) = yaw.sin_cos();
                let (out, back) = (3.6, 1.5 * index as f32);
                Some([x + cos * out + sin * back, z - sin * out + cos * back])
            });
            if let Some(front) = &self.front {
                // By their vehicle if that is home or on its way back there, and else by the barracks.
                let home = beside.filter(|&at| rally.holds(at) && spawn_usable(world, at.map(to_cm))).unwrap_or_else(|| front.barracks(side, n));
                if let Some(mut player) = world.entities.get_mut::<Player>(id) {
                    player.spawns = vec![home.map(to_cm)];
                }
                (self.posts[side][n].home, self.posts[side][n].rides) = (home, true);
                continue;
            }
            let rally = if !squad && post.unit.is_some_and(|(unit, _)| self.units[side][unit].flies()) { &battle.bases[side] } else { &rally };
            // Not on a point the side has lost since, nor in the enemy's sight.
            let quiet = |at: [f32; 2]| rally.holds(at) || count(world, &Place { name: String::new(), at, radius: 2.0 * TOO_HOT })[1 - side] == 0;
            let home = beside.filter(|&at| quiet(at) && spawn_usable(world, at.map(to_cm))).unwrap_or_else(|| stand(world, rally, n));
            if let Some(mut player) = world.entities.get_mut::<Player>(id) {
                player.spawns = vec![home.map(to_cm)];
            }
            (self.posts[side][n].home, self.posts[side][n].fell, self.posts[side][n].rides) = (home, fell, true);
        }
    }

    /// Where the `n`-th of `side`'s squads, or of its soldiers in none, without a vehicle is to be, going on or holding what was taken last. On the
    /// defensive those who `fell` make ready at the place behind, so that a point can be worn down.
    fn post_at(&self, battle: &Battle, side: usize, n: usize, fell: bool) -> Place {
        let holds = match self.posture(side) {
            // Nobody has told them where to go.
            Posture::Front => return self.rally[side].clone(),
            Posture::Even => n % 3 == 2,
            Posture::Offensive => false,
            Posture::Defensive => n.is_multiple_of(2),
            Posture::AtBay => return battle.bases[side].clone(),
        };
        if fell && self.posture(side) == Posture::Defensive {
            self.rally[side].clone()
        } else if holds && battle.held[side] > 0 {
            battle.front(side).clone()
        } else {
            battle.target(side).clone()
        }
    }

    /// Whether the man of `post` is one of the troops of a carrier that is no longer there for him to ride back in.
    fn on_their_own(&self, world: &World, side: usize, post: &Post) -> bool {
        let Some((unit, _)) = post.unit.filter(|&(unit, index)| self.units[side][unit].takes_along(index)) else { return false };
        let vid = self.units[side][unit].vid;
        let near = post.bot.and_then(|id| flat(world, id)).zip(flat(world, vid)).is_some_and(|(at, there)| far(at, there) < platoon::RIDES_ON);
        !near || world.entities.dead(vid) || disabled(world, vid)
    }

    fn order(&mut self, world: &mut World, battle: &Battle, side: usize) {
        let base = &self.rally[side].clone();
        let sets_out = (self.wave[side] as f32) <= SETS_OUT * TICK_RATE as f32;
        // A share of them each tick, since finding a way by road for all of them at once would be felt.
        for n in ((world.tick % EVERY) as usize..self.posts[side].len()).step_by(EVERY as usize) {
            if !self.posts[side][n].beat.is_empty() {
                self.stand_guard(world, side, n);
                continue;
            }
            // A crew without its vehicle, and the troops out of theirs, go where the platoon does.
            let post = &self.posts[side][n];
            let platoon = post.unit.and_then(|(unit, _)| self.platoon_of(side, unit));
            let hovers = post.unit.is_some_and(|(unit, _)| self.units[side][unit].hovers());
            let given_up = post.unit.is_some_and(|(unit, _)| self.given_up(world, battle, side, unit));
            let goal = match platoon {
                None if post.garrison.is_some() => post.garrison.and_then(|g| self.manned_by(battle, side, g)).unwrap_or(base).clone(),
                // Those a helicopter of a front has set down stay about there until it fetches them.
                None if hovers && self.front.is_some() => post.unit.and_then(|(unit, _)| self.set_down_at(side, unit)).unwrap_or_else(|| base.clone()),
                // The squad a helicopter has brought takes the place it was brought for.
                None if hovers && !post.fell && self.posture(side) != Posture::AtBay => battle.target(side).clone(),
                // Troops whose carrier is gone do not run all the way back with what is left of their platoon.
                Some(p) if !post.fell && !(self.platoons[side][p].state == platoon::State::FallingBack && self.on_their_own(world, side, post)) => self.platoons[side][p].place.clone().or_else(|| self.task(battle, side, p)).map_or_else(|| base.clone(), |(place, _)| place),
                _ => self.post_at(battle, side, post.member.map_or(n, |member| member.squad), post.fell),
            };
            let free = |index: usize| post.unit.is_some_and(|(unit, _)| self.seat_free(world, side, unit, index));
            let (wheel_free, gun_free) = (free(DRIVER), post.unit.and_then(|(unit, _)| gunner_seat(self.units[side][unit].kind)).filter(|&index| free(index)));
            let post = &mut self.posts[side][n];
            let Some(id) = post.bot else { continue };
            if !hovers && post.unit.is_some_and(|(unit, _)| self.units[side][unit].flies()) {
                continue;
            }
            if !world.entities.alive(id) {
                (post.sent, post.waited, post.care) = (None, 0, None);
                continue;
            }
            let Some(player) = world.entities.get::<Player>(id) else { continue };
            let (seated, Some(position)) = (player.seat.filter(|seat| !seat.remote), position_of(world, id)) else { continue };
            let here = [position[0], position[2]];
            // Still in the aeroplane they are to jump from.
            if post.dropped && post.unit.is_none() && seated.is_some() {
                continue;
            }
            if post.operator {
                // Not in the middle of flying one.
                if player.seat.is_none() {
                    if self.front.is_some() { self.team_flies(world, battle, side, n, here) } else { self.man_drones(world, battle, side, n, position) }
                }
                continue;
            }
            if let (Some(seat), Some((unit, _))) = (seated, post.unit) {
                let vid = self.units[side][unit].vid;
                post.waited = 0;
                if seat.vehicle != vid {
                    continue;
                }
                // One that stands in the base waits for its pilot, and the squad of one gets out as `lift` says.
                if hovers && (self.units[side][unit].lift == Some(lift::Lift::Boards) || world.entities.get::<Seats>(vid).is_some_and(|seats| seats.rider(DRIVER).is_some())) {
                    continue;
                }
                if self.units[side][unit].troops && along_for_the_ride(self.units[side][unit].kind, seat.index) {
                    // One of the troops takes the gun, if its gunner has fallen.
                    let armed = !lobs(self.units[side][unit].kind) && !disarmed(world, vid, self.units[side][unit].kind);
                    if let Some(gunner) = gun_free.filter(|_| armed && !self.units[side][unit].left) {
                        moves_to(world, id, vid, gunner);
                        continue;
                    }
                    // The troops: out once the platoon has met the enemy or is nearly there, and the carrier has stopped.
                    // One that cannot move any more takes them no further.
                    let slow = world.physics.car_pose(vid).is_some_and(|pose| vec3::length(pose.velocity) < DISMOUNT);
                    if (self.units[side][unit].unloads > 0 || self.units[side][unit].left || disabled(world, vid)) && slow {
                        alight(world, id);
                        if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
                            bot.crew = None;
                        }
                        (post.sent, post.rides) = (None, false);
                    }
                    continue;
                }
                if given_up || self.units[side][unit].left {
                    self.units[side][unit].left = true;
                    alight(world, id);
                    if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
                        bot.crew = None;
                    }
                    post.sent = None;
                    continue;
                }
                if seat.index != DRIVER {
                    // With nobody at the wheel, and nobody to fight: it takes the wheel.
                    if wheel_free && !world.entities.get::<Bot>(id).is_some_and(|bot| bot.sight.sees) {
                        moves_to(world, id, vid, DRIVER);
                    }
                    continue;
                }
                // Where a driver goes is the platoon's business.
                continue;
            }
            // Whoever has passed out lies where they are, and is sent on again when they come round.
            if crate::mechanics::faint::unconscious(world, id) {
                (post.sent, post.care) = (None, None);
                continue;
            }
            // The crew of a helicopter wait for it in the base, and so does its squad when the next is to take them along.
            if let Some((unit, index)) = post.unit.filter(|_| hovers)
                && (index < 2 || self.units[side][unit].lift == Some(lift::Lift::Boards))
                && far(here, battle.bases[side].at) < battle.bases[side].radius + HOME
                && !self.at_bay[side]
            {
                let stay = vec![post.home];
                if world.entities.get::<Bot>(id).is_some_and(|bot| bot.route != stay) {
                    send(world, id, stay);
                }
                self.posts[side][n].sent = None;
                continue;
            }
            // On foot. A crewman goes back to the vehicle, unless it is too far, taken or left for good, and waits by it
            // while it is on its way back; the troops of a carrier only climb in when they are to ride.
            if let Some((unit, index)) = post.unit.filter(|_| !hovers)
                && (post.waited < WAIT * TICK_RATE || self.front.is_some())
                && let Some(vehicle) = world.entities.get::<Vehicle>(self.units[side][unit].vid).map(|vehicle| vehicle.home.0)
            {
                let vid = self.units[side][unit].vid;
                let stands = if world.entities.dead(vid) { Some([vehicle[0], vehicle[2]]) } else { flat(world, vid) };
                let taken = world.entities.get::<Seats>(vid).is_none_or(|seats| seats.rider(index).is_some() || seats.riders().any(|rider| human(world, rider))) || self.units[side][unit].left;
                let off = stands.map_or(f32::MAX, |at| far(here, at));
                let troops = self.units[side][unit].troops && along_for_the_ride(self.units[side][unit].kind, index);
                let climbs_in = !troops || post.rides;
                let walks_back = if self.front.is_some() { f32::MAX } else { WALK_BACK };
                let taken_home = self.front.is_some() && !troops && self.units[side][unit].held == 0 && off > LONG_WALK && stands.is_some_and(|at| base.holds(at));
                let alone = || !world.entities.get::<Bot>(id).is_some_and(|bot| bot.sight.sees) && !world.entities.all::<Player>().any(|(other, player)| human(world, other) && far([player.character.position[0], player.character.position[2]], here) < SEEN_FROM);
                if taken_home && !taken && alone() && seat(world, id, vid, index) {
                    if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
                        bot.crew = Some(Crew { vehicle: vid, seat: index });
                    }
                    (self.posts[side][n].sent, self.posts[side][n].care) = (None, None);
                    continue;
                }
                if let Some(at) = stands.filter(|_| !taken && climbs_in && off < if troops { BESIDE } else { walks_back }) {
                    // Nameless, as no place of the battle is.
                    let there = Place { name: String::new(), at: at.map(|v| (v / BESIDE).round() * BESIDE), radius: 0.0 };
                    let beside = off < BESIDE;
                    if beside {
                        post.waited += EVERY;
                    }
                    let waits = world.entities.dead(vid);
                    if post.sent.as_ref() != Some(&(there.clone(), beside)) {
                        let route = if beside { vec![[at[0] + 3.6, at[1]]] } else { self.route(world, position, at, LEG_ON_FOOT) };
                        send(world, id, route);
                        self.posts[side][n].sent = Some((there, beside));
                    }
                    if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
                        bot.crew = (beside && !waits).then_some(Crew { vehicle: vid, seat: index });
                    }
                    continue;
                }
            }
            if self.seen_to(world, side, n, id, position) {
                continue;
            }
            let post = &mut self.posts[side][n];
            // The crew of an ambulance that is gone have no business at the front.
            let goal = if post.medic { base.clone() } else { goal };
            // Come back to life, and not yet sent anywhere: it stays until the others go.
            if post.sent.is_none() && !sets_out && far(here, base.at) < base.radius {
                let stay = vec![post.home];
                if world.entities.get::<Bot>(id).is_some_and(|bot| bot.route != stay) {
                    send(world, id, stay);
                }
                continue;
            }
            // One of a squad goes where all of it does.
            let (unit, member) = (post.unit.map(|(unit, _)| unit), post.member);
            let together = match member {
                Some(member) => match self.squad_stand(world, battle, side, member, unit, &goal) {
                    Some(together) => Some(together),
                    None => continue,
                },
                None => None,
            };
            let to = Place { at: together.map_or(goal.at, |together| together.at), ..goal.clone() };
            if self.posts[side][n].sent.as_ref() != Some(&(to.clone(), false)) {
                match together {
                    Some(together) => self.send_man(world, side, n, position, &together, &goal),
                    None => {
                        let route = self.route(world, position, stand(world, &goal, n), LEG_ON_FOOT);
                        send(world, id, route);
                        if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
                            bot.crew = None;
                        }
                    }
                }
                self.posts[side][n].sent = Some((to, false));
            }
            if let Some(together) = together {
                self.keep_together(world, side, n, id, here, &together);
            }
            if self.front.is_some() && goal.holds(here) && battle.holder_of(&goal) == Some(side) {
                garrison::at_rest(world, id);
            }
        }
    }

    /// Whether nobody has seat `index` of unit `u`, nor is about to take it again.
    fn seat_free(&self, world: &World, side: usize, u: usize, index: usize) -> bool {
        let vid = self.units[side][u].vid;
        let whose = self.posts[side].iter().find(|post| post.unit == Some((u, index))).and_then(|post| post.bot);
        let on_foot = |id: u32| world.entities.alive(id) && world.entities.get::<Player>(id).is_some_and(|player| player.seat.is_none());
        let climbs_back = whose.filter(|&id| on_foot(id)).and_then(|id| flat(world, id)).zip(flat(world, vid)).is_some_and(|(at, there)| far(at, there) < CLIMBS_BACK);
        world.entities.get::<Seats>(vid).is_some_and(|seats| seats.rider(index).is_none()) && !climbs_back
    }

    /// Has the man in post `n`, who has a beat, walk it or stand there.
    fn stand_guard(&mut self, world: &mut World, side: usize, n: usize) {
        let post = &mut self.posts[side][n];
        let Some(id) = post.bot else { return };
        if !world.entities.alive(id) {
            post.sent = None;
            return;
        }
        if post.sent.is_none() {
            post.sent = Some((Place { name: String::new(), at: post.beat[0], radius: 0.0 }, false));
            let beat = post.beat.clone();
            send(world, id, beat);
        }
        if self.posts[side][n].beat.len() == 1 {
            garrison::at_rest(world, id);
        }
    }

    /// The way from `from` to `to`: by road, unless `to` is near enough to go straight there.
    fn route(&self, world: &World, from: [f32; 3], to: [f32; 2], apart: f32) -> Vec<[f32; 2]> {
        let mut way: Vec<[f32; 2]> = self.by_road(world, from, to, apart).into_iter().map(|[x, _, z]| [x, z]).collect();
        way.push(to);
        way
    }

    /// The part of that on the road, with its heights.
    fn by_road(&self, world: &World, from: [f32; 3], to: [f32; 2], apart: f32) -> Vec<[f32; 3]> {
        const STRAIGHT: f32 = 80.0;
        if far([from[0], from[2]], to) < STRAIGHT { Vec::new() } else { road_way(&self.roads, from, on_ground(world, to), apart).unwrap_or_default() }
    }
}

/// Has bot `id`, who rides in vehicle `vid`, take seat `index` of its crew.
fn moves_to(world: &mut World, id: u32, vid: u32, index: usize) {
    alight(world, id);
    if seat(world, id, vid, index)
        && let Some(mut bot) = world.entities.get_mut::<Bot>(id)
    {
        bot.crew = Some(Crew { vehicle: vid, seat: index });
    }
}

/// Sets bot `id` off down `route`. Sent to the same place again, one that is stuck goes on with what it was doing
/// to get loose.
fn send(world: &mut World, id: u32, route: Vec<[f32; 2]>) {
    let Some(mut bot) = world.entities.get_mut::<Bot>(id) else { return };
    let was = std::mem::take(&mut bot.walk);
    if bot.route.last() == route.last() {
        bot.walk = crate::game::Walk { tries: was.tries, reverse_left: was.reverse_left, turning: was.turning, moves: was.moves, seeks: was.seeks, shuns: was.shuns, ..Default::default() };
    }
    (bot.route, bot.next, bot.pause_left, bot.rest) = (route, 0, 0, Rest::Never);
}

/// Wakes all in vehicle `vid`, which is about to set out.
fn awake(world: &mut World, vid: u32) {
    let riders: Vec<u32> = world.entities.get::<Seats>(vid).map(|seats| seats.riders().collect()).unwrap_or_default();
    for id in riders {
        if let Some(mut bot) = world.entities.get_mut::<Bot>(id) {
            bot.rest = Rest::Never;
        }
    }
}

/// An officer who leads a side of a front, by their number in `shared::ranks::OFFICERS`: a component on the bot.
#[derive(crate::entities::Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Commander(pub usize);

/// The outfit a side wears.
pub fn outfit(side: usize) -> u8 {
    [BLUE_COLOR, RED_COLOR][side]
}
