//! The ground under a tile's ribbons, sampled once a node and read between: `GroundShade` in
//! `client/src/render/shade.ts`, which it replaced, to the bit. Every vertex of a road needs the
//! ground's height, normal and ring mean; worked out where first needed, on the ground's own nodes and a
//! coarser lattice of means, about a dozen height samples a vertex become one.

use crate::relief::ring_mean;

/// How far past a tile's border the grids reach, metres: wider than any road and its round ends.
const SHADE_MARGIN: f64 = 16.0;
/// Spacing of the lattice of ring means, metres: they change over the ring's radius, not over a cell.
const MEAN_STEP: f64 = 3.0;

/// What a ribbon lies on: a height, a normal and a ring mean anywhere.
pub trait Surface {
    fn height(&mut self, x: f64, z: f64) -> f64;
    fn normal(&mut self, x: f64, z: f64) -> [f64; 3];
    fn mean(&mut self, x: f64, z: f64) -> f64;
}

/// `normalAt`'s four heights made a unit normal, `step` metres apart.
fn unit_normal(east: f64, west: f64, south: f64, north: f64, step: f64) -> [f64; 3] {
    let dx = (east - west) / (2.0 * step);
    let dz = (south - north) / (2.0 * step);
    let inv = 1.0 / (dx * dx + 1.0 + dz * dz).sqrt();
    [-dx * inv, inv, -dz * inv]
}

/// The unit normal at `(x, z)` from central differences `step` metres apart.
fn normal_at(sample: &dyn Fn(f64, f64) -> f64, x: f64, z: f64, step: f64) -> [f64; 3] {
    unit_normal(sample(x + step, z), sample(x - step, z), sample(x, z + step), sample(x, z - step), step)
}

/// The tile's ground for its ribbons, and past its edge into the neighbours.
pub struct GroundShade<'a> {
    sample: &'a dyn Fn(f64, f64) -> f64,
    step: f64,
    x0: f64,
    z0: f64,
    nodes: i64,
    lattice: i64,
    /// The height at each node, NaN until worked out.
    heights: Vec<f32>,
    /// `nx, ny, nz` a node, NaN until worked out.
    normals: Vec<f32>,
    /// A ring mean a lattice point, NaN until worked out.
    means: Vec<f32>,
}

impl<'a> GroundShade<'a> {
    /// The ground `sample` gives, read on nodes `step` metres apart over `border` (`[x0, z0, x1, z1]`)
    /// and `SHADE_MARGIN` past it.
    pub fn new(sample: &'a dyn Fn(f64, f64) -> f64, step: f64, border: [f64; 4]) -> Self {
        // A whole number of steps, so the nodes are the ground's own and `normal_at`'s samples are nodes too.
        let margin = (SHADE_MARGIN / step).ceil() * step;
        let span = (border[2] - border[0]).max(border[3] - border[1]) + 2.0 * margin;
        let nodes = (span / step).ceil() as i64 + 1;
        let lattice = (span / MEAN_STEP).ceil() as i64 + 1;
        Self {
            sample,
            step,
            x0: border[0] - margin,
            z0: border[1] - margin,
            nodes,
            lattice,
            heights: vec![f32::NAN; (nodes * nodes) as usize],
            normals: vec![f32::NAN; (nodes * nodes * 3) as usize],
            means: vec![f32::NAN; (lattice * lattice) as usize],
        }
    }

    // The first look at a node or a lattice point gives the value worked out, and every later one the
    // `f32` kept: the TypeScript's `this.means[at] = mean = ringMean(...)` did, and a mean is no `f32`.
    fn height_at(&mut self, i: i64, j: i64) -> f64 {
        let at = (j * self.nodes + i) as usize;
        if self.heights[at].is_nan() {
            let height = (self.sample)(self.x0 + i as f64 * self.step, self.z0 + j as f64 * self.step);
            self.heights[at] = height as f32;
            return height;
        }
        f64::from(self.heights[at])
    }

    fn mean_at(&mut self, i: i64, j: i64) -> f64 {
        let at = (j * self.lattice + i) as usize;
        if self.means[at].is_nan() {
            let mean = ring_mean(self.sample, self.x0 + i as f64 * MEAN_STEP, self.z0 + j as f64 * MEAN_STEP);
            self.means[at] = mean as f32;
            return mean;
        }
        f64::from(self.means[at])
    }

    /// Where node `(i, j)`'s normal is in `normals`, worked out first if need be.
    fn node(&mut self, i: i64, j: i64) -> usize {
        let at = ((j * self.nodes + i) * 3) as usize;
        if self.normals[at].is_nan() {
            let last = self.nodes - 1;
            let normal = if i > 0 && j > 0 && i < last && j < last {
                let (east, west, south, north) = (self.height_at(i + 1, j), self.height_at(i - 1, j), self.height_at(i, j + 1), self.height_at(i, j - 1));
                unit_normal(east, west, south, north, self.step)
            } else {
                normal_at(self.sample, self.x0 + i as f64 * self.step, self.z0 + j as f64 * self.step, self.step)
            };
            for (k, value) in normal.into_iter().enumerate() {
                self.normals[at + k] = value as f32;
            }
        }
        at
    }
}

impl Surface for GroundShade<'_> {
    /// The ground's height at `(x, z)` on the collider's triangles, from the nodes' heights.
    fn height(&mut self, x: f64, z: f64) -> f64 {
        let gx = (x - self.x0) / self.step;
        let gz = (z - self.z0) / self.step;
        let (i, j) = (gx.floor(), gz.floor());
        if i < 0.0 || j < 0.0 || i >= (self.nodes - 1) as f64 || j >= (self.nodes - 1) as f64 {
            return (self.sample)(x, z);
        }
        let (fx, fz) = (gx - i, gz - j);
        let (i, j) = (i as i64, j as i64);
        if fx + fz <= 1.0 {
            let h00 = self.height_at(i, j);
            let h10 = self.height_at(i + 1, j);
            let h01 = self.height_at(i, j + 1);
            return h00 + fx * (h10 - h00) + fz * (h01 - h00);
        }
        let h11 = self.height_at(i + 1, j + 1);
        let h01 = self.height_at(i, j + 1);
        let h10 = self.height_at(i + 1, j);
        h11 + (1.0 - fx) * (h01 - h11) + (1.0 - fz) * (h10 - h11)
    }

    fn normal(&mut self, x: f64, z: f64) -> [f64; 3] {
        let gx = (x - self.x0) / self.step;
        let gz = (z - self.z0) / self.step;
        let (i, j) = (gx.floor(), gz.floor());
        if i < 0.0 || j < 0.0 || i >= (self.nodes - 1) as f64 || j >= (self.nodes - 1) as f64 {
            return normal_at(self.sample, x, z, self.step);
        }
        let (u, v) = (gx - i, gz - j);
        let (i, j) = (i as i64, j as i64);
        let (a, b, c, d) = (self.node(i, j), self.node(i + 1, j), self.node(i, j + 1), self.node(i + 1, j + 1));
        let n = &self.normals;
        let mix = |k: usize| (f64::from(n[a + k]) * (1.0 - u) + f64::from(n[b + k]) * u) * (1.0 - v) + (f64::from(n[c + k]) * (1.0 - u) + f64::from(n[d + k]) * u) * v;
        let (nx, ny, nz) = (mix(0), mix(1), mix(2));
        let inv = 1.0 / (nx * nx + ny * ny + nz * nz).sqrt();
        [nx * inv, ny * inv, nz * inv]
    }

    fn mean(&mut self, x: f64, z: f64) -> f64 {
        let gx = (x - self.x0) / MEAN_STEP;
        let gz = (z - self.z0) / MEAN_STEP;
        let (i, j) = (gx.floor(), gz.floor());
        if i < 0.0 || j < 0.0 || i >= (self.lattice - 1) as f64 || j >= (self.lattice - 1) as f64 {
            return ring_mean(self.sample, x, z);
        }
        let (u, v) = (gx - i, gz - j);
        let (i, j) = (i as i64, j as i64);
        let (m00, m10, m01, m11) = (self.mean_at(i, j), self.mean_at(i + 1, j), self.mean_at(i, j + 1), self.mean_at(i + 1, j + 1));
        (m00 * (1.0 - u) + m10 * u) * (1.0 - v) + (m01 * (1.0 - u) + m11 * u) * v
    }
}
