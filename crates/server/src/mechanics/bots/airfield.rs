//! Pilots based at an airfield (`shared::airfield`, GAME-MODES.md#the-front). One who is given a task taxies off
//! their stand and round to the strip, takes off, goes and does it (`pilot`), and comes home when their bombs are
//! gone, they are badly hit or it has gone on for long enough: round to the start of the other strip,
//! down on it, across the first and into their stand again from behind, where the aircraft is
//! seen to (`mechanics::apron`) before the next.
//!
//! The pilot of a transport plane flies a straight and level run over where its load is to come down ([`Run`]); when
//! it is let go of is `mechanics::airdrop`'s business.
//!
//! They keep out of each other's way by the layout, which has them go round one way, and by waiting: for whoever
//! taxies ahead, for the strip to be free before they roll out onto it or across it, and over the
//! countryside while someone else is coming in to land.

use super::*;
use super::crew::controls;
use super::pilot::{gives_way, pulls_up};
use crate::entities::{Health, NetId};
use crate::game::{Mounts, Vehicle};
use shared::quant::{from_mrad, wrap_angle};
use shared::airfield::{Field, LANDING, LINKS, STRIP, TAKE_OFF, TOUCHDOWN, way_in, way_out};
use shared::vehicles::Lift;
use sim::CarPose;

/// How fast an aircraft taxies, m/s, and round a corner; how much slower or faster it lets itself get before it
/// opens the throttle or brakes.
const TAXIES: f32 = 7.0;
const CORNERS: f32 = 3.2;
const SLACK: [f32; 2] = [0.4, 0.8];
/// How far ahead along its way it steers for, metres, and how much of its lock it puts on per radian that is off its nose.
const STEERS_FOR: f32 = 9.0;
const STEER_GAIN: f32 = 2.4;
/// It slows for a place to stop as if it braked this hard, m/s², and stands once this near it, metres.
const BRAKES: f32 = 1.2;
const STOPS: f32 = 1.2;
/// It waits for a vehicle ahead nearer than this, metres from middle to middle, and this near the way its nose
/// points, radians; but no longer than this on end, seconds.
const KEEPS_BEHIND: f32 = 25.0;
const AHEAD: f32 = 0.5;
const WAITS_FOR: f32 = 20.0;
/// How near the middle line of a strip something is on it, metres; and how high over it an aircraft still is in the way of the next.
const ON_STRIP: f32 = 15.0;
const LOW_OVER: f32 = 25.0;
/// How far right the middle of an aircraft waiting for the strip it takes off from is: on its way out, and on its way across.
const HOLDS_OUT: f32 = TAKE_OFF + 24.0;
const HOLDS_ACROSS: f32 = TAKE_OFF - 20.0;
/// It opens up once its nose is this near down the strip, radians, and leaves the ground with it this high from
/// this many times its stalling speed.
const LINED_UP: f32 = 0.08;
const LIFTS_FROM: f32 = 1.2;
const CLIMB_OUT: f32 = 0.24;
/// It is on its way once this high over the airfield, metres.
const AWAY: f32 = 45.0;
/// It leaves its stand with at least this share of its health.
const SEEN_TO: f32 = 0.95;
/// An aircraft with less than this share of its health left goes home, as one does with a wing, an engine or its tank hurt, and one that has
/// been out for this long, seconds.
const BADLY_HIT: f32 = 0.45;
const LONG_ENOUGH: f32 = 270.0;
/// It turns no further round than this at a time, radians: it banks into a level turn, and does not pull through a loop for what is behind it.
const TURNS_BY: f32 = 1.2;
/// The way in to land, points of the field: past the end of the strips on their right and round; and where those who come from
/// behind the strips join it. From further out along than `STRAIGHT_IN`, metres, they need not go round.
const ROUND: [[f32; 2]; 3] = [[-690.0, 235.0], [-860.0, 70.0], [-760.0, LANDING]];
const STRAIGHT_IN: f32 = -880.0;
/// How high over the airfield that is flown, metres, and how fast at most, m/s, and how near a point of it counts as there.
const CIRCUIT: f32 = 55.0;
const CIRCUIT_SPEED: f32 = 33.0;
const ROUNDS_AT: f32 = 110.0;
/// Where those who wait their turn to land circle, a point of the field, how far out and how high, metres.
const HOLDING: [f32; 2] = [-420.0, 460.0];
const HOLDING_OUT: f32 = 170.0;
const HOLDING_HIGH: f32 = 90.0;
/// How steeply it comes down to land, metres per metre, how far ahead it looks, metres, and under how many metres it
/// closes the throttle and lets itself down.
const GLIDE: f32 = 0.08;
const LOOKS_AHEAD: f32 = 60.0;
const FLARES: f32 = 5.0;
/// How many times its stalling speed it comes in to land at.
const APPROACHES_AT: f32 = 1.38;
/// Nearer than this to where it is to touch down, metres, it goes round again if it is this far to the side or this far
/// off its height, or the strip is taken.
const DECIDES: f32 = 190.0;
const OFF_LINE: f32 = 12.0;
const OFF_HEIGHT: f32 = 12.0;
/// On the ground it turns off the strip once this slow, m/s, by the next link with this much room to turn, metres.
const TURNS_OFF_AT: f32 = 8.0;
const ROOM_TO_TURN: f32 = 14.0;
/// On its way over the ground for this long without getting there, seconds, it is stuck.
const STUCK: f32 = 240.0;
/// A run to drop a load starts this far before where the load is let go of, metres, and is given up and flown again this far past it. It is
/// flown this fast, m/s, and the pilot looks this far ahead along it, metres.
const RUN_IN: f32 = 620.0;
const RUN_OUT: f32 = 380.0;
const RUN_SPEED: f32 = 33.0;
const RUN_AHEAD: f32 = 110.0;

/// The straight and level way a transport plane flies to drop its load: the point where that starts to run out of the hold, metres, the heading
/// over it, radians, and how high, metres over the sea.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub at: [f32; 2],
    pub yaw: f32,
    pub level: f32,
}

impl Run {
    /// How fast it is flown, m/s.
    pub const SPEED: f32 = RUN_SPEED;

    /// How far `at` is from the point still, along the run, and how far to the right of it, metres.
    pub fn left(&self, at: [f32; 2]) -> [f32; 2] {
        let (sin, cos) = self.yaw.sin_cos();
        let [x, z] = [at[0] - self.at[0], at[1] - self.at[1]];
        [x * sin + z * cos, x * cos - z * sin]
    }

    /// The point `far` metres before it, or after it for less than 0.
    pub fn before(&self, far: f32) -> [f32; 2] {
        let (sin, cos) = self.yaw.sin_cos();
        [self.at[0] + sin * far, self.at[1] + cos * far]
    }

    /// Where the pilot turns onto it.
    pub fn start(&self) -> [f32; 2] {
        self.before(RUN_IN)
    }
}

/// What a pilot is to do.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Task {
    /// Nothing yet: they wait with their aircraft.
    #[default]
    None,
    /// To circle over a place and go down on whoever is fighting there.
    Covers([f32; 2]),
    /// To bomb a place, whoever is in it, until they have no more bombs.
    Bombs([f32; 2]),
    /// To drop what they carry, until they are told that it is out.
    Drops(Run),
}

/// How far they have come with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Stands,
    TaxiesOut,
    TakesOff,
    /// Off to where the task is, and doing it.
    Flies,
    /// On the way home, and waiting for the strip.
    ComesHome,
    /// Round to the start of the strip.
    Approaches,
    Lands,
    TaxiesIn,
    /// Stuck somewhere on the ground: it will not get home by itself.
    Lost,
}

/// A pilot's part in the work of an airfield.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mission {
    /// Their airfield, by its number in the world (`WorldFile::airfields`), and their stand, a point of the field, metres.
    pub field: usize,
    pub stand: [f32; 2],
    pub task: Task,
    pub stage: Stage,
    /// How long they have been at that stage, ticks.
    pub ticks: u32,
    /// The point of their way they are making for, and which link they leave the strip by, metres along.
    leg: usize,
    link: f32,
    /// How long they have waited for whoever is in the way, ticks.
    waited: u32,
}

impl Mission {
    pub fn at(field: usize, stand: [f32; 2]) -> Self {
        Self { field, stand, ..Self::default() }
    }

    /// The same with another task: none for one who is to come home, or not to set out.
    pub fn sent(self, task: Task) -> Self {
        Self { task, ..self }
    }

    /// Whether they have turned onto their run to drop a load, which stays where it is from then on.
    pub fn on_run(&self) -> bool {
        self.stage == Stage::Flies && matches!(self.task, Task::Drops(_)) && self.leg > 0
    }

    fn enter(&mut self, stage: Stage) {
        (self.stage, self.ticks, self.leg, self.waited) = (stage, 0, 0, 0);
    }
}

/// Whether nothing but `vid` is on the strip whose middle line is `line` metres right, between `from` and `to` metres along, or low over it.
fn free(world: &World, field: &Field, vid: u32, line: f32, [from, to]: [f32; 2]) -> bool {
    world.entities.ids::<With<Vehicle>>().into_iter().filter(|&other| other != vid).filter_map(|other| world.physics.car_pose(other)).all(|pose| {
        let [u, v] = field.local([pose.position[0], pose.position[2]]);
        (v - line).abs() > ON_STRIP || u < from || u > to || pose.position[1] - field.base > LOW_OVER
    })
}

/// The missions of the other pilots of airfield `field` who are up with their aircraft.
fn others(world: &World, id: u32, field: usize) -> impl Iterator<Item = (u32, Mission)> {
    let theirs = |(&NetId(other), bot): (&NetId, &Bot)| bot.mission.filter(|mission| mission.field == field && other != id).map(|mission| (other, mission));
    let mut others: Vec<(u32, Mission)> = world.entities.scan::<(&NetId, &Bot), (), _>(|bots| bots.filter_map(theirs).collect()).unwrap_or_default();
    others.sort_unstable_by_key(|&(other, _)| other);
    others.into_iter()
}

/// Whether something stands or taxies just ahead of `vid`, which it is to wait for.
fn blocked(world: &World, vid: u32, pose: &CarPose) -> bool {
    world.physics.cars_within([pose.position[0], pose.position[2]], KEEPS_BEHIND).filter(|&other| other != vid).any(|other| {
        let Some(theirs) = world.physics.car_pose(other) else { return false };
        let far = distance_2d(pose.position, theirs.position);
        let ahead = wrap_angle(heading(pose.position, theirs.position) - pose.yaw()).abs() < AHEAD;
        // Of two that wait for each other, the first goes.
        let waits_too = vec3::length(theirs.velocity) < 0.5 && wrap_angle(heading(theirs.position, pose.position) - theirs.yaw()).abs() < AHEAD && vid < other;
        far < KEEPS_BEHIND && ahead && !waits_too
    })
}

/// The input that taxies `pose` down `way` from its point `leg` on, no faster than `most` m/s.
fn taxi(way: &[[f32; 2]], leg: &mut usize, pose: &CarPose, most: f32, idle: InputFrame) -> InputFrame {
    let at = [pose.position[0], pose.position[2]];
    let far = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    // How far it has come along the line to a point from the one before it, and how long that is, metres.
    let along = |leg: usize| {
        let (from, to) = (way[leg - 1], way[leg]);
        let length = far(from, to).max(0.1);
        (((at[0] - from[0]) * (to[0] - from[0]) + (at[1] - from[1]) * (to[1] - from[1])) / length, length)
    };
    // On to the next point once this one is near enough to turn for.
    while *leg + 1 < way.len() && (far(at, way[*leg]) < STEERS_FOR || *leg > 0 && along(*leg).0 > along(*leg).1 - STEERS_FOR) {
        *leg += 1;
    }
    let to = way[*leg];
    // Along the line to it, a little way ahead. The line goes on past its end, so that a stand is come into straight.
    let goal = match leg.checked_sub(1).map(|before| way[before]) {
        Some(from) => {
            let (gone, length) = along(*leg);
            let ahead = (gone + STEERS_FOR).max(0.0) / length;
            [from[0] + (to[0] - from[0]) * ahead, from[1] + (to[1] - from[1]) * ahead]
        }
        None => to,
    };
    let off = wrap_angle(heading(pose.position, [goal[0], 0.0, goal[1]]) - pose.yaw());
    let fast = lerp(TAXIES, CORNERS, off.abs() / 0.5).max(CORNERS).min(most);
    let speed = pose.forward_speed;
    let buttons = if speed > fast + SLACK[1] || most <= 0.0 { BUTTON_RUN } else if speed < fast - SLACK[0] { BUTTON_JUMP } else { 0 };
    InputFrame { buttons, yaw: to_mrad(pose.yaw()), pitch: 0, ..controls(0.0, -off * STEER_GAIN, false, idle) }
}

/// How fast something may go that is to stop in `left` metres, m/s.
fn slows(left: f32) -> f32 {
    if left < STOPS { 0.0 } else { (2.0 * BRAKES * left).sqrt() }
}

/// The input that flies towards `yaw` and `pitch` with the throttle full, at cruise or closed (1, 0 or -1).
fn look(yaw: f32, pitch: f32, throttle: i8, idle: InputFrame) -> InputFrame {
    let buttons = match throttle {
        1 => BUTTON_JUMP,
        -1 => BUTTON_RUN,
        _ => 0,
    };
    InputFrame { yaw: to_mrad(yaw), pitch: to_mrad(pitch), buttons, ..controls(0.0, 0.0, false, idle) }
}

/// The input of the pilot `id` of aircraft `vid`, who is based at an airfield.
pub(super) fn work(world: &World, id: u32, bot: &mut Bot, vid: u32, pose: &CarPose, idle: InputFrame) -> InputFrame {
    let Some(mut mission) = bot.mission else { return idle };
    let Some(field) = world.map.airfields.get(mission.field).map(Field::of) else { return idle };
    let Some(kind) = world.entities.get::<Vehicle>(vid).map(|vehicle| vehicle.kind) else { return idle };
    let Some(airframe) = vehicle_def(kind).spec.airframe.as_ref().filter(|_| vehicle_def(kind).spec.lift == Lift::Wing) else { return idle };
    let at = field.local([pose.position[0], pose.position[2]]);
    let high = pose.position[1] - field.base;
    let speed = pose.forward_speed;
    let parked = InputFrame { yaw: to_mrad(pose.yaw()), pitch: 0, ..look(pose.yaw(), 0.0, -1, idle) };
    mission.ticks += 1;
    let whole = world.entities.get::<Health>(vid).map_or(0.0, |health| f32::from(health.hp) / f32::from(health.max.max(1)));
    let hurt = crate::mechanics::armor::part_hurt(world, vid);
    let racks = || vehicle_def(kind).mounts.iter().enumerate().filter_map(|(n, def)| Some((n, u32::from(def.ammo?.full))));
    let rack: u32 = racks().map(|(_, full)| full).sum();
    let bombs: u32 = world.entities.get::<Mounts>(vid).map_or(0, |mounts| racks().filter_map(|(n, _)| mounts.state.get(n)).map(|mount| u32::from(mount.ammo)).sum());
    let seconds = |s: f32| (s * TICK_RATE as f32) as u32;
    let world_way = |way: &[[f32; 2]]| way.iter().map(|&point| field.world(point)).collect::<Vec<_>>();

    let input = match mission.stage {
        Stage::Stands => {
            // Not before it is whole again and has all its bombs.
            if mission.task != Task::None && whole > SEEN_TO && !hurt && bombs >= rack {
                mission.enter(Stage::TaxiesOut);
            }
            parked
        }
        Stage::TaxiesOut => {
            let way = way_out(mission.stand);
            // It stops short of the strip until that is free.
            let short = at[1] - HOLDS_OUT;
            let holds = at[0] < LINKS[0] + 12.0 && short > -STOPS && !free(world, &field, vid, TAKE_OFF, [-STRIP[0] / 2.0 - 10.0, STRIP[0] / 2.0 + 40.0]);
            let waits = wait(world, &mut mission, vid, pose);
            let most = if waits { 0.0 } else if holds { slows(short) } else { TAXIES };
            let input = taxi(&world_way(&way), &mut mission.leg, pose, most, idle);
            if mission.leg == way.len() - 1 && wrap_angle(field.yaw - pose.yaw()).abs() < LINED_UP && (at[1] - TAKE_OFF).abs() < 3.0 {
                mission.enter(Stage::TakesOff);
            }
            input
        }
        Stage::TakesOff => {
            let rises = speed > airframe.stall_speed * LIFTS_FROM;
            let aside = ((at[1] - TAKE_OFF) / LOOKS_AHEAD).atan();
            let yaw = field.yaw + aside;
            let input = look(yaw, if rises { CLIMB_OUT } else { 0.0 }, 1, idle);
            if high > AWAY && at[0] > STRIP[0] / 2.0 {
                mission.enter(Stage::Flies);
                bot.sortie = Default::default();
            } else if mission.ticks > seconds(25.0) && world.physics.car_grounded(vid) {
                mission.enter(Stage::Lost);
            }
            // Until the wings bite it is the wheels that steer.
            let steers = if rises { 0.0 } else { -wrap_angle(yaw - pose.yaw()) * STEER_GAIN };
            InputFrame { strafe: controls(0.0, steers, false, idle).strafe, ..input }
        }
        Stage::Flies => {
            let spent = matches!(mission.task, Task::Bombs(_)) && bombs == 0;
            // One with a load goes on with it for as long as it flies.
            let gives_up = hurt || whole < BADLY_HIT || mission.ticks > seconds(LONG_ENOUGH);
            if spent || gives_up && !matches!(mission.task, Task::Drops(_)) || mission.task == Task::None {
                mission.enter(Stage::ComesHome);
            }
            match mission.task {
                Task::Drops(run) => {
                    let here = [pose.position[0], pose.position[2]];
                    let ([left, aside], start) = (run.left(here), run.start());
                    if mission.leg == 0 {
                        mission.leg = usize::from((here[0] - start[0]).hypot(here[1] - start[1]) < ROUNDS_AT);
                    } else if left < -RUN_OUT {
                        mission.leg = 0;
                    }
                    if mission.leg == 0 {
                        fly_level(world, vid, pose, heading(pose.position, [start[0], 0.0, start[1]]), run.level, f32::MAX, idle)
                    } else {
                        fly_level(world, vid, pose, run.yaw + (aside / RUN_AHEAD).atan(), run.level, RUN_SPEED, idle)
                    }
                }
                Task::Bombs(place) => super::pilot::raid(world, id, bot, vid, pose, place, idle),
                Task::Covers(place) => {
                    if bot.route.last() != Some(&place) {
                        bot.route = vec![place];
                    }
                    super::pilot::fly(world, id, bot, vid, pose, idle)
                }
                Task::None => look(pose.yaw(), 0.1, 0, idle),
            }
        }
        Stage::ComesHome => {
            // Whoever is worst off goes first, and otherwise whoever has waited longest.
            let taken = others(world, id, mission.field).any(|(_, other)| matches!(other.stage, Stage::Approaches | Stage::Lands));
            let first = others(world, id, mission.field).filter(|(_, other)| other.stage == Stage::ComesHome).all(|(other, theirs)| (theirs.ticks, id) <= (mission.ticks, other));
            let near = (at[0] - HOLDING[0]).hypot(at[1] - HOLDING[1]) < 900.0;
            if near && !taken && (first || hurt || whole < BADLY_HIT) {
                mission.enter(Stage::Approaches);
                mission.leg = if at[0] < STRAIGHT_IN { ROUND.len() - 1 } else { 0 };
            }
            let level = field.base + HOLDING_HIGH + 12.0 * (id % 4) as f32;
            let [x, z] = field.world(HOLDING);
            let (dx, dz) = (x - pose.position[0], z - pose.position[2]);
            let out = dx.hypot(dz).max(1.0);
            // Round it to the right, as the way in goes.
            let inward = ((out - HOLDING_OUT) / HOLDING_OUT).clamp(-1.0, 1.0);
            let (rx, rz) = (dx / out, dz / out);
            let (hx, hz) = (rx * inward + rz * (1.0 - inward.abs()), rz * inward - rx * (1.0 - inward.abs()));
            fly_level(world, vid, pose, (-hx).atan2(-hz), level, if out < 400.0 { CIRCUIT_SPEED } else { f32::MAX }, idle)
        }
        Stage::Approaches => {
            let to = ROUND[mission.leg];
            if (at[0] - to[0]).hypot(at[1] - to[1]) < ROUNDS_AT {
                mission.leg += 1;
            }
            if mission.leg == ROUND.len() {
                mission.enter(Stage::Lands);
                look(pose.yaw(), 0.0, 0, idle)
            } else {
                let [x, z] = field.world(ROUND[mission.leg]);
                fly_level(world, vid, pose, heading(pose.position, [x, 0.0, z]), field.base + CIRCUIT, CIRCUIT_SPEED, idle)
            }
        }
        Stage::Lands => {
            let (to_go, aside) = (-STRIP[0] / 2.0 + TOUCHDOWN - at[0], at[1] - LANDING);
            // How high its middle is over its wheels as it stands.
            let stands = world.entities.get::<Vehicle>(vid).map_or(1.5, |vehicle| vehicle.home.0[1] - world.map.ground.height_at(vehicle.home.0[0], vehicle.home.0[2]));
            let height = high - stands;
            let down = world.physics.car_grounded(vid) && to_go < 150.0;
            let wanted = ((to_go - LOOKS_AHEAD) * GLIDE).clamp(0.0, CIRCUIT);
            let astray = aside.abs() > OFF_LINE || (height - to_go.max(0.0) * GLIDE).abs() > OFF_HEIGHT;
            let decides = !down && to_go < DECIDES && to_go > 0.0;
            if decides && (astray || !free(world, &field, vid, LANDING, [-STRIP[0] / 2.0, 40.0])) || (!down && to_go < -150.0) {
                // Up and round again.
                mission.enter(Stage::ComesHome);
            } else if down && speed < TURNS_OFF_AT {
                mission.enter(Stage::TaxiesIn);
                mission.link = LINKS.into_iter().find(|&link| link > at[0] + ROOM_TO_TURN).unwrap_or(LINKS[2]);
            }
            let yaw = field.yaw + (aside / LOOKS_AHEAD).atan().clamp(-0.6, 0.6);
            let settles = down || (height < FLARES && to_go < 40.0);
            let pitch = if down { 0.0 } else if settles { 0.03 } else { ((wanted - height) / LOOKS_AHEAD).atan().clamp(-0.25, 0.2) };
            let comes_in = airframe.stall_speed * APPROACHES_AT;
            let throttle = if settles || speed > comes_in + 1.0 { -1 } else if speed < comes_in - 1.0 { 1 } else { 0 };
            let input = look(yaw, pitch, throttle, idle);
            // The wheels hold it to the line once the wings no longer do.
            let steers = if down && speed < airframe.stall_speed * 0.8 { -wrap_angle(yaw - pose.yaw()) * STEER_GAIN } else { 0.0 };
            InputFrame { strafe: controls(0.0, steers, false, idle).strafe, ..input }
        }
        Stage::TaxiesIn => {
            let way = way_in(mission.link, mission.stand);
            let short = HOLDS_ACROSS - at[1];
            let holds = mission.leg == 1 && short > -STOPS && !free(world, &field, vid, TAKE_OFF, [-STRIP[0] / 2.0, STRIP[0] / 2.0]);
            let last = mission.leg == way.len() - 1;
            // How much is left of the last stretch, into the stand.
            let left = if last {
                let (from, to) = (way[way.len() - 2], mission.stand);
                ((to[0] - at[0]) * (to[0] - from[0]) + (to[1] - at[1]) * (to[1] - from[1])) / (to[0] - from[0]).hypot(to[1] - from[1])
            } else {
                f32::MAX
            };
            let waits = wait(world, &mut mission, vid, pose);
            let most = if waits { 0.0 } else if holds { slows(short) } else { TAXIES.min(slows(left)) };
            let input = taxi(&world_way(&way), &mut mission.leg, pose, most, idle);
            if last && left < STOPS && speed < 0.5 {
                mission.enter(Stage::Stands);
                mission.task = Task::None;
            }
            input
        }
        Stage::Lost => parked,
    };
    if matches!(mission.stage, Stage::TaxiesOut | Stage::TaxiesIn) && mission.ticks > seconds(STUCK) {
        mission.enter(Stage::Lost);
    }
    bot.mission = Some(mission);
    let round = wrap_angle(from_mrad(input.yaw) - pose.yaw());
    InputFrame { yaw: to_mrad(pose.yaw() + round.clamp(-TURNS_BY, TURNS_BY)), ..input }
}

/// Whether the pilot of `vid` waits where they are for whoever is just ahead: for a while, and then goes on all the same.
fn wait(world: &World, mission: &mut Mission, vid: u32, pose: &CarPose) -> bool {
    let blocked = blocked(world, vid, pose);
    mission.waited = if blocked { mission.waited + 1 } else { mission.waited.saturating_sub(1) };
    blocked && mission.waited < (WAITS_FOR * TICK_RATE as f32) as u32
}

/// The input that flies towards `yaw` at the height `level`, metres, and no faster than `most` m/s, clear of the ground and of others.
fn fly_level(world: &World, vid: u32, pose: &CarPose, yaw: f32, level: f32, most: f32, idle: InputFrame) -> InputFrame {
    let along = (-pose.velocity[0]).atan2(-pose.velocity[2]);
    if let Some(pitch) = pulls_up(world, vid, pose).or_else(|| gives_way(world, vid, pose)) {
        return look(along, pitch, 1, idle);
    }
    let up = level - pose.position[1];
    let throttle = if up > 15.0 { 1 } else if pose.forward_speed > most { -1 } else { 0 };
    look(yaw, (up / 90.0).clamp(-0.25, 0.4), throttle, idle)
}

#[cfg(test)]
mod tests;
