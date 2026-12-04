//! The Ion: everything the game knows about it.

use super::*;

/// The Ion (`KIND_ION`): a one-seat space fighter. Its pilot sits in a ball cockpit, looking out through
/// a round, spoked window in its nose. On short pylons either side of the ball stand two dagger-shaped
/// wings: a tall brace at the back, and from it an upper and a lower blade that lean in over and under the
/// ball and run far forward to points, with a notch between them. A blaster sits at each of the four
/// points. Twin ion engines in the back of the ball hold it up at any speed and drive it along its nose
/// (`Lift::Fighter`): it hovers, strafes, climbs straight up and flies its nose to where its pilot
/// looks, and it never stalls. Landed, it stands on the feet of its wings. It is quick and fragile: a
/// few rounds of anything heavy bring it down.
pub const ION_SEATS: usize = 1;
/// The ball cockpit as a box, metres: the physics' hull, which sets its mass and what it bumps.
pub const ION_HALF_EXTENTS: [f32; 3] = [0.95, 0.95, 0.95];
/// The ball's radius as rounds meet it, metres.
pub const ION_BALL_RADIUS: f32 = 1.0;
/// Where each wing meets its pylon, out to the side (X, metres), and how far its blades lean in towards
/// the ball for each metre up or down from there.
pub const ION_WING_X: f32 = 3.1;
pub const ION_WING_SPLAY: f32 = 0.35;
/// The back of each wing as a box: its middle (X out to the side, Z aft, metres) and its half extents.
/// It covers the brace and the flat feet the wing stands on: landed, the ball's middle stands
/// `ION_PANEL_HALF[1]` over the ground, with the feet either side of it fore and aft.
pub const ION_PANEL_X: f32 = 2.75;
pub const ION_PANEL_Z: f32 = 0.3;
pub const ION_PANEL_HALF: [f32; 3] = [0.42, 2.1, 0.7];
/// The front of each wing, its two blades out to their points, as a box rounds meet: its middle (X out
/// to the side, Z aft, metres) and its half extents.
pub const ION_BLADE_X: f32 = 2.88;
pub const ION_BLADE_Z: f32 = -1.6;
pub const ION_BLADE_HALF: [f32; 3] = [0.28, 1.2, 1.2];
/// Each pylon from the ball to its wing: its middle out to the side, and its half extents.
pub const ION_PYLON_X: f32 = 2.05;
pub const ION_PYLON_HALF: [f32; 3] = [1.05, 0.22, 0.22];
/// Its top speed with the throttle wide open, m/s (about 250 km/h), and what strafing and climbing
/// ask for, m/s.
pub const ION_TOP_SPEED: f32 = 70.0;
pub const ION_STRAFE_SPEED: f32 = 16.0;
pub const ION_CLIMB_SPEED: f32 = 14.0;
/// How quickly its velocity closes on what is asked of it, per second, and the hardest its engines
/// push, m/s² (about 3 g).
pub const ION_GRIP: f32 = 1.6;
pub const ION_MAX_ACCEL: f32 = 30.0;
/// How fast W and S move the throttle, a share of full a second: from shut to wide open in two seconds.
pub const ION_THROTTLE_RATE: f32 = 0.5;
/// Its turn rates, rad/s, and how quickly its spin follows them, per second.
pub const ION_PITCH_RATE: f32 = 2.0;
pub const ION_YAW_RATE: f32 = 2.0;
pub const ION_ROLL_RATE: f32 = 3.5;
pub const ION_RESPONSE: f32 = 8.0;
/// Rate asked for per radian its nose is off the look, as a share of the full rate.
pub const ION_AIM_GAIN: f32 = 2.5;
/// How steeply its pilot can ask it to climb or dive, radians (75 degrees).
pub const ION_MAX_PITCH: f32 = 1.3;
/// How far it banks into a turn, radians for each rad/s of turn, and at most (about 50 degrees).
pub const ION_BANK: f32 = 0.45;
pub const ION_MAX_BANK: f32 = 0.9;
/// Climbing fades out over the last 20 m below this height over the ground, metres.
pub const ION_CEILING: f32 = 160.0;
/// With a wing shot off it tumbles as it falls: it rolls towards the missing side at this and pitches
/// over at this, rad/s.
pub const ION_TUMBLE_ROLL: f32 = 4.5;
pub const ION_TUMBLE_PITCH: f32 = 2.0;
/// The right wing as a part that can be shot off, in the hull frame (the left is its mirror): a box
/// round its back and its blades, from the brace's foot to the point, outboard of the pylon's middle.
/// Any round that strikes it hurts it alone, and it is gone after `ION_WING_HP`.
pub const ION_WING_CENTRE: [f32; 3] = [2.75, 0.0, -0.95];
pub const ION_WING_HALF: [f32; 3] = [0.45, 2.15, 2.0];
pub const ION_WING_HP: u8 = 60;
/// The four blasters at the wing points, which fire in turn along the nose (the upper left, the upper
/// right, the lower left, the lower right): a green bolt flown as a mounted gun's round, out to
/// `ION_GUN_RANGE` metres, twelve a second between them. Their muzzles, in the hull frame.
pub const ION_GUN_PIVOTS: [[f32; 3]; 4] = [[-2.925, 0.5, -3.0], [2.925, 0.5, -3.0], [-2.925, -0.5, -3.0], [2.925, -0.5, -3.0]];
pub const ION_GUN_RANGE: f32 = 400.0;
/// How far ahead of their muzzles the blasters' bolts cross the Ion's centre line, metres: they are
/// toed in, so the four meet on what is at that range ahead of the nose.
pub const ION_GUN_CONVERGE: f32 = 75.0;
pub const ION_GUN_COOLDOWN_TICKS: u32 = 5;
pub const ION_GUN_SPREAD: f32 = 0.005;
/// What a bolt does to a soldier, a vehicle and a plane.
pub const ION_GUN_DAMAGE: u8 = 34;
pub const ION_GUN_VEHICLE_DAMAGE: u8 = 9;
pub const ION_GUN_PLANE_DAMAGE: u8 = 18;
/// The blasters heat by this much a bolt and cool by `GUN_COOL` a tick, out of 255: held down, they
/// jam after about three and a half seconds.
pub const ION_GUN_HEAT: f32 = 11.0;
/// The pilot in the middle of the ball, eye level with the window's middle, so in first person it frames
/// the view.
pub const ION_SEAT_HEADS: [[f32; 3]; 1] = [[0.0, 0.0, -0.2]];

/// A green blaster bolt.
pub(super) const BOLT: Fire = Fire::Bullet { length: 0.0, damage: ION_GUN_DAMAGE, vehicle: ION_GUN_VEHICLE_DAMAGE, plane: ION_GUN_PLANE_DAMAGE, weapon: WEAPON_BLASTER, range: ION_GUN_RANGE, pen: Pen::ball(20.0, 12.0, ION_GUN_RANGE, 14.0) };

/// How it flies: quick, nimble and light on its feet.
const ION_FIGHTER: Fighter = Fighter {
    top_speed: ION_TOP_SPEED,
    strafe_speed: ION_STRAFE_SPEED,
    climb_speed: ION_CLIMB_SPEED,
    grip: ION_GRIP,
    max_accel: ION_MAX_ACCEL,
    throttle_rate: ION_THROTTLE_RATE,
    pitch_rate: ION_PITCH_RATE,
    yaw_rate: ION_YAW_RATE,
    roll_rate: ION_ROLL_RATE,
    response: ION_RESPONSE,
    aim_gain: ION_AIM_GAIN,
    max_pitch: ION_MAX_PITCH,
    bank: ION_BANK,
    max_bank: ION_MAX_BANK,
    ceiling: ION_CEILING,
    tumble_roll: ION_TUMBLE_ROLL,
    tumble_pitch: ION_TUMBLE_PITCH,
};

/// Thin alloy everywhere, which any rifle round goes through. Inside the ball are the twin engines at
/// its back, the reactor under the seat and the pilot. The wings are bare, and can be shot off.
const ARMOR: Armor = Armor {
    plates: ALLOY.plates,
    modules: &[
        Module::new(Part::Engine, [0.0, 0.0, 0.6], [0.55, 0.4, 0.3], 70),
        Module::new(Part::Fuel, [0.0, -0.6, 0.0], [0.45, 0.25, 0.45], 60),
        Module::crew(0, [0.0, -0.05, -0.2], [0.35, 0.45, 0.35]),
        Module::new(Part::WingLeft, [-ION_WING_CENTRE[0], ION_WING_CENTRE[1], ION_WING_CENTRE[2]], ION_WING_HALF, ION_WING_HP),
        Module::new(Part::WingRight, ION_WING_CENTRE, ION_WING_HALF, ION_WING_HP),
    ],
    canvas: false,
};

/// Landed on its wings its ball stands well clear of the ground, and it is built light: a crash
/// does it twice a car's harm.
const STANDS: Body = Body { drop_y: ION_PANEL_HALF[1] + 0.2, crash: 2.0, belly: 3.0, flies: true, ..CAR };

pub(super) const ION: VehicleDef = VehicleDef {
    kind: KIND_ION,
    name: "Ion",
    hp: 80,
    seats: ION_SEATS,
    mounts: MOUNTS,
    car_wheels: false,
    crew: Exposure::Armoured,
    seat_heads: &ION_SEAT_HEADS,
    crew_guns: false,
    body: STANDS,
    spec: Spec {
        half_extents: ION_HALF_EXTENTS,
        // 6.9 m³ of box is about 2 tonnes; the wings and pylons add no mass. Nothing below uses the
        // wheel fields.
        density: 290.0,
        wheel_radius: 0.0,
        track_half: 0.0,
        axles: &[],
        hard_point_y: 0.0,
        suspension_rest: 0.0,
        max_suspension_force: 0.0,
        engine_force: 0.0,
        drive: Drive::All,
        max_speed: 0.0,
        steer_lock: 0.0,
        steer_axles: Spec::FRONT_STEER,
        turn_rate: 0.0,
        lift: Lift::Fighter(&ION_FIGHTER),
        // The engines close on the velocity asked for, which is all the drag it has.
        linear_damping: 0.0,
        com_drop: 0.0,
        // The throttle its pilot has set, a share of full: it starts shut.
        tank: Some(0.0),
        fuel: Some(480.0),
        buttons: Buttons::Drive,
        boost: Spec::NO_BOOST,
        // Its nose turns to where its pilot looks.
        aims: true,
        solids: &[
            // It stands on its wings' feet, and they are kept clear of the world as it is placed.
            Solid { shape: Shape::Cuboid(ION_PANEL_HALF), at: [-ION_PANEL_X, 0.0, ION_PANEL_Z], role: Role::Wings },
            Solid { shape: Shape::Cuboid(ION_PANEL_HALF), at: [ION_PANEL_X, 0.0, ION_PANEL_Z], role: Role::Wings },
            Solid { shape: Shape::Cuboid(ION_PYLON_HALF), at: [-ION_PYLON_X, 0.0, 0.0], role: Role::Part },
            Solid { shape: Shape::Cuboid(ION_PYLON_HALF), at: [ION_PYLON_X, 0.0, 0.0], role: Role::Part },
            // What rounds meet instead: the ball itself, the pylons, and each wing's back and blades.
            Solid { shape: Shape::Capsule { half_height: 0.0, radius: ION_BALL_RADIUS }, at: [0.0; 3], role: Role::Hit },
            Solid { shape: Shape::Cuboid(ION_PANEL_HALF), at: [-ION_PANEL_X, 0.0, ION_PANEL_Z], role: Role::Hit },
            Solid { shape: Shape::Cuboid(ION_PANEL_HALF), at: [ION_PANEL_X, 0.0, ION_PANEL_Z], role: Role::Hit },
            Solid { shape: Shape::Cuboid(ION_BLADE_HALF), at: [-ION_BLADE_X, 0.0, ION_BLADE_Z], role: Role::Hit },
            Solid { shape: Shape::Cuboid(ION_BLADE_HALF), at: [ION_BLADE_X, 0.0, ION_BLADE_Z], role: Role::Hit },
            Solid { shape: Shape::Cuboid(ION_PYLON_HALF), at: [-ION_PYLON_X, 0.0, 0.0], role: Role::Hit },
            Solid { shape: Shape::Cuboid(ION_PYLON_HALF), at: [ION_PYLON_X, 0.0, 0.0], role: Role::Hit },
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
        runners: None,
    },
    armor: ARMOR,
    drone: None,
    mount_seat: None,
    board: None,
    exit: None,
    fittings: &[],
    doors: NO_DOORS,
};

/// The pilot's four wing-point blasters, which take turns and cross `ION_GUN_CONVERGE` ahead.
const MOUNTS: &[MountDef] = &[MountDef {
    seat: 0,
    aim: Aim::Converge { at: ION_GUN_CONVERGE },
    muzzle: Muzzle::Turns(&ION_GUN_PIVOTS),
    fire: BOLT,
    trigger: BUTTON_FIRE,
    cooldown: ION_GUN_COOLDOWN_TICKS,
    spread: ION_GUN_SPREAD,
    recoil: 0.0,
    heat: ION_GUN_HEAT,
    ammo: None,
    needs: &[],
    show: Show::Guns,
    eye: None,
    sight: false,
    stand_in: None,
}];
