//! The Roadster: everything the game knows about it.

use super::*;

/// The Roadster (`KIND_ROADSTER`), shown as the Gullwing: a flat, sharp-edged eighties wedge in bare
/// brushed steel, two seats behind glass under gull-wing doors, rebuilt with an electric motor and
/// cold-gas thrusters fed from a tank of compressed air. It stands a little higher than a sports car
/// on bigger wheels, and has three tricks: rear nozzles that push it far past what the tyres could (Shift), a hop straight up off the
/// ground (Space), and lift nozzles that hold it in the air while Space stays held. Thrust drains
/// the tank, which refills while it sits on its wheels.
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
/// The air tank, as a share of full.
pub const ROADSTER_AIR: f32 = 1.0;
/// The rear nozzles' push along the nose, m/s²: well past the tyres' grip.
pub const ROADSTER_BOOST_ACCEL: f32 = 24.0;
/// Air the rear nozzles use, share of the tank per second: about three seconds of boost.
pub const ROADSTER_BOOST_DRAIN: f32 = 0.33;
/// Upward speed a hop adds, m/s: enough to clear a row of cars.
pub const ROADSTER_HOP_SPEED: f32 = 9.0;
/// Air a hop uses, share of the tank.
pub const ROADSTER_HOP_COST: f32 = 0.15;
/// While hovering, the lift nozzles hold this upward speed, m/s, and use this share of the tank per second.
pub const ROADSTER_HOVER_CLIMB: f32 = 1.0;
pub const ROADSTER_HOVER_DRAIN: f32 = 0.25;
/// How hard the lift nozzles chase that speed, per second, and the most they add to gravity's worth, m/s².
pub const ROADSTER_HOVER_GAIN: f32 = 3.0;
pub const ROADSTER_HOVER_ACCEL: f32 = 6.0;
/// While hovering, the lift nozzles lean the car this far (radians, roughly) with the stick, level
/// it this hard and this fast (per second), and turn it at this yaw rate, rad/s.
pub const ROADSTER_HOVER_TILT: f32 = 0.2;
pub const ROADSTER_HOVER_LEVEL: f32 = 4.0;
pub const ROADSTER_HOVER_RESPONSE: f32 = 6.0;
pub const ROADSTER_HOVER_YAW: f32 = 1.2;
/// The lift nozzles fade out over 20 m below this height.
pub const ROADSTER_CEILING: f32 = 40.0;
/// Refill rate on the ground with no nozzle firing, share of the tank per second.
pub const ROADSTER_AIR_REFILL: f32 = 0.2;
/// The driver on the left and a passenger beside them, under the roof.
pub const ROADSTER_SEAT_HEADS: [[f32; 3]; 2] = [[-0.38, 0.48, 0.32], [0.38, 0.48, 0.32]];

/// Its cabin over the hull box, measured off the model's glass: the windscreen's foot to the rear
/// glass's, under the roof. It is glass (`GLAZED`): a round goes through it to whoever sits behind.
const CABIN: Solid = Solid::cabin(ROADSTER_HALF_EXTENTS[1], 0.7, [-0.5, 1.75], [0.0, 0.78], [0.86, 0.66]);

/// The driver's gull wing, measured off the model (`build_car.py` prints it): the front of its foot,
/// how long and tall it is, and the roof hinge it lifts on. The passenger's is its mirror.
pub const ROADSTER_DOOR: DoorDef = DoorDef::gull([-0.9, -0.12, -0.5], 1.28, 0.8, [-0.2, 0.68]);

/// The motor up front and the air and fuel tanks behind the seats; the crew sit behind glass.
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
        // The sports car's body with a bigger motor; its thrusters are forces of their own (see `thrust`).
        density: 200.0,
        wheel_radius: ROADSTER_WHEEL_RADIUS,
        track_half: ROADSTER_TRACK_HALF,
        axles: &[-ROADSTER_AXLE_Z, ROADSTER_AXLE_Z],
        hard_point_y: ROADSTER_HARD_POINT_Y,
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
        tank: Some(ROADSTER_AIR),
        fuel: Some(480.0),
        buttons: Buttons::Stunt,
        boost: Spec::NO_BOOST,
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
        runners: None,
    },
    armor: ARMOR,
    drone: None,
    mount_seat: None,
    board: None,
    exit: None,
    fittings: &[],
    doors: &[ROADSTER_DOOR, ROADSTER_DOOR.mirrored()],
};
