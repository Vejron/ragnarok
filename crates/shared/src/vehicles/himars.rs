//! The M142 HIMARS: everything the game knows about it.

use super::*;

/// The HIMARS (`KIND_HIMARS`): a six-wheeled truck with a pack of six guided rockets (`KIND_GMLRS`) on its
/// back. The driver (seat 0) and the gunner (seat 1) sit side by side in an armoured cab. It fires only
/// standing still: while the gunner holds aim there the pack rises about its hinge at the back, then swings
/// round on its ring to where they look, and it folds down again when they let go or the truck drives off
/// (`Aim::Launcher`). Each rocket is flown from its nose by the gunner who fired it, one at a time, and once
/// one has gone the crew loads the whole pack again.
/// True to size, off its tyres: 8 m long, 2.4 m wide and 2.9 m to the cab's roof.
pub const HIMARS_SEATS: usize = 2;
/// Half the box of its chassis, metres: from 0.65 m off the ground to the deck.
pub const HIMARS_HALF_EXTENTS: [f32; 3] = [1.15, 0.4, 3.85];
pub const HIMARS_WHEEL_RADIUS: f32 = 0.58;
/// How far each wheel is from the middle, metres.
pub const HIMARS_TRACK_HALF: f32 = 1.0;
/// Z of the three axles, front first, metres: the front one under the cab and a pair under the pack.
pub const HIMARS_AXLES_Z: [f32; 3] = [-2.48, 1.35, 2.77];
pub const HIMARS_HARD_POINT_Y: f32 = -0.034;
pub const HIMARS_SUSPENSION_REST: f32 = 0.5;
/// Where the chassis' centre settles over flat ground, metres: measured by `ride_heights_differ_between_cars`.
pub const HIMARS_RIDE_HEIGHT: f32 = 1.05;
pub const HIMARS_MAX_STEER: f32 = 0.55;
/// Top speed on the flat, m/s (85 km/h).
pub const HIMARS_MAX_SPEED: f32 = 23.6;
/// The seat that lays the pack and fires it.
pub const HIMARS_GUNNER_SEAT: usize = 1;
/// The ring the pack turns on, in the hull frame, over the rear axles; and its hinge from there with the pack
/// ahead, metres: behind the ring, so its front rises.
pub const HIMARS_RING: [f32; 3] = [0.0, 0.43, 2.4];
pub const HIMARS_HINGE: [f32; 3] = [0.0, 0.0, 1.35];
/// The mouths of its six tubes from the hinge, with the pack down, metres, in the order they fire: the top
/// row left to right, then the bottom.
pub const HIMARS_CELLS: [[f32; 3]; 6] = [[-0.35, 0.715, -3.865], [0.0, 0.715, -3.865], [0.35, 0.715, -3.865], [-0.35, 0.375, -3.865], [0.0, 0.375, -3.865], [0.35, 0.375, -3.865]];
/// How far behind its mouth a tube's open back end is, where a rocket's blast comes out, metres.
pub const HIMARS_TUBE_LENGTH: f32 = 4.21;
/// Its elevation while raised, radians: no lower than sends a rocket clear over the cab, and no higher than
/// keeps its tail off the frame.
pub const HIMARS_PITCH_MIN: f32 = 0.26;
pub const HIMARS_PITCH_MAX: f32 = 0.9;
/// Raised this far, radians, it is clear of the boxes behind the cab and may swing.
pub const HIMARS_PITCH_CLEAR: f32 = 0.17;
/// How fast it swings round and how fast it rises and falls, rad/s.
pub const HIMARS_SLEW: f32 = 0.9;
pub const HIMARS_PITCH_SLEW: f32 = 0.3;
/// The fastest it may be moving with its pack raised, m/s: standing still, give or take a rock on its springs.
pub const HIMARS_STILL: f32 = 0.5;
/// Rockets in a full pack, ticks between two of them, and ticks after the last one fired before the pack is full again.
pub const HIMARS_ROCKETS: u8 = 6;
pub const HIMARS_COOLDOWN_TICKS: u32 = TICK_RATE;
pub const HIMARS_RELOAD_TICKS: u32 = 45 * TICK_RATE;
/// Where the gunner's camera sits behind and above the pack, metres.
pub const HIMARS_AIM_BACK: f32 = 9.5;
pub const HIMARS_AIM_UP: f32 = 3.2;
/// The driver on the left and the gunner on the right.
pub const HIMARS_SEAT_HEADS: [[f32; 3]; 2] = [[-0.5, 1.3, -2.75], [0.5, 1.3, -2.75]];

/// The armoured cab, from over the front wheels to its roof, its windscreen leaning back.
const CAB_HALF: [f32; 3] = [0.95, 0.72, 0.93];
const CAB_AT: [f32; 3] = [0.0, 1.12, -2.83];
/// The pack as a drum on its ring, so that what stands there is the same whichever way it points.
const PACK_HALF_HEIGHT: f32 = 0.55;
const PACK_RADIUS: f32 = 1.2;
const PACK_AT: [f32; 3] = [0.0, 1.0, 2.4];

/// A cab that stops rifles, glass and all, on a chassis that hardly does. The rockets are the weak spot.
const ARMOR: Armor = Armor {
    plates: &[
        Plate::hull("armoured cab", Zone::Front, 14.0).on(0).all_round(),
        Plate::hull("rocket pack", Zone::Side, 4.0).on(1).all_round(),
        Plate::hull("chassis", Zone::Front, 6.0).all_round(),
    ],
    modules: &[
        Module::new(Part::Engine, [0.0, 0.1, -2.6], [0.5, 0.3, 0.7], 100),
        Module::new(Part::Fuel, [0.95, 0.05, -0.92], [0.2, 0.22, 0.55], 60),
        Module::new(Part::Ammo, [0.0, 1.0, 2.4], [0.55, 0.36, 0.9], 60),
        Module::new(Part::Breech, [0.0, 0.42, 2.4], [0.6, 0.1, 0.8], 80),
        Module::crew(0, [-0.5, 1.0, -2.75], [0.25, 0.4, 0.3]),
        Module::crew(1, [0.5, 1.0, -2.75], [0.25, 0.4, 0.3]),
    ],
    canvas: false,
};

pub(super) const HIMARS: VehicleDef = VehicleDef {
    kind: KIND_HIMARS,
    name: "HIMARS",
    hp: 150,
    seats: HIMARS_SEATS,
    mounts: MOUNTS,
    // Run-flat tyres, six of them: shots and crashes do not take its wheels off.
    car_wheels: false,
    crew: Exposure::Armoured,
    seat_heads: &HIMARS_SEAT_HEADS,
    crew_guns: false,
    body: Body { drop_y: 1.3, heavy: true, ram: 2.5, crash: 0.4, belly: 5.0, fall: Fall::Settles, ..CAR },
    spec: Spec {
        half_extents: HIMARS_HALF_EXTENTS,
        // The chassis' 14 m³ of box at this is 16 tonnes, its weight loaded.
        density: 1130.0,
        wheel_radius: HIMARS_WHEEL_RADIUS,
        track_half: HIMARS_TRACK_HALF,
        axles: &HIMARS_AXLES_Z,
        hard_point_y: HIMARS_HARD_POINT_Y,
        tail_up: 0.0,
        suspension_rest: HIMARS_SUSPENSION_REST,
        // Under three tonnes on each of six wheels, with room for landing off a crest.
        max_suspension_force: 400_000.0,
        // About 4.5 m/s² from a standstill.
        engine_force: 72_000.0,
        drive: Drive::All,
        max_speed: HIMARS_MAX_SPEED,
        steer_lock: HIMARS_MAX_STEER,
        steer_axles: Spec::FRONT_STEER,
        turn_rate: 0.0,
        lift: Lift::Wheels,
        linear_damping: 0.05,
        // A tall load on a truck: its weight is held low, or it goes over at full lock.
        com_drop: 0.5,
        tank: Some(BOOST_FULL),
        buttons: Buttons::Boost,
        boost: Some(Boost::HEAVY),
        aims: false,
        solids: &[
            Solid { shape: Shape::Cuboid(CAB_HALF), at: CAB_AT, role: Role::Part },
            Solid { shape: Shape::Cylinder { half_height: PACK_HALF_HEIGHT, radius: PACK_RADIUS }, at: PACK_AT, role: Role::Part },
        ],
        tongue: 0.0,
        slide: 0.0,
        roll: 0.0,
        nose: 0.0,
        sweep: Spec::FLAT,
        steer_time: 0.0,
        steer_fade: STEER_FADE,
        // Too heavy to skip over water: it sinks and wades along the bed.
        skim: None,
        swim: None,
        bow: 0.0,
        profile: Spec::BOX,
        springs: Springs::FIRM,
        airframe: None,
        rotor: None,
        gait: None,
        arms: None,
        rear: Spec::ONE_BODY,
        runners: None,
    },
    armor: ARMOR,
    drone: None,
    mount_seat: None,
    board: None,
    exit: None,
    doors: NO_DOORS,
    folds: NO_FOLD,
};

/// The pack of six, laid by the gunner's look while they hold aim and the truck stands still.
const MOUNTS: &[MountDef] = &[MountDef {
    seat: HIMARS_GUNNER_SEAT,
    aim: Aim::Launcher { slew: HIMARS_SLEW, pitch: (HIMARS_PITCH_MIN, HIMARS_PITCH_MAX), pitch_slew: HIMARS_PITCH_SLEW, clear: HIMARS_PITCH_CLEAR, still: HIMARS_STILL },
    muzzle: Muzzle::Pack { ring: HIMARS_RING, hinge: HIMARS_HINGE, cells: &HIMARS_CELLS },
    fire: Fire::Guided { kind: KIND_GMLRS, speed: GMLRS_LAUNCH_SPEED, pitch: None },
    trigger: BUTTON_FIRE,
    cooldown: HIMARS_COOLDOWN_TICKS,
    spread: 0.0,
    recoil: 0.0,
    rock: MountDef::STEADY,
    heat: 0.0,
    ammo: Some(Ammo { full: HIMARS_ROCKETS, refill: Refill::Reload(HIMARS_RELOAD_TICKS) }),
    needs: &[Need::Breech],
    show: Show::Turret,
    eye: None,
    sight: false,
    stand_in: None,
}];
