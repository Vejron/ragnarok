//! A tile's relief map: an object-space normal map with the baked tone in alpha, which shades the
//! terrain. Ported from `reliefPixels` in `client/src/render/terrainmesh.ts` and its helpers in
//! `shade.ts` and `sim/terrain.ts`, which it replaced, to the bit: the JavaScript's `f64` arithmetic,
//! `Math.fround` where it rounded to `f32`, and its constants as V8 worked them out.

use crate::{js_hypot3, js_round};

/// Units per unit of slope in a tile's `detail` slope map (`DETAIL_SLOPE_SCALE` in `crates/shared`).
const DETAIL_SLOPE_SCALE: f64 = 63.5;
/// Distance to the ring of samples the cavity term compares against, metres.
const CAVITY_RADIUS: f64 = 6.0;
/// Spacing of the ring means the tone is interpolated from, metres: the ring is smooth.
const RING_STEP: f64 = 3.0;
/// Direction the baked light comes from: the sun's azimuth, lower than the sun so slopes read. As V8
/// worked out `[70, 55] / hypot(70, 55) * cos(25°)` and `sin(25°)`, whose last bits another `cos` may not give.
const LIGHT: [f64; 3] = [f64::from_bits(0x3fe6_cdff_e4b8_a7ec), f64::from_bits(0x3fdb_0c2d_7737_9853), f64::from_bits(0x3fe1_eaff_ea91_1639)];
const FLAT_LIGHT: f64 = LIGHT[1];

/// One tile's ground: `side` × `side` heights `cell` metres apart, row-major with rows along +Z, the
/// first at `(x0, z0)`, metres.
#[derive(Clone, Copy, Debug)]
pub struct Ground<'a> {
    pub x0: f64,
    pub z0: f64,
    pub cell: f64,
    pub side: usize,
    pub heights: &'a [f32],
}

fn fround(value: f64) -> f64 {
    f64::from(value as f32)
}

/// The height of `ground` under `(x, z)`, on the triangles the collider has: each cell split from its
/// `(x0, z1)` corner to its `(x1, z0)` corner, rounded to `f32` where the server's simulation is.
pub fn height_in(ground: &Ground, x: f64, z: f64) -> f64 {
    let last = (ground.side - 1) as f64;
    let gx = fround((x - ground.x0) / ground.cell).clamp(0.0, last);
    let gz = fround((z - ground.z0) / ground.cell).clamp(0.0, last);
    let i = gx.floor().min(last - 1.0);
    let j = gz.floor().min(last - 1.0);
    let fx = fround(gx - i);
    let fz = fround(gz - j);
    let at = |row: f64, column: f64| f64::from(ground.heights[row as usize * ground.side + column as usize]);
    let (h00, h10, h01, h11) = (at(j, i), at(j + 1.0, i), at(j, i + 1.0), at(j + 1.0, i + 1.0));
    if fx + fz <= 1.0 {
        fround(h00 + fround(fx * fround(h01 - h00)) + fround(fz * fround(h10 - h00)))
    } else {
        fround(h11 + fround(fround(1.0 - fx) * fround(h10 - h11)) + fround(fround(1.0 - fz) * fround(h01 - h11)))
    }
}

/// The grounds round a tile, as the client's `Terrain` holds them: by `(col, row)` on the world's grid
/// of tiles `tile_size` metres across, `half_extent` metres from the middle to an edge.
pub struct Around<'a> {
    pub half_extent: f64,
    pub tile_size: f64,
    pub grounds: Vec<((i64, i64), Ground<'a>)>,
}

impl Around<'_> {
    /// The ground's height under `(x, z)`, or `None` where its tile is not held.
    fn sample(&self, x: f64, z: f64) -> Option<f64> {
        let grid = (((2.0 * self.half_extent) / self.tile_size).ceil()).max(1.0);
        let cell = |v: f64| ((v + self.half_extent) / self.tile_size).floor().clamp(0.0, grid - 1.0) as i64;
        let key = (cell(x), cell(z));
        self.grounds.iter().find(|(at, _)| *at == key).map(|(_, ground)| height_in(ground, x, z))
    }
}

/// The height of `ground`, carrying on into the neighbours from `around` past its edge, and clamped
/// to its edge where no neighbour is held.
pub(crate) fn sampler<'a>(ground: &'a Ground<'a>, around: Option<&'a Around<'a>>) -> impl Fn(f64, f64) -> f64 + 'a {
    let x1 = ground.x0 + (ground.side - 1) as f64 * ground.cell;
    let z1 = ground.z0 + (ground.side - 1) as f64 * ground.cell;
    move |x, z| {
        if x >= ground.x0 && x <= x1 && z >= ground.z0 && z <= z1 {
            return height_in(ground, x, z);
        }
        around.and_then(|around| around.sample(x, z)).unwrap_or_else(|| height_in(ground, x, z))
    }
}

/// The mean height on a ring `CAVITY_RADIUS` round `(x, z)`, which `tone_of` compares the ground with.
pub(crate) fn ring_mean(height: &dyn Fn(f64, f64) -> f64, x: f64, z: f64) -> f64 {
    let r = CAVITY_RADIUS;
    let d = r * std::f64::consts::FRAC_1_SQRT_2;
    (height(x + r, z) + height(x - r, z) + height(x, z + r) + height(x, z - r) + height(x + d, z + d) + height(x - d, z + d) + height(x + d, z - d) + height(x - d, z - d)) / 8.0
}

fn smooth(low: f64, high: f64, v: f64) -> f64 {
    let t = ((v - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A brightness multiplier baked into the terrain: hillshade from a low light, darker on steep ground
/// and in hollows, brighter on rises.
pub(crate) fn tone_of(normal: [f64; 3], height: f64, mean: f64) -> f64 {
    let [nx, ny, nz] = normal;
    let shade = 1.0 + 0.8 * (nx * LIGHT[0] + ny * LIGHT[1] + nz * LIGHT[2] - FLAT_LIGHT);
    let steep = 1.0 - 0.3 * smooth(0.002, 0.2, 1.0 - ny);
    let cavity = 1.0 + ((height - mean) * 0.05).clamp(-0.18, 0.08);
    (shade * steep * cavity).clamp(0.55, 1.2)
}

/// The texels a side of `ground`'s relief map: one a cell, or one a slope sample where `detail` is a
/// finer slope map (two numbers a sample).
pub fn relief_side(ground: &Ground, detail: &[i8]) -> usize {
    slopes(ground, detail).map_or(ground.side - 1, |(n, _)| n)
}

fn slopes<'a>(ground: &Ground, detail: &'a [i8]) -> Option<(usize, &'a [i8])> {
    if detail.is_empty() {
        return None;
    }
    let fine = js_round((detail.len() as f64 / 2.0).sqrt()) as usize;
    (fine > ground.side - 1 && fine * fine * 2 == detail.len()).then_some((fine, detail))
}

/// The tile's shading, RGBA8, `relief_side` texels a side, rows from `z0`: the object-space normal at
/// half scale in RGB and the tone (`tone_of`) halved in alpha. Texel `k` of a row covers `[k, k + 1]`
/// of the texels over the tile. The tone looks `CAVITY_RADIUS` past the edge, into `around`: when a
/// neighbour arrives, pass the tile's map as `previous` and only the texels that near the edge are
/// worked out again.
pub fn relief_pixels(ground: &Ground, around: Option<&Around>, detail: &[i8], previous: Option<&[u8]>) -> Vec<u8> {
    let (x0, z0, cell, side, heights) = (ground.x0, ground.z0, ground.cell, ground.side, ground.heights);
    let size = cell * (side - 1) as f64;
    let slopes = slopes(ground, detail);
    let n = slopes.map_or(side - 1, |(fine, _)| fine);
    let texel = size / n as f64;
    let height = sampler(ground, around);
    let reuse = previous.filter(|previous| previous.len() == n * n * 4);
    let mut data = reuse.map_or_else(|| vec![0u8; n * n * 4], <[u8]>::to_vec);
    // Texels this near the edge have a tone that sees past it: every texel, for a new map.
    let band = if reuse.is_some() { (CAVITY_RADIUS / texel).ceil() as i64 + 1 } else { n as i64 };
    let ni = n as i64;
    let near = |i: i64, j: i64| i < band || i >= ni - band || j < band || j >= ni - band;

    // The ring means on a coarser lattice of texels, every `step`th and the last.
    let step = js_round(RING_STEP / texel).max(1.0) as i64;
    let lattice = ((ni - 1) as f64 / step as f64).ceil() as i64 + 1;
    let at = |c: i64| (c * step).min(ni - 1);
    let mut means = vec![0f32; (lattice * lattice) as usize];
    for cj in 0..lattice {
        for ci in 0..lattice {
            // Only where a texel worked out below reads it: one between this and the next lattice point.
            let (i, j) = (at(ci), at(cj));
            if !near(at(ci - 1).max(0), at(cj - 1).max(0)) && !near(at(ci + 1), at(cj + 1)) {
                continue;
            }
            means[(cj * lattice + ci) as usize] = ring_mean(&height, x0 + (i as f64 + 0.5) * texel, z0 + (j as f64 + 0.5) * texel) as f32;
        }
    }
    let mean = |k: i64| f64::from(means[k as usize]);
    let mean_at = |i: i64, j: i64| {
        let ci = ((i as f64 / step as f64).floor() as i64).min(lattice - 2);
        let cj = ((j as f64 / step as f64).floor() as i64).min(lattice - 2);
        if lattice < 2 {
            return mean(0);
        }
        let u = (i - at(ci)) as f64 / (at(ci + 1) - at(ci)) as f64;
        let v = (j - at(cj)) as f64 / (at(cj + 1) - at(cj)) as f64;
        let top = mean(cj * lattice + ci) * (1.0 - u) + mean(cj * lattice + ci + 1) * u;
        let bottom = mean((cj + 1) * lattice + ci) * (1.0 - u) + mean((cj + 1) * lattice + ci + 1) * u;
        top * (1.0 - v) + bottom * v
    };

    for j in 0..ni {
        let near_row = j < band || j >= ni - band;
        let mut i = 0;
        while i < ni {
            if !near_row && i >= band && i < ni - band {
                i = ni - band;
                continue;
            }
            let x = x0 + (i as f64 + 0.5) * texel;
            let z = z0 + (j as f64 + 0.5) * texel;
            let (h, sx, sz) = match slopes {
                Some((_, slopes)) => {
                    let k = (j * ni + i) as usize;
                    (height(x, z), f64::from(slopes[k * 2]) / DETAIL_SLOPE_SCALE, f64::from(slopes[k * 2 + 1]) / DETAIL_SLOPE_SCALE)
                }
                None => {
                    // A texel a cell: its height, and its slope, from the cell's four corners.
                    let (iu, ju) = (i as usize, j as usize);
                    let h00 = f64::from(heights[ju * side + iu]);
                    let h10 = f64::from(heights[ju * side + iu + 1]);
                    let h01 = f64::from(heights[(ju + 1) * side + iu]);
                    let h11 = f64::from(heights[(ju + 1) * side + iu + 1]);
                    ((h00 + h10 + h01 + h11) / 4.0, (h10 - h00 + h11 - h01) / (2.0 * cell), (h01 - h00 + h11 - h10) / (2.0 * cell))
                }
            };
            let inv = 1.0 / js_hypot3(sx, 1.0, sz);
            let normal = [-sx * inv, inv, -sz * inv];
            let tone = tone_of(normal, h, mean_at(i, j));
            let p = ((j * ni + i) * 4) as usize;
            data[p] = js_round(normal[0] * 127.5 + 127.5) as u8;
            data[p + 1] = js_round(normal[1] * 127.5 + 127.5) as u8;
            data[p + 2] = js_round(normal[2] * 127.5 + 127.5) as u8;
            data[p + 3] = js_round((tone / 2.0).min(1.0) * 255.0) as u8;
            i += 1;
        }
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bumpy(side: usize) -> Vec<f32> {
        (0..side * side).map(|k| ((k % side) as f32 / 5.0).sin() * 2.0 + ((k / side) as f32 / 7.0).cos()).collect()
    }

    #[test]
    fn flat_ground_faces_up_with_its_tone_at_half_scale() {
        let heights = vec![3.0f32; 33 * 33];
        let ground = Ground { x0: 0.0, z0: 0.0, cell: 1.0, side: 33, heights: &heights };
        let data = relief_pixels(&ground, None, &[], None);
        assert_eq!(data.len(), 32 * 32 * 4);
        for texel in data.chunks(4) {
            assert_eq!(&texel[..3], &[128, 255, 128]);
            assert_eq!(texel[3], 128, "a tone of 1 halved");
        }
    }

    #[test]
    fn reworking_only_the_edges_once_a_neighbour_arrives_gives_the_same_map_as_starting_over() {
        let (here, there) = (bumpy(33), bumpy(33).iter().map(|h| h + 1.5).collect::<Vec<f32>>());
        let ground = Ground { x0: -32.0, z0: -32.0, cell: 1.0, side: 33, heights: &here };
        let beside = Ground { x0: 0.0, z0: -32.0, cell: 1.0, side: 33, heights: &there };
        let around = Around { half_extent: 32.0, tile_size: 32.0, grounds: vec![((0, 0), ground), ((1, 0), beside)] };
        let alone = relief_pixels(&ground, Some(&Around { grounds: vec![((0, 0), ground)], ..around }), &[], None);
        let around = Around { half_extent: 32.0, tile_size: 32.0, grounds: vec![((0, 0), ground), ((1, 0), beside)] };
        let restitched = relief_pixels(&ground, Some(&around), &[], Some(&alone));
        let fresh = relief_pixels(&ground, Some(&around), &[], None);
        assert_eq!(restitched, fresh);
        assert_ne!(alone, fresh, "the neighbour changes the edge's tone");
    }
}
