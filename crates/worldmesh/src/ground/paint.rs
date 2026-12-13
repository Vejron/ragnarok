//! A tile's ground cover painted from above, for the native client: each cover's colour with the
//! drifts and patches that vary it, the floors of the woods' stands and what each tree drops, gravel
//! round the houses of a garden, straw under crops, the frayed line where natural ground meets
//! natural ground, and the ground darkened at the foot of walls and under lone trees.
//!
//! It is `paintCover` and `paintOcclusion` of the browser's `client/src/render/terrainmesh.ts` with
//! the same colours, layers and hashes, worked out a texel at a time where the browser fills and
//! strokes paths on a canvas: each texel takes the cover painted last over it, so an edge is a
//! texel's step, not a blended one, and a garden's flower beds are left out. The browser keeps its own painter,
//! reading the colours and layers here through `looks::paint`.

use super::forest::{FLOOR_HEATH, FLOOR_LEAF, FLOOR_MOSS, FOREST_CELL, Forest, STAND_FLOORS, WOOD_STRIDE, forest_of, stand_of};
use super::{Cover, P2, apply_moves, fray_moves, scan_rings};
use shared::world::{
    COVER_ASPHALT, COVER_FARM, COVER_GARDEN, COVER_GOLF_BUNKER, COVER_GOLF_FAIRWAY, COVER_GOLF_GREEN, COVER_GOLF_TEE, COVER_INDUSTRIAL, COVER_MARSH, COVER_MARSH_DEEP, COVER_MARSH_FAINT, COVER_PARK, COVER_ROCK,
    COVER_SAND, COVER_THICKET_FIGHT, COVER_THICKET_SLOW, COVER_THICKET_WALK, COVER_URBAN, COVER_WATER, COVER_WOOD, CROP_NONE, DECK_ASPHALT,
};

/// Open ground nothing covers, a meadow, sRGB (`GRASS_COLOR`).
pub const GRASS: u32 = 0x799f55;
/// Snow on the ground of a winter world, sRGB.
pub const SNOW: u32 = 0xe9edf2;
/// The gravel round a house in a garden, sRGB, and how far out from its walls it reaches, metres.
pub const GRAVEL: u32 = 0xaaa192;
pub const APRON_WIDTH: f64 = 2.0;
/// The ground under standing crops: straw (`CROP_GROUND_COLOR`).
pub const STRAW: u32 = 0xe2c86c;
/// How far from a wall the ground is darkened by the house shutting out the sky, metres, and how
/// much darker it is right at the wall's foot, 0 to 1. Two houses close together darken it more.
pub const FOOT_SHADE_REACH: f64 = 2.8;
pub const FOOT_SHADE: f64 = 0.45;
/// How much darker the ground is under the middle of a lone tree's crown, 0 to 1, and how far out
/// from the trunk it is darkened, in crown radii.
pub const TREE_SHADE: f64 = 0.2;
pub const TREE_SHADE_REACH: f64 = 1.35;
/// The threads a tile's texels are shared out between.
const PAINTERS: usize = 4;
/// No tree's litter lies nearer in than this, metres: a young tree drops some too.
pub const LITTER_MIN: f64 = 0.9;

/// A cover's colour from above (`COVER_COLORS`), sRGB: what the ground is under the blades, seen
/// from standing height, and not the colour a map gives it.
pub fn cover_colour(kind: u8) -> u32 {
    match kind {
        COVER_WATER => 0x5cc0f0,
        COVER_WOOD => 0x56733c,
        COVER_PARK => 0x85a95c,
        COVER_FARM => 0xc9c98a,
        COVER_SAND => 0xd8cfae,
        COVER_URBAN => 0xb9b5ab,
        COVER_ASPHALT => DECK_ASPHALT,
        COVER_GARDEN => 0x80a856,
        COVER_INDUSTRIAL => 0xa39d92,
        COVER_THICKET_SLOW => 0x4f7040,
        COVER_THICKET_WALK => 0x466639,
        COVER_THICKET_FIGHT => 0x3b5a32,
        COVER_MARSH => 0x6f8f6a,
        COVER_MARSH_DEEP => 0x5f7f5e,
        COVER_MARSH_FAINT => 0x83a36c,
        COVER_ROCK => 0xb6b5b2,
        COVER_GOLF_FAIRWAY => 0x86d063,
        COVER_GOLF_TEE => 0x7ccb5c,
        COVER_GOLF_GREEN => 0x62c457,
        COVER_GOLF_BUNKER => 0xf2e2b2,
        _ => GRASS,
    }
}

/// One layer of the variation painted over a cover's flat colour: a noise that repeats every
/// `period` metres, with features `period / cells` metres across. With no `tint` it lightens and
/// darkens the ground by up to `strength`; with one it lays patches of that colour (sRGB) over
/// `share` of the ground, `strength` opaque.
pub struct Layer {
    pub period: f64,
    pub cells: i32,
    pub strength: f64,
    pub tint: Option<(u32, f64)>,
}

/// A layer that lightens and darkens the ground by up to `strength`.
const fn tone(period: f64, cells: i32, strength: f64) -> Layer {
    Layer { period, cells, strength, tint: None }
}

/// A layer that lays patches of `tint` over `share` of the ground, `strength` opaque.
const fn patch(period: f64, cells: i32, strength: f64, tint: u32, share: f64) -> Layer {
    Layer { period, cells, strength, tint: Some((tint, share)) }
}

/// Meadow, and the open ground nothing covers: drifts of richer and drier grass.
pub const MEADOW: &[Layer] = &[tone(256.0, 12, 0.3), tone(64.0, 20, 0.16), patch(128.0, 14, 0.3, 0x9aa85a, 0.3)];
/// The salt of the meadow under everything (`paintLayers(ctx, MEADOW_LAYERS, -1, ...)`).
pub const OPEN: i32 = -1;

/// What is painted over each cover's colour, in order (`COVER_LAYERS`). A cover with none is flat.
pub fn cover_layers(kind: u8) -> &'static [Layer] {
    const WOOD: &[Layer] = &[tone(128.0, 18, 0.3), patch(96.0, 22, 0.4, 0x6b6a3e, 0.3), patch(64.0, 26, 0.35, 0x5f8a3c, 0.25)];
    const THICKET: &[Layer] = &[tone(128.0, 18, 0.28)];
    const GARDEN: &[Layer] = &[tone(128.0, 14, 0.14), patch(64.0, 22, 0.3, 0xa9b060, 0.22)];
    const ROCK: &[Layer] = &[tone(96.0, 28, 0.16), patch(128.0, 12, 0.28, 0xbfa9a0, 0.2), patch(64.0, 36, 0.5, 0xcbcfc2, 0.2), patch(64.0, 44, 0.45, 0x77777a, 0.12)];
    const SAND: &[Layer] = &[tone(128.0, 16, 0.14)];
    const FARM: &[Layer] = &[tone(256.0, 10, 0.14)];
    const URBAN: &[Layer] = &[tone(64.0, 24, 0.1)];
    const ASPHALT: &[Layer] = &[tone(64.0, 24, 0.06)];
    const INDUSTRIAL: &[Layer] = &[tone(64.0, 24, 0.18), patch(128.0, 14, 0.3, 0x8a8272, 0.25)];
    const MARSH: &[Layer] = &[tone(128.0, 20, 0.2)];
    match kind {
        COVER_PARK => MEADOW,
        COVER_WOOD => WOOD,
        COVER_THICKET_SLOW | COVER_THICKET_WALK | COVER_THICKET_FIGHT => THICKET,
        COVER_GARDEN => GARDEN,
        COVER_ROCK => ROCK,
        COVER_SAND => SAND,
        COVER_FARM => FARM,
        COVER_URBAN => URBAN,
        COVER_ASPHALT => ASPHALT,
        COVER_INDUSTRIAL => INDUSTRIAL,
        COVER_MARSH | COVER_MARSH_DEEP | COVER_MARSH_FAINT => MARSH,
        _ => &[],
    }
}

/// What a cover's layers are salted by, so each kind's drifts are its own: its kind, but a park's are
/// the meadow's, its drifts running on from the open ground round it (as the browser's `COVER_LAYERS`
/// shares `MEADOW_LAYERS`).
pub fn layer_salt(kind: u8) -> i32 {
    match kind {
        COVER_PARK => OPEN,
        _ => i32::from(kind),
    }
}

/// A wood's floor under each stand of `STAND_FLOORS` (`FLOOR_COLORS` and `FLOOR_LAYERS`): pine
/// heath, dry and open, the olive of lingonberry and heather; moss under spruce, deep green in the
/// shade; grass and herbs under birch.
pub const FLOORS: [(u8, u32, &[Layer]); 3] = [
    (FLOOR_HEATH, 0x6d7648, &[tone(128.0, 18, 0.28), patch(64.0, 14, 0.4, 0x4f6a3a, 0.3), patch(64.0, 22, 0.4, 0x8a6c44, 0.2), patch(64.0, 40, 0.6, 0xb4bca2, 0.2)]),
    (FLOOR_MOSS, 0x4a6c35, &[tone(128.0, 18, 0.3), patch(128.0, 14, 0.5, 0x34492a, 0.22), patch(64.0, 30, 0.45, 0x6f9a3e, 0.28), patch(64.0, 26, 0.4, 0x5c5034, 0.14)]),
    (FLOOR_LEAF, 0x6b9549, &[tone(128.0, 16, 0.3), patch(64.0, 20, 0.4, 0x58a03e, 0.25), patch(64.0, 28, 0.4, 0x97824a, 0.2)]),
];

/// What a tree drops round its foot, by its stand (`LITTER`): its colour, how opaque at the trunk,
/// and how far out it lies as a share of the crown's radius.
pub const LITTER: [(u32, f64, f64); 3] = [(0x8c6c44, 0.45, 0.75), (0x6e5236, 0.7, 1.05), (0x94864f, 0.3, 0.85)];

type Rgb = [f64; 3];

fn rgb(colour: u32) -> Rgb {
    std::array::from_fn(|k| f64::from((colour >> (16 - 8 * k)) & 0xff) / 255.0)
}

fn mixed(from: Rgb, to: Rgb, share: f64) -> Rgb {
    std::array::from_fn(|k| from[k] + (to[k] - from[k]) * share)
}

/// A hash of a lattice point to 0..1 (`layerHash`).
fn layer_hash(i: i32, j: i32, salt: i32) -> f64 {
    let mut h = (i.wrapping_mul(0x9e3779b1_u32 as i32) ^ j.wrapping_mul(0x85ebca77_u32 as i32) ^ salt.wrapping_mul(0xc2b2ae3d_u32 as i32)) as u32;
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a2d39);
    f64::from((h ^ (h >> 15)) >> 8) / 16777216.0
}

/// Texels along a layer's noise tile (`LAYER_PIXELS`).
const LAYER_PIXELS: usize = 256;

/// A layer's noise, 0 to 255, at each texel of a square tile that repeats at its edges
/// (`layerNoise`): `cells` lattice cells across, and a second octave of twice as many at half the
/// weight.
pub fn layer_tile(cells: i32, salt: i32) -> Vec<u8> {
    let octave = |n: i32, x: f64, z: f64, seed: i32| {
        let (i, j) = (x.floor(), z.floor());
        let (u, v) = (x - i, z - j);
        let (su, sv) = (u * u * (3.0 - 2.0 * u), v * v * (3.0 - 2.0 * v));
        let at = |di: i32, dj: i32| layer_hash((i as i32 + di).rem_euclid(n), (j as i32 + dj).rem_euclid(n), seed);
        let top = at(0, 0) + (at(1, 0) - at(0, 0)) * su;
        top + (at(0, 1) + (at(1, 1) - at(0, 1)) * su - top) * sv
    };
    let mut out = Vec::with_capacity(LAYER_PIXELS * LAYER_PIXELS);
    for row in 0..LAYER_PIXELS {
        for column in 0..LAYER_PIXELS {
            let (x, z) = (column as f64 / LAYER_PIXELS as f64 * f64::from(cells), row as f64 / LAYER_PIXELS as f64 * f64::from(cells));
            let value = (octave(cells, x, z, salt) * 2.0 + octave(cells * 2, x * 2.0, z * 2.0, salt.wrapping_add(101))) / 3.0;
            out.push((value * 255.0).round() as u8);
        }
    }
    out
}

/// Each layer's noise tile, made the first time it is painted with and kept: they are the same for
/// every tile of every world.
static TILES: std::sync::Mutex<Vec<Made>> = std::sync::Mutex::new(Vec::new());

/// A noise tile that has been made, with the cells and the salt it was made from.
type Made = ((i32, i32), std::sync::Arc<Vec<u8>>);

/// The noise tiles of `layers` salted by `kind`, in their order.
fn tiles_of(layers: &[Layer], kind: i32) -> Vec<std::sync::Arc<Vec<u8>>> {
    let mut tiles = TILES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    layers
        .iter()
        .enumerate()
        .map(|(index, layer)| {
            let key = (layer.cells, kind * 16 + index as i32);
            if let Some((_, tile)) = tiles.iter().find(|(made, _)| *made == key) {
                return tile.clone();
            }
            let tile = std::sync::Arc::new(layer_tile(key.0, key.1));
            tiles.push((key, tile.clone()));
            tile
        })
        .collect()
}

/// A layer's noise at `(x, z)` in the world, metres, 0 to 1: its tile laid every `period` metres
/// from the world's middle, read between its four texels round the point.
fn layer_noise(layer: &Layer, tile: &[u8], x: f64, z: f64) -> f64 {
    let scale = LAYER_PIXELS as f64 / layer.period;
    let (u, v) = (x.rem_euclid(layer.period) * scale, z.rem_euclid(layer.period) * scale);
    let (i, j) = (u as usize, v as usize);
    let (fu, fv) = (u - i as f64, v - j as f64);
    let at = |i: usize, j: usize| f64::from(tile[(j % LAYER_PIXELS) * LAYER_PIXELS + i % LAYER_PIXELS]);
    let (top, bottom) = (at(i, j) + (at(i + 1, j) - at(i, j)) * fu, at(i, j + 1) + (at(i + 1, j + 1) - at(i, j + 1)) * fu);
    (top + (bottom - top) * fv) / 255.0
}

/// Some layers with their noise, ready to paint with.
struct Laid {
    layers: &'static [Layer],
    tiles: Vec<std::sync::Arc<Vec<u8>>>,
}

impl Laid {
    fn of(layers: &'static [Layer], kind: i32) -> Self {
        Laid { layers, tiles: tiles_of(layers, kind) }
    }
}

/// `colour` with `laid`'s layers painted over it at `(x, z)` (`paintLayers`): each cover's drifts
/// lie their own way, and they are anchored to the world, so a patch carries on across the edge of
/// a tile.
fn layered(mut colour: Rgb, laid: &Laid, x: f64, z: f64) -> Rgb {
    for (layer, tile) in laid.layers.iter().zip(&laid.tiles) {
        let value = layer_noise(layer, tile, x, z);
        colour = match layer.tint {
            // A canvas's `overlay`, which leaves the ground as it is under mid-grey.
            None => {
                let grey = (0.5 + (value - 0.5) * 2.2).clamp(0.0, 1.0);
                colour.map(|c| {
                    let over = if c < 0.5 { 2.0 * c * grey } else { 1.0 - 2.0 * (1.0 - c) * (1.0 - grey) };
                    c + (over - c) * layer.strength
                })
            }
            // The noise of two octaves keeps to the middle: this much of it is under each level.
            Some((tint, share)) => mixed(colour, rgb(tint), ((value - (0.5 + (0.5 - share) * 0.5)) / 0.08).clamp(0.0, 1.0) * layer.strength),
        };
    }
    colour
}

/// How opaque a soft disc is `d` of the way from its middle to its rim, with `half` of it at
/// `at_half` (a canvas's radial gradient of three stops).
fn disc(d: f64, half: f64, at_half: f64) -> f64 {
    if d >= 1.0 {
        0.0
    } else if d < half {
        1.0 + (at_half - 1.0) * d / half
    } else {
        at_half * (1.0 - d) / (1.0 - half)
    }
}

/// How far `p` is from the segment `a` to `b`, metres.
fn off_segment(p: P2, a: P2, b: P2) -> f64 {
    let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
    let length = dx * dx + dz * dz;
    let t = if length > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / length).clamp(0.0, 1.0) } else { 0.0 };
    (p[0] - a[0] - dx * t).hypot(p[1] - a[1] - dz * t)
}

/// What of a tile its ground is painted from.
pub struct Painted<'a> {
    pub covers: &'a [Cover],
    /// Each building's walls from above: its footprint and then its courtyards, metres.
    pub buildings: &'a [Vec<Vec<P2>>],
    /// The tile's trees, `WOOD_STRIDE` numbers each (`woodsOf`).
    pub woods: &'a [f32],
    /// What grows in each cell of the tile's fields (`Tile::crops`), or nothing.
    pub crops: &'a [u8],
    /// Whether snow lies: everything but asphalt is white, with the shade at the walls' feet.
    pub winter: bool,
}

/// A tile's ground from above, sRGB, three bytes a texel, `pixels` a side, rows from `z0`: the tile
/// is `size` metres a side from `(x0, z0)`.
pub fn paint_cover(source: &Painted, x0: f64, z0: f64, size: f64, pixels: usize) -> Vec<u8> {
    let texel = size / pixels as f64;
    let at = |row: usize, column: usize| (x0 + (column as f64 + 0.5) * texel, z0 + (row as f64 + 0.5) * texel);
    // How far each texel is from the nearest wall, within the shade's reach, and how much the
    // houses leave of its light: each house darkens by itself, so two close together add up.
    let mut wall = vec![f32::MAX; pixels * pixels];
    let mut light = vec![1f32; pixels * pixels];
    for rings in source.buildings {
        // The house's own grid of distances, a segment of its walls at a time: only the texels
        // within the shade's reach of a segment are looked at for it.
        let bounds = rings.iter().flatten().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]);
        let texels = |low: f64, high: f64, origin: f64| {
            let from = ((low - FOOT_SHADE_REACH - origin) / texel - 0.5).ceil().max(0.0) as usize;
            let to = (((high + FOOT_SHADE_REACH - origin) / texel - 0.5).floor() + 1.0).clamp(0.0, pixels as f64) as usize;
            from..to.max(from)
        };
        let (rows, columns) = (texels(bounds[1], bounds[3], z0), texels(bounds[0], bounds[2], x0));
        let wide = columns.len();
        let mut near = vec![f32::MAX; rows.len() * wide];
        for (a, b) in rings.iter().flat_map(|ring| (0..ring.len()).map(move |i| (ring[i], ring[(i + 1) % ring.len()]))) {
            for row in texels(a[1].min(b[1]), a[1].max(b[1]), z0) {
                for column in texels(a[0].min(b[0]), a[0].max(b[0]), x0) {
                    let (x, z) = at(row, column);
                    let k = (row - rows.start) * wide + column - columns.start;
                    near[k] = near[k].min(off_segment([x, z], a, b) as f32);
                }
            }
        }
        for (k, away) in near.into_iter().enumerate().filter(|(_, away)| f64::from(*away) < FOOT_SHADE_REACH) {
            let k = (rows.start + k / wide) * pixels + columns.start + k % wide;
            wall[k] = wall[k].min(away);
            light[k] *= (1.0 - FOOT_SHADE).powf(1.0 - f64::from(away) / FOOT_SHADE_REACH) as f32;
        }
    }

    // Which cover is painted last over each texel, the only one of them that shows.
    const OPEN_GROUND: u16 = u16::MAX;
    let mut last = vec![OPEN_GROUND; pixels * pixels];
    for (index, cover) in source.covers.iter().enumerate().take(usize::from(OPEN_GROUND)) {
        if !source.winter || cover.kind == COVER_ASPHALT {
            scan_rings(&cover.rings, x0, z0, pixels, texel, |row, from, to| last[row * pixels + from..row * pixels + to].fill(index as u16));
        }
    }
    let wooded = |k: usize| last[k] != OPEN_GROUND && source.covers[usize::from(last[k])].kind == COVER_WOOD;
    let mut ground: Vec<Rgb> = Vec::with_capacity(pixels * pixels);
    if source.winter {
        ground.extend(last.iter().map(|&cover| rgb(if cover == OPEN_GROUND { SNOW } else { DECK_ASPHALT })));
    } else {
        let meadow = Laid::of(MEADOW, OPEN);
        // Each kind of cover on the tile with its layers, and the three stands' floors.
        let mut kinds: Vec<(u8, Laid)> = Vec::new();
        for cover in source.covers {
            if !kinds.iter().any(|(kind, _)| *kind == cover.kind) {
                kinds.push((cover.kind, Laid::of(cover_layers(cover.kind), layer_salt(cover.kind))));
            }
        }
        let floors: Vec<Laid> = FLOORS.iter().map(|(floor, _, layers)| Laid::of(layers, 64 + i32::from(*floor))).collect();
        let forest = (!source.woods.is_empty() && source.covers.iter().any(|cover| cover.kind == COVER_WOOD)).then(|| forest_of(source.woods, x0, z0, size));
        let crops = (!source.crops.is_empty()).then(|| (source.crops, (source.crops.len() as f64).sqrt().round() as usize));
        // A texel's colour needs nothing of its neighbours', so the rows are shared out between
        // a few threads: a tile is a quarter of a million texels, and a player on the move is
        // waiting for it.
        let texel_at = |k: usize| -> Rgb {
            let (row, column) = (k / pixels, k % pixels);
            let (x, z) = at(row, column);
            if last[k] == OPEN_GROUND {
                return layered(rgb(GRASS), &meadow, x, z);
            }
            let kind = source.covers[usize::from(last[k])].kind;
            let laid = &kinds.iter().find(|(of, _)| *of == kind).expect("every cover's kind was laid").1;
            let mut colour = layered(rgb(cover_colour(kind)), laid, x, z);
            match kind {
                COVER_WOOD => {
                    if let Some(forest) = &forest {
                        colour = floored(colour, forest, &floors, x, z);
                    }
                }
                COVER_GARDEN if f64::from(wall[k]) < APRON_WIDTH => colour = rgb(GRAVEL),
                // A field's ground is straw to the edge it was drawn with, not to the steps its
                // cells make: under the crops and a cell further every way.
                COVER_FARM => {
                    if let Some((crops, n)) = crops {
                        let (r, c) = ((row * n / pixels) as isize, (column * n / pixels) as isize);
                        let sown = (-1..=1).any(|dr| {
                            (-1..=1).any(|dc| {
                                let (r, c) = (r + dr, c + dc);
                                r >= 0 && c >= 0 && (r as usize) < n && (c as usize) < n && crops[r as usize * n + c as usize] != CROP_NONE
                            })
                        });
                        if sown {
                            colour = rgb(STRAW);
                        }
                    }
                }
                _ => {}
            }
            colour
        };
        ground.resize(pixels * pixels, [0.0; 3]);
        let band = pixels.div_ceil(PAINTERS) * pixels;
        std::thread::scope(|scope| {
            for (index, rows) in ground.chunks_mut(band).enumerate() {
                let texel_at = &texel_at;
                scope.spawn(move || {
                    for (k, colour) in rows.iter_mut().enumerate() {
                        *colour = texel_at(index * band + k);
                    }
                });
            }
        });
        // What each tree drops round its foot, where a wood's floor is.
        if forest.is_some() {
            for tree in source.woods.chunks_exact(WOOD_STRIDE) {
                let Some((tint, strength, reach)) = stand_of(tree[3]).map(|stand| LITTER[stand]) else { continue };
                let radius = LITTER_MIN.max(f64::from(tree[2]) * reach);
                splat(pixels, texel, x0, z0, [f64::from(tree[0]), f64::from(tree[1])], radius, |k, d| {
                    if wooded(k) {
                        ground[k] = mixed(ground[k], rgb(tint), disc(d, 0.45, 0.8) * strength);
                    }
                });
            }
        }
    }

    let mut out: Vec<u8> = ground.iter().flat_map(|colour| colour.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8)).collect();
    if !source.winter {
        // The line where natural ground meets natural ground is frayed: each texel near it may
        // take the colour of one a little way off.
        apply_moves(&mut out, 3, &fray_moves(source.covers, x0, z0, size, pixels));
        // The ground under each tree outside the woods: a wood's floor has its own shade. Told
        // by what was painted, before the fraying moved it. A rock, a bush, a flag or a basket is
        // no tree (`woodsOf`).
        for tree in source.woods.chunks_exact(WOOD_STRIDE).filter(|tree| stand_of(tree[3]).is_some()) {
            splat(pixels, texel, x0, z0, [f64::from(tree[0]), f64::from(tree[1])], f64::from(tree[2]) * TREE_SHADE_REACH, |k, d| {
                if !wooded(k) {
                    light[k] *= (1.0 - TREE_SHADE * disc(d, 0.5, 0.75)) as f32;
                }
            });
        }
    }
    for (texel, left) in out.chunks_exact_mut(3).zip(&light) {
        for channel in texel {
            *channel = (f32::from(*channel) * left).round() as u8;
        }
    }
    out
}

/// `colour` with the floors of the stands at `(x, z)` laid over it, each as opaque as its share of
/// the trees there, fading between the cells of the forest's grid (`paintFloors`).
fn floored(mut colour: Rgb, forest: &Forest, floors: &[Laid], x: f64, z: f64) -> Rgb {
    let n = forest.n;
    // Between the middles of the four cells round the point, held at the grid's edge.
    let (u, v) = ((x - forest.x0) / FOREST_CELL - 0.5, (z - forest.z0) / FOREST_CELL - 0.5);
    let (i, j) = (u.floor(), v.floor());
    let (fu, fv) = (u - i, v - j);
    let cell = |i: f64, j: f64, stand: usize| f64::from(forest.shares[((j.clamp(0.0, n as f64 - 1.0) as usize) * n + i.clamp(0.0, n as f64 - 1.0) as usize) * 3 + stand]);
    for (stand, (floor, base, _)) in FLOORS.iter().enumerate() {
        debug_assert_eq!(*floor, STAND_FLOORS[stand]);
        let top = cell(i, j, stand) + (cell(i + 1.0, j, stand) - cell(i, j, stand)) * fu;
        let bottom = cell(i, j + 1.0, stand) + (cell(i + 1.0, j + 1.0, stand) - cell(i, j + 1.0, stand)) * fu;
        let share = top + (bottom - top) * fv;
        if share > 0.0 {
            colour = mixed(colour, layered(rgb(*base), &floors[stand], x, z), share);
        }
    }
    colour
}

/// Calls `each(texel, d)` for every texel of the grid whose middle is within `radius` metres of
/// `centre`, with how far of the way to the rim it is, 0 to 1.
fn splat(pixels: usize, texel: f64, x0: f64, z0: f64, centre: P2, radius: f64, mut each: impl FnMut(usize, f64)) {
    if radius <= 0.0 {
        return;
    }
    let span = |middle: f64, origin: f64| {
        let from = ((middle - radius - origin) / texel - 0.5).ceil().max(0.0) as usize;
        let to = (((middle + radius - origin) / texel - 0.5).floor() + 1.0).clamp(0.0, pixels as f64) as usize;
        from..to
    };
    for row in span(centre[1], z0) {
        for column in span(centre[0], x0) {
            let d = (x0 + (column as f64 + 0.5) * texel - centre[0]).hypot(z0 + (row as f64 + 0.5) * texel - centre[1]) / radius;
            if d < 1.0 {
                each(row * pixels + column, d);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::world::{TREE_BIRCH, TREE_SPRUCE};

    const SIZE: f64 = 64.0;
    const PIXELS: usize = 128;

    fn square(kind: u8, from: f64, to: f64) -> Cover {
        Cover { kind, rings: vec![vec![[from, from], [to, from], [to, to], [from, to]]] }
    }

    fn painted(covers: &[Cover], buildings: &[Vec<Vec<P2>>], woods: &[f32], crops: &[u8], winter: bool) -> Vec<u8> {
        paint_cover(&Painted { covers, buildings, woods, crops, winter }, 0.0, 0.0, SIZE, PIXELS)
    }

    fn at(out: &[u8], x: f64, z: f64) -> [f64; 3] {
        let k = ((z * PIXELS as f64 / SIZE) as usize * PIXELS + (x * PIXELS as f64 / SIZE) as usize) * 3;
        [f64::from(out[k]), f64::from(out[k + 1]), f64::from(out[k + 2])]
    }

    /// The mean colour of the square from `from` to `to` on both axes.
    fn mean(out: &[u8], from: f64, to: f64) -> [f64; 3] {
        let (mut sum, mut count) = ([0.0; 3], 0.0);
        let mut z = from + 0.25;
        while z < to {
            let mut x = from + 0.25;
            while x < to {
                let colour = at(out, x, z);
                sum = std::array::from_fn(|k| sum[k] + colour[k]);
                count += 1.0;
                x += 0.5;
            }
            z += 0.5;
        }
        sum.map(|c| c / count)
    }

    fn bytes(colour: u32) -> [f64; 3] {
        rgb(colour).map(|c| c * 255.0)
    }

    #[test]
    fn open_ground_is_meadow_that_varies_about_its_colour() {
        let out = painted(&[], &[], &[], &[], false);
        let mean = mean(&out, 0.0, SIZE);
        let grass = bytes(GRASS);
        assert!((0..3).all(|k| (mean[k] - grass[k]).abs() < 14.0), "{mean:?} about {grass:?}");
        let greens: Vec<u8> = out.chunks_exact(3).map(|texel| texel[1]).collect();
        assert!(greens.iter().max().unwrap() - greens.iter().min().unwrap() > 12, "the meadow is one flat colour");
    }

    #[test]
    fn a_cover_is_painted_inside_its_outline_in_its_own_colour_and_not_outside_it() {
        let out = painted(&[square(COVER_SAND, 16.0, 48.0)], &[], &[], &[], false);
        let (sand, inside) = (bytes(cover_colour(COVER_SAND)), mean(&out, 20.0, 44.0));
        assert!((0..3).all(|k| (inside[k] - sand[k]).abs() < 10.0), "{inside:?} about {sand:?}");
        let outside = mean(&out, 0.0, 12.0);
        assert!(outside[1] > outside[0] + 20.0, "the meadow outside is green: {outside:?}");
    }

    #[test]
    fn a_tile_and_the_next_paint_the_same_drifts_along_the_edge_they_share() {
        let whole = |x0: f64| paint_cover(&Painted { covers: &[], buildings: &[], woods: &[], crops: &[], winter: false }, x0, 0.0, SIZE, PIXELS);
        let (left, right) = (whole(0.0), whole(SIZE));
        // The last column of one and the first of the next are half a metre apart: nearly the same.
        let apart: f64 = (0..PIXELS).map(|row| (f64::from(left[(row * PIXELS + PIXELS - 1) * 3 + 1]) - f64::from(right[row * PIXELS * 3 + 1])).abs()).sum::<f64>() / PIXELS as f64;
        assert!(apart < 3.0, "{apart}");
    }

    #[test]
    fn the_ground_is_darkest_at_a_walls_foot_and_as_it_was_past_the_shades_reach() {
        let house = vec![vec![vec![[24.0, 24.0], [40.0, 24.0], [40.0, 40.0], [24.0, 40.0]]]];
        let (bare, shaded) = (painted(&[], &[], &[], &[], false), painted(&[], &house, &[], &[], false));
        let (foot, was) = (at(&shaded, 40.3, 32.0), at(&bare, 40.3, 32.0));
        assert!(foot[1] < was[1] * (1.0 - FOOT_SHADE * 0.8), "{foot:?} against {was:?}");
        let (mid, mid_was) = (at(&shaded, 41.5, 32.0), at(&bare, 41.5, 32.0));
        assert!(mid[1] > foot[1] && mid[1] < mid_was[1]);
        assert_eq!(at(&shaded, 44.0, 32.0), at(&bare, 44.0, 32.0));
    }

    #[test]
    fn a_garden_has_gravel_round_its_house_and_lawn_further_out() {
        let house = vec![vec![vec![[24.0, 24.0], [40.0, 24.0], [40.0, 40.0], [24.0, 40.0]]]];
        let out = painted(&[square(COVER_GARDEN, 8.0, 56.0)], &house, &[], &[], false);
        let (near, far) = (at(&out, 41.5, 32.0), at(&out, 50.0, 32.0));
        // Gravel is grey, a lawn green.
        assert!((near[0] - near[1]).abs() < 16.0, "{near:?}");
        assert!(far[1] > far[0] + 20.0, "{far:?}");
    }

    #[test]
    fn a_woods_floor_follows_the_trees_over_it_and_a_lone_tree_shades_the_meadow() {
        // Spruces in one half of a wood, birches in the other.
        let mut woods = Vec::new();
        for i in 0..6 {
            for j in 0..12 {
                woods.extend([10.0 + i as f32 * 3.5, 10.0 + j as f32 * 3.5, 2.5, f32::from(TREE_SPRUCE)]);
                woods.extend([36.0 + i as f32 * 3.5, 10.0 + j as f32 * 3.5, 2.5, f32::from(TREE_BIRCH)]);
            }
        }
        let wood = Cover { kind: COVER_WOOD, rings: vec![vec![[8.0, 8.0], [56.0, 8.0], [56.0, 56.0], [8.0, 56.0]]] };
        let out = painted(std::slice::from_ref(&wood), &[], &woods, &[], false);
        let (spruce, birch) = (mean(&out, 12.0, 26.0), mean(&out, 38.0, 52.0));
        assert!(birch[1] > spruce[1] + 15.0, "moss under spruce is darker than grass under birch: {spruce:?} {birch:?}");
        // One tree on open ground: darker under its crown than the same ground without it.
        let lone = [32.0f32, 32.0, 3.0, f32::from(TREE_BIRCH)];
        let (bare, shaded) = (painted(&[], &[], &[], &[], false), painted(&[], &[], &lone, &[], false));
        assert!(at(&shaded, 32.2, 32.2)[1] < at(&bare, 32.2, 32.2)[1] * (1.0 - TREE_SHADE * 0.8));
        assert_eq!(at(&shaded, 40.0, 32.0), at(&bare, 40.0, 32.0));
    }

    #[test]
    fn a_field_is_straw_under_its_crops_and_snow_lies_on_all_but_asphalt_in_winter() {
        // Crops in the lower half of a two by two grid.
        let field = square(COVER_FARM, 0.0, 64.0);
        let out = painted(std::slice::from_ref(&field), &[], &[], &[0, 0, 1, 1], false);
        let straw = bytes(STRAW);
        let sown = at(&out, 16.0, 60.0);
        assert!((0..3).all(|k| (sown[k] - straw[k]).abs() < 2.0), "{sown:?}");
        let winter = painted(&[field, square(COVER_ASPHALT, 16.0, 32.0)], &[], &[], &[], true);
        assert_eq!(at(&winter, 48.0, 48.0), bytes(SNOW));
        assert_eq!(at(&winter, 24.0, 24.0), bytes(DECK_ASPHALT));
    }
}
