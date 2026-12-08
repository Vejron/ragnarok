//! A tile's ground as a simplified mesh (RTIN, as Mapbox's Martini), with UVs over the tile and a
//! skirt under every edge. Ported from `client/src/render/terrainmesh.ts`, which it replaced, to the
//! bit: the arithmetic is the JavaScript's, in `f64`, rounded to `f32` where it stored into a
//! `Float32Array`.

use crate::{js_hypot3, js_round};
use std::collections::HashMap;

/// The vertical error the drawn terrain may have against the heights, metres, by level of detail (0
/// nearest). Physics keeps every sample; the mesh drops those it can do without. The last is the far
/// ground, deep in the fog, where roads, houses and trees standing on the true heights are still drawn,
/// so no coarser than a metre.
pub const TERRAIN_LOD_ERRORS: [f64; 4] = [0.04, 0.15, 0.5, 1.0];

/// Depth of the skirt hung under every tile edge, metres, or twice the tile's own error where that is
/// coarser (the far ground, and the Quest engine's beyond it). Neighbours simplified to different levels can part along their seam by up
/// to both their errors; the skirt fills that gap.
const SKIRT_DEPTH: f64 = 2.0 * TERRAIN_LOD_ERRORS[2];

/// One tile's ground: `side` samples a side, `cell` metres apart, row-major with rows along +Z, the
/// first at `(x0, z0)`, metres.
#[derive(Clone, Copy, Debug)]
pub struct Ground<'a> {
    pub x0: f64,
    pub z0: f64,
    pub cell: f64,
    pub side: usize,
    pub heights: &'a [f32],
}

/// A terrain mesh: positions, normals and UVs per vertex, and triangles counter-clockwise from above.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TerrainMesh {
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub uvs: Vec<f32>,
    pub indices: Vec<u32>,
}

/// A tile's grid carried on to `2^k + 1` samples a side, with how far its surface strays at each split.
pub struct TerrainErrors {
    pub side: usize,
    pub heights: Vec<f32>,
    /// How far the surface strays, metres, if the triangle split at each sample is left whole: the most
    /// any sample under it sits off its plane, or under its children.
    pub errors: Vec<f32>,
}

/// The corners `(ax, ay, bx, by)` of every triangle of the RTIN hierarchy of a grid `side` samples
/// a side. Triangle `i` has its right angle at `c` and its hypotenuse `a`–`b`; triangles 0 and 1 are
/// the two halves, and the children of `i` are `2i + 2` and `2i + 3`, down to (not including) the
/// smallest triangles.
fn hierarchy(side: usize) -> Vec<u16> {
    let size = (side - 1) as i64;
    let count = (size * size * 2 - 2).max(0) as usize;
    let mut coords = vec![0u16; count * 4];
    for i in 0..count {
        let mut id = i + 2;
        let (mut ax, mut ay, mut bx, mut by, mut cx, mut cy) = (0i64, 0i64, 0i64, 0i64, 0i64, 0i64);
        if id & 1 == 1 {
            bx = size;
            by = size;
            cx = size;
        } else {
            ax = size;
            ay = size;
            cy = size;
        }
        loop {
            id >>= 1;
            if id <= 1 {
                break;
            }
            let mx = (ax + bx) >> 1;
            let my = (ay + by) >> 1;
            if id & 1 == 1 {
                (bx, by, ax, ay) = (ax, ay, cx, cy);
            } else {
                (ax, ay, bx, by) = (bx, by, cx, cy);
            }
            (cx, cy) = (mx, my);
        }
        coords[i * 4] = ax as u16;
        coords[i * 4 + 1] = ay as u16;
        coords[i * 4 + 2] = bx as u16;
        coords[i * 4 + 3] = by as u16;
    }
    coords
}

/// `ground`'s grid carried on past its far edges to the next `2^k + 1` samples a side, at the slope
/// it had there, so a triangle across the edge bends as little as it can.
fn padded(ground: &Ground) -> (usize, Vec<f32>) {
    let side = ground.side;
    let mut size = 2;
    while size < side - 1 {
        size *= 2;
    }
    let p = size + 1;
    if p == side {
        return (side, ground.heights.to_vec());
    }
    let last = side - 1;
    let at = |column: usize, row: usize| f64::from(ground.heights[row * side + column]);
    let mut out = vec![0f32; p * p];
    for row in 0..p {
        for column in 0..p {
            let (c, r) = (column.min(last), row.min(last));
            let mut height = at(c, r);
            if column > last && last > 0 {
                height += (column - last) as f64 * (at(last, r) - at(last - 1, r));
            }
            if row > last && last > 0 {
                height += (row - last) as f64 * (at(c, last) - at(c, last - 1));
            }
            out[row * p + column] = height as f32;
        }
    }
    (p, out)
}

/// `ground`'s padded grid and the error at each split, which `terrain_mesh` simplifies by.
pub fn terrain_errors(ground: &Ground) -> TerrainErrors {
    let (p, heights) = padded(ground);
    let coords = hierarchy(p);
    let count = coords.len() / 4;
    // The hierarchy stops above the smallest triangles (legs one sample long), which are never split:
    // the last `(p - 1)²` triangles in it have only those as children.
    let parents = count as i64 - ((p - 1) * (p - 1)) as i64;
    let mut errors = vec![0f32; p * p];
    let h = |x: i64, y: i64| f64::from(heights[y as usize * p + x as usize]);
    for i in (0..count).rev() {
        let k = i * 4;
        let (ax, ay, bx, by) = (i64::from(coords[k]), i64::from(coords[k + 1]), i64::from(coords[k + 2]), i64::from(coords[k + 3]));
        let mx = (ax + bx) >> 1;
        let my = (ay + by) >> 1;
        let cx = mx + my - ay;
        let cy = my + ax - mx;
        let (ha, hb, hc) = (h(ax, ay), h(bx, by), h(cx, cy));
        let det_int = (bx - ax) * (cy - ay) - (cx - ax) * (by - ay);
        let det = det_int as f64;
        // The legs are powers of two long, so `det` is a power of two and the weights below are exact:
        // whether a sample is inside is decided in integers, and only those inside are divided.
        let sign = det_int.signum();
        let mut error = f64::from(errors[my as usize * p + mx as usize]);
        for y in ay.min(by).min(cy)..=ay.max(by).max(cy) {
            for x in ax.min(bx).min(cx)..=ax.max(bx).max(cx) {
                let nb = (x - ax) * (cy - ay) - (cx - ax) * (y - ay);
                let nc = (bx - ax) * (y - ay) - (x - ax) * (by - ay);
                if nb * sign < 0 || nc * sign < 0 || (nb + nc) * sign > det_int * sign {
                    continue;
                }
                let (wb, wc) = (nb as f64 / det, nc as f64 / det);
                let off = (ha + wb * (hb - ha) + wc * (hc - ha) - h(x, y)).abs();
                if off > error {
                    error = off;
                }
            }
        }
        if (i as i64) < parents {
            let left = f64::from(errors[((ay + cy) >> 1) as usize * p + ((ax + cx) >> 1) as usize]);
            let right = f64::from(errors[((by + cy) >> 1) as usize * p + ((bx + cx) >> 1) as usize]);
            error = error.max(left).max(right);
        }
        errors[my as usize * p + mx as usize] = error as f32;
    }
    TerrainErrors { side: p, heights, errors }
}

/// Builds a mesh: the vertices made so far, by grid place, and the triangles.
struct Builder<'a> {
    p: usize,
    /// The tile's far edge, in samples: the grid past it is only there to make RTIN's size.
    edge: f64,
    max: i64,
    max_error: f64,
    errors: &'a [f32],
    heights: &'a [f32],
    xs: Vec<f64>,
    ys: Vec<f64>,
    hs: Vec<f64>,
    /// The vertex each sample became, plus one; 0 for samples not used.
    slot: Vec<u32>,
    /// Vertices made where triangles cross the far edges, by place.
    cuts: HashMap<i64, usize>,
    triangles: Vec<usize>,
}

impl Builder<'_> {
    fn sample(&mut self, x: i64, y: i64) -> usize {
        let at = y as usize * self.p + x as usize;
        if self.slot[at] == 0 {
            self.xs.push(x as f64);
            self.ys.push(y as f64);
            self.hs.push(f64::from(self.heights[at]));
            self.slot[at] = self.xs.len() as u32;
        }
        self.slot[at] as usize - 1
    }

    fn coord(&self, v: usize, axis: usize) -> f64 {
        if axis == 0 { self.xs[v] } else { self.ys[v] }
    }

    /// Where the side `i`–`j` of a triangle crosses the far edge across `axis`: the same vertex from
    /// either triangle on that side.
    fn crossing(&mut self, i: usize, j: usize, axis: usize) -> usize {
        if self.coord(i, axis) == self.edge {
            return i;
        }
        if self.coord(j, axis) == self.edge {
            return j;
        }
        let (a, b) = if i < j { (i, j) } else { (j, i) };
        let t = (self.edge - self.coord(a, axis)) / (self.coord(b, axis) - self.coord(a, axis));
        let x = if axis == 0 { self.edge } else { self.xs[a] + t * (self.xs[b] - self.xs[a]) };
        let y = if axis == 1 { self.edge } else { self.ys[a] + t * (self.ys[b] - self.ys[a]) };
        let key = js_round(x * 4096.0) as i64 * 4_194_304 + js_round(y * 4096.0) as i64;
        if let Some(&v) = self.cuts.get(&key) {
            return v;
        }
        let v = self.xs.len();
        self.xs.push(x);
        self.ys.push(y);
        self.hs.push(self.hs[a] + t * (self.hs[b] - self.hs[a]));
        self.cuts.insert(key, v);
        v
    }

    /// The part of convex polygon `polygon` (vertices, counter-clockwise from above) on the tile's
    /// side of the far edge across `axis`.
    fn clip(&mut self, polygon: &[usize], axis: usize) -> Vec<usize> {
        let mut out: Vec<usize> = Vec::new();
        let add = |out: &mut Vec<usize>, v: usize| {
            if out.last() != Some(&v) && out.first() != Some(&v) {
                out.push(v);
            }
        };
        for k in 0..polygon.len() {
            let (current, next) = (polygon[k], polygon[(k + 1) % polygon.len()]);
            let inside = self.coord(current, axis) <= self.edge;
            if inside {
                add(&mut out, current);
            }
            if inside != (self.coord(next, axis) <= self.edge) {
                let v = self.crossing(current, next, axis);
                add(&mut out, v);
            }
        }
        out
    }

    fn visit(&mut self, ax: i64, ay: i64, bx: i64, by: i64, cx: i64, cy: i64) {
        let edge = self.edge;
        let past = (edge as i64) < self.max;
        // Wholly past the far edge: nothing of it is drawn.
        if ax.min(bx).min(cx) as f64 >= edge && past {
            return;
        }
        if ay.min(by).min(cy) as f64 >= edge && past {
            return;
        }
        let mx = (ax + bx) >> 1;
        let my = (ay + by) >> 1;
        if (ax - cx).abs() + (ay - cy).abs() > 1 && f64::from(self.errors[my as usize * self.p + mx as usize]) > self.max_error {
            self.visit(cx, cy, ax, ay, mx, my);
            self.visit(bx, by, cx, cy, mx, my);
        } else if ax.max(bx).max(cx) as f64 <= edge && ay.max(by).max(cy) as f64 <= edge {
            // Counter-clockwise seen from above (+Y), so the faces point up.
            let (a, b, c) = (self.sample(ax, ay), self.sample(bx, by), self.sample(cx, cy));
            self.triangles.extend([a, b, c]);
        } else {
            let corners = [self.sample(ax, ay), self.sample(bx, by), self.sample(cx, cy)];
            let across = self.clip(&corners, 0);
            let polygon = self.clip(&across, 1);
            for k in 1..polygon.len().saturating_sub(1) {
                self.triangles.extend([polygon[0], polygon[k], polygon[k + 1]]);
            }
        }
    }
}

/// One tile's terrain as indexed triangles, in world coordinates, with UVs running 0..1 over the tile
/// for its cover texture and relief map.
///
/// The grid is simplified: split into right triangles, each halved only where some sample under it is
/// more than `max_error` metres off its plane, so flat streets and lawns take a few big triangles and
/// banks and ditches keep theirs. RTIN wants `2^k + 1` samples a side; any other grid is carried on
/// past its far edges to the next such size (`terrain_errors`) and the triangles are cut back to the
/// tile. Each edge hangs a skirt, since a neighbour simplified otherwise does not meet it exactly.
pub fn terrain_mesh(ground: &Ground, max_error: f64, errors: &TerrainErrors) -> TerrainMesh {
    let p = errors.side;
    let edge_samples = ground.side - 1;
    let mut builder = Builder {
        p,
        edge: edge_samples as f64,
        max: (p - 1) as i64,
        max_error,
        errors: &errors.errors,
        heights: &errors.heights,
        xs: Vec::new(),
        ys: Vec::new(),
        hs: Vec::new(),
        slot: vec![0; p * p],
        cuts: HashMap::new(),
        triangles: Vec::new(),
    };
    let max = builder.max;
    builder.visit(0, 0, max, max, max, 0);
    builder.visit(max, max, 0, 0, 0, max);
    let Builder { xs, ys, hs, mut triangles, .. } = builder;
    let edge = edge_samples as f64;

    // Only the vertices the triangles use: a triangle cut back can leave corners past the edge.
    let mut used = vec![-1i64; xs.len()];
    let mut order: Vec<usize> = Vec::new();
    for vertex in triangles.iter_mut() {
        let v = *vertex;
        if used[v] == -1 {
            order.push(v);
            used[v] = (order.len() - 1) as i64;
        }
        *vertex = used[v] as usize;
    }
    // Skirts: each edge walked with the tile on its left, so the wall hung under it faces out.
    let mut hung: Vec<usize> = Vec::new();
    let surface = order.len();
    let mut skirt = |on: &dyn Fn(usize) -> bool, along: &dyn Fn(usize) -> f64, order: &mut Vec<usize>, triangles: &mut Vec<usize>| {
        let mut line: Vec<usize> = (0..surface).filter(|&v| on(order[v])).collect();
        line.sort_by(|&a, &b| along(order[a]).partial_cmp(&along(order[b])).expect("no NaN on an edge"));
        let below: Vec<usize> = line
            .iter()
            .map(|&v| {
                order.push(order[v]);
                order.len() - 1
            })
            .collect();
        for i in 0..line.len().saturating_sub(1) {
            triangles.extend([line[i], line[i + 1], below[i + 1], line[i], below[i + 1], below[i]]);
        }
        hung.extend(below);
    };
    skirt(&|v| ys[v] == 0.0, &|v| xs[v], &mut order, &mut triangles); // z0, facing -z
    skirt(&|v| xs[v] == edge, &|v| ys[v], &mut order, &mut triangles); // x1, facing +x
    skirt(&|v| ys[v] == edge, &|v| -xs[v], &mut order, &mut triangles); // z1, facing +z
    skirt(&|v| xs[v] == 0.0, &|v| -ys[v], &mut order, &mut triangles); // x0, facing -x

    let count = order.len();
    let mut positions = vec![0f32; count * 3];
    let mut normals = vec![0f32; count * 3];
    let mut uvs = vec![0f32; count * 2];
    let heights = &errors.heights;
    let h = |column: i64, row: i64| f64::from(heights[row.clamp(0, edge_samples as i64) as usize * p + column.clamp(0, edge_samples as i64) as usize]);
    let cell = ground.cell;
    for (i, &v) in order.iter().enumerate() {
        let (x, y) = (xs[v], ys[v]);
        positions[i * 3] = (ground.x0 + x * cell) as f32;
        positions[i * 3 + 1] = hs[v] as f32;
        positions[i * 3 + 2] = (ground.z0 + y * cell) as f32;
        // The relief map shades the surface; these are its rough shape, for anything that reads it.
        let (column, row) = (js_round(x) as i64, js_round(y) as i64);
        let dx = (h(column + 1, row) - h(column - 1, row)) / (2.0 * cell);
        let dz = (h(column, row + 1) - h(column, row - 1)) / (2.0 * cell);
        let inv = 1.0 / js_hypot3(dx, 1.0, dz);
        normals[i * 3] = (-dx * inv) as f32;
        normals[i * 3 + 1] = inv as f32;
        normals[i * 3 + 2] = (-dz * inv) as f32;
        uvs[i * 2] = (x / edge) as f32;
        uvs[i * 2 + 1] = (y / edge) as f32;
    }
    let skirt = SKIRT_DEPTH.max(2.0 * max_error);
    for vertex in hung {
        positions[vertex * 3 + 1] = (f64::from(positions[vertex * 3 + 1]) - skirt) as f32;
    }
    TerrainMesh { positions, normals, uvs, indices: triangles.into_iter().map(|v| v as u32).collect() }
}

#[cfg(test)]
mod tests;
