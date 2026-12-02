//! Where a tile's grass grows, and what grass (`grassmask.ts`): a grid of `PALETTE` entries
//! (`grass.ts`), 0 where none grows, kept small as runs of one shade a row.

use super::forest::{FLOOR_HEATH, FLOOR_LEAF, FLOOR_MIXED, FLOOR_MOSS, Forest};
use super::gardens::Plot;
use super::surface::{SURFACE_CELL, SURFACE_GRASS, SURFACE_MUD, SURFACE_MUD_DEEP, SURFACE_MUD_FAINT, SurfaceTile, near_segment, raster_surface};
use super::{P2, apply_moves, bits, fray_moves, scan_rings};
use crate::js_hypot2;
use crate::relief::Ground;
use shared::world::{
    BUILDING_BRIDGE, COVER_ASPHALT, COVER_GARDEN, COVER_GOLF_BUNKER, COVER_GOLF_FAIRWAY, COVER_GOLF_GREEN, COVER_GOLF_TEE, COVER_INDUSTRIAL, COVER_PARK, COVER_ROCK, COVER_THICKET_FIGHT,
    COVER_THICKET_SLOW, COVER_THICKET_WALK, COVER_URBAN, COVER_WOOD,
};

/// The `PALETTE` entry of a garden's lawn, which `grass.ts` grows short.
pub const GARDEN_SHADE: u8 = 7;
/// Side of a cell of the grass's mask, metres (`GRASS_CELL`).
pub const GRASS_CELL: f64 = 0.5;
/// How far out from a house's walls its gravel reaches in a garden, metres (`APRON_WIDTH` in `terrainmesh.ts`).
const APRON_WIDTH: f64 = 2.0;

/// The `PALETTE` entry of a forest's floor (`FLOOR_SHADES`).
fn floor_shade(floor: u8) -> u8 {
    match floor {
        FLOOR_MIXED => 3,
        FLOOR_HEATH => 8,
        FLOOR_MOSS => 9,
        FLOOR_LEAF => 10,
        _ => 3,
    }
}

/// The `PALETTE` entry for each cover's grass, 0 for none, `None` for a cover that leaves the grass as it is (`COVER_SHADE`).
fn cover_shade(kind: u8) -> Option<u8> {
    match kind {
        COVER_PARK => Some(2),
        COVER_WOOD | COVER_THICKET_SLOW | COVER_THICKET_WALK | COVER_THICKET_FIGHT => Some(3),
        COVER_GARDEN => Some(GARDEN_SHADE),
        COVER_ROCK | COVER_URBAN | COVER_ASPHALT | COVER_INDUSTRIAL | COVER_GOLF_FAIRWAY | COVER_GOLF_TEE | COVER_GOLF_GREEN | COVER_GOLF_BUNKER => Some(0),
        _ => None,
    }
}

/// The `PALETTE` entry of a marsh's sedge by the surface's grade (`MARSH_SHADES`), 0 for any other surface.
fn marsh_shade(surface: u8) -> u8 {
    match surface {
        SURFACE_MUD_FAINT => 4,
        SURFACE_MUD => 5,
        SURFACE_MUD_DEEP => 6,
        _ => 0,
    }
}

/// The draw, 0 to 1, of the surface cell holding `(x, z)`, for which of a mixed stand's floors it has.
fn cell_pick(x: f64, z: f64) -> f64 {
    let mut h = bits((x / SURFACE_CELL).floor()).wrapping_mul(0x27d4_eb2d) ^ bits((z / SURFACE_CELL).floor()).wrapping_mul(0x1656_67b1);
    h = (h ^ (h >> 15)).wrapping_mul(0x85eb_ca77);
    f64::from(h ^ (h >> 13)) / 4294967296.0
}

/// A stream's centre line and width, metres.
#[derive(Clone, Debug, Default)]
pub struct Stream {
    pub width: f64,
    pub points: Vec<P2>,
}

/// One tile's grass: `side` cells a side, `cell` metres each from `(x0, z0)`, each row as runs of one
/// shade (`PackedGrassMask`): row `r`'s runs are `rows[r]` to `rows[r + 1] - 1`, each starting at
/// column `starts[run]` with shade `shades[run]`.
#[derive(Clone, Debug, PartialEq)]
pub struct GrassMask {
    pub x0: f64,
    pub z0: f64,
    pub side: usize,
    pub cell: f64,
    pub rows: Vec<u32>,
    pub starts: Vec<u16>,
    pub shades: Vec<u8>,
}

/// `cells`, `side` a row, as runs (`packMask`).
fn packed(x0: f64, z0: f64, side: usize, cell: f64, cells: &[u8]) -> GrassMask {
    let mut mask = GrassMask { x0, z0, side, cell, rows: Vec::with_capacity(side + 1), starts: Vec::new(), shades: Vec::new() };
    for row in cells.chunks_exact(side) {
        mask.rows.push(mask.starts.len() as u32);
        for (column, &shade) in row.iter().enumerate() {
            if column == 0 || shade != row[column - 1] {
                mask.starts.push(column as u16);
                mask.shades.push(shade);
            }
        }
    }
    mask.rows.push(mask.starts.len() as u32);
    mask
}

/// Where grass grows on a tile (`grassMask`): ground painted green and a marsh's sedge, not on a road,
/// track, water or sand, nor under a building or on the gravel round a garden's house, nor in the
/// flower `beds` (`gardenPlan`, f32 as it keeps them) or a stream. A wood's cells are those of the
/// stand over them where `forest` is given.
#[allow(clippy::too_many_arguments)]
pub fn grass_mask(tile: &SurfaceTile, buildings: &[Plot], streams: &[Stream], x0: f64, z0: f64, size: f64, ground: Option<&Ground>, forest: Option<&Forest>, beds: &[f32], cell: f64) -> GrassMask {
    let surface = raster_surface(tile, x0, z0, size, ground, cell);
    let side = surface.side;
    let mut cells = vec![1u8; side * side];
    for cover in tile.cover {
        let Some(shade) = cover_shade(cover.kind) else { continue };
        let stands = if cover.kind == COVER_WOOD { forest } else { None };
        scan_rings(&cover.rings, x0, z0, side, cell, |row, from, to| {
            for column in from..=to {
                cells[row * side + column] = match stands {
                    None => shade,
                    Some(stands) => {
                        let (x, z) = (x0 + (column as f64 + 0.5) * cell, z0 + (row as f64 + 0.5) * cell);
                        floor_shade(stands.floor_at(x, z, cell_pick(x, z)))
                    }
                };
            }
        });
    }
    // Frayed where natural ground meets natural ground, as the painted ground is.
    apply_moves(&mut cells, 1, &fray_moves(tile.cover, x0, z0, side as f64 * cell, side));
    for (shade, &under) in cells.iter_mut().zip(&surface.cells) {
        if under != SURFACE_GRASS {
            *shade = marsh_shade(under);
        }
    }
    // No grass inside a house, nor on the gravel round one in a garden; a bridge's deck is up over the
    // ground, which keeps its grass. Grass grows in a yard inside one: the fill is even-odd.
    for building in buildings {
        if building.kind == BUILDING_BRIDGE {
            continue;
        }
        let rings: Vec<Vec<P2>> = std::iter::once(building.footprint.clone()).chain(building.holes.iter().cloned()).collect();
        for ring in &rings {
            let mut j = ring.len().wrapping_sub(1);
            for i in 0..ring.len() {
                near_segment(ring[j], ring[i], APRON_WIDTH, x0, z0, side, cell, |at| {
                    if cells[at] == GARDEN_SHADE {
                        cells[at] = 0;
                    }
                });
                j = i;
            }
        }
        scan_rings(&rings, x0, z0, side, cell, |row, from, to| cells[row * side + from..=row * side + to].fill(0));
    }
    // Nor in a garden's flower beds: four corners each, the first two along the wall.
    for bed in beds.chunks_exact(8) {
        let b: [f64; 8] = std::array::from_fn(|k| f64::from(bed[k]));
        let along = [[(b[0] + b[6]) / 2.0, (b[1] + b[7]) / 2.0], [(b[2] + b[4]) / 2.0, (b[3] + b[5]) / 2.0]];
        let half = js_hypot2(b[6] - b[0], b[7] - b[1]) / 2.0 + 0.6;
        near_segment(along[0], along[1], half, x0, z0, side, cell, |at| cells[at] = 0);
    }
    // Streams are drawn as ribbons on the ground: keep the blades out of the water.
    for stream in streams {
        let half = stream.width / 2.0 + cell / 2.0;
        for pair in stream.points.windows(2) {
            near_segment(pair[0], pair[1], half, x0, z0, side, cell, |at| cells[at] = 0);
        }
    }
    packed(x0, z0, side, cell, &cells)
}
