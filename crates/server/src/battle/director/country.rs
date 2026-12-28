//! The country a front is fought over (GAME-MODES.md#the-front), for the ways its platoons take: a grid of the whole of it with how hard
//! each cell is to drive over. A road is easiest and open ground nearly as good, trees and steep slopes are gone round where there is a way to, and
//! houses and deep water cannot be driven over at all. Each way is searched with a fancy of its own for some parts of the country over others, so
//! that no two attacks on a place need come the same way. What stands in the way of a single vehicle is not seen here: it goes round
//! that by the vehicles' own grid (`navigation`) or as it comes to it.

use super::*;
use shared::airfield::Field;
use shared::terrain::Ground;
use shared::world::{ROAD_FAINT, ROAD_PATH, ROAD_PAVED_PATH};
use platoon::across;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

/// The side of a cell, metres, and how far past the outermost places the grid goes.
const CELL: f32 = 8.0;
const AROUND: f32 = 500.0;
/// How dear a metre is, in tenths of one down a road: over open ground, over an airfield's strips, and so much more for every tree in the cell up to thick
/// woods.
const ROAD: u8 = 10;
const OPEN: u8 = 13;
const STRIPS: u8 = 60;
const TREE: u8 = 14;
const WOODS: u8 = 80;
/// How steep a cell is is seen every `STEP` metres in it, along the grid and across it: each such step that is steeper than a vehicle climbs, metres up per
/// metre, makes it so much dearer, and one half as steep a little, up to `STEEPEST` for the side of a gully.
const STEP: usize = 2;
const CLIMBS: f32 = 0.4;
const TOO_STEEP: u32 = 9;
const SLOPES: u32 = 1;
const STEEPEST: u32 = 170;
/// A vehicle stands and turns round on ground that is no dearer than this for how steep it is.
const LEVEL: u32 = 10;
/// A cell that cannot be driven over: a house in it, or water deeper than this, metres.
const SHUT: u8 = 0;
const DEEP: f32 = 0.6;
/// How far from the middle of a cell to each side it is looked at for those, metres.
const LOOKS: f32 = 3.0;
/// A part of the country that is fancied or not is this many cells wide, and is from `LEAST` to `MOST` hundredths as dear as it is.
const PART: usize = 14;
const FANCY: [u32; 2] = [75, 160];
/// How many times as dear it is near what is to be kept away from.
const SHUNNED: u32 = 4;
/// Two points of a way are no further apart than this, cells.
const LEG: usize = 7;
/// A track is looked over for the vehicle that gets through the least: one on wheels, which does not break trees and sticks in ditches.
const LEAST_ABLE: u8 = KIND_RG32;
/// How many cells of the country a search for a way goes on from in one tick.
const GOES_ON_FROM: usize = 6_000;
/// The most cells of the vehicles' grid looked at in one go to look one over, and with how many left there is no use starting on the next leg of it.
const LOOKS_AT: usize = 5_000;
const TOO_FEW: usize = 3_000;
/// How often a track is planned again round somewhere there is no getting on, before it is given up.
const TRIES: u32 = 60;
/// This near where it leads a track may end, metres, if there is no getting nearer: each vehicle finds its own way on from there.
const ENDS: f32 = 60.0;
/// Which way a track comes at its end is taken from where it is this far from it, metres.
const COMES_FROM: f32 = 230.0;
/// A vehicle nearer a track than `JOINS` metres goes along it to somewhere nearer it than `LEAVES`.
const JOINS: f32 = 160.0;
const LEAVES: f32 = 110.0;

pub(super) struct Country {
    /// Its north-western corner, metres, and how many cells it is wide and deep.
    corner: [f32; 2],
    size: [usize; 2],
    /// How dear each cell is, row by row.
    dear: Vec<u8>,
}

/// Whether `at` is inside `ring`, metres both.
fn inside(ring: &[[i32; 2]], at: [f32; 2]) -> bool {
    let corner = |n: usize| ring[n].map(|v| v as f32 / 100.0);
    let mut within = false;
    for n in 0..ring.len() {
        let (a, b) = (corner(n), corner((n + 1) % ring.len()));
        if (a[1] > at[1]) != (b[1] > at[1]) && at[0] < (b[0] - a[0]) * (at[1] - a[1]) / (b[1] - a[1]) + a[0] {
            within = !within;
        }
    }
    within
}

impl Country {
    /// Looks over the country round `places`.
    pub fn survey(world: &World, places: &[[f32; 2]]) -> Self {
        let least = [0, 1].map(|k| places.iter().map(|at| at[k]).fold(f32::MAX, f32::min) - AROUND);
        let most = [0, 1].map(|k| places.iter().map(|at| at[k]).fold(f32::MIN, f32::max) + AROUND);
        let size = [0, 1].map(|k| ((most[k] - least[k]) / CELL).ceil().max(1.0) as usize);
        let mut country = Self { corner: least, size, dear: vec![SHUT; size[0] * size[1]] };
        let fields: Vec<Field> = world.map.airfields.iter().map(Field::of).collect();
        let map = &world.map;
        for index in 0..country.dear.len() {
            let at = country.middle(index);
            let round = [[0.0, 0.0], [LOOKS, 0.0], [-LOOKS, 0.0], [0.0, LOOKS], [0.0, -LOOKS]].map(|by| [at[0] + by[0], at[1] + by[1]]);
            if !round.iter().all(|at| map.is_inside(to_cm(at[0]), to_cm(at[1]))) {
                continue;
            }
            let deep = round.iter().any(|&[x, z]| world.physics.water_level(x, z).is_some_and(|level| level - map.ground.height_at(x, z) > DEEP));
            if !deep {
                country.dear[index] = if fields.iter().any(|field| field.rolled_on(at, 0.0)) { STRIPS } else { OPEN };
            }
        }
        for tree in &map.trees {
            if let Some(index) = country.cell([tree.x, tree.z].map(|v| v as f32 / 100.0)).filter(|&index| country.dear[index] != SHUT) {
                country.dear[index] = country.dear[index].saturating_add(TREE).min(WOODS);
            }
        }
        for building in &map.buildings {
            let (lo, hi) = building.footprint.iter().fold(([f32::MAX; 2], [f32::MIN; 2]), |(lo, hi), point| {
                let at = point.map(|v| v as f32 / 100.0);
                ([lo[0].min(at[0]), lo[1].min(at[1])], [hi[0].max(at[0]), hi[1].max(at[1])])
            });
            let mut x = lo[0] - CELL;
            while x < hi[0] + CELL {
                let mut z = lo[1] - CELL;
                while z < hi[1] + CELL {
                    if let Some(index) = country.cell([x, z]) {
                        let at = country.middle(index);
                        let corners = [[0.0, 0.0], [LOOKS, LOOKS], [-LOOKS, LOOKS], [LOOKS, -LOOKS], [-LOOKS, -LOOKS]].map(|by| [at[0] + by[0], at[1] + by[1]]);
                        if corners.iter().any(|&at| inside(&building.footprint, at)) {
                            country.dear[index] = SHUT;
                        }
                    }
                    z += CELL;
                }
                x += CELL;
            }
        }
        for index in 0..country.dear.len() {
            if country.dear[index] != SHUT {
                country.dear[index] = (u32::from(country.dear[index]) + country.steep(&map.ground, index)).min(u32::from(u8::MAX)) as u8;
            }
        }
        for road in map.roads.iter().filter(|road| road.kind != ROAD_FAINT) {
            for ends in road.points.windows(2) {
                let (a, b) = (ends[0].map(|v| v as f32 / 100.0), ends[1].map(|v| v as f32 / 100.0));
                let steps = (far(a, b) / (CELL / 2.0)).ceil().max(1.0) as usize;
                for n in 0..=steps {
                    let at = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * n as f32 / steps as f32);
                    if let Some(index) = country.cell(at) {
                        // A path only leads between the trees, up and down as the ground goes, paved or not.
                        let path = || if country.dear[index] == SHUT { SHUT } else { (u32::from(OPEN) + country.steep(&map.ground, index)).min(u32::from(country.dear[index])) as u8 };
                        country.dear[index] = if matches!(road.kind, ROAD_PATH | ROAD_PAVED_PATH) { path() } else { ROAD };
                    }
                }
            }
        }
        country
    }

    /// How much dearer cell `index` is for how steep it is.
    fn steep(&self, ground: &Ground, index: usize) -> u32 {
        let corner = self.middle(index).map(|v| v - CELL / 2.0);
        let rises = |a: [f32; 2], b: [f32; 2]| (ground.height_at(a[0], a[1]) - ground.height_at(b[0], b[1])).abs() / STEP as f32;
        let step = |up: f32| if up > CLIMBS { TOO_STEEP } else if up > CLIMBS / 2.0 { SLOPES } else { 0 };
        let points = (0..CELL as usize).step_by(STEP).flat_map(|i| (0..CELL as usize).step_by(STEP).map(move |j| [i as f32, j as f32]));
        let steps = points.map(|by| [corner[0] + by[0], corner[1] + by[1]]).map(|at| step(rises(at, [at[0] + STEP as f32, at[1]])) + step(rises(at, [at[0], at[1] + STEP as f32])));
        steps.sum::<u32>().min(STEEPEST)
    }

    /// Whether `at` is level enough for a vehicle to stand there and turn round.
    pub fn level(&self, ground: &Ground, at: [f32; 2]) -> bool {
        self.cell(at).is_none_or(|index| self.steep(ground, index) <= LEVEL)
    }

    fn middle(&self, index: usize) -> [f32; 2] {
        let (i, j) = (index % self.size[0], index / self.size[0]);
        [self.corner[0] + (i as f32 + 0.5) * CELL, self.corner[1] + (j as f32 + 0.5) * CELL]
    }

    fn cell(&self, at: [f32; 2]) -> Option<usize> {
        let [i, j] = [0, 1].map(|k| (at[k] - self.corner[k]) / CELL);
        (i >= 0.0 && j >= 0.0 && (i as usize) < self.size[0] && (j as usize) < self.size[1]).then(|| j as usize * self.size[0] + i as usize)
    }

    /// The cell nearest `at` that can be driven over.
    fn open_near(&self, at: [f32; 2]) -> Option<usize> {
        const REACH: i32 = 4;
        let near = (-REACH..=REACH).flat_map(|i| (-REACH..=REACH).map(move |j| [at[0] + i as f32 * CELL, at[1] + j as f32 * CELL]));
        near.filter_map(|at| self.cell(at)).filter(|&index| self.dear[index] != SHUT).min_by(|&a, &b| far(self.middle(a), at).total_cmp(&far(self.middle(b), at)))
    }

    /// How dear each cell is to someone who likes some parts of the country better than others, by their `fancy`, and keeps away from each of `shuns`, a
    /// place and how far round it, metres: 100 for a road in a part they neither like nor dislike, and nought where it is shut.
    fn taken_to(&self, fancy: u32, shuns: &[([f32; 2], f32)]) -> Vec<u32> {
        let wide = self.size[0];
        let mut dear = Vec::with_capacity(self.dear.len());
        for (j, row) in self.dear.chunks_exact(wide).enumerate() {
            for (n, cells) in row.chunks(PART).enumerate() {
                let part = n as u32 ^ ((j / PART) as u32) << 12;
                let liked = FANCY[0] + (part ^ fancy.wrapping_mul(0x9e37_79b9)).wrapping_mul(0x85eb_ca6b).rotate_left(13).wrapping_mul(0xc2b2_ae35) % (FANCY[1] - FANCY[0]);
                dear.extend(cells.iter().map(|&cell| u32::from(cell) * liked));
            }
        }
        let mut shunned = vec![false; dear.len()];
        for &(at, radius) in shuns {
            let n = (radius / CELL).ceil() as i32;
            for index in (-n..=n).flat_map(|i| (-n..=n).map(move |j| [i as f32 * CELL, j as f32 * CELL])).filter_map(|by| self.cell([at[0] + by[0], at[1] + by[1]])) {
                shunned[index] |= far(self.middle(index), at) < radius;
            }
        }
        for (cell, shunned) in dear.iter_mut().zip(shunned) {
            *cell = *cell * if shunned { SHUNNED } else { 1 } / 10;
        }
        dear
    }

    /// The search for a way from `from` to `to`, keeping away from each of `shuns`, a place and how far round it, metres, if it can. `fancy` is what parts
    /// of the country it likes: another number, another way. None when one of the ends is nowhere near open country.
    fn search(&self, [from, to]: [[f32; 2]; 2], fancy: u32, shuns: &[([f32; 2], f32)]) -> Option<Search> {
        let (start, goal) = (self.open_near(from)?, self.open_near(to)?);
        let dear = self.taken_to(fancy, shuns);
        let mut known = vec![u32::MAX; dear.len()];
        known[start] = 0;
        Some(Search { start, goal, wide: self.size[0], known, came: vec![u32::MAX; dear.len()], open: BinaryHeap::from([Reverse((0, start as u32))]), dear })
    }

    /// The points of the way over `cells` to `to`: from the middle of the first, and from each to the furthest that is no worse to drive straight to.
    fn straightened(&self, cells: &[usize], to: [f32; 2]) -> Vec<[f32; 2]> {
        let mut way = vec![self.middle(cells[0])];
        let mut n = 0;
        while n + 1 < cells.len() {
            let worst = |k: usize| cells[n..=k].iter().map(|&cell| self.dear[cell]).max().unwrap_or(OPEN).max(OPEN);
            let next = (n + 1..=(n + LEG).min(cells.len() - 1)).rev().find(|&k| k == n + 1 || self.straight(self.middle(cells[n]), self.middle(cells[k]), worst(k))).unwrap_or(n + 1);
            way.push(self.middle(cells[next]));
            n = next;
        }
        way.pop();
        way.push(to);
        way
    }

    /// Whether every cell on the straight line from `a` to `b` is at most as dear as `most`.
    fn straight(&self, a: [f32; 2], b: [f32; 2], most: u8) -> bool {
        let steps = (far(a, b) / (CELL / 3.0)).ceil().max(1.0) as usize;
        (0..=steps).all(|n| self.cell(std::array::from_fn(|k| a[k] + (b[k] - a[k]) * n as f32 / steps as f32)).is_some_and(|index| (1..=most).contains(&self.dear[index])))
    }
}

/// A search for a way over the country, which goes on a little at a time.
#[derive(Clone)]
struct Search {
    /// The cells it leads from and to.
    start: usize,
    goal: usize,
    wide: usize,
    /// How dear each cell is to those who are to go (`Country::taken_to`).
    dear: Vec<u32>,
    /// How dear the best way to each cell is of those found so far, and the cell that one comes from.
    known: Vec<u32>,
    came: Vec<u32>,
    /// The cells it goes on from, the one with the cheapest way through it first.
    open: BinaryHeap<Reverse<(u32, u32)>>,
}

impl Search {
    /// How dear what is left of a way from cell `(i, j)` can be at least, and a little too much of it: the way is found sooner, and is nearly as good.
    fn left(&self, i: usize, j: usize) -> u32 {
        let least = u32::from(ROAD) * FANCY[0] / 10 * 5 / 4;
        let (di, dj) = (i.abs_diff(self.goal % self.wide) as u32, j.abs_diff(self.goal / self.wide) as u32);
        (10 * di.max(dj) + 4 * di.min(dj)) * least
    }

    /// Goes on from up to `most` more cells. Whether it is over: it has got there, or there is no way.
    fn go_on(&mut self, most: usize) -> bool {
        let (wide, deep) = (self.wide, self.dear.len() / self.wide);
        for _ in 0..most {
            let Some(Reverse((sum, index))) = self.open.pop() else { return true };
            let index = index as usize;
            if index == self.goal {
                return true;
            }
            let so_far = self.known[index];
            let (i, j) = (index % wide, index / wide);
            // It has been gone on from already, by a cheaper way.
            if sum > so_far + self.left(i, j) {
                continue;
            }
            // Nought is shut, as is everything past the edge.
            let at = |i: usize, j: usize| if i < wide && j < deep { self.dear[j * wide + i] } else { 0 };
            for (di, dj) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let (ni, nj) = (i.wrapping_add_signed(di), j.wrapping_add_signed(dj));
                let (diagonal, dear) = (di != 0 && dj != 0, at(ni, nj));
                // Not between two houses that touch at their corners.
                if dear == 0 || diagonal && (at(ni, j) == 0 || at(i, nj) == 0) {
                    continue;
                }
                let next = nj * wide + ni;
                let reached = so_far + dear * if diagonal { 14 } else { 10 };
                if reached < self.known[next] {
                    (self.known[next], self.came[next]) = (reached, index as u32);
                    self.open.push(Reverse((reached + self.left(ni, nj), next as u32)));
                }
            }
        }
        false
    }

    /// The cells of the way it has found, if there is one.
    fn way(&self) -> Option<Vec<usize>> {
        if self.known[self.goal] == u32::MAX {
            return None;
        }
        let mut cells = vec![self.goal];
        while let Some(&last) = cells.last().filter(|&&last| last != self.start) {
            cells.push(self.came[last] as usize);
        }
        cells.reverse();
        Some(cells)
    }
}

/// The way a platoon takes across the country: looked for from one end to the other, and then looked over, both a little at a time.
#[derive(Clone, Default)]
pub(super) struct Track {
    /// Where it leads from and to. None when nobody has asked for one, or there is none.
    ends: Option<[[f32; 2]; 2]>,
    /// The platoons of its side that go to the same place, by their numbers: each goes another way if it can.
    beside: Vec<usize>,
    /// The search for it, while that goes on.
    search: Option<Search>,
    /// The points it is planned through, and which of them it is to be looked over to next.
    plan: Vec<[f32; 2]>,
    next: usize,
    /// The part of it that has been looked over: from each point to the next is open ground.
    way: Vec<[f32; 2]>,
    /// The way over each stretch of a plan that has been found open, by the points it leads between.
    open: BTreeMap<[i32; 4], Vec<[f32; 2]>>,
    /// What it is planned with, and how often it may be planned again.
    fancy: u32,
    shuns: Vec<([f32; 2], f32)>,
    tries: u32,
}

impl Track {
    /// One between these `ends`, still to be looked for, by someone with such a `fancy` who keeps away from each of `shuns` ([`Country::search`]) and from the
    /// ways of the platoons `beside` them.
    pub fn new(ends: [[f32; 2]; 2], fancy: u32, shuns: Vec<([f32; 2], f32)>, beside: Vec<usize>) -> Self {
        Self { ends: Some(ends), beside, fancy, shuns, tries: TRIES, ..Self::default() }
    }

    /// If the search for it has not begun: where it is to lead, and the platoons that go there too.
    pub fn asked_for(&self) -> Option<([f32; 2], &[usize])> {
        self.ends.filter(|_| self.search.is_none() && self.plan.is_empty()).map(|[_, to]| (to, &self.beside[..]))
    }

    /// Begins to look for it, keeping away from `more` as well.
    pub fn begin(&mut self, country: &Country, more: Vec<([f32; 2], f32)>) {
        self.shuns.extend(more);
        self.look_for(country);
    }

    fn look_for(&mut self, country: &Country) {
        self.search = self.ends.and_then(|ends| country.search(ends, self.fancy, &self.shuns));
        if self.search.is_none() {
            self.give_up();
        }
    }

    fn give_up(&mut self) {
        tracing::debug!(ends = ?self.ends, "no way across country");
        *self = Self::default();
    }

    /// Whether all of it has been found and looked over, or there is none.
    pub fn proven(&self) -> bool {
        self.ends.is_none() || self.search.is_none() && !self.plan.is_empty() && self.next >= self.plan.len()
    }

    pub fn points(&self) -> impl DoubleEndedIterator<Item = [f32; 2]> {
        self.way.iter().chain(self.plan.get(self.next..).unwrap_or_default()).copied()
    }

    /// Goes on with it a little: with the search for it, or with looking over what that has found. Where there is no getting on, that part of `country` is
    /// shut from now on, and it is looked for again round that.
    pub fn prove(&mut self, country: &mut Country, world: &mut World) {
        let Some([start, goal]) = self.ends else { return };
        if let Some(search) = &mut self.search {
            if search.go_on(GOES_ON_FROM) {
                let found = search.way();
                self.search = None;
                let Some(cells) = found else { return self.give_up() };
                // What has been looked over of an earlier plan is not again.
                (self.plan, self.next, self.way) = (std::iter::once(start).chain(country.straightened(&cells, goal)).collect(), 1, vec![start]);
            }
            return;
        }
        let mut budget = LOOKS_AT;
        while self.next < self.plan.len() {
            let (from, to) = (self.plan[self.next - 1], self.plan[self.next]);
            let between = [from[0], from[1], to[0], to[1]].map(to_cm);
            if let Some(leg) = self.open.get(&between) {
                self.way.extend(leg);
                self.next += 1;
                continue;
            }
            if budget < TOO_FEW {
                return;
            }
            match leg(world, from, to, &mut budget) {
                Some(leg) => {
                    self.open.insert(between, leg);
                }
                // It has not looked far enough yet, and looks on in the next tick.
                None if world.tracks.cut_short() => return,
                None => return self.turn_off(country, world, from, to),
            }
        }
    }

    /// There is no way from `from` to `to`, the next point of the plan: shuts the first cell between them that cannot be got into, and has
    /// all of it looked for again, so that nobody is led into what is a dead end.
    fn turn_off(&mut self, country: &mut Country, world: &mut World, from: [f32; 2], to: [f32; 2]) {
        let Some([_, goal]) = self.ends else { return };
        let steps = (far(from, to) / CELL).ceil().max(1.0) as usize;
        let (mut at, mut begun) = (from, Vec::new());
        for n in 1..=steps {
            let there = std::array::from_fn(|k| from[k] + (to[k] - from[k]) * n as f32 / steps as f32);
            if let Some(leg) = leg(world, at, there, &mut { LOOKS_AT }) {
                begun.extend(leg);
                at = there;
                continue;
            }
            if far(at, goal) < ENDS {
                // Near enough: it ends here.
                self.way.extend(begun);
                self.plan.truncate(self.next);
                return;
            }
            self.tries = self.tries.saturating_sub(1);
            // Where that cell is shut already it is the one after it that cannot be got to from here.
            let shut = country.cell(there).filter(|&cell| country.dear[cell] != SHUT).or(country.cell(to));
            let Some(shut) = shut.filter(|&shut| self.tries > 0 && country.cell(goal) != Some(shut)) else { return self.give_up() };
            country.dear[shut] = SHUT;
            return self.look_for(country);
        }
        // Bit by bit there is one after all.
        self.way.extend(begun);
        self.next += 1;
    }

    /// Out from its end `to` the way it comes there, one metre long. None if it goes somewhere else.
    pub fn comes_at(&self, to: [f32; 2]) -> Option<[f32; 2]> {
        self.points().next_back().filter(|&end| far(end, to) < ENDS)?;
        let from = self.points().rev().find(|&at| far(at, to) > COMES_FROM).or(self.points().next())?;
        let off = far(from, to).max(1.0);
        Some([(from[0] - to[0]) / off, (from[1] - to[1]) / off])
    }

    /// The points a vehicle at `from` passes that goes along it, one way or the other, to somewhere near it, `to`. None if either is too far from it.
    pub fn along(&self, from: [f32; 2], to: [f32; 2]) -> Option<Vec<[f32; 2]>> {
        let nearest = |at: [f32; 2]| (0..self.way.len()).map(|n| (n, far(self.way[n], at))).min_by(|a, b| a.1.total_cmp(&b.1));
        let ((on, _), (off, _)) = (nearest(from).filter(|&(_, by)| by < JOINS)?, nearest(to).filter(|&(_, by)| by < LEAVES)?);
        Some(if on <= off { self.way[on..=off].to_vec() } else { self.way[off..=on].iter().rev().copied().collect() })
    }
}

/// The way from `from` to `to` for the vehicle a track is looked over for, on the ground or over a bridge.
fn leg(world: &mut World, from: [f32; 2], to: [f32; 2], budget: &mut usize) -> Option<Vec<[f32; 2]>> {
    let [from, to] = [from, to].map(|at| {
        let World { tracks, physics, map, .. } = world;
        [at[0], tracks.level(physics, map, at).unwrap_or_else(|| map.ground.height_at(at[0], at[1])), at[1]]
    });
    across(world, LEAST_ABLE, from, to, budget)
}

#[cfg(test)]
mod tests;
