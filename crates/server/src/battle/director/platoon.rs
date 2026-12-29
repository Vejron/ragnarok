//! The platoons an army fights in: two or three vehicles, and the troops in the back of one of them, that
//! make ready together, drive to the front in a column, spread out in a line when they meet the enemy and
//! come at a point from a side of their own. One that has been shot to pieces falls back and makes ready again.
//! A platoon of mortar carriers, a battery, goes with the others but stays far behind them, and so does an ambulance. One near a person who
//! pushes on for the next place follows them there, whatever its orders were.

use super::*;
use crate::mechanics::Ghost;

/// What a platoon is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum State {
    /// At the rally, waiting for all its vehicles.
    Forming,
    /// On the road, in a column.
    Marching,
    /// Spread out where it is going, or on its way in.
    Fighting,
    /// What is left of it on its way back to the rally.
    FallingBack,
}

/// The side a platoon comes at a place from, seen from where its army does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wing {
    Front,
    Left,
    Right,
}

impl Wing {
    /// How far round the place that is from straight on, radians.
    pub(super) fn turn(self) -> f32 {
        match self {
            Wing::Front => 0.0,
            Wing::Left => -ROUND,
            Wing::Right => ROUND,
        }
    }
}

/// How far round a place a flanking platoon goes, radians.
const ROUND: f32 = 1.35;
/// A platoon leaves the road and spreads out this near where it is going, metres, or this near once it has
/// met the enemy.
const SPREADS_FROM: f32 = 150.0;
const MET_FROM: f32 = 300.0;
/// It lines up this far outside the edge of the place before it goes in, metres, with this much between
/// two vehicles.
const LINES_UP: f32 = 70.0;
const APART: f32 = 27.0;
/// The line is never nearer another vehicle of the army than this, metres.
const ROOM: f32 = 13.0;
/// It goes in once the most of it is within this of its line, metres, or after this long, seconds. For as long as
/// `TOGETHER` it waits, firing, for the other platoons on their way to the same place that are this near it, metres,
/// so that they go in from all their sides at once.
const IN_LINE: f32 = 25.0;
const LINED_UP_BY: u32 = 55;
const TOGETHER: u32 = 40;
const ON_THEIR_WAY: f32 = 550.0;
/// With the enemy in sight half the platoon stands and fires while the other half drives, this long at a time, seconds.
const BOUND: u32 = 6;
/// The next platoon leaves this long after the last, seconds, and on the offensive.
const NEXT: u32 = 20;
const NEXT_PRESSED: u32 = 12;
/// A column this long waits for its last, metres, but not for one that is further behind than `LEFT_BEHIND`; and a vehicle that has stood
/// still this long is not waited for, seconds.
const STRAGGLES: f32 = 75.0;
const LEFT_BEHIND: f32 = 250.0;
const STUCK: u32 = 8;
/// A crew whose vehicle has stood there for this long, unable to move, leaves it once there is nobody to fight from it, seconds; and one that
/// does not get it loose from what it has stuck in, for `STUCK_FOR` seconds.
const GIVES_UP: u32 = 20;
const STUCK_FOR: u32 = 60;
/// This far from where it was it has got somewhere, metres: one that has driven into a hole in a house may rock to and fro there for as long as it is let.
const SOMEWHERE: f32 = 12.0;
/// Standing further than this from where it was sent it is not there, metres: nearer it may have found its friends in the way.
const STOPS_SHORT: f32 = 40.0;
/// What is left of a platoon makes ready where it stands if it is not back by then, seconds: at the rally of a line, and all the way back at
/// the airfield of a front.
const BACK_BY: u32 = 75;
const HOME_BY: u32 = 420;
/// This near its place in the car park it has parked, metres.
const PARKED: f32 = 10.0;
/// How long a carrier waits for its troops to climb in or out, seconds, and from how near they come, metres.
const BOARDING: u32 = 14;
pub(super) const UNLOADING: u32 = 5;
pub(super) const RIDES_ON: f32 = 60.0;
/// Further than this it goes by road, metres, unless it is going round a place. A way across country may be this many times as long
/// as straight there, and `DETOUR_OVER` metres more, or it is no way.
const BY_ROAD: f32 = 260.0;
const ROUND_FROM: f32 = 480.0;
const DETOUR: f32 = 1.6;
const DETOUR_OVER: f32 = 40.0;
/// The most cells of the vehicles' grid looked at for the ways of one platoon in one go: the rest of it is told the way half a second later.
pub(super) const LOOKED_AT: usize = 9_000;
/// Nearer the road than this, and no further above or below it than that, a vehicle drives straight to it, metres.
const BY_THE_ROAD: f32 = 12.0;
const LEVEL_WITH_IT: f32 = 1.2;
/// One of a column goes before the one ahead of it when it has this much less way left, metres.
const PASSED: f32 = 6.0;
/// A battery stands this far from the middle of the place the others fight over, metres, back along the way home, and
/// each of it this far to a side of the road. It tries further back this much at a time, up to so many times.
const STANDS_OFF: f32 = 240.0;
/// An ambulance stands nearer, metres: nobody aims at it, and the wounded are to get to it.
const AMBULANCE_OFF: f32 = 150.0;
const OFF_ROAD: f32 = 16.0;
const FURTHER: f32 = 9.0;
/// A drone operator stands a little further off the road than the mortars, and this far from anything else of the army, metres.
const OPERATOR_OFF_ROAD: f32 = 25.0;
const OPERATOR_ROOM: f32 = 7.0;
const FURTHER_TIMES: usize = 5;
/// The air over a tube that is to fire must be clear this far, metres, at this slope up towards the enemy.
const CLEAR_OVERHEAD: f32 = 60.0;
const LOWEST_LOB: f32 = 1.0;
/// It goes back once nobody has been ahead of it for this long, seconds, or an enemy's vehicle is this near, metres.
const ALONE: u32 = 20;
const PRESSED: f32 = 100.0;

pub(super) struct Platoon {
    pub units: Vec<usize>,
    /// What the staff of a front has told it to do: the place to go to, and whether to hold it rather than take it. Without any it
    /// waits at its airfield.
    pub orders: Option<(Place, bool)>,
    /// Whether it has done what it was told and waits where that left it, near the enemy, for something else to do.
    pub reserve: bool,
    /// The way it goes there across country.
    pub track: country::Track,
    /// Whether it is the garrison of a checkpoint of a front ([`garrison`]).
    pub garrison: bool,
    /// Where it parks at its airfield.
    pub parks: Option<[f32; 2]>,
    pub state: State,
    /// Ticks it has been doing that.
    pub since: u32,
    /// Where it is sent, and whether to hold it rather than take it.
    pub place: Option<(Place, bool)>,
    pub wing: Wing,
    /// Whether it has lined up and is going in.
    pub inside: bool,
    /// How many vehicles it set out with.
    pub strength: usize,
    /// Whether it was shot to pieces in the enemy's offensive that is on: it waits that out.
    pub fell: bool,
    /// Ticks a battery has been out with no other platoon ahead of it.
    pub alone: u32,
    /// The person it follows, if any.
    pub led: Option<Led>,
}

/// A person whose push a platoon follows, the place they are going for and the last one behind them that their side holds, by their numbers
/// in [`Battle::places`], the ticks since they last pushed on, and whether they are close in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Led {
    pub by: u32,
    to: usize,
    from: usize,
    hangs_back: u32,
    close_in: bool,
}

/// A person leads who is this near the next place to take, metres, and this far out past the last their side holds.
const LEADS_FROM: f32 = 450.0;
const OUT_BY: f32 = 20.0;
/// The platoon that follows them is within this of them, metres, and does so until it is this far away.
const JOINS_WITHIN: f32 = 250.0;
const LOSES_AT: f32 = 600.0;
/// When they have not pushed on for this long it waits for them where the front is, and after this long goes its own way, seconds.
const WAITS_AFTER: u32 = 5;
const LEAVES_AFTER: u32 = 20;

impl Platoon {
    pub fn new(units: Vec<usize>) -> Self {
        Self { units, orders: None, reserve: false, track: Default::default(), garrison: false, parks: None, state: State::Forming, since: 0, place: None, wing: Wing::Front, inside: false, strength: 0, fell: false, alone: 0, led: None }
    }

    pub fn begin(&mut self, state: State) {
        (self.state, self.since, self.inside) = (state, 0, false);
    }

    /// Out from the `place` it is sent to the way it comes at it, or towards the enemy when it `holds` that, one metre long.
    pub fn faces(&self, battle: &Battle, side: usize, place: &Place, holds: bool) -> [f32; 2] {
        turned(self.comes(battle, side, place, holds), if holds { 0.0 } else { self.wing.turn() })
    }

    /// The same for all the platoons that come at it by the front.
    fn comes(&self, battle: &Battle, side: usize, place: &Place, holds: bool) -> [f32; 2] {
        self.track.comes_at(place.at).filter(|_| !holds).unwrap_or_else(|| out_from(battle, side, place, holds))
    }
}

/// The direction from `a` to `b`, one metre long.
fn towards(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    let d = far(a, b).max(1e-3);
    [(b[0] - a[0]) / d, (b[1] - a[1]) / d]
}

pub(super) fn turned([x, z]: [f32; 2], by: f32) -> [f32; 2] {
    let (sin, cos) = by.sin_cos();
    [x * cos - z * sin, x * sin + z * cos]
}

/// Out from `place` the way `side` comes to it, one metre long: from where it is itself, or towards the enemy when it `holds` the place.
pub(super) fn out_from(battle: &Battle, side: usize, place: &Place, holds: bool) -> [f32; 2] {
    if battle.is_front() {
        // The enemy comes from the nearest place of theirs.
        let theirs = || battle.nearest_held(1 - side, place.at).map_or(battle.bases[1 - side].at, |n| battle.place(n).at);
        return towards(place.at, if holds { theirs() } else { battle.bases[side].at });
    }
    let home = if battle.front(side).name == place.name { battle.bases[side].at } else { battle.front(side).at };
    towards(place.at, if holds { battle.target(side).at } else { home })
}

/// Where the `n`-th of `count` vehicles stands in a line across `out` (the way it looks from the place), `back`
/// metres from the middle of `place`.
pub(super) fn in_line(place: &Place, out: [f32; 2], back: f32, apart: f32, n: usize, count: usize) -> [f32; 2] {
    let along = (n as f32 - (count as f32 - 1.0) / 2.0) * apart;
    [place.at[0] + out[0] * back - out[1] * along, place.at[1] + out[1] * back + out[0] * along]
}

/// The way across country from `from` to `to` for a vehicle of `kind`, round houses, deep water, banks and ditches, if there is one that is not a
/// long way round. What is looked at for it is taken from `budget`.
pub(super) fn across(world: &mut World, kind: u8, from: [f32; 3], to: [f32; 3], budget: &mut usize) -> Option<Vec<[f32; 2]>> {
    let World { tracks, physics, map, .. } = world;
    let way = tracks.find_way(physics, map, from, to, kind, budget)?;
    let (from, to) = ([from[0], from[2]], [to[0], to[2]]);
    let long = way.iter().fold((0.0, from), |(long, last), &next| (long + far(last, next), next)).0;
    (long < DETOUR * far(from, to) + DETOUR_OVER).then_some(way)
}

impl Director {
    /// What each platoon of `side` is doing, in a few letters, for a test to print.
    #[cfg(test)]
    pub fn platoons(&self, side: usize) -> String {
        let one = |platoon: &Platoon| {
            let doing = match (platoon.state, platoon.inside) {
                (State::Forming, _) => "form",
                (State::Marching, _) => "march",
                (State::Fighting, false) => "line",
                (State::Fighting, true) => "in",
                (State::FallingBack, _) => "back",
            };
            let out = platoon.units.iter().filter(|&&u| self.units[side][u].out).count();
            format!("{doing}{out}{}", ["F", "L", "R"][platoon.wing as usize])
        };
        self.platoons[side].iter().map(one).collect::<Vec<_>>().join(" ")
    }

    /// The vehicles of `side` on the road with their platoons.
    #[cfg(test)]
    pub fn marching(&self, side: usize) -> Vec<u32> {
        let on_the_road = self.platoons[side].iter().filter(|platoon| matches!(platoon.state, State::Marching | State::FallingBack));
        on_the_road.flat_map(|platoon| &platoon.units).map(|&u| &self.units[side][u]).filter(|unit| unit.out).map(|unit| unit.vid).collect()
    }

    /// Whom each platoon of `side` follows.
    #[cfg(test)]
    pub fn led(&self, side: usize) -> Vec<Option<u32>> {
        self.platoons[side].iter().map(|platoon| platoon.led.map(|led| led.by)).collect()
    }

    /// The name of the place platoon `p` of `side` is on its way to or in.
    #[cfg(test)]
    pub fn bound_for(&self, side: usize, p: usize) -> Option<String> {
        self.platoons[side][p].place.as_ref().map(|(place, _)| place.name.clone())
    }

    /// The bot at the wheel of unit `u`, if one is and the vehicle is whole.
    pub(super) fn driver(&self, world: &World, side: usize, u: usize) -> Option<u32> {
        let vid = self.units[side][u].vid;
        let id = world.entities.get::<Seats>(vid)?.rider(DRIVER)?;
        (!world.entities.dead(vid) && world.entities.alive(id) && world.entities.has::<Bot>(id)).then_some(id)
    }

    /// Whether the gunner of unit `u` has an enemy on the ground in sight.
    fn sees(&self, world: &World, side: usize, u: usize) -> bool {
        let unit = &self.units[side][u];
        let Some(target) = gunner_of(world, unit.vid, unit.kind).and_then(|id| world.entities.get::<Bot>(id).filter(|bot| bot.sight.sees)?.sight.target) else { return false };
        let ridden = world.entities.get::<Player>(target).and_then(|player| player.seat);
        !ridden.and_then(|seat| world.entities.get::<Vehicle>(seat.vehicle)).is_some_and(|vehicle| shared::vehicles::vehicle_def(vehicle.kind).body.flies)
    }

    /// Sends unit `u` down `way`.
    pub(super) fn drive(&mut self, world: &mut World, side: usize, u: usize, way: Vec<[f32; 2]>) {
        if let Some(id) = self.driver(world, side, u) {
            awake(world, self.units[side][u].vid);
            send(world, id, way);
        }
    }

    /// Where platoon `p` of `side` waits in the rally: each in a part of its own.
    pub(super) fn assembly(&self, side: usize, p: usize) -> [f32; 2] {
        if let Some(parks) = self.platoons[side][p].parks {
            return parks;
        }
        let (rally, turn) = (&self.rally[side], p as f32 * std::f32::consts::TAU / self.platoons[side].len().max(1) as f32);
        [rally.at[0] + rally.radius * 0.6 * turn.cos(), rally.at[1] + rally.radius * 0.6 * turn.sin()]
    }

    /// The platoon unit `u` of `side` belongs to.
    pub(super) fn platoon_of(&self, side: usize, u: usize) -> Option<usize> {
        self.platoons[side].iter().position(|platoon| platoon.units.contains(&u))
    }

    /// Finds each of `side`'s people who push on for the next place a platoon to go with them, and lets go of those whose
    /// person has fallen or turned back.
    pub(super) fn follow(&mut self, game: &mut Game, battle: &Battle, side: usize) {
        let world = &game.world;
        // Where the people of the side are who are on the ground, the place each could take and the last their side holds, and whether they push on.
        let between = |at: [f32; 2]| Some((battle.nearest_to_take(side, at)?, battle.last_held(side, at)?));
        let pushes = |at: [f32; 2], to: usize, from: usize| {
            let (next, last) = (battle.place(to), battle.place(from));
            far(at, last.at) > last.radius + OUT_BY && far(at, next.at) < LEADS_FROM.min(far(last.at, next.at))
        };
        let people: Vec<(u32, [f32; 2], usize, usize, bool)> = world
            .entities
            .all::<Player>()
            .filter(|&(id, player)| player.team == SIDES[side] && human(world, id) && world.entities.alive(id) && !world.entities.has::<Ghost>(id))
            .filter(|(_, player)| !player.seat.and_then(|seat| world.entities.get::<Vehicle>(seat.vehicle)).is_some_and(|vehicle| vehicle_def(vehicle.kind).body.flies))
            .filter_map(|(id, _)| Some((id, flat(world, id)?)))
            .filter_map(|(id, at)| between(at).map(|(to, from)| (id, at, to, from, pushes(at, to, from))))
            .collect();
        for p in 0..self.platoons[side].len() {
            let Some(led) = self.platoons[side][p].led else { continue };
            let leader = people.iter().find(|&&(id, ..)| id == led.by);
            let near = |at: [f32; 2]| self.gap(world, side, p, at).is_none_or(|gap| gap < LOSES_AT);
            self.platoons[side][p].led = leader.filter(|&&(_, at, ..)| near(at)).and_then(|&(_, at, to, from, pushes)| {
                let (next, hangs_back) = (battle.place(to), if pushes { 0 } else { led.hangs_back + EVERY });
                (hangs_back < LEAVES_AFTER * TICK_RATE).then_some(Led { by: led.by, to, from, hangs_back, close_in: pushes && far(at, next.at) < next.radius + LINES_UP / 2.0 })
            });
        }
        let mut joined = Vec::new();
        for &(id, at, to, from, _) in people.iter().filter(|&&(.., pushes)| pushes) {
            if self.platoons[side].iter().any(|platoon| platoon.led.is_some_and(|led| led.by == id)) {
                continue;
            }
            // Their own, if they are in one of its vehicles, and else the nearest.
            let ridden = world.entities.get::<Player>(id).and_then(|player| player.seat).and_then(|seat| self.units[side].iter().position(|unit| unit.vid == seat.vehicle)).and_then(|u| self.platoon_of(side, u));
            let free = |p: usize| self.platoons[side][p].led.is_none() && self.platoons[side][p].state != State::FallingBack && !self.behind(side, p) && !self.platoons[side][p].garrison;
            let nearest = (0..self.platoons[side].len())
                .filter(|&p| free(p))
                .filter_map(|p| Some((p, if ridden == Some(p) { 0.0 } else { self.gap(world, side, p, at)? })))
                .filter(|&(_, gap)| gap < JOINS_WITHIN)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((p, _)) = nearest {
                tracing::debug!(side, platoon = p, person = id, "platoon follows a person");
                (self.platoons[side][p].led, self.platoons[side][p].fell) = (Some(Led { by: id, to, from, hangs_back: 0, close_in: false }), false);
                joined.push(id);
            }
        }
        for id in joined {
            game.tell(id, NOTICE_SAY, "A platoon is with you");
        }
    }

    /// How far the nearest vehicle of platoon `p` with a bot at the wheel is from `at`, metres.
    pub(super) fn gap(&self, world: &World, side: usize, p: usize, at: [f32; 2]) -> Option<f32> {
        let driven = self.platoons[side][p].units.iter().filter(|&&u| self.driver(world, side, u).is_some());
        driven.filter_map(|&u| flat(world, self.units[side][u].vid)).map(|there| far(there, at)).min_by(f32::total_cmp)
    }

    /// Where platoon `p` is wanted now, and whether to hold it. None for one that is to wait at its airfield.
    pub(super) fn task(&self, battle: &Battle, side: usize, p: usize) -> Option<(Place, bool)> {
        // With a person who pushes on it goes for the next place, whatever its orders, and waits for one who has stopped at the last.
        match self.platoons[side][p].led {
            Some(led) if led.hangs_back < WAITS_AFTER * TICK_RATE => return Some((battle.place(led.to).clone(), false)),
            Some(led) if !battle.is_base(led.from) => return Some((battle.place(led.from).clone(), true)),
            _ => {}
        }
        if self.front.is_some() { self.platoons[side][p].orders.clone() } else { Some(self.on_the_line(battle, side, p)) }
    }

    /// The same for platoon `p` of a line: the next place to take, or the last to be held.
    fn on_the_line(&self, battle: &Battle, side: usize, p: usize) -> (Place, bool) {
        let holds = match self.posture(side) {
            Posture::Even | Posture::Front => p % 3 == 1,
            Posture::Offensive => false,
            Posture::Defensive => p.is_multiple_of(2),
            Posture::AtBay => return (battle.bases[side].clone(), true),
        };
        if holds && battle.held[side] > 0 { (battle.front(side).clone(), true) } else { (battle.target(side).clone(), false) }
    }

    /// Half a second of platoon `p` of `side`.
    pub(super) fn lead(&mut self, world: &mut World, battle: &Battle, side: usize, p: usize) {
        self.platoons[side][p].since += EVERY;
        let units = self.platoons[side][p].units.clone();
        for &u in &units {
            let here = flat(world, self.units[side][u].vid);
            // One that stands and fights is not stuck.
            let on_its_way = self.on_its_way(world, side, u) && !self.sees(world, side, u);
            let unit = &mut self.units[side][u];
            unit.still = if here.is_none_or(|at| far(at, unit.was) < 1.0) { unit.still + EVERY } else { 0 };
            unit.was = here.unwrap_or(unit.was);
            if on_its_way && here.is_some_and(|at| far(at, unit.got_to) < SOMEWHERE) {
                unit.nowhere += EVERY;
            } else {
                (unit.nowhere, unit.got_to) = (0, unit.was);
            }
            unit.boards = unit.boards.saturating_sub(EVERY);
            unit.unloads = unit.unloads.saturating_sub(EVERY);
        }
        // The others wait for their platoon, or for another to take them along.
        for &u in units.iter().filter(|&&u| !self.units[side][u].out) {
            self.stays(world, side, u);
        }
        // Those that set out and are still in it.
        let out: Vec<usize> = units.iter().copied().filter(|&u| self.units[side][u].out && !world.entities.dead(self.units[side][u].vid)).collect();
        let task = self.task(battle, side, p);
        if let Some(task) = task.clone().filter(|_| self.platoons[side][p].garrison) {
            return self.man(world, battle, side, p, task);
        }
        match self.platoons[side][p].state {
            State::Forming => return self.form(world, battle, side, p),
            State::FallingBack => {
                let rally = self.rally[side].clone();
                let there = out.iter().all(|&u| {
                    let unit = &self.units[side][u];
                    let Some(at) = flat(world, unit.vid) else { return true };
                    let home = far(at, rally.at) < rally.radius + HOME;
                    // An airfield is some hundreds of metres long: each drives on to where it parks, unless something stands in its way.
                    let parks = unit.spot.filter(|_| self.front.is_some() && unit.still <= 2 * STUCK * TICK_RATE);
                    parks.map_or(home, |spot| far(at, spot) < PARKED)
                });
                // A new driver has to be told the way, and one that has got stuck or stopped short tries again.
                let lost = out.iter().any(|&u| {
                    let (driver, unit) = (self.driver(world, side, u), &self.units[side][u]);
                    driver.is_some() && (driver != unit.wheel || (unit.still > 0 && unit.still.is_multiple_of(STUCK * TICK_RATE)))
                });
                let back_by = if self.front.is_some() { HOME_BY } else { BACK_BY };
                if there || self.platoons[side][p].since > back_by * TICK_RATE {
                    for u in out {
                        (self.units[side][u].out, self.units[side][u].spot) = (false, None);
                        self.drill(world, side, u, Drill::default());
                    }
                    self.platoons[side][p].begin(State::Forming);
                } else if lost || self.platoons[side][p].place.as_ref().map(|(place, _)| &place.name) != Some(&rally.name) {
                    self.fall_back(world, side, p);
                }
                return;
            }
            State::Marching | State::Fighting => {}
        }
        if out.is_empty() {
            let fell = self.posture(side) == Posture::Defensive;
            let platoon = &mut self.platoons[side][p];
            (platoon.place, platoon.fell) = (None, fell);
            platoon.begin(State::Forming);
            return;
        }
        if self.ambulance(side, p) && self.fetch(world, side, out[0]) {
            return;
        }
        let Some(task) = task else { return self.fall_back(world, side, p) };
        if self.behind(side, p) {
            return self.support(world, battle, side, p, &out);
        }
        // The last of a platoon goes back for the others, unless it is holding or has the place already.
        let there = flat(world, self.units[side][out[0]].vid).is_some_and(|at| task.0.holds(at));
        if out.len() == 1 && self.platoons[side][p].strength > 1 && !task.1 && !there && self.platoons[side][p].led.is_none() {
            self.platoons[side][p].fell = self.posture(side) == Posture::Defensive;
            return self.fall_back(world, side, p);
        }
        if self.platoons[side][p].place.as_ref() != Some(&task) {
            self.set_task(world, battle, side, p, task.clone(), &out);
        }
        // Whoever has just taken the wheel has to be told the way.
        for &u in &out {
            let driver = self.driver(world, side, u);
            if driver.is_some() && driver != self.units[side][u].wheel {
                (self.units[side][u].wheel, self.units[side][u].spot) = (driver, None);
                if self.platoons[side][p].state == State::Marching {
                    self.set_off(world, battle, side, p, &[u]);
                }
            }
        }
        let met = out.iter().any(|&u| self.sees(world, side, u));
        if self.platoons[side][p].state == State::Marching {
            let nearest = out.iter().filter_map(|&u| flat(world, self.units[side][u].vid)).map(|at| far(at, task.0.at)).fold(f32::MAX, f32::min);
            if nearest - task.0.radius > if met { MET_FROM } else { SPREADS_FROM } - 45.0 {
                return self.march(world, side, &out);
            }
            self.platoons[side][p].begin(State::Fighting);
            tracing::debug!(side, platoon = p, place = task.0.name, wing = ?self.platoons[side][p].wing, met, "platoon spreads out");
            for &u in &out {
                let unit = &mut self.units[side][u];
                (unit.spot, unit.unloads) = (None, UNLOADING * TICK_RATE);
            }
        }
        self.fight(world, battle, side, p, &out, met);
    }

    /// Whether platoon `p` is a battery: mortar carriers.
    pub(super) fn battery(&self, side: usize, p: usize) -> bool {
        self.platoons[side][p].units.first().is_some_and(|&u| lobs(self.units[side][u].kind))
    }

    /// Whether platoon `p` stays far behind the others: a battery, or an ambulance.
    pub(super) fn behind(&self, side: usize, p: usize) -> bool {
        self.battery(side, p) || self.ambulance(side, p)
    }

    /// Whether any of `side`'s platoons that fight in front is out.
    fn others_out(&self, side: usize) -> bool {
        (0..self.platoons[side].len()).any(|p| !self.behind(side, p) && matches!(self.platoons[side][p].state, State::Marching | State::Fighting))
    }

    /// The place a battery fires round: the one its side goes for, or against an offensive the one it holds. None
    /// when that is the base, which it fires round from where it stands there.
    pub(super) fn supports(&self, battle: &Battle, side: usize) -> Option<Place> {
        match self.posture(side) {
            Posture::AtBay => None,
            Posture::Defensive if battle.held[side] == 0 => None,
            Posture::Defensive => Some(battle.front(side).clone()),
            Posture::Even | Posture::Offensive | Posture::Front => Some(battle.target(side).clone()),
        }
    }

    /// The place battery or ambulance `p` stands behind.
    fn stands_behind(&self, battle: &Battle, side: usize, p: usize) -> Option<Place> {
        if self.front.is_some() { self.platoons[side][p].orders.clone().map(|(place, _)| place) } else { self.supports(battle, side) }
    }

    /// Half a second of battery or ambulance `p`, of which `out` are in the field: to its stand far behind the others, and there it stays
    /// until the front moves.
    fn support(&mut self, world: &mut World, battle: &Battle, side: usize, p: usize, out: &[usize]) {
        let alone = if self.others_out(side) || self.front.is_some() { 0 } else { self.platoons[side][p].alone + EVERY };
        self.platoons[side][p].alone = alone;
        let foes: Vec<[f32; 2]> = world.entities.all::<Enlisted>().filter(|&(vid, team)| team.0 != SIDES[side] && !crate::mechanics::aid::is_ambulance(world, vid) && !vehicle_def(world.entities.get::<Vehicle>(vid).map_or(KIND_TANK, |vehicle| vehicle.kind)).body.flies && !world.entities.dead(vid) && world.entities.get::<Seats>(vid).is_some_and(|seats| !seats.vacant())).filter_map(|(vid, _)| flat(world, vid)).collect();
        let pressed = out.iter().filter_map(|&u| flat(world, self.units[side][u].vid)).any(|at| foes.iter().any(|&foe| far(foe, at) < PRESSED));
        let place = self.stands_behind(battle, side, p).filter(|_| !pressed && alone < ALONE * TICK_RATE);
        let Some(place) = place else { return self.fall_back(world, side, p) };
        // Held, as far as the platoons that go in are concerned: they do not wait for it, and it takes no side of the place.
        let task = Some((place.clone(), true));
        if self.platoons[side][p].place != task {
            self.platoons[side][p].place = task;
            self.platoons[side][p].begin(State::Marching);
            for &u in out {
                self.units[side][u].spot = None;
            }
        }
        let back = if self.ambulance(side, p) { AMBULANCE_OFF } else { STANDS_OFF };
        let near = |unit: &Unit| unit.spot.zip(flat(world, unit.vid)).is_some_and(|(spot, at)| far(spot, at) < IN_LINE);
        let stands: Vec<usize> = out.iter().copied().filter(|&u| near(&self.units[side][u])).collect();
        for &u in out {
            let driver = self.driver(world, side, u);
            let unit = &self.units[side][u];
            let lost = driver != unit.wheel || unit.spot.is_none() || (unit.still > 0 && unit.still.is_multiple_of(STUCK * TICK_RATE));
            if driver.is_none() || stands.contains(&u) || !lost {
                continue;
            }
            let spot = match unit.spot {
                Some(spot) => spot,
                None => {
                    let taken = self.taken(world, side, Some(u));
                    let track = &self.platoons[side][p].track;
                    let way = if track.comes_at(place.at).is_some() { track.points().rev().collect() } else { self.way_home(world, &place, battle.bases[side].at) };
                    match self.stand_off(world, &place, &way, &taken, [back, OFF_ROAD, ROOM]) {
                        Ok(spot) => spot,
                        Err(near) => self.free_spot(world, side, u, near, None),
                    }
                }
            };
            let way = self.way_to(world, side, u, spot, &mut LOOKED_AT.clone());
            (self.units[side][u].spot, self.units[side][u].wheel) = (Some(spot), driver);
            self.drive(world, side, u, way);
            // The next one half a second later: finding a stand and the way there takes a while.
            break;
        }
        let rolls: Vec<usize> = out.iter().copied().filter(|u| !stands.contains(u)).collect();
        if rolls.is_empty() && self.platoons[side][p].state == State::Marching {
            tracing::debug!(side, platoon = p, place = place.name, "battery stands");
            self.platoons[side][p].begin(State::Fighting);
        }
        self.march(world, side, &rolls);
        for u in stands {
            self.drill(world, side, u, Drill::default());
        }
    }

    /// Sends drone operator `n`, on its feet at `position`, to its stand beside where the mortars have theirs, when the place
    /// they fire round is another than it was; or back to the base, when that is all its side has left.
    pub(super) fn man_drones(&mut self, world: &mut World, battle: &Battle, side: usize, n: usize, position: [f32; 3]) {
        let place = self.supports(battle, side);
        let sent = (place.clone().unwrap_or_else(|| battle.bases[side].clone()), false);
        if self.posts[side][n].sent.as_ref() == Some(&sent) {
            return;
        }
        let spot = match place {
            None => stand(world, &battle.bases[side], n),
            Some(place) => {
                let mut taken = self.taken(world, side, None);
                let others = self.posts[side].iter().enumerate().filter(|&(other, post)| other != n && post.operator);
                taken.extend(others.filter_map(|(_, post)| world.entities.get::<Bot>(post.bot?)?.operator?.stand));
                let way = self.way_home(world, &place, battle.bases[side].at);
                self.stand_off(world, &place, &way, &taken, [STANDS_OFF, OPERATOR_OFF_ROAD, OPERATOR_ROOM]).unwrap_or_else(|near| near)
            }
        };
        let route = self.route(world, position, spot, LEG_ON_FOOT);
        let Some(id) = self.posts[side][n].bot else { return };
        send(world, id, route);
        if let Some(mut bot) = world.entities.get_mut::<Bot>(id)
            && let Some(operator) = &mut bot.operator
        {
            operator.stand = Some(spot);
        }
        self.posts[side][n].sent = Some(sent);
    }

    /// Where `side`'s vehicles on the ground stand or are to stand, but for unit `but`.
    fn taken(&self, world: &World, side: usize, but: Option<usize>) -> Vec<[f32; 2]> {
        self.units[side].iter().enumerate().filter(|&(other, unit)| Some(other) != but && !unit.flies()).filter_map(|(_, unit)| unit.spot.filter(|_| unit.out).or_else(|| flat(world, unit.vid))).collect()
    }

    /// The way from `place` to `home` by road.
    fn way_home(&self, world: &World, place: &Place, home: [f32; 2]) -> Vec<[f32; 2]> {
        self.route(world, on_ground(world, place.at), home, LEG)
    }

    /// Where those stand who fight round `place` from far off: beside `home`, the way back from there, `back` metres from the place and `aside` off
    /// it, `room` from everything `taken`, with nothing over it that a bomb or a drone would strike. With no such spot, the
    /// point of the way there.
    fn stand_off(&self, world: &mut World, place: &Place, home: &[[f32; 2]], taken: &[[f32; 2]], [back, aside, room]: [f32; 3]) -> Result<[f32; 2], [f32; 2]> {
        let height = |world: &World, [x, z]: [f32; 2]| world.map.ground.height_at(x, z);
        // A point every few metres, across country too.
        let mut way = vec![place.at];
        for &next in home {
            let last = way[way.len() - 1];
            let steps = (far(last, next) / LEG).ceil().max(1.0) as usize;
            way.extend((1..=steps).map(|n| std::array::from_fn(|i| last[i] + (next[i] - last[i]) * n as f32 / steps as f32)));
        }
        let first = way.iter().position(|&at| far(at, place.at) >= back).unwrap_or(way.len() - 1);
        let open = |world: &World, spot: [f32; 2]| {
            let ([dx, dz], up) = (towards(spot, place.at), LOWEST_LOB.sin());
            let dir = [dx * LOWEST_LOB.cos(), up, dz * LOWEST_LOB.cos()];
            world.physics.cast_ray([spot[0], height(world, spot) + 3.0, spot[1]], dir, CLEAR_OVERHEAD, 0).is_none()
        };
        let mut budget = LOOKED_AT;
        for further in 0..FURTHER_TIMES {
            // The next point of the way at least that much further back.
            let Some(n) = (first..way.len()).find(|&n| far(way[n], place.at) >= back + FURTHER * further as f32) else { break };
            let along = towards(way[n.max(1) - 1], way[n]);
            for out in [aside, -aside] {
                let spot = [way[n][0] - along[1] * out, way[n][1] + along[0] * out];
                let free = taken.iter().all(|&at| far(at, spot) > room) && spawn_usable(world, spot.map(to_cm));
                let level = |world: &mut World| self.level(world, spot) && !world.tracks.ditched(&world.physics, &world.map, spot);
                if free && open(world, spot) && level(world) && across(world, KIND_AMV, on_ground(world, way[n]), on_ground(world, spot), &mut budget).is_some() {
                    return Ok(spot);
                }
            }
        }
        Err(way[first])
    }

    /// Whether a vehicle can stand and turn round at `at` for how steep it is there. Only of a front is that known.
    pub(super) fn level(&self, world: &World, at: [f32; 2]) -> bool {
        self.front.as_ref().is_none_or(|front| front.country.level(&world.map.ground, at))
    }

    /// Has the driver of unit `u` stay where it is: whoever has walked to it still has the way they came by.
    fn stays(&self, world: &mut World, side: usize, u: usize) {
        if let Some(mut bot) = self.driver(world, side, u).and_then(|id| world.entities.get_mut::<Bot>(id))
            && !bot.route.is_empty()
            && bot.drill != Drill::STAY
        {
            bot.route.clear();
            bot.drill = Drill::STAY;
        }
    }

    /// Tells the driver of unit `u` how to drive its way.
    pub(super) fn drill(&self, world: &mut World, side: usize, u: usize, drill: Drill) {
        if let Some(id) = self.driver(world, side, u)
            && let Some(mut bot) = world.entities.get_mut::<Bot>(id)
        {
            bot.drill = drill;
        }
    }

    /// Making ready: whole and crewed they wait for each other, and go when the one before has got clear.
    fn form(&mut self, world: &mut World, battle: &Battle, side: usize, p: usize) {
        let units = self.platoons[side][p].units.clone();
        let rally = self.rally[side].clone();
        let mut ready = Vec::new();
        for &u in &units {
            if self.driver(world, side, u).is_none() {
                continue;
            }
            let unit = &mut self.units[side][u];
            let gunner = gunner_seat(unit.kind).is_none_or(|index| world.entities.get::<Seats>(unit.vid).is_some_and(|seats| seats.rider(index).is_some()));
            unit.waited = if gunner { 0 } else { unit.waited + EVERY };
            if unit.held == 0 && (gunner || unit.waited >= WAIT_FOR_GUNNER * TICK_RATE) {
                ready.push(u);
            }
        }
        // As a battery, an ambulance goes once the others are out.
        let battery = self.behind(side, p);
        let Some(task) = self.task(battle, side, p) else {
            // They sit in their vehicles until there is something to do.
            for u in units {
                if self.units[side][u].held == 0 {
                    garrison::all_at_rest(world, self.units[side][u].vid);
                }
            }
            return;
        };
        if battery && self.front.is_none() && (!self.others_out(side) || self.supports(battle, side).is_none()) {
            return;
        }
        let (all, since) = (units.len(), self.platoons[side][p].since);
        let patience = self.posture(side).makes_ready() * TICK_RATE;
        let whole = ready.len() == all || (since > patience && ready.len() + 1 >= all) || since > 2 * patience;
        // With a person to follow it neither waits for its last nor for its turn.
        let led = self.platoons[side][p].led.is_some();
        if ready.is_empty() || !(whole || led) || (self.gate[side] > 0 && !battery && !led) || self.platoons[side][p].fell {
            return;
        }
        // Whoever else waits at the rally for a platoon that is out goes along, rather than alone.
        let late: Vec<usize> = (0..self.platoons[side].len())
            .filter(|&other| matches!(self.platoons[side][other].state, State::Marching | State::Fighting) && !self.platoons[side][other].garrison)
            .flat_map(|other| self.platoons[side][other].units.clone())
            .filter(|&u| {
                let unit = &self.units[side][u];
                !unit.out && unit.held == 0 && self.driver(world, side, u).is_some() && flat(world, unit.vid).is_some_and(|at| far(at, rally.at) < rally.radius + HOME)
            })
            .collect();
        // A battery keeps nobody waiting, and takes nobody along.
        let late = if battery { Vec::new() } else { late };
        for &u in ready.iter().chain(&late) {
            let unit = &mut self.units[side][u];
            (unit.out, unit.spot, unit.still, unit.wheel) = (true, None, 0, None);
        }
        for u in late {
            if let Some(platoon) = self.platoon_of(side, u) {
                self.platoons[side][platoon].strength += 1;
                // One that stays behind is sent by `support`.
                if !self.behind(side, platoon) {
                    self.set_off(world, battle, side, platoon, &[u]);
                }
            }
        }
        self.platoons[side][p].strength = ready.len();
        if battery {
            tracing::debug!(side, platoon = p, vehicles = ready.len(), "battery sets out");
            let platoon = &mut self.platoons[side][p];
            (platoon.place, platoon.alone) = (None, 0);
            platoon.begin(State::Marching);
            return;
        }
        self.gate[side] = TICK_RATE * if self.posture(side) == Posture::Offensive { NEXT_PRESSED } else { NEXT };
        tracing::debug!(side, platoon = p, vehicles = ready.len(), place = task.0.name, "platoon sets out");
        self.set_task(world, battle, side, p, task, &ready);
    }

    /// Gives platoon `p`, of which `out` are in the field, a new place to take or hold, and sets it off there.
    fn set_task(&mut self, world: &mut World, battle: &Battle, side: usize, p: usize, task: (Place, bool), out: &[usize]) {
        // The front is the first one's, then a wing each.
        let taken: Vec<Wing> = self.platoons[side].iter().enumerate().filter(|&(other, platoon)| other != p && matches!(platoon.state, State::Marching | State::Fighting) && platoon.place.as_ref() == Some(&task)).map(|(_, platoon)| platoon.wing).collect();
        let first = self.first_wing[side];
        let wing = if task.1 || self.platoons[side][p].track.comes_at(task.0.at).is_some() { Wing::Front } else { [Wing::Front, first, if first == Wing::Left { Wing::Right } else { Wing::Left }].into_iter().find(|wing| !taken.contains(wing)).unwrap_or(Wing::Front) };
        let platoon = &mut self.platoons[side][p];
        (platoon.place, platoon.wing) = (Some(task), wing);
        platoon.begin(State::Marching);
        for &u in out {
            (self.units[side][u].spot, self.units[side][u].unloads) = (None, 0);
        }
        // The troops come along, if they are near enough and still there, and it still goes.
        for &u in out {
            let Some(at) = flat(world, self.units[side][u].vid).filter(|_| !disabled(world, self.units[side][u].vid)) else { continue };
            let mut waits = false;
            let kind = self.units[side][u].kind;
            for post in self.posts[side].iter_mut().filter(|post| post.unit.is_some_and(|(unit, index)| unit == u && along_for_the_ride(kind, index))) {
                let Some(id) = post.bot.filter(|&id| world.entities.alive(id)) else { continue };
                let on_foot = world.entities.get::<Player>(id).is_some_and(|player| player.seat.is_none());
                if on_foot && flat(world, id).is_some_and(|there| far(there, at) < RIDES_ON) {
                    (post.rides, post.sent, post.waited, waits) = (true, None, 0, true);
                }
            }
            if waits {
                self.units[side][u].boards = BOARDING * TICK_RATE;
            }
        }
        self.set_off(world, battle, side, p, out);
    }

    /// Sends `out` of platoon `p` to its place, by its track or by road when that is far.
    fn set_off(&mut self, world: &mut World, battle: &Battle, side: usize, p: usize, out: &[usize]) {
        let to = self.platoons[side][p].place.as_ref().map_or(battle.target(side).at, |(place, _)| place.at);
        let mut budget = LOOKED_AT;
        for &u in out {
            let way = self.way_to(world, side, u, to, &mut budget);
            self.drive(world, side, u, way);
        }
    }

    /// The way unit `u`, which stands `here`, goes along its platoon's track to `to`, if it has one that leads from about here to about there.
    fn down_track(&self, world: &mut World, side: usize, u: usize, here: [f32; 3], to: [f32; 2], budget: &mut usize) -> Option<Vec<[f32; 2]>> {
        let along = self.platoons[side][self.platoon_of(side, u)?].track.along([here[0], here[2]], to)?;
        let (kind, on, off) = (self.units[side][u].kind, *along.first()?, *along.last()?);
        let mut way = across(world, kind, here, on_ground(world, on), budget)?;
        way.extend(&along[1..]);
        if far(off, to) > 1.0 {
            way.extend(across(world, kind, on_ground(world, off), on_ground(world, to), budget)?);
        }
        Some(way)
    }

    /// What is left of platoon `p` goes back to the rally.
    fn fall_back(&mut self, world: &mut World, side: usize, p: usize) {
        let (rally, to) = (self.rally[side].clone(), self.assembly(side, p));
        let platoon = &mut self.platoons[side][p];
        let turns_back = platoon.state != State::FallingBack;
        if turns_back {
            tracing::debug!(side, platoon = p, "platoon falls back");
            platoon.begin(State::FallingBack);
        }
        let same = platoon.place.as_ref().is_some_and(|(place, _)| *place == rally);
        platoon.place = Some((rally.clone(), true));
        let mut budget = LOOKED_AT;
        for u in platoon.units.clone() {
            if !self.units[side][u].out {
                continue;
            }
            // It leaves smoke behind it, if it has any and knows of an enemy.
            let gunner = gunner_seat(self.units[side][u].kind).and_then(|index| world.entities.get::<Seats>(self.units[side][u].vid)?.rider(index));
            if let Some(mut bot) = gunner.filter(|_| turns_back).and_then(|id| world.entities.get_mut::<Bot>(id)) {
                bot.screen = Some(Screen::against(None));
            }
            // Each to ground of its own there.
            let spot = self.units[side][u].spot.filter(|_| same).unwrap_or_else(|| {
                let taken = self.taken(world, side, Some(u));
                let free = self.parking(&rally).iter().copied().filter(|&spot| taken.iter().all(|&at| far(at, spot) > CLEAR_OF_VEHICLES));
                free.min_by(|&a, &b| far(a, to).total_cmp(&far(b, to))).unwrap_or(to)
            });
            let way = self.way_to(world, side, u, spot, &mut budget);
            (self.units[side][u].spot, self.units[side][u].wheel) = (Some(spot), self.driver(world, side, u));
            self.drive(world, side, u, way);
            self.drill(world, side, u, Drill::default());
        }
    }

    /// The way unit `u` of `side` drives to `to` from where it stands: when that is far, along its platoon's track or else by road, and across country to the
    /// road and from it.
    pub(super) fn way_to(&self, world: &mut World, side: usize, u: usize, to: [f32; 2], budget: &mut usize) -> Vec<[f32; 2]> {
        let unit = &self.units[side][u];
        let Some(here) = stands_on(world, unit.vid) else { return vec![to] };
        if let Some(way) = self.down_track(world, side, u, here, to, budget) {
            return way;
        }
        let (road, end) = (self.by_road(world, here, to, LEG), on_ground(world, to));
        let (Some(&on), Some(&off)) = (road.first(), road.last()) else {
            return across(world, unit.kind, here, end, budget).unwrap_or_else(|| vec![to]);
        };
        // Onto a bridge it gets only by its ends.
        let by_it = (here[0] - on[0]).hypot(here[2] - on[2]) < BY_THE_ROAD && (here[1] - on[1]).abs() < LEVEL_WITH_IT;
        let mut way = if by_it { Vec::new() } else { across(world, unit.kind, here, on, budget).unwrap_or_default() };
        // The grid's way ends at the first point of the road too.
        way.truncate(way.len().saturating_sub(1));
        way.extend(road.iter().map(|&[x, _, z]| [x, z]));
        way.extend(across(world, unit.kind, off, end, budget).unwrap_or_else(|| vec![to]));
        way
    }

    /// In a column: each behind the one before, and the first no faster than the last can keep up.
    fn march(&mut self, world: &mut World, side: usize, out: &[usize]) {
        // One that has got stuck, or has nobody at the wheel or an engine shot to pieces, is not waited for.
        let rolls = |u: usize| self.units[side][u].still < STUCK * TICK_RATE && self.units[side][u].nowhere < 3 * STUCK * TICK_RATE && !disabled(world, self.units[side][u].vid) && self.driver(world, side, u).is_some();
        let mut column: Vec<usize> = out.iter().copied().filter(|&u| rolls(u)).collect();
        // Whoever has the least of the way left goes first; those about level keep the order they had.
        let left: Vec<f32> = column.iter().map(|&u| self.left(world, side, u)).collect();
        let mut order: Vec<usize> = (0..column.len()).collect();
        for n in 1..order.len() {
            let mut k = n;
            while k > 0 && left[order[k]] + PASSED < left[order[k - 1]] {
                order.swap(k, k - 1);
                k -= 1;
            }
        }
        column = order.into_iter().map(|n| column[n]).collect();
        if let Some(p) = column.first().and_then(|&u| self.platoon_of(side, u)) {
            let rank = |u: usize| column.iter().position(|&other| other == u).unwrap_or(usize::MAX);
            self.platoons[side][p].units.sort_by_key(|&u| rank(u));
        }
        let at = |u: usize| flat(world, self.units[side][u].vid);
        let long = column.windows(2).any(|pair| at(pair[0]).zip(at(pair[1])).is_some_and(|(a, b)| (STRAGGLES..LEFT_BEHIND).contains(&far(a, b))));
        let boarding = out.iter().any(|&u| self.units[side][u].boards > 0 && self.troops_out(world, side, u));
        for &u in out {
            let ahead = column.iter().position(|&other| other == u).and_then(|n| n.checked_sub(1)).map(|n| self.units[side][column[n]].vid);
            let first = column.first() == Some(&u);
            self.drill(world, side, u, Drill { halt: boarding, behind: ahead, slow: first && long });
        }
    }

    /// How much of its way the driver of unit `u` has left, metres.
    fn left(&self, world: &World, side: usize, u: usize) -> f32 {
        let bot = self.driver(world, side, u).and_then(|id| world.entities.get::<Bot>(id));
        let (Some(bot), Some(here)) = (bot, flat(world, self.units[side][u].vid)) else { return f32::MAX };
        bot.route.iter().skip(bot.next).fold((0.0, here), |(left, last), &next| (left + far(last, next), next)).0
    }

    /// Whether the crew of unit `u` have no more business in it: it can neither move nor fire; or it cannot move, or has stuck fast on its way somewhere,
    /// they have stood there for a while, and nobody is in sight to fight, nor, for a battery, within its reach. A person aboard is not left alone: they mend it.
    pub(super) fn given_up(&self, world: &World, battle: &Battle, side: usize, u: usize) -> bool {
        let unit = &self.units[side][u];
        let reaches = || lobs(unit.kind) && self.platoon_of(side, u).and_then(|p| self.stands_behind(battle, side, p)).zip(flat(world, unit.vid)).is_some_and(|(place, at)| far(place.at, at) < AMV_RANGE_MAX);
        let person = || world.entities.get::<Seats>(unit.vid).is_some_and(|seats| seats.riders().any(|id| human(world, id)));
        let waits = || self.driver(world, side, u).and_then(|id| world.entities.get::<Bot>(id)).is_none_or(|bot| bot.drill != Drill::default());
        let stuck = unit.nowhere > STUCK_FOR * TICK_RATE && !waits();
        let done_for = || disabled(world, unit.vid) && disarmed(world, unit.vid, unit.kind);
        let idle = || (stuck || unit.still > GIVES_UP * TICK_RATE && disabled(world, unit.vid)) && !self.sees(world, side, u) && !reaches();
        (unit.still > 0 && done_for() || idle()) && !person()
    }

    /// Whether the driver of unit `u` has still to get it to where it was sent. One who has tried for long in vain stands far from there with nothing left of
    /// the way.
    fn on_its_way(&self, world: &World, side: usize, u: usize) -> bool {
        let unit = &self.units[side][u];
        let Some(bot) = self.driver(world, side, u).and_then(|id| world.entities.get::<Bot>(id)) else { return false };
        let short = || unit.spot.zip(flat(world, unit.vid)).is_some_and(|(spot, at)| far(spot, at) > STOPS_SHORT);
        unit.out && unit.fetch.is_none() && !bot.drill.halt && (bot.next < bot.route.len() || short())
    }

    /// Whether any of the troops of unit `u` who mean to ride in it are not in it yet.
    pub(super) fn troops_out(&self, world: &World, side: usize, u: usize) -> bool {
        self.posts[side].iter().filter(|post| post.rides && post.unit.is_some_and(|(unit, index)| unit == u && along_for_the_ride(self.units[side][u].kind, index))).filter_map(|post| post.bot).any(|id| world.entities.alive(id) && world.entities.get::<Player>(id).is_some_and(|player| player.seat.is_none()))
    }

    /// Whether any troops are still in the back of unit `u`.
    pub(super) fn troops_in(&self, world: &World, side: usize, u: usize) -> bool {
        self.units[side][u].troops && world.entities.get::<Seats>(self.units[side][u].vid).is_some_and(|seats| (0..seats.len()).filter(|&index| along_for_the_ride(self.units[side][u].kind, index)).any(|index| seats.rider(index).is_some_and(|id| world.entities.has::<Bot>(id))))
    }

    /// Spread out: into a line outside the place, on the platoon's own side of it, and from there in.
    pub(super) fn fight(&mut self, world: &mut World, battle: &Battle, side: usize, p: usize, out: &[usize], met: bool) {
        let Some((place, holds)) = self.platoons[side][p].place.clone() else { return };
        let since = self.platoons[side][p].since;
        if !self.platoons[side][p].inside {
            let lined_up = out.iter().filter(|&&u| self.units[side][u].spot.zip(flat(world, self.units[side][u].vid)).is_some_and(|(spot, at)| far(spot, at) < IN_LINE)).count();
            let near = Place { radius: place.radius + LINES_UP, ..place.clone() };
            let nobody = count(world, &near)[1 - side] == 0;
            let others_come = since < TOGETHER * TICK_RATE
                && self.platoons[side].iter().enumerate().any(|(other, platoon)| {
                    let same = other != p && platoon.place.as_ref().is_some_and(|(there, holds)| *there == place && !holds);
                    let nears = || platoon.units.iter().filter(|&&u| self.units[side][u].out).filter_map(|&u| flat(world, self.units[side][u].vid)).any(|at| far(at, place.at) < ON_THEIR_WAY);
                    let lined_up = || platoon.units.iter().all(|&u| !self.units[side][u].out || self.units[side][u].spot.zip(flat(world, self.units[side][u].vid)).is_some_and(|(spot, at)| far(spot, at) < IN_LINE));
                    same && match platoon.state {
                        State::Marching => nears(),
                        State::Fighting => !platoon.inside && !lined_up(),
                        _ => false,
                    }
                });
            let led_in = self.platoons[side][p].led.is_some_and(|led| led.close_in);
            if holds || nobody || led_in || since > LINED_UP_BY * TICK_RATE || (lined_up * 2 > out.len() && !others_come) {
                self.platoons[side][p].inside = true;
                for &u in out {
                    self.units[side][u].spot = None;
                }
            }
        }
        let inside = self.platoons[side][p].inside;
        let out_from = self.platoons[side][p].comes(battle, side, &place, holds);
        // From one end of the line to the other as they stand already, so that nobody crosses in front of another.
        let across_line = |platoon: &Platoon, at: [f32; 2]| {
            let out_from = turned(out_from, if holds { 0.0 } else { platoon.wing.turn() });
            (at[1] - place.at[1]) * out_from[0] - (at[0] - place.at[0]) * out_from[1]
        };
        let mut out = out.to_vec();
        let along: Vec<(usize, f32)> = out.iter().map(|&u| (u, self.units[side][u].spot.or_else(|| flat(world, self.units[side][u].vid)).map_or(0.0, |at| across_line(&self.platoons[side][p], at)))).collect();
        out.sort_by(|a, b| {
            let of = |u: &usize| along.iter().find(|(other, _)| other == u).map_or(0.0, |&(_, along)| along);
            of(a).total_cmp(&of(b))
        });
        let mut budget = LOOKED_AT;
        for (n, &u) in out.iter().enumerate() {
            let Some(here) = stands_on(world, self.units[side][u].vid) else { continue };
            if self.units[side][u].spot.is_none() && self.driver(world, side, u).is_some() && budget > 0 {
                let kind = self.units[side][u].kind;
                let mut turn = if holds { 0.0 } else { self.platoons[side][p].wing.turn() };
                let line = |turn: f32| {
                    let out_from = turned(out_from, turn);
                    if holds {
                        in_line(&place, out_from, place.radius * 0.55, APART.min(1.2 * place.radius / out.len() as f32), n, out.len())
                    } else if inside {
                        in_line(&place, out_from, place.radius * 0.35, APART.min(1.4 * place.radius / out.len() as f32), n, out.len())
                    } else {
                        in_line(&place, out_from, place.radius + LINES_UP, APART, n, out.len())
                    }
                };
                let mut spot = self.free_spot(world, side, u, line(turn), inside.then_some(&place));
                let round = turn != 0.0 && !inside;
                let off = far([here[0], here[2]], spot);
                let mut way = if off < if round { ROUND_FROM } else { BY_ROAD } { across(world, kind, here, on_ground(world, spot), &mut budget) } else { None };
                if way.is_none() && world.tracks.cut_short() {
                    // It has not looked far enough yet: half a second later it looks on.
                    continue;
                }
                // One that is far behind, or in an awkward spot, comes to the others by road as best it can.
                let first = out.iter().all(|&other| self.units[side][other].spot.is_none());
                if way.is_none() && round && first && off < ROUND_FROM {
                    // There is no getting round that side: it comes from the front like the others.
                    tracing::debug!(side, platoon = p, "no way round there");
                    (self.platoons[side][p].wing, turn) = (Wing::Front, 0.0);
                    spot = self.free_spot(world, side, u, line(turn), None);
                    way = across(world, kind, here, on_ground(world, spot), &mut budget);
                }
                let way = match way {
                    Some(way) => way,
                    None => self.way_to(world, side, u, spot, &mut budget),
                };
                self.units[side][u].spot = Some(spot);
                self.drive(world, side, u, way);
            }
            // By bounds, once the enemy is in sight: half of them stand and fire.
            let turn = (since / (BOUND * TICK_RATE)) as usize % 2;
            let bounds = met && out.len() > 1 && n % 2 != turn;
            let unloads = self.units[side][u].unloads > 0 && self.troops_in(world, side, u);
            self.drill(world, side, u, Drill { halt: bounds || unloads, behind: None, slow: false });
        }
    }

    /// The ground nearest `wanted` where nothing of the army stands or is on its way to, inside `within` if that is given.
    fn free_spot(&self, world: &mut World, side: usize, u: usize, wanted: [f32; 2], within: Option<&Place>) -> [f32; 2] {
        let taken = self.taken(world, side, Some(u));
        let around = (1..=4).flat_map(|ring| (0..8).map(move |k| (ring as f32 * 9.0, k as f32 * std::f32::consts::FRAC_PI_4)));
        let free: Vec<[f32; 2]> = std::iter::once(wanted)
            .chain(around.map(|(out, turn)| [wanted[0] + out * turn.cos(), wanted[1] + out * turn.sin()]))
            .filter(|&spot| within.is_none_or(|place| place.holds(spot)) && taken.iter().all(|&at| far(at, spot) > ROOM) && spawn_usable(world, spot.map(to_cm)) && self.level(world, spot))
            .collect();
        // Clear of trees and walls too, if there is such ground.
        free.iter().copied().find(|&spot| world.tracks.room(&world.physics, &world.map, spot, 0.0)).or(free.first().copied()).unwrap_or(wanted)
    }
}
