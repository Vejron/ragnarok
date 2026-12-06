//! A world's tiles in the engine: each tile near the player is read, meshed with `worldmesh` on a worker
//! thread, and handed to the engine as its terrain at a level of detail, its ground's texture, its
//! buildings, what is draped on its ground and its water. The frame only copies what the worker finished.

use crate::arena::Vertex;
use crate::light::Season;
use crate::engine::{self, Engine, GroveId, Kind, MeshData, MeshId, Role, WATER_DEPTH, mip_sizes};
use anyhow::{Context, Result};
use shared::consts::{CRATER_MAX_DEPTH, GROWN_SAPLING, GROWN_WHOLE, GROWN_YOUNG, TREE_SAPLING_SCALE, TREE_YOUNG_SCALE};
use shared::world::{COVER_ASPHALT, Manifest, NO_WATER, THEME_WINTER, TREE_ROCK_BOULDER, TREE_ROCK_SLAB, Tile, TileRef};
use shared::terrain::{Bowl, Dents, Patch};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use worldmesh::buildings::glass::PANE_VERTICES;
use worldmesh::buildings::facade::inside_of;
use worldmesh::buildings::fracture::{Cells, Hurt, hurt};
use worldmesh::buildings::{Bridge, Building, BuildingTile, LookRange, Mesh, building_mesh, building_styles, linear};
use worldmesh::ground::Cover;
use worldmesh::lines;
use worldmesh::ground::paint::{Painted, paint_cover};
use worldmesh::relief::{self, Around};
use worldmesh::ribbons::{Draped, rails::Rail, ribbons_of, roads::Road, ski::SkiTrail};
use worldmesh::water::{Stream, stream_mesh};
use worldmesh::terrain::{self, TERRAIN_LOD_ERRORS};

/// How near a tile's nearest edge must be for its ground to be drawn, metres.
pub const TERRAIN_RADIUS: f64 = 1200.0;
/// How near for its buildings.
pub const BUILDINGS_RADIUS: f64 = 700.0;
/// How near for its buildings whole, with their windows, trim and rooms; further off they are shells.
pub const WHOLE_RADIUS: f64 = 100.0;
/// How near for its roads, car parks, rails and ski tracks; further off the ground is bare.
pub const RIBBONS_RADIUS: f64 = 300.0;
/// The largest gap between a ribbon's vertices, metres: four times the browser's, for a twelfth of the
/// triangles.
const RIBBON_STEP: f64 = 4.0;
/// How near for its water's surface; further off the ground is painted as water.
pub const WATER_RADIUS: f64 = 500.0;
/// How near for its fences, walls and power lines.
pub const LINES_RADIUS: f64 = 300.0;
/// How near for its trees; further off a wood is its colour on the ground.
pub const TREES_RADIUS: f64 = 500.0;
/// The side of the squares a tile's trees are gathered into groves by, metres: the engine gives a
/// whole grove one level of detail, so a grove is small beside the distances the levels change at.
const GROVE: f64 = 64.0;
/// A ribbon's `look` when its edges are worn and when it is asphalt with paint on it.
const LOOK_WORN: u8 = 1;
const LOOK_ASPHALT: u8 = 2;
/// A bridge's steel, as `worldmesh` paints it, sRGB.
const STEEL: u32 = 0x6d7a86;
/// How much further a tile is kept than it is brought in at, metres, so one on the edge does not come and go.
const KEEP: f64 = 60.0;
/// Within these distances a tile's terrain is at level 0 and 1 of `TERRAIN_LOD_ERRORS`, metres; past
/// them at level 2. A tile goes back to a coarser level `KEEP` further out. Much nearer than the
/// browser's 150 m and 320 m: the ground was over half the frame's triangles, and from standing height
/// 15 cm of error 30 m off is under a pixel of the headset's.
const LEVELS: [f64; 2] = [30.0, 120.0];
/// The most tiles the worker is asked for at once: few, so that the nearest are always next.
const ASKED: usize = 3;
/// The most tiles' worth of finished work a frame copies to the GPU.
const TAKEN: usize = 1;

/// Reads one of a world's files by its path from `world.msgpack`.
pub type Source = Box<dyn Fn(&str) -> Result<Vec<u8>> + Send>;

/// The earth a crater lays bare, sRGB, and the share of a crater's radius, in from its rim, over which
/// what grew there thins to it.
const EARTH: u32 = 0x5d4c38;
const SCAR_EDGE: f64 = 0.35;
/// Water where its surface is not drawn over the ground, and its ice in a winter world, sRGB.
const WATER: u32 = 0x3f6f8f;
const ICE: u32 = 0xd3dee9;

/// A tile read and decoded, with its ground as the meshing takes it.
struct Loaded {
    tile: Arc<Tile>,
    /// Heights, metres, `side` a side.
    heights: Vec<f32>,
}

/// The grid a world's tiles lie on.
#[derive(Clone, Copy, Debug)]
pub struct Grid {
    /// From the world's middle to its edge, a tile's side and the distance between ground samples, metres.
    pub half: f64,
    pub size: f64,
    pub cell: f64,
    /// Ground samples along a tile's side.
    pub side: usize,
    pub winter: bool,
    pub open_water: bool,
}

impl Grid {
    /// Which of the baked days lights this world.
    pub fn season(&self) -> Season {
        if self.winter { Season::Winter } else { Season::Summer }
    }

    pub fn of(manifest: &Manifest) -> Self {
        let size = f64::from(manifest.tile_size) / 100.0;
        // A world with no terrain is flat: two samples a side are all the ground it has.
        let (cell, side) = if manifest.ground_cell > 0 { (f64::from(manifest.ground_cell) / 100.0, (manifest.tile_size / manifest.ground_cell) as usize + 1) } else { (size, 2) };
        Self { half: f64::from(manifest.half_extent) / 100.0, size, cell, side, winter: manifest.theme == THEME_WINTER, open_water: manifest.open_water }
    }

    /// Where tile `(col, row)`'s first corner is, metres.
    pub fn corner(&self, col: u16, row: u16) -> [f64; 2] {
        [-self.half + f64::from(col) * self.size, -self.half + f64::from(row) * self.size]
    }

    /// How far `(x, z)` is from the nearest point of tile `(col, row)`, metres.
    /// The grid of tile `(col, row)`'s own ground, centimetres.
    pub fn patch(&self, col: u16, row: u16) -> Patch {
        let [x0, z0] = self.corner(col, row);
        Patch { x0: (x0 * 100.0).round() as i32, z0: (z0 * 100.0).round() as i32, cell: (self.cell * 100.0).round() as i32, side: self.side }
    }

    pub fn distance(&self, col: u16, row: u16, x: f64, z: f64) -> f64 {
        let [x0, z0] = self.corner(col, row);
        let dx = (x0 - x).max(0.0).max(x - (x0 + self.size));
        let dz = (z0 - z).max(0.0).max(z - (z0 + self.size));
        dx.hypot(dz)
    }

    /// The texels along a side of a tile's ground texture: `GROUND_TEXELS` a metre.
    pub fn ground_side(&self) -> u32 {
        (self.size * GROUND_TEXELS).round() as u32
    }
}

/// The ground's height under `(x, z)` at the nearest sample, metres, read from the tile there.
///
/// # Errors
///
/// Fails where the world has no tile, or it cannot be read.
pub fn ground_height(manifest: &Manifest, read: &dyn Fn(&str) -> Result<Vec<u8>>, x: f64, z: f64) -> Result<f64> {
    let grid = Grid::of(manifest);
    let (col, row) = (((x + grid.half) / grid.size).floor(), ((z + grid.half) / grid.size).floor());
    let tile = manifest.tiles.iter().find(|t| (f64::from(t.col), f64::from(t.row)) == (col, row)).with_context(|| format!("no tile at {x}, {z}"))?;
    let decoded = rmp_decode(&read(&tile.path())?)?;
    let [x0, z0] = grid.corner(tile.col, tile.row);
    let at = |v: f64| ((v / grid.cell).round() as usize).min(grid.side - 1);
    Ok(decoded.ground.get(at(z - z0) * grid.side + at(x - x0)).map_or(0.0, |&h| f64::from(h) / 100.0))
}

/// What the worker is asked to make of a tile.
#[derive(Clone, Debug)]
struct Job {
    tile: TileRef,
    /// The terrain at this level of detail, if it is wanted.
    level: Option<usize>,
    ground: bool,
    /// The buildings as shells, and whole.
    shells: bool,
    whole: bool,
    /// What is draped on its ground, and its water.
    ribbons: bool,
    water: bool,
    trees: bool,
    /// Its fences, walls and power lines.
    lines: bool,
    /// The buildings to draw with their holes, each by its index in the tile.
    hurt: Vec<u32>,
    /// What is gone from the tile as the job was asked.
    damage: Arc<Damage>,
    /// What craters had done to the world's ground by then.
    dents: Arc<Dents>,
}

/// What the server has said is gone from a tile: what its trees and buildings are drawn without.
#[derive(Clone, Debug, Default)]
struct Damage {
    /// The trees felled, by their index in the tile, and how far each has grown back (`GROWN_*`).
    felled: BTreeMap<u32, u8>,
    /// The buildings that have come down, by their index in the tile.
    razed: BTreeSet<u32>,
    /// The cells blasted out of buildings that still stand (`shared::carve::Shell::index`).
    carved: BTreeMap<u32, BTreeSet<u32>>,
    /// The pieces of fences and walls that are broken (`shared::world::line_piece_index`).
    broken: BTreeSet<u32>,
}

/// What the worker made.
struct Prepared {
    key: (u16, u16),
    terrain: Option<(usize, MeshData)>,
    /// The ground texture's levels, one after another.
    ground: Option<Vec<u8>>,
    /// The buildings as shells and whole, each if it was asked for: `None` inside for a tile with
    /// nothing to draw.
    shells: Option<Option<MeshData>>,
    whole: Option<Option<(MeshData, Option<MeshData>)>>,
    /// The same for what is draped on the ground and for the water.
    ribbons: Option<Option<MeshData>>,
    water: Option<Option<MeshData>>,
    /// Its trees in groves, each of one kind (`TREE_*`).
    trees: Option<Vec<(u8, Vec<engine::Tree>)>>,
    /// Each building asked for with its holes: `None` for one that came to nothing.
    hurt: Vec<(u32, Option<MeshData>)>,
    /// Its fences, walls and power lines: what is solid of them, and their wires and netting.
    lines: Option<[Option<MeshData>; 2]>,
}

/// A float normal as the arena stores it.
fn packed_normal(n: &[f32]) -> [i8; 4] {
    [(n[0] * 127.0).round() as i8, (n[1] * 127.0).round() as i8, (n[2] * 127.0).round() as i8, 0]
}

/// How far under the foot of its walls a building's vertex may be and still say how far, metres.
pub const UNDER_FOOT: f32 = 10.0;
/// The height a step of a plinth's byte is, metres.
pub const PLINTH_STEP: f32 = 0.02;

/// A vertex of a building's wall or roof with what its pattern is drawn from (`wall_fs`): `custom`
/// is the pattern (with its corner boards' colour over it), the building's seed as a share of
/// 65535, the height of the foot of its walls and of its plinth over that, metres, and `ends` how
/// far along the wall its two ends are, metres (`BuildingMesh::custom` and `uvs`). The pattern goes
/// in the normal's spare byte, the plinth in the colour's (steps of `PLINTH_STEP`), and in the
/// four numbers more the seed, how far over the foot the vertex is and the two ends, centimetres.
fn walled(position: [f32; 3], normal: [i8; 4], c: &[f32], custom: &[f32], ends: &[f32]) -> Vertex {
    let centimetres = |metres: f32| (metres * 100.0).round().clamp(0.0, 65535.0) as u16;
    Vertex {
        position,
        normal: [normal[0], normal[1], normal[2], custom[0].round().clamp(0.0, 127.0) as i8],
        colour: [packed_channel(c[0]), packed_channel(c[1]), packed_channel(c[2]), (custom[3] / PLINTH_STEP).round().clamp(0.0, 255.0) as u8],
        extra: [(custom[1] * 65535.0).round().clamp(0.0, 65535.0) as u16, centimetres(position[1] - custom[2] + UNDER_FOOT), centimetres(ends[0]), centimetres(ends[1])],
    }
}

/// A linear channel as the sRGB byte the arena stores, which the shader takes back with a power of 2.2.
fn packed_channel(linear: f32) -> u8 {
    (linear.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8
}

/// The ball round `vertices`: the middle of their box and how far its furthest corner is.
fn ball(vertices: &[Vertex]) -> ([f32; 3], f32) {
    let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
    for v in vertices {
        for k in 0..3 {
            low[k] = low[k].min(v.position[k]);
            high[k] = high[k].max(v.position[k]);
        }
    }
    if vertices.is_empty() {
        return ([0.0; 3], 0.0);
    }
    let centre: [f32; 3] = std::array::from_fn(|k| (low[k] + high[k]) * 0.5);
    let radius = (0..3).map(|k| (high[k] - centre[k]).powi(2)).sum::<f32>().sqrt();
    (centre, radius)
}

/// World positions (three floats a vertex) as metres from `corner`.
fn local(positions: &[f32], corner: [f64; 2]) -> impl Iterator<Item = [f32; 3]> + '_ {
    positions.chunks_exact(3).map(move |p| [(f64::from(p[0]) - corner[0]) as f32, p[1], (f64::from(p[2]) - corner[1]) as f32])
}

/// A tile's terrain at `level`, about its corner.
fn terrain_of(grid: &Grid, corner: [f64; 2], heights: &[f32], level: usize) -> MeshData {
    let ground = terrain::Ground { x0: corner[0], z0: corner[1], cell: grid.cell, side: grid.side, heights };
    let errors = terrain::terrain_errors(&ground);
    let mesh = terrain::terrain_mesh(&ground, TERRAIN_LOD_ERRORS[level], &errors);
    let vertices: Vec<Vertex> = local(&mesh.positions, corner).zip(mesh.normals.chunks_exact(3)).map(|(position, n)| Vertex { position, normal: packed_normal(n), colour: [255; 4], extra: [0; 4] }).collect();
    let (centre, radius) = ball(&vertices);
    MeshData { vertices, indices: mesh.indices, centre, radius }
}

/// A tile's buildings as `worldmesh` takes them: its meshes in metres and what each building is.
struct Houses {
    collision_vertices: Vec<f32>,
    collision_triangles: Vec<u32>,
    look_vertices: Vec<f32>,
    look_triangles: Vec<u32>,
    with_look: bool,
    buildings: Vec<Building>,
    bridges: Vec<Bridge>,
}

impl Houses {
    fn of(tile: &Tile) -> Self {
        let metres = |vertices: &[[i32; 3]]| -> Vec<f32> { vertices.iter().flatten().map(|&v| (f64::from(v) / 100.0) as f32).collect() };
        let flat = |triangles: &[[u32; 3]]| -> Vec<u32> { triangles.iter().flatten().copied().collect() };
        let with_look = !tile.look.is_empty();
        let buildings = tile
            .buildings
            .iter()
            .enumerate()
            .map(|(index, b)| Building {
                first: b.first,
                walls: b.walls,
                roof: b.roof,
                roof_kind: b.roof_kind,
                kind: b.kind,
                paint: b.paint,
                clad: b.clad,
                footprint: b.footprint.iter().map(|p| [f64::from(p[0]) / 100.0, f64::from(p[1]) / 100.0]).collect(),
                look: tile.look.buildings.get(index).filter(|range| with_look && range[1] + range[2] > 0).map(|range| LookRange {
                    first: range[0],
                    walls: range[1],
                    roof: range[2],
                    kind: b.kind,
                    front: b.front,
                    footprint: b.footprint.iter().flatten().copied().collect(),
                    yards: b.holes.clone(),
                }),
            })
            .collect();
        Self {
            collision_vertices: metres(&tile.collision.vertices),
            collision_triangles: flat(&tile.collision.triangles),
            look_vertices: metres(&tile.look.vertices),
            look_triangles: flat(&tile.look.triangles),
            with_look,
            buildings,
            bridges: tile.bridges.iter().map(|b| Bridge { first: b.first, steel: b.steel }).collect(),
        }
    }

    fn tile(&self) -> BuildingTile<'_> {
        BuildingTile {
            buildings: &self.buildings,
            bridges: &self.bridges,
            collision: Mesh { vertices: &self.collision_vertices, triangles: &self.collision_triangles },
            look: self.with_look.then_some(Mesh { vertices: &self.look_vertices, triangles: &self.look_triangles }),
        }
    }

    /// The buildings and bridges whole, as `worldmesh` draws them: walls with the windows cut, trim,
    /// doors and the rooms inside. `None` for a tile with nothing to draw.
    /// Those in `gone` are left out, and their windows' glass with them.
    fn whole(&self, corner: [f64; 2], salt: i32, gone: &[bool], winter: bool) -> Option<(MeshData, Option<MeshData>)> {
        let mesh = building_mesh(&self.tile(), salt, gone, winter)?;
        // The windows' glass: of each pane's vertices the first six are its sheet, two triangles; the
        // rest are for the shards of a broken one. A vertex's alpha is how solid the sheet is, and its
        // normal's fourth byte the lamp behind it, in hundredths.
        let glass = mesh.glass.as_ref().map(|glass| {
            let stands = |pane: usize| !glass.panes.get(pane * 2).is_some_and(|&building| gone.get(building as usize).copied().unwrap_or(false));
            let sheet = |values: &[f32], each: usize| -> Vec<Vec<f32>> { values.chunks_exact(each * PANE_VERTICES).enumerate().filter(|&(pane, _)| stands(pane)).flat_map(|(_, pane)| pane.chunks_exact(each).take(6).map(<[f32]>::to_vec).collect::<Vec<_>>()).collect() };
            let vertices: Vec<Vertex> = local(&sheet(&glass.positions, 3).concat(), corner)
                .zip(sheet(&glass.normals, 3))
                .zip(sheet(&glass.colors, 4))
                .zip(sheet(&glass.custom, 4))
                .map(|(((position, n), c), custom)| {
                    let [x, y, z, _] = packed_normal(&n);
                    Vertex { position, normal: [x, y, z, (custom[0] * 100.0).round().clamp(0.0, 127.0) as i8], colour: [packed_channel(c[0]), packed_channel(c[1]), packed_channel(c[2]), (c[3].clamp(0.0, 1.0) * 255.0).round() as u8], extra: [0; 4] }
                })
                .collect();
            let (centre, radius) = ball(&vertices);
            MeshData { indices: (0..vertices.len() as u32).collect(), vertices, centre, radius }
        });
        let glass = glass.filter(|glass| !glass.indices.is_empty());
        let vertices: Vec<Vertex> = local(&mesh.positions, corner)
            .zip(mesh.normals.chunks_exact(3))
            .zip(mesh.colors.chunks_exact(3))
            .zip(mesh.custom.chunks_exact(4).zip(mesh.uvs.chunks_exact(2)))
            .map(|(((position, n), c), (custom, ends))| walled(position, packed_normal(n), c, custom, ends))
            .collect();
        let (centre, radius) = ball(&vertices);
        Some((MeshData { vertices, indices: mesh.indices, centre, radius }, glass))
    }

    /// Building `index` as what a blast's holes are cut into: its own walls and roof, what stands in
    /// its rooms, and its cells, furnished as the server furnishes them. `None` for a building with
    /// no look of its own or too big to be cut into cells, which is drawn whole whatever hits it.
    fn hurt(&self, tile: &Tile, index: usize) -> Option<Hurt> {
        let range = self.buildings.get(index)?.look.as_ref()?;
        let look = Mesh { vertices: &self.look_vertices, triangles: &self.look_triangles };
        let inside = inside_of(&look, range);
        let mut shell = shared::carve::Shell::from_cells(&tile.buildings.get(index)?.cells)?;
        let collided: Vec<shared::carve::Tri> = inside
            .iter()
            .filter(|piece| piece.kind != shared::interior::PART_STEP)
            .map(|piece| std::array::from_fn(|k| (piece.poly[k / 3][k % 3] * 100.0).round() as i32))
            .collect();
        shell.furnish(&collided);
        let flags = |flags: &[bool]| flags.iter().map(|&flag| u8::from(flag)).collect();
        let cells = Cells { origin: shell.origin, dims: shell.dims, solid: flags(shell.solid_flags()), roof: flags(shell.roof_flags()) };
        Some(hurt(&look, range, inside, cells))
    }

    /// Building `index` as it stands with the cells `removed` gone: the holes cut into its own walls
    /// and roof, ragged and sooted, with the rooms behind them. `None` when nothing of it is left.
    fn fractured(&self, hurt: &Hurt, index: usize, removed: &BTreeSet<u32>, corner: [f64; 2], salt: i32, winter: bool) -> Option<MeshData> {
        let &(wall, roof, style) = building_styles(&self.tile(), salt, winter).get(index)?;
        let removed: Vec<usize> = removed.iter().map(|&cell| cell as usize).collect();
        let soup = hurt.fracture(&removed, &[], linear(wall), linear(roof), &style);
        let places: Vec<[f32; 3]> = local(&soup.positions, corner).collect();
        let mut vertices = Vec::with_capacity(places.len());
        for (triangle, (corners, colours)) in places.chunks_exact(3).zip(soup.colors.chunks_exact(9)).enumerate() {
            let (u, v): ([f32; 3], [f32; 3]) = (std::array::from_fn(|k| corners[1][k] - corners[0][k]), std::array::from_fn(|k| corners[2][k] - corners[0][k]));
            let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if length == 0.0 {
                continue;
            }
            let normal = packed_normal(&n.map(|c| c / length));
            vertices.extend(corners.iter().zip(colours.chunks_exact(3)).enumerate().map(|(k, (&position, c))| {
                let v = triangle * 3 + k;
                walled(position, normal, c, &soup.custom[v * 4..v * 4 + 4], &soup.uvs[v * 2..v * 2 + 2])
            }));
        }
        if vertices.is_empty() {
            return None;
        }
        let (centre, radius) = ball(&vertices);
        Some(MeshData { indices: (0..vertices.len() as u32).collect(), vertices, centre, radius })
    }

    /// The buildings and bridges as shells: each one's own walls and roof in its two colours and
    /// nothing else, a tenth of the triangles. What they are seen as from afar, and what casts their
    /// shadows. `None` for a tile with nothing to draw.
    /// Those in `razed` have come down, and are left out.
    fn shells(&self, corner: [f64; 2], salt: i32, razed: &BTreeSet<u32>, winter: bool) -> Option<MeshData> {
        let styles = building_styles(&self.tile(), salt, winter);
        let mut vertices = Vec::new();
        let mut faces = |mesh: (&[f32], &[u32]), first: u32, count: u32, colour: u32| {
            let colour = [(colour >> 16) as u8, (colour >> 8) as u8, colour as u8, 255];
            for triangle in mesh.1.chunks_exact(3).skip(first as usize).take(count as usize) {
                let corners: [[f32; 3]; 3] = std::array::from_fn(|k| {
                    let at = triangle[k] as usize * 3;
                    [(f64::from(mesh.0[at]) - corner[0]) as f32, mesh.0[at + 1], (f64::from(mesh.0[at + 2]) - corner[1]) as f32]
                });
                let (u, v): ([f32; 3], [f32; 3]) = (std::array::from_fn(|k| corners[1][k] - corners[0][k]), std::array::from_fn(|k| corners[2][k] - corners[0][k]));
                let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                if length == 0.0 {
                    continue;
                }
                let normal = packed_normal(&n.map(|c| c / length));
                vertices.extend(corners.map(|position| Vertex { position, normal, colour, extra: [0; 4] }));
            }
        };
        let collision = (&self.collision_vertices[..], &self.collision_triangles[..]);
        let look = (&self.look_vertices[..], &self.look_triangles[..]);
        for (index, (building, &(wall, roof, _))) in self.buildings.iter().zip(&styles).enumerate() {
            if razed.contains(&(index as u32)) {
                continue;
            }
            let (mesh, first, walls, roofs) = match &building.look {
                Some(range) => (look, range.first, range.walls, range.roof),
                None => (collision, building.first, building.walls, building.roof),
            };
            faces(mesh, first, walls, wall);
            faces(mesh, first + walls, roofs, roof);
        }
        for bridge in &self.bridges {
            faces(collision, bridge.first, bridge.steel, STEEL);
        }
        if vertices.is_empty() {
            return None;
        }
        let (centre, radius) = ball(&vertices);
        Some(MeshData { indices: (0..vertices.len() as u32).collect(), vertices, centre, radius })
    }
}

/// The texels of a tile's ground texture to a metre: half the browser's four, for a quarter of the
/// memory. Past the grass that is drawn, the ground's strokes are the shader's.
pub const GROUND_TEXELS: f64 = 2.0;

/// A tile's ground from above, every mip level in turn, RGBA: its cover as `worldmesh` paints it
/// (`paint_cover`), water where the tile's water stands over its bed, and in alpha half the tone
/// `worldmesh::relief` bakes from the ground's shape there and round it. Inside each of `scars`, the
/// craters that reach it, the ground is bare earth.
fn ground_of(grid: &Grid, corner: [f64; 2], loaded: &Loaded, around: &Around, scars: &[Bowl]) -> Vec<u8> {
    let n = grid.side - 1;
    let pixels = grid.ground_side() as usize;
    let tile = &loaded.tile;
    let covers: Vec<Cover> = tile.cover.iter().map(|c| Cover { kind: c.kind, rings: c.rings.iter().map(|ring| ring.iter().map(metres).collect()).collect() }).collect();
    let buildings: Vec<Vec<Vec<[f64; 2]>>> = tile.buildings.iter().map(|building| std::iter::once(&building.footprint).chain(&building.holes).map(|ring| ring.iter().map(metres).collect()).collect()).collect();
    let woods: Vec<f32> = tile.trees.iter().flat_map(|tree| [tree.x as f32 / 100.0, tree.z as f32 / 100.0, tree.crown as f32 / 100.0, f32::from(tree.kind)]).collect();
    let painted = paint_cover(&Painted { covers: &covers, buildings: &buildings, woods: &woods, crops: &tile.crops, winter: grid.winter }, corner[0], corner[1], grid.size, pixels);
    let ground = relief::Ground { x0: corner[0], z0: corner[1], cell: grid.cell, side: grid.side, heights: &loaded.heights };
    let tones = relief::relief_pixels(&ground, Some(around), &[], None);
    let wet = |row: usize, column: usize| {
        let at = row * grid.side + column;
        tile.water.get(at).is_some_and(|&water| water != NO_WATER && tile.ground.get(at).is_some_and(|&bed| water > bed))
    };
    let water = if grid.winter && !grid.open_water { ICE } else { WATER };
    let texel = grid.size / pixels as f64;
    let mut texels = Vec::with_capacity(pixels * pixels * 4 * 4 / 3 + 16);
    for row in 0..pixels {
        for column in 0..pixels {
            // The cell of the ground's grid the texel is in, and where it is between the middles
            // of the four cells round it: the tone is a number a cell.
            let (u, v) = ((column as f64 + 0.5) * texel / grid.cell, (row as f64 + 0.5) * texel / grid.cell);
            let (cell_row, cell_column) = ((v as usize).min(n - 1), (u as usize).min(n - 1));
            let tone = {
                let (i, j) = ((u - 0.5).floor(), (v - 0.5).floor());
                let (fu, fv) = (u - 0.5 - i, v - 0.5 - j);
                let at = |i: f64, j: f64| f64::from(tones[((j.clamp(0.0, n as f64 - 1.0) as usize) * n + i.clamp(0.0, n as f64 - 1.0) as usize) * 4 + 3]);
                let (top, bottom) = (at(i, j) + (at(i + 1.0, j) - at(i, j)) * fu, at(i, j + 1.0) + (at(i + 1.0, j + 1.0) - at(i, j + 1.0)) * fu);
                (top + (bottom - top) * fv).round() as u8
            };
            let at = (row * pixels + column) * 3;
            let colour = if wet(cell_row, cell_column) { [16, 8, 0].map(|shift| ((water >> shift) & 0xff) as u8) } else { [painted[at], painted[at + 1], painted[at + 2]] };
            // How bare a crater has left the texel: all earth in its bowl, none at its rim.
            let (x, z) = ((corner[0] + (column as f64 + 0.5) * texel) * 100.0, (corner[1] + (row as f64 + 0.5) * texel) * 100.0);
            let bare = scars.iter().map(|bowl| ((1.0 - (x - f64::from(bowl.x)).hypot(z - f64::from(bowl.z)) / f64::from(bowl.radius.max(1))) / SCAR_EDGE).clamp(0.0, 1.0)).fold(0.0, f64::max);
            let channel = |k: usize| {
                let (grown, earth) = (f64::from(colour[k]), f64::from((EARTH >> (16 - 8 * k)) & 0xff));
                (grown + (earth - grown) * bare).round() as u8
            };
            texels.extend([channel(0), channel(1), channel(2), tone]);
        }
    }
    // Each further level is the mean of four texels of the one before.
    let sizes = mip_sizes(pixels as u32);
    let mut from = 0;
    for pair in sizes.windows(2) {
        let (wide, narrow) = (pair[0] as usize, pair[1] as usize);
        for row in 0..narrow {
            for column in 0..narrow {
                for channel in 0..4 {
                    let at = |r: usize, c: usize| u32::from(texels[from + ((r.min(wide - 1)) * wide + c.min(wide - 1)) * 4 + channel]);
                    let sum = at(row * 2, column * 2) + at(row * 2, column * 2 + 1) + at(row * 2 + 1, column * 2) + at(row * 2 + 1, column * 2 + 1);
                    texels.push(((sum + 2) / 4) as u8);
                }
            }
        }
        from += wide * wide * 4;
    }
    texels
}

/// A point of a tile, centimetres, as metres.
fn metres(p: &[i32; 2]) -> [f64; 2] {
    [f64::from(p[0]) / 100.0, f64::from(p[1]) / 100.0]
}

/// A corner of a piece of road being cut into painted lines: where it is, metres, and how far right of
/// the road's middle and how far along the road.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cut {
    position: [f32; 3],
    at: [f32; 2],
}

/// What is left of `polygon` on one side of `bound` along `axis` of its corners' `at`: over it when
/// `over`, under it otherwise.
fn cut(polygon: &[Cut], axis: usize, bound: f32, over: bool) -> Vec<Cut> {
    let inside = |c: &Cut| if over { c.at[axis] >= bound } else { c.at[axis] <= bound };
    let mut kept = Vec::with_capacity(polygon.len() + 1);
    for (i, a) in polygon.iter().enumerate() {
        let b = &polygon[(i + 1) % polygon.len()];
        if inside(a) {
            kept.push(*a);
        }
        if inside(a) != inside(b) {
            let t = (bound - a.at[axis]) / (b.at[axis] - a.at[axis]);
            kept.push(Cut { position: std::array::from_fn(|k| a.position[k] + (b.position[k] - a.position[k]) * t), at: std::array::from_fn(|k| a.at[k] + (b.at[k] - a.at[k]) * t) });
        }
    }
    kept
}

/// A line painted along a road: how far right of the middle it runs and how wide it is, metres, and
/// for a broken one how long a stroke with its gap is and the stroke alone.
type Line = (f32, f32, Option<(f32, f32)>);

/// The lines painted on a road `half` wide to each side with the paint `profile` `worldmesh` packs
/// (`paint_profile`): its markings' flags, its lanes and how many of them run forward. As the
/// browser's `asphaltLook` paints them.
fn painted_lines(profile: u32, half: f32) -> Vec<Line> {
    const EDGE: u32 = 1;
    const EDGE_SOLID: u32 = 2;
    const LANES: u32 = 4;
    const CENTRE: u32 = 8;
    const CENTRE_SOLID: u32 = 16;
    const NO_LEFT_EDGE: u32 = 32;
    const LEFT_SOLID: u32 = 64;
    let (lanes, forward) = ((profile >> 7) & 7, (profile >> 10) & 7);
    let has = |flag: u32| profile & flag != 0;
    // The edge lines run this far in from the asphalt's edge.
    let edge = half - 0.35;
    let mut lines = Vec::new();
    if has(EDGE) {
        lines.push((edge, 0.1, (!has(EDGE_SOLID)).then_some((3.0, 1.0))));
        if !has(NO_LEFT_EDGE) {
            lines.push((-edge, 0.1, (!has(EDGE_SOLID) && !has(LEFT_SOLID)).then_some((3.0, 1.0))));
        }
    }
    let between = 2.0 * edge / lanes.max(1) as f32;
    let backward = lanes - forward.min(lanes);
    for k in 1..lanes {
        let at = -edge + between * k as f32;
        if k == backward && has(CENTRE_SOLID) {
            lines.push((at, 0.12, None));
        } else if k == backward && has(CENTRE) || k != backward && has(LANES) {
            lines.push((at, 0.12, Some((12.0, 3.0))));
        }
    }
    lines
}

/// The paint on an asphalt ribbon, as triangles of its own a little over it: each of the ribbon's
/// triangles cut down to what of it lies in a painted line. In the browser the paint is worked out in
/// every pixel of the road; here it costs a few triangles and no pixel anything.
fn paint_of(ribbon: &worldmesh::ribbons::Ribbon, custom: &[f32], corner: [f64; 2], order: i8, vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    /// The paint's white, linear (`PAINT_WHITE`).
    const WHITE: [f32; 3] = [0.78, 0.78, 0.75];
    let places: Vec<[f32; 3]> = local(&ribbon.positions, corner).collect();
    for triangle in ribbon.indices.chunks_exact(3) {
        let corners = [0, 1, 2].map(|k| triangle[k] as usize);
        let of = |i: usize| &custom[i * 4..i * 4 + 4];
        // A road's width and paint are the same all along it; where two roads meet they are not, and
        // nothing is painted across a junction.
        let packed = of(corners[0])[3];
        if corners.iter().any(|&i| of(i)[3] != packed) {
            continue;
        }
        let profile = (packed / 32.0 + 0.001).floor();
        let half = packed - profile * 32.0;
        // Further out than the road's own half width, inside a junction's wide mouth.
        if corners.iter().any(|&i| of(i)[2].abs() - of(i)[0] * half > 0.3) {
            continue;
        }
        let whole: Vec<Cut> = corners.iter().map(|&i| Cut { position: [places[i][0], places[i][1] + 0.01, places[i][2]], at: [of(i)[2], of(i)[1]] }).collect();
        let tone = &ribbon.colors[corners[0] * 3..corners[0] * 3 + 3];
        let colour = [packed_channel(WHITE[0] * tone[0]), packed_channel(WHITE[1] * tone[1]), packed_channel(WHITE[2] * tone[2]), 0];
        let [x, y, z, _] = packed_normal(&ribbon.normals[corners[0] * 3..corners[0] * 3 + 3]);
        let mut fan = |polygon: &[Cut]| {
            if polygon.len() < 3 {
                return;
            }
            let first = vertices.len() as u32;
            vertices.extend(polygon.iter().map(|c| Vertex { position: c.position, normal: [x, y, z, order], colour, extra: [0; 4] }));
            indices.extend((1..polygon.len() as u32 - 1).flat_map(|k| [first, first + k, first + k + 1]));
        };
        for (lateral, width, broken) in painted_lines(profile as u32, half) {
            let stripe = cut(&cut(&whole, 0, lateral - width * 0.5, true), 0, lateral + width * 0.5, false);
            if stripe.len() < 3 {
                continue;
            }
            let Some((period, stroke)) = broken else {
                fan(&stripe);
                continue;
            };
            let (from, to) = stripe.iter().fold((f32::MAX, f32::MIN), |(from, to), c| (from.min(c.at[1]), to.max(c.at[1])));
            for n in (from / period).floor() as i32..=(to / period).floor() as i32 {
                let start = n as f32 * period;
                fan(&cut(&cut(&stripe, 1, start, true), 1, start + stroke, false));
            }
        }
    }
}

/// How far along its road an asphalt vertex is, in steps of this, metres (`ROAD_ALONG` in `world.wgsl`).
pub const ROAD_ALONG: f32 = 0.1;
/// The length a road's distance along starts again after, metres: a whole number of the stretches the
/// shader lays its mended patches by (`ASPHALT_PATCH_STRETCH`, 11 m), so they lie the same after it.
/// The one triangle that spans the start is drawn wrong.
pub const ROAD_AGAIN: f32 = 6490.0;
/// What is added to how far right of its road's middle an asphalt vertex is, metres, so that it is
/// never under nought (`ROAD_ASIDE` in `world.wgsl`).
pub const ROAD_ASIDE: f32 = 300.0;

/// What an asphalt vertex carries beside its colour, from `worldmesh`'s four numbers for it (how far
/// from the middle to the edge, how far along its road and right of its middle, metres, and its half
/// width with its paint over it): the distance along in steps of `ROAD_ALONG`, the distance aside and
/// the half width in centimetres, and 1, with 2 more on a road that has lines.
fn road_extra(custom: &[f32]) -> [u16; 4] {
    let profile = (custom[3] / 32.0 + 0.001).floor();
    let half = custom[3] - profile * 32.0;
    let cm = |metres: f32| (metres * 100.0).round().clamp(0.0, 65535.0) as u16;
    [(custom[1].rem_euclid(ROAD_AGAIN) / ROAD_ALONG).round() as u16, cm(custom[2] + ROAD_ASIDE), cm(half), if profile > 0.0 { 3 } else { 1 }]
}

/// A tile's roads, car parks, rails and ski tracks as one mesh about its corner: every layer
/// `worldmesh` drapes, each vertex in its layer's colour toned as the ground under it is. The normal's
/// fourth byte holds the layer's place in the order (half its offset, in the low five bits) and how
/// ragged a worn layer's edge is (the two above, an index into `engine::RAGGED`), the colour's
/// alpha how far from a worn or paved layer's middle to its edge the vertex is, and an asphalt
/// vertex has where it is on its road beside them (`road_extra`). The lines on asphalt are
/// triangles over it (`paint_of`). `None` for a tile with none.
fn draped_of(grid: &Grid, corner: [f64; 2], loaded: &Loaded, around: &Around) -> Option<MeshData> {
    let tile = &loaded.tile;
    // What a bridge's deck carries is not on the ground under it.
    let roads: Vec<Road> = tile
        .roads
        .iter()
        .filter(|road| !road.carried)
        .map(|road| Road {
            width: f64::from(road.width) / 100.0,
            kind: road.kind,
            points: road.points.iter().map(metres).collect(),
            lanes: u32::from(road.lanes),
            forward: u32::from(road.forward),
            marks: u32::from(road.marks),
            along: f64::from(road.along) / 100.0,
        })
        .collect();
    let rails: Vec<Rail> = tile.rails.iter().filter(|rail| rail.deck.is_none()).map(|rail| Rail { gauge: f64::from(rail.gauge) / 100.0, kind: rail.kind, points: rail.points.iter().map(metres).collect() }).collect();
    let ski: Vec<SkiTrail> = tile.ski.iter().map(|trail| SkiTrail { width: f64::from(trail.width) / 100.0, points: trail.points.iter().map(metres).collect() }).collect();
    let lots: Vec<Vec<Vec<[f64; 2]>>> = tile.cover.iter().filter(|cover| cover.kind == COVER_ASPHALT).map(|cover| cover.rings.iter().map(|ring| ring.iter().map(metres).collect()).collect()).collect();
    let ground = relief::Ground { x0: corner[0], z0: corner[1], cell: grid.cell, side: grid.side, heights: &loaded.heights };
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for ribbon in ribbons_of(&Draped { roads: &roads, rails: &rails, ski: &ski, lots: &lots, step: RIBBON_STEP }, &ground, Some(around), grid.winter) {
        let first = vertices.len() as u32;
        let linear: [f32; 3] = std::array::from_fn(|k| (((ribbon.color >> (16 - 8 * k)) & 0xff) as f32 / 255.0).powf(2.2));
        let order = (ribbon.offset / 2.0).round().clamp(0.0, 30.0) as i8;
        // A worn layer says how ragged it is in each vertex; the nearest of the steps the engine has.
        let worn = ribbon.custom.as_deref().filter(|_| ribbon.look == LOOK_WORN);
        let ragged = worn.and_then(|custom| custom.get(1)).map_or(0, |&ragged| (0..engine::RAGGED.len()).min_by(|&a, &b| (engine::RAGGED[a] - ragged).abs().total_cmp(&(engine::RAGGED[b] - ragged).abs())).unwrap_or(0) as i8);
        let asphalt = ribbon.custom.as_deref().filter(|_| ribbon.look == LOOK_ASPHALT);
        vertices.extend(local(&ribbon.positions, corner).zip(ribbon.normals.chunks_exact(3)).zip(ribbon.colors.chunks_exact(3)).enumerate().map(|(i, ((position, n), tone))| {
            let [x, y, z, _] = packed_normal(n);
            // Both say first how far from the middle of the surface to its edge the vertex is.
            let inside = worn.or(asphalt).map_or(0, |custom| (custom[i * 4].clamp(0.0, 1.0) * 255.0).round() as u8);
            let extra = asphalt.map_or([0; 4], |custom| road_extra(&custom[i * 4..i * 4 + 4]));
            Vertex { position, normal: [x, y, z, order | ragged << 5], colour: [packed_channel(linear[0] * tone[0]), packed_channel(linear[1] * tone[1]), packed_channel(linear[2] * tone[2]), inside], extra }
        }));
        indices.extend(ribbon.indices.iter().map(|index| first + index));
        if let Some(custom) = ribbon.custom.as_deref().filter(|_| ribbon.look == LOOK_ASPHALT) {
            paint_of(&ribbon, custom, corner, order + 1, &mut vertices, &mut indices);
        }
    }
    if indices.is_empty() {
        return None;
    }
    let (centre, radius) = ball(&vertices);
    Some(MeshData { vertices, indices, centre, radius })
}

/// The surface of a tile's lakes and rivers, about its corner: a quad for each cell of the ground with
/// water over a corner, and one quad for a whole stretch of cells of deep, level water. It is drawn flat (the waves are in its light),
/// so it needs none of the vertices `worldmesh::water` cuts it into for the waves to bend. Each
/// vertex's alpha is how deep the water is under it, as a share of `WATER_DEPTH`.
fn surface_of(grid: &Grid, tile: &Tile, vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    let side = grid.side;
    if tile.water.len() != side * side || tile.ground.len() != side * side {
        return;
    }
    let mut quad = |corners: [(usize, usize, f32, f32); 4]| {
        let first = vertices.len() as u32;
        vertices.extend(corners.map(|(column, row, level, depth)| Vertex {
            position: [(column as f64 * grid.cell) as f32, level, (row as f64 * grid.cell) as f32],
            normal: [0, 127, 0, 0],
            colour: [255, 255, 255, ((depth / WATER_DEPTH).clamp(0.0, 1.0) * 255.0).round() as u8],
            extra: [0; 4],
        }));
        indices.extend([0, 2, 1, 1, 2, 3].map(|k| first + k));
    };
    // Stretches of deep, level cells still growing down the rows: the columns they span and their
    // level, centimetres, to the row they began at.
    let mut growing: HashMap<(usize, usize, i32), usize> = HashMap::new();
    let deep = (WATER_DEPTH * 100.0) as i32;
    for row in 0..side {
        let mut runs: Vec<(usize, usize, i32)> = Vec::new();
        if row + 1 < side {
            for column in 0..side - 1 {
                let at = [row * side + column, row * side + column + 1, (row + 1) * side + column, (row + 1) * side + column + 1];
                let held: Vec<i32> = at.iter().map(|&i| tile.water[i]).filter(|&level| level != NO_WATER).collect();
                if held.is_empty() {
                    continue;
                }
                if held.len() == 4 && held.iter().all(|&level| level == held[0]) && at.iter().all(|&i| held[0] - tile.ground[i] >= deep) {
                    match runs.last_mut() {
                        Some(run) if run.1 == column && run.2 == held[0] => run.1 = column + 1,
                        _ => runs.push((column, column + 1, held[0])),
                    }
                    continue;
                }
                // A corner the water does not reach is at the level of those it does, under the ground.
                let mean = held.iter().sum::<i32>() / held.len() as i32;
                let corner = |k: usize| {
                    let level = if tile.water[at[k]] == NO_WATER { mean } else { tile.water[at[k]] };
                    (column + k % 2, row + k / 2, level as f32 / 100.0, (level - tile.ground[at[k]]) as f32 / 100.0)
                };
                let corners = [corner(0), corner(1), corner(2), corner(3)];
                if corners.iter().any(|c| c.3 > 0.0) {
                    quad(corners);
                }
            }
        }
        // A stretch that does not carry on into this row ends at it.
        growing.retain(|&(from, to, level), &mut began| {
            let carries = runs.contains(&(from, to, level));
            if !carries {
                let y = level as f32 / 100.0;
                quad([(from, began, y, WATER_DEPTH), (to, began, y, WATER_DEPTH), (from, row, y, WATER_DEPTH), (to, row, y, WATER_DEPTH)]);
            }
            carries
        });
        for run in runs {
            growing.entry(run).or_insert(row);
        }
    }
}

/// The length of netting its distance along starts again after, metres: a whole number of the
/// 15 cm between its uprights, so they stand the same after it.
pub const NET_AGAIN: f64 = 600.0;
/// What is added to a net vertex's height over its foot, metres, so that it is never under nought.
pub const NET_UNDER: f64 = 1.0;
/// A game fence's netting, sRGB (`STEEL` in `lines.ts`).
const NETTING: u32 = 0x8c9294;

/// A tile's fences, walls and power lines about its corner, without the pieces in `broken`: first
/// what is solid of them (posts, poles, rails and walls), a colour a vertex as a building's is, and
/// then what is strung between them, for the engine's `Kind::Strung`. A wire's vertex has the way
/// the wire runs as its normal, with the side of the wire it is on and how far it swings in the
/// wind in the fourth (`custom.w` of `worldmesh`'s, in 63rds), and its radius in its colour's alpha
/// as `worldmesh` has it. A net's has in `extra` how far along the fence and how high over its foot
/// it is, centimetres, and 1. Each `None` where there is none.
fn lines_of(grid: &Grid, corner: [f64; 2], loaded: &Loaded, broken: &BTreeSet<u32>) -> [Option<MeshData>; 2] {
    let tile = &loaded.tile;
    let lines: Vec<lines::Line> = tile.lines.iter().map(|line| lines::Line { kind: line.kind, points: line.points.iter().map(metres).collect(), base: line.base.iter().map(|&base| f64::from(base) / 100.0).collect(), end: line.end }).collect();
    let ground = relief::Ground { x0: corner[0], z0: corner[1], cell: grid.cell, side: grid.side, heights: &loaded.heights };
    let Some(made) = lines::line_meshes(&lines, Some(&ground), &broken.iter().copied().collect()) else { return [None, None] };
    let finished = |vertices: Vec<Vertex>, indices: Vec<u32>| {
        let (centre, radius) = ball(&vertices);
        (!indices.is_empty()).then_some(MeshData { vertices, indices, centre, radius })
    };
    let solid = made.solid.and_then(|mesh| {
        let colours = mesh.colors.unwrap_or_default();
        let vertices = local(&mesh.positions, corner)
            .zip(mesh.normals.chunks_exact(3))
            .enumerate()
            .map(|(i, (position, n))| {
                let c = colours.get(i * 3..i * 3 + 3).unwrap_or(&[0.5; 3]);
                Vertex { position, normal: packed_normal(n), colour: [packed_channel(c[0]), packed_channel(c[1]), packed_channel(c[2]), 0], extra: [0; 4] }
            })
            .collect();
        finished(vertices, mesh.indices)
    });
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    if let Some(mesh) = made.wire {
        let (colours, custom) = (mesh.colors.unwrap_or_default(), mesh.custom.unwrap_or_default());
        vertices.extend(local(&mesh.positions, corner).enumerate().map(|(i, position)| {
            let (c, along) = (colours.get(i * 4..i * 4 + 4).unwrap_or(&[0.1, 0.1, 0.1, 0.5]), custom.get(i * 4..i * 4 + 4).unwrap_or(&[1.0, 0.0, 0.0, 1.0]));
            let length = (along[0] * along[0] + along[1] * along[1] + along[2] * along[2]).sqrt().max(1e-6);
            let [x, y, z, _] = packed_normal(&[along[0] / length, along[1] / length, along[2] / length]);
            Vertex { position, normal: [x, y, z, (along[3] * 63.0).round().clamp(-127.0, 127.0) as i8], colour: [packed_channel(c[0]), packed_channel(c[1]), packed_channel(c[2]), (c[3].clamp(0.0, 1.0) * 255.0).round() as u8], extra: [0; 4] }
        }));
        indices.extend(mesh.indices);
    }
    if let Some(mesh) = made.net {
        let first = vertices.len() as u32;
        let uvs = mesh.uvs.unwrap_or_default();
        let steel: [u8; 3] = std::array::from_fn(|k| ((NETTING >> (16 - 8 * k)) & 0xff) as u8);
        vertices.extend(local(&mesh.positions, corner).zip(mesh.normals.chunks_exact(3)).enumerate().map(|(i, (position, n))| {
            let uv = uvs.get(i * 2..i * 2 + 2).unwrap_or(&[0.0; 2]);
            let cm = |metres: f64| (metres * 100.0).round().clamp(0.0, 65535.0) as u16;
            Vertex { position, normal: packed_normal(n), colour: [steel[0], steel[1], steel[2], 255], extra: [cm(f64::from(uv[0]).rem_euclid(NET_AGAIN)), cm(f64::from(uv[1]) + NET_UNDER), 0, 1] }
        }));
        indices.extend(mesh.indices.iter().map(|index| first + index));
    }
    [solid, finished(vertices, indices)]
}

/// A tile's water as one mesh about its corner: the lakes' and rivers' surface and the streams, each
/// vertex facing up with how deep the water is under it in its alpha, as a share of `WATER_DEPTH`.
/// `None` for a tile with none, and where a winter world's water is frozen over.
fn water_of(grid: &Grid, corner: [f64; 2], loaded: &Loaded, around: &Around) -> Option<MeshData> {
    if grid.winter && !grid.open_water {
        return None;
    }
    let tile = &loaded.tile;
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    surface_of(grid, tile, &mut vertices, &mut indices);
    let streams: Vec<Stream> = tile.streams.iter().map(|stream| Stream { width: f64::from(stream.width) / 100.0, points: stream.points.iter().map(metres).collect() }).collect();
    let ground = relief::Ground { x0: corner[0], z0: corner[1], cell: grid.cell, side: grid.side, heights: &loaded.heights };
    if let Some(mesh) = (!streams.is_empty()).then(|| stream_mesh(&streams, &ground, Some(around))).flatten() {
        let first = vertices.len() as u32;
        vertices.extend(local(&mesh.positions, corner).zip(mesh.custom.chunks_exact(4)).map(|(position, custom)| Vertex { position, normal: [0, 127, 0, 0], colour: [255, 255, 255, ((custom[0] / WATER_DEPTH).clamp(0.0, 1.0) * 255.0).round() as u8], extra: [0; 4] }));
        indices.extend(mesh.indices.iter().map(|index| first + index));
    }
    if indices.is_empty() {
        return None;
    }
    let (centre, radius) = ball(&vertices);
    Some(MeshData { vertices, indices, centre, radius })
}

/// A hash of a tree's place to 0..1, two of them: every run stands the same tree the same way.
fn tree_chance(x: i32, z: i32) -> [f32; 2] {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (z as u32).wrapping_mul(0xd816_3841);
    h = (h ^ (h >> 13)).wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    [(h & 0xffff) as f32 / 65536.0, (h >> 16) as f32 / 65536.0]
}

/// A tile's trees and rocks in groves: those of one shape in one `GROVE` square of the tile, each
/// turned about its trunk and tinted by its place.
/// A tree in `felled` is left out while it lies as a log, and stands small while it grows back.
fn groves_of(corner: [f64; 2], tile: &Tile, felled: &BTreeMap<u32, u8>) -> Vec<(u8, Vec<engine::Tree>)> {
    let mut groves: HashMap<(u8, i32, i32), Vec<engine::Tree>> = HashMap::new();
    for (index, tree) in tile.trees.iter().enumerate() {
        let grown = match felled.get(&(index as u32)) {
            None | Some(&GROWN_WHOLE) => 1.0,
            Some(&GROWN_YOUNG) => TREE_YOUNG_SCALE,
            Some(&GROWN_SAPLING) => TREE_SAPLING_SCALE,
            Some(_) => continue,
        };
        let [x, z] = metres(&[tree.x, tree.z]);
        let square = |v: f64, from: f64| ((v - from) / GROVE).floor() as i32;
        let [turn, tint] = tree_chance(tree.x, tree.z);
        let (sin, cos) = (turn * std::f32::consts::TAU).sin_cos();
        // A rock is one of its kind's carvings, and sits a little into the ground or proud of it.
        let [carving, sink] = tree_chance(tree.z, tree.x);
        let rock = matches!(tree.kind, TREE_ROCK_BOULDER | TREE_ROCK_SLAB);
        let sunk = if rock { (sink - 0.3) * 0.15 * tree.height as f32 / 100.0 } else { 0.0 };
        groves.entry((crate::trees::shape_of(tree.kind, carving), square(x, corner[0]), square(z, corner[1]))).or_default().push(engine::Tree {
            position: [x as f32, tree.base as f32 / 100.0 - sunk, z as f32],
            turn_cos: cos,
            crown: tree.crown as f32 / 100.0 * grown,
            height: tree.height as f32 / 100.0 * grown,
            tint: tint * 2.0 - 1.0,
            turn_sin: sin,
        });
    }
    let mut groves: Vec<_> = groves.into_iter().collect();
    groves.sort_by_key(|&(key, _)| key);
    groves.into_iter().map(|((kind, _, _), trees)| (kind, trees)).collect()
}

/// The worker: reads tiles, keeps those round the one it is working on, and makes what is asked.
struct Worker {
    grid: Grid,
    refs: HashMap<(u16, u16), TileRef>,
    source: Source,
    held: HashMap<(u16, u16), Arc<Loaded>>,
    /// The buildings blasts have cut into, by tile and index, each as its holes are cut into it;
    /// `None` for one that cannot be cut.
    hurts: HashMap<(u16, u16, u32), Option<Hurt>>,
}

impl Worker {
    /// The tile `key`, read and decoded, or `None` where the world has none.
    fn load(&mut self, key: (u16, u16)) -> Result<Option<Arc<Loaded>>> {
        if let Some(held) = self.held.get(&key) {
            return Ok(Some(held.clone()));
        }
        let Some(tile_ref) = self.refs.get(&key) else { return Ok(None) };
        let bytes = (self.source)(&tile_ref.path())?;
        let tile: Tile = rmp_decode(&bytes).with_context(|| format!("decoding {}", tile_ref.path()))?;
        let count = self.grid.side * self.grid.side;
        let heights = if tile.ground.len() == count { tile.ground.iter().map(|&h| h as f32 / 100.0).collect() } else { vec![0.0; count] };
        let loaded = Arc::new(Loaded { tile: Arc::new(tile), heights });
        self.held.insert(key, loaded.clone());
        Ok(Some(loaded))
    }

    fn make(&mut self, job: Job) -> Result<Prepared> {
        let key = (job.tile.col, job.tile.row);
        let grid = self.grid;
        // Tiles far from this one are dropped: the player has moved on.
        self.held.retain(|&(col, row), _| col.abs_diff(key.0) <= 6 && row.abs_diff(key.1) <= 6);
        self.hurts.retain(|&(col, row, _), _| col.abs_diff(key.0) <= 6 && row.abs_diff(key.1) <= 6);
        let loaded = self.load(key)?.context("a tile the manifest does not list")?;
        let corner = grid.corner(key.0, key.1);
        // Where craters have been, the tile is made from its ground as they left it.
        let loaded = match job.dents.ground(key.0, key.1, &grid.patch(key.0, key.1), &loaded.tile.ground, (CRATER_MAX_DEPTH * 100.0) as i32) {
            Some(dug) => Arc::new(Loaded { tile: loaded.tile.clone(), heights: dug.iter().map(|&h| h as f32 / 100.0).collect() }),
            None => loaded,
        };
        let terrain = job.level.map(|level| (level, terrain_of(&grid, corner, &loaded.heights, level)));
        // The ground's tone and what lies on it look past the tile's edge, into the tiles round it.
        let mut round = Vec::new();
        if job.ground || job.ribbons || job.water {
            for (dc, dr) in (-1i32..=1).flat_map(|dc| (-1i32..=1).map(move |dr| (dc, dr))) {
                let (Ok(col), Ok(row)) = (u16::try_from(i32::from(key.0) + dc), u16::try_from(i32::from(key.1) + dr)) else { continue };
                if let Some(neighbour) = self.load((col, row))? {
                    round.push(((col, row), neighbour));
                }
            }
        }
        let grounds = round
            .iter()
            .map(|((col, row), neighbour)| {
                let [x0, z0] = grid.corner(*col, *row);
                ((i64::from(*col), i64::from(*row)), relief::Ground { x0, z0, cell: grid.cell, side: grid.side, heights: &neighbour.heights })
            })
            .collect();
        let around = Around { half_extent: grid.half, tile_size: grid.size, grounds };
        let ground = job.ground.then(|| ground_of(&grid, corner, &loaded, &around, &job.dents.scars(key.0, key.1, &grid.patch(key.0, key.1))));
        let ribbons = job.ribbons.then(|| draped_of(&grid, corner, &loaded, &around));
        let water = job.water.then(|| water_of(&grid, corner, &loaded, &around));
        // The salt the browser picks a tile's colours with (`tileSalt`), so both clients paint a house alike.
        let salt = i32::from(key.0) * 31 + i32::from(key.1) * 17;
        let damage = &job.damage;
        let houses = (job.shells || job.whole || !job.hurt.is_empty()).then(|| Houses::of(&loaded.tile));
        let shells = houses.as_ref().filter(|_| job.shells).map(|houses| houses.shells(corner, salt, &damage.razed, grid.winter));
        // A building with holes in it is drawn by itself, so the tile's mesh is made without it.
        if let Some(houses) = &houses {
            for &index in damage.carved.keys() {
                self.hurts.entry((key.0, key.1, index)).or_insert_with(|| houses.hurt(&loaded.tile, index as usize));
            }
        }
        let apart = |index: u32| damage.razed.contains(&index) || (damage.carved.contains_key(&index) && self.hurts.get(&(key.0, key.1, index)).is_some_and(Option::is_some));
        let whole = houses.as_ref().filter(|_| job.whole).map(|houses| {
            let gone: Vec<bool> = (0..houses.buildings.len() as u32).map(apart).collect();
            houses.whole(corner, salt, &gone, grid.winter)
        });
        let hurt = houses.as_ref().map_or_else(Vec::new, |houses| {
            let drawn = |index: u32| {
                let removed = damage.carved.get(&index).filter(|_| !damage.razed.contains(&index))?;
                let hurt = self.hurts.get(&(key.0, key.1, index))?.as_ref()?;
                houses.fractured(hurt, index as usize, removed, corner, salt, grid.winter)
            };
            job.hurt.iter().map(|&index| (index, drawn(index))).collect()
        });
        let trees = job.trees.then(|| groves_of(corner, &loaded.tile, &damage.felled));
        let lines = job.lines.then(|| lines_of(&grid, corner, &loaded, &damage.broken));
        Ok(Prepared { key, terrain, ground, shells, whole, ribbons, water, trees, hurt, lines })
    }
}

/// Decodes a tile file.
fn rmp_decode(bytes: &[u8]) -> Result<Tile> {
    Ok(Tile::decode(bytes)?)
}

/// A tile as it is drawn now.
#[derive(Default)]
struct Drawn {
    terrain: Option<(usize, MeshId)>,
    layer: Option<u32>,
    /// The buildings as shells and whole; `Some(None)` for a tile whose buildings were made and came
    /// to nothing. The shells always cast the shadows, and are seen while the whole ones are not there.
    shells: Option<Option<MeshId>>,
    whole: Option<Option<MeshId>>,
    /// The glass of the whole buildings' windows.
    glass: Option<MeshId>,
    /// What is draped on its ground, and its water, likewise.
    ribbons: Option<Option<MeshId>>,
    water: Option<Option<MeshId>>,
    trees: Option<Vec<GroveId>>,
    /// The buildings with holes in them, each drawn by itself beside the whole ones.
    hurt: HashMap<u32, MeshId>,
    /// Its fences, walls and power lines: the solid of them, and their wires and netting.
    lines: Option<[Option<MeshId>; 2]>,
    /// What has been hit since it was drawn, and is to be made again.
    stale: Stale,
}

/// What of a drawn tile no longer shows what is gone from it.
#[derive(Default)]
struct Stale {
    /// Its ground has moved: its terrain and what is draped on it.
    ground: bool,
    trees: bool,
    shells: bool,
    whole: bool,
    /// A piece of a fence or a wall has broken.
    lines: bool,
    /// The buildings whose holes have grown.
    hurt: BTreeSet<u32>,
}

/// Keeps the tiles round the player in the engine.
pub struct Streamer {
    pub grid: Grid,
    tiles: Vec<TileRef>,
    jobs: Sender<Job>,
    done: Receiver<Result<Prepared>>,
    asked: HashSet<(u16, u16)>,
    drawn: HashMap<(u16, u16), Drawn>,
    /// What the server has said is gone, by tile.
    damage: HashMap<(u16, u16), Arc<Damage>>,
    /// What craters have done to the ground.
    dents: Arc<Dents>,
}

impl Streamer {
    /// Starts the worker for the world `manifest` describes, its files read through `source`.
    pub fn new(manifest: &Manifest, source: Source) -> Self {
        let grid = Grid::of(manifest);
        let (jobs, asked) = channel::<Job>();
        let (finished, done) = channel();
        let mut worker = Worker { grid, refs: manifest.tiles.iter().map(|t| ((t.col, t.row), *t)).collect(), source, held: HashMap::new(), hurts: HashMap::new() };
        std::thread::Builder::new()
            .name("tiles".into())
            .spawn(move || {
                for job in asked {
                    if finished.send(worker.make(job)).is_err() {
                        break;
                    }
                }
            })
            .expect("a thread for the tiles");
        Self { grid, tiles: manifest.tiles.clone(), jobs, done, asked: HashSet::new(), drawn: HashMap::new(), damage: HashMap::new(), dents: Arc::default() }
    }

    /// What is gone from tile `(col, row)`, to be changed, and what is drawn of the tile, to be marked.
    fn hit(&mut self, col: u16, row: u16) -> (&mut Damage, Option<&mut Stale>) {
        (Arc::make_mut(self.damage.entry((col, row)).or_default()), self.drawn.get_mut(&(col, row)).map(|drawn| &mut drawn.stale))
    }

    /// Tree `index` of tile `(col, row)` has been felled, or has grown back to `stage` (`GROWN_*`):
    /// it is drawn so from the next time the worker has made the tile's trees.
    pub fn fell(&mut self, col: u16, row: u16, index: u32, stage: u8) {
        let (damage, stale) = self.hit(col, row);
        if stage == GROWN_WHOLE {
            damage.felled.remove(&index);
        } else {
            damage.felled.insert(index, stage);
        }
        if let Some(stale) = stale {
            stale.trees = true;
        }
    }

    /// Piece `index` (`shared::world::line_piece_index`) of the fences and walls of tile
    /// `(col, row)` is broken, or stands again: the tile's lines are made again without it or with it.
    pub fn broke(&mut self, col: u16, row: u16, index: u32, broken: bool) {
        let (damage, stale) = self.hit(col, row);
        let changed = if broken { damage.broken.insert(index) } else { damage.broken.remove(&index) };
        if let Some(stale) = stale.filter(|_| changed) {
            stale.lines = true;
        }
    }

    /// Building `index` of tile `(col, row)` has come down: it is no longer drawn.
    pub fn raze(&mut self, col: u16, row: u16, index: u32) {
        let (damage, stale) = self.hit(col, row);
        damage.razed.insert(index);
        if let Some(stale) = stale {
            stale.shells = true;
            stale.whole = true;
        }
    }

    /// A blast took `cells` out of building `index` of tile `(col, row)`, on top of those already
    /// gone: it is drawn with the holes they leave.
    pub fn carve(&mut self, col: u16, row: u16, index: u32, cells: impl IntoIterator<Item = u32>) {
        let (damage, stale) = self.hit(col, row);
        let first = !damage.carved.contains_key(&index);
        damage.carved.entry(index).or_default().extend(cells);
        if let Some(stale) = stale {
            // The first hole takes the building out of the tile's own mesh.
            stale.whole |= first;
            stale.hurt.insert(index);
        }
    }

    /// A blast has just dug `bowl` into the ground: the tiles it reaches are drawn with it.
    pub fn crater(&mut self, bowl: Bowl) {
        Arc::make_mut(&mut self.dents).crater(bowl);
        let grid = self.grid;
        for (&(col, row), drawn) in &mut self.drawn {
            drawn.stale.ground |= grid.patch(col, row).reached_by(&bowl);
        }
    }

    /// Tile `(col, row)`'s ground as craters left it before this session: `runs` is its difference
    /// from its file (`DugTile`).
    pub fn dug(&mut self, col: u16, row: u16, runs: Vec<i32>) {
        Arc::make_mut(&mut self.dents).dug(col, row, runs);
        if let Some(drawn) = self.drawn.get_mut(&(col, row)) {
            drawn.stale.ground = true;
        }
    }

    /// Tile `(col, row)`'s craters have healed: its ground is its file's again.
    pub fn healed(&mut self, col: u16, row: u16) {
        Arc::make_mut(&mut self.dents).healed(col, row);
        if let Some(drawn) = self.drawn.get_mut(&(col, row)) {
            drawn.stale.ground = true;
        }
    }

    /// Forgets everything said to be gone, for a new session whose server will say it all again.
    pub fn forget(&mut self) {
        if !self.dents.is_empty() {
            self.dents = Arc::default();
            for drawn in self.drawn.values_mut() {
                drawn.stale.ground = true;
            }
        }
        for (key, damage) in self.damage.drain() {
            if let Some(drawn) = self.drawn.get_mut(&key) {
                drawn.stale = Stale { ground: drawn.stale.ground, trees: !damage.felled.is_empty(), shells: !damage.razed.is_empty(), whole: !damage.razed.is_empty() || !damage.carved.is_empty(), lines: !damage.broken.is_empty(), hurt: BTreeSet::new() };
            }
        }
    }

    /// The tiles the worker is making now.
    pub fn pending(&self) -> usize {
        self.asked.len()
    }

    /// The tiles drawn now.
    pub fn drawn(&self) -> usize {
        self.drawn.len()
    }

    /// Call once a frame with where the player is, metres: copies what the worker finished into the
    /// engine, drops what is too far away, and asks for the nearest tiles still missing. Returns
    /// whether everything wanted here is drawn.
    ///
    /// # Errors
    ///
    /// Fails if a tile could not be read or the engine has no room for it.
    pub fn update(&mut self, engine: &mut Engine, x: f64, z: f64) -> Result<bool> {
        for _ in 0..TAKEN {
            let Ok(prepared) = self.done.try_recv() else { break };
            let prepared = prepared?;
            self.asked.remove(&prepared.key);
            self.take(engine, prepared)?;
        }

        // What is too far away now.
        let grid = self.grid;
        self.drawn.retain(|&(col, row), tile| {
            let distance = grid.distance(col, row, x, z);
            if distance > WHOLE_RADIUS + KEEP
                && let Some(whole) = tile.whole.take().flatten()
            {
                engine.remove(whole);
                if let Some(glass) = tile.glass.take() {
                    engine.remove(glass);
                }
                for (_, hurt) in tile.hurt.drain() {
                    engine.remove(hurt);
                }
                if let Some(Some(shells)) = tile.shells {
                    engine.set_role(shells, Role::BOTH);
                }
            }
            if distance > BUILDINGS_RADIUS + KEEP
                && let Some(Some(shells)) = tile.shells.take()
            {
                engine.remove(shells);
            }
            if distance > RIBBONS_RADIUS + KEEP
                && let Some(Some(ribbons)) = tile.ribbons.take()
            {
                engine.remove(ribbons);
            }
            if distance > WATER_RADIUS + KEEP
                && let Some(Some(water)) = tile.water.take()
            {
                engine.remove(water);
            }
            if distance > TREES_RADIUS + KEEP {
                for grove in tile.trees.take().into_iter().flatten() {
                    engine.remove_grove(grove);
                }
            }
            if distance > LINES_RADIUS + KEEP {
                for mesh in tile.lines.take().into_iter().flatten().flatten() {
                    engine.remove(mesh);
                }
            }
            if distance <= TERRAIN_RADIUS + KEEP {
                return true;
            }
            for mesh in tile.terrain.take().map(|(_, mesh)| mesh).into_iter().chain(tile.shells.take().flatten()).chain(tile.whole.take().flatten()).chain(tile.glass.take()).chain(tile.ribbons.take().flatten()).chain(tile.water.take().flatten()).chain(tile.hurt.drain().map(|(_, hurt)| hurt)) {
                engine.remove(mesh);
            }
            if let Some(layer) = tile.layer.take() {
                engine.remove_ground(layer);
            }
            false
        });

        // What is missing, nearest first.
        let mut missing: Vec<(f64, Job)> = Vec::new();
        for tile in &self.tiles {
            let key = (tile.col, tile.row);
            let distance = grid.distance(tile.col, tile.row, x, z);
            if distance > TERRAIN_RADIUS || self.asked.contains(&key) {
                continue;
            }
            let drawn = self.drawn.get(&key);
            let level = LEVELS.iter().position(|&within| distance < within).unwrap_or(LEVELS.len());
            let level = match drawn.and_then(|d| d.terrain) {
                None => Some(level),
                // Finer at once; coarser only once it is well past the line.
                Some((now, _)) if level < now => Some(level),
                Some((now, _)) if level > now && distance > LEVELS[now] + KEEP => Some(level),
                // As fine as it is, from the ground a crater has moved.
                Some((now, _)) if drawn.is_some_and(|d| d.stale.ground) => Some(now),
                Some(_) => None,
            };
            let ground = drawn.is_none_or(|d| d.layer.is_none() || d.stale.ground);
            let shells = distance < BUILDINGS_RADIUS && drawn.is_none_or(|d| d.shells.is_none() || d.stale.shells);
            let whole = distance < WHOLE_RADIUS && drawn.is_none_or(|d| d.whole.is_none() || d.stale.whole);
            let ribbons = distance < RIBBONS_RADIUS && drawn.is_none_or(|d| d.ribbons.is_none() || d.stale.ground);
            let water = distance < WATER_RADIUS && drawn.is_none_or(|d| d.water.is_none());
            let trees = distance < TREES_RADIUS && drawn.is_none_or(|d| d.trees.is_none() || d.stale.trees);
            let lines = distance < LINES_RADIUS && drawn.is_none_or(|d| d.lines.is_none() || d.stale.lines);
            // Made with the whole buildings, every building with holes; after that, those hit again.
            let damage = self.damage.get(&key).cloned().unwrap_or_default();
            let hurt: Vec<u32> = match drawn {
                _ if whole => damage.carved.keys().copied().collect(),
                Some(d) if d.whole.is_some() => d.stale.hurt.iter().copied().collect(),
                _ => Vec::new(),
            };
            if level.is_some() || ground || shells || whole || ribbons || water || trees || lines || !hurt.is_empty() {
                missing.push((distance, Job { tile: *tile, level, ground, shells, whole, ribbons, water, trees, lines, hurt, damage, dents: self.dents.clone() }));
            }
        }
        missing.sort_by(|a, b| a.0.total_cmp(&b.0));
        let settled = missing.is_empty() && self.asked.is_empty();
        for (_, job) in missing {
            if self.asked.len() >= ASKED {
                break;
            }
            self.asked.insert((job.tile.col, job.tile.row));
            // What the job makes is made with everything gone so far.
            if let Some(drawn) = self.drawn.get_mut(&(job.tile.col, job.tile.row)) {
                drawn.stale.ground &= job.level.is_none();
                drawn.stale.trees &= !job.trees;
                drawn.stale.shells &= !job.shells;
                drawn.stale.whole &= !job.whole;
                drawn.stale.hurt.retain(|index| !job.hurt.contains(index));
            }
            self.jobs.send(job).ok().context("the tile worker has gone")?;
        }
        Ok(settled)
    }

    /// Puts what the worker made of a tile into the engine, in place of what was drawn of it.
    fn take(&mut self, engine: &mut Engine, prepared: Prepared) -> Result<()> {
        let [x0, z0] = self.grid.corner(prepared.key.0, prepared.key.1);
        let origin = [x0, 0.0, z0];
        let tile = self.drawn.entry(prepared.key).or_default();
        // A layer is laid anew only with the terrain that is drawn with it.
        if let Some(texels) = prepared.ground
            && (tile.layer.is_none() || prepared.terrain.is_some())
        {
            if let Some(old) = tile.layer.take() {
                engine.remove_ground(old);
            }
            tile.layer = Some(engine.add_ground(&texels)?);
        }
        if let (Some((level, mesh)), Some(layer)) = (prepared.terrain, tile.layer) {
            if let Some((_, old)) = tile.terrain.take() {
                engine.remove(old);
            }
            tile.terrain = Some((level, engine.add(Kind::Terrain { layer }, Role::BOTH, &mesh, origin)?));
        }
        if let Some(shells) = prepared.shells {
            if let Some(Some(old)) = tile.shells.take() {
                engine.remove(old);
            }
            let role = if matches!(tile.whole, Some(Some(_))) { Role::SHADOW } else { Role::BOTH };
            tile.shells = Some(match shells {
                Some(mesh) => Some(engine.add(Kind::Buildings, role, &mesh, origin)?),
                None => None,
            });
        }
        if let Some(whole) = prepared.whole {
            for old in tile.whole.take().flatten().into_iter().chain(tile.glass.take()).chain(tile.hurt.drain().map(|(_, hurt)| hurt)) {
                engine.remove(old);
            }
            tile.whole = Some(match whole {
                Some((mesh, glass)) => {
                    if let Some(glass) = glass {
                        tile.glass = Some(engine.add(Kind::Glass, Role::EYES, &glass, origin)?);
                    }
                    Some(engine.add(Kind::Buildings, Role::EYES, &mesh, origin)?)
                }
                None => None,
            });
            if let (Some(Some(_)), Some(Some(shells))) = (tile.whole, tile.shells) {
                engine.set_role(shells, Role::SHADOW);
            }
        }
        // A building's holes are drawn only beside the whole buildings it was taken out of.
        for (index, mesh) in prepared.hurt {
            if let Some(old) = tile.hurt.remove(&index) {
                engine.remove(old);
            }
            if let (Some(mesh), Some(_)) = (mesh, tile.whole) {
                tile.hurt.insert(index, engine.add(Kind::Buildings, Role::EYES, &mesh, origin)?);
            }
        }
        if let Some(groves) = prepared.trees {
            for grove in tile.trees.take().into_iter().flatten() {
                engine.remove_grove(grove);
            }
            let mut held = Vec::new();
            for (kind, trees) in groves {
                held.extend(engine.add_grove(kind, &trees)?);
            }
            tile.trees = Some(held);
        }
        if let Some(made) = prepared.lines {
            for mesh in tile.lines.take().into_iter().flatten().flatten() {
                engine.remove(mesh);
            }
            let [solid, strung] = made;
            // What is solid of them is drawn as a building with no pattern on it.
            let solid = solid.map(|mesh| engine.add(Kind::Buildings, Role::EYES, &mesh, origin)).transpose()?;
            let strung = strung.map(|mesh| engine.add(Kind::Strung, Role::EYES, &mesh, origin)).transpose()?;
            tile.lines = Some([solid, strung]);
        }
        for (made, held, kind) in [(prepared.ribbons, &mut tile.ribbons, Kind::Ribbons), (prepared.water, &mut tile.water, Kind::Water)] {
            if let Some(made) = made {
                if let Some(Some(old)) = held.take() {
                    engine.remove(old);
                }
                *held = Some(match made {
                    Some(mesh) => Some(engine.add(kind, Role::EYES, &mesh, origin)?),
                    None => None,
                });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_asphalt_vertex_carries_where_it_is_on_its_road_its_half_width_and_whether_it_has_lines() {
        // 40 m along, 1.5 m left of the middle, of a road 3.5 m to each side with a paint profile.
        assert_eq!(road_extra(&[0.4, 40.0, -1.5, 3.5 + 32.0 * 9.0]), [400, 29850, 350, 3]);
        // A car park has no lines, and a long road's distance starts again after `ROAD_AGAIN`.
        assert_eq!(road_extra(&[0.0, ROAD_AGAIN + 11.0, 0.0, 6.0]), [110, 30000, 600, 1]);
    }

    #[test]
    fn a_buildings_vertex_carries_its_pattern_seed_plinth_and_how_far_it_is_over_the_foot_and_from_the_walls_ends() {
        // Upright boards (1) with white corner boards (16 times 1), seed 4660 of 65535, the foot
        // of the walls at 41.4 m and a plinth of 0.5 m; the vertex 2.5 m over the foot.
        let v = walled([3.0, 43.9, -2.0], [0, 0, 127, 0], &[1.0, 0.5, 0.0], &[17.0, 4660.0 / 65535.0, 41.4, 0.5], &[0.0, 7.25]);
        assert_eq!((v.position, &v.normal[..3]), ([3.0, 43.9, -2.0], &[0i8, 0, 127][..]));
        assert_eq!(v.normal[3], 17, "the pattern and its corner boards");
        assert_eq!(v.colour[3], 25, "the plinth in steps of 2 cm");
        assert_eq!(v.extra, [4660, 1250, 0, 725], "the seed, then centimetres: over the foot with 10 m more, and to each end");
        // One under the foot still says how far, and a plain face says nothing.
        assert_eq!(walled([0.0, 40.4, 0.0], [0; 4], &[0.0; 3], &[17.0, 0.0, 41.4, 0.5], &[0.0, 0.0]).extra[1], 900);
        let plain = walled([0.0, 5.0, 0.0], [0; 4], &[0.0; 3], &[0.0; 4], &[0.0; 2]);
        assert_eq!((plain.normal[3], plain.colour[3], plain.extra[0]), (0, 0, 0));
    }

    /// A tile of the fixture world, its buildings, and the first of them a blast can cut holes in.
    fn cut_house() -> (Tile, Houses, usize) {
        for name in ["0_0", "0_1"] {
            let bytes = std::fs::read(format!("{}/../../fixtures/world/tiles/{name}.msgpack", env!("CARGO_MANIFEST_DIR"))).expect("the fixture world's tile");
            let tile = Tile::decode(&bytes).expect("a tile");
            let houses = Houses::of(&tile);
            if let Some(index) = (0..tile.buildings.len()).find(|&index| houses.hurt(&tile, index).is_some()) {
                return (tile, houses, index);
            }
        }
        panic!("the fixture world has no building that can be cut");
    }

    #[test]
    fn a_blasted_building_is_drawn_with_a_hole_where_its_cells_went_and_left_out_of_the_tiles_own_mesh() {
        let (tile, houses, index) = cut_house();
        let hurt = houses.hurt(&tile, index).unwrap();
        let shell = shared::carve::Shell::from_cells(&tile.buildings[index].cells).unwrap();
        // A blast in the middle of one of its cells.
        let struck = shell.solid_cells()[shell.solid_count() / 2];
        let at = shell.centre(struck);
        let mut removed = shell.untouched();
        let cut = shell.blast(&mut removed, at, 150);
        assert!(!cut.is_empty());
        let gone: BTreeSet<u32> = (0..removed.len() as u32).filter(|&cell| removed[cell as usize]).collect();
        let whole = houses.fractured(&hurt, index, &BTreeSet::new(), [0.0, 0.0], 0, false).unwrap();
        let holed = houses.fractured(&hurt, index, &gone, [0.0, 0.0], 0, false).unwrap();
        // Nothing is drawn in the middle of the cell the blast landed in, where the whole building has its wall.
        let near = |mesh: &MeshData| {
            mesh.vertices.chunks_exact(3).filter(|corners| {
                let middle: [f32; 3] = std::array::from_fn(|k| (corners[0].position[k] + corners[1].position[k] + corners[2].position[k]) / 3.0);
                (0..3).all(|k| (middle[k] - at[k] as f32 / 100.0).abs() < 0.3)
            }).count()
        };
        assert_eq!(near(&holed), 0);
        assert_ne!(holed.vertices.len(), whole.vertices.len());
        // The tile's own mesh loses the building.
        let mut apart = vec![false; tile.buildings.len()];
        let (all, _) = houses.whole([0.0, 0.0], 0, &apart, false).unwrap();
        apart[index] = true;
        let rest = houses.whole([0.0, 0.0], 0, &apart, false).map_or(0, |(mesh, _)| mesh.vertices.len());
        assert!(rest < all.vertices.len());
        let shells = |razed: &BTreeSet<u32>| houses.shells([0.0, 0.0], 0, razed, false).map_or(0, |mesh| mesh.vertices.len());
        assert!(shells(&BTreeSet::from([index as u32])) < shells(&BTreeSet::new()));
    }

    #[test]
    fn a_felled_tree_is_not_drawn_and_one_growing_back_stands_small() {
        let (tile, _, _) = cut_house();
        let count = |felled: &BTreeMap<u32, u8>| groves_of([0.0, 0.0], &tile, felled).iter().map(|(_, trees)| trees.len()).sum::<usize>();
        let heights = |felled: &BTreeMap<u32, u8>| groves_of([0.0, 0.0], &tile, felled).iter().flat_map(|(_, trees)| trees.iter().map(|tree| tree.height)).sum::<f32>();
        assert!(count(&BTreeMap::new()) > 0, "the fixture tile has trees");
        assert_eq!(count(&BTreeMap::from([(0, shared::consts::GROWN_LOG)])), count(&BTreeMap::new()) - 1);
        assert_eq!(count(&BTreeMap::from([(0, GROWN_YOUNG)])), count(&BTreeMap::new()));
        assert!(heights(&BTreeMap::from([(0, GROWN_YOUNG)])) < heights(&BTreeMap::new()));
    }

    /// A grid of 9 samples a side, 4 m apart.
    fn grid() -> Grid {
        Grid { half: 16.0, size: 32.0, cell: 4.0, side: 9, winter: false, open_water: false }
    }

    /// The surface of a tile whose ground is `bed(column, row)` and water `level(column, row)`, centimetres.
    fn surface(bed: impl Fn(usize, usize) -> i32, level: impl Fn(usize, usize) -> i32) -> (Vec<Vertex>, Vec<u32>) {
        let each = |f: &dyn Fn(usize, usize) -> i32| (0..81).map(|i| f(i % 9, i / 9)).collect::<Vec<i32>>();
        let tile = Tile { ground: each(&bed), water: each(&level), ..Tile::default() };
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        surface_of(&grid(), &tile, &mut vertices, &mut indices);
        (vertices, indices)
    }

    #[test]
    fn a_tile_of_deep_level_water_is_one_quad_over_all_of_it() {
        let (vertices, indices) = surface(|_, _| -500, |_, _| 100);
        assert_eq!((vertices.len(), indices.len()), (4, 6));
        let spans = |k: usize| (vertices.iter().map(|v| v.position[k]).fold(f32::MAX, f32::min), vertices.iter().map(|v| v.position[k]).fold(f32::MIN, f32::max));
        assert_eq!((spans(0), spans(1), spans(2)), ((0.0, 32.0), (1.0, 1.0), (0.0, 32.0)));
        assert!(vertices.iter().all(|v| v.colour[3] == 255));
    }

    #[test]
    fn a_shore_is_a_quad_a_cell_and_thins_to_nothing_where_the_ground_is_over_the_water() {
        // The bed falls from 1 m over the water at the first column to 7 m under it at the last.
        let (vertices, indices) = surface(|column, _| 100 - column as i32 * 100, |column, _| if column == 0 { NO_WATER } else { 0 });
        // The first column of cells is dry and the next two shallow, a quad each a row; the 5 beyond
        // are one deep stretch.
        assert_eq!(indices.len() / 6, 2 * 8 + 1);
        let alpha_at = |x: f32| vertices.iter().find(|v| v.position[0] == x).map(|v| v.colour[3]);
        assert_eq!((alpha_at(0.0), alpha_at(4.0), alpha_at(8.0), alpha_at(12.0)), (None, Some(0), Some(128), Some(255)));
        assert!(vertices.iter().all(|v| v.position[1] == 0.0));
    }

    #[test]
    fn a_fence_is_posts_with_strands_between_them_and_a_broken_piece_takes_its_strands_with_it() {
        let grid = Grid { half: 512.0, size: 64.0, cell: 2.0, side: 33, winter: false, open_water: false };
        let fence = shared::world::Line { kind: shared::world::LINE_FENCE, points: vec![[1000, 1000], [1300, 1000], [1600, 1000]], base: vec![0; 3], end: true };
        let loaded = Loaded { tile: Arc::new(Tile { lines: vec![fence], ..Tile::default() }), heights: vec![0.0; 33 * 33] };
        let [solid, strung] = lines_of(&grid, [0.0, 0.0], &loaded, &BTreeSet::new());
        let (solid, strung) = (solid.expect("its posts"), strung.expect("its strands"));
        // The posts are drawn as a building with no pattern is; a strand's vertex says which side
        // of the wire it is on, and none of it is netting.
        assert!(solid.vertices.iter().all(|v| v.normal[3] == 0 && v.extra == [0; 4]));
        assert!(strung.vertices.iter().all(|v| v.normal[3].abs() >= 63 && v.extra[3] == 0));
        assert!(strung.vertices.iter().any(|v| v.normal[3] > 0) && strung.vertices.iter().any(|v| v.normal[3] < 0));
        let broken = BTreeSet::from([shared::world::line_piece_index(0, 0)]);
        let [_, left] = lines_of(&grid, [0.0, 0.0], &loaded, &broken);
        assert_eq!(left.expect("the other piece's strands").indices.len() * 2, strung.indices.len());
    }

    /// A stretch of road 8 m wide and 30 m long as one polygon, its `at` the same as its place.
    fn stretch() -> Vec<Cut> {
        [[-4.0, 0.0], [4.0, 0.0], [4.0, 30.0], [-4.0, 30.0]].map(|[x, z]| Cut { position: [x, 0.0, z], at: [x, z] }).to_vec()
    }

    #[test]
    fn cutting_a_road_keeps_the_side_asked_for_with_new_corners_on_the_line() {
        let right = cut(&stretch(), 0, 1.0, true);
        let xs: Vec<f32> = right.iter().map(|c| c.position[0]).collect();
        assert_eq!(right.len(), 4);
        assert!(xs.iter().all(|&x| (1.0..=4.0).contains(&x)), "{xs:?}");
        assert!(cut(&stretch(), 1, 40.0, true).is_empty());
        assert_eq!(cut(&stretch(), 1, 40.0, false), stretch());
    }

    #[test]
    fn a_two_way_road_has_its_edge_lines_and_a_broken_line_down_its_middle() {
        // Edge lines and a centre line, two lanes, one of them forward.
        let lines = painted_lines(1 | 8 | 2 << 7 | 1 << 10, 4.0);
        assert_eq!(lines, [(3.65, 0.1, Some((3.0, 1.0))), (-3.65, 0.1, Some((3.0, 1.0))), (0.0, 0.12, Some((12.0, 3.0)))]);
        // Solid edges, none on the left, and no line between lanes that was not asked for.
        assert_eq!(painted_lines(1 | 2 | 32 | 3 << 7 | 3 << 10, 5.35), [(5.0, 0.1, None)]);
        assert!(painted_lines(0, 4.0).is_empty());
    }

    #[test]
    fn a_dry_tile_has_no_surface() {
        assert!(surface(|_, _| 0, |_, _| NO_WATER).1.is_empty());
        assert!(surface(|_, _| 100, |_, _| 0).1.is_empty());
    }
}
