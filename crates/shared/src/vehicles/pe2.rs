//! The Pe-2: everything the game knows about it.

use super::*;

/// The Petlyakov Pe-2 at its real size, 17.2 m across and 12.7 m long: a light bomber with two engines, whose
/// pilot (seat 0) fires the two 20 mm cannon in its nose and drops its twelve bombs, and whose gunner (seat 1)
/// sits behind them under a glass dome with a machine gun that covers its tail. It flies as the Camel does
/// (see `wing` in `crates/sim`) and about as fast, but turns and rolls far more slowly than the fighters and
/// takes much more. Same body axes as the car; the numbers are measured off its model
/// (`tools/vehicles/build_pe2.py`).
pub const PE2_SEATS: usize = 2;
/// The fuselage box, from the nose back to behind the wings. The tail, the fins, the engines and the wings are
/// weightless boxes beside it, in the hull frame.
pub const PE2_HALF_EXTENTS: [f32; 3] = [0.6, 0.7, 4.0];
pub const PE2_TAIL_CENTRE: [f32; 3] = [0.0, 0.17, 6.2];
pub const PE2_TAIL_HALF_EXTENTS: [f32; 3] = [0.3, 0.33, 2.2];
/// The right-hand fin and the right-hand engine; the left ones are their mirrors.
pub const PE2_FIN_CENTRE: [f32; 3] = [2.52, 0.8, 7.43];
pub const PE2_FIN_HALF_EXTENTS: [f32; 3] = [0.07, 0.84, 0.7];
pub const PE2_NACELLE_CENTRE: [f32; 3] = [2.36, -0.48, -0.15];
pub const PE2_NACELLE_HALF_EXTENTS: [f32; 3] = [0.43, 0.62, 2.2];
/// As the Camel's (`PLANE_WING_*`): the wings' box, and the middle of it, which stays whatever happens. The
/// engines hang on the middle, so a wing shot off takes neither with it. Either side takes ten 20 mm rounds.
pub const PE2_WING_CENTRE: [f32; 3] = [0.0, -0.05, 0.6];
pub const PE2_WING_HALF_EXTENTS: [f32; 3] = [8.58, 0.5, 1.4];
pub const PE2_WING_ROOT: f32 = 2.92;
pub const PE2_WING_HP: u8 = 200;
/// The main wheels under the engines, just ahead of its balance, and the tail wheel, a pair in the physics, hung
/// `PE2_TAIL_UP` higher: on the ground it sits back on it with its nose up. The front pair steers.
pub const PE2_WHEEL_RADIUS: f32 = 0.47;
pub const PE2_TRACK_HALF: f32 = 2.36;
pub const PE2_AXLES_Z: [f32; 2] = [-0.57, 6.15];
pub const PE2_HARD_POINT_Y: f32 = -1.795;
pub const PE2_TAIL_UP: f32 = 1.665;
pub const PE2_SUSPENSION_REST: f32 = 0.3;
pub const PE2_MAX_STEER: f32 = 0.5;
/// How far below the hull's middle its main wheels' and its tail wheel's undersides are as it stands, metres.
pub const PE2_MAIN_FOOT: f32 = 2.4;
pub const PE2_TAIL_FOOT: f32 = 0.88;
/// Acceleration the two engines give at full throttle, m/s².
pub const PE2_THRUST: f32 = 7.0;
/// Air drag per (m/s)², which tops a level flight out at about 54 m/s on full throttle and 42 at cruise.
pub const PE2_DRAG: f32 = PE2_THRUST / (54.0 * 54.0);
/// Its wings stall below this airspeed, carry it level above the next, and its controls are tuned for the last, m/s.
pub const PE2_STALL_SPEED: f32 = 20.0;
pub const PE2_LEVEL_SPEED: f32 = 32.0;
pub const PE2_CRUISE_SPEED: f32 = 42.0;
/// Turn rates at full deflection, rad/s: about two thirds of the Spitfire's nose up and half of its roll.
pub const PE2_PITCH_RATE: f32 = 1.1;
pub const PE2_ROLL_RATE: f32 = 1.8;
pub const PE2_YAW_RATE: f32 = 0.45;
/// The most the wings can pull, m/s² (about 4 g).
pub const PE2_MAX_LIFT: f32 = 40.0;
/// The muzzles of the two cannon in the top of its nose, which fire in turn along it, and how often: seven and a
/// half rounds a second between them, fewer than either fighter's.
pub const PE2_GUN_PIVOTS: [[f32; 3]; 2] = [[-0.17, 0.12, -4.08], [0.17, 0.12, -4.08]];
pub const PE2_GUN_COOLDOWN_TICKS: u32 = 8;
pub const PE2_GUN_HEAT: f32 = 14.0;
/// The gunner's machine gun under the dome, the seaplane's ring gun with a longer barrel: its pivot in the hull
/// frame, the barrel's length, how far it swings either side of straight astern, how far it dips and lifts, and its
/// rate. It rests pointing astern, and stops short of the canopy ahead of it on either side.
pub const PE2_REAR_PIVOT: [f32; 3] = [0.0, 0.88, -0.72];
pub const PE2_REAR_LENGTH: f32 = 1.0;
pub const PE2_REAR_YAW_LIMIT: f32 = 2.1;
pub const PE2_REAR_PITCH_MIN: f32 = -0.2;
pub const PE2_REAR_PITCH_MAX: f32 = 1.0;
/// The bombs, eight in the open bay in its belly and four under the wings' roots: the Camel's (`PLANE_BOMB*`),
/// let go from the middle of the bay, four a second while the pilot holds crouch. One is hung again every ten
/// seconds, so it has all twelve back in the two minutes the Camel takes for its four.
pub const PE2_BOMBS: u8 = 12;
pub const PE2_BOMB_PIVOT: [f32; 3] = [0.0, -1.1, 0.5];
pub const PE2_BOMB_COOLDOWN_TICKS: u32 = 15;
pub const PE2_BOMB_REGROW_TICKS: u32 = 10 * TICK_RATE;
/// The pilot under the canopy, and the gunner behind them, facing the tail with the gun before them.
pub const PE2_SEAT_HEADS: [[f32; 3]; 2] = [[0.0, 0.8, -1.62], [0.0, 0.84, -1.08]];
/// Whoever gets out stands on the grass beside the body, just behind the wing, where it is climbed into from.
pub const PE2_EXIT: [f32; 3] = [1.35, -0.5, 3.2];

/// How the Pe-2 flies.
const PE2_AIRFRAME: Airframe = Airframe {
    thrust: PE2_THRUST,
    drag: PE2_DRAG,
    stall_speed: PE2_STALL_SPEED,
    level_speed: PE2_LEVEL_SPEED,
    cruise_speed: PE2_CRUISE_SPEED,
    pitch_rate: PE2_PITCH_RATE,
    roll_rate: PE2_ROLL_RATE,
    yaw_rate: PE2_YAW_RATE,
    max_lift: PE2_MAX_LIFT,
    floats: None,
};

const WING_SOLIDS: [Solid; 3] = wing_solids(PE2_WING_CENTRE, PE2_WING_HALF_EXTENTS, PE2_WING_ROOT);
const WING_LEFT: Box3 = wing_panel(PE2_WING_CENTRE, PE2_WING_HALF_EXTENTS, PE2_WING_ROOT, -1.0);
const WING_RIGHT: Box3 = wing_panel(PE2_WING_CENTRE, PE2_WING_HALF_EXTENTS, PE2_WING_ROOT, 1.0);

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
const SOLIDS: [Solid; 25] = [
    // The canopy and the gunner's dome, from the sill to the roof: all glass (`GLAZED`).
    Solid { shape: Shape::Glasshouse { foot: [-1.05, 1.05], top: [-0.6, 0.85], width: [0.42, 0.2], half_height: 0.19 }, at: [0.0, 0.84, -1.45], role: Role::Hit },
    // The nose in two steps, the body with the bomb bay, and the tail in two more.
    hit([0.28, 0.26, 0.5], [0.0, -0.02, -3.65]),
    hit([0.45, 0.48, 0.45], [0.0, -0.03, -2.7]),
    hit([0.6, 0.69, 2.45], [0.0, 0.0, 0.2]),
    hit([0.45, 0.52, 1.3], [0.0, 0.12, 3.95]),
    hit([0.28, 0.32, 1.6], [0.0, 0.17, 6.85]),
    // The engines, and the wings between and outside them, which rise and narrow towards their tips.
    hit([0.43, 0.6, 2.2], mirrored(PE2_NACELLE_CENTRE)),
    hit([0.43, 0.6, 2.2], PE2_NACELLE_CENTRE),
    hit([PE2_WING_ROOT, 0.2, 1.65], [0.0, -0.36, 0.65]),
    hit([1.39, 0.27, 1.3], [-4.31, -0.17, 0.6]),
    hit([1.39, 0.27, 1.3], [4.31, -0.17, 0.6]),
    hit([1.4, 0.24, 0.68], [-7.1, 0.21, 0.55]),
    hit([1.4, 0.24, 0.68], [7.1, 0.21, 0.55]),
    // The tailplane and the fins at its ends.
    hit([2.5, 0.2, 0.75], [0.0, 0.32, 7.45]),
    hit(PE2_FIN_HALF_EXTENTS, mirrored(PE2_FIN_CENTRE)),
    hit(PE2_FIN_HALF_EXTENTS, PE2_FIN_CENTRE),
    WING_SOLIDS[0],
    WING_SOLIDS[1],
    WING_SOLIDS[2],
    part(PE2_TAIL_HALF_EXTENTS, PE2_TAIL_CENTRE),
    part([2.5, 0.2, 0.75], [0.0, 0.32, 7.45]),
    part(PE2_FIN_HALF_EXTENTS, mirrored(PE2_FIN_CENTRE)),
    part(PE2_FIN_HALF_EXTENTS, PE2_FIN_CENTRE),
    part(PE2_NACELLE_HALF_EXTENTS, mirrored(PE2_NACELLE_CENTRE)),
    part(PE2_NACELLE_HALF_EXTENTS, PE2_NACELLE_CENTRE),
];

/// Its canopy's glass, and a skin of thin alloy that machine guns tear through as they do canvas. An engine is in
/// each nacelle and the two are one part: what hurts either is felt in both, and either shot out stops it. The
/// fuel is behind the bomb bay, and the wings are outside the engines.
const ARMOR: Armor = Armor {
    plates: GLAZED.plates,
    modules: &[
        Module::new(Part::Engine, [-2.36, -0.35, -1.5], [0.35, 0.4, 0.8], 180),
        Module::new(Part::Engine, [2.36, -0.35, -1.5], [0.35, 0.4, 0.8], 180),
        Module::new(Part::Fuel, [0.0, 0.0, 2.1], [0.4, 0.4, 0.45], 130),
        Module::new(Part::WingLeft, WING_LEFT.centre, WING_LEFT.half, PE2_WING_HP),
        Module::new(Part::WingRight, WING_RIGHT.centre, WING_RIGHT.half, PE2_WING_HP),
    ],
    canvas: true,
};

pub(super) const PE2: VehicleDef = VehicleDef {
    kind: KIND_PE2,
    name: "Pe-2",
    hp: 250,
    seats: PE2_SEATS,
    mounts: MOUNTS,
    car_wheels: false,
    crew: Exposure::Glazed,
    seat_heads: &PE2_SEAT_HEADS,
    crew_guns: false,
    // It stands high, on long legs under its engines.
    body: Body { drop_y: PE2_MAIN_FOOT + 0.07, ..WINGS },
    spec: Spec {
        half_extents: PE2_HALF_EXTENTS,
        // 13.4 m³ of fuselage is about 7.5 tonnes, the real one's loaded.
        density: 560.0,
        wheel_radius: PE2_WHEEL_RADIUS,
        track_half: PE2_TRACK_HALF,
        axles: &PE2_AXLES_Z,
        hard_point_y: PE2_HARD_POINT_Y,
        tail_up: PE2_TAIL_UP,
        suspension_rest: PE2_SUSPENSION_REST,
        max_suspension_force: 350_000.0,
        // The wheels only roll and steer; the propellers are a force on the body.
        engine_force: 0.0,
        drive: Drive::All,
        max_speed: 0.0,
        steer_lock: PE2_MAX_STEER,
        steer_axles: Spec::FRONT_STEER,
        turn_rate: 0.0,
        lift: Lift::Wing,
        // Drag is `PE2_DRAG`, by the square of the speed.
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
        // Its wheels are wide apart under a thin body: any stiffer dampers would rock it on them where it stands.
        springs: Springs { stiffness: 25.0, compression: 1.2, damping: 1.5, travel: 0.3 },
        airframe: Some(PE2_AIRFRAME),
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
    exit: Some(PE2_EXIT),
    doors: NO_DOORS,
    folds: NO_FOLD,
};

/// The gunner's machine gun over its tail, the pilot's two nose cannon, which take turns, and the bombs, which
/// drop on crouch.
const MOUNTS: &[MountDef] = &[
    MountDef {
        seat: 1,
        aim: Aim::Mount { centre: std::f32::consts::PI, yaw_limit: Some(PE2_REAR_YAW_LIMIT), pitch: (PE2_REAR_PITCH_MIN, PE2_REAR_PITCH_MAX), slew: PLANE_REAR_SLEW },
        muzzle: Muzzle::One(PE2_REAR_PIVOT),
        fire: plane::PLANE_GUN.with_length(PE2_REAR_LENGTH),
        trigger: BUTTON_FIRE,
        cooldown: PLANE_REAR_COOLDOWN_TICKS,
        spread: PLANE_GUN_SPREAD,
        recoil: 0.0,
        rock: MountDef::STEADY,
        heat: PLANE_REAR_HEAT,
        ammo: None,
        needs: &[],
        show: Show::Turret,
        eye: Some(Eye { back: GUNNER_BACK, up: GUNNER_UP, inside: None }),
        sight: false,
        stand_in: None,
    },
    MountDef {
        seat: 0,
        aim: Aim::Fixed,
        muzzle: Muzzle::Turns(&PE2_GUN_PIVOTS),
        fire: pbv::CANNON.with_length(0.0),
        trigger: BUTTON_FIRE,
        cooldown: PE2_GUN_COOLDOWN_TICKS,
        spread: PBV_CANNON_SPREAD,
        recoil: 0.0,
        rock: MountDef::STEADY,
        heat: PE2_GUN_HEAT,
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
        muzzle: Muzzle::One(PE2_BOMB_PIVOT),
        fire: Fire::Drop { kind: PROJECTILE_BOMB, toss: [0.0; 3], ttl: SHELL_TTL_TICKS * 2 },
        trigger: BUTTON_CROUCH,
        cooldown: PE2_BOMB_COOLDOWN_TICKS,
        spread: 0.0,
        recoil: 0.0,
        rock: MountDef::STEADY,
        heat: 0.0,
        ammo: Some(Ammo { full: PE2_BOMBS, refill: Refill::Regrow(PE2_BOMB_REGROW_TICKS) }),
        // The bombs only let go in the air, where they have room to fall clear.
        needs: &[Need::Height(PLANE_BOMB_MIN_HEIGHT)],
        show: Show::Rack,
        eye: None,
        sight: false,
        stand_in: None,
    },
];
