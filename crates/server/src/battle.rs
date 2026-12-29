//! The battle (GAME-MODES.md#the-battle): two armies, blue and red, fight along a line of points between
//! their bases. This file is its rules: who holds what, who is taking what, the clock and who has
//! won. The armies themselves, who they are and where they are sent, are the [`director`]'s.
//!
//! The front is two numbers. Blue holds the first `held[0]` points counted from its base and red the
//! last `held[1]`, with the ones between nobody's, since a side can only ever take the next one in line.
//!
//! A battle between two airfields (GAME-MODES.md#the-front) has no line. Its points are checkpoints, half of them each
//! side's from the start, of which either side can go for any at any time, and each has a state of its own ([`Sector`]).

use crate::entities::With;
use crate::game::{Player, Vehicle, World};
use shared::airfield::Field;
use shared::consts::{TEAM_BLUE, TEAM_RED, TICK_RATE};
use shared::ranks::{HELD_AGAINST, HELD_FROM};
use shared::vehicles::vehicle_def;

mod director;
pub mod favour;
mod merit;
mod spotting;

pub use director::{Army, Commander, Director, KINDS, garrisoned, outfit};
pub(crate) use director::stands_on;
pub use merit::merit_of;
pub use spotting::Spotted;

/// How long one more fighter than the enemy takes over a point, and how long `CROWD` more or above
/// take, seconds.
const TAKE_SLOW: f32 = 20.0;
const TAKE_FAST: f32 = 8.0;
const CROWD: usize = 7;
/// How long the enemy's base must be held, however many hold it, seconds.
const TAKE_BASE: f32 = 60.0;
/// The base of a side of a front can be taken once the enemy holds this many of the checkpoints it had at the start.
pub const OPENS_AT: usize = 4;
/// How long the result is shown before the world is put back and the next battle starts, seconds.
const AFTERMATH: u32 = 20;

/// The two sides, in the order everything here lists them.
pub const SIDES: [u8; 2] = [TEAM_BLUE, TEAM_RED];

/// Which of [`SIDES`] `team` is.
pub fn side_of(team: u8) -> Option<usize> {
    SIDES.iter().position(|&side| side == team)
}

/// A base or a point: a circle on the map, metres.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    pub at: [f32; 2],
    pub radius: f32,
}

impl Place {
    pub fn holds(&self, [x, z]: [f32; 2]) -> bool {
        (self.at[0] - x).hypot(self.at[1] - z) <= self.radius
    }
}

/// What one side of a front is told with it, besides how it stands: what it has going, which of that is about to set out, in words, and
/// what threatens each of [`Battle::places`] (`ALARM_*`). Nothing, on a line.
#[derive(Clone, Debug, Default)]
pub struct Told {
    pub orders: Vec<shared::protocol::FrontOrder>,
    pub next: String,
    pub alarms: Vec<u8>,
    /// How its air drop stands (`DROP_*`), where it comes down, metres, and in how many seconds.
    pub drop: (u8, [f32; 2], u16),
}

/// How it ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// One of [`SIDES`] won.
    Won(usize),
    Draw,
}

/// Where a side is headed: a point of the line, or the enemy's base.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    Point(usize),
    Base,
}

/// What a side has brought off at a place: taken it, or beaten off an attack on it (`shared::ranks::HELD_MERIT`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Feat {
    pub side: usize,
    /// Its number in [`Battle::places`].
    pub place: usize,
    pub taken: bool,
}

/// One place of a front: whose it is, and how the fight for it stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sector {
    /// The side whose half it lies in, which has it at the start.
    pub home: usize,
    pub owner: usize,
    /// How far the other side is with taking it, 0 to 1.
    pub taking: f32,
    /// The furthest it has got with that in the attack that is on, and the most of its fighters who were there at once.
    pressed: f32,
    came: usize,
    /// Whether both sides have fighters in it.
    pub contested: bool,
}

/// The state of a battle.
#[derive(Clone, Debug)]
pub struct Battle {
    /// What the two sides are called.
    pub names: [String; 2],
    /// Blue's base and red's.
    pub bases: [Place; 2],
    /// From blue's base to red's; of a front blue's checkpoints and then red's.
    pub points: Vec<Place>,
    /// The state of each of [`Battle::places`] of a front. A line has none: its state is in what follows.
    pub sectors: Vec<Sector>,
    /// Where the flagpole of each place stands, `[x, z]` metres: blue's base's, the points' and red's base's.
    pub poles: Vec<[f32; 2]>,
    /// How many points each side holds, counted from its own base.
    pub held: [usize; 2],
    /// How far each side is with taking its goal, 0 to 1.
    pub taking: [f32; 2],
    /// The furthest each side has got with it in the attack it is making, and the most of its fighters who were there at once.
    pub pressed: [f32; 2],
    pub came: [usize; 2],
    /// Enemies and friends in the way of it: whether each side's goal is being fought over.
    pub contested: [bool; 2],
    pub kills: [u32; 2],
    /// How many each side has lost, by the rows of `shared::ranks::LOSSES`.
    pub lost: [[u16; 2]; shared::ranks::LOSSES.len()],
    /// Ticks left to fight.
    pub left: u32,
    /// Set once it is over, with the ticks left of its aftermath.
    pub ended: Option<(Outcome, u32)>,
}

impl Battle {
    pub fn new(bases: [Place; 2], points: Vec<Place>, minutes: f32) -> Self {
        let left = (minutes * 60.0 * TICK_RATE as f32) as u32;
        let poles = std::iter::once(&bases[0]).chain(&points).chain(&bases[1..]).map(|place| place.at).collect();
        Self { names: ["Blue", "Red"].map(String::from), bases, points, sectors: Vec::new(), poles, held: [0; 2], taking: [0.0; 2], pressed: [0.0; 2], came: [0; 2], contested: [false; 2], kills: [0; 2], lost: Default::default(), left, ended: None }
    }

    /// A battle between two `bases` over the checkpoints each side has at the start, blue's and red's.
    pub fn front_between(bases: [Place; 2], [blue, red]: [Vec<Place>; 2], minutes: f32) -> Self {
        let sector = |home: usize| Sector { home, owner: home, taking: 0.0, pressed: 0.0, came: 0, contested: false };
        let held = [blue.len(), red.len()];
        let sectors = std::iter::repeat_n(sector(0), 1 + held[0]).chain(std::iter::repeat_n(sector(1), held[1] + 1)).collect();
        Self { sectors, held, ..Self::new(bases, blue.into_iter().chain(red).collect(), minutes) }
    }

    /// Whether it is a front rather than a line.
    pub fn is_front(&self) -> bool {
        !self.sectors.is_empty()
    }

    /// Place `n` of [`Battle::places`].
    pub fn place(&self, n: usize) -> &Place {
        match n.checked_sub(1) {
            None => &self.bases[0],
            Some(index) => self.points.get(index).unwrap_or(&self.bases[1]),
        }
    }

    /// Who holds place `n`.
    pub fn holder(&self, n: usize) -> Option<usize> {
        match n.checked_sub(1) {
            None => Some(0),
            Some(index) if index < self.points.len() => self.owner(index),
            Some(_) => Some(1),
        }
    }

    /// Who holds `place`, if it is one of the battle's.
    pub fn holder_of(&self, place: &Place) -> Option<usize> {
        self.places().position(|of| of == place).and_then(|n| self.holder(n))
    }

    /// Whether place `n` is a base.
    pub fn is_base(&self, n: usize) -> bool {
        n == 0 || n == self.points.len() + 1
    }

    /// Whether `side` can take place `n` as things stand.
    pub fn can_take(&self, side: usize, n: usize) -> bool {
        if self.is_front() { self.holder(n) == Some(1 - side) && (!self.is_base(n) || self.at_bay(1 - side)) } else { self.number(side) == n }
    }

    /// The side that is taking place `n`, and how far it is with that, 0 to 1.
    pub fn taker(&self, n: usize) -> Option<(usize, f32)> {
        let far = |side: usize| if self.is_front() { self.sectors[n].taking } else { self.taking[side] };
        [0, 1].into_iter().filter(|&side| self.can_take(side, n)).map(|side| (side, far(side))).filter(|&(_, far)| far > 0.0).max_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Whether both sides have fighters in place `n`, which one of them can take.
    pub fn fought_over(&self, n: usize) -> bool {
        if self.is_front() { self.sectors[n].contested } else { [0, 1].into_iter().any(|side| self.number(side) == n && self.contested[side]) }
    }

    /// The place nearest `at` that `side` can take.
    pub fn nearest_to_take(&self, side: usize, at: [f32; 2]) -> Option<usize> {
        self.nearest(at, |n| self.can_take(side, n))
    }

    /// The place nearest `at` that `side` holds.
    pub fn nearest_held(&self, side: usize, at: [f32; 2]) -> Option<usize> {
        self.nearest(at, |n| self.holder(n) == Some(side))
    }

    /// The last place behind someone at `at` that `side` holds: on a line the one it took last.
    pub fn last_held(&self, side: usize, at: [f32; 2]) -> Option<usize> {
        if self.is_front() {
            return self.nearest_held(side, at);
        }
        let front = self.front(side).at;
        self.nearest_held(side, front)
    }

    fn nearest(&self, at: [f32; 2], fits: impl Fn(usize) -> bool) -> Option<usize> {
        let off = |n: usize| director::far(self.place(n).at, at);
        (0..self.points.len() + 2).filter(|&n| fits(n)).min_by(|&a, &b| off(a).total_cmp(&off(b)))
    }

    /// Its places from blue's base to red's, as `poles` has them.
    pub fn places(&self) -> impl Iterator<Item = &Place> {
        std::iter::once(&self.bases[0]).chain(&self.points).chain(&self.bases[1..])
    }

    /// Stands every place's flagpole on open ground beside the roads, clear of the armies' vehicles where they are now.
    pub fn plant(&mut self, world: &World) {
        self.poles = self.places().map(|place| director::pole(world, place)).collect();
    }

    /// What `side` has to take next.
    pub fn goal(&self, side: usize) -> Goal {
        let (held, all) = (self.held[side], self.points.len());
        if held == all {
            Goal::Base
        } else if side == 0 {
            Goal::Point(held)
        } else {
            Goal::Point(all - 1 - held)
        }
    }

    /// The number in [`Battle::places`] of what `side` has to take next.
    fn number(&self, side: usize) -> usize {
        match self.goal(side) {
            Goal::Point(index) => index + 1,
            Goal::Base => (1 - side) * (self.points.len() + 1),
        }
    }

    /// The place `side` has to take next.
    pub fn target(&self, side: usize) -> &Place {
        match self.goal(side) {
            Goal::Point(index) => &self.points[index],
            Goal::Base => &self.bases[1 - side],
        }
    }

    /// The place `side` would lose next: the last point it took, or its base.
    pub fn front(&self, side: usize) -> &Place {
        match (self.held[side], side) {
            (0, _) => &self.bases[side],
            (held, 0) => &self.points[held - 1],
            (held, _) => &self.points[self.points.len() - held],
        }
    }

    /// Whether `side`'s own base is open to be taken.
    pub fn at_bay(&self, side: usize) -> bool {
        if self.is_front() { self.lost_ground(side) >= OPENS_AT } else { self.goal(1 - side) == Goal::Base }
    }

    /// How many of the checkpoints `side` had at the start of a front the enemy holds.
    pub fn lost_ground(&self, side: usize) -> usize {
        self.sectors.iter().filter(|sector| sector.home == side && sector.owner != side).count()
    }

    /// Who holds point `index`.
    pub fn owner(&self, index: usize) -> Option<usize> {
        if self.is_front() {
            self.sectors.get(index + 1).map(|sector| sector.owner)
        } else if index < self.held[0] {
            Some(0)
        } else if index >= self.points.len() - self.held[1] {
            Some(1)
        } else {
            None
        }
    }

    /// Whether a soldier of `side` may come back to life at `at`: in its own base, or on a point it
    /// holds, unless the enemy is there. `count` says how many of each side are in a place.
    pub fn may_return(&self, side: usize, at: [f32; 2], count: impl Fn(&Place) -> [usize; 2]) -> bool {
        let held = self.points.iter().enumerate().filter(|&(index, _)| self.owner(index) == Some(side)).map(|(_, point)| point);
        std::iter::once(&self.bases[side]).chain(held).any(|place| place.holds(at) && count(place)[1 - side] == 0)
    }

    /// One tick of the fight, with `count` saying how many of each side are in a place: what the sides brought off in it.
    pub fn step(&mut self, count: impl Fn(&Place) -> [usize; 2]) -> Vec<Feat> {
        if let Some((_, left)) = &mut self.ended {
            *left = left.saturating_sub(1);
            return Vec::new();
        }
        let feats = if self.is_front() { self.step_front(count) } else { self.step_line(count) };
        if self.ended.is_some() {
            return feats;
        }
        self.left = self.left.saturating_sub(1);
        if self.left == 0 {
            let score = |side: usize| (self.held[side], self.kills[side]);
            self.end(match score(0).cmp(&score(1)) {
                std::cmp::Ordering::Greater => Outcome::Won(0),
                std::cmp::Ordering::Less => Outcome::Won(1),
                std::cmp::Ordering::Equal => Outcome::Draw,
            });
        }
        feats
    }

    /// That of a line, along which each side has one place to take.
    fn step_line(&mut self, count: impl Fn(&Place) -> [usize; 2]) -> Vec<Feat> {
        let mut feats = Vec::new();
        // Both are worked out before either is acted on, so neither side is favoured.
        let there = [0, 1].map(|side| count(self.target(side)));
        let goals = [0, 1].map(|side| self.goal(side));
        for side in [0, 1] {
            let (ours, theirs) = (there[side][side], there[side][1 - side]);
            self.contested[side] = ours > 0 && theirs > 0;
            self.taking[side] = (self.taking[side] + gain(ours, theirs, goals[side] == Goal::Base)).clamp(0.0, 1.0);
            (self.pressed[side], self.came[side]) = (self.pressed[side].max(self.taking[side]), self.came[side].max(ours));
            // An attack is over once none of them is left there and what they had gained is gone.
            if self.taking[side] == 0.0 && ours == 0 {
                let defended = match goals[side] {
                    Goal::Base => true,
                    Goal::Point(index) => self.owner(index) == Some(1 - side),
                };
                if defended && beaten_off(self.pressed[side], self.came[side]) {
                    feats.push(Feat { side: 1 - side, place: self.number(side), taken: false });
                }
                (self.pressed[side], self.came[side]) = (0.0, 0);
            }
        }
        // Only one side can have more than the other on the same point, so both are never done with it at once.
        for side in [0, 1] {
            if self.taking[side] < 1.0 {
                continue;
            }
            feats.push(Feat { side, place: self.number(side), taken: true });
            match goals[side] {
                Goal::Base => self.end(Outcome::Won(side)),
                Goal::Point(index) => {
                    if self.owner(index) == Some(1 - side) {
                        self.held[1 - side] -= 1;
                    }
                    self.held[side] += 1;
                    // The line has moved for both.
                    (self.taking, self.pressed, self.came) = ([0.0; 2], [0.0; 2], [0; 2]);
                    tracing::info!(side, point = self.points[index].name, held = ?self.held, "point taken");
                }
            }
            break;
        }
        feats
    }

    /// That of a front, whose every checkpoint can be taken from whoever has it, and a base once it is at bay.
    fn step_front(&mut self, count: impl Fn(&Place) -> [usize; 2]) -> Vec<Feat> {
        let mut feats = Vec::new();
        for n in 0..self.sectors.len() {
            let owner = self.sectors[n].owner;
            let (taker, base) = (1 - owner, self.is_base(n));
            let there = if self.can_take(taker, n) { count(self.place(n)) } else { [0; 2] };
            let (ours, theirs) = (there[taker], there[owner]);
            let sector = &mut self.sectors[n];
            sector.contested = ours > 0 && theirs > 0;
            sector.taking = (sector.taking + gain(ours, theirs, base)).clamp(0.0, 1.0);
            (sector.pressed, sector.came) = (sector.pressed.max(sector.taking), sector.came.max(ours));
            if sector.taking == 0.0 && ours == 0 {
                if beaten_off(sector.pressed, sector.came) {
                    feats.push(Feat { side: owner, place: n, taken: false });
                }
                (sector.pressed, sector.came) = (0.0, 0);
            }
            if sector.taking < 1.0 {
                continue;
            }
            feats.push(Feat { side: taker, place: n, taken: true });
            if base {
                self.end(Outcome::Won(taker));
                break;
            }
            *sector = Sector { owner: taker, taking: 0.0, pressed: 0.0, came: 0, contested: false, ..*sector };
            self.held[taker] += 1;
            self.held[owner] -= 1;
            tracing::info!(side = taker, checkpoint = self.place(n).name, held = ?self.held, "checkpoint taken");
        }
        feats
    }

    fn end(&mut self, outcome: Outcome) {
        tracing::info!(?outcome, held = ?self.held, kills = ?self.kills, seconds_left = self.left / TICK_RATE, "battle over");
        self.ended = Some((outcome, AFTERMATH * TICK_RATE));
    }

    /// Whether it has ended and its result has been shown for long enough.
    pub fn over(&self) -> bool {
        matches!(self.ended, Some((_, 0)))
    }
}

/// What one tick adds to how far a side with `ours` fighters in a place that `theirs` are in is with taking it, 0 to 1 in all: less than
/// nothing while it has fewer there.
fn gain(ours: usize, theirs: usize, base: bool) -> f32 {
    let by = if ours > theirs {
        1.0 / if base { TAKE_BASE } else { take_seconds(ours - theirs) }
    } else if ours == theirs && ours > 0 {
        0.0
    } else {
        -1.0 / if base { TAKE_BASE } else { TAKE_SLOW }
    };
    by / TICK_RATE as f32
}

/// Whether those who came to take a place, `came` of them at once, and got as far as `pressed` with it, were a real attack to beat off.
fn beaten_off(pressed: f32, came: usize) -> bool {
    pressed >= HELD_FROM || came >= HELD_AGAINST
}

/// How long `more` fighters than the enemy take over a point, seconds.
fn take_seconds(more: usize) -> f32 {
    let t = (more.clamp(1, CROWD) - 1) as f32 / (CROWD - 1) as f32;
    TAKE_SLOW + (TAKE_FAST - TAKE_SLOW) * t
}

/// The living fighters, each with their side and where they are: on foot and awake, or in a vehicle that is not an aircraft or an
/// ambulance.
fn fighters(world: &World) -> impl Iterator<Item = (u32, usize, [f32; 2])> {
    world.entities.ids::<With<Player>>().into_iter().filter_map(|id| {
        let player = world.entities.get::<Player>(id).filter(|_| world.entities.alive(id))?;
        let side = side_of(player.team)?;
        let flying = player.seat.and_then(|seat| world.entities.get::<Vehicle>(seat.vehicle)).is_some_and(|vehicle| vehicle_def(vehicle.kind).body.flies);
        if flying || crate::mechanics::aid::protected(world, id, player) || crate::mechanics::faint::unconscious(world, id) {
            return None;
        }
        let [x, _, z] = crate::mechanics::position_of(world, id)?;
        Some((id, side, [x, z]))
    })
}

/// Those of them in `place`, each with their side.
fn fighters_in(world: &World, place: &Place) -> impl Iterator<Item = (u32, usize)> {
    fighters(world).filter(|&(.., at)| place.holds(at)).map(|(id, side, _)| (id, side))
}

/// How many of each side are in a place, asked of all of them at once: for asking about many places.
pub fn counter(world: &World) -> impl Fn(&Place) -> [usize; 2] {
    let there: Vec<(usize, [f32; 2])> = fighters(world).map(|(_, side, at)| (side, at)).collect();
    move |place| {
        let mut count = [0; 2];
        for &(side, _) in there.iter().filter(|&&(_, at)| place.holds(at)) {
            count[side] += 1;
        }
        count
    }
}

/// How many of each side they are.
pub fn count(world: &World, place: &Place) -> [usize; 2] {
    let mut there = [0; 2];
    for (_, side) in fighters_in(world, place) {
        there[side] += 1;
    }
    there
}

/// Whether player `id` may come back to life at `at`: anywhere, unless there is a battle.
pub fn may_return(world: &World, id: u32, at: [f32; 2]) -> bool {
    let Some(battle) = &world.battle else { return true };
    let side = world.entities.get::<Player>(id).and_then(|player| side_of(player.team));
    side.is_some_and(|side| battle.may_return(side, at, |place| count(world, place)))
}

/// Nobody comes on nearer the flagpole than this, metres, nor at an airfield nearer its service road and all that aircraft roll on.
const OFF_THE_POLE: f32 = 2.0;
const OFF_THE_ROAD: f32 = 4.0;
/// How far apart the places to come on at an airfield are, metres: close enough to find the ground between its buildings.
const BETWEEN_HOUSES: f32 = 4.0;

/// Where people of `side` come on, `[x, z]` centimetres: open ground round the middle of its base, but not in its flagpole. At an airfield it is by the
/// headquarters and the barracks, out of the way of what rolls there.
pub fn entries(world: &World, battle: &Battle, side: usize) -> Vec<[i32; 2]> {
    let (base, pole) = (&battle.bases[side], battle.poles[side * (battle.points.len() + 1)]);
    let fields: Vec<Field> = world.map.airfields.iter().filter(|_| battle.is_front()).map(Field::of).collect();
    let clear = |&spot: &[f32; 2]| director::far(spot, pole) > OFF_THE_POLE && !fields.iter().any(|field| field.rolled_on(spot, OFF_THE_ROAD));
    let apart = if fields.is_empty() { base.radius / 3.0 } else { BETWEEN_HOUSES };
    director::spots(world, base, apart).into_iter().filter(clear).map(|spot| spot.map(shared::quant::to_cm)).collect()
}

/// The side a vehicle of an army is on, whether or not anyone is in it: a component on the vehicle's entity.
#[derive(crate::entities::Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Enlisted(pub u8);

#[cfg(test)]
mod tests;
