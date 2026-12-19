//! A big mesh cut into parts that are culled each on its own. A tile's ground is one mesh 256 m
//! across, and drawn whole it sends the GPU every triangle of it when a corner is in view or under
//! the shadow map's 100 m, where the headset's GPU pays for each triangle it sorts into its tiles
//! whether or not a pixel comes of it. So a mesh of many triangles has them put in the order of the
//! square cells they lie in, and each cell's stretch of them is a part with a ball of its own;
//! parts that follow on from each other and are both seen go to the GPU as one draw (`runs`).
//!
//! What is draped on the ground is laid in layers, an upper one's faded edge over the one under it,
//! so its triangles are kept in the order of their layers first (`cut_by`, a part's `rank`), and the
//! engine draws every lower rank before a higher one.

use crate::arena::Vertex;
use crate::engine::MeshData;

/// The side of a part's cell, metres: a third of the shadow map's side, and a tile in eight.
pub const CELL: f32 = 32.0;
/// The fewest triangles a mesh has before it is cut: a small one costs less whole than its draws.
pub const LEAST: usize = 2048;

/// A stretch of a mesh's triangles: where its indices start among the mesh's and how many they
/// are, which layer they are of (a lower one is drawn first), and the ball round its vertices, about
/// the mesh's origin, metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub first: u32,
    pub count: u32,
    pub rank: u32,
    pub centre: [f32; 3],
    pub radius: f32,
}

/// A mesh with its triangles in the order of their parts: none for a mesh too small to cut.
#[derive(Clone, Debug, Default)]
pub struct Cut {
    pub data: MeshData,
    pub parts: Vec<Part>,
}

/// The two numbers' bits, taken in turn: cells near each other on the ground are near in this order.
fn interleaved(x: u32, z: u32) -> u32 {
    let spread = |v: u32| (0..16).fold(0, |bits, bit| bits | ((v >> bit) & 1) << (2 * bit));
    spread(x) | spread(z) << 1
}

/// `data` with its triangles put in the order of the cells their middles lie in, and a part a cell.
pub fn cut(data: MeshData) -> Cut {
    cut_by(data, |_| 0)
}

/// As `cut`, for a mesh laid in layers: `rank` is the layer of a triangle by its first vertex. The
/// triangles are put in the order of their layers, then of their cells, a part for each cell of a
/// layer, and within a part they stay in the order they came in.
pub fn cut_by(mut data: MeshData, rank: impl Fn(&Vertex) -> u32) -> Cut {
    if data.indices.len() / 3 < LEAST {
        return Cut { data, parts: Vec::new() };
    }
    let low = data.vertices.iter().fold([f32::MAX; 2], |low, v| [low[0].min(v.position[0]), low[1].min(v.position[2])]);
    let mut triangles: Vec<((u32, u32), [u32; 3])> = data
        .indices
        .chunks_exact(3)
        .map(|t| {
            let middle = |axis: usize| t.iter().map(|&i| data.vertices[i as usize].position[axis]).sum::<f32>() / 3.0;
            let cell = |axis: usize, low: f32| ((middle(axis) - low) / CELL) as u32;
            ((rank(&data.vertices[t[0] as usize]), interleaved(cell(0, low[0]), cell(2, low[1]))), [t[0], t[1], t[2]])
        })
        .collect();
    triangles.sort_by_key(|(cell, _)| *cell);
    let mut parts = Vec::new();
    let mut first = 0;
    for stretch in triangles.chunk_by(|a, b| a.0 == b.0) {
        let places = || stretch.iter().flat_map(|(_, t)| t.iter().map(|&i| data.vertices[i as usize].position));
        let (low, high) = places().fold(([f32::MAX; 3], [f32::MIN; 3]), |(low, high), p| (std::array::from_fn(|k| low[k].min(p[k])), std::array::from_fn(|k| high[k].max(p[k]))));
        let centre: [f32; 3] = std::array::from_fn(|k| (low[k] + high[k]) * 0.5);
        let radius = places().map(|p| (0..3).map(|k| (p[k] - centre[k]).powi(2)).sum::<f32>()).fold(0.0, f32::max).sqrt();
        parts.push(Part { first, count: stretch.len() as u32 * 3, rank: stretch[0].0.0, centre, radius });
        first += stretch.len() as u32 * 3;
    }
    data.indices = triangles.iter().flat_map(|(_, t)| *t).collect();
    Cut { data, parts }
}

/// Goes through `parts` and hands `draw` each run of them that `seen` passes, of one rank, whose
/// indices follow on from each other: where the run's indices start, how many they are, and the least
/// of what `seen` gave for its parts (how near the eye each comes).
pub fn runs(parts: &[Part], mut seen: impl FnMut(&Part) -> Option<f32>, mut draw: impl FnMut(u32, u32, f32)) {
    let mut run: Option<(u32, u32, f32)> = None;
    let mut rank = 0;
    for part in parts {
        let near = seen(part);
        let follows = rank == part.rank;
        rank = part.rank;
        run = match (run, near) {
            (Some((first, count, least)), Some(near)) if follows && first + count == part.first => Some((first, count + part.count, least.min(near))),
            (run, near) => {
                if let Some((first, count, least)) = run {
                    draw(first, count, least);
                }
                near.map(|near| (part.first, part.count, near))
            }
        };
    }
    if let Some((first, count, least)) = run {
        draw(first, count, least);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::Vertex;

    /// A flat square of ground `side` metres across, `cells` squares of two triangles along each side.
    fn ground(side: f32, cells: u32) -> MeshData {
        let step = side / cells as f32;
        let vertices = (0..=cells).flat_map(|z| (0..=cells).map(move |x| Vertex { position: [x as f32 * step, 0.0, z as f32 * step], ..Default::default() })).collect();
        let at = |x: u32, z: u32| z * (cells + 1) + x;
        let indices = (0..cells).flat_map(|z| (0..cells).flat_map(move |x| [at(x, z), at(x, z + 1), at(x + 1, z), at(x + 1, z), at(x, z + 1), at(x + 1, z + 1)])).collect();
        MeshData { vertices, indices, centre: [side * 0.5, 0.0, side * 0.5], radius: side * 0.71 }
    }

    #[test]
    fn a_tile_of_ground_is_cut_into_its_cells_and_loses_no_triangle() {
        let whole = ground(256.0, 64);
        let cut = cut(whole.clone());
        assert_eq!(cut.parts.len(), 64, "eight cells of 32 m a side");
        // A triangle by where its corners are, in centimetres.
        let sorted = |data: &MeshData| {
            let mut triangles: Vec<[[i32; 3]; 3]> = data.indices.chunks_exact(3).map(|t| [0, 1, 2].map(|k| data.vertices[t[k] as usize].position.map(|c| (c * 100.0).round() as i32))).collect();
            triangles.sort();
            triangles
        };
        assert_eq!(sorted(&cut.data), sorted(&whole), "the same triangles, each wound as it was");
        let mut next = 0;
        for part in &cut.parts {
            assert_eq!(part.first, next, "the parts follow on from each other");
            next += part.count;
            assert!(part.radius < CELL, "a cell's ball is a cell wide: {}", part.radius);
            for &index in &cut.data.indices[part.first as usize..][..part.count as usize] {
                let p = cut.data.vertices[index as usize].position;
                let off = (0..3).map(|k| (p[k] - part.centre[k]).powi(2)).sum::<f32>().sqrt();
                assert!(off <= part.radius + 1e-3, "a part's ball holds its vertices");
            }
        }
        assert_eq!(next as usize, whole.indices.len());
    }

    #[test]
    fn a_small_mesh_is_left_whole() {
        let small = ground(256.0, 8);
        let cut = cut(small.clone());
        assert!(cut.parts.is_empty());
        assert_eq!(cut.data.indices, small.indices);
    }

    #[test]
    fn parts_seen_one_after_the_other_are_one_draw() {
        let part = |first: u32| Part { first, count: 30, rank: 0, centre: [0.0; 3], radius: 1.0 };
        let mut parts: Vec<Part> = (0..6).map(|i| part(i * 30)).collect();
        // The third is hidden: the first two are a draw, and the last three.
        let mut draws = Vec::new();
        runs(&parts, |part| (part.first != 60).then_some(part.first as f32), |first, count, near| draws.push((first, count, near)));
        assert_eq!(draws, [(0, 60, 0.0), (90, 90, 90.0)]);
        draws.clear();
        runs(&parts, |_| None, |first, count, near| draws.push((first, count, near)));
        assert!(draws.is_empty(), "nothing seen, nothing drawn");
        // A layer's parts are never drawn with the next layer's.
        parts[4].rank = 1;
        parts[5].rank = 1;
        runs(&parts, |part| Some(part.first as f32), |first, count, near| draws.push((first, count, near)));
        assert_eq!(draws, [(0, 120, 0.0), (120, 60, 120.0)]);
    }

    #[test]
    fn a_mesh_in_layers_keeps_each_layer_together_and_the_lower_first() {
        // Two sheets over the same ground, the upper one's triangles first in the mesh.
        let (mut upper, lower) = (ground(256.0, 48), ground(256.0, 48));
        let first = upper.vertices.len() as u32;
        upper.vertices.iter_mut().for_each(|v| v.normal[3] = 1);
        upper.indices.extend(lower.indices.iter().map(|i| i + first));
        upper.vertices.extend(lower.vertices);
        let cut = cut_by(upper, |v| v.normal[3] as u32);
        let ranks: Vec<u32> = cut.parts.iter().map(|part| part.rank).collect();
        assert!(ranks.is_sorted() && ranks.first() == Some(&0) && ranks.last() == Some(&1), "the lower layer's parts come first: {ranks:?}");
        for part in &cut.parts {
            let layers = cut.data.indices[part.first as usize..][..part.count as usize].iter().map(|&i| cut.data.vertices[i as usize].normal[3] as u32);
            assert!(layers.clone().all(|layer| layer == part.rank), "a part is of one layer");
        }
    }
}
