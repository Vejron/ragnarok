//! The trees' and rocks' shapes, after `client/src/render/trees.ts` and `rocks.ts`: each in unit space
//! (its foot at the origin, `y` 0 to 1 over its height, its crown's radius 1), at three levels of
//! detail. A tree is one of them scaled by its crown and height. Near, a broadleaf's crown is clumps of
//! leaves round a dark core and a spruce is tiers of drooping boughs; further off they are the plain
//! balls and cones. A rock is a ball cut by a few planes. A trunk says how far round it each corner is
//! and which bark it wears, for the shader's pattern. The browser's tufts of leaves and limbs are not
//! built here.

use crate::arena::Vertex;
use crate::engine::MeshData;
use shared::world::{TREE_BIRCH, TREE_BROADLEAF, TREE_BUSH, TREE_COLUMNAR, TREE_FLAG, TREE_KINDS, TREE_LOWWIDE, TREE_ORNAMENTAL, TREE_PINE, TREE_ROCK_BOULDER, TREE_ROCK_SLAB, TREE_SPRUCE};

/// The levels of detail a kind is built at: as seen near, further off, and far off and in the shadow map.
pub const LEVELS: usize = 3;

const TRUNK_BARK: u32 = 0x8a5a3c;
const TRUNK_BIRCH: u32 = 0xe9e5d9;

/// One piece of a tree, in unit space, with its colour, sRGB.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    /// Upright from `y0` to `y1`, `radius` wide at its foot and four fifths of that at its top.
    Trunk { colour: u32, y0: f32, y1: f32, radius: f32 },
    /// A ball about `(x, y, z)`, `rx` wide and `ry` high.
    Crown { colour: u32, x: f32, y: f32, z: f32, rx: f32, ry: f32 },
    /// A cone from `y0`, where it is `radius` wide, to its point at `y1`.
    Cone { colour: u32, y0: f32, y1: f32, radius: f32 },
}

const fn trunk(colour: u32, y1: f32, radius: f32) -> Part {
    Part::Trunk { colour, y0: 0.0, y1, radius }
}

const fn crown(colour: u32, y: f32, rx: f32, ry: f32) -> Part {
    Part::Crown { colour, x: 0.0, y, z: 0.0, rx, ry }
}

/// What tree `kind` is made of (`PROTOTYPES` in `trees.ts`). Empty for the kinds that are not trees:
/// rocks and the disc golf basket.
fn parts(kind: u8) -> Vec<Part> {
    match kind {
        TREE_BIRCH => vec![trunk(TRUNK_BIRCH, 0.7, 0.07), crown(0x9bd36b, 0.64, 1.0, 0.38)],
        TREE_PINE => vec![trunk(TRUNK_BARK, 0.85, 0.08), crown(0x4f8f4a, 0.74, 0.9, 0.12), Part::Crown { colour: 0x5a9a50, x: 0.15, y: 0.9, z: 0.0, rx: 0.6, ry: 0.1 }],
        TREE_SPRUCE => vec![
            trunk(TRUNK_BARK, 0.2, 0.09),
            Part::Cone { colour: 0x2f6b4a, y0: 0.12, y1: 0.7, radius: 1.0 },
            Part::Cone { colour: 0x2f6b4a, y0: 0.42, y1: 0.86, radius: 0.76 },
            Part::Cone { colour: 0x35764f, y0: 0.66, y1: 1.0, radius: 0.52 },
        ],
        TREE_ORNAMENTAL => vec![trunk(TRUNK_BARK, 0.55, 0.05), crown(0xa7d65c, 0.68, 1.0, 0.32)],
        TREE_BROADLEAF => vec![trunk(TRUNK_BARK, 0.55, 0.06), crown(0x4fae4a, 0.68, 1.0, 0.32), Part::Crown { colour: 0x5cbc54, x: 0.2, y: 0.82, z: 0.1, rx: 0.65, ry: 0.2 }],
        TREE_COLUMNAR => vec![trunk(TRUNK_BARK, 0.3, 0.13), crown(0x6fbf5a, 0.6, 1.0, 0.4)],
        TREE_LOWWIDE => vec![trunk(TRUNK_BARK, 0.35, 0.045), crown(0x9bbf7a, 0.58, 1.0, 0.45)],
        TREE_BUSH => vec![crown(0x3f8f45, 0.45, 1.0, 0.5)],
        // Over a crown of 0.3 m: a thin white pole, a red pennant at its top, and the dark cup it stands in.
        TREE_FLAG => vec![trunk(0xf4f4f0, 1.0, 0.04), Part::Crown { colour: 0xe0302a, x: 0.55, y: 0.9, z: 0.0, rx: 0.55, ry: 0.06 }, trunk(0x1a1a18, 0.004, 0.4)],
        _ => vec![],
    }
}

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

/// The barks the shader draws a pattern on (`BARK_FURROWED` and `BARK_BIRCH` in `trees.ts`), as a
/// trunk's corners carry them in their normal's spare byte; 0 is no bark.
pub const BARK_FURROWED: i8 = 1;
pub const BARK_BIRCH: i8 = 2;

/// The bark a trunk of `colour` wears: it is told by its colour, as in the browser.
fn bark_of(colour: u32) -> Option<i8> {
    match colour {
        TRUNK_BARK => Some(BARK_FURROWED),
        TRUNK_BIRCH => Some(BARK_BIRCH),
        _ => None,
    }
}

/// Adds a trunk in `bark` (`barkTube` in `trees.ts`): a tube as `tube` makes, whose rings have their
/// first corner twice, so that how far round the trunk a corner is, kept in its colour's spare byte,
/// runs from 0 to 1 with no seam. Its normals point straight out, and the far shape, which is never
/// near enough to show bark, has none of it.
#[allow(clippy::too_many_arguments)]
fn bark_tube(mesh: &mut MeshData, top: f32, bottom: f32, y0: f32, y1: f32, sides: u32, colour: u32, bark: i8) {
    let first = mesh.vertices.len() as u32;
    for (radius, y) in [(bottom, y0), (top, y1)] {
        for i in 0..=sides {
            let (sin, cos) = (i as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
            let around = (i as f32 / sides as f32 * 255.0).round() as u8;
            mesh.vertices.push(Vertex { position: [radius * sin, y, radius * cos], normal: [(sin * 127.0).round() as i8, 0, (cos * 127.0).round() as i8, bark], colour: [(colour >> 16) as u8, (colour >> 8) as u8, colour as u8, around], extra: [0; 4] });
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
    if let Some(carving) = ROCKS.get(usize::from(kind).wrapping_sub(KINDS)).or(match kind {
        TREE_ROCK_BOULDER => Some(&BOULDER),
        TREE_ROCK_SLAB => Some(&SLAB),
        _ => None,
    }) {
        return Some(bounded(rock(carving, u32::from(kind) * 977 + 7, level)));
    }
    let parts = parts(kind);
    if parts.is_empty() {
        return None;
    }
    let mut mesh = MeshData::default();
    let mut random = Random(u32::from(kind) * 7919 + 104_729);
    let near = level == 0;
    let cones: Vec<Part> = parts.iter().copied().filter(|part| matches!(part, Part::Cone { .. })).collect();
    if near && !cones.is_empty() {
        tiers(&mut mesh, &cones, &mut random);
    }
    for part in parts_at(&parts, level) {
        match part {
            Part::Cone { .. } if near => {}
            Part::Crown { colour, x, y, z, rx, ry } if near && leafy(kind).is_some() => {
                let (aspect, clump, most) = leafy(kind).expect("a leafy kind");
                leaves(&mut mesh, [x, y, z], rx, ry, colour, aspect, clump, most, &mut random);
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
/// How many shapes there are: one a kind, and after them the rocks' other carvings.
pub const SHAPES: usize = KINDS + ROCKS.len();

/// The shape a tree or rock of `kind` is drawn as: its kind, but for a rock one of its kind's
/// carvings, picked by `chance`, 0 to 1.
pub fn shape_of(kind: u8, chance: f32) -> u8 {
    let pick = |others: std::ops::Range<usize>| {
        let at = (chance * (others.len() + 1) as f32) as usize;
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

/// Numbers from 0 to 1 that come the same every run (the browser's `mulberry32`).
struct Random(u32);

impl Random {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let mut t = (self.0 ^ (self.0 >> 15)).wrapping_mul(1 | self.0);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        (t ^ (t >> 14)) as f32 / 4_294_967_296.0
    }
}

/// How a rock is cut from a ball (`CARVINGS` in `rocks.ts`): how many planes cut it and how far from
/// its middle they lie, a level cut across its top, how much it is squashed, and how bumpy it is.
struct Carving {
    cuts: u32,
    depth: [f32; 2],
    top: Option<f32>,
    squash: f32,
    bump: f32,
}

const BOULDER: Carving = Carving { cuts: 3, depth: [0.7, 0.85], top: None, squash: 0.8, bump: 0.06 };
const SLAB: Carving = Carving { cuts: 6, depth: [0.45, 0.75], top: Some(0.45), squash: 0.6, bump: 0.03 };
/// The rocks' other carvings: two more boulders, then one more slab.
const ROCKS: [Carving; 3] = [
    Carving { cuts: 5, depth: [0.6, 0.8], top: None, squash: 0.75, bump: 0.05 },
    Carving { cuts: 2, depth: [0.55, 0.7], top: None, squash: 0.9, bump: 0.07 },
    Carving { cuts: 8, depth: [0.5, 0.7], top: Some(0.6), squash: 0.7, bump: 0.03 },
];
/// A rock's stone, sRGB.
const STONE: [f32; 3] = [142.0, 141.0, 137.0];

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
            // Darker toward its foot.
            let t = ((position[1] + 0.1) / 0.6).clamp(0.0, 1.0);
            push(&mut mesh, position, normal, STONE.map(|c| c / 255.0 * (0.6 + 0.4 * t * t * (3.0 - 2.0 * t))));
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

/// The kinds whose crowns are leafy near (`LEAFY` in `trees.ts`): how many times taller than its
/// crown is wide the kind is drawn, a clump's radius in crown radii, and the most clumps a crown has.
fn leafy(kind: u8) -> Option<(f32, f32, u32)> {
    Some(match kind {
        TREE_BROADLEAF => (2.8, 0.42, 12),
        TREE_ORNAMENTAL => (3.0, 0.42, 12),
        TREE_LOWWIDE => (2.3, 0.42, 12),
        TREE_BIRCH => (5.5, 0.32, 16),
        TREE_COLUMNAR => (10.7, 0.42, 12),
        TREE_PINE => (6.4, 0.42, 7),
        TREE_BUSH => (1.0, 0.6, 9),
        _ => return None,
    })
}

/// A leafy crown in place of the ball about `middle`, `rx` wide and `ry` high: a dark core with
/// lumpy clumps of leaves spread over it, each lit by how far out of the crown it is and how much it
/// faces up. It is laid out with heights times `aspect`, where a clump is round, and then put back
/// into unit space.
#[allow(clippy::too_many_arguments)]
fn leaves(mesh: &mut MeshData, middle: [f32; 3], rx: f32, ry: f32, colour: u32, aspect: f32, clump: f32, most: u32, random: &mut Random) {
    let tall = ry * aspect;
    let clump = clump.min(rx * 0.6).min(tall * 0.6);
    let paint = rgb(colour);
    let (points, triangles) = icosphere(1);
    // A ball `radius` round about `at` (crown space, metres), each corner `lumps` in or out.
    let ball = |mesh: &mut MeshData, at: [f32; 3], radii: [f32; 3], lumps: f32, shade: f32, random: &mut Random| {
        let first = mesh.vertices.len() as u32;
        for p in &points {
            let swell = 1.0 + (random.next() * 2.0 - 1.0) * lumps;
            let place: [f32; 3] = std::array::from_fn(|k| at[k] + p[k] * radii[k] * swell);
            // How far out of the crown the corner is, 0 at its middle to 1 at its skin, and which way that is.
            let from = [place[0] / rx, place[1] / tall, place[2] / rx];
            let out = (from[0] * from[0] + from[1] * from[1] + from[2] * from[2]).sqrt();
            let normal = unit(std::array::from_fn(|k| p[k] * 0.55 + unit(from)[k] * 0.45));
            let light = (0.38 + 0.62 * ((out - 0.35) / 0.7).clamp(0.0, 1.0)) * (0.8 + 0.2 * normal[1].clamp(0.0, 1.0)) * shade;
            let warm = normal[1].max(0.0) * 0.06;
            push(mesh, [place[0] + middle[0], place[1] / aspect + middle[1], place[2] + middle[2]], normal, [paint[0] * light * (1.0 + warm), paint[1] * light, paint[2] * light * (1.0 - 2.0 * warm)]);
        }
        mesh.indices.extend(triangles.iter().flatten().map(|index| first + index));
    };
    ball(mesh, [0.0; 3], [(rx - 0.7 * clump).max(rx * 0.3), (tall - 0.7 * clump).max(tall * 0.3), (rx - 0.7 * clump).max(rx * 0.3)], 0.0, 0.75, random);
    // About as many clumps as cover the crown's skin, spread evenly round it (a Fibonacci lattice).
    let area = 4.0 * std::f32::consts::PI * ((2.0 * (rx * tall).powf(1.6) + (rx * rx).powf(1.6)) / 3.0).powf(1.0 / 1.6);
    let count = ((area / (std::f32::consts::PI * clump * clump) * 0.7).round() as u32).clamp(5, most);
    for i in 0..count * 2 {
        let y = 1.0 - (i as f32 + 0.5) / (count * 2) as f32 * 2.0;
        if y < -0.7 || i % 2 == 1 && y > -0.2 {
            continue;
        }
        let (ring, turn) = ((1.0 - y * y).sqrt(), i as f32 * 2.399_963);
        let radius = clump * (0.85 + 0.3 * random.next());
        let at = [turn.cos() * ring * (rx - radius * 0.9), y * (tall - radius * 0.9), turn.sin() * ring * (rx - radius * 0.9)];
        ball(mesh, at, [radius; 3], 0.14, 0.94 + 0.12 * random.next(), random);
    }
}

/// A spruce's boughs in place of its `cones` (`spruceShape` in `trees.ts`): six tiers from the lowest
/// cone's foot to the highest's point, each a skirt whose hem droops to fourteen tips, lighter toward
/// the top, with a dark underside.
fn tiers(mesh: &mut MeshData, cones: &[Part], random: &mut Random) {
    const TIERS: u32 = 6;
    const TIPS: u32 = 14;
    let (mut bottom, mut top, mut width, mut paint) = (f32::MAX, f32::MIN, 0f32, 0);
    for cone in cones {
        if let Part::Cone { colour, y0, y1, radius } = *cone {
            (bottom, top) = (bottom.min(y0), top.max(y1));
            if radius > width {
                (width, paint) = (radius, colour);
            }
        }
    }
    let (paint, tall) = (rgb(paint), top - bottom);
    for tier in 0..TIERS {
        let up = tier as f32 / TIERS as f32;
        let hem = bottom + tall * up * 0.86;
        let reach = width * (1.0 - up * 0.82) * (0.95 + 0.1 * random.next());
        let apex = if tier == TIERS - 1 { top } else { top.min(hem + tall * 0.34) };
        let rise = apex - hem;
        let shade = (0.78 + 0.22 * up) * (0.94 + 0.12 * random.next());
        let first = mesh.vertices.len() as u32;
        let around = |i: u32, of: u32| (i as f32 / of as f32 * std::f32::consts::TAU).sin_cos();
        let lit = |light: f32| paint.map(|c| c * light * shade);
        // The hem: a tip and a notch in turn.
        for i in 0..TIPS * 2 {
            let (sin, cos) = around(i, TIPS * 2);
            let (r, y, light) = if i % 2 == 0 { (reach * (0.92 + 0.16 * random.next()), hem - rise * 0.12 * (0.7 + 0.6 * random.next()), 1.0) } else { (reach * 0.74, hem + rise * 0.06, 0.8) };
            push(mesh, [r * cos, y, r * sin], unit([cos, 0.55, sin]), lit(light));
        }
        // A ring half way in, and the point.
        for i in 0..TIPS {
            let (sin, cos) = around(i * 2, TIPS * 2);
            push(mesh, [reach * 0.48 * cos, hem + rise * 0.4, reach * 0.48 * sin], unit([cos, 0.9, sin]), lit(0.95));
        }
        push(mesh, [0.0, apex, 0.0], [0.0, 1.0, 0.0], lit(1.0));
        let (ring, point) = (first + TIPS * 2, first + TIPS * 3);
        for i in 0..TIPS {
            let (tip, notch, next) = (first + i * 2, first + i * 2 + 1, first + (i * 2 + 2) % (TIPS * 2));
            let (inner, inner_next) = (ring + i, ring + (i + 1) % TIPS);
            mesh.indices.extend([tip, inner, notch, notch, inner, inner_next, notch, inner_next, next, inner, point, inner_next]);
        }
        // The underside: the hem again facing down, to a point a little up the trunk.
        let under = mesh.vertices.len() as u32;
        for i in 0..TIPS * 2 {
            let position = mesh.vertices[(first + i) as usize].position;
            push(mesh, position, [0.0, -1.0, 0.0], lit(0.5));
        }
        push(mesh, [0.0, hem + rise * 0.18, 0.0], [0.0, -1.0, 0.0], lit(0.4));
        for i in 0..TIPS * 2 {
            mesh.indices.extend([under + i, under + (i + 1) % (TIPS * 2), under + TIPS * 2]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
