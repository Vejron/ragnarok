//! The helicopter: everything the game knows about it.

use super::*;

/// The helicopter, an MD 500 Defender: a light gunship on skids with a rocket pod on each side, flown by a
/// pilot (seat 0) beside one other aboard (seat 1), who has nothing to fire. There are no wheels; the rotor
/// is a thrust along the hull's up axis, the cyclic leans the hull to go anywhere, the pedals turn it
/// towards where the pilot looks and the collective lever sets the lift. Same body axes as the car.
pub const HELI_SEATS: usize = 2;
/// The box round the cabin, from the skids' soles to its roof, metres: it is the real one's size, a
/// 7 m airframe under an 8 m rotor.
pub const HELI_HALF_EXTENTS: [f32; 3] = [0.95, 1.2, 1.85];
/// The main rotor's radius, metres, and how high its hub is over the middle of the hull.
pub const HELI_ROTOR_RADIUS: f32 = 4.0;
pub const HELI_ROTOR_HUB: f32 = 1.61;
/// The tail boom behind the hull box: half its size and its middle in the hull frame, metres.
pub const HELI_BOOM_HALF: [f32; 3] = [0.16, 0.25, 1.15];
pub const HELI_BOOM_CENTRE: [f32; 3] = [0.0, 0.45, 3.0];
/// How fast jump and run move the pilot's collective lever, share of its travel per second.
pub const HELI_LEVER_RATE: f32 = 0.6;
/// The lever that hovers a fully crewed helicopter out of ground effect, measured by
/// `the_hover_lever_holds_it_steady_out_of_ground_effect`. A pilot who takes the seat in the air starts on it.
pub const HELI_HOVER_LEVER: f32 = 0.53;
/// The thinning air takes the engine's power away over the last 40 m below this height above the
/// terrain, until it only just hovers there. Every flier's ceiling is measured from the terrain under it,
/// not from y = 0.
pub const HELI_CEILING: f32 = 120.0;
/// Under this share of its governed speed the rotor is low, and the pilot is warned.
pub const HELI_LOW_ROTOR: f32 = 0.9;
/// Through the air at about this speed, m/s, the rotor flies into clean air (translational lift), and
/// the airframe shudders on the way.
pub const HELI_ETL_SPEED: f32 = 10.0;

/// How the helicopter flies: a light attack helicopter with power to spare, about 50 m/s flat out,
/// that climbs at over 10 m/s and autorotates down from an engine failure. Its stability augmentation
/// only damps its rates: the pilot holds its attitude.
const FLIGHT: Rotorcraft = Rotorcraft {
    thrust: 1.9 * CAR_GRAVITY,
    hover_lever: HELI_HOVER_LEVER,
    pitch_flow: 30.0,
    tilt_flow: 0.35,
    hover_inflow: 14.0,
    radius: HELI_ROTOR_RADIUS,
    hub: HELI_ROTOR_HUB,
    ground_effect: 0.15,
    etl_speed: HELI_ETL_SPEED,
    etl_gain: 0.1,
    vortex: 0.4,
    power: 2.6,
    profile: 0.15,
    spool: 0.3,
    inertia: 2.0,
    brake: 0.1,
    low_rotor: HELI_LOW_ROTOR,
    drag: [0.006, 0.003, 0.0019],
    pitch_rate: 0.55,
    roll_rate: 0.8,
    rate_gain: 8.0,
    hold_gain: 3.0,
    cyclic_accel: 6.0,
    yaw_gain: 2.5,
    yaw_rate: 1.5,
    yaw_accel: 4.0,
    torque_yaw: 0.8,
    coordinate_speed: 10.0,
    bank_max: 0.7,
    bank_gain: 3.0,
    weathercock: 2.0,
    // From the mast to the tail rotor's hub (`HELI_TAIL_ROTOR_HUB`).
    tail_arm: 4.45,
    flapback: 0.008,
    transverse: 0.25,
    stall_speed: 58.0,
    blade_stall: 0.3,
    lever_rate: HELI_LEVER_RATE,
    ceiling: HELI_CEILING,
};
/// The rocket pods on either side, its only weapons, fired by the pilot (seat 0) on the fire button.
/// `HELI_POD_PIVOTS` are the pods' mouths in the hull frame, used in turn, one rocket every
/// `HELI_ROCKET_COOLDOWN_TICKS`.
/// A rocket leaves at `HELI_ROCKET_LAUNCH_SPEED` over the helicopter's own velocity, along the nose, and
/// is driven at `ROCKET_ACCEL` m/s² up to `ROCKET_MAX_SPEED`: it flies straight, no gravity.
pub const HELI_POD_PIVOTS: [[f32; 3]; 2] = [[-1.4, -0.55, 0.09], [1.4, -0.55, 0.09]];
pub const HELI_ROCKET_COOLDOWN_TICKS: u32 = TICK_RATE / 5;
pub const HELI_ROCKET_LAUNCH_SPEED: f32 = 20.0;
/// The tail rotor's hub, on the left of the fin, in the hull frame, metres.
pub const HELI_TAIL_ROTOR_HUB: [f32; 3] = [-0.31, 0.59, 4.45];
/// The tail rotor and the fin it turns beside, at the end of the boom behind the hull box: its middle and
/// half its size in the hull frame, metres, and what it takes before it is shot away. Unarmoured, unlike
/// the rest: four 20 mm rounds (10 each), or a dozen rifle rounds.
pub const HELI_TAIL_CENTRE: [f32; 3] = [-0.1, 0.6, 4.4];
pub const HELI_TAIL_HALF_EXTENTS: [f32; 3] = [0.3, 0.85, 0.75];
pub const HELI_TAIL_ROTOR_HP: u8 = 36;
/// With the tail rotor shot away the main rotor's torque winds the hull round this many times harder
/// again, as nothing holds it and nothing out on the boom drags against the turn: at a hover it spins
/// up to about four radians a second within a few seconds. In proportion with the tail rotor only hurt,
/// which then still holds it back.
pub const HELI_TAILLESS_TORQUE: f32 = 3.0;
/// The pilot front right, as helicopter pilots sit, and the other aboard beside them.
pub const HELI_SEAT_HEADS: [[f32; 3]; 2] = [[0.31, 0.75, -0.7], [-0.31, 0.75, -0.7]];
/// The lamp under the nose that is its searchlight, in the hull frame, metres.
pub const HELI_LAMP: [f32; 3] = [0.0, -0.5, -1.6];

/// Armoured as a gunship is in the game: armour over the cabin, the engine and the tail boom, and armoured
/// glass round the cockpit, which turn rifle rounds and a sniper's but not a heavy machine gun's close in
/// or a 20 mm cannon's. The tail rotor has none: whatever strikes it gets through and hurts it. Plates by
/// the index of the `Role::Hit` solid they cover, which are all rounds meet.
///
/// Inside are the turbine behind the cabin under the mast, which turns the rotor, the fuel under the
/// floor, the crew side by side under the glass, and the tail rotor out on the boom.
const ARMOR: Armor = Armor {
    plates: &[
        Plate::hull("nose", Zone::Front, 10.0).on(2).all_round().glances(75.0),
        Plate::hull("armoured glass", Zone::Front, 16.0).on(3).all_round().glances(75.0),
        Plate::hull("cabin", Zone::Side, 10.0).on(4).all_round().glances(75.0),
        Plate::hull("tail boom", Zone::Side, 10.0).on(5).all_round().glances(75.0),
        Plate::hull("tail", Zone::Side, 10.0).on(7).all_round().glances(75.0),
        Plate::hull("rocket pod", Zone::Side, 10.0).on(8).all_round().glances(75.0),
        Plate::hull("rocket pod", Zone::Side, 10.0).on(9).all_round().glances(75.0),
    ],
    modules: &[
        Module::new(Part::Engine, [0.0, 0.75, 1.0], [0.35, 0.3, 0.5], 110),
        Module::new(Part::Fuel, [0.0, -0.45, 0.6], [0.5, 0.2, 0.6], 90),
        Module::new(Part::TailRotor, HELI_TAIL_CENTRE, HELI_TAIL_HALF_EXTENTS, HELI_TAIL_ROTOR_HP),
        Module::crew(0, [0.31, 0.4, -0.7], [0.25, 0.4, 0.35]),
        Module::crew(1, [-0.31, 0.4, -0.7], [0.25, 0.4, 0.35]),
    ],
    canvas: false,
};

pub(super) const HELI: VehicleDef = VehicleDef {
    kind: KIND_HELI,
    name: "Helicopter",
    hp: 150,
    seats: HELI_SEATS,
    mounts: MOUNTS,
    car_wheels: false,
    crew: Exposure::Armoured,
    seat_heads: &HELI_SEAT_HEADS,
    crew_guns: false,
    // Its box is tall, so it starts higher to be clear of the ground.
    body: Body { drop_y: 1.45, ..ROTOR },
    spec: Spec {
        half_extents: HELI_HALF_EXTENTS,
        // 16.9 m³ of box is about 1.6 tonnes, fully loaded; the solids add no mass. Nothing below uses the
        // wheel fields.
        density: 95.0,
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
        lift: Lift::Rotor,
        // The rotor's own drag model (`FLIGHT.drag`) holds it back, not a damping.
        linear_damping: 0.0,
        com_drop: 0.0,
        // The rotor's speed: it starts stopped.
        tank: Some(0.0),
        buttons: Buttons::Collective,
        boost: Spec::NO_BOOST,
        // The pedals turn it towards where its pilot looks.
        aims: true,
        solids: &[
            Solid { shape: Shape::Cuboid(HELI_BOOM_HALF), at: HELI_BOOM_CENTRE, role: Role::Part },
            // Kept clear of the world as it is placed, as wings are: it stands far behind the box.
            Solid { shape: Shape::Cuboid(HELI_TAIL_HALF_EXTENTS), at: HELI_TAIL_CENTRE, role: Role::Wings },
            // What rounds meet instead of the boxes above, which stand for it in the physics: the
            // helicopter's own outline, the floor under the nose, the glass over it, the cabin behind, the
            // boom, the tail rotor with its fin, the tailplane and the pods.
            Solid { shape: Shape::Cuboid([0.6, 0.3, 0.9]), at: [0.0, -0.45, -0.95], role: Role::Hit },
            Solid { shape: Shape::Frustum { top: [0.5, 0.7], bottom: [0.68, 0.95], half_height: 0.6 }, at: [0.0, 0.45, -0.9], role: Role::Hit },
            Solid { shape: Shape::Cuboid([0.7, 0.95, 0.9]), at: [0.0, 0.3, 0.9], role: Role::Hit },
            Solid { shape: Shape::Cuboid([0.18, 0.3, 1.4]), at: [0.0, 0.45, 3.1], role: Role::Hit },
            Solid { shape: Shape::Cuboid(HELI_TAIL_HALF_EXTENTS), at: HELI_TAIL_CENTRE, role: Role::Hit },
            Solid { shape: Shape::Cuboid([0.85, 0.27, 0.25]), at: [0.1, 1.7, 4.85], role: Role::Hit },
            Solid { shape: Shape::Cuboid([0.3, 0.21, 0.69]), at: [-1.4, -0.55, 0.78], role: Role::Hit },
            Solid { shape: Shape::Cuboid([0.3, 0.21, 0.69]), at: [1.4, -0.55, 0.78], role: Role::Hit },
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
        rotor: Some(FLIGHT),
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

/// The pilot's rocket pods.
const MOUNTS: &[MountDef] = &[
    MountDef {
        seat: 0,
        aim: Aim::Fixed,
        muzzle: Muzzle::Turns(&HELI_POD_PIVOTS),
        fire: Fire::Rocket { kind: PROJECTILE_ROCKET, speed: HELI_ROCKET_LAUNCH_SPEED, ttl: ROCKET_TTL_TICKS },
        trigger: BUTTON_FIRE,
        cooldown: HELI_ROCKET_COOLDOWN_TICKS,
        spread: 0.0,
        recoil: 0.0,
        rock: MountDef::STEADY,
        heat: 0.0,
        ammo: None,
        needs: &[],
        show: Show::Hidden,
        eye: None,
        sight: false,
        stand_in: None,
    },
];
