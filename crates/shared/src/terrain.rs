//! The ground: a regular grid of heights, sampled the same way by the importer, the server's
//! physics and the client (`client/src/sim/terrain.ts` mirrors `height_at`).
//!
//! Samples are `i32` centimetres. Row `j` runs along +Z and column `i` along +X, so sample
//! `(i, j)` sits at `(origin + i * cell, origin + j * cell)`. Each grid cell is split along the
//! diagonal from its `(x0, z1)` corner to its `(x1, z0)` corner, which is how Rapier's
//! heightfield triangulates by default, so `height_at` agrees with the collider's surface.

use serde::{Deserialize, Serialize};

/// A grid of ground heights. An empty grid is flat ground at y = 0.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ground {
    /// Local position of sample `(0, 0)`, centimetres, on both axes.
    pub origin: i32,
    /// Distance between samples, centimetres. Zero means no ground data.
    pub cell: i32,
    /// Samples per side.
    pub side: u32,
    /// `side * side` heights, centimetres, row-major (`j * side + i`).
    pub heights: Vec<i32>,
}

/// Of the depth ground has been dug to already, one part in this many goes on top of a new crater's own.
const CRATER_KEEPS: i32 = 3;

/// How high a sample is, centimetres, that stood at `old`, was `pristine` before any crater and is dug
/// `delta` by a new one: as deep as that crater alone and a third of what was dug there before, or as deep
/// as it was if that is deeper. So craters of a size on one place come to no more than one and a half
/// times one of them, and a barrage leaves ground that can be driven over. Never more than `cap` under
/// `pristine`, nor under 0, and never higher than `old`.
fn dented(old: i32, pristine: i32, delta: i32, cap: i32) -> i32 {
    let dug = (pristine - old).max(0);
    (pristine - delta - dug / CRATER_KEEPS).max((pristine - cap).max(0)).min(old)
}

impl Ground {
    pub fn is_flat(&self) -> bool {
        self.cell <= 0 || self.heights.is_empty()
    }

    /// Height at sample `(i, j)`, metres, clamped to the grid.
    pub fn sample(&self, i: i64, j: i64) -> f32 {
        let last = self.side as i64 - 1;
        let (i, j) = (i.clamp(0, last), j.clamp(0, last));
        self.heights[(j * self.side as i64 + i) as usize] as f32 / 100.0
    }

    /// Ground height under local point `(x, z)`, metres, interpolated over the triangles the
    /// collider uses. Clamps to the edge outside the grid.
    pub fn height_at(&self, x: f32, z: f32) -> f32 {
        if self.is_flat() {
            return 0.0;
        }
        let cell = self.cell as f32 / 100.0;
        let origin = self.origin as f32 / 100.0;
        let last = (self.side - 1) as f32;
        let gx = ((x - origin) / cell).clamp(0.0, last);
        let gz = ((z - origin) / cell).clamp(0.0, last);
        let (i, j) = ((gx.floor() as i64).min(self.side as i64 - 2), (gz.floor() as i64).min(self.side as i64 - 2));
        let (fx, fz) = (gx - i as f32, gz - j as f32);
        let h00 = self.sample(i, j);
        let h10 = self.sample(i, j + 1); // (x0, z1)
        let h01 = self.sample(i + 1, j); // (x1, z0)
        let h11 = self.sample(i + 1, j + 1);
        if fx + fz <= 1.0 {
            h00 + fx * (h01 - h00) + fz * (h10 - h00)
        } else {
            h11 + (1.0 - fx) * (h10 - h11) + (1.0 - fz) * (h01 - h11)
        }
    }

    /// Lowers the samples within `radius` cm of `(x, z)` (cm, local) in a smooth bowl, `depth` cm at
    /// the middle, in ground that was `pristine` (centimetres, sample for sample) before any crater; where
    /// it is dug already, by the rule of [`dented`]. Returns
    /// the range `(i0, j0, i1, j1)` of sample indices that changed (inclusive), or `None` if none did.
    /// `client/src/sim/terrain.ts` mirrors this exactly (`digCrater`).
    pub fn dig(&mut self, x: i32, z: i32, radius: i32, depth: i32, pristine: &[i32], cap: i32) -> Option<(u32, u32, u32, u32)> {
        if self.is_flat() || radius <= 0 || depth <= 0 || pristine.len() != self.heights.len() {
            return None;
        }
        let last = self.side as i64 - 1;
        let to_index = |v: i32, round_up: bool| {
            let q = f64::from(v - self.origin) / f64::from(self.cell);
            (if round_up { q.ceil() } else { q.floor() } as i64).clamp(0, last)
        };
        let (i0, i1) = (to_index(x - radius, true), to_index(x + radius, false));
        let (j0, j1) = (to_index(z - radius, true), to_index(z + radius, false));
        let r2 = i64::from(radius) * i64::from(radius);
        let mut changed: Option<(u32, u32, u32, u32)> = None;
        for j in j0..=j1 {
            for i in i0..=i1 {
                let dx = i64::from(self.origin) + i * i64::from(self.cell) - i64::from(x);
                let dz = i64::from(self.origin) + j * i64::from(self.cell) - i64::from(z);
                let d2 = dx * dx + dz * dz;
                if d2 >= r2 {
                    continue;
                }
                let t = (r2 - d2) as f64 / r2 as f64;
                let delta = (f64::from(depth) * t * t).round() as i32;
                let at = (j * i64::from(self.side) + i) as usize;
                let old = self.heights[at];
                let lowered = dented(old, pristine[at], delta, cap);
                if lowered == old {
                    continue;
                }
                self.heights[at] = lowered;
                let (iu, ju) = (i as u32, j as u32);
                changed = Some(changed.map_or((iu, ju, iu, ju), |(a, b, c, d)| (a.min(iu), b.min(ju), c.max(iu), d.max(ju))));
            }
        }
        changed
    }

    /// Highest sample, metres.
    pub fn max_height(&self) -> f32 {
        self.heights.iter().copied().max().map_or(0.0, |h| h as f32 / 100.0)
    }

    /// Copies the `side × side` block of samples whose first sample is `(i0, j0)`.
    pub fn block(&self, i0: u32, j0: u32, side: u32) -> Vec<i32> {
        let mut out = Vec::with_capacity((side * side) as usize);
        for j in 0..side {
            for i in 0..side {
                out.push(self.heights[((j0 + j) * self.side + i0 + i) as usize]);
            }
        }
        out
    }
}

/// A crater as it is dug: its middle on the ground plane, how wide it is and how deep at the middle,
/// whole centimetres (`Ground::dig`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bowl {
    pub x: i32,
    pub z: i32,
    pub radius: i32,
    pub depth: i32,
}

/// One tile's own grid of the ground: where its sample `(0, 0)` is and how far apart and how many a
/// side its samples are, centimetres. A tile's last row and column are its neighbours' first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Patch {
    pub x0: i32,
    pub z0: i32,
    pub cell: i32,
    pub side: usize,
}

impl Patch {
    /// Whether `bowl` reaches any of the patch's ground.
    pub fn reached_by(&self, bowl: &Bowl) -> bool {
        let far = self.cell * (self.side as i32 - 1);
        bowl.x + bowl.radius > self.x0 && bowl.x - bowl.radius < self.x0 + far && bowl.z + bowl.radius > self.z0 && bowl.z - bowl.radius < self.z0 + far
    }

    /// Digs `bowl` into the patch's `heights` (row-major, centimetres), whose file has `pristine`, no
    /// sample going more than `cap` centimetres under that, nor under 0. It is `Ground::dig` sample
    /// for sample, on one tile's samples alone: a crater over a seam is dug in each tile it reaches,
    /// as a client that holds the world a tile at a time must. Returns whether any sample moved.
    pub fn dig(&self, heights: &mut [i32], pristine: &[i32], bowl: &Bowl, cap: i32) -> bool {
        if bowl.radius <= 0 || bowl.depth <= 0 || self.cell <= 0 || heights.len() != self.side * self.side || pristine.len() != heights.len() {
            return false;
        }
        let last = self.side as i64 - 1;
        let index = |v: i32, from: i32, round_up: bool| {
            let q = f64::from(v - from) / f64::from(self.cell);
            (if round_up { q.ceil() } else { q.floor() } as i64).clamp(0, last)
        };
        let (i0, i1) = (index(bowl.x - bowl.radius, self.x0, true), index(bowl.x + bowl.radius, self.x0, false));
        let (j0, j1) = (index(bowl.z - bowl.radius, self.z0, true), index(bowl.z + bowl.radius, self.z0, false));
        let r2 = i64::from(bowl.radius) * i64::from(bowl.radius);
        let mut changed = false;
        for j in j0..=j1 {
            for i in i0..=i1 {
                let dx = i64::from(self.x0) + i * i64::from(self.cell) - i64::from(bowl.x);
                let dz = i64::from(self.z0) + j * i64::from(self.cell) - i64::from(bowl.z);
                let d2 = dx * dx + dz * dz;
                if d2 >= r2 {
                    continue;
                }
                let t = (r2 - d2) as f64 / r2 as f64;
                let delta = (f64::from(bowl.depth) * t * t).round() as i32;
                let at = (j * self.side as i64 + i) as usize;
                let old = heights[at];
                let lowered = dented(old, pristine[at], delta, cap);
                changed |= lowered != old;
                heights[at] = lowered;
            }
        }
        changed
    }
}

/// What craters have done to the ground since the world's files were written, as a client hears of
/// it (DESTRUCTION.md#craters): the tiles dug before it joined, the craters dug since, and the tiles that have
/// healed. From it and a tile's file comes the tile's ground as the server has it now, for a client
/// that holds the world a tile at a time.
#[derive(Clone, Debug, Default)]
pub struct Dents {
    /// Tiles dug before this client joined: each one's difference from its file as runs (`DugTile`).
    dug: std::collections::BTreeMap<(u16, u16), Vec<i32>>,
    /// The craters dug since, oldest first.
    bowls: Vec<Bowl>,
    /// For a tile that has healed, how many of `bowls` had been dug by then: they are not in its ground.
    healed: std::collections::BTreeMap<(u16, u16), usize>,
}

impl Dents {
    pub fn is_empty(&self) -> bool {
        self.dug.is_empty() && self.bowls.is_empty()
    }

    /// Tile `(col, row)` was dug before this client joined: `runs` is its difference from its file
    /// (`[skip, count, value…]` repeated over its samples, centimetres).
    pub fn dug(&mut self, col: u16, row: u16, runs: Vec<i32>) {
        self.dug.insert((col, row), runs);
    }

    /// A crater has just been dug.
    pub fn crater(&mut self, bowl: Bowl) {
        self.bowls.push(bowl);
    }

    /// Tile `(col, row)`'s ground is as its file has it again.
    pub fn healed(&mut self, col: u16, row: u16) {
        self.dug.remove(&(col, row));
        self.healed.insert((col, row), self.bowls.len());
    }

    /// The craters dug since tile `(col, row)`, whose own grid is `patch`, last healed, that reach it:
    /// where its ground is bare earth.
    pub fn scars(&self, col: u16, row: u16, patch: &Patch) -> Vec<Bowl> {
        let since = self.healed.get(&(col, row)).copied().unwrap_or(0);
        self.bowls[since.min(self.bowls.len())..].iter().filter(|bowl| patch.reached_by(bowl)).copied().collect()
    }

    /// The ground of tile `(col, row)`, whose own grid is `patch` and whose file has the heights
    /// `pristine` (centimetres), as craters have left it; `None` while it is as its file has it. No
    /// sample is more than `cap` centimetres under its file's.
    pub fn ground(&self, col: u16, row: u16, patch: &Patch, pristine: &[i32], cap: i32) -> Option<Vec<i32>> {
        let runs = self.dug.get(&(col, row));
        let bowls = self.scars(col, row, patch);
        if (runs.is_none() && bowls.is_empty()) || pristine.len() != patch.side * patch.side {
            return None;
        }
        let mut heights = pristine.to_vec();
        let mut at = 0;
        let mut runs = runs.map_or(&[][..], Vec::as_slice);
        while let [skip, count, rest @ ..] = runs {
            at += *skip as usize;
            let count = (*count as usize).min(rest.len());
            for (height, change) in heights.iter_mut().skip(at).zip(&rest[..count]) {
                *height += change;
            }
            at += count;
            runs = &rest[count..];
        }
        let mut moved = !self.dug.get(&(col, row)).is_none_or(Vec::is_empty);
        for bowl in &bowls {
            moved |= patch.dig(&mut heights, pristine, bowl, cap);
        }
        moved.then_some(heights)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crater_over_a_seam_dug_a_tile_at_a_time_leaves_the_ground_the_whole_worlds_dig_does() {
        // A world of two tiles of 5 samples a side, 100 cm apart, sharing the column at x = 400.
        let whole = Ground { origin: 0, cell: 100, side: 9, heights: (0..81).map(|at| 1000 + (at % 7) * 13).collect() };
        let bowl = Bowl { x: 410, z: 190, radius: 260, depth: 900 };
        let cap = 500;
        let mut dug = whole.clone();
        let pristine = whole.heights.clone();
        assert!(dug.dig(bowl.x, bowl.z, bowl.radius, bowl.depth, &pristine, cap).is_some());
        let mut dents = Dents::default();
        dents.crater(bowl);
        for col in 0..2u16 {
            let patch = Patch { x0: i32::from(col) * 400, z0: 0, cell: 100, side: 5 };
            let of = |ground: &Ground| -> Vec<i32> { (0..5).flat_map(|j| (0..5).map(move |i| (j, i))).map(|(j, i)| ground.heights[j * 9 + usize::from(col) * 4 + i]).collect() };
            let ground = dents.ground(col, 0, &patch, &of(&whole), cap).expect("the crater reaches both tiles");
            assert_eq!(ground, of(&dug));
            assert!(ground.iter().zip(of(&whole)).any(|(now, before)| before - now == cap), "the cap holds somewhere under so deep a bowl");
        }
    }

    #[test]
    fn a_tiles_ground_is_its_file_with_what_was_dug_before_and_since_until_it_heals() {
        let patch = Patch { x0: 0, z0: 0, cell: 100, side: 3 };
        let pristine = vec![500; 9];
        let mut dents = Dents::default();
        assert_eq!(dents.ground(0, 0, &patch, &pristine, 400), None);
        // Two samples changed before joining: the second and third.
        dents.dug(0, 0, vec![1, 2, -30, -40]);
        assert_eq!(dents.ground(0, 0, &patch, &pristine, 400), Some(vec![500, 470, 460, 500, 500, 500, 500, 500, 500]));
        assert_eq!(dents.ground(1, 0, &Patch { x0: 200, ..patch }, &pristine, 400), None, "another tile is as its file has it");
        dents.crater(Bowl { x: 100, z: 100, radius: 50, depth: 100 });
        assert_eq!(dents.ground(0, 0, &patch, &pristine, 400), Some(vec![500, 470, 460, 500, 400, 500, 500, 500, 500]));
        dents.healed(0, 0);
        assert_eq!(dents.ground(0, 0, &patch, &pristine, 400), None);
        dents.crater(Bowl { x: 0, z: 0, radius: 50, depth: 20 });
        assert_eq!(dents.ground(0, 0, &patch, &pristine, 400), Some(vec![480, 500, 500, 500, 500, 500, 500, 500, 500]));
    }

    fn ramp() -> Ground {
        // 3×3 samples 100 cm apart, height = 10 cm per cm of x: a plane sloping up towards +X.
        let heights = (0..3).flat_map(|_j| (0..3).map(|i| i * 100)).collect();
        Ground { origin: 0, cell: 100, side: 3, heights }
    }

    #[test]
    fn empty_ground_is_flat() {
        assert_eq!(Ground::default().height_at(5.0, -3.0), 0.0);
    }

    #[test]
    fn interpolates_a_plane_exactly_and_clamps() {
        let g = ramp();
        assert!((g.height_at(0.5, 0.3) - 0.5).abs() < 1e-5);
        assert!((g.height_at(1.25, 1.9) - 1.25).abs() < 1e-5);
        assert_eq!(g.height_at(-10.0, 0.0), 0.0);
        assert!((g.height_at(10.0, 0.0) - 2.0).abs() < 1e-5);
    }

    #[test]
    fn diagonal_runs_from_x0z1_to_x1z0() {
        // One cell with only the (x1, z1) corner raised: below the diagonal the plane is flat.
        let g = Ground { origin: 0, cell: 100, side: 2, heights: vec![0, 0, 0, 100] };
        assert_eq!(g.height_at(0.4, 0.4), 0.0);
        assert!((g.height_at(0.75, 0.75) - 0.5).abs() < 1e-5);
    }

    /// A bumpy 9 × 9 grid of 5 m cells starting at (0, 0). `terrain.spec.ts` builds the same one
    /// and checks `TERRAIN_FIXTURE` against its own sampler.
    pub fn bumpy() -> Ground {
        let heights = (0..9).flat_map(|j| (0..9).map(move |i| (i * 37 + j * 91) % 400 - 100)).collect();
        Ground { origin: 0, cell: 500, side: 9, heights }
    }

    /// `(x, z, height)` on `bumpy()`, metres; mirrored in `terrain.spec.ts`.
    pub const TERRAIN_FIXTURE: [(f32, f32, f32); 6] = [
        (3.3, 7.9, 0.682),
        (12.5, 12.5, 2.2),
        (0.0, 0.0, -1.0),
        (39.99, 20.01, 1.60108),
        (-5.0, 50.0, 2.28),
        (21.7, 33.3, 2.6664),
    ];

    #[test]
    fn sampler_matches_the_fixture_the_client_checks() {
        let g = bumpy();
        for (x, z, expected) in TERRAIN_FIXTURE {
            let h = g.height_at(x, z);
            assert!((h - expected).abs() < 1e-4, "({x}, {z}): {h} != {expected}");
        }
    }

    /// A 9 × 9 flat grid of 100 cm cells, 500 cm up, for the craters.
    fn flat_500() -> Ground {
        Ground { origin: 0, cell: 100, side: 9, heights: vec![500; 81] }
    }

    #[test]
    fn a_crater_is_deepest_in_the_middle_and_smooth_at_the_rim() {
        let mut g = flat_500();
        let changed = g.dig(400, 400, 300, 100, &[500; 81], 500).unwrap();
        assert_eq!(changed, (2, 2, 6, 6));
        assert_eq!(g.heights[4 * 9 + 4], 400);
        // One cell out: t = (1 - 1/9)^2 = 0.790..., so 79 cm.
        assert_eq!(g.heights[4 * 9 + 5], 500 - 79);
        // On the rim nothing moves.
        assert_eq!(g.heights[4 * 9 + 7], 500);
        assert_eq!(g.heights[0], 500);
    }

    #[test]
    fn a_crater_stops_at_the_floor_and_leaves_lower_ground_alone() {
        let mut g = flat_500();
        g.dig(400, 400, 300, 1000, &[500; 81], 50);
        assert_eq!(g.heights[4 * 9 + 4], 450);
        g.heights[0] = 100;
        g.dig(0, 0, 150, 100, &[500; 81], 50);
        assert_eq!(g.heights[0], 100);
    }

    #[test]
    fn a_crater_with_nothing_to_dig_changes_nothing() {
        assert_eq!(Ground::default().dig(0, 0, 300, 100, &[], 500), None);
        let mut g = flat_500();
        assert_eq!(g.dig(400, 400, 0, 100, &[500; 81], 500), None);
        assert_eq!(g.dig(400, 400, 300, 0, &[500; 81], 500), None);
    }

    /// `(x, z, radius, depth)` craters dug in order into `flat_500()`; `terrain.spec.ts` digs the same
    /// ones and checks the samples in `CRATER_FIXTURE`.
    pub const CRATERS: [(i32, i32, i32, i32); 4] = [(400, 400, 300, 100), (450, 380, 250, 60), (-50, 800, 400, 90), (420, 400, 300, 100)];

    /// `(index, centimetres)` of `flat_500()` after `CRATERS`; mirrored in `terrain.spec.ts`.
    pub const CRATER_FIXTURE: [(usize, i32); 8] = [(0, 500), (40, 368), (41, 387), (31, 396), (72, 413), (63, 424), (73, 434), (50, 413)];

    #[test]
    fn stacked_craters_match_the_fixture_the_client_checks() {
        let mut g = flat_500();
        for (x, z, radius, depth) in CRATERS {
            g.dig(x, z, radius, depth, &[500; 81], 500);
        }
        for (at, expected) in CRATER_FIXTURE {
            assert_eq!(g.heights[at], expected, "sample {at}");
        }
    }

    #[test]
    fn craters_on_one_place_come_to_half_as_deep_again_as_one_and_leave_no_steep_sides() {
        let mut g = Ground { origin: 0, cell: 100, side: 21, heights: vec![500; 441] };
        let pristine = g.heights.clone();
        let steepest = |g: &Ground| (0..441usize).filter(|at| at % 21 > 0).map(|at| (g.heights[at] - g.heights[at - 1]).abs()).max().unwrap();
        g.dig(1000, 1000, 880, 70, &pristine, 150);
        let one = steepest(&g);
        for _ in 0..20 {
            g.dig(1000, 1000, 880, 70, &pristine, 150);
        }
        assert!((500 - 105..=500 - 100).contains(&g.heights[10 * 21 + 10]), "{}", g.heights[10 * 21 + 10]);
        assert!(steepest(&g) <= one * 3 / 2 + 2, "{} against {one}", steepest(&g));
        // A smaller one in the bottom of it moves nothing.
        assert_eq!(g.dig(1000, 1000, 200, 20, &pristine, 150), None);
    }

    #[test]
    fn blocks_cut_out_a_tile() {
        let g = ramp();
        assert_eq!(g.block(1, 1, 2), vec![100, 200, 100, 200]);
    }
}
