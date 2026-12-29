//! Turning about where there is no room to do it in one go: a few moves forwards and backwards, straight on and with the wheels turned as far as
//! they go, or on the spot for one on tracks, to where the way on is clear. They are looked for among the walls and the vehicles that stand
//! there with the hull itself, the shortest first and changing gear as seldom as can be.

use super::{Bend, Feeler, Hull, SHORT, pivot, turns_in, wheels, yaw_to};
use crate::game::World;
use rustc_hash::FxHashSet;
use shared::quant::wrap_angle;
use shared::vehicles::{Spec, vehicle_def};
use sim::CarPose;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// How far it goes in one step of the search, metres, or how far one on tracks turns on the spot, radians, and what that counts for in metres.
const LEAP: f32 = 1.5;
const SWIVELS: f32 = 0.4;
const SWIVEL_COSTS: f32 = 1.5;
/// A metre backwards counts for `BACKWARDS` of them forwards, and changing gear for `SHIFTS`.
const BACKWARDS: f32 = 1.2;
const SHIFTS: f32 = 3.0;
/// It looks at `LOOKED_AT` places at the most, `PER_TICK` of them in a tick, no further than `WITHIN` metres from where it is, and takes those within `CELL` metres and a
/// `POINTS`th of a turn of each other for the same.
const LOOKED_AT: usize = 220;
const PER_TICK: usize = 40;
const WITHIN: f32 = 14.0;
const CELL: f32 = 0.7;
const POINTS: f32 = 48.0;
/// The way on is clear once its hull gets round to it and this far down it, metres.
const ONWARD: f32 = 5.0;
/// It reckons with bends this much wider than it can take: its wheels have to be turned first.
const WIDER: f32 = 1.08;
/// How fast it does this, m/s.
pub(crate) const PACE: f32 = 2.5;
/// No move turns it by more than this, radians.
const MOST: f32 = 2.6;

/// One move: backwards or forwards, its nose coming round to the left (1), to the right (-1) or not at all, until it is at `to` and points along `yaw`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move {
    pub back: bool,
    pub swing: f32,
    pub to: [f32; 2],
    pub yaw: f32,
}

/// How tight a bend it reckons with, metres: 0 for one on tracks.
pub(crate) fn bend_of(spec: &Spec) -> f32 {
    if wheels(spec).is_some() { turns_in(spec, PACE) * WIDER } else { 0.0 }
}

#[derive(Clone, Debug)]
struct Place {
    at: [f32; 2],
    yaw: f32,
    /// How high what it drives on is there, and how far it has come, metres.
    surface: f32,
    done: f32,
    cost: f32,
    /// The move that brought it here, and from which place; none for the first.
    by: Option<(bool, f32, usize)>,
}

/// A search for the moves that bring a vehicle to where the way on is clear. One that finds none looks at them all, which is dear, so it goes on
/// a little every tick while the vehicle stands.
#[derive(Clone, Debug)]
pub struct Search {
    from: CarPose,
    goal: [f32; 2],
    places: Vec<Place>,
    seen: FxHashSet<(i32, i32, i32)>,
    open: BinaryHeap<Reverse<(i64, usize)>>,
    left: usize,
}

/// From the same start and as far on, it has looked at the same places.
impl PartialEq for Search {
    fn eq(&self, other: &Self) -> bool {
        (self.from, self.goal, self.left) == (other.from, other.goal, other.left)
    }
}

impl Search {
    /// For a vehicle that stands at `from` and is to go to `goal`.
    pub fn new(from: CarPose, goal: [f32; 2]) -> Self {
        Self { from, goal, places: Vec::new(), seen: FxHashSet::default(), open: BinaryHeap::from([Reverse((0, 0))]), left: LOOKED_AT }
    }

    /// A tick of it for vehicle `vid` of `kind`: `None` while it has not looked at all it may, and then the moves. There are none when the way
    /// is clear already, and when it has found none that help.
    pub fn go_on(&mut self, world: &World, vid: u32, kind: u8) -> Option<Vec<Move>> {
        let Self { from: pose, goal, places, seen, open, left } = self;
        let goal = *goal;
        let (feeler, surface) = Feeler::new(world, vid, kind, pose, &|_| false);
        let Some(hull) = Hull::new(&feeler, kind, pose, surface) else { return Some(Vec::new()) };
        let spec = &vehicle_def(kind).spec;
        let (tight, pivot, wheeled) = (bend_of(spec), pivot(spec), wheels(spec).is_some());
        let start = [pose.position[0], pose.position[2]];
        let far = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        let turn_from = |at: [f32; 2], yaw: f32| wrap_angle(yaw_to(at, goal) - yaw);
        let clear_from = |place: &Place| {
            let bend = Bend { at: place.at, yaw: place.yaw, turn: turn_from(place.at, place.yaw), tight, pivot, back: false };
            // Beside it, inside the circle its wheels take it round, is not where it can go.
            let (off, side) = (far(place.at, goal), bend.turn.sin().abs() * far(place.at, goal));
            if wheeled && (off * bend.turn.cos()).hypot(side - tight) < tight - 0.5 {
                return false;
            }
            let reach = bend.long() + (feeler.long + ONWARD).min(off.max(SHORT));
            hull.goes(&bend, reach, place.done, place.surface, true).is_ok()
        };
        let guess = |at: [f32; 2], yaw: f32| turn_from(at, yaw).abs() * tight.max(1.0) * 0.5;
        let same = |at: [f32; 2], yaw: f32| ((at[0] / CELL).round() as i32, (at[1] / CELL).round() as i32, (yaw * POINTS / std::f32::consts::TAU).round().rem_euclid(POINTS) as i32);
        if places.is_empty() {
            places.push(Place { at: start, yaw: pose.yaw(), surface, done: 0.0, cost: 0.0, by: None });
        }
        let millimetres = |cost: f32| (cost * 1000.0) as i64;
        for _ in 0..PER_TICK.min(*left) {
            *left -= 1;
            let Some(Reverse((_, n))) = open.pop() else { return Some(Vec::new()) };
            let (at, yaw) = (places[n].at, places[n].yaw);
            if !seen.insert(same(at, yaw)) {
                continue;
            }
            if clear_from(&places[n]) {
                return Some(moves_to(places, n));
            }
            let moves: &[(bool, f32)] = if wheeled { &[(false, 0.0), (false, 1.0), (false, -1.0), (true, 0.0), (true, 1.0), (true, -1.0)] } else { &[(false, 0.0), (true, 0.0), (false, 1.0), (false, -1.0)] };
            for &(back, swing) in moves {
                let place = &places[n];
                let on_the_spot = !wheeled && swing != 0.0;
                let turn = swing * if on_the_spot { SWIVELS } else { LEAP / tight.max(1.0) };
                let bend = Bend { at, yaw, turn, tight, pivot, back };
                let long = if on_the_spot { 0.0 } else { LEAP };
                let Ok(surface) = hull.goes(&bend, long, place.done, place.surface, true) else { continue };
                let (to, points) = if swing == 0.0 { bend.after(0.0, LEAP) } else { bend.after(turn, 0.0) };
                if far(to, start) > WITHIN || seen.contains(&same(to, points)) {
                    continue;
                }
                let shifts = place.by.is_none_or(|(before, ..)| before != back) && !on_the_spot;
                let cost = place.cost + if on_the_spot { SWIVEL_COSTS } else { long * if back { BACKWARDS } else { 1.0 } } + if shifts { SHIFTS } else { 0.0 };
                let next = Place { at: to, yaw: points, surface, done: place.done + long, cost, by: Some((back, swing, n)) };
                open.push(Reverse((millimetres(cost + guess(to, points)), places.len())));
                places.push(next);
            }
        }
        (*left == 0).then(Vec::new)
    }
}

/// The moves that lead to place `n`, those that go on the same way as one.
fn moves_to(places: &[Place], mut n: usize) -> Vec<Move> {
    let mut moves: Vec<(Move, f32)> = Vec::new();
    while let Some((back, swing, from)) = places[n].by {
        let turned = (places[n].yaw - places[from].yaw).abs();
        match moves.last_mut() {
            Some((after, by)) if after.back == back && after.swing == swing && *by + turned < MOST => *by += turned,
            _ => moves.push((Move { back, swing, to: places[n].at, yaw: places[n].yaw }, turned)),
        }
        n = from;
    }
    moves.reverse();
    moves.into_iter().map(|(made, _)| made).collect()
}

/// Whether the next `reach` metres of `made` are clear for vehicle `vid` of `kind` at `pose`, who is doing it.
pub(crate) fn clear(world: &World, vid: u32, kind: u8, pose: &CarPose, made: &Move, reach: f32) -> bool {
    let (feeler, surface) = Feeler::new(world, vid, kind, pose, &|_| false);
    let Some(hull) = Hull::new(&feeler, kind, pose, surface) else { return true };
    let spec = &vehicle_def(kind).spec;
    let tight = bend_of(spec);
    let turn = made.swing * if tight > 0.0 { reach / tight } else { SWIVELS };
    let bend = Bend { at: [pose.position[0], pose.position[2]], yaw: pose.yaw(), turn, tight, pivot: pivot(spec), back: made.back };
    hull.goes(&bend, if tight == 0.0 && made.swing != 0.0 { 0.0 } else { reach }, 0.0, surface, true).is_ok()
}
