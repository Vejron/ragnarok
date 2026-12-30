//! Ground vehicles: dynamic rigid bodies with ray-cast wheels (Rapier's `DynamicRayCastVehicleController`).
//!
//! The chassis is a box; each wheel is a suspension ray that pushes the chassis up and applies
//! engine, brake and side-grip impulses at its contact point. Body-local axes are +X right,
//! +Y up and -Z forward, so a yaw of 0 faces -Z exactly like a soldier.
//!
//! A car steers its front wheels. A tank has six unsteered wheels and turns on the spot: the
//! physics sets its yaw rate directly, which is how skid steering looks from the outside.
//! A helicopter has no wheels at all: its rotor is a push along the hull's up axis, and the hull is
//! levelled and turned by setting its angular velocity, so it is flown by leaning (see [`fly`]).
//! A plane rolls on wheels like a car, with no engine on them: its propeller pushes the body along the
//! nose, and its wings hold it up once it is fast enough (see [`wing`]).
//! A walker stands on two spring legs and is kept upright by a torque (see [`walk`]); a hen is a walker
//! with wings, which leap, flap and glide (see [`flap`]).
//! "Car" in the names below means any of these vehicles; [`Spec`] says which one.

use shared::vec3;
use super::stream::Obstacle;
use super::{Obj, Physics, RAY_FLOOR, TERRAIN_TOP};
use rapier3d::control::{DynamicRayCastVehicleController, Wheel, WheelTuning};
use rapier3d::parry::bounding_volume::BoundingVolume;
use rapier3d::pipeline::QueryPipelineMut;
use rapier3d::prelude::*;
use shared::consts::*;
use shared::vehicles::Springs;
use shared::armor::{Part, State, unpack};
use shared::protocol::{DAMAGE_PARTS, DAMAGE_SLOTS, DAMAGE_WHEELS, DAMAGE_WHEELS_OFF, THRUST_AIR, THRUST_BOOST, THRUST_BRAKE, THRUST_GLIDE, THRUST_LIFT, THRUST_LOW_ROTOR, WHEEL_GONE, is_drone, vehicle_hp};


mod boat;
mod canopy;
mod dive;
mod flight;
mod floats;
mod limbs;
mod rear;
mod spec;
mod water;

use flight::{assist, boost, feet, flap, fly, fly_drone, fly_fighter, glide, hover_hold, Hold, jet, pull, on_runners, roll_plane, thrust, walk, wing};
use boat::boat;
pub use canopy::drop_drift;
use dive::dive;
use floats::float;
use water::{wade, water_under};
pub use spec::half_extents;
pub use limbs::{Contact, GiantPart, Hand, LIMB_GROUP, Limb, LimbsPose};
pub use rear::Bend;
pub(crate) use rear::rear_pose;
pub(super) use spec::{Airframe, Arms, Buttons, Drive, Floats, Gait, Lift, Role, Rotorcraft, Runners, Shape, Solid, Spec, spec};

/// The least room a vehicle the wash takes leaves either side of it in the bay, metres.
const WASH_ROOM: f32 = 0.3;
/// How far over or under the floor of a wash bay a car's middle may be and still be in its lane, metres.
const WASH_ABOVE: f32 = 3.0;

/// How quickly a vehicle's turning dies away on its own, per second.
const ANGULAR_DAMPING: f32 = 0.8;
/// How quickly a tank's yaw rate follows the stick, rad/s².
const TURN_ACCEL: f32 = 3.0;
/// Speed change a blast gives a vehicle at its centre, m/s.
const BLAST_VELOCITY: f32 = 5.0;
/// Impulse each wheel may use for braking per tick, per kilogram of chassis.
const BRAKE_PER_KG: f32 = 0.045;
/// Light brake that stands in for rolling resistance when the driver is off the pedals.
const COAST_BRAKE_PER_KG: f32 = 0.0015;
/// A broken track drags on its side's wheels as this share of a full brake.
const BROKEN_TRACK_DRAG: f32 = 0.5;
/// How fast the front wheels turn towards the steering input, radians per second.
const STEER_RATE: f32 = 7.0;
/// Wheels straighten this much faster than they turn in.
const STEER_RETURN: f32 = 1.5;
/// The engine pulls with full force up to this fraction of the top speed, then fades to nothing at it.
const FULL_POWER: f32 = 0.65;
/// Side grip of a car's rear wheels while the handbrake is held, against 1 normally. Grip is the share
/// of the wheel's sideways slip cancelled each tick, so even 0.3 holds firm; this lets the tail slide out.
const DRIFT_GRIP: f32 = 0.05;
/// A kind that slides (`Spec::slide`) lets its tail go past this share of full steering, and from
/// the first of these speeds (m/s) to all of it at the second: at a crawl it still turns on the spot.
/// From the third it bites again, fully by the fourth, so that a hard turn at full tilt loads it up
/// and, if it rolls (`Spec::roll`), throws it over.
const SLIDE_STEER: f32 = 0.5;
const SLIDE_SPEEDS: [f32; 4] = [5.0, 15.0, 22.0, 28.0];
/// Past the first slip angle (radians) a sliding kind's tail stays loose, wholly so at the second.
const SLIDE_SLIP: [f32; 2] = [0.05, 0.3];
/// Once the driver straightens up, a sliding kind's spin dies away at this rate, per second: the
/// slide is caught instead of carrying on round into a spin.
const SLIDE_CATCH: f32 = 4.0;
/// The share of the true roll leverage Rapier's wheels keep (`WheelTuning`'s private `roll_influence`).
const RAPIER_ROLL_INFLUENCE: f32 = 0.1;
/// Downforce on a car with a wheel down, per kilogram, per (m/s)²: a third of its weight again at 40 m/s.
const DOWNFORCE_PER_KG: f32 = 0.0001;
/// How quickly the throttle pitches and the steering rolls a car with no wheel down, rad/s².
const AIR_PITCH: f32 = 3.0;
const AIR_ROLL: f32 = 3.0;
/// How far a driven tyre's push can go, as a share of the weight on it, before it spins: a
/// rear-driven car floored on the boost spins its rear tyres away from a standstill, and on the
/// throttle alone barely does.
const TRACTION: f32 = 1.3;
/// Driven tyres spin in the low gears: wholly up to the first of these speeds (m/s), not at all from the
/// second, so a car floored round a fast corner keeps its tail.
const SPIN_SPEEDS: [f32; 2] = [8.0, 16.0];
/// How far past that grip (as a share of it) a tyre is asked to push before it spins wholly.
const SPIN_SPAN: f32 = 0.3;
/// How much of its push a wholly spinning tyre loses: a burnout turns the car round where it stands
/// instead of launching it.
const SPIN_LOSS: f32 = 0.3;
/// Side grip of wholly spinning rear tyres, against 1 normally and the handbrake's `DRIFT_GRIP`: next to
/// nothing, so the tail swings round the front wheels.
const SPIN_GRIP: f32 = 0.01;
/// How much of their side grip and their push wholly spinning tyres lose with the wheels straight, as
/// a share of what they lose at full lock: a little, so the tail squirms but the car keeps its line and
/// still gets away.
const SPIN_STRAIGHT: f32 = 0.2;
/// How quickly spinning tyres bite again once they are asked for less, per second: the tail comes
/// back over half a second rather than snapping straight and throwing the car over.
const SPIN_FADE: f32 = 2.0;
/// A car floored past this share of its throttle that stays under `BLOCKED_SPEED` (m/s) and gathers
/// less than `BLOCKED_ACCEL` of the pace its engine would give it is pushing on something (a wall,
/// another car, a slope too steep): its driven tyres spin where it stands.
const BLOCKED_THROTTLE: f32 = 0.5;
const BLOCKED_SPEED: f32 = 1.0;
const BLOCKED_ACCEL: f32 = 0.25;
/// Seconds a blocked car's tyres take to spin up wholly: a launch that gets away in that time barely chirps.
const BLOCKED_TIME: f32 = 0.4;
/// Brakes stood on above this speed (m/s) lock the wheels: none of the cars has ABS. Once locked they
/// stay so until the car stops or the brake is let off.
const LOCK_SPEED: f32 = 4.0;
/// Under this speed (m/s) a car braked to a stop no longer slides on locked wheels.
const LOCK_STOPPED: f32 = 0.3;
/// Seconds the brakes take to lock the wheels: a dab on the pedal slows the car without locking them.
const LOCK_TIME: f32 = 0.15;
/// Side grip of locked front wheels, against 1 rolling: they slide whichever way they point, so a
/// car on locked brakes ploughs straight on until the brake is eased.
const LOCKED_GRIP: f32 = 0.03;
/// The grip a locked tyre keeps along its line, as a share of a rolling one's: a skid stops the car a
/// little later than braking just short of it would.
const LOCKED_FRICTION: f32 = 0.8;
/// Side grip of the rear wheels and the tyres' friction, as `WheelTuning` sets them.
const SIDE_GRIP: f32 = 1.0;
const FRICTION_SLIP: f32 = 12.0;
/// The share of its sideways slip that each of Rapier's wheels pushes back in a tick (its `contact_damping`).
const RAPIER_SIDE_SHARE: f32 = 0.2;
/// How high a track's end wheels ride over flat ground, metres: ground rising more than this under the
/// nose or the tail lifts it.
const TRACK_END_CLEAR: f32 = 0.25;
/// Friction of a heavy vehicle's belly or a rubber boat's floor, against 0.4 for anything else's.
const HEAVY_HULL_FRICTION: f32 = 0.1;
/// Gravity, m/s², for the sag of a vehicle's springs under its own weight.
const GRAVITY_SAG: f32 = 9.81;
/// How far a wrecked wheel points off straight, radians: a left wheel turns left, a right one right.
const TOE_MAX: f32 = 0.12;
/// Share of its side grip and friction a wrecked wheel loses.
const WHEEL_GRIP_LOSS: f32 = 0.85;
const WHEEL_SLIP_LOSS: f32 = 0.6;
/// A wheel that has come off: a stub that never reaches the ground.
const LOST_WHEEL_RADIUS: f32 = 0.05;
/// How hard a hitch resists the towed gun swinging about it, as a motor holding their yaw rates
/// together. Without it a gun heavier than what tows it (a Pak behind the snowmobile) sways ever
/// wider at speed until it jackknifes.
const HITCH_YAW_DAMPING: f32 = 200.0;
/// How wide a bow's stem is, as a share of the hull's width.
const STEM: f32 = 0.08;
/// How many times harder a round that strikes a helicopter turns it than the same push on a car would
/// (`Physics::strike_car`): a 40 mm round in the tail swings its nose about 15° and rolls it about 8°.
const HELI_HIT_ROCK: f32 = 3.0;
/// How far above resting on its box a helicopter must be, metres, to hold a hover when its pilot lets go
/// rather than idle where it stands.
const HOVER_AIRBORNE: f32 = 0.5;

/// What the driver asks of the car this tick.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarControls {
    /// -1 (reverse) ..= 1 (forward). A plane's throttle: full ahead, cruising at 0, the blip switch behind.
    pub throttle: f32,
    /// -1 (left) ..= 1 (right). A helicopter turns instead, and a plane rolls.
    pub steer: f32,
    pub handbrake: bool,
    /// -1 (sink) ..= 1 (climb): a plane's throttle, a boat's or submarine's, and a Titan's, which crouches
    /// on sink. A helicopter's is its collective lever, 0 (down) ..= 1 (full up).
    pub lift: f32,
    /// A pilot is aboard and the engine runs. A helicopter's rotor turns on without it, slowing.
    pub powered: bool,
    /// Where a plane's pilot points the mouse, `[yaw, pitch]` in radians (yaw 0 faces -Z, + turns left):
    /// the plane turns towards it, banking into the turn. `None` flies on in a straight line.
    pub aim: Option<[f32; 2]>,
    /// A plane's pilot holds the bomb sight (right mouse): the plane flies itself level, and the steer
    /// works the rudder alone, a gentle turn without a bank. The aim is `None` meanwhile.
    pub bombsight: bool,
    /// Run is held: a Sentinel's rear nozzles open, anything with a `Spec::boost` boosts its engine, and
    /// a walker with a `Gait::run` runs.
    pub boost: bool,
    /// A Sentinel hops off the ground, then holds itself up in the air. Only a Sentinel has it.
    pub hop: bool,
    /// Nobody is at a helicopter's controls but someone is still aboard (its pilot has moved to another
    /// seat): it flies itself (`hover_hold`), easing off its speed into a hover at the height it was at
    /// when this came on, or idling on the ground if it was there. The stick, lever and aim are unused.
    pub hover: bool,
}

/// How worn a vehicle is, which both ends' physics apply: the engine's power, the share of its top
/// speed and turn rate it has left, how much each side (left, right) is driven, and the state of a
/// car's four wheels (front left, front right, rear left, rear right; 0 sound, 255 come off).
/// `springs` is how much of each spring a tracked kind has left under its left side and its right, for the road
/// wheels shot off there: by axle, a rear car's after the front one's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarCondition {
    pub power: f32,
    pub speed: f32,
    pub turn: f32,
    pub sides: [f32; 2],
    pub wheels: [u8; 4],
    pub springs: [[f32; TRACK_AXLES]; 2],
    /// It has no health left: a ship's hull fills, and it sinks.
    pub wrecked: bool,
    /// The share of its lift a plane's wings on either side (left, right) give: 1 sound, none gone.
    pub lift: [f32; 2],
    /// The share of its push a helicopter's tail rotor has left.
    pub tail: f32,
    /// Whether the part on either side (left, right) that takes solids with it has come off (a plane's
    /// wing, a walker's leg), and the role of those solids (`Armor::sheds`).
    pub shed: [bool; 2],
    pub sheds: Option<Role>,
}

/// The most axles a tracked vehicle's hull rides on, over both cars of one built of two.
const TRACK_AXLES: usize = 4;

/// A hurt engine's share of its power and of the top speed.
const ENGINE_HURT: f32 = 0.6;
/// A hurt gearbox's share of the top speed.
const GEARBOX_HURT: f32 = 0.7;
/// A hurt track's share of the top speed; with one broken, the share of speed and of the turn left.
const TRACK_HURT: f32 = 0.8;
const TRACK_BROKEN_SPEED: f32 = 0.3;
const TRACK_BROKEN_TURN: f32 = 0.35;
/// A hurt wing's share of its lift.
const WING_HURT: f32 = 0.7;
/// A hurt tail rotor's share of its push.
const TAIL_HURT: f32 = 0.6;

impl CarCondition {
    pub const NEW: CarCondition = CarCondition { power: 1.0, speed: 1.0, turn: 1.0, sides: [1.0; 2], wheels: [0; 4], springs: [[1.0; TRACK_AXLES]; 2], wrecked: false, lift: [1.0; 2], tail: 1.0, shed: [false; 2], sheds: None };

    /// From a vehicle's health and damage as the snapshot carries them. The engine keeps full power
    /// down to half health and loses up to half of it below. A vehicle's parts (its damage slots
    /// `DAMAGE_PARTS`) are hurt or gone on top of that: see `shared::armor::Part`.
    pub fn of(kind: u8, hp: u8, damage: [u8; DAMAGE_SLOTS]) -> CarCondition {
        let health = f32::from(hp) / f32::from(vehicle_hp(kind));
        let def = shared::vehicles::vehicle_def(kind);
        let mut condition = CarCondition { power: (0.5 + health).min(1.0), wrecked: hp == 0, ..CarCondition::NEW };
        // Only a car has wheels to hurt: a tank's first wheel slot says whether its turret is on.
        if def.car_wheels {
            condition.wheels.copy_from_slice(&damage[DAMAGE_WHEELS..DAMAGE_WHEELS + 4]);
        }
        if def.armor.modules.is_empty() {
            return condition;
        }
        let states = unpack([damage[DAMAGE_PARTS], damage[DAMAGE_PARTS + 1]]);
        condition.sheds = def.armor.sheds();
        // The modules say what each slot holds: a plane's wings share the tracks' slots, for one.
        for module in def.armor.modules {
            let Some(slot) = module.part.slot() else { continue };
            let state = states[slot];
            if state == State::Sound {
                continue;
            }
            let hurt = state == State::Hurt;
            match module.part {
                Part::Engine if hurt => {
                    condition.power *= ENGINE_HURT;
                    condition.speed *= ENGINE_HURT;
                }
                Part::Transmission if hurt => condition.speed *= GEARBOX_HURT,
                Part::Engine | Part::Transmission => condition.power = 0.0,
                Part::TrackLeft | Part::TrackRight if hurt => condition.speed *= TRACK_HURT,
                Part::TrackLeft | Part::TrackRight => {
                    let side = usize::from(module.part == Part::TrackRight);
                    condition.sides[side] = 0.0;
                    condition.springs[side] = springs_left(&def.spec, module.wheels, damage[DAMAGE_WHEELS_OFF + side]);
                    condition.speed *= TRACK_BROKEN_SPEED;
                    condition.turn *= TRACK_BROKEN_TURN;
                }
                Part::WingLeft | Part::WingRight => condition.lift[usize::from(module.part == Part::WingRight)] = if hurt { WING_HURT } else { 0.0 },
                Part::TailRotor => condition.tail = if hurt { TAIL_HURT } else { 0.0 },
                _ => {}
            }
            if let Some(side) = module.part.side().filter(|_| !hurt) {
                condition.shed[side] = true;
            }
        }
        // Nothing turns the tracks, or neither of them goes round: it does not move under its own power.
        if condition.power == 0.0 || condition.sides == [0.0; 2] {
            condition.power = 0.0;
            condition.turn = 0.0;
        }
        condition
    }
}

impl CarControls {
    /// Nobody asks for anything.
    pub const IDLE: CarControls = CarControls { throttle: 0.0, steer: 0.0, handbrake: false, lift: 0.0, powered: false, aim: None, bombsight: false, boost: false, hop: false, hover: false };

    /// What the driver's `input` asks of a vehicle of `kind`. The server drives with it, and the
    /// client predicts its own vehicle with the same.
    pub fn driven(kind: u8, input: &shared::protocol::InputFrame) -> CarControls {
        let held = |button: u32| input.buttons() & button != 0;
        let spec = spec(kind);
        let stick = CarControls {
            steer: shared::quant::from_axis(input.strafe),
            throttle: shared::quant::from_axis(input.forward),
            powered: true,
            // A plane and a drone fly towards where their pilot looks, and a helicopter turns to it.
            aim: spec.aims.then(|| [shared::quant::from_mrad(input.yaw), shared::quant::from_mrad(input.pitch())]),
            ..CarControls::IDLE
        };
        match spec.buttons {
            Buttons::Drive => {
                // An aeroplane's pilot holding aim looks down the bomb sight, and the mouse no longer flies it.
                let bombsight = spec.airframe.is_some() && held(BUTTON_ALT);
                let aim = if bombsight { None } else { stick.aim };
                CarControls { handbrake: held(BUTTON_JUMP), lift: f32::from(held(BUTTON_JUMP)) - f32::from(held(BUTTON_RUN)), bombsight, aim, ..stick }
            }
            Buttons::Collective => CarControls { lift: input.collective(), ..stick },
            Buttons::Stunt => CarControls { handbrake: held(BUTTON_JUMP), hop: held(BUTTON_RUN), ..stick },
            Buttons::Leap => CarControls { hop: held(BUTTON_JUMP), ..stick },
            Buttons::Boost => CarControls { handbrake: held(BUTTON_JUMP), boost: held(BUTTON_RUN), ..pedal(stick, held(BUTTON_RUN)) },
            Buttons::Stride => CarControls { lift: -f32::from(held(BUTTON_CROUCH)), hop: held(BUTTON_JUMP), boost: held(BUTTON_RUN), ..stick },
        }
    }
}

/// The `stick` with the throttle floored while the boost is held: Run alone drives a vehicle ahead on
/// its boost, as if forward were held too. Pulling back still brakes or reverses as it would.
fn pedal(stick: CarControls, boost: bool) -> CarControls {
    if boost && stick.throttle >= 0.0 { CarControls { throttle: 1.0, ..stick } } else { stick }
}

/// A car's pose as the game loop and the wire need it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarPose {
    pub position: [f32; 3],
    /// Unit quaternion `[x, y, z, w]`.
    pub rotation: [f32; 4],
    /// Speed along the forward axis, m/s; negative when reversing.
    pub forward_speed: f32,
    /// Front wheel angle as a fraction of the kind's `steer_lock`, + is right; for a vehicle built of two,
    /// how far it is bent as a fraction of what its rams bend it at this speed (`Rear::bend_at`).
    pub steer: f32,
    /// Y component of the chassis' up axis: 1 upright, 0 on its side, -1 upside down.
    pub up_y: f32,
    /// Linear velocity, m/s.
    pub velocity: [f32; 3],
    /// How a vehicle built of two (`Spec::rear`) is bent at its joint: all the rest here is its front car's.
    /// `None` for one that is all one body.
    pub bend: Option<Bend>,
}

/// Where a shot met a vehicle, for armor: see [`Physics::armor_strike`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strike {
    pub distance: f32,
    /// Which of the kind's `spec.solids` it hit (a turret, a casemate, a shield, a car's cabin); `None`
    /// for the hull.
    pub solid: Option<u8>,
    /// Outward surface normal, in the vehicle's frame (+X right, +Y up, -Z forward), or its rear car's own.
    pub normal: [f32; 3],
    /// The point, in the vehicle's frame, straight (`Rear`).
    pub point: [f32; 3],
}

/// What a driver needs to resume predicting a car, beyond its pose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarMotion {
    /// Linear velocity, m/s.
    pub linvel: [f32; 3],
    /// Angular velocity about the world axes, rad/s.
    pub angvel: [f32; 3],
    /// Front wheel angle, radians, + is right.
    pub steer: f32,
    /// Yaw rate a tank has ramped to, rad/s, + is clockwise; for a vehicle built of two, how fast it bends.
    pub spin: f32,
}

/// Something a vehicle's solids pushed against during the last step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarImpact {
    pub car: u32,
    /// The vehicle on the other side, if it was one.
    pub other_car: Option<u32>,
    /// The building or tree on the other side, if it was one.
    pub object: Option<Obj>,
    /// Whether the other side was a chunk of placed cubes (`set_construct`).
    pub construct: bool,
    /// Where they touched, in the vehicle's own frame (+X right, +Y up, -Z forward), straight (`Rear`).
    pub local: [f32; 3],
    /// Where they touched, in the world.
    pub point: [f32; 3],
    /// Speed the contact took out of the vehicle this step, m/s: its impulse over the vehicle's mass.
    pub dv: f32,
    /// The part of `dv` along the vehicle's nose: how much the contact stopped it, not lifted or turned it.
    pub stopped: f32,
    /// The part of `dv` that pushed the vehicle up along its own up axis, m/s: a blow from below, on
    /// its underside. 0 for a contact that pushed it down, as the ground does on a rolled car's roof.
    pub lift: f32,
    /// Whether the other side was the ground.
    pub ground: bool,
}

/// A car touching a character.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarHit {
    pub car: u32,
    pub position: [f32; 3],
    /// Linear velocity of the chassis, m/s.
    pub velocity: [f32; 3],
}

pub(super) struct Car {
    spec: &'static Spec,
    /// `Body::heavy`: it goes through trees.
    heavy: bool,
    body: RigidBodyHandle,
    collider: ColliderHandle,
    /// A tank's turret, a plane's wings or a walker's legs: more solids on the same body. They have no mass of their own.
    extra: Vec<ColliderHandle>,
    controller: DynamicRayCastVehicleController,
    /// Current front wheel angle, radians, + is right.
    steer: f32,
    /// Yaw rate asked for by a vehicle that turns on the spot, rad/s, + is clockwise (right). Zero leaves it alone.
    turn: f32,
    /// The yaw rate it is actually turning at, rad/s, + is clockwise. It ramps towards `turn`. For a vehicle
    /// built of two, how fast its joint is bending to the right.
    spin: f32,
    /// What a helicopter or a plane was last asked to do, applied in the next [`Physics::step_cars`].
    flight: CarControls,
    /// What a helicopter flying itself (`CarControls::hover`) holds to; `None` while it is flown.
    hold: Option<Hold>,
    /// Throttle and steering of a car, which tilt it while it is in the air.
    air: (f32, f32),
    condition: CarCondition,
    /// A mortar's tow: the car it is hitched to, and the joint that holds it there.
    towed_by: Option<(u32, ImpulseJointHandle)>,
    /// A Sentinel's air tank, 0..=`SCANNER_AIR`, a hen's or a tupp's stamina, 0..=`HEN_STAMINA`, or a
    /// helicopter's rotor speed, 0..=1 of governed; `None` for anything else.
    tank: Option<f32>,
    /// The `THRUST_*` nozzles that fired in the last step.
    firing: u8,
    /// How hard a rear-driven car's rear tyres are spinning, 0..1: past their grip under full power, and
    /// for a moment after while they bite again. Its tail swings out while they do.
    wheelspin: f32,
    /// How its tyres turn against the ground, -1..=1, for what is seen and heard of them: 0 rolling,
    /// up to 1 its driven tyres spinning wholly (pushing past their grip, or against something it
    /// cannot move), down to -1 its wheels locked under the brake (the rear ones alone on the handbrake).
    slip: f32,
    /// How far a car pushing on something has spun its tyres up, 0..1 (`BLOCKED_TIME`).
    blocked: f32,
    /// Its speed along its nose when it was last driven, m/s: how fast it gathers pace.
    last_speed: f32,
    /// On rails (`set_car_rails`): put where it is told every step, with no wheels or engine of its own.
    rails: bool,
    /// Whose hold it is in and where, and the canopies it comes down under (`canopy`).
    carried: Option<canopy::Carried>,
    canopy: Option<canopy::Canopy>,
    /// A giant's fists and feet: kinematic bodies of their own (`limbs`).
    limbs: Option<limbs::Limbs>,
    /// The rear car of a vehicle built of two (`rear`).
    rear: Option<rear::RearCar>,
    /// What only rounds meet (its kind's `Role::Hit` solids). Not in the physics: see
    /// [`Physics::armor_strike`]. Empty for a kind shot at its hull and solids.
    hits: Vec<HitSolid>,
    /// What only rounds meet as well as its hull and its other solids (its kind's `Role::Shot` solids:
    /// a car's cabin), placed in the hull frame. Not in the physics: see [`Physics::cast_round`].
    shots: Vec<ShotSolid>,
}

/// One of a vehicle's `Role::Hit` solids, as the sim keeps it.
struct HitSolid {
    shape: SharedShape,
    /// Where its middle is, in the hull frame.
    at: Vector,
    /// Its index in the kind's `spec.solids`.
    index: u8,
    /// The side (0 left, 1 right) of the part it comes off with (`Part::side`), when its middle is in the
    /// box of a part that can be shot off: an Ion's wing. Once that part is gone (`CarCondition::shed`)
    /// rounds pass where it was.
    side: Option<usize>,
}

/// The side of the part that comes off (`Part::side`) of kind `kind` whose box holds `at` (the hull
/// frame), if any.
fn shed_with(kind: u8, at: [f32; 3]) -> Option<usize> {
    shared::vehicles::vehicle_def(kind).armor.modules.iter().filter(|module| module.part.frail() && module.at.holds(at, 0.0)).find_map(|module| module.part.side())
}

/// One of a vehicle's `Role::Shot` solids, as the sim keeps it.
struct ShotSolid {
    shape: SharedShape,
    /// Where it is, in the hull frame.
    at: Pose,
    /// Its index in the kind's `spec.solids`.
    index: u8,
    /// How far from the hull's middle any of it reaches, metres: a ray that passes further off misses it.
    reach: f32,
}

/// The turn a push of `impulse` at `point` (world) gives a legged hull `body` of half extents `half`.
/// The point is taken into the hull's box first: a blow on a leg reaches the hull at the hip, and does
/// not swing it about from far below. Standing on its feet (`planted`), it is not twisted round its own
/// up by a blow: its feet hold its heading.
fn rocking(body: &RigidBody, half: Vector, planted: bool, point: [f32; 3], impulse: Vector) -> Vector {
    let pose = body.position();
    let local = pose.inverse() * Vector::from(point);
    let at = *pose * local.clamp(-half, half);
    let turn = (at - body.center_of_mass()).cross(impulse);
    if !planted {
        return turn;
    }
    let up = *body.rotation() * Vector::Y;
    turn - up * turn.dot(up)
}

impl Car {
    /// Whether `collider` is one of this vehicle's solids.
    fn owns(&self, collider: ColliderHandle) -> bool {
        self.collider == collider || self.extra.contains(&collider) || self.rear.as_ref().is_some_and(|rear| rear.collider == collider) || self.limbs.as_ref().is_some_and(|limbs| limbs.owns(collider))
    }

    /// The bodies it drives on: its hull and, for one built of two, its rear car.
    fn bodies(&self) -> impl Iterator<Item = RigidBodyHandle> + use<> {
        std::iter::once(self.body).chain(self.rear.as_ref().map(|rear| rear.body))
    }

    /// Whether rounds are shot at its hit shapes and limbs rather than at its hull and solids.
    fn shot_at_hits(&self) -> bool {
        !self.hits.is_empty()
    }
}

/// The box the rays of `controller`'s wheels stay in, its chassis at `chassis`.
fn wheels_reach(controller: &DynamicRayCastVehicleController, chassis: &Pose) -> Aabb {
    let ends = controller.wheels().iter().flat_map(|wheel| {
        let from = chassis * wheel.chassis_connection_point_cs;
        [from, from + chassis.rotation * wheel.direction_cs * (wheel.suspension_rest_length + wheel.radius)]
    });
    let (low, high) = ends.fold((Vector::splat(f32::MAX), Vector::splat(f32::MIN)), |(low, high), end| (low.min(end), high.max(end)));
    Aabb::new(low, high).loosened(0.05)
}

/// How far from a hull's centre anything of a vehicle shot at its hit shapes reaches, metres: a ray that
/// passes further off is not tested against them. The Titan's feet are about 35 m below its middle.
const HIT_REACH: f32 = 60.0;

fn pose_of(position: [f32; 3], yaw: f32) -> Pose {
    Pose::from_parts(Vector::from(position), Rotation::from_rotation_y(yaw))
}

/// How far below its feet a standing character probes for a car to ride. A walker
/// rests 2 cm above whatever it stands on, so this reaches into the roof.
const RIDE_PROBE: f32 = 0.06;

impl CarPose {
    /// Where `point`, fixed to the car at `self`, ends up once the car has moved to `to`.
    pub fn carry(&self, to: &CarPose, point: [f32; 3]) -> [f32; 3] {
        let [x, y, z, w] = self.rotation;
        let from = Rotation::from_xyzw(x, y, z, w);
        let [x, y, z, w] = to.rotation;
        let onto = Rotation::from_xyzw(x, y, z, w);
        if self.bend.is_some() {
            return to.world_point(self.local_point(point));
        }
        let local = from.inverse() * (Vector::from(point) - Vector::from(self.position));
        (onto * local + Vector::from(to.position)).into()
    }

    /// Where `local`, a point in the vehicle's own frame, is in the world: on a vehicle built of two it is
    /// given with the vehicle straight (`shared::vehicles::Rear`).
    pub fn world_point(&self, local: [f32; 3]) -> [f32; 3] {
        let [x, y, z, w] = self.rotation;
        (Rotation::from_xyzw(x, y, z, w) * Vector::from(self.bent(local)) + Vector::from(self.position)).into()
    }

    /// The world direction of `local`, a direction in the vehicle's own frame.
    pub fn world_dir(&self, local: [f32; 3]) -> [f32; 3] {
        let [x, y, z, w] = self.rotation;
        (Rotation::from_xyzw(x, y, z, w) * Vector::from(local)).into()
    }

    /// The direction in the vehicle's own frame of `world`, a world direction.
    pub fn local_dir(&self, world: [f32; 3]) -> [f32; 3] {
        let [x, y, z, w] = self.rotation;
        (Rotation::from_xyzw(x, y, z, w).inverse() * Vector::from(world)).into()
    }

    /// Heading of the forward axis in the soldier convention: 0 faces -Z, + turns left (towards -X).
    pub fn yaw(&self) -> f32 {
        let [x, y, z, w] = self.rotation;
        (2.0 * (x * z + w * y)).atan2(1.0 - 2.0 * (x * x + y * y))
    }
}

/// How many wheels a vehicle stands on: two to an axle. A tracked one has a track's end wheels
/// besides, which the engine's pull is not shared out over.
fn road_wheels(spec: &Spec) -> usize {
    2 * spec.axles.len()
}

/// How much of each spring under one side of a tracked vehicle is left with the road wheels in `off` shot off
/// (`DAMAGE_WHEELS_OFF`): each of its wheels, at `wheels` along the hull (`armor::Module::wheels`), is part of the
/// nearest axle's.
fn springs_left(spec: &Spec, wheels: &[f32], off: u8) -> [f32; TRACK_AXLES] {
    let behind = spec.rear.as_ref();
    let axles = || spec.axles.iter().copied().chain(behind.into_iter().flat_map(|rear| rear.spec.axles.iter().map(|z| z + rear.at[2])));
    let (mut hung, mut on) = ([0.0_f32; TRACK_AXLES], [0.0_f32; TRACK_AXLES]);
    for (wheel, z) in wheels.iter().enumerate() {
        let Some((axle, _)) = axles().enumerate().min_by(|a, b| (a.1 - z).abs().total_cmp(&(b.1 - z).abs())) else { continue };
        hung[axle] += 1.0;
        on[axle] += if off & (1 << wheel) == 0 { 1.0 } else { 0.0 };
    }
    std::array::from_fn(|axle| if hung[axle] > 0.0 { on[axle] / hung[axle] } else { 1.0 })
}

/// How many times over each wheel on the ground under either side (left, right) drags there when that side's track
/// is broken, so that the side drags as hard on the wheels it has left as on all of them.
fn dragging(controller: &DynamicRayCastVehicleController, spec: &Spec) -> [f32; 2] {
    let mut down = [0.0_f32; 2];
    for (index, wheel) in controller.wheels().iter().enumerate() {
        down[index % 2] += f32::from(u8::from(wheel.wheel_suspension_force > 0.0));
    }
    down.map(|down| if down > 0.0 { (spec.axles.len() as f32 / down).max(1.0) } else { 1.0 })
}

/// Leaves `wheel` with the share `left` of the spring its kind hangs it on.
fn weaken(wheel: &mut Wheel, springs: &Springs, left: f32) {
    wheel.suspension_stiffness = springs.stiffness * left;
    wheel.damping_compression = springs.compression * left;
    wheel.damping_relaxation = springs.damping * left;
}

/// The side grip a wheel `z` along the hull is hung with. Rapier's wheels each push back a fifth of their
/// sideways slip as if the whole mass were over them, so far out on a light, short hull a pair pushes back
/// several times what it slips and throws the tail from side to side. The wheels of an aeroplane that rolls get only the
/// grip that stops their slip in one tick.
fn side_grip(spec: &Spec, z: f32) -> f32 {
    if spec.airframe.is_none_or(|airframe| airframe.floats.is_some()) {
        return SIDE_GRIP;
    }
    let [hx, _, hz] = spec.half_extents;
    let swing = 1.0 + z * z / ((hx * hx + hz * hz) / 3.0);
    SIDE_GRIP.min(1.0 / (2.0 * RAPIER_SIDE_SHARE * swing))
}

/// Where a wheeled vehicle's hull centre settles over flat ground, metres: its wheels' reach below the
/// hard points, less the sag under its weight on firm springs. Close enough to hang a track's end wheels from.
fn ride_height(spec: &Spec) -> f32 {
    let sag = GRAVITY_SAG / (road_wheels(spec) as f32 * spec.springs.stiffness);
    -spec.hard_point_y + spec.suspension_rest + spec.wheel_radius - sag
}

/// A hit on a wall has to take this much speed out of a vehicle (m/s, times its `Body::ram`) before
/// it bites, and bites this many metres of radius per m/s beyond, up to the largest.
const RAM_BITE_MIN_DV: f32 = 6.0;
const RAM_BITE_PER_DV: f32 = 0.3;
const RAM_BITE_MAX: f32 = 3.0;
/// The smallest bite a ram takes, metres: under it the wall only chips.
const RAM_BITE_MIN_RADIUS: f32 = 0.8;
/// How far the hole a vehicle breaks through a wall reaches past the corners of its nose, metres.
const BREACH_CLEAR: f32 = 0.3;
/// The share of its speed a car loses breaking through a wall; a heavier vehicle loses that over its
/// `Body::ram`, so a tank loses a sixth.
const BREACH_LOSS: f32 = 0.5;

/// A wall giving way to a vehicle that rammed it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Breach {
    /// How far round where it hit the wall is taken out, metres.
    pub radius: f32,
    /// The share of the speed it came in with that the vehicle keeps, 0..1; `None` for a kind that
    /// does not drive on through (it flies, floats or walks), which stops as on any wall.
    pub keep: Option<f32>,
}

/// What a wall does when a vehicle of `kind` drives into it and loses `dv` m/s in one step: `None`
/// when it holds (and only chips), else the hole broken in it. What drives on wheels or tracks breaks
/// a hole wide enough for itself and goes on through it with part of its speed; the server breaks
/// the wall by this, and the client predicts its own vehicle's rams by the same.
pub fn breach(kind: u8, dv: f32) -> Option<Breach> {
    let weight = shared::vehicles::vehicle_def(kind).body.ram;
    let radius = ((dv * weight - RAM_BITE_MIN_DV) * RAM_BITE_PER_DV).min(RAM_BITE_MAX);
    if radius < RAM_BITE_MIN_RADIUS {
        return None;
    }
    let spec = spec(kind);
    if spec.lift != Lift::Wheels {
        return Some(Breach { radius, keep: None });
    }
    // Round the middle of its nose, the hole has to take in the nose's corners.
    let fit = (spec.half_extents[0].hypot(spec.half_extents[1]) + BREACH_CLEAR).min(RAM_BITE_MAX);
    Some(Breach { radius: radius.max(fit), keep: Some(1.0 - BREACH_LOSS / weight.max(1.0)) })
}

/// The velocity a vehicle that came into a wall at `before` and is left with `now` goes on with when
/// the wall breaks and it keeps `keep` of its speed over the ground: never slower than the wall left it.
pub fn breach_velocity(before: [f32; 3], now: [f32; 3], keep: f32) -> [f32; 3] {
    let kept = [before[0] * keep, now[1], before[2] * keep];
    if now[0].hypot(now[2]) < kept[0].hypot(kept[2]) { kept } else { now }
}

/// Whether a vehicle of `kind` is too heavy to be stopped by a tree (a tank, a Strv, an AMV): it goes through
/// the trunk, felling it.
pub(crate) fn heavy(kind: u8) -> bool {
    shared::vehicles::vehicle_def(kind).body.heavy
}

/// The solids a vehicle of `kind` has besides its hull box, placed in the hull frame: a tank's turret,
/// a plane's wings, a walker's legs. They touch what the hull does (`vehicle_groups`).
pub(crate) fn extra_solids(kind: u8) -> Vec<ColliderBuilder> {
    let solids = physical(spec(kind)).map(|solid| ColliderBuilder::new(solid.shape(0.0)).translation(Vector::from(solid.at)));
    if spec(kind).arms.is_some() {
        solids.map(|collider| collider.collision_groups(limbs::giant_groups())).collect()
    } else {
        solids.map(|collider| collider.collision_groups(super::vehicle_groups(heavy(kind)))).collect()
    }
}

/// Whether a vehicle under `controls` has its boost open: held, driving forward, with some left in `tank`.
fn boosting(controls: CarControls, tank: Option<f32>) -> bool {
    controls.boost && controls.throttle > 0.0 && tank.is_some_and(|tank| tank > 0.0)
}

/// What a vehicle of `spec`'s engine pull and top speed are multiplied by under `controls` with `tank`
/// left: its `Boost`'s while that is open, its cruise off it, and nothing for a kind without one.
fn boosted(spec: &Spec, controls: CarControls, tank: Option<f32>) -> (f32, f32) {
    match spec.boost {
        Some(boost) if boosting(controls, tank) => (boost.power, boost.speed),
        Some(boost) => (1.0, boost.cruise),
        None => (1.0, 1.0),
    }
}

/// How far a car's front wheels can turn at `speed` m/s, radians: the lock narrows at speed.
fn lock(spec: &Spec, speed: f32) -> f32 {
    spec.steer_lock / (1.0 + speed.abs() / spec.steer_fade)
}

/// How far a car's front wheels are turned (`steer`, radians) at `speed`, as a share of its lock there.
fn turned(spec: &Spec, steer: f32, speed: f32) -> f32 {
    let lock = lock(spec, speed);
    if lock > 0.0 { steer.abs() / lock } else { 0.0 }
}

/// A vehicle's hull: its box, with the front of the underside swept up if it has a `nose`, both ends
/// of it if it has a `sweep`, or its sides tapered in to a stem if it has a `bow`. A kind with a
/// `profile` (the tracked ones) has that outline instead, across its whole width: the glacis, the plates leaning back under the nose and the
/// tail, and the decks as they are, so it rides up onto a bump or a step rather than ramming it, and a
/// round meets each plate at its real slope.
pub(crate) fn hull(kind: u8) -> ColliderBuilder {
    outline(spec(kind))
}

/// The hull of a vehicle, or of the rear car of one built of two, as [`hull`] has it.
pub(crate) fn outline(spec: &Spec) -> ColliderBuilder {
    let [hx, hy, hz] = spec.half_extents;
    if !spec.profile.is_empty() {
        let corners: Vec<Vector> = [-hx, hx].into_iter().flat_map(|x| spec.profile.iter().map(move |&[z, y]| Vector::new(x, y, z))).collect();
        return ColliderBuilder::convex_hull(&corners).expect("a hull's outline is not flat");
    }
    if spec.bow > 0.0 {
        let stem = hx * STEM;
        let corners: Vec<Vector> = [-hy, hy]
            .into_iter()
            .flat_map(|y| [[-hx, y, hz], [hx, y, hz], [-hx, y, spec.bow - hz], [hx, y, spec.bow - hz], [-stem, y, -hz], [stem, y, -hz]])
            .map(Vector::from)
            .collect();
        return ColliderBuilder::convex_hull(&corners).expect("a hull with a bow is not flat");
    }
    if spec.sweep > 0.0 {
        let flat = hz - spec.sweep;
        let corners: Vec<Vector> =
            [-hx, hx].into_iter().flat_map(|x| [[x, hy, -hz], [x, hy, hz], [x, 0.0, hz], [x, -hy, flat], [x, -hy, -flat], [x, 0.0, -hz]]).map(Vector::from).collect();
        return ColliderBuilder::convex_hull(&corners).expect("a hull with a swept underside is not flat");
    }
    if spec.nose <= 0.0 {
        return ColliderBuilder::cuboid(hx, hy, hz);
    }
    let mut corners = Vec::new();
    for x in [-hx, hx] {
        corners.extend([[x, hy, -hz], [x, hy, hz], [x, -hy, hz], [x, -hy, spec.nose - hz], [x, 0.0, -hz]].map(Vector::from));
    }
    ColliderBuilder::convex_hull(&corners).expect("a hull with a nose is not flat")
}

/// The mass a fresh vehicle of `kind` is given, kilograms: its hull's, as `Physics::add_car` sets it
/// (its other solids weigh nothing), and its rear car's. For the vehicle overview (`docs/VEHICLES.md#the-vehicle-overview`).
pub fn hull_mass(kind: u8) -> f32 {
    let spec = spec(kind);
    let [hx, hy, hz] = spec.half_extents;
    if spec.com_drop > 0.0 || heavy(kind) || spec.sweep > 0.0 {
        let rear = spec.rear.map_or(0.0, |rear| rear.spec.density * 8.0 * rear.spec.half_extents.iter().product::<f32>());
        return spec.density * 8.0 * hx * hy * hz + rear;
    }
    hull(kind).density(spec.density).build().mass()
}

/// A solid's collision shape.
pub(crate) trait Collide {
    /// Its shape, grown by `margin` on every side.
    fn shape(&self, margin: f32) -> SharedShape;
}

impl Collide for Solid {
    fn shape(&self, margin: f32) -> SharedShape {
        match self.shape {
            Shape::Cylinder { half_height, radius } => SharedShape::cylinder(half_height + margin, radius + margin),
            Shape::Cuboid([x, y, z]) => SharedShape::cuboid(x + margin, y + margin, z + margin),
            Shape::Capsule { half_height, radius } => SharedShape::capsule_y(half_height, radius + margin),
            Shape::Frustum { top, bottom, half_height } => {
                let (h, corners) = (half_height + margin, [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]]);
                let points: Vec<Vector> = corners
                    .iter()
                    .flat_map(|[sx, sz]| [Vector::new(sx * (top[0] + margin), h, sz * (top[1] + margin)), Vector::new(sx * (bottom[0] + margin), -h, sz * (bottom[1] + margin))])
                    .collect();
                SharedShape::convex_hull(&points).expect("a frustum is not flat")
            }
            Shape::Glasshouse { foot, top, width, half_height } => {
                let h = half_height + margin;
                let points: Vec<Vector> = [-1.0, 1.0]
                    .into_iter()
                    .flat_map(|side| {
                        [(foot[0], width[0], -h), (foot[1], width[0], -h), (top[0], width[1], h), (top[1], width[1], h)]
                            .map(|(z, half, y)| Vector::new(side * (half + margin), y, z + margin * z.signum()))
                    })
                    .collect();
                SharedShape::convex_hull(&points).expect("a glasshouse is not flat")
            }
        }
    }
}

/// A kind's solids that are in the physics, in order: all of `spec.solids` but those only rounds meet
/// (`Role::Hit`, `Role::Shot`). A car's and a stand-in's `extra` colliders are made from these.
pub(crate) fn physical(spec: &Spec) -> impl Iterator<Item = &Solid> {
    spec.solids.iter().filter(|solid| solid.role.in_physics())
}

/// The handles of `extra` (a car's or a stand-in's extra solids, made from `physical(spec)` in order)
/// whose solid has `role`.
pub(crate) fn with_role<'a>(spec: &'a Spec, extra: &'a [ColliderHandle], role: Role) -> impl Iterator<Item = ColliderHandle> + 'a {
    extra.iter().zip(physical(spec)).filter(move |(_, solid)| solid.role == role).map(|(&handle, _)| handle)
}

/// Switches the solids of `role` on either side of the middle off where that side's part has come off
/// (`shed`), and back on where it has not.
pub(crate) fn set_shed(colliders: &mut ColliderSet, spec: &Spec, extra: &[ColliderHandle], role: Role, shed: [bool; 2]) {
    for (&handle, solid) in extra.iter().zip(physical(spec)).filter(|(_, solid)| solid.role == role) {
        let side = if solid.at[0] < -0.01 {
            0
        } else if solid.at[0] > 0.01 {
            1
        } else {
            continue;
        };
        if let Some(collider) = colliders.get_mut(handle).filter(|collider| collider.is_enabled() == shed[side]) {
            collider.set_enabled(!shed[side]);
        }
    }
}

/// The index in `spec.solids` of the solid `extra[index]` was made from.
fn solid_index(spec: &Spec, index: usize) -> Option<u8> {
    spec.solids.iter().enumerate().filter(|(_, solid)| solid.role.in_physics()).nth(index).map(|(at, _)| at as u8)
}

/// The solids of `spec` only rounds meet as well as its hull (`Role::Shot`), as a car keeps them.
fn shot_solids(spec: &Spec) -> Vec<ShotSolid> {
    spec.solids
        .iter()
        .enumerate()
        .filter(|(_, solid)| solid.role == Role::Shot)
        .map(|(index, solid)| {
            let shape = solid.shape(0.0);
            let at = Pose::from_translation(Vector::from(solid.at));
            let reach = shape.compute_bounding_sphere(&at).radius() + Vector::from(solid.at).length();
            ShotSolid { shape, at, index: index as u8, reach }
        })
        .collect()
}

/// The solid of a vehicle's hull, or of the rear car of one built of two: its outline, weight and
/// balance, and what it touches. `heavy` is its kind's `Body::heavy`.
fn chassis(spec: &Spec, heavy: bool) -> ColliderBuilder {
    let [hx, hy, hz] = spec.half_extents;
    // A heavy vehicle's belly slides over what it rests on rather than dragging on it, as a rubber
    // boat's wet floor slides over the rocks it scrapes across.
    let slides = heavy || matches!(spec.lift, Lift::Boat(boat) if boat.scrape > 0.0);
    let mut chassis = outline(spec).friction(if slides { HEAVY_HULL_FRICTION } else { 0.4 });
    // A tracked hull or a swept one keeps the mass and balance of its whole box, whatever its
    // outline cuts away.
    chassis = if spec.com_drop > 0.0 || heavy || spec.sweep > 0.0 {
        // The box's own mass and inertia, with the centre of mass lowered.
        let mass = spec.density * 8.0 * hx * hy * hz;
        let inertia = Vector::new(hy * hy + hz * hz, hx * hx + hz * hz, hx * hx + hy * hy) * (mass / 3.0);
        chassis.mass_properties(MassProperties::new(Vector::new(0.0, -spec.com_drop, 0.0), mass, inertia))
    } else {
        chassis.density(spec.density)
    };
    if spec.arms.is_some() {
        chassis.collision_groups(limbs::giant_groups())
    } else {
        chassis.collision_groups(super::vehicle_groups(heavy))
    }
}

/// The wheels under a vehicle's hull, or under the rear car of one built of two, whose body is `body`.
fn running_gear(spec: &Spec, heavy: bool, body: RigidBodyHandle) -> DynamicRayCastVehicleController {
    // A helicopter has no wheels, so its controller is never updated.
    let mut controller = DynamicRayCastVehicleController::new(body);
    // Our forward is -Z, but the controller only uses this axis to sign its own speed estimate,
    // which we do not read.
    controller.index_forward_axis = 2;
    let tuning = WheelTuning {
        suspension_stiffness: spec.springs.stiffness,
        suspension_compression: spec.springs.compression,
        suspension_damping: spec.springs.damping,
        max_suspension_travel: spec.springs.travel,
        side_friction_stiffness: SIDE_GRIP,
        friction_slip: FRICTION_SLIP,
        max_suspension_force: spec.max_suspension_force,
    };
    for &z in spec.axles {
        let tuning = WheelTuning { side_friction_stiffness: side_grip(spec, z), ..tuning };
        for side in [-1.0, 1.0] {
            controller.add_wheel(
                Vector::new(side * spec.track_half, spec.hard_point(z), z),
                Vector::new(0.0, -1.0, 0.0),
                // The axle points right so that `up × axle` (the rolling direction) is -Z.
                Vector::new(1.0, 0.0, 0.0),
                spec.suspension_rest,
                spec.wheel_radius,
                &tuning,
            );
        }
    }
    // A track's run up round its sprocket and idler: a wheel at each end of each track, hung from
    // the hull's top and riding clear of flat ground, that only bites where the ground rises under
    // the nose or the tail. It lifts that end and pulls it on, over a bump or up a step.
    if heavy && spec.steer_lock == 0.0 {
        let [_, hy, hz] = spec.half_extents;
        let ride = ride_height(spec);
        let rest = (hy + ride - TRACK_END_CLEAR - spec.wheel_radius).max(0.0);
        // Firm whatever the road wheels ride on: they are there to lift the hull, not to float it.
        let end = WheelTuning {
            suspension_stiffness: Springs::FIRM.stiffness,
            suspension_compression: Springs::FIRM.compression,
            suspension_damping: Springs::FIRM.damping,
            max_suspension_travel: rest,
            ..tuning
        };
        for z in [-hz, hz] {
            for side in [-1.0, 1.0] {
                controller.add_wheel(Vector::new(side * spec.track_half, hy, z), Vector::new(0.0, -1.0, 0.0), Vector::new(1.0, 0.0, 0.0), rest, spec.wheel_radius, &end);
            }
        }
    }
    controller
}

impl Physics {
    /// Whether a vehicle of `kind` at `position` / `yaw` is clear of buildings and walls.
    pub fn car_fits(&self, kind: u8, position: [f32; 3], yaw: f32) -> bool {
        let [hx, hy, hz] = spec(kind).half_extents;
        // Slightly inflated, so a car never starts touching a wall.
        let shape = SharedShape::cuboid(hx + 0.1, hy + 0.1, hz + 0.1);
        if self.touches_static(shape.as_ref(), pose_of(position, yaw)) {
            return false;
        }
        // Its rear car, straight behind it.
        if let Some(rear) = &spec(kind).rear {
            let [hx, hy, hz] = rear.spec.half_extents.map(|half| half + 0.1);
            if self.touches_static(SharedShape::cuboid(hx, hy, hz).as_ref(), rear_pose(rear, &pose_of(position, yaw), shared::quat::NO_TURN)) {
                return false;
            }
        }
        spec(kind).solids.iter().filter(|solid| solid.role == Role::Wings).all(|wings| {
            let at = pose_of(position, yaw) * Vector::from(wings.at);
            !self.touches_static(wings.shape(0.1).as_ref(), Pose::from_parts(at, Rotation::from_rotation_y(yaw)))
        })
    }

    /// Adds a vehicle of `kind` under `id`; read it back with [`Physics::car_pose`].
    pub fn add_car(&mut self, id: u32, kind: u8, position: [f32; 3], yaw: f32) {
        let spec = spec(kind);
        let body = RigidBodyBuilder::dynamic()
            .pose(pose_of(position, yaw))
            .linear_damping(spec.linear_damping)
            .angular_damping(ANGULAR_DAMPING)
            // A drone covers more than its own size in a tick, and would fly through a wall without it.
            .ccd_enabled(is_drone(kind))
            .build();
        let body = self.bodies.insert(body);
        let collider = self.colliders.insert_with_parent(chassis(spec, heavy(kind)).build(), body, &mut self.bodies);
        let extra: Vec<ColliderHandle> =
            extra_solids(kind).into_iter().map(|collider| self.colliders.insert_with_parent(collider.density(0.0).friction(0.4).build(), body, &mut self.bodies)).collect();
        let hits = spec
            .solids
            .iter()
            .enumerate()
            .filter(|(_, solid)| solid.role == Role::Hit)
            .map(|(index, solid)| HitSolid { shape: solid.shape(0.0), at: Vector::from(solid.at), index: index as u8, side: shed_with(kind, solid.at) })
            .collect();
        let shots = shot_solids(spec);
        let controller = running_gear(spec, heavy(kind), body);
        self.cars.insert(id, Car { spec, heavy: heavy(kind), body, collider, extra, controller, steer: 0.0, turn: 0.0, spin: 0.0, flight: CarControls::IDLE, hold: None, air: (0.0, 0.0), condition: CarCondition::NEW, towed_by: None, tank: spec.tank, firing: 0, wheelspin: 0.0, slip: 0.0, blocked: 0.0, last_speed: 0.0, rails: false, carried: None, canopy: None, limbs: None, hits, shots, rear: None });
        if self.cars[&id].shot_at_hits() {
            self.shot_at_hits.insert(id, body);
        }
        self.add_limbs(id);
        self.add_rear(id, kind);
    }

    /// Takes vehicle `id` out of the world, with everything hitched to it.
    pub fn remove_car(&mut self, id: u32) {
        self.detach(id);
        self.drop_from_fists(id);
        self.release_car(id, 0);
        self.release_car(id, 1);
        let Some(mut car) = self.cars.remove(&id) else { return };
        self.shot_at_hits.remove(&id);
        if let Some(limbs) = car.limbs.take() {
            self.remove_limbs(limbs);
        }
        for body in car.bodies() {
            self.bodies.remove(body, &mut self.islands, &mut self.colliders, &mut self.impulse_joints, &mut self.multibody_joints, &mut self.soft_bodies, true);
        }
    }

    /// Makes vehicle `id` one of `kind` where it is, as it turns and moves: a machine with two forms
    /// folding into its other one (`VehicleDef::folds`). Its tank starts as a fresh one's of that kind,
    /// but for a space fighter's throttle, which starts at the share of its top speed it is making
    /// along its nose, so one that folds at speed flies on. Whatever was hitched to it lets go.
    pub fn replace_car(&mut self, id: u32, kind: u8) {
        let (Some(pose), Some(motion)) = (self.car_pose(id), self.car_motion(id)) else { return };
        self.remove_car(id);
        self.add_car(id, kind, pose.position, 0.0);
        let throttle = match shared::vehicles::vehicle_def(kind).spec.lift {
            Lift::Fighter(fighter) => Some((pose.forward_speed / fighter.top_speed).clamp(0.0, 1.0)),
            _ => None,
        };
        self.set_car_state(id, pose.position, pose.rotation, CarMotion { steer: 0.0, spin: 0.0, ..motion }, throttle);
    }

    /// Folds vehicle `id` into `kind` ([`Physics::replace_car`]) if a vehicle of that kind is clear of
    /// buildings and walls where it is, and says whether it did.
    pub fn shift_car(&mut self, id: u32, kind: u8) -> bool {
        let Some(pose) = self.car_pose(id) else { return false };
        let [x, y, z, w] = pose.rotation;
        let nose = Rotation::from_xyzw(x, y, z, w) * Vector::new(0.0, 0.0, -1.0);
        if !self.car_fits(kind, pose.position, (-nose.x).atan2(-nose.z)) {
            return false;
        }
        self.replace_car(id, kind);
        true
    }

    /// Where a car's tow hitch is, in its own frame, straight: just behind its rear face.
    fn tow_anchor(spec: &Spec) -> [f32; 3] {
        let [_, hy, _] = spec.half_extents;
        let [_, back] = spec.span();
        [0.0, -hy * 0.5, back + TOW_BACK]
    }

    /// Where a towed gun's towing eye is, in its own frame: on its centre line at `Spec::tongue`, a
    /// mortar's ahead of it and a Pak's at the end of its trails.
    fn tongue_anchor(spec: &Spec) -> [f32; 3] {
        [0.0, 0.0, spec.tongue]
    }

    /// Hitches mortar `mortar` to car `car`'s tow point, with a spherical joint. Does nothing if the
    /// mortar is already towed. Whether it is in reach is for the caller to check ([`Physics::tow_reach`]).
    pub fn hitch(&mut self, car: u32, mortar: u32) {
        let (Some(towing), Some(towed)) = (self.cars.get(&car), self.cars.get(&mortar)) else { return };
        if towed.towed_by.is_some() {
            return;
        }
        // One built of two tows from its rear car.
        let anchor = Self::tow_anchor(towing.spec);
        let (tower, anchor) = towing.rear.as_ref().map_or((towing.body, anchor), |rear| (rear.body, vec3::sub(anchor, rear.rear.at)));
        let joint = SphericalJointBuilder::new()
            .local_anchor1(Vector::from(anchor))
            .local_anchor2(Vector::from(Self::tongue_anchor(towed.spec)))
            .contacts_enabled(false)
            .motor_velocity(JointAxis::AngY, 0.0, HITCH_YAW_DAMPING)
            .build();
        let handle = self.impulse_joints.insert(tower, towed.body, joint, true);
        if let Some(towed) = self.cars.get_mut(&mortar) {
            towed.towed_by = Some((car, handle));
        }
    }

    /// Lets mortar `mortar` go, if a car is towing it.
    pub fn unhitch(&mut self, mortar: u32) {
        let Some(towed) = self.cars.get_mut(&mortar) else { return };
        if let Some((_, handle)) = towed.towed_by.take() {
            self.impulse_joints.remove(handle, true);
        }
    }

    /// Takes off whatever is hitched to or from vehicle `id`: its own tow, and any mortar it is towing.
    pub fn detach(&mut self, id: u32) {
        let towed: Vec<u32> = self.cars.iter().filter(|(_, car)| car.towed_by.is_some_and(|(towing, _)| towing == id)).map(|(&mortar, _)| mortar).collect();
        for mortar in towed {
            self.unhitch(mortar);
        }
        self.unhitch(id);
    }

    /// The car that `mortar` is towed by, if any.
    pub fn towed_by(&self, mortar: u32) -> Option<u32> {
        self.cars.get(&mortar)?.towed_by.map(|(car, _)| car)
    }

    /// The mortar that car `car` is towing, if any.
    pub fn towing(&self, car: u32) -> Option<u32> {
        self.cars.iter().find(|(_, towed)| towed.towed_by.is_some_and(|(towing, _)| towing == car)).map(|(&mortar, _)| mortar)
    }

    /// How far apart car `car`'s tow point and mortar `mortar`'s tongue are right now, metres.
    pub fn tow_reach(&self, car: u32, mortar: u32) -> Option<f32> {
        let (towing, towed) = (self.cars.get(&car)?, self.cars.get(&mortar)?);
        let hitch = self.car_pose(car)?.world_point(Self::tow_anchor(towing.spec));
        let tongue = self.car_pose(mortar)?.world_point(Self::tongue_anchor(towed.spec));
        Some(vec3::distance(hitch, tongue))
    }

    /// Puts a car back upright and at rest. Anything hitched to it lets go.
    pub fn reset_car(&mut self, id: u32, position: [f32; 3], yaw: f32) {
        self.detach(id);
        self.drop_from_fists(id);
        self.reset_limbs(id);
        let Some(car) = self.cars.get_mut(&id) else { return };
        car.steer = 0.0;
        car.turn = 0.0;
        car.spin = 0.0;
        car.firing = 0;
        car.tank = car.spec.tank;
        car.wheelspin = 0.0;
        car.slip = 0.0;
        car.blocked = 0.0;
        car.last_speed = 0.0;
        car.canopy = None;
        // A turret shot off comes back with the tank.
        for &handle in &car.extra {
            if let Some(collider) = self.colliders.get_mut(handle) {
                collider.set_enabled(true);
            }
        }
        if let Some(body) = self.bodies.get_mut(car.body) {
            body.set_position(pose_of(position, yaw), true);
            body.set_linvel(Vector::ZERO, true);
            body.set_angvel(Vector::ZERO, true);
        }
        self.straighten(id);
    }

    /// Mends car `id` where it is, as `reset_car` does without moving it: a turret shot off is back,
    /// and its tank is full. Its wheels and engine follow the `CarCondition` it is given next.
    pub fn mend_car(&mut self, id: u32) {
        let Some(car) = self.cars.get_mut(&id) else { return };
        car.tank = car.spec.tank;
        for &handle in &car.extra {
            if let Some(collider) = self.colliders.get_mut(handle) {
                collider.set_enabled(true);
            }
        }
    }

    /// Puts car `id` on rails, or takes it off them. On rails it is a moving obstacle: it goes where
    /// `place_car` puts it each step, whatever is in its way, with no wheels, springs or engine to
    /// work out, and shots still meet it. Off them it is a car again, moving at `velocity`, m/s.
    pub fn set_car_rails(&mut self, id: u32, on: bool, velocity: [f32; 3]) {
        let Some(car) = self.cars.get_mut(&id) else { return };
        car.rails = on;
        if let Some(body) = self.bodies.get_mut(car.body) {
            body.set_body_type(if on { RigidBodyType::KinematicPositionBased } else { RigidBodyType::Dynamic }, true);
            if !on {
                body.set_linvel(Vector::from(velocity), true);
                body.set_angvel(Vector::ZERO, true);
            }
        }
    }

    /// Whether car `id` is on rails (`set_car_rails`).
    pub fn car_on_rails(&self, id: u32) -> bool {
        self.cars.get(&id).is_some_and(|car| car.rails)
    }

    /// Whether vehicle `id` stands or rolls on something: any of its wheels, of either car of one built
    /// of two, was on the ground in the last step.
    pub fn car_grounded(&self, id: u32) -> bool {
        let Some(car) = self.cars.get(&id) else { return false };
        car.controller.wheels().iter().any(|wheel| wheel.raycast_info().is_in_contact) || car.rear.as_ref().is_some_and(|rear| rear.grounded())
    }

    /// Where a car on rails is to be after the next step: its chassis centre, metres, and its
    /// rotation as a unit quaternion `[x, y, z, w]`. It moves there at whatever speed that takes.
    pub fn place_car(&mut self, id: u32, position: [f32; 3], rotation: [f32; 4]) {
        let Some(car) = self.cars.get(&id).filter(|car| car.rails) else { return };
        if let Some(body) = self.bodies.get_mut(car.body) {
            body.set_next_kinematic_position(Pose::from_parts(Vector::from(position), Rotation::from_xyzw(rotation[0], rotation[1], rotation[2], rotation[3])));
        }
    }

    /// How high over a flat road the chassis centre of a wheeled `kind` rides at rest, metres.
    pub fn car_ride_height(kind: u8) -> f32 {
        ride_height(spec(kind))
    }

    /// Puts a tank's turret solid back (`true`) or takes it away (`false`): it comes off when shot off.
    pub fn set_turret(&mut self, id: u32, present: bool) {
        let Some(car) = self.cars.get(&id) else { return };
        for handle in with_role(car.spec, &car.extra, Role::Turret) {
            if let Some(collider) = self.colliders.get_mut(handle) {
                collider.set_enabled(present);
            }
        }
    }

    /// Test helper: rolls a car about its forward axis and moves it.
    #[cfg(any(test, feature = "testing"))]
    pub fn set_car_roll(&mut self, id: u32, roll: f32, position: [f32; 3]) {
        let Some(car) = self.cars.get(&id) else { return };
        if let Some(body) = self.bodies.get_mut(car.body) {
            body.set_position(Pose::from_parts(Vector::from(position), Rotation::from_rotation_z(roll)), true);
            body.set_linvel(Vector::ZERO, true);
            body.set_angvel(Vector::ZERO, true);
        }
        self.straighten(id);
    }

    /// Points vehicle `id` `pitch` radians up from level at `yaw`, at `position`, moving along its nose
    /// at `speed`: a missile leaving its tube, or a test's dive.
    pub fn set_car_dive(&mut self, id: u32, position: [f32; 3], yaw: f32, pitch: f32, speed: f32) {
        let Some(car) = self.cars.get(&id) else { return };
        if let Some(body) = self.bodies.get_mut(car.body) {
            let rotation = Rotation::from_rotation_y(yaw) * Rotation::from_rotation_x(pitch);
            body.set_position(Pose::from_parts(Vector::from(position), rotation), true);
            body.set_linvel(rotation * Vector::new(0.0, 0.0, -speed), true);
            body.set_angvel(Vector::ZERO, true);
        }
        self.straighten(id);
    }

    /// Sets vehicle `id`'s linear velocity (m/s), leaving its spin alone.
    pub fn set_car_velocity(&mut self, id: u32, velocity: [f32; 3]) {
        let Some(car) = self.cars.get(&id) else { return };
        for handle in car.bodies() {
            if let Some(body) = self.bodies.get_mut(handle) {
                body.set_linvel(Vector::from(velocity), true);
            }
        }
    }

    /// How worn vehicle `id` is from now on; applied by [`Physics::drive_car`].
    /// Puts vehicle `id` in the state a snapshot reports for it: its pose, its motion and, for a kind
    /// that has one, its tank (`None` leaves the tank as it is). The client predicts its own vehicle
    /// from there. One built of two is put there straight, for [`Physics::bend_car`] to bend.
    pub fn set_car_state(&mut self, id: u32, position: [f32; 3], rotation: [f32; 4], motion: CarMotion, tank: Option<f32>) {
        let Some(car) = self.cars.get_mut(&id) else { return };
        car.steer = motion.steer;
        car.spin = motion.spin;
        if let (Some(tank), Some(slot)) = (tank, car.tank.as_mut()) {
            *slot = tank;
        }
        if let Some(body) = self.bodies.get_mut(car.body) {
            let rotation = Rotation::from_xyzw(rotation[0], rotation[1], rotation[2], rotation[3]).normalize();
            body.set_position(Pose::from_parts(Vector::from(position), rotation), true);
            body.set_linvel(Vector::from(motion.linvel), true);
            body.set_angvel(Vector::from(motion.angvel), true);
        }
        self.straighten(id);
    }

    /// What vehicle `id` can do as its wear has it. A part that has come off takes its solids with it (a
    /// plane's wing, a walker's leg), and they come back when it is put right.
    pub fn set_car_condition(&mut self, id: u32, condition: CarCondition) {
        let Some(car) = self.cars.get_mut(&id) else { return };
        // One standing asleep sinks where its wheels have come off, and rises as they are put back.
        if car.condition.springs != condition.springs {
            for handle in car.bodies() {
                if let Some(body) = self.bodies.get_mut(handle) {
                    body.wake_up(true);
                }
            }
        }
        car.condition = condition;
        if let Some(role) = condition.sheds {
            set_shed(&mut self.colliders, car.spec, &car.extra, role, condition.shed);
        }
    }

    /// `controls`, or the wash's in their place (`shared::station::pull`): while car `id` is driven, on
    /// wheels, narrow enough for the bay, with its middle in a station's wash lane and facing along
    /// it, the wash takes the wheel and pulls it through at a walking pace whatever its driver asks.
    /// Both ends' physics do this, so the driver's prediction agrees with the server.
    fn washed(&self, id: u32, controls: CarControls) -> CarControls {
        if self.washes.is_empty() || !controls.powered {
            return controls;
        }
        let Some(car) = self.cars.get(&id) else { return controls };
        // One built of two is too long to be pulled through.
        if car.spec.lift != Lift::Wheels || car.spec.rear.is_some() || car.spec.half_extents[0] > shared::consts::WASH_BAY_WIDTH / 2.0 - WASH_ROOM {
            return controls;
        }
        let Some(body) = self.bodies.get(car.body) else { return controls };
        let at = body.translation();
        let forward = body.rotation() * Vector::new(0.0, 0.0, -1.0);
        let speed = forward.dot(body.linvel());
        let yaw = (-forward.x).atan2(-forward.z);
        let axles = car.spec.axles;
        let wheelbase = axles.iter().copied().fold(f32::MIN, f32::max) - axles.iter().copied().fold(f32::MAX, f32::min);
        for bay in &self.washes {
            // A car on a bridge over the lot, or under it, is not in the lane.
            if (at.y - bay.floor).abs() > WASH_ABOVE {
                continue;
            }
            if let Some([throttle, steer]) = shared::station::pull(bay, [at.x, at.z], yaw, speed, wheelbase, car.spec.steer_lock) {
                return CarControls { throttle, steer, powered: true, ..CarControls::IDLE };
            }
        }
        controls
    }

    /// Starts or ends helicopter `id` flying itself (`CarControls::hover`): it holds the height it is at
    /// as it starts, or idles when it is on the ground then.
    fn hold_hover(&mut self, id: u32, hover: bool) {
        let Some(car) = self.cars.get(&id) else { return };
        let hold = match car.hold {
            _ if !hover || car.spec.rotor.is_none() => None,
            Some(hold) => Some(hold),
            None => {
                let Some(body) = self.bodies.get(car.body) else { return };
                let at = body.translation();
                let airborne = at.y - self.terrain_below(at) > car.spec.half_extents[1] + HOVER_AIRBORNE;
                Some(Hold { height: airborne.then_some(at.y), spot: None })
            }
        };
        if let Some(car) = self.cars.get_mut(&id) {
            car.hold = hold;
        }
    }

    /// Applies the driver's controls to the wheels for the next [`Physics::step_cars`]. In a fuel
    /// station's wash lane the wash drives instead (`washed`).
    pub fn drive_car(&mut self, id: u32, controls: CarControls, dt: f32) {
        let controls = self.washed(id, controls);
        self.hold_hover(id, controls.hover);
        let Some(car) = self.cars.get_mut(&id) else { return };
        if car.rails {
            return;
        }
        if matches!(car.spec.lift, Lift::Rotor | Lift::Walker | Lift::Drone | Lift::Loiter(_) | Lift::Missile(_) | Lift::Fighter(_) | Lift::Dive | Lift::Boat(_)) {
            car.flight = controls;
            return;
        }
        // Rapier's wheels wake a vehicle that stands asleep to drive ahead, but not to reverse.
        if controls.throttle != 0.0 {
            for handle in car.bodies() {
                if let Some(body) = self.bodies.get_mut(handle).filter(|body| body.is_sleeping()) {
                    body.wake_up(true);
                }
            }
        }
        let Some(body) = self.bodies.get(car.body) else { return };
        let mass = body.mass();
        let forward = body.rotation() * Vector::new(0.0, 0.0, -1.0);
        let speed = forward.dot(body.linvel());
        if car.spec.lift == Lift::Wing {
            car.flight = controls;
            roll_plane(car, controls, body, speed, mass, dt);
            return;
        }

        // Steering eases towards its target, and the lock narrows at speed.
        let lock = lock(car.spec, speed);
        let target = controls.steer.clamp(-1.0, 1.0) * lock;
        let returning = target.abs() < car.steer.abs() || target * car.steer < 0.0;
        // A kind with a `steer_time` swings a share of its lock each second rather than a set angle.
        let rate = if car.spec.steer_time > 0.0 { lock / car.spec.steer_time } else { STEER_RATE };
        let step = rate * if returning { STEER_RETURN } else { 1.0 } * dt;
        car.steer += (target - car.steer).clamp(-step, step);
        car.turn = controls.steer.clamp(-1.0, 1.0) * car.spec.turn_rate * car.condition.turn;
        car.air = (controls.throttle.clamp(-1.0, 1.0), controls.steer.clamp(-1.0, 1.0));
        car.flight = controls;

        // Pushing against the direction of travel brakes instead of reversing the engine.
        let against = controls.throttle * speed < -1.0;
        let (engine, brake) = if controls.throttle == 0.0 {
            // A sled's runners have no rolling to resist: its runners' friction slows it instead (`on_runners`).
            (0.0, if car.spec.runners.is_some() { 0.0 } else { COAST_BRAKE_PER_KG * mass })
        } else if against {
            (0.0, BRAKE_PER_KG * mass)
        } else {
            // The boost opens the engine right up while there is any left.
            let (power, top) = boosted(car.spec, controls, car.tank);
            let headroom = if controls.throttle > 0.0 { pull(speed, car.spec.max_speed * top * car.condition.speed) } else { 0.5 };
            (controls.throttle * power * car.spec.engine_force / road_wheels(car.spec) as f32 * headroom * car.condition.power, 0.0)
        };
        let handbrake = if controls.handbrake { BRAKE_PER_KG * mass } else { 0.0 };

        // Only a car's steered axles (its first, or an eight-wheeler's first two) steer and are spared the
        // handbrake, which also lets its tail slide.
        let front_wheels = if car.spec.steer_lock > 0.0 { 2 * car.spec.steer_axles } else { 0 };
        let drift = controls.handbrake && front_wheels > 0;
        // A kind that slides lets its rear go in a hard turn at speed, the more so under power: grip
        // falls away towards the handbrake's, geometrically, since even a third of it holds firm.
        // How hard it is turned is how far the wheels have swung, not how far the stick is pushed.
        let turned = turned(car.spec, car.steer, speed);
        let hard = ((turned - SLIDE_STEER) / (1.0 - SLIDE_STEER)).clamp(0.0, 1.0);
        let fast = ((speed.abs() - SLIDE_SPEEDS[0]) / (SLIDE_SPEEDS[1] - SLIDE_SPEEDS[0])).clamp(0.0, 1.0)
            * (1.0 - ((speed.abs() - SLIDE_SPEEDS[2]) / (SLIDE_SPEEDS[3] - SLIDE_SPEEDS[2])).clamp(0.0, 1.0));
        // And while it is still sliding it only finds its grip again as the slide dies, rather than
        // catching all at once and throwing itself over.
        let sideways = (body.rotation() * Vector::new(1.0, 0.0, 0.0)).dot(body.linvel());
        let slip = sideways.abs().atan2(speed.abs());
        let sliding = ((slip - SLIDE_SLIP[0]) / (SLIDE_SLIP[1] - SLIDE_SLIP[0])).clamp(0.0, 1.0);
        let carve = car.spec.slide * (hard * fast * (0.6 + 0.4 * controls.throttle.max(0.0))).max(sliding);
        // The engine's pull goes to its driven wheels alone, shared so that the total stays the same.
        let wheels = road_wheels(car.spec);
        let driven = |index: usize| match car.spec.drive {
            Drive::All => true,
            Drive::Front => index < 2,
            Drive::Rear => (2..wheels).contains(&index),
        };
        let share = wheels as f32 / (0..wheels).filter(|&index| driven(index)).count().max(1) as f32;
        // A rear-driven car's rear tyres spin when they are asked to push past what the weight on them
        // grips, and the tail comes loose while they do.
        let spin = if car.spec.drive == Drive::Rear && engine > 0.0 {
            let loads: Vec<f32> = car.controller.wheels().iter().enumerate().filter(|(index, wheel)| driven(*index) && wheel.raycast_info().is_in_contact).map(|(_, wheel)| wheel.wheel_suspension_force).collect();
            let load = loads.iter().sum::<f32>() / loads.len().max(1) as f32;
            // In the low gears only: it fades out between the two speeds.
            let low = 1.0 - ((speed.abs() - SPIN_SPEEDS[0]) / (SPIN_SPEEDS[1] - SPIN_SPEEDS[0])).clamp(0.0, 1.0);
            if load > 0.0 { ((engine * share / (load * TRACTION) - 1.0) / SPIN_SPAN).clamp(0.0, 1.0) * low } else { 0.0 }
        } else {
            0.0
        };
        car.wheelspin = spin.max(car.wheelspin - SPIN_FADE * dt);

        // Only a car on wheels that steer spins or locks them so: a tank's tracks and a sled's runners do not.
        let rolls = car.spec.lift == Lift::Wheels && front_wheels > 0 && car.spec.runners.is_none();
        let grounded = car.controller.wheels().iter().any(|wheel| wheel.raycast_info().is_in_contact);
        // Floored and getting nowhere, it is pushing on something, and its driven tyres spin where it stands.
        let gathered = (speed - car.last_speed) * controls.throttle.signum() / dt;
        let could = engine.abs() * wheels as f32 / mass;
        let blocked = rolls && grounded && !against && controls.throttle.abs() > BLOCKED_THROTTLE && speed.abs() < BLOCKED_SPEED && gathered < BLOCKED_ACCEL * could;
        car.blocked = if blocked { (car.blocked + dt / BLOCKED_TIME).min(1.0) } else { (car.blocked - SPIN_FADE * dt).max(0.0) };
        car.last_speed = speed;
        // Stood on at speed, the brakes lock the wheels, and they stay locked down to a stop.
        let braking = rolls && (against || controls.handbrake);
        let locking = braking && (speed.abs() > LOCK_SPEED || (car.slip < 0.0 && speed.abs() > LOCK_STOPPED));
        car.slip = if locking {
            (car.slip.min(0.0) - dt / LOCK_TIME).max(-1.0)
        } else if rolls {
            car.wheelspin.max(car.blocked).max(car.slip - SPIN_FADE * dt).max(0.0)
        } else {
            0.0
        };
        // The full brake locks every wheel and the handbrake only those it holds.
        let locked = (-car.slip).max(0.0);
        let front_locked = if against { locked } else { 0.0 };
        // Spinning tyres let the tail go as far as the wheels are turned: a burnout in a straight line
        // smokes but holds its line, and one at full lock swings round the front wheels.
        let turn_share = SPIN_STRAIGHT + (1.0 - SPIN_STRAIGHT) * turned.min(1.0);
        let loose = car.wheelspin * turn_share;
        let rear_grip = (SIDE_GRIP * (DRIFT_GRIP / SIDE_GRIP).powf(carve)).min(SIDE_GRIP * (SPIN_GRIP / SIDE_GRIP).powf(loose));
        let (spec, condition, steer) = (car.spec, car.condition, car.steer);
        // The rear car of one built of two pushes and brakes as the front one does.
        if let Some(rear) = &mut car.rear
            && let Some(behind) = self.bodies.get(rear.body)
        {
            let share = engine * wheels as f32 / spec.engine_force;
            rear.drive(behind.mass(), share, (brake / mass).max(handbrake / mass), condition.sides, condition.springs.map(|left| [left[spec.axles.len()], left[spec.axles.len() + 1]]));
        }
        let dragging = dragging(&car.controller, spec);
        for (index, wheel) in car.controller.wheels_mut().iter_mut().enumerate() {
            let front = index < front_wheels;
            // Only a car's four wheels take damage. A wrecked one points off to its own side and grips less.
            let hurt = if front_wheels > 0 { condition.wheels.get(index).copied().unwrap_or(0) } else { 0 };
            let wear = f32::from(hurt) / f32::from(WHEEL_GONE);
            let gone = hurt == WHEEL_GONE;
            let toe = if index % 2 == 0 { TOE_MAX } else { -TOE_MAX } * wear;
            // Wheels are added front pair first, left before right. The steering angle is negated:
            // +angle turns the wheel about the controller's up axis, which turns the car left.
            wheel.steering = if front { -steer * spec.steer_share(index / 2) } else { 0.0 } + toe;
            // Wheels are added left before right: a broken track's side is not driven, and drags.
            let side = condition.sides[index % 2];
            let push = if !driven(index) { 0.0 } else if front { share } else { share * (1.0 - SPIN_LOSS * spin * turn_share) };
            wheel.engine_force = if gone { 0.0 } else { engine * push * side };
            let drag = (1.0 - side) * BROKEN_TRACK_DRAG * BRAKE_PER_KG * mass * dragging[index % 2];
            wheel.brake = if gone { 0.0 } else if front { brake } else { brake.max(handbrake).max(drag) };
            // Locked front wheels slide whichever way they point; locked rear ones keep the grip they
            // had, so the car ploughs straight on rather than swapping ends.
            let grip = if front { SIDE_GRIP * (LOCKED_GRIP / SIDE_GRIP).powf(front_locked) } else if drift { DRIFT_GRIP } else { rear_grip };
            wheel.side_friction_stiffness = grip * (1.0 - WHEEL_GRIP_LOSS * wear);
            let skid = 1.0 - (1.0 - LOCKED_FRICTION) * if front { front_locked } else { locked };
            wheel.friction_slip = FRICTION_SLIP * (1.0 - WHEEL_SLIP_LOSS * wear) * skid;
            // A track's end wheels keep the reach they were hung with.
            if index < road_wheels(spec) {
                wheel.radius = if gone { LOST_WHEEL_RADIUS } else { spec.wheel_radius };
                wheel.suspension_rest_length = if gone { 0.0 } else { spec.suspension_rest };
                // An eight-wheeler has as many axles as a tracked vehicle of two cars.
                weaken(wheel, &spec.springs, condition.springs[index % 2][index / 2]);
            }
        }
    }

    /// Takes destroyed buildings and trees out of the collider set and gives reshaped ones their new
    /// colliders. With no car the pipeline does not run otherwise, and the broad-phase would keep
    /// pointing at colliders that are gone, so it is stepped here then. Returns whether it was.
    pub(crate) fn apply_removals(&mut self) -> bool {
        if self.removals.is_empty() && self.replacements.is_empty() && self.restorations.is_empty() && self.construct_shapes.is_empty() && self.terrain_shapes.is_empty() {
            return false;
        }
        for (block, collider) in std::mem::take(&mut self.terrain_shapes) {
            if let Some(old) = self.terrain.remove(&block) {
                self.colliders.remove(old, &mut self.islands, &mut self.bodies, &mut self.soft_bodies, false);
            }
            let handle = self.colliders.insert(collider);
            self.terrain.insert(block, handle);
        }
        for (chunk, shape) in std::mem::take(&mut self.construct_shapes) {
            if let Some(old) = self.constructs.remove(&chunk) {
                self.mark_changed(old);
                self.construct_chunks.remove(&old);
                self.colliders.remove(old, &mut self.islands, &mut self.bodies, &mut self.soft_bodies, false);
            }
            if let Some(shape) = shape {
                let handle = self.colliders.insert(ColliderBuilder::new(shape).collision_groups(super::house_groups()).build());
                self.mark_changed(handle);
                self.constructs.insert(chunk, handle);
                self.construct_chunks.insert(handle, chunk);
            }
        }
        // Bitten buildings get their new shape first; one that is also coming down just goes.
        for (object, shape) in std::mem::take(&mut self.replacements) {
            if self.removals.contains(&object) {
                continue;
            }
            let Some(&old) = self.handles.get(&object) else { continue };
            // A building with nothing left is not a collider at all.
            let Some(shape) = shape else {
                self.removals.push(object);
                continue;
            };
            self.mark_changed(old);
            self.objects.remove(&old);
            let groups = self.colliders.get(old).map(Collider::collision_groups).unwrap_or_default();
            self.colliders.remove(old, &mut self.islands, &mut self.bodies, &mut self.soft_bodies, false);
            let handle = self.colliders.insert(ColliderBuilder::new(shape).collision_groups(groups).build());
            self.objects.insert(handle, object);
            self.handles.insert(object, handle);
        }
        for object in std::mem::take(&mut self.removals) {
            if let Some(handle) = self.handles.remove(&object) {
                self.mark_changed(handle);
                self.objects.remove(&handle);
                self.colliders.remove(handle, &mut self.islands, &mut self.bodies, &mut self.soft_bodies, false);
            }
        }
        for (object, collider) in std::mem::take(&mut self.restorations) {
            if let Some(old) = self.handles.remove(&object) {
                self.mark_changed(old);
                self.objects.remove(&old);
                self.colliders.remove(old, &mut self.islands, &mut self.bodies, &mut self.soft_bodies, false);
            }
            let handle = self.colliders.insert(collider);
            self.mark_changed(handle);
            self.objects.insert(handle, object);
            self.handles.insert(object, handle);
        }
        if self.cars.is_empty() {
            self.step_pipeline();
            return true;
        }
        false
    }

    /// Advances every car and the rigid-body world by one tick.
    pub fn step_cars(&mut self, dt: f32) {
        self.apply_removals();
        let waves = shared::waves::time(self.tick);
        let wind = shared::wind::wind(self.tick);
        // The air a helicopter flies through, m/s.
        let breeze = Vector::new(wind[0], 0.0, wind[1]) * (shared::wind::speed(self.tick) * self.breeze);
        self.tick = self.tick.wrapping_add(1);
        if self.cars.is_empty() {
            return;
        }
        // The ground under each flier and plane, which their ceilings are measured from.
        let mut floors: std::collections::HashMap<u32, f32> = Default::default();
        let mut over = std::mem::take(&mut self.fliers_over);
        over.retain(|id, _| self.cars.contains_key(id));
        for (&id, car) in self.cars.iter().filter(|(_, car)| matches!(car.spec.lift, Lift::Rotor | Lift::Drone | Lift::Loiter(_) | Lift::Missile(_) | Lift::Fighter(_) | Lift::Wing) || car.tank.is_some()) {
            let Some(at) = self.bodies.get(car.body).map(|body| body.translation()) else { continue };
            let below = over.get(&id).and_then(|&ground| Some((ground, self.height_on(ground, at)?))).or_else(|| self.terrain_at(at));
            floors.insert(id, below.map_or(0.0, |(_, height)| height));
            match below {
                Some((ground, _)) => over.insert(id, ground),
                None => over.remove(&id),
            };
        }
        self.fliers_over = over;
        let floor = |id: &u32| floors.get(id).copied().unwrap_or(0.0);
        for (id, car) in self.cars.iter_mut().filter(|(_, car)| matches!(car.spec.lift, Lift::Rotor | Lift::Drone | Lift::Loiter(_) | Lift::Missile(_) | Lift::Fighter(_))) {
            if let Some(body) = self.bodies.get_mut(car.body) {
                // Forces persist from step to step until reset.
                body.reset_forces(false);
                // A rotor flies whether or not its engine runs: it spins down, or autorotates.
                if let Some(rotor) = &car.spec.rotor {
                    body.reset_torques(false);
                    let rpm = car.tank.get_or_insert(0.0);
                    // Let go of with someone still aboard, it flies itself into a hover.
                    let controls = match car.hold.as_mut() {
                        Some(hold) if car.flight.hover => hover_hold(body, rotor, car.condition.tail, hold),
                        _ => car.flight,
                    };
                    car.firing = fly(body, rotor, car.spec.half_extents, controls, car.condition.power, car.condition.tail, rpm, breeze, floor(id), dt);
                    continue;
                }
                // Unpowered, or with its engine shot dead, it falls. A fighter's throttle shuts with nobody
                // at it, so it does not fly off when someone climbs back in.
                if !car.flight.powered || car.condition.power == 0.0 {
                    if let (Lift::Fighter(_), false, Some(throttle)) = (car.spec.lift, car.flight.powered, car.tank.as_mut()) {
                        *throttle = 0.0;
                    }
                    continue;
                }
                if let (Lift::Fighter(fighter), Some(throttle)) = (car.spec.lift, car.tank.as_mut()) {
                    // It stands on the lowest of its hull and its panels.
                    let stand = car.spec.solids.iter().filter_map(|solid| match (solid.role, solid.shape) {
                        (Role::Wings, Shape::Cuboid(half)) => Some(half[1] - solid.at[1]),
                        _ => None,
                    }).fold(car.spec.half_extents[1], f32::max);
                    fly_fighter(body, fighter, car.flight, car.condition.lift, throttle, stand, floor(id), dt);
                } else if car.spec.lift == Lift::Drone {
                    fly_drone(body, car.flight, floor(id), dt);
                } else if let Lift::Loiter(flight) | Lift::Missile(flight) = car.spec.lift {
                    glide(body, flight, car.flight, floor(id), dt);
                }
            }
        }
        // A walker's feet: how far below each hip the ground is.
        let mut stances = Vec::new();
        for (&id, car) in &self.cars {
            let Some(gait) = car.spec.gait.as_ref().filter(|_| car.spec.lift == Lift::Walker) else { continue };
            let Some(body) = self.bodies.get(car.body) else { continue };
            let [_, hy, _] = car.spec.half_extents;
            // Nobody stands on a limb, their own or another giant's.
            let solid = |_: ColliderHandle, collider: &Collider| !limbs::is_limb(collider);
            let filter = QueryFilter::default().exclude_rigid_body(car.body).groups(super::vehicle_groups(false)).predicate(&solid);
            let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.bodies, &self.colliders, filter);
            let feet = [-1.0, 1.0].map(|side| {
                let hip = body.translation() + *body.rotation() * Vector::new(side * gait.foot_half, -hy, 0.0);
                queries.cast_ray(&Ray::new(hip, Vector::new(0.0, -1.0, 0.0)), gait.leg_length, true).map(|(_, distance)| distance)
            });
            stances.push((id, feet, gait, car.limbs.as_ref().and_then(|limbs| limbs.planted())));
        }
        for (id, feet, gait, planted) in stances {
            let Some(car) = self.cars.get_mut(&id) else { continue };
            let Some(body) = self.bodies.get_mut(car.body) else { continue };
            // A wreck (no health, which is exactly half power) has let go, and so has one with a leg shot away.
            let standing = car.condition.power > 0.5 && car.condition.shed == [false; 2];
            walk(body, car.spec, gait, car.flight, standing, feet, planted);
            // A hen's wings, after the legs, which reset the forces.
            if let Some(stamina) = &mut car.tank {
                let grounded = feet.iter().any(|reach| reach.is_some_and(|distance| distance < gait.leg_length));
                car.firing = match &gait.jets {
                    // A giant is on the ground while its own feet are.
                    Some(jets) => {
                        let grounded = planted.map_or(grounded, |planted| planted.weight[0] + planted.weight[1] > 0.0);
                        jet(body, gait, jets, car.flight, stamina, car.spec.tank.unwrap_or(1.0), standing, grounded, floor(&id), dt)
                    }
                    None => flap(body, car.flight, stamina, standing, grounded, dt),
                };
            }
        }
        // A submarine floats on the surface or holds whatever depth its captain takes it to.
        for car in self.cars.values().filter(|car| car.spec.lift == Lift::Dive) {
            let Some(body) = self.bodies.get_mut(car.body) else { continue };
            let water = water_under(&self.waters, waves, body, car.spec);
            dive(body, car.spec, car.flight, car.condition, water.as_ref(), dt);
        }
        // A boat floats, and its waterjets drive it while there is enough water under its keel.
        for car in self.cars.values_mut().filter(|car| matches!(car.spec.lift, Lift::Boat(_))) {
            let Some(body) = self.bodies.get_mut(car.body) else { continue };
            let water = water_under(&self.waters, waves, body, car.spec);
            let push = boosted(car.spec, car.flight, car.tank);
            boat(body, car.spec, car.flight, car.condition, push, water.as_ref(), dt);
            if let Some(tank) = car.tank.as_mut().filter(|_| car.spec.boost.is_some()) {
                car.firing = boost(car.flight, tank, dt);
            }
        }
        for car in self.cars.values_mut().filter(|car| car.spec.lift.wheeled() && !car.rails) {
            // Wheel rays must not hit their own chassis, nor what the hull goes through: a fence, a tombstone, and
            // for a heavy one the trees and walls.
            let own: Vec<RigidBodyHandle> = car.bodies().collect();
            let others = |_: ColliderHandle, collider: &Collider| collider.parent().is_none_or(|body| !own.contains(&body));
            let filter = QueryFilter::default().predicate(&others).groups(super::vehicle_groups(car.heavy));
            let controllers = std::iter::once(&mut car.controller).chain(car.rear.as_mut().map(|rear| &mut rear.controller));
            for controller in controllers {
                // What its wheels may meet is looked up once for all of them: a tank has fourteen, and the whole world is a big
                // place to look in for each.
                let near: Vec<(u32, Aabb)> = {
                    let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.bodies, &self.colliders, filter);
                    let Some(region) = self.bodies.get(controller.chassis).map(|chassis| wheels_reach(controller, chassis.position())) else { continue };
                    let meets = |leaf: &u32| queries.colliders.get_unknown_gen(*leaf).is_some_and(|(collider, handle)| queries.filter.test(queries.bodies, handle, collider));
                    queries.bvh.leaves(|node| node.aabb().intersects(&region)).filter(meets).filter_map(|leaf| Some((leaf, queries.bvh.leaf_node(leaf)?.aabb()))).collect()
                };
                for &(leaf, aabb) in &near {
                    self.wheels_near.insert(aabb, leaf);
                }
                let queries = self.broad_phase.as_query_pipeline_mut(self.narrow_phase.query_dispatcher(), &mut self.bodies, &mut self.colliders, QueryFilter::default());
                controller.update_vehicle(dt, QueryPipelineMut { bvh: &self.wheels_near, ..queries });
                for (leaf, _) in near {
                    self.wheels_near.remove(leaf);
                }
                // One at rest sleeps, and does not move, but its springs still push up on it each tick: piled up as speed,
                // that would throw it off the ground as soon as anything woke it, the higher the softer they are.
                if let Some(chassis) = self.bodies.get_mut(controller.chassis).filter(|chassis| chassis.is_sleeping()) {
                    chassis.set_linvel(Vector::ZERO, false);
                    chassis.set_angvel(Default::default(), false);
                }
            }
            if car.spec.roll > 0.0 {
                restore_roll(car, &mut self.bodies);
            }
        }
        // A car is pressed down or tilted in the air. A tank turns on the spot, but only while some
        // track is on the ground. The wheels' side grip fights any spin every tick, so the rate is
        // kept here and written back each time.
        for (id, car) in self.cars.iter_mut().filter(|(_, car)| car.spec.lift.wheeled() && !car.rails) {
            let mut grounded = car.controller.wheels().iter().any(|wheel| wheel.raycast_info().is_in_contact);
            let Some(body) = self.bodies.get_mut(car.body) else { continue };
            if let Some(airframe) = car.spec.airframe.as_ref().filter(|_| car.spec.lift == Lift::Wing) {
                body.reset_forces(false);
                // A seaplane's pontoons carry it on open water, which is as good as being on the ground.
                if let Some(floats) = &airframe.floats
                    && let Some(water) = water_under(&self.waters, waves, body, car.spec)
                {
                    grounded |= float(body, airframe, floats, car.flight, car.condition, &water, dt);
                }
                let at = body.translation();
                let edge = self.edge.near([at.x, at.z], PLANE_EDGE_MARGIN);
                let held = feet(car, body.linvel().dot(*body.rotation() * Vector::new(0.0, 0.0, -1.0)));
                wing(body, airframe, car.flight, car.condition.power, car.condition.lift, grounded, held, edge, floor(id), dt);
                continue;
            }
            // Open water holds it up while it skims, which is as good as being on the ground. A hull that
            // floats is held by the water too, not flying, so it gets no air control there: its throttle
            // would lift its nose.
            let mut floating = false;
            if let Some(water) = water_under(&self.waters, waves, body, car.spec) {
                floating = car.spec.swim.is_some() && !car.condition.wrecked;
                let boost = boosted(car.spec, car.flight, car.tank);
                grounded |= wade(body, car.spec, car.flight, car.steer, car.condition, boost, &water, dt);
            }
            if let Some(rear) = &car.rear {
                grounded |= rear.grounded();
                if let Some(behind) = self.bodies.get_mut(rear.body)
                    && let Some(water) = water_under(&self.waters, waves, behind, rear.rear.spec)
                {
                    let boost = boosted(car.spec, car.flight, car.tank);
                    grounded |= wade(behind, rear.rear.spec, car.flight, 0.0, car.condition, boost, &water, dt);
                }
            }
            let Some(body) = self.bodies.get_mut(car.body) else { continue };
            // A sled has no downforce to hold it down over a crest, and steers itself in the air.
            if let Some(runners) = &car.spec.runners {
                on_runners(body, runners, car.air, grounded, dt);
            } else if car.spec.steer_lock > 0.0 && !floating {
                assist(body, car.air, grounded, dt);
            }
            let speed = body.linvel().dot(*body.rotation() * Vector::new(0.0, 0.0, -1.0));
            if car.spec.slide > 0.0 && grounded && turned(car.spec, car.steer, speed) < SLIDE_STEER {
                let mut spin = body.angvel();
                spin.y *= (-SLIDE_CATCH * dt).exp();
                body.set_angvel(spin, true);
            }
            if let Some(tank) = &mut car.tank {
                if car.spec.boost.is_some() {
                    car.firing = boost(car.flight, tank, dt);
                } else {
                    body.reset_forces(false);
                    car.firing = thrust(body, car.flight, tank, grounded, floor(id), dt);
                }
            }
            // One built of two bends, on the ground or afloat.
            if car.rear.is_some() {
                rear::bend(car, &mut self.bodies, grounded || floating, dt);
                continue;
            }
            // A tracked hull on the ground holds whatever turn its driver asks for, none included: its
            // tracks keep it from swinging round downhill on a side slope. Anything else is left alone
            // when not turned.
            if !grounded || (car.turn == 0.0 && !car.spec.tracked()) {
                car.spin = 0.0;
                continue;
            }
            car.spin += (car.turn - car.spin).clamp(-TURN_ACCEL * dt, TURN_ACCEL * dt);
            let mut spin = body.angvel();
            // Clockwise seen from above is a negative rotation about +Y.
            spin.y = -car.spin;
            body.set_angvel(spin, true);
        }
        self.step_limbs(dt);
        self.canopies(dt);
        self.step_pipeline();
        self.carry();
    }

    /// Every `(car, tree)` and `(car, piece of wall)` pair in contact after the last step: what a car
    /// has driven into that can be knocked down.
    pub fn car_tree_contacts(&self) -> Vec<(u32, Obj)> {
        let mut found = Vec::new();
        for (&id, car) in &self.cars {
            for &handle in std::iter::once(&car.collider).chain(&car.extra).chain(car.rear.as_ref().map(|rear| &rear.collider)) {
                for pair in self.narrow_phase.contact_pairs_with(handle) {
                    if !pair.has_any_active_contact() {
                        continue;
                    }
                    let other = if pair.collider1 == handle { pair.collider2 } else { pair.collider1 };
                    if let Some(object @ (Obj::Tree(_) | Obj::Line(_))) = self.objects.get(&other).copied() {
                        found.push((id, object));
                    }
                }
            }
        }
        found
    }

    /// Every contact of a vehicle's solids with anything after the last step, with how hard it pushed.
    pub fn car_impacts(&self) -> Vec<CarImpact> {
        let mut found = Vec::new();
        for (&id, car) in &self.cars {
            // Each solid with the body it is on and where that body is in the vehicle's frame, straight.
            let own = std::iter::once(&car.collider).chain(&car.extra).map(|&handle| (handle, car.body, Vector::ZERO));
            let behind = car.rear.as_ref().map(|rear| (rear.collider, rear.body, Vector::from(rear.rear.at)));
            for (handle, body, at) in own.chain(behind) {
                let (Some(collider), Some(body)) = (self.colliders.get(handle), self.bodies.get(body)) else { continue };
                // A contact point is in the collider's frame, which for the turret is off the body's.
                let offset = collider.position_wrt_parent().copied().unwrap_or(Pose::IDENTITY);
                for pair in self.narrow_phase.contact_pairs_with(handle) {
                    if !pair.has_any_active_contact() {
                        continue;
                    }
                    // The middle of the touching points: a flat hit lands mid-face, not on a corner.
                    let ours = pair.collider1 == handle;
                    let other = if ours { pair.collider2 } else { pair.collider1 };
                    let (mut sum, mut count) = (Vector::ZERO, 0.0);
                    for manifold in pair.manifolds() {
                        for contact in manifold.points.iter().filter(|contact| contact.dist < 0.02) {
                            sum += if ours { contact.local_p1 } else { contact.local_p2 };
                            count += 1.0;
                        }
                    }
                    if count == 0.0 {
                        continue;
                    }
                    let local = offset * (sum / count);
                    let forward = body.rotation() * Vector::new(0.0, 0.0, -1.0);
                    // A manifold's normal points from the pair's first collider to its second, so the
                    // push on the first is against it.
                    let push = if ours { -pair.total_impulse() } else { pair.total_impulse() };
                    let lift = push.dot(body.rotation() * Vector::Y).max(0.0) / body.mass();
                    let other_car = self.cars.iter().find(|(_, car)| car.owns(other)).map(|(&other, _)| other);
                    found.push(CarImpact {
                        car: id,
                        other_car,
                        object: self.objects.get(&other).copied(),
                        construct: self.construct_chunks.contains_key(&other),
                        local: (local + at).into(),
                        point: (body.position() * local).into(),
                        dv: pair.total_impulse_magnitude() / body.mass(),
                        stopped: pair.total_impulse().dot(forward).abs() / body.mass(),
                        lift,
                        ground: self.colliders.get(other).is_some_and(|collider| collider.shape().as_heightfield().is_some()),
                    });
                }
            }
        }
        found
    }

    /// The car, if any, overlapping a standing character capsule centred at `position`.
    pub fn car_hit(&self, position: [f32; 3]) -> Option<CarHit> {
        self.car_touching(position)
    }

    /// The car, if any, overlapping an upright capsule centred at `centre`: what a creature that is
    /// not a soldier is run down by.
    pub fn car_hit_capsule(&self, centre: [f32; 3], half_height: f32, radius: f32) -> Option<CarHit> {
        self.car_touching_shape(centre, SharedShape::capsule_y(half_height, radius).as_ref())
    }

    /// The car, if any, that a character centred at `position` is standing on.
    pub fn car_under(&self, position: [f32; 3]) -> Option<CarHit> {
        self.car_touching([position[0], position[1] - RIDE_PROBE, position[2]])
    }

    fn car_touching(&self, position: [f32; 3]) -> Option<CarHit> {
        self.car_touching_shape(position, self.character_shape.shape())
    }

    fn car_touching_shape(&self, position: [f32; 3], shape: &dyn rapier3d::geometry::Shape) -> Option<CarHit> {
        let queries = self.broad_phase.as_query_pipeline(
            self.narrow_phase.query_dispatcher(),
            &self.bodies,
            &self.colliders,
            QueryFilter::only_dynamic(),
        );
        let (hit, _) = queries.intersect_shape(Pose::from_translation(Vector::from(position)), shape).next()?;
        let (&id, car) = self.cars.iter().find(|(_, car)| car.owns(hit))?;
        // The rear car of one built of two goes its own way in a turn.
        let body = self.bodies.get(car.rear.as_ref().filter(|rear| rear.collider == hit).map_or(car.body, |rear| rear.body))?;
        Some(CarHit { car: id, position: body.translation().into(), velocity: body.linvel().into() })
    }

    /// How high vehicle `id`'s middle is over the terrain under it, metres.
    pub fn car_height(&self, id: u32) -> Option<f32> {
        let at = self.bodies.get(self.cars.get(&id)?.body)?.translation();
        Some(at.y - self.terrain_below(at))
    }

    /// Height of the terrain under `at`, metres: what fliers' ceilings are measured from. Buildings
    /// and bridges do not count, so a helicopter holds its height over the rooftops. 0 on a flat
    /// world, and where the tile under `at` has not streamed in.
    fn terrain_below(&self, at: Vector) -> f32 {
        self.terrain_at(at).map_or(0.0, |(_, height)| height)
    }

    /// The same, and which piece of the terrain it is on.
    fn terrain_at(&self, at: Vector) -> Option<(ColliderHandle, f32)> {
        let terrain = |_: ColliderHandle, collider: &Collider| collider.shape().as_heightfield().is_some();
        let filter = QueryFilter::only_fixed().predicate(&terrain);
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.bodies, &self.colliders, filter);
        // From above the highest ground any world may have, so a flier sunk into a hill still finds it.
        let ray = Ray::new(Vector::new(at.x, TERRAIN_TOP, at.z), Vector::new(0.0, -1.0, 0.0));
        queries.cast_ray(&ray, TERRAIN_TOP + RAY_FLOOR, true).map(|(ground, distance)| (ground, TERRAIN_TOP - distance))
    }

    /// The height of the piece `ground` of the terrain under `at`, if it is still there and goes under it.
    fn height_on(&self, ground: ColliderHandle, at: Vector) -> Option<f32> {
        let ground = self.colliders.get(ground)?;
        let ray = Ray::new(Vector::new(at.x, TERRAIN_TOP, at.z), Vector::new(0.0, -1.0, 0.0));
        ground.shape().cast_ray(ground.position(), &ray, TERRAIN_TOP + RAY_FLOOR, true).map(|distance| TERRAIN_TOP - distance)
    }

    /// How far a ray from `origin` along the unit vector `dir` travels before it hits the world or a
    /// vehicle other than `ignore`, up to `max`. `None` when it reaches `max` clear.
    pub fn cast_ray(&self, origin: [f32; 3], dir: [f32; 3], max: f32, ignore: u32) -> Option<f32> {
        self.cast_ray_hit(origin, dir, max, ignore).map(|(distance, _)| distance)
    }

    /// Like [`Self::cast_ray`], and also says which vehicle it hit, if it was a vehicle and not the world.
    ///
    /// A vehicle shot at its hit shapes (the Titan) is met where they are, its limbs bent as they are
    /// drawn, and not at its hull or its other solids.
    pub fn cast_ray_hit(&self, origin: [f32; 3], dir: [f32; 3], max: f32, ignore: u32) -> Option<(f32, Option<u32>)> {
        let mut filter = QueryFilter::default().groups(super::past_fences());
        // Rays pass through the colliders of the hulls that are shot at their hit shapes, for those to be met instead.
        // A vehicle's own fists and feet are bodies of their own: a round from the gun beside its fist
        // may leave through them.
        let limbs = self.cars.get(&ignore).and_then(|car| car.limbs.as_ref());
        // The rear car of the vehicle left out is left out with it.
        let rear = self.cars.get(&ignore).map(|car| car.rear.as_ref().map(|rear| rear.body)).unwrap_or_else(|| self.obstacles.get(&ignore)?.rear.map(|(_, body)| body));
        let passable = |handle: ColliderHandle, collider: &Collider| {
            let parent = collider.parent();
            parent.is_none_or(|parent| !self.shot_at_hits.values().any(|&body| body == parent) && rear != Some(parent)) && limbs.is_none_or(|limbs| !limbs.owns(handle))
        };
        // The vehicle left out is the one simulated here, or one this client only holds where the
        // server has it, as an obstacle: the one its player rides and does not drive.
        if let Some(body) = self.cars.get(&ignore).map(|car| car.body).or_else(|| self.obstacles.get(&ignore).map(|obstacle| obstacle.body)) {
            filter = filter.exclude_rigid_body(body);
        }
        if !self.shot_at_hits.is_empty() || limbs.is_some() || rear.is_some() {
            filter = filter.predicate(&passable);
        }
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.bodies, &self.colliders, filter);
        let ray = Ray::new(Vector::from(origin), Vector::from(dir));
        let mut nearest = queries.cast_ray(&ray, max, true).map(|(collider, distance)| (distance, self.cars.iter().find(|(_, car)| car.owns(collider)).map(|(&id, _)| id)));
        for (&id, car) in self.shot_at_hits.keys().filter(|&&id| id != ignore).filter_map(|id| self.cars.get_key_value(id)) {
            let reach = nearest.map_or(max, |(distance, _)| distance);
            if let Some((hit, _)) = self.cast_hits(car, &ray, reach, false) {
                nearest = Some((hit.time_of_impact, Some(id)));
            }
        }
        nearest
    }

    /// What a round from `origin` along the unit `dir` meets first within `max`, other than vehicle
    /// `ignore` (the one it is fired from): as [`Self::cast_ray_hit`], and also the solids only rounds
    /// meet (`Role::Shot`: a car's cabin over its hull box). A round that starts inside one of those
    /// goes out through it.
    pub fn cast_round(&self, origin: [f32; 3], dir: [f32; 3], max: f32, ignore: u32) -> Option<(f32, Option<u32>)> {
        let mut nearest = self.cast_ray_hit(origin, dir, max, ignore);
        let ray = Ray::new(Vector::from(origin), Vector::from(dir));
        for (&id, car) in self.cars.iter().filter(|&(&id, car)| id != ignore && !car.shots.is_empty()) {
            let reach = nearest.map_or(max, |(distance, _)| distance);
            if let Some((hit, _)) = self.cast_shots(car, &ray, reach) {
                nearest = Some((hit.time_of_impact, Some(id)));
            }
        }
        nearest
    }

    /// Where `ray` first meets, within `max`, one of `car`'s solids only rounds meet as well as its hull
    /// (`Role::Shot`), and which of its kind's `spec.solids` that is. One the ray starts inside is not
    /// met. The normal is in the world.
    fn cast_shots(&self, car: &Car, ray: &Ray, max: f32) -> Option<(RayIntersection, u8)> {
        let pose = *self.bodies.get(car.body)?.position();
        // How near the ray passes the hull's middle.
        let closest = (pose.translation - ray.origin).dot(ray.dir).clamp(0.0, max);
        let off = (ray.origin + ray.dir * closest - pose.translation).length();
        let mut nearest: Option<(RayIntersection, u8)> = None;
        for solid in car.shots.iter().filter(|solid| off <= solid.reach) {
            let at = pose * solid.at;
            if solid.shape.contains_point(&at, ray.origin) {
                continue;
            }
            let reach = nearest.map_or(max, |(hit, _)| hit.time_of_impact);
            if let Some(hit) = solid.shape.cast_ray_and_get_normal(&at, ray, reach, true) {
                nearest = Some((hit, solid.index));
            }
        }
        nearest
    }

    /// Where `ray` first meets, within `max`, the hit shapes of `car` (one shot at them): its torso's
    /// `Role::Hit` solids and its limbs' bones, and with `fists_and_feet` its fists and feet too, which
    /// are colliders of their own that a query of the world meets anyway. The normal is in the world, and
    /// with it the index in `spec.solids` of the `Role::Hit` solid met, `None` for a bone, fist or foot.
    fn cast_hits(&self, car: &Car, ray: &Ray, max: f32, fists_and_feet: bool) -> Option<(RayIntersection, Option<u8>)> {
        let pose = *self.bodies.get(car.body)?.position();
        // Nowhere near it.
        let to = pose.translation - ray.origin;
        let closest = to.dot(ray.dir).clamp(0.0, max);
        if (ray.origin + ray.dir * closest - pose.translation).length() > HIT_REACH {
            return None;
        }
        let mut nearest: Option<(RayIntersection, Option<u8>)> = None;
        let mut take = |hit: Option<RayIntersection>, solid: Option<u8>| {
            if let Some(hit) = hit.filter(|hit| nearest.is_none_or(|(nearest, _)| hit.time_of_impact < nearest.time_of_impact)) {
                nearest = Some((hit, solid));
            }
        };
        // What has come off with a part is not there to meet.
        for hit in car.hits.iter().filter(|hit| hit.side.is_none_or(|side| !car.condition.shed[side])) {
            take(hit.shape.cast_ray_and_get_normal(&(pose * Pose::from_translation(hit.at)), ray, max, true), Some(hit.index));
        }
        for (from, to, radius) in self.bones(car) {
            take(Capsule::new(from, to, radius).cast_local_ray_and_get_normal(ray, max, true), None);
        }
        if fists_and_feet && let Some(limbs) = &car.limbs {
            for collider in limbs.colliders().filter_map(|handle| self.colliders.get(handle)) {
                take(collider.shape().cast_ray_and_get_normal(collider.position(), ray, max, true), None);
            }
        }
        nearest
    }

    /// Where a ray from `origin` along the unit `dir` meets vehicle `id`'s own solids within `max`, for armor
    /// to judge: how far, which solid it was (`None` for the hull), and the surface normal and the point in
    /// the vehicle's frame. A ray that starts inside a solid has a zero normal. The solids only rounds
    /// meet as well as the hull (a car's cabin) count, unless the ray starts inside one.
    ///
    /// A vehicle with hit shapes (the Titan, the helicopter) is met only at them, at its limbs' bones and
    /// at its fists and feet, never at its hull or its other solids. The solid is the hit shape's own
    /// index in `spec.solids`, so a plate can be on one (the helicopter's canopies), and `None` for a bone,
    /// a fist or a foot. A point on a limb is given in the hull frame too, where the limb is now.
    pub fn armor_strike(&self, origin: [f32; 3], dir: [f32; 3], max: f32, id: u32) -> Option<Strike> {
        let car = self.cars.get(&id)?;
        let body = self.bodies.get(car.body)?;
        if car.shot_at_hits() {
            let ray = Ray::new(Vector::from(origin), Vector::from(dir));
            let (hit, solid) = self.cast_hits(car, &ray, max, true)?;
            let to_local = body.rotation().inverse();
            let point = ray.point_at(hit.time_of_impact);
            return Some(Strike { distance: hit.time_of_impact, solid, normal: (to_local * hit.normal).into(), point: (to_local * (point - body.translation())).into() });
        }
        let mine = |handle: ColliderHandle, _: &Collider| car.owns(handle);
        let filter = QueryFilter::default().predicate(&mine);
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.bodies, &self.colliders, filter);
        let ray = Ray::new(Vector::from(origin), Vector::from(dir));
        let met = queries.cast_ray_and_get_normal(&ray, max, true);
        // On the rear car of one built of two, the point is that car's own, given with the vehicle straight.
        if let (Some(rear), Some((collider, hit))) = (&car.rear, &met)
            && rear.collider == *collider
        {
            let to_local = self.bodies.get(rear.body)?.position().inverse();
            let point = to_local * ray.point_at(hit.time_of_impact) + Vector::from(rear.rear.at);
            return Some(Strike { distance: hit.time_of_impact, solid: None, normal: (to_local.rotation * hit.normal).into(), point: point.into() });
        }
        let solid_hit = met.map(|(collider, hit)| (hit, car.extra.iter().position(|&handle| handle == collider).and_then(|index| solid_index(car.spec, index))));
        // A solid only rounds meet (a car's cabin), if it is nearer than the hull and the others.
        let reach = solid_hit.map_or(max, |(hit, _)| hit.time_of_impact);
        let (hit, solid) = self.cast_shots(car, &ray, reach).map(|(hit, index)| (hit, Some(index))).or(solid_hit)?;
        let to_local = body.rotation().inverse();
        let point = Vector::from(origin) + Vector::from(dir) * hit.time_of_impact;
        let mut normal = to_local * hit.normal;
        // A hull's swept underside stands in for the upright bumper and sill it is cut from, so a round
        // that meets it is judged as meeting that end square on, as it was on the box.
        if solid.is_none() && car.spec.sweep > 0.0 && normal.y < -0.1 && normal.z.abs() > 0.1 {
            normal = Vector::new(0.0, 0.0, normal.z.signum());
        }
        Some(Strike { distance: hit.time_of_impact, solid, normal: normal.into(), point: (to_local * (point - body.translation())).into() })
    }

    /// How far a ray travels before it hits the world, and which building or tree that was, if it
    /// was one. Vehicles are not ignored. It goes through a fence, as a round does.
    pub fn cast_ray_object(&self, origin: [f32; 3], dir: [f32; 3], max: f32) -> Option<(f32, Option<super::Obj>)> {
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.bodies, &self.colliders, QueryFilter::default().groups(super::past_fences()));
        let ray = Ray::new(Vector::from(origin), Vector::from(dir));
        let (collider, distance) = queries.cast_ray(&ray, max, true)?;
        Some((distance, self.object_of(collider)))
    }

    /// Whether a ray from `origin` along the unit `dir` meets a chunk of placed cubes first, within `max`.
    pub fn ray_meets_construct(&self, origin: [f32; 3], dir: [f32; 3], max: f32) -> bool {
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.bodies, &self.colliders, QueryFilter::default().groups(super::past_fences()));
        let ray = Ray::new(Vector::from(origin), Vector::from(dir));
        queries.cast_ray(&ray, max, true).is_some_and(|(collider, _)| self.is_construct(collider))
    }

    /// How far a ray travels before it meets the world or a vehicle, and the surface normal there.
    pub fn cast_ray_normal(&self, origin: [f32; 3], dir: [f32; 3], max: f32) -> Option<(f32, [f32; 3])> {
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.bodies, &self.colliders, QueryFilter::default().groups(super::past_fences()));
        let ray = Ray::new(Vector::from(origin), Vector::from(dir));
        let (_, hit) = queries.cast_ray_and_get_normal(&ray, max, true)?;
        Some((hit.time_of_impact, hit.normal.into()))
    }

    /// Changes vehicle `id`'s velocity by `delta` m/s at once, as a gun's recoil does.
    pub fn kick_car(&mut self, id: u32, delta: [f32; 3]) {
        let Some(car) = self.cars.get(&id) else { return };
        for handle in car.bodies() {
            if let Some(body) = self.bodies.get_mut(handle) {
                body.apply_impulse(Vector::from(delta) * body.mass(), true);
            }
        }
    }

    /// Adds `spin` rad/s to vehicle `id`'s angular velocity, given in its own frame (+X right,
    /// +Z back), so a wreck can be sent end over end or onto its side.
    pub fn spin_car(&mut self, id: u32, spin: [f32; 3]) {
        let Some(car) = self.cars.get(&id) else { return };
        let Some(world) = self.bodies.get(car.body).map(|body| *body.rotation() * Vector::from(spin)) else { return };
        for handle in car.bodies() {
            if let Some(body) = self.bodies.get_mut(handle) {
                let now = body.angvel();
                body.set_angvel(now + world, true);
            }
        }
    }

    /// Shoves every vehicle within `radius` of `point` away from it, harder the closer it is, but for
    /// `spare`, which made the blast and does not feel it. Returns each one it reached with how close it
    /// was: 1 at the point, 0 at the edge.
    pub fn blast_cars(&mut self, point: [f32; 3], radius: f32, spare: Option<u32>) -> Vec<(u32, f32)> {
        let point = Vector::from(point);
        let mut reached = Vec::new();
        for (&id, car) in &self.cars {
            if Some(id) == spare {
                continue;
            }
            // Each car of one built of two is shoved for itself, and the vehicle was as close as the closer.
            let mut closest = 0.0f32;
            for handle in car.bodies() {
                let Some(body) = self.bodies.get_mut(handle) else { continue };
                let away = body.translation() - point;
                let distance = away.length();
                if distance >= radius {
                    continue;
                }
                let falloff = 1.0 - distance / radius;
                let direction = (away / distance.max(1e-3) + Vector::new(0.0, 0.4, 0.0)).normalize();
                let share = car.spec.gait.map_or(1.0, |gait| gait.blast_share);
                let impulse = direction * falloff * BLAST_VELOCITY * body.mass() * share;
                if let Some(gait) = car.spec.gait.as_ref().filter(|_| car.spec.lift == Lift::Walker) {
                    // A tall hull catches it high up, which tips it as much as it pushes it.
                    let shoulders = body.translation() + *body.rotation() * Vector::new(0.0, gait.blast_lever, 0.0);
                    body.apply_impulse_at_point(impulse, shoulders, true);
                } else {
                    body.apply_impulse(impulse, true);
                }
                closest = closest.max(falloff);
            }
            if closest > 0.0 {
                reached.push((id, closest));
            }
        }
        reached
    }

    /// Gives vehicle `id` the knock of a round that struck it at `point` (world) going along `dir`: a
    /// change of `dv` m/s to the whole of it, pushed at that point, so that it turns it as well, a hit
    /// high on a tall hull rocking it. A legged kind is shoved by its gait's `blast_share` of the push
    /// and turned by its `hit_share` of the turn: a giant rocks where it stands rather than sliding. A
    /// round that struck a leg turns it as if at the hip, and one on its feet is not twisted round
    /// (`rocking`).
    pub fn strike_car(&mut self, id: u32, dir: [f32; 3], point: [f32; 3], dv: f32) {
        let Some(car) = self.cars.get(&id) else { return };
        let (gait, planted) = (car.spec.gait, car.limbs.as_ref().is_some_and(limbs::Limbs::standing));
        let car_rotor = car.spec.rotor.is_some();
        let half = Vector::from(car.spec.half_extents);
        let struck = self.struck(id, car, point);
        let Some(body) = self.bodies.get_mut(struck) else { return };
        let impulse = Vector::from(dir).normalize_or_zero() * (dv * body.mass());
        match gait {
            Some(gait) => {
                body.apply_impulse(impulse * gait.blast_share, true);
                body.apply_torque_impulse(rocking(body, half, planted, point, impulse) * gait.hit_share, true);
            }
            // A helicopter hangs from its rotor, and a hit swings it about much more than its mass alone would.
            None if car_rotor => {
                body.apply_impulse(impulse, true);
                let arm = Vector::from(point) - body.center_of_mass();
                body.apply_torque_impulse(arm.cross(impulse) * HELI_HIT_ROCK, true);
            }
            None => body.apply_impulse_at_point(impulse, Vector::from(point), true),
        }
    }

    /// Gives giant `id` the blow of another's fist that met it at `point` (world) going along `dir`: a
    /// change of `dv` m/s to the whole of it, which shoves it back a step, and `rock` times the turn of
    /// that push at the point, which rocks it, as a straight to the head does. Struck low it rocks as if struck at
    /// the hip, and on its feet it is not twisted round. Nothing for a kind without a gait.
    pub fn punch_car(&mut self, id: u32, dir: [f32; 3], point: [f32; 3], dv: f32, rock: f32) {
        let Some(car) = self.cars.get(&id) else { return };
        if car.spec.gait.is_none() {
            return;
        }
        let planted = car.limbs.as_ref().is_some_and(limbs::Limbs::standing);
        let half = Vector::from(car.spec.half_extents);
        let Some(body) = self.bodies.get_mut(car.body) else { return };
        let impulse = Vector::from(dir).normalize_or_zero() * (dv * body.mass());
        body.apply_impulse(impulse, true);
        body.apply_torque_impulse(rocking(body, half, planted, point, impulse) * rock, true);
    }

    pub fn car_motion(&self, id: u32) -> Option<CarMotion> {
        let car = self.cars.get(&id)?;
        let body = self.bodies.get(car.body)?;
        Some(CarMotion { linvel: body.linvel().into(), angvel: body.angvel().into(), steer: car.steer, spin: car.spin })
    }

    /// A Sentinel's air tank or a hen's stamina (share of full) and the `THRUST_*` flags of the last step.
    pub fn car_thrust(&self, id: u32) -> Option<(f32, u8)> {
        let car = self.cars.get(&id)?;
        Some((car.tank?, car.firing))
    }

    /// How hard car `id`'s driver works its engine, -1..=1: the throttle, or a helicopter's collective.
    /// What its engine is heard to do; 0 once the controls are let go.
    /// How hard vehicle `id`'s driven tyres are spinning, 0..1: a rear-driven car's, floored.
    pub fn car_wheelspin(&self, id: u32) -> Option<f32> {
        Some(self.cars.get(&id)?.wheelspin)
    }

    /// How vehicle `id`'s tyres turn against the ground, -1..=1: up to 1 its driven tyres spinning
    /// wholly, down to -1 its wheels locked under the brake, 0 rolling (and for anything not on wheels).
    pub fn car_slip(&self, id: u32) -> Option<f32> {
        Some(self.cars.get(&id)?.slip)
    }

    pub fn car_throttle(&self, id: u32) -> Option<f32> {
        let car = self.cars.get(&id)?;
        let controls = car.flight;
        // A fighter's engines run at the throttle its pilot has set.
        if let (Lift::Fighter(_), Some(throttle)) = (car.spec.lift, car.tank) {
            return Some(throttle);
        }
        Some(if car.spec.lift == Lift::Rotor { controls.lift } else { controls.throttle }.clamp(-1.0, 1.0))
    }

    /// Where each wheel's centre is on a vehicle of `kind` at `position`, turned by the quaternion
    /// `rotation`, as its spring would hold it on the static world there: its height in the vehicle's
    /// frame, metres, written into `out`. One for each of `hubs`, a wheel's `[x, z]` in that frame,
    /// hung from the kind's hard points (`Spec::axles` and `track_half` are where the physics hangs
    /// them). A spring only shortens, by up to its travel, and one over nothing hangs at its rest, as
    /// the controller has it. Vehicles under a wheel are not seen, nor the stand-in a client keeps of
    /// each vehicle a snapshot shows (`set_obstacle`), the one being drawn among them. A client draws
    /// each car's wheels on the springs of its drawn pose this way, without their lengths being sent.
    pub fn wheel_heights(&self, kind: u8, position: [f32; 3], rotation: [f32; 4], hubs: impl Iterator<Item = [f32; 2]>, out: &mut [f32]) {
        let spec = spec(kind);
        let [qx, qy, qz, qw] = rotation;
        let turn = Rotation::from_xyzw(qx, qy, qz, qw).normalize();
        let down = turn * Vector::new(0.0, -1.0, 0.0);
        let rest = spec.suspension_rest;
        let stand_ins: Vec<RigidBodyHandle> = self.obstacles.values().flat_map(Obstacle::bodies).collect();
        let ground = |_: ColliderHandle, collider: &Collider| collider.parent().is_none_or(|body| !stand_ins.contains(&body));
        let filter = QueryFilter::exclude_dynamic().groups(super::vehicle_groups(heavy(kind))).predicate(&ground);
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.bodies, &self.colliders, filter);
        for (height, [x, z]) in out.iter_mut().zip(hubs) {
            let hard = Vector::from(position) + turn * Vector::new(x, spec.hard_point(z), z);
            let length = queries.cast_ray(&Ray::new(hard, down), rest + spec.wheel_radius, true).map_or(rest, |(_, hit)| (hit - spec.wheel_radius).clamp(rest - spec.springs.travel, rest));
            *height = spec.hard_point(z) - length;
        }
    }

    /// The vehicles whose middle is within `reach` metres of `at`, `[x, z]`, in id order.
    pub fn cars_within(&self, at: [f32; 2], reach: f32) -> impl Iterator<Item = u32> {
        let near = move |car: &Car| self.bodies.get(car.body).is_some_and(|body| (body.translation().x - at[0]).hypot(body.translation().z - at[1]) <= reach);
        self.cars.iter().filter(move |(_, car)| near(car)).map(|(&id, _)| id)
    }

    /// How near a ray from `origin` along the unit `dir`, `max` metres long, passes the middle of vehicle `id`, metres.
    pub fn car_off_ray(&self, id: u32, origin: [f32; 3], dir: [f32; 3], max: f32) -> Option<f32> {
        let to = self.bodies.get(self.cars.get(&id)?.body)?.translation() - Vector::from(origin);
        let dir = Vector::from(dir);
        Some((dir * to.dot(dir).clamp(0.0, max) - to).length())
    }

    pub fn car_pose(&self, id: u32) -> Option<CarPose> {
        let car = self.cars.get(&id)?;
        let body = self.bodies.get(car.body)?;
        let rotation = *body.rotation();
        let forward = rotation * Vector::new(0.0, 0.0, -1.0);
        let velocity = body.linvel();
        let bend = self.car_bend(id);
        let steer = match bend {
            Some(bend) => (bend.yaw() / bend.rear.bend_at(forward.dot(velocity))).clamp(-1.0, 1.0),
            None if car.spec.steer_lock > 0.0 => car.steer / car.spec.steer_lock,
            None => 0.0,
        };
        Some(CarPose {
            position: body.translation().into(),
            rotation: [rotation.x, rotation.y, rotation.z, rotation.w],
            forward_speed: forward.dot(velocity),
            steer,
            up_y: (rotation * Vector::new(0.0, 1.0, 0.0)).y,
            velocity: velocity.into(),
            bend,
        })
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_hits;

/// Rapier's ray-cast wheels push sideways from a tenth of the way down from the centre of mass to
/// the ground (their private `roll_influence`), so their side grip barely rolls the chassis. This
/// gives back `Spec::roll` of the rest of that leverage, as a twist about the centre of mass.
fn restore_roll(car: &Car, bodies: &mut RigidBodySet) {
    let Some(body) = bodies.get_mut(car.body) else { return };
    let up = *body.rotation() * Vector::new(0.0, 1.0, 0.0);
    let centre = body.center_of_mass();
    let mut twist = Vector::ZERO;
    for wheel in car.controller.wheels() {
        let contact = wheel.raycast_info();
        if !contact.is_in_contact || wheel.side_impulse == 0.0 {
            continue;
        }
        let normal = contact.contact_normal_ws;
        let side = (wheel.axle() - normal * wheel.axle().dot(normal)).normalize_or_zero();
        let below = up * up.dot(contact.contact_point_ws - centre) * (1.0 - RAPIER_ROLL_INFLUENCE);
        twist += below.cross(side * wheel.side_impulse);
    }
    body.apply_torque_impulse(twist * car.spec.roll, true);
}
