//! Small geometry helpers for drawing buildings from their looks: windows, eaves, glass and the
//! walls' inner faces. Ported from `client/src/render/geom.ts` to the bit.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

use crate::{js_hypot3, js_round};

/// A point, metres.
pub type P = [f64; 3];
/// A polygon, its corners in order round it.
pub type Poly = Vec<P>;
/// A linear colour.
pub type Rgb = [f64; 3];

/// How near a plane a point counts as on it, metres.
pub const EPS: f64 = 1e-4;

/// A fast hash for the small integer keys of the meshing (cells, corners in millimetres, a vertex's
/// bits), Fx's: the standard one is built to stand up to chosen keys, and was a tenth of a redraw. What a map is read
/// back in never depends on the hash, so the drawing is the same.
#[derive(Default, Clone, Copy)]
pub struct Fx(u64);

impl Hasher for Fx {
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut word = [0u8; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            self.write_u64(u64::from_le_bytes(word));
        }
    }

    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    fn write_i64(&mut self, v: i64) {
        self.write_u64(v as u64);
    }

    fn write_usize(&mut self, v: usize) {
        self.write_u64(v as u64);
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

/// A map hashed with `Fx`.
pub type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<Fx>>;
/// A set hashed with `Fx`.
pub type FastSet<K> = HashSet<K, BuildHasherDefault<Fx>>;

/// FNV-1a's step over the two words of `v`'s bits, `-0` taken as `0`.
fn mix(h: u32, v: f64) -> u32 {
    let bits = (v + 0.0).to_bits();
    let h = (h ^ bits as u32).wrapping_mul(0x0100_0193);
    (h ^ (bits >> 32) as u32).wrapping_mul(0x0100_0193)
}

/// A number in [0, 1) from a point, the same on every client: a hash of the numbers' bits (`hash` in `geom.ts`).
pub fn hash(x: f64, y: f64, z: f64, salt: f64) -> f64 {
    let mut h = mix(mix(mix(mix(0x811c_9dc5, x), y), z), salt);
    h = (h ^ (h >> 16)).wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 13)).wrapping_mul(0xc2b2_ae35);
    f64::from(h ^ (h >> 16)) / 4_294_967_296.0
}

/// The key of a point, to the millimetre.
pub type Key = [i64; 3];

pub fn key_of(p: P) -> Key {
    p.map(|v| js_round(v * 1000.0) as i64)
}

/// The key of the edge `a b`, the same either way round.
pub fn edge_key(a: P, b: P) -> [Key; 2] {
    let (ka, kb) = (key_of(a), key_of(b));
    if ka < kb { [ka, kb] } else { [kb, ka] }
}

/// The unit normal `poly` winds towards, by Newell's method: sound for any planar polygon, slivers included.
pub fn normal_of(poly: &[P]) -> P {
    let (mut nx, mut ny, mut nz) = (0.0, 0.0, 0.0);
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        nx += (a[1] - b[1]) * (a[2] + b[2]);
        ny += (a[2] - b[2]) * (a[0] + b[0]);
        nz += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let l = or_one(js_hypot3(nx, ny, nz));
    [nx / l, ny / l, nz / l]
}

/// `x || 1`: a length of zero (or NaN) taken as one.
pub fn or_one(x: f64) -> f64 {
    if x == 0.0 || x.is_nan() { 1.0 } else { x }
}

pub fn centre_of(poly: &[P]) -> P {
    let mut c = [0.0; 3];
    let n = poly.len() as f64;
    for p in poly {
        for a in 0..3 {
            c[a] += p[a] / n;
        }
    }
    c
}

pub fn add(a: P, b: P, k: f64) -> P {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}

pub fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: P, b: P) -> P {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn unit(a: P) -> P {
    let l = or_one(js_hypot3(a[0], a[1], a[2]));
    [a[0] / l, a[1] / l, a[2] / l]
}

pub fn lerp(a: P, b: P, t: f64) -> P {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// `poly` cut by the plane `axis = at` into the part below and the part above; either may be empty (`split`).
pub fn split(poly: &[P], axis: usize, at: f64) -> (Poly, Poly) {
    // A plane adds at most two corners to a convex piece, so neither side grows past this.
    let (mut below, mut above) = (Vec::with_capacity(poly.len() + 2), Vec::with_capacity(poly.len() + 2));
    let side = |p: P| {
        if p[axis] - at > EPS {
            1
        } else if p[axis] - at < -EPS {
            -1
        } else {
            0
        }
    };
    let mut all_on = true;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let (sa, sb) = (side(a), side(b));
        if sa != 0 {
            all_on = false;
        }
        if sa <= 0 {
            below.push(a);
        }
        if sa >= 0 {
            above.push(a);
        }
        if sa * sb < 0 {
            let t = (at - a[axis]) / (b[axis] - a[axis]);
            let mut cut = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
            cut[axis] = at;
            below.push(cut);
            above.push(cut);
        }
    }
    if all_on {
        return (Vec::new(), poly.to_vec());
    }
    (if below.len() >= 3 { below } else { Vec::new() }, if above.len() >= 3 { above } else { Vec::new() })
}

/// `poly` cut by the plane `n · p = d` into the part behind (`n · p < d`) and the part in front; either may be empty.
pub fn split_plane(poly: &[P], n: P, d: f64) -> (Poly, Poly) {
    let (mut behind, mut front) = (Vec::new(), Vec::new());
    let side = |p: P| {
        if dot(p, n) - d > EPS {
            1
        } else if dot(p, n) - d < -EPS {
            -1
        } else {
            0
        }
    };
    let mut all_on = true;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let (sa, sb) = (side(a), side(b));
        if sa != 0 {
            all_on = false;
        }
        if sa <= 0 {
            behind.push(a);
        }
        if sa >= 0 {
            front.push(a);
        }
        if sa * sb < 0 {
            let t = (d - dot(a, n)) / (dot(b, n) - dot(a, n));
            let cut = lerp(a, b, t);
            behind.push(cut);
            front.push(cut);
        }
    }
    if all_on {
        return (Vec::new(), poly.to_vec());
    }
    (if behind.len() >= 3 { behind } else { Vec::new() }, if front.len() >= 3 { front } else { Vec::new() })
}

type Q = [f64; 2];

fn twice(ring: &[Q]) -> f64 {
    let mut sum = 0.0;
    for (i, &[ax, az]) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        sum += ax * b[1] - b[0] * az;
    }
    sum
}

/// `ring` with each of `holes` let into it (`joinHoles`): one ring that runs round `ring`, in along a
/// cut to a hole, round the hole the other way and back out along the same cut. A cut is the shortest
/// line from a corner of a hole to a corner of the ring that crosses no side of either. A hole no cut
/// reaches is left filled.
pub fn join_holes(ring: &[Q], holes: &[Vec<Q>]) -> Vec<Q> {
    let mut out: Vec<Q> = if twice(ring) < 0.0 { ring.iter().rev().copied().collect() } else { ring.to_vec() };
    let mut left: Vec<Vec<Q>> = holes.iter().filter(|h| h.len() >= 3).map(|h| if twice(h) > 0.0 { h.iter().rev().copied().collect() } else { h.clone() }).collect();
    let cross = |o: Q, s: Q, t: Q| (s[0] - o[0]) * (t[1] - o[1]) - (s[1] - o[1]) * (t[0] - o[0]);
    let on = |o: Q, s: Q, t: Q| t[0] >= o[0].min(s[0]) - 1e-9 && t[0] <= o[0].max(s[0]) + 1e-9 && t[1] >= o[1].min(s[1]) - 1e-9 && t[1] <= o[1].max(s[1]) + 1e-9;
    let meet = |p: Q, q: Q, a: Q, b: Q| {
        let (d1, d2, d3, d4) = (cross(a, b, p), cross(a, b, q), cross(p, q, a), cross(p, q, b));
        if ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0)) && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0)) {
            return true;
        }
        (d1.abs() < 1e-9 && on(a, b, p)) || (d2.abs() < 1e-9 && on(a, b, q)) || (d3.abs() < 1e-9 && on(p, q, a)) || (d4.abs() < 1e-9 && on(p, q, b))
    };
    let same = |a: Q, b: Q| a[0] == b[0] && a[1] == b[1];
    while !left.is_empty() {
        let mut best: Option<(f64, usize, usize, usize)> = None;
        for (y, hole) in left.iter().enumerate() {
            for (j, &h) in hole.iter().enumerate() {
                for (i, &p) in out.iter().enumerate() {
                    let length = (p[0] - h[0]).powi(2) + (p[1] - h[1]).powi(2);
                    if length == 0.0 || best.is_some_and(|b| length >= b.0) {
                        continue;
                    }
                    // A side that ends at the cut's own end is not crossed by it, unless it runs along it.
                    let crosses = |edges: &[Q]| {
                        edges.iter().enumerate().any(|(k, &a)| {
                            let b = edges[(k + 1) % edges.len()];
                            let (sa, sb) = (same(a, p) || same(a, h), same(b, p) || same(b, h));
                            if sa && sb {
                                false
                            } else if sa {
                                meet(p, h, b, b)
                            } else if sb {
                                meet(p, h, a, a)
                            } else {
                                meet(p, h, a, b)
                            }
                        })
                    };
                    if !crosses(&out) && !left.iter().any(|edges| crosses(edges)) {
                        best = Some((length, y, j, i));
                    }
                }
            }
        }
        let Some((_, y, j, i)) = best else { break };
        let hole = left.remove(y);
        let mut joined = out[..=i].to_vec();
        joined.extend((0..=hole.len()).map(|k| hole[(j + k) % hole.len()]));
        joined.extend_from_slice(&out[i..]);
        out = joined;
    }
    out
}

/// A simple polygon in the plane (points `[x, z]`, either way round) as triangles by ear clipping
/// (`triangulate`): indices into `ring`, three a triangle, wound as the ring is. A ring it cannot clip
/// falls back to a fan.
pub fn triangulate(ring: &[Q]) -> Vec<usize> {
    let n = ring.len();
    if n < 3 {
        return Vec::new();
    }
    let mut area = 0.0;
    for i in 0..n {
        let ([ax, az], [bx, bz]) = (ring[i], ring[(i + 1) % n]);
        area += ax * bz - bx * az;
    }
    let sign = if area >= 0.0 { 1.0 } else { -1.0 };
    let mut left: Vec<usize> = (0..n).collect();
    let mut out = Vec::new();
    let cross2 = |a: usize, b: usize, c: usize| {
        let ([ax, az], [bx, bz], [cx, cz]) = (ring[a], ring[b], ring[c]);
        (bx - ax) * (cz - az) - (bz - az) * (cx - ax)
    };
    let inside = |a: usize, b: usize, c: usize, p: usize| cross2(a, b, p) * sign >= -1e-9 && cross2(b, c, p) * sign >= -1e-9 && cross2(c, a, p) * sign >= -1e-9;
    // A corner at the same place as one of the ear's own is the other end of a cut to a hole, not in its way.
    let apart = |p: usize, q: usize| ring[p][0] != ring[q][0] || ring[p][1] != ring[q][1];
    let mut guard = 0;
    while left.len() > 3 && guard < n * n {
        guard += 1;
        let mut clipped = false;
        for i in 0..left.len() {
            let (a, b, c) = (left[(i + left.len() - 1) % left.len()], left[i], left[(i + 1) % left.len()]);
            if cross2(a, b, c) * sign <= 1e-9 {
                continue;
            }
            if left.iter().any(|&p| apart(p, a) && apart(p, b) && apart(p, c) && inside(a, b, c, p)) {
                continue;
            }
            out.extend([a, b, c]);
            left.remove(i);
            clipped = true;
            break;
        }
        if !clipped {
            break;
        }
    }
    if left.len() == 3 {
        out.extend([left[0], left[1], left[2]]);
    } else {
        for i in 1..left.len().saturating_sub(1) {
            out.extend([left[0], left[i], left[i + 1]]);
        }
    }
    out
}
