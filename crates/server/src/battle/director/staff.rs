//! The staff of each side of a front (GAME-MODES.md#the-front). The main force waits at the airfield until it is given an order: to attack one of the
//! enemy's checkpoints, to win one of its own back, or to help one that is being attacked. The mortars shell a checkpoint with a
//! platoon to guard them, the helicopter sets down a team with drones, and the bombers fly raids with
//! fighters along. Each of those is an [`Operation`]. A side has one of each going at a time, so that there is always something
//! going on and one can still tell what.

use super::*;
use crate::mechanics::{Stage, Task};
use platoon::State;
use shared::consts::KIND_PE2;
use shared::ranks::{COLONEL, GENERAL};

/// How long it is from the start of one attack of a side to that of its next, and until the first of each side, seconds, at
/// least and at most.
const ATTACKS: [f32; 2] = [150.0, 250.0];
const FIRST_ATTACK: [[f32; 2]; 2] = [[12.0, 30.0], [80.0, 130.0]];
/// The same for the mortars, the drone teams and the raids.
const SHELLINGS: [f32; 2] = [200.0, 330.0];
const FIRST_SHELLING: [f32; 2] = [40.0, 150.0];
const TEAMS: [f32; 2] = [260.0, 400.0];
const FIRST_TEAM: [f32; 2] = [50.0, 170.0];
const RAIDS: [f32; 2] = [200.0, 320.0];
const FIRST_RAID: [f32; 2] = [20.0, 90.0];
/// How long before it sets out an attack is told of, so that people can climb aboard, and one to win a checkpoint back, seconds.
pub(super) const GATHERS: u32 = 45;
const GATHERS_FAST: u32 = 15;
/// Nobody sets out before the way has been looked over, which those who are to help do not wait any longer for; but they do not wait for it for longer than this, seconds.
const LOOKED_OVER_BY: u32 = 25;
/// How long after it lost a checkpoint a side tries to win it back, seconds.
const COUNTERS: [f32; 2] = [50.0, 140.0];
/// Those who took a checkpoint hold it for this long at least, seconds, until its new garrison is there, and this long at most before they
/// are wanted elsewhere.
const HOLDS: [u32; 2] = [100, 270];
/// Those sent to help stay for this long, seconds, after which they go once it is quiet.
const HELPS: u32 = 120;
/// An attack that has not got there by then is given up, seconds; and a platoon that has not set out by then is left out of it.
const GIVES_UP: u32 = 600;
const SETS_OUT_BY: u32 = 100;
/// How long the mortars fire on a place, seconds, how many they go on to after the first before they go home, no further from where they stand than this,
/// metres, and how wide round them their guard stands, metres.
const FIRES_FOR: u32 = 170;
const GOES_ON: u32 = 1;
const GOES_ON_TO: f32 = 800.0;
const GUARDED: f32 = 45.0;
/// How long the helicopter may take to leave with its team, seconds.
const TAKES_OFF_BY: u32 = 90;
/// Everything goes forward in the last part of the day, seconds, and an attack follows the last this soon.
const LAST_LIGHT: u32 = 360;
const LAST_ATTACKS: [f32; 2] = [50.0, 90.0];
/// How long a side starts nothing new once its general has fallen, or the colonel after them, seconds.
const LEADERLESS: u32 = 180;
/// An attack on a checkpoint is a real one with this many of the enemy within `NEAR` metres of its edge.
const REAL: usize = 4;
const NEAR: f32 = 110.0;
/// How often a raid is on the enemy's airfield: one in so many, but not the first.
const ON_AIRFIELD: u32 = 3;
/// How often fighters go along with an attack, and go up against bombers.
const COVERED: f64 = 0.6;
const SCRAMBLES: f64 = 0.7;
/// How often an attack is made by two platoons when there are more than one, and how much chance counts for beside how far they have to
/// go in which of them are sent, metres.
const IN_FORCE: f64 = 0.55;
const EITHER: f32 = 900.0;
/// A platoon on its way to a place keeps this far from the edge of the enemy's others, metres. Of two that go for the same one, the second does not come by the
/// way of the first, `ELSEWHERE` metres to each side of it, for the last `LAST_OF_IT` metres.
const PAST_THEM: f32 = 190.0;
const ELSEWHERE: f32 = 130.0;
const LAST_OF_IT: f32 = 650.0;
/// A platoon near the enemy with fewer vehicles than this goes home to be made whole.
const FIT: usize = 2;

/// What an operation is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Attack,
    /// An attack on a checkpoint of the side's own that was lost.
    Counter,
    /// To help those who hold a place that is being attacked.
    Help,
    Shelling,
    /// A team with drones set down by helicopter.
    Drones,
    Raid,
}

/// How far it has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Phase {
    /// Told of, and still at the airfield.
    Gathers,
    UnderWay,
    /// It has taken the place, or is at its work there.
    There,
}

pub(super) struct Operation {
    pub kind: Kind,
    /// The place it is about, by its number in [`Battle::places`].
    pub place: usize,
    pub phase: Phase,
    /// Ticks it has been at that.
    since: u32,
    /// Those who carry it out, by their numbers among the side's platoons and vehicles.
    pub platoons: Vec<usize>,
    pub aircraft: Vec<usize>,
    /// How many more places it goes on to.
    more: u32,
}

impl Operation {
    fn new(kind: Kind, place: usize, platoons: Vec<usize>, aircraft: Vec<usize>) -> Self {
        Self { kind, place, phase: Phase::Gathers, since: 0, platoons, aircraft, more: if kind == Kind::Shelling { GOES_ON } else { 0 } }
    }

    fn enter(&mut self, phase: Phase) {
        (self.phase, self.since) = (phase, 0);
    }

    fn over(&self, seconds: u32) -> bool {
        self.since > seconds * TICK_RATE
    }

    /// How long it is until those who gather for it set out, seconds, at least 1; 0 once they have.
    pub fn left(&self) -> u8 {
        match self.kind {
            Kind::Attack | Kind::Counter if self.phase == Phase::Gathers => (self.gathers() * TICK_RATE).saturating_sub(self.since).div_ceil(TICK_RATE).max(1) as u8,
            _ => 0,
        }
    }

    /// For how long it is told of before it sets out, seconds.
    fn gathers(&self) -> u32 {
        match self.kind {
            Kind::Attack => GATHERS,
            Kind::Counter => GATHERS_FAST,
            _ => 0,
        }
    }
}

/// What the staff of one side has going.
#[derive(Default)]
pub(super) struct Desk {
    pub operations: Vec<Operation>,
    /// Ticks until its next attack, shelling, drone team and raid.
    due: [u32; 4],
    /// Ticks it starts nothing new for.
    leaderless: u32,
    /// The checkpoint it attacked last, and how many raids it has flown.
    last: Option<usize>,
    raids: u32,
    /// The checkpoints of its own it has lost, and the ticks until it tries to win each back.
    lost: Vec<(usize, u32)>,
    /// How many of the enemy are at each place it holds that is being attacked, by its number.
    pub attacked: Vec<(usize, usize)>,
    /// The checkpoint each of its ambulances sees to on its rounds, and for how many ticks it has been there.
    pub rounds: Vec<Option<(usize, u32)>>,
}

pub(super) const ATTACK: usize = 0;
const SHELLING: usize = 1;
const TEAM: usize = 2;
const RAID: usize = 3;

impl Desk {
    /// The desks of both sides at the start of a day, one of which attacks before the other.
    pub fn both(world: &mut World) -> [Self; 2] {
        let first = usize::from(world.rng.next_f64() < 0.5);
        [0, 1].map(|side| {
            let mut due = |range: [f32; 2]| between(&mut world.rng, range);
            Self { due: [due(FIRST_ATTACK[usize::from(side != first)]), due(FIRST_SHELLING), due(FIRST_TEAM), due(FIRST_RAID)], ..Self::default() }
        })
    }

    fn has(&self, kind: Kind) -> bool {
        self.operations.iter().any(|operation| operation.kind == kind)
    }

    /// The place it attacks, if an attack of its has set out: that of the last one.
    pub fn attacks(&self) -> Option<usize> {
        let out = self.operations.iter().rev().find(|operation| matches!(operation.kind, Kind::Attack | Kind::Counter) && operation.phase != Phase::Gathers);
        out.map(|operation| operation.place)
    }

    /// Whether any platoon of its goes for or helps place `n`.
    fn sees_to(&self, n: usize) -> bool {
        self.operations.iter().any(|operation| operation.place == n && matches!(operation.kind, Kind::Attack | Kind::Counter | Kind::Help))
    }
}

/// One of `from`, by chance.
fn any(world: &mut World, from: &[usize]) -> Option<usize> {
    from.get(((world.rng.next_f64() * from.len() as f64) as usize).min(from.len().saturating_sub(1))).copied()
}

fn chance(world: &mut World, of: f64) -> bool {
    world.rng.next_f64() < of
}

impl Director {
    /// Half a second of both staffs.
    pub(super) fn plan(&mut self, game: &mut Game, battle: &Battle) {
        for side in [0, 1] {
            self.assign(battle, side);
            if battle.ended.is_some() {
                continue;
            }
            self.watch(&game.world, battle, side);
            self.keep_reserves(&game.world, battle, side);
            self.carry_on(&mut game.world, battle, side);
            self.decide(&mut game.world, battle, side);
            self.send_ambulances(&game.world, battle, side);
            self.call_out(game, battle, side);
        }
    }

    /// What the staff of `side` has going, for the tests and the balance: what, the number of the place, how far it has come and how many platoons
    /// and aircraft are on it.
    #[cfg(test)]
    pub fn operations(&self, side: usize) -> Vec<(String, usize, String, [usize; 2])> {
        let desk = self.front.as_ref().map(|front| &front.desks[side]);
        desk.into_iter().flat_map(|desk| &desk.operations).map(|operation| (format!("{:?}", operation.kind), operation.place, format!("{:?}", operation.phase), [operation.platoons.len(), operation.aircraft.len()])).collect()
    }

    fn desk(&mut self, side: usize) -> Option<&mut Desk> {
        self.front.as_mut().map(|front| &mut front.desks[side])
    }

    /// Counts the enemies at each place `side` holds, once someone of its own has seen one of them there.
    fn watch(&mut self, world: &World, battle: &Battle, side: usize) {
        let seen: Vec<u32> = world.entities.all::<Bot>().filter(|(id, bot)| bot.sight.sees && world.entities.get::<Player>(*id).is_some_and(|player| player.team == SIDES[side])).filter_map(|(_, bot)| bot.sight.target).collect();
        let foes: Vec<(u32, [f32; 2])> = super::super::fighters(world).filter(|&(_, of, _)| of == 1 - side).map(|(id, _, at)| (id, at)).collect();
        let at = |n: usize| {
            let near = Place { radius: battle.place(n).radius + NEAR, ..battle.place(n).clone() };
            let there: Vec<u32> = foes.iter().filter(|&&(_, at)| near.holds(at)).map(|&(id, _)| id).collect();
            (there.len() >= REAL && there.iter().any(|id| seen.contains(id))).then_some((n, there.len()))
        };
        let attacked = (0..battle.points.len() + 2).filter(|&n| battle.holder(n) == Some(side)).filter_map(at).collect();
        if let Some(desk) = self.desk(side) {
            desk.attacked = attacked;
        }
    }

    /// Gives platoon `p` of `side` its orders, or none.
    fn order_platoon(&mut self, side: usize, p: usize, orders: Option<(Place, bool)>) {
        let platoon = &mut self.platoons[side][p];
        (platoon.orders, platoon.reserve) = (orders, false);
    }

    /// Has ways across country to place `n` looked for, one for each of `platoons` of `side` ([`Director::look_over`]).
    fn find_ways(&mut self, world: &mut World, battle: &Battle, side: usize, platoons: &[usize], n: usize) {
        let to = battle.place(n).at;
        let shuns: Vec<([f32; 2], f32)> = (0..battle.points.len() + 2).filter(|&other| other != n && battle.holder(other) == Some(1 - side)).map(|other| (battle.place(other).at, battle.place(other).radius + PAST_THEM)).collect();
        for &p in platoons {
            let from = self.platoons[side][p].units.iter().find_map(|&u| flat(world, self.units[side][u].vid));
            let fancy = (world.rng.next_f64() * f64::from(u32::MAX)) as u32;
            let beside = platoons.iter().copied().filter(|&other| other != p).collect();
            self.platoons[side][p].track = from.map(|from| country::Track::new([from, to], fancy, shuns.clone(), beside)).unwrap_or_default();
        }
    }

    /// Goes on a little with the way of one of the platoons that are about to set out.
    pub(super) fn look_over(&mut self, world: &mut World) {
        let Some(front) = &mut self.front else { return };
        for platoons in &mut self.platoons {
            let Some(p) = platoons.iter().position(|platoon| !platoon.track.proven()) else { continue };
            if let Some((to, beside)) = platoons[p].track.asked_for() {
                // Not by the ways that have been found there for the others, but for both their ends.
                let ways = beside.iter().flat_map(|&other| platoons[other].track.points()).filter(|&at| far(at, to) < LAST_OF_IT && far(at, to) > ELSEWHERE).map(|at| (at, ELSEWHERE)).collect();
                platoons[p].track.begin(&front.country, ways);
            }
            platoons[p].track.prove(&mut front.country, world);
            return;
        }
    }

    /// Whether `operation` may set out: it has been told of for long enough, `seconds`, and knows its way.
    fn sets_out(&self, side: usize, operation: &Operation, seconds: u32) -> bool {
        let knows = operation.platoons.iter().all(|&p| self.platoons[side][p].track.proven());
        operation.over(seconds) && (knows || operation.over(seconds + LOOKED_OVER_BY))
    }

    /// How many vehicles of platoon `p` are out with it, crewed and in order.
    fn fit(&self, world: &World, side: usize, p: usize) -> usize {
        self.platoons[side][p].units.iter().filter(|&&u| self.units[side][u].out && !self.units[side][u].left && self.driver(world, side, u).is_some() && !disabled(world, self.units[side][u].vid)).count()
    }

    /// Platoon `p` of `side` has done what it was told at place `n`: it waits there for more if its side has the place and it is still fit
    /// for it, and else goes home.
    fn release(&mut self, world: &World, battle: &Battle, side: usize, p: usize, n: usize) {
        let stays = battle.holder(n) == Some(side) && !battle.is_base(n) && matches!(self.platoons[side][p].state, State::Marching | State::Fighting) && self.fit(world, side, p) >= FIT;
        let platoon = &mut self.platoons[side][p];
        (platoon.orders, platoon.reserve) = (stays.then(|| (battle.place(n).clone(), true)), stays);
    }

    /// Looks after the platoons that wait near the enemy: worn down they go home, and when the place they are at is lost they go to the next.
    fn keep_reserves(&mut self, world: &World, battle: &Battle, side: usize) {
        for p in 0..self.platoons[side].len() {
            if !self.platoons[side][p].reserve {
                continue;
            }
            let at = self.platoons[side][p].orders.as_ref().map(|(place, _)| place.at).unwrap_or(battle.bases[side].at);
            let near = battle.nearest_held(side, at).filter(|&n| !battle.is_base(n));
            match near {
                Some(n) if self.fit(world, side, p) >= FIT => self.release(world, battle, side, p, n),
                _ => self.order_platoon(side, p, None),
            }
        }
    }

    /// Takes every operation of `side` as far as it has come, and ends those that are done.
    fn carry_on(&mut self, world: &mut World, battle: &Battle, side: usize) {
        let Some(mut operations) = self.desk(side).map(|desk| std::mem::take(&mut desk.operations)) else { return };
        operations.retain_mut(|operation| {
            operation.since += EVERY;
            let goes_on = match operation.kind {
                Kind::Attack | Kind::Counter => self.attack(battle, side, operation, world),
                Kind::Help => self.help(battle, side, operation),
                Kind::Shelling => self.shell(world, battle, side, operation),
                Kind::Drones => self.send_team(world, battle, side, operation),
                Kind::Raid => self.raid(world, battle, side, operation),
            };
            if !goes_on {
                tracing::debug!(side, kind = ?operation.kind, place = battle.place(operation.place).name, "operation over");
                for &p in &operation.platoons {
                    if matches!(operation.kind, Kind::Attack | Kind::Counter | Kind::Help) { self.release(world, battle, side, p, operation.place) } else { self.order_platoon(side, p, None) }
                }
                self.call_back(world, side, &operation.aircraft);
            }
            goes_on
        });
        if let Some(desk) = self.desk(side) {
            desk.operations = operations;
        }
    }

    /// Leaves out of `operation` those of its platoons that have turned back, or never got away.
    fn leave_out(&mut self, side: usize, operation: &mut Operation) {
        let late = operation.over(SETS_OUT_BY);
        let platoons = &mut self.platoons[side];
        operation.platoons.retain(|&p| {
            let stays = match platoons[p].state {
                State::Marching | State::Fighting => true,
                State::Forming => !late,
                State::FallingBack => false,
            };
            if !stays {
                platoons[p].orders = None;
            }
            stays
        });
    }

    fn attack(&mut self, battle: &Battle, side: usize, operation: &mut Operation, world: &World) -> bool {
        let place = battle.place(operation.place);
        let has = battle.holder(operation.place) == Some(side);
        match operation.phase {
            Phase::Gathers => {
                if self.sets_out(side, operation, operation.gathers()) {
                    for &p in &operation.platoons {
                        self.order_platoon(side, p, Some((place.clone(), false)));
                    }
                    operation.enter(Phase::UnderWay);
                }
                !has
            }
            Phase::UnderWay => {
                self.leave_out(side, operation);
                if has {
                    for &p in &operation.platoons {
                        self.order_platoon(side, p, Some((place.clone(), true)));
                    }
                    operation.enter(Phase::There);
                }
                !operation.platoons.is_empty() && !operation.over(GIVES_UP) && (has || battle.can_take(side, operation.place))
            }
            Phase::There => {
                self.leave_out(side, operation);
                has && !operation.platoons.is_empty() && !operation.over(HOLDS[1]) && !(operation.over(HOLDS[0]) && self.relieved(world, battle, side, operation.place))
            }
        }
    }

    fn help(&mut self, battle: &Battle, side: usize, operation: &mut Operation) -> bool {
        if operation.phase == Phase::Gathers {
            if self.sets_out(side, operation, 0) {
                for &p in &operation.platoons {
                    self.order_platoon(side, p, Some((battle.place(operation.place).clone(), true)));
                }
                operation.enter(Phase::UnderWay);
            }
            return true;
        }
        self.leave_out(side, operation);
        let quiet = self.desk(side).is_none_or(|desk| desk.attacked.iter().all(|&(n, _)| n != operation.place));
        battle.holder(operation.place) == Some(side) && !operation.platoons.is_empty() && !(operation.over(HELPS) && quiet) && !operation.over(GIVES_UP)
    }

    /// The mortars, the first of `operation`'s platoons, and those who guard them.
    fn shell(&mut self, world: &mut World, battle: &Battle, side: usize, operation: &mut Operation) -> bool {
        let place = battle.place(operation.place);
        let Some(&battery) = operation.platoons.first() else { return false };
        if operation.phase == Phase::Gathers {
            if self.sets_out(side, operation, 0) {
                self.order_platoon(side, battery, Some((place.clone(), true)));
                self.fire_on(world, side, battery, Some(place));
                operation.enter(Phase::UnderWay);
            }
            return battle.holder(operation.place) == Some(1 - side);
        }
        // Their guard comes along, the same way, as soon as they have found a place to stand.
        let first = self.platoons[side][battery].units.iter().copied().filter(|&u| self.units[side][u].out).min();
        if let (Some(&guard), Some(at)) = (operation.platoons.get(1), first.and_then(|u| self.units[side][u].spot))
            && self.platoons[side][guard].orders.as_ref().is_none_or(|(place, _)| far(place.at, at) > 1.0)
        {
            self.platoons[side][guard].track = self.platoons[side][battery].track.clone();
            self.order_platoon(side, guard, Some((Place { name: String::new(), at, radius: GUARDED }, true)));
        }
        let state = self.platoons[side][battery].state;
        if operation.phase == Phase::UnderWay && state == State::Fighting {
            // Whoever is at the gun by now.
            self.fire_on(world, side, battery, Some(place));
            self.call(side, false, format!("Our mortars open fire on {}", place.name));
            operation.enter(Phase::There);
        }
        let done = match operation.phase {
            Phase::There => operation.over(FIRES_FOR) || state != State::Fighting,
            _ => operation.over(GIVES_UP) || state == State::FallingBack || state == State::Forming && operation.over(SETS_OUT_BY),
        };
        if !done && battle.holder(operation.place) == Some(1 - side) {
            return true;
        }
        self.fire_on(world, side, battery, None);
        // On to another place of the enemy's not far from there, with whoever is left.
        let here = first.and_then(|u| flat(world, self.units[side][u].vid)).filter(|_| operation.more > 0 && operation.phase == Phase::There && state == State::Fighting);
        let next = here.and_then(|here| {
            let theirs = (0..battle.points.len() + 2).filter(|&n| n != operation.place && !battle.is_base(n) && battle.holder(n) == Some(1 - side));
            theirs.map(|n| (n, far(battle.place(n).at, here))).filter(|&(_, off)| off < GOES_ON_TO).min_by(|a, b| a.1.total_cmp(&b.1))
        });
        let Some((next, _)) = next else { return false };
        (operation.place, operation.more) = (next, operation.more - 1);
        self.find_ways(world, battle, side, &[battery], next);
        operation.enter(Phase::Gathers);
        true
    }

    /// Has the gunners of platoon `p` fire on `place`, whoever is there, or no longer.
    fn fire_on(&self, world: &mut World, side: usize, p: usize, place: Option<&Place>) {
        for &u in &self.platoons[side][p].units {
            let gunner = gunner_seat(self.units[side][u].kind).and_then(|index| world.entities.get::<Seats>(self.units[side][u].vid)?.rider(index));
            if let Some(mut bot) = gunner.and_then(|id| world.entities.get_mut::<Bot>(id)) {
                bot.fires_on = place.map(|place| (place.at, place.radius));
            }
        }
    }

    /// The helicopter and the team it sets down.
    fn send_team(&mut self, world: &World, battle: &Battle, side: usize, operation: &mut Operation) -> bool {
        let Some(&u) = operation.aircraft.first() else { return false };
        let home = self.units[side][u].lift == Some(lift::Lift::Boards);
        match operation.phase {
            Phase::Gathers => {
                self.units[side][u].raids = Some(operation.place);
                if !home {
                    operation.enter(Phase::UnderWay);
                }
                let goes_on = !operation.over(TAKES_OFF_BY) && battle.holder(operation.place) == Some(1 - side) && !world.entities.dead(self.units[side][u].vid);
                if !goes_on {
                    self.units[side][u].raids = None;
                }
                goes_on
            }
            // It is over once it is home again, or lost.
            _ => {
                if home {
                    self.units[side][u].raids = None;
                }
                !home
            }
        }
    }

    /// The bombers of a raid, and the fighters that go along.
    fn raid(&mut self, world: &World, battle: &Battle, side: usize, operation: &mut Operation) -> bool {
        if operation.phase == Phase::Gathers {
            operation.enter(Phase::UnderWay);
        }
        // It is over once no bomber is on its way there, or its own side has the place.
        battle.holder(operation.place) == Some(1 - side) && operation.aircraft.iter().any(|&u| {
            self.units[side][u].kind == KIND_PE2 && self.pilot(world, side, u).is_some_and(|(_, mission)| matches!(mission.task, Task::Bombs(_)) && matches!(mission.stage, Stage::Stands | Stage::TaxiesOut | Stage::TakesOff | Stage::Flies))
        })
    }

    /// The platoons of `side` that could set out: whole or nearly so, with nothing to do, at the airfield or near the enemy.
    fn free(&self, world: &World, side: usize) -> Vec<usize> {
        let ready = |&u: &usize| self.units[side][u].held == 0 && self.driver(world, side, u).is_some();
        let fit = |p: &usize| {
            let platoon = &self.platoons[side][*p];
            let whole = platoon.units.iter().filter(|u| ready(u)).count() + 1 >= platoon.units.len().max(2);
            let waits = platoon.state == State::Forming && platoon.orders.is_none() && whole || platoon.reserve && platoon.state == State::Fighting;
            // None that is about to set out.
            let sent = self.front.as_ref().is_some_and(|front| front.desks[side].operations.iter().any(|operation| operation.platoons.contains(p)));
            waits && !sent && platoon.led.is_none() && !platoon.garrison && !self.behind(side, *p)
        };
        (0..self.platoons[side].len()).filter(fit).collect()
    }

    /// Those of `free` in the order they are to go to `at`: the nearest first, but for chance.
    fn nearest_first(&self, world: &mut World, side: usize, free: Vec<usize>, at: [f32; 2]) -> Vec<usize> {
        let mut ordered: Vec<(f32, usize)> = free.into_iter().map(|p| (self.gap(world, side, p, at).unwrap_or(f32::MAX) + world.rng.next_f64() as f32 * EITHER, p)).collect();
        ordered.sort_by(|a, b| a.0.total_cmp(&b.0));
        ordered.into_iter().map(|(_, p)| p).collect()
    }

    /// Starts what it is time for.
    fn decide(&mut self, world: &mut World, battle: &Battle, side: usize) {
        let last_light = battle.left < LAST_LIGHT * TICK_RATE;
        let Some(desk) = self.desk(side) else { return };
        for due in &mut desk.due {
            *due = due.saturating_sub(EVERY);
        }
        desk.leaderless = desk.leaderless.saturating_sub(EVERY);
        for (_, left) in &mut desk.lost {
            *left = left.saturating_sub(EVERY);
        }
        if last_light {
            desk.due[ATTACK] = desk.due[ATTACK].min((LAST_ATTACKS[1] * TICK_RATE as f32) as u32);
        }
        // What it has lost and won back since the last look.
        desk.lost.retain(|&(n, _)| battle.holder(n) != Some(side));
        let lost: Vec<usize> = (0..battle.sectors.len()).filter(|&n| battle.sectors[n].home == side && battle.sectors[n].owner != side && desk.lost.iter().all(|&(other, _)| other != n)).collect();
        for n in lost {
            desk.lost.push((n, between(&mut world.rng, COUNTERS)));
        }
        self.send_help(world, battle, side);
        self.counter(world, battle, side);
        if self.desk(side).is_some_and(|desk| desk.leaderless > 0) {
            return;
        }
        self.go_forward(world, battle, side, last_light);
        self.send_mortars(world, battle, side);
        self.send_drones(world, battle, side);
        self.send_bombers(world, battle, side);
    }

    /// A platoon goes to a place of `side`'s that is really being attacked, all of them to its airfield.
    fn send_help(&mut self, world: &mut World, battle: &Battle, side: usize) {
        let Some(desk) = self.desk(side) else { return };
        let helps = desk.has(Kind::Help);
        let worst = desk.attacked.iter().filter(|&&(n, _)| !desk.sees_to(n) && (!helps || battle.is_base(n))).max_by_key(|&&(n, there)| (battle.is_base(n), there)).copied();
        let Some((n, _)) = worst else { return };
        let free = self.free(world, side);
        let mut free = self.nearest_first(world, side, free, battle.place(n).at);
        if !battle.is_base(n) {
            free.truncate(1);
        }
        if !free.is_empty() {
            self.find_ways(world, battle, side, &free, n);
            let aboard = self.climbs_aboard(world, battle, side, &free);
            self.call(side, false, format!("Help sets out for {}: climb aboard at {aboard}", battle.place(n).name));
            self.start(side, Operation::new(Kind::Help, n, free, Vec::new()));
        }
    }

    /// What was lost longest ago is to be won back.
    fn counter(&mut self, world: &mut World, battle: &Battle, side: usize) {
        let Some(desk) = self.desk(side) else { return };
        if desk.has(Kind::Counter) {
            return;
        }
        let Some(n) = desk.lost.iter().find(|&&(n, left)| left == 0 && !desk.sees_to(n) && battle.can_take(side, n)).map(|&(n, _)| n) else { return };
        let free = self.free(world, side);
        let mut free = self.nearest_first(world, side, free, battle.place(n).at);
        free.truncate(2);
        if !free.is_empty() {
            self.find_ways(world, battle, side, &free, n);
            let aboard = self.climbs_aboard(world, battle, side, &free);
            self.call(side, false, format!("We are to win {} back: climb aboard at {aboard}", battle.place(n).name));
            self.start(side, Operation::new(Kind::Counter, n, free, Vec::new()));
        }
    }

    /// An attack on the enemy, on the checkpoint that is nearest, weakest or simply next, or on their airfield when it is open.
    fn go_forward(&mut self, world: &mut World, battle: &Battle, side: usize, last_light: bool) {
        let Some(desk) = self.desk(side) else { return };
        let on = desk.operations.iter().filter(|operation| operation.kind == Kind::Attack && operation.phase != Phase::There).count();
        if desk.due[ATTACK] > 0 || on >= if last_light { 2 } else { 1 } {
            return;
        }
        let last = desk.last;
        let free = self.free(world, side);
        if free.is_empty() {
            return;
        }
        let there: Vec<usize> = {
            let there = counter(world);
            (0..battle.points.len() + 2).map(|n| there(battle.place(n))[1 - side]).collect()
        };
        let base = battle.bases[side].at;
        // How far the nearest platoon that could go has to it.
        let from = |at: [f32; 2]| free.iter().filter_map(|&p| self.gap(world, side, p, at)).fold(far(at, base), f32::min);
        let open: Vec<usize> = (0..battle.points.len() + 2).filter(|&n| battle.can_take(side, n) && !self.front.as_ref().is_some_and(|front| front.desks[side].sees_to(n))).collect();
        let open: Vec<(usize, f32)> = open.into_iter().map(|n| (n, from(battle.place(n).at))).collect();
        let weighed: Vec<(usize, f32)> = open.into_iter().map(|(n, off)| {
            let again = if last == Some(n) { 3.0 } else { 0.0 };
            let prize = if battle.is_base(n) { -2.5 } else { 0.0 };
            (n, off / 1000.0 + there[n] as f32 * 0.07 + again + prize + world.rng.next_f64() as f32 * 1.2)
        }).collect();
        let Some(&(n, _)) = weighed.iter().min_by(|a, b| a.1.total_cmp(&b.1)) else { return };
        let mut platoons = self.nearest_first(world, side, free, battle.place(n).at);
        if !battle.is_base(n) && !last_light {
            // One stays behind if it can.
            let two = platoons.len() > 2 || (platoons.len() == 2 && chance(world, IN_FORCE));
            platoons.truncate(if two { 2 } else { 1 });
        } else if battle.is_base(n) && platoons.len() < 2 {
            return;
        }
        let fighters = if chance(world, COVERED) { self.on_the_stands(world, side, KIND_PLANE).into_iter().take(1 + usize::from(battle.is_base(n))).collect() } else { Vec::new() };
        self.send_up(world, side, &fighters, Task::Covers(battle.place(n).at));
        let next = between(&mut world.rng, if last_light { LAST_ATTACKS } else { ATTACKS });
        if let Some(desk) = self.desk(side) {
            (desk.due[ATTACK], desk.last) = (next, Some(n));
        }
        self.find_ways(world, battle, side, &platoons, n);
        let aboard = self.climbs_aboard(world, battle, side, &platoons);
        self.call(side, false, format!("Attack on {}: climb aboard at {aboard}", battle.place(n).name));
        self.start(side, Operation::new(Kind::Attack, n, platoons, fighters));
    }

    /// The checkpoint of the enemy's that `side` attacks now, or else one of those nearest to it.
    fn worth_firing_on(&mut self, world: &mut World, battle: &Battle, side: usize) -> Option<usize> {
        let attacked = self.desk(side)?.operations.iter().find(|operation| matches!(operation.kind, Kind::Attack | Kind::Counter) && operation.phase != Phase::There).map(|operation| operation.place);
        let theirs = |n: &usize| !battle.is_base(*n) && battle.holder(*n) == Some(1 - side);
        if let Some(n) = attacked.filter(|n| theirs(n) && chance(world, 0.6)) {
            return Some(n);
        }
        let mut all: Vec<usize> = (0..battle.points.len() + 2).filter(theirs).collect();
        let base = battle.bases[side].at;
        all.sort_by(|&a, &b| far(battle.place(a).at, base).total_cmp(&far(battle.place(b).at, base)));
        all.truncate(4);
        any(world, &all)
    }

    /// The mortars and a platoon to guard them.
    fn send_mortars(&mut self, world: &mut World, battle: &Battle, side: usize) {
        if self.desk(side).is_none_or(|desk| desk.due[SHELLING] > 0 || desk.has(Kind::Shelling)) {
            return;
        }
        let ready = |p: &usize| self.battery(side, *p) && self.platoons[side][*p].state == State::Forming && self.platoons[side][*p].units.iter().all(|&u| self.units[side][u].held == 0 && self.driver(world, side, u).is_some());
        let Some(battery) = (0..self.platoons[side].len()).find(ready) else { return };
        // One from the airfield, as they are, and the last of those: the first are the heaviest, for the attacks.
        let guard = self.free(world, side).into_iter().rev().find(|&p| self.platoons[side][p].state == State::Forming);
        let Some(guard) = guard else { return };
        let Some(n) = self.worth_firing_on(world, battle, side) else { return };
        let next = between(&mut world.rng, SHELLINGS) + FIRES_FOR * TICK_RATE;
        if let Some(desk) = self.desk(side) {
            desk.due[SHELLING] = next;
        }
        self.find_ways(world, battle, side, &[battery], n);
        self.start(side, Operation::new(Kind::Shelling, n, vec![battery, guard], Vec::new()));
    }

    /// The helicopter with its team.
    fn send_drones(&mut self, world: &mut World, battle: &Battle, side: usize) {
        if self.desk(side).is_none_or(|desk| desk.due[TEAM] > 0 || desk.has(Kind::Drones)) {
            return;
        }
        let Some(u) = (0..self.units[side].len()).find(|&u| self.units[side][u].lift == Some(lift::Lift::Boards) && self.units[side][u].held == 0 && self.driver(world, side, u).is_some()) else { return };
        let Some(n) = self.worth_firing_on(world, battle, side) else { return };
        let next = between(&mut world.rng, TEAMS);
        if let Some(desk) = self.desk(side) {
            desk.due[TEAM] = next;
        }
        self.call(side, false, format!("A drone team is flown to {}", battle.place(n).name));
        self.start(side, Operation::new(Kind::Drones, n, Vec::new(), vec![u]));
    }

    /// A raid: on a checkpoint, and now and then on the enemy's airfield.
    fn send_bombers(&mut self, world: &mut World, battle: &Battle, side: usize) {
        if self.desk(side).is_none_or(|desk| desk.due[RAID] > 0 || desk.has(Kind::Raid)) {
            return;
        }
        let bombers = self.on_the_stands(world, side, KIND_PE2);
        let Some(front) = self.front.as_ref().filter(|_| !bombers.is_empty()) else { return };
        let theirs = front.fields[1 - side].1;
        let enemy = if side == 0 { battle.points.len() + 1 } else { 0 };
        let raids = front.desks[side].raids + 1;
        let n = if raids % ON_AIRFIELD == 2 { Some(enemy) } else { self.worth_firing_on(world, battle, side) };
        let Some(n) = n else { return };
        // On an airfield, somewhere along its apron or its car parks.
        let at = if n == enemy { theirs.world([-60.0 + 180.0 * world.rng.next_f64() as f32, 24.0 + 30.0 * world.rng.next_f64() as f32]) } else { battle.place(n).at };
        let fighters: Vec<usize> = self.on_the_stands(world, side, KIND_PLANE).into_iter().take(2).collect();
        self.send_up(world, side, &bombers, Task::Bombs(at));
        self.send_up(world, side, &fighters, Task::Covers(at));
        // The other side hears of it, and sends up what it has.
        if chance(world, SCRAMBLES) {
            let up: Vec<usize> = self.on_the_stands(world, 1 - side, KIND_PLANE).into_iter().take(2).collect();
            self.send_up(world, 1 - side, &up, Task::Covers(at));
        }
        let next = between(&mut world.rng, RAIDS);
        if let Some(desk) = self.desk(side) {
            (desk.due[RAID], desk.raids) = (next, raids);
        }
        self.call(side, false, format!("Our bombers take off for {}", battle.place(n).name));
        self.start(side, Operation::new(Kind::Raid, n, Vec::new(), bombers.into_iter().chain(fighters).collect()));
    }

    fn start(&mut self, side: usize, operation: Operation) {
        tracing::debug!(side, kind = ?operation.kind, place = operation.place, platoons = ?operation.platoons, aircraft = ?operation.aircraft, "operation starts");
        if let Some(desk) = self.desk(side) {
            desk.operations.push(operation);
        }
    }

    /// An officer of `side` of this `grade` has fallen: without its general it starts nothing new for a while, and nor without the colonel
    /// who has taken over. Both sides are told.
    pub(super) fn beheaded(&mut self, game: &mut Game, battle: &Battle, side: usize, grade: usize) {
        let name = &battle.names[side];
        let alive = |grade: usize| self.posts[side].iter().any(|post| post.officer == Some(grade) && post.bot.is_some_and(|id| game.world.entities.alive(id)));
        let (leads, second) = (grade == GENERAL || grade == COLONEL && !alive(GENERAL), grade == GENERAL && alive(COLONEL));
        if !leads {
            return;
        }
        game.notice(NOTICE_SAY, &if second { format!("The general of {name} has fallen, and the colonel takes over") } else { format!("{name} has nobody left to lead it") });
        if let Some(desk) = self.desk(side) {
            desk.leaderless = LEADERLESS * TICK_RATE;
        }
    }
}

#[cfg(test)]
pub(super) mod tests;
