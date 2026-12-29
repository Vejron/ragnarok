//! The transport plane: everything the game knows about it.

use super::*;

/// A light transport with two turboprops and a ramp in its tail, 27 m long and 24 m across, that carries a Strf 90
/// and a PBV 302 and drops them by parachute (GAME-MODES.md#the-air-drop). Its pilot (seat 0) flies it as the
/// Pe-2 is flown (see `wing` in `crates/sim`), more slowly and more heavily, and it has no guns. Beside and behind
/// them sit two who only ride along (seats 1 and 2) and four riflemen in a row (seats 3 to 6). Same body axes as
/// the car, with the hull's middle where it balances, under its wings; the numbers are measured off its model
/// (`tools/vehicles/build_cargo_plane.py`).
pub const CARGO_PLANE_SEATS: usize = 7;
/// The middle of the fuselage, round the hold. The nose, the tail, the fin, the tailplane, the engines, the wheels'
/// fairings and the wings are weightless boxes beside it, in the hull frame.
pub const CARGO_PLANE_HALF_EXTENTS: [f32; 3] = [2.3, 2.05, 5.0];
pub const CARGO_PLANE_NOSE_CENTRE: [f32; 3] = [0.0, -0.2, -8.35];
pub const CARGO_PLANE_NOSE_HALF_EXTENTS: [f32; 3] = [1.9, 1.7, 3.35];
pub const CARGO_PLANE_TAIL_CENTRE: [f32; 3] = [0.0, 1.05, 9.7];
pub const CARGO_PLANE_TAIL_HALF_EXTENTS: [f32; 3] = [1.4, 0.95, 4.7];
pub const CARGO_PLANE_FIN_CENTRE: [f32; 3] = [0.0, 4.75, 12.6];
pub const CARGO_PLANE_FIN_HALF_EXTENTS: [f32; 3] = [0.25, 2.9, 1.6];
pub const CARGO_PLANE_TAILPLANE_CENTRE: [f32; 3] = [0.0, 1.78, 12.5];
pub const CARGO_PLANE_TAILPLANE_HALF_EXTENTS: [f32; 3] = [5.43, 0.17, 1.3];
/// The right-hand engine, with its propeller, and the fairing over the right-hand wheels; the left ones are their mirrors.
pub const CARGO_PLANE_NACELLE_CENTRE: [f32; 3] = [5.25, 1.28, -1.5];
pub const CARGO_PLANE_NACELLE_HALF_EXTENTS: [f32; 3] = [0.68, 0.85, 2.3];
pub const CARGO_PLANE_FAIRING_CENTRE: [f32; 3] = [2.4, -1.1, 0.2];
pub const CARGO_PLANE_FAIRING_HALF_EXTENTS: [f32; 3] = [0.4, 0.95, 3.6];
/// How far a blade reaches from the middle of its propeller, metres.
pub const CARGO_PLANE_PROP_RADIUS: f32 = 2.39;
/// As the Camel's (`PLANE_WING_*`): the wings' box, and the middle of it, which stays whatever happens. The
/// engines hang on the middle, so a wing shot off takes neither with it. Either side takes thirteen 20 mm rounds.
pub const CARGO_PLANE_WING_CENTRE: [f32; 3] = [0.0, 1.95, 0.85];
pub const CARGO_PLANE_WING_HALF_EXTENTS: [f32; 3] = [12.07, 0.4, 1.7];
pub const CARGO_PLANE_WING_ROOT: f32 = 6.0;
pub const CARGO_PLANE_WING_HP: u8 = 250;
/// The wheels in its nose, which steer, and the two pairs in their fairings just behind its balance, which brake. It
/// stands all but level on them, its hold's floor a metre over the ground.
pub const CARGO_PLANE_WHEEL_RADIUS: f32 = 0.65;
pub const CARGO_PLANE_TRACK_HALF: f32 = 2.43;
pub const CARGO_PLANE_AXLES_Z: [f32; 2] = [-8.64, 0.62];
pub const CARGO_PLANE_HARD_POINT_Y: f32 = -2.01;
pub const CARGO_PLANE_SUSPENSION_REST: f32 = 0.3;
pub const CARGO_PLANE_MAX_STEER: f32 = 0.7;
/// How far below the hull's middle the undersides of its nose wheels and its main wheels are as it stands, metres.
pub const CARGO_PLANE_NOSE_FOOT: f32 = 2.95;
pub const CARGO_PLANE_MAIN_FOOT: f32 = 2.81;
/// Acceleration the two engines give at full throttle, m/s².
pub const CARGO_PLANE_THRUST: f32 = 5.0;
/// Air drag per (m/s)², which tops a level flight out at about 48 m/s on full throttle and 37 at cruise.
pub const CARGO_PLANE_DRAG: f32 = CARGO_PLANE_THRUST / (48.0 * 48.0);
/// Its wings stall below this airspeed, carry it level above the next, and its controls are tuned for the last, m/s.
pub const CARGO_PLANE_STALL_SPEED: f32 = 20.0;
pub const CARGO_PLANE_LEVEL_SPEED: f32 = 32.0;
pub const CARGO_PLANE_CRUISE_SPEED: f32 = 37.0;
/// Turn rates at full deflection, rad/s: under the Pe-2's all round, and half its roll.
pub const CARGO_PLANE_PITCH_RATE: f32 = 0.9;
pub const CARGO_PLANE_ROLL_RATE: f32 = 0.9;
pub const CARGO_PLANE_YAW_RATE: f32 = 0.4;
/// The most the wings can pull, m/s² (about 2.5 g).
pub const CARGO_PLANE_MAX_LIFT: f32 = 25.0;
/// The hold's floor in the hull frame, from its front wall back to the hinge of the ramp, metres along the hull, how high it is, and half its
/// width between its walls.
pub const CARGO_PLANE_HOLD: [f32; 2] = [-7.5, 5.0];
pub const CARGO_PLANE_HOLD_FLOOR: f32 = -1.75;
pub const CARGO_PLANE_HOLD_HALF_WIDTH: f32 = 1.79;
/// How long the ramp is from its hinge, metres, and how long it takes to open or shut, seconds.
pub const CARGO_PLANE_RAMP_LENGTH: f32 = 3.6;
pub const CARGO_PLANE_RAMP_SECONDS: f32 = 2.5;
/// The pilot on the left of the flight deck, whoever rides along on the right of it and between and behind the
/// two, and the four riflemen in a row at the back of it.
pub const CARGO_PLANE_SEAT_HEADS: [[f32; 3]; 7] = [
    [-0.62, 1.15, -9.0],
    [0.62, 1.15, -9.0],
    [0.0, 1.15, -8.2],
    [-1.35, 1.1, -7.35],
    [-0.45, 1.1, -7.35],
    [0.45, 1.1, -7.35],
    [1.35, 1.1, -7.35],
];
/// Whoever gets out on the ground stands beside the crew's door, forward on its left.
pub const CARGO_PLANE_EXIT: [f32; 3] = [-2.95, -1.85, -7.2];
/// Whoever jumps goes off the end of the ramp, clear of the tail over it.
pub const CARGO_PLANE_JUMP: [f32; 3] = [0.0, -2.6, 9.4];

/// How the transport flies.
const AIRFRAME: Airframe = Airframe {
    thrust: CARGO_PLANE_THRUST,
    drag: CARGO_PLANE_DRAG,
    stall_speed: CARGO_PLANE_STALL_SPEED,
    level_speed: CARGO_PLANE_LEVEL_SPEED,
    cruise_speed: CARGO_PLANE_CRUISE_SPEED,
    pitch_rate: CARGO_PLANE_PITCH_RATE,
    roll_rate: CARGO_PLANE_ROLL_RATE,
    yaw_rate: CARGO_PLANE_YAW_RATE,
    max_lift: CARGO_PLANE_MAX_LIFT,
    floats: None,
};

const WING_SOLIDS: [Solid; 3] = wing_solids(CARGO_PLANE_WING_CENTRE, CARGO_PLANE_WING_HALF_EXTENTS, CARGO_PLANE_WING_ROOT);
const WING_LEFT: Box3 = wing_panel(CARGO_PLANE_WING_CENTRE, CARGO_PLANE_WING_HALF_EXTENTS, CARGO_PLANE_WING_ROOT, -1.0);
const WING_RIGHT: Box3 = wing_panel(CARGO_PLANE_WING_CENTRE, CARGO_PLANE_WING_HALF_EXTENTS, CARGO_PLANE_WING_ROOT, 1.0);

/// `at` on the other side of the hull.
const fn mirrored([x, y, z]: [f32; 3]) -> [f32; 3] {
    [-x, y, z]
}

/// A box that only the physics meets.
const fn part(half: [f32; 3], at: [f32; 3]) -> Solid {
    Solid { shape: Shape::Cuboid(half), at, role: Role::Part }
}

/// A box that only rounds meet.
const fn hit(half: [f32; 3], at: [f32; 3]) -> Solid {
    Solid { shape: Shape::Cuboid(half), at, role: Role::Hit }
}

/// Its solids: first what rounds meet, which follows its own outline, and then the boxes that meet the world.
const SOLIDS: [Solid; 30] = [
    // The flight deck's windows, from their sill to the roof: all glass (`GLAZED`).
    Solid { shape: Shape::Glasshouse { foot: [-0.85, 0.75], top: [0.0, 0.75], width: [1.55, 1.0], half_height: 0.5 }, at: [0.0, 0.95, -9.5], role: Role::Hit },
    // The nose in two steps and the body behind the flight deck, the body round the hold, and the tail in three more
    // as its belly rises to the tailplane.
    hit([1.0, 0.95, 0.75], [0.0, -0.6, -11.2]),
    hit([1.7, 1.25, 0.95], [0.0, -0.8, -9.5]),
    hit([2.1, 1.9, 1.8], [0.0, -0.1, -6.8]),
    hit([2.25, 2.0, 5.0], [0.0, 0.0, 0.0]),
    hit([2.0, 1.65, 1.6], [0.0, 0.4, 6.6]),
    hit([1.6, 1.2, 1.6], [0.0, 0.85, 9.8]),
    hit([0.95, 0.65, 1.8], [0.0, 1.4, 13.2]),
    // The fairings over the wheels, the engines, and the wings between and outside them, which narrow towards their tips.
    hit(CARGO_PLANE_FAIRING_HALF_EXTENTS, mirrored(CARGO_PLANE_FAIRING_CENTRE)),
    hit(CARGO_PLANE_FAIRING_HALF_EXTENTS, CARGO_PLANE_FAIRING_CENTRE),
    hit([0.68, 0.85, 1.9], mirrored([5.25, 1.28, -1.1])),
    hit([0.68, 0.85, 1.9], [5.25, 1.28, -1.1]),
    hit([CARGO_PLANE_WING_ROOT, 0.36, 1.9], [0.0, 1.95, 1.0]),
    hit([1.55, 0.3, 1.65], [-7.55, 1.97, 0.9]),
    hit([1.55, 0.3, 1.65], [7.55, 1.97, 0.9]),
    hit([1.48, 0.24, 1.35], [-10.58, 2.02, 0.7]),
    hit([1.48, 0.24, 1.35], [10.58, 2.02, 0.7]),
    // The tailplane, and the fin in two steps.
    hit([5.43, 0.17, 1.25], CARGO_PLANE_TAILPLANE_CENTRE),
    hit([0.32, 1.45, 2.2], [0.0, 3.35, 12.1]),
    hit([0.22, 1.45, 1.4], [0.0, 6.25, 12.95]),
    WING_SOLIDS[0],
    WING_SOLIDS[1],
    WING_SOLIDS[2],
    part(CARGO_PLANE_NOSE_HALF_EXTENTS, CARGO_PLANE_NOSE_CENTRE),
    part(CARGO_PLANE_TAIL_HALF_EXTENTS, CARGO_PLANE_TAIL_CENTRE),
    part(CARGO_PLANE_TAILPLANE_HALF_EXTENTS, CARGO_PLANE_TAILPLANE_CENTRE),
    part(CARGO_PLANE_FIN_HALF_EXTENTS, CARGO_PLANE_FIN_CENTRE),
    part(CARGO_PLANE_NACELLE_HALF_EXTENTS, mirrored(CARGO_PLANE_NACELLE_CENTRE)),
    part(CARGO_PLANE_NACELLE_HALF_EXTENTS, CARGO_PLANE_NACELLE_CENTRE),
    part([2.8, 0.95, 3.6], [0.0, -1.1, 0.2]),
];

/// The flight deck's glass, and a skin of thin alloy that machine guns tear through as they do canvas. An engine is
/// in each nacelle and the two are one part, as the Pe-2's. The fuel is in the wing over the body, and the wings are
/// outside the engines.
const ARMOR: Armor = Armor {
    plates: GLAZED.plates,
    modules: &[
        Module::new(Part::Engine, [-5.25, 1.35, -1.8], [0.45, 0.5, 1.0], 230),
        Module::new(Part::Engine, [5.25, 1.35, -1.8], [0.45, 0.5, 1.0], 230),
        Module::new(Part::Fuel, [0.0, 1.95, 1.0], [2.0, 0.25, 1.0], 200),
        Module::new(Part::WingLeft, WING_LEFT.centre, WING_LEFT.half, CARGO_PLANE_WING_HP),
        Module::new(Part::WingRight, WING_RIGHT.centre, WING_RIGHT.half, CARGO_PLANE_WING_HP),
    ],
    canvas: true,
};

pub(super) const CARGO_PLANE: VehicleDef = VehicleDef {
    kind: KIND_CARGO_PLANE,
    name: "Transport plane",
    hp: 250,
    seats: CARGO_PLANE_SEATS,
    mounts: &[],
    car_wheels: false,
    crew: Exposure::Glazed,
    seat_heads: &CARGO_PLANE_SEAT_HEADS,
    crew_guns: false,
    // It is several times the Pe-2's size: a hit does it little more than half the harm.
    body: Body { drop_y: CARGO_PLANE_MAIN_FOOT + 0.07, tough: 0.55, fall: Fall::Settles, ..WINGS },
    spec: Spec {
        half_extents: CARGO_PLANE_HALF_EXTENTS,
        // 189 m³ of fuselage is about 34 tonnes, with what it carries.
        density: 180.0,
        wheel_radius: CARGO_PLANE_WHEEL_RADIUS,
        track_half: CARGO_PLANE_TRACK_HALF,
        axles: &CARGO_PLANE_AXLES_Z,
        hard_point_y: CARGO_PLANE_HARD_POINT_Y,
        tail_up: 0.0,
        suspension_rest: CARGO_PLANE_SUSPENSION_REST,
        max_suspension_force: 1_500_000.0,
        // The wheels only roll and steer; the propellers are a force on the body.
        engine_force: 0.0,
        drive: Drive::All,
        max_speed: 0.0,
        steer_lock: CARGO_PLANE_MAX_STEER,
        steer_axles: Spec::FRONT_STEER,
        turn_rate: 0.0,
        lift: Lift::Wing,
        // Drag is `CARGO_PLANE_DRAG`, by the square of the speed.
        linear_damping: 0.0,
        com_drop: 0.0,
        tank: None,
        buttons: Buttons::Drive,
        boost: Spec::NO_BOOST,
        aims: true,
        solids: &SOLIDS,
        tongue: 0.0,
        slide: 0.0,
        roll: 0.0,
        nose: 0.0,
        sweep: Spec::FLAT,
        steer_time: 0.0,
        steer_fade: STEER_FADE,
        skim: None,
        swim: None,
        bow: 0.0,
        profile: Spec::BOX,
        // Nearly all its weight is on its main wheels, which sink a little deeper under it than the ones in its nose. Any
        // stiffer dampers so far out in front of its balance would rock it where it stands.
        springs: Springs { stiffness: 30.0, compression: 1.2, damping: 1.5, travel: 0.3 },
        airframe: Some(AIRFRAME),
        rotor: None,
        gait: None,
        arms: None,
        rear: Spec::ONE_BODY,
        runners: None,
    },
    armor: ARMOR,
    drone: None,
    mount_seat: None,
    board: Some(CARGO_PLANE_EXIT),
    exit: Some(CARGO_PLANE_EXIT),
    doors: NO_DOORS,
    folds: NO_FOLD,
};
