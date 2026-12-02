//! What lies under each cell of a tile (`rasterSurface` in `sim/surface.ts`), where its ground meets
//! the water (`shoreOf` in `render/shore.ts`), and its stony ground, shore and bare rock as the
//! terrain's shader takes them (`stonesPixels` in `render/groundmaps.ts`).

use super::{Cover, P2, cover_mask, scan_rings};
use crate::js_round;
use crate::relief::{Ground, height_in};
use shared::world::{
    COVER_ASPHALT, COVER_FARM, COVER_GOLF_BUNKER, COVER_INDUSTRIAL, COVER_MARSH, COVER_MARSH_DEEP, COVER_MARSH_FAINT, COVER_ROCK, COVER_SAND, COVER_WATER, RAIL_TRAIN, ROAD_MAJOR, ROAD_MINOR,
    ROAD_PAVED_PATH, STONES_ANGULAR, STONES_DENSITY,
};

/// What the ground is made of (`SURFACE_*` in `sim/surface.ts`).
pub const SURFACE_GRASS: u8 = 0;
pub const SURFACE_ASPHALT: u8 = 1;
pub const SURFACE_DIRT: u8 = 2;
pub const SURFACE_SAND: u8 = 3;
pub const SURFACE_WATER: u8 = 4;
/// A marsh's wet ground, by its grade: damp, marsh, and the bog that cannot be crossed.
pub const SURFACE_MUD_FAINT: u8 = 5;
pub const SURFACE_MUD: u8 = 6;
pub const SURFACE_MUD_DEEP: u8 = 7;

/// Side of a surface cell for the physics' sounds and marks, metres.
pub const SURFACE_CELL: f64 = 2.0;
/// Water deeper than this, metres, is water's surface rather than a puddle on the ground.
const WADING_DEPTH: f64 = 0.15;
/// A deck less than this over the ground is the ground's surface, metres: grass would grow up through it.
const DECK_ON_GROUND: f64 = 0.7;
/// How much wider a track's ballast bed is than its gauge, metres (`BALLAST_EXTRA` in the importer).
const BALLAST_EXTRA: f64 = 2.2;
/// No water over a ground sample (`NO_WATER`).
pub const NO_WATER: f32 = f32::NEG_INFINITY;

/// A road's centre line and width, metres, and its `ROAD_*`.
#[derive(Clone, Debug, Default)]
pub struct Road {
    pub width: f64,
    pub kind: u8,
    pub points: Vec<P2>,
}

/// A track's centre line, its gauge, metres, and its `RAIL_*`; `tops` the deck's top under each point where a bridge carries it.
#[derive(Clone, Debug, Default)]
pub struct Rail {
    pub gauge: f64,
    pub kind: u8,
    pub points: Vec<P2>,
    pub tops: Option<Vec<f64>>,
}

/// What of a tile the surface is worked out from: `water` the level over each ground sample, empty for none.
pub struct SurfaceTile<'a> {
    pub cover: &'a [Cover],
    pub roads: &'a [Road],
    pub rails: &'a [Rail],
    pub water: &'a [f32],
}

/// One tile's surface grid: `side` cells a side, the first at `(x0, z0)`.
#[derive(Clone, Debug, PartialEq)]
pub struct TileSurface {
    pub x0: f64,
    pub z0: f64,
    pub side: usize,
    pub cells: Vec<u8>,
}

/// The surface a cover kind makes, or `None` where the ground stays grass.
pub fn cover_surface(kind: u8) -> Option<u8> {
    match kind {
        COVER_WATER => Some(SURFACE_WATER),
        COVER_FARM | COVER_INDUSTRIAL | COVER_ROCK => Some(SURFACE_DIRT),
        COVER_MARSH => Some(SURFACE_MUD),
        COVER_MARSH_DEEP => Some(SURFACE_MUD_DEEP),
        COVER_MARSH_FAINT => Some(SURFACE_MUD_FAINT),
        COVER_SAND | COVER_GOLF_BUNKER => Some(SURFACE_SAND),
        // A car park is a road's surface: tyres mark it and boots ring on it.
        COVER_ASPHALT => Some(SURFACE_ASPHALT),
        _ => None,
    }
}

/// Calls `paint(index)` for every cell of a `side`-cell grid, `cell` metres from `(x0, z0)`, whose centre
/// is within `half` metres of the segment `a`–`b`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn near_segment(a: P2, b: P2, half: f64, x0: f64, z0: f64, side: usize, cell: f64, mut paint: impl FnMut(usize)) {
    let [ax, az] = a;
    let [bx, bz] = b;
    let (dx, dz) = (bx - ax, bz - az);
    let length2 = dx * dx + dz * dz;
    let last = side as f64 - 1.0;
    let c0 = ((ax.min(bx) - half - x0) / cell).floor().max(0.0);
    let c1 = ((ax.max(bx) + half - x0) / cell).floor().min(last);
    let r0 = ((az.min(bz) - half - z0) / cell).floor().max(0.0);
    let r1 = ((az.max(bz) + half - z0) / cell).floor().min(last);
    let mut row = r0;
    while row <= r1 {
        let mut column = c0;
        while column <= c1 {
            let px = x0 + (column + 0.5) * cell - ax;
            let pz = z0 + (row + 0.5) * cell - az;
            let t = if length2 > 0.0 { ((px * dx + pz * dz) / length2).clamp(0.0, 1.0) } else { 0.0 };
            let (ex, ez) = (px - t * dx, pz - t * dz);
            if ex * ex + ez * ez <= half * half {
                paint(row as usize * side + column as usize);
            }
            column += 1.0;
        }
        row += 1.0;
    }
}

/// `tile`'s ground cover, tracks, roads and water as a grid of surfaces, `cell` metres a cell: covers
/// in their order, then the ballast of railway tracks, then the roads over them; water deep enough wins.
pub fn raster_surface(tile: &SurfaceTile, x0: f64, z0: f64, size: f64, ground: Option<&Ground>, cell: f64) -> TileSurface {
    let side = ((size / cell).ceil() as usize).max(1);
    let mut cells = vec![SURFACE_GRASS; side * side];
    for cover in tile.cover {
        let Some(surface) = cover_surface(cover.kind) else { continue };
        scan_rings(&cover.rings, x0, z0, side, cell, |row, from, to| cells[row * side + from..=row * side + to].fill(surface));
    }
    let mut stroke = |points: &[P2], half: f64, surface: u8| {
        for pair in points.windows(2) {
            near_segment(pair[0], pair[1], half, x0, z0, side, cell, |at| cells[at] = surface);
        }
    };
    // A tram's rails are set in the street, which the roads paint.
    for rail in tile.rails {
        if rail.kind != RAIL_TRAIN {
            continue;
        }
        let half = (rail.gauge + BALLAST_EXTRA) / 2.0;
        let Some(tops) = &rail.tops else {
            stroke(&rail.points, half, SURFACE_DIRT);
            continue;
        };
        // A deck's track leaves what is under it as it is, but where the deck lies on the ground it is
        // the ground's surface, so no grass grows up through it.
        let Some(ground) = ground else { continue };
        let low: Vec<bool> = rail.points.iter().zip(tops).map(|(&[x, z], &top)| top - height_in(ground, x, z) < DECK_ON_GROUND).collect();
        for i in 1..low.len() {
            if low[i - 1] && low[i] {
                stroke(&rail.points[i - 1..=i], half, SURFACE_DIRT);
            }
        }
    }
    for road in tile.roads {
        let paved = matches!(road.kind, ROAD_MAJOR | ROAD_MINOR | ROAD_PAVED_PATH);
        stroke(&road.points, road.width / 2.0, if paved { SURFACE_ASPHALT } else { SURFACE_DIRT });
    }
    if let Some(ground) = ground.filter(|g| tile.water.len() == g.heights.len()) {
        for row in 0..side {
            for column in 0..side {
                let gx = js_round(((column as f64 + 0.5) * cell + x0 - ground.x0) / ground.cell);
                let gz = js_round(((row as f64 + 0.5) * cell + z0 - ground.z0) / ground.cell);
                if gx < 0.0 || gz < 0.0 || gx >= ground.side as f64 || gz >= ground.side as f64 {
                    continue;
                }
                let sample = gz as usize * ground.side + gx as usize;
                let water = tile.water[sample];
                if water != NO_WATER && f64::from(water) - f64::from(ground.heights[sample]) > WADING_DEPTH {
                    cells[row * side + column] = SURFACE_WATER;
                }
            }
        }
    }
    TileSurface { x0, z0, side, cells }
}

/// Metres from the water that still know its level.
pub const SHORE_REACH: f64 = 12.0;
/// Cells a side of a tile's shore.
pub const SHORE_CELLS: usize = 128;

/// The level of the water within `SHORE_REACH` of each of `n` × `n` cells over a tile, NaN where there is none.
#[derive(Clone, Debug)]
pub struct Shore {
    pub x0: f64,
    pub z0: f64,
    pub size: f64,
    pub n: usize,
    pub levels: Vec<f32>,
}

impl Shore {
    /// The water's level near `(x, z)`, or NaN where there is none within reach (`shoreLevelAt`).
    pub fn level_at(&self, x: f64, z: f64) -> f64 {
        let n = self.n as f64;
        let (i, j) = ((((x - self.x0) / self.size) * n).floor(), (((z - self.z0) / self.size) * n).floor());
        if i < 0.0 || j < 0.0 || i >= n || j >= n {
            return f64::NAN;
        }
        f64::from(self.levels[j as usize * self.n + i as usize])
    }
}

/// `ground`'s shore from `water` (the tile's, on the ground's samples), or `None` when it has no water.
pub fn shore_of(ground: &Ground, water: &[f32], n: usize) -> Option<Shore> {
    let (cell, side, heights) = (ground.cell, ground.side, ground.heights);
    if water.len() != side * side {
        return None;
    }
    let size = cell * (side - 1) as f64;
    let mut levels = vec![f32::NAN; n * n];
    let mut any = false;
    let last = n as f64 - 1.0;
    for j in 0..side {
        for i in 0..side {
            let k = j * side + i;
            let level = water[k];
            // Water stands here only over ground lower than it.
            if level == NO_WATER || level.partial_cmp(&heights[k]) != Some(std::cmp::Ordering::Greater) {
                continue;
            }
            let row = ((j as f64 * cell / size) * n as f64).floor().min(last) as usize;
            let column = ((i as f64 * cell / size) * n as f64).floor().min(last) as usize;
            let c = row * n + column;
            levels[c] = if levels[c].is_nan() { level } else { crate::js_max(f64::from(levels[c]), f64::from(level)) as f32 };
            any = true;
        }
    }
    if !any {
        return None;
    }
    // Spread a cell at a time, each empty cell taking the highest level beside it.
    let passes = (SHORE_REACH / (size / n as f64)).ceil() as usize;
    for _ in 0..passes {
        let mut next = levels.clone();
        for j in 0..n {
            for i in 0..n {
                if !levels[j * n + i].is_nan() {
                    continue;
                }
                let mut best = f32::NAN;
                for jj in j.saturating_sub(1)..=(j + 1).min(n - 1) {
                    for ii in i.saturating_sub(1)..=(i + 1).min(n - 1) {
                        let level = levels[jj * n + ii];
                        // Higher than the best yet, or the first: NaN compares as neither.
                        if !level.is_nan() && !matches!(level.partial_cmp(&best), Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal)) {
                            best = level;
                        }
                    }
                }
                next[j * n + i] = best;
            }
        }
        levels = next;
    }
    Some(Shore { x0: ground.x0, z0: ground.z0, size, n, levels })
}

/// The range of heights above the water near it that the stones texture's blue channel spans, metres (`SHORE_ABOVE`).
const SHORE_ABOVE: [f64; 2] = [-1.0, 3.0];
/// Texels along the stones texture of a tile with bare rock and neither stones nor a shore.
const ROCK_TEXELS: usize = 128;

/// The tile's stony ground (red), boulder fields (green), height over the water near it (blue) and bare
/// rock (alpha), RGBA8 on a square of texels, and its side; `None` when it has none of them (`stonesPixels`).
pub fn stones_pixels(stones: Option<&[u8]>, cover: &[Cover], shore: Option<&Shore>, ground: &Ground) -> Option<(Vec<u8>, usize)> {
    let n = match (stones, shore) {
        (Some(s), _) => js_round((s.len() as f64).sqrt()) as usize,
        (None, Some(shore)) => shore.n,
        (None, None) => ROCK_TEXELS,
    };
    let (x0, z0, cell, side, heights) = (ground.x0, ground.z0, ground.cell, ground.side, ground.heights);
    let size = cell * (side - 1) as f64;
    let rock = cover_mask(cover, x0, z0, size, n, |kind| if kind == COVER_ROCK { 1.0 } else { 0.0 });
    if stones.is_none() && shore.is_none() && rock.is_none() {
        return None;
    }
    let mut data = vec![0u8; n * n * 4];
    let last = side as f64 - 1.0;
    for j in 0..n {
        for i in 0..n {
            let k = j * n + i;
            let value = stones.and_then(|s| s.get(k).copied()).unwrap_or(0);
            data[k * 4] = js_round(f64::from(value & STONES_DENSITY) / f64::from(STONES_DENSITY) * 255.0) as u8;
            data[k * 4 + 1] = if value & STONES_ANGULAR != 0 { 255 } else { 0 };
            let mut above = 1.0;
            if let Some(shore) = shore {
                let x = x0 + ((i as f64 + 0.5) / n as f64) * size;
                let z = z0 + ((j as f64 + 0.5) / n as f64) * size;
                let level = shore.level_at(x, z);
                // The ground at the texel's centre as the terrain draws it, between its samples.
                let u = ((x - x0) / cell).max(0.0).min(last);
                let v = ((z - z0) / cell).max(0.0).min(last);
                let (c, r) = (u.floor().min(last - 1.0), v.floor().min(last - 1.0));
                let (fu, fv) = (u - c, v - r);
                let at = |dc: usize, dr: usize| f64::from(heights[(r as usize + dr) * side + c as usize + dc]);
                let height = (at(0, 0) * (1.0 - fu) + at(1, 0) * fu) * (1.0 - fv) + (at(0, 1) * (1.0 - fu) + at(1, 1) * fu) * fv;
                if !level.is_nan() {
                    above = ((height - level - SHORE_ABOVE[0]) / (SHORE_ABOVE[1] - SHORE_ABOVE[0])).clamp(0.0, 1.0);
                }
            }
            data[k * 4 + 2] = js_round(above * 255.0) as u8;
            data[k * 4 + 3] = rock.as_ref().map_or(0, |r| r[k]);
        }
    }
    Some((data, n))
}
