//! What each vehicle kind is: one definition per kind, in `vehicles/<kind>.rs`, holding everything
//! the game knows about it. That is its facts (health, seats), its crew, its weapons as `mounts` (see
//! `crate::mounts`), how it stands and meets the world (`Body`), what the physics makes of it (`Spec`,
//! which `crates/sim` runs on the server and in the client's prediction) and its armour.
//!
//! Adding a kind: its `KIND_*` id in `consts.rs` (constants of one kind go in its own file; the client's copy is generated from both), its
//! file here and its place in `VEHICLES`, and its presentation on the client, `client/src/kinds/`,
//! with its model. Nothing in the server, the sim or the client branches on a kind: what a kind does
//! is its fields. A new way of moving is a `Lift` and its system in `crates/sim`. The client's table is built from `client/src/sim/tables.generated.json`, which
//! `UPDATE_PARITY=1 cargo test -p shared parity` regenerates from this one.

use crate::consts::*;
use crate::mounts::{Aim, Ammo, Dial, Eye, Fire, MountDef, Muzzle, Need, Refill, Show};
use crate::items::*;
use crate::protocol::{
    KIND_HIMARS, KIND_GMLRS, KIND_AIR_AMBULANCE, KIND_AMBULANCE, KIND_POLICE_CAR, KIND_HUEY, KIND_POLICE_VAN, KIND_AMV, KIND_ARMY_JEEP, KIND_BUS, KIND_BV206, KIND_CARGO_PLANE, KIND_CB90, KIND_DRONE, KIND_EPA, KIND_SAAB_900, KIND_SAAB_9000, KIND_VOLVO_240, KIND_VOLVO_740, KIND_GTI, KIND_TRANSPORTER, KIND_KADETT, KIND_OMEGA, KIND_SIERRA, KIND_ESCORT, KIND_SKUA, KIND_SKUA_ROBOT, KIND_GOLF_CART, KIND_HELI, KIND_HEN, KIND_ION, KIND_ANVIL, KIND_JEEP, KIND_LOITER, KIND_MISSILE, KIND_MORTAR, KIND_PAK, KIND_PBV, KIND_PE2, KIND_PLANE, KIND_RAFT, KIND_ROADSTER, KIND_SCANNER, KIND_SEAPLANE, KIND_SNOWMOBILE, KIND_SNOWRACER, KIND_SPITFIRE, KIND_SPORTS, KIND_STRF, KIND_STRV, KIND_STRV122, KIND_SUBMARINE, KIND_TANK, KIND_RG32, KIND_TITAN, KIND_TUPP, KIND_WALKER, PROJECTILE_AMV_BOMB, PROJECTILE_BOMB, PROJECTILE_CANNON, PROJECTILE_CANNON_AP,
    PROJECTILE_EGG, PROJECTILE_HE, PROJECTILE_MORTAR, PROJECTILE_ROCKET, PROJECTILE_ROTARY, PROJECTILE_SHELL, PROJECTILE_SMOKE, PROJECTILE_TORPEDO, WEAPON_AUTOCANNON, WEAPON_BLASTER, WEAPON_DRONE, WEAPON_GMLRS, WEAPON_LASER, WEAPON_LOITER, WEAPON_MG, WEAPON_MISSILE, WEAPON_ROCKET, WEAPON_SHELL,
};

pub mod air_ambulance;
pub mod amv;
pub mod army_jeep;
pub mod bus;
pub mod bv206;
pub mod cargo_plane;
pub mod cb90;
pub mod drone;
pub mod epa;
pub mod gmlrs;
pub mod golf_cart;
pub mod heli;
pub mod hen;
pub mod himars;
pub mod jeep;
pub mod loiter;
pub mod missile;
pub mod mortar;
pub mod pak;
pub mod pbv;
pub mod pe2;
pub mod plane;
pub mod huey;
pub mod ion;
pub mod anvil;
pub mod raft;
pub mod roadster;
pub mod scanner;
pub mod seaplane;
pub mod skua;
pub mod snowmobile;
pub mod snowracer;
mod spec;
pub mod spitfire;
pub mod sports;
pub mod strf;
pub mod strv122;
pub mod strv;
pub mod submarine;
pub mod tank;
pub mod rg32;
pub mod titan;
pub mod tupp;
pub mod walker;
pub mod saab_900;
pub mod saab_9000;
pub mod volvo_240;
pub mod volvo_740;
pub mod gti;
pub mod transporter;
pub mod kadett;
pub mod omega;
pub mod sierra;
pub mod escort;
pub mod police_car;
pub mod ambulance;
pub mod police_van;

pub use spec::{Airframe, Arms, Boat, Boost, BOOST_DRAIN, BOOST_FULL, BOOST_REFILL, Buttons, Drive, Feet, Fighter, Floats, Gait, Glide, Jets, Lift, Rear, Role, Rotorcraft, Runners, Shape, Skim, Solid, Spec, Springs, Step, Swim, STEER_FADE};
pub use crate::armor::{ALLOY, Armor, Box3, GLAZED, Module, On, Part, Pen, Plate, SHEET, SOFT, Zone};

/// A tank's smoke dischargers, worked from `seat` (`BUTTON_SMOKE`): a salvo of `SMOKE_CANISTERS` thrown
/// from `muzzle` along its heading, `SMOKE_SALVOS` of them before the crew reloads. A turret's go round
/// with it (`Muzzle::Pintle`); a hull's throw along the hull.
const fn smoke_dischargers(seat: usize, muzzle: Muzzle, needs: &'static [Need], stand_in: Option<usize>) -> MountDef {
    MountDef {
        seat,
        aim: Aim::Fixed,
        muzzle,
        fire: Fire::Salvo { kind: PROJECTILE_SMOKE, count: SMOKE_CANISTERS, speed: SMOKE_SPEED, lift: SMOKE_LIFT, fan: SMOKE_FAN, ttl: SMOKE_TICKS },
        trigger: BUTTON_SMOKE,
        cooldown: SMOKE_COOLDOWN_TICKS,
        spread: 0.0,
        recoil: 0.0,
        rock: MountDef::STEADY,
        heat: 0.0,
        ammo: Some(Ammo { full: SMOKE_SALVOS, refill: Refill::Reload(SMOKE_RELOAD_TICKS) }),
        needs,
        show: Show::Hidden,
        eye: None,
        sight: false,
        stand_in,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct VehicleDef {
    pub kind: u8,
    pub name: &'static str,
    /// Health of a fresh one. Zero on the wire means wrecked.
    pub hp: u8,
    /// Seat 0 is the driver (a helicopter's or a plane's pilot, and a walker's, who also aims its guns);
    /// a tank's, helicopter's and plane's seat 1 is the gunner, and a tank's seat 2 the machine gunner.
    pub seats: usize,
    /// What it fires, worked in this order every tick (`crate::mounts`).
    pub mounts: &'static [MountDef],
    /// A car's four wheels, which can be bent and shot off. Then `track_half` and `axle_z` place them.
    pub car_wheels: bool,
    /// Whether its crew can be shot, and through what.
    pub crew: Exposure,
    /// Each seat's head point in the hull frame, for kinds whose crew show (`crew` is not `Sealed`).
    /// The mortar's and the Pak's one seat is on its turning mount instead (`mount_seat`).
    pub seat_heads: &'static [[f32; 3]],
    /// Its passengers (every seat but the driver's) can fire the guns in their own hotbar.
    pub crew_guns: bool,
    /// How it stands and meets the world.
    pub body: Body,
    /// What the physics makes of it.
    pub spec: Spec,
    /// What a shot does to it, by where it lands and at what angle.
    pub armor: Armor,
    /// For a drone, flown from afar by whoever launched it: how it flies, strikes and is launched.
    pub drone: Option<DroneDef>,
    /// A seat on its turning mount rather than in the hull, and out in the open whatever `crew` says:
    /// the mortar's and the Pak's only one, a tank's machine gunner on the turret roof.
    pub mount_seat: Option<MountSeat>,
    /// Where it is boarded from, in the hull frame, when that is not its middle: behind a gun's breech, or a
    /// boat's stern. `None` boards it from anywhere near its hull.
    pub board: Option<[f32; 3]>,
    /// Where whoever leaves it stands, in the hull frame (the middle of a standing soldier), tried before
    /// anywhere beside it: on a boat's deck, rather than over the side. `None` sets them down beside it.
    pub exit: Option<[f32; 3]>,
    /// The doors its crew get in and out by, opening and shutting as they do (VEHICLES.md#doors): a
    /// saloon's two front doors, the driver's first, and then the one at the back of a kind that has it. At
    /// most `MAX_DOORS`. A seat with no door to it is got in and out of at once.
    pub doors: &'static [DoorDef],
    /// The other form it folds into on `BUTTON_FOLD`, for a kind that has two (VEHICLES.md#folding).
    pub folds: Option<Fold>,
}

/// A kind that is one of a machine's two forms: its driver's `BUTTON_FOLD` swaps it for the other,
/// where it stands or flies, and both clients draw the change over `seconds`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fold {
    /// The kind it becomes, whose own `folds` names this one.
    pub into: u8,
    /// How long the change is drawn for, seconds; it cannot fold again until it is done.
    pub seconds: f32,
    /// The fastest it can be going when it folds lower over the ground than `clear`, m/s.
    pub max_speed: f32,
    /// How high over the ground it folds at any speed, metres: 0 for a form that folds at any speed
    /// wherever it is.
    pub clear: f32,
    /// Which end of the model's fold this form is: 0 the pose the model is built in, 1 the other.
    pub pose: u8,
}

/// A kind with one form only.
pub const NO_FOLD: Option<Fold> = None;

/// What a door turns on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hang {
    /// An upright hinge along its front edge: it swings out and forwards, as a saloon's does.
    Front,
    /// A hinge along the roof, running the car's length at `x` from its middle and `y` up, metres in
    /// the hull frame: a gull wing, which lifts up and out over its seat.
    Roof { x: f32, y: f32 },
    /// An upright hinge along one edge of a door in the back wall: it swings out backwards and round to
    /// the hinge's side.
    Back,
}

/// A door that whoever sits in one of its seats gets in and out by (VEHICLES.md#doors). On a vehicle built
/// of two it is given with the vehicle straight, and one behind the joint is the rear car's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DoorDef {
    /// The seat it is the door of, or the first of them.
    pub seat: usize,
    /// The last of the seats it is the door of: `seat`, but for a back door, which a whole ward shares.
    pub last_seat: usize,
    /// Its hinge: the door's front edge on the outside of the body, at its bottom, in the hull frame,
    /// metres; a back door's edge on the hinge's side. A door hung on the left has a negative x, and
    /// swings out to the left.
    pub hinge: [f32; 3],
    /// How far it reaches back from its hinge, or across the back wall for a back door, metres.
    pub length: f32,
    /// How tall it is from its bottom to the top of its window, metres.
    pub height: f32,
    /// How far it swings open, radians.
    pub swing: f32,
    /// The damage it takes before it comes off.
    pub hp: u8,
    /// What it turns on.
    pub hang: Hang,
}

/// The most doors a kind has: its two front doors and one at the back.
pub const MAX_DOORS: usize = 3;

/// A kind with no doors to open: everyone gets in and out of it at once.
pub const NO_DOORS: &[DoorDef] = &[];

impl DoorDef {
    /// A front door on the left for the driver, hung at `hinge`, `length` long and `height` tall, which
    /// opens as far as a car's does and takes what one takes.
    pub const fn front(hinge: [f32; 3], length: f32, height: f32) -> Self {
        DoorDef { seat: 0, last_seat: 0, hinge, length, height, swing: DOOR_SWING, hp: DOOR_HP, hang: Hang::Front }
    }

    /// A gull wing on the left for the driver, `hinge`, `length` and `height` as a front door's, hung
    /// from the roof at `roof` ([x, y] in the hull frame), which lifts as far as `GULL_SWING`.
    pub const fn gull(hinge: [f32; 3], length: f32, height: f32, roof: [f32; 2]) -> Self {
        DoorDef { seat: 0, last_seat: 0, hinge, length, height, swing: GULL_SWING, hp: DOOR_HP, hang: Hang::Roof { x: roof[0], y: roof[1] } }
    }

    /// A door in the back wall for everyone in the seats from `seats[0]` to `seats[1]`, hung at `hinge` on
    /// one edge, `length` wide and `height` tall, which opens past square to the wall.
    pub const fn back(seats: [usize; 2], hinge: [f32; 3], length: f32, height: f32) -> Self {
        DoorDef { seat: seats[0], last_seat: seats[1], hinge, length, height, swing: BACK_DOOR_SWING, hp: DOOR_HP, hang: Hang::Back }
    }

    /// The same door on the right, for the passenger in seat 1.
    pub const fn mirrored(self) -> Self {
        let hang = match self.hang {
            Hang::Front => Hang::Front,
            Hang::Roof { x, y } => Hang::Roof { x: -x, y },
            Hang::Back => Hang::Back,
        };
        DoorDef { seat: 1, last_seat: 1, hinge: [-self.hinge[0], self.hinge[1], self.hinge[2]], hang, ..self }
    }

    /// Whether whoever sits in `seat` gets in and out by it.
    pub fn serves(&self, seat: usize) -> bool {
        (self.seat..=self.last_seat).contains(&seat)
    }

    /// Which way it opens: -1 out to the left, 1 to the right.
    pub fn side(&self) -> f32 {
        if self.hinge[0] < 0.0 { -1.0 } else { 1.0 }
    }

    /// Where someone who has got out by it stands, on the ground under the hinge's height, in the
    /// hull frame: in the opening, outside the body, between the open door and the car (`STEP_OUT_SIDE`
    /// out from the body, `STEP_OUT_BACK` of the way along the door from its hinge).
    pub fn spot(&self) -> [f32; 3] {
        self.on(self.length * STEP_OUT_BACK, 0.0, STEP_OUT_SIDE)
    }

    /// The point in the hull frame `along` metres from the hinge over the door as it hangs shut, `up` from
    /// its bottom and `out` from its skin.
    pub fn on(&self, along: f32, up: f32, out: f32) -> [f32; 3] {
        let [x, y, z] = self.hinge;
        match self.hang {
            Hang::Front | Hang::Roof { .. } => [x + self.side() * out, y + up, z + along],
            Hang::Back => [x - self.side() * along, y + up, z + out],
        }
    }

    /// How far along, up and out from the door as it hangs shut the point `p` in the hull frame is:
    /// `on` undone.
    pub fn from(&self, p: [f32; 3]) -> [f32; 3] {
        let [x, y, z] = [p[0] - self.hinge[0], p[1] - self.hinge[1], p[2] - self.hinge[2]];
        match self.hang {
            Hang::Front | Hang::Roof { .. } => [z, y, x * self.side()],
            Hang::Back => [-x * self.side(), y, z],
        }
    }

    /// Where it turns, in the hull frame: its hinged edge's foot for an upright hinge, the roof hinge's
    /// front end for a gull wing. The model's door node has its origin here.
    pub fn pivot(&self) -> [f32; 3] {
        match self.hang {
            Hang::Front | Hang::Back => self.hinge,
            Hang::Roof { x, y } => [x, y, self.hinge[2]],
        }
    }

    /// Whether the point `p` in the hull frame is on the door as it hangs shut, `margin` metres
    /// either side of its skin: where a round or a crash meets it.
    pub fn holds(&self, p: [f32; 3], margin: f32) -> bool {
        let [along, up, out] = self.from(p);
        out.abs() < margin && up >= -margin && up <= self.height + margin && along >= -margin && along <= self.length + margin
    }
}

/// The door of `kind` that `seat` is got in and out by, with its index among the kind's doors.
pub fn door_of(kind: u8, seat: usize) -> Option<(usize, &'static DoorDef)> {
    vehicle_def(kind).doors.iter().enumerate().find(|(_, door)| door.serves(seat))
}

/// A seat on a mount that turns with the gun.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MountSeat {
    /// Which seat it is.
    pub seat: usize,
    /// Where the mount turns, in the hull frame.
    pub pivot: [f32; 3],
    /// The occupant's head, from the pivot, with the gun pointing ahead.
    pub head: [f32; 3],
}

/// What a drone kind does in the `Drones` mechanic: how long and how far it flies, and its charge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DroneDef {
    pub energy_ticks: u32,
    pub range: f32,
    pub blast_radius: f32,
    pub damage: f32,
    pub knock: f32,
    pub pop_radius: f32,
    pub pop_damage: f32,
    /// The craters (radius, depth, metres) its blast and its pop dig where they burst on the ground.
    pub crater: [f32; 2],
    pub pop_crater: [f32; 2],
    pub impact_dv: f32,
    pub proximity: f32,
    pub fall_ticks: u32,
    /// What its blast is credited as.
    pub weapon: u8,
    /// How its pop is drawn when it is shot down: as the burst of a round about its size.
    pub pop_shown_as: u8,
    pub launch: Launch,
}

/// Where a drone starts, from its pilot's eye and look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Launch {
    /// `ahead` metres along the look, or short of a wall there, and `up` above the eye.
    Ahead { ahead: f32, up: f32 },
    /// `back` metres behind the eye and `up` above it, already flying along the look at `speed`: it
    /// comes in over its pilot's head.
    Behind { back: f32, up: f32, speed: f32 },
    /// Out of a submarine's launch tube: the submarine places it, and it cannot be launched by hand.
    Tube,
}

impl VehicleDef {
    /// Half extents of the chassis box, metres.
    pub fn half_extents(&self) -> [f32; 3] {
        self.spec.half_extents
    }

    /// How far either side of the centre line its wheels are, metres.
    pub fn track_half(&self) -> f32 {
        self.spec.track_half
    }

    /// Whether its turret can be shot off: it has a `Role::Turret` solid.
    pub fn sheds_turret(&self) -> bool {
        self.spec.solids.iter().any(|solid| solid.role == Role::Turret)
    }

    /// How far fore and aft of the centre a car's axles are, metres.
    pub fn axle_z(&self) -> f32 {
        self.spec.axles.last().copied().unwrap_or(0.0)
    }

    /// Whether the snapshot carries a turret for it (the `turret` component).
    pub fn gun(&self) -> bool {
        self.mounts.iter().any(|mount| mount.show == Show::Turret)
    }

    /// Whether the snapshot carries pilot arms for it (the `arms` component): guns that heat and jam, and
    /// bombs. A hen's eggs are its bombs, and so are a launcher's rockets.
    pub fn arms(&self) -> bool {
        self.mounts.iter().any(|mount| mount.show.arms() || matches!(mount.aim, Aim::Launcher { .. }))
    }
}

/// How exposed a vehicle's crew are to gunfire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exposure {
    /// Inside armour: only the vehicle can be hit.
    Sealed,
    /// Out in the open above the hull: the hull box still stops the rounds that meet it first.
    Open,
    /// Behind glass: rounds that meet the hull box can go on to hit the crew inside it.
    Glazed,
    /// Behind armoured glass: they show through it, but rounds reach them only as they reach a sealed
    /// crew, through the armour to the crew's own boxes (`Module::crew`).
    Armoured,
}

impl Exposure {
    /// Its name in `client/src/sim/tables.generated.json`.
    pub fn name(self) -> &'static str {
        match self {
            Exposure::Sealed => "sealed",
            Exposure::Open => "open",
            Exposure::Glazed => "glazed",
            Exposure::Armoured => "armoured",
        }
    }

    /// Whether the crew sit inside armour, sealed in or behind armoured glass: an armoured vehicle as
    /// bots, the police and the ear take it.
    pub fn shut(self) -> bool {
        matches!(self, Exposure::Sealed | Exposure::Armoured)
    }
}

/// How a kind stands and meets the world, as the game sees it (its physics are `crates/sim`'s `Spec`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    /// How high over the ground its chassis centre starts, a little above where it comes to rest.
    pub drop_y: f32,
    /// How far its legs reach below the hull, 0 for none: it is boarded from between its feet, and
    /// stood back up on them.
    pub legs: f32,
    /// Too heavy for a tree to stop: it goes through trunks, felling them (and the physics leaves them
    /// out of what it touches).
    pub heavy: bool,
    /// How hard it rams a building, against a car's 1.
    pub ram: f32,
    /// Crash damage it takes, against a car's 1.
    pub crash: f32,
    /// Speed of a blow from below (m/s) that its wheels and underbody take without harm: a landing, a
    /// bump it bottoms out on, a kerb under its sill. Only what is over this counts as a crash.
    pub belly: f32,
    /// Flies: a tree it fells does not slow it.
    pub flies: bool,
    /// Nobody drives it: it rolls when towed, holds its brake when not, and can be hitched.
    pub towed: bool,
    /// The share of any harm it takes, against a car's 1: what is left of a hit after rounding is all it
    /// loses, so a small enough one does nothing at all.
    pub tough: f32,
    /// How its wreck goes when its health is gone.
    pub fall: Fall,
}

/// How a vehicle dies once its health is gone: it burns for `DOOM_TICKS` while its crew gets out, then
/// goes up as its kind does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fall {
    /// A light vehicle: when it goes up it is thrown into the air, tumbling.
    Thrown,
    /// A heavy one: it goes up where it stands, hardly lifted, and burns there.
    Settles,
    /// One that stands on legs: they let go the moment its health is gone, and it is pushed over away
    /// from the blow that finished it, so it falls on its back or its face. It goes up where it lies.
    Topples,
}

const CAR: Body = Body { drop_y: 1.0, legs: 0.0, heavy: false, ram: 1.0, crash: 1.0, belly: 4.0, flies: false, towed: false, tough: 1.0, fall: Fall::Thrown };
/// A tank's armour takes a fifth of what a car would, and it rams with three times a car's weight.
const TRACKS: Body = Body { heavy: true, ram: 3.0, crash: 0.2, fall: Fall::Settles, ..CAR };
/// A helicopter's skids take nothing: setting it down hard hurts it.
const ROTOR: Body = Body { belly: 0.0, flies: true, ..CAR };
/// A plane is wood and canvas: its health is there to take a few 20 mm rounds, but it takes 3.4 times a
/// car's crash damage, so flying it into anything at speed is the end of it, and so is dropping it onto
/// its wheels.
const WINGS: Body = Body { drop_y: 1.5, crash: 3.4, belly: 0.0, flies: true, ..CAR };

/// A plane's wings as solids, from the wing box at `centre` with half extents `half`: the middle, which
/// the fuselage carries and which stays whatever happens, and either side's panels from `root` metres
/// out to the tip, which come off with `Part::WingLeft` and `Part::WingRight`.
const fn wing_solids(centre: [f32; 3], half: [f32; 3], root: f32) -> [Solid; 3] {
    let middle = Solid { shape: Shape::Cuboid([root, half[1], half[2]]), at: centre, role: Role::Wings };
    let [left, right] = [wing_panel(centre, half, root, -1.0), wing_panel(centre, half, root, 1.0)];
    [
        middle,
        Solid { shape: Shape::Cuboid(left.half), at: left.centre, role: Role::Wings },
        Solid { shape: Shape::Cuboid(right.half), at: right.centre, role: Role::Wings },
    ]
}

/// One side's wing panels (`side` -1 left, 1 right) of the wing box at `centre` with half extents
/// `half`, from `root` metres out from the middle to the tip.
const fn wing_panel(centre: [f32; 3], half: [f32; 3], root: f32, side: f32) -> Box3 {
    let reach = (half[0] - root) / 2.0;
    Box3::new([centre[0] + side * (root + reach), centre[1], centre[2]], [reach, half[1], half[2]])
}
/// A walker's, a hen's or a tupp's hull starts as high as its legs hold it up.
const LEGS: Body = Body { drop_y: WALKER_LEG_LENGTH + WALKER_HALF_EXTENTS[1], legs: WALKER_LEG_LENGTH, fall: Fall::Topples, ..CAR };
const TOWED: Body = Body { towed: true, ..CAR };
/// A Titan stands as high as its legs hold it, rams a building as nothing else does and is not hurt by
/// walking into things. A tenth of any hit is what it feels. It is not `heavy`: its torso is far above the trees, and its limbs go through them.
const GIANT: Body = Body { drop_y: titan::TITAN_LEG_LENGTH + titan::TITAN_HALF_EXTENTS[1], legs: titan::TITAN_LEG_LENGTH, ram: 40.0, crash: 0.0, tough: 0.1, fall: Fall::Topples, ..CAR };
/// A sled is bent steel tube on runners, built to be slammed about: crashes do it no harm at all.
const SLED: Body = Body { crash: 0.0, ..CAR };

/// Every vehicle kind, in id order.
pub static VEHICLES: &[VehicleDef] = &[
    jeep::JEEP,
    tank::TANK,
    heli::HELI,
    sports::SPORTS,
    plane::PLANE,
    walker::WALKER,
    strv::STRV,
    mortar::MORTAR,
    roadster::ROADSTER,
    drone::DRONE,
    hen::HEN,
    loiter::LOITER,
    pak::PAK,
    tupp::TUPP,
    snowmobile::SNOWMOBILE,
    golf_cart::GOLF_CART,
    rg32::RG32,
    submarine::SUBMARINE,
    missile::MISSILE,
    seaplane::SEAPLANE,
    strf::STRF,
    snowracer::SNOWRACER,
    titan::TITAN,
    bus::BUS,
    pbv::PBV,
    amv::AMV,
    cb90::CB90,
    raft::RAFT,
    air_ambulance::AIR_AMBULANCE,
    epa::EPA,
    saab_900::SAAB_900,
    saab_9000::SAAB_9000,
    volvo_240::VOLVO_240,
    volvo_740::VOLVO_740,
    gti::GTI,
    transporter::TRANSPORTER,
    kadett::KADETT,
    omega::OMEGA,
    sierra::SIERRA,
    escort::ESCORT,
    police_car::POLICE_CAR,
    ambulance::AMBULANCE,
    police_van::POLICE_VAN,
    strv122::STRV122,
    scanner::SCANNER,
    huey::HUEY,
    ion::ION,
    anvil::ANVIL,
    skua::SKUA,
    skua::SKUA_ROBOT,
    spitfire::SPITFIRE,
    bv206::BV206,
    himars::HIMARS,
    gmlrs::GMLRS,
    pe2::PE2,
    army_jeep::ARMY_JEEP,
    cargo_plane::CARGO_PLANE,
];

/// Where each kind id's definition is in `VEHICLES`: 0, the jeep's, for ids that are not a vehicle.
static BY_KIND: [u8; 256] = {
    let mut table = [0; 256];
    let mut index = 0;
    while index < VEHICLES.len() {
        table[VEHICLES[index].kind as usize] = index as u8;
        index += 1;
    }
    table
};

/// The seat whose occupant aims and fires `kind`'s gun: a tank's, helicopter's and plane's seat 1, but
/// the driver's seat 0 where the vehicle has only one (a walker, a Strv S).
pub fn gun_seat(kind: u8) -> usize {
    if vehicle_def(kind).seats == 1 { 0 } else { 1 }
}

/// Where seat `index` of a `kind` puts its occupant's head, in the hull frame, with a seat on a
/// turning mount turned to `gun_yaw`. `None` for a crew that does not show.
pub fn seat_head(kind: u8, index: usize, gun_yaw: f32) -> Option<[f32; 3]> {
    let def = vehicle_def(kind);
    if let Some(MountSeat { seat, pivot: [px, py, pz], head: [x, y, z] }) = def.mount_seat
        && seat == index
    {
        let (sin, cos) = gun_yaw.sin_cos();
        return Some([px + x * cos + z * sin, py + y, pz - x * sin + z * cos]);
    }
    if def.crew == Exposure::Sealed {
        return None;
    }
    def.seat_heads.get(index).copied()
}

/// Whether the occupant of seat `index` of a `kind` shows, as a soldier sitting there: all of a crew
/// that is not sealed in, and whoever sits on a turning mount outside.
pub fn crew_shows(kind: u8, index: usize) -> bool {
    let def = vehicle_def(kind);
    def.crew != Exposure::Sealed || def.mount_seat.is_some_and(|seat| seat.seat == index)
}

/// Whether seat `index` of a `kind` fires its occupant's own guns: a car's passengers, but not whoever
/// works one of its mounts (an RG-32's gunner, a Stridsbåt 90's).
pub fn crew_gun(kind: u8, index: usize) -> bool {
    let def = vehicle_def(kind);
    def.crew_guns && index != 0 && def.mounts.iter().all(|mount| mount.seat != index)
}

/// Whether a `kind` has a siren and beacons (`FLAG_SIREN`) that whoever is at its wheel switches with
/// `BUTTON_SIREN`: the police car, the police van and the ambulance. Mirrored by `KINDS` in the
/// client's `entities/presenters/beacons.ts`.
pub fn has_siren(kind: u8) -> bool {
    matches!(kind, KIND_POLICE_CAR | KIND_POLICE_VAN | KIND_AMBULANCE)
}

/// Where whoever leaves a `kind` in the air goes out of it, in the hull frame (the middle of a standing soldier):
/// off the transport plane's ramp. `None` where that is where they get out on the ground.
pub fn jumps_from(kind: u8) -> Option<[f32; 3]> {
    (kind == KIND_CARGO_PLANE).then_some(CARGO_PLANE_JUMP)
}

/// What drone `kind` does: an FPV drone's for a kind that is not a drone.
pub fn drone_def(kind: u8) -> &'static DroneDef {
    vehicle_def(kind).drone.as_ref().unwrap_or(drone::FPV)
}

/// The definition of a vehicle `kind`. Unknown kinds are jeeps.
pub fn vehicle_def(kind: u8) -> &'static VehicleDef {
    &VEHICLES[BY_KIND[kind as usize] as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_door_hangs_on_its_cars_side_by_a_front_seat_and_opens_onto_the_ground_beside_it() {
        let with_doors: Vec<&VehicleDef> = VEHICLES.iter().filter(|def| !def.doors.is_empty()).collect();
        assert_eq!(with_doors.len(), 17, "every saloon and the Sentinel have their front doors, the Gullwing its gull wings, and the Bv 206 a back door too");
        for def in with_doors {
            let [hx, hy, hz] = def.spec.half_extents;
            assert!(def.doors.len() <= MAX_DOORS, "{}", def.name);
            let (front, back) = def.doors.split_at(2);
            for door in back {
                assert_eq!(door.hang, Hang::Back, "{}: past the front doors there is only one at the back", def.name);
                let end = def.spec.rear.map_or(0.0, |rear| rear.at[2]) + hz;
                assert!((door.hinge[2] - end).abs() < 0.2 && door.spot()[2] > end + 0.3, "{}: it is in the back wall, and got out of clear of the body", def.name);
                assert!((door.seat..=door.last_seat).all(|seat| def.seat_heads[seat][2] < door.hinge[2]), "{}: its seats are inside it", def.name);
            }
            for (seat, door) in front.iter().enumerate() {
                assert_eq!(door.seat, seat, "{}: the driver's door, then the passenger's", def.name);
                assert_eq!(door_of(def.kind, seat).map(|(index, _)| index), Some(seat));
                let head = def.seat_heads[seat];
                assert_eq!(door.side(), head[0].signum(), "{}: the door is on its seat's side", def.name);
                assert!((door.hinge[0].abs() - hx).abs() < 0.1, "{}: the hinge is on the side of the body", def.name);
                assert!(door.hinge[2] > -hz && door.hinge[2] + door.length < hz, "{}: the door is within the body's length", def.name);
                // The head may be a little behind the door's rear edge, over the pillar behind it.
                assert!(door.hinge[2] < head[2] && door.hinge[2] + door.length > head[2] - 0.3, "{}: the door is beside its seat", def.name);
                assert!(door.hinge[1] < 0.0 && door.hinge[1] + door.height > hy.min(head[1]), "{}: the door runs from the sill to above the waist", def.name);
                let spot = door.spot();
                assert!(spot[0].abs() > hx + 0.3, "{}: whoever gets out stands clear of the body", def.name);
                if let Hang::Roof { x, y } = door.hang {
                    assert!(x * door.side() > 0.0 && x.abs() < door.hinge[0].abs() - 0.3, "{}: a gull wing hangs from the roof on its own side", def.name);
                    assert!(y > head[1], "{}: a gull wing's hinge is over its seat's head", def.name);
                }
            }
        }
    }

    #[test]
    fn every_kind_has_a_distinct_definition() {
        for (index, def) in VEHICLES.iter().enumerate() {
            assert!(index == 0 || def.kind > VEHICLES[index - 1].kind, "{} is in id order", def.name);
            assert!(def.seats >= 1 && def.seats <= MAX_SEATS, "{} fits the seat array", def.name);
            assert!(def.hp > 0, "{} starts alive", def.name);
            assert_eq!(vehicle_def(def.kind).kind, def.kind);
            if def.crew != Exposure::Sealed && def.mount_seat.is_none() {
                assert_eq!(def.seat_heads.len(), def.seats, "{} places every seat's head", def.name);
            }
            assert!(!def.crew_guns || def.crew != Exposure::Sealed, "{} passengers who shoot can be shot", def.name);
            assert!(VEHICLES[index + 1..].iter().all(|other| other.kind != def.kind), "{} id is unique", def.name);
        }
    }

    #[test]
    fn every_folding_kind_folds_into_one_that_folds_back_with_the_same_seats_health_and_parts() {
        let folding: Vec<&VehicleDef> = VEHICLES.iter().filter(|def| def.folds.is_some()).collect();
        assert_eq!(folding.len(), 2, "the Skua's two forms");
        for def in folding {
            let fold = def.folds.unwrap();
            let other = vehicle_def(fold.into);
            let back = other.folds.unwrap_or_else(|| panic!("{} folds into a kind that folds back", def.name));
            assert_eq!(back.into, def.kind, "{}", def.name);
            assert_eq!(back.seconds, fold.seconds, "{}: a fold takes as long either way", def.name);
            assert_eq!(back.pose + fold.pose, 1, "{}: the two forms are the two ends of the model's fold", def.name);
            assert_eq!((other.seats, other.hp), (def.seats, def.hp), "{}: the fold keeps who is aboard and its health", def.name);
            // Each damage slot is the same sort of part in both forms, so what is hurt stays hurt.
            let slots = |def: &VehicleDef| -> Vec<(usize, u8)> { def.armor.modules.iter().filter_map(|module| Some((module.part.slot()?, module.hp))).collect() };
            assert_eq!(slots(def), slots(other), "{}: the same parts in the same slots", def.name);
            // The hull's middle is the same point of the machine in both forms, so one fits where the other is.
            let mass = |def: &VehicleDef| def.spec.half_extents.iter().product::<f32>() * 8.0 * def.spec.density;
            assert!((mass(def) / mass(other) - 1.0).abs() < 0.05, "{}: it weighs the same folded", def.name);
        }
    }

    #[test]
    fn every_rotor_kind_says_where_its_lever_hovers_and_no_other_kind_has_a_rotor() {
        for def in VEHICLES {
            assert_eq!(def.spec.rotor.is_some(), def.spec.lift == Lift::Rotor, "{}", def.name);
            if let Some(rotor) = def.spec.rotor {
                assert!(rotor.hover_lever > 0.0 && rotor.hover_lever < 1.0, "{}", def.name);
            }
        }
    }

    /// The outward normal and the middle of each face of a hull's outline, in order, in the hull frame.
    fn outline_faces(profile: &[[f32; 2]]) -> Vec<([f32; 3], [f32; 3])> {
        (0..profile.len())
            .map(|i| {
                let ([z0, y0], [z1, y1]) = (profile[i], profile[(i + 1) % profile.len()]);
                let len = ((z1 - z0).powi(2) + (y1 - y0).powi(2)).sqrt();
                ([0.0, (z1 - z0) / len, -(y1 - y0) / len], [0.0, (y0 + y1) / 2.0, (z0 + z1) / 2.0])
            })
            .collect()
    }

    #[test]
    fn only_the_wheeled_cars_have_a_swept_underside_and_it_leaves_a_flat_floor_between() {
        for def in VEHICLES {
            let swept = [KIND_JEEP, KIND_SPORTS, KIND_ROADSTER, KIND_SCANNER, KIND_GOLF_CART, KIND_RG32, KIND_AMV, KIND_BUS, KIND_EPA, KIND_SAAB_900, KIND_SAAB_9000, KIND_VOLVO_240, KIND_VOLVO_740, KIND_GTI, KIND_TRANSPORTER, KIND_KADETT, KIND_OMEGA, KIND_SIERRA, KIND_ESCORT, KIND_POLICE_CAR, KIND_AMBULANCE, KIND_POLICE_VAN, KIND_ARMY_JEEP].contains(&def.kind);
            assert_eq!(def.spec.sweep > 0.0, swept, "{}", def.name);
            // A hull has one shape: a sweep goes with no outline, bow or nose of its own.
            assert!(!swept || (def.spec.profile.is_empty() && def.spec.bow == 0.0 && def.spec.nose == 0.0), "{}", def.name);
            assert!(def.spec.sweep < def.spec.half_extents[2], "{}", def.name);
        }
    }

    #[test]
    fn a_hulls_outline_is_convex_fills_its_box_and_only_tracked_kinds_and_the_raft_have_one() {
        for def in VEHICLES {
            let profile = def.spec.profile;
            assert_eq!(!profile.is_empty(), [KIND_TANK, KIND_STRV, KIND_STRV122, KIND_STRF, KIND_PBV, KIND_RAFT, KIND_BV206].contains(&def.kind), "{}", def.name);
            if profile.is_empty() {
                continue;
            }
            let [_, hy, hz] = def.half_extents();
            for axis in 0..2 {
                let (low, high) = profile.iter().fold((f32::MAX, f32::MIN), |(low, high), p| (low.min(p[axis]), high.max(p[axis])));
                let half = [hz, hy][axis];
                assert!((low + half).abs() < 1e-4 && (high - half).abs() < 1e-4, "{}: the outline spans the box", def.name);
            }
            // Going round it, every corner turns the same way.
            for i in 0..profile.len() {
                let (a, b, c) = (profile[i], profile[(i + 1) % profile.len()], profile[(i + 2) % profile.len()]);
                let turn = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
                assert!(turn < 0.0, "{}: corner {} of the outline is not convex", def.name, i + 1);
            }
        }
    }

    #[test]
    fn every_face_of_a_tracked_hulls_outline_meets_its_own_plate() {
        let cases: [(u8, &[&str]); 5] = [
            (KIND_TANK, &["glacis", "hull roof", "hull rear", "hull rear", "hull rear", "belly", "lower front"]),
            (KIND_STRV122, &["glacis", "hull roof", "hull rear", "hull rear", "hull rear", "belly", "lower front"]),
            (KIND_STRV, &["glacis", "hull roof", "engine deck", "hull rear", "hull rear", "belly", "lower front"]),
            (KIND_STRF, &["engine cover", "hull roof", "rear ramp", "rear ramp", "belly", "belly", "lower front"]),
            (KIND_PBV, &["glacis", "hull roof", "rear doors", "rear doors", "belly", "lower front", "lower front"]),
        ];
        for (kind, plates) in cases {
            let def = vehicle_def(kind);
            let met: Vec<&str> = outline_faces(def.spec.profile).iter().map(|&(normal, middle)| def.armor.plate(None, crate::armor::Zone::of(normal), middle).unwrap().name).collect();
            assert_eq!(met, plates, "{}", def.name);
            let side = def.armor.plate(None, crate::armor::Zone::of([1.0, 0.0, 0.0]), [def.half_extents()[0], 0.0, 0.0]).unwrap();
            assert_eq!(side.name, "hull side");
        }
    }

    #[test]
    fn a_level_shot_from_ahead_meets_the_strvs_glacis_far_flatter_than_the_tanks() {
        let level = |kind: u8| {
            let (normal, _) = outline_faces(vehicle_def(kind).spec.profile)[0];
            (-normal[2]).acos().to_degrees()
        };
        assert!((level(KIND_TANK) - 57.0).abs() < 1.0, "the tank's glacis leans back {}", level(KIND_TANK));
        assert!(level(KIND_STRV) > 75.0 && level(KIND_STRF) > 75.0);
        // Each slit is in the face it is struck on, close enough to the outline to be met. The Strv 122 has none.
        assert!(!vehicle_def(KIND_STRV122).armor.plates.iter().any(|plate| plate.slit));
        for kind in [KIND_TANK, KIND_STRV, KIND_STRF, KIND_PBV] {
            let def = vehicle_def(kind);
            let slit = def.armor.plates.iter().find(|plate| plate.slit && plate.on == crate::armor::On::Hull).unwrap();
            let [x, _, z] = slit.region.unwrap().centre;
            let [[z0, y0], [z1, y1]] = [def.spec.profile[0], def.spec.profile[1]];
            let on_glacis = [x, y0 + (y1 - y0) * (z - z0) / (z1 - z0), z];
            assert_eq!(def.armor.plate(None, crate::armor::Zone::Top, on_glacis).unwrap().name, slit.name, "{}", def.name);
        }
    }

    #[test]
    fn a_tanks_machine_gunner_alone_shows_and_turns_with_the_turret() {
        assert!(seat_head(KIND_TANK, 0, 0.0).is_none() && seat_head(KIND_TANK, 1, 0.0).is_none());
        assert!(crew_shows(KIND_TANK, tank::TANK_MG_SEAT) && !crew_shows(KIND_TANK, 0) && !crew_shows(KIND_TANK, 1));
        let [x, y, z] = seat_head(KIND_TANK, tank::TANK_MG_SEAT, 0.0).unwrap();
        let [turned_x, turned_y, turned_z] = seat_head(KIND_TANK, tank::TANK_MG_SEAT, std::f32::consts::PI).unwrap();
        let [px, _, pz] = tank::TANK_TURRET_PIVOT;
        assert!((turned_x - px + (x - px)).abs() < 1e-4 && (turned_z - pz + (z - pz)).abs() < 1e-4);
        assert_eq!(y, turned_y);
        assert!(y > tank::TANK_TURRET_PIVOT[1] + tank::TANK_TURRET_HALF_HEIGHT, "over the turret's solid");
    }

    #[test]
    fn a_car_steers_its_front_axle_and_the_amv_its_first_two_the_second_less() {
        let jeep = vehicle_def(KIND_JEEP).spec;
        assert_eq!((jeep.steer_share(0), jeep.steer_share(1)), (1.0, 0.0));
        let amv = vehicle_def(KIND_AMV).spec;
        let shares: Vec<f32> = (0..4).map(|axle| amv.steer_share(axle)).collect();
        // Round the middle of the two rear axles: the second axle is 2.46 m from it, the first 3.92 m.
        assert!(shares[0] == 1.0 && (shares[1] - 2.46 / 3.92).abs() < 1e-4 && shares[2] == 0.0 && shares[3] == 0.0, "{shares:?}");
        for def in VEHICLES {
            assert!(def.spec.steer_axles >= 1 && def.spec.steer_axles < def.spec.axles.len().max(2), "{} leaves an axle unsteered", def.name);
        }
    }

    #[test]
    fn a_towed_kind_has_its_towing_eye_beyond_its_hull_and_no_other_kind_has_one() {
        for def in VEHICLES {
            if def.body.towed {
                assert!(def.spec.tongue.abs() > def.half_extents()[2], "{}: the eye is clear of the hull", def.name);
            } else {
                assert_eq!(def.spec.tongue, 0.0, "{} is not towed", def.name);
            }
        }
        // The mortar is hitched by its front, the Pak by its trails behind it, so it travels muzzle-last.
        assert!(vehicle_def(KIND_MORTAR).spec.tongue < 0.0 && vehicle_def(KIND_PAK).spec.tongue > 0.0);
    }
}
