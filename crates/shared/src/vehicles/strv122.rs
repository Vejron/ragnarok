//! The Strv 122: everything the game knows about it.

use super::*;

/// The Strv 122 (`KIND_STRV122`): the Swedish Leopard 2 with a wedge of add-on armour on its turret,
/// the heaviest tank in the game. A driver (seat 0) in the hull front, a gunner (seat 1) who aims the
/// turret and fires the 120 mm gun, and a commander (seat 2) out of the roof hatch on
/// the Strv 104's heavy machine gun on the loader's hatch. Its size and shape are the real tank's. Same body axes as the car.
pub const STRV122_SEATS: usize = 3;
/// Half the hull's bounding box, metres: 7.72 m long, 3.64 m wide over the thick armour on the front of
/// its skirts and 1.35 m deep from the belly, which is 0.5 m off the ground, to the hull roof, 1.85 m off it.
pub const STRV122_HALF_EXTENTS: [f32; 3] = [1.82, 0.675, 3.86];
/// Road wheel radius, metres: the real wheels are 0.72 m across.
pub const STRV122_WHEEL_RADIUS: f32 = 0.36;
/// How far each track runs from the middle, metres.
pub const STRV122_TRACK_HALF: f32 = 1.38;
/// Z of the three axles the physics rides on, front first. The model draws seven road wheels between.
pub const STRV122_AXLES_Z: [f32; 3] = [-2.7, 0.0, 2.7];
/// Z of the road wheels the model draws on either side, front first, metres.
pub const STRV122_WHEELS_Z: [f32; 7] = [-2.32, -1.55, -0.78, 0.25, 1.0, 1.78, 2.55];
/// Where the hull's centre settles over flat ground, metres: measured by `ride_heights_differ_between_cars`.
pub const STRV122_RIDE_HEIGHT: f32 = 1.18;
pub const STRV122_HARD_POINT_Y: f32 = -0.3;
/// It sinks 18 cm into its springs (`Springs::TANK`) under its own weight.
pub const STRV122_SUSPENSION_REST: f32 = 0.6976;
/// Top speed on the flat, m/s (about 61 km/h): quicker than the Strv 104 for its far more powerful engine.
pub const STRV122_MAX_SPEED: f32 = 17.0;
/// Yaw rate at full stick, rad/s: a slower pivot than the lighter tanks.
pub const STRV122_TURN_RATE: f32 = 1.0;
/// Where the turret ring sits in the hull frame, a little ahead of the hull's middle, at the height of
/// the gun's bore, which is low in the turret: the turret turns about it and the gun nods about it.
pub const STRV122_TURRET_PIVOT: [f32; 3] = [0.0, 0.81, -0.3];
/// How far the muzzle is from the ring, metres: the 120 mm gun reaches 2.3 m past the nose, which makes
/// the tank 10 m long with the gun forward.
pub const STRV122_BARREL_LENGTH: f32 = 5.85;
/// The turret is solid: a cylinder over the ring, its base the hull's roof and its top 2.72 m off the
/// ground, so its middle is above the gun.
pub const STRV122_TURRET_CENTRE: [f32; 3] = [0.0, 1.065, -0.3];
pub const STRV122_TURRET_RADIUS: f32 = 1.3;
pub const STRV122_TURRET_HALF_HEIGHT: f32 = 0.475;
/// How fast the turret and barrel follow the gunner's aim, rad/s.
pub const STRV122_TURRET_SLEW: f32 = 1.5;
pub const STRV122_BARREL_SLEW: f32 = 1.0;
/// Barrel elevation limits, radians (+ is up): it depresses far, 9 degrees, as the real one does.
pub const STRV122_BARREL_MIN: f32 = -0.16;
pub const STRV122_BARREL_MAX: f32 = 0.34;
/// What it takes to knock the turret off: damage from hits on the turret and the hull's roof. Past it
/// `DAMAGE_TURRET` is set, the gunner dies and the gun is gone until the tank respawns. Mirrors
/// `STRV122_TURRET_HP` in `sim/consts.ts`.
pub const STRV122_TURRET_HP: u8 = 110;

/// The seat that works the roof machine gun.
pub const STRV122_MG_SEAT: usize = 2;
/// Where the roof gun turns, from the turret ring in the turret's frame: on the front of the ring of the
/// loader's hatch, on the left of the roof.
pub const STRV122_MG_AT: [f32; 3] = [-0.6, 1.01, 0.26];
/// The commander's head from the ring, with the turret ahead: out of the loader's hatch, behind the gun,
/// and clear over the turret's solid.
pub const STRV122_MG_HEAD: [f32; 3] = [-0.6, 1.29, 0.78];
/// The Strv 104's gun (`TANK_MG_LENGTH`), and its numbers.
pub const STRV122_MG_LENGTH: f32 = 1.33;
/// How far the roof gun turns either side of where the cannon points, and its elevation, radians (+ is up).
pub const STRV122_MG_YAW_LIMIT: f32 = 1.57;
pub const STRV122_MG_PITCH_MIN: f32 = -0.25;
pub const STRV122_MG_PITCH_MAX: f32 = 0.9;
pub const STRV122_MG_SLEW: f32 = 2.5;
pub const STRV122_MG_COOLDOWN_TICKS: u32 = 6;
pub const STRV122_MG_SPREAD: f32 = 0.012;
pub const STRV122_MG_RANGE: f32 = 300.0;
pub const STRV122_MG_DAMAGE: u8 = 16;
pub const STRV122_MG_PLANE_DAMAGE: u8 = 8;
pub const STRV122_MG_VEHICLE_DAMAGE: u8 = 4;
/// Heat a round puts in the barrel, of 255: about six seconds of holding the trigger jams it.
pub const STRV122_MG_HEAT: f32 = 10.5;

/// The hull's side outline, `[z, y]`: a long, flat glacis from a nose a little under the roof's height
/// to the roof, a flat roof, a bevel down to the upright tail, and the plates under the nose and the tail
/// leaning in to the belly.
const PROFILE: &[[f32; 2]] = &[[-3.86, 0.0], [-2.7, 0.675], [3.55, 0.675], [3.86, 0.2], [3.86, -0.2], [3.45, -0.675], [-3.4, -0.675]];

/// A modern tank's armour: the thickest on the turret's wedge and its mantlet, a glacis that lies so
/// flat that a level shot has four times its thickness to get through, and thin plates over the engine
/// and under the hull. It has no slit a round can go in through.
const ARMOR: Armor = Armor {
    plates: &[
        Plate::hull("mantlet", Zone::Front, 100.0).on(0).within(Box3::new([0.0, 0.81, -1.85], [0.4, 0.3, 0.15])).glances(72.0),
        Plate::hull("turret front", Zone::Front, 120.0).on(0).sloped(20.0).glances(68.0),
        Plate::hull("turret roof", Zone::Top, 15.0).on(0).glances(80.0),
        Plate::hull("turret side", Zone::Side, 45.0).on(0).all_round().glances(70.0),
        Plate::hull("engine deck", Zone::Top, 12.0).within(Box3::new([0.0, 0.675, 2.45], [1.7, 0.1, 1.2])).glances(80.0),
        Plate::hull("glacis", Zone::Top, 80.0).within(Box3::new([0.0, 0.3, -3.28], [1.77, 0.4, 0.62])).glances(76.0),
        Plate::hull("lower front", Zone::Front, 60.0).glances(70.0),
        Plate::hull("hull side", Zone::Side, 40.0).glances(74.0),
        Plate::hull("hull rear", Zone::Back, 25.0).glances(78.0),
        Plate::hull("hull roof", Zone::Top, 15.0).glances(80.0),
        Plate::hull("belly", Zone::Belly, 15.0).glances(80.0),
    ],
    // The engine and gearbox at the back with the fuel ahead of them, the hull's rounds front left, the
    // driver front right, and the gunner and the gun's breech in the turret.
    modules: &[
        Module::new(Part::TrackLeft, [-1.38, -0.3, 0.0], [0.31, 0.33, 3.86], 70).over(&STRV122_WHEELS_Z),
        Module::new(Part::TrackRight, [1.38, -0.3, 0.0], [0.31, 0.33, 3.86], 70).over(&STRV122_WHEELS_Z),
        Module::new(Part::Engine, [0.0, 0.0, 2.6], [1.2, 0.5, 1.0], 100),
        Module::new(Part::Transmission, [0.0, -0.2, 3.5], [1.0, 0.3, 0.25], 100),
        Module::new(Part::Fuel, [0.0, -0.35, 1.3], [1.2, 0.25, 0.4], 70),
        Module::new(Part::Ammo, [-0.95, 0.0, -2.5], [0.45, 0.35, 0.6], 90),
        Module::crew(0, [0.5, 0.0, -2.7], [0.4, 0.5, 0.5]),
        Module::new(Part::Breech, [0.0, 0.81, -0.95], [0.18, 0.16, 0.35], 80).in_turret(),
        Module::crew(1, [0.0, 1.05, 0.0], [0.6, 0.45, 0.6]).in_turret(),
    ],
    canvas: false,
};

/// A 12.7 mm heavy machine gun.
const ROOF_GUN: Fire = Fire::Bullet { length: STRV122_MG_LENGTH, damage: STRV122_MG_DAMAGE, vehicle: STRV122_MG_VEHICLE_DAMAGE, plane: STRV122_MG_PLANE_DAMAGE, weapon: WEAPON_MG, range: STRV122_MG_RANGE, pen: Pen::ball(20.0, 12.0, STRV122_MG_RANGE, 12.7) };

const SHELL: Fire = Fire::Shell { kind: PROJECTILE_SHELL, alt: PROJECTILE_HE, speed: SHELL_SPEED, length: STRV122_BARREL_LENGTH, ttl: SHELL_TTL_TICKS };

pub(super) const STRV122: VehicleDef = VehicleDef {
    kind: KIND_STRV122,
    name: "Strv 122",
    hp: 255,
    seats: STRV122_SEATS,
    mounts: MOUNTS,
    car_wheels: false,
    crew: Exposure::Sealed,
    seat_heads: &[],
    crew_guns: false,
    body: TRACKS,
    spec: Spec {
        half_extents: STRV122_HALF_EXTENTS,
        // The hull's box at 606 kg/m³ is about 20 tonnes: the heaviest vehicle on the ground, so a ram from
        // it throws a tank aside. The engine pulls about 8 m/s².
        density: 606.0,
        wheel_radius: STRV122_WHEEL_RADIUS,
        track_half: STRV122_TRACK_HALF,
        axles: &STRV122_AXLES_Z,
        hard_point_y: STRV122_HARD_POINT_Y,
        tail_up: 0.0,
        suspension_rest: STRV122_SUSPENSION_REST,
        max_suspension_force: 1_300_000.0,
        engine_force: 170_000.0,
        drive: Drive::All,
        max_speed: STRV122_MAX_SPEED,
        steer_lock: 0.0,
        steer_axles: Spec::FRONT_STEER,
        turn_rate: STRV122_TURN_RATE,
        lift: Lift::Wheels,
        linear_damping: 0.05,
        com_drop: 0.0,
        tank: Some(BOOST_FULL),
        buttons: Buttons::Boost,
        boost: Some(Boost::HEAVY),
        aims: false,
        solids: &[Solid { shape: Shape::Cylinder { half_height: STRV122_TURRET_HALF_HEIGHT, radius: STRV122_TURRET_RADIUS }, at: STRV122_TURRET_CENTRE, role: Role::Turret }],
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
        profile: PROFILE,
        springs: Springs::TANK,
        airframe: None,
        rotor: None,
        gait: None,
        arms: None,
        rear: Spec::ONE_BODY,
        runners: None,
    },
    armor: ARMOR,
    drone: None,
    mount_seat: Some(MountSeat { seat: STRV122_MG_SEAT, pivot: STRV122_TURRET_PIVOT, head: STRV122_MG_HEAD }),
    board: None,
    exit: None,
    doors: NO_DOORS,
    folds: NO_FOLD,
};

/// The cannon, then the roof gun, which reads the turret's yaw as of this tick, then the smoke
/// dischargers on the turret's cheeks.
const MOUNTS: &[MountDef] = &[
    MountDef {
        seat: 1,
        aim: Aim::Turret { slew: STRV122_TURRET_SLEW, pitch: (STRV122_BARREL_MIN, STRV122_BARREL_MAX), pitch_slew: STRV122_BARREL_SLEW },
        muzzle: Muzzle::One(STRV122_TURRET_PIVOT),
        fire: SHELL,
        trigger: BUTTON_FIRE,
        cooldown: SHELL_COOLDOWN_TICKS,
        spread: 0.0,
        recoil: SHELL_RECOIL,
        rock: MountDef::STEADY,
        heat: 0.0,
        ammo: None,
        needs: &[Need::Turret, Need::Breech],
        show: Show::Turret,
        eye: Some(Eye { back: TANK_AIM_BACK, up: GUNNER_UP, inside: None }),
        sight: true,
        stand_in: Some(0),
    },
    MountDef {
        seat: STRV122_MG_SEAT,
        aim: Aim::Pintle { yaw_limit: STRV122_MG_YAW_LIMIT, pitch: (STRV122_MG_PITCH_MIN, STRV122_MG_PITCH_MAX), slew: STRV122_MG_SLEW },
        muzzle: Muzzle::Pintle { ring: STRV122_TURRET_PIVOT, at: STRV122_MG_AT },
        fire: ROOF_GUN,
        trigger: BUTTON_FIRE,
        cooldown: STRV122_MG_COOLDOWN_TICKS,
        spread: STRV122_MG_SPREAD,
        recoil: 0.0,
        rock: MountDef::STEADY,
        heat: STRV122_MG_HEAT,
        ammo: None,
        needs: &[Need::Turret],
        show: Show::Pintle,
        eye: Some(Eye { back: ROOF_AIM_BACK, up: ROOF_AIM_UP, inside: None }),
        sight: false,
        stand_in: None,
    },
    smoke_dischargers(1, Muzzle::Pintle { ring: STRV122_TURRET_PIVOT, at: [0.0, 0.6, 0.2] }, &[Need::Turret], Some(0)),
];
