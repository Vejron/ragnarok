//! A tile's fences, walls and power lines (`Tile::lines`): posts, poles and walls as one solid mesh, the
//! wires as ribbons the shader turns to face the eye, and a game fence's netting as panels the shader
//! draws the mesh on. A fence has a post at each point of its line and a wall a block between each
//! two: the piece between two points is what breaks (`shared::world::line_piece_index`), and a broken
//! one is left out.
//!
//! The parts are made as the browser's engine makes its boxes and cylinders (`boxGeometry`,
//! `cylinderGeometry`, `Geometry.translate` and `rotate*`, `Geometry.merge`), rounded to `f32` after each
//! step as its arrays are, so both clients draw the same vertices.

use crate::buildings::linear;
use crate::js_hypot2;
use crate::relief::{Ground, height_in};
use shared::world::{LINE_FENCE_HIGH, LINE_GUARDRAIL, LINE_POWER, LINE_POWER_MAJOR, line_kind_def, line_piece_index};
use std::collections::HashSet;
use std::f64::consts::PI;

#[cfg(test)]
mod tests;

/// One fence, wall or power line of a tile, in metres.
#[derive(Clone, Debug, Default)]
pub struct Line {
    /// `LINE_*`.
    pub kind: u8,
    /// Its points `[x, z]`: a fence's posts, a power line's poles.
    pub points: Vec<[f64; 2]>,
    /// The height of the ground under each point.
    pub base: Vec<f64>,
    /// Whether a pole stands at the last point (`Line::end` in `shared::world`).
    pub end: bool,
}

/// One mesh of a tile's lines, as the engine's `GeometryData` has it: `colors` three a vertex on the
/// solid parts and four (colour and radius) on the wires, `custom` only on the wires, `uvs` only on the
/// netting, and `bounds` its bounding sphere `[x, y, z, radius]`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LineMesh {
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub colors: Option<Vec<f32>>,
    pub custom: Option<Vec<f32>>,
    pub uvs: Option<Vec<f32>>,
    pub indices: Vec<u32>,
    pub bounds: [f64; 4],
}

/// A tile's lines: its posts, poles and walls, its wires and its netting, each `None` where there is none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LineMeshes {
    pub solid: Option<LineMesh>,
    pub wire: Option<LineMesh>,
    pub net: Option<LineMesh>,
}

type V3 = [f64; 3];

/// Heights of a wire fence's strands, metres.
const STRANDS: [f64; 3] = [0.4, 0.75, 1.1];
/// Top of a game fence's netting, and its foot, metres.
const NET_TOP: f64 = 2.0;
const NET_FOOT: f64 = 0.05;
/// Sag of a power line's wires, as a share of the span.
const SAG: f64 = 0.018;
/// Sections of a sagging wire.
const WIRE_SECTIONS: u32 = 10;
/// A wire's radius is its colour's alpha times this, metres (`RADIUS_SCALE` in `lines.ts`, whose shader reads it).
const RADIUS_SCALE: f64 = 0.02;
/// How much further than its centre lines a wire is drawn, metres: pushed out to a pixel's width and swung by the wind.
const WIRE_REACH: f64 = 3.0;

const WOOD: u32 = 0x6b5a45;
const TARRED: u32 = 0x3d3328;
const STEEL: u32 = 0x8c9294;
const PORCELAIN: u32 = 0xd8dcd6;
const WIRE: u32 = 0x6e7376;
const CABLE: u32 = 0x55595b;
const GALVANISED: u32 = 0xa7adb0;
const STONE: u32 = 0x8d8a82;
const CAPSTONE: u32 = 0x9c9a93;

/// How far a post or wall goes into the ground, metres, as a wall's collider does (`SUNK` in `crates/sim/src/fences.rs`).
const SUNK: f64 = 0.4;
/// How far a wall's block reaches past each end, metres, so a corner is closed (`WALL_LAP` there).
const WALL_LAP: f64 = 0.1;
/// Height of the course of capping stones along a wall's top, and how far it stands out each side, metres.
const CAP_HEIGHT: f64 = 0.12;
const CAP_OUT: f64 = 0.05;
/// A guard rail's two rails, heights of their middles over the ground, and their square section, metres:
/// the bridge railing brought down to a road barrier's height, in galvanised steel.
const GUARD_RAILS: [f64; 2] = [0.69, 0.4];
const GUARD_RAIL_SIZE: f64 = 0.08;
/// A guard rail's post: its side, metres.
const GUARD_POST: f64 = 0.1;
/// How far over the ground a fence's or rail's foot must be to stand on a deck rather than on the
/// ground, metres: a guard rail across a road's deck over a cutting stands on the roadway.
const ON_DECK: f64 = 0.5;

/// A wire hung from a pole: where, `[across, up]` metres, and its radius, metres.
struct Hang {
    at: &'static [[f64; 2]],
    radius: f64,
}

/// The wires of a power line's kind, or none for any other line.
fn power_wires(kind: u8) -> &'static [Hang] {
    match kind {
        LINE_POWER => &[Hang { at: &[[-0.95, 9.25], [0.0, 9.8], [0.95, 9.25]], radius: 0.006 }],
        // The phases, then the earth wires over the top.
        LINE_POWER_MAJOR => &[Hang { at: &[[-5.0, 18.6], [0.0, 18.6], [5.0, 18.6]], radius: 0.014 }, Hang { at: &[[-4.5, 22.6], [4.5, 22.6]], radius: 0.006 }],
        _ => &[],
    }
}

/// `value` as the decimal it is written as: the client reads the line kinds' sizes from JSON, where an
/// `f32` is printed short (0.06, not 0.0599999986588955).
fn decimal(value: f32) -> f64 {
    value.to_string().parse().unwrap_or(f64::from(value))
}

fn f(value: f64) -> f32 {
    value as f32
}

/// A solid part in one colour, as the engine's `Geometry` holds it: every array `f32`.
struct Part {
    positions: Vec<f32>,
    normals: Vec<f32>,
    indices: Vec<u32>,
    color: [f64; 3],
}

impl Part {
    /// `boxGeometry(width, height, depth)`: six faces of four corners, centred on the origin.
    fn boxed(width: f64, height: f64, depth: f64, color: u32) -> Part {
        let (x, y, z) = (width / 2.0, height / 2.0, depth / 2.0);
        let faces: [(V3, [V3; 4]); 6] = [
            ([1.0, 0.0, 0.0], [[x, -y, z], [x, -y, -z], [x, y, -z], [x, y, z]]),
            ([-1.0, 0.0, 0.0], [[-x, -y, -z], [-x, -y, z], [-x, y, z], [-x, y, -z]]),
            ([0.0, 1.0, 0.0], [[-x, y, z], [x, y, z], [x, y, -z], [-x, y, -z]]),
            ([0.0, -1.0, 0.0], [[-x, -y, -z], [x, -y, -z], [x, -y, z], [-x, -y, z]]),
            ([0.0, 0.0, 1.0], [[-x, -y, z], [x, -y, z], [x, y, z], [-x, y, z]]),
            ([0.0, 0.0, -1.0], [[x, -y, -z], [-x, -y, -z], [-x, y, -z], [x, y, -z]]),
        ];
        let mut part = Part { positions: Vec::with_capacity(72), normals: Vec::with_capacity(72), indices: Vec::with_capacity(36), color: linear(color) };
        for (normal, corners) in faces {
            let base = (part.positions.len() / 3) as u32;
            for c in corners {
                part.positions.extend(c.map(f));
                part.normals.extend(normal.map(f));
            }
            part.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        part
    }

    /// `cylinderGeometry(top, bottom, height, segments)`: upright, centred on the origin, capped where it has a radius.
    fn cylinder(top: f64, bottom: f64, height: f64, segments: u32, color: u32) -> Part {
        let mut part = Part { positions: Vec::new(), normals: Vec::new(), indices: Vec::new(), color: linear(color) };
        let half = height / 2.0;
        let slope = (bottom - top) / height;
        let turn = |i: u32| f64::from(i) / f64::from(segments) * PI * 2.0;
        for i in 0..=segments {
            let t = turn(i);
            let (sin, cos) = (libm::sin(t), libm::cos(t));
            let len = js_hypot2(1.0, slope);
            part.positions.extend([top * sin, half, top * cos, bottom * sin, -half, bottom * cos].map(f));
            part.normals.extend([sin / len, slope / len, cos / len, sin / len, slope / len, cos / len].map(f));
        }
        for i in 0..segments {
            let a = i * 2;
            part.indices.extend([a, a + 1, a + 3, a, a + 3, a + 2]);
        }
        for (y, r, ny) in [(half, top, 1.0), (-half, bottom, -1.0)] {
            if r <= 0.0 {
                continue;
            }
            let centre = (part.positions.len() / 3) as u32;
            part.positions.extend([0.0, y, 0.0].map(f));
            part.normals.extend([0.0, ny, 0.0].map(f));
            for i in 0..=segments {
                let t = turn(i);
                part.positions.extend([r * libm::sin(t), y, r * libm::cos(t)].map(f));
                part.normals.extend([0.0, ny, 0.0].map(f));
            }
            for i in 0..segments {
                if ny > 0.0 {
                    part.indices.extend([centre, centre + 1 + i, centre + 2 + i]);
                } else {
                    part.indices.extend([centre, centre + 2 + i, centre + 1 + i]);
                }
            }
        }
        part
    }

    fn translate(mut self, x: f64, y: f64, z: f64) -> Part {
        for p in self.positions.chunks_exact_mut(3) {
            p[0] = f(f64::from(p[0]) + x);
            p[1] = f(f64::from(p[1]) + y);
            p[2] = f(f64::from(p[2]) + z);
        }
        self
    }

    /// Turns the positions and normals by `angle` radians about axis `axis` (0 X, 1 Y, 2 Z), right-handed.
    fn rotate(mut self, axis: usize, angle: f64) -> Part {
        let (c, s) = (libm::cos(angle), libm::sin(angle));
        let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
        for array in [&mut self.positions, &mut self.normals] {
            for p in array.chunks_exact_mut(3) {
                let (u, v) = (f64::from(p[a]), f64::from(p[b]));
                p[a] = f(u * c - v * s);
                p[b] = f(u * s + v * c);
            }
        }
        self
    }

    fn rotate_y(self, angle: f64) -> Part {
        self.rotate(1, angle)
    }

    fn rotate_z(self, angle: f64) -> Part {
        self.rotate(2, angle)
    }
}

/// A post from `y` down into the ground and `height` up.
fn post(x: f64, y: f64, z: f64, height: f64, radius: f64, color: u32, sides: u32) -> Part {
    Part::cylinder(radius * 0.85, radius, height + SUNK, sides, color).translate(x, y + (height - SUNK) / 2.0, z)
}

/// A box `width` across the line at `yaw`, centred at `(x, y, z)` (`beam` in `lines.ts`).
#[allow(clippy::too_many_arguments)]
fn beam(x: f64, y: f64, z: f64, yaw: f64, width: f64, height: f64, depth: f64, color: u32) -> Part {
    Part::boxed(depth, height, width, color).rotate_y(yaw).translate(x, y, z)
}

/// The length, heading and slope of the piece from `a` to `b`, and its middle.
fn piece(a: V3, b: V3) -> (f64, f64, f64, V3) {
    let flat = js_hypot2(b[0] - a[0], b[2] - a[2]);
    let length = js_hypot2(flat, b[1] - a[1]);
    // A box's X runs along the piece: tilted about Z to the slope, then turned about Y to its heading.
    let yaw = libm::atan2(-(b[2] - a[2]), b[0] - a[0]);
    let pitch = libm::atan2(b[1] - a[1], flat);
    (length, yaw, pitch, [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0])
}

/// A block of a wall from `a` to `b` (each on the ground): `height` tall and `half` to each side,
/// tilted to the slope, with a course of capping stones along its top.
fn wall_block(a: V3, b: V3, height: f64, half: f64, parts: &mut Vec<Part>) {
    let (length, yaw, pitch, mid) = piece(a, b);
    let body = height - CAP_HEIGHT;
    let course = |y0: f64, y1: f64, width: f64, color: u32| Part::boxed(length + WALL_LAP * 2.0, y1 - y0, width, color).translate(0.0, (y0 + y1) / 2.0, 0.0).rotate_z(pitch).rotate_y(yaw).translate(mid[0], mid[1], mid[2]);
    parts.push(course(-SUNK, body, half * 2.0, STONE));
    parts.push(course(body, height, (half + CAP_OUT) * 2.0, CAPSTONE));
}

/// A guard rail's piece from `a` to `b` (each on the ground): its rails, tilted to the slope, lapping past each end.
fn guard_rails(a: V3, b: V3, parts: &mut Vec<Part>) {
    let (length, yaw, pitch, mid) = piece(a, b);
    for y in GUARD_RAILS {
        parts.push(Part::boxed(length + GUARD_RAIL_SIZE, GUARD_RAIL_SIZE, GUARD_RAIL_SIZE, GALVANISED).translate(0.0, y, 0.0).rotate_z(pitch).rotate_y(yaw).translate(mid[0], mid[1], mid[2]));
    }
}

/// The parts of one pole or pylon at `(x, y, z)`, its crossarm at `yaw`.
fn pole(kind: u8, x: f64, y: f64, z: f64, yaw: f64, parts: &mut Vec<Part>) {
    let side = |across: f64| (x + libm::sin(yaw) * across, z + libm::cos(yaw) * across);
    if kind == LINE_POWER {
        parts.push(post(x, y, z, 9.5, 0.13, TARRED, 7));
        parts.push(beam(x, y + 8.9, z, yaw, 2.3, 0.12, 0.12, STEEL));
        for &[across, up] in power_wires(LINE_POWER)[0].at {
            let (px, pz) = side(across);
            let foot = if across == 0.0 { 9.5 } else { 8.96 };
            parts.push(Part::cylinder(0.05, 0.07, up - foot, 6, PORCELAIN).translate(px, y + (foot + up) / 2.0, pz));
        }
        return;
    }
    // A portal pylon: two legs and a beam, the phases hanging from strings of insulators.
    for across in [-5.8, 5.8] {
        let (px, pz) = side(across);
        parts.push(Part::cylinder(0.35, 0.6, 23.4, 4, STEEL).translate(px, y + 11.3, pz));
    }
    parts.push(beam(x, y + 22.0, z, yaw, 13.0, 0.9, 0.9, STEEL));
    for &[across, _] in power_wires(LINE_POWER_MAJOR)[0].at {
        let (px, pz) = side(across);
        parts.push(Part::cylinder(0.12, 0.12, 3.0, 6, PORCELAIN).translate(px, y + 20.05, pz));
    }
}

/// The direction across a power line at pole `i`: square to the line, halfway between its spans at a bend.
fn crossing(points: &[[f64; 2]], i: usize) -> f64 {
    let heading = |a: [f64; 2], b: [f64; 2]| libm::atan2(b[1] - a[1], b[0] - a[0]);
    let back = (i > 0).then(|| heading(points[i - 1], points[i]));
    let ahead = (i + 1 < points.len()).then(|| heading(points[i], points[i + 1]));
    let mean = match (back, ahead) {
        (None, Some(ahead)) => ahead,
        (Some(back), None) => back,
        (Some(back), Some(ahead)) => back + libm::atan2(libm::sin(ahead - back), libm::cos(ahead - back)) / 2.0,
        (None, None) => 0.0,
    };
    // The engine's `rotateY` turns +Z toward +X, and the beam is wide along Z.
    -mean
}

/// Where a post of a fence, wall or rail stands, `(x, z)` with its foot at `base`: on the tile's own
/// ground, or on `base` where that is a deck well over the ground, or where the world is flat.
fn ground_at(ground: Option<&Ground>, x: f64, z: f64, base: f64) -> f64 {
    let Some(ground) = ground else { return base };
    let under = height_in(ground, x, z);
    if base > under + ON_DECK { base } else { under }
}

/// The bounding sphere of `positions`, as the engine's `Geometry.computeBounds` works it out.
fn bounds_of(positions: &[f32]) -> [f64; 4] {
    if positions.is_empty() {
        return [0.0; 4];
    }
    let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in positions.chunks_exact(3) {
        for k in 0..3 {
            let v = f64::from(p[k]);
            if v < min[k] {
                min[k] = v;
            }
            if v > max[k] {
                max[k] = v;
            }
        }
    }
    let centre = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0, (min[2] + max[2]) / 2.0];
    let mut r2: f64 = 0.0;
    for p in positions.chunks_exact(3) {
        let (dx, dy, dz) = (f64::from(p[0]) - centre[0], f64::from(p[1]) - centre[1], f64::from(p[2]) - centre[2]);
        r2 = crate::js_max(r2, dx * dx + dy * dy + dz * dz);
    }
    [centre[0], centre[1], centre[2], r2.sqrt()]
}

/// The solid parts as one mesh, in order (`Geometry.merge`).
fn merged(parts: &[Part]) -> LineMesh {
    let mut mesh = LineMesh { colors: Some(Vec::new()), ..Default::default() };
    let colors = mesh.colors.as_mut().unwrap();
    for part in parts {
        let first = (mesh.positions.len() / 3) as u32;
        mesh.positions.extend_from_slice(&part.positions);
        mesh.normals.extend_from_slice(&part.normals);
        let c = part.color.map(f);
        for _ in 0..part.positions.len() / 3 {
            colors.extend(c);
        }
        mesh.indices.extend(part.indices.iter().map(|i| i + first));
    }
    mesh.bounds = bounds_of(&mesh.positions);
    mesh
}

/// Wire ribbons: each vertex on the wire's centre line, pushed out to the side in the shader.
#[derive(Default)]
pub struct Wires {
    positions: Vec<f64>,
    colors: Vec<f64>,
    custom: Vec<f64>,
    indices: Vec<u32>,
}

impl Wires {
    /// A wire from `a` to `b`, sagging `sag` metres mid-span, of `radius` metres, in `sections`.
    pub fn add(&mut self, a: V3, b: V3, sag: f64, radius: f64, color: u32, sections: u32) {
        let c = linear(color);
        let first = (self.positions.len() / 3) as u32;
        for i in 0..=sections {
            let t = f64::from(i) / f64::from(sections);
            let drop = 4.0 * sag * t * (1.0 - t);
            let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t - drop, a[2] + (b[2] - a[2]) * t];
            // The slope of the sagging wire here, and how free it is to swing.
            let tangent = [b[0] - a[0], b[1] - a[1] - 4.0 * sag * (1.0 - 2.0 * t), b[2] - a[2]];
            let swing = if sag > 0.0 { 4.0 * t * (1.0 - t) } else { 0.0 };
            for side in [-1.0, 1.0] {
                self.positions.extend(p);
                self.colors.extend([c[0], c[1], c[2], radius / RADIUS_SCALE]);
                self.custom.extend([tangent[0], tangent[1], tangent[2], side * (1.0 + swing)]);
            }
            if i > 0 {
                let k = first + (i - 1) * 2;
                self.indices.extend([k, k + 1, k + 2, k + 1, k + 3, k + 2]);
            }
        }
    }

    /// The ribbons as a mesh, `None` with no wire.
    pub fn mesh(self) -> Option<LineMesh> {
        if self.indices.is_empty() {
            return None;
        }
        let positions: Vec<f32> = self.positions.iter().map(|&v| f(v)).collect();
        let normals = (0..positions.len()).map(|k| if k % 3 == 1 { 1.0 } else { 0.0 }).collect();
        let mut bounds = bounds_of(&positions);
        bounds[3] += WIRE_REACH;
        Some(LineMesh {
            positions,
            normals,
            colors: Some(self.colors.iter().map(|&v| f(v)).collect()),
            custom: Some(self.custom.iter().map(|&v| f(v)).collect()),
            uvs: None,
            indices: self.indices,
            bounds,
        })
    }
}

/// A game fence's netting: one panel between each pair of posts, its uv metres along and up.
#[derive(Default)]
struct Netting {
    positions: Vec<f64>,
    normals: Vec<f64>,
    uvs: Vec<f64>,
    indices: Vec<u32>,
    run: f64,
}

impl Netting {
    fn add(&mut self, a: V3, b: V3) {
        let length = js_hypot2(b[0] - a[0], b[2] - a[2]);
        if length < 1e-3 {
            return;
        }
        let n = [-(b[2] - a[2]) / length, 0.0, (b[0] - a[0]) / length];
        let k = (self.positions.len() / 3) as u32;
        for (p, u) in [(a, self.run), (b, self.run + length)] {
            self.positions.extend([p[0], p[1] + NET_FOOT, p[2], p[0], p[1] + NET_TOP, p[2]]);
            self.normals.extend(n);
            self.normals.extend(n);
            self.uvs.extend([u, NET_FOOT, u, NET_TOP]);
        }
        self.indices.extend([k, k + 2, k + 1, k + 1, k + 2, k + 3]);
        self.run += length;
    }

    fn mesh(self) -> Option<LineMesh> {
        if self.indices.is_empty() {
            return None;
        }
        let positions: Vec<f32> = self.positions.iter().map(|&v| f(v)).collect();
        let bounds = bounds_of(&positions);
        Some(LineMesh { positions, normals: self.normals.iter().map(|&v| f(v)).collect(), colors: None, custom: None, uvs: Some(self.uvs.iter().map(|&v| f(v)).collect()), indices: self.indices, bounds })
    }
}

/// The meshes of a tile's fences, walls and power lines, standing on `ground` (`None` where the world
/// is flat); the pieces in `gone` (`line_piece_index`) are broken and left out. `None` with no lines.
pub fn line_meshes(lines: &[Line], ground: Option<&Ground>, gone: &HashSet<u32>) -> Option<LineMeshes> {
    if lines.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    let mut wires = Wires::default();
    let mut net = Netting::default();
    for (number, line) in lines.iter().enumerate() {
        let points = &line.points;
        if points.len() < 2 {
            continue;
        }
        if let Some(def) = line_kind_def(line.kind) {
            let (height, half) = (decimal(def.height), decimal(def.half));
            // Whether the piece after point `i` stands.
            let stands = |i: isize| i >= 0 && (i as usize) < points.len() - 1 && !gone.contains(&line_piece_index(number, i as usize));
            let posts: Vec<V3> = points.iter().enumerate().map(|(i, &[x, z])| [x, ground_at(ground, x, z, line.base.get(i).copied().unwrap_or(0.0)), z]).collect();
            let high = line.kind == LINE_FENCE_HIGH;
            let guard = line.kind == LINE_GUARDRAIL;
            net.run = 0.0;
            for (i, &at) in posts.iter().enumerate() {
                let [x, y, z] = at;
                let k = i as isize;
                // A post stands while a piece on either side of it does.
                if (!def.wall || guard) && (stands(k - 1) || stands(k)) {
                    parts.push(if guard {
                        Part::boxed(GUARD_POST, height + SUNK, GUARD_POST, GALVANISED).translate(x, y + (height - SUNK) / 2.0, z)
                    } else {
                        post(x, y, z, if high { 2.2 } else { 1.25 }, if high { 0.07 } else { 0.05 }, WOOD, 6)
                    });
                }
                let Some(&next) = posts.get(i + 1) else { continue };
                if !stands(k) {
                    continue;
                }
                if guard {
                    guard_rails(at, next, &mut parts);
                } else if def.wall {
                    wall_block(at, next, height, half, &mut parts);
                } else if high {
                    net.add(at, next);
                    wires.add([x, y + NET_TOP + 0.05, z], [next[0], next[1] + NET_TOP + 0.05, next[2]], 0.0, 0.002, WIRE, 1);
                } else {
                    for h in STRANDS {
                        wires.add([x, y + h, z], [next[0], next[1] + h, next[2]], 0.0, 0.0018, WIRE, 1);
                    }
                }
            }
            continue;
        }
        let hangs = power_wires(line.kind);
        if hangs.is_empty() {
            continue;
        }
        let yaws: Vec<f64> = (0..points.len()).map(|i| crossing(points, i)).collect();
        let at = |i: usize, across: f64, up: f64| [points[i][0] + libm::sin(yaws[i]) * across, line.base[i] + up, points[i][1] + libm::cos(yaws[i]) * across];
        for i in 0..points.len() {
            if i < points.len() - 1 || line.end {
                pole(line.kind, points[i][0], line.base[i], points[i][1], yaws[i], &mut parts);
            }
            if i == 0 {
                continue;
            }
            let span = js_hypot2(points[i][0] - points[i - 1][0], points[i][1] - points[i - 1][1]);
            for hang in hangs {
                for &[across, up] in hang.at {
                    wires.add(at(i - 1, across, up), at(i, across, up), span * SAG, hang.radius, CABLE, WIRE_SECTIONS);
                }
            }
        }
    }
    Some(LineMeshes { solid: (!parts.is_empty()).then(|| merged(&parts)), wire: wires.mesh(), net: net.mesh() })
}
