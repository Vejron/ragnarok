//! The Spitfire: everything the game knows about it.

use super::*;

/// The Spitfire at its real size, 11.2 m across: a pilot alone behind glass (seat 0), who fires the two 20 mm
/// cannon in the wings and drops the Camel's bombs. It flies as the Camel does (see `wing` in
/// `crates/sim`), faster and tougher but a little wider in a turn. Same body axes as the car; the numbers are
/// measured off its model (`tools/vehicles/build_spitfire.py`).
pub const SPITFIRE_SEATS: usize = 1;
/// The fuselage box, from the propeller back to where the tail narrows. The tail, its fin and the wings are
/// weightless boxes beside it, in the hull frame.
pub const SPITFIRE_HALF_EXTENTS: [f32; 3] = [0.42, 0.55, 3.2];
pub const SPITFIRE_TAIL_CENTRE: [f32; 3] = [0.0, 0.15, 4.2];
pub const SPITFIRE_TAIL_HALF_EXTENTS: [f32; 3] = [0.2, 0.38, 1.0];
pub const SPITFIRE_FIN_CENTRE: [f32; 3] = [0.0, 0.7, 5.35];
pub const SPITFIRE_FIN_HALF_EXTENTS: [f32; 3] = [0.06, 0.75, 0.45];
/// As the Camel's (`PLANE_WING_*`): the wings' box, the middle of it the fuselage carries, and what either
/// side takes before it comes off, six 20 mm rounds.
pub const SPITFIRE_WING_CENTRE: [f32; 3] = [0.0, -0.47, -0.35];
pub const SPITFIRE_WING_HALF_EXTENTS: [f32; 3] = [5.6, 0.3, 1.1];
pub const SPITFIRE_WING_ROOT: f32 = 0.58;
pub const SPITFIRE_WING_HP: u8 = 120;
/// The main wheels under the wings, just ahead of its balance, and the tail wheel, a pair in the physics,
/// hung `SPITFIRE_TAIL_UP` higher: on the ground it sits back on it with its nose up. The front pair steers.
pub const SPITFIRE_WHEEL_RADIUS: f32 = 0.29;
pub const SPITFIRE_TRACK_HALF: f32 = 0.95;
pub const SPITFIRE_AXLES_Z: [f32; 2] = [-0.997, 5.18];
pub const SPITFIRE_HARD_POINT_Y: f32 = -1.53;
pub const SPITFIRE_TAIL_UP: f32 = 1.585;
pub const SPITFIRE_SUSPENSION_REST: f32 = 0.3;
pub const SPITFIRE_MAX_STEER: f32 = 0.5;
/// How far below the hull's middle its main wheels' and its tail wheel's undersides are as it stands, metres.
pub const SPITFIRE_MAIN_FOOT: f32 = 1.98;
pub const SPITFIRE_TAIL_FOOT: f32 = 0.5;
/// Acceleration the engine gives at full throttle, m/s².
pub const SPITFIRE_THRUST: f32 = 9.0;
/// Air drag per (m/s)², which tops a level flight out at about 62 m/s on full throttle and 48 at cruise.
pub const SPITFIRE_DRAG: f32 = SPITFIRE_THRUST / (62.0 * 62.0);
/// Its wings stall below this airspeed, carry it level above the next, and its controls are tuned for the last, m/s.
pub const SPITFIRE_STALL_SPEED: f32 = 19.0;
pub const SPITFIRE_LEVEL_SPEED: f32 = 32.0;
pub const SPITFIRE_CRUISE_SPEED: f32 = 48.0;
/// Turn rates at full deflection, rad/s: it pitches and rolls a little more slowly than the Camel.
pub const SPITFIRE_PITCH_RATE: f32 = 1.6;
pub const SPITFIRE_ROLL_RATE: f32 = 3.4;
pub const SPITFIRE_YAW_RATE: f32 = 0.6;
/// The most the wings can pull, m/s² (about 5.5 g).
pub const SPITFIRE_MAX_LIFT: f32 = 56.0;
/// The muzzles of the two cannon, one in each wing, which fire in turn, and how far ahead of them their
/// rounds cross in front of the nose, metres.
pub const SPITFIRE_GUN_PIVOTS: [[f32; 3]; 2] = [[-2.032, -0.518, -2.481], [2.032, -0.518, -2.481]];
pub const SPITFIRE_GUN_CONVERGE: f32 = 100.0;
/// Twelve rounds a second between them, two more than the Camel's, which heat them as fast.
pub const SPITFIRE_GUN_COOLDOWN_TICKS: u32 = 5;
pub const SPITFIRE_GUN_HEAT: f32 = 10.0;
/// The bomb rack under the belly, between the radiators, which works as the Camel's does (`PLANE_BOMB*`).
pub const SPITFIRE_BOMB_PIVOT: [f32; 3] = [0.0, -0.93, 0.1];
/// The pilot under the hood.
pub const SPITFIRE_SEAT_HEADS: [[f32; 3]; 1] = [[0.0, 0.58, 0.72]];

/// How the Spitfire flies.
const SPITFIRE_AIRFRAME: Airframe = Airframe {
    thrust: SPITFIRE_THRUST,
    drag: SPITFIRE_DRAG,
    stall_speed: SPITFIRE_STALL_SPEED,
    level_speed: SPITFIRE_LEVEL_SPEED,
    cruise_speed: SPITFIRE_CRUISE_SPEED,
    pitch_rate: SPITFIRE_PITCH_RATE,
    roll_rate: SPITFIRE_ROLL_RATE,
    yaw_rate: SPITFIRE_YAW_RATE,
    max_lift: SPITFIRE_MAX_LIFT,
    floats: None,
};

const WING_SOLIDS: [Solid; 3] = wing_solids(SPITFIRE_WING_CENTRE, SPITFIRE_WING_HALF_EXTENTS, SPITFIRE_WING_ROOT);
const WING_LEFT: Box3 = wing_panel(SPITFIRE_WING_CENTRE, SPITFIRE_WING_HALF_EXTENTS, SPITFIRE_WING_ROOT, -1.0);
const WING_RIGHT: Box3 = wing_panel(SPITFIRE_WING_CENTRE, SPITFIRE_WING_HALF_EXTENTS, SPITFIRE_WING_ROOT, 1.0);

/// The canopy over the pilot, from its sill to its top, over the back half of the fuselage box.
const CANOPY: Solid = Solid {
    shape: Shape::Glasshouse { foot: [-0.6, 0.6], top: [-0.3, 0.55], width: [0.33, 0.2], half_height: 0.13 },
    at: [0.0, 0.62, 0.68],
    role: Role::Shot,
};

/// Its canopy's glass, and a skin of thin alloy that machine guns tear through as they do canvas. The engine
/// fills the nose and the fuel tank is between it and the cockpit; the wings are on either side.
const ARMOR: Armor = Armor {
    plates: GLAZED.plates,
    modules: &[
        Module::new(Part::Engine, [0.0, 0.05, -2.2], [0.33, 0.35, 0.75], 120),
        Module::new(Part::Fuel, [0.0, 0.0, -0.9], [0.3, 0.3, 0.35], 90),
        Module::new(Part::WingLeft, WING_LEFT.centre, WING_LEFT.half, SPITFIRE_WING_HP),
        Module::new(Part::WingRight, WING_RIGHT.centre, WING_RIGHT.half, SPITFIRE_WING_HP),
    ],
    canvas: true,
};

pub(super) const SPITFIRE: VehicleDef = VehicleDef {
    kind: KIND_SPITFIRE,
    name: "Spitfire",
    hp: 170,
    seats: SPITFIRE_SEATS,
    mounts: MOUNTS,
    car_wheels: false,
    crew: Exposure::Glazed,
    seat_heads: &SPITFIRE_SEAT_HEADS,
    crew_guns: false,
    // It stands higher than the Camel, on its long legs.
    body: Body { drop_y: SPITFIRE_MAIN_FOOT + 0.07, ..WINGS },
    spec: Spec {
        half_extents: SPITFIRE_HALF_EXTENTS,
        // 5.9 m³ of fuselage is about 2.6 tonnes, the real one's loaded.
        density: 440.0,
        wheel_radius: SPITFIRE_WHEEL_RADIUS,
        track_half: SPITFIRE_TRACK_HALF,
        axles: &SPITFIRE_AXLES_Z,
        hard_point_y: SPITFIRE_HARD_POINT_Y,
        tail_up: SPITFIRE_TAIL_UP,
        suspension_rest: SPITFIRE_SUSPENSION_REST,
        max_suspension_force: 120_000.0,
        // The wheels only roll and steer; the propeller is a force on the body.
        engine_force: 0.0,
        drive: Drive::All,
        max_speed: 0.0,
        steer_lock: SPITFIRE_MAX_STEER,
        steer_axles: Spec::FRONT_STEER,
        turn_rate: 0.0,
        lift: Lift::Wing,
        // Drag is `SPITFIRE_DRAG`, by the square of the speed.
        linear_damping: 0.0,
        com_drop: 0.0,
        tank: None,
        buttons: Buttons::Drive,
        boost: Spec::NO_BOOST,
        aims: true,
        solids: &[
            CANOPY,
            WING_SOLIDS[0],
            WING_SOLIDS[1],
            WING_SOLIDS[2],
            Solid { shape: Shape::Cuboid(SPITFIRE_TAIL_HALF_EXTENTS), at: SPITFIRE_TAIL_CENTRE, role: Role::Part },
            Solid { shape: Shape::Cuboid(SPITFIRE_FIN_HALF_EXTENTS), at: SPITFIRE_FIN_CENTRE, role: Role::Part },
        ],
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
        springs: Springs::FIRM,
        airframe: Some(SPITFIRE_AIRFRAME),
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

/// The pilot's two wing cannon, which take turns and cross `SPITFIRE_GUN_CONVERGE` ahead, and the Camel's
/// bomb rack, which drops on crouch.
const MOUNTS: &[MountDef] = &[
    MountDef {
        seat: 0,
        aim: Aim::Converge { at: SPITFIRE_GUN_CONVERGE },
        muzzle: Muzzle::Turns(&SPITFIRE_GUN_PIVOTS),
        fire: pbv::CANNON.with_length(0.0),
        trigger: BUTTON_FIRE,
        cooldown: SPITFIRE_GUN_COOLDOWN_TICKS,
        spread: PBV_CANNON_SPREAD,
        recoil: 0.0,
        rock: MountDef::STEADY,
        heat: SPITFIRE_GUN_HEAT,
        ammo: None,
        needs: &[],
        show: Show::Guns,
        eye: None,
        sight: false,
        stand_in: None,
    },
    MountDef {
        seat: 0,
        aim: Aim::Fixed,
        muzzle: Muzzle::One(SPITFIRE_BOMB_PIVOT),
        fire: Fire::Drop { kind: PROJECTILE_BOMB, toss: [0.0; 3], ttl: SHELL_TTL_TICKS * 2 },
        trigger: BUTTON_CROUCH,
        cooldown: PLANE_BOMB_COOLDOWN_TICKS,
        spread: 0.0,
        recoil: 0.0,
        rock: MountDef::STEADY,
        heat: 0.0,
        ammo: Some(Ammo { full: PLANE_BOMBS, refill: Refill::Regrow(PLANE_BOMB_REGROW_TICKS) }),
        // The rack only lets go in the air, where the bomb has room to fall clear.
        needs: &[Need::Height(PLANE_BOMB_MIN_HEIGHT)],
        show: Show::Rack,
        eye: None,
        sight: false,
        stand_in: None,
    },
];
