//! The Sentinel: everything the game knows about it.

use super::*;

/// The Sentinel (`KIND_SCANNER`): a long, low, gloss-black eighties coupé with two seats behind glass
/// and a red scanner that sweeps from side to side across its nose while its lamps are on. Under the
/// black it carries cold-gas lift nozzles, fed from a tank of compressed air: run (Shift) hops it
/// straight up off the ground, and holding it on keeps it in the air. Thrust drains the tank, which
/// refills while it sits on its wheels. Jump (Space) is its handbrake, as on any car.
pub const SCANNER_SEATS: usize = 2;
pub const SCANNER_HALF_EXTENTS: [f32; 3] = [0.9, 0.3, 2.35];
pub const SCANNER_WHEEL_RADIUS: f32 = 0.33;
pub const SCANNER_TRACK_HALF: f32 = 0.76;
pub const SCANNER_AXLE_Z: f32 = 1.45;
pub const SCANNER_HARD_POINT_Y: f32 = 0.05;
pub const SCANNER_SUSPENSION_REST: f32 = 0.25;
/// Measured by `ride_heights_differ_between_cars` in vehicle.rs.
pub const SCANNER_RIDE_HEIGHT: f32 = 0.437;
pub const SCANNER_MAX_STEER: f32 = 0.42;
pub const SCANNER_MAX_SPEED: f32 = 62.0;
/// The air tank, as a share of full.
pub const SCANNER_AIR: f32 = 1.0;
/// Upward speed a hop adds, m/s: enough to clear a row of cars.
pub const SCANNER_HOP_SPEED: f32 = 9.0;
/// Air a hop uses, share of the tank.
pub const SCANNER_HOP_COST: f32 = 0.15;
/// While hovering, the lift nozzles hold this upward speed, m/s, and use this share of the tank per second.
pub const SCANNER_HOVER_CLIMB: f32 = 1.0;
pub const SCANNER_HOVER_DRAIN: f32 = 0.25;
/// How hard the lift nozzles chase that speed, per second, and the most they add to gravity's worth, m/s².
pub const SCANNER_HOVER_GAIN: f32 = 3.0;
pub const SCANNER_HOVER_ACCEL: f32 = 6.0;
/// While hovering, the lift nozzles lean the car this far (radians, roughly) with the stick, level
/// it this hard and this fast (per second), and turn it at this yaw rate, rad/s.
pub const SCANNER_HOVER_TILT: f32 = 0.2;
pub const SCANNER_HOVER_LEVEL: f32 = 4.0;
pub const SCANNER_HOVER_RESPONSE: f32 = 6.0;
pub const SCANNER_HOVER_YAW: f32 = 1.2;
/// The lift nozzles fade out over 20 m below this height.
pub const SCANNER_CEILING: f32 = 40.0;
/// Refill rate on the ground with no nozzle firing, share of the tank per second.
pub const SCANNER_AIR_REFILL: f32 = 0.2;
/// How many lamps the scanner across the nose has (`scanner_0` on the driver's side to `scanner_7`).
pub const SCANNER_LAMPS: usize = 8;
/// How long the scanner's light takes to cross the nose one way, milliseconds.
pub const SCANNER_SWEEP_MS: f32 = 900.0;
/// The driver on the left and a passenger beside them, low under the roof.
pub const SCANNER_SEAT_HEADS: [[f32; 3]; 2] = [[-0.37, 0.6, 0.2], [0.37, 0.6, 0.2]];

/// Its cabin over the hull box, measured off the model's glass: the windscreen's foot to the back
/// glass's, under the roof. It is glass (`GLAZED`): a round goes through it to whoever sits behind.
const CABIN: Solid = Solid::cabin(SCANNER_HALF_EXTENTS[1], 0.74, [-0.55, 1.65], [0.3, 0.65], [0.84, 0.64]);

/// The driver's door, measured off the model (`build_car.py` prints it): its hinge, length and height.
/// The passenger's is its mirror.
pub const SCANNER_DOOR: DoorDef = DoorDef::front([-0.9, -0.277, -0.47], 1.3, 0.97);

/// The engine up front and the air and fuel tanks behind the seats; the crew sit behind glass.
const ARMOR: Armor = Armor {
    plates: GLAZED.plates,
    modules: &[
        Module::new(Part::Engine, [0.0, 0.0, -1.65], [0.45, 0.22, 0.45], 110),
        Module::new(Part::Fuel, [0.0, -0.05, 1.85], [0.4, 0.12, 0.25], 90),
    ],
    canvas: false,
};

pub(super) const SCANNER: VehicleDef = VehicleDef {
    kind: KIND_SCANNER,
    name: "Sentinel",
    hp: 100,
    seats: SCANNER_SEATS,
    mounts: &[],
    car_wheels: true,
    crew: Exposure::Glazed,
    seat_heads: &SCANNER_SEAT_HEADS,
    crew_guns: true,
    body: CAR,
    spec: Spec {
        half_extents: SCANNER_HALF_EXTENTS,
        // About 1.2 tonnes of long, low body; its thrusters are forces of their own (see `thrust`).
        density: 190.0,
        wheel_radius: SCANNER_WHEEL_RADIUS,
        track_half: SCANNER_TRACK_HALF,
        axles: &[-SCANNER_AXLE_Z, SCANNER_AXLE_Z],
        hard_point_y: SCANNER_HARD_POINT_Y,
        tail_up: 0.0,
        suspension_rest: SCANNER_SUSPENSION_REST,
        max_suspension_force: 60_000.0,
        engine_force: 18_000.0,
        drive: Drive::All,
        max_speed: SCANNER_MAX_SPEED,
        steer_lock: SCANNER_MAX_STEER,
        steer_axles: Spec::FRONT_STEER,
        turn_rate: 0.0,
        lift: Lift::Wheels,
        linear_damping: 0.05,
        // Low enough that it stays on its wheels at full lock flat out (measured in vehicle/tests.rs).
        com_drop: 0.2,
        tank: Some(SCANNER_AIR),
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
        rear: Spec::ONE_BODY,
        runners: None,
    },
    armor: ARMOR,
    drone: None,
    mount_seat: None,
    board: None,
    exit: None,
    doors: &[SCANNER_DOOR, SCANNER_DOOR.mirrored()],
    folds: NO_FOLD,
};
