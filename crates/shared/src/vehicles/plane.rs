//! The triplane: everything the game knows about it.

use super::*;

/// The triplane: a Fokker Dr.I stretched into a two-seater, flown by a pilot (seat 0) who also fires the
/// two forward 20 mm cannon (the PBV's) and drops the bombs, with a gunner (seat 1) on a ring-mounted
/// machine gun behind. It rolls on
/// ray-cast wheels like a car, and in the air its wings hold it up once it is fast enough (see `wing` in
/// `physics/vehicle.rs`). Same body axes as the car.
pub const PLANE_SEATS: usize = 2;
/// The fuselage box. The wings are a second, weightless box (`PLANE_WING_*`), centred in the hull frame,
/// in three: the middle out to `PLANE_WING_ROOT` either side of the centre line, and each side's panels
/// beyond it, which can be shot off (`PLANE_WING_HP`).
pub const PLANE_HALF_EXTENTS: [f32; 3] = [0.5, 0.6, 2.8];
pub const PLANE_WING_CENTRE: [f32; 3] = [0.0, 0.45, -1.1];
pub const PLANE_WING_HALF_EXTENTS: [f32; 3] = [3.6, 0.85, 0.55];
pub const PLANE_WING_ROOT: f32 = 0.5;
/// What either side's wing panels take before they come off: four 20 mm rounds, or a dozen from a
/// machine gun. Hurt (half of it gone), they lift less.
pub const PLANE_WING_HP: u8 = 80;
pub const PLANE_WHEEL_RADIUS: f32 = 0.35;
pub const PLANE_TRACK_HALF: f32 = 0.8;
/// The main gear ahead of the centre, the tail skid behind it. The front pair steers on the ground.
pub const PLANE_AXLES_Z: [f32; 2] = [-1.5, 2.4];
pub const PLANE_HARD_POINT_Y: f32 = -0.5;
pub const PLANE_SUSPENSION_REST: f32 = 0.3;
pub const PLANE_MAX_STEER: f32 = 0.5;
/// Acceleration the engine gives at full throttle, m/s². With the stick released it runs at
/// `PLANE_CRUISE_THROTTLE` of that, and with the stick pulled back the blip switch cuts it to `PLANE_IDLE_THROTTLE`.
pub const PLANE_THRUST: f32 = 7.8;
pub const PLANE_CRUISE_THROTTLE: f32 = 0.6;
pub const PLANE_IDLE_THROTTLE: f32 = 0.03;
/// Air drag per (m/s)², which tops a level flight out at about 54 m/s on full throttle and 42 at cruise.
pub const PLANE_DRAG: f32 = PLANE_THRUST / (54.0 * 54.0);
/// Below this airspeed (m/s) the wings stall: their lift fades out over the last 30% of it and the nose drops.
pub const PLANE_STALL_SPEED: f32 = 17.0;
/// Above this airspeed the wings carry the plane level by themselves; below it they carry less, by the square.
pub const PLANE_LEVEL_SPEED: f32 = 28.0;
/// The speed the controls are tuned for: they lose authority below it, by its square.
pub const PLANE_CRUISE_SPEED: f32 = 42.0;
/// How fast the wings turn the flight path towards where the nose points, per second, and how
/// fast the fin kills a sideslip.
pub const PLANE_AOA_GAIN: f32 = 4.0;
pub const PLANE_SIDE_GAIN: f32 = 3.0;
/// The most the wings can pull, m/s² (about 5 g).
pub const PLANE_MAX_LIFT: f32 = 52.0;
/// Turn rates at full deflection, rad/s, and how fast the body's spin follows them, per second.
pub const PLANE_PITCH_RATE: f32 = 1.7;
pub const PLANE_ROLL_RATE: f32 = 3.6;
pub const PLANE_YAW_RATE: f32 = 0.6;
pub const PLANE_RESPONSE: f32 = 6.0;
/// How hard a stalled plane drops its nose towards where it is going, rad/s.
pub const PLANE_STALL_DROP: f32 = 1.5;
/// What lopsided wings do by themselves, rad/s with one side gone at the stall speed (more faster, up to
/// half as much again, and in proportion with one side only hurt): the roll over towards the weaker side,
/// the turn after it and the nose dropping. A wing shot away spins the plane down out of control.
pub const PLANE_LOPSIDED_ROLL: f32 = 3.5;
pub const PLANE_LOPSIDED_YAW: f32 = 0.9;
pub const PLANE_LOPSIDED_PITCH: f32 = 0.7;
/// Where a plane with nobody at the stick points its nose, radians below the horizon: it glides down.
pub const PLANE_GLIDE_PITCH: f32 = -0.2;
/// Flying itself, the off-target angle (radians) beyond which the plane banks into the turn instead of
/// levelling its wings.
pub const PLANE_BANK_ANGLE: f32 = 0.2;
/// The steepest bank the plane rolls into by itself, radians (about 75°): past it the pull does the turning.
pub const PLANE_MAX_BANK: f32 = 1.3;
/// Rate asked for per radian the target is off the nose, as a share of the full rate.
pub const PLANE_AIM_GAIN: f32 = 2.0;
/// The pilot's mouse close to the nose: the plane points its guns at it with pitch and rudder, turning at
/// this many rad/s for each radian it is off, as far as its rates go.
pub const PLANE_POINT_GAIN: f32 = 3.5;
/// How far it banks while it points, radians for each radian the mouse is off to the side, and at most
/// (about 34°).
pub const PLANE_POINT_BANK: f32 = 1.2;
pub const PLANE_POINT_MAX_BANK: f32 = 0.6;
/// Up to the first of these angles off the nose (radians, about 11°) it only points; from there it goes
/// over to a banked turn, wholly by the second (about 34°).
pub const PLANE_POINT_ANGLES: [f32; 2] = [0.2, 0.6];
/// With the stick centred the nose settles back to the horizon at this share of full pitch per radian off it.
pub const PLANE_LEVEL_GAIN: f32 = 1.5;
/// Looking down the bomb sight, the share of the full yaw rate that A or D asks of the rudder: the
/// plane, its wings held level, swings its heading about 9° a second at cruise.
pub const PLANE_SIGHT_RUDDER: f32 = 0.3;
/// The engine fades out over the last 20 m below this height; the boundary walls stop at 200 m.
pub const PLANE_CEILING: f32 = 160.0;
/// Within this many metres of the edge of the world the plane is steered back towards the middle.
pub const PLANE_EDGE_MARGIN: f32 = 150.0;
/// The two forward guns on the cowling, which fire in turn along the nose: the PBV's 20 mm automatic
/// cannon (`PBV_CANNON_*`), ten rounds a second between them.
pub const PLANE_GUN_PIVOTS: [[f32; 3]; 2] = [[-0.16, 0.72, -2.0], [0.16, 0.72, -2.0]];
/// The rear ring gun's machine gun round: a hitscan out to `PLANE_GUN_RANGE`, metres, straying by up
/// to `PLANE_GUN_SPREAD` radians.
pub const PLANE_GUN_RANGE: f32 = 300.0;
pub const PLANE_GUN_SPREAD: f32 = 0.012;
/// What a machine gun round does to a soldier, and to a vehicle: a plane is all canvas, anything else
/// shrugs it off.
pub const PLANE_GUN_DAMAGE: u8 = 14;
pub const PLANE_GUN_PLANE_DAMAGE: u8 = 7;
pub const PLANE_GUN_VEHICLE_DAMAGE: u8 = 3;
/// The gunner's ring mount behind the pilot: a pivot in the hull frame, the barrel's length, how far
/// it lifts and dips, and its rate. It turns all the way round, but holds fire within
/// `PLANE_REAR_DEAD_ZONE` of the nose, where the pilot sits.
pub const PLANE_REAR_PIVOT: [f32; 3] = [0.0, 0.85, 0.7];
pub const PLANE_REAR_LENGTH: f32 = 0.9;
pub const PLANE_REAR_PITCH_MIN: f32 = -0.35;
pub const PLANE_REAR_PITCH_MAX: f32 = 1.0;
pub const PLANE_REAR_SLEW: f32 = 4.0;
pub const PLANE_REAR_DEAD_ZONE: f32 = 0.6;
pub const PLANE_REAR_COOLDOWN_TICKS: u32 = 8;
/// The ring gun heats by this much a round and cools by `GUN_COOL` a tick, out of 255. At 255 it jams
/// until it has cooled to `GUN_UNJAM`.
pub const PLANE_REAR_HEAT: f32 = 16.5;
/// Bombs on the rack under the fuselage, one dropped at most every `PLANE_BOMB_COOLDOWN_TICKS`. A
/// bomb leaves with the plane's velocity and falls; it bursts on the first thing it meets. The
/// rack gets one more every `PLANE_BOMB_REGROW_TICKS`, in the air or on the ground.
pub const PLANE_BOMBS: u8 = 4;
pub const PLANE_BOMB_PIVOT: [f32; 3] = [0.0, -0.85, -0.3];
pub const PLANE_BOMB_COOLDOWN_TICKS: u32 = 30;
/// The rack holds on to its bombs below this height above the ground, metres.
pub const PLANE_BOMB_MIN_HEIGHT: f32 = 4.0;
pub const PLANE_BOMB_REGROW_TICKS: u32 = 30 * TICK_RATE;
/// The pilot behind the wings, the gunner standing in the ring.
pub const PLANE_SEAT_HEADS: [[f32; 3]; 2] = [[0.0, 0.98, -0.45], [0.0, 1.15, 0.7]];

/// The rear ring gun's 7.92 mm round.
pub(super) const PLANE_GUN: Fire = Fire::Bullet { length: 0.0, damage: PLANE_GUN_DAMAGE, vehicle: PLANE_GUN_VEHICLE_DAMAGE, plane: PLANE_GUN_PLANE_DAMAGE, weapon: WEAPON_MG, range: PLANE_GUN_RANGE, pen: Pen::ball(10.0, 7.0, 300.0, 7.92) };

/// How the triplane flies: light, quick and tight in a turn.
const PLANE_AIRFRAME: Airframe = Airframe {
    thrust: PLANE_THRUST,
    drag: PLANE_DRAG,
    stall_speed: PLANE_STALL_SPEED,
    level_speed: PLANE_LEVEL_SPEED,
    cruise_speed: PLANE_CRUISE_SPEED,
    pitch_rate: PLANE_PITCH_RATE,
    roll_rate: PLANE_ROLL_RATE,
    yaw_rate: PLANE_YAW_RATE,
    max_lift: PLANE_MAX_LIFT,
    floats: None,
};

const PLANE_WING_LEFT: Box3 = wing_panel(PLANE_WING_CENTRE, PLANE_WING_HALF_EXTENTS, PLANE_WING_ROOT, -1.0);
const PLANE_WING_RIGHT: Box3 = wing_panel(PLANE_WING_CENTRE, PLANE_WING_HALF_EXTENTS, PLANE_WING_ROOT, 1.0);

/// The engine in the nose and the fuel tank ahead of the cockpit, and the wings on either side; the crew
/// are in the open.
const ARMOR: Armor = Armor {
    plates: SOFT.plates,
    modules: &[
        Module::new(Part::Engine, [0.0, 0.1, -2.35], [0.35, 0.35, 0.45], 90),
        Module::new(Part::Fuel, [0.0, 0.15, -1.5], [0.3, 0.25, 0.3], 70),
        Module::new(Part::WingLeft, PLANE_WING_LEFT.centre, PLANE_WING_LEFT.half, PLANE_WING_HP),
        Module::new(Part::WingRight, PLANE_WING_RIGHT.centre, PLANE_WING_RIGHT.half, PLANE_WING_HP),
    ],
    canvas: true,
};

pub(super) const PLANE: VehicleDef = VehicleDef {
    kind: KIND_PLANE,
    name: "Triplane",
    hp: 120,
    seats: PLANE_SEATS,
    mounts: MOUNTS,
    car_wheels: false,
    crew: Exposure::Open,
    seat_heads: &PLANE_SEAT_HEADS,
    crew_guns: false,
    body: WINGS,
    spec: Spec {
        half_extents: PLANE_HALF_EXTENTS,
        // 6.7 m³ of fuselage is about 600 kg, a Dr.I fully loaded. The wings are a weightless second box.
        density: 90.0,
        wheel_radius: PLANE_WHEEL_RADIUS,
        track_half: PLANE_TRACK_HALF,
        axles: &PLANE_AXLES_Z,
        hard_point_y: PLANE_HARD_POINT_Y,
        tail_up: 0.0,
        suspension_rest: PLANE_SUSPENSION_REST,
        max_suspension_force: 30_000.0,
        // The wheels only roll and steer; the propeller is a force on the body.
        engine_force: 0.0,
        drive: Drive::All,
        max_speed: 0.0,
        steer_lock: PLANE_MAX_STEER,
        steer_axles: Spec::FRONT_STEER,
        turn_rate: 0.0,
        lift: Lift::Wing,
        // Drag is `PLANE_DRAG`, by the square of the speed.
        linear_damping: 0.0,
        com_drop: 0.0,
        tank: None,
        fuel: Some(540.0),
        buttons: Buttons::Drive,
        boost: Spec::NO_BOOST,
        aims: true,
        solids: &wing_solids(PLANE_WING_CENTRE, PLANE_WING_HALF_EXTENTS, PLANE_WING_ROOT),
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
        airframe: Some(PLANE_AIRFRAME),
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

/// The gunner's ring-mounted machine gun behind the cockpit, the pilot's two forward 20 mm cannon,
/// which take turns, and the bomb rack, which drops on crouch.
const MOUNTS: &[MountDef] = &[
    MountDef {
        seat: 1,
        aim: Aim::Mount { centre: 0.0, yaw_limit: None, pitch: (PLANE_REAR_PITCH_MIN, PLANE_REAR_PITCH_MAX), slew: PLANE_REAR_SLEW },
        muzzle: Muzzle::One(PLANE_REAR_PIVOT),
        fire: PLANE_GUN.with_length(PLANE_REAR_LENGTH),
        trigger: BUTTON_FIRE,
        cooldown: PLANE_REAR_COOLDOWN_TICKS,
        spread: PLANE_GUN_SPREAD,
        recoil: 0.0,
        heat: PLANE_REAR_HEAT,
        ammo: None,
        needs: &[Need::Clear(PLANE_REAR_DEAD_ZONE)],
        show: Show::Turret,
        eye: Some(Eye { back: GUNNER_BACK, up: GUNNER_UP, inside: None }),
        sight: false,
        stand_in: None,
    },
    MountDef {
        seat: 0,
        aim: Aim::Fixed,
        muzzle: Muzzle::Turns(&PLANE_GUN_PIVOTS),
        fire: pbv::CANNON.with_length(0.0),
        trigger: BUTTON_FIRE,
        cooldown: PBV_CANNON_COOLDOWN_TICKS,
        spread: PBV_CANNON_SPREAD,
        recoil: 0.0,
        heat: PBV_CANNON_HEAT,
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
        muzzle: Muzzle::One(PLANE_BOMB_PIVOT),
        fire: Fire::Drop { kind: PROJECTILE_BOMB, toss: [0.0; 3], ttl: SHELL_TTL_TICKS * 2 },
        trigger: BUTTON_CROUCH,
        cooldown: PLANE_BOMB_COOLDOWN_TICKS,
        spread: 0.0,
        recoil: 0.0,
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
