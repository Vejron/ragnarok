//! The Skua: everything the game knows about it, in both its forms.

use super::*;

/// The Skua is one machine with two forms, each a kind of its own, and its pilot's `BUTTON_FOLD` swaps
/// one for the other where it stands or flies (`VehicleDef::folds`, VEHICLES.md#folding).
///
/// As a jet (`KIND_SKUA`) it has a long chined nose with the cockpit, a flat back with two wings swept
/// forward, a tail deck with two canted fins, and two engine nacelles side by side under them with
/// its arms stowed between. It flies as the Ion does (`Lift::Fighter`), heavier and faster: it hovers,
/// strafes, climbs straight up and never stalls, and landed it sits on its nacelles.
///
/// On its legs (`KIND_SKUA_ROBOT`) it is a man-shaped machine about 12.9 m tall. The nose stands on
/// its tip as its chest, canopy forward, and the back stands up behind it; its head, the hump behind
/// the jet's canopy, sits on top; the nacelles hang down as its legs, their nozzles its feet; the
/// arms come out to its shoulders, a cannon along each forearm; the wings fold down its back and the tail
/// deck stands off it as a pack. It walks as the walker does, leaps and hovers on the thrusters in
/// its feet, and turns its body to where its pilot looks.
///
/// The two forms share one hull frame: the robot's hull is its pelvis, a box in the middle of the jet's
/// fuselage, so a fold leaves the body where it was and the robot stands up from there on its legs.
pub const SKUA_SEATS: usize = 1;
/// The jet's fuselage as a box, metres: the physics' hull, which sets its mass and what it bumps.
pub const SKUA_HALF_EXTENTS: [f32; 3] = [1.0, 0.75, 3.5];
/// The skids under its belly as one box: its middle below the hull's, metres, and its half extents.
/// Landed, the hull's middle stands `SKUA_RIDE_HEIGHT` over the ground.
pub const SKUA_SKID_DROP: f32 = 1.1;
pub const SKUA_SKID_HALF: [f32; 3] = [0.9, 0.35, 2.4];
pub const SKUA_RIDE_HEIGHT: f32 = 1.45;
/// The nose ahead of the hull box, as a box rounds meet: its middle and its half extents, metres. The
/// jet is 12.5 m from the tip of its nose to its nozzles.
pub const SKUA_NOSE_AT: [f32; 3] = [0.0, 0.0, -4.6];
pub const SKUA_NOSE_HALF: [f32; 3] = [0.9, 0.7, 2.6];
/// The wing as a box: its middle, its half extents (a 10 m span), and how far out from the middle each
/// side's panel, which can be shot off, starts.
pub const SKUA_WING_CENTRE: [f32; 3] = [0.0, 0.3, 0.2];
pub const SKUA_WING_HALF: [f32; 3] = [5.0, 0.15, 1.7];
pub const SKUA_WING_ROOT: f32 = 1.6;
pub const SKUA_WING_HP: u8 = 80;
/// Its top speed with the throttle wide open, m/s (about 340 km/h), and what strafing and climbing
/// ask for, m/s.
pub const SKUA_TOP_SPEED: f32 = 95.0;
pub const SKUA_STRAFE_SPEED: f32 = 12.0;
pub const SKUA_CLIMB_SPEED: f32 = 14.0;
/// How quickly its velocity closes on what is asked of it, per second, and the hardest its engines
/// push, m/s².
pub const SKUA_GRIP: f32 = 1.2;
pub const SKUA_MAX_ACCEL: f32 = 26.0;
/// How fast W and S move the throttle, a share of full a second.
pub const SKUA_THROTTLE_RATE: f32 = 0.4;
/// Its turn rates, rad/s, and how quickly its spin follows them, per second.
pub const SKUA_PITCH_RATE: f32 = 1.5;
pub const SKUA_YAW_RATE: f32 = 1.4;
pub const SKUA_ROLL_RATE: f32 = 3.0;
pub const SKUA_RESPONSE: f32 = 6.0;
/// The two cannon in its forearms, which lie under its belly, fire in turn along the nose and cross
/// `SKUA_GUN_CONVERGE` metres ahead: their muzzles in the hull frame.
pub const SKUA_GUN_PIVOTS: [[f32; 3]; 2] = [[-1.12, -0.5, -2.0], [1.12, -0.5, -2.0]];
pub const SKUA_GUN_CONVERGE: f32 = 120.0;
/// The missile tubes in its back, which fire in turn, and what they hold: one regrows every
/// `SKUA_MISSILE_RELOAD` ticks.
pub const SKUA_TUBE_AT: [[f32; 3]; 2] = [[-1.3, 0.55, -0.25], [1.3, 0.55, -0.25]];
pub const SKUA_MISSILES: u8 = 4;
pub const SKUA_MISSILE_COOLDOWN: u32 = TICK_RATE;
pub const SKUA_MISSILE_RELOAD: u32 = 20 * TICK_RATE;
/// The pilot's head under the canopy, in the hull frame.
pub const SKUA_SEAT_HEADS: [[f32; 3]; 1] = [[0.0, 0.6, -4.6]];
/// Its armour all round, millimetres, at which a rifle, a machine gun, an autocannon (its own
/// included), the AT rifle and a 40 mm round all do nothing; a tank's shell, a Carl Gustaf and a bomb
/// get through. The canopy is its weak spot: thin enough for a rifle round, which goes on into the
/// pilot, and a round through it does `SKUA_CANOPY_WEAK` times the harm.
pub const SKUA_ARMOUR_MM: f32 = 50.0;
pub const SKUA_CANOPY_MM: f32 = 4.0;
pub const SKUA_CANOPY_WEAK: f32 = 3.0;

/// How long a fold is drawn for, seconds; the fastest the jet can be going when it folds onto its legs
/// near the ground, m/s; and how high over the ground it folds at any speed, metres, which is the
/// room the robot's feet need to slow it from flying speed.
pub const SKUA_FOLD_SECONDS: f32 = 2.2;
pub const SKUA_FOLD_MAX_SPEED: f32 = 14.0;
pub const SKUA_FOLD_CLEAR: f32 = 20.0;

/// The robot's pelvis as a box, metres: its physics' hull, in the middle of the jet's fuselage.
pub const SKUA_ROBOT_HALF_EXTENTS: [f32; 3] = [1.2, 0.75, 1.2];
/// Distance of each foot from the middle of the hull, sideways, metres, and how long a leg is from
/// the bottom of the pelvis to the ground unloaded: standing, its springs give about a tenth of a metre
/// under its weight. Its feet stand wider than its hips (`SKUA_HIP`), its legs splayed a little.
pub const SKUA_FOOT_HALF: f32 = 1.9;
pub const SKUA_LEG_LENGTH: f32 = 6.35;
/// How much shorter its legs are crouched, metres, and how fast they straighten, m/s: after a fold on
/// the ground it rises onto them at this.
pub const SKUA_CROUCH: f32 = 3.2;
pub const SKUA_RISE: f32 = 2.6;
/// Each leg as a box rounds meet: its half width and depth, metres. It hangs from the pelvis to
/// `SKUA_LEG_CLEARANCE` over the ground.
pub const SKUA_LEG_HALF_WIDTH: f32 = 0.45;
pub const SKUA_LEG_HALF_DEPTH: f32 = 0.55;
pub const SKUA_LEG_CLEARANCE: f32 = 0.4;
pub const SKUA_LEG_HP: u8 = 80;
/// Its chest and head over the pelvis, as a box: its middle and its half extents, metres. Standing,
/// the top of its head is about 12.9 m over the ground.
pub const SKUA_BODY_AT: [f32; 3] = [0.0, 2.95, 0.0];
pub const SKUA_BODY_HALF: [f32; 3] = [1.3, 2.2, 0.8];
/// How its legs are drawn (`client_core::fold`): the hip each hangs from in the robot's hull frame
/// (the right one; the left is its mirror), and the lengths of its thigh and its shin, metres. Together
/// with its foot they are a little longer than the leg stands, so its knees are always a little bent.
pub const SKUA_HIP: [f32; 3] = [1.1, -0.75, 0.0];
pub const SKUA_THIGH: f32 = 2.4;
pub const SKUA_SHIN: f32 = 3.3;
/// How long a stride is, heel to heel, and how high a foot is lifted in it, metres.
pub const SKUA_STRIDE: f32 = 5.0;
pub const SKUA_STEP_LIFT: f32 = 0.9;
/// Its top speed on its legs, m/s, and how fast it turns, rad/s.
pub const SKUA_WALK_SPEED: f32 = 8.0;
/// How fast it runs while its pilot holds run, m/s, and how long its stride is then, metres: longer
/// than its legs reach, so both its feet are off the ground between one footfall and the next.
pub const SKUA_RUN_SPEED: f32 = 14.0;
pub const SKUA_RUN_STRIDE: f32 = 7.0;
pub const SKUA_TURN_RATE: f32 = 1.3;
/// Its pod cannon on their arms: the body turns to point them, up to `SKUA_TORSO_LIMIT` either side of
/// the way the legs face, at `SKUA_ARM_SLEW` rad/s, and they tip between these pitches, radians.
/// `SKUA_ARM_PIVOT` is where the body turns, in the hull frame; the barrels are `SKUA_ARM_X` either
/// side of it and `SKUA_ARM_DROP` below, and `SKUA_ARM_LENGTH` long.
pub const SKUA_TORSO_LIMIT: f32 = 0.9;
pub const SKUA_ARM_PITCH_MIN: f32 = -0.6;
pub const SKUA_ARM_PITCH_MAX: f32 = 0.6;
pub const SKUA_ARM_SLEW: f32 = 2.2;
pub const SKUA_ARM_PIVOT: [f32; 3] = [0.0, 1.85, 0.0];
pub const SKUA_ARM_X: f32 = 2.5;
pub const SKUA_ARM_DROP: f32 = 0.4;
pub const SKUA_ARM_LENGTH: f32 = 2.6;
/// Where the robot's missiles leave it: a box on each shoulder.
pub const SKUA_ROBOT_TUBE_AT: [[f32; 3]; 2] = [[-1.0, 4.0, 0.7], [1.0, 4.0, 0.7]];
/// The thrusters in its feet: the fuel they hold, a leap's speed, the climb they hold, how fast they
/// carry it along and how high, m/s and metres.
pub const SKUA_JET_FUEL: f32 = 1.0;
pub const SKUA_LEAP_SPEED: f32 = 11.0;
pub const SKUA_JET_CLIMB: f32 = 7.0;
pub const SKUA_JET_SPEED: f32 = 18.0;
pub const SKUA_JET_CEILING: f32 = 80.0;
/// How hard they slow it when it is folded onto its legs faster than they carry it, m/s².
pub const SKUA_JET_BRAKE: f32 = 30.0;
/// Where it is boarded from and where its pilot is set down, in the robot's hull frame: between its
/// feet, and a few metres ahead of them.
pub const SKUA_ROBOT_BOARD: [f32; 3] = [0.0, -6.8, 0.0];
pub const SKUA_ROBOT_EXIT: [f32; 3] = [0.0, -6.8, -3.5];

/// How the jet flies: the Ion's way, heavier on its controls and a good deal faster.
const SKUA_FIGHTER: Fighter = Fighter {
    top_speed: SKUA_TOP_SPEED,
    strafe_speed: SKUA_STRAFE_SPEED,
    climb_speed: SKUA_CLIMB_SPEED,
    grip: SKUA_GRIP,
    max_accel: SKUA_MAX_ACCEL,
    throttle_rate: SKUA_THROTTLE_RATE,
    pitch_rate: SKUA_PITCH_RATE,
    yaw_rate: SKUA_YAW_RATE,
    roll_rate: SKUA_ROLL_RATE,
    response: SKUA_RESPONSE,
    aim_gain: ION_AIM_GAIN,
    bank: ION_BANK,
    max_bank: ION_MAX_BANK,
    ceiling: 220.0,
    tumble_roll: 3.0,
    tumble_pitch: 1.5,
};

const SKUA_WING_LEFT: Box3 = wing_panel(SKUA_WING_CENTRE, SKUA_WING_HALF, SKUA_WING_ROOT, -1.0);
const SKUA_WING_RIGHT: Box3 = wing_panel(SKUA_WING_CENTRE, SKUA_WING_HALF, SKUA_WING_ROOT, 1.0);
const WINGS: [Solid; 3] = wing_solids(SKUA_WING_CENTRE, SKUA_WING_HALF, SKUA_WING_ROOT);

/// The jet's solids: its skids and wings, which meet the world, and what rounds meet instead of its
/// box: the fuselage, the nose and the wing.
const JET_SOLIDS: [Solid; 7] = [
    Solid { shape: Shape::Cuboid(SKUA_SKID_HALF), at: [0.0, -SKUA_SKID_DROP, 0.0], role: Role::Part },
    WINGS[0],
    WINGS[1],
    WINGS[2],
    Solid { shape: Shape::Cuboid(SKUA_HALF_EXTENTS), at: [0.0; 3], role: Role::Hit },
    Solid { shape: Shape::Cuboid(SKUA_NOSE_HALF), at: SKUA_NOSE_AT, role: Role::Hit },
    Solid { shape: Shape::Cuboid(SKUA_WING_HALF), at: SKUA_WING_CENTRE, role: Role::Hit },
];

/// Its plating all round, on every solid rounds meet, and glancing off when struck at a slant.
const PLATING: Plate = Plate::hull("plating", Zone::Front, SKUA_ARMOUR_MM).anywhere().all_round().glances(72.0);

/// The jet's canopy, on top of the nose and down its sides to the sill, as rounds meet the nose's box.
const JET_CANOPY: [Plate; 2] = [
    Plate::hull("canopy", Zone::Top, SKUA_CANOPY_MM).anywhere().glances(85.0).weak(SKUA_CANOPY_WEAK).within(Box3::new([0.0, 0.7, -4.8], [0.5, 0.3, 1.3])),
    Plate::hull("canopy", Zone::Side, SKUA_CANOPY_MM).anywhere().glances(85.0).weak(SKUA_CANOPY_WEAK).within(Box3::new([0.0, 0.6, -4.8], [0.95, 0.1, 1.3])),
];

/// Heavy plate but for its canopy. The engines are in the tail, the fuel is behind the cockpit, and
/// each wing can be shot off.
const JET_ARMOR: Armor = Armor {
    plates: &[JET_CANOPY[0], JET_CANOPY[1], PLATING],
    modules: &[
        Module::new(Part::Engine, [0.0, -0.1, 2.4], [0.8, 0.5, 0.9], 90),
        Module::new(Part::Fuel, [0.0, 0.1, -0.6], [0.6, 0.45, 0.9], 70),
        Module::crew(0, [0.0, 0.2, -4.6], [0.4, 0.5, 0.6]),
        Module::new(Part::WingLeft, SKUA_WING_LEFT.centre, SKUA_WING_LEFT.half, SKUA_WING_HP),
        Module::new(Part::WingRight, SKUA_WING_RIGHT.centre, SKUA_WING_RIGHT.half, SKUA_WING_HP),
    ],
    canvas: false,
};

/// Landed on its skids, and built light: a crash does it twice a car's harm.
const JET_BODY: Body = Body { drop_y: SKUA_RIDE_HEIGHT + 0.2, crash: 2.0, belly: 3.0, flies: true, ..CAR };

/// The half height of a leg's box, from the pelvis to `SKUA_LEG_CLEARANCE` over the ground.
const LEG_HALF: f32 = (SKUA_LEG_LENGTH - SKUA_LEG_CLEARANCE) / 2.0;
const LEG_SHAPE: Shape = Shape::Cuboid([SKUA_LEG_HALF_WIDTH, LEG_HALF, SKUA_LEG_HALF_DEPTH]);
const LEG_Y: f32 = -SKUA_ROBOT_HALF_EXTENTS[1] - LEG_HALF;
/// How far out from the middle of the hull a leg's box is: halfway from its hip to its foot.
const LEG_X: f32 = (SKUA_HIP[0] + SKUA_FOOT_HALF) / 2.0;

/// The robot's solids. Its body over the pelvis meets the world. Its legs are only what rounds meet:
/// the springs carry it, and a fold on the ground starts it with them bent double.
const ROBOT_SOLIDS: [Solid; 5] = [
    Solid { shape: Shape::Cuboid(SKUA_BODY_HALF), at: SKUA_BODY_AT, role: Role::Part },
    Solid { shape: Shape::Cuboid(SKUA_ROBOT_HALF_EXTENTS), at: [0.0; 3], role: Role::Hit },
    Solid { shape: Shape::Cuboid(SKUA_BODY_HALF), at: SKUA_BODY_AT, role: Role::Hit },
    Solid { shape: LEG_SHAPE, at: [-LEG_X, LEG_Y, 0.0], role: Role::Hit },
    Solid { shape: LEG_SHAPE, at: [LEG_X, LEG_Y, 0.0], role: Role::Hit },
];

/// The robot's canopy: the nose stood on its tip is its chest, canopy forward, from its crotch up to
/// its breast, as the fold places it (`client_core::fold`, with its body turned straight ahead).
const ROBOT_CANOPY: Plate = Plate::hull("canopy", Zone::Front, SKUA_CANOPY_MM).anywhere().glances(85.0).weak(SKUA_CANOPY_WEAK).within(Box3::new([0.0, 0.9, -1.0], [0.5, 1.3, 0.6]));

/// The same machine stood up, as heavily plated but for its canopy: the engines are in its pelvis
/// now, the fuel and the pilot in its body behind the canopy, and its legs can be shot away as its
/// wings could.
const ROBOT_ARMOR: Armor = Armor {
    plates: &[ROBOT_CANOPY, PLATING],
    modules: &[
        Module::new(Part::Engine, [0.0, 0.0, 0.2], [0.8, 0.5, 0.8], 90),
        Module::new(Part::Fuel, [0.0, 3.2, 0.2], [0.6, 0.7, 0.45], 70),
        Module::crew(0, [0.0, 1.5, -0.35], [0.4, 0.6, 0.4]),
        Module::new(Part::LegLeft, [-LEG_X, LEG_Y, 0.0], [SKUA_LEG_HALF_WIDTH, LEG_HALF, SKUA_LEG_HALF_DEPTH], SKUA_LEG_HP),
        Module::new(Part::LegRight, [LEG_X, LEG_Y, 0.0], [SKUA_LEG_HALF_WIDTH, LEG_HALF, SKUA_LEG_HALF_DEPTH], SKUA_LEG_HP),
    ],
    canvas: false,
};

/// It stands as high as its legs hold it, and falls over when its health is gone.
const ROBOT_BODY: Body = Body { drop_y: SKUA_LEG_LENGTH + SKUA_ROBOT_HALF_EXTENTS[1], legs: SKUA_LEG_LENGTH, crash: 0.5, fall: Fall::Topples, ..CAR };

/// How it walks: the walker's way on longer, stiffer legs, which bend to crouch and straighten at a set
/// pace.
const SKUA_GAIT: Gait = Gait {
    foot_half: SKUA_FOOT_HALF,
    leg_length: SKUA_LEG_LENGTH,
    crouch: SKUA_CROUCH,
    crouch_lean: 0.1,
    max_speed: SKUA_WALK_SPEED,
    reverse_share: 0.5,
    // Running, it leans into it by about nine degrees: its hull's weight carries the lean further than
    // this asks for.
    run: SKUA_RUN_SPEED / SKUA_WALK_SPEED,
    run_lean: 0.04,
    accel: 5.0,
    brake: 7.0,
    turn_rate: SKUA_TURN_RATE,
    turn_accel: 6.0,
    // Stiff legs, damped short of a bounce: standing they give about 0.11 m under its 9.5 tonnes, and
    // landing from a leap about a third of a metre.
    spring: 90.0,
    damping: 18.0,
    // It walks upright, as a man does: it leans into its stride by a degree or two, not the walker's stoop.
    cruise_lean: 0.02,
    accel_lean: 0.06,
    rise: SKUA_RISE,
    // A blast or a round shoves it a little less than the walker: one bursting 3 m off rocks it, one
    // against it knocks it down.
    blast_share: 0.85,
    hit_share: 0.85,
    jets: Some(SKUA_JETS),
    ..Gait::WALKER
};

/// The thrusters in its feet. A leap throws it about 6 m up; held, they climb and carry it along, so
/// folded in the air it comes down on them.
const SKUA_JETS: Jets = Jets {
    leap: SKUA_LEAP_SPEED,
    leap_forward: 6.0,
    leap_cost: 0.1,
    climb: SKUA_JET_CLIMB,
    gain: 2.0,
    accel: 14.0,
    drain: 0.1,
    refill: 0.15,
    speed: SKUA_JET_SPEED,
    push: 6.0,
    brake: SKUA_JET_BRAKE,
    tilt: 0.2,
    level: 4.0,
    response: 5.0,
    yaw: SKUA_TURN_RATE,
    ceiling: SKUA_JET_CEILING,
};

pub(super) const SKUA: VehicleDef = VehicleDef {
    kind: KIND_SKUA,
    name: "Skua",
    hp: 140,
    seats: SKUA_SEATS,
    mounts: JET_MOUNTS,
    car_wheels: false,
    crew: Exposure::Armoured,
    seat_heads: &SKUA_SEAT_HEADS,
    crew_guns: false,
    body: JET_BODY,
    spec: Spec {
        half_extents: SKUA_HALF_EXTENTS,
        // 21 m³ of box at this density is about 9.5 tonnes; the wings add no mass. Nothing below uses
        // the wheel fields.
        density: 450.0,
        wheel_radius: 0.0,
        track_half: 0.0,
        axles: &[],
        hard_point_y: 0.0,
        tail_up: 0.0,
        suspension_rest: 0.0,
        max_suspension_force: 0.0,
        engine_force: 0.0,
        drive: Drive::All,
        max_speed: 0.0,
        steer_lock: 0.0,
        steer_axles: Spec::FRONT_STEER,
        turn_rate: 0.0,
        lift: Lift::Fighter(&SKUA_FIGHTER),
        linear_damping: 0.0,
        com_drop: 0.0,
        // The throttle its pilot has set, a share of full: it starts shut.
        tank: Some(0.0),
        buttons: Buttons::Drive,
        boost: Spec::NO_BOOST,
        // Its nose turns to where its pilot looks.
        aims: true,
        solids: &JET_SOLIDS,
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
        airframe: None,
        rotor: None,
        gait: None,
        arms: None,
        rear: Spec::ONE_BODY,
        runners: None,
    },
    armor: JET_ARMOR,
    drone: None,
    mount_seat: None,
    board: None,
    exit: None,
    doors: NO_DOORS,
    folds: Some(Fold { into: KIND_SKUA_ROBOT, seconds: SKUA_FOLD_SECONDS, max_speed: SKUA_FOLD_MAX_SPEED, clear: SKUA_FOLD_CLEAR, pose: 0 }),
};

pub(super) const SKUA_ROBOT: VehicleDef = VehicleDef {
    kind: KIND_SKUA_ROBOT,
    name: "Skua (walking)",
    hp: 140,
    seats: SKUA_SEATS,
    mounts: ROBOT_MOUNTS,
    car_wheels: false,
    crew: Exposure::Sealed,
    seat_heads: &[],
    crew_guns: false,
    body: ROBOT_BODY,
    spec: Spec {
        half_extents: SKUA_ROBOT_HALF_EXTENTS,
        // 8.6 m³ of pelvis at this density is the jet's 9.5 tonnes. Nothing below uses the wheel
        // fields: the legs are `SKUA_GAIT`.
        density: 1094.0,
        wheel_radius: 0.0,
        track_half: 0.0,
        axles: &[],
        hard_point_y: 0.0,
        tail_up: 0.0,
        suspension_rest: 0.0,
        max_suspension_force: 0.0,
        engine_force: 0.0,
        drive: Drive::All,
        max_speed: SKUA_WALK_SPEED,
        steer_lock: 0.0,
        steer_axles: Spec::FRONT_STEER,
        turn_rate: SKUA_TURN_RATE,
        lift: Lift::Walker,
        linear_damping: 0.05,
        com_drop: 0.0,
        // What its thrusters have left.
        tank: Some(SKUA_JET_FUEL),
        buttons: Buttons::Stride,
        boost: Spec::NO_BOOST,
        aims: false,
        solids: &ROBOT_SOLIDS,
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
        airframe: None,
        rotor: None,
        gait: Some(SKUA_GAIT),
        arms: None,
        rear: Spec::ONE_BODY,
        runners: None,
    },
    armor: ROBOT_ARMOR,
    drone: None,
    mount_seat: None,
    board: Some(SKUA_ROBOT_BOARD),
    exit: Some(SKUA_ROBOT_EXIT),
    doors: NO_DOORS,
    folds: Some(Fold { into: KIND_SKUA, seconds: SKUA_FOLD_SECONDS, max_speed: SKUA_FOLD_MAX_SPEED, clear: 0.0, pose: 1 }),
};

/// The missiles either form fires with G, from `tubes`.
const fn missiles(tubes: &'static [[f32; 3]], needs: &'static [Need]) -> MountDef {
    MountDef {
        seat: 0,
        aim: Aim::Fixed,
        muzzle: Muzzle::Turns(tubes),
        fire: Fire::Guided { kind: KIND_MISSILE, speed: SUB_LAUNCH_SPEED, pitch: Some(MISSILE_LAUNCH_PITCH) },
        trigger: BUTTON_CHUTE,
        cooldown: SKUA_MISSILE_COOLDOWN,
        spread: 0.0,
        recoil: 0.0,
        rock: MountDef::STEADY,
        heat: 0.0,
        ammo: Some(Ammo { full: SKUA_MISSILES, refill: Refill::Regrow(SKUA_MISSILE_RELOAD) }),
        needs,
        show: Show::Rack,
        eye: None,
        sight: false,
        stand_in: None,
    }
}

/// The jet's weapons: the two cannon, which take turns and cross ahead of the nose, and its missiles.
const JET_MOUNTS: &[MountDef] = &[
    MountDef {
        seat: 0,
        aim: Aim::Converge { at: SKUA_GUN_CONVERGE },
        muzzle: Muzzle::Turns(&SKUA_GUN_PIVOTS),
        fire: pbv::CANNON.with_length(0.0),
        trigger: BUTTON_FIRE,
        cooldown: PBV_CANNON_COOLDOWN_TICKS,
        spread: PBV_CANNON_SPREAD,
        recoil: 0.0,
        rock: MountDef::STEADY,
        heat: PBV_CANNON_HEAT,
        ammo: None,
        needs: &[],
        show: Show::Guns,
        eye: None,
        sight: false,
        stand_in: None,
    },
    missiles(&SKUA_TUBE_AT, &[]),
];

/// The robot's: the same cannon on its arms, which its body turns to where its pilot looks, and the
/// missiles from its shoulders. Fallen, it can fire neither.
const ROBOT_MOUNTS: &[MountDef] = &[
    MountDef {
        seat: 0,
        aim: Aim::Mount { centre: 0.0, yaw_limit: Some(SKUA_TORSO_LIMIT), pitch: (SKUA_ARM_PITCH_MIN, SKUA_ARM_PITCH_MAX), slew: SKUA_ARM_SLEW },
        muzzle: Muzzle::Arm { pivot: SKUA_ARM_PIVOT, x: SKUA_ARM_X, drop: SKUA_ARM_DROP },
        fire: pbv::CANNON.with_length(SKUA_ARM_LENGTH),
        trigger: BUTTON_FIRE,
        cooldown: PBV_CANNON_COOLDOWN_TICKS,
        spread: PBV_CANNON_SPREAD,
        recoil: 0.0,
        rock: MountDef::STEADY,
        heat: PBV_CANNON_HEAT,
        ammo: None,
        needs: &[Need::Upright],
        show: Show::Turret,
        eye: Some(Eye { back: 2.0 * WALKER_AIM_BACK, up: WALKER_AIM_UP, inside: None }),
        sight: false,
        stand_in: None,
    },
    missiles(&SKUA_ROBOT_TUBE_AT, &[Need::Upright]),
];
