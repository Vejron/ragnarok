//! The Huey: everything the game knows about it.

use super::*;

/// The Huey (`KIND_HUEY`): an army utility helicopter after the UH-1D, in the Swedish army's olive green,
/// with skids, a long tail boom and a big two-blade rotor. It carries six: the pilot (seat 0) front right;
/// the door gunner (seat 1) in the open right-hand door behind a heavy machine gun on a post, which swings
/// round that side of the helicopter (`HUEY_GUN_*`); one beside the pilot (seat 2); and three on the bench
/// across the back of the cabin. It flies as the gunship does (`Lift::Rotor`), heavier and slower, with a
/// searchlight under the nose. Same body axes as the car.
pub const HUEY_SEATS: usize = 6;
/// Half the box round the cabin and cockpit, from the skids' soles up to the doors' heads, metres.
pub const HUEY_HALF_EXTENTS: [f32; 3] = [1.25, 1.15, 2.7];
/// Half the cabin's roof over that box and its middle in the hull frame, then the engine and gearbox
/// housing's on top of it (the doghouse), metres.
pub const HUEY_ROOF_HALF: [f32; 3] = [1.05, 0.16, 1.6];
pub const HUEY_ROOF_CENTRE: [f32; 3] = [0.0, 1.31, 0.1];
pub const HUEY_HOUSING_HALF: [f32; 3] = [0.55, 0.36, 1.65];
pub const HUEY_HOUSING_CENTRE: [f32; 3] = [0.0, 1.49, 1.75];
/// Half the body where it draws in behind the cabin and its middle, then the tail boom's and the fin's at
/// its end, metres: the tail reaches nearly seven metres past the cabin's box.
pub const HUEY_WAIST_HALF: [f32; 3] = [0.6, 0.6, 0.5];
pub const HUEY_WAIST_CENTRE: [f32; 3] = [0.0, 0.5, 3.15];
pub const HUEY_BOOM_HALF: [f32; 3] = [0.28, 0.36, 2.75];
pub const HUEY_BOOM_CENTRE: [f32; 3] = [0.0, 0.77, 6.4];
pub const HUEY_FIN_HALF: [f32; 3] = [0.12, 0.7, 0.65];
pub const HUEY_FIN_CENTRE: [f32; 3] = [0.0, 1.8, 9.0];
/// The main rotor's hub in the hull frame and its radius, metres: a long two-blade rotor, wider than
/// any other helicopter's.
pub const HUEY_ROTOR_HUB: [f32; 3] = [0.0, 2.97, 0.9];
pub const HUEY_ROTOR_RADIUS: f32 = 7.3;
/// The tail rotor's hub, on the left of the fin's top, and its radius, metres.
pub const HUEY_TAIL_HUB: [f32; 3] = [-0.3, 2.5, 9.56];
pub const HUEY_TAIL_RADIUS: f32 = 1.3;
/// Half the tail rotor where a round meets it, metres, and what it takes before it is shot away: as
/// the gunship's (`HELI_TAIL_ROTOR_HP`).
pub const HUEY_TAIL_HALF: [f32; 3] = [0.25, 1.0, 1.0];
/// The searchlight under the nose, in the hull frame, metres.
pub const HUEY_LAMP: [f32; 3] = [0.0, -0.62, -1.95];
/// The lever that hovers it out of ground effect, measured by
/// `the_hueys_hover_lever_holds_it_out_of_ground_effect`.
pub const HUEY_HOVER_LEVER: f32 = 0.588;

/// The door gun: the tank roof gun's 12.7 mm machine gun on a post in the right-hand door. The seat that
/// works it, where it turns in the hull frame and how far the muzzle is from there, metres.
pub const HUEY_GUN_SEAT: usize = 1;
pub const HUEY_GUN_PIVOT: [f32; 3] = [1.15, 0.3, 0.7];
pub const HUEY_GUN_LENGTH: f32 = 1.1;
/// The gunner's head from the post with the gun pointing at the nose: sitting behind it, so that with
/// the gun out of the door they are inboard of it, facing out.
pub const HUEY_GUN_HEAD: [f32; 3] = [0.0, 0.4, 0.65];
/// The middle of the gun's arc, radians from the nose (+ left): straight out of the right-hand door.
/// It swings `HUEY_GUN_YAW_LIMIT` either side of that, nearly to the nose and nearly to the tail,
/// and from `HUEY_GUN_PITCH_MIN` (steeply down, to shoot from a hover) to
/// `HUEY_GUN_PITCH_MAX`, at `HUEY_GUN_SLEW` rad/s.
pub const HUEY_GUN_YAW_CENTRE: f32 = -1.57;
pub const HUEY_GUN_YAW_LIMIT: f32 = 1.3;
pub const HUEY_GUN_PITCH_MIN: f32 = -1.0;
pub const HUEY_GUN_PITCH_MAX: f32 = 0.35;
pub const HUEY_GUN_SLEW: f32 = 2.5;
/// The pilot front right, the door gunner with the gun at the nose (`HUEY_GUN_PIVOT` plus `HUEY_GUN_HEAD`;
/// in play the gunner swings round with the gun), whoever sits beside the pilot, and the three on the bench,
/// which stands to the left to leave the gunner room (`SEAT_HEADS` in build_huey.py).
pub const HUEY_SEAT_HEADS: [[f32; 3]; 6] = [[0.52, 0.78, -1.3], [1.15, 0.7, 1.35], [-0.52, 0.78, -1.3], [-0.92, 0.64, 1.42], [-0.4, 0.64, 1.42], [0.12, 0.64, 1.42]];

/// How it flies: a heavy utility helicopter, about 55 m/s flat out with a climb of about 8 m/s. Its
/// long blades turn slowly, so it sits steadier in a hover than the gunship and answers the cyclic
/// more lazily.
const FLIGHT: Rotorcraft = Rotorcraft {
    thrust: 1.7 * CAR_GRAVITY,
    hover_lever: HUEY_HOVER_LEVER,
    pitch_flow: 20.0,
    tilt_flow: 0.25,
    hover_inflow: 12.0,
    radius: HUEY_ROTOR_RADIUS,
    hub: HUEY_ROTOR_HUB[1],
    ground_effect: 0.15,
    etl_speed: HELI_ETL_SPEED,
    etl_gain: 0.1,
    vortex: 0.4,
    power: 2.6,
    profile: 0.15,
    spool: 0.25,
    inertia: 2.5,
    brake: 0.1,
    low_rotor: HELI_LOW_ROTOR,
    drag: [0.006, 0.003, 0.0013],
    pitch_rate: 0.5,
    roll_rate: 0.75,
    rate_gain: 8.0,
    hold_gain: 3.0,
    cyclic_accel: 5.0,
    yaw_gain: 2.5,
    yaw_rate: 1.4,
    yaw_accel: 3.5,
    torque_yaw: 0.8,
    coordinate_speed: 10.0,
    bank_max: 0.7,
    bank_gain: 3.0,
    weathercock: 2.0,
    tail_arm: 8.66,
    flapback: 0.007,
    transverse: 0.25,
    stall_speed: 65.0,
    blade_stall: 0.3,
    lever_rate: HELI_LEVER_RATE,
    ceiling: HELI_CEILING,
};

/// The turbine in the doghouse, the tanks under the cabin floor, the door gun's receiver and the tail
/// rotor on the fin; those aboard are behind glass or in the open door, hit as anyone is.
const ARMOR: Armor = Armor {
    plates: ALLOY.plates,
    modules: &[
        Module::new(Part::Engine, [0.0, 1.5, 2.4], [0.45, 0.3, 0.8], 110),
        Module::new(Part::Fuel, [0.0, -0.45, 0.6], [0.8, 0.12, 0.8], 90),
        Module::new(Part::Breech, HUEY_GUN_PIVOT, [0.2, 0.12, 0.2], 60),
        Module::new(Part::TailRotor, HUEY_TAIL_HUB, HUEY_TAIL_HALF, HELI_TAIL_ROTOR_HP),
    ],
    canvas: false,
};

pub(super) const HUEY: VehicleDef = VehicleDef {
    kind: KIND_HUEY,
    name: "Huey",
    hp: 120,
    seats: HUEY_SEATS,
    mounts: MOUNTS,
    car_wheels: false,
    crew: Exposure::Glazed,
    seat_heads: &HUEY_SEAT_HEADS,
    // The pilot flies, the gunner works the door gun and the rest are carried: none fires their own.
    crew_guns: false,
    // Its box is taller than the gunship's, so it starts higher to be clear of the ground.
    body: Body { drop_y: 1.35, ..ROTOR },
    spec: Spec {
        half_extents: HUEY_HALF_EXTENTS,
        // 31 m³ of box is about 4 tonnes; the solids add no mass. Nothing below uses the wheel fields.
        density: 130.0,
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
            Solid { shape: Shape::Cuboid(HUEY_ROOF_HALF), at: HUEY_ROOF_CENTRE, role: Role::Part },
            Solid { shape: Shape::Cuboid(HUEY_HOUSING_HALF), at: HUEY_HOUSING_CENTRE, role: Role::Part },
            Solid { shape: Shape::Cuboid(HUEY_WAIST_HALF), at: HUEY_WAIST_CENTRE, role: Role::Part },
            Solid { shape: Shape::Cuboid(HUEY_BOOM_HALF), at: HUEY_BOOM_CENTRE, role: Role::Part },
            // Kept clear of the world as it is placed, as wings are: it stands far behind the box.
            Solid { shape: Shape::Cuboid(HUEY_FIN_HALF), at: HUEY_FIN_CENTRE, role: Role::Wings },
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
    mount_seat: Some(MountSeat { seat: HUEY_GUN_SEAT, pivot: HUEY_GUN_PIVOT, head: HUEY_GUN_HEAD }),
    board: None,
    exit: None,
    doors: NO_DOORS,
    folds: NO_FOLD,
};

/// A 12.7 mm heavy machine gun: the tank's roof gun.
const DOOR_GUN: Fire = Fire::Bullet {
    length: HUEY_GUN_LENGTH,
    damage: TANK_MG_DAMAGE,
    vehicle: TANK_MG_VEHICLE_DAMAGE,
    plane: TANK_MG_PLANE_DAMAGE,
    weapon: WEAPON_MG,
    range: TANK_MG_RANGE,
    pen: Pen::ball(20.0, 12.0, TANK_MG_RANGE, 12.7),
};

/// The door gun, turned round the right-hand side by the gunner's look.
const MOUNTS: &[MountDef] = &[MountDef {
    seat: HUEY_GUN_SEAT,
    aim: Aim::Mount {
        centre: HUEY_GUN_YAW_CENTRE,
        yaw_limit: Some(HUEY_GUN_YAW_LIMIT),
        pitch: (HUEY_GUN_PITCH_MIN, HUEY_GUN_PITCH_MAX),
        slew: HUEY_GUN_SLEW,
    },
    muzzle: Muzzle::One(HUEY_GUN_PIVOT),
    fire: DOOR_GUN,
    trigger: BUTTON_FIRE,
    cooldown: TANK_MG_COOLDOWN_TICKS,
    spread: TANK_MG_SPREAD,
    recoil: 0.0,
    rock: MountDef::STEADY,
    heat: TANK_MG_HEAT,
    ammo: None,
    needs: &[Need::Breech],
    show: Show::Turret,
    eye: Some(Eye { back: GUNNER_BACK, up: GUNNER_UP, inside: None }),
    sight: false,
    stand_in: None,
}];
