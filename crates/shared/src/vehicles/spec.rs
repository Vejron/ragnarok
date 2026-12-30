//! The tuning of a vehicle kind that the physics (`crates/sim`) reads: its chassis, wheels, suspension
//! and what holds it up.

use super::walker::*;

/// What holds a vehicle up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lift {
    /// Its wheels, and nothing else.
    Wheels,
    /// A rotor, with no wheels at all.
    Rotor,
    /// Wheels on the ground and wings in the air, with a propeller to push it.
    Wing,
    /// Two spring legs that are ray casts, and a torque that keeps the hull upright.
    Walker,
    /// Four small rotors that hold it up and turn it towards where its pilot looks.
    Drone,
    /// A loitering drone's motor and wings: always cruising forward, turning towards the look.
    Loiter(&'static Glide),
    /// A pressure hull that floats on the surface or holds any depth below it, driven by its motor,
    /// steered by its rudder, and taken up or down by its captain.
    Dive,
    /// A planing hull that floats on open water, driven by waterjets or an outboard (`Boat` is how):
    /// they drive it ahead and astern and swing it round even standing still, it rises onto the plane
    /// at speed and banks into its turns. Aground, nothing drives it.
    Boat(&'static Boat),
    /// A guided missile's motor and fins: always driving forward fast, turning towards the look.
    Missile(&'static Glide),
    /// A space fighter's twin ion engines (`Fighter` is how hard and how fast): they hold it up at any
    /// speed, hovering included, and drive it along its nose at the throttle its pilot has set, while
    /// its nose turns to where the pilot looks. It never stalls.
    Fighter(&'static Fighter),
}

impl Lift {
    /// Whether the kind has a wheel controller to update.
    pub fn wheeled(self) -> bool {
        matches!(self, Lift::Wheels | Lift::Wing)
    }

    /// Whether the kind is a hull that only floats: a submarine or a boat. It starts on the
    /// water, and a wreck fills and goes down where it is rather than being thrown.
    pub fn afloat(self) -> bool {
        matches!(self, Lift::Dive | Lift::Boat(_))
    }
}

/// How a kind that always flies forward along its nose is flown (`Lift::Loiter`, `Lift::Missile`): a
/// loitering drone, or a guided missile. `crates/sim/src/vehicle/flight.rs`'s `glide` moves it by these.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glide {
    /// What it always flies at, along its nose, m/s.
    pub speed: f32,
    /// How quickly the gap to that velocity closes, per second, and the hardest it is pushed, m/s².
    pub grip: f32,
    pub max_accel: f32,
    /// The hardest its motor speeds it up along its nose, m/s².
    pub speed_up: f32,
    /// The speed from which its fins turn it at their full rates, m/s; slower, they bite with the square
    /// of its share of it. 0 for one that turns as well at any speed.
    pub fin_speed: f32,
    /// It steers by pointing its nose with pitch and yaw and keeps its wings level (`skid`), as a
    /// missile does, rather than banking into turns as a plane does (`autopilot`).
    pub skid: bool,
    /// The most it turns about its own axes, rad/s, and how quickly its angular velocity follows, per second.
    pub pitch_rate: f32,
    pub yaw_rate: f32,
    pub roll_rate: f32,
    pub response: f32,
    /// The most it banks into a turn, radians, and how steeply its flier may ask it to climb or dive.
    pub max_bank: f32,
    pub max_pitch: f32,
    /// Climbing fades out over the last 20 m below this height over the ground, metres.
    pub ceiling: f32,
}

/// How a space fighter (`Lift::Fighter`) flies: `crates/sim/src/vehicle/flight.rs`'s `fly_fighter` moves
/// it by these. Its pilot sets a throttle that stays where it is let go (W opens it, S closes it), and
/// the engines push its velocity towards the throttle's share of `top_speed` along its nose, plus what
/// strafe and lift ask for across and up, as hard as `max_accel` lets them. The engines hold it up
/// whatever it does, so it hovers with the throttle shut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fighter {
    /// Its speed along its nose with the throttle wide open, m/s.
    pub top_speed: f32,
    /// What A and D ask for sideways, and jump and run straight up and down, m/s.
    pub strafe_speed: f32,
    pub climb_speed: f32,
    /// How quickly the gap to the velocity asked for closes, per second, and the hardest the engines
    /// push to close it, m/s², on top of holding it up.
    pub grip: f32,
    pub max_accel: f32,
    /// How fast W and S move the throttle, a share of full a second.
    pub throttle_rate: f32,
    /// The most it turns about its own axes, rad/s, and how quickly its spin follows, per second.
    pub pitch_rate: f32,
    pub yaw_rate: f32,
    pub roll_rate: f32,
    pub response: f32,
    /// Rate asked for per radian its nose is off the look, as a share of the full rate.
    pub aim_gain: f32,
    /// How far it banks into a turn, radians for each rad/s of turn, and at most.
    pub bank: f32,
    pub max_bank: f32,
    /// Climbing fades out over the last 20 m below this height over the ground, metres.
    pub ceiling: f32,
    /// With a wing shot off nothing holds it up or answers its stick: it rolls over towards the missing
    /// side at this, and pitches over end on end at this, rad/s, as it falls.
    pub tumble_roll: f32,
    pub tumble_pitch: f32,
}

/// How a boat (`Lift::Boat`) floats and is driven: `crates/sim/src/vehicle/boat.rs` moves it by these.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Boat {
    /// How deep it floats at rest, metres.
    pub draft: f32,
    /// How hard its drive pushes it ahead, m/s² at a standstill (less as it nears its top speed).
    pub thrust: f32,
    /// How hard it stops when held back while it runs ahead, m/s².
    pub brake: f32,
    /// How far its bow digs in as it stops (radians) and how much deeper it squats into the water
    /// (metres), both most from the top of `plane_speed` and gone by the time it has stopped.
    pub brake_dip: f32,
    pub brake_squat: f32,
    /// Its top speed astern, m/s.
    pub astern_speed: f32,
    /// How fast its drive swings it round standing still, rad/s (under way it turns at `Spec::turn_rate`).
    pub spin_rate: f32,
    /// How much higher it rides on the plane, metres, and the speeds it climbs onto it between, m/s.
    pub plane_lift: f32,
    pub plane_speed: [f32; 2],
    /// How far its bow lifts as it climbs onto the plane (most at the bottom of `plane_speed`) and how
    /// far it stays up once on it, radians.
    pub bow_rise: f32,
    pub bow_planing: f32,
    /// How far it banks into a turn, radians for each rad/s of turn and m/s of speed, and at most.
    pub bank: f32,
    pub bank_max: f32,
    /// How quickly its rise and fall follows the water's, per second: a light hull is lifted by the
    /// face of a wave at once, and so is thrown off its crest.
    pub heave: f32,
    /// The share of its sideways slide through the water its hull takes out each second: a deep hull
    /// holds its line, a flat rubber floor slides out of a hard turn.
    pub keel: f32,
    /// How hard it slows with its drive let go, m/s²: a heavy hull glides on, a light one sits down
    /// in the water at once.
    pub coast: f32,
    /// How hard it is brought level with the water under it, per second², and how quickly its roll and
    /// pitch die away, per second: a light hull pitches and rolls over every wave, and bobs.
    pub level: f32,
    pub rock: f32,
    /// The share of its way through the water the water takes out each second while its drive is idle,
    /// on top of `coast`: how quickly a light hull let go is taken up by the current it drifts into.
    pub grip: f32,
    /// How quickly its rate of turn follows the helm and the water, per second: a light hull snaps
    /// round at once, a heavy one swings into its turn.
    pub helm: f32,
    /// The share of its turning that comes from its drive's push (an outboard turns a boat by swinging
    /// its thrust), the rest turning it however hard the drive pushes: 0 turns as hard coasting as
    /// under power, 1 turns it only under power.
    pub thrust_steer: f32,
    /// How far the water's own turning (an eddy line, the shear beside a tongue) turns it, a share of
    /// the water's rotation: 1 for a light hull the water does as it likes with.
    pub lever: f32,
    /// The share of its drive and its grip on the water it keeps once its bottom is on the bed, in water
    /// too thin to float it: a rubber floor scrapes over a shoal, a hard hull is aground.
    pub scrape: f32,
}

/// A full boost, the `Spec::tank` of a kind with a `Boost`.
pub const BOOST_FULL: f32 = 1.0;
/// What a second of boost held with the throttle open uses, a share of full: about four seconds of it.
pub const BOOST_DRAIN: f32 = 0.25;
/// What a second let go gives back, a share of full: it fills again in about six.
pub const BOOST_REFILL: f32 = 0.17;

/// What holding run does to an engine while there is boost left: it pulls much harder, and lets it run
/// on to its full top speed (`Spec::max_speed`) and a little past. Without it, it tops out short of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Boost {
    /// What the engine's pull (or a hull's thrust) is multiplied by on the boost.
    pub power: f32,
    /// The share of `Spec::max_speed` it tops out at off the boost.
    pub cruise: f32,
    /// The share of `Spec::max_speed` it tops out at on the boost.
    pub speed: f32,
}

impl Boost {
    /// A car's, a light truck's or a jeep's.
    pub const CAR: Boost = Boost { power: 1.8, cruise: 0.9, speed: 1.05 };
    /// A heavy vehicle's, on wheels or on tracks: a bus, a tank.
    pub const HEAVY: Boost = Boost { power: 1.5, cruise: 0.9, speed: 1.05 };
    /// A boat's waterjets or outboard.
    /// The EPA traktor's: it pulls harder, but its governor holds it to 30 km/h on the boost or off it.
    pub const GOVERNED: Boost = Boost { power: 1.5, cruise: 1.0, speed: 1.0 };
    pub const BOAT: Boost = Boost { power: 1.6, cruise: 0.9, speed: 1.05 };
}

/// The speed at which a car's steering lock has halved, m/s: the usual `Spec::steer_fade`.
pub const STEER_FADE: f32 = 20.0;

/// Which of a wheeled vehicle's wheels its engine turns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drive {
    /// Every wheel: a jeep, a truck, a tank's tracks, and anything that is not a road car.
    All,
    /// The front axle's: a hatchback that pulls itself round a corner.
    Front,
    /// The rear axle's: a saloon or a van that pushes. Floored, especially on the boost, its rear
    /// tyres spin and its tail comes round.
    Rear,
}

/// How the physics moves a kind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spec {
    /// Half extents of the chassis box, metres.
    pub half_extents: [f32; 3],
    /// Chassis density in kg/m³.
    pub density: f32,
    pub wheel_radius: f32,
    pub track_half: f32,
    /// Z of each axle, front first.
    pub axles: &'static [f32],
    pub hard_point_y: f32,
    /// How much higher than `hard_point_y` the wheels behind the hull's middle are hung, metres, so that it sits
    /// back on them with its nose up: a tail wheel. 0 for a hull that stands level.
    pub tail_up: f32,
    pub suspension_rest: f32,
    pub max_suspension_force: f32,
    /// Total engine force over all wheels, newtons.
    pub engine_force: f32,
    /// Which wheels that force turns: it is shared among them alone, so the total is the same.
    pub drive: Drive,
    pub max_speed: f32,
    /// Steering lock of the front axle at standstill, radians. Zero for a tank, which turns by `turn_rate`.
    pub steer_lock: f32,
    /// How many axles from the front steer: one for a car (`Spec::FRONT_STEER`), two for an eight-wheeler.
    /// The first turns to the full lock and each behind it less, in proportion to how far it is from the
    /// middle of the axles that do not steer, so every wheel rolls round the same point.
    pub steer_axles: usize,
    /// Yaw rate at full stick for a vehicle that turns on the spot, rad/s; for one that steers by
    /// bending (`rear`), how fast its joint bends.
    pub turn_rate: f32,
    pub lift: Lift,
    pub linear_damping: f32,
    /// How far below the box's centre the centre of mass sits, metres. A low one keeps a car on its
    /// wheels through hard corners; zero leaves the box's own.
    pub com_drop: f32,
    /// A full tank of what its tricks run on: a Sentinel's air, a car's boost (`BOOST_FULL`), or a hen's wings' stamina. `None` for
    /// everything else. A walker with one has wings (see `flap`). A helicopter keeps its rotor's speed
    /// here, as a share of the speed its governor holds, and this is the speed it starts at: stopped.
    pub tank: Option<f32>,
    /// What its driver's buttons do (see `CarControls::driven`).
    pub buttons: Buttons,
    /// What holding run does to its engine while its `tank` has boost left (`Buttons::Boost`), or
    /// `Spec::NO_BOOST`.
    pub boost: Option<Boost>,
    /// It flies towards where its pilot looks, which the controls carry as `aim`.
    pub aims: bool,
    /// What it carries beside its hull box.
    pub solids: &'static [Solid],
    /// Where a car's tow joint holds it, as the Z of its towing eye on its centre line (hull frame): a
    /// mortar's tongue ahead of it, a Pak's trails behind. 0 for a kind nobody tows.
    pub tongue: f32,
    /// How much of its rear wheels' side grip a hard turn takes away, 0..1: they let go and the tail
    /// slides round, more the faster it goes and the more it is driven. 0 for a car that grips.
    pub slide: f32,
    /// How much of the true leverage its wheels' side grip has to roll it over the physics gives back,
    /// 0..1. The ray-cast wheels push sideways from near the centre of mass, so a car corners flat
    /// and never rolls; a kind with this tips over when it corners harder than its stance can carry.
    pub roll: f32,
    /// How far back from the front its hull's underside sweeps up to half its height, metres, as a
    /// sled's does over its upturned skis: it rides up onto a slope instead of digging its nose in.
    /// 0 for a plain box.
    pub nose: f32,
    /// How far in from each end its hull's underside starts to rise to half its height at the bumper,
    /// metres, as a car's does past its axles: it rides up onto a kerb or a step, forwards or backwards,
    /// instead of ramming it with its lower edge. `Spec::FLAT` (0) for a plain box.
    pub sweep: f32,
    /// Seconds its steering takes to swing from straight to full lock, so that a key held down eases
    /// into a turn rather than snapping to it. 0 swings at the usual rate, which is all but at once.
    pub steer_time: f32,
    /// The speed at which its steering lock has halved, m/s: the lock is `steer_lock / (1 + speed /
    /// steer_fade)`, so a smaller number steers less the faster it goes. `STEER_FADE` for most kinds.
    pub steer_fade: f32,
    /// How it does on open water, for a kind light and quick enough to plane over it. `None` sinks
    /// straight to the bed and wades there, as every other wheeled kind does.
    pub skim: Option<Skim>,
    /// How it floats, for an amphibious kind: its hull rides on open water and its tracks or wheels
    /// paddle it along. `None` for every kind that sinks to the bed where it does not skim.
    pub swim: Option<Swim>,
    /// How far back from the front its hull's sides taper in to the full width, metres, as a ship's
    /// bow does to its stem. 0 for a square front.
    pub bow: f32,
    /// The hull's side outline, for a kind whose hull is not a box: the corners of a convex shape as
    /// `[z, y]` in the hull frame, metres, which runs the hull's whole width. The physics drives on it and
    /// a round meets its faces as they lie, so a glacis slopes as it is drawn. Its bounding box is
    /// `half_extents`. `Spec::BOX` (empty) for a plain box.
    pub profile: &'static [[f32; 2]],
    /// How its wheels' springs give: firm on most, soft and long on a truck built for rough ground.
    pub springs: Springs,
    /// How its wings fly, for a `Lift::Wing` kind. `None` for everything else.
    pub airframe: Option<Airframe>,
    /// How its rotor flies it, for a `Lift::Rotor` kind. `None` for everything else.
    pub rotor: Option<Rotorcraft>,
    /// What holds back a kind that slides on runners (a sled): its friction and its air drag, which
    /// set how fast it runs downhill. `None` for a kind on wheels, which rolls with only a light brake
    /// when coasting.
    pub runners: Option<Runners>,
    /// How its legs carry it, for a `Lift::Walker` kind. `None` for everything else.
    pub gait: Option<Gait>,
    /// Its two arms, whose fists its pilot moves. `None` for everything but a Titan.
    pub arms: Option<Arms>,
    /// The second car of a vehicle built of two that bends at the joint between them (the Bv 206).
    /// `Spec::ONE_BODY` for everything else.
    pub rear: Option<Rear>,
}

/// The rear car of a vehicle built of two (`Spec::rear`): a body of its own on a ball joint behind the
/// front one, on driven tracks of its own. Such a vehicle steers by bending: rams at the joint turn the
/// two cars against each other, and it follows the curve they make, so it does not turn on the spot.
///
/// The two are one vehicle: one health, one crew, one armour. Everything placed on it (plates, parts,
/// the exit) is given in the front car's frame with the vehicle straight, the rear car reaching out
/// behind it, and `bent` says where such a point is as it stands now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rear {
    /// The rear car as a chassis: its box, weight, wheels, springs and its own share of the engine's
    /// pull. What a vehicle has only one of (its seats and boost) is the front car's.
    pub spec: &'static Spec,
    /// Where the middle of its box is with the vehicle straight, and where the joint is, in the front
    /// car's frame, metres.
    pub at: [f32; 3],
    pub joint: [f32; 3],
    /// How far the joint gives each way, radians: bending to steer, nose up or down, and twisting.
    pub bend: f32,
    pub pitch: f32,
    pub twist: f32,
    /// The hardest its steering lets it go round a bend, m/s² sideways: the faster it goes, the less
    /// the rams bend it.
    pub hold: f32,
    /// The first seat that is in the rear car: whoever sits in it or a later one gets out by the
    /// kind's `exit`, and everyone before it beside the front car.
    pub first_seat: usize,
}

impl Rear {
    /// Where `point`, given with the vehicle straight, is in the front car's frame when the rear car is
    /// turned by `turn` against it: a point ahead of the joint stays where it is.
    pub fn bent(&self, turn: [f32; 4], point: [f32; 3]) -> [f32; 3] {
        if point[2] <= self.joint[2] {
            return point;
        }
        let from = crate::quat::rotate(turn, std::array::from_fn(|k| point[k] - self.joint[k]));
        std::array::from_fn(|k| self.joint[k] + from[k])
    }

    /// How far the rams bend it at full stick when it goes at `speed` m/s, radians.
    pub fn bend_at(&self, speed: f32) -> f32 {
        // It turns at about the sine of the bend, times its speed over the distance between the cars' middles.
        let tight = self.hold * self.at[2] / (speed * speed).max(1e-3);
        if tight >= 1.0 { self.bend } else { tight.asin().min(self.bend) }
    }
}

impl Spec {
    /// Only the front axle steers, as on a car.
    pub const FRONT_STEER: usize = 1;
    /// The `profile` of a hull that is its plain box.
    pub const BOX: &'static [[f32; 2]] = &[];
    /// The `sweep` of a hull whose underside is flat from end to end.
    pub const FLAT: f32 = 0.0;
    /// The `rear` of a vehicle that is all one body.
    pub const ONE_BODY: Option<Rear> = None;
    /// The `boost` of a kind whose run does not boost its engine.
    pub const NO_BOOST: Option<Boost> = None;

    /// The height in the hull frame that a wheel `z` along it is hung from, metres: higher for a tail wheel (`tail_up`).
    pub fn hard_point(&self, z: f32) -> f32 {
        if z > 0.0 { self.hard_point_y + self.tail_up } else { self.hard_point_y }
    }

    /// How far it reaches along its centre line, metres in the hull frame: the Z of its front end and of
    /// its back end, the rear car's when it has one, straight.
    pub fn span(&self) -> [f32; 2] {
        let [_, _, hz] = self.half_extents;
        [-hz, self.rear.map_or(hz, |rear| rear.at[2] + rear.spec.half_extents[2])]
    }

    /// Whether it runs on tracks, turning on the spot or by bending, rather than steering its wheels.
    pub fn tracked(&self) -> bool {
        self.turn_rate > 0.0 && self.steer_lock == 0.0 && self.lift.wheeled()
    }

    /// The fastest it goes flat out without its boost, m/s: `max_speed`, less for a kind with a `Boost`.
    pub fn cruise_speed(&self) -> f32 {
        self.max_speed * self.boost.map_or(1.0, |boost| boost.cruise)
    }

    /// How far axle `index` (front first, as `axles` lists them) is turned, as a share of the front
    /// axle's: 1 for the front one, less for each steered one behind it in proportion to its distance from
    /// the middle of the axles that do not steer, and 0 for those.
    pub fn steer_share(&self, index: usize) -> f32 {
        if index >= self.steer_axles || self.steer_lock == 0.0 {
            return 0.0;
        }
        let fixed = &self.axles[self.steer_axles.min(self.axles.len())..];
        if fixed.is_empty() {
            return 1.0;
        }
        let pivot = fixed.iter().sum::<f32>() / fixed.len() as f32;
        (pivot - self.axles[index]) / (pivot - self.axles[0])
    }
}

/// A giant's two arms. Each fist is a ball the pilot moves about its shoulder: it goes where it is
/// asked to within the arm's reach, no faster than the arm can swing. The arm between is only drawn.
/// Points are in the hull frame for the right arm; the left mirrors them in X.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arms {
    /// Where the right shoulder is.
    pub shoulder: [f32; 3],
    /// The furthest and the nearest a fist's middle can be from its shoulder, metres.
    pub reach: f32,
    pub min_reach: f32,
    /// A fist's radius, metres.
    pub fist: f32,
    /// A fist's top speed against the hull, m/s, and how hard it speeds up and slows, m/s².
    pub speed: f32,
    pub accel: f32,
    /// Where the right fist hangs when nobody asks anything of it.
    pub rest: [f32; 3],
    /// The heaviest vehicle a closed fist picks up, kilograms.
    pub lift: f32,
    /// The arm's bones as they are drawn, shoulder to elbow and elbow to the fist's middle, metres, and
    /// how thick each is to a round, as the radius of a capsule along it.
    pub upper: f32,
    pub fore: f32,
    pub upper_radius: f32,
    pub fore_radius: f32,
    /// Which way the right elbow bends (see `titan::bend`).
    pub elbow_pole: [f32; 3],
}

/// A giant's feet, which are solid and which it stands on: a column for each shin. A planted foot does
/// not move, and the hull is carried over it at the end of a leg of fixed length, so it rises as it
/// passes over the foot and sinks into the next step. The feet step in turn: the weight goes onto one,
/// the other swings ahead to where the hull is going, and the weight follows it. See `walk` and
/// `step_limbs` in `crates/sim`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feet {
    /// Half extents of a shin's column, metres. It stands on the ground.
    pub half: [f32; 3],
    /// Half extents of the sole it stands on, metres, and how far ahead of the ankle its middle is.
    pub sole: [f32; 3],
    pub sole_ahead: f32,
    /// The longest step, from where a foot lifts to where it lands as the hull sees it, metres, and the
    /// shortest it takes when it is walked.
    pub stride: f32,
    pub stride_min: f32,
    /// How long a foot is in the air, seconds, and how high it lifts in the middle of that, metres.
    pub step_time: f32,
    pub lift: f32,
    /// How far below the foot it stands on the other steps down onto lower ground, metres: the leg over the
    /// first bends to let it. Over a deeper drop it steps off, and falls.
    pub stoop: f32,
    /// How long the weight takes to go from one foot to the other, seconds: both are on the ground.
    pub shift_time: f32,
    /// How far towards the foot that carries it the hull moves, as a share of the way from the middle
    /// of the two, and how hard it is pulled there, 1/s².
    pub sway: f32,
    pub sway_gain: f32,
    /// How far the hull leans towards the foot that carries it, radians.
    pub tilt: f32,
    /// How much slower it goes over a foot than between two, as a share of its speed.
    pub pulse: f32,
    /// The share of its speed it keeps when it is crouched right down.
    pub crouch_pace: f32,
    /// The leg's bones as they are drawn, hip to knee and knee to ankle, metres, how far the ankle is
    /// above the sole, where the right leg's hip is in the hull frame (the left's is its mirror in X), and
    /// how thick each bone is to a round, as the radius of a capsule along it.
    pub thigh: f32,
    pub shin: f32,
    pub ankle: f32,
    pub hip: [f32; 3],
    pub thigh_radius: f32,
    pub shin_radius: f32,
    /// Which way the right knee bends (see `titan::bend`); the left mirrors it in X.
    pub knee_pole: [f32; 3],
    /// The hull, for what it goes through: capsules in its frame, their two ends and their radius, metres.
    pub trunk: &'static [([f32; 3], [f32; 3], f32)],
}

/// Thrusters in a legged kind's feet: it leaps from the ground, and they carry it up and about while
/// its pilot holds jump and the fuel in `Spec::tank` lasts. See `jet` in `crates/sim`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Jets {
    /// The upward speed a leap gives, m/s, the speed along the heading a full stick adds to it, and
    /// what it costs of the tank.
    pub leap: f32,
    pub leap_forward: f32,
    pub leap_cost: f32,
    /// The climb the thrusters hold, m/s, how hard they chase it, 1/s, and the most they add to or take
    /// from holding its weight, m/s².
    pub climb: f32,
    pub gain: f32,
    pub accel: f32,
    /// What a second of thrust costs of the tank, and what a second on the ground gives back.
    pub drain: f32,
    pub refill: f32,
    /// How fast they carry it along its heading with the stick, m/s, and how hard they push to, m/s².
    pub speed: f32,
    pub push: f32,
    /// How hard they slow it, unasked and at no cost of the tank, while it is in the air and going
    /// faster over the ground than `speed`, m/s²: a machine folded onto its legs at flying speed sheds
    /// it before it comes down. 0 for thrusters that do not.
    pub brake: f32,
    /// In the air: how far it leans with the stick, radians; how hard it is brought level, 1/s; how
    /// quickly its turning follows, 1/s; and how fast it turns, rad/s.
    pub tilt: f32,
    pub level: f32,
    pub response: f32,
    pub yaw: f32,
    /// How high over the ground the thrusters carry it, metres: the climb fades out below this.
    pub ceiling: f32,
}

/// Where a kind with `Feet` is in its walk. Foot 0 is the left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// Both feet are planted, and no step is due.
    Planted,
    /// Both are planted, and the weight is coming off this foot for it to step.
    Shifting(usize),
    /// This foot is in the air, this far through its step, 0..1.
    Swinging(usize, f32),
    /// Both feet are off the ground, hanging under it: it has leapt, or is flying or falling.
    Airborne,
}

impl Step {
    /// The step as a replicated component carries it: 0 planted, 1..=100 the left foot that far through
    /// its step and 101..=200 the right, 201 and 202 the weight coming off the left and the right, 203
    /// off the ground.
    pub fn to_byte(self) -> u8 {
        match self {
            Step::Planted => 0,
            Step::Swinging(foot, progress) => 1 + 100 * (foot.min(1) as u8) + (progress.clamp(0.0, 1.0) * 99.0).round() as u8,
            Step::Shifting(foot) => 201 + foot.min(1) as u8,
            Step::Airborne => 203,
        }
    }

    /// The step a byte from `to_byte` stands for.
    pub fn from_byte(byte: u8) -> Step {
        match byte {
            0 => Step::Planted,
            1..=100 => Step::Swinging(0, f32::from(byte - 1) / 99.0),
            101..=200 => Step::Swinging(1, f32::from(byte - 101) / 99.0),
            201 => Step::Shifting(0),
            202 => Step::Shifting(1),
            _ => Step::Airborne,
        }
    }

    /// The foot that is in the air, and how far through its step it is.
    pub fn swinging(self) -> Option<(usize, f32)> {
        match self {
            Step::Swinging(foot, progress) => Some((foot, progress)),
            _ => None,
        }
    }
}

/// How a legged kind (`Lift::Walker`) stands, balances and walks: two spring legs that are ray casts
/// from its hips, a torque that keeps its hull upright and a push that walks it. See `walk` in
/// `crates/sim`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gait {
    /// Distance of each foot from the middle of the hull, sideways, metres.
    pub foot_half: f32,
    /// How long a leg is from the bottom of the hull to the ground when it stands, metres.
    pub leg_length: f32,
    /// How much shorter its legs are when it crouches, metres. 0 for a kind that cannot.
    pub crouch: f32,
    /// How far its hull leans forward when it crouches, as a tilt (up's horizontal part).
    pub crouch_lean: f32,
    /// Top speed forwards, m/s, and the share of it backwards.
    pub max_speed: f32,
    pub reverse_share: f32,
    /// How many times its top speed it goes forwards while its driver holds run, and how much further
    /// it leans into its heading at that speed, as a tilt. 1 and 0 for a kind that only walks.
    pub run: f32,
    pub run_lean: f32,
    /// Acceleration towards the speed asked for, and deceleration when it slows or reverses, m/s².
    pub accel: f32,
    pub brake: f32,
    /// Planted feet do not slide sideways: the push against it, per m/s of sideways speed, and its cap, m/s².
    pub grip_gain: f32,
    pub grip: f32,
    /// Yaw rate at full stick, rad/s, and the angular acceleration towards it, rad/s².
    pub turn_rate: f32,
    pub turn_accel: f32,
    /// Leg spring and damper, per kilogram of the whole body for the pair: the spring settles at
    /// `CAR_GRAVITY / spring` of compression.
    pub spring: f32,
    pub damping: f32,
    /// How hard the hull is pulled upright, rad/s² per radian of tilt, the damping on its tilt rate, per
    /// second, and the most the pull can be, rad/s²: sideways, and pitching, which it fights best.
    pub balance_gain: f32,
    pub balance_damp: f32,
    pub balance_max: f32,
    pub balance_max_pitch: f32,
    /// The catching step: a push towards where the top is falling, m/s² per unit of lean and per rad/s
    /// of fall, at most `catch_max`, beyond the lean and fall rate it tolerates.
    pub catch_gain: f32,
    pub catch_damp: f32,
    pub catch_max: f32,
    pub catch_lean_margin: f32,
    pub catch_fall_margin: f32,
    /// Extra lean into its heading at top speed, as a tilt, and how much of the tilt that would match
    /// its push it leans by.
    pub cruise_lean: f32,
    pub accel_lean: f32,
    /// A blast pushes it at its shoulders, this far above the middle of the hull, metres, so it tips it.
    pub blast_lever: f32,
    /// Below this `up_y` it has fallen, and the share of the full pull that stands it up again.
    pub fallen_up: f32,
    pub getup_share: f32,
    /// The fastest its legs straighten, m/s, as it stands up from a crouch: the spring pushes no harder
    /// than holds that speed. 0 for legs that push as hard as they are bent.
    pub rise: f32,
    /// The share of a blast's shove it takes: 1 for a walker, less for something far heavier.
    pub blast_share: f32,
    /// The share of the turn a round's knock gives where it strikes (`Physics::strike_car`) that it
    /// takes: 1 for a walker. Of the knock's push it takes `blast_share`, so a giant that takes little of
    /// the push and more of the turn rocks where it stands rather than sliding back.
    pub hit_share: f32,
    /// Its feet, when they are solids of their own. `None` leaves the legs to the hull's `solids`.
    pub feet: Option<Feet>,
    /// Thrusters in its feet, if it has them.
    pub jets: Option<Jets>,
}

impl Gait {
    /// The walker's legs, which the hen and the tupp walk on too: the `WALKER_*` constants.
    pub const WALKER: Gait = Gait {
        foot_half: WALKER_FOOT_HALF,
        leg_length: WALKER_LEG_LENGTH,
        crouch: 0.0,
        crouch_lean: 0.0,
        max_speed: WALKER_MAX_SPEED,
        reverse_share: WALKER_REVERSE_SHARE,
        run: 1.0,
        run_lean: 0.0,
        accel: WALKER_ACCEL,
        brake: WALKER_BRAKE,
        grip_gain: WALKER_GRIP_GAIN,
        grip: WALKER_GRIP,
        turn_rate: WALKER_TURN_RATE,
        turn_accel: WALKER_TURN_ACCEL,
        spring: WALKER_LEG_SPRING,
        damping: WALKER_LEG_DAMPING,
        balance_gain: WALKER_BALANCE_GAIN,
        balance_damp: WALKER_BALANCE_DAMP,
        balance_max: WALKER_BALANCE_MAX,
        balance_max_pitch: WALKER_BALANCE_MAX_PITCH,
        catch_gain: WALKER_CATCH_GAIN,
        catch_damp: WALKER_CATCH_DAMP,
        catch_max: WALKER_CATCH_MAX,
        catch_lean_margin: WALKER_CATCH_LEAN_MARGIN,
        catch_fall_margin: WALKER_CATCH_FALL_MARGIN,
        cruise_lean: WALKER_CRUISE_LEAN,
        accel_lean: WALKER_ACCEL_LEAN,
        blast_lever: WALKER_BLAST_LEVER,
        fallen_up: WALKER_FALLEN_UP,
        getup_share: WALKER_GETUP_SHARE,
        rise: 0.0,
        blast_share: 1.0,
        hit_share: 1.0,
        feet: None,
        jets: None,
    };
}

/// A kind on runners (a sled): what holds it back as it slides, in place of a wheel's rolling. It is
/// the soldier's skis' model (`SKI_MU_SNOW`, `SKI_DRAG`), so down a slope it reaches the speed at which
/// gravity's pull, `g·(sin θ − mu·cos θ)`, equals `drag·v²`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Runners {
    /// Sliding friction on snow: the share of its weight on the ground that holds it back.
    pub mu: f32,
    /// Air drag per (m/s)², m/s² for every (m/s)² of speed. Felt in the air as well as on the ground.
    pub drag: f32,
    /// In the air its nose turns towards the way it is flying, and its roll back to level, at this
    /// rate, per second: it sails off a bump nose first rather than diving or tumbling.
    pub follow: f32,
    /// How far forward (W) or back (S) the rider leans its nose off that line in the air, radians.
    pub lean: f32,
    /// How fast the rider turns it in the air at full stick, rad/s, banking into the turn.
    pub air_turn: f32,
    /// The share of its weight it is spared in the air: it floats further off a bump than it would fall.
    pub float: f32,
}

/// How a winged kind (`Lift::Wing`) flies: its engine, its wings and how fast it turns. What every
/// aeroplane shares (the autopilot, the throttle's settings, the ceiling) is the `PLANE_*` constants.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Airframe {
    /// Acceleration the engine gives at full throttle, m/s².
    pub thrust: f32,
    /// Air drag per (m/s)²: `thrust / drag` is the square of its top speed in level flight.
    pub drag: f32,
    /// Below this airspeed (m/s) the wings stall: their lift fades out over the last 30% of it.
    pub stall_speed: f32,
    /// Above this airspeed the wings carry it level by themselves; below it they carry less, by the square.
    pub level_speed: f32,
    /// The speed the controls are tuned for: they lose authority below it, by its square.
    pub cruise_speed: f32,
    /// Turn rates at full deflection, rad/s.
    pub pitch_rate: f32,
    pub roll_rate: f32,
    pub yaw_rate: f32,
    /// The most the wings can pull, m/s².
    pub max_lift: f32,
    /// Pontoons that carry it on open water. `None` drops through the surface to the bed.
    pub floats: Option<Floats>,
}

/// How a rotorcraft (`Lift::Rotor`) flies: its rotor, its engine and the help its flight controls
/// give. Accelerations are per unit of the helicopter's mass, so they do not change with its weight,
/// and power is in shares of what the rotor's induced flow takes to hover at full governed speed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rotorcraft {
    /// The rotor's lift at full collective, governed speed, in still air and out of ground effect, m/s².
    /// The lever sets the blades' pitch as a share of full, and the lift goes with it.
    pub thrust: f32,
    /// The lever that hovers it out of ground effect, measured by the sim's tests: where the lever starts
    /// for a pilot who takes the seat in the air. The physics does not read it.
    pub hover_lever: f32,
    /// How a vertical speed changes the blades' pitch, m/s: climbing at this speed takes a full lever's
    /// worth away, and descending adds it, as the air coming up through the disc meets the blades at a
    /// steeper angle. It damps the helicopter's rise and fall, and holds it up in autorotation.
    pub pitch_flow: f32,
    /// How much of the air the hull's lean drives through the disc, beyond its vertical speed, reaches the
    /// blades, 0..=1: a nose-up flare scoops air up through the disc, which lifts the helicopter and spins
    /// the rotor up, and a nose-down dash pushes air down through it, which takes more collective.
    pub tilt_flow: f32,
    /// The speed the rotor drives its downwash through its disc in a hover at full weight, m/s, which
    /// sets the power it takes to hold it up (and less once it flies across clean air).
    pub hover_inflow: f32,
    /// The rotor disc's radius, metres, and how high above the hull's centre its hub is.
    pub radius: f32,
    pub hub: f32,
    /// The lift the ground gives a rotor close over it, as a share of `thrust` with the hub on the ground;
    /// it fades out by two radii up.
    pub ground_effect: f32,
    /// Translational lift: through the air at about `etl_speed`, m/s, the rotor meets clean air and gives
    /// `etl_gain` more lift for the same collective.
    pub etl_speed: f32,
    pub etl_gain: f32,
    /// The share of its lift a rotor sinking into its own downwash loses (vortex ring state), at a
    /// vertical descent of about `hover_inflow` with little forward speed. Flying out of it ends it.
    pub vortex: f32,
    /// The engine's most power, in shares of the hover's induced power.
    pub power: f32,
    /// The power the blades' own drag takes at governed speed, which grows with the cube of their speed.
    pub profile: f32,
    /// How fast the engine can spin the rotor up, share of governed speed per second.
    pub spool: f32,
    /// How many seconds of hover power the spinning rotor stores at governed speed, which goes with the
    /// square of its speed: how long it holds up when asked for more than the engine gives, and what a
    /// flare has to spend.
    pub inertia: f32,
    /// How fast the rotor brakes to a stop with nobody at the controls, share of governed speed per second.
    pub brake: f32,
    /// Under this share of its governed speed in the air the rotor is low, and the pilot is warned.
    pub low_rotor: f32,
    /// Air drag along each of the hull's axes, sideways, up and down, and fore and aft, per metre:
    /// the deceleration is the coefficient times the square of the speed along that axis.
    pub drag: [f32; 3],
    /// The cyclic: how fast full stick pitches and rolls the hull, rad/s. The rate follows what is asked
    /// for at `rate_gain` per second, never with more than `cyclic_accel`, rad/s², which falls with the
    /// rotor's speed and its lift. Let go, the stability augmentation only damps the rate, at `hold_gain`
    /// per second: the hull stays at whatever lean it was left at, and what the rotor does by itself
    /// slowly turns it, until the pilot flies it back.
    pub pitch_rate: f32,
    pub roll_rate: f32,
    pub rate_gain: f32,
    pub hold_gain: f32,
    pub cyclic_accel: f32,
    /// The pedals turn the nose towards where the pilot looks: the yaw rate asked for per radian off it,
    /// per second, and never more than `yaw_rate`, rad/s. The tail rotor's most turning, rad/s², falls
    /// with the rotor's speed.
    pub yaw_gain: f32,
    pub yaw_rate: f32,
    pub yaw_accel: f32,
    /// How hard the main rotor's drag turns the hull the other way, rad/s² per share of hover power the
    /// engine gives. The tail rotor cancels it out of what it has.
    pub torque_yaw: f32,
    /// Flying ahead at this speed through the air, m/s, and fully by twice it, the helicopter turns as an
    /// aeroplane does: the look sets where it flies, it banks into the turn (never past `bank_max`,
    /// radians, closing on it at `bank_gain` per second for each radian short) and its tail keeps the nose
    /// on its flight path, swinging it back by `weathercock` per second for each radian it slips. Slower it
    /// turns on the spot.
    pub coordinate_speed: f32,
    pub bank_max: f32,
    pub bank_gain: f32,
    pub weathercock: f32,
    /// How far behind the rotor the tail rotor is, metres. Its push, which holds the main rotor's torque,
    /// also pushes the whole helicopter sideways (translating tendency): it drifts in a hover unless it is
    /// banked a little against it.
    pub tail_arm: f32,
    /// Flapback: the disc tilts back as the advancing blade lifts more, pitching the nose up, rad/s² per
    /// m/s of forward airspeed.
    pub flapback: f32,
    /// Transverse flow: passing through translational lift, the back of the disc works in the front's
    /// downwash and the rotor rolls the hull to the right, at most this much, rad/s².
    pub transverse: f32,
    /// Retreating blade stall: past this airspeed, m/s, the blade going backwards stalls. The hull rolls
    /// towards that side (the left) and pitches up, `blade_stall` rad/s² for each m/s over, and the rotor
    /// loses lift.
    pub stall_speed: f32,
    pub blade_stall: f32,
    /// How fast jump and run move the collective lever, share of its travel per second.
    pub lever_rate: f32,
    /// The thinning air takes the engine's power away over the last `CEILING_FADE` metres below this
    /// height over the ground under it, until it has only enough to hover there: climbing on, the rotor
    /// droops.
    pub ceiling: f32,
}

impl Rotorcraft {
    /// Over how many metres below the ceiling the thinning air takes the engine's power away.
    pub const CEILING_FADE: f32 = 40.0;
}

/// A seaplane's pontoons: where they are under the hull and how deep they sit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Floats {
    /// How far below the hull's centre the pontoons' undersides are, metres.
    pub keel: f32,
    /// How deep their undersides sit in still water with the seaplane at rest, metres.
    pub draft: f32,
    /// How tall a pontoon is, metres: under by more than this it holds no harder.
    pub depth: f32,
}

/// A wheeled kind's springs and dampers, which ride on the wheel's ray cast. The stiffness and the
/// damping are per unit of the chassis' mass, so a heavier hull sits no lower on the same springs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Springs {
    pub stiffness: f32,
    /// Damping as the spring is pushed in, and as it springs back out.
    pub compression: f32,
    pub damping: f32,
    /// How far, metres, a wheel can be pushed up from its rest length.
    pub travel: f32,
}

impl Springs {
    /// What every car rode on before there was a choice: stiff, with a short travel.
    pub const FIRM: Springs = Springs { stiffness: 25.0, compression: 2.2, damping: 3.0, travel: 0.3 };
    /// A heavy tank's torsion bars: soft and long, so its hull floats over the ground, dips its nose under
    /// the brake and squats as it pulls away, and sways about once a second, twice or so, before it settles.
    pub const TANK: Springs = Springs { stiffness: 9.0, compression: 0.6, damping: 0.9, travel: 0.42 };
    /// As `TANK` for a shorter hull, which would dip further under the same brake: firmer, and swaying a little faster.
    pub const SHORT_TANK: Springs = Springs { stiffness: 14.0, compression: 0.75, damping: 1.12, travel: 0.36 };
}

/// How a wheeled kind skims over water: held up on the surface above `plane_speed`, sinking below
/// `sink_speed`, and between the two partly held. On the surface its wheels touch nothing, so the
/// water pushes and steers it instead.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skim {
    /// Below this forward speed, m/s, nothing holds it up.
    pub sink_speed: f32,
    /// From this forward speed, m/s, it rides on the surface.
    pub plane_speed: f32,
    /// The share of its engine's pull it still has on the surface.
    pub thrust: f32,
    /// How much of its sideways sliding the water takes out each second: low drifts.
    pub grip: f32,
    /// How much speed a hard turn costs on the surface: the more, the sooner carving drops it in.
    pub bank_drag: f32,
}

/// How an amphibious wheeled or tracked kind swims: on water deep enough to lift it off the bed its hull
/// floats, level with the waves, and its churning tracks push and turn it slowly. Where the water is
/// shallower its tracks reach the bed and drive it as on land, so it climbs out up a shore by itself.
/// A wreck fills and sinks as any other kind does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swim {
    /// How deep the hull floats, metres: its underside settles this far below the surface.
    pub draft: f32,
    /// Top speed afloat, m/s; astern it makes half of it.
    pub speed: f32,
    /// How hard its tracks (or water jets) push it afloat from a stop, m/s².
    pub thrust: f32,
    /// Yaw rate afloat at full stick, rad/s.
    pub turn: f32,
}

/// What a driver's buttons do, beyond the stick (steer and throttle) every vehicle takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Buttons {
    /// Jump is the handbrake; a plane's throttle and a boat's or a submarine's lift are on jump and run.
    Drive,
    /// A helicopter's: the input's `collective` is the lever, which the client moves while jump or run
    /// is held and leaves where it was let go. There is no handbrake.
    Collective,
    /// A Sentinel's: run hops (then hovers while held), and jump is the handbrake.
    Stunt,
    /// A hen's: jump leaps, then flaps or glides. There is no handbrake.
    Leap,
    /// A car's, a boat's or a snowmobile's: run boosts the engine (`Spec::boost`) from its `tank` while
    /// it lasts, and jump is the handbrake (a boat's anchor).
    Boost,
    /// A Titan's: crouch bends its legs, which brings its fists down to the ground, and jump leaps, then
    /// fires the thrusters in its feet. Run makes a kind whose `Gait::run` is more than 1 run.
    Stride,
}

/// A solid a vehicle carries beside its hull box, fixed to the hull at `at` (hull frame). It adds no
/// mass, which keeps the hull's balance and the tuning that goes with it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Solid {
    pub shape: Shape,
    pub at: [f32; 3],
    pub role: Role,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// Upright, so a turret needs no turning with its gun.
    Cylinder { half_height: f32, radius: f32 },
    Cuboid([f32; 3]),
    /// Upright: a cylinder `half_height` either side of its middle with a ball of `radius` on each end,
    /// metres.
    Capsule { half_height: f32, radius: f32 },
    /// A box that narrows or widens upwards, as the Titan's builder's `taper` does: half its width (X)
    /// and its depth (Z) at the top and at the bottom, and half its height, metres.
    Frustum { top: [f32; 2], bottom: [f32; 2], half_height: f32 },
    /// A car's glasshouse: a box whose front and back lean as a windscreen and a back glass do, and
    /// whose sides lean in towards the roof. Along Z it runs from `foot[0]` to `foot[1]` at its foot and
    /// from `top[0]` to `top[1]` at its top; it is `width[0]` wide (half) at its foot and `width[1]` at
    /// its top, and `half_height` either side of its middle, metres.
    Glasshouse { foot: [f32; 2], top: [f32; 2], width: [f32; 2], half_height: f32 },
}

/// What else a solid is, beyond something to hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Part,
    /// It can be shot off (the sim's `Physics::set_turret`), and a strike on it is a turret hit.
    Turret,
    /// Wings: kept clear of the world when the vehicle is placed (the sim's `Physics::car_fits`).
    Wings,
    /// Only something for a round to hit: it is not in the physics at all, so it pushes nothing and
    /// nothing pushes it. A kind with any of these is shot at them (and at its limbs) instead of at its
    /// hull and its other solids, which are left to stand and walk on: see the sim's
    /// `Physics::armor_strike`.
    Hit,
    /// Only something for a round to hit, as well as the hull and the other solids, which stay in the
    /// physics: a car's cabin over its hull box. It is not in the physics either,
    /// so it changes nothing about how the vehicle drives, and only rays standing for a round meet it
    /// (the sim's `Physics::cast_round` and `Physics::armor_strike`).
    Shot,
}

impl Role {
    /// Whether a solid of this role is a collider in the physics, rather than a shape only rounds meet.
    pub fn in_physics(self) -> bool {
        !matches!(self, Role::Hit | Role::Shot)
    }
}

impl Solid {
    /// A car's cabin over its hull box: a `Shape::Glasshouse` from the hull's top (`hull_top`, metres
    /// over its middle) up to its roof (`roof`), placed over the hull's middle.
    pub const fn cabin(hull_top: f32, roof: f32, foot: [f32; 2], top: [f32; 2], width: [f32; 2]) -> Solid {
        let half_height = (roof - hull_top) / 2.0;
        Solid { shape: Shape::Glasshouse { foot, top, width, half_height }, at: [0.0, hull_top + half_height, 0.0], role: Role::Shot }
    }
}
