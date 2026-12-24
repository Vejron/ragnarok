//! The Gullwing (`KIND_ROADSTER`): everything the game knows about it.

use super::*;

/// The Roadster (`KIND_ROADSTER`), shown as the Gullwing: a flat, sharp-edged eighties wedge in bare
/// brushed steel, two seats behind glass under gull-wing doors, rebuilt with an electric motor. It
/// stands a little higher than a sports car on bigger wheels, and drives as any other car does: run
/// boosts its motor, and jump is the handbrake. Its hop and hover went to the Sentinel (`KIND_SCANNER`).
pub const ROADSTER_SEATS: usize = 2;
pub const ROADSTER_HALF_EXTENTS: [f32; 3] = [0.95, 0.3, 2.2];
pub const ROADSTER_WHEEL_RADIUS: f32 = 0.34;
pub const ROADSTER_TRACK_HALF: f32 = 0.8;
pub const ROADSTER_AXLE_Z: f32 = 1.42;
pub const ROADSTER_HARD_POINT_Y: f32 = 0.05;
pub const ROADSTER_SUSPENSION_REST: f32 = 0.28;
/// Measured by `ride_heights_differ_between_cars` in vehicle.rs.
pub const ROADSTER_RIDE_HEIGHT: f32 = 0.477;
pub const ROADSTER_MAX_STEER: f32 = 0.4;
pub const ROADSTER_MAX_SPEED: f32 = 62.0;
/// The driver on the left and a passenger beside them, under the roof.
pub const ROADSTER_SEAT_HEADS: [[f32; 3]; 2] = [[-0.38, 0.48, 0.32], [0.38, 0.48, 0.32]];

/// Its cabin over the hull box, measured off the model's glass: the windscreen's foot to the rear
/// glass's, under the roof. It is glass (`GLAZED`): a round goes through it to whoever sits behind.
const CABIN: Solid = Solid::cabin(ROADSTER_HALF_EXTENTS[1], 0.7, [-0.5, 1.75], [0.0, 0.78], [0.86, 0.66]);

/// The driver's gull wing, measured off the model (`build_car.py` prints it): the front of its foot,
/// how long and tall it is, and the roof hinge it lifts on. The passenger's is its mirror.
pub const ROADSTER_DOOR: DoorDef = DoorDef::gull([-0.9, -0.12, -0.5], 1.28, 0.8, [-0.2, 0.68]);

/// The motor up front and the fuel tank behind the seats; the crew sit behind glass.
const ARMOR: Armor = Armor {
    plates: GLAZED.plates,
    modules: &[
        Module::new(Part::Engine, [0.0, 0.0, -1.6], [0.45, 0.22, 0.45], 110),
        Module::new(Part::Fuel, [0.0, -0.05, 1.75], [0.4, 0.12, 0.25], 90),
    ],
    canvas: false,
};

pub(super) const ROADSTER: VehicleDef = VehicleDef {
    kind: KIND_ROADSTER,
    name: "Gullwing",
    hp: 100,
    seats: ROADSTER_SEATS,
    mounts: &[],
    car_wheels: true,
    crew: Exposure::Glazed,
    seat_heads: &ROADSTER_SEAT_HEADS,
    crew_guns: true,
    body: CAR,
    spec: Spec {
        half_extents: ROADSTER_HALF_EXTENTS,
        // The sports car's body with a bigger motor.
        density: 200.0,
        wheel_radius: ROADSTER_WHEEL_RADIUS,
        track_half: ROADSTER_TRACK_HALF,
        axles: &[-ROADSTER_AXLE_Z, ROADSTER_AXLE_Z],
        hard_point_y: ROADSTER_HARD_POINT_Y,
        tail_up: 0.0,
        suspension_rest: ROADSTER_SUSPENSION_REST,
        max_suspension_force: 60_000.0,
        engine_force: 18_000.0,
        drive: Drive::All,
        max_speed: ROADSTER_MAX_SPEED,
        steer_lock: ROADSTER_MAX_STEER,
        steer_axles: Spec::FRONT_STEER,
        turn_rate: 0.0,
        lift: Lift::Wheels,
        linear_damping: 0.05,
        com_drop: 0.02,
        tank: Some(BOOST_FULL),
        fuel: Some(480.0),
        buttons: Buttons::Boost,
        boost: Some(Boost::CAR),
        aims: false,
        solids: &[CABIN],
        tongue: 0.0,
        slide: 0.0,
        roll: 0.0,
        nose: 0.0,
        // The underside rises from under each axle out to the bumper.
        sweep: 0.8,
        steer_time: 0.0,
        steer_fade: STEER_FADE,
        // It skips over water flat out, and a turn drops it in.
        skim: Some(Skim { sink_speed: 20.0, plane_speed: 28.0, thrust: 0.15, grip: 0.4, bank_drag: 1.6 }),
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
    doors: &[ROADSTER_DOOR, ROADSTER_DOOR.mirrored()],
    folds: NO_FOLD,
};
