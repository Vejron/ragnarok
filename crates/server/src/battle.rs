//! The battle (GAME-MODES.md#the-battle): two armies, blue and red, fight along a line of points between
//! their bases. This file is its rules: who holds what, who is taking what, the clock and who has
//! won. The armies themselves, who they are and where they are sent, are the [`director`]'s.
//!
//! The front is two numbers. Blue holds the first `held[0]` points counted from its base and red the
//! last `held[1]`, with the ones between nobody's, since a side can only ever take the next one in line.

use crate::entities::With;
use crate::game::{Player, Vehicle, World};
use shared::consts::{TEAM_BLUE, TEAM_RED, TICK_RATE};
use shared::ranks::{HELD_AGAINST, HELD_FROM};
use shared::vehicles::vehicle_def;

mod director;
pub mod favour;
mod merit;
mod spotting;

pub use director::{Army, Director, KINDS, outfit};
pub use merit::merit_of;
pub use spotting::Spotted;

/// How long one more fighter than the enemy takes over a point, and how long `CROWD` more or above
/// take, seconds.
const TAKE_SLOW: f32 = 20.0;
const TAKE_FAST: f32 = 8.0;
const CROWD: usize = 7;
/// How long the enemy's base must be held, however many hold it, seconds.
const TAKE_BASE: f32 = 60.0;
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

/// The state of a battle.
#[derive(Clone, Debug)]
pub struct Battle {
    /// What the two sides are called.
    pub names: [String; 2],
    /// Blue's base and red's.
    pub bases: [Place; 2],
    /// From blue's base to red's.
    pub points: Vec<Place>,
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
        Self { names: ["Blue", "Red"].map(String::from), bases, points, poles, held: [0; 2], taking: [0.0; 2], pressed: [0.0; 2], came: [0; 2], contested: [false; 2], kills: [0; 2], lost: Default::default(), left, ended: None }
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
        self.goal(1 - side) == Goal::Base
    }

    /// Who holds point `index`.
    pub fn owner(&self, index: usize) -> Option<usize> {
        if index < self.held[0] {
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
        let mut feats = Vec::new();
        if let Some((_, left)) = &mut self.ended {
            *left = left.saturating_sub(1);
            return feats;
        }
        // Both are worked out before either is acted on, so neither side is favoured.
        let there = [0, 1].map(|side| count(self.target(side)));
        let goals = [0, 1].map(|side| self.goal(side));
        for side in [0, 1] {
            let (ours, theirs) = (there[side][side], there[side][1 - side]);
            self.contested[side] = ours > 0 && theirs > 0;
            let slow = if goals[side] == Goal::Base { TAKE_BASE } else { TAKE_SLOW };
            let by = if ours > theirs {
                1.0 / if goals[side] == Goal::Base { TAKE_BASE } else { take_seconds(ours - theirs) }
            } else if ours == theirs && ours > 0 {
                0.0
            } else {
                -1.0 / slow
            };
            self.taking[side] = (self.taking[side] + by / TICK_RATE as f32).clamp(0.0, 1.0);
            (self.pressed[side], self.came[side]) = (self.pressed[side].max(self.taking[side]), self.came[side].max(ours));
            // An attack is over once none of them is left there and what they had gained is gone.
            if self.taking[side] == 0.0 && ours == 0 {
                let defended = match goals[side] {
                    Goal::Base => true,
                    Goal::Point(index) => self.owner(index) == Some(1 - side),
                };
                if defended && (self.pressed[side] >= HELD_FROM || self.came[side] >= HELD_AGAINST) {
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
                Goal::Base => {
                    self.end(Outcome::Won(side));
                    return feats;
                }
                Goal::Point(index) => {
                    if self.owner(index) == Some(1 - side) {
                        self.held[1 - side] -= 1;
                    }
                    self.held[side] += 1;
                    // The line has moved for both.
                    (self.taking, self.pressed, self.came) = ([0.0; 2], [0.0; 2], [0; 2]);
                    tracing::info!(side, point = self.points[index].name, held = ?self.held, "point taken");
                    break;
                }
            }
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

    fn end(&mut self, outcome: Outcome) {
        tracing::info!(?outcome, held = ?self.held, kills = ?self.kills, seconds_left = self.left / TICK_RATE, "battle over");
        self.ended = Some((outcome, AFTERMATH * TICK_RATE));
    }

    /// Whether it has ended and its result has been shown for long enough.
    pub fn over(&self) -> bool {
        matches!(self.ended, Some((_, 0)))
    }
}

/// How long `more` fighters than the enemy take over a point, seconds.
fn take_seconds(more: usize) -> f32 {
    let t = (more.clamp(1, CROWD) - 1) as f32 / (CROWD - 1) as f32;
    TAKE_SLOW + (TAKE_FAST - TAKE_SLOW) * t
}

/// The living fighters in `place`, each with their side: on foot or in a vehicle that is not an aircraft or an ambulance.
fn fighters_in(world: &World, place: &Place) -> impl Iterator<Item = (u32, usize)> {
    world.entities.ids::<With<Player>>().into_iter().filter_map(move |id| {
        let player = world.entities.get::<Player>(id).filter(|_| world.entities.alive(id))?;
        let side = side_of(player.team)?;
        let flying = player.seat.and_then(|seat| world.entities.get::<Vehicle>(seat.vehicle)).is_some_and(|vehicle| vehicle_def(vehicle.kind).body.flies);
        let there = !flying && !crate::mechanics::aid::protected(world, id, player) && crate::mechanics::position_of(world, id).is_some_and(|p| place.holds([p[0], p[2]]));
        there.then_some((id, side))
    })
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

/// Where people of the side whose base this is come on, `[x, z]` centimetres: open ground round its middle.
pub fn entries(world: &World, base: &Place) -> Vec<[i32; 2]> {
    director::spots(world, base, base.radius / 3.0).into_iter().map(|spot| spot.map(shared::quant::to_cm)).collect()
}

/// The side a vehicle of an army is on, whether or not anyone is in it: a component on the vehicle's entity.
#[derive(crate::entities::Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Enlisted(pub u8);

#[cfg(test)]
mod tests;
