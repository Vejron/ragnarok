//! The trees' and rocks' shapes, after `client/src/render/trees.ts` and `rocks.ts`, from what both
//! clients draw them of (`looks::trees`): each in unit space (its foot at the origin, `y` 0 to 1 over
//! its height, its crown's radius 1), at three levels of detail. A tree is one of them scaled by its crown and height. Near, a broadleaf's crown is clumps of
//! leaves round a dark core and a spruce is tiers of drooping boughs; further off they are the plain
//! balls and cones. A rock is a ball cut by a few planes. A trunk says how far round it each corner is
//! and which bark it wears, for the shader's pattern. The browser's tufts of leaves and limbs are not
//! built here. Every shade is laid on in linear light, as the browser lays it, though a corner keeps its
//! colour as sRGB.

use crate::arena::Vertex;
use crate::engine::MeshData;
use looks::trees::{Carving, LEAVES, Leafy, Part, SPRUCE, TRUNK_BARK, TRUNK_BIRCH, carvings, foot_light, leaf_light, leafy, parts, rock_seed};
use shared::world::{TREE_KINDS, TREE_ROCK_BOULDER, TREE_ROCK_SLAB, TREE_SPRUCE};

/// The levels of detail a kind is built at: as seen near, further off, and far off and in the shadow map.
pub const LEVELS: usize = 3;

/// The parts drawn at `level`. Far off, a tree's crowns are one crown round them all and its cones one
/// cone, in the colour of the widest (`partsAt`).
fn parts_at(parts: &[Part], level: usize) -> Vec<Part> {
    if level < LEVELS - 1 {
        return parts.to_vec();
    }
    let mut out: Vec<Part> = parts.iter().copied().filter(|part| matches!(part, Part::Trunk { .. })).collect();
    let (mut widest, mut low, mut high) = (None, f32::MAX, f32::MIN);
    for part in parts {
        if let Part::Crown { colour, y, rx, ry, .. } = *part {
            low = low.min(y - ry);
            high = high.max(y + ry);
            if widest.is_none_or(|(_, width)| rx > width) {
                widest = Some((colour, rx));
            }
        }
    }
    if let Some((colour, rx)) = widest {
        out.push(Part::Crown { colour, x: 0.0, y: (low + high) / 2.0, z: 0.0, rx, ry: (high - low) / 2.0 });
    }
    let (mut widest, mut low, mut high) = (None, f32::MAX, f32::MIN);
    for part in parts {
        if let Part::Cone { colour, y0, y1, radius } = *part {
            low = low.min(y0);
            high = high.max(y1);
            if widest.is_none_or(|(_, width)| radius > width) {
                widest = Some((colour, radius));
            }
        }
    }
    if let Some((colour, radius)) = widest {
        out.push(Part::Cone { colour, y0: low, y1: high, radius });
    }
    out
}

/// A shape's corners and its triangles.
type Shape = (Vec<[f32; 3]>, Vec<[u32; 3]>);

/// Twenty triangles on the unit sphere, each cut in four `times` over: 80 and 320.
fn icosphere(times: u32) -> Shape {
    let t = (1.0 + 5f32.sqrt()) / 2.0;
    let mut points: Vec<[f32; 3]> = vec![[-1.0, t, 0.0], [1.0, t, 0.0], [-1.0, -t, 0.0], [1.0, -t, 0.0], [0.0, -1.0, t], [0.0, 1.0, t], [0.0, -1.0, -t], [0.0, 1.0, -t], [t, 0.0, -1.0], [t, 0.0, 1.0], [-t, 0.0, -1.0], [-t, 0.0, 1.0]];
    #[rustfmt::skip]
    let mut triangles: Vec<[u32; 3]> = vec![[0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11], [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8], [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9], [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1]];
    let onto_sphere = |p: [f32; 3]| {
        let length = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        p.map(|c| c / length)
    };
    for point in &mut points {
        *point = onto_sphere(*point);
    }
    for _ in 0..times {
        let mut middles = std::collections::HashMap::new();
        let mut middle = |points: &mut Vec<[f32; 3]>, a: u32, b: u32| {
            *middles.entry((a.min(b), a.max(b))).or_insert_with(|| {
                let (p, q) = (points[a as usize], points[b as usize]);
                points.push(onto_sphere([p[0] + q[0], p[1] + q[1], p[2] + q[2]]));
                points.len() as u32 - 1
            })
        };
        triangles = triangles
            .iter()
            .flat_map(|&[a, b, c]| {
                let (ab, bc, ca) = (middle(&mut points, a, b), middle(&mut points, b, c), middle(&mut points, c, a));
                [[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]
            })
            .collect();
    }
    (points, triangles)
}

/// Twelve triangles on the unit sphere: a hexagon round the middle with a point above and below.
fn bipyramid() -> Shape {
    let mut points: Vec<[f32; 3]> = (0..6).map(|i| (i as f32 / 6.0 * std::f32::consts::TAU).sin_cos()).map(|(sin, cos)| [sin, 0.0, cos]).collect();
    points.extend([[0.0, 1.0, 0.0], [0.0, -1.0, 0.0]]);
    let triangles = (0..6u32).flat_map(|i| [[6, i, (i + 1) % 6], [7, (i + 1) % 6, i]]).collect();
    (points, triangles)
}

/// The side of an upright tube from `y0`, `bottom` wide, to `y1`, `top` wide: a cone when `top` is 0.
fn tube(top: f32, bottom: f32, y0: f32, y1: f32, sides: u32) -> Shape {
    let ring = |radius: f32, y: f32| (0..sides).map(move |i| (i as f32 / sides as f32 * std::f32::consts::TAU).sin_cos()).map(move |(sin, cos)| [radius * sin, y, radius * cos]);
    let mut points: Vec<[f32; 3]> = ring(bottom, y0).collect();
    if top <= 0.0 {
        points.push([0.0, y1, 0.0]);
        return (points, (0..sides).map(|i| [sides, i, (i + 1) % sides]).collect());
    }
    points.extend(ring(top, y1));
    let triangles = (0..sides).flat_map(|i| [[sides + i, i, (i + 1) % sides], [sides + i, (i + 1) % sides, sides + (i + 1) % sides]]).collect();
    (points, triangles)
}

/// The barks the shader draws a pattern on (`BARK_PINE` and `BARK_BIRCH` in `trees.ts`), as a
/// trunk's corners carry them in their normal's spare byte; 0 is no bark.
pub const BARK_PINE: i8 = 1;
pub const BARK_BIRCH: i8 = 2;

/// The bark a trunk of `colour` wears: it is told by its colour, as in the browser.
fn bark_of(colour: u32) -> Option<i8> {
    match colour {
        TRUNK_BARK => Some(BARK_PINE),
        TRUNK_BIRCH => Some(BARK_BIRCH),
        _ => None,
    }
}

/// Adds a trunk in `bark` (`barkTube` in `trees.ts`): a tube as `tube` makes, whose rings have their
/// first corner twice, so that how far round the trunk a corner is, kept in its colour's spare byte,
/// runs from 0 to 1 with no seam. Every corner keeps the trunk's radius at its foot, ten thousandths of
/// the crown's radius, in its first extra number: a birch's bark is laid round it by that girth all the
/// way up. Its normals point straight out, and the far shape, which is never near enough to show bark,
/// has none of it.
#[allow(clippy::too_many_arguments)]
fn bark_tube(mesh: &mut MeshData, top: f32, bottom: f32, y0: f32, y1: f32, sides: u32, colour: u32, bark: i8) {
    let first = mesh.vertices.len() as u32;
    let girth = (bottom * 1e4).round() as u16;
    for (radius, y) in [(bottom, y0), (top, y1)] {
        for i in 0..=sides {
            let (sin, cos) = (i as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
            let around = (i as f32 / sides as f32 * 255.0).round() as u8;
            mesh.vertices.push(Vertex { position: [radius * sin, y, radius * cos], normal: [(sin * 127.0).round() as i8, 0, (cos * 127.0).round() as i8, bark], colour: [(colour >> 16) as u8, (colour >> 8) as u8, colour as u8, around], extra: [girth, 0, 0, 0] });
        }
    }
    let ring = sides + 1;
    mesh.indices.extend((0..sides).flat_map(|i| [ring + i, i, i + 1, ring + i, i + 1, ring + i + 1]).map(|index| first + index));
}

/// A flat end of a tube: a fan `radius` wide at `y`.
fn cap(radius: f32, y: f32, sides: u32) -> Shape {
    let mut points: Vec<[f32; 3]> = (0..sides).map(|i| (i as f32 / sides as f32 * std::f32::consts::TAU).sin_cos()).map(|(sin, cos)| [radius * sin, y, radius * cos]).collect();
    points.push([0.0, y, 0.0]);
    (points, (0..sides).map(|i| [sides, i, (i + 1) % sides]).collect())
}

/// Adds `shape` to `mesh` in `colour`, sRGB: its triangles turned to face away from `middle`, and each
/// corner's normal the mean of its triangles', so a part shades as one round thing.
fn add(mesh: &mut MeshData, (points, triangles): Shape, middle: [f32; 3], colour: u32) {
    let first = mesh.vertices.len() as u32;
    let mut normals = vec![[0f32; 3]; points.len()];
    for [a, b, c] in triangles {
        let (p, q, r) = (points[a as usize], points[b as usize], points[c as usize]);
        let (u, v): ([f32; 3], [f32; 3]) = (std::array::from_fn(|k| q[k] - p[k]), std::array::from_fn(|k| r[k] - p[k]));
        let mut n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let outward: f32 = (0..3).map(|k| n[k] * ((p[k] + q[k] + r[k]) / 3.0 - middle[k])).sum();
        let [b, c] = if outward < 0.0 {
            n = n.map(|component| -component);
            [c, b]
        } else {
            [b, c]
        };
        for corner in [a, b, c] {
            for k in 0..3 {
                normals[corner as usize][k] += n[k];
            }
        }
        mesh.indices.extend([first + a, first + b, first + c]);
    }
    let colour = [(colour >> 16) as u8, (colour >> 8) as u8, colour as u8, 255];
    mesh.vertices.extend(points.iter().zip(&normals).map(|(&position, n)| {
        let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-9);
        Vertex { position, normal: [(n[0] / length * 127.0).round() as i8, (n[1] / length * 127.0).round() as i8, (n[2] / length * 127.0).round() as i8, 0], colour, extra: [0; 4] }
    }));
}

/// Sides of a cone and of a trunk at each level, and how much wider a coarse crown is made so its
/// outline covers about what the round one did (`CONE_SIDES`, `TRUNK_SIDES` and `CROWN_SWELL`).
const CONE_SIDES: [u32; LEVELS] = [12, 5, 6];
const TRUNK_SIDES: [u32; LEVELS] = [6, 4, 3];
const CROWN_SWELL: [f32; LEVELS] = [1.0, 1.08, 1.12];

/// Tree `kind` at `level` in unit space, or `None` for a kind that is not a tree.
pub fn shape(kind: u8, level: usize) -> Option<MeshData> {
    if let Some((rock_kind, index)) = carving_of(kind) {
        return Some(bounded(rock(&carvings(rock_kind)[index as usize], rock_seed(rock_kind, index), level)));
    }
    let parts = parts(kind);
    if parts.is_empty() {
        return None;
    }
    let mut mesh = MeshData::default();
    let near = level == 0;
    let cones: Vec<Part> = parts.iter().copied().filter(|part| matches!(part, Part::Cone { .. })).collect();
    if near && !cones.is_empty() {
        tiers(&mut mesh, &cones, &mut Seeded(u32::from(TREE_SPRUCE) * 7919 + 104_729));
    }
    // Near, a leafy kind's widest crown is leafy and the others are left to it; or, for a kind whose
    // every crown is leafy, each of them, every one from a seed of its own.
    let widest = parts.iter().filter_map(|part| if let Part::Crown { rx, .. } = *part { Some(rx) } else { None }).fold(0.0, f32::max);
    let mut crowns = 0;
    for part in parts_at(parts, level) {
        match part {
            Part::Cone { .. } if near => {}
            Part::Crown { colour, x, y, z, rx, ry } if near && leafy(kind).is_some() => {
                let style = leafy(kind).expect("a leafy kind");
                if style.every || rx == widest {
                    leaves(&mut mesh, [x, y, z], rx, ry, colour, &style, &mut Seeded(u32::from(kind) * 7919 + 104_729 + crowns * 31_337));
                    crowns += 1;
                }
            }
            Part::Crown { colour, x, y, z, rx, ry } => {
                let (mut points, triangles) = if level == LEVELS - 1 { bipyramid() } else { icosphere(u32::from(level == 0)) };
                let swell = CROWN_SWELL[level];
                for point in &mut points {
                    *point = [point[0] * rx * swell + x, point[1] * ry * swell + y, point[2] * rx * swell + z];
                }
                add(&mut mesh, (points, triangles), [x, y, z], colour);
            }
            Part::Trunk { colour, y0, y1, radius } => {
                let middle = [0.0, (y0 + y1) / 2.0, 0.0];
                match bark_of(colour).filter(|_| level < LEVELS - 1) {
                    Some(bark) => bark_tube(&mut mesh, radius * 0.8, radius, y0, y1, TRUNK_SIDES[level], colour, bark),
                    None => add(&mut mesh, tube(radius * 0.8, radius, y0, y1, TRUNK_SIDES[level]), middle, colour),
                }
                // Only the near shape has its top closed; its foot is in the ground.
                if level == 0 {
                    add(&mut mesh, cap(radius * 0.8, y1, TRUNK_SIDES[level]), middle, colour);
                }
            }
            Part::Cone { colour, y0, y1, radius } => {
                let middle = [0.0, y0 + (y1 - y0) * 0.25, 0.0];
                add(&mut mesh, tube(0.0, radius, y0, y1, CONE_SIDES[level]), middle, colour);
                if level == 0 {
                    add(&mut mesh, cap(radius, y0, CONE_SIDES[level]), middle, colour);
                }
            }
        }
    }
    Some(bounded(mesh))
}

/// `mesh` with the ball round it: every shape fits the one round its unit box, wherever its parts are.
fn bounded(mut mesh: MeshData) -> MeshData {
    mesh.centre = [0.0, 0.5, 0.0];
    mesh.radius = mesh.vertices.iter().map(|v| (v.position[0].powi(2) + (v.position[1] - 0.5).powi(2) + v.position[2].powi(2)).sqrt()).fold(0.0, f32::max);
    mesh
}

/// How many kinds there are (`TREE_KINDS`), trees or not.
pub const KINDS: usize = TREE_KINDS.len();
/// The rocks' other carvings, past each kind's first (`looks::trees::CARVINGS`): two more boulders,
/// then one more slab, each its kind and which of its carvings it is.
const ROCKS: [(u8, u32); 3] = [(TREE_ROCK_BOULDER, 1), (TREE_ROCK_BOULDER, 2), (TREE_ROCK_SLAB, 1)];
/// How many shapes there are: one a kind, and after them the rocks' other carvings.
pub const SHAPES: usize = KINDS + ROCKS.len();

/// The rock and which of its carvings shape `shape` is, if it is a rock's.
fn carving_of(shape: u8) -> Option<(u8, u32)> {
    match shape {
        TREE_ROCK_BOULDER | TREE_ROCK_SLAB => Some((shape, 0)),
        _ => ROCKS.get(usize::from(shape).wrapping_sub(KINDS)).copied(),
    }
}

/// The shape a tree or rock of `kind` is drawn as: its kind, but for a rock one of its kind's
/// carvings, picked by `chance`, 0 to 1 (`hash_at` salted by `SALT_CARVING`, as the browser picks it).
pub fn shape_of(kind: u8, chance: f64) -> u8 {
    let pick = |others: std::ops::Range<usize>| {
        let at = ((chance * (others.len() + 1) as f64) as usize).min(others.len());
        if at == 0 { kind } else { (KINDS + others.start + at - 1) as u8 }
    };
    match kind {
        TREE_ROCK_BOULDER => pick(0..2),
        TREE_ROCK_SLAB => pick(2..3),
        _ => kind,
    }
}

/// Whether `shape` is a rock's, not a tree's.
pub fn is_rock(shape: usize) -> bool {
    shape >= KINDS || shape == usize::from(TREE_ROCK_BOULDER) || shape == usize::from(TREE_ROCK_SLAB)
}

/// Numbers from 0 to 1 that come the same every run, as the browser's trees draw them (`seeded` in
/// `trees.ts`).
struct Seeded(u32);

impl Seeded {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (f64::from(self.0) / 4_294_967_296.0) as f32
    }
}

/// Numbers from 0 to 1 that come the same every run, as the browser's rocks draw them (`mulberry32`).
struct Random(u32);

impl Random {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let mut t = (self.0 ^ (self.0 >> 15)).wrapping_mul(1 | self.0);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        (t ^ (t >> 14)) as f32 / 4_294_967_296.0
    }
}

/// A rock: a ball made bumpy, cut by planes and squashed, with flat faces, a quarter of it under the
/// ground. 320 triangles near, 80 and 20 further off.
fn rock(carving: &Carving, seed: u32, level: usize) -> MeshData {
    let mut random = Random(seed);
    let mut planes: Vec<[f32; 4]> = (0..carving.cuts)
        .map(|_| {
            let (angle, lift) = (random.next() * std::f32::consts::TAU, (random.next() - 0.35) * 1.1);
            let length = 1f32.hypot(lift);
            [angle.cos() / length, lift / length, angle.sin() / length, carving.depth[0] + random.next() * (carving.depth[1] - carving.depth[0])]
        })
        .collect();
    planes.extend(carving.top.map(|top| [0.0, 1.0, 0.0, top]));
    let waves: Vec<[f32; 5]> = (0..4).map(|_| [random.next() * 2.0 - 1.0, random.next() * 2.0 - 1.0, random.next() * 2.0 - 1.0, 2.0 + random.next() * 3.0, random.next() * 6.0]).collect();
    let (mut points, triangles) = icosphere(2 - level as u32);
    for p in &mut points {
        let bumps: f32 = waves.iter().map(|w| ((p[0] * w[0] + p[1] * w[1] + p[2] * w[2]) * w[3] + w[4]).sin()).sum();
        *p = p.map(|c| c * (1.0 + bumps / 4.0 * carving.bump));
        // A point past a plane is pushed back onto it.
        for plane in &planes {
            let past = p[0] * plane[0] + p[1] * plane[1] + p[2] * plane[2] - plane[3];
            if past > 0.0 {
                *p = std::array::from_fn(|k| p[k] - plane[k] * past);
            }
        }
        p[1] *= carving.squash;
    }
    let wide = points.iter().map(|p| p[0].hypot(p[2])).fold(1e-6, f32::max);
    let (low, high) = points.iter().fold((f32::MAX, f32::MIN), |(low, high), p| (low.min(p[1]), high.max(p[1])));
    for p in &mut points {
        *p = [p[0] / wide, (p[1] - low) / (high - low) * 1.25 - 0.25, p[2] / wide];
    }
    let mut mesh = MeshData::default();
    for [a, b, c] in triangles {
        let corners = [points[a as usize], points[b as usize], points[c as usize]];
        let (u, v): ([f32; 3], [f32; 3]) = (std::array::from_fn(|k| corners[1][k] - corners[0][k]), std::array::from_fn(|k| corners[2][k] - corners[0][k]));
        let normal = unit([u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]);
        for position in corners {
            // White darkening toward its foot: its stone is each rock's own (`engine::Tree::stone`).
            push(&mut mesh, position, normal, lit([1.0; 3], [foot_light(position[1]); 3]));
        }
        let first = mesh.vertices.len() as u32 - 3;
        mesh.indices.extend([first, first + 1, first + 2]);
    }
    mesh
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-9);
    v.map(|c| c / length)
}

/// Adds a vertex with its unit normal and its colour, sRGB 0 to 1.
fn push(mesh: &mut MeshData, position: [f32; 3], normal: [f32; 3], colour: [f32; 3]) {
    let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    mesh.vertices.push(Vertex { position, normal: [(normal[0] * 127.0).round() as i8, (normal[1] * 127.0).round() as i8, (normal[2] * 127.0).round() as i8, 0], colour: [byte(colour[0]), byte(colour[1]), byte(colour[2]), 255], extra: [0; 4] });
}

fn rgb(colour: u32) -> [f32; 3] {
    [(colour >> 16) as u8, (colour >> 8) as u8, colour as u8].map(|c| f32::from(c) / 255.0)
}

/// `paint` (sRGB, 0 to 1) shaded by `light` in linear light, still as sRGB: what the shader, which takes
/// a corner's colour to linear by a power of 2.2, paints as `paint` times `light`.
fn lit(paint: [f32; 3], light: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|k| paint[k] * light[k].max(0.0).powf(1.0 / 2.2))
}

/// `normal`, of a shape built `aspect` times taller than its unit space, as it is in the unit space:
/// the shader divides a normal by the shape's scale, so a normal is kept as the shape squeezed by
/// `aspect` has it.
fn squeezed(normal: [f32; 3], aspect: f32) -> [f32; 3] {
    unit([normal[0], normal[1] * aspect, normal[2]])
}

/// `n` directions spread evenly over the sphere (a Fibonacci lattice), the first near the top (`spread`).
fn spread(n: u32) -> impl Iterator<Item = [f32; 3]> {
    let turn = std::f32::consts::PI * (3.0 - 5f32.sqrt());
    (0..n).map(move |i| {
        let y = 1.0 - (i as f32 + 0.5) / n as f32 * 2.0;
        let r = (1.0 - y * y).sqrt();
        [(i as f32 * turn).cos() * r, y, (i as f32 * turn).sin() * r]
    })
}

/// A leafy crown in place of the ball about `middle`, `rx` wide and `ry` high (`leafyCrown` in
/// `trees.ts`): a dark core with lumpy clumps of leaves spread over it, each lit by how far out of the
/// crown it is and how high in it. It is laid out with heights times its kind's aspect, where a clump is
/// round, and then put back into unit space. The browser's tufts, hanging strands and branches are not
/// built, but the numbers it draws for them are drawn and thrown away, so every clump after the first
/// comes out as the browser's.
fn leaves(mesh: &mut MeshData, middle: [f32; 3], rx: f32, ry: f32, colour: u32, style: &Leafy, random: &mut Seeded) {
    let (aspect, l) = (style.aspect, LEAVES);
    let tall = ry * aspect;
    let clump = style.clump * rx.min(tall);
    let paint = rgb(colour);
    let (points, triangles) = icosphere(1);
    // How far out of the crown `p` is (crown metres from its middle), 0 at its middle to 1 at its skin,
    // how far up it, -1 to 1, and the crown's own normal there.
    let crown_at = |p: [f32; 3]| {
        let d = [p[0] / rx, p[1] / tall, p[2] / rx];
        ((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt(), d[1], unit([d[0] / rx, d[1] / tall, d[2] / rx]))
    };
    let corner = |mesh: &mut MeshData, p: [f32; 3], normal: [f32; 3], shade: f32| {
        let (out, up, _) = crown_at(p);
        push(mesh, [p[0] + middle[0], p[1] / aspect + middle[1], p[2] + middle[2]], squeezed(normal, aspect), lit(paint, leaf_light(out, up, shade)));
    };
    // The core fills the gaps between the clumps, deep inside and dark; a smaller one leaves some open.
    let first = mesh.vertices.len() as u32;
    for p in &points {
        let p = [p[0] * (rx - clump * 0.7) * style.core, p[1] * (tall - clump * 0.7) * style.core, p[2] * (rx - clump * 0.7) * style.core];
        corner(mesh, p, crown_at(p).2, l.core);
    }
    mesh.indices.extend(triangles.iter().flatten().map(|index| first + index));
    // As many clumps as cover the crown's skin about once, the bottom left to the core.
    let area = 4.0 * std::f32::consts::PI * ((rx.powi(4) + 2.0 * rx * rx * tall * tall) / 3.0).sqrt();
    let count = ((area / (std::f32::consts::PI * clump * clump) * 0.7).round() as u32).max(5).min(style.most);
    for dir in spread(count) {
        if dir[1] < -0.7 {
            continue;
        }
        let radius = clump * (0.85 + 0.3 * random.next());
        let lean = unit(dir.map(|c| c + (random.next() - 0.5) * l.lean));
        let at = [lean[0] * (rx - radius * l.inset), lean[1] * (tall - radius * l.inset), lean[2] * (rx - radius * l.inset)];
        let shade = l.clump[0] + l.clump[1] * random.next();
        let first = mesh.vertices.len() as u32;
        for p in &points {
            let lump = radius * (1.0 + l.lumps * (random.next() * 2.0 - 1.0));
            let place = std::array::from_fn(|k| p[k] * lump + at[k]);
            // Mostly its clump's round normal, the rest the crown's.
            let own = unit(std::array::from_fn(|k| place[k] - at[k]));
            let normal = unit(std::array::from_fn(|k| own[k] * l.own + crown_at(place).2[k] * (1.0 - l.own)));
            corner(mesh, place, normal, shade);
        }
        mesh.indices.extend(triangles.iter().flatten().map(|index| first + index));
        // The browser's tufts on the side away from the crown's middle take two numbers each (their
        // reach and turn), and its hanging strands three (their way round, how far out, how long).
        let outward = crown_at(at).2;
        let tufts = spread(style.tufts).filter(|t| t[0] * outward[0] + t[1] * outward[1] + t[2] * outward[2] >= -0.25).count() as u32;
        for _ in 0..tufts * 2 + style.hang * 3 {
            random.next();
        }
    }
}

/// A spruce's boughs in place of its `cones` (`spruceShape` in `trees.ts`): tiers from the lowest
/// cone's foot to the highest's point, each a skirt whose hem droops to its tips, each turned and its
/// tips varied so no two tiers line up, lighter toward the top, with a dark underside. Its normals are
/// as built at the spruce's aspect, leaning outward more than its slope does, so a tier shades as one
/// soft skirt.
fn tiers(mesh: &mut MeshData, cones: &[Part], random: &mut Seeded) {
    let s = SPRUCE;
    let (tiers, tips) = (s.tiers, s.tips);
    let (mut bottom, mut top, mut width, mut paint) = (f32::MAX, f32::MIN, 0f32, None);
    for cone in cones {
        if let Part::Cone { colour, y0, y1, radius } = *cone {
            (bottom, top, width) = (bottom.min(y0), top.max(y1), width.max(radius));
            paint.get_or_insert(colour);
        }
    }
    let (paint, tall) = (rgb(paint.unwrap_or(0)), top - bottom);
    let normal = |normal: [f32; 3]| squeezed(normal, s.aspect);
    for tier in 0..tiers {
        let up = tier as f32 / tiers as f32;
        // The hem's height and reach: the tiers climb a little faster than they narrow, so they overlap.
        let hem = bottom + tall * up * 0.86;
        let reach = width * (1.0 - up * 0.82) * (0.95 + 0.1 * random.next());
        let apex = if tier == tiers - 1 { top } else { top.min(hem + tall * 0.34) };
        let rise = apex - hem;
        let turn = random.next() * std::f32::consts::TAU;
        let shade = (s.tier[0] + s.tier[1] * up) * (s.jitter[0] + s.jitter[1] * random.next());
        let first = mesh.vertices.len() as u32;
        let around = |half: u32| (turn + half as f32 / (tips * 2) as f32 * std::f32::consts::TAU).sin_cos();
        let shaded = |light: f32| lit(paint, [light * shade; 3]);
        // The hem: a tip out and down and a notch in and up, in turn.
        for i in 0..tips * 2 {
            let (sin, cos) = around(i);
            let (r, y, light) = if i % 2 == 0 { (reach * (0.92 + 0.16 * random.next()), hem - rise * 0.12 * (0.7 + 0.6 * random.next()), s.tip) } else { (reach * 0.74, hem + rise * 0.06, s.notch) };
            push(mesh, [r * cos, y, r * sin], normal([cos, 0.55, sin]), shaded(light));
        }
        // The middle ring, under the notches and sagging below the line from the hem to the point as a
        // bough's weight bends it, and the point.
        for i in 0..tips {
            let (sin, cos) = around(i * 2 + 1);
            push(mesh, [reach * 0.48 * cos, hem + rise * 0.4, reach * 0.48 * sin], normal([cos, 0.9, sin]), shaded(s.ring));
        }
        push(mesh, [0.0, apex, 0.0], [0.0, 1.0, 0.0], shaded(s.apex));
        let (ring, point) = (first + tips * 2, first + tips * 3);
        for i in 0..tips {
            let (tip, notch, next) = (first + i * 2, first + i * 2 + 1, first + (i * 2 + 2) % (tips * 2));
            let (inner, inner_next) = (ring + i, ring + (i + 1) % tips);
            mesh.indices.extend([tip, inner, notch, notch, inner, inner_next, notch, inner_next, next, inner, point, inner_next]);
        }
        // The underside: the hem again facing down and out a little, to a point a little up the trunk.
        let under = mesh.vertices.len() as u32;
        for i in 0..tips * 2 {
            let (sin, cos) = around(i);
            let position = mesh.vertices[(first + i) as usize].position;
            push(mesh, position, normal([cos * 0.4, -1.0, sin * 0.4]), shaded(s.under));
        }
        push(mesh, [0.0, hem + rise * 0.18, 0.0], [0.0, -1.0, 0.0], shaded(s.under_point));
        for i in 0..tips * 2 {
            mesh.indices.extend([under + i, under + (i + 1) % (tips * 2), under + tips * 2]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::world::{TREE_BIRCH, TREE_BROADLEAF, TREE_BUSH, TREE_COLUMNAR, TREE_PINE};

    #[test]
    fn the_shaders_bark_is_the_browsers() {
        let shader = include_str!("shaders/world.wgsl");
        let constant = |name: &str| -> f32 {
            let line = shader.lines().find(|line| line.starts_with(&format!("const {name}: f32 = "))).unwrap_or_else(|| panic!("{name} is in world.wgsl"));
            line.rsplit("= ").next().unwrap().trim_end_matches(';').parse().unwrap()
        };
        // A vector's numbers, as `const NAME: vec3<f32> = vec3(a, b, c);`.
        let vector = |name: &str| -> Vec<f32> {
            let line = shader.lines().find(|line| line.starts_with(&format!("const {name}: vec"))).unwrap_or_else(|| panic!("{name} is in world.wgsl"));
            let inside = line.split_once("(").unwrap().1.trim_end_matches(");");
            inside.split(", ").map(|n| n.parse().unwrap()).collect()
        };
        let pine = looks::trees::PINE_BARK;
        assert_eq!(vector("PINE_OUTER"), pine.outer);
        assert_eq!(vector("PINE_INNER"), pine.inner);
        assert_eq!(vector("PINE_FURROW"), pine.furrow);
        assert_eq!(vector("PINE_LOOK"), [pine.width, pine.stretch, pine.furrows, pine.flaking]);
        assert_eq!(constant("PINE_CURL"), pine.curl);
        assert_eq!(constant("PINE_REPEAT"), pine.repeat);
        assert_eq!(vector("PINE_FADE"), pine.fade);
        let birch = looks::trees::BIRCH_BARK;
        assert_eq!(vector("BIRCH_UNDER"), birch.under);
        assert_eq!(vector("BIRCH_DARK"), birch.dark);
        assert_eq!(vector("BIRCH_LOOK"), [birch.lenticels, birch.peeling, birch.scars]);
        assert_eq!(vector("BIRCH_FOOT"), birch.foot);
        assert_eq!(constant("BIRCH_REPEAT"), birch.repeat);
        assert_eq!(vector("BIRCH_FADE"), birch.fade);
    }

    #[test]
    fn every_triangle_of_a_tree_faces_out_from_its_part() {
        for level in 1..LEVELS {
            let birch = shape(TREE_BIRCH, level).unwrap();
            for triangle in birch.indices.chunks_exact(3) {
                let [p, q, r] = [0, 1, 2].map(|k| birch.vertices[triangle[k] as usize]);
                // A vertex's own normal leans the way its triangle faces.
                let (u, v): ([f32; 3], [f32; 3]) = (std::array::from_fn(|k| q.position[k] - p.position[k]), std::array::from_fn(|k| r.position[k] - p.position[k]));
                let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                let along: f32 = (0..3).map(|k| n[k] * f32::from(p.normal[k])).sum();
                assert!(along > 0.0, "level {level}");
            }
        }
    }

    #[test]
    fn a_tree_has_fewer_triangles_at_each_level_out() {
        for kind in [TREE_BIRCH, TREE_PINE, TREE_SPRUCE, TREE_BROADLEAF] {
            let counts: Vec<usize> = (0..LEVELS).map(|level| shape(kind, level).unwrap().indices.len() / 3).collect();
            assert!(counts[0] > counts[1] && counts[1] > counts[2], "{kind}: {counts:?}");
            assert!(counts[2] <= 24, "{kind}: {counts:?}");
        }
    }

    #[test]
    fn a_tree_stands_in_its_unit_space_and_a_rock_has_no_shape() {
        let spruce = shape(TREE_SPRUCE, 0).unwrap();
        let (low, high) = spruce.vertices.iter().fold((f32::MAX, f32::MIN), |(low, high), v| (low.min(v.position[1]), high.max(v.position[1])));
        assert_eq!((low, high), (0.0, 1.0));
        assert!(spruce.vertices.iter().all(|v| v.position[0].hypot(v.position[2]) <= 1.15));
        assert!(shape(shared::world::TREE_BASKET, 0).is_none());
    }

    /// The volume `mesh` encloses, in its own units cubed: over nothing only if its triangles are wound to face out.
    fn volume(mesh: &MeshData) -> f32 {
        mesh.indices
            .chunks_exact(3)
            .map(|triangle| {
                let [p, q, r] = [0, 1, 2].map(|k| mesh.vertices[triangle[k] as usize].position);
                (p[0] * (q[1] * r[2] - q[2] * r[1]) + p[1] * (q[2] * r[0] - q[0] * r[2]) + p[2] * (q[0] * r[1] - q[1] * r[0])) / 6.0
            })
            .sum()
    }

    #[test]
    fn a_rock_is_a_closed_lump_a_quarter_under_the_ground_in_every_carving() {
        for kind in [TREE_ROCK_BOULDER, TREE_ROCK_SLAB].into_iter().chain((KINDS..SHAPES).map(|shape| shape as u8)) {
            for (level, triangles) in [320, 80, 20].into_iter().enumerate() {
                let rock = shape(kind, level).unwrap();
                assert_eq!(rock.indices.len() / 3, triangles);
                let (low, high) = rock.vertices.iter().fold((f32::MAX, f32::MIN), |(low, high), v| (low.min(v.position[1]), high.max(v.position[1])));
                assert!((low + 0.25).abs() < 1e-5 && (high - 1.0).abs() < 1e-5, "{kind}: {low} to {high}");
                assert!(volume(&rock) > 0.5, "{kind} at level {level}: {}", volume(&rock));
            }
        }
    }

    #[test]
    fn a_rocks_carving_is_picked_by_chance_and_a_tree_is_its_kind() {
        assert_eq!(shape_of(TREE_PINE, 0.9), TREE_PINE);
        assert_eq!([0.0, 0.4, 0.9].map(|chance| shape_of(TREE_ROCK_BOULDER, chance)), [TREE_ROCK_BOULDER, KINDS as u8, KINDS as u8 + 1]);
        assert_eq!([0.2, 0.7].map(|chance| shape_of(TREE_ROCK_SLAB, chance)), [TREE_ROCK_SLAB, KINDS as u8 + 2]);
        // However near 1 the chance, a rock keeps to its own kind's carvings.
        assert_eq!([TREE_ROCK_BOULDER, TREE_ROCK_SLAB].map(|kind| shape_of(kind, 1.0)), [KINDS as u8 + 1, KINDS as u8 + 2]);
    }

    #[test]
    fn near_a_spruce_is_tiers_of_boughs_and_a_birch_clumps_of_leaves_inside_their_unit_space() {
        let spruce = shape(TREE_SPRUCE, 0).unwrap();
        assert_eq!(spruce.indices.len() / 3, 6 * 84 + 12 + 6, "six tiers, the trunk and its top");
        for kind in [TREE_BIRCH, TREE_BROADLEAF, TREE_PINE, TREE_BUSH, TREE_COLUMNAR] {
            let tree = shape(kind, 0).unwrap();
            let triangles = tree.indices.len() / 3;
            assert!((400..2400).contains(&triangles), "{kind}: {triangles}");
            let high = tree.vertices.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max);
            let wide = tree.vertices.iter().map(|v| v.position[0].hypot(v.position[2])).fold(f32::MIN, f32::max);
            assert!(high <= 1.08 && wide <= 1.15, "{kind}: {high} high, {wide} wide");
        }
    }
}
