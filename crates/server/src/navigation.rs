//! Where a soldier can walk, and the way from one place to another: a grid of 1 m cells over the
//! world, each with the height of its floor or blocked, searched with A*. Bots use it to go round
//! buildings, walls and trees instead of walking into them.
//!
//! A cell's floor is the topmost static surface under its middle: the ground, a bridge, or a roof. Under
//! the roof of a house it is the ground floor, where somebody can stand there: a house nobody has shot a hole in is
//! an island of its own, and one with a hole that reaches the ground is walked into, and out of, by that.
//! It is blocked when a 1 m box over it, from a step's height above that floor to above a standing
//! body's head, touches anything static: a wall, a tree, a rock, the world's edge, or ground too
//! steep to climb, or a fence runs through it. Buildings are hollow meshes, so the box test is what makes their walls, which are
//! thin, block the cells they pass through. Two cells next to each other join only when their
//! floors are within `Goer::rise`, so a roof is an island of its own and a bridge joins the road at
//! its ends.
//!
//! A guard rail or a low wall shuts the cells it runs through too, but for whoever can jump one (`find_path_over`): to
//! them it is dear ground, crossed only where the way round is long. Vehicles that stand about are no part of
//! the grid. A search is told of those near its start (`keep_off`), and goes round them.
//!
//! The grid is built a chunk of 16 x 16 cells at a time, when a search first looks there, and a
//! chunk is built again after a building in it is bitten or comes down (`forget`). That is dear, so a
//! search over ground not yet looked at builds as much of it as its budget is good for and is cut
//! short there (`cut_short`): asked again the next tick, it gets further.
//!
//! An army's vehicles go across country by a grid of the same kind (`NavGrid::driven`), with bigger cells
//! that have room for a tank. Fences do not stop them, and nor does ground a soldier could step over, but
//! deep water and banks do. A tree or a wall a heavy vehicle would break is ground it would rather go
//! round, and shut to a light one. One on wheels would much rather go round a ditch, which it may stick in: tracks climb out of it.

use rustc_hash::{FxHashMap, FxHashSet};
use sim::{CarPose, Obj, Physics, Stops};
use shared::consts::CAPSULE_RADIUS;
use shared::terrain;
use shared::vec3;
use shared::vehicles::{Role, Shape, vehicle_def};
use shared::world::{BUILDING_BRIDGE, ObjId, WorldFile};
use std::cmp::Reverse;
use std::collections::hash_map::Entry;
use std::collections::{BinaryHeap, VecDeque};

/// Who gets about by a grid: how big its cells are and what shuts one, metres.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Goer {
    /// The side of a cell.
    cell: f32,
    /// The box round the middle of a cell that has to be clear: half its width, and how far over the floor it starts
    /// (anything lower is stepped or driven over) and ends.
    half: f32,
    from: f32,
    top: f32,
    /// How far to each side of a straight line cells have to be open as well.
    side: f32,
    /// The most two cells' floors may differ by and still join.
    rise: f32,
    /// A straight line is checked every this many metres along it.
    line_step: f32,
    /// Whether it is a vehicle.
    drives: bool,
}

/// A soldier on foot, who walks up about 45 degrees.
const ON_FOOT: Goer = Goer { cell: 1.0, half: 0.5, from: 0.5, top: 1.9, side: CAPSULE_RADIUS, rise: 1.0, line_step: 0.5, drives: false };
/// A vehicle: the widest and the tallest an army has is a tank, 3.4 m and 2.8 m, and it needs a little room beside it and over it.
const DRIVEN: Goer = Goer { cell: 2.0, half: 2.2, from: 0.7, top: 2.9, side: 0.0, rise: 0.8, line_step: 1.0, drives: true };
/// Water deeper than this shuts a cell to a vehicle, metres.
const WADE: f32 = 0.6;
/// How much dearer a cell with a tree or a wall in it is to a vehicle that would break it, and one with a ditch in it to one on wheels.
const ROUGH: i32 = 4;
const DITCHED: i32 = 12;
/// A ditch, or a hole, is where the ground lies `DITCH_DEEP` metres under that to both sides of it, which are so many metres off along the grid: a vehicle
/// on wheels that goes down into one slowly puts its nose in the far side and sticks. It is in a cell whose middle is no more than `DITCH_BY` metres from its bottom.
const DITCH_DEEP: f32 = 0.9;
/// Its sides are short, so a vehicle gets up them where a bank as steep would be too much for it: the most two cells' floors differ by there and still join, metres.
const DITCH_RISE: f32 = 1.2;
const DITCH_SIDES: [[i32; 2]; 4] = [[3, 0], [0, 3], [2, 2], [2, -2]];
const DITCH_BY: i32 = 1;
/// A vehicle keeps a cell off a drop of more than this, metres. The floor of a bridge is more than `DECK` over the ground, and its sides are walls: a
/// vehicle gets onto one, or off it, only where the two differ by no more than that.
const LEDGE: f32 = 1.5;
const DECK: f32 = 0.4;

/// Cells along each side of a chunk.
const CHUNK: i32 = 16;
/// A cell's floor is looked for from this far above the ground down to this far below it, metres.
const FLOOR_FROM: f32 = 60.0;
const FLOOR_BELOW: f32 = 20.0;
/// One search looks at no more than this many cells: about an 80 m square of them.
pub const MAX_SEARCH: usize = 6_000;
/// Before searching, the open ground round each end is flooded up to this many cells: an end on an
/// island smaller than that (a roof, a walled yard) is found out cheaply, not by searching the
/// whole of `MAX_SEARCH` for it.
const ISLAND: usize = 400;
/// How far round an end that is not open (someone standing against a wall) a search looks for an
/// open cell to start or finish at, cells, and how far its floor may be from the level the end is on, metres.
const NEAR_OPEN: i32 = 2;
const NEAR_LEVEL: f32 = 1.0;
/// What building a chunk costs, counted in the cells a search looks at: about as long (`chunk_cost_in_cells`).
pub const CHUNK_COST: usize = 4_000;
/// A cell is shut to a soldier when a fence or wall passes this near its middle, metres: over half a cell's
/// diagonal, so no step from cell to cell, straight or slanting, crosses one however thin it is.
const FENCE_REACH: f32 = 0.75;
/// A line no higher than this over the floor, metres, is jumped by whoever can, with nothing over it up to `HOP_ROOM`: a guard rail
/// or a low wall, and not a fence, which a winded soldier does not get over.
pub const HOP_OVER: f32 = 1.05;
const HOP_ROOM: f32 = 2.9;
/// How much dearer a cell with such a line in it is than open ground. There are two of them across a line, so it is jumped to save about 16 m.
const HOPPED: i32 = 9;
/// Under a roof at least so high over the ground, metres, the ground floor is looked for from `STOREY` metres over the ground.
const ROOF: f32 = 2.4;
const STOREY: f32 = 2.5;
/// A vehicle that goes no faster than this over the ground, m/s, stands, and the cells it stands in are looked up again once it has moved so far, metres.
const STANDS: f32 = 0.5;
const MOVED: f32 = 0.3;
/// Whoever walks there is lifted so far over the floor to see whether they fit, metres, for the floor not to be in their way.
const STEP: f32 = 0.15;

type Cell = (i32, i32);

/// The ground in a cell: how high its floor is, NaN if it is shut; whether there is something on it that only some get over, a tree or a wall that
/// a heavy vehicle would break or a low line that a soldier would jump; whether it is the ground floor of a house; and to a vehicle, whether a ditch
/// runs through it, and whether it is a bridge's.
#[derive(Clone, Copy, Debug)]
struct Ground {
    floor: f32,
    rough: bool,
    indoors: bool,
    ditch: bool,
    deck: bool,
}

const SHUT: Ground = Ground { floor: f32::NAN, rough: false, indoors: false, ditch: false, deck: false };

const SIDES: [Cell; 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
const AROUND: [Cell; 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)];

/// A grid of a world, built as it is needed: the soldiers' (`default`), or the vehicles' (`driven`).
pub struct NavGrid {
    goer: Goer,
    /// Built chunks by chunk coordinates: each cell's ground, row by row.
    chunks: FxHashMap<Cell, Box<[Ground]>>,
    /// Chunks built so far, and how many there may be before the search under way is cut short.
    fresh: usize,
    most: Option<usize>,
    /// Whether the last search was.
    short: bool,
    /// Whether the search under way is for one that gets over what is `rough`: a vehicle that breaks trees and walls, or a soldier who jumps
    /// low lines; and whether it is for a vehicle on wheels, which sticks in ditches.
    breaks: bool,
    sticks: bool,
    /// The cells shut to the search under way whatever is on them (`keep_off`), and those vehicles stand in, by the vehicle: where its
    /// middle was when they were looked up.
    shut: FxHashSet<Cell>,
    standing: FxHashMap<u32, ([f32; 3], Vec<Cell>)>,
    /// The bridges of the world, once asked for: what is under one is not indoors.
    bridges: Option<FxHashSet<ObjId>>,
    /// Chunks yet to be built before anyone asks for them (`plan`).
    planned: VecDeque<Cell>,
}

impl Default for NavGrid {
    fn default() -> Self {
        Self::of(ON_FOOT)
    }
}

impl NavGrid {
    fn of(goer: Goer) -> Self {
        Self { goer, chunks: FxHashMap::default(), fresh: 0, most: None, short: false, breaks: false, sticks: false, shut: FxHashSet::default(), standing: FxHashMap::default(), bridges: None, planned: VecDeque::new() }
    }

    /// The grid an army's vehicles go across country by.
    pub fn driven() -> Self {
        Self::of(DRIVEN)
    }

    /// The cell `[x, z]` (metres) is in.
    pub fn cell_of(&self, [x, z]: [f32; 2]) -> Cell {
        ((x / self.goer.cell).floor() as i32, (z / self.goer.cell).floor() as i32)
    }

    /// The middle of `cell`, metres.
    fn centre(&self, (i, j): Cell) -> [f32; 2] {
        [(i as f32 + 0.5) * self.goer.cell, (j as f32 + 0.5) * self.goer.cell]
    }

    /// How many chunks have been built.
    pub fn built(&self) -> usize {
        self.chunks.len()
    }

    /// Whether the last way looked for (`find_path`) was not found for want of ground looked at yet:
    /// some of it now has been, so it is worth asking again the next tick.
    pub fn cut_short(&self) -> bool {
        self.short
    }

    /// The ground of `cell`. A search that may build no more ground is told it is shut, and gives up (`short`).
    fn ground(&mut self, physics: &Physics, map: &WorldFile, (i, j): Cell) -> Ground {
        let key = (i.div_euclid(CHUNK), j.div_euclid(CHUNK));
        let cells = match self.chunks.entry(key) {
            Entry::Occupied(built) => built.into_mut(),
            Entry::Vacant(_) if self.most.is_some_and(|most| self.fresh >= most) => {
                self.short = true;
                return SHUT;
            }
            Entry::Vacant(unbuilt) => {
                self.fresh += 1;
                let bridges = self.bridges.get_or_insert_with(|| map.building_ids.iter().zip(&map.buildings).filter(|(_, building)| building.kind == BUILDING_BRIDGE).map(|(&id, _)| id).collect());
                unbuilt.insert(build_chunk(&self.goer, physics, map, bridges, key))
            }
        };
        cells[(j.rem_euclid(CHUNK) * CHUNK + i.rem_euclid(CHUNK)) as usize]
    }

    /// The height of `cell`'s floor, if whoever goes by this grid can be there: a standing soldier, or a vehicle.
    pub fn floor(&mut self, physics: &Physics, map: &WorldFile, cell: Cell) -> Option<f32> {
        let ground = self.ground(physics, map, cell);
        (!ground.floor.is_nan() && (!ground.rough || self.breaks)).then_some(ground.floor)
    }

    /// How high the floor is at `at`, on a bridge too, whoever can be there. None where nobody can.
    pub fn level(&mut self, physics: &Physics, map: &WorldFile, at: [f32; 2]) -> Option<f32> {
        let cell = self.cell_of(at);
        Some(self.ground(physics, map, cell).floor).filter(|floor| !floor.is_nan())
    }

    /// Whether somebody with their feet at `at` is indoors, on the ground floor of a house; `None` where nobody can be at that height, and where
    /// nobody has looked yet.
    pub fn indoors(&self, at: [f32; 3]) -> Option<bool> {
        let (i, j) = self.cell_of([at[0], at[2]]);
        let ground = self.chunks.get(&(i.div_euclid(CHUNK), j.div_euclid(CHUNK)))?[(j.rem_euclid(CHUNK) * CHUNK + i.rem_euclid(CHUNK)) as usize];
        ((ground.floor - at[1]).abs() <= NEAR_LEVEL).then_some(ground.indoors)
    }

    /// Whether there is room at `at` and `round` it (metres), with no tree, wall or ditch in the way.
    pub fn room(&mut self, physics: &Physics, map: &WorldFile, at: [f32; 2], round: f32) -> bool {
        // Its own box takes a cell some way past its edge.
        let round = (round - self.goer.half).max(0.0);
        let (lo, hi) = (self.cell_of(at.map(|v| v - round)), self.cell_of(at.map(|v| v + round)));
        (lo.0..=hi.0).all(|i| (lo.1..=hi.1).all(|j| {
            let ground = self.ground(physics, map, (i, j));
            !ground.floor.is_nan() && !ground.rough && !ground.ditch
        }))
    }

    /// Whether a ditch runs by `at`.
    pub fn ditched(&mut self, physics: &Physics, map: &WorldFile, at: [f32; 2]) -> bool {
        let cell = self.cell_of(at);
        self.ground(physics, map, cell).ditch
    }

    /// How many times as dear as open ground `cell` is to whoever the search under way is for.
    fn dear(&mut self, physics: &Physics, map: &WorldFile, cell: Cell) -> i32 {
        let ground = self.ground(physics, map, cell);
        let (rough, ditch) = (if self.breaks && ground.rough { if self.goer.drives { ROUGH } else { HOPPED } } else { 1 }, if self.sticks && ground.ditch { DITCHED } else { 1 });
        rough.max(ditch)
    }

    /// Whether a standing soldier can be in `cell`.
    pub fn open(&mut self, physics: &Physics, map: &WorldFile, cell: Cell) -> bool {
        self.floor(physics, map, cell).is_some()
    }

    /// Whether whoever goes by this grid gets from cell `a` to cell `b`: both open, and their floors near enough.
    fn joins(&mut self, physics: &Physics, map: &WorldFile, a: Cell, b: Cell) -> bool {
        let (Some(fa), Some(fb)) = (self.floor(physics, map, a), self.floor(physics, map, b)) else { return false };
        let (off, a, b) = ((fa - fb).abs(), self.ground(physics, map, a), self.ground(physics, map, b));
        off <= if a.deck != b.deck { DECK } else if a.ditch || b.ditch { DITCH_RISE } else { self.goer.rise }
    }

    /// Forgets the chunks over `[min x, min z, max x, max z]` (metres), and a cell round it, so they
    /// are built again from the colliders as they are now.
    pub fn forget(&mut self, [x0, z0, x1, z1]: [f32; 4]) {
        // Something as far from a cell's middle as its box reaches counts there too.
        let reach = self.goer.cell.max(self.goer.half);
        let (lo, hi) = (self.cell_of([x0 - reach, z0 - reach]), self.cell_of([x1 + reach, z1 + reach]));
        let (lo, hi) = ((lo.0.div_euclid(CHUNK), lo.1.div_euclid(CHUNK)), (hi.0.div_euclid(CHUNK), hi.1.div_euclid(CHUNK)));
        self.chunks.retain(|&(ci, cj), _| ci < lo.0 || ci > hi.0 || cj < lo.1 || cj > hi.1);
    }

    /// Whether a soldier can walk straight from `from` to `to` (metres): every cell its body
    /// passes over is open, and each joins the one before.
    pub fn clear_line(&mut self, physics: &Physics, map: &WorldFile, from: [f32; 2], to: [f32; 2]) -> bool {
        let d = [to[0] - from[0], to[1] - from[1]];
        let length = d[0].hypot(d[1]);
        let mut last = self.cell_of(from);
        if length < 1e-3 {
            return self.open(physics, map, last);
        }
        // The body's two sides as well as its middle.
        let side = [-d[1] / length * self.goer.side, d[0] / length * self.goer.side];
        let steps = (length / self.goer.line_step).ceil() as usize;
        for n in 0..=steps {
            let t = n as f32 / steps as f32;
            let p = [from[0] + d[0] * t, from[1] + d[1] * t];
            let middle = self.cell_of(p);
            // What would have to be broken or crossed on the way is gone round, or the search decides to go through it.
            if self.dear(physics, map, middle) > 1 || !self.joins(physics, map, last, middle) || self.shut.contains(&middle) {
                return false;
            }
            for s in [1.0, -1.0] {
                let beside = self.cell_of([p[0] + side[0] * s, p[1] + side[1] * s]);
                if self.dear(physics, map, beside) > 1 || !self.joins(physics, map, middle, beside) || self.shut.contains(&beside) {
                    return false;
                }
            }
            last = middle;
        }
        true
    }

    /// The nearest open cell to `cell` with its floor within `NEAR_LEVEL` of `level`, `cell` itself if
    /// it is one, within `NEAR_OPEN`.
    fn near_open(&mut self, physics: &Physics, map: &WorldFile, cell: Cell, level: f32) -> Option<Cell> {
        (0..=NEAR_OPEN).find_map(|ring| {
            let mut around: Vec<Cell> = (-ring..=ring)
                .flat_map(|di| (-ring..=ring).map(move |dj| (di, dj)))
                .filter(|&(di, dj)| di.abs().max(dj.abs()) == ring)
                .map(|(di, dj)| (cell.0 + di, cell.1 + dj))
                .collect();
            around.sort_by_key(|&(i, j)| (i - cell.0).pow(2) + (j - cell.1).pow(2));
            around.into_iter().find(|c| !self.shut.contains(c) && self.floor(physics, map, *c).is_some_and(|floor| (floor - level).abs() <= NEAR_LEVEL))
        })
    }

    /// The cells joined to `cell`, if there are fewer than `ISLAND` of them; `None` if there are more.
    /// It spreads evenly, nearest first, so that it looks at (and builds) only the ground close by.
    fn island(&mut self, physics: &Physics, map: &WorldFile, cell: Cell) -> Option<FxHashSet<Cell>> {
        let mut seen = FxHashSet::from_iter([cell]);
        let mut todo = VecDeque::from([cell]);
        while let Some(at) = todo.pop_front() {
            if self.short {
                break;
            }
            for (di, dj) in SIDES {
                let next = (at.0 + di, at.1 + dj);
                if !seen.contains(&next) && self.joins(physics, map, at, next) {
                    if seen.len() >= ISLAND {
                        return None;
                    }
                    seen.insert(next);
                    todo.push_back(next);
                }
            }
        }
        Some(seen)
    }

    /// A way to walk from feet at `from` to feet at `to` (`[x, y, z]`, metres): the corners `[x, z]`
    /// to head for in turn, ending at `to`, each in a clear straight line from the one before (the
    /// first from `from`). `None` when there is no way, or none found within `MAX_SEARCH` cells or
    /// what is left of `budget`, from which the cells it looks at are taken, and `CHUNK_COST` for
    /// every chunk it has to build: once that runs out it is cut short (`cut_short`), but it builds one
    /// at least, so that asking again gets there.
    pub fn find_path(&mut self, physics: &Physics, map: &WorldFile, from: [f32; 3], to: [f32; 3], budget: &mut usize) -> Option<Vec<[f32; 2]>> {
        // With nothing left, it is not looked for at all yet.
        self.short = *budget == 0;
        if self.short {
            return None;
        }
        let fresh = self.fresh;
        self.most = Some(fresh + (*budget / CHUNK_COST).max(1));
        let found = self.search(physics, map, from, to, budget).filter(|_| !self.short);
        self.most = None;
        *budget = budget.saturating_sub((self.fresh - fresh) * CHUNK_COST);
        found
    }

    /// `find_path` for a soldier who jumps guard rails and low walls where the way round is long.
    pub fn find_path_over(&mut self, physics: &Physics, map: &WorldFile, from: [f32; 3], to: [f32; 3], budget: &mut usize) -> Option<Vec<[f32; 2]>> {
        self.breaks = true;
        let found = self.find_path(physics, map, from, to, budget);
        self.breaks = false;
        found
    }

    /// Shuts the cells vehicle `car` of `kind` stands in to the searches that follow, until `keep_off_nothing`: but not if it is on
    /// the move, or if the way sought ends at it, at `to`.
    pub fn keep_off(&mut self, physics: &Physics, map: &WorldFile, car: u32, kind: u8, to: [f32; 2]) {
        let Some(pose) = physics.car_pose(car).filter(|pose| pose.velocity[0].hypot(pose.velocity[2]) < STANDS) else { return };
        if self.standing.get(&car).is_none_or(|(at, _)| vec3::distance(*at, pose.position) > MOVED) {
            let cells = self.stands_in(physics, map, kind, &pose);
            self.standing.insert(car, (pose.position, cells));
        }
        let ends = self.cell_of(to);
        if let Some((_, cells)) = self.standing.get(&car).filter(|(_, cells)| !cells.contains(&ends)) {
            self.shut.extend(cells);
        }
    }

    /// The cells whoever goes by this grid cannot be in for a vehicle of `kind` that stands there as `pose` says.
    fn stands_in(&self, physics: &Physics, map: &WorldFile, kind: u8, pose: &CarPose) -> Vec<Cell> {
        let spec = &vehicle_def(kind).spec;
        // Its boxes seen from above, in the frame of the car each belongs to: their middle and half extents.
        let solid = spec.solids.iter().filter(|solid| matches!(solid.role, Role::Part | Role::Turret | Role::Wings)).map(|solid| (solid.at, half_extents(&solid.shape)));
        let front = std::iter::once(([0.0; 3], spec.half_extents)).chain(solid).map(|part| (*pose, part));
        let rear = spec.rear.as_ref().zip(pose.rear()).map(|(rear, pose)| (pose, ([0.0; 3], rear.spec.half_extents)));
        let mut cells: Vec<Cell> = Vec::new();
        for (pose, (at, half)) in front.chain(rear) {
            let middle = pose.world_point(at);
            let half = [half[0], half[2]].map(|half| half + if self.goer.drives { self.goer.half } else { CAPSULE_RADIUS });
            let (reach, middle) = (half[0].hypot(half[1]), [middle[0], middle[2]]);
            let (lo, hi) = (self.cell_of(middle.map(|v| v - reach)), self.cell_of(middle.map(|v| v + reach)));
            cells.extend((lo.0..=hi.0).flat_map(|i| (lo.1..=hi.1).map(move |j| (i, j))).filter(|&cell| {
                let [x, z] = self.centre(cell);
                let off = pose.local_dir([x - middle[0], 0.0, z - middle[1]]);
                off[0].abs() < half[0] && off[2].abs() < half[1]
            }));
        }
        cells.sort_unstable();
        cells.dedup();
        if self.goer.drives {
            return cells;
        }
        // Under a wing, or between the legs of one that walks, there may be room for a soldier.
        cells.retain(|&(i, j)| {
            let built = self.chunks.get(&(i.div_euclid(CHUNK), j.div_euclid(CHUNK))).map(|cells| cells[(j.rem_euclid(CHUNK) * CHUNK + i.rem_euclid(CHUNK)) as usize].floor);
            let [x, z] = self.centre((i, j));
            let floor = built.filter(|floor| !floor.is_nan()).unwrap_or_else(|| map.ground.height_at(x, z));
            !physics.character_fits([x, floor + sim::STANDING_Y + STEP, z])
        });
        cells
    }

    /// Shuts the ground within `round` metres of `at` to the searches that follow.
    pub fn keep_off_spot(&mut self, at: [f32; 2], round: f32) {
        let (lo, hi) = (self.cell_of(at.map(|v| v - round)), self.cell_of(at.map(|v| v + round)));
        let near = |&cell: &Cell| {
            let [x, z] = self.centre(cell);
            (x - at[0]).hypot(z - at[1]) <= round
        };
        let cells: Vec<Cell> = (lo.0..=hi.0).flat_map(|i| (lo.1..=hi.1).map(move |j| (i, j))).filter(near).collect();
        self.shut.extend(cells);
    }

    /// Opens again what `keep_off` shut.
    pub fn keep_off_nothing(&mut self) {
        self.shut.clear();
    }

    /// `find_path` for a vehicle of `kind`: a heavy one breaks trees and walls, and others have to go round them.
    pub fn find_way(&mut self, physics: &Physics, map: &WorldFile, from: [f32; 3], to: [f32; 3], kind: u8, budget: &mut usize) -> Option<Vec<[f32; 2]>> {
        let def = vehicle_def(kind);
        (self.breaks, self.sticks) = (def.body.heavy, def.spec.steer_lock > 0.0);
        let found = self.find_path(physics, map, from, to, budget);
        (self.breaks, self.sticks) = (false, false);
        found
    }

    fn search(&mut self, physics: &Physics, map: &WorldFile, from: [f32; 3], to: [f32; 3], budget: &mut usize) -> Option<Vec<[f32; 2]>> {
        let (level_from, level_to) = (from[1], to[1]);
        let (from, to) = ([from[0], from[2]], [to[0], to[2]]);
        if self.clear_line(physics, map, from, to) {
            return Some(vec![to]);
        }
        let start = self.near_open(physics, map, self.cell_of(from), level_from)?;
        let goal = self.near_open(physics, map, self.cell_of(to), level_to)?;
        if self.short {
            return None;
        }
        // Either end on a small island the other is not on: no way, found out cheaply.
        for (end, other) in [(goal, start), (start, goal)] {
            let island = self.island(physics, map, end);
            *budget = budget.saturating_sub(island.as_ref().map_or(ISLAND, FxHashSet::len));
            if island.is_some_and(|cells| !cells.contains(&other)) {
                return None;
            }
        }
        let limit = (*budget).min(MAX_SEARCH);
        // Costs in tenths of a cell: 10 along a side, 14 across a corner.
        let guess = |(i, j): Cell| {
            let (di, dj) = ((i - goal.0).abs(), (j - goal.1).abs());
            10 * di.max(dj) + 4 * di.min(dj)
        };
        let mut open = BinaryHeap::from([Reverse((guess(start), 0, start))]);
        let mut cost: FxHashMap<Cell, i32> = FxHashMap::from_iter([(start, 0)]);
        let mut came: FxHashMap<Cell, Cell> = FxHashMap::default();
        let mut searched = 0;
        let found = loop {
            let Some(Reverse((_, so_far, cell))) = open.pop() else { break false };
            if cell == goal {
                break true;
            }
            if so_far > cost[&cell] {
                continue;
            }
            searched += 1;
            if searched > limit || self.short {
                break false;
            }
            for (di, dj) in AROUND {
                let next = (cell.0 + di, cell.1 + dj);
                // Across a corner only when both cells beside it join too: no cutting a wall's end.
                let diagonal = di != 0 && dj != 0;
                if !self.shut.is_empty() && (self.shut.contains(&next) || diagonal && (self.shut.contains(&(cell.0 + di, cell.1)) || self.shut.contains(&(cell.0, cell.1 + dj)))) {
                    continue;
                }
                if !self.joins(physics, map, cell, next)
                    || diagonal && !(self.joins(physics, map, cell, (cell.0 + di, cell.1)) && self.joins(physics, map, cell, (cell.0, cell.1 + dj)))
                {
                    continue;
                }
                let reached = so_far + if diagonal { 14 } else { 10 } * self.dear(physics, map, next);
                if cost.get(&next).is_none_or(|&known| reached < known) {
                    cost.insert(next, reached);
                    came.insert(next, cell);
                    open.push(Reverse((reached + guess(next), reached, next)));
                }
            }
        };
        *budget = budget.saturating_sub(searched);
        found.then(|| self.smooth(physics, map, from, to, trace(&came, start, goal)))
    }

    /// Builds the grid within `radius` metres of `at` now, where many are about to walk, so that no
    /// search has to: a chunk takes about half a millisecond.
    pub fn prepare(&mut self, physics: &Physics, map: &WorldFile, at: [f32; 2], radius: f32) {
        for (ci, cj) in self.chunks_round(at, radius) {
            self.floor(physics, map, (ci * CHUNK, cj * CHUNK));
        }
    }

    /// The chunks within `radius` metres of `at`, a square of them.
    fn chunks_round(&self, at: [f32; 2], radius: f32) -> Vec<Cell> {
        let (from, to) = (self.cell_of(at.map(|v| v - radius)), self.cell_of(at.map(|v| v + radius)));
        (from.0.div_euclid(CHUNK)..=to.0.div_euclid(CHUNK)).flat_map(|ci| (from.1.div_euclid(CHUNK)..=to.1.div_euclid(CHUNK)).map(move |cj| (ci, cj))).collect()
    }

    /// Has the grid within `radius` metres of `at` built a little at a time (`build_planned`), those planned first first.
    pub fn plan(&mut self, at: [f32; 2], radius: f32) {
        let more = self.chunks_round(at, radius);
        self.planned.extend(more);
    }

    /// Builds the next chunk that is planned and nobody has asked for yet, if there is one.
    pub fn build_planned(&mut self, physics: &Physics, map: &WorldFile) {
        while let Some((ci, cj)) = self.planned.pop_front() {
            if !self.chunks.contains_key(&(ci, cj)) {
                self.floor(physics, map, (ci * CHUNK, cj * CHUNK));
                break;
            }
        }
    }

    /// The cells of a found way cut down to its corners: from each corner, on to the furthest
    /// cell of the way still in a clear straight line.
    fn smooth(&mut self, physics: &Physics, map: &WorldFile, from: [f32; 2], to: [f32; 2], cells: Vec<Cell>) -> Vec<[f32; 2]> {
        let mut points: Vec<[f32; 2]> = cells.into_iter().skip(1).map(|cell| self.centre(cell)).collect();
        // Finish where it was asked to, if that can be walked to from the last cell, or is just past
        // it: a cell is blocked when anything is in it, and against a wall there is still room to stand.
        let reach = (NEAR_OPEN as f32 + 0.5) * self.goer.cell;
        match points.last().copied() {
            Some(last) if (to[0] - last[0]).hypot(to[1] - last[1]) < reach || self.clear_line(physics, map, last, to) => points.push(to),
            None => points.push(to),
            _ => {}
        }
        let mut corners = Vec::new();
        let mut anchor = from;
        let mut i = 0;
        while i < points.len() {
            let mut j = i;
            while j + 1 < points.len() && self.clear_line(physics, map, anchor, points[j + 1]) {
                j += 1;
            }
            corners.push(points[j]);
            anchor = points[j];
            i = j + 1;
        }
        corners
    }
}

/// Half the box round `shape`, metres.
fn half_extents(shape: &Shape) -> [f32; 3] {
    match *shape {
        Shape::Cylinder { half_height, radius } => [radius, half_height, radius],
        Shape::Cuboid(half) => half,
        Shape::Capsule { half_height, radius } => [radius, half_height + radius, radius],
        Shape::Frustum { top, bottom, half_height } => [top[0].max(bottom[0]), half_height, top[1].max(bottom[1])],
        Shape::Glasshouse { foot, top, width, half_height } => [width[0].max(width[1]), half_height, foot.into_iter().chain(top).fold(0.0, |most, z| z.abs().max(most))],
    }
}

/// The cells from `start` to `goal`, both included, from what each was reached from.
fn trace(came: &FxHashMap<Cell, Cell>, start: Cell, goal: Cell) -> Vec<Cell> {
    let mut cells = vec![goal];
    while let Some(&before) = came.get(cells.last().expect("never empty")) {
        cells.push(before);
        if before == start {
            break;
        }
    }
    cells.reverse();
    cells
}

/// Whether there is a ditch or a hole at `[x, z]` for a vehicle that comes over it along `dir`, one metre long.
pub fn ditch(ground: &terrain::Ground, [x, z]: [f32; 2], [dx, dz]: [f32; 2]) -> bool {
    let side = DITCH_SIDES[0][0] as f32;
    let high = |along: f32| ground.height_at(x + dx * along, z + dz * along);
    high(-side).min(high(side)) - high(0.0) > DITCH_DEEP
}

/// Whether a ditch or a hole runs through the ground round a point of the square of `size` metres that starts at `corner`, whole metres.
fn ditches(ground: &terrain::Ground, corner: [i32; 2], size: i32) -> impl Fn([f32; 2]) -> bool {
    let margin = DITCH_BY + DITCH_SIDES[0][0];
    let (side, start) = (if ground.is_flat() { 0 } else { size + 2 * margin + 1 }, corner.map(|v| v - margin));
    let heights: Vec<f32> = (0..side * side).map(|at| ground.height_at((start[0] + at % side) as f32, (start[1] + at / side) as f32)).collect();
    let high = move |i: i32, j: i32| heights[(j * side + i) as usize];
    let deep = move |i: i32, j: i32| DITCH_SIDES.iter().any(|&[di, dj]| high(i - di, j - dj).min(high(i + di, j + dj)) - high(i, j) > DITCH_DEEP);
    move |[x, z]| {
        let [i, j] = [x as i32 - start[0], z as i32 - start[1]];
        side > 0 && (-DITCH_BY..=DITCH_BY).any(|di| (-DITCH_BY..=DITCH_BY).any(|dj| deep(i + di, j + dj)))
    }
}

/// The ground floor at `[x, z]` under a roof at `roof`, if that is a house's and somebody can stand there.
fn ground_floor(goer: &Goer, physics: &Physics, map: &WorldFile, bridges: &FxHashSet<ObjId>, [x, z]: [f32; 2], roof: f32) -> Option<f32> {
    let ground = map.ground.height_at(x, z);
    if roof - ground < ROOF || physics.objects_like(&[[x, roof, z]], 0.05, |object| matches!(object, Obj::Building(house) if !bridges.contains(house))).is_empty() {
        return None;
    }
    let from = (ground + STOREY).min(roof - 0.1);
    let floor = from - physics.cast_ray_static([x, from, z], [0.0, -1.0, 0.0], STOREY + goer.rise)?;
    let (half, middle) = ([goer.half, (goer.top - goer.from) / 2.0, goer.half], [x, floor + (goer.top + goer.from) / 2.0, z]);
    (!physics.box_touches_static(middle, half)).then_some(floor)
}

/// The ground of every cell of chunk `key` for `goer`.
fn build_chunk(goer: &Goer, physics: &Physics, map: &WorldFile, bridges: &FxHashSet<ObjId>, (ci, cj): Cell) -> Box<[Ground]> {
    let mut cells = vec![SHUT; (CHUNK * CHUNK) as usize].into_boxed_slice();
    let across = CHUNK * goer.cell as i32;
    let ditched = goer.drives.then(|| ditches(&map.ground, [ci * across, cj * across], across));
    for row in 0..CHUNK {
        for column in 0..CHUNK {
            let [x, z] = [(ci * CHUNK + column) as f32 + 0.5, (cj * CHUNK + row) as f32 + 0.5].map(|v| v * goer.cell);
            if !map.is_inside((x * 100.0) as i32, (z * 100.0) as i32) {
                continue;
            }
            let (top, reach) = (map.ground.height_at(x, z) + FLOOR_FROM, FLOOR_FROM + FLOOR_BELOW);
            // A vehicle that breaks what stands there does not climb it.
            let down = if goer.drives { physics.cast_ray_unbroken([x, top, z], [0.0, -1.0, 0.0], reach) } else { physics.cast_ray_static([x, top, z], [0.0, -1.0, 0.0], reach) };
            let Some(down) = down else { continue };
            let (mut floor, mut indoors) = (top - down, false);
            if !goer.drives && let Some(inside) = ground_floor(goer, physics, map, bridges, [x, z], floor) {
                (floor, indoors) = (inside, true);
            }
            let half = [goer.half, (goer.top - goer.from) / 2.0, goer.half];
            let middle = [x, floor + (goer.top + goer.from) / 2.0, z];
            let ground = &mut cells[(row * CHUNK + column) as usize];
            if goer.drives {
                let deep = physics.water_level(x, z).is_some_and(|level| level - floor > WADE);
                let drops = |(di, dj): Cell| {
                    let [x, z] = [x + di as f32 * goer.cell, z + dj as f32 * goer.cell];
                    map.ground.height_at(x, z) < floor - LEDGE && physics.cast_ray_static([x, floor + goer.from, z], [0.0, -1.0, 0.0], goer.from + LEDGE).is_none()
                };
                let stops = if deep || SIDES.into_iter().any(drops) { Stops::Every } else { physics.box_stops_vehicles(middle, half) };
                if stops != Stops::Every {
                    let deck = floor - map.ground.height_at(x, z) > DECK;
                    // A bridge goes over it.
                    let ditch = !deck && ditched.as_ref().is_some_and(|ditched| ditched([x, z]));
                    *ground = Ground { floor, rough: stops == Stops::Light, ditch, deck, ..SHUT };
                }
                continue;
            }
            // A fence or wall is thin enough to pass between two cells' boxes, corner to corner: a cell it
            // runs near is shut. (The floor's ray goes through a fence, and a wall's top is no floor
            // since the box below it meets the wall.)
            let fenced = !physics.objects_like(&[[x, floor + FENCE_REACH, z]], FENCE_REACH, |object| matches!(object, Obj::Line(_))).is_empty();
            // Nothing in it stands higher than somebody jumps, and there is room for them over that.
            let low = || !physics.box_touches_static([x, floor + (HOP_OVER + HOP_ROOM) / 2.0, z], [FENCE_REACH, (HOP_ROOM - HOP_OVER) / 2.0, FENCE_REACH]);
            if fenced && low() || !fenced && !physics.box_touches_static(middle, half) {
                *ground = Ground { floor, rough: fenced, indoors, ..SHUT };
            }
        }
    }
    cells
}

#[cfg(test)]
mod tests;
