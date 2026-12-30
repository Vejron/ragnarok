//! The RG-32: everything the game knows about it.

use super::*;

/// The RG-32 (`KIND_RG32`): a mine-protected patrol car, the Swedish army's Galten, at the size of the real
/// one. The driver (seat 0) and three more ride in an armoured cab that rifles do not get into: a passenger
/// beside them (seat 1) and one behind (seat 3), who fire their own guns out of the ports in its windows,
/// and the gunner (seat 2), who stands in the roof hatch behind a heavy machine gun, head and shoulders in
/// the open, turning with it all the way round.
pub const RG32_SEATS: usize = 4;
/// Half the box of its lower hull, metres: from the belly, 0.65 m off the ground, to the windows' foot, and
/// from the back wall to the bumper. The cab stands on it (`CAB`).
pub const RG32_HALF_EXTENTS: [f32; 3] = [0.95, 0.485, 2.42];
pub const RG32_WHEEL_RADIUS: f32 = 0.54;
pub const RG32_TRACK_HALF: f32 = 0.91;
/// Where its front and rear axles are along it, front first, metres: 2.9 m apart.
pub const RG32_AXLES_Z: [f32; 2] = [-1.39, 1.51];
pub const RG32_HARD_POINT_Y: f32 = -0.27;
pub const RG32_SUSPENSION_REST: f32 = 0.5;
/// Measured by `ride_heights_differ_between_cars` in vehicle.rs.
pub const RG32_RIDE_HEIGHT: f32 = 1.135;
pub const RG32_MAX_STEER: f32 = 0.5;
/// About 100 km/h, slower than the jeep.
pub const RG32_MAX_SPEED: f32 = 28.0;
/// The seat that works the machine gun.
pub const RG32_MG_SEAT: usize = 2;
/// Where the gun turns and tips: over the middle of the hatch, on the barrel's line, at the gunner's
/// shoulders. The gun is on arms ahead of them, so it turns round them.
pub const RG32_MG_PIVOT: [f32; 3] = [0.0, 1.525, 0.5];
/// The gunner's head from the pivot, with the gun pointing ahead.
pub const RG32_MG_HEAD: [f32; 3] = [0.0, 0.28, 0.1];
pub const RG32_MG_LENGTH: f32 = 1.75;
/// Its elevation, radians (+ is up): steep enough for aircraft, and down as far as clears the roof.
pub const RG32_MG_PITCH_MIN: f32 = -0.25;
pub const RG32_MG_PITCH_MAX: f32 = 0.9;
pub const RG32_MG_SLEW: f32 = 2.5;
/// The same 12.7 mm gun as on the tank's roof: ten rounds a second.
pub const RG32_MG_COOLDOWN_TICKS: u32 = 6;
pub const RG32_MG_SPREAD: f32 = 0.012;
pub const RG32_MG_RANGE: f32 = 300.0;
pub const RG32_MG_DAMAGE: u8 = 16;
pub const RG32_MG_PLANE_DAMAGE: u8 = 8;
pub const RG32_MG_VEHICLE_DAMAGE: u8 = 4;
/// Heat a round puts in the barrel: about six seconds of holding the trigger jams it.
pub const RG32_MG_HEAT: f32 = 10.5;
/// The driver on the left, the passenger beside them, the gunner as they stand with the gun ahead
/// (`RG32_MG_PIVOT` plus `RG32_MG_HEAD`), and the one behind on the right (`HEADS` in build_rg32.py).
pub const RG32_SEAT_HEADS: [[f32; 3]; 4] = [[-0.45, 0.815, -0.1], [0.45, 0.815, -0.1], [0.0, 1.805, 0.6], [0.5, 0.815, 0.85]];

/// The armoured cab over the lower hull: its windscreen leans back, and its sides lean in a little.
const CAB: Solid = Solid { role: Role::Part, ..Solid::cabin(0.485, 1.185, [-0.85, 2.42], [-0.37, 2.33], [0.86, 0.74]) };

/// Plate and glass that stop every rifle, though not a heavy machine gun close by or anything larger; thinner
/// over the engine, and thickest under the floor, whose V throws a blast out to the sides.
const ARMOR: Armor = Armor {
    plates: &[
        Plate::hull("armoured cab", Zone::Front, 14.0).on(0).all_round(),
        Plate::hull("engine cover", Zone::Top, 8.0),
        Plate::hull("nose", Zone::Front, 10.0),
        Plate::hull("hull side", Zone::Side, 14.0),
        Plate::hull("back door", Zone::Back, 14.0),
        Plate::hull("belly", Zone::Belly, 20.0),
    ],
    modules: &[
        Module::new(Part::Engine, [0.0, 0.1, -1.5], [0.42, 0.3, 0.4], 140),
        Module::new(Part::Fuel, [0.0, -0.2, 1.9], [0.5, 0.18, 0.3], 100),
        Module::crew(0, [-0.45, 0.5, -0.1], [0.25, 0.4, 0.3]),
        Module::crew(1, [0.45, 0.5, -0.1], [0.25, 0.4, 0.3]),
        Module::crew(2, [0.0, 0.6, 0.55], [0.18, 0.5, 0.18]),
        Module::crew(3, [0.5, 0.5, 0.85], [0.25, 0.4, 0.3]),
    ],
    canvas: false,
};

const MG: Fire = Fire::Bullet {
    length: RG32_MG_LENGTH,
    damage: RG32_MG_DAMAGE,
    vehicle: RG32_MG_VEHICLE_DAMAGE,
    plane: RG32_MG_PLANE_DAMAGE,
    weapon: WEAPON_MG,
    range: RG32_MG_RANGE,
    pen: Pen::ball(20.0, 12.0, RG32_MG_RANGE, 12.7),
};

/// Seven tonnes on a hull made to be blown up: it shoulders things aside and takes a drop, but trees stop it.
const BODY: Body = Body { drop_y: 1.3, ram: 1.5, crash: 0.5, belly: 5.0, fall: Fall::Settles, ..CAR };

pub(super) const RG32: VehicleDef = VehicleDef {
    kind: KIND_RG32,
    name: "RG-32",
    hp: 150,
    seats: RG32_SEATS,
    mounts: MOUNTS,
    car_wheels: true,
    crew: Exposure::Armoured,
    seat_heads: &RG32_SEAT_HEADS,
    crew_guns: true,
    body: BODY,
    spec: Spec {
        half_extents: RG32_HALF_EXTENTS,
        // 8.9 m³ of box is 7.3 tonnes.
        density: 818.0,
        wheel_radius: RG32_WHEEL_RADIUS,
        track_half: RG32_TRACK_HALF,
        axles: &RG32_AXLES_Z,
        hard_point_y: RG32_HARD_POINT_Y,
        tail_up: 0.0,
        suspension_rest: RG32_SUSPENSION_REST,
        max_suspension_force: 300_000.0,
        // About 5 m/s² from a standstill: it takes its time.
        engine_force: 36_000.0,
        drive: Drive::All,
        max_speed: RG32_MAX_SPEED,
        steer_lock: RG32_MAX_STEER,
        steer_axles: Spec::FRONT_STEER,
        turn_rate: 0.0,
        lift: Lift::Wheels,
        linear_damping: 0.05,
        // Its weight is in the floor and the running gear: a tall body, but it does not go over flat out at full lock.
        com_drop: 0.45,
        tank: Some(BOOST_FULL),
        buttons: Buttons::Boost,
        boost: Some(Boost::HEAVY),
        aims: false,
        solids: &[CAB],
        tongue: 0.0,
        slide: 0.0,
        roll: 0.0,
        nose: 0.0,
        // The underside rises from each axle out to the bumper.
        sweep: 0.8,
        steer_time: 0.0,
        steer_fade: STEER_FADE,
        // Too heavy to skip over water: it sinks and wades along the bed.
        skim: None,
        swim: None,
        bow: 0.0,
        profile: Spec::BOX,
        // Softer than a car's and with a longer travel, for rough ground, but damped well for its height.
        springs: Springs { stiffness: 14.0, compression: 1.1, damping: 2.0, travel: 0.4 },
        airframe: None,
        rotor: None,
        gait: None,
        arms: None,
        rear: Spec::ONE_BODY,
        runners: None,
    },
    armor: ARMOR,
    drone: None,
    mount_seat: Some(MountSeat { seat: RG32_MG_SEAT, pivot: RG32_MG_PIVOT, head: RG32_MG_HEAD }),
    board: None,
    exit: None,
    doors: NO_DOORS,
    folds: NO_FOLD,
};

/// The machine gun on its ring round the hatch, turned all the way round by the gunner's look.
const MOUNTS: &[MountDef] = &[MountDef {
    seat: RG32_MG_SEAT,
    aim: Aim::Mount { centre: 0.0, yaw_limit: None, pitch: (RG32_MG_PITCH_MIN, RG32_MG_PITCH_MAX), slew: RG32_MG_SLEW },
    muzzle: Muzzle::One(RG32_MG_PIVOT),
    fire: MG,
    trigger: BUTTON_FIRE,
    cooldown: RG32_MG_COOLDOWN_TICKS,
    spread: RG32_MG_SPREAD,
    recoil: 0.0,
    rock: MountDef::STEADY,
    heat: RG32_MG_HEAT,
    ammo: None,
    needs: &[],
    show: Show::Turret,
    eye: Some(Eye { back: GUNNER_BACK, up: GUNNER_UP, inside: None }),
    sight: false,
    stand_in: None,
}];
