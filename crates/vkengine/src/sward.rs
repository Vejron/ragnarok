//! The strokes of grass, worked out once into a texture the ground's shader reads
//! (`shaders/terrain.slang`): the browser's sward (`sward.wgsl.ts`) worked out for every pixel costs
//! the headset's GPU more arithmetic than all the rest of the ground. Each of its two layers is a
//! square of `CELLS` cells a side that repeats, a stroke to a cell, and a texel holds how far inside
//! its cell's stroke it is, how far along it, and the stroke's own shade: the shader makes the
//! stroke's edge from the distance, so it stays sharp however near the eye is.

/// The texels along a side of a layer, and the cells along it.
pub const SIDE: u32 = 512;
pub const CELLS: u32 = 32;
/// The layers: a fine one and a coarse one.
pub const LAYERS: u32 = 2;
/// What a distance in cells is multiplied by to be stored about a half: a quarter of a cell either
/// way fills a byte.
pub const SPREAD: f32 = 2.0;

/// A layer's cell, and its strokes' length and width at the root, metres, with the number its
/// strokes are scattered by: `terrain.slang` lays them out by the same cells.
pub const LOOKS: [[f32; 4]; LAYERS as usize] = [[0.09, 0.075, 0.019, 3.0], [0.22, 0.18, 0.034, 13.0]];

fn fract(x: f32) -> f32 {
    x - x.floor()
}

/// Four numbers of the cell `c`'s own, 0 to 1 (`sward_hash` in the browser's shader).
fn hash(c: [f32; 2], seed: f32) -> [f32; 4] {
    let q = [fract(c[0] * 0.1031), fract(c[1] * 0.1030), fract((c[1] + seed) * 0.0973), fract((c[0] + seed) * 0.1099)];
    let d = q[0] * (q[3] + 33.33) + q[1] * (q[2] + 33.33) + q[2] * (q[0] + 33.33) + q[3] * (q[1] + 33.33);
    let q = q.map(|v| v + d);
    [fract((q[0] + q[1]) * q[2]), fract((q[0] + q[2]) * q[1]), fract((q[1] + q[2]) * q[3]), fract((q[2] + q[3]) * q[0])]
}

/// What a layer holds at `q`, cells: how far inside its cell's stroke the point is, cells (under
/// nought outside it), how far along the stroke, 0 at its root to 1 at its tip, and the stroke's shade.
fn stroke(q: [f32; 2], [cell, reach, width, seed]: [f32; 4]) -> [f32; 3] {
    let id = [q[0].floor(), q[1].floor()];
    let f = [q[0] - id[0] - 0.5, q[1] - id[1] - 0.5];
    let h = hash(id, seed);
    let along = reach / cell;
    let (sin, cos) = (h[2] * std::f32::consts::TAU).sin_cos();
    // Its middle a little off the cell's, and the whole stroke inside the cell.
    let off = (0.9 - along).max(0.0) * 0.7;
    let root = [(h[0] - 0.5) * off - cos * along * 0.5, (h[1] - 0.5) * off - sin * along * 0.5];
    let s = (((f[0] - root[0]) * cos + (f[1] - root[1]) * sin) / along).clamp(0.0, 1.0);
    let d = (f[0] - (root[0] + cos * s * along)).hypot(f[1] - (root[1] + sin * s * along));
    [width / cell * 0.5 * (1.0 - 0.67 * s) - d, s, h[3]]
}

/// A layer's texels, RGBA, and those of each smaller level after them down to one texel: red the
/// distance inside the stroke times `SPREAD` about a half, green how far along it, blue its shade.
pub fn texels(layer: usize) -> Vec<u8> {
    let look = LOOKS[layer];
    let per_cell = (SIDE / CELLS) as f32;
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let mut texels = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let [inside, along, shade] = stroke([(x as f32 + 0.5) / per_cell, (y as f32 + 0.5) / per_cell], look);
            texels.extend([byte(0.5 + inside * SPREAD), byte(along), byte(shade), 255]);
        }
    }
    crate::hud::levels(texels, SIDE, SIDE, crate::engine::mip_sizes(SIDE).len() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cell_holds_a_stroke_about_its_middle() {
        for look in LOOKS {
            for cell in 0..CELLS * CELLS {
                let corner = [(cell % CELLS) as f32, (cell / CELLS) as f32];
                let at = |u: f32, v: f32| stroke([corner[0] + u, corner[1] + v], look)[0];
                let steps = (0..40).map(|i| (i as f32 + 0.5) / 40.0);
                assert!(steps.clone().any(|u| steps.clone().any(|v| at(u, v) > 0.0)), "a cell with no stroke");
                // A root's round end may reach its cell's edge, where it is cut; no stroke lies along one.
                assert!(steps.clone().filter(|&u| at(u, 0.0) > 0.0 || at(u, 1.0 - 1e-4) > 0.0 || at(0.0, u) > 0.0 || at(1.0 - 1e-4, u) > 0.0).count() < 12, "a stroke along its cell's edge");
            }
        }
    }

    #[test]
    fn the_shader_lays_the_strokes_out_by_the_textures_numbers() {
        let shader = include_str!("shaders/terrain.slang");
        for (name, value) in [("SWARD_CELLS", CELLS as f32), ("SWARD_TEXELS", (SIDE / CELLS) as f32), ("SWARD_SPREAD", SPREAD)] {
            assert!(shader.contains(&format!("static const float {name} = {value:?};")), "{name} is {value:?} in terrain.slang");
        }
        for (layer, [cell, reach, width, _]) in LOOKS.into_iter().enumerate() {
            assert!(shader.contains(&format!("{reach:?}, {width:?}, {layer}.0)")) && shader.contains(&format!("sward_layer(p, fw, {cell:?}, ")), "layer {layer}'s cell and stroke are in terrain.slang");
        }
    }

    #[test]
    fn a_layer_has_every_level_down_to_one_texel() {
        let sizes: u32 = crate::engine::mip_sizes(SIDE).iter().map(|side| side * side * 4).sum();
        assert_eq!(texels(0).len() as u32, sizes);
    }
}
