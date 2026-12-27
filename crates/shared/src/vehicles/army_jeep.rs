//! The army jeep: everything the game knows about it.

use super::*;

/// The army jeep (`KIND_ARMY_JEEP`): a short, open four-by-four in olive drab, with a roll cage
/// over four seats, no doors, a winch on its bumper and a spare wheel on its tail. Lighter, shorter and nimbler
/// than the Bronco (`KIND_JEEP`), and unarmed but for what its passengers carry. Half extents of the chassis box,
/// metres: from the sills up to the top of the tub, and from bumper to bumper.
pub const ARMY_JEEP_HALF_EXTENTS: [f32; 3] = [0.95, 0.36, 1.93];
pub const ARMY_JEEP_WHEEL_RADIUS: f32 = 0.43;
/// Wheel hard points relative to the chassis centre: half the track, and the distance of the
/// axles from the centre along Z. Front axle is at -Z.
pub const ARMY_JEEP_TRACK_HALF: f32 = 0.843;
pub const ARMY_JEEP_AXLE_Z: f32 = 1.211;
pub const ARMY_JEEP_HARD_POINT_Y: f32 = -0.17;
pub const ARMY_JEEP_SUSPENSION_REST: f32 = 0.4;
/// Height of the chassis centre above flat ground once the suspension has settled (measured by
/// `ride_heights_differ_between_cars` in the physics' tests).
pub const ARMY_JEEP_RIDE_HEIGHT: f32 = 0.907;
/// Largest steering angle of the front wheels, radians. The wire carries it as -127..=127.
pub const ARMY_JEEP_MAX_STEER: f32 = 0.55;
/// Forward speed above which engine force fades to zero, m/s.
pub const ARMY_JEEP_MAX_SPEED: f32 = 34.0;
/// Seated players: the driver, one beside them and two on the bench behind, under the roll cage.
pub const ARMY_JEEP_SEATS: usize = 4;
/// Where each one's head is, in the hull frame.
pub const ARMY_JEEP_SEAT_HEADS: [[f32; 3]; 4] = [[-0.38, 0.75, 0.42], [0.38, 0.75, 0.42], [-0.32, 0.79, 1.28], [0.32, 0.79, 1.28]];

/// Its engine under the bonnet and its fuel tank under the back floor; its crew sit in the open, hit as anyone is.
const ARMOR: Armor = Armor {
    plates: SHEET.plates,
    modules: &[
        Module::new(Part::Engine, [0.0, 0.04, -1.1], [0.42, 0.28, 0.4], 110),
        Module::new(Part::Fuel, [0.0, -0.22, 1.45], [0.38, 0.12, 0.28], 90),
    ],
    canvas: false,
};

pub(super) const ARMY_JEEP: VehicleDef = VehicleDef {
    kind: KIND_ARMY_JEEP,
    name: "Jeep",
    hp: 100,
    seats: ARMY_JEEP_SEATS,
    mounts: &[],
    car_wheels: true,
    crew: Exposure::Open,
    seat_heads: &ARMY_JEEP_SEAT_HEADS,
    crew_guns: true,
    body: CAR,
    spec: Spec {
        half_extents: ARMY_JEEP_HALF_EXTENTS,
        // The box is 5.3 m³, so it weighs about 1.5 tonnes.
        density: 280.0,
        wheel_radius: ARMY_JEEP_WHEEL_RADIUS,
        track_half: ARMY_JEEP_TRACK_HALF,
        axles: &[-ARMY_JEEP_AXLE_Z, ARMY_JEEP_AXLE_Z],
        hard_point_y: ARMY_JEEP_HARD_POINT_Y,
        tail_up: 0.0,
        suspension_rest: ARMY_JEEP_SUSPENSION_REST,
        max_suspension_force: 60_000.0,
        // About 8 m/s² away from a standstill.
        engine_force: 11_800.0,
        drive: Drive::All,
        max_speed: ARMY_JEEP_MAX_SPEED,
        steer_lock: ARMY_JEEP_MAX_STEER,
        steer_axles: Spec::FRONT_STEER,
        turn_rate: 0.0,
        lift: Lift::Wheels,
        linear_damping: 0.05,
        // It is as tall as it is wide: its weight hangs low, or it goes over at full lock.
        com_drop: 0.42,
        tank: Some(BOOST_FULL),
        fuel: Spec::FUEL,
        buttons: Buttons::Boost,
        boost: Some(Boost::CAR),
        aims: false,
        solids: &[],
        tongue: 0.0,
        slide: 0.0,
        roll: 0.0,
        nose: 0.0,
        // The underside rises from just outside each axle to the bumper.
        sweep: 0.5,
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
