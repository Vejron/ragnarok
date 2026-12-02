//! A triangle soup packed in the browser renderer's vertex layout (`VERTEX_LAYOUT` in
//! `engine/src/gpu/arena.ts`), with flat normals and its bounding sphere, to the bit as the engine works
//! them out (`Geometry.computeNormals`, `computeBounds` and `packVertices`): the look worker hands it to
//! the main thread, which only copies it to the GPU.

use crate::{js_hypot3, js_round};

/// Bytes a vertex: position, normal and uv as floats, the colour as four unorm16, the pattern as four
/// floats, then four bytes of joints and four of weights.
pub const VERTEX_STRIDE: usize = 64;
/// Where each part of a vertex starts, bytes.
const NORMAL: usize = 12;
const UV: usize = 24;
const COLOUR: usize = 32;
const CUSTOM: usize = 40;

/// A soup packed: its vertices, and the sphere round them (centre and radius, metres).
pub struct Packed {
    pub vertices: Vec<u8>,
    pub bounds: [f64; 4],
}

/// A corner as it is drawn: where it is (metres), its colour (0..1), its pattern and its uv.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    pub position: [f32; 3],
    pub colour: [f32; 3],
    pub custom: [f32; 4],
    pub uv: [f32; 2],
}

/// `x` as the engine stores a colour channel: clamped to 0..1, as sixteen bits.
fn unorm16(x: f32) -> u16 {
    js_round(f64::from(x).clamp(0.0, 1.0) * 65535.0) as u16
}

/// Writes `values` as little-endian floats into `out` from byte `at`.
fn put(out: &mut [u8], at: usize, values: &[f32]) {
    for (k, v) in values.iter().enumerate() {
        out[at + k * 4..at + k * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
}

/// `v` packed, all but its normal, which each triangle it is in gives it.
fn encode(v: &Vertex) -> [u8; VERTEX_STRIDE] {
    let mut out = [0u8; VERTEX_STRIDE];
    put(&mut out, 0, &v.position);
    put(&mut out, UV, &v.uv);
    for k in 0..3 {
        out[COLOUR + k * 2..COLOUR + k * 2 + 2].copy_from_slice(&unorm16(v.colour[k]).to_le_bytes());
    }
    out[COLOUR + 6..COLOUR + 8].copy_from_slice(&u16::MAX.to_le_bytes());
    put(&mut out, CUSTOM, &v.custom);
    out
}

/// The flat normal of the triangle `a`, `b`, `c`, as the engine works it out: the cross product summed
/// into a float array from nought, then made unit (a triangle with no area keeps its zero normal).
fn flat_normal(a: &[f32; 3], b: &[f32; 3], c: &[f32; 3]) -> [f32; 3] {
    let p = |v: &[f32; 3], k: usize| f64::from(v[k]);
    let (ux, uy, uz) = (p(b, 0) - p(a, 0), p(b, 1) - p(a, 1), p(b, 2) - p(a, 2));
    let (vx, vy, vz) = (p(c, 0) - p(a, 0), p(c, 1) - p(a, 1), p(c, 2) - p(a, 2));
    let n = [(uy * vz - uz * vy) as f32, (uz * vx - ux * vz) as f32, (ux * vy - uy * vx) as f32].map(|v| 0.0f32 + v);
    let len = js_hypot3(f64::from(n[0]), f64::from(n[1]), f64::from(n[2]));
    let len = if len == 0.0 { 1.0 } else { len };
    n.map(|v| (f64::from(v) / len) as f32)
}

/// Packs triangles as they are drawn, straight into the renderer's layout, keeping the box round them.
pub struct Packer {
    vertices: Vec<u8>,
    /// Each fan's corners once, however many of its triangles share them: what the sphere is measured from.
    points: Vec<[f32; 3]>,
    lo: [f64; 3],
    hi: [f64; 3],
}

impl Packer {
    /// An empty packer with room for `vertices` corners.
    pub fn with_room(vertices: usize) -> Self {
        Self { vertices: Vec::with_capacity(vertices * VERTEX_STRIDE), points: Vec::with_capacity(vertices / 2), lo: [f64::INFINITY; 3], hi: [f64::NEG_INFINITY; 3] }
    }

    /// Corners packed so far.
    pub fn len(&self) -> usize {
        self.vertices.len() / VERTEX_STRIDE
    }

    /// Whether nothing has been packed.
    pub fn is_empty(&self) -> bool {
        self.vertices.is_empty()
    }

    /// The polygon `corners` as a fan from its first corner, each triangle with its own normal.
    pub fn fan(&mut self, corners: &[Vertex]) {
        let n = corners.len();
        if n < 3 {
            return;
        }
        // Each corner encoded once, on the stack for all but the rare long outline.
        const ON_STACK: usize = 16;
        let mut stack = [[0u8; VERTEX_STRIDE]; ON_STACK];
        let mut heap = Vec::new();
        let encoded: &mut [[u8; VERTEX_STRIDE]] = if n <= ON_STACK {
            &mut stack[..n]
        } else {
            heap.resize(n, [0u8; VERTEX_STRIDE]);
            &mut heap
        };
        for (out, v) in encoded.iter_mut().zip(corners) {
            *out = encode(v);
            self.points.push(v.position);
            for a in 0..3 {
                let p = f64::from(v.position[a]);
                if p < self.lo[a] {
                    self.lo[a] = p;
                }
                if p > self.hi[a] {
                    self.hi[a] = p;
                }
            }
        }
        self.vertices.reserve((n - 2) * 3 * VERTEX_STRIDE);
        for i in 1..n - 1 {
            let normal = flat_normal(&corners[0].position, &corners[i].position, &corners[i + 1].position);
            for k in [0, i, i + 1] {
                let at = self.vertices.len();
                self.vertices.extend_from_slice(&encoded[k]);
                put(&mut self.vertices[at..at + VERTEX_STRIDE], NORMAL, &normal);
            }
        }
    }

    /// The vertices packed, and the sphere round them (`computeBounds`): about the middle of their box,
    /// out to the farthest.
    pub fn finish(self) -> Packed {
        if self.vertices.is_empty() {
            return Packed { vertices: self.vertices, bounds: [0.0; 4] };
        }
        let c = [0, 1, 2].map(|a| (self.lo[a] + self.hi[a]) / 2.0);
        let mut r2 = 0.0f64;
        for p in &self.points {
            let (dx, dy, dz) = (f64::from(p[0]) - c[0], f64::from(p[1]) - c[1], f64::from(p[2]) - c[2]);
            r2 = r2.max(dx * dx + dy * dy + dz * dz);
        }
        Packed { bounds: [c[0], c[1], c[2], r2.sqrt()], vertices: self.vertices }
    }
}

/// The soup of `positions` (three numbers a corner, three corners a triangle), its `colors` (three a
/// corner), `custom` (four, or none) and `uvs` (two, or none), packed with each triangle's own flat normal.
pub fn pack_soup(positions: &[f32], colors: &[f32], custom: &[f32], uvs: &[f32]) -> Packed {
    let count = positions.len() / 3;
    let mut packer = Packer::with_room(count);
    let three = |s: &[f32], i: usize| [s[i * 3], s[i * 3 + 1], s[i * 3 + 2]];
    for t in 0..count / 3 {
        let corners = [0, 1, 2].map(|k| {
            let v = t * 3 + k;
            Vertex {
                position: three(positions, v),
                colour: three(colors, v),
                custom: if custom.is_empty() { [0.0; 4] } else { [custom[v * 4], custom[v * 4 + 1], custom[v * 4 + 2], custom[v * 4 + 3]] },
                uv: if uvs.is_empty() { [0.0; 2] } else { [uvs[v * 2], uvs[v * 2 + 1]] },
            }
        });
        packer.fan(&corners);
    }
    packer.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_triangle_is_packed_with_its_own_normal_and_its_colour_in_sixteen_bits() {
        let positions = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
        let packed = pack_soup(&positions, &[1.0, 0.5, 2.0].repeat(3), &[], &[]);
        assert_eq!(packed.vertices.len(), 3 * VERTEX_STRIDE);
        let float = |at: usize| f32::from_le_bytes(packed.vertices[at..at + 4].try_into().unwrap());
        // Wound so its normal points down.
        assert_eq!([float(NORMAL), float(NORMAL + 4), float(NORMAL + 8)], [0.0, -1.0, 0.0]);
        let channel = |k: usize| u16::from_le_bytes(packed.vertices[COLOUR + k * 2..COLOUR + k * 2 + 2].try_into().unwrap());
        assert_eq!([channel(0), channel(1), channel(2), channel(3)], [65535, 32768, 65535, 65535]);
        assert_eq!(packed.bounds, [0.5, 0.0, 0.5, 0.5f64.sqrt()]);
    }

    #[test]
    fn a_fan_is_packed_as_its_triangles_would_be_one_by_one() {
        let corner = |x: f32, z: f32, c: f32| Vertex { position: [x, 0.25 * x, z], colour: [c, 0.5, 0.25], custom: [3.0, 0.5, 1.0, 0.0], uv: [x, z] };
        let quad = [corner(0.0, 0.0, 0.1), corner(2.0, 0.0, 0.2), corner(2.0, 1.0, 0.3), corner(0.0, 1.5, 0.4)];
        let mut fan = Packer::with_room(0);
        fan.fan(&quad);
        let mut apart = Packer::with_room(0);
        apart.fan(&[quad[0], quad[1], quad[2]]);
        apart.fan(&[quad[0], quad[2], quad[3]]);
        let (fan, apart) = (fan.finish(), apart.finish());
        assert_eq!(fan.vertices.len(), 6 * VERTEX_STRIDE);
        assert_eq!(fan.vertices, apart.vertices);
        assert_eq!(fan.bounds, apart.bounds);
    }
}
