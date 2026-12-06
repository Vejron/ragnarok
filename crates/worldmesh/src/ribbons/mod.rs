//! What a tile drapes on its ground: roads and car parks, rails and ski tracks, as ribbons of
//! triangles that follow the ground and are toned like the terrain under them. Ported from
//! `client/src/render/roads.ts`, `rails.ts`, `skitrails.ts` and `groundmesh.ts`'s `ribbonsOf`, which it
//! replaced, to the bit.

pub mod rails;
pub mod roads;
pub mod shade;
pub mod ski;

use crate::js_hypot2;
use crate::relief::tone_of;
use shade::Surface;
use std::collections::HashMap;

/// A point on the ground, `[x, z]` metres.
pub type Point2 = [f64; 2];

/// A car park's outline: its rings, filled even-odd, so inner rings are holes.
pub type Lot = Vec<Vec<Point2>>;

/// A tile's `[x0, z0, x1, z1]`, metres.
pub type Border = [f64; 4];

/// How a layer is drawn: whole, as a worn path whose edges break up into the ground (how raggedly, 0
/// to 1, and whether its width wanders as a trodden path's does), or as asphalt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    Plain,
    Worn { ragged: f64, wanders: bool },
    Asphalt,
}

impl Look {
    /// How the client names it (`Look['kind']`): 0 plain, 1 worn, 2 asphalt.
    pub fn code(self) -> u8 {
        match self {
            Look::Plain => 0,
            Look::Worn { .. } => 1,
            Look::Asphalt => 2,
        }
    }
}

/// One layer's triangles and what it is drawn with: its `color` (sRGB), its look and `offset`, the
/// depth bias that keeps overlapping layers in a fixed order. A worn or asphalt layer also has
/// `custom` (four a vertex) and `uvs` (its place on its tile's cover map).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ribbon {
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub colors: Vec<f32>,
    pub custom: Option<Vec<f32>>,
    pub uvs: Option<Vec<f32>>,
    pub indices: Vec<u32>,
    pub color: u32,
    pub look: u8,
    pub offset: f64,
}

/// The browser's `Draped::step`: cross-sections a metre apart along a road, so a ribbon follows the
/// ground's bumps, and no further between vertices across it or between a disc's rings, metres.
pub const FINE: f64 = 1.0;
/// Sides of the disc that rounds a joint or an end.
const DISC: usize = 12;
/// The cosine and sine of each of a disc's directions, `i / DISC` of a turn, as V8 works them out: its
/// `Math.cos` is not the platform's, nor `libm`'s, in the last bit.
#[rustfmt::skip]
const DISC_COS: [f64; DISC] = [f64::from_bits(0x3ff0000000000000), f64::from_bits(0x3febb67ae8584cab), f64::from_bits(0x3fe0000000000001), f64::from_bits(0x3c91a62633145c07), f64::from_bits(0xbfdffffffffffffc), f64::from_bits(0xbfebb67ae8584cab), f64::from_bits(0xbff0000000000000), f64::from_bits(0xbfebb67ae8584caa), f64::from_bits(0xbfe0000000000004), f64::from_bits(0xbcaa79394c9e8a0a), f64::from_bits(0x3fe0000000000001), f64::from_bits(0x3febb67ae8584ca8)];
#[rustfmt::skip]
const DISC_SIN: [f64; DISC] = [f64::from_bits(0x0000000000000000), f64::from_bits(0x3fdfffffffffffff), f64::from_bits(0x3febb67ae8584caa), f64::from_bits(0x3ff0000000000000), f64::from_bits(0x3febb67ae8584cab), f64::from_bits(0x3fdfffffffffffff), f64::from_bits(0x3ca1a62633145c07), f64::from_bits(0xbfe0000000000001), f64::from_bits(0xbfebb67ae8584ca9), f64::from_bits(0xbff0000000000000), f64::from_bits(0xbfebb67ae8584caa), f64::from_bits(0xbfe0000000000004)];
/// How far in under the asphalt a paved road's shoulder reaches, metres.
pub(crate) const SHOULDER_UNDER: f64 = 0.25;
/// What `custom.w` of an asphalt vertex carries its road's paint in: the half width plus this times its profile.
pub const PROFILE_SCALE: f64 = 32.0;
/// Over how far a road narrows to a narrower one it ends on, metres.
const TAPER: f64 = 8.0;
/// How much a worn path's width strays either way, as a share of it, and over how many metres it changes.
pub(crate) const WIDTH_JITTER: f64 = 0.3;
const WIDTH_SPAN: f64 = 9.0;
/// Side of the cells `Reach` sorts its strips into, metres.
const REACH_CELL: f64 = 16.0;
/// How far in from a car park's outline its asphalt counts as edge, metres.
pub(crate) const LOT_EDGE: f64 = 2.0;
/// What a car park's vertices carry for how far across a road they are: far off any road's middle.
const LOT_FAR: f64 = 1000.0;

/// A hash of a lattice point to [0, 1), as the marsh's noise hashes it.
fn hash(ix: i32, iz: i32) -> f64 {
    let mut h = (ix as u32).wrapping_mul(0x8da6_b343) ^ (iz as u32).wrapping_mul(0xd816_3841);
    h = (h ^ (h >> 13)).wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    f64::from(h >> 8) / 16_777_216.0
}

/// Smooth value noise at world `(x, z)`, 0 to 1, one cell a unit (`value` in `marshnoise.ts`).
pub fn value(x: f64, z: f64) -> f64 {
    let (cx, cz) = (x.floor(), z.floor());
    let (fx, fz) = (x - cx, z - cz);
    let (ux, uz) = (fx * fx * (3.0 - 2.0 * fx), fz * fz * (3.0 - 2.0 * fz));
    let (ix, iz) = (cx as i64 as i32, cz as i64 as i32);
    let (a, b, c, d) = (hash(ix, iz), hash(ix.wrapping_add(1), iz), hash(ix, iz.wrapping_add(1)), hash(ix.wrapping_add(1), iz.wrapping_add(1)));
    let top = a + (b - a) * ux;
    top + (c + (d - c) * ux - top) * uz
}

/// A worn path's half width `half` where it passes `(x, z)`: wider and narrower by turns, the same in every tile.
pub(crate) fn worn_half(half: f64, x: f64, z: f64) -> f64 {
    half * (1.0 + WIDTH_JITTER * (2.0 * value(x / WIDTH_SPAN + 71.0, z / WIDTH_SPAN + 23.0) - 1.0))
}

/// How far `(px, pz)` is from the segment `a -> b`, metres.
fn to_segment(px: f64, pz: f64, ax: f64, az: f64, bx: f64, bz: f64) -> f64 {
    let (dx, dz) = (bx - ax, bz - az);
    let length2 = dx * dx + dz * dz;
    let t = (((px - ax) * dx + (pz - az) * dz) / if length2 == 0.0 { 1.0 } else { length2 }).clamp(0.0, 1.0);
    js_hypot2(px - ax - dx * t, pz - az - dz * t)
}

/// Whether `(x, z)` is inside `rings`, filled even-odd.
fn inside_rings(rings: &Lot, x: f64, z: f64) -> bool {
    let mut inside = false;
    for ring in rings {
        let mut j = ring.len().wrapping_sub(1);
        for i in 0..ring.len() {
            let ([ax, az], [bx, bz]) = (ring[i], ring[j]);
            if (az > z) != (bz > z) && x < ax + ((z - az) / (bz - az)) * (bx - ax) {
                inside = !inside;
            }
            j = i;
        }
    }
    inside
}

/// Whether the side `a -> b` lies along one side of the tile's `border`.
fn along_border(ax: f64, az: f64, bx: f64, bz: f64, border: &Border) -> bool {
    let on = |a: f64, b: f64, line: f64| (a - line).abs() < 0.01 && (b - line).abs() < 0.01;
    on(ax, bx, border[0]) || on(ax, bx, border[2]) || on(az, bz, border[1]) || on(az, bz, border[3])
}

fn cell_of(v: f64) -> i64 {
    (v / REACH_CELL).floor() as i64
}

/// How deep inside the surface some ribbons make together a point is: the most, over their strips, of
/// a strip's half width less how far the point is from its centre line, metres; and inside a car park,
/// how far it is from the outline.
pub struct Reach {
    /// Each strip: its ends and half width.
    strips: Vec<[f64; 5]>,
    cells: HashMap<(i64, i64), Vec<usize>>,
    lots: Vec<(Lot, [f64; 4])>,
    walls: Vec<[f64; 4]>,
    walled: HashMap<(i64, i64), Vec<usize>>,
    /// Whether the ribbons' widths stray along them as trodden paths' do.
    wanders: bool,
}

impl Reach {
    pub fn new(ribbons: &[(&[Point2], f64)], wanders: bool, lots: &[Lot], border: Option<&Border>) -> Self {
        let mut reach = Reach { strips: Vec::new(), cells: HashMap::new(), lots: Vec::new(), walls: Vec::new(), walled: HashMap::new(), wanders };
        for rings in lots {
            let mut bounds = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
            for ring in rings {
                for i in 0..ring.len() {
                    let ([ax, az], [bx, bz]) = (ring[i], ring[(i + 1) % ring.len()]);
                    bounds = [bounds[0].min(ax), bounds[1].min(az), bounds[2].max(ax), bounds[3].max(az)];
                    if border.is_some_and(|border| along_border(ax, az, bx, bz, border)) {
                        continue;
                    }
                    let wall = reach.walls.len();
                    reach.walls.push([ax, az, bx, bz]);
                    for cx in cell_of(ax.min(bx) - LOT_EDGE)..=cell_of(ax.max(bx) + LOT_EDGE) {
                        for cz in cell_of(az.min(bz) - LOT_EDGE)..=cell_of(az.max(bz) + LOT_EDGE) {
                            reach.walled.entry((cx, cz)).or_default().push(wall);
                        }
                    }
                }
            }
            reach.lots.push((rings.clone(), bounds));
        }
        for &(points, half) in ribbons {
            let single;
            let ends: &[Point2] = if points.len() == 1 {
                single = [points[0], points[0]];
                &single
            } else {
                points
            };
            for pair in ends.windows(2) {
                let ([ax, az], [bx, bz]) = (pair[0], pair[1]);
                let strip = reach.strips.len();
                reach.strips.push([ax, az, bx, bz, half]);
                let extent = half * if wanders { 1.0 + WIDTH_JITTER } else { 1.0 };
                for cx in cell_of(ax.min(bx) - extent)..=cell_of(ax.max(bx) + extent) {
                    for cz in cell_of(az.min(bz) - extent)..=cell_of(az.max(bz) + extent) {
                        reach.cells.entry((cx, cz)).or_default().push(strip);
                    }
                }
            }
        }
        reach
    }

    /// How deep inside the surface `(x, z)` is, metres; negative outside it.
    pub fn depth(&self, x: f64, z: f64) -> f64 {
        let key = (cell_of(x), cell_of(z));
        let mut deepest = f64::NEG_INFINITY;
        for &strip in self.cells.get(&key).map_or(&[][..], Vec::as_slice) {
            let [ax, az, bx, bz, half] = self.strips[strip];
            let half = if self.wanders { worn_half(half, x, z) } else { half };
            deepest = deepest.max(half - to_segment(x, z, ax, az, bx, bz));
        }
        for (rings, bounds) in &self.lots {
            if x < bounds[0] || x > bounds[2] || z < bounds[1] || z > bounds[3] || !inside_rings(rings, x, z) {
                continue;
            }
            let mut nearest = f64::INFINITY;
            for &wall in self.walled.get(&key).map_or(&[][..], Vec::as_slice) {
                let [ax, az, bx, bz] = self.walls[wall];
                nearest = nearest.min(to_segment(x, z, ax, az, bx, bz));
            }
            deepest = deepest.max(nearest);
        }
        deepest
    }
}

/// Where a disc at a road's joint lies along the road: metres from the way's start, and its direction.
#[derive(Clone, Copy)]
pub struct Frame {
    pub along: f64,
    pub tx: f64,
    pub tz: f64,
}

pub const NO_FRAME: Frame = Frame { along: 0.0, tx: 1.0, tz: 0.0 };

/// One material's worth of ground-hugging triangles, toned like the terrain under them.
pub struct Layer<'r> {
    lift: f64,
    look: Look,
    border: Border,
    reach: Option<&'r Reach>,
    /// A surface the layer must not lie under: a triangle deeper inside it than `SHOULDER_UNDER` is left out.
    under: Option<&'r Reach>,
    positions: Vec<f32>,
    normals: Vec<f32>,
    colors: Vec<f32>,
    custom: Vec<f32>,
    uvs: Vec<f32>,
    indices: Vec<u32>,
    /// The paint of the road being laid, packed, for an asphalt layer's vertices.
    pub profile: f64,
    /// The largest gap between its vertices along and across a ribbon, metres (`Draped::step`).
    step: f64,
}

impl<'r> Layer<'r> {
    pub fn new(lift: f64, look: Look, border: Border, reach: Option<&'r Reach>, under: Option<&'r Reach>, step: f64) -> Self {
        Layer { lift, look, border, reach, under, positions: Vec::new(), normals: Vec::new(), colors: Vec::new(), custom: Vec::new(), uvs: Vec::new(), indices: Vec::new(), profile: 0.0, step }
    }

    /// A layer drawn whole, at `lift` over the ground.
    pub fn plain(lift: f64, step: f64) -> Self {
        Self::new(lift, Look::Plain, [0.0, 0.0, 1.0, 1.0], None, None, step)
    }

    /// The largest gap between its vertices, metres.
    pub fn step(&self) -> f64 {
        self.step
    }

    fn wanders(&self) -> bool {
        matches!(self.look, Look::Worn { wanders: true, .. })
    }

    /// A vertex on the ground at `(x, z)`, raised by `lift`. `across` is where it is across the ribbon,
    /// -1 to 1, and `half` the ribbon's half width there, metres; `along` and `lateral` where it is
    /// along and across the road, for asphalt's paint.
    #[allow(clippy::too_many_arguments)]
    pub fn vertex(&mut self, shade: &mut dyn Surface, x: f64, z: f64, lift: f64, across: f64, half: f64, along: f64, lateral: f64) -> u32 {
        let normal = shade.normal(x, z);
        let y = shade.height(x, z);
        let tone = tone_of(normal, y, shade.mean(x, z));
        self.positions.extend([x as f32, (y + lift) as f32, z as f32]);
        self.normals.extend(normal.map(|n| n as f32));
        self.colors.extend([tone as f32; 3]);
        if self.look != Look::Plain {
            // An edge lying inside another strip, at a junction, is the middle of the road, not its edge.
            let inside = match self.reach {
                Some(reach) if half > 0.0 => (1.0 - reach.depth(x, z) / half).clamp(0.0, 1.0),
                _ => across.abs(),
            };
            match self.look {
                Look::Asphalt => self.custom.extend([inside as f32, along as f32, lateral as f32, (half + PROFILE_SCALE * self.profile) as f32]),
                Look::Worn { ragged, .. } => self.custom.extend([inside as f32, ragged as f32, tone as f32, half as f32]),
                Look::Plain => {}
            }
            let [x0, z0, x1, z1] = self.border;
            self.uvs.extend([((x - x0) / (x1 - x0)) as f32, ((z - z0) / (z1 - z0)) as f32]);
        }
        (self.positions.len() / 3 - 1) as u32
    }

    /// A vertex at the layer's own lift, with nothing across.
    pub fn point(&mut self, shade: &mut dyn Surface, x: f64, z: f64) -> u32 {
        self.vertex(shade, x, z, self.lift, 0.0, 0.0, 0.0, 0.0)
    }

    /// A vertex at `lift`, with nothing across.
    pub fn raised(&mut self, shade: &mut dyn Surface, x: f64, z: f64, lift: f64) -> u32 {
        self.vertex(shade, x, z, lift, 0.0, 0.0, 0.0, 0.0)
    }

    /// A triangle, wound so it faces up whichever way round its corners were given.
    pub fn triangle(&mut self, a: u32, b: u32, c: u32) {
        let p = |v: u32, k: usize| f64::from(self.positions[v as usize * 3 + k]);
        if let Some(under) = self.under
            && under.depth((p(a, 0) + p(b, 0) + p(c, 0)) / 3.0, (p(a, 2) + p(b, 2) + p(c, 2)) / 3.0) > SHOULDER_UNDER
        {
            return;
        }
        let up = (p(b, 2) - p(a, 2)) * (p(c, 0) - p(a, 0)) - (p(b, 0) - p(a, 0)) * (p(c, 2) - p(a, 2));
        if up > 0.0 {
            self.indices.extend([a, b, c]);
        } else {
            self.indices.extend([a, c, b]);
        }
    }

    /// A round patch of rings no more than the layer's step apart, so it keeps to the ground out to its rim.
    pub fn disc(&mut self, shade: &mut dyn Surface, x: f64, z: f64, radius: f64, frame: Frame, hole: f64) {
        let rings = ((radius - hole) / self.step).ceil().max(1.0) as usize;
        let lift = self.lift;
        let mut at = |layer: &mut Self, px: f64, pz: f64, across: f64| {
            let (dx, dz) = (px - x, pz - z);
            layer.vertex(shade, px, pz, lift, across, radius, frame.along + dx * frame.tx + dz * frame.tz, -dx * frame.tz + dz * frame.tx)
        };
        let centre = if hole > 0.0 { u32::MAX } else { at(self, x, z, 0.0) };
        let mut inner: Vec<u32> = if hole > 0.0 { (0..DISC).map(|i| at(self, x + DISC_COS[i] * hole, z + DISC_SIN[i] * hole, hole / radius)).collect() } else { Vec::new() };
        for k in 1..=rings {
            let r = hole + ((radius - hole) * k as f64) / rings as f64;
            let ring: Vec<u32> = (0..DISC).map(|i| at(self, x + DISC_COS[i] * r, z + DISC_SIN[i] * r, r / radius)).collect();
            for i in 0..DISC {
                let next = (i + 1) % DISC;
                if k == 1 && hole == 0.0 {
                    self.triangle(centre, ring[i], ring[next]);
                } else {
                    self.triangle(inner[i], ring[i], ring[next]);
                    self.triangle(inner[i], ring[next], inner[next]);
                }
            }
            inner = ring;
        }
    }

    /// A strip along `a -> b`, `half` either side, cut across as well as along so it keeps to the
    /// ground. `start_cut` and `end_cut` slant its ends for a mitre; `start_half` and `end_half` are the
    /// half widths it narrows to at its ends. With a `hole`, two bands either side of the middle.
    #[allow(clippy::too_many_arguments)]
    pub fn segment(&mut self, shade: &mut dyn Surface, a: Point2, b: Point2, half: f64, along: f64, hole: f64, start_cut: f64, end_cut: f64, start_half: f64, end_half: f64) {
        let ([ax, az], [bx, bz]) = (a, b);
        let length = js_hypot2(bx - ax, bz - az);
        if length < 1e-4 {
            return;
        }
        let px = -(bz - az) / length;
        let pz = (bx - ax) / length;
        let (tx, tz) = ((bx - ax) / length, (bz - az) / length);
        let parts = (length / self.step).ceil().max(1.0) as usize;
        let sides: &[(f64, f64)] = if hole > 0.0 { &[(-1.0, -hole / half), (hole / half, 1.0)] } else { &[(-1.0, 1.0)] };
        let wanders = self.wanders();
        for &(from, to) in sides {
            let across = (((to - from) * half * if wanders { 1.0 + WIDTH_JITTER } else { 1.0 }) / self.step).ceil().max(if hole > 0.0 { 1.0 } else { 2.0 }) as usize;
            let mut previous: Option<Vec<u32>> = None;
            for k in 0..=parts {
                let kf = k as f64;
                let pf = parts as f64;
                let x = ax + ((bx - ax) * kf) / pf;
                let z = az + ((bz - az) * kf) / pf;
                let run = TAPER.min(length / 2.0);
                let (from_start, from_end) = ((length * kf) / pf, length - (length * kf) / pf);
                let tapered = if from_start < run {
                    start_half + ((half - start_half) * from_start) / run
                } else if from_end < run {
                    end_half + ((half - end_half) * from_end) / run
                } else {
                    half
                };
                let width = if wanders { worn_half(half, x, z) } else { tapered };
                let mut section = Vec::with_capacity(across + 1);
                for j in 0..=across {
                    let t = from + ((to - from) * j as f64) / across as f64;
                    let lateral = t * width;
                    let shear = lateral * (start_cut + ((end_cut - start_cut) * kf) / pf);
                    section.push(self.vertex(shade, x + px * lateral + tx * shear, z + pz * lateral + tz * shear, self.lift, t, width, along + (length * kf) / pf + shear, lateral));
                }
                if let Some(previous) = &previous {
                    for j in 0..across {
                        self.triangle(previous[j], previous[j + 1], section[j]);
                        self.triangle(previous[j + 1], section[j + 1], section[j]);
                    }
                }
                previous = Some(section);
            }
        }
    }

    /// A car park: `rings` filled even-odd, cut into bands across z and each band along x so that no
    /// vertex is more than the layer's step from the next.
    pub fn area(&mut self, shade: &mut dyn Surface, rings: &Lot) {
        let mut sides: Vec<[f64; 4]> = Vec::new();
        let mut levels: Vec<f64> = Vec::new();
        for ring in rings {
            for i in 0..ring.len() {
                let ([ax, az], [bx, bz]) = (ring[i], ring[(i + 1) % ring.len()]);
                levels.push(az);
                if az < bz {
                    sides.push([ax, az, bx, bz]);
                } else if bz < az {
                    sides.push([bx, bz, ax, az]);
                }
            }
        }
        if sides.is_empty() {
            return;
        }
        let top = levels.iter().copied().fold(f64::INFINITY, f64::min);
        let bottom = levels.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let step = self.step;
        let mut z = (top / step).ceil() * step;
        while z < bottom {
            levels.push(z);
            z += step;
        }
        levels.sort_by(|a, b| sign_order(a - b));
        let lift = self.lift;
        let mut at = |layer: &mut Self, x: f64, z: f64| layer.vertex(shade, x, z, lift, 1.0, LOT_EDGE, x, LOT_FAR);
        for k in 0..levels.len().saturating_sub(1) {
            let (z0, z1) = (levels[k], levels[k + 1]);
            if z1 - z0 < 1e-4 {
                continue;
            }
            let mut crossing: Vec<(f64, f64)> = sides
                .iter()
                .filter(|&&[_, az, _, bz]| az <= z0 && bz >= z1)
                .map(|&[ax, az, bx, bz]| (ax + ((bx - ax) * (z0 - az)) / (bz - az), ax + ((bx - ax) * (z1 - az)) / (bz - az)))
                .collect();
            crossing.sort_by(|a, b| sign_order(a.0 + a.1 - b.0 - b.1));
            let mut i = 0;
            while i + 1 < crossing.len() {
                let (left, right) = (crossing[i], crossing[i + 1]);
                let parts = ((right.0 - left.0).max(right.1 - left.1) / step).ceil().max(1.0) as usize;
                let mut previous: Option<(u32, u32)> = None;
                for j in 0..=parts {
                    let t = j as f64;
                    let p = parts as f64;
                    let first = at(self, left.0 + ((right.0 - left.0) * t) / p, z0);
                    let second = at(self, left.1 + ((right.1 - left.1) * t) / p, z1);
                    if let Some((p0, p1)) = previous {
                        self.triangle(p0, first, p1);
                        self.triangle(first, second, p1);
                    }
                    previous = Some((first, second));
                }
                i += 2;
            }
        }
    }

    /// The layer as a ribbon drawn in `color` with depth bias `offset`, or `None` when it has no triangles.
    pub fn ribbon(self, color: u32, offset: f64) -> Option<Ribbon> {
        if self.indices.is_empty() {
            return None;
        }
        let shaped = self.look != Look::Plain;
        Some(Ribbon {
            positions: self.positions,
            normals: self.normals,
            colors: self.colors,
            custom: shaped.then_some(self.custom),
            uvs: shaped.then_some(self.uvs),
            indices: self.indices,
            color,
            look: self.look.code(),
            offset,
        })
    }
}

/// The order a JavaScript comparator returning `difference` gives.
fn sign_order(difference: f64) -> std::cmp::Ordering {
    if difference < 0.0 {
        std::cmp::Ordering::Less
    } else if difference > 0.0 {
        std::cmp::Ordering::Greater
    } else {
        std::cmp::Ordering::Equal
    }
}

/// Whether `(x, z)` lies on the tile's `border`, where a road carries on in the next tile.
pub(crate) fn on_border([x, z]: Point2, border: &Border) -> bool {
    (x - border[0]).abs() < 0.01 || (x - border[2]).abs() < 0.01 || (z - border[1]).abs() < 0.01 || (z - border[3]).abs() < 0.01
}

/// What a tile drapes on its ground, ready to be ribboned.
pub struct Draped<'a> {
    pub roads: &'a [roads::Road],
    pub rails: &'a [rails::Rail],
    pub ski: &'a [ski::SkiTrail],
    pub lots: &'a [Lot],
    /// The largest gap between a ribbon's vertices along and across it, metres: `FINE` in the browser,
    /// coarser where triangles are dearer.
    pub step: f64,
}

/// The roads', car parks', rails' and ski tracks' ribbons of a tile on `ground`, and past its edge on
/// the grounds `around` it, in a winter world or not (`ribbonsOf` in `groundmesh.ts`).
pub fn ribbons_of(draped: &Draped, ground: &crate::relief::Ground, around: Option<&crate::relief::Around>, winter: bool) -> Vec<Ribbon> {
    if draped.roads.is_empty() && draped.rails.is_empty() && draped.ski.is_empty() && draped.lots.is_empty() {
        return Vec::new();
    }
    let size = (ground.side - 1) as f64 * ground.cell;
    let border = [ground.x0, ground.z0, ground.x0 + size, ground.z0 + size];
    let sample = crate::relief::sampler(ground, around);
    let mut shade = shade::GroundShade::new(&sample, ground.cell, border);
    let mut out = roads::road_ribbons(draped.roads, &mut shade, &border, draped.lots, winter, draped.step);
    out.extend(rails::rail_ribbons(draped.rails, &mut shade, &border, winter, draped.step));
    out.extend(ski::ski_ribbons(draped.ski, &mut shade, draped.step));
    out
}
