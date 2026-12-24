//! What a vehicle's tyres and tracks do to the ground, as the browser's `tyres.ts` and `slip.ts`
//! have it: skid marks and smoke when it slides on tarmac, ruts, dust and flung gravel off the road,
//! clods of mud in a marsh and spray in water. A helicopter blows dust up when it is low. What they
//! look like, and how hard a tyre is seen to slide, are `looks::tyres`, the browser's own.
//!
//! Where a tyre meets the ground and how hard it slides are worked out from where the vehicle is
//! drawn; only these effects use them, and the physics has its own wheels. The marks are the
//! engine's (`vkengine::ruts`) and the rest are particles (`vkengine::effects`).

use looks::effects::SPRAY;
use looks::tyres::{marked, tyre_slip, CLOD_RATE, CLOD_SPAN, CLOD_SPEED, DOWNWASH_HEIGHT, DUST, GRASS_DUST, GRAVEL_FROM, GRAVEL_RATE, JUMP, MARK_RANGE, RUT, SPRAY_RATE, SPRAY_SPEED, TYRE_PARTICLES, TYRE_SMOKE};
use shared::quat::{about_y, rotate};
use shared::vehicles::{vehicle_def, Drive, Lift};
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use vkengine::effects;
use vkengine::particles::Pool;
use vkengine::ruts::Ruts;
use worldmesh::ground::surface::{SURFACE_ASPHALT, SURFACE_GRASS, SURFACE_WATER};

/// A wheel hanging at the end of its spring more than this above the ground is in the air, metres.
const AIRBORNE: f32 = 0.15;
/// How quickly the smoothed speed, acceleration, turn and slips follow, per second.
const SMOOTHING: f32 = 12.0;
/// What the first wheel of a rear car is numbered, more than any front car has.
const REAR_WHEELS: u8 = 32;

/// Where a kind's tyres or tracks meet the ground.
#[derive(Clone, Debug, PartialEq)]
pub struct Wheels {
    /// The contact points in the body's frame, metres, front first, left before right, each with the
    /// share of the front axle's lock it steers by.
    pub contacts: Vec<([f32; 3], f32)>,
    /// The front wheel's angle at full lock, radians.
    pub lock: f32,
    /// How wide a mark a tyre leaves, metres.
    pub width: f32,
    /// The contacts the engine turns: from the first of these up to the second.
    pub driven: (usize, usize),
    /// Tracks, which mark soft ground wherever they go.
    pub tracked: bool,
}

impl Wheels {
    /// The wheels of `kind`, from where the physics has them (`Spec::axles`, `track_half` and its
    /// springs at full stretch); none for a kind that does not stand on wheels. A track marks from
    /// end to end, and its two ends stand in for it.
    pub fn of(kind: u8) -> Option<Self> {
        let def = vehicle_def(kind);
        let spec = &def.spec;
        if !spec.lift.wheeled() || spec.axles.is_empty() || spec.track_half <= 0.0 {
            return None;
        }
        let tracked = spec.tracked();
        let down = |z: f32| spec.hard_point(z) - spec.suspension_rest - spec.wheel_radius;
        let axles: Vec<usize> = if tracked { vec![0, spec.axles.len() - 1] } else { (0..spec.axles.len()).collect() };
        let contacts: Vec<([f32; 3], f32)> = axles.iter().flat_map(|&axle| [-1.0, 1.0].map(|side| ([side * spec.track_half, down(spec.axles[axle]), spec.axles[axle]], spec.steer_share(axle)))).collect();
        let all = contacts.len();
        let driven = match (spec.lift, spec.drive) {
            // A plane is pulled by its propeller.
            (Lift::Wing, _) => (0, 0),
            (_, Drive::All) => (0, all),
            (_, Drive::Front) => (0, 2),
            (_, Drive::Rear) => (all - 2, all),
        };
        Some(Self { contacts, lock: spec.steer_lock, width: looks::look(kind)?.marks, driven, tracked })
    }
}

/// A vehicle as it is drawn this frame.
#[derive(Clone, Copy, Debug)]
pub struct Rolling {
    pub id: u32,
    /// Whether it is the rear car of a vehicle built of two (`id`), which leaves marks of its own.
    pub behind: bool,
    pub kind: u8,
    /// The middle of its chassis in the world, metres, and how it is turned.
    pub position: [f64; 3],
    pub orientation: [f32; 4],
    /// Where its front wheels are, -1 full left to 1 full right.
    pub steer: f32,
    /// How hard its driver works the engine, -1..1 (`Steer.throttle`).
    pub throttle: f32,
    /// How its tyres turn against the ground, -1..1 (`Steer.slip`): up to 1 its driven tyres
    /// spinning, down to -1 its wheels locked under the brake.
    pub slip: f32,
    /// Whether someone drives it and its engine runs.
    pub powered: bool,
}

/// The ground a vehicle is on, as the frame knows it.
pub struct Land<'a> {
    /// The height of the ground under a point, metres, where there is any.
    pub ground: &'a dyn Fn([f32; 3]) -> Option<f32>,
    /// What the ground is made of at x and z (`SURFACE_*`), where it is known.
    pub surface: &'a dyn Fn(f64, f64) -> Option<u8>,
    /// The height of the water's surface at x and z, metres, where there is water.
    pub water: &'a dyn Fn(f32, f32) -> Option<f32>,
    /// A winter world, where everything off the ploughed roads is snow and the marsh is frozen; and
    /// whether its water is frozen too.
    pub winter: bool,
    pub iced: bool,
    /// Where it is all seen from, metres in the world.
    pub eye: [f64; 3],
}

/// One vehicle as it was followed from frame to frame.
#[derive(Default)]
struct Followed {
    last: Option<[f64; 3]>,
    /// Whether a speed has been seen yet: the first is taken as it is.
    measured: bool,
    /// How fast it goes, m/s, as drawn and smoothed, and its speed along its nose, smoothed.
    velocity: [f32; 3],
    smoothed: [f32; 3],
    speed: f32,
    /// Its acceleration along its nose, m/s²: how fast the smoothed speed changes, smoothed again.
    surge: f32,
    /// Its heading last frame, radians, and how fast it turns, rad/s, smoothed; + turns left.
    heading: Option<f32>,
    turning: f32,
    /// Each wheel's slip, 0..1, smoothed.
    slips: Vec<f32>,
    /// None of its wheels touched the ground last time they were looked at, and it lies upright.
    airborne: bool,
    /// The frame it was last seen in.
    frame: u64,
}

/// Every vehicle's tyres.
#[derive(Default)]
pub struct Tyres {
    /// By vehicle, and whether it is the rear car of one built of two.
    followed: HashMap<(u32, bool), Followed>,
    wheels: HashMap<u8, Option<Wheels>>,
    frame: u64,
}

impl Tyres {
    /// A new frame: the vehicles not seen in the last one are forgotten, and their marks end.
    pub fn begin(&mut self, ruts: &mut Ruts) {
        let frame = self.frame;
        self.followed.retain(|_, followed| followed.frame == frame);
        ruts.keep(|id| self.followed.contains_key(&(id, false)));
        self.frame += 1;
    }

    /// The worst of vehicle `id`'s tyres' slips, 0..1.
    pub fn slip(&self, id: u32) -> f32 {
        self.followed.get(&(id, false)).map_or(0.0, |followed| followed.slips.iter().copied().fold(0.0, f32::max))
    }

    /// Whether a vehicle of `kind` has wheels or tracks, once one of its kind has rolled.
    pub fn wheeled(&self, kind: u8) -> bool {
        self.wheels.get(&kind).is_some_and(Option::is_some)
    }

    /// Whether one of vehicle `id`'s wheels or tracks touches the ground, or it lies upturned (the
    /// browser's `VehicleFx.grounded`): as it was last seen near enough to be marked.
    pub fn touching(&self, id: u32) -> bool {
        self.followed.get(&(id, false)).is_none_or(|followed| !followed.airborne)
    }

    /// The effects of `vehicle` for the `seconds` since the last frame: its marks into `ruts` and
    /// what its tyres throw up into `pool`.
    pub fn roll(&mut self, vehicle: &Rolling, land: &Land, seconds: f32, ruts: &mut Ruts, pool: &mut Pool) {
        let followed = self.followed.entry((vehicle.id, vehicle.behind)).or_default();
        followed.frame = self.frame;
        let wheels = self.wheels.entry(vehicle.kind).or_insert_with(|| Wheels::of(vehicle.kind)).as_ref();
        // A rear car's wheels are numbered on from any its front car has.
        let first = if vehicle.behind { REAR_WHEELS } else { 0 };
        let lift = |ruts: &mut Ruts| {
            for wheel in 0..wheels.map_or(0, |wheels| wheels.contacts.len()) {
                ruts.lift((vehicle.id, first + wheel as u8));
            }
        };
        let here = vehicle.position;
        let raw: Option<[f32; 3]> = followed.last.map(|last| std::array::from_fn(|k| ((here[k] - last[k]) / f64::from(seconds.max(1e-4))) as f32));
        // After a stall, or a jump to somewhere else, differences from the last frame mean nothing.
        if seconds <= 0.0 || seconds > 0.1 || raw.is_some_and(|raw| raw.iter().map(|c| c * c).sum::<f32>().sqrt() > JUMP) {
            lift(ruts);
            *followed = Followed { last: Some(here), frame: self.frame, ..Followed::default() };
            return;
        }
        let ahead = rotate(vehicle.orientation, [0.0, 0.0, -1.0]);
        if let Some(raw) = raw {
            let along = raw[0] * ahead[0] + raw[1] * ahead[1] + raw[2] * ahead[2];
            let blend = (seconds * SMOOTHING).min(1.0);
            let before = followed.speed;
            if followed.measured {
                followed.speed += (along - followed.speed) * blend;
                followed.surge += ((followed.speed - before) / seconds - followed.surge) * blend;
                followed.smoothed = std::array::from_fn(|k| followed.smoothed[k] + (raw[k] - followed.smoothed[k]) * blend);
            } else {
                // A car that comes into view moving did not just launch.
                (followed.speed, followed.smoothed) = (along, raw);
            }
            followed.velocity = raw;
            let heading = (-ahead[0]).atan2(-ahead[2]);
            if let Some(was) = followed.heading {
                let turned = (heading - was + PI).rem_euclid(TAU) - PI;
                followed.turning += (turned / seconds - followed.turning) * blend;
            }
            followed.heading = Some(heading);
            followed.measured = true;
        }
        followed.last = Some(here);
        let far = (0..3).map(|k| (here[k] - land.eye[k]).powi(2)).sum::<f64>().sqrt();
        if far > f64::from(MARK_RANGE) || !followed.measured {
            lift(ruts);
            return;
        }
        let particles = far < f64::from(TYRE_PARTICLES);
        let Some(wheels) = wheels else {
            // A low helicopter's rotor raises a ring of dust below it.
            if vehicle_def(vehicle.kind).spec.lift == Lift::Rotor && vehicle.powered && particles {
                let at = here.map(|c| c as f32);
                if let Some(ground) = (land.ground)(at) {
                    let water = (land.water)(at[0], at[2]).filter(|water| *water > ground && !land.iced);
                    let height = at[1] - water.unwrap_or(ground);
                    if height < DOWNWASH_HEIGHT {
                        let surface = (land.surface)(here[0], here[2]).unwrap_or(SURFACE_GRASS);
                        let colour = if water.is_some() || (surface == SURFACE_WATER && !land.iced) { SPRAY } else { marked(surface, land.winter).cloud };
                        effects::downwash(pool, [here[0], f64::from(water.unwrap_or(ground)), here[2]], colour, 1.0 - height.max(0.0) / DOWNWASH_HEIGHT, seconds);
                    }
                }
            }
            return;
        };
        let upright = rotate(vehicle.orientation, [0.0, 1.0, 0.0])[1] > 0.5;
        followed.slips.resize(wheels.contacts.len(), 0.0);
        let moving = followed.speed.abs();
        let velocity = followed.velocity;
        followed.airborne = upright;
        for (wheel, &(local, share)) in wheels.contacts.iter().enumerate() {
            let track = (vehicle.id, first + wheel as u8);
            let offset = rotate(vehicle.orientation, local);
            let contact: [f64; 3] = std::array::from_fn(|k| here[k] + f64::from(offset[k]));
            let steered = share > 0.0;
            let side = rotate(vehicle.orientation, rotate(about_y(-vehicle.steer * wheels.lock * share), [1.0, 0.0, 0.0]));
            // The contact patch moves with the body and swings round with its turning (+ is left, about up).
            let sideways = (followed.smoothed[0] + followed.turning * offset[2]) * side[0] + (followed.smoothed[2] - followed.turning * offset[0]) * side[2];
            let driven = wheel >= wheels.driven.0 && wheel < wheels.driven.1;
            // Against its travel the brake locks every wheel, and otherwise only the handbrake's rear ones.
            let locked = if vehicle.throttle * followed.speed < 0.0 || !steered { (-vehicle.slip).max(0.0) } else { 0.0 };
            let spun = if driven { vehicle.slip.max(0.0) } else { 0.0 };
            let wanted = tyre_slip(sideways, followed.speed, followed.surge, driven).max(spun).max(locked);
            let slip = followed.slips[wheel] + (wanted - followed.slips[wheel]) * (seconds * SMOOTHING).min(1.0);
            followed.slips[wheel] = slip;

            let at = contact.map(|c| c as f32);
            // The ground under the wheel, found from the middle of the chassis's height so that a
            // wheel pressed into it still finds it.
            let ground = (land.ground)([at[0], here[1] as f32, at[2]]);
            if ground.is_some_and(|ground| at[1] - ground <= AIRBORNE) {
                followed.airborne = false;
            }
            let Some(ground) = ground.filter(|ground| upright && at[1] - ground <= AIRBORNE) else {
                ruts.lift(track);
                continue;
            };
            let on = [contact[0], f64::from(ground.max(at[1])), contact[2]];
            let surface = (land.surface)(on[0], on[2]).unwrap_or(SURFACE_GRASS);
            let wetness = crate::steps::wetness(surface);
            let water = (land.water)(at[0], at[2]).filter(|water| *water > ground);
            // In winter the marsh is frozen, and the lakes unless the world keeps its open water:
            // ice takes no marks and throws nothing up.
            if (land.iced && (surface == SURFACE_WATER || water.is_some())) || (land.winter && wetness > 0.0) {
                ruts.lift(track);
                continue;
            }
            if let Some(water) = water {
                ruts.lift(track);
                if particles && moving > SPRAY_SPEED && pool.roll(0.0, 1.0) < seconds * moving * SPRAY_RATE {
                    effects::wheel_spray(pool, [on[0], f64::from(water), on[2]], side, velocity);
                }
                continue;
            }
            if surface == SURFACE_WATER {
                ruts.lift(track);
                continue;
            }
            let soft = surface != SURFACE_ASPHALT;
            let look = marked(surface, land.winter);
            // Soft ground takes a faint rut from any wheel rolling over it fast; a tank's tracks
            // always mark it; a marsh takes a deep one from anything.
            let rut = if wetness > 0.0 {
                if moving > RUT.wet_speed { RUT.wet } else { 0.0 }
            } else if soft && moving > if wheels.tracked { RUT.tracked_speed } else { RUT.rolling_speed } {
                RUT.soft
            } else {
                0.0
            };
            let strength = slip.max(rut);
            if strength > RUT.from {
                ruts.mark(track, on, side, wheels.width, look.mark, look.alpha * (strength + RUT.boost).min(1.0));
            } else {
                ruts.lift(track);
            }
            if !particles {
                continue;
            }
            let thin = effects::room(pool.alive());
            if surface == SURFACE_ASPHALT {
                // Tyre smoke.
                if slip > TYRE_SMOKE.from && pool.roll(0.0, 1.0) < seconds * TYRE_SMOKE.rate * slip * thin {
                    effects::tyre_cloud(pool, on, velocity, look.cloud, TYRE_SMOKE.alpha, TYRE_SMOKE.size, TYRE_SMOKE.life);
                }
                continue;
            }
            if wetness > 0.0 {
                // Clods of mud off the tyres instead of dust: when they spin, and behind anything quick.
                let fling = slip + (moving - CLOD_SPEED).max(0.0) / CLOD_SPAN;
                if pool.roll(0.0, 1.0) < seconds * CLOD_RATE * fling * thin {
                    effects::gravel(pool, on, ahead, velocity, true);
                }
                continue;
            }
            // Dust off the tyres only when they slide in a hard turn, lock or spin pulling away:
            // none off a car rolling along or standing still.
            if slip > DUST.from && pool.roll(0.0, 1.0) < seconds * DUST.rate * slip * thin {
                effects::tyre_cloud(pool, on, velocity, look.cloud, if surface == SURFACE_GRASS { GRASS_DUST } else { DUST.alpha }, DUST.size, DUST.life);
            }
            if surface != SURFACE_GRASS && !land.winter && slip > GRAVEL_FROM && pool.roll(0.0, 1.0) < seconds * GRAVEL_RATE * slip * thin {
                effects::gravel(pool, on, ahead, velocity, false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::consts::{KIND_HELI, KIND_SPORTS, KIND_TANK};
    use worldmesh::ground::surface::SURFACE_DIRT;

    const LEVEL: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

    fn land<'a>(surface: &'a dyn Fn(f64, f64) -> Option<u8>, water: &'a dyn Fn(f32, f32) -> Option<f32>) -> Land<'a> {
        Land { ground: &|_| Some(0.0), surface, water, winter: false, iced: false, eye: [0.0, 2.0, 10.0] }
    }

    /// A vehicle of `kind` standing on flat ground at height 0, its wheels just touching.
    fn standing(kind: u8) -> Rolling {
        let down = Wheels::of(kind).map_or(3.0, |wheels| -wheels.contacts[0].0[1]);
        Rolling { id: 7, behind: false, kind, position: [0.0, f64::from(down) - 0.05, 0.0], orientation: LEVEL, steer: 0.0, throttle: 0.0, slip: 0.0, powered: true }
    }

    /// Drives `vehicle` for `frames` at 72 a second, moved each frame by `step`, and answers the
    /// marks laid and the particles thrown.
    fn driven(tyres: &mut Tyres, vehicle: &mut Rolling, land: &Land, frames: usize, step: impl Fn(usize, &mut Rolling)) -> (usize, usize) {
        let (mut ruts, mut pool) = (Ruts::default(), Pool::default());
        for frame in 0..frames {
            tyres.begin(&mut ruts);
            step(frame, vehicle);
            tyres.roll(vehicle, land, 1.0 / 72.0, &mut ruts, &mut pool);
        }
        (ruts.lying(), pool.written().count())
    }

    #[test]
    fn a_kinds_wheels_are_where_its_physics_has_them_and_a_helicopter_has_none() {
        let sports = Wheels::of(KIND_SPORTS).unwrap();
        assert_eq!(sports.contacts.len(), 4);
        assert!(sports.contacts[0].0[0] < 0.0 && sports.contacts[1].0[0] > 0.0 && sports.contacts[0].0[2] < sports.contacts[2].0[2], "front first, left before right");
        assert_eq!((sports.contacts[0].1, sports.contacts[2].1), (1.0, 0.0), "the front pair steers");
        assert_eq!(sports.driven, (2, 4), "and the rear pair pushes");
        assert!(!sports.tracked);
        let tank = Wheels::of(KIND_TANK).unwrap();
        assert_eq!(tank.contacts.len(), 4, "a track's two ends stand in for it");
        assert!(!Wheels::of(shared::consts::KIND_AMV).unwrap().tracked, "eight wheels, however heavy");
        assert!(tank.tracked && tank.driven == (0, 4) && tank.width > sports.width);
        assert_eq!(Wheels::of(KIND_HELI), None);
    }

    #[test]
    fn a_car_rolling_straight_on_tarmac_leaves_nothing_and_one_sliding_sideways_marks_and_smokes() {
        let asphalt = |_: f64, _: f64| Some(SURFACE_ASPHALT);
        let dry = |_: f32, _: f32| None;
        let land = land(&asphalt, &dry);
        let mut car = standing(KIND_SPORTS);
        let rolled = driven(&mut Tyres::default(), &mut car, &land, 144, |_, car| car.position[2] -= 15.0 / 72.0);
        assert_eq!(rolled, (0, 0));
        // Sideways at 8 m/s: every tyre slides flat out.
        let mut tyres = Tyres::default();
        let mut car = standing(KIND_SPORTS);
        let (marks, smoke) = driven(&mut tyres, &mut car, &land, 144, |_, car| car.position[0] += 8.0 / 72.0);
        assert!(tyres.slip(car.id) > 0.9);
        assert!(marks > 100, "four strips of some forty pieces each: {marks}");
        assert!((40..400).contains(&smoke), "{smoke}");
    }

    #[test]
    fn spinning_tyres_mark_and_smoke_where_the_car_stands_only_under_the_wheels_that_are_driven() {
        let asphalt = |_: f64, _: f64| Some(SURFACE_ASPHALT);
        let dry = |_: f32, _: f32| None;
        let land = land(&asphalt, &dry);
        let mut tyres = Tyres::default();
        let mut car = Rolling { slip: 1.0, throttle: 1.0, ..standing(KIND_SPORTS) };
        // Creeping forward on a burnout.
        let (marks, smoke) = driven(&mut tyres, &mut car, &land, 144, |_, car| car.position[2] -= 1.0 / 72.0);
        assert!((6..=12).contains(&marks), "two strips, two metres long: {marks}");
        assert!(smoke > 20, "{smoke}");
        assert_eq!(tyres.followed[&(car.id, false)].slips[0], 0.0, "the front tyres grip");
    }

    #[test]
    fn a_tank_ruts_soft_ground_as_it_goes_and_a_car_only_at_speed_and_neither_marks_the_road() {
        let grass = |_: f64, _: f64| Some(SURFACE_GRASS);
        let asphalt = |_: f64, _: f64| Some(SURFACE_ASPHALT);
        let dry = |_: f32, _: f32| None;
        let go = |kind: u8, speed: f64, surface: &dyn Fn(f64, f64) -> Option<u8>| {
            let mut vehicle = standing(kind);
            driven(&mut Tyres::default(), &mut vehicle, &land(surface, &dry), 144, |_, vehicle| vehicle.position[2] -= speed / 72.0)
        };
        assert!(go(KIND_TANK, 4.0, &grass).0 > 60, "{:?}", go(KIND_TANK, 4.0, &grass));
        assert_eq!(go(KIND_TANK, 4.0, &grass).1, 0, "a rut throws no dust");
        assert_eq!(go(KIND_TANK, 4.0, &asphalt), (0, 0));
        assert_eq!(go(KIND_SPORTS, 4.0, &grass), (0, 0));
        assert!(go(KIND_SPORTS, 12.0, &grass).0 > 150);
    }

    #[test]
    fn a_wheel_in_the_air_or_in_water_marks_nothing_and_one_in_water_throws_spray() {
        let dirt = |_: f64, _: f64| Some(SURFACE_DIRT);
        let dry = |_: f32, _: f32| None;
        let mut tank = standing(KIND_TANK);
        tank.position[1] += 1.0;
        assert_eq!(driven(&mut Tyres::default(), &mut tank, &land(&dirt, &dry), 144, |_, tank| tank.position[2] -= 4.0 / 72.0), (0, 0));
        let ford = |_: f32, _: f32| Some(0.4);
        let mut tank = standing(KIND_TANK);
        let (marks, spray) = driven(&mut Tyres::default(), &mut tank, &land(&dirt, &ford), 144, |_, tank| tank.position[2] -= 6.0 / 72.0);
        assert_eq!(marks, 0);
        assert!(spray > 10, "{spray}");
    }

    #[test]
    fn a_vehicle_put_somewhere_else_joins_no_mark_across_the_jump() {
        let grass = |_: f64, _: f64| Some(SURFACE_GRASS);
        let dry = |_: f32, _: f32| None;
        let land = Land { eye: [0.0, 2.0, -40.0], ..land(&grass, &dry) };
        let (mut ruts, mut pool, mut tyres) = (Ruts::default(), Pool::default(), Tyres::default());
        let mut tank = standing(KIND_TANK);
        for frame in 0..200 {
            tyres.begin(&mut ruts);
            tank.position[2] -= 4.0 / 72.0;
            if frame == 100 {
                tank.position[2] -= 60.0;
            }
            tyres.roll(&tank, &land, 1.0 / 72.0, &mut ruts, &mut pool);
        }
        let mut drawn = Vec::new();
        ruts.written([0.0; 3], land.eye, &mut drawn);
        assert!(drawn.len() > 60);
        // No piece is longer than a wheel moves between marks.
        assert!(drawn.iter().all(|quad| (quad[0][2] - quad[2][2]).abs() < 1.0));
    }
}
