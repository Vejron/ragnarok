//! A tile's buildings and bridges as one flat-shaded triangle soup with a colour a vertex, and the
//! glass in their windows apart. Ported from `buildingBuffers` in `client/src/render/buildingmesh.ts`
//! and the modules under it, which it replaced, to the bit. A building with a look is drawn from it:
//! its walls with the windows cut out, its roof and overhang, its frames, doors, chimney and porch, and
//! the room inside seen through the glass. One without is drawn from its collision triangles.

pub mod corners;
pub mod details;
pub mod eaves;
pub mod facade;
pub mod fracture;
#[cfg(test)]
mod fracture_bench;
pub mod geom;
pub mod glass;
pub mod openings;
pub mod rubble;
#[cfg(test)]
mod testing;

use std::collections::HashMap;

pub use shared::world::{
    BUILDING_BARN, BUILDING_BRIDGE, BUILDING_CABIN, BUILDING_CHURCH, BUILDING_FARMHOUSE, BUILDING_FIRE_STATION, BUILDING_FLATS, BUILDING_HALL, BUILDING_OUTBUILDING, BUILDING_PLAIN, BUILDING_PUBLIC, BUILDING_SHELTER, BUILDING_SHOP, BUILDING_TERRACE, BUILDING_VILLA, CLAD_BRICK,
    CLAD_RENDER, CLAD_SHEET, CLAD_STONE, CLAD_UNKNOWN, CLAD_WOOD, DECK_ASPHALT, DECK_BALLAST, DECK_PLANKS, ROOF_FLAT, ROOFING_FELT, ROOFING_SHEET, ROOFING_SHINGLES, ROOFING_TILES, ROOFING_UNKNOWN,
};

use corners::{Run, WallRuns, ends_at};
use details::{CHAR_RGB, CHIMNEY_RGB, DetailPaint, PLANKS_RGB, STONE_RGB, detail_triangles, details_of};
use eaves::{EavePart, eave_triangles, eaves_of};
use facade::{FLOOR_RGB, Facade, INSIDE_RGB, facade_of, inner_of, inside_of};
use geom::{FastMap, P, Rgb, normal_of};
use glass::{Dressing, GlassMesh, glass_mesh};
use openings::{DOOR_RGB, FRAME_RGB, Opening, Paint, drawn, facing, opening_quads, opening_triangles};

use crate::{js_hypot2, js_hypot3, js_round};

/// A mesh of triangles: corners, metres, three numbers a vertex, and three vertex numbers a triangle.
#[derive(Clone, Copy, Debug)]
pub struct Mesh<'a> {
    pub vertices: &'a [f32],
    pub triangles: &'a [u32],
}

/// A building's triangles in the tile's look: `walls` from `first`, then `roof`, and what its
/// windows and rooms are worked out from.
#[derive(Clone, Debug, Default)]
pub struct LookRange {
    pub first: u32,
    pub walls: u32,
    pub roof: u32,
    /// What it is (`BUILDING_*`).
    pub kind: u8,
    /// Which way the road it stands by lies, a unit vector times 127.
    pub front: [i8; 2],
    /// Its footprint, `x, z` pairs, centimetres.
    pub footprint: Vec<i32>,
    /// The yards inside it, their corners in centimetres.
    pub yards: Vec<Vec<[i32; 2]>>,
}

/// What of a building it is drawn from.
#[derive(Clone, Debug, Default)]
pub struct Building {
    /// Its collision triangles: `walls` from `first`, then `roof`.
    pub first: u32,
    pub walls: u32,
    pub roof: u32,
    pub roof_kind: u8,
    pub kind: u8,
    /// `[wall, roof]` as `0xRRGGBB` where the importer knows them.
    pub paint: [Option<u32>; 2],
    /// What its walls are clad in (`CLAD_*`) and its roof laid with (`ROOFING_*`).
    pub clad: [u8; 2],
    /// Its footprint's corners, metres.
    pub footprint: Vec<[f64; 2]>,
    /// Its own walls and roof in the tile's look; `None` when it has none.
    pub look: Option<LookRange>,
}

/// A bridge's steel pylons and cables: `steel` collision triangles from `first`.
#[derive(Clone, Copy, Debug)]
pub struct Bridge {
    pub first: u32,
    pub steel: u32,
}

/// What of a tile its buildings are drawn from.
pub struct BuildingTile<'a> {
    pub buildings: &'a [Building],
    pub bridges: &'a [Bridge],
    pub collision: Mesh<'a>,
    /// The buildings' own walls and roofs, for drawing.
    pub look: Option<Mesh<'a>>,
}

/// The tile's buildings and bridges, drawn (`BuildingBuffers` in `buildingmesh.ts`).
#[derive(Clone, Debug, Default)]
pub struct BuildingMesh {
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub colors: Vec<f32>,
    /// Four numbers a vertex: the pattern, the building's seed, the foot of its walls and its plinth.
    pub custom: Vec<f32>,
    /// Two numbers a vertex: on a wall with boards over its corners, how far its two ends are.
    pub uvs: Vec<f32>,
    pub indices: Vec<u32>,
    /// The sphere round it: middle and radius, metres.
    pub bounds: [f64; 4],
    /// Each building's vertices, first then count, a count of 0 for one left out.
    pub ranges: Vec<u32>,
    pub glass: Option<GlassMesh>,
}

/// House colours as they are painted here: falu red, ochre, white, render greys, sage, beige and dark stained wood.
const BRIDGE_STEEL_COLOR: u32 = 0x6d7a86;
const BUILDING_COLORS: &[u32] = &[0xa8432f, 0xd9b45a, 0xeee9dc, 0xc9c4b8, 0xb5bda4, 0xd8c6a3, 0x6e5642, 0x8f3a2c, 0xe4dcc6, 0xa9a59c];
/// Roofs: slate, tile and timber for pitched ones, concrete grey for flat ones.
const ROOF_COLORS: &[u32] = &[0xb5543f, 0x6d7a8c, 0x8d6e63, 0x4f5d6b, 0x9c4a3c];
const FLAT_ROOF_COLORS: &[u32] = &[0xb0b4ba, 0x9aa0a6, 0xc4c7cc];
/// A church: whitewashed render under a copper roof gone dark green.
const CHURCH_WALL: u32 = 0xf4f0e6;
const CHURCH_ROOF: u32 = 0x4a5a55;
/// Sheet metal on a pitched roof that is not a house's.
const SHEET_ROOF_COLORS: &[u32] = &[0x5a5f63, 0x3f4447, 0x7d8388];
/// A railway's ballast under snow, as the rails on the ground draw it.
const WINTER_BALLAST_COLOR: u32 = 0xdfe3e8;

/// The walls of the kinds that are not houses, and whether their pitched roofs are sheet metal (`KIND_COLORS`).
fn kind_colors(kind: u8) -> Option<(&'static [u32], bool)> {
    Some(match kind {
        BUILDING_BARN => (&[0xa8432f, 0xa8432f, 0xa8432f, 0x6e5642, 0x8c857a], true),
        BUILDING_OUTBUILDING => (&[0xa8432f, 0xa8432f, 0x6e5642, 0xd9b45a, 0xeee9dc], true),
        BUILDING_HALL => (&[0xa3abb0, 0x7f93a6, 0x8a9a86, 0xd6d2c8, 0x94564a], true),
        BUILDING_SHOP => (&[0xeee9dc, 0xd8d3c8, 0xe4dcc6, 0x8f3a2c], false),
        BUILDING_FLATS => (&[0xd8d3c8, 0xc9c4b8, 0xe9c9b6, 0x8f3a2c, 0xead0a0, 0xb5bda4], false),
        BUILDING_PUBLIC => (&[0xcfae6a, 0xcfae6a, 0x8f3a2c, 0xf4f0e6], false),
        BUILDING_CABIN => (&[0x6e5642, 0x6e5642, 0x4a3a2e, 0xa8432f], true),
        BUILDING_FARMHOUSE => (&[0xa8432f, 0xa8432f, 0xd9b45a, 0xeee9dc, 0xe4dcc6], false),
        BUILDING_VILLA => (&[0x8f3a2c, 0xcfae6a, 0xeee9dc, 0xc9c4b8, 0xd8c6a3, 0xa9a59c], false),
        BUILDING_FIRE_STATION => (&[0x8f3a2c, 0x8f3a2c, 0xcfae6a, 0xd8d3c8], false),
        BUILDING_SHELTER => (&[0x4a3a2e, 0x4a3a2e, 0x8f3a2c, 0x7d776c], true),
        _ => return None,
    })
}

/// Walls where the map names what they are of but not their colour.
fn clad_colors(clad: u8) -> Option<&'static [u32]> {
    Some(match clad {
        CLAD_WOOD => &[0xa8432f, 0xa8432f, 0xd9b45a, 0xeee9dc, 0xd8c6a3, 0x6e5642],
        CLAD_BRICK => &[0x8f3a2c, 0x8f3a2c, 0xcfae6a],
        CLAD_RENDER => &[0xc9c4b8, 0xb5bda4, 0xa9a59c, 0xf4f0e6, 0xd8d3c8, 0xe9c9b6, 0xead0a0],
        CLAD_STONE => &[0xf0e6cc, 0xe6d3b2, 0xdcc6a2],
        CLAD_SHEET => &[0xa3abb0, 0x7f93a6, 0x8a9a86, 0xd6d2c8, 0x94564a],
        _ => return None,
    })
}

/// Roofs where the map names what they are laid with but not their colour.
fn roofing_colors(roofing: u8) -> Option<&'static [u32]> {
    Some(match roofing {
        ROOFING_TILES => &[0xb5543f, 0x9c4a3c, 0x4f5d6b],
        ROOFING_SHEET => &[0x5a5f63, 0x3f4447, 0x7d8388],
        ROOFING_FELT => &[0x5a5f63, 0x3f4447, 0x9aa0a6],
        ROOFING_SHINGLES => &[0x8d6e63],
        _ => return None,
    })
}

/// An outbuilding is painted as the house within this of it, metres between their middles.
const YARD: f64 = 40.0;

/// The kinds an outbuilding belongs to: the houses.
fn house_kind(kind: u8) -> bool {
    matches!(kind, BUILDING_PLAIN | BUILDING_TERRACE | BUILDING_FARMHOUSE | BUILDING_VILLA | BUILDING_CABIN)
}

/// The most a building's seed can be.
pub const SEED_MOST: u32 = 65535;

/// Building `index`'s own number, 1 to `SEED_MOST`, the same every time the tile whose salt is `salt` is drawn (`buildingSeed`).
pub fn building_seed(salt: i32, index: usize) -> u32 {
    let mut h = (salt as u32).wrapping_mul(0x9e37_79b1) ^ (index as u32 + 1).wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    (h ^ (h >> 15)) % SEED_MOST + 1
}

/// A number from 0 up to 1 of `seed`'s own for `channel` (`own`).
pub fn own(seed: u32, channel: u32) -> f64 {
    let mut h = seed.wrapping_mul(0x9e37_79b1) ^ (channel + 1).wrapping_mul(0xc2b2_ae35);
    h = (h ^ (h >> 16)).wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 13)).wrapping_mul(0xc2b2_ae35);
    f64::from(h ^ (h >> 16)) / 4_294_967_296.0
}

/// What each of a seed's channels decides.
const OWN_WALL: u32 = 1;
const OWN_ROOF: u32 = 2;
const OWN_PATTERN: u32 = 3;
const OWN_FRAME: u32 = 4;
const OWN_DOOR: u32 = 5;
const OWN_PLINTH: u32 = 6;

/// One of `list`, by `seed`'s number for `channel`.
fn pick<T: Copy>(list: &[T], seed: u32, channel: u32) -> T {
    list[(own(seed, channel) * list.len() as f64).floor() as usize]
}

/// Patterns drawn on a building's faces by the shader (walls.wgsl.ts in the engine), as a vertex's custom x.
pub mod surface {
    pub const PLAIN: u8 = 0;
    pub const UPRIGHT: u8 = 1;
    pub const LAP: u8 = 2;
    pub const BRICK: u8 = 3;
    pub const RENDER: u8 = 4;
    pub const TILES: u8 = 5;
    pub const SHEET: u8 = 6;
    pub const FELT: u8 = 7;
    pub const ASHLAR: u8 = 8;
    pub const SHINGLES: u8 = 9;
    pub const ASPHALT: u8 = 10;
    pub const PLANKS: u8 = 11;
    pub const BALLAST: u8 = 12;
}
use surface::*;

/// How many patterns there are, and so the step a wall's corner boards' colour is added in (`WALL_KINDS` in the engine).
const WALL_KINDS: u8 = 16;
/// The frames' colours the shader knows (`WALL_TRIMS` in the engine): white first.
const WALL_TRIMS: [Rgb; 6] = [[0.86, 0.84, 0.78], [0.8, 0.72, 0.52], [0.5, 0.51, 0.5], [0.05, 0.15, 0.085], [0.2, 0.035, 0.03], [0.17, 0.25, 0.33]];

/// The pattern that goes with a wall's colour (`WALL_SURFACES`).
fn wall_surfaces(wall: u32) -> Option<u8> {
    Some(match wall {
        0xa8432f | 0x6e5642 | 0x8c857a | 0x4a3a2e | 0xa3abb0 | 0x7f93a6 | 0x8a9a86 | 0xd6d2c8 | 0x94564a => UPRIGHT,
        0xd9b45a | 0xeee9dc | 0xe4dcc6 | 0xd8c6a3 => LAP,
        0x8f3a2c | 0xcfae6a | 0xc0785a => BRICK,
        0xc9c4b8 | 0xb5bda4 | 0xa9a59c | 0xf4f0e6 | 0xd8d3c8 | 0xe9c9b6 | 0xead0a0 => RENDER,
        0xf0e6cc | 0xe6d3b2 | 0xdcc6a2 => ASHLAR,
        _ => return None,
    })
}

/// What else a house the client paints itself may be built of in a colour (`HOUSE_SURFACES`).
fn house_surfaces(wall: u32) -> Option<&'static [u8]> {
    Some(match wall {
        0xa8432f | 0x6e5642 => &[UPRIGHT, UPRIGHT, LAP],
        0xd9b45a => &[LAP, LAP, UPRIGHT],
        0xeee9dc => &[LAP, LAP, UPRIGHT, RENDER],
        0xe4dcc6 => &[LAP, UPRIGHT, RENDER],
        0xd8c6a3 => &[LAP, LAP, RENDER],
        _ => return None,
    })
}

/// The kinds that are built of wood where nothing says otherwise.
fn wooden(kind: u8) -> bool {
    matches!(kind, BUILDING_PLAIN | BUILDING_FARMHOUSE | BUILDING_CABIN | BUILDING_OUTBUILDING | BUILDING_BARN | BUILDING_SHELTER)
}

/// How a building is drawn besides its two colours (`Style`).
#[derive(Clone, Copy, Debug)]
pub struct Style {
    pub wall: u8,
    pub roof: u8,
    /// Its seed as the shader has it, a share of `SEED_MOST`.
    pub seed: f64,
    pub foot: f64,
    pub plinth: f64,
    /// 0, or one more than the place of its corner boards' colour in `WALL_TRIMS`.
    pub corners: u8,
    pub frame: Rgb,
    pub door: Rgb,
}

/// Doors: tarred brown on most, or green, blue, red, grey, ochre or white.
const DOOR_COLORS: [Rgb; 9] = [DOOR_RGB, DOOR_RGB, DOOR_RGB, [0.045, 0.13, 0.07], [0.05, 0.1, 0.2], [0.26, 0.04, 0.03], [0.2, 0.2, 0.19], [0.42, 0.27, 0.07], [0.7, 0.68, 0.62]];
/// Frames, by their place in `WALL_TRIMS`: white on most houses, now and then another; white or grey on what is not a house.
const FRAME_COLORS: [usize; 10] = [0, 0, 0, 0, 0, 1, 2, 3, 4, 5];
const PLAIN_FRAME_COLORS: [usize; 4] = [0, 0, 0, 2];
/// A frame colour nearer the wall's than this (in linear colour) would be lost against it.
const FRAME_APART: f64 = 0.3;
/// How far a house's plinth stands over the foot of its walls, metres, least and most; and a low footing.
const PLINTH: [f64; 2] = [0.3, 0.5];
const FOOTING: [f64; 2] = [0.1, 0.22];

/// V8's `srgbToLinear` of each byte over 255: its `Math.pow` is not every platform's.
const SRGB: [u64; 256] = include!("v8_srgb.in");

/// `0xRRGGBB` as a linear colour (`Color.hex` in the engine).
pub fn linear(hex: u32) -> Rgb {
    [(hex >> 16) & 255, (hex >> 8) & 255, hex & 255].map(|c| f64::from_bits(SRGB[c as usize]))
}

/// The buildings of a tile, with what their colours and styles are worked out from remembered.
struct Painter<'a> {
    tile: &'a BuildingTile<'a>,
    salt: i32,
    winter: bool,
    houses: HashMap<usize, Option<usize>>,
    feet: HashMap<usize, Option<f64>>,
}

impl Painter<'_> {
    /// The house of the tile that outbuilding `index` stands beside (the nearest within `YARD`), if any.
    fn house_of(&mut self, index: usize) -> Option<usize> {
        if let Some(&known) = self.houses.get(&index) {
            return known;
        }
        let middle = |footprint: &[[f64; 2]]| {
            let (mut x, mut z) = (0.0, 0.0);
            let n = footprint.len() as f64;
            for p in footprint {
                x += p[0] / n;
                z += p[1] / n;
            }
            (x, z)
        };
        let mut best = None;
        let own = &self.tile.buildings[index].footprint;
        if !own.is_empty() {
            let (x, z) = middle(own);
            let mut nearest = YARD;
            for (at, other) in self.tile.buildings.iter().enumerate() {
                if at == index || other.footprint.is_empty() || !house_kind(other.kind) {
                    continue;
                }
                let (ox, oz) = middle(&other.footprint);
                let distance = js_hypot2(ox - x, oz - z);
                if distance < nearest {
                    nearest = distance;
                    best = Some(at);
                }
            }
        }
        self.houses.insert(index, best);
        best
    }

    /// The house whose paint outbuilding `index` takes: the wooden one in its yard, unless the map says how its own walls look.
    fn followed(&mut self, index: usize) -> Option<usize> {
        let building = &self.tile.buildings[index];
        if building.kind != BUILDING_OUTBUILDING || building.paint[0].is_some() || building.clad[0] != CLAD_UNKNOWN {
            return None;
        }
        let house = self.house_of(index)?;
        let wall = self.colors(house).0;
        let boards = self.wall_surface(house, wall);
        (boards == UPRIGHT || boards == LAP).then_some(house)
    }

    /// The wall and roof colours of building `index` (`buildingColors`).
    fn colors(&mut self, index: usize) -> (u32, u32) {
        let building = &self.tile.buildings[index];
        let [painted_wall, painted_roof] = building.paint;
        // A railway's deck is snowed on as its track's bed on the ground is.
        let given = painted_roof.map(|roof| if self.winter && roof == DECK_BALLAST && building.kind == BUILDING_BRIDGE { WINTER_BALLAST_COLOR } else { roof });
        if let (Some(wall), Some(roof)) = (painted_wall, given) {
            return (wall, roof);
        }
        let seed = building_seed(self.salt, index);
        let church = building.kind == BUILDING_CHURCH;
        let kind = kind_colors(building.kind);
        let palette = roofing_colors(building.clad[1]).unwrap_or(if building.roof_kind == ROOF_FLAT {
            FLAT_ROOF_COLORS
        } else if kind.is_some_and(|k| k.1) {
            SHEET_ROOF_COLORS
        } else {
            ROOF_COLORS
        });
        let walls = clad_colors(building.clad[0]).or(kind.map(|k| k.0)).unwrap_or(BUILDING_COLORS);
        let picked_wall = painted_wall.unwrap_or_else(|| if church && building.clad[0] == CLAD_UNKNOWN { CHURCH_WALL } else { pick(walls, seed, OWN_WALL) });
        let picked_roof = given.unwrap_or_else(|| if church && building.clad[1] == ROOFING_UNKNOWN { CHURCH_ROOF } else { pick(palette, seed, OWN_ROOF) });
        let roof_kind = building.roof_kind;
        // An outbuilding beside a wooden house is painted as the house, and roofed as it where both roofs are pitched.
        let Some(house) = self.followed(index) else { return (picked_wall, picked_roof) };
        let colors = self.colors(house);
        let pitched = roof_kind != ROOF_FLAT && self.tile.buildings[house].roof_kind != ROOF_FLAT;
        (colors.0, if pitched && given.is_none() { colors.1 } else { picked_roof })
    }

    /// The pattern on the walls of building `index`, painted `wall` (`wallSurface`).
    fn wall_surface(&self, index: usize, wall: u32) -> u8 {
        let building = &self.tile.buildings[index];
        let seed = building_seed(self.salt, index);
        let listed = wall_surfaces(wall);
        let boards = || match listed {
            Some(s @ (UPRIGHT | LAP)) => s,
            _ => {
                if own(seed, OWN_PATTERN) < 0.6 {
                    UPRIGHT
                } else {
                    LAP
                }
            }
        };
        match building.clad[0] {
            CLAD_WOOD => return boards(),
            CLAD_BRICK => return BRICK,
            CLAD_RENDER => return RENDER,
            CLAD_STONE => return ASHLAR,
            CLAD_SHEET => return UPRIGHT,
            _ => {}
        }
        // A house the client painted itself: one of the ways such a house is built.
        if building.paint[0].is_none()
            && house_kind(building.kind)
            && let Some(choices) = house_surfaces(wall)
        {
            return pick(choices, seed, OWN_PATTERN);
        }
        if let Some(listed) = listed {
            return listed;
        }
        // A colour of the map's own, on a kind that is built of wood.
        if wooden(building.kind) {
            return boards();
        }
        let (r, g, b) = (f64::from((wall >> 16) & 255), f64::from((wall >> 8) & 255), f64::from(wall & 255));
        if r > g * 1.6 && r + g + b < 400.0 { BRICK } else { RENDER }
    }

    /// The height of the foot of building `index`'s walls: the lowest corner of them in its look (`footOf`).
    fn foot_of(&mut self, index: usize) -> Option<f64> {
        let (Some(look), Some(range)) = (self.tile.look, self.tile.buildings[index].look.as_ref()) else { return None };
        if range.walls == 0 {
            return None;
        }
        if let Some(&known) = self.feet.get(&index) {
            return known;
        }
        let mut foot = f64::INFINITY;
        for i in (range.first * 3) as usize..((range.first + range.walls) * 3) as usize {
            foot = foot.min(f64::from(look.vertices[look.triangles[i] as usize * 3 + 1]));
        }
        self.feet.insert(index, Some(foot));
        Some(foot)
    }

    /// The patterns on building `index`'s walls and roof, and the rest of its style (`buildingSurfaces`).
    fn style(&mut self, index: usize) -> Style {
        let (wall, roof) = self.colors(index);
        let building = &self.tile.buildings[index];
        let seed = building_seed(self.salt, index);
        let bare = Style { wall: PLAIN, roof: PLAIN, seed: f64::from(seed) / f64::from(SEED_MOST), foot: 0.0, plinth: 0.0, corners: 0, frame: FRAME_RGB, door: DOOR_RGB };
        // A bridge is plain concrete with what it carries on its deck: asphalt, planks, or for a railway ballast.
        if building.kind == BUILDING_BRIDGE {
            let deck = match roof {
                DECK_ASPHALT => ASPHALT,
                DECK_PLANKS => PLANKS,
                DECK_BALLAST | WINTER_BALLAST_COLOR => BALLAST,
                _ => PLAIN,
            };
            return Style { roof: deck, ..bare };
        }
        let (kind, clad) = (building.kind, building.clad);
        let roof_kind = building.roof_kind;
        let house = self.followed(index);
        let (rr, rg) = (f64::from((roof >> 16) & 255), f64::from((roof >> 8) & 255));
        let roof_surface = match clad[1] {
            ROOFING_TILES => TILES,
            ROOFING_SHEET => SHEET,
            ROOFING_FELT => FELT,
            ROOFING_SHINGLES => SHINGLES,
            _ if roof_kind == ROOF_FLAT => FELT,
            _ if roof == 0x8d6e63 => SHINGLES,
            _ if rr > rg * 1.3 || matches!(roof, 0x56606e | 0x7b8694 | 0x4f5d6b) => TILES,
            _ => SHEET,
        };
        // The trim is the house's where the paint is.
        let painter = house.map_or(seed, |house| building_seed(self.salt, house));
        let homely = house_kind(kind) || kind == BUILDING_OUTBUILDING;
        let foot = if kind == BUILDING_SHELTER { None } else { self.foot_of(index) };
        let [low, high] = if matches!(kind, BUILDING_BARN | BUILDING_HALL | BUILDING_OUTBUILDING | BUILDING_FIRE_STATION) { FOOTING } else { PLINTH };
        let wall_surfaced = self.wall_surface(house.unwrap_or(index), wall);
        let frame = frame_on(wall, if homely { pick(&FRAME_COLORS, painter, OWN_FRAME) } else { pick(&PLAIN_FRAME_COLORS, painter, OWN_FRAME) });
        // Boards, and not sheet metal ribbed like them: a board stands over each corner, painted as the frames are.
        let boarded = (wall_surfaced == UPRIGHT || wall_surfaced == LAP) && clad[0] != CLAD_SHEET && kind != BUILDING_HALL && kind != BUILDING_SHELTER;
        Style {
            wall: wall_surfaced,
            roof: roof_surface,
            seed: f64::from(seed) / f64::from(SEED_MOST),
            foot: foot.unwrap_or(0.0),
            plinth: if foot.is_none() { 0.0 } else { low + (high - low) * own(seed, OWN_PLINTH) },
            corners: if boarded { 1 + frame as u8 } else { 0 },
            frame: WALL_TRIMS[frame],
            door: if homely { pick(&DOOR_COLORS, painter, OWN_DOOR) } else { DOOR_RGB },
        }
    }
}

/// Every building's wall and roof colours (`0xRRGGBB`) and style, as `building_mesh` paints them: what
/// draws a hurt building and its falling pieces asks for them.
pub fn building_styles(tile: &BuildingTile, salt: i32, winter: bool) -> Vec<(u32, u32, Style)> {
    let mut painter = Painter { tile, salt, winter, houses: HashMap::new(), feet: HashMap::new() };
    (0..tile.buildings.len())
        .map(|index| {
            let (wall, roof) = painter.colors(index);
            (wall, roof, painter.style(index))
        })
        .collect()
}

/// Frame `frame` (its place in `WALL_TRIMS`) on a wall painted `wall`, or white where the two would be too alike to tell apart.
fn frame_on(wall: u32, frame: usize) -> usize {
    let [r, g, b] = linear(wall);
    let f = WALL_TRIMS[frame];
    if js_hypot3(r - f[0], g - f[1], b - f[2]) < FRAME_APART { 0 } else { frame }
}

/// How the panes of a building of `kind` with `seed` are dressed (`dressingOf`).
fn dressing_of(kind: u8, seed: u32) -> Dressing {
    let (curtained, lit) = match kind {
        BUILDING_PLAIN | BUILDING_TERRACE | BUILDING_FARMHOUSE | BUILDING_VILLA | BUILDING_CABIN | BUILDING_FLATS => (0.3, 0.45),
        BUILDING_BARN | BUILDING_OUTBUILDING | BUILDING_HALL => (0.0, 0.06),
        _ => (0.1, 0.22),
    };
    Dressing { seed: f64::from(seed), curtained, lit }
}

/// `paint` as building `style` paints it (`trimmed`).
pub(crate) fn trimmed(paint: Paint, style: &Style) -> Rgb {
    match paint {
        Paint::Rgb(rgb) => rgb,
        Paint::Frame => style.frame,
        Paint::Door => style.door,
        Paint::Soffit => style.frame.map(|v| v * 0.8),
    }
}

/// A drawn face's normal is rounded to a multiple of this in each axis (about 0.01°).
const NORMAL_STEP: f64 = 1.0 / 4096.0;

/// Flat-shaded triangle soup: corners in metres, and a normal and a colour a vertex (`Soup`).
struct Soup {
    positions: Vec<f32>,
    normals: Vec<f32>,
    colors: Vec<f32>,
    custom: Vec<f32>,
    uvs: Vec<f32>,
    /// The pattern the next triangles are drawn with.
    surface: u8,
    /// The building the next triangles are of.
    style: Style,
    /// The run of wall the next triangles are part of, on a building with boards over its corners.
    run: Option<Run>,
    lo: [f64; 3],
    hi: [f64; 3],
}

impl Soup {
    fn new() -> Self {
        let style = Style { wall: PLAIN, roof: PLAIN, seed: 0.0, foot: 0.0, plinth: 0.0, corners: 0, frame: FRAME_RGB, door: DOOR_RGB };
        Self { positions: Vec::new(), normals: Vec::new(), colors: Vec::new(), custom: Vec::new(), uvs: Vec::new(), surface: PLAIN, style, run: None, lo: [f64::INFINITY; 3], hi: [f64::NEG_INFINITY; 3] }
    }

    fn vertices(&self) -> usize {
        self.positions.len() / 3
    }

    /// Appends the triangle `a b c` in `rgb`, its normal `normal` or else `(c - b) × (a - b)` normalised, rounded to `NORMAL_STEP`.
    fn triangle(&mut self, a: P, b: P, c: P, rgb: Rgb, normal: Option<P>) {
        let n = normal.unwrap_or_else(|| {
            let e = [c[0] - b[0], c[1] - b[1], c[2] - b[2]];
            let f = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
            let n = [e[1] * f[2] - e[2] * f[1], e[2] * f[0] - e[0] * f[2], e[0] * f[1] - e[1] * f[0]];
            let length = geom::or_one((n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt());
            [n[0] / length, n[1] / length, n[2] / length]
        });
        let n = n.map(|v| js_round(v / NORMAL_STEP) * NORMAL_STEP);
        let first = self.vertices();
        for p in [a, b, c] {
            for k in 0..3 {
                self.positions.push(p[k] as f32);
                self.lo[k] = crate::js_min(self.lo[k], p[k]);
                self.hi[k] = crate::js_max(self.hi[k], p[k]);
            }
            self.normals.extend(n.map(|v| v as f32));
            self.colors.extend(rgb.map(|v| v as f32));
        }
        if self.surface == PLAIN {
            self.custom.extend([0.0; 12]);
            self.uvs.extend([0.0; 6]);
            return;
        }
        let Style { seed, foot, plinth, corners, .. } = self.style;
        let run = if corners > 0 { self.run } else { None };
        let pattern = if run.is_some() { self.surface + WALL_KINDS * corners } else { self.surface };
        for _ in 0..3 {
            self.custom.extend([f64::from(pattern), seed, foot, plinth].map(|v| v as f32));
        }
        for v in 0..3 {
            let ends = run.map_or([0.0, 0.0], |run| ends_at(&run, f64::from(self.positions[(first + v) * 3]), f64::from(self.positions[(first + v) * 3 + 2])));
            self.uvs.extend(ends.map(|e| e as f32));
        }
    }

    /// `count` triangles of `mesh` from `from`, in `rgb`, reversed to face outwards and up.
    fn collision(&mut self, mesh: &Mesh, from: u32, count: u32, rgb: Rgb) {
        let corner = |v: u32| -> P {
            let v = v as usize * 3;
            [f64::from(mesh.vertices[v]), f64::from(mesh.vertices[v + 1]), f64::from(mesh.vertices[v + 2])]
        };
        for t in from as usize..(from + count) as usize {
            self.triangle(corner(mesh.triangles[t * 3]), corner(mesh.triangles[t * 3 + 2]), corner(mesh.triangles[t * 3 + 1]), rgb, None);
        }
    }

    /// `count` triangles of `mesh` from `first`, in `rgb`, as a shell draws them: as wound, or each one
    /// reversed where the building is `turned` inside out (`inside_out`).
    fn shell(&mut self, mesh: &Mesh, from: u32, count: u32, rgb: Rgb, turned: bool) {
        let corner = |v: u32| -> P {
            let v = v as usize * 3;
            [f64::from(mesh.vertices[v]), f64::from(mesh.vertices[v + 1]), f64::from(mesh.vertices[v + 2])]
        };
        for t in from as usize..(from + count) as usize {
            let [a, b, c] = [0, 1, 2].map(|k| corner(mesh.triangles[t * 3 + k]));
            if turned {
                self.triangle(a, c, b, rgb, None);
            } else {
                self.triangle(a, b, c, rgb, None);
            }
        }
    }

    /// The quad `corners` (in order round it) as two triangles in `rgb`.
    fn quad(&mut self, [a, c, d, e]: [P; 4], rgb: Rgb) {
        self.triangle(a, c, d, rgb, None);
        self.triangle(a, d, e, rgb, None);
    }

    /// The polygon `poly` as a fan of triangles in `rgb`, all with the polygon's own normal.
    fn poly(&mut self, poly: &[P], rgb: Rgb) {
        let normal = normal_of(poly);
        for i in 1..poly.len().saturating_sub(1) {
            self.triangle(poly[0], poly[i], poly[i + 1], rgb, Some(normal));
        }
    }

    /// The sphere round the box round every corner.
    fn bounds(&self) -> [f64; 4] {
        let ([x0, y0, z0], [x1, y1, z1]) = (self.lo, self.hi);
        if x0 > x1 || x0.is_infinite() {
            return [0.0; 4];
        }
        [(x0 + x1) / 2.0, (y0 + y1) / 2.0, (z0 + z1) / 2.0, js_hypot3(x1 - x0, y1 - y0, z1 - z0) / 2.0]
    }

    /// The soup with its equal vertices shared (`weld`): each of `ranges` (first and count a building)
    /// within itself only, and rewritten; what follows the last within itself.
    fn into_mesh(self, ranges: &mut [u32]) -> BuildingMesh {
        let bounds = self.bounds();
        let count = self.vertices();
        let mut mesh = BuildingMesh { bounds, ..Default::default() };
        let mut indices = vec![0u32; count];
        let mut share = |from: usize, to: usize, mesh: &mut BuildingMesh| -> u32 {
            let first = (mesh.positions.len() / 3) as u32;
            let mut seen: FastMap<[u32; 15], u32> = FastMap::with_capacity_and_hasher(to - from, Default::default());
            for v in from..to {
                let mut key = [0u32; 15];
                for k in 0..3 {
                    key[k] = self.positions[v * 3 + k].to_bits();
                    key[3 + k] = self.normals[v * 3 + k].to_bits();
                    key[6 + k] = self.colors[v * 3 + k].to_bits();
                }
                for k in 0..4 {
                    key[9 + k] = self.custom[v * 4 + k].to_bits();
                }
                key[13] = self.uvs[v * 2].to_bits();
                key[14] = self.uvs[v * 2 + 1].to_bits();
                let kept = (mesh.positions.len() / 3) as u32;
                let at = *seen.entry(key).or_insert_with(|| {
                    mesh.positions.extend_from_slice(&self.positions[v * 3..v * 3 + 3]);
                    mesh.normals.extend_from_slice(&self.normals[v * 3..v * 3 + 3]);
                    mesh.colors.extend_from_slice(&self.colors[v * 3..v * 3 + 3]);
                    mesh.custom.extend_from_slice(&self.custom[v * 4..v * 4 + 4]);
                    mesh.uvs.extend_from_slice(&self.uvs[v * 2..v * 2 + 2]);
                    kept
                });
                indices[v] = at;
            }
            first
        };
        let mut done = 0;
        for range in ranges.chunks_exact_mut(2) {
            let (from, length) = (range[0] as usize, range[1] as usize);
            if length == 0 {
                continue;
            }
            range[0] = share(from, from + length, &mut mesh);
            range[1] = (mesh.positions.len() / 3) as u32 - range[0];
            done = from + length;
        }
        share(done, count, &mut mesh);
        mesh.indices = indices;
        mesh
    }
}

/// Every looked building's openings in the tile, hurt or not (its glass breaks on its own); `None` for one without a look.
fn openings_of(tile: &BuildingTile) -> Vec<Option<Vec<Opening>>> {
    let look_cm = tile.look.map(|look| shared::world::Look { vertices: look.vertices.chunks_exact(3).map(|v| [0, 1, 2].map(|k| js_round(f64::from(v[k]) * 100.0) as i32)).collect(), triangles: look.triangles.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect(), buildings: Vec::new() });
    tile.buildings
        .iter()
        .map(|building| {
            let range = tile.look.and(building.look.as_ref())?;
            let look = look_cm.as_ref()?;
            Some(shared::windows::openings_exact(look, [range.first, range.walls, range.roof], range.kind, range.front, &range.yards).into_iter().map(Opening::from).collect())
        })
        .collect()
}

/// The glass of the tile's windows, `openings` being its buildings' (`openings_of`).
fn tile_glass(tile: &BuildingTile, salt: i32, openings: &[Option<Vec<Opening>>]) -> Option<GlassMesh> {
    let dressings: Vec<Option<Dressing>> = (0..tile.buildings.len()).map(|index| openings[index].as_ref().map(|_| dressing_of(tile.buildings[index].kind, building_seed(salt, index)))).collect();
    glass_mesh(openings, &dressings)
}

/// The tile's buildings and bridges as one soup, leaving out the buildings in `destroyed`, and the
/// glass of its windows (`buildingBuffers`). `None` when there is nothing to draw.
pub fn building_mesh(tile: &BuildingTile, salt: i32, destroyed: &[bool], winter: bool) -> Option<BuildingMesh> {
    let mut painter = Painter { tile, salt, winter, houses: HashMap::new(), feet: HashMap::new() };
    let n = tile.buildings.len();
    let gone = |index: usize| destroyed.get(index).copied().unwrap_or(false);
    let looked = |index: usize| -> Option<&LookRange> { tile.look.and(tile.buildings[index].look.as_ref()) };
    let all_openings = openings_of(tile);
    let mut facades: Vec<Option<Facade>> = Vec::with_capacity(n);
    let mut openings: Vec<Vec<Opening>> = Vec::with_capacity(n);
    let mut eaves = Vec::with_capacity(n);
    let mut details = Vec::with_capacity(n);
    for index in 0..n {
        let seen = if gone(index) { None } else { looked(index) };
        let (Some(range), Some(look)) = (seen, tile.look) else {
            facades.push(None);
            openings.push(Vec::new());
            eaves.push(Vec::new());
            details.push(Vec::new());
            continue;
        };
        let all = all_openings[index].as_deref().unwrap_or(&[]);
        let facade = facade_of(&look, range, all, inside_of(&look, range));
        let drawn = drawn(all, !facade.inside.is_empty());
        eaves.push(eaves_of(&look, range));
        details.push(details_of(&look, range, &drawn));
        openings.push(drawn);
        facades.push(Some(facade));
    }
    let glass = tile_glass(tile, salt, &all_openings);
    let fan = |polys: &[Vec<P>]| polys.iter().map(|p| p.len().saturating_sub(2)).sum::<usize>();
    let mut count = 0;
    for (index, building) in tile.buildings.iter().enumerate() {
        if gone(index) {
            continue;
        }
        match (&facades[index], looked(index)) {
            (Some(facade), Some(_)) => count += (if building.kind == BUILDING_BRIDGE { 1 } else { 2 }) * (fan(&facade.walls) + fan(&facade.roof)) + fan(&facade.floor) + fan(&facade.rims) + 2 * facade.inside.len() + opening_triangles(&openings[index]) + eave_triangles(&eaves[index]) + detail_triangles(&details[index]),
            _ => count += (building.walls + building.roof) as usize,
        }
    }
    count += tile.bridges.iter().map(|b| b.steel as usize).sum::<usize>();
    if count == 0 {
        return glass.map(|glass| BuildingMesh { ranges: vec![0; n * 2], glass: Some(glass), ..Default::default() });
    }
    let mut soup = Soup::new();
    let mut ranges = vec![0u32; n * 2];
    for (index, building) in tile.buildings.iter().enumerate() {
        if gone(index) {
            continue;
        }
        let first = soup.vertices();
        let (wall_hex, roof_hex) = painter.colors(index);
        let (wall, roof) = (linear(wall_hex), linear(roof_hex));
        let style = painter.style(index);
        soup.style = style;
        if let (Some(facade), Some(_)) = (&facades[index], looked(index)) {
            let dim = |c: Rgb| c.map(|v| v * facade.shade);
            soup.surface = style.wall;
            // A boarded house's walls say where they end, for the boards over its corners.
            let runs = (style.corners > 0).then(|| WallRuns::new(&facade.walls));
            for poly in &facade.walls {
                soup.run = runs.as_ref().and_then(|runs| runs.of(normal_of(poly), poly[0]));
                soup.poly(poly, wall);
            }
            soup.run = None;
            soup.surface = style.roof;
            for poly in &facade.roof {
                soup.poly(poly, roof);
            }
            // A shelter's boards where they end along its open side.
            soup.surface = PLAIN;
            for poly in &facade.rims {
                soup.poly(poly, wall);
            }
            // The room inside: the walls' and roof's inner faces, dim, and the floor.
            if building.kind != BUILDING_BRIDGE {
                for poly in &facade.walls {
                    soup.poly(&inner_of(poly, normal_of(poly), Some(&facade.inset)), dim(wall));
                }
                for poly in &facade.roof {
                    soup.poly(&inner_of(poly, normal_of(poly), Some(&facade.inset)), dim(roof));
                }
            }
            for poly in &facade.floor {
                soup.poly(poly, FLOOR_RGB);
            }
            // Its rooms, seen from either side: a floor is the ceiling of the storey under it.
            for piece in &facade.inside {
                let rgb = INSIDE_RGB.get(piece.kind as usize).copied().unwrap_or(FLOOR_RGB);
                soup.poly(&piece.poly, rgb);
                soup.poly(&[piece.poly[2], piece.poly[1], piece.poly[0]], rgb);
            }
            // The overhang: the roof's pattern carries on over the top of it; the boards under and along it are plain.
            for strip in &eaves[index] {
                for &(corners, part) in &strip.quads {
                    soup.surface = if part == EavePart::Top { style.roof } else { PLAIN };
                    let paint = match part {
                        EavePart::Top => Paint::Rgb(roof),
                        EavePart::Soffit => Paint::Soffit,
                        _ => Paint::Frame,
                    };
                    soup.quad(corners, trimmed(paint, &style));
                }
            }
            soup.surface = PLAIN;
            opening_quads(&openings[index], |corners, paint, normal, masonry| {
                // The wall filled in round an arched head is wall, in its colour and pattern.
                soup.surface = if masonry { style.wall } else { PLAIN };
                soup.run = if masonry { runs.as_ref().and_then(|runs| runs.of(normal, corners[0])) } else { None };
                soup.quad(facing(corners, normal), if masonry { wall } else { trimmed(paint, &style) });
            });
            soup.run = None;
            for quad in &details[index] {
                let (paint, surface) = match quad.paint {
                    DetailPaint::Chimney => (Paint::Rgb(CHIMNEY_RGB), BRICK),
                    DetailPaint::Roof => (Paint::Rgb(roof), style.roof),
                    DetailPaint::Planks => (Paint::Rgb(PLANKS_RGB), PLANKS),
                    DetailPaint::Stone => (Paint::Rgb(STONE_RGB), PLAIN),
                    DetailPaint::Char => (Paint::Rgb(CHAR_RGB), PLAIN),
                    DetailPaint::Trim => (Paint::Frame, PLAIN),
                };
                soup.surface = surface;
                soup.quad(facing(quad.corners, quad.normal), trimmed(paint, &style));
            }
            soup.surface = PLAIN;
        } else {
            soup.surface = style.wall;
            soup.collision(&tile.collision, building.first, building.walls, wall);
            soup.surface = style.roof;
            soup.collision(&tile.collision, building.first + building.walls, building.roof, roof);
            soup.surface = PLAIN;
        }
        ranges[index * 2] = first as u32;
        ranges[index * 2 + 1] = (soup.vertices() - first) as u32;
    }
    // Bridges' steel pylons and cables: their concrete is in sections drawn as buildings.
    let steel = linear(BRIDGE_STEEL_COLOR);
    soup.surface = PLAIN;
    for bridge in tile.bridges {
        soup.collision(&tile.collision, bridge.first, bridge.steel, steel);
    }
    let mut mesh = soup.into_mesh(&mut ranges);
    mesh.ranges = ranges;
    mesh.glass = glass;
    Some(mesh)
}

/// The tile's buildings and bridges as shells, leaving out the buildings in `destroyed`: each one's
/// own walls and roof in its colours and patterns, and nothing else. No windows are cut, and there are no
/// frames, eaves, chimneys or rooms, so a town has a fraction of the triangles. This is what a building is
/// drawn as from afar, where fog hides the rest. Its glass is the same as near, and still shows on the
/// flat wall, since the panes stand out from it. `ranges` are as `building_mesh` makes them. `None` when
/// there is nothing to draw.
pub fn shell_mesh(tile: &BuildingTile, salt: i32, destroyed: &[bool], winter: bool) -> Option<BuildingMesh> {
    let mut painter = Painter { tile, salt, winter, houses: HashMap::new(), feet: HashMap::new() };
    let gone = |index: usize| destroyed.get(index).copied().unwrap_or(false);
    let mut soup = Soup::new();
    let mut ranges = vec![0u32; tile.buildings.len() * 2];
    for (index, building) in tile.buildings.iter().enumerate() {
        if gone(index) {
            continue;
        }
        let (mesh, first, walls, roof) = match (tile.look.as_ref(), building.look.as_ref()) {
            (Some(look), Some(range)) => (look, range.first, range.walls, range.roof),
            _ => (&tile.collision, building.first, building.walls, building.roof),
        };
        let start = soup.vertices();
        let (wall_hex, roof_hex) = painter.colors(index);
        let style = painter.style(index);
        soup.style = style;
        let turned = inside_out(mesh, first, walls + roof);
        soup.surface = style.wall;
        soup.shell(mesh, first, walls, linear(wall_hex), turned);
        soup.surface = style.roof;
        soup.shell(mesh, first + walls, roof, linear(roof_hex), turned);
        ranges[index * 2] = start as u32;
        ranges[index * 2 + 1] = (soup.vertices() - start) as u32;
    }
    soup.surface = PLAIN;
    let steel = linear(BRIDGE_STEEL_COLOR);
    for bridge in tile.bridges {
        soup.collision(&tile.collision, bridge.first, bridge.steel, steel);
    }
    let glass = tile_glass(tile, salt, &openings_of(tile));
    if soup.vertices() == 0 {
        return glass.map(|glass| BuildingMesh { ranges, glass: Some(glass), ..Default::default() });
    }
    let mut mesh = soup.into_mesh(&mut ranges);
    mesh.ranges = ranges;
    mesh.glass = glass;
    Some(mesh)
}

/// Whether the `count` triangles of `mesh` from `first`, a building's walls and roof, are wound to
/// face into it: the volume they enclose over the lowest point of them is less than none. The world
/// file's triangles need not face out (its collision mesh cares not which way a face looks), but drawn
/// with their backs culled a building wound inside out is an open box seen from above, so a shell is
/// turned out whole. A shell has no floor, but a floor flat at that height would enclose none, so
/// leaving it out changes nothing.
pub fn inside_out(mesh: &Mesh, first: u32, count: u32) -> bool {
    let triangles = || mesh.triangles.chunks_exact(3).skip(first as usize).take(count as usize);
    let point = |index: u32| -> [f64; 3] {
        let at = index as usize * 3;
        [f64::from(mesh.vertices[at]), f64::from(mesh.vertices[at + 1]), f64::from(mesh.vertices[at + 2])]
    };
    let (mut sum, mut low, mut corners) = ([0.0; 3], f64::MAX, 0.0);
    for &index in triangles().flatten() {
        let p = point(index);
        for k in 0..3 {
            sum[k] += p[k];
        }
        low = low.min(p[1]);
        corners += 1.0;
    }
    if corners == 0.0 {
        return false;
    }
    let base = [sum[0] / corners, low, sum[2] / corners];
    let volume: f64 = triangles()
        .map(|triangle| {
            let [a, b, c] = [0, 1, 2].map(|k| {
                let p = point(triangle[k]);
                [p[0] - base[0], p[1] - base[1], p[2] - base[2]]
            });
            a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])
        })
        .sum();
    volume < 0.0
}


#[cfg(test)]
mod tests;
