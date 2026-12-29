//! The air drop of each side of a front (GAME-MODES.md#the-air-drop). Its transport plane waits on its stand until someone on the side calls it, once
//! in a battle: it flies to open ground near them and drops a squad there by parachute, a Strf 90 and a PBV 302 with their crews and the four
//! riflemen who go with them. How the pilot flies is `bots::airfield`, and how the load leaves the aeroplane `mechanics::airdrop`.
//!
//! The squad is a platoon like the others from then on. It holds the ground it came down on for a while, goes with whoever pushes on from there, and
//! is then the staff's to send about. What falls of it does not come back.

use super::*;
use crate::mechanics::{Ghost, Run, Stage, Task, airdrop};
use platoon::{State as Doing, UNLOADING};
use shared::airfield::Field;
use shared::consts::{DROP_AWAY, DROP_COMING, DROP_NONE, DROP_READY, DROP_SPENT, KIND_CARGO_PLANE};
use shared::protocol::{NOTICE_ALARM, NOTICE_ORDER};
use shared::quant::wrap_angle;
use std::f32::consts::TAU;

/// The vehicles it brings, the first out first, and the seats of the transport the riflemen sit in.
const VEHICLES: [u8; 2] = [KIND_STRF, KIND_PBV];
const RIFLEMEN: std::ops::Range<usize> = 3..7;
/// How many soldiers it brings: two crew each vehicle.
pub(super) const SQUAD: usize = 2 * VEHICLES.len() + (RIFLEMEN.end - RIFLEMEN.start);
/// How far from whoever calls it the ground may be, metres, and how far apart the spots tried are.
const REACH: f32 = 250.0;
const APART: f32 = 8.0;
/// Nothing comes down nearer to anyone of its own on foot than this, metres, or this near an airfield.
const OFF_PEOPLE: f32 = 20.0;
const OFF_FIELDS: f32 = 30.0;
/// Nor nearer to the crown of a tree, metres: its canopies are wide.
const OFF_TREES: f32 = 7.0;
/// The ways over the ground that are tried, the straight one from the airfield first.
const WAYS: usize = 12;
/// How high over the ground it is dropped from, and how high over the hills on the way there the pilot keeps, metres.
const HIGH: f32 = 85.0;
const OVER_HILLS: f32 = 50.0;
/// The ground looks this far to either side of the run for hills, as far ahead as it goes, metres.
const HILLS_APART: f32 = 25.0;
/// It keeps this far from the edge of the world, metres.
const OFF_THE_EDGE: f32 = 60.0;
/// Whoever called it has moved so far that the ground is looked for again, metres.
const MOVED: f32 = 40.0;
/// It lets go only if it flies this near its line, metres, and the way it is to, radians, and no later than so long after it could, seconds.
const ASTRAY: f32 = 22.0;
const ASKEW: f32 = 0.2;
const TOO_LATE: f32 = 0.8;
/// How long the squad holds where it came down, seconds, and how wide round it, metres.
const HOLDS: u32 = 180;
const GROUND: f32 = 30.0;
/// The riflemen come down this far to either side of their vehicle, metres.
const BESIDE_IT: f32 = 22.0;
/// The fallen of the squad lie there for this long, seconds.
const LIES: u32 = 60;
/// How long it takes from the call until it is on its way, and from the start of the strip, seconds, over what the way itself takes: for telling when it comes.
const GETS_OFF: [f32; 2] = [40.0, 20.0];
const FLIES_AT: f32 = 36.0;
/// The staff of a side with no people calls it itself this long into the battle, seconds, for ground this far behind the checkpoint
/// it attacks, metres.
const STAFF_CALLS: u32 = 8 * 60;
const BEHIND: f32 = 130.0;

/// The ground a squad is dropped on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Zone {
    /// Where each of the vehicles comes down, metres, and how high the ground is there.
    to: [[f32; 2]; 2],
    floor: f32,
    run: Run,
}

impl Zone {
    fn middle(&self) -> [f32; 2] {
        [0, 1].map(|i| (self.to[0][i] + self.to[1][i]) / 2.0)
    }
}

/// A drop that has been called.
#[derive(Clone, Copy, Debug)]
pub(super) struct Called {
    /// Who called it, if it was a person, and where they were when the ground was found.
    by: Option<u32>,
    near: [f32; 2],
    zone: Zone,
    /// Ticks until the last of the vehicles is down, once it has begun.
    left: u32,
}

/// How far it has come.
#[derive(Clone, Copy, Debug, Default)]
pub(super) enum State {
    #[default]
    Ready,
    /// On its way.
    Comes(Called),
    /// Letting go of its load, or that is still in the air: platoon `p`.
    Drops(Called, usize),
    /// The squad, platoon `p`, holds where it came down for so many ticks more, or goes with a person already.
    Holds { p: usize, left: u32, led: bool },
    /// It has been used, or is lost.
    Spent,
}

impl Director {
    /// The transport plane of `side`, by its number among its vehicles.
    fn transport(&self, side: usize) -> Option<usize> {
        self.units[side].iter().position(|unit| unit.kind == KIND_CARGO_PLANE)
    }

    /// The same, if it is on its stand with its pilot in it and nothing the matter with it.
    fn transport_ready(&self, world: &World, side: usize) -> Option<usize> {
        self.on_the_stands(world, side, KIND_CARGO_PLANE).into_iter().find(|&u| self.units[side][u].held == 0 && !world.entities.dead(self.units[side][u].vid))
    }

    /// The nearest ground to `near` that a squad of `side` can come down on.
    fn drop_zone(&self, world: &World, side: usize, near: [f32; 2]) -> Option<Zone> {
        let from = self.front.as_ref()?.fields[side].1.middle;
        let fields: Vec<Field> = world.map.airfields.iter().map(Field::of).collect();
        let on_foot = |(id, player): (u32, &Player)| (player.team == SIDES[side] && player.seat.is_none() && world.entities.alive(id)).then(|| flat(world, id))?;
        let friends: Vec<[f32; 2]> = world.entities.all::<Player>().filter_map(on_foot).filter(|&at| far(at, near) < REACH + 100.0).collect();
        // Most of a wood is nothing a ray meets.
        let wood = lift::Wood::of(trees(world, near, REACH + 2.0 * OFF_TREES + 60.0));
        let open = |spot: [f32; 2]| wood.near(spot, OFF_TREES).next().is_none() && friends.iter().all(|&at| far(at, spot) > OFF_PEOPLE) && !fields.iter().any(|field| field.covers(spot, OFF_FIELDS)) && lift::room(world, 0, spot);
        let falls = airdrop::comes_down(&VEHICLES, Run::SPEED, HIGH);
        let edge = world.map.half_extent as f32 / 100.0 - OFF_THE_EDGE;
        let height = |[x, z]: [f32; 2]| world.map.ground.height_at(x, z);
        let n = (REACH / APART) as i32;
        let mut spots: Vec<[f32; 2]> = (-n..=n).flat_map(|i| (-n..=n).map(move |j| [near[0] + i as f32 * APART, near[1] + j as f32 * APART])).filter(|&spot| far(spot, near) <= REACH).collect();
        spots.sort_by(|&a, &b| far(a, near).total_cmp(&far(b, near)));
        spots.into_iter().filter(|&spot| open(spot)).find_map(|first| {
            let straight = (from[0] - first[0]).atan2(from[1] - first[1]);
            (0..WAYS).map(|n| straight + n.div_ceil(2) as f32 * if n % 2 == 1 { 1.0 } else { -1.0 } * TAU / WAYS as f32).find_map(|yaw| {
                let line = Run { at: first, yaw, level: 0.0 };
                let second = line.before(falls[0].0 - falls[1].0);
                let run = Run { at: line.before(falls[0].0), ..line };
                if run.start().iter().any(|v| v.abs() > edge) || !open(second) {
                    return None;
                }
                let far_out = (far(run.start(), first) / HILLS_APART) as i32 + 6;
                let hills = (-6..=far_out).map(|k| height(line.before(k as f32 * HILLS_APART))).fold(f32::MIN, f32::max);
                let floor = height(first);
                Some(Zone { to: [first, second], floor, run: Run { level: (floor + HIGH).max(hills + OVER_HILLS), ..run } })
            })
        })
    }

    /// Player `id` calls the air drop of their side. They are told why, if it cannot come.
    pub fn call_airdrop(&mut self, game: &mut Game, id: u32) {
        let Some(battle) = game.world.battle.clone().filter(|battle| battle.is_front() && battle.ended.is_none()) else { return };
        let Some(player) = game.world.entities.get::<Player>(id).filter(|_| game.world.entities.alive(id) && !game.world.entities.has::<Ghost>(id)) else { return };
        let (Some(side), name) = (super::super::side_of(player.team), player.name.clone()) else { return };
        let Some(near) = flat(&game.world, id) else { return };
        let refused = match self.drops[side] {
            State::Ready => match (self.transport_ready(&game.world, side), self.drop_zone(&game.world, side, near)) {
                (None, _) => "The transport plane is not ready yet".to_owned(),
                (_, None) => format!("There is no open ground for an air drop within {REACH} m of you"),
                (Some(_), Some(zone)) => {
                    game.tell_side(side, NOTICE_ORDER, &format!("{name} has called the air drop: a Strf 90, a PBV 302 and four riflemen are on their way"));
                    return self.send_transport(game, &battle, side, Some(id), near, zone);
                }
            },
            State::Comes(_) | State::Drops(..) => "The air drop is on its way already".to_owned(),
            State::Holds { .. } | State::Spent => "There is one air drop in a battle, and yours has been used".to_owned(),
        };
        game.tell(id, NOTICE_SAY, &refused);
    }

    /// Mans the transport of `side` with its riflemen and sends it off.
    fn send_transport(&mut self, game: &mut Game, battle: &Battle, side: usize, by: Option<u32>, near: [f32; 2], zone: Zone) {
        let Some(u) = self.transport_ready(&game.world, side) else { return };
        let vid = self.units[side][u].vid;
        let home = flat(&game.world, vid).unwrap_or(battle.bases[side].at);
        for (n, wanted) in RIFLEMEN.enumerate() {
            let free = |world: &World| world.entities.get::<Seats>(vid).and_then(|seats| seats.free_from(wanted).or_else(|| seats.free_from(1)));
            let Some(index) = free(&game.world) else { break };
            let mut post = Post { dropped: true, rides: false, kit: rifles(2 + n % 2, n >= 2), ..Post::new(format!("Paratrooper {}", n + 1), home, None) };
            self.come_on(game, side, &mut post);
            if let Some(id) = post.bot {
                seat(&mut game.world, id, vid, index);
            }
            self.posts[side].push(post);
        }
        tracing::info!(side, ?by, ?zone, "air drop called");
        self.send_up(&mut game.world, side, &[u], Task::Drops(zone.run));
        self.drops[side] = State::Comes(Called { by, near, zone, left: 0 });
    }

    /// One tick of the air drop of `side`.
    pub(super) fn airdrop(&mut self, game: &mut Game, battle: &Battle, side: usize) {
        let half_second = game.world.tick.is_multiple_of(EVERY);
        self.drops[side] = match self.drops[side] {
            State::Comes(called) => self.comes(game, side, called),
            State::Drops(called, p) => self.drops_on(game, side, called, p),
            State::Holds { p, left, led } if half_second => {
                let goes_along = self.platoons[side][p].led.is_some();
                if left <= EVERY || led && !goes_along {
                    // The staff finds it something else to do, from the nearest place of its side.
                    self.platoons[side][p].reserve = true;
                    State::Spent
                } else {
                    State::Holds { p, left: left - EVERY, led: goes_along }
                }
            }
            state => state,
        };
        if half_second {
            self.staff_calls(game, battle, side);
            self.bury(game, side);
        }
    }

    /// The transport is on its way: the ground is looked for again as whoever called it moves on, until it is on its run, where it lets go.
    fn comes(&mut self, game: &mut Game, side: usize, mut called: Called) -> State {
        let world = &mut game.world;
        let up = self.transport(side).and_then(|u| Some((u, self.pilot(world, side, u)?.1))).filter(|&(u, mission)| !world.entities.dead(self.units[side][u].vid) && matches!(mission.task, Task::Drops(_)) && mission.stage != Stage::Lost);
        let Some((u, mission)) = up else {
            self.call(side, true, "The transport plane is lost, and the air drop with it".to_owned());
            return State::Spent;
        };
        let vid = self.units[side][u].vid;
        if !mission.on_run() {
            let now = called.by.filter(|&id| (world.tick + EVERY / 2).is_multiple_of(TICK_RATE) && world.entities.alive(id) && world.entities.get::<Player>(id).is_some_and(|player| player.team == SIDES[side] && player.seat.is_none_or(|seat| seat.vehicle != vid))).and_then(|id| flat(world, id));
            if let Some(near) = now.filter(|&now| far(now, called.near) > MOVED) {
                called.near = near;
                if let Some(zone) = self.drop_zone(world, side, near) {
                    called.zone = zone;
                    self.send_up(world, side, &[u], Task::Drops(zone.run));
                }
            }
            return State::Comes(called);
        }
        let Some(pose) = world.physics.car_pose(vid) else { return State::Comes(called) };
        let (zone, speed) = (called.zone, pose.velocity[0].hypot(pose.velocity[2]).max(1.0));
        let falls = airdrop::comes_down(&VEHICLES, speed, pose.position[1] - zone.floor);
        let [ahead, aside] = Run { at: zone.to[0], ..zone.run }.left([pose.position[0], pose.position[2]]);
        // Seconds until the first of them is to run out.
        let left = (ahead - falls[0].0) / speed;
        let steady = aside.abs() < ASTRAY && wrap_angle(pose.yaw() - zone.run.yaw).abs() < ASKEW;
        if !(airdrop::OPENS_FOR - TOO_LATE..=airdrop::OPENS_FOR).contains(&left) || !steady {
            return State::Comes(called);
        }
        called.left = ((left + falls[1].1) * TICK_RATE as f32) as u32;
        let p = self.let_go(game, side, vid, &zone, left);
        State::Drops(called, p)
    }

    /// The transport `plane` of `side` lets go of its load over `zone` in `left` seconds: a new platoon, whose number this is.
    fn let_go(&mut self, game: &mut Game, side: usize, plane: u32, zone: &Zone, left: f32) -> usize {
        let men: Vec<usize> = (0..self.posts[side].len()).filter(|&n| self.posts[side][n].dropped && self.posts[side][n].unit.is_none()).collect();
        let jumpers = men.iter().filter_map(|&n| self.posts[side][n].bot).collect();
        let vehicles = airdrop::let_go(&mut game.world, plane, &VEHICLES, &zone.to, jumpers, left);
        let mut units = Vec::new();
        for (n, (&vid, to)) in vehicles.iter().zip(zone.to).enumerate() {
            let kind = VEHICLES[n];
            let number = self.units[side].iter().filter(|unit| unit.kind == kind).count() + 1;
            let unit = Unit { dropped: true, out: true, ..Unit::new(vid, kind) };
            let (crew, riders) = crewed(&unit, self.units[side].len(), number, to, zone.run.yaw);
            let u = self.add_unit(&mut game.world, side, vid, unit);
            units.push(u);
            for post in crew {
                let mut post = Post { dropped: true, ..post };
                self.come_on(game, side, &mut post);
                if let (Some(id), Some((_, index))) = (post.bot, post.unit) {
                    airdrop::man(&mut game.world, id, vid, index);
                }
                self.posts[side].push(post);
            }
            // Those who jump are its troops, one to come down on either side of it.
            let (sin, cos) = zone.run.yaw.sin_cos();
            for ((rider, &man), aside) in riders.into_iter().zip(men.iter().skip(2 * n)).zip([-BESIDE_IT, BESIDE_IT]) {
                self.posts[side][man].unit = rider.unit;
                if let Some(id) = self.posts[side][man].bot {
                    send(&mut game.world, id, vec![[to[0] + cos * aside, to[1] - sin * aside]]);
                }
            }
        }
        squad::muster(&mut self.posts[side], &self.units[side]);
        let holds = Some((Place { name: String::new(), at: zone.middle(), radius: GROUND }, true));
        self.platoons[side].push(Platoon { orders: holds.clone(), place: holds, state: Doing::Fighting, strength: units.len(), ..Platoon::new(units) });
        self.platoons[side].len() - 1
    }

    /// Whether any vehicle of platoon `p` of `side` is still on its way down.
    pub(super) fn in_the_air(&self, world: &World, side: usize, p: usize) -> bool {
        self.platoons[side][p].units.iter().any(|&u| airdrop::in_the_air(world, self.units[side][u].vid))
    }

    /// The load leaves the aeroplane and comes down.
    fn drops_on(&mut self, game: &mut Game, side: usize, mut called: Called, p: usize) -> State {
        called.left = called.left.saturating_sub(1);
        let transport = self.transport(side);
        if transport.is_some_and(|u| airdrop::letting_go(&game.world, self.units[side][u].vid)) || self.in_the_air(&game.world, side, p) {
            return State::Drops(called, p);
        }
        if let Some(u) = transport {
            self.call_back(&mut game.world, side, &[u]);
        }
        let units = self.platoons[side][p].units.clone();
        if units.iter().all(|&u| game.world.physics.car_pose(self.units[side][u].vid).is_none()) {
            self.call(side, true, "The transport plane is lost, and the air drop with it".to_owned());
            return State::Spent;
        }
        for u in units {
            let unit = &mut self.units[side][u];
            (unit.spot, unit.unloads, unit.still, unit.nowhere) = (None, UNLOADING * TICK_RATE, 0, 0);
        }
        self.platoons[side][p].begin(Doing::Fighting);
        game.tell_side(side, NOTICE_ORDER, "The air drop is down");
        State::Holds { p, left: HOLDS * TICK_RATE, led: false }
    }

    /// The staff of a side with no people on it calls its own drop once: to go along with an attack.
    fn staff_calls(&mut self, game: &mut Game, battle: &Battle, side: usize) {
        self.fought += if side == 0 { EVERY } else { 0 };
        let people = || game.world.entities.all::<Player>().any(|(id, player)| player.team == SIDES[side] && human(&game.world, id));
        if self.fought < STAFF_CALLS * TICK_RATE || !matches!(self.drops[side], State::Ready) || battle.ended.is_some() || people() || self.transport_ready(&game.world, side).is_none() {
            return;
        }
        let Some(place) = self.front.as_ref().and_then(|front| front.desks[side].attacks()).map(|n| battle.place(n)) else { return };
        let home = battle.bases[side].at;
        let back = (place.radius + BEHIND) / far(place.at, home).max(1.0);
        let near = [0, 1].map(|i| place.at[i] + (home[i] - place.at[i]) * back);
        if let Some(zone) = self.drop_zone(&game.world, side, near) {
            self.send_transport(game, battle, side, None, near, zone);
            game.tell_side(1 - side, NOTICE_ALARM, &format!("The enemy's transport plane is up: they drop a squad near {}", place.name));
        }
    }

    /// Those of the squad of `side` who fell a while ago are gone: nobody comes in their place.
    fn bury(&mut self, game: &mut Game, side: usize) {
        for post in self.posts[side].iter_mut().filter(|post| post.dropped) {
            let Some(id) = post.bot.filter(|&id| !game.world.entities.alive(id)) else { continue };
            post.waited += EVERY;
            if post.waited > LIES * TICK_RATE {
                game.remove_bot(id);
                post.bot = None;
            }
        }
    }

    /// What `side` is told of its air drop: `DROP_*`, where it comes down, and the seconds until then.
    pub(super) fn drop_told(&self, world: &World, side: usize) -> (u8, [f32; 2], u16) {
        let off = |called: &Called| {
            let Some((vid, mission)) = self.transport(side).and_then(|u| Some((self.units[side][u].vid, self.pilot(world, side, u)?.1))) else { return 0.0 };
            let (zone, here) = (called.zone, flat(world, vid).unwrap_or_default());
            let falls = airdrop::comes_down(&VEHICLES, Run::SPEED, HIGH).last().map_or(0.0, |&(_, falls)| falls);
            let to_run = if mission.on_run() { zone.run.left(here)[0].max(0.0) } else { far(here, zone.run.start()) + far(zone.run.start(), zone.run.at) };
            let spent = mission.ticks as f32 / TICK_RATE as f32;
            let gets_off = match mission.stage {
                Stage::Stands => GETS_OFF[0],
                Stage::TaxiesOut => (GETS_OFF[0] - spent).max(GETS_OFF[1]),
                Stage::TakesOff => (GETS_OFF[1] - spent).max(0.0),
                _ => 0.0,
            };
            gets_off + to_run / FLIES_AT + falls
        };
        match &self.drops[side] {
            _ if self.front.is_none() => (DROP_NONE, [0.0; 2], 0),
            State::Ready => (if self.transport_ready(world, side).is_some() { DROP_READY } else { DROP_AWAY }, [0.0; 2], 0),
            State::Comes(called) => (DROP_COMING, called.zone.middle(), off(called).ceil() as u16),
            State::Drops(called, _) => (DROP_COMING, called.zone.middle(), called.left.div_ceil(TICK_RATE) as u16),
            State::Holds { .. } | State::Spent => (DROP_SPENT, [0.0; 2], 0),
        }
    }
}

#[cfg(test)]
mod tests;
