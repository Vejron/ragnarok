//! What the buildings' tests build their houses from.

use super::openings::Opening;
use super::{LookRange, Mesh};

/// The quad `a b c d` as two triangles' corners.
pub fn quad(a: [f64; 3], b: [f64; 3], c: [f64; 3], d: [f64; 3]) -> Vec<[f64; 3]> {
    vec![a, b, c, a, c, d]
}

/// A look of `corners`, three a triangle, each corner a vertex of its own.
pub fn look_of(corners: &[[f64; 3]]) -> (Vec<f32>, Vec<u32>) {
    (corners.iter().flatten().map(|&v| v as f32).collect(), (0..corners.len() as u32).collect())
}

/// The windows and doors of building `range` of `look`, as the client places them.
pub fn openings(look: &Mesh, range: &LookRange) -> Vec<Opening> {
    let cm = shared::world::Look { vertices: look.vertices.chunks_exact(3).map(|v| [0, 1, 2].map(|k| crate::js_round(f64::from(v[k]) * 100.0) as i32)).collect(), triangles: look.triangles.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect(), buildings: Vec::new() };
    shared::windows::openings_exact(&cm, [range.first, range.walls, range.roof], range.kind, range.front, &range.yards).into_iter().map(Opening::from).collect()
}

/// A gabled house 10 × 7 m along x, its walls 3 m high and its ridge 5 m up: 8 wall triangles, then 4 of roof.
pub fn gabled() -> Vec<[f64; 3]> {
    [
        quad([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 3.0, 0.0], [0.0, 3.0, 0.0]),
        quad([10.0, 0.0, 0.0], [10.0, 0.0, 7.0], [10.0, 3.0, 7.0], [10.0, 3.0, 0.0]),
        quad([10.0, 0.0, 7.0], [0.0, 0.0, 7.0], [0.0, 3.0, 7.0], [10.0, 3.0, 7.0]),
        quad([0.0, 0.0, 7.0], [0.0, 0.0, 0.0], [0.0, 3.0, 0.0], [0.0, 3.0, 7.0]),
        quad([0.0, 3.0, 0.0], [10.0, 3.0, 0.0], [10.0, 5.0, 3.5], [0.0, 5.0, 3.5]),
        quad([10.0, 3.0, 7.0], [0.0, 3.0, 7.0], [0.0, 5.0, 3.5], [10.0, 5.0, 3.5]),
    ]
    .concat()
}

/// The gabled house's range in its look, a `kind`.
pub fn gabled_range(kind: u8) -> LookRange {
    LookRange { first: 0, walls: 8, roof: 4, kind, ..Default::default() }
}

/// A face of a house, its corners in order round it (metres), as triangles' corners wound inwards as the
/// importer winds them (`outward` says which way is out).
pub fn face(corners: &[[f64; 3]], outward: [f64; 3]) -> Vec<[f64; 3]> {
    let (a, b, c) = (corners[0], corners[1], corners[2]);
    let n = [(b[1] - a[1]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[1] - a[1]), (b[2] - a[2]) * (c[0] - a[0]) - (b[0] - a[0]) * (c[2] - a[2]), (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])];
    let ring: Vec<[f64; 3]> = if n[0] * outward[0] + n[1] * outward[1] + n[2] * outward[2] > 0.0 { corners.iter().rev().copied().collect() } else { corners.to_vec() };
    (1..ring.len() - 1).flat_map(|i| [ring[0], ring[i], ring[i + 1]]).collect()
}
