//! A hurt building drawn from its own walls and roof, not from its cubes. The cells are still what is
//! blasted and collided with; here they only say where the holes are. Each face near a hole is sliced
//! along the cell grid, the pieces in a cell that is gone left out, the hole's edge given a depth, and
//! the corners round it pushed about in the wall's plane so it is ragged, not square; corners near a
//! hole are darkened by soot. Ported from `client/src/render/lookfracture.ts`, which it replaced, to the bit.

use super::corners::{Run, WallRuns, ends_at};
use super::details::{DetailQuad, details_of};
use super::eaves::{EavePart, EaveStrip, Outline, Over};
use super::facade::{Cut, FLOOR_RGB, Facade, INSIDE_RGB, INTERIOR_SHADE, InsidePiece, facade_of, inner_of, inner_placed};
use super::geom::{FastMap, FastSet, Key, P, Poly, Rgb, add, centre_of, cross, dot, edge_key, hash, key_of, normal_of, or_one, split, sub, unit};
use super::fittings::glazing_of;
use super::openings::{Glazing, Opening, Paint, drawn, facing, opening_quads};
use super::surface::{PLAIN, PLANKS};
use super::{BUILDING_BRIDGE, Finish, LookRange, Mesh, Style, patterned};
use crate::packed::{Packed, Packer, Vertex};
use crate::{js_hypot3, js_max, js_min};

/// Side of a cell, centimetres (`CELL` in `shared::carve`), and its health against bullets (`CELL_HP`).
const CELL: i32 = 72;
const CELL_HP: f64 = 40.0;
/// Broken rafters in a roof's hole: the share of its edges with one, their size and reach, metres, and their colour.
const RAFTER_CHANCE: f64 = 0.7;
const RAFTER: [f64; 2] = [0.07, 0.11];
const RAFTER_REACH: [f64; 2] = [0.25, 0.75];
const RAFTER_RGB: Rgb = [0.13, 0.075, 0.04];
/// Splinters at a wooden wall's hole: a few to an edge, thin, short, raw wood.
const SPLINTERS: usize = 2;
const SPLINTER: [f64; 2] = [0.035, 0.02];
const SPLINTER_REACH: [f64; 2] = [0.08, 0.32];
const SPLINTER_RGB: Rgb = [0.5, 0.36, 0.2];
/// Cracks out from a brick or rendered wall's hole: the share of its corners with one, segments, their
/// length and the crack's width, metres, and how dark.
const CRACK_CHANCE: f64 = 0.55;
const CRACK_SEGMENTS: usize = 6;
const CRACK_STEP: [f64; 2] = [0.16, 0.38];
const CRACK_WIDTH: f64 = 0.028;
const CRACK_SHADE: f64 = 0.22;
/// Loose shingles at a roof's hole: the share of its edges with one slid out of place, and with one
/// missing; a shingle's size, metres.
const SLID_CHANCE: f64 = 0.5;
const MISSING_CHANCE: f64 = 0.4;
const SHINGLE: [f64; 2] = [0.22, 0.33];
const SLID_SHADE: f64 = 0.85;
const MISSING_SHADE: f64 = 0.4;
/// How deep the edge of a hole is drawn, metres: a wall, and a roof.
const WALL_DEPTH: f64 = 0.3;
const ROOF_DEPTH: f64 = 0.16;
/// Most a corner round a hole is pushed in the plane of its wall, metres.
const JITTER: f64 = 0.22;
/// Soot: fully black within this of a hole's cell middle, gone past this, metres; and the share of its
/// colour a fully burnt wall keeps.
const BURN_NEAR: f64 = 0.45;
const BURN_FAR: f64 = 1.7;
const SOOT: f64 = 0.12;
/// A bridge's face with its opposite face less than this far behind it is thin, metres: drawn plain.
const THIN: f64 = 0.35;
/// Most chips drawn in a cell that has taken all but its last hit, and how dark they are.
const CHIPS: f64 = 6.0;
const CHIP_SHADE: f64 = 0.38;
/// The cross-section of a wall: its colour pulled towards this grey, and darkened.
const SECTION: Rgb = [0.55, 0.5, 0.44];
const SECTION_MIX: f64 = 0.55;
const SECTION_SHADE: f64 = 0.72;
/// Cells round a face's box within which a hole slices it.
const SLICE_REACH: i64 = 2;
/// A hair, metres: a face on a grid plane is taken to lie in the cell on one side of it.
const ON_PLANE: f64 = 1e-4;

/// Time spent in each stage of `Hurt::fracture`, for its bench (`fracture_bench.rs`); outside the tests
/// a stage is only run.
pub(crate) mod stages {
    #[cfg(test)]
    use std::{cell::RefCell, time::Duration, time::Instant};

    #[cfg(test)]
    thread_local! {
        static SPENT: RefCell<Vec<(&'static str, Duration)>> = const { RefCell::new(Vec::new()) };
    }

    /// Runs `f`, adding its time to stage `name` in the tests.
    #[inline(always)]
    pub fn time<T>(#[allow(unused_variables)] name: &'static str, f: impl FnOnce() -> T) -> T {
        #[cfg(test)]
        {
            let started = Instant::now();
            let out = f();
            let spent = started.elapsed();
            SPENT.with(|s| {
                let mut s = s.borrow_mut();
                match s.iter_mut().find(|(n, _)| *n == name) {
                    Some((_, total)) => *total += spent,
                    None => s.push((name, spent)),
                }
            });
            out
        }
        #[cfg(not(test))]
        f()
    }

    #[cfg(test)]
    pub fn reset() {
        SPENT.with(|s| s.borrow_mut().clear());
    }

    #[cfg(test)]
    pub fn take() -> Vec<(&'static str, Duration)> {
        SPENT.with(|s| std::mem::take(&mut *s.borrow_mut()))
    }
}

/// The patterns that are wood, that crack, and roofs laid in loose pieces.
fn wooden(surface: u8) -> bool {
    matches!(surface, 1 | 2)
}
fn cracking(surface: u8) -> bool {
    matches!(surface, 3 | 4 | 8)
}
fn shingled(surface: u8) -> bool {
    matches!(surface, 5 | 9)
}

/// A building's grid of cells: its corner (centimetres), its size in cells, and a flag a cell for solid and for roof.
#[derive(Clone, Debug)]
pub struct Cells {
    pub origin: [i32; 3],
    pub dims: [usize; 3],
    pub solid: Vec<u8>,
    pub roof: Vec<u8>,
}

impl Cells {
    pub fn index(&self, x: i64, y: i64, z: i64) -> usize {
        ((y as usize * self.dims[2] + z as usize) * self.dims[0]) + x as usize
    }

    pub fn coords(&self, id: usize) -> [i64; 3] {
        let x = id % self.dims[0];
        let z = (id / self.dims[0]) % self.dims[2];
        [x as i64, (id / (self.dims[0] * self.dims[2])) as i64, z as i64]
    }

    fn is_solid(&self, id: usize) -> bool {
        self.solid.get(id) == Some(&1)
    }
}

/// A building's grid, in metres.
struct Grid<'a> {
    cell: f64,
    origin: P,
    shell: &'a Cells,
}

impl<'a> Grid<'a> {
    fn new(shell: &'a Cells) -> Self {
        Self { cell: f64::from(CELL) / 100.0, origin: shell.origin.map(|v| f64::from(v) / 100.0), shell }
    }

    fn of(&self, v: f64, axis: usize) -> i64 {
        ((v - self.origin[axis]) / self.cell).floor() as i64
    }

    fn cell_of(&self, p: P) -> [i64; 3] {
        [self.of(p[0], 0), self.of(p[1], 1), self.of(p[2], 2)]
    }

    fn has(&self, [x, y, z]: [i64; 3]) -> bool {
        let d = self.shell.dims;
        x >= 0 && y >= 0 && z >= 0 && (x as usize) < d[0] && (y as usize) < d[1] && (z as usize) < d[2]
    }

    fn id(&self, [x, y, z]: [i64; 3]) -> usize {
        self.shell.index(x, y, z)
    }
}

/// Things with a size, by the cells of a building's grid their boxes reach into (`Buckets`): filed with
/// `add`, then looked up with `at` once `finished`. The grid and a few cells round it are laid out flat,
/// each cell's things in one run of a list; a thing reaching further out is kept in a map.
struct Buckets {
    /// The first cell laid out flat, and how many along each axis.
    lo: [i64; 3],
    size: [i64; 3],
    /// Each laid-out cell and a thing in it, as filed.
    filed: Vec<(u32, usize)>,
    /// Where each laid-out cell's run starts in `items`, and one past the last cell's.
    starts: Vec<u32>,
    items: Vec<usize>,
    beyond: FastMap<[i64; 3], Vec<usize>>,
}

/// Cells round a building's grid laid out flat with it, for things that hang over it.
const BUCKET_PAD: i64 = 3;

impl Buckets {
    fn new(grid: &Grid) -> Self {
        let d = grid.shell.dims;
        Self { lo: [-BUCKET_PAD; 3], size: [0, 1, 2].map(|a| d[a] as i64 + 2 * BUCKET_PAD), filed: Vec::new(), starts: Vec::new(), items: Vec::new(), beyond: FastMap::default() }
    }

    /// Where cell `c` is laid out, if it is.
    fn flat(&self, c: [i64; 3]) -> Option<usize> {
        let [x, y, z] = [0, 1, 2].map(|a| c[a] - self.lo[a]);
        if x < 0 || y < 0 || z < 0 || x >= self.size[0] || y >= self.size[1] || z >= self.size[2] {
            return None;
        }
        Some(((y * self.size[2] + z) * self.size[0] + x) as usize)
    }

    /// Files `item` under every cell the box round `points`, grown by `margin` metres, reaches into.
    fn add(&mut self, grid: &Grid, item: usize, points: &[P], margin: f64) {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for p in points {
            for a in 0..3 {
                lo[a] = js_min(lo[a], p[a]);
                hi[a] = js_max(hi[a], p[a]);
            }
        }
        let [x0, y0, z0] = [0, 1, 2].map(|a| grid.of(lo[a] - margin, a));
        let [x1, y1, z1] = [0, 1, 2].map(|a| grid.of(hi[a] + margin, a));
        for y in y0..=y1 {
            for z in z0..=z1 {
                for x in x0..=x1 {
                    match self.flat([x, y, z]) {
                        Some(at) => self.filed.push((at as u32, item)),
                        None => self.beyond.entry([x, y, z]).or_default().push(item),
                    }
                }
            }
        }
    }

    /// The buckets with everything filed, ready to be looked in: each cell's things gathered into one run.
    fn finished(mut self) -> Self {
        if self.filed.is_empty() {
            return self;
        }
        let cells = (self.size[0] * self.size[1] * self.size[2]) as usize;
        let mut starts = vec![0u32; cells + 1];
        for &(at, _) in &self.filed {
            starts[at as usize + 1] += 1;
        }
        for k in 1..starts.len() {
            starts[k] += starts[k - 1];
        }
        let mut next = starts.clone();
        let mut items = vec![0; self.filed.len()];
        for &(at, item) in &self.filed {
            items[next[at as usize] as usize] = item;
            next[at as usize] += 1;
        }
        self.filed = Vec::new();
        self.starts = starts;
        self.items = items;
        self
    }

    /// What was filed under the cell holding `p`.
    fn at(&self, grid: &Grid, p: P) -> &[usize] {
        let c = grid.cell_of(p);
        match self.flat(c) {
            Some(at) if !self.starts.is_empty() => &self.items[self.starts[at] as usize..self.starts[at + 1] as usize],
            Some(_) => &[],
            None => self.beyond.get(&c).map_or(&[], |v| v.as_slice()),
        }
    }
}

/// Cells of a building's grid summed over boxes (`Near`): whether any lies in a box of cells is a handful of lookups.
struct Near {
    lo: [i64; 3],
    size: [i64; 3],
    sums: Vec<u32>,
}

impl Near {
    fn new(cells: &[[i64; 3]], margin: i64) -> Self {
        if cells.is_empty() {
            return Self { lo: [0; 3], size: [0; 3], sums: Vec::new() };
        }
        let mut lo = [i64::MAX; 3];
        let mut hi = [i64::MIN; 3];
        for c in cells {
            for a in 0..3 {
                lo[a] = lo[a].min(c[a]);
                hi[a] = hi[a].max(c[a]);
            }
        }
        let mut size = [0; 3];
        for a in 0..3 {
            lo[a] -= margin;
            size[a] = hi[a] + margin - lo[a] + 1;
        }
        let (sx, sy, sz) = ((size[0] + 1) as usize, (size[1] + 1) as usize, (size[2] + 1) as usize);
        let mut sums = vec![0u32; sx * sy * sz];
        for c in cells {
            sums[(((c[1] - lo[1] + 1) as usize) * sz + (c[2] - lo[2] + 1) as usize) * sx + (c[0] - lo[0] + 1) as usize] = 1;
        }
        let at = |x: usize, y: usize, z: usize| (y * sz + z) * sx + x;
        for y in 1..sy {
            for z in 1..sz {
                for x in 2..sx {
                    sums[at(x, y, z)] += sums[at(x - 1, y, z)];
                }
            }
        }
        for y in 1..sy {
            for z in 2..sz {
                for x in 1..sx {
                    sums[at(x, y, z)] += sums[at(x, y, z - 1)];
                }
            }
        }
        for y in 2..sy {
            for z in 1..sz {
                for x in 1..sx {
                    sums[at(x, y, z)] += sums[at(x, y - 1, z)];
                }
            }
        }
        Self { lo, size, sums }
    }

    /// Whether any of the cells lies in the box of cells `lo..=hi`.
    fn any(&self, lo: [i64; 3], hi: [i64; 3]) -> bool {
        if self.sums.is_empty() {
            return false;
        }
        let (mut a, mut b) = ([0usize; 3], [0usize; 3]);
        for k in 0..3 {
            let l = (lo[k] - self.lo[k]).max(0);
            let h = (hi[k] - self.lo[k]).min(self.size[k] - 1);
            if l > h {
                return false;
            }
            a[k] = l as usize;
            b[k] = (h + 1) as usize;
        }
        let (sx, sz) = ((self.size[0] + 1) as usize, (self.size[2] + 1) as usize);
        let s = |x: usize, y: usize, z: usize| i64::from(self.sums[(y * sz + z) * sx + x]);
        let total = s(b[0], b[1], b[2]) - s(a[0], b[1], b[2]) - s(b[0], a[1], b[2]) - s(b[0], b[1], a[2]) + s(a[0], a[1], b[2]) + s(a[0], b[1], a[2]) + s(b[0], a[1], a[2]) - s(a[0], a[1], a[2]);
        total > 0
    }
}

#[derive(Clone, Debug)]
struct Piece {
    poly: Poly,
    /// Outward unit normal.
    normal: P,
    roof: bool,
    /// For a piece of what stands in the house's rooms, what it is (`PART_*`).
    inside: Option<u8>,
}

impl Piece {
    /// A piece of this one's face: `poly`, facing as it does.
    fn with(&self, poly: Poly) -> Piece {
        Piece { poly, normal: self.normal, roof: self.roof, inside: self.inside }
    }
}

/// A face of a facade as `slice` starts from it, and the cells its box reaches into grown by `SLICE_REACH`.
struct Face {
    piece: Piece,
    lo: [i64; 3],
    hi: [i64; 3],
}

fn faces_of(facade: &Facade, grid: &Grid) -> Vec<Face> {
    let walls = facade.walls.iter().map(|p| (p.clone(), false, None));
    let roof = facade.roof.iter().map(|p| (p.clone(), true, None));
    let inside = facade.inside.iter().map(|InsidePiece { poly, kind }| (poly.to_vec(), false, Some(*kind)));
    walls
        .chain(roof)
        .chain(inside)
        .map(|(poly, roof, inside)| {
            let (mut lo, mut hi) = ([0; 3], [0; 3]);
            for a in 0..3 {
                let (min, max) = poly.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(min, max), p| (js_min(min, p[a]), js_max(max, p[a])));
                lo[a] = grid.of(min + ON_PLANE, a) - SLICE_REACH;
                hi[a] = grid.of(min + ON_PLANE, a).max(grid.of(max - ON_PLANE, a)) + SLICE_REACH;
            }
            Face { piece: Piece { normal: normal_of(&poly), poly, roof, inside }, lo, hi }
        })
        .collect()
}

/// Whether the wall in cell `c` is left with nothing to hang from (`orphan`).
fn orphan(grid: &Grid, c: [i64; 3], cut: &dyn Fn(usize) -> bool) -> bool {
    let shell = grid.shell;
    if grid.has(c) && shell.is_solid(grid.id(c)) {
        return false;
    }
    let mut lost = false;
    for dy in -1..=1 {
        for dz in -1..=1 {
            for dx in -1..=1 {
                let at = [c[0] + dx, c[1] + dy, c[2] + dz];
                if !grid.has(at) {
                    continue;
                }
                let id = grid.id(at);
                if !shell.is_solid(id) {
                    continue;
                }
                if !cut(id) {
                    return false;
                }
                lost = true;
            }
        }
    }
    lost
}

struct Sliced {
    whole: Vec<Piece>,
    kept: Vec<Piece>,
    taken: Vec<Piece>,
}

/// The building's faces, those near `near` sliced along the grid so each piece lies in one cell, split by whether `cut` holds there (`slice`).
fn slice(faces: &[Face], grid: &Grid, near: &[[i64; 3]], cut: &dyn Fn(usize) -> bool) -> Sliced {
    let mut out = Sliced { whole: Vec::new(), kept: Vec::new(), taken: Vec::new() };
    let close = Near::new(near, SLICE_REACH);
    fn visit(out: &mut Sliced, grid: &Grid, close: &Near, cut: &dyn Fn(usize) -> bool, piece: &Piece, poly: Poly, first: bool) {
        let (mut lo, mut hi) = ([0i64; 3], [0i64; 3]);
        for a in 0..3 {
            let (min, max) = poly.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(min, max), p| (js_min(min, p[a]), js_max(max, p[a])));
            lo[a] = grid.of(min + ON_PLANE, a);
            hi[a] = lo[a].max(grid.of(max - ON_PLANE, a));
        }
        if !close.any(lo.map(|v| v - SLICE_REACH), hi.map(|v| v + SLICE_REACH)) {
            out.whole.push(if first { piece.clone() } else { piece.with(poly) });
            return;
        }
        let mut axis = 0;
        for a in 1..3 {
            if hi[a] - lo[a] > hi[axis] - lo[axis] {
                axis = a;
            }
        }
        if hi[axis] == lo[axis] {
            let mut c = [0.0; 3];
            let n = poly.len() as f64;
            for p in &poly {
                for a in 0..3 {
                    c[a] += p[a] / n;
                }
            }
            // A hair inside the wall, so a wall on a cell boundary is judged by the cell it is cut into.
            let at = [0, 1, 2].map(|a| grid.of(c[a] - piece.normal[a] * 0.01, a));
            let in_cut = grid.has(at) && cut(grid.id(at));
            let target = if in_cut || orphan(grid, at, cut) { &mut out.taken } else { &mut out.kept };
            target.push(piece.with(poly));
            return;
        }
        let k = ((lo[axis] + hi[axis] + 1) as f64 / 2.0).floor();
        let (below, above) = split(&poly, axis, grid.origin[axis] + k * grid.cell);
        for part in [below, above] {
            if part.len() >= 3 {
                visit(out, grid, close, cut, piece, part, false);
            }
        }
    }
    for face in faces {
        if !close.any(face.lo, face.hi) {
            out.whole.push(face.piece.clone());
        } else {
            visit(&mut out, grid, &close, cut, &face.piece, face.piece.poly.clone(), true);
        }
    }
    out
}

/// Whether an edge runs along the side of one of `openings` (`windowEdge`).
fn window_edge(openings: &[Opening]) -> impl Fn(P, P) -> bool + '_ {
    struct Side {
        n: P,
        d: f64,
        along: P,
        u: [f64; 2],
        v: [f64; 2],
    }
    let sides: Vec<Side> = openings
        .iter()
        .filter(|o| !o.door)
        .map(|o| {
            let [a, b, _, d] = o.corners;
            let along = unit([b[0] - a[0], 0.0, b[2] - a[2]]);
            Side { n: o.normal, d: dot(a, o.normal), along, u: [dot(a, along), dot(b, along)], v: [a[1], d[1]] }
        })
        .collect();
    const TOL: f64 = 0.015;
    let on_side = |p: P, w: &Side| {
        if (dot(p, w.n) - w.d).abs() > TOL {
            return false;
        }
        let (u, v) = (dot(p, w.along), p[1]);
        let in_u = u > w.u[0] - TOL && u < w.u[1] + TOL;
        let in_v = v > w.v[0] - TOL && v < w.v[1] + TOL;
        (in_u && ((v - w.v[0]).abs() < TOL || (v - w.v[1]).abs() < TOL)) || (in_v && ((u - w.u[0]).abs() < TOL || (u - w.u[1]).abs() < TOL))
    };
    move |a: P, b: P| {
        let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0];
        sides.iter().any(|w| on_side(a, w) && on_side(b, w) && on_side(m, w))
    }
}

/// The floor left to draw with the cells `removed` gone (`floorStanding`).
fn floor_standing(floor: &[Poly], grid: &Grid, removed: &[usize], gone: &[bool]) -> Vec<Poly> {
    if removed.is_empty() {
        return floor.to_vec();
    }
    let shell = grid.shell;
    let gone_at: Vec<[i64; 3]> = removed.iter().map(|&id| shell.coords(id)).collect();
    // Any height: a floor goes with the columns of cells round it.
    let near = Near::new(&gone_at, 0);
    let (low, high) = (-(1i64 << 40), 1i64 << 40);
    let mut columns: FastMap<(i64, i64), bool> = FastMap::default();
    let mut column_stands = |x: i64, z: i64| -> bool {
        if let Some(&stands) = columns.get(&(x, z)) {
            return stands;
        }
        let mut stands = false;
        'search: for dx in -1..=1 {
            for dz in -1..=1 {
                for y in 0..shell.dims[1] as i64 {
                    let at = [x + dx, y, z + dz];
                    if !grid.has(at) {
                        continue;
                    }
                    let id = grid.id(at);
                    if shell.is_solid(id) && !gone[id] {
                        stands = true;
                        break 'search;
                    }
                }
            }
        }
        columns.insert((x, z), stands);
        stands
    };
    let mut out = Vec::new();
    for poly in floor {
        let min = |a: usize| poly.iter().fold(f64::INFINITY, |m, p| js_min(m, p[a]));
        let max = |a: usize| poly.iter().fold(f64::NEG_INFINITY, |m, p| js_max(m, p[a]));
        let lo = [grid.of(min(0), 0) - SLICE_REACH, grid.of(min(2), 2) - SLICE_REACH];
        let hi = [grid.of(max(0), 0) + SLICE_REACH, grid.of(max(2), 2) + SLICE_REACH];
        if !near.any([lo[0], low, lo[1]], [hi[0], high, hi[1]]) {
            out.push(poly.clone());
            continue;
        }
        let mut polys = vec![poly.clone()];
        for axis in [0, 2] {
            let (a, b) = (min(axis), max(axis));
            let mut k = ((a - grid.origin[axis]) / grid.cell).floor() + 1.0;
            while grid.origin[axis] + k * grid.cell < b {
                let at = grid.origin[axis] + k * grid.cell;
                let mut next = Vec::new();
                for q in &polys {
                    let (below, above) = split(q, axis, at);
                    for part in [below, above] {
                        if part.len() >= 3 {
                            next.push(part);
                        }
                    }
                }
                polys = next;
                k += 1.0;
            }
        }
        for piece in polys {
            let c = centre_of(&piece);
            if column_stands(grid.of(c[0], 0), grid.of(c[2], 2)) {
                out.push(piece);
            }
        }
    }
    out
}

#[derive(Clone, Copy, Debug)]
struct Rim {
    a: P,
    b: P,
    normal: P,
    roof: bool,
    /// In the plane of its wall, across the edge into the hole.
    inward: P,
}

/// The rims that border what stands (`bordering`): for a bridge, whose walls stand on no ground.
fn bordering(grid: &Grid, rims: Vec<Rim>, standing: &[Piece]) -> Vec<Rim> {
    if rims.is_empty() {
        return rims;
    }
    let mut near = Buckets::new(grid);
    for (k, piece) in standing.iter().enumerate() {
        near.add(grid, k, &piece.poly, 0.02);
    }
    let near = near.finished();
    rims.into_iter()
        .filter(|Rim { a, b, .. }| {
            let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0];
            near.at(grid, m).iter().any(|&k| {
                let poly = &standing[k].poly;
                for i in 0..poly.len() {
                    let (u, v) = (poly[i], poly[(i + 1) % poly.len()]);
                    let uv = sub(v, u);
                    let len = js_hypot3(uv[0], uv[1], uv[2]);
                    if len < 1e-6 {
                        continue;
                    }
                    let t = dot(sub(m, u), uv) / len;
                    if t < -0.01 || t > len + 0.01 {
                        continue;
                    }
                    let um = sub(m, u);
                    let along = t / len;
                    if js_hypot3(um[0] - uv[0] * along, um[1] - uv[1] * along, um[2] - uv[2] * along) < 0.01 {
                        return true;
                    }
                }
                false
            })
        })
        .collect()
}

/// Where each corner round a hole is drawn, pushed about in its wall's plane.
struct Place<'a> {
    grid: &'a Grid<'a>,
    moved: FastMap<Key, P>,
    corner_cells: Buckets,
}

impl Place<'_> {
    fn at(&self, p: P) -> P {
        if !self.moved.is_empty() && !self.corner_cells.at(self.grid, p).is_empty() {
            return self.moved.get(&key_of(p)).copied().unwrap_or(p);
        }
        p
    }
}

/// The outline of `taken`, each side to be drawn with a wall's depth, and where each of its corners goes (`outline`).
fn outline<'a>(grid: &'a Grid<'a>, taken: &[&Piece], all: &[&Piece], skip: &dyn Fn(P, P) -> bool) -> (Vec<Rim>, Place<'a>) {
    let mut edges: FastMap<[Key; 2], u32> = FastMap::default();
    for piece in taken {
        let poly = &piece.poly;
        for i in 0..poly.len() {
            *edges.entry(edge_key(poly[i], poly[(i + 1) % poly.len()])).or_default() += 1;
        }
    }
    // The edges no other gone piece has as its own, nor runs along over its middle.
    let mut loose: Vec<(P, P, usize)> = Vec::new();
    for (k, piece) in taken.iter().enumerate() {
        let poly = &piece.poly;
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            if edges[&edge_key(a, b)] == 1 && !skip(a, b) {
                loose.push((a, b, k));
            }
        }
    }
    let mut nearby = Buckets::new(grid);
    for (k, &(a, b, _)) in loose.iter().enumerate() {
        nearby.add(grid, k, &[a, b], 0.02);
    }
    let nearby = nearby.finished();
    let covered = |a: P, b: P, own: usize| {
        let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0];
        let d = unit(sub(b, a));
        for &k in nearby.at(grid, m) {
            let (ea, eb, piece) = loose[k];
            if piece == own {
                continue;
            }
            let ed = sub(eb, ea);
            let len = js_hypot3(ed[0], ed[1], ed[2]);
            if len < 1e-6 || dot(ed, d).abs() < len * 0.9999 {
                continue;
            }
            let u = ed.map(|v| v / len);
            let am = sub(m, ea);
            let t = dot(am, u);
            if t < -0.01 || t > len + 0.01 {
                continue;
            }
            if js_hypot3(am[0] - u[0] * t, am[1] - u[1] * t, am[2] - u[2] * t) < 0.01 {
                return true;
            }
        }
        false
    };
    let mut rims = Vec::new();
    let mut corners: FastSet<Key> = FastSet::default();
    let mut corner_cells = Buckets::new(grid);
    for &(a, b, piece) in &loose {
        if covered(a, b, piece) {
            continue;
        }
        let Piece { poly, normal, roof, .. } = taken[piece];
        // Towards the middle of the piece that is gone, flattened into its plane.
        let mid = centre_of(poly);
        let d = [0, 1, 2].map(|k| mid[k] - (a[k] + b[k]) / 2.0);
        let along = d[0] * normal[0] + d[1] * normal[1] + d[2] * normal[2];
        let flat = [0, 1, 2].map(|k| d[k] - normal[k] * along);
        let fl = or_one(js_hypot3(flat[0], flat[1], flat[2]));
        rims.push(Rim { a, b, normal: *normal, roof: *roof, inward: flat.map(|v| v / fl) });
        corners.insert(key_of(a));
        corners.insert(key_of(b));
        corner_cells.add(grid, 0, &[a, b], 0.01);
    }
    let corner_cells = corner_cells.finished();
    let mut planes: FastMap<Key, Vec<P>> = FastMap::default();
    for piece in all {
        for &p in &piece.poly {
            if corner_cells.at(grid, p).is_empty() {
                continue;
            }
            let key = key_of(p);
            if !corners.contains(&key) {
                continue;
            }
            let list = planes.entry(key).or_default();
            let n = piece.normal;
            if !list.iter().any(|m| m[0] * n[0] + m[1] * n[1] + m[2] * n[2] > 0.999) {
                list.push(n);
            }
        }
    }
    let mut moved = FastMap::default();
    for (key, normals) in planes {
        if normals.len() != 1 {
            continue;
        }
        let n = normals[0];
        let at = key.map(|v| v as f64);
        // Two directions in the plane.
        let up = if n[1].abs() > 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
        let t = [n[1] * up[2] - n[2] * up[1], n[2] * up[0] - n[0] * up[2], n[0] * up[1] - n[1] * up[0]];
        let tl = or_one(js_hypot3(t[0], t[1], t[2]));
        let b = [n[1] * t[2] - n[2] * t[1], n[2] * t[0] - n[0] * t[2], n[0] * t[1] - n[1] * t[0]];
        let (u, v) = ((hash(at[0], at[1], at[2], 1.0) - 0.5) * 2.0 * JITTER, (hash(at[0], at[1], at[2], 2.0) - 0.5) * 2.0 * JITTER);
        moved.insert(key, [0, 1, 2].map(|a| at[a] / 1000.0 + (t[a] / tl) * u + (b[a] / tl) * v));
    }
    (rims, Place { grid, moved, corner_cells })
}

/// Which of `pieces` are a bridge's thin parts (`thinPieces`).
fn thin_pieces(grid: &Grid, pieces: &[&Piece], bridge: bool) -> Vec<bool> {
    let mut thin = vec![false; pieces.len()];
    if !bridge {
        return thin;
    }
    let mut near = Buckets::new(grid);
    for (k, piece) in pieces.iter().enumerate() {
        near.add(grid, k, &piece.poly, THIN);
    }
    let near = near.finished();
    for (k, piece) in pieces.iter().enumerate() {
        let c = centre_of(&piece.poly);
        let n = piece.normal;
        let behind = near.at(grid, [c[0] - n[0] * THIN * 0.5, c[1] - n[1] * THIN * 0.5, c[2] - n[2] * THIN * 0.5]);
        thin[k] = behind.iter().any(|&o| {
            let other = pieces[o];
            if dot(other.normal, n) > -0.99 {
                return false;
            }
            let gap = dot(sub(c, other.poly[0]), n);
            if !(-0.01..=THIN).contains(&gap) {
                return false;
            }
            let q = [c[0] - n[0] * gap, c[1] - n[1] * gap, c[2] - n[2] * gap];
            let poly = &other.poly;
            let mut sign = 0.0;
            for i in 0..poly.len() {
                let (u, v) = (poly[i], poly[(i + 1) % poly.len()]);
                let side = dot(cross(sub(v, u), sub(q, u)), other.normal);
                if side.abs() < 1e-7 {
                    continue;
                }
                if sign == 0.0 {
                    sign = side.signum();
                } else if side.signum() != sign {
                    return false;
                }
            }
            true
        });
    }
    thin
}

/// A hurt building's soup: corners, a colour a corner, its patterns (`custom`) and corner boards' ends (`uvs`).
#[derive(Clone, Debug, Default)]
pub struct LookSoup {
    pub positions: Vec<f32>,
    pub colors: Vec<f32>,
    pub custom: Vec<f32>,
    pub uvs: Vec<f32>,
}

impl LookSoup {
    /// An empty soup with room for `vertices` corners.
    fn with_room(vertices: usize) -> Self {
        Self { positions: Vec::with_capacity(vertices * 3), colors: Vec::with_capacity(vertices * 3), custom: Vec::with_capacity(vertices * 4), uvs: Vec::with_capacity(vertices * 2) }
    }
}

/// Where a redraw's triangles go as they are drawn: a soup's four arrays, or the renderer's vertices packed.
trait Sink {
    /// The polygon `corners` as a fan from its first corner.
    fn fan(&mut self, corners: &[Vertex]);
    /// Corners written so far.
    fn corners(&self) -> usize;
}

impl Sink for LookSoup {
    fn fan(&mut self, corners: &[Vertex]) {
        for i in 1..corners.len().saturating_sub(1) {
            for c in [&corners[0], &corners[i], &corners[i + 1]] {
                self.positions.extend_from_slice(&c.position);
                self.colors.extend_from_slice(&c.colour);
                self.custom.extend_from_slice(&c.custom);
                self.uvs.extend_from_slice(&c.uv);
            }
        }
    }

    fn corners(&self) -> usize {
        self.positions.len() / 3
    }
}

impl Sink for Packer {
    fn fan(&mut self, corners: &[Vertex]) {
        Packer::fan(self, corners);
    }

    fn corners(&self) -> usize {
        self.len()
    }
}

/// Soup being written (`Writer`).
struct Writer<'a> {
    place: &'a dyn Fn(P) -> P,
    offset: P,
    sink: &'a mut dyn Sink,
    run: Option<Run>,
    /// The roof's edge over the wall being written, and whether the vertices say which corners are inner ones.
    over: Option<Over>,
    marked: bool,
    surface: u8,
    style: Style,
}

impl Writer<'_> {
    /// `poly` as a fan, each corner in `base` times what `tone` gives it; `placed` when its corners are where they go already.
    fn poly(&mut self, poly: &[P], base: Rgb, tone: Option<&dyn Fn(P) -> f64>, placed: bool) {
        if poly.len() < 3 {
            return;
        }
        // Each corner worked out once, then handed on for each triangle of the fan it is in: on the stack
        // for all but the rare long outline.
        const ON_STACK: usize = 16;
        let mut stack = [Vertex::default(); ON_STACK];
        let mut heap = Vec::new();
        let corners: &mut [Vertex] = if poly.len() <= ON_STACK {
            &mut stack[..poly.len()]
        } else {
            heap.resize(poly.len(), Vertex::default());
            &mut heap
        };
        for (corner, &p) in corners.iter_mut().zip(poly) {
            let p = if placed { p } else { (self.place)(p) };
            *corner = self.corner(p, base, tone.map_or(1.0, |tone| tone(p)));
        }
        self.sink.fan(corners);
    }

    /// A corner at `p` as the soup has it: its position, colour, pattern and corner boards' ends.
    fn corner(&self, p: P, base: Rgb, tone: f64) -> Vertex {
        let o = self.offset;
        let mut out = Vertex {
            position: [p[0] - o[0], p[1] - o[1], p[2] - o[2]].map(|v| v as f32),
            colour: [base[0] * tone, base[1] * tone, base[2] * tone].map(|v| v as f32),
            ..Vertex::default()
        };
        let run = if self.surface != 0 { self.run } else { None };
        if self.surface != 0 {
            let pattern = if run.is_some() { self.surface + 16 * self.style.corners } else { self.surface };
            let eave = self.over.map_or(0.0, |over| over.above(p, self.style.foot));
            out.custom = [patterned(pattern, &self.style), self.style.seed, self.style.foot, eave].map(|v| v as f32);
        }
        // A corner pushed about at a hole's edge says where it is now along the wall as it stood whole.
        out.uv = run.map_or([0.0, 0.0], |run| ends_at(&run, p[0], p[2], self.marked)).map(|v| v as f32);
        out
    }

    /// The edges in `rims` given their depth, going in from the outer face, in the cross-section colour.
    fn rims(&mut self, rims: &[Rim], wall: Rgb, roof: Rgb, tone: Option<&dyn Fn(P) -> f64>) {
        let section = |c: Rgb| [0, 1, 2].map(|a| (c[a] * (1.0 - SECTION_MIX) + SECTION[a] * SECTION_MIX) * SECTION_SHADE);
        let (wall_section, roof_section) = (section(wall), section(roof));
        for rim in rims {
            let depth = if rim.roof { ROOF_DEPTH } else { WALL_DEPTH };
            let (pa, pb) = ((self.place)(rim.a), (self.place)(rim.b));
            let back = |p: P| [p[0] - rim.normal[0] * depth, p[1] - rim.normal[1] * depth, p[2] - rim.normal[2] * depth];
            self.poly(&[pa, pb, back(pb), back(pa)], if rim.roof { roof_section } else { wall_section }, tone, true);
        }
    }
}

/// `paint` as building `style` paints it.
fn trimmed(paint: Paint, style: &Style) -> Rgb {
    super::trimmed(paint, style)
}

/// A hurt building's look, worked out once from its look and kept while it is redrawn: its facade,
/// openings, overhang, details and the grid of its cells.
pub struct Hurt {
    kind: u8,
    facade: Facade,
    openings: Vec<Opening>,
    eaves: Vec<EaveStrip>,
    details: Vec<DetailQuad>,
    /// The edge of its roof, which its walls are shaded under.
    outline: Outline,
    /// How its windows are divided up, unless it is finished plainly.
    glazing: Option<Glazing>,
    shell: Cells,
    /// Corners in its last redraw: the next one, a little bigger, is given room for as many up front.
    drawn: std::sync::atomic::AtomicUsize,
}

/// What the facade, windows and details are worked out from: the building's own look, its range in it,
/// and what stands inside it. It has the `finish` it is drawn with whole.
pub fn hurt(look: &Mesh, range: &LookRange, inside: Vec<InsidePiece>, shell: Cells, finish: Finish) -> Hurt {
    let look_cm = shared::world::Look { vertices: look.vertices.chunks_exact(3).map(|v| [0, 1, 2].map(|k| crate::js_round(f64::from(v[k]) * 100.0) as i32)).collect(), triangles: look.triangles.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect(), buildings: Vec::new() };
    let openings: Vec<Opening> = shared::windows::openings_exact(&look_cm, [range.first, range.walls, range.roof], range.kind, range.front, &range.yards).into_iter().map(Opening::from).collect();
    let facade = facade_of(look, range, &openings, inside, Cut::Grid);
    let outline = Outline::of(look, range, finish);
    let details = details_of(look, range, &drawn(&openings, !facade.inside.is_empty()), &outline, finish, Cut::Grid);
    let glazing = (finish == Finish::Full).then(|| glazing_of(range));
    Hurt { kind: range.kind, eaves: outline.strips(Cut::Grid), outline, facade, openings, details, glazing, shell, drawn: Default::default() }
}

/// The section style when nothing more is known of it: no patterns, white frames and a brown door.
pub fn plain_style() -> Style {
    Style { wall: PLAIN, roof: PLAIN, seed: 0.0, foot: 0.0, plinth: 0.0, corners: 0, frame: super::openings::FRAME_RGB, door: super::openings::DOOR_RGB }
}

impl Hurt {
    /// The building as it stands with the cells `removed` gone and those in `dents` worn (cell, damage),
    /// in `wall` and `roof` (`lookFracture`). Faces far from any hole are drawn whole.
    pub fn fracture(&self, removed: &[usize], dents: &[(usize, f64)], wall: Rgb, roof: Rgb, style: &Style) -> LookSoup {
        let mut soup = LookSoup::with_room(self.room());
        self.draw(removed, dents, wall, roof, style, &mut soup);
        soup
    }

    /// The same as `fracture`, written straight into the renderer's vertex layout with flat normals and
    /// its bounds (`worldmesh::packed`), as the look worker hands it over.
    pub fn fracture_packed(&self, removed: &[usize], dents: &[(usize, f64)], wall: Rgb, roof: Rgb, style: &Style) -> Packed {
        let mut packer = Packer::with_room(self.room());
        self.draw(removed, dents, wall, roof, style, &mut packer);
        packer.finish()
    }

    /// Corners to make room for in a redraw: those of the last, and an eighth more for the hole to grow.
    fn room(&self) -> usize {
        let last = self.drawn.load(std::sync::atomic::Ordering::Relaxed);
        last + last / 8
    }

    /// The redraw `fracture` gives, written into `sink`.
    fn draw(&self, removed: &[usize], dents: &[(usize, f64)], wall: Rgb, roof: Rgb, style: &Style, sink: &mut dyn Sink) {
        let shell = &self.shell;
        let grid = Grid::new(shell);
        let count = shell.dims[0] * shell.dims[1] * shell.dims[2];
        let mut gone = vec![false; count];
        for &id in removed {
            if id < count {
                gone[id] = true;
            }
        }
        let near: Vec<[i64; 3]> = removed.iter().map(|&id| shell.coords(id)).chain(dents.iter().map(|&(id, _)| shell.coords(id))).collect();
        let faces = stages::time("faces", || faces_of(&self.facade, &grid));
        let cut = |id: usize| gone.get(id).copied().unwrap_or(false);
        let sliced = stages::time("slice", || slice(&faces, &grid, &near, &cut));
        let bridge = self.kind == BUILDING_BRIDGE;
        // What stands in the rooms is drawn as it is cut, apart from the walls and roof.
        let shell_only = |pieces: &[Piece]| pieces.iter().filter(|p| p.inside.is_none()).cloned().collect::<Vec<Piece>>();
        let (whole, kept, taken) = stages::time("clone", || (shell_only(&sliced.whole), shell_only(&sliced.kept), shell_only(&sliced.taken)));
        let rooms: Vec<&Piece> = sliced.whole.iter().chain(&sliced.kept).filter(|p| p.inside.is_some()).collect();
        let all: Vec<&Piece> = whole.iter().chain(&kept).chain(&taken).collect();
        let thin = stages::time("thin", || thin_pieces(&grid, &all, bridge));
        let (thin_kept, thin_taken) = (&thin[whole.len()..whole.len() + kept.len()], &thin[whole.len() + kept.len()..]);
        let thick_taken: Vec<&Piece> = taken.iter().zip(thin_taken).filter(|(_, t)| !**t).map(|(p, _)| p).collect();
        let thick_kept_taken: Vec<&Piece> = kept.iter().zip(thin_kept).chain(taken.iter().zip(thin_taken)).filter(|(_, t)| !**t).map(|(p, _)| p).collect();
        let skip = window_edge(&self.openings);
        let (rims, place) = stages::time("outline", || outline(&grid, &thick_taken, &thick_kept_taken, &skip));
        // A house gone to its foot keeps the broken edge of its walls along the ground; a bridge has none.
        let rims = if bridge { bordering(&grid, rims, &kept) } else { rims };
        // Which cells have a gone cell within two of them: only a corner in one of those can be sooted.
        let [nx, ny, nz] = shell.dims;
        let mut sooty = vec![false; count];
        stages::time("sooty", || {
            for &id in removed {
                let [x, y, z] = shell.coords(id);
                for dy in -2..=2 {
                    for dz in -2..=2 {
                        for dx in -2..=2 {
                            let at = [x + dx, y + dy, z + dz];
                            if grid.has(at) {
                                sooty[grid.id(at)] = true;
                            }
                        }
                    }
                }
            }
        });
        let (cell, origin) = (grid.cell, grid.origin);
        // For each cell, which of the five cells of its row from two before it to two after it are gone,
        // a bit each from the first: what a corner's search for the nearest gone cell reads, a row at a time.
        let mut rows = vec![0u8; count];
        for y in 0..ny {
            for z in 0..nz {
                let row = (y * nz + z) * nx;
                let at = |x: usize| u8::from(x < nx && gone[row + x]);
                let mut mask = at(0) << 2 | at(1) << 3 | at(2) << 4;
                for x in 0..nx {
                    rows[row + x] = mask;
                    mask = mask >> 1 | at(x + 3) << 4;
                }
            }
        }
        // Soot and wear at a corner: by how near the nearest cell that is gone is.
        let shade = |p: P| -> f64 {
            let [gx, gy, gz] = grid.cell_of(p);
            if grid.has([gx, gy, gz]) && !sooty[grid.id([gx, gy, gz])] {
                return 1.0;
            }
            // The nearest gone cell's middle within two cells; on a tie, the first in rows of x, then z, then y.
            let (mut best, mut ex, mut ey, mut ez) = (f64::INFINITY, 0.0, 0.0, 0.0);
            for y in (gy - 2).max(0)..=(gy + 2).min(ny as i64 - 1) {
                let dy = origin[1] + (y as f64 + 0.5) * cell - p[1];
                for z in (gz - 2).max(0)..=(gz + 2).min(nz as i64 - 1) {
                    let dz = origin[2] + (z as f64 + 0.5) * cell - p[2];
                    let row = ((y as usize) * nz + z as usize) * nx;
                    let mut mask = if gx >= 0 && gx < nx as i64 {
                        rows[row + gx as usize]
                    } else {
                        // Beside the grid: its row worked out here.
                        (0..5).filter(|&k| (0..nx as i64).contains(&(gx - 2 + k)) && gone[row + (gx - 2 + k) as usize]).fold(0u8, |m, k| m | 1 << k)
                    };
                    while mask != 0 {
                        let k = i64::from(mask.trailing_zeros() as u8);
                        mask &= mask - 1;
                        let dx = origin[0] + ((gx - 2 + k) as f64 + 0.5) * cell - p[0];
                        let d = dx * dx + dy * dy + dz * dz;
                        if d < best {
                            (best, ex, ey, ez) = (d, dx, dy, dz);
                        }
                    }
                }
            }
            if best == f64::INFINITY {
                return 1.0;
            }
            let nearest = js_hypot3(ex, ey, ez);
            let mut burn = js_max(0.0, js_min(1.0, (BURN_FAR - nearest) / (BURN_FAR - BURN_NEAR)));
            burn = js_min(1.0, burn * (0.6 + 0.8 * hash(p[0], p[1], p[2], 3.0)));
            1.0 - burn * (1.0 - SOOT)
        };
        let place_at = |p: P| place.at(p);
        let full = self.glazing.is_some();
        let mut out = Writer { place: &place_at, offset: [0.0; 3], sink, run: None, over: None, marked: full, surface: 0, style: *style };
        // The walls' runs are those of the house as it stood whole: a hole's edge is no corner.
        let runs = (style.corners > 0 || full).then(|| WallRuns::new(&self.facade.walls));
        let run_of = |piece: &Piece| if piece.roof { None } else { runs.as_ref().and_then(|runs| runs.of(piece.normal, piece.poly[0])) };
        // So is the roof over them: where it is gone, the shade it threw stays on the wall as grime.
        let over_of = |piece: &Piece| if piece.roof { None } else { self.outline.over(piece.normal, centre_of(&piece.poly)) };
        let paint_of = |piece: &Piece| if piece.roof { roof } else { wall };
        stages::time("whole", || {
            for piece in &whole {
                out.surface = if piece.roof { style.roof } else { style.wall };
                (out.run, out.over) = (run_of(piece), over_of(piece));
                out.poly(&piece.poly, paint_of(piece), None, true);
            }
        });
        stages::time("kept", || {
            for (piece, &is_thin) in kept.iter().zip(thin_kept) {
                out.surface = if piece.roof { style.roof } else { style.wall };
                (out.run, out.over) = (run_of(piece), over_of(piece));
                if is_thin {
                    out.poly(&piece.poly, paint_of(piece), None, true);
                } else {
                    out.poly(&piece.poly, paint_of(piece), Some(&shade), false);
                }
            }
        });
        out.surface = 0;
        (out.run, out.over) = (None, None);
        // The room inside: what stands, turned in a wall's thickness, dim, with the same ragged edge.
        let facade = &self.facade;
        let dim = |c: Rgb| c.map(|v| v * facade.shade);
        stages::time("inner", || {
            if !bridge {
                for piece in &whole {
                    out.poly(&inner_of(&piece.poly, piece.normal, Some(&facade.inset)), dim(paint_of(piece)), Some(&shade), true);
                }
            }
            for (piece, &is_thin) in kept.iter().zip(thin_kept) {
                if !is_thin {
                    out.poly(&inner_placed(&piece.poly, piece.normal, Some(&facade.inset), &place_at), dim(paint_of(piece)), Some(&shade), true);
                }
            }
        });
        stages::time("floor", || {
            for poly in floor_standing(&facade.floor, &grid, removed, &gone) {
                out.poly(&poly, FLOOR_RGB, None, true);
            }
        });
        stages::time("rooms", || {
            for piece in &rooms {
                out.poly(&piece.poly, INSIDE_RGB.get(piece.inside.unwrap_or(0) as usize).copied().unwrap_or(FLOOR_RGB), Some(&shade), true);
            }
        });
        stages::time("rims", || out.rims(&rims, wall, roof, Some(&shade)));
        // The roof's overhang, each strip while the roof it hangs from still stands.
        stages::time("eaves", || {
            for strip in &self.eaves {
                let at = grid.cell_of(strip.anchor());
                if grid.has(at) && cut(grid.id(at)) {
                    continue;
                }
                for &(corners, part) in &strip.quads {
                    out.surface = if part == EavePart::Top { style.roof } else { 0 };
                    out.poly(&corners, trimmed(part.paint(roof), style), Some(&shade), true);
                }
            }
        });
        out.surface = 0;
        // Whether `p` lies on what stands of a wall facing `normal`: within one of its pieces, in their plane.
        let standing_pieces: Vec<&Piece> = whole.iter().chain(&kept).collect();
        let standing = std::cell::OnceCell::new();
        let on_wall = |p: P, normal: P| -> bool {
            let buckets = standing.get_or_init(|| {
                let mut b = Buckets::new(&grid);
                for (k, piece) in standing_pieces.iter().enumerate() {
                    b.add(&grid, k, &piece.poly, 0.035);
                }
                b.finished()
            });
            buckets.at(&grid, p).iter().any(|&k| {
                let poly = &standing_pieces[k].poly;
                if dot(standing_pieces[k].normal, normal) < 0.999 {
                    return false;
                }
                if dot([p[0] - poly[0][0], p[1] - poly[0][1], p[2] - poly[0][2]], normal).abs() > 0.03 {
                    return false;
                }
                let mut sign = 0.0;
                for i in 0..poly.len() {
                    let (u, v) = (poly[i], poly[(i + 1) % poly.len()]);
                    let c = dot(cross([v[0] - u[0], v[1] - u[1], v[2] - u[2]], [p[0] - u[0], p[1] - u[1], p[2] - u[2]]), normal);
                    if c.abs() < 1e-9 {
                        continue;
                    }
                    if sign == 0.0 {
                        sign = c.signum();
                    } else if c.signum() != sign {
                        return false;
                    }
                }
                true
            })
        };
        stages::time("edges", || edge_detail(&mut out, &rims, style, wall, roof, &on_wall, bridge));
        // Chips where rounds struck: a few ragged marks on the wall in each worn cell, more as it wears.
        stages::time("chips", || {
            if !dents.is_empty() {
                let mut in_cell: FastMap<usize, &Piece> = FastMap::default();
                for piece in &kept {
                    let mut c = [0.0; 3];
                    let n = piece.poly.len() as f64;
                    for p in &piece.poly {
                        for a in 0..3 {
                            c[a] += p[a] / n;
                        }
                    }
                    let at = [0, 1, 2].map(|a| grid.of(c[a] - piece.normal[a] * 0.01, a));
                    if !grid.has(at) {
                        continue;
                    }
                    let id = grid.id(at);
                    if dents.iter().any(|&(d, _)| d == id) {
                        in_cell.entry(id).or_insert(piece);
                    }
                }
                for &(id, damage) in dents {
                    let Some(piece) = in_cell.get(&id) else { continue };
                    chips(&mut out, piece, id, CHIPS.min(((damage / CELL_HP) * CHIPS).ceil()) as usize, paint_of(piece));
                }
            }
        });
        // Windows and doors, but only those with wall still standing round them: a frame does not hang in the air.
        stages::time("openings", || {
            let furnished = !facade.inside.is_empty();
            let framed: Vec<Opening> = if removed.is_empty() { self.openings.clone() } else { self.openings.iter().copied().filter(|o| stands(&grid, &gone, o)).collect() };
            opening_quads(&drawn(&framed, furnished), true, self.glazing.as_ref(), |corners, paint, _normal, masonry| out.poly(&corners, if masonry { wall } else { trimmed(paint, style) }, Some(&shade), true));
        });
        // The chimney, the porch and all that is fitted to it, each part while the cell it stands on stands, and has something to hang from.
        stages::time("details", || {
            for quad in &self.details {
                let at = grid.cell_of(quad.anchor);
                if (grid.has(at) && cut(grid.id(at))) || orphan(&grid, at, &cut) {
                    continue;
                }
                let (rgb, surface) = quad.paint.on(wall, roof, style);
                out.surface = surface;
                out.poly(&facing(quad.corners, quad.normal), rgb, Some(&shade), true);
            }
            out.surface = PLAIN;
        });
        self.drawn.store(out.sink.corners(), std::sync::atomic::Ordering::Relaxed);
    }

    /// Its windows and doors, in the order `shared::windows::openings_exact` places them.
    pub fn openings(&self) -> &[Opening] {
        &self.openings
    }

    /// Whether each of its openings still stands with the cells `removed` gone (`opening_stands`
    /// for all of them at once).
    pub fn openings_standing(&self, removed: &[usize]) -> Vec<bool> {
        let count = self.shell.dims[0] * self.shell.dims[1] * self.shell.dims[2];
        let mut gone = vec![false; count];
        for &id in removed {
            if id < count {
                gone[id] = true;
            }
        }
        let grid = Grid::new(&self.shell);
        self.openings.iter().map(|o| stands(&grid, &gone, o)).collect()
    }

    /// Whether opening `index` (in the order `shared::windows` places them) still stands with the cells
    /// `removed` gone, as `fracture` judges whether to draw its frame.
    pub fn opening_stands(&self, removed: &[usize], index: usize) -> bool {
        let count = self.shell.dims[0] * self.shell.dims[1] * self.shell.dims[2];
        let mut gone = vec![false; count];
        for &id in removed {
            if id < count {
                gone[id] = true;
            }
        }
        self.openings.get(index).is_some_and(|o| stands(&Grid::new(&self.shell), &gone, o))
    }

    /// The part of the walls and roof in `cells`, cut out as one piece with a wall's depth round its
    /// edge, about `pivot` (metres): a section that lost its hold, to fall whole (`lookChunk`).
    pub fn chunk(&self, cells: &[usize], pivot: P, wall: Rgb, roof: Rgb, style: &Style) -> LookSoup {
        let shell = &self.shell;
        let grid = Grid::new(shell);
        let count = shell.dims[0] * shell.dims[1] * shell.dims[2];
        let mut inside = vec![false; count];
        for &id in cells {
            if id < count {
                inside[id] = true;
            }
        }
        let cut = |id: usize| inside.get(id).copied().unwrap_or(false);
        let near: Vec<[i64; 3]> = cells.iter().map(|&id| shell.coords(id)).collect();
        let faces = faces_of(&self.facade, &grid);
        let sliced = slice(&faces, &grid, &near, &cut);
        let shell_only = |pieces: &[Piece]| pieces.iter().filter(|p| p.inside.is_none()).cloned().collect::<Vec<Piece>>();
        let (kept, taken) = (shell_only(&sliced.kept), shell_only(&sliced.taken));
        let bridge = self.kind == BUILDING_BRIDGE;
        let all: Vec<&Piece> = kept.iter().chain(&taken).collect();
        let thin = thin_pieces(&grid, &all, bridge);
        let thin_taken = &thin[kept.len()..];
        let thick_taken: Vec<&Piece> = taken.iter().zip(thin_taken).filter(|(_, t)| !**t).map(|(p, _)| p).collect();
        let thick_all: Vec<&Piece> = all.iter().zip(&thin).filter(|(_, t)| !**t).map(|(p, _)| *p).collect();
        let skip = window_edge(&self.openings);
        let (rims, place) = outline(&grid, &thick_taken, &thick_all, &skip);
        let rims = if bridge { bordering(&grid, rims, &kept) } else { rims };
        let place_at = |p: P| place.at(p);
        let mut soup = LookSoup::default();
        let mut out = Writer { place: &place_at, offset: pivot, sink: &mut soup, run: None, over: None, marked: false, surface: 0, style: plain_style() };
        // The floors and walls of its rooms that were in those cells go with it.
        for piece in sliced.taken.iter().filter(|p| p.inside.is_some()) {
            out.poly(&piece.poly, INSIDE_RGB.get(piece.inside.unwrap_or(0) as usize).copied().unwrap_or(FLOOR_RGB), None, true);
        }
        for (piece, &is_thin) in taken.iter().zip(thin_taken) {
            out.poly(&piece.poly, if piece.roof { roof } else { wall }, None, is_thin);
        }
        // Its inner face goes with it, so a section lying on the ground shows its dim inside.
        for piece in &thick_taken {
            let placed: Vec<P> = piece.poly.iter().map(|&p| place.at(p)).collect();
            out.poly(&inner_of(&placed, piece.normal, None), wall.map(|v| v * INTERIOR_SHADE), None, true);
        }
        out.rims(&rims, wall, roof, None);
        // The overhang goes with the roof it hangs from.
        for strip in &self.eaves {
            let at = grid.cell_of(strip.anchor());
            if !grid.has(at) || !cut(grid.id(at)) {
                continue;
            }
            for &(corners, part) in &strip.quads {
                out.poly(&corners, trimmed(part.paint(roof), style), None, true);
            }
        }
        soup
    }
}

/// Whether opening `o` still stands with the cells `gone` gone (`openingStands`): the wall just outside
/// each of its sides stands, and no cell of its own is gone.
fn stands(grid: &Grid, gone: &[bool], o: &Opening) -> bool {
    let cut = |id: usize| gone.get(id).copied().unwrap_or(false);
    let [a, b, c, d] = o.corners;
    let n = o.normal;
    let along = unit([b[0] - a[0], 0.0, b[2] - a[2]]);
    let mid = |p: P, q: P| [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0, (p[2] + q[2]) / 2.0];
    let beside = [add(mid(a, b), [0.0, -1.0, 0.0], 0.05), add(mid(b, c), along, 0.05), add(mid(c, d), [0.0, 1.0, 0.0], 0.05), add(mid(d, a), along, -0.05)];
    // And the opening itself: a cell blasted out of it takes it along, frame and all.
    let centre = mid(mid(a, b), mid(c, d));
    let within = [centre, mid(mid(a, centre), a), mid(mid(b, centre), b), mid(mid(c, centre), c), mid(mid(d, centre), d)];
    for p in beside.into_iter().chain(within) {
        let q = add(p, n, -0.01);
        let at = grid.cell_of(q);
        if grid.has(at) && cut(grid.id(at)) {
            return false;
        }
        if orphan(grid, at, &cut) {
            return false;
        }
    }
    true
}

/// A stick from `from` to `to`, `w` by `h` across, its far end `taper` as thick: a rafter or a splinter.
#[allow(clippy::too_many_arguments)]
fn stick(out: &mut Writer, from: P, to: P, normal: P, w: f64, h: f64, taper: f64, rgb: Rgb) {
    let e = unit(sub(to, from));
    let s1 = unit(cross(e, normal));
    let s2 = cross(s1, e);
    let ring = |at: P, k: f64| [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(|[i, j]| add(add(at, s1, (i * w * k) / 2.0), s2, (j * h * k) / 2.0));
    let (a, b) = (ring(from, 1.0), ring(to, taper));
    for i in 0..4 {
        out.poly(&[a[i], a[(i + 1) % 4], b[(i + 1) % 4], b[i]], rgb, None, true);
    }
    out.poly(&b, rgb, None, true);
}

/// What shows at a hole's edge: rafters in a roof's hole, splinters at a wooden wall's, cracks across a
/// brick or rendered one (`edgeDetail`).
fn edge_detail(out: &mut Writer, rims: &[Rim], style: &Style, wall: Rgb, roof: Rgb, on_wall: &dyn Fn(P, P) -> bool, bridge: bool) {
    let crack_rgb = wall.map(|v| v * CRACK_SHADE);
    for rim in rims {
        let Rim { normal, inward, .. } = *rim;
        let (a, b) = ((out.place)(rim.a), (out.place)(rim.b));
        let ab = sub(b, a);
        let edge = js_hypot3(ab[0], ab[1], ab[2]);
        if edge < 0.05 {
            continue;
        }
        let seed = centre_of(&[rim.a, rim.b]);
        let h = |salt: f64| hash(seed[0], seed[1], seed[2], salt);
        let at = |t: f64| add(a, ab, t);
        if rim.roof {
            if shingled(style.roof) {
                shingles(out, a, b, &h, normal, inward, on_wall, roof);
            }
            // A bridge's deck is concrete, with no rafters in it, unless it is planked.
            if (bridge && style.roof != PLANKS) || h(11.0) > RAFTER_CHANCE {
                continue;
            }
            let slope = if normal[1].abs() > 0.97 { inward } else { unit(cross(cross([0.0, 1.0, 0.0], normal), normal)) };
            let across = dot(slope, inward);
            if across.abs() < 0.3 {
                continue;
            }
            let dir = if across > 0.0 { slope } else { slope.map(|v| -v) };
            let from = add(at(0.2 + 0.6 * h(12.0)), normal, -ROOF_DEPTH * 0.5 - RAFTER[1] / 2.0);
            let reach = RAFTER_REACH[0] + (RAFTER_REACH[1] - RAFTER_REACH[0]) * h(13.0);
            // Snapped and sagging a little at its end.
            let to = add(add(from, dir, reach), [0.0, -1.0, 0.0], reach * 0.25 * h(14.0));
            stick(out, from, to, normal, RAFTER[0], RAFTER[1], 0.8, RAFTER_RGB);
            continue;
        }
        if wooden(style.wall) {
            for k in 0..SPLINTERS {
                let k = k as f64;
                if h(20.0 + k) > 0.6 {
                    continue;
                }
                let from = add(at(0.15 + 0.7 * h(22.0 + k)), normal, -WALL_DEPTH * (0.15 + 0.6 * h(24.0 + k)));
                let reach = SPLINTER_REACH[0] + (SPLINTER_REACH[1] - SPLINTER_REACH[0]) * h(26.0 + k);
                let dir = unit(add(add(inward, normal, (h(28.0 + k) - 0.3) * 0.8), ab, (h(30.0 + k) - 0.5) / edge));
                stick(out, from, add(from, dir, reach), normal, SPLINTER[0], SPLINTER[1], 0.15, SPLINTER_RGB);
            }
            continue;
        }
        if !cracking(style.wall) || h(40.0) > CRACK_CHANCE {
            continue;
        }
        // From the edge's start, out across the wall, bending as it goes and narrowing to nothing.
        let side = cross(normal, inward);
        let mut angle = (h(41.0) - 0.5) * 1.2;
        let mut p = add(a, normal, 0.006);
        for k in 0..CRACK_SEGMENTS {
            angle += (h(42.0 + k as f64) - 0.5) * 1.1;
            let step = CRACK_STEP[0] + (CRACK_STEP[1] - CRACK_STEP[0]) * h(50.0 + k as f64);
            let (cos, sin) = (libm::cos(angle), libm::sin(angle));
            let dir = unit(add([-inward[0] * cos, -inward[1] * cos, -inward[2] * cos], side, sin));
            let q = add(p, dir, step);
            if !on_wall(q, normal) {
                break;
            }
            let segments = CRACK_SEGMENTS as f64;
            let (w0, w1) = (CRACK_WIDTH * (1.0 - k as f64 / segments), CRACK_WIDTH * (1.0 - (k + 1) as f64 / segments) + 0.002);
            let n = cross(normal, dir);
            out.poly(&[add(p, n, -w0 / 2.0), add(q, n, -w1 / 2.0), add(q, n, w1 / 2.0), add(p, n, w0 / 2.0)], crack_rgb, None, true);
            p = q;
        }
    }
}

/// Loose shingles at a roof hole's edge from `a` to `b` (`shingles`).
#[allow(clippy::too_many_arguments)]
fn shingles(out: &mut Writer, a: P, b: P, h: &dyn Fn(f64) -> f64, normal: P, inward: P, on_wall: &dyn Fn(P, P) -> bool, roof: Rgb) {
    let ab = sub(b, a);
    let along = unit(ab);
    let at = |t: f64| add(a, ab, t);
    let shade = |k: f64| roof.map(|v| v * k);
    let mut plate = |centre: P, dir: P, rise: f64, up: f64, rgb: Rgb| {
        let side = unit(cross(normal, dir));
        let (w, l) = (SHINGLE[0] / 2.0, SHINGLE[1] / 2.0);
        let near = add(centre, dir, -l);
        let far = add(add(centre, dir, l), normal, rise);
        out.poly(&[add(add(near, side, -w), normal, up), add(add(near, side, w), normal, up), add(add(far, side, w), normal, up), add(add(far, side, -w), normal, up)], rgb, None, true);
    };
    let outward = inward.map(|v| -v);
    if h(15.0) < SLID_CHANCE {
        let centre = add(at(0.2 + 0.6 * h(17.0)), outward, 0.12 + 0.25 * h(18.0));
        if on_wall(centre, normal) {
            let dir = unit(add(outward, along, (h(19.0) - 0.5) * 0.8));
            plate(centre, dir, 0.08 + 0.1 * h(21.0), 0.03, shade(SLID_SHADE));
        }
    }
    if h(16.0) < MISSING_CHANCE {
        let centre = add(at(0.15 + 0.7 * h(22.0)), outward, 0.3 + 0.3 * h(23.0));
        if on_wall(centre, normal) {
            plate(centre, unit(add(outward, along, (h(24.0) - 0.5) * 0.3)), 0.0, 0.006, shade(MISSING_SHADE));
        }
    }
}

/// V8's `Math.cos` and `Math.sin` of a chip's seven corners' angles, `i / 7 · 2π`; `libm` gives the same, which a test checks.
fn chip_turn(i: usize) -> (f64, f64) {
    let angle = (i as f64 / 7.0) * std::f64::consts::PI * 2.0;
    (libm::cos(angle), libm::sin(angle))
}

/// `count` chips on `piece`, the wall in cell `id`: small dark ragged marks a hair proud of it (`chips`).
fn chips(out: &mut Writer, piece: &Piece, id: usize, count: usize, base: Rgb) {
    let n = piece.normal;
    let mut c = [0.0; 3];
    let len = piece.poly.len() as f64;
    for p in &piece.poly {
        for a in 0..3 {
            c[a] += p[a] / len;
        }
    }
    let up = if n[1].abs() > 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let t = [n[1] * up[2] - n[2] * up[1], n[2] * up[0] - n[0] * up[2], n[0] * up[1] - n[1] * up[0]];
    let tl = or_one(js_hypot3(t[0], t[1], t[2]));
    let u = [t[0] / tl, t[1] / tl, t[2] / tl];
    let v = [n[1] * u[2] - n[2] * u[1], n[2] * u[0] - n[0] * u[2], n[0] * u[1] - n[1] * u[0]];
    // How far a chip may stray from the middle: inside the piece, as near as its corners allow.
    let reach = piece.poly.iter().fold(0.24, |m, p| js_min(m, js_hypot3(p[0] - c[0], p[1] - c[1], p[2] - c[2]) * 0.6));
    let tone = base.map(|x| x * CHIP_SHADE);
    let id = id as f64;
    for k in 0..count {
        let k = k as f64;
        let (du, dv) = ((hash(id, k, 1.0, 4.0) - 0.5) * 2.0 * reach, (hash(id, k, 2.0, 4.0) - 0.5) * 2.0 * reach);
        let size = 0.035 + hash(id, k, 3.0, 4.0) * 0.05;
        let at = [0, 1, 2].map(|a| c[a] + u[a] * du + v[a] * dv + n[a] * 0.012);
        let ring: Vec<P> = (0..7)
            .map(|i| {
                let (cos, sin) = chip_turn(i);
                let r = size * (0.55 + hash(id, k, i as f64, 5.0) * 0.7);
                [0, 1, 2].map(|a| at[a] + (u[a] * cos + v[a] * sin) * r)
            })
            .collect();
        out.poly(&ring, tone, None, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// V8's `Math.cos` and `Math.sin` of `i / 7 · 2π`, as Node gave them.
    const V8_CHIPS: [[u64; 3]; 7] = include!("v8_chips.in");

    #[test]
    fn chips_turn_as_v8_turns() {
        for (i, [t, c, s]) in V8_CHIPS.into_iter().enumerate() {
            assert_eq!(((i as f64 / 7.0) * std::f64::consts::PI * 2.0).to_bits(), t);
            let (cos, sin) = chip_turn(i);
            assert_eq!((cos.to_bits(), sin.to_bits()), (c, s));
        }
    }
}
