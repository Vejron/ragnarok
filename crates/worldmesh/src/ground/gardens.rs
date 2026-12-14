//! What grows in a house's garden (`gardenplan.ts`, GROUND-COVER.md#gardens): a flower bed along its sunniest wall
//! and a rhubarb patch out at the back, on open grass clear of buildings and trees.

use super::forest::WOOD_STRIDE;
use super::surface::{SURFACE_CELL, SURFACE_GRASS, TileSurface};
use super::{Cover, NONE, P2, bits, cover_ids};
use crate::{js_hypot2, js_min, js_round};
use shared::world::{BUILDING_CABIN, BUILDING_FARMHOUSE, BUILDING_FLATS, BUILDING_PLAIN, BUILDING_TERRACE, BUILDING_VILLA, COVER_GARDEN, COVER_PARK};

/// What a garden item is (`GARDEN_*`).
pub const GARDEN_RHUBARB: f64 = 0.0;
pub const GARDEN_FLOWERS: f64 = 1.0;
/// The flower colours a bed's clumps pick from (`FLOWER_COLORS`): only their number matters here.
const FLOWER_COLORS: f64 = 7.0;

/// A building as the gardens and the grass see it: its outline and yards, metres, its `BUILDING_*`,
/// and which way its road lies (`[0, 0]` for none).
#[derive(Clone, Debug, Default)]
pub struct Plot {
    pub footprint: Vec<P2>,
    pub holes: Vec<Vec<P2>>,
    pub kind: u8,
    pub front: P2,
}

/// One tile's gardens: items `[kind, x, z, radius, height or colour, seed]` each, and beds of four corners, x and z each.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GardenPlan {
    pub items: Vec<f32>,
    pub beds: Vec<f32>,
}

/// How likely each kind of house is to have a flower bed and a rhubarb patch; kinds not here have neither.
fn chances(kind: u8) -> Option<[f64; 2]> {
    match kind {
        BUILDING_FARMHOUSE => Some([0.6, 0.65]),
        BUILDING_PLAIN => Some([0.6, 0.3]),
        BUILDING_TERRACE => Some([0.5, 0.1]),
        BUILDING_VILLA => Some([0.75, 0.25]),
        BUILDING_CABIN => Some([0.15, 0.3]),
        BUILDING_FLATS => Some([0.3, 0.0]),
        _ => None,
    }
}

/// A building with more floor than this is no house to garden round, square metres.
const MAX_AREA: f64 = 700.0;
/// A house with a grave within this of its middle stands in a churchyard, metres.
const CHURCHYARD: f64 = 25.0;
/// A bed's depth out from the wall, metres, how far out it starts, and how far short of each corner it stops.
const BED_DEPTH: f64 = 0.75;
const BED_OUT: f64 = 0.15;
const BED_INSET: f64 = 0.6;
/// A wall shorter than this has no bed, metres.
const BED_MIN: f64 = 3.0;
/// Flower clumps along a bed, one every this many metres in each of its two rows.
const FLOWER_STEP: f64 = 0.45;

/// A number 0 to 1 from `a`, `b` and `salt`, the same in every worker.
fn hash(a: f64, b: f64, salt: u32) -> f64 {
    let mut h = bits(js_round(a * 16.0)).wrapping_mul(0x27d4_eb2d) ^ bits(js_round(b * 16.0)).wrapping_mul(0x1656_67b1) ^ salt.wrapping_mul(0x9e37_79b1);
    h = (h ^ (h >> 15)).wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 13)).wrapping_mul(0xc2b2_ae35);
    f64::from(h ^ (h >> 16)) / 4294967296.0
}

/// The distance from `(x, z)` to the segment `a`–`b`.
fn to_segment(x: f64, z: f64, [ax, az]: P2, [bx, bz]: P2) -> f64 {
    let (dx, dz) = (bx - ax, bz - az);
    let length2 = dx * dx + dz * dz;
    let t = if length2 > 0.0 { (((x - ax) * dx + (z - az) * dz) / length2).clamp(0.0, 1.0) } else { 0.0 };
    js_hypot2(x - ax - t * dx, z - az - t * dz)
}

pub(crate) fn inside(ring: &[P2], x: f64, z: f64) -> bool {
    let mut odd = false;
    let mut j = ring.len().wrapping_sub(1);
    for i in 0..ring.len() {
        let ([ax, az], [bx, bz]) = (ring[i], ring[j]);
        if (az > z) != (bz > z) && x < ax + ((z - az) / (bz - az)) * (bx - ax) {
            odd = !odd;
        }
        j = i;
    }
    odd
}

/// One wall of a house: its first corner, length, unit direction and outward normal.
struct Wall {
    a: P2,
    length: f64,
    along: P2,
    out: P2,
}

/// The wall of `walls` facing furthest along `(x, z)`: the first of the best, as `reduce` keeps it.
fn facing(walls: &[Wall], x: f64, z: f64) -> usize {
    let mut best = 0;
    for (i, wall) in walls.iter().enumerate().skip(1) {
        if wall.out[0] * x + wall.out[1] * z > walls[best].out[0] * x + walls[best].out[1] * z {
            best = i;
        }
    }
    best
}

/// The gardens of a tile's houses, those whose middle is on it (`gardenPlan`). `surface` is the tile's
/// surface grid: a garden grows only on grass, in a garden, a park or plain ground, clear of every
/// building and of the trees in `woods`; a house with any of `graves` (x and z each) near has none.
pub fn garden_plan(cover: &[Cover], buildings: &[Plot], surface: &TileSurface, woods: &[f32], graves: &[f32]) -> GardenPlan {
    let (x0, z0, side) = (surface.x0, surface.z0, surface.side);
    let size = side as f64 * SURFACE_CELL;
    let ids = cover_ids(cover, x0, z0, size, side);
    let (mut items, mut beds): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
    let boxes: Vec<[f64; 4]> = buildings
        .iter()
        .map(|b| b.footprint.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |[a, b, c, d], &[x, z]| [js_min(a, x), js_min(b, z), crate::js_max(c, x), crate::js_max(d, z)]))
        .collect();
    // Whether a thing of `radius` can stand at `(x, z)`, `room` metres clear of every building.
    let open = |x: f64, z: f64, radius: f64, room: f64| {
        let (column, row) = (((x - x0) / SURFACE_CELL).floor(), ((z - z0) / SURFACE_CELL).floor());
        if column < 0.0 || row < 0.0 || column >= side as f64 || row >= side as f64 {
            return false;
        }
        let k = row as usize * side + column as usize;
        let kind = ids[k];
        if surface.cells[k] != SURFACE_GRASS || (kind != NONE && kind != COVER_GARDEN && kind != COVER_PARK) {
            return false;
        }
        let reach = radius + room;
        for (b, building) in buildings.iter().enumerate() {
            let [min_x, min_z, max_x, max_z] = boxes[b];
            if x < min_x - reach || x > max_x + reach || z < min_z - reach || z > max_z + reach {
                continue;
            }
            // A yard inside a building is open ground, as far from its walls as from any.
            if inside(&building.footprint, x, z) && !building.holes.iter().any(|yard| inside(yard, x, z)) {
                return false;
            }
            for walls in std::iter::once(&building.footprint).chain(&building.holes) {
                let mut j = walls.len().wrapping_sub(1);
                for i in 0..walls.len() {
                    if to_segment(x, z, walls[j], walls[i]) < reach {
                        return false;
                    }
                    j = i;
                }
            }
        }
        for tree in woods.chunks_exact(WOOD_STRIDE) {
            if js_hypot2(x - f64::from(tree[0]), z - f64::from(tree[1])) < radius + 0.6 + f64::from(tree[2]) * 0.3 {
                return false;
            }
        }
        true
    };

    for house in buildings {
        let ring = &house.footprint;
        let Some(chances) = chances(house.kind) else { continue };
        if ring.len() < 3 {
            continue;
        }
        // Which way round the outline runs, so each wall's outward side is known.
        let (mut twice, mut cx, mut cz) = (0.0, 0.0, 0.0);
        let mut j = ring.len() - 1;
        for i in 0..ring.len() {
            twice += ring[j][0] * ring[i][1] - ring[i][0] * ring[j][1];
            cx += ring[i][0];
            cz += ring[i][1];
            j = i;
        }
        let (cx, cz) = (cx / ring.len() as f64, cz / ring.len() as f64);
        if twice.abs() / 2.0 > MAX_AREA || x0 > cx || cx >= x0 + size || z0 > cz || cz >= z0 + size {
            continue;
        }
        if graves.chunks_exact(2).any(|g| js_hypot2(f64::from(g[0]) - cx, f64::from(g[1]) - cz) < CHURCHYARD) {
            continue;
        }
        let turn = if twice > 0.0 { 1.0 } else { -1.0 };
        let roll = |salt: u32| hash(cx, cz, salt);
        let [fx, fz] = house.front;
        let fl = js_hypot2(fx, fz);
        let fl = if fl == 0.0 || fl.is_nan() { 1.0 } else { fl };
        // Toward the road the garden is open; its back is away from the road, or the north without one.
        let (back_x, back_z) = if fx == 0.0 && fz == 0.0 { (0.0, -1.0) } else { (-fx / fl, -fz / fl) };
        let walls: Vec<Wall> = (0..ring.len())
            .map(|i| {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
                let length = js_hypot2(dx, dz);
                Wall { a, length, along: [dx / length, dz / length], out: [(turn * dz) / length, (-turn * dx) / length] }
            })
            .collect();
        let front = (fx != 0.0 || fz != 0.0).then(|| facing(&walls, fx, fz));

        // A bed along the wall that faces the sun most squarely (+z is south), but not the door's.
        if roll(1) < chances[0] {
            let mut sunny: Option<usize> = None;
            for (i, wall) in walls.iter().enumerate() {
                if Some(i) != front && wall.length >= BED_MIN && wall.out[1] > -0.2 && sunny.is_none_or(|s| wall.out[1] > walls[s].out[1]) {
                    sunny = Some(i);
                }
            }
            if let Some(sunny) = sunny {
                let Wall { a, along, out, length } = walls[sunny];
                let span = js_min(length - 2.0 * BED_INSET, 4.0 + roll(2) * 8.0);
                let start = BED_INSET + roll(3) * (length - 2.0 * BED_INSET - span);
                let at = |t: f64, depth: f64| [a[0] + along[0] * t + out[0] * depth, a[1] + along[1] * t + out[1] * depth];
                let corners = [at(start, BED_OUT), at(start + span, BED_OUT), at(start + span, BED_OUT + BED_DEPTH), at(start, BED_OUT + BED_DEPTH)];
                // The lawn beyond it must be open ground: a bed against a wall on a road is no bed.
                let [mx, mz] = at(start + span / 2.0, BED_OUT + BED_DEPTH + 1.5);
                if open(mx, mz, 0.2, 0.5) {
                    beds.extend(corners.iter().flatten());
                    let colors = [4, 5, 6].map(|salt| (roll(salt) * FLOWER_COLORS).floor());
                    for (row, depth) in [(0.0, BED_OUT + BED_DEPTH * 0.3), (1.0, BED_OUT + BED_DEPTH * 0.72)] {
                        let mut t = start + FLOWER_STEP * (0.5 + row * 0.5);
                        while t < start + span - 0.15 {
                            let [x, z] = at(t + (hash(t, depth, 7) - 0.5) * 0.15, depth);
                            // Bigger, and so taller, at the back of the bed against the wall.
                            let seed = hash(x, z, 8);
                            let colour = colors[(hash(x, z, 9) * 3.0).floor() as usize];
                            items.extend([GARDEN_FLOWERS, x, z, (if row == 0.0 { 0.2 } else { 0.15 }) + seed * 0.07, colour, seed]);
                            t += FLOWER_STEP;
                        }
                    }
                }
            }
        }

        // Out at the back, away from the road, a rhubarb patch a few metres from the wall.
        let back = &walls[facing(&walls, back_x, back_z)];
        let back_at = |t: f64, depth: f64| [back.a[0] + back.along[0] * t + back.out[0] * depth, back.a[1] + back.along[1] * t + back.out[1] * depth];
        if roll(30) < chances[1] {
            let plants = 1 + (roll(31) * 3.0).floor() as u32;
            let [px, pz] = back_at(roll(32) * back.length, 3.0 + roll(33) * 3.0);
            for k in 0..plants {
                // Not quite a whole turn: the TypeScript's number, which the gardens were laid out with.
                #[allow(clippy::approx_constant)]
                let angle = roll(34) * 6.283 + f64::from(k) * 2.1;
                let near = f64::from(k.min(1));
                let (x, z) = (px + libm::cos(angle) * 1.2 * near, pz + libm::sin(angle) * 1.2 * near);
                let radius = 0.5 + hash(x, z, 35) * 0.25;
                if open(x, z, radius, 0.8) {
                    items.extend([GARDEN_RHUBARB, x, z, radius, 0.5 + hash(x, z, 36) * 0.2, hash(x, z, 37)]);
                }
            }
        }
    }
    GardenPlan { items: items.into_iter().map(|v| v as f32).collect(), beds: beds.into_iter().map(|v| v as f32).collect() }
}
