//! Which forest stands where on a tile, from its trees (`forest.ts`): each tree counts toward pine,
//! spruce or broadleaf by the area of its crown, and the forest's floor follows the stand over it.

use shared::world::{TREE_BIRCH, TREE_BROADLEAF, TREE_COLUMNAR, TREE_LOWWIDE, TREE_ORNAMENTAL, TREE_PINE, TREE_SPRUCE};

/// A forest's floor, by the trees over it (`FLOOR_*` in `forest.ts`): a wood with too few trees near to
/// say, pine heath, spruce moss, and broadleaf grass and leaves.
pub const FLOOR_MIXED: u8 = 0;
pub const FLOOR_HEATH: u8 = 1;
pub const FLOOR_MOSS: u8 = 2;
pub const FLOOR_LEAF: u8 = 3;
/// The floors a stand can have, in the order of `Forest::shares`.
pub const STAND_FLOORS: [u8; 3] = [FLOOR_HEATH, FLOOR_MOSS, FLOOR_LEAF];

/// Side of a cell of the forest's grid, metres: a stand is a few crowns across.
pub const FOREST_CELL: f64 = 8.0;
/// Crown cover in a cell and its neighbours, square metres of crown radius squared, at which the stand is surely what its trees say.
const FULL_COVER: f64 = 24.0;
/// Numbers a tree in a tile's woods (`woodsOf`): x, z, crown radius (metres) and `TREE_*`.
pub const WOOD_STRIDE: usize = 4;

/// The stand (index into `STAND_FLOORS`) a tree of `kind` counts toward, or `None` for what is no tree.
pub fn stand_of(kind: f32) -> Option<usize> {
    if kind.fract() != 0.0 || !(0.0..=255.0).contains(&kind) {
        return None;
    }
    match kind as u8 {
        TREE_PINE => Some(0),
        TREE_SPRUCE => Some(1),
        TREE_BIRCH | TREE_BROADLEAF | TREE_ORNAMENTAL | TREE_COLUMNAR | TREE_LOWWIDE => Some(2),
        _ => None,
    }
}

/// The stands of one tile, on a grid of `FOREST_CELL` cells from its `(x0, z0)` corner: for each cell
/// how much of the ground is each of `STAND_FLOORS`, 0 to 1, the rest to 1 being `FLOOR_MIXED`.
#[derive(Clone, Debug, PartialEq)]
pub struct Forest {
    pub x0: f64,
    pub z0: f64,
    pub n: usize,
    pub shares: Vec<f32>,
}

/// The stands of the tile at `(x0, z0)`, `size` metres a side, from its `woods` (`forestOf`): each tree
/// counts by the area of its crown, in its own cell (twice) and the eight about it.
pub fn forest_of(woods: &[f32], x0: f64, z0: f64, size: f64) -> Forest {
    let n = ((size / FOREST_CELL).ceil() as usize).max(1);
    let mut cover = vec![0f32; n * n * 3];
    for tree in woods.chunks_exact(WOOD_STRIDE) {
        let Some(stand) = stand_of(tree[3]) else { continue };
        let column = ((f64::from(tree[0]) - x0) / FOREST_CELL).floor();
        let row = ((f64::from(tree[1]) - z0) / FOREST_CELL).floor();
        if column < 0.0 || row < 0.0 || column >= n as f64 || row >= n as f64 {
            continue;
        }
        let at = (row as usize * n + column as usize) * 3 + stand;
        let crown = f64::from(tree[2]);
        cover[at] = (f64::from(cover[at]) + crown * crown) as f32;
    }
    let mut shares = vec![0f32; n * n * 3];
    for row in 0..n {
        for column in 0..n {
            let mut sum = [0f64; 3];
            for r in row.saturating_sub(1)..=(row + 1).min(n - 1) {
                for c in column.saturating_sub(1)..=(column + 1).min(n - 1) {
                    // The cell's own trees count double: the stand is theirs first.
                    let weight = if r == row && c == column { 2.0 } else { 1.0 };
                    for (k, s) in sum.iter_mut().enumerate() {
                        *s += f64::from(cover[(r * n + c) * 3 + k]) * weight;
                    }
                }
            }
            let total = sum[0] + sum[1] + sum[2];
            if total <= 0.0 {
                continue;
            }
            let sure = (total / FULL_COVER).min(1.0);
            for k in 0..3 {
                shares[(row * n + column) * 3 + k] = (sum[k] / total * sure) as f32;
            }
        }
    }
    Forest { x0, z0, n, shares }
}

impl Forest {
    /// The shares of `STAND_FLOORS` at `(x, z)`, between the cells' middles (`standAt`).
    pub fn stand_at(&self, x: f64, z: f64) -> [f64; 3] {
        let (n, shares) = (self.n, &self.shares);
        if n < 2 {
            return [0, 1, 2].map(|k| f64::from(shares[k]));
        }
        let last = n as f64 - 1.0;
        let u = ((x - self.x0) / FOREST_CELL - 0.5).max(0.0).min(last);
        let v = ((z - self.z0) / FOREST_CELL - 0.5).max(0.0).min(last);
        let (c, r) = (u.floor().min(last - 1.0), v.floor().min(last - 1.0));
        let (fu, fv) = (u - c, v - r);
        let (c, r) = (c as usize, r as usize);
        [0, 1, 2].map(|k| {
            let at = |dc: usize, dr: usize| f64::from(shares[((r + dr) * n + c + dc) * 3 + k]);
            (at(0, 0) * (1.0 - fu) + at(1, 0) * fu) * (1.0 - fv) + (at(0, 1) * (1.0 - fu) + at(1, 1) * fu) * fv
        })
    }

    /// The floor (`FLOOR_*`) at `(x, z)`: one of the stands there, drawn by `pick` (0 to 1) against their shares (`floorAt`).
    pub fn floor_at(&self, x: f64, z: f64, pick: f64) -> u8 {
        let shares = self.stand_at(x, z);
        let mut left = pick;
        for k in 0..3 {
            left -= shares[k];
            if left < 0.0 {
                return STAND_FLOORS[k];
            }
        }
        FLOOR_MIXED
    }
}
