//! The Bv 206: everything the game knows about it.

use super::*;

/// The Bv 206 (`KIND_BV206`): a tracked carrier of two cars with a joint between them, here a military
/// ambulance. The driver (seat 0) and a medic (seat 1) sit in the front car, and four more (seats 2 to
/// 5) in the ward in the rear car, whose door is at the back. Both cars' tracks are driven, and it
/// steers by bending at the joint. Light on wide tracks, unarmed, and its bodies are plastic: they stop
/// no bullet. Everyone aboard shows through its windows. It floats. Same body axes as the tank, the front car's.
pub const BV206_SEATS: usize = 6;
/// Half the box of either car, metres: 3 m long, 1.87 m wide over the tracks and 1.8 m deep from the
/// belly, 0.36 m off the ground, to the roof.
pub const BV206_HALF_EXTENTS: [f32; 3] = [0.935, 0.9, 1.5];
/// Road wheel radius with the track under it, metres.
pub const BV206_WHEEL_RADIUS: f32 = 0.26;
/// How far each track runs from the middle, metres.
pub const BV206_TRACK_HALF: f32 = 0.625;
/// Z of either car's two axles from its own middle, front first, metres: its first road wheel and its last.
pub const BV206_AXLES_Z: [f32; 2] = [-0.7, 0.6];
/// Z of the road wheels the model draws on either side with the vehicle straight, front first, metres:
/// four of the front car's and four of the rear one's.
pub const BV206_WHEELS_Z: [f32; 8] = [-0.7, -0.21, 0.19, 0.605, 3.012, 3.502, 3.902, 4.317];
/// Where the front car's middle settles over flat ground, metres: measured by `ride_heights_differ_between_cars`.
pub const BV206_RIDE_HEIGHT: f32 = 1.26;
pub const BV206_HARD_POINT_Y: f32 = -0.74;
/// Each car sinks 18 cm into its soft springs under its own weight.
pub const BV206_SUSPENSION_REST: f32 = 0.434;
/// Top speed on the flat, m/s (54 km/h).
pub const BV206_MAX_SPEED: f32 = 15.0;
/// How fast the rams bend it at full stick, rad/s, and how far, radians (45 degrees: by
/// 50 the front car's mudflaps are in the rear one's tracks).
pub const BV206_BEND_RATE: f32 = 1.2;
pub const BV206_BEND: f32 = 0.785;
/// Where the rear car's middle is with the vehicle straight, and the joint between the two, in the
/// front car's frame, metres (`JOINT` in build_bv206.py).
pub const BV206_REAR_AT: [f32; 3] = [0.0, 0.0, 3.88];
pub const BV206_JOINT: [f32; 3] = [0.0, -0.58, 1.93];
/// The first seat in the rear car.
pub const BV206_REAR_SEAT: usize = 2;
/// How deep either car floats, metres: a little over half of it is under.
pub const BV206_DRAFT: f32 = 1.0;
/// Top speed afloat, m/s (6 km/h), and how hard its tracks push it there, m/s².
pub const BV206_SWIM_SPEED: f32 = 1.8;
pub const BV206_SWIM_THRUST: f32 = 1.5;
/// Where whoever cannot step out by the ward's door stands (it floats), straight (the middle of a standing
/// soldier): behind that door.
pub const BV206_DOOR_EXIT: [f32; 3] = [0.0, -0.3, 6.2];
/// The driver on the left, the medic beside them, and the ward's two rows, straight (`HEADS` in build_bv206.py).
pub const BV206_SEAT_HEADS: [[f32; 3]; 6] = [[-0.42, 0.58, -0.45], [0.42, 0.58, -0.45], [-0.5, 0.54, 3.3], [0.5, 0.54, 3.3], [-0.5, 0.54, 4.3], [0.5, 0.54, 4.3]];
/// The driver's door, whose mirror is the medic's, and the ward's at the back, measured off the model
/// (`build_bv206.py` prints them): the hinge, the length and the height of each.
pub const BV206_DOOR: DoorDef = DoorDef::front([-0.926, -0.3, -1.1], 0.867, 1.09);
pub const BV206_BACK_DOOR: DoorDef = DoorDef::back([BV206_REAR_SEAT, BV206_SEATS - 1], [-0.64, -0.35, 5.279], 1.28, 1.055);

/// The front car's side outline, `[z, y]`: its nose and windscreen as one slope up to the roof, the bins
/// behind the cab falling away a little, and the underside swept up at both ends over the tracks.
const FRONT: &[[f32; 2]] = &[[-1.5, 0.1], [-1.14, 0.9], [1.2, 0.9], [1.5, 0.7], [1.5, -0.55], [1.2, -0.9], [-1.05, -0.9], [-1.5, -0.45]];
/// The rear car's, from its own middle: a box with its edges taken off.
const WARD: &[[f32; 2]] = &[[-1.5, 0.7], [-1.35, 0.9], [1.35, 0.9], [1.5, 0.7], [1.5, -0.55], [1.2, -0.9], [-1.2, -0.9], [-1.5, -0.55]];

/// Glass-fibre bodies, which stop nothing: a round goes through them, as through the windows, to whoever
/// is behind. The engine is in
/// the nose, beside the driver's feet; the fuel under the floor at the back of the front car.
const ARMOR: Armor = Armor {
    plates: GLAZED.plates,
    modules: &[
        Module::new(Part::TrackLeft, [-0.625, -0.65, 1.94], [0.31, 0.3, 3.44], 45).over(&BV206_WHEELS_Z),
        Module::new(Part::TrackRight, [0.625, -0.65, 1.94], [0.31, 0.3, 3.44], 45).over(&BV206_WHEELS_Z),
        Module::new(Part::Engine, [0.0, -0.2, -1.1], [0.4, 0.3, 0.35], 70),
        Module::new(Part::Transmission, [0.0, -0.6, 0.0], [0.3, 0.2, 0.7], 80),
        Module::new(Part::Fuel, [0.0, -0.3, 1.2], [0.6, 0.2, 0.25], 60),
    ],
    canvas: false,
};

/// The rear car: the running gear, the springs and the half of the engine's pull that either car has,
/// under the lighter of the two bodies.
const REAR_CAR: Spec = Spec {
    half_extents: BV206_HALF_EXTENTS,
    // 10.1 m³ of box is 2.3 tonnes with its load, and the front car's 2.9: 5.2 tonnes together.
    density: 230.0,
    wheel_radius: BV206_WHEEL_RADIUS,
    track_half: BV206_TRACK_HALF,
    axles: &BV206_AXLES_Z,
    hard_point_y: BV206_HARD_POINT_Y,
    tail_up: 0.0,
    suspension_rest: BV206_SUSPENSION_REST,
    max_suspension_force: 150_000.0,
    // With as much again in the front car: about 5 m/s² away from a standstill between them.
    engine_force: 13_000.0,
    drive: Drive::All,
    max_speed: BV206_MAX_SPEED,
    steer_lock: 0.0,
    steer_axles: Spec::FRONT_STEER,
    turn_rate: BV206_BEND_RATE,
    lift: Lift::Wheels,
    linear_damping: 0.05,
    // The running gear and the load on the floor are low, and the bodies above them light.
    com_drop: 0.4,
    tank: Some(BOOST_FULL),
    buttons: Buttons::Boost,
    boost: Some(Boost::HEAVY),
    aims: false,
    solids: &[],
    tongue: 0.0,
    slide: 0.0,
    roll: 0.0,
    nose: 0.0,
    sweep: Spec::FLAT,
    steer_time: 0.0,
    steer_fade: STEER_FADE,
    skim: None,
    // It steers afloat as it does ashore, by bending, and its tracks alone do not turn it.
    swim: Some(Swim { draft: BV206_DRAFT, speed: BV206_SWIM_SPEED, thrust: BV206_SWIM_THRUST, turn: 0.0 }),
    bow: 0.0,
    profile: WARD,
    // As a tank's (`Springs::TANK`), on the four wheels of a car rather than a tank's six.
    springs: Springs { stiffness: 13.5, compression: 0.9, damping: 1.35, travel: 0.42 },
    airframe: None,
    rotor: None,
    gait: None,
    arms: None,
    runners: None,
    rear: Spec::ONE_BODY,
};

/// The front car, with the engine and the gearbox in it, and the rear car behind it on the joint.
const FRONT_CAR: Spec = Spec {
    density: 290.0,
    profile: FRONT,
    rear: Some(Rear { spec: &REAR_CAR, at: BV206_REAR_AT, joint: BV206_JOINT, bend: BV206_BEND, pitch: 0.4, twist: 0.5, hold: 13.0, first_seat: BV206_REAR_SEAT }),
    ..REAR_CAR
};

/// Heavy for what it touches (it pushes trees over and slides on its belly), but light and soft beside a tank. It is
/// set down from just over its ride height.
const BODY: Body = Body { drop_y: BV206_RIDE_HEIGHT + 0.04, ram: 1.5, crash: 0.6, ..TRACKS };

pub(super) const BV206: VehicleDef = VehicleDef {
    kind: KIND_BV206,
    name: "Bv 206 ambulance",
    hp: 110,
    seats: BV206_SEATS,
    mounts: &[],
    car_wheels: false,
    crew: Exposure::Glazed,
    seat_heads: &BV206_SEAT_HEADS,
    crew_guns: false,
    body: BODY,
    spec: FRONT_CAR,
    armor: ARMOR,
    drone: None,
    mount_seat: None,
    board: None,
    exit: Some(BV206_DOOR_EXIT),
    doors: &[BV206_DOOR, BV206_DOOR.mirrored(), BV206_BACK_DOOR],
    folds: NO_FOLD,
};
