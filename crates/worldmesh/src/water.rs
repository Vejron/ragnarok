//! A tile's water as plain arrays: the lake and river surface on the ground's samples, and the streams
//! as ribbons standing in their channels. Ported from `client/src/render/watermesh.ts`, which it
//! replaced, to the bit: the JavaScript's `f64` arithmetic, rounded to `f32` where it stored into a
//! `Float32Array`. The browser's water material and the Quest's draw them alike.

use crate::relief::{Around, Ground, sampler};
use crate::{js_hypot2, js_hypot3};

/// Ribbon cross-sections along a stream are this far apart, metres.
const STREAM_STEP: f64 = 2.0;
/// Vertices across a stream ribbon (an odd number, so there is a middle one).
const STREAM_ACROSS: usize = 7;
/// How high a stream's water stands over the middle of its bed, metres (`STREAM_FILL` in `water.ts`'s shader).
pub const STREAM_FILL: f64 = 0.35;
/// How far a stream's ribbon reaches past its bed on either side, metres: further than the 1-in-1 banks
/// take to rise through the water, so the ground draws its edge and the ribbon's own edge is never seen.
const STREAM_OVER: f64 = 0.6;
/// How far a stream's ribbon runs on past each end of its line, metres, its water thinning out to nothing
/// over that stretch (`STREAM_TAPER`).
const STREAM_TIP: f64 = 1.0;
/// How fast a stream's depth falls away towards the tip of its ribbon, metres a metre.
const STREAM_TAPER: f64 = 0.4;
/// Water cells wider than this, metres, are cut into smaller ones, fine enough for the waves to bend.
const WAVE_CELL: f64 = 1.5;
/// A lake's or river's current goes in `custom.zw` as `(x, z - FLOW_BIAS)` m/s, so its `w` is always well
/// under a stream's 1 and the shader tells the two apart.
pub const FLOW_BIAS: f64 = 10.0;
/// The step a tile's `stir` counts in, 1/s (`STIR_STEP` in `crates/shared`).
pub const STIR_STEP: f64 = 0.005;
/// The step a tile's `reach` counts in, metres (`REACH_STEP` in `crates/shared`).
const REACH_STEP: f64 = 4.0;
/// The step a tile's `flow` counts in, m/s (`FLOW_STEP` in `crates/shared`).
const FLOW_STEP: f64 = 0.05;

/// A water mesh, as `WaterBuffers` in `watermesh.ts` has it: positions, the shader's `custom` attribute
/// (depth, then a stream's flow, or on a lake or river the reach in y and the current in zw, `FLOW_BIAS`
/// off in w), and indices; on a lake or river also its normals, and its uvs and colours where it has foam
/// and a stirred current.
#[derive(Clone, Debug, Default)]
pub struct WaterMesh {
    pub positions: Vec<f32>,
    pub custom: Vec<f32>,
    /// 0, then how much of the surface is under foam there, 0 to 1.
    pub uvs: Option<Vec<f32>>,
    /// Which way the still surface faces at each vertex.
    pub normals: Option<Vec<f32>>,
    /// How the current wells up or gathers and spins, and where among the streaks a vertex is.
    pub colors: Option<Vec<f32>>,
    pub indices: Vec<u32>,
    /// A lake's or river's surface rather than a stream's ribbon: the wave field moves it.
    pub surface: bool,
}

/// What of a tile's water is on its surface: per ground sample, the water's level in metres (`-∞` where
/// there is none) and, each empty when the tile has none, its reach, current, foam, stir and streaks.
#[derive(Clone, Copy, Debug)]
pub struct Surface<'a> {
    pub water: &'a [f32],
    pub reach: &'a [u8],
    pub flow: &'a [i8],
    pub foam: &'a [u8],
    pub stir: &'a [i8],
    pub lane: &'a [i16],
}

/// A stream: its bed's width and its line, metres.
#[derive(Clone, Debug)]
pub struct Stream {
    pub width: f64,
    pub points: Vec<[f64; 2]>,
}

fn store(out: &mut [f32], at: usize, values: &[f64]) {
    for (k, value) in values.iter().enumerate() {
        out[at + k] = *value as f32;
    }
}

/// Whether the terrain splits cell `(column, row)` from its `(x0, z0)` corner to its `(x1, z1)` one.
fn splits_along_main_diagonal(column: usize, row: usize) -> bool {
    (column + row) & 1 == 0
}

/// The lake and river surface of one tile: every ground sample a vertex, and only the cells that touch
/// water triangulated (`surfaceBuffers`). `None` when the tile has no water.
pub fn surface_mesh(surface: &Surface, ground: &Ground) -> Option<WaterMesh> {
    let Surface { water, reach, flow, foam, stir, lane } = *surface;
    let Ground { x0, z0, cell, side, heights } = *ground;
    let n = side * side;
    if water.len() != n {
        return None;
    }
    let mut positions = vec![0f32; n * 3];
    let mut depths = vec![0f32; n];
    let mut flows = vec![0f32; n * 3];
    let foams = (foam.len() == n).then(|| foam.iter().map(|&f| (f64::from(f) / 255.0) as f32).collect::<Vec<f32>>());
    let stirred = stir.len() == 2 * n && lane.len() == n;
    let mut colors = stirred.then(|| vec![0f32; n * 4]);
    let reaching = reach.len() == n;
    let running = flow.len() == 2 * n;
    let stir_range = 127.0 * STIR_STEP;
    for row in 0..side {
        for column in 0..side {
            let at = row * side + column;
            let level = water[at];
            // A sample with no water is only ever a corner of a cell with some; it takes a neighbour's level below.
            let dry = level == f32::NEG_INFINITY;
            store(&mut positions, at * 3, &[x0 + column as f64 * cell, f64::from(if dry { heights[at] } else { level }), z0 + row as f64 * cell]);
            depths[at] = if dry { -1.0 } else { (f64::from(level) - f64::from(heights[at])) as f32 };
            flows[at * 3] = if reaching { (f64::from(reach[at]) * REACH_STEP) as f32 } else { 0.0 };
            flows[at * 3 + 1] = if running { (f64::from(flow[at * 2]) * FLOW_STEP) as f32 } else { 0.0 };
            flows[at * 3 + 2] = ((if running { f64::from(flow[at * 2 + 1]) * FLOW_STEP } else { 0.0 }) - FLOW_BIAS) as f32;
            if let Some(colors) = colors.as_mut() {
                let turn = (f64::from(lane[at]) / 65536.0) * std::f64::consts::PI * 2.0;
                let well = 0.5 + (f64::from(stir[at * 2]) * STIR_STEP) / (2.0 * stir_range);
                let spin = 0.5 + (f64::from(stir[at * 2 + 1]) * STIR_STEP) / (2.0 * stir_range);
                store(colors, at * 4, &[well, spin, 0.5 + 0.5 * libm::cos(turn), 0.5 + 0.5 * libm::sin(turn)]);
            }
        }
    }
    let wet = |depths: &[f32], at: usize| depths[at] > 0.0;
    // The still surface's slope at each wet sample, from the wet samples either side of it. Only running
    // water has one: a lake is level.
    let mut normals = vec![0f32; n * 3];
    for row in 0..side {
        for column in 0..side {
            let at = row * side + column;
            let (mut sx, mut sz) = (0.0, 0.0);
            if running && wet(&depths, at) {
                let fall = |back: Option<usize>, ahead: Option<usize>| {
                    let from = back.filter(|&b| wet(&depths, b)).unwrap_or(at);
                    let to = ahead.filter(|&a| wet(&depths, a)).unwrap_or(at);
                    if from == to {
                        return 0.0;
                    }
                    (f64::from(water[to]) - f64::from(water[from])) / ((if to == at || from == at { 1.0 } else { 2.0 }) * cell)
                };
                sx = fall((column > 0).then(|| at - 1), (column < side - 1).then(|| at + 1));
                sz = fall((row > 0).then(|| at - side), (row < side - 1).then(|| at + side));
            }
            let length = js_hypot3(sx, 1.0, sz);
            // A level surface faces (0, 1, 0), not (-0, 1, -0), as the TypeScript's `|| 0` had it.
            let unsigned = |v: f64| if v == 0.0 { 0.0 } else { v };
            store(&mut normals, at * 3, &[unsigned(-sx / length), 1.0 / length, unsigned(-sz / length)]);
        }
    }
    let speed_at = |flows: &[f32], at: usize| js_hypot2(f64::from(flows[at * 3 + 1]), f64::from(flows[at * 3 + 2]) + FLOW_BIAS);
    let mut indices: Vec<u32> = Vec::new();
    for row in 0..side - 1 {
        for column in 0..side - 1 {
            let p00 = row * side + column;
            let corners = [p00, p00 + 1, p00 + side, p00 + side + 1];
            if !corners.iter().any(|&p| wet(&depths, p)) {
                continue;
            }
            // Dry corners of a wet cell sit at the cell's water level so the surface is flat across it.
            let level = corners.iter().filter(|&&p| water[p] != f32::NEG_INFINITY).fold(f64::NEG_INFINITY, |level, &p| level.max(f64::from(water[p])));
            for p in corners {
                positions[p * 3 + 1] = if water[p] == f32::NEG_INFINITY { level as f32 } else { water[p] };
            }
            // And they run as the fastest wet corner does, so a river is a river up to its shoreline.
            if running {
                let mut fastest: Option<usize> = None;
                for p in corners {
                    if wet(&depths, p) && fastest.is_none_or(|f| speed_at(&flows, p) > speed_at(&flows, f)) {
                        fastest = Some(p);
                    }
                }
                if let Some(fastest) = fastest {
                    for p in corners {
                        if !wet(&depths, p) && speed_at(&flows, p) < speed_at(&flows, fastest) {
                            flows[p * 3 + 1] = flows[fastest * 3 + 1];
                            flows[p * 3 + 2] = flows[fastest * 3 + 2];
                            // And are stirred as it is, so the streaks run on to the shore.
                            if let Some(colors) = colors.as_mut() {
                                colors.copy_within(fastest * 4..fastest * 4 + 4, p * 4);
                            }
                        }
                    }
                }
            }
            // Split as the terrain splits the cell, so the shoreline on the ground and the water's zero depth
            // are the same line.
            let [p00, p01, p10, p11] = corners.map(|p| p as u32);
            if splits_along_main_diagonal(column, row) {
                indices.extend([p00, p10, p11, p00, p11, p01]);
            } else {
                indices.extend([p00, p10, p01, p10, p11, p01]);
            }
        }
    }
    if indices.is_empty() {
        return None;
    }
    let mesh = Cells { positions, depths, flows, foams, normals, colors };
    let split = (cell / WAVE_CELL - 1e-6).ceil();
    if split > 1.0 {
        return Some(subdivided(&mesh, &indices, side, cell, split as usize));
    }
    Some(WaterMesh {
        custom: surface_custom(&mesh.depths, &mesh.flows),
        uvs: mesh.foams.as_deref().map(surface_uvs),
        positions: mesh.positions,
        normals: Some(mesh.normals),
        colors: mesh.colors,
        indices,
        surface: true,
    })
}

/// A surface's attributes on the ground's samples, before its cells are cut finer.
struct Cells {
    positions: Vec<f32>,
    depths: Vec<f32>,
    flows: Vec<f32>,
    foams: Option<Vec<f32>>,
    normals: Vec<f32>,
    colors: Option<Vec<f32>>,
}

/// The cells of a surface mesh each cut into `split` × `split`, their attributes blended from the cell's
/// corners. Neighbouring cells repeat their shared edge's vertices, which the waves move alike.
fn subdivided(mesh: &Cells, cells: &[u32], side: usize, cell: f64, split: usize) -> WaterMesh {
    let n = split + 1;
    let count = cells.len() / 6;
    let vertices = count * n * n;
    let mut out = vec![0f32; vertices * 3];
    let mut deep = vec![0f32; vertices];
    let mut flow = vec![0f32; vertices * 3];
    let mut foam = mesh.foams.as_ref().map(|_| vec![0f32; vertices]);
    let mut facing = vec![0f32; vertices * 3];
    let mut stirs = mesh.colors.as_ref().map(|_| vec![0f32; vertices * 4]);
    let mut indices = Vec::with_capacity(count * split * split * 6);
    let mut vertex = 0;
    for c in 0..count {
        let p00 = cells[c * 6] as usize;
        let (p01, p10, p11) = (p00 + 1, p00 + side, p00 + side + 1);
        let x0 = f64::from(mesh.positions[p00 * 3]);
        let z0 = f64::from(mesh.positions[p00 * 3 + 2]);
        let blend = |values: &[f32], stride: usize, k: usize, u: f64, v: f64| {
            let of = |p: usize| f64::from(values[p * stride + k]);
            let near = of(p00) + (of(p01) - of(p00)) * u;
            let far = of(p10) + (of(p11) - of(p10)) * u;
            (near + (far - near) * v) as f32
        };
        let first = vertex;
        for j in 0..n {
            for i in 0..n {
                let u = i as f64 / split as f64;
                let v = j as f64 / split as f64;
                store(&mut out, vertex * 3, &[x0 + u * cell, f64::from(blend(&mesh.positions, 3, 1, u, v)), z0 + v * cell]);
                for k in 0..3 {
                    flow[vertex * 3 + k] = blend(&mesh.flows, 3, k, u, v);
                    // Not made unit length again: the shader does that.
                    facing[vertex * 3 + k] = blend(&mesh.normals, 3, k, u, v);
                }
                if let (Some(foam), Some(foams)) = (foam.as_mut(), mesh.foams.as_ref()) {
                    foam[vertex] = blend(foams, 1, 0, u, v);
                }
                if let (Some(stirs), Some(colors)) = (stirs.as_mut(), mesh.colors.as_ref()) {
                    for k in 0..4 {
                        stirs[vertex * 4 + k] = blend(colors, 4, k, u, v);
                    }
                }
                deep[vertex] = blend(&mesh.depths, 1, 0, u, v);
                vertex += 1;
            }
        }
        for j in 0..split {
            for i in 0..split {
                let q00 = (first + j * n + i) as u32;
                let (q01, q10, q11) = (q00 + 1, q00 + n as u32, q00 + n as u32 + 1);
                indices.extend([q00, q10, q01, q10, q11, q01]);
            }
        }
    }
    WaterMesh { positions: out, custom: surface_custom(&deep, &flow), uvs: foam.as_deref().map(surface_uvs), normals: Some(facing), colors: stirs, indices, surface: true }
}

/// The vertex attribute the shader reads: depth in x, and in yzw a stream's flow (along, across, is-stream)
/// or a lake or river's reach (metres) and current (x, z - `FLOW_BIAS`, m/s).
fn surface_custom(depths: &[f32], flows: &[f32]) -> Vec<f32> {
    depths.iter().zip(flows.chunks_exact(3)).flat_map(|(&depth, flow)| [depth, flow[0], flow[1], flow[2]]).collect()
}

/// The uv attribute of a surface with foam on it: 0, then the foam.
fn surface_uvs(foams: &[f32]) -> Vec<f32> {
    foams.iter().flat_map(|&foam| [0.0, foam]).collect()
}

/// Streams as water standing in their channels (`streamBuffers`): cross-sections every `STREAM_STEP`
/// metres, `STREAM_ACROSS` vertices wide, level across at `STREAM_FILL` over the ground under the middle
/// and wider than the bed, so the banks rise through it. Depth is the water over the ground at each
/// vertex, below zero past the banks, where the shader fades it out; the flow carries the distance along
/// the stream and the offset across it. `None` when there are none.
pub fn stream_mesh(streams: &[Stream], ground: &Ground, around: Option<&Around>) -> Option<WaterMesh> {
    let height = sampler(ground, around);
    let mut positions: Vec<f64> = Vec::new();
    let mut depths: Vec<f64> = Vec::new();
    let mut flows: Vec<f64> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    for stream in streams {
        let half = stream.width / 2.0 + STREAM_OVER;
        let points = with_tips(&stream.points);
        let total = points.windows(2).fold(0.0, |total, p| total + js_hypot2(p[1][0] - p[0][0], p[1][1] - p[0][1]));
        let mut along = 0.0;
        let mut previous: Option<[u32; STREAM_ACROSS]> = None;
        for pair in points.windows(2) {
            let ([ax, az], [bx, bz]) = (pair[0], pair[1]);
            let length = js_hypot2(bx - ax, bz - az);
            if length < 1e-4 {
                continue;
            }
            let nx = -(bz - az) / length;
            let nz = (bx - ax) / length;
            let parts = (length / STREAM_STEP).ceil().max(1.0);
            // The first cross-section of a segment repeats the last of the one before; skip it there.
            for k in (if previous.is_some() { 1 } else { 0 })..=(parts as usize) {
                let k = k as f64;
                let x = ax + ((bx - ax) * k) / parts;
                let z = az + ((bz - az) * k) / parts;
                let surface = height(x, z) + STREAM_FILL;
                let at = along + (length * k) / parts;
                // The water thins out to nothing over the tips, half a tip past the line's own ends.
                let tip = (at.min(total - at) - STREAM_TIP / 2.0) * STREAM_TAPER;
                let mut section = [0u32; STREAM_ACROSS];
                for (j, slot) in section.iter_mut().enumerate() {
                    let across = (2 * j) as f64 / (STREAM_ACROSS - 1) as f64 - 1.0;
                    let px = x + nx * across * half;
                    let pz = z + nz * across * half;
                    *slot = (positions.len() / 3) as u32;
                    positions.extend([px, surface, pz]);
                    depths.push((surface - height(px, pz)).min(tip));
                    flows.extend([at, across * half, 1.0]);
                }
                if let Some(previous) = previous {
                    for j in 0..STREAM_ACROSS - 1 {
                        let (a, b, c, d) = (previous[j], previous[j + 1], section[j], section[j + 1]);
                        let p = |v: u32, k: usize| positions[v as usize * 3 + k];
                        // Facing up whichever way the line runs.
                        let up = (p(b, 2) - p(a, 2)) * (p(c, 0) - p(a, 0)) - (p(b, 0) - p(a, 0)) * (p(c, 2) - p(a, 2));
                        if up > 0.0 {
                            indices.extend([a, b, c, b, d, c]);
                        } else {
                            indices.extend([a, c, b, b, c, d]);
                        }
                    }
                }
                previous = Some(section);
            }
            along += length;
        }
    }
    if indices.is_empty() {
        return None;
    }
    let round = |values: &[f64]| values.iter().map(|&v| v as f32).collect::<Vec<f32>>();
    Some(WaterMesh { positions: round(&positions), custom: surface_custom(&round(&depths), &round(&flows)), uvs: None, normals: None, colors: None, indices, surface: false })
}

/// A stream's line carried on `STREAM_TIP` past both ends, along its first and last pieces.
fn with_tips(points: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut out = points.to_vec();
    if out.len() < 2 {
        return out;
    }
    let reach = |from: [f64; 2], to: [f64; 2]| {
        let length = js_hypot2(to[0] - from[0], to[1] - from[1]);
        if length < 1e-4 { to } else { [to[0] + ((to[0] - from[0]) / length) * STREAM_TIP, to[1] + ((to[1] - from[1]) / length) * STREAM_TIP] }
    };
    let last = out.len() - 1;
    out[0] = reach(out[1], out[0]);
    out[last] = reach(out[last - 1], out[last]);
    out
}

#[cfg(test)]
mod tests;
