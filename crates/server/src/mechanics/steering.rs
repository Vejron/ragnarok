//! Driving round what is in the way, for a vehicle steered by the server off the road: a police car
//! after someone across a field, a tank on its route (TRAFFIC.md#emergency-services, BOTS.md).
//!
//! It feels ahead with rays at the height of its bumper, over the ground as it rises and falls, across its
//! whole width, and takes the way nearest the one it wants that is clear for as far as it needs to stop. Water deeper
//! than it can wade and a bank too steep to climb count as in the way too. A way round a building is
//! found by a grid (`navigation`): the soldiers' for the police, which knows nothing of how wide the vehicle is, so that now
//! and then it scrapes a corner, and backs out (its driver's own rule) when it sticks.
//!
//! A bot at the wheel (`feel`) feels along the way it is to drive, round its bends, rather than straight
//! ahead, and goes round only what stands on that way. To get to another heading it has to go round a bend no tighter than
//! it can take (`turns_in`), and it feels along that too, and whether its hull comes round it (`Hull`). With no room for that
//! it turns about in several goes (`manoeuvre`). Of its own side's vehicles it goes round those that stand
//! there for long: others it keeps behind, and waits for (`keeps_behind`), and where their ways cross the one that would be
//! there later lets the other by (`lets_by`).

use super::{DRIVER, disabled};
use super::combat::same_team;
use crate::entities::With;
use crate::game::{Bot, Seats, Vehicle, World};
use crate::navigation;
use shared::consts::TICK_RATE;
use shared::quant::wrap_angle;
use shared::vehicles::{Rear, Spec, vehicle_def};
use sim::CarPose;

pub(crate) mod manoeuvre;

/// The headings tried, radians off the one it wants, the nearest first.
const FAN: [f32; 7] = [0.0, 0.35, -0.35, 0.7, -0.7, 1.05, -1.05];
/// How far ahead it feels, metres: this, and this much more for every m/s it does, up to `REACH`.
const LOOK: f32 = 6.0;
const LOOK_PER_SPEED: f32 = 1.5;
const REACH: f32 = 40.0;
/// How far over the middle of the vehicle its rays go, metres, and how far outside its sides.
const BUMPER: f32 = 0.3;
const ROOM: f32 = 0.6;
/// They go no higher than this over what it drives on, metres, when it is in the air over a bump.
const HIGHEST: f32 = 2.0;
/// How far apart the points it looks at water and banks are along a ray, metres; water deeper than
/// `WADE` over the ground there, and ground that rises more than `STEEP` between two of them, are in the way.
/// One ray goes over `SECTION` of them at the most, and no further than where the slope changes by more than `BEND`, metres.
const STEP: f32 = 4.0;
const SECTION: usize = 3;
const BEND: f32 = 0.4;
const WADE: f32 = 0.6;
const STEEP: f32 = 1.6;
/// Ground this much lower than what it drives on may have a bridge over it, metres. On one its hull has to be over the deck so far out from its middle,
/// of its half width and length: its wheels are there.
const DROP: f32 = 0.5;
const WHEELS_AT: [f32; 2] = [0.9, 0.7];
/// How much a metre of clear road is worth against a radian off the way it wants, and how much the
/// side it went round last time is worth: so that it does not dither between two.
const PER_RADIAN: f32 = 8.0;
const KEEP_SIDE: f32 = 3.0;
/// How hard it plans to brake for what is ahead, m/s², how hard one ahead of it can, and how far short of it it means to stop, metres.
const BRAKE: f32 = 4.0;
const HARD: f32 = 13.0;
const SHORT: f32 = 2.0;
/// A heading this far off the way it points is reached round a bend, radians: until then it goes on the way it points.
const BENDS: f32 = 0.12;
/// The slowest it takes a turn of `SHARP` radians or more off the way it points, m/s.
const SHARP: f32 = 1.0;
const TURNING: f32 = 5.0;

/// The headings a bot tries round something on its way: more of them, and finer, as it is to stay near the road.
const FINE_FAN: [f32; 8] = [0.17, -0.17, 0.35, -0.35, 0.7, -0.7, 1.05, -1.05];
/// It looks this far past what stands in its way for a clear way round it, metres, and takes any that is clear so far before one that
/// is not, which `CLEAR` sees to: it is worth more than all that a heading can cost.
const PAST: f32 = 12.0;
const CLEAR: f32 = 40.0;
/// A heading that would take it more than `LANE` metres off its way within `STRAYS_IN` costs `PER_STRAYED` for every metre more.
const LANE: f32 = 2.0;
const STRAYS_IN: f32 = 10.0;
const PER_STRAYED: f32 = 1.5;
/// How much the right side is worth when it meets someone, and the left when it passes what stands there.
const RULE_OF_THE_ROAD: f32 = 3.0;
/// It keeps this much further back from one of its own side it keeps behind than from anything else, metres. One that does more than
/// `ROLLS` m/s is on the move, and one that has stood still for `PATIENCE` is not waited for any longer.
const BEHIND: f32 = 3.0;
const ROLLS: f32 = 1.0;
const PATIENCE: u32 = 8 * TICK_RATE;
/// Two that point within this of each other go the same way, radians.
const SAME_WAY: f32 = 0.8;
/// It lets another of its own side by where their ways cross this near it and this soon, metres and seconds, if they would be there at once, or
/// within `SPARE` metres of that. Two that go within `ALONG` radians of the same way or straight towards each other do not cross. One that stands
/// reckons with setting off at `SETS_OFF` m/s.
const CROSSES: f32 = 35.0;
const SOON: f32 = 4.0;
const SPARE: f32 = 1.5;
const ALONG: f32 = 0.45;
const SETS_OFF: f32 = 4.0;
/// How many who each wait for the next are looked through, for whether the last of them waits for the first.
const QUEUE: usize = 6;
/// A ray from one of its sides that has met a vehicle by then started in it, metres.
const BESIDE: f32 = 0.05;
/// It looks this far behind its tail, metres.
const LOOKS_BACK: f32 = 5.0;
/// With no more than `SQUEEZES` metres to go it tries again only `SQUEEZED` metres clear of what it passes, and goes no faster than `SQUEEZING` m/s there.
const SQUEEZES: f32 = 1.5;
const SQUEEZED: f32 = 0.2;
const SQUEEZING: f32 = 3.0;
/// Its hull is tried on its way every `SWEEPS` radians of a bend and `STRIDE` metres, up to `HULL_REACH` from where it is, with `SLACK` metres round
/// it: less where it stands closer than that to something already, and if it leans on that, `LEANS` less than none. Up to `CREEPING` m/s it is
/// tried straight on too.
const SWEEPS: f32 = 0.3;
const STRIDE: f32 = 1.6;
const HULL_REACH: f32 = 14.0;
const SLACK: f32 = 0.2;
const LEANS: f32 = 0.15;
const CREEPING: f32 = 3.0;

/// A bot at the wheel feels ahead every this many ticks, and goes by what it felt in between: at full speed
/// that is under a metre. It feels again at once when the way it wants turns more than `TURNED` radians.
const FEELS_EVERY: u32 = 3;
const TURNED: f32 = 0.1;

/// What a driver felt ahead: on which tick, along which heading, how far off that it is to go, radians,
/// how fast at most, m/s, how much room there is before its nose that way, metres, and whom it keeps behind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Felt {
    tick: u32,
    want: f32,
    off: f32,
    pub cap: f32,
    pub room: f32,
    pub behind: Option<u32>,
}

impl Felt {
    /// Standing and waiting for vehicle `other`, with nothing felt: it feels again as soon as it is to go on.
    pub fn waiting(world: &World, other: u32) -> Self {
        Self { tick: world.tick, want: f32::NAN, off: 0.0, cap: 0.0, room: f32::MAX, behind: Some(other) }
    }

    /// The heading it is to take, for one that wants to go along `want`, radians.
    pub fn yaw(&self, want: f32) -> f32 {
        want + self.off
    }
}

/// What `bot` at the wheel of `vid`, of `kind` and at `pose`, feels on its way down `way`, the points it drives to in turn, having come
/// from `from`. It feels ahead only every `FEELS_EVERY` ticks.
pub(crate) fn feel(world: &World, vid: u32, kind: u8, pose: &CarPose, from: [f32; 2], way: &[[f32; 2]], bot: &mut Bot) -> Felt {
    let p = pose.position;
    let want = way.first().map_or(pose.yaw(), |&[x, z]| yaw_to([p[0], p[2]], [x, z]));
    let fresh = |felt: &Felt| world.tick.wrapping_sub(felt.tick) < FEELS_EVERY && wrap_angle(want - felt.want).abs() < TURNED;
    let felt = bot.felt.filter(fresh).unwrap_or_else(|| {
        let round = go_round(world, vid, kind, pose, from, way, want, &mut bot.lean);
        Felt { tick: world.tick, want, off: wrap_angle(round.yaw - want), cap: round.cap, room: round.room, behind: round.behind }
    });
    bot.felt = Some(felt);
    felt
}

/// The heading from `a` to `b`, radians.
pub(crate) fn yaw_to(a: [f32; 2], b: [f32; 2]) -> f32 {
    (-(b[0] - a[0])).atan2(-(b[1] - a[1]))
}

/// The fastest it may go with `turn` radians to turn yet, m/s, if it goes `top` straight on.
pub(crate) fn turning(turn: f32, top: f32) -> f32 {
    let t = (turn.abs() / SHARP).min(1.0);
    top + (TURNING - top) * t
}

/// How far apart the wheels of a vehicle are that turn it, front to back, metres, and how far they turn, radians; `None` for one on
/// tracks, which turns on the spot. One built of two bends at the joint between them instead.
pub(crate) fn wheels(spec: &Spec) -> Option<(f32, f32)> {
    let long = spec.axles.iter().fold(f32::MIN, |high, &z| high.max(z)) - spec.axles.iter().fold(f32::MAX, |low, &z| low.min(z));
    match &spec.rear {
        Some(rear) => Some((rear.at[2], rear.bend)),
        None => (spec.steer_lock > 0.0).then_some((long, spec.steer_lock)),
    }
}

/// How tight a bend a vehicle can take at `speed` m/s, metres: with its wheels turned as far as they go at that, bent as far as it goes, or
/// swinging round on its tracks as fast as it can.
pub(crate) fn turns_in(spec: &Spec, speed: f32) -> f32 {
    let speed = speed.abs();
    match (&spec.rear, wheels(spec)) {
        // Both its cars turn about the same point.
        (Some(rear), _) => (rear.joint[2] * rear.bend.cos() + rear.at[2] - rear.joint[2]) / rear.bend.sin(),
        (None, Some((long, lock))) => long / (lock / (1.0 + speed / spec.steer_fade)).tan(),
        (None, None) => speed / spec.turn_rate.max(0.1),
    }
}

/// How far behind its middle a vehicle turns about, metres: at its rear axles, or in the middle of its tracks.
fn pivot(spec: &Spec) -> f32 {
    let steers = if spec.steer_lock > 0.0 { spec.steer_axles } else { return 0.0 };
    let fixed = &spec.axles[steers.min(spec.axles.len() - 1)..];
    fixed.iter().sum::<f32>() / fixed.len() as f32
}

/// A stretch a vehicle drives from where it stands: its nose round by `turn` radians, on a bend `tight` metres across from its middle, and
/// straight on from there, or all that backwards.
#[derive(Clone, Copy, Debug)]
struct Bend {
    at: [f32; 2],
    yaw: f32,
    turn: f32,
    tight: f32,
    pivot: f32,
    back: bool,
}

impl Bend {
    /// How far it is round to where it goes straight on, metres.
    fn long(&self) -> f32 {
        self.tight * self.turn.abs()
    }

    /// Where its middle is and how it points when it has come round by `by` radians and gone `on` metres further.
    fn after(&self, by: f32, on: f32) -> ([f32; 2], f32) {
        let way = if self.back { -1.0 } else { 1.0 };
        let (aside, on) = (way * self.tight * self.turn.signum(), way * on + self.pivot);
        let ((sin, cos), (after_sin, after_cos)) = (self.yaw.sin_cos(), (self.yaw + by).sin_cos());
        let x = self.at[0] + self.pivot * sin + aside * (after_cos - cos) - on * after_sin;
        let z = self.at[1] + self.pivot * cos - aside * (after_sin - sin) - on * after_cos;
        ([x, z], self.yaw + by)
    }

    /// The middle of the bend, the end of it, and where it is after `reach` metres in all.
    fn points(&self, reach: f32) -> [[f32; 2]; 3] {
        let turn = if self.long() > reach { self.turn * reach / self.long() } else { self.turn };
        [self.after(turn / 2.0, 0.0).0, self.after(turn, 0.0).0, self.after(turn, reach - self.tight * turn.abs()).0]
    }
}

/// What is ahead of a vehicle: how far it can go before it meets something it has to go round, metres, and which vehicle that is, if
/// it is one; and whom it meets before that and keeps behind, and how far off they are.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Ahead {
    free: f32,
    what: Option<u32>,
    behind: Option<(u32, f32)>,
}

/// One vehicle feeling its way with rays.
struct Feeler<'a> {
    world: &'a World,
    own: u32,
    /// Half its width with a little room, and half its length, metres.
    half: f32,
    long: f32,
    /// The tightest bend it can take at the speed it does, metres.
    tight: f32,
    /// How high over what it drives on the rays go, metres.
    over: f32,
    /// Whether it keeps behind another vehicle, rather than go round it.
    keeps: &'a dyn Fn(u32) -> bool,
}

impl<'a> Feeler<'a> {
    /// The feeler of vehicle `own` of `kind` at `pose`, and the height of what it drives on.
    fn new(world: &'a World, own: u32, kind: u8, pose: &CarPose, keeps: &'a dyn Fn(u32) -> bool) -> (Self, f32) {
        let spec = &vehicle_def(kind).spec;
        let [hx, _, hz] = spec.half_extents;
        let [x, y, z] = pose.position;
        let mut feeler = Self { world, own, half: hx + ROOM, long: hz, tight: turns_in(spec, pose.forward_speed), over: 0.0, keeps };
        let ground = world.map.ground.height_at(x, z);
        let surface = feeler.surface([x, z], f32::MAX, y + BUMPER).max(ground);
        feeler.over = (y + BUMPER - surface).clamp(BUMPER, HIGHEST);
        (feeler, surface)
    }

    /// The height of what is driven on at `[x, z]`, where it was `last` a little before: the ground, or where that falls away
    /// under `eye` the deck of the bridge there may be over it.
    fn surface(&self, [x, z]: [f32; 2], last: f32, eye: f32) -> f32 {
        let ground = self.world.map.ground.height_at(x, z);
        if last - ground < DROP || eye <= ground {
            return ground;
        }
        self.world.physics.cast_ray_static([x, eye, z], [0.0, -1.0, 0.0], eye - ground).map_or(ground, |fall| eye - fall)
    }

    /// What is ahead along the heading `yaw` from `at`, where what it drives on is `surface` high, up to `reach` metres; and how high that is there.
    fn look(&self, at: [f32; 2], surface: f32, yaw: f32, reach: f32) -> (Ahead, f32) {
        let (sin, cos) = yaw.sin_cos();
        let on = |along: f32, aside: f32| [at[0] - sin * along + cos * aside, at[1] - cos * along - sin * aside];
        let (mut start, mut from) = (0.0, surface);
        let (mut along, mut last, mut rose) = (0.0f32, surface, None::<f32>);
        let mut steps = 0;
        while along < reach {
            let next = (along + STEP).min(reach);
            let here = self.surface(on(next, 0.0), last, last + self.over);
            let [x, z] = on(next, 0.0);
            // Under the vehicle itself nothing is too deep or too steep: it is there already.
            let shut = next > self.long && (self.world.physics.water_level(x, z).is_some_and(|level| level - here > WADE) || here - last > STEEP);
            let bends = rose.is_some_and(|rose| ((here - last) - rose).abs() > BEND);
            // Up to here the ground goes on as it did: one ray does for it all.
            if (shut || bends || steps == SECTION) && steps > 0 {
                if let Some(met) = self.meet(&on, [start, along], [from, last]) {
                    return (met, last);
                }
                (start, from, steps) = (along, last, 0);
            }
            if shut {
                return (Ahead { free: along, what: None, behind: None }, last);
            }
            (rose, last, along, steps) = (Some(here - last), here, next, steps + 1);
        }
        let met = if steps > 0 { self.meet(&on, [start, along], [from, last]) } else { None };
        (met.unwrap_or(Ahead { free: reach, what: None, behind: None }), last)
    }

    /// The first thing its middle and its two sides meet from `start` to `end` metres along, where what it drives on is as high as `heights`.
    fn meet(&self, on: &dyn Fn(f32, f32) -> [f32; 2], [start, end]: [f32; 2], heights: [f32; 2]) -> Option<Ahead> {
        let (mut free, mut what, mut behind) = (f32::MAX, None, None::<(u32, f32)>);
        let rise = heights[1] - heights[0];
        let length = (end - start).hypot(rise);
        for aside in [0.0, self.half, -self.half] {
            let ([ax, az], [bx, bz]) = (on(start, aside), on(end, aside));
            let dir = [(bx - ax) / length, rise / length, (bz - az) / length];
            let Some((hit, vehicle)) = self.world.physics.cast_ray_hit([ax, heights[0] + self.over, az], dir, length, self.own) else { continue };
            // One right beside it is not ahead of it.
            if vehicle.is_some() && aside != 0.0 && start == 0.0 && hit < BESIDE {
                continue;
            }
            let hit = start + (end - start) * hit / length;
            match vehicle.filter(|&other| (self.keeps)(other)) {
                Some(other) if behind.is_none_or(|(_, nearest)| hit < nearest) => behind = Some((other, hit)),
                Some(_) => {}
                None if hit < free => (free, what) = (hit, vehicle),
                None => {}
            }
        }
        (free < f32::MAX || behind.is_some()).then_some(Ahead { free, what, behind })
    }

    /// What is ahead along `way`, the points it drives to in turn, up to `reach` metres.
    fn along(&self, at: [f32; 2], surface: f32, way: &[[f32; 2]], reach: f32) -> Ahead {
        let (mut at, mut surface, mut done) = (at, surface, 0.0);
        for &next in way {
            let leg = (next[0] - at[0]).hypot(next[1] - at[1]);
            if leg < 0.5 {
                continue;
            }
            let (ahead, there) = self.look(at, surface, yaw_to(at, next), leg.min(reach - done));
            if ahead.free < leg.min(reach - done) || ahead.behind.is_some() {
                return Ahead { free: (done + ahead.free).min(reach), what: ahead.what, behind: ahead.behind.map(|(other, off)| (other, done + off)) };
            }
            (at, surface, done) = (next, there, done + leg);
            if done >= reach {
                break;
            }
        }
        Ahead { free: reach, what: None, behind: None }
    }
}

/// Whether two boxes on the ground overlap, each given by its middle, the heading it points along and half its width and length.
fn overlap(a: &([f32; 2], f32, [f32; 2]), b: &([f32; 2], f32, [f32; 2])) -> bool {
    let axes = |yaw: f32| {
        let (sin, cos) = yaw.sin_cos();
        [[cos, -sin], [sin, cos]]
    };
    let (of_a, of_b) = (axes(a.1), axes(b.1));
    let off = [b.0[0] - a.0[0], b.0[1] - a.0[1]];
    let dot = |a: [f32; 2], b: [f32; 2]| a[0] * b[0] + a[1] * b[1];
    let wide = |axes: &[[f32; 2]; 2], half: [f32; 2], along: [f32; 2]| half[0] * dot(axes[0], along).abs() + half[1] * dot(axes[1], along).abs();
    of_a.iter().chain(&of_b).all(|&along| dot(off, along).abs() < wide(&of_a, a.2, along) + wide(&of_b, b.2, along))
}

/// The hull of a vehicle, to see where there is room for it. Rays tell what is ahead of it, and this whether its corners, which swing
/// wider than its middle goes, come clear of what it turns beside.
struct Hull<'a> {
    feeler: &'a Feeler<'a>,
    /// Half its width, half of the height that can meet a wall, and half its length, metres; and how far behind its middle it turns about.
    half: [f32; 3],
    pivot: f32,
    breaks: bool,
    /// How far ahead of its middle the wheels are that it would put in a ditch first, metres, if it is on wheels and does not stand in one now.
    wheels: Option<f32>,
    rear: Option<&'static Rear>,
    /// How much room there is round it where it stands, metres: less than none for one that leans on something.
    snug: f32,
    /// The other vehicles near it.
    others: Vec<([f32; 2], f32, [f32; 2])>,
}

impl<'a> Hull<'a> {
    /// The hull of the vehicle `feeler` feels for, of `kind` at `pose`, on something `surface` high. `None` when it stands in something, so
    /// that there is no telling where it can go.
    fn new(feeler: &'a Feeler<'a>, kind: u8, pose: &CarPose, surface: f32) -> Option<Self> {
        let (world, def, at) = (feeler.world, vehicle_def(kind), [pose.position[0], pose.position[2]]);
        let [wide, high, long] = def.spec.half_extents;
        let near = |other: &u32| *other != feeler.own && !(feeler.keeps)(*other);
        let others = world.entities.ids::<With<Vehicle>>().into_iter().filter(near).filter_map(|other| {
            let there = world.physics.car_pose(other)?;
            let [x, y, z] = there.position;
            let close = (x - at[0]).hypot(z - at[1]) < HULL_REACH + 2.0 * long && (y - pose.position[1]).abs() < 4.0;
            let half = vehicle_def(world.entities.get::<Vehicle>(other)?.kind).spec.half_extents;
            close.then(|| ([x, z], there.yaw(), [half[0], half[2]]))
        });
        let mut hull = Self { feeler, half: [wide, high * 0.7, long], pivot: pivot(&def.spec), breaks: def.body.heavy, wheels: None, rear: def.spec.rear.as_ref(), snug: 0.0, others: others.collect() };
        hull.snug = [SLACK, SLACK / 2.0, 0.0, -LEANS].into_iter().find(|&slack| hull.stands(at, pose.yaw(), 0.0, surface, slack).is_some())?;
        let front = def.spec.axles.iter().fold(0.0f32, |front, &z| front.max(-z));
        hull.wheels = (def.spec.steer_lock > 0.0 && !hull.ditched(at, pose.yaw(), front, surface)).then_some(front);
        Some(hull)
    }

    /// How much room it wants round it when it has gone `along` metres.
    fn slack(&self, along: f32) -> f32 {
        (self.snug + 0.1 * along).min(SLACK)
    }

    /// Whether it would be down in a ditch at `at`, facing `yaw`, with its middle or what is `front` metres ahead of that. What it drove on a little before
    /// was `last` high.
    fn ditched(&self, at: [f32; 2], yaw: f32, front: f32, last: f32) -> bool {
        let ((sin, cos), ground) = (yaw.sin_cos(), &self.feeler.world.map.ground);
        [front, 0.0].map(|along| [at[0] - sin * along, at[1] - cos * along]).into_iter().any(|p| {
            // A bridge goes over it.
            navigation::ditch(ground, p, [sin, cos]) && self.feeler.surface(p, last, last + self.feeler.over) - ground.height_at(p[0], p[1]) < DROP
        })
    }

    /// How high what it stands on is at `at`, if it can stand there facing `yaw`, bent by `bent` radians to the left if it is built of two, with
    /// `slack` metres round it; what it drove on a little before was `last` high.
    fn stands(&self, at: [f32; 2], yaw: f32, bent: f32, last: f32, slack: f32) -> Option<f32> {
        let here = self.fits(at, yaw, self.half, last, slack)?;
        if let Some(rear) = self.rear {
            // Behind the joint, the other way round by as much as it is bent.
            let ((sin, cos), (joint, long)) = (yaw.sin_cos(), (rear.joint[2], rear.at[2] - rear.joint[2]));
            let (behind_sin, behind_cos) = (yaw - bent).sin_cos();
            let middle = [at[0] + sin * joint + behind_sin * long, at[1] + cos * joint + behind_cos * long];
            let [wide, high, long] = rear.spec.half_extents;
            self.fits(middle, yaw - bent, [wide, high * 0.7, long], last, slack)?;
        }
        Some(here)
    }

    /// How high what it stands on is at `at`, if a box of half extents `half` fits there.
    fn fits(&self, at: [f32; 2], yaw: f32, half: [f32; 3], last: f32, slack: f32) -> Option<f32> {
        let world = self.feeler.world;
        let [wide, high, long] = [half[0] + slack, half[1], half[2] + slack];
        if self.others.iter().any(|other| overlap(&(at, yaw, [wide, long]), other)) {
            return None;
        }
        let (sin, cos) = yaw.sin_cos();
        let on = |along: f32, aside: f32| [at[0] - sin * along + cos * aside, at[1] - cos * along - sin * aside];
        let surface = |along: f32| self.feeler.surface(on(along, 0.0), last, last + self.feeler.over);
        let (nose, here, tail) = (surface(half[2]), surface(0.0), surface(-half[2]));
        if world.physics.water_level(at[0], at[1]).is_some_and(|level| level - here > WADE) {
            return None;
        }
        // On a bridge both its sides have to be on it.
        for (along, high) in [(half[2] * WHEELS_AT[1], nose), (-half[2] * WHEELS_AT[1], tail)] {
            let [x, z] = on(along, 0.0);
            let off = |side: f32| self.feeler.surface(on(along, side * half[0] * WHEELS_AT[0]), high, high + self.feeler.over) < high - DROP;
            if high - world.map.ground.height_at(x, z) > DROP && (off(1.0) || off(-1.0)) {
                return None;
            }
        }
        let centre = [at[0], here.max((nose + tail) / 2.0) + self.feeler.over, at[1]];
        (!world.physics.hull_is_stopped(centre, [wide, high, long], [yaw, (nose - tail).atan2(2.0 * half[2])], self.breaks)).then_some(here)
    }

    /// Goes `reach` metres down `bend`, having come `done` metres already to where it drives on something `surface` high: how high that is at the
    /// end of it, or how far it gets before it would stand in something. One on wheels keeps out of ditches if it is `wary`.
    fn goes(&self, bend: &Bend, reach: f32, done: f32, surface: f32, wary: bool) -> Result<f32, f32> {
        // The stretches of it, as how far round and how far on.
        let round = if bend.long() > reach { bend.turn * reach / bend.long() } else { bend.turn };
        let on = reach - bend.tight * round.abs();
        let (turns, strides) = ((round.abs() / SWEEPS).max(bend.tight * round.abs() / STRIDE).ceil() as usize, (on / STRIDE).ceil() as usize);
        let bent = self.rear.map_or(0.0, |rear| rear.bend.min(round.abs()) * round.signum() * if bend.back { -1.0 } else { 1.0 });
        let spots = (1..=turns).map(|n| (round * n as f32 / turns as f32, 0.0, bent)).chain((1..=strides).map(|n| (round, on * n as f32 / strides as f32, 0.0)));
        let along = |by: f32, on: f32| bend.tight * by.abs() + on;
        let (mut last, mut clear) = (surface, (0.0f32, 0.0f32));
        for (by, on, bent) in spots {
            let (at, yaw) = bend.after(by, on);
            if self.wheels.is_some_and(|front| wary && self.ditched(at, yaw, front, last)) {
                return Err(along(clear.0, clear.1));
            }
            if let Some(here) = self.stands(at, yaw, bent, last, self.slack(done + along(by, on))) {
                (last, clear) = (here, (by, on));
                continue;
            }
            // Somewhere between the last spot that was clear and this one.
            let mut shut = (by, on);
            for _ in 0..2 {
                let middle = ((clear.0 + shut.0) / 2.0, (clear.1 + shut.1) / 2.0);
                let (at, yaw) = bend.after(middle.0, middle.1);
                let stands = self.stands(at, yaw, bent, last, self.slack(done + along(middle.0, middle.1))).is_some();
                *(if stands { &mut clear } else { &mut shut }) = middle;
            }
            return Err(along(clear.0, clear.1));
        }
        Ok(last)
    }
}

/// How far along the heading `yaw` from `pose` a vehicle of `kind` can go before it meets something,
/// water or a bank, up to `reach` metres; `own` is the vehicle itself.
pub(crate) fn clear(world: &World, own: u32, kind: u8, pose: &CarPose, yaw: f32, reach: f32) -> f32 {
    let (feeler, surface) = Feeler::new(world, own, kind, pose, &|_| false);
    feeler.look([pose.position[0], pose.position[2]], surface, yaw, reach).0.free.min(reach)
}

/// How much room there is straight behind the tail of vehicle `vid` of `kind` at `pose`, metres, up to `LOOKS_BACK`; and the vehicle there,
/// if it is one that takes the room.
pub(crate) fn room_behind(world: &World, vid: u32, kind: u8, pose: &CarPose) -> (f32, Option<u32>) {
    let spec = &vehicle_def(kind).spec;
    let tail = spec.rear.as_ref().map_or(spec.half_extents[2], |rear| rear.at[2] + rear.spec.half_extents[2]);
    let (feeler, surface) = Feeler::new(world, vid, kind, pose, &|_| false);
    let (ahead, _) = feeler.look([pose.position[0], pose.position[2]], surface, pose.yaw() + std::f32::consts::PI, tail + LOOKS_BACK);
    (ahead.free.min(tail + LOOKS_BACK) - tail, ahead.what)
}

/// The bot at the wheel of vehicle `vid`, if one is.
pub(crate) fn driver_of(world: &World, vid: u32) -> Option<(u32, &Bot)> {
    let id = world.entities.get::<Seats>(vid)?.rider(DRIVER)?;
    Some((id, world.entities.get::<Bot>(id)?))
}

/// Whether vehicle `who` waits for `whom`, or for someone who does.
fn waits_for(world: &World, who: u32, whom: u32) -> bool {
    let mut at = who;
    for _ in 0..QUEUE {
        // What it felt a while ago says nothing of now.
        let felt = driver_of(world, at).and_then(|(_, bot)| bot.felt).filter(|felt| world.tick.wrapping_sub(felt.tick) <= 2 * FEELS_EVERY);
        match felt.and_then(|felt| felt.behind) {
            Some(next) if next == whom => return true,
            Some(next) => at = next,
            None => return false,
        }
    }
    false
}

/// Whether the driver of `vid`, at `pose`, keeps behind vehicle `other` on its way until that has moved on, rather than go
/// round it: one of its own side that is on the move, or will be, but does not come towards it nor wait for it.
fn keeps_behind(world: &World, vid: u32, pose: &CarPose, other: u32) -> bool {
    let rider = |vid: u32| world.entities.get::<Seats>(vid).and_then(|seats| seats.rider(DRIVER));
    let (Some(own), Some(driver), Some(there)) = (rider(vid), rider(other), world.physics.car_pose(other)) else { return false };
    if world.entities.dead(other) || disabled(world, other) || !same_team(world, own, driver) || waits_for(world, other, vid) {
        return false;
    }
    if there.velocity[0].hypot(there.velocity[2]) > ROLLS {
        // One that faces the same way and comes nearer is backing out of something.
        return along(pose, &there) > -ROLLS || wrap_angle(there.yaw() - pose.yaw()).abs() < SAME_WAY;
    }
    // One that stands with somewhere to go is on its way again in a moment. A person may stay where they are.
    world.entities.get::<Bot>(driver).is_some_and(|bot| bot.next < bot.route.len() && bot.stood < PATIENCE)
}

/// Whom vehicle `vid` of `kind` at `pose`, on its way along `want`, lets by where their ways cross, and how far off that is, metres: one of its
/// own side that is there before it. One that stands still lets everyone by who is on the move.
fn lets_by(world: &World, vid: u32, kind: u8, pose: &CarPose, want: f32) -> Option<(u32, f32)> {
    let rider = |vid: u32| world.entities.get::<Seats>(vid).and_then(|seats| seats.rider(DRIVER));
    let own = rider(vid)?;
    let cross = |a: [f32; 2], b: [f32; 2]| a[0] * b[1] - a[1] * b[0];
    let half = |kind: u8| vehicle_def(kind).spec.half_extents;
    let ([wide, _, long], speed) = (half(kind), pose.forward_speed.max(SETS_OFF));
    let goes = [-want.sin() * speed, -want.cos() * speed];
    let ids = world.entities.ids::<With<Vehicle>>();
    let first = ids.into_iter().filter(|&other| other != vid).filter_map(|other| {
        let there = world.physics.car_pose(other)?;
        let off = [there.position[0] - pose.position[0], there.position[2] - pose.position[2]];
        let theirs = [there.velocity[0], there.velocity[2]];
        let pace = theirs[0].hypot(theirs[1]);
        if off[0].hypot(off[1]) > CROSSES || pace < ROLLS || !same_team(world, own, rider(other)?) {
            return None;
        }
        let turn = cross(goes, theirs);
        if turn.abs() < ALONG.sin() * speed * pace {
            return None;
        }
        // When each is where the two ways meet, and for how long before and after that some of it is there.
        let (mine, its) = (cross(off, theirs) / turn, cross(off, goes) / turn);
        let [its_wide, _, its_long] = half(world.entities.get::<Vehicle>(other)?.kind);
        let (takes, its_takes) = ((long + its_wide + SPARE) / speed, (its_long + wide + SPARE) / pace);
        let meet = (0.0..SOON).contains(&mine) && its > -its_takes && its < SOON && (mine - its).abs() < takes + its_takes;
        let yields = pose.forward_speed < ROLLS || (its, other) < (mine, vid);
        (meet && yields).then_some((other, mine * speed - its_wide))
    });
    first.min_by(|a, b| a.1.total_cmp(&b.1))
}

/// How fast a vehicle at `there` goes the way one at `pose` points, m/s.
fn along(pose: &CarPose, there: &CarPose) -> f32 {
    let (sin, cos) = pose.yaw().sin_cos();
    -(there.velocity[0] * sin + there.velocity[2] * cos)
}

/// The heading a driver is to take, radians, the fastest it may go there, m/s, the room before its nose, metres, and whom it keeps behind.
struct Round {
    yaw: f32,
    cap: f32,
    room: f32,
    behind: Option<u32>,
}

/// How fast it may go, m/s, to stop in `room` metres.
fn stopping(room: f32) -> f32 {
    (2.0 * BRAKE * room.max(0.0)).sqrt()
}

/// How far `p` is from the nearest of the legs from `from` down `way`, metres.
fn strayed(p: [f32; 2], from: [f32; 2], way: &[[f32; 2]]) -> f32 {
    let mut a = from;
    let mut nearest = f32::MAX;
    for &b in way.iter().take(3) {
        let (d, q) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
        let t = ((q[0] * d[0] + q[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-6)).clamp(0.0, 1.0);
        nearest = nearest.min((q[0] - d[0] * t).hypot(q[1] - d[1] * t));
        a = b;
    }
    nearest
}

/// Which way vehicle `vid` of `kind` at `pose` should head down `way`, which it comes to from `from` and whose first point lies along `want`: that
/// way, unless something stands on it, and then round it, no further off it than it must. Where it cannot keep well clear of what stands
/// on either side it squeezes through slowly.
#[allow(clippy::too_many_arguments)]
fn go_round(world: &World, vid: u32, kind: u8, pose: &CarPose, from: [f32; 2], way: &[[f32; 2]], want: f32, lean: &mut f32) -> Round {
    let wide = go_round_by(world, vid, kind, pose, from, way, want, lean, ROOM);
    if wide.room > SQUEEZES || wide.behind.is_some() {
        return wide;
    }
    let mut side = *lean;
    let narrow = go_round_by(world, vid, kind, pose, from, way, want, &mut side, SQUEEZED);
    if narrow.room < wide.room + 1.0 {
        return wide;
    }
    *lean = side;
    Round { cap: narrow.cap.min(SQUEEZING), ..narrow }
}

/// As [`go_round`], keeping `aside` metres off what it passes.
#[allow(clippy::too_many_arguments)]
fn go_round_by(world: &World, vid: u32, kind: u8, pose: &CarPose, from: [f32; 2], way: &[[f32; 2]], want: f32, lean: &mut f32, aside: f32) -> Round {
    let keeps = |other: u32| keeps_behind(world, vid, pose, other);
    let (feeler, surface) = Feeler::new(world, vid, kind, pose, &keeps);
    let feeler = Feeler { half: feeler.half - ROOM + aside, ..feeler };
    let hull = Hull::new(&feeler, kind, pose, surface);
    let (at, long) = ([pose.position[0], pose.position[2]], feeler.long);
    let reach = (long + LOOK + LOOK_PER_SPEED * pose.forward_speed.abs()).min(REACH);
    // Behind one that rolls it stays far enough back to stop behind it, should that brake as hard as it can.
    let kept = |ahead: &Ahead| {
        ahead.behind.map_or((f32::MAX, None), |(other, off)| {
            let speed = world.physics.car_pose(other).map_or(0.0, |there| along(pose, &there).max(0.0));
            (stopping(off - long - SHORT - BEHIND + speed * speed / (2.0 * HARD)), Some(other))
        })
    };
    // Whichever way it goes, it gets there round a bend.
    let round = |yaw: f32| Bend { at, yaw: pose.yaw(), turn: wrap_angle(yaw - pose.yaw()), tight: feeler.tight, pivot: hull.as_ref().map_or(0.0, |hull| hull.pivot), back: false };
    // And as far as its hull comes round that. Rolling along straight on, the rays tell as much.
    let fits = |yaw: f32, ahead: Ahead| {
        let bend = round(yaw);
        let Some(hull) = hull.as_ref().filter(|_| bend.turn.abs() > BENDS || pose.forward_speed < CREEPING) else { return ahead };
        let far = (bend.long() + long + SHORT).min(HULL_REACH).min(ahead.free);
        // Straight over a ditch is how whoever told it the way means it to go.
        match hull.goes(&bend, far, 0.0, surface, bend.turn.abs() > BENDS) {
            Ok(_) => ahead,
            Err(goes) => Ahead { free: ahead.free.min(goes + long), ..ahead },
        }
    };
    let bend = round(want);
    let straight = if bend.turn.abs() < BENDS {
        feeler.along(at, surface, way, reach)
    } else {
        let ([middle, end, _], (sin, cos)) = (bend.points(reach), want.sin_cos());
        // And from there on down its way, but for what it leaves behind on the bend.
        let onward = way.iter().copied().skip_while(|p| (p[0] - end[0]) * sin + (p[1] - end[1]) * cos > 0.0);
        feeler.along(at, surface, &[middle, end].into_iter().chain(onward).collect::<Vec<_>>(), reach)
    };
    let straight = fits(want, straight);
    // Whoever has to let another by does not go round them, but stops short of where they cross.
    let crossing = lets_by(world, vid, kind, pose, want).filter(|&(other, _)| !waits_for(world, other, vid));
    let first = |(cap, behind): (f32, Option<u32>)| match crossing.map(|(other, off)| (stopping(off - long - SHORT), other)) {
        Some((stops, other)) if stops < cap => (stops, Some(other)),
        _ => (cap, behind),
    };
    let (cap, behind) = first(kept(&straight));
    if straight.free >= reach - 0.01 {
        *lean = 0.0;
        return Round { yaw: want, cap, room: reach - long, behind };
    }
    // Someone coming is met on the right; what stands there is passed on the left, which is where the road is.
    let comes = straight.what.and_then(|other| world.physics.car_pose(other)).is_some_and(|there| along(pose, &there) < -ROLLS);
    let rule = if comes { -1.0 } else { 1.0 };
    let reach = reach.min(straight.free + PAST);
    let mut best = (want, straight, straight.free);
    for off in FINE_FAN {
        let bend = round(want + off);
        let ahead = fits(want + off, feeler.along(at, surface, &bend.points(reach), reach));
        let free = ahead.free.min(reach);
        let strays = (strayed(bend.points(free.min(STRAYS_IN))[2], from, way) - LANE).max(0.0);
        let side = off.signum();
        let score = free + if free >= reach - 0.01 { CLEAR } else { 0.0 } - PER_RADIAN * off.abs() - PER_STRAYED * strays + if side == *lean { KEEP_SIDE } else { 0.0 } + if side == rule { RULE_OF_THE_ROAD } else { 0.0 };
        if score > best.2 {
            best = (want + off, ahead, score);
        }
    }
    let (yaw, ahead, _) = best;
    if yaw != want {
        *lean = (yaw - want).signum();
    }
    let ((cap, behind), room) = (first(kept(&ahead)), ahead.free.min(reach) - long);
    Round { yaw, cap: cap.min(stopping(room - SHORT)), room, behind }
}

/// Which way vehicle `vid` of `kind`, at `pose` doing `speed` m/s, should head when it wants to go
/// along `want` (radians), and the fastest it may go to stop short of what is ahead that way, m/s.
/// `lean` is the side it went round last (+1, -1 or 0), kept for next time.
pub(crate) fn avoid(world: &World, vid: u32, kind: u8, pose: &CarPose, want: f32, speed: f32, lean: &mut f32) -> (f32, f32) {
    let hz = vehicle_def(kind).spec.half_extents[2];
    let reach = (hz + LOOK + LOOK_PER_SPEED * speed.abs()).min(REACH);
    let straight = clear(world, vid, kind, pose, want, reach);
    if straight >= reach - 0.01 {
        *lean = 0.0;
        return (want, f32::MAX);
    }
    let (mut best, mut best_free, mut best_score) = (want, straight, f32::MIN);
    for off in FAN {
        let free = if off == 0.0 { straight } else { clear(world, vid, kind, pose, want + off, reach) };
        let side = off.signum();
        let score = free - PER_RADIAN * off.abs() + if off != 0.0 && side == *lean { KEEP_SIDE } else { 0.0 };
        if score > best_score {
            (best, best_free, best_score) = (want + off, free, score);
        }
    }
    let off = best - want;
    if off != 0.0 {
        *lean = off.signum();
    }
    (best, stopping(best_free - hz - SHORT))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;
    use shared::consts::KIND_VOLVO_240;
    use shared::world::{CollisionMesh, WORLD_VERSION, WorldFile};

    /// A flat world with a house 12 m square at x = -6..6, z = -26..-14.
    fn game() -> Game {
        let v = |x: i32, y: i32, z: i32| [x * 100, y * 100, z * 100];
        let vertices = vec![v(-6, 0, -26), v(6, 0, -26), v(6, 0, -14), v(-6, 0, -14), v(-6, 6, -26), v(6, 6, -26), v(6, 6, -14), v(-6, 6, -14)];
        let triangles = vec![[0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7], [4, 5, 6], [4, 6, 7], [0, 2, 1], [0, 3, 2]];
        let map = WorldFile { version: WORLD_VERSION, half_extent: 10_000, spawns: vec![[-8_000, -8_000]], collision: CollisionMesh { vertices, triangles }, ..Default::default() };
        Game::new(map, 0).unwrap()
    }

    #[test]
    fn a_car_heading_for_a_house_turns_off_to_one_side_and_slows_and_one_with_a_clear_way_does_neither() {
        let mut game = game();
        let vid = crate::mechanics::for_tests::add_vehicle(&mut game.world, KIND_VOLVO_240, [0.0, 0.7, 0.0], 0.0);
        for _ in 0..30 {
            game.step();
        }
        let pose = game.world.physics.car_pose(vid).unwrap();
        let mut lean = 0.0;
        // Straight at the house, 14 m ahead, at 10 m/s.
        let (yaw, cap) = avoid(&game.world, vid, KIND_VOLVO_240, &pose, 0.0, 10.0, &mut lean);
        assert!(yaw.abs() > 0.3, "it turns off: {yaw}");
        assert!(cap < 15.0, "and slows for it: {cap}");
        assert_ne!(lean, 0.0);
        // The same side again next time, though the other is as good.
        let (again, _) = avoid(&game.world, vid, KIND_VOLVO_240, &pose, 0.0, 10.0, &mut lean);
        assert_eq!(again.signum(), yaw.signum());
        // Away from it, nothing is in the way.
        let (yaw, cap) = avoid(&game.world, vid, KIND_VOLVO_240, &pose, std::f32::consts::PI, 10.0, &mut lean);
        assert_eq!((yaw, cap), (std::f32::consts::PI, f32::MAX));
    }

    #[test]
    fn a_car_heading_for_a_lake_too_deep_to_wade_turns_off_and_one_beside_it_drives_on() {
        // Flat ground in 5 m cells, with a pond 10 m deep from 15 to 40 m ahead (-Z) and 20 m across.
        let side = 81u32;
        let wet = |i: u32, j: u32| {
            let (x, z) = (i as f32 * 5.0 - 200.0, j as f32 * 5.0 - 200.0);
            x.abs() <= 10.0 && (-40.0..=-15.0).contains(&z)
        };
        let (mut heights, mut water) = (Vec::new(), Vec::new());
        for j in 0..side {
            for i in 0..side {
                heights.push(if wet(i, j) { -1000 } else { 0 });
                water.push(if wet(i, j) { 0 } else { shared::world::NO_WATER });
            }
        }
        let map = WorldFile { version: WORLD_VERSION, half_extent: 20_000, ground: shared::terrain::Ground { origin: -20_000, cell: 500, side, heights }, water, spawns: vec![[-15_000, 0]], ..Default::default() };
        let mut game = Game::new(map, 0).unwrap();
        let vid = crate::mechanics::for_tests::add_vehicle(&mut game.world, KIND_VOLVO_240, [0.0, 0.7, 0.0], 0.0);
        for _ in 0..30 {
            game.step();
        }
        let pose = game.world.physics.car_pose(vid).unwrap();
        let mut lean = 0.0;
        let (yaw, cap) = avoid(&game.world, vid, KIND_VOLVO_240, &pose, 0.0, 15.0, &mut lean);
        assert!(yaw.abs() > 0.3, "it turns off the water: {yaw}");
        assert!(cap < 20.0, "{cap}");
        // Along the shore, away from it, the way is clear.
        let (yaw, cap) = avoid(&game.world, vid, KIND_VOLVO_240, &pose, std::f32::consts::FRAC_PI_2, 15.0, &mut lean);
        assert_eq!((yaw, cap), (std::f32::consts::FRAC_PI_2, f32::MAX));
    }

    #[test]
    fn a_car_on_a_bridge_keeps_to_its_deck_and_one_beside_it_turns_off_the_ditch() {
        // Flat ground in 5 m cells with a ditch 3 m deep from 15 to 25 m ahead (-Z), its far bank too steep to
        // climb, and a deck 8 m wide over it.
        let side = 81u32;
        let heights = (0..side * side).map(|n| if (-25.0..=-15.0).contains(&((n / side) as f32 * 5.0 - 200.0)) { -300 } else { 0 }).collect();
        let v = |x: i32, z: i32| [x * 100, 0, z * 100];
        let collision = CollisionMesh { vertices: vec![v(-4, -32), v(4, -32), v(4, -8), v(-4, -8)], triangles: vec![[0, 2, 1], [0, 3, 2]] };
        let map = WorldFile { version: WORLD_VERSION, half_extent: 20_000, ground: shared::terrain::Ground { origin: -20_000, cell: 500, side, heights }, collision, spawns: vec![[-15_000, 0]], ..Default::default() };
        let mut game = Game::new(map, 0).unwrap();
        for (x, over) in [(0.0, true), (40.0, false)] {
            let vid = crate::mechanics::for_tests::add_vehicle(&mut game.world, KIND_VOLVO_240, [x, 0.7, 0.0], 0.0);
            for _ in 0..30 {
                game.step();
            }
            let pose = game.world.physics.car_pose(vid).unwrap();
            let (_, cap) = avoid(&game.world, vid, KIND_VOLVO_240, &pose, 0.0, 15.0, &mut 0.0);
            assert_eq!(cap == f32::MAX, over, "at x = {x}: {cap}");
        }
    }
}
