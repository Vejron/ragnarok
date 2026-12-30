//! The Anvil: everything the game knows about it.

use super::ion::BOLT;
use super::*;

/// The Anvil (`KIND_ANVIL`): a two-seat space bomber, the Ion's heavy partner, long and narrow. Its
/// armoured head carries the pilot under a glazed canopy, two torpedo tubes under its nose, and behind
/// the canopy a gunner in a low dome working twin blasters that turn all the way round; the pilot's own
/// two blasters stick out of the nose side by side. An enclosed armoured spine runs aft from the head to
/// the reactor. A crossbar swept back over the spine's middle carries two long engine nacelles with rounded noses
/// alongside it, and it stands on the nacelles when landed. It flies as the Ion does (`Lift::Fighter`), only slower and heavier, and each
/// half of the crossbar can be shot off with its nacelle. Its torpedoes are slow and go through any armour.
pub const ANVIL_SEATS: usize = 2;
/// The head and spine as one box, metres: the physics, which sets its mass and what it bumps. The head
/// is a little wider than it (`ANVIL_HEAD_HALF`).
pub const ANVIL_HALF_EXTENTS: [f32; 3] = [0.8, 0.55, 6.0];
/// The head as rounds meet it (its middle Z, metres, and its half extents), and the narrower spine that
/// runs aft from it to the reactor.
pub const ANVIL_HEAD_Z: f32 = -3.8;
pub const ANVIL_HEAD_HALF: [f32; 3] = [1.0, 0.55, 2.5];
pub const ANVIL_SPINE_Z: f32 = 2.25;
pub const ANVIL_SPINE_HALF: [f32; 3] = [0.5, 0.42, 3.55];
/// The canopy over the pilot as rounds meet it: its middle in the hull frame and its half extents.
pub const ANVIL_CANOPY_AT: [f32; 3] = [0.0, 0.75, -4.0];
pub const ANVIL_CANOPY_HALF: [f32; 3] = [0.65, 0.3, 0.9];
/// Each engine nacelle as a box (the right one; the left is its mirror): its middle and its half extents.
/// It stands on their undersides, and they are kept clear of the world as it is placed.
pub const ANVIL_POD_AT: [f32; 3] = [3.0, 0.0, 3.0];
pub const ANVIL_POD_HALF: [f32; 3] = [0.65, 0.65, 3.5];
/// Each half of the crossbar, from the hull's side to its nacelle: its middle and its half extents. The
/// crossbar sweeps back 15 degrees from the spine, and this box covers it, deep enough to take in the sweep.
pub const ANVIL_STUB_AT: [f32; 3] = [1.6, 0.0, 1.8];
pub const ANVIL_STUB_HALF: [f32; 3] = [0.8, 0.15, 0.8];
/// Its top speed with the throttle wide open, m/s (180 km/h), and what strafing and climbing ask for,
/// m/s: all slower than the Ion.
pub const ANVIL_TOP_SPEED: f32 = 50.0;
pub const ANVIL_STRAFE_SPEED: f32 = 10.0;
pub const ANVIL_CLIMB_SPEED: f32 = 9.0;
/// How quickly its velocity closes on what is asked of it, per second, and the hardest its engines
/// push, m/s² (under 2 g).
pub const ANVIL_GRIP: f32 = 1.5;
pub const ANVIL_MAX_ACCEL: f32 = 18.0;
/// How fast W and S move the throttle, a share of full a second: from shut to wide open in three seconds.
pub const ANVIL_THROTTLE_RATE: f32 = 0.35;
/// Its turn rates, rad/s, and how quickly its spin follows them, per second: about half the Ion's.
pub const ANVIL_PITCH_RATE: f32 = 1.1;
pub const ANVIL_YAW_RATE: f32 = 1.1;
pub const ANVIL_ROLL_RATE: f32 = 1.8;
pub const ANVIL_RESPONSE: f32 = 5.0;
/// Rate asked for per radian its nose is off the look, as a share of the full rate.
pub const ANVIL_AIM_GAIN: f32 = 2.5;
/// How far it banks into a turn, radians for each rad/s of turn, and at most (about 40 degrees).
pub const ANVIL_BANK: f32 = 0.4;
pub const ANVIL_MAX_BANK: f32 = 0.7;
/// Climbing fades out over the last 20 m below this height over the ground, metres.
pub const ANVIL_CEILING: f32 = 160.0;
/// With a nacelle shot off it tumbles as it falls: it rolls towards the missing side at this and pitches
/// over at this, rad/s.
pub const ANVIL_TUMBLE_ROLL: f32 = 3.0;
pub const ANVIL_TUMBLE_PITCH: f32 = 1.5;
/// The right half of the crossbar and its nacelle as a part that can be shot off, in the hull frame (the
/// left is its mirror): a box round the crossbar and the nacelle, outboard of the hull's side. Any round
/// that strikes it hurts it alone, and it is gone after `ANVIL_WING_HP`.
pub const ANVIL_WING_CENTRE: [f32; 3] = [2.25, 0.0, 3.0];
pub const ANVIL_WING_HALF: [f32; 3] = [1.4, 0.8, 3.6];
pub const ANVIL_WING_HP: u8 = 120;
/// The pilot's two blasters side by side in the nose, which fire in turn along it (the left, then the
/// right): green bolts, as the Ion's, toed in to cross the centre line `ANVIL_GUN_CONVERGE`
/// metres ahead, ten a second between them. Their muzzles, in the hull frame.
pub const ANVIL_GUN_PIVOTS: [[f32; 3]; 2] = [[-0.5, 0.05, -7.4], [0.5, 0.05, -7.4]];
pub const ANVIL_GUN_CONVERGE: f32 = 90.0;
pub const ANVIL_GUN_COOLDOWN_TICKS: u32 = 6;
pub const ANVIL_GUN_SPREAD: f32 = 0.005;
/// The blasters heat by this much a bolt and cool by `GUN_COOL` a tick, out of 255: held down, they
/// jam after about six seconds.
pub const ANVIL_GUN_HEAT: f32 = 10.0;
/// The gunner's twin blasters in the dome on its head, behind the canopy: the pivot they turn and lift about, in the hull
/// frame, how long their barrels are, metres, how far they lift, radians (never below level, so they
/// clear the nacelles), and how fast they turn, rad/s. They fire ten bolts a second and keep
/// `ANVIL_TURRET_DEAD_ZONE` radians either side of the nose clear of the canopy.
pub const ANVIL_TURRET_PIVOT: [f32; 3] = [0.0, 1.0, -2.4];
pub const ANVIL_TURRET_LENGTH: f32 = 1.3;
pub const ANVIL_TURRET_PITCH_MIN: f32 = 0.0;
pub const ANVIL_TURRET_PITCH_MAX: f32 = 1.3;
pub const ANVIL_TURRET_SLEW: f32 = 3.0;
pub const ANVIL_TURRET_DEAD_ZONE: f32 = 0.4;
pub const ANVIL_TURRET_COOLDOWN_TICKS: u32 = 6;
pub const ANVIL_TURRET_HEAT: f32 = 12.0;
/// Its torpedoes (`PROJECTILE_TORPEDO`), fired from the two tubes under its nose in turn along the nose (right mouse):
/// their mouths in the hull frame, how fast one leaves its tube, m/s, and one at most every
/// `ANVIL_TORPEDO_COOLDOWN_TICKS`. It carries `ANVIL_TORPEDOES`, and one more comes back every
/// `ANVIL_TORPEDO_REGROW_TICKS` while it has room for it.
pub const ANVIL_TORPEDO_PIVOTS: [[f32; 3]; 2] = [[-0.4, -0.35, -6.3], [0.4, -0.35, -6.3]];
pub const ANVIL_TORPEDO_SPEED: f32 = 15.0;
pub const ANVIL_TORPEDO_COOLDOWN_TICKS: u32 = TICK_RATE;
pub const ANVIL_TORPEDOES: u8 = 8;
pub const ANVIL_TORPEDO_REGROW_TICKS: u32 = 15 * TICK_RATE;
/// The pilot under the canopy, and the gunner in the dome over the turret's pivot.
pub const ANVIL_SEAT_HEADS: [[f32; 3]; 2] = [[0.0, 0.75, -4.1], [0.0, 0.8, -2.4]];

/// How it flies: as the Ion does, but slower, heavier and slower to turn.
const ANVIL_FIGHTER: Fighter = Fighter {
    top_speed: ANVIL_TOP_SPEED,
    strafe_speed: ANVIL_STRAFE_SPEED,
    climb_speed: ANVIL_CLIMB_SPEED,
    grip: ANVIL_GRIP,
    max_accel: ANVIL_MAX_ACCEL,
    throttle_rate: ANVIL_THROTTLE_RATE,
    pitch_rate: ANVIL_PITCH_RATE,
    yaw_rate: ANVIL_YAW_RATE,
    roll_rate: ANVIL_ROLL_RATE,
    response: ANVIL_RESPONSE,
    aim_gain: ANVIL_AIM_GAIN,
    bank: ANVIL_BANK,
    max_bank: ANVIL_MAX_BANK,
    ceiling: ANVIL_CEILING,
    tumble_roll: ANVIL_TUMBLE_ROLL,
    tumble_pitch: ANVIL_TUMBLE_PITCH,
};

/// Thin alloy everywhere, as the Ion's, which any rifle round goes through. In the hull are the reactor
/// at the spine's back, the fuel under the turret and the two crew. The crossbar's halves and their
/// nacelles are bare, and can be shot off.
const ARMOR: Armor = Armor {
    plates: ALLOY.plates,
    modules: &[
        Module::new(Part::Engine, [0.0, 0.0, 4.8], [0.45, 0.4, 0.9], 100),
        Module::new(Part::Fuel, [0.0, -0.25, -2.4], [0.6, 0.25, 0.6], 80),
        Module::crew(0, [0.0, 0.45, -4.05], [0.3, 0.4, 0.4]),
        Module::crew(1, [0.0, 0.5, -2.4], [0.3, 0.4, 0.35]),
        Module::new(Part::WingLeft, [-ANVIL_WING_CENTRE[0], ANVIL_WING_CENTRE[1], ANVIL_WING_CENTRE[2]], ANVIL_WING_HALF, ANVIL_WING_HP),
        Module::new(Part::WingRight, ANVIL_WING_CENTRE, ANVIL_WING_HALF, ANVIL_WING_HP),
    ],
    canvas: false,
};

/// Landed on its nacelles its hull stands just clear of the ground. It is built heavier than the Ion: a crash
/// does it half again a car's harm.
const STANDS: Body = Body { drop_y: ANVIL_POD_HALF[1] + 0.2, crash: 1.5, belly: 3.0, flies: true, ..CAR };

pub(super) const ANVIL: VehicleDef = VehicleDef {
    kind: KIND_ANVIL,
    name: "Anvil",
    hp: 160,
    seats: ANVIL_SEATS,
    mounts: MOUNTS,
    car_wheels: false,
    crew: Exposure::Armoured,
    seat_heads: &ANVIL_SEAT_HEADS,
    crew_guns: false,
    body: STANDS,
    spec: Spec {
        half_extents: ANVIL_HALF_EXTENTS,
        // 21 m³ of box is about 6 tonnes; the crossbar and nacelles add no mass. Nothing below uses the wheel
        // fields.
        density: 285.0,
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
        lift: Lift::Fighter(&ANVIL_FIGHTER),
        // The engines close on the velocity asked for, which is all the drag it has.
        linear_damping: 0.0,
        com_drop: 0.0,
        // The throttle its pilot has set, a share of full: it starts shut.
        tank: Some(0.0),
        buttons: Buttons::Drive,
        boost: Spec::NO_BOOST,
        // Its nose turns to where its pilot looks.
        aims: true,
        solids: &[
            // It stands on its nacelles, and they and the crossbar are kept clear of the world as it is placed.
            Solid { shape: Shape::Cuboid(ANVIL_POD_HALF), at: [-ANVIL_POD_AT[0], ANVIL_POD_AT[1], ANVIL_POD_AT[2]], role: Role::Wings },
            Solid { shape: Shape::Cuboid(ANVIL_POD_HALF), at: ANVIL_POD_AT, role: Role::Wings },
            Solid { shape: Shape::Cuboid(ANVIL_STUB_HALF), at: [-ANVIL_STUB_AT[0], ANVIL_STUB_AT[1], ANVIL_STUB_AT[2]], role: Role::Wings },
            Solid { shape: Shape::Cuboid(ANVIL_STUB_HALF), at: ANVIL_STUB_AT, role: Role::Wings },
            // What rounds meet instead: the head and the spine, the canopy and the turret's dome, the
            // crossbar and the nacelles.
            Solid { shape: Shape::Cuboid(ANVIL_HEAD_HALF), at: [0.0, 0.0, ANVIL_HEAD_Z], role: Role::Hit },
            Solid { shape: Shape::Cuboid(ANVIL_SPINE_HALF), at: [0.0, 0.0, ANVIL_SPINE_Z], role: Role::Hit },
            Solid { shape: Shape::Cuboid(ANVIL_CANOPY_HALF), at: ANVIL_CANOPY_AT, role: Role::Hit },
            Solid { shape: Shape::Capsule { half_height: 0.0, radius: 0.6 }, at: [ANVIL_TURRET_PIVOT[0], 0.6, ANVIL_TURRET_PIVOT[2]], role: Role::Hit },
            Solid { shape: Shape::Cuboid(ANVIL_STUB_HALF), at: [-ANVIL_STUB_AT[0], ANVIL_STUB_AT[1], ANVIL_STUB_AT[2]], role: Role::Hit },
            Solid { shape: Shape::Cuboid(ANVIL_STUB_HALF), at: ANVIL_STUB_AT, role: Role::Hit },
            Solid { shape: Shape::Cuboid(ANVIL_POD_HALF), at: [-ANVIL_POD_AT[0], ANVIL_POD_AT[1], ANVIL_POD_AT[2]], role: Role::Hit },
            Solid { shape: Shape::Cuboid(ANVIL_POD_HALF), at: ANVIL_POD_AT, role: Role::Hit },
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

/// The gunner's twin blasters in the dome, the pilot's two nose blasters, which take turns and cross
/// `ANVIL_GUN_CONVERGE` ahead, and the torpedo tubes, which fire on right mouse.
const MOUNTS: &[MountDef] = &[
    MountDef {
        seat: 1,
        aim: Aim::Mount { centre: 0.0, yaw_limit: None, pitch: (ANVIL_TURRET_PITCH_MIN, ANVIL_TURRET_PITCH_MAX), slew: ANVIL_TURRET_SLEW },
        muzzle: Muzzle::One(ANVIL_TURRET_PIVOT),
        fire: BOLT.with_length(ANVIL_TURRET_LENGTH),
        trigger: BUTTON_FIRE,
        cooldown: ANVIL_TURRET_COOLDOWN_TICKS,
        spread: ANVIL_GUN_SPREAD,
        recoil: 0.0,
        rock: MountDef::STEADY,
        heat: ANVIL_TURRET_HEAT,
        ammo: None,
        needs: &[Need::Clear(ANVIL_TURRET_DEAD_ZONE)],
        show: Show::Turret,
        eye: Some(Eye { back: GUNNER_BACK, up: GUNNER_UP, inside: None }),
        sight: false,
        stand_in: None,
    },
    MountDef {
        seat: 0,
        aim: Aim::Converge { at: ANVIL_GUN_CONVERGE },
        muzzle: Muzzle::Turns(&ANVIL_GUN_PIVOTS),
        fire: BOLT,
        trigger: BUTTON_FIRE,
        cooldown: ANVIL_GUN_COOLDOWN_TICKS,
        spread: ANVIL_GUN_SPREAD,
        recoil: 0.0,
        rock: MountDef::STEADY,
        heat: ANVIL_GUN_HEAT,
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
        muzzle: Muzzle::Turns(&ANVIL_TORPEDO_PIVOTS),
        fire: Fire::Rocket { kind: PROJECTILE_TORPEDO, speed: ANVIL_TORPEDO_SPEED, ttl: TORPEDO_TTL_TICKS },
        trigger: BUTTON_ALT,
        cooldown: ANVIL_TORPEDO_COOLDOWN_TICKS,
        spread: 0.0,
        recoil: 0.0,
        rock: MountDef::STEADY,
        heat: 0.0,
        ammo: Some(Ammo { full: ANVIL_TORPEDOES, refill: Refill::Regrow(ANVIL_TORPEDO_REGROW_TICKS) }),
        needs: &[],
        show: Show::Rack,
        eye: None,
        sight: false,
        stand_in: None,
    },
];
