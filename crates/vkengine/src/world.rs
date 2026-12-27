//! A world's tiles in the engine: each tile near the player is read, meshed with `worldmesh` on a worker
//! thread, and handed to the engine as its terrain at a level of detail, its ground's texture, its
//! buildings, what is draped on its ground and its water. The frame only copies what the worker finished.

use crate::arena::Vertex;
use crate::light::Season;
use crate::falling;
use crate::parts;
use crate::horizon::{Horizon, SPAN, Tops};
use crate::engine::{self, Engine, GroveId, Kind, MeshData, MeshId, Role, WATER_DEPTH, mip_sizes};
use anyhow::{Context, Result};
use looks::trees::{SALT_CARVING, SALT_SHADE, SALT_SINK, SALT_STONE, SALT_TURN, SINK, STONE_SHADE, hash_at, stone_of, tree_turn};
use shared::consts::{CRATER_MAX_DEPTH, GROWN_CLEARED, GROWN_SAPLING, GROWN_WHOLE, GROWN_YOUNG, TREE_SAPLING_SCALE, TREE_YOUNG_SCALE};
use shared::world::{COVER_ASPHALT, Manifest, NO_WATER, THEME_WINTER, TREE_BASKET, TREE_BUSH, TREE_FLAG, TREE_ROCK_BOULDER, TREE_ROCK_SLAB, Tile, TileRef};
use shared::terrain::{Bowl, Dents, Patch};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use worldmesh::buildings::glass::{self as glazing, GLASS_RGBA, PANE_VERTICES};
use worldmesh::buildings::openings::Opening;
use worldmesh::buildings::facade::inside_of;
use worldmesh::buildings::fracture::{Cells, Hurt, hurt};
use worldmesh::buildings::{Bridge, Building, BuildingTile, Finish, LookRange, Mesh, building_mesh, building_styles, inside_out, linear, pattern_of};
use worldmesh::ground::Cover;
use worldmesh::ground::surface::{self as made_of, SURFACE_CELL, SurfaceTile, TileSurface};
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
/// The whole ones are made for a tile this near, and each `BLOCK` of them is seen in place of its
/// shells while it is within `NEAR`.
pub const WHOLE_RADIUS: f64 = 100.0;
/// The side of the squares a tile's buildings are gathered into blocks by, metres, each building by the
/// middle of its footprint. A block is seen whole or as shells as one.
const BLOCK: f64 = 64.0;
/// How near the nearest point of a block's square the eye must come for it to be seen whole, metres,
/// and how much further it must go before it is seen as shells again, so a block on the line does not
/// flicker. Whole tiles of buildings used to be seen whole out to some 350 m, and were seven tenths
/// of a frame's triangles at Umeå's centre.
const NEAR: f64 = 100.0;
const NEAR_KEEP: f64 = 10.0;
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
pub const TREES_RADIUS: f64 = 350.0;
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
/// Within these distances a tile's terrain is at level 0, 1 and 2 of `GROUND_ERRORS`, metres; past
/// them at level 3. A tile goes back to a coarser level `KEEP` further out. Much nearer than the
/// browser's 150 m and 320 m: the ground was over half the frame's triangles, and from standing height
/// 15 cm of error 30 m off is under a pixel of the headset's.
const LEVELS: [f64; 3] = [30.0, 120.0, 480.0];
/// The vertical error each level's terrain may have, metres: the browser's first three, and a fourth past
/// 480 m with the same error for its distance as the third has at 120 m, since binning every
/// triangle costs the headset whatever its size on the screen.
const GROUND_ERRORS: [f64; 4] = [TERRAIN_LOD_ERRORS[0], TERRAIN_LOD_ERRORS[1], TERRAIN_LOD_ERRORS[2], 2.0];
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
/// How far from its middle a Titan's footprint is looked for, and how wide the edge of its pads is, in
/// radii of the print: about a texel.
const PRINT_REACH: f64 = 1.05;
const PRINT_EDGE: f64 = 0.07;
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

    /// The grid of tile `(col, row)`'s own ground, centimetres.
    pub fn patch(&self, col: u16, row: u16) -> Patch {
        let [x0, z0] = self.corner(col, row);
        Patch { x0: (x0 * 100.0).round() as i32, z0: (z0 * 100.0).round() as i32, cell: (self.cell * 100.0).round() as i32, side: self.side }
    }

    /// How far `(x, z)` is from the nearest point of tile `(col, row)`, metres.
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
    /// What live blasts have just broken off its buildings, to be thrown.
    throws: Vec<Throw>,
    /// What is gone from the tile as the job was asked.
    damage: Arc<Damage>,
    /// What craters had done to the world's ground by then.
    dents: Arc<Dents>,
}

/// What the server has said is gone from a tile: what its trees and buildings are drawn without.
#[derive(Clone, Debug, Default)]
struct Damage {
    /// The trees felled, by their index in the tile.
    felled: BTreeMap<u32, Felled>,
    /// The buildings that have come down, by their index in the tile.
    razed: BTreeSet<u32>,
    /// The cells blasted out of buildings that still stand (`shared::carve::Shell::index`).
    carved: BTreeMap<u32, BTreeSet<u32>>,
    /// The pieces of fences and walls that are broken (`shared::world::line_piece_index`).
    broken: BTreeSet<u32>,
    /// The window panes broken by rounds and blasts: by building, the openings whose panes are
    /// (`shared::windows::openings_exact`).
    panes: BTreeMap<u32, BTreeSet<u32>>,
    /// Of those, the panes whose wall was blasted from round them: drawn as nothing at all, teeth
    /// and frame gone with the wall.
    fallen: BTreeMap<u32, BTreeSet<u32>>,
    /// What this player's own rounds have done to the cells of buildings that still stand, by
    /// building, then cell (`shared::carve::Shell::index`), hit points: they are drawn chipped. The
    /// server says nothing of it, and breaks a cell out once its health is gone (`carved`).
    dents: BTreeMap<u32, BTreeMap<u32, f64>>,
}

/// The windows of a hurt building that its holes (`removed`, cells of `shell`) reach, each by its
/// number among the building's openings, with whether its wall still stands round it: those within
/// a cell of a hole break, and those whose wall is gone go with it (`Glazing.holed`). Doors have no
/// glass.
fn reached_panes(hurt: &Hurt, shell: &shared::carve::Shell, removed: &BTreeSet<u32>) -> Vec<(u32, bool)> {
    if removed.is_empty() {
        return Vec::new();
    }
    let standing = hurt.openings_standing(&removed.iter().map(|&cell| cell as usize).collect::<Vec<_>>());
    let cell = f64::from(shell.cell);
    let mut reached = Vec::new();
    for (opening, (o, &stands)) in hurt.openings().iter().zip(&standing).enumerate() {
        if o.door {
            continue;
        }
        // The cells round the pane, one more each way, metres to cells.
        let range = |a: usize| {
            let (low, high) = o.corners.iter().fold((f64::MAX, f64::MIN), |(low, high), p| (low.min(p[a]), high.max(p[a])));
            let of = |v: f64| ((v * 100.0 - f64::from(shell.origin[a])) / cell).floor() as i64;
            (of(low) - 1).max(0)..=(of(high) + 1).min(shell.dims[a] as i64 - 1)
        };
        let near = !stands || range(1).flat_map(|y| range(2).flat_map(move |z| range(0).map(move |x| [x, y, z]))).any(|[x, y, z]| removed.contains(&shell.index(x as usize, y as usize, z as usize)));
        if near {
            reached.push((opening as u32, stands));
        }
    }
    reached
}

impl Damage {
    /// Whether building `index` is drawn by itself, out of the tile's own mesh: it has holes, or
    /// chips where this player's rounds struck it.
    fn apart(&self, index: u32) -> bool {
        self.carved.contains_key(&index) || self.dents.contains_key(&index)
    }

    /// The buildings drawn by themselves.
    fn hurt(&self) -> BTreeSet<u32> {
        self.carved.keys().chain(self.dents.keys()).copied().collect()
    }
}

/// A tree the server has felled.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Felled {
    /// How far it has grown back (`GROWN_*`).
    stage: u8,
    /// The way it fell, radians (the server's `yaw`).
    heading: f32,
    /// How big it was when it fell, a share of the whole tree: less for a young one felled again.
    size: f32,
    /// How far along its fall its foot was thrown, metres.
    thrown: f32,
    /// Whether its log is drawn lying in its tile's grove, or is under the ground if it was to sink
    /// (`GROWN_CLEARED`). Not while it falls or sinks by itself (`falling::Falls`).
    lying: bool,
}

/// What the worker made of a tile's trees: its groves, each of one shape, the trees that are to fall
/// by themselves (each with its shape, standing as it was), and the logs that lie in the groves.
struct Trees {
    groves: Vec<(u8, Vec<engine::Tree>)>,
    falling: Vec<(u32, u8, engine::Tree)>,
    lying: BTreeSet<u32>,
}

/// What the worker made.
struct Prepared {
    key: (u16, u16),
    terrain: Option<(usize, parts::Cut)>,
    /// The ground texture's levels, one after another.
    ground: Option<Vec<u8>>,
    /// The buildings as shells and whole, each if it was asked for, by block; the whole ones with each
    /// building's block, and the tile's file they were made from.
    shells: Option<Vec<(Block, MeshData)>>,
    whole: Option<(Vec<WholeBlock>, Vec<Block>, Arc<Tile>)>,
    /// The same for what is draped on the ground and for the water.
    ribbons: Option<Option<parts::Cut>>,
    water: Option<Option<parts::Cut>>,
    /// Its trees in groves, each of one kind (`TREE_*`).
    trees: Option<Trees>,
    /// Each building asked for with its holes, and the heap of what it lost at its foot: `None` for
    /// one that came to nothing. With them the panes its holes reach (`reached_panes`).
    hurt: Vec<Redrawn>,
    /// What live blasts broke off its buildings, to be thrown, by building.
    blasted: Vec<(u32, crate::debris::Blasted)>,
    /// Its fences, walls and power lines: what is solid of them, and their wires and netting.
    lines: Option<[Option<MeshData>; 2]>,
    /// What was gone from the tile, and what craters had done to the ground, as it was made.
    damage: Arc<Damage>,
    dents: Arc<Dents>,
    /// Its tops, for the far shadows, made with its terrain, its shells or its trees.
    tops: Option<Arc<Tops>>,
    /// What its ground is made of, and where its trees stand that make a wood (each by its index in
    /// the tile), made with its ground texture.
    surface: Option<(TileSurface, Woods)>,
}

/// A hurt building as the worker made it again: its index in the tile, its mesh, the heap at its
/// foot, and the panes its holes reach, each with whether its wall stands.
type Redrawn = (u32, Option<MeshData>, Option<MeshData>, Vec<(u32, bool)>);

/// The most cells in one piece a blast throws out, and in one section that falls whole.
const THROWN_CELLS: usize = 14;
const FALLEN_CELLS: usize = 108;
/// Seconds from a live blast to its rubble being heaped: about as long as what fell takes to land.
const RUBBLE_DELAY: f32 = 1.1;

/// What a blast just broke off a building, to be thrown: its cells `blasted` and those that `fell`,
/// and where it burst, metres in the world.
#[derive(Clone, Debug)]
struct Throw {
    index: u32,
    blasted: Vec<u32>,
    fell: Vec<u32>,
    point: [f64; 3],
}

/// The way a piece of cells `group` that lost its hold leans: toward the cells gone from round it
/// (within three cells), which held it, as a unit step on the ground. `None` when they are gone
/// from all round it or from nowhere (`leanOf`).
fn lean_of(shell: &shared::carve::Shell, group: &[u32], removed: &BTreeSet<u32>) -> Option<[f32; 2]> {
    const REACH: f64 = 3.0;
    let own: BTreeSet<u32> = group.iter().copied().collect();
    let coords: Vec<[f64; 3]> = group.iter().map(|&cell| shell.coords(cell).map(|k| k as f64)).collect();
    let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
    for c in &coords {
        for a in 0..3 {
            low[a] = low[a].min(c[a]);
            high[a] = high[a].max(c[a]);
        }
    }
    let (cx, cz) = (coords.iter().map(|c| c[0]).sum::<f64>() / coords.len() as f64, coords.iter().map(|c| c[2]).sum::<f64>() / coords.len() as f64);
    let (mut sx, mut sz) = (0.0, 0.0);
    for &cell in removed.iter().filter(|cell| !own.contains(cell)) {
        let c = shell.coords(cell).map(|k| k as f64);
        if (0..3).any(|a| c[a] < low[a] - REACH || c[a] > high[a] + REACH) {
            continue;
        }
        sx += c[0] - cx;
        sz += c[2] - cz;
    }
    let length = f64::hypot(sx, sz);
    (length >= 1e-3).then(|| [(sx / length) as f32, (sz / length) as f32])
}

/// A block of a tile's buildings: which `BLOCK` square of the tile, counted from its corner.
type Block = (i32, i32);

/// The square of a tile a place in it falls in, the place about the tile's corner, metres.
fn block_at(x: f64, z: f64) -> Block {
    ((x / BLOCK).floor() as i32, (z / BLOCK).floor() as i32)
}

/// One block of a tile's buildings whole, and their windows' panes.
struct WholeBlock {
    block: Block,
    mesh: MeshData,
    panes: Vec<Pane>,
}

/// A window's pane of glass, which breaks by itself.
#[derive(Clone, Debug)]
struct Pane {
    /// Its building's index in the tile, and its window's among the building's openings.
    building: u32,
    opening: u32,
    /// Its window, metres in the world.
    frame: Opening,
    /// Its sheet whole: two triangles, about the tile's corner, as the mesh has them.
    sheet: [Vertex; 6],
}

/// The panes of one block as a mesh about the tile's `corner` (metres in the world): each whole one
/// its sheet, each broken (`Damage::panes`) the teeth left in its frame, clear and unlit, and none of
/// one gone with its wall (`Damage::fallen`). `None` when there is nothing to draw.
fn glazed(panes: &[Pane], damage: Option<&Damage>, corner: [f64; 2]) -> Option<MeshData> {
    let mut vertices = Vec::with_capacity(panes.len() * 6);
    let clear = [packed_channel(GLASS_RGBA[0] as f32), packed_channel(GLASS_RGBA[1] as f32), packed_channel(GLASS_RGBA[2] as f32), (GLASS_RGBA[3] * 255.0).round() as u8];
    let has = |of: fn(&Damage) -> &BTreeMap<u32, BTreeSet<u32>>, pane: &Pane| damage.and_then(|damage| of(damage).get(&pane.building)).is_some_and(|openings| openings.contains(&pane.opening));
    for pane in panes {
        if has(|damage| &damage.fallen, pane) {
            continue;
        }
        if !has(|damage| &damage.panes, pane) {
            vertices.extend_from_slice(&pane.sheet);
            continue;
        }
        let normal = packed_normal(&pane.frame.normal.map(|k| k as f32));
        for tooth in glazing::teeth_of(&pane.frame) {
            for p in tooth {
                vertices.push(Vertex { position: [(p[0] - corner[0]) as f32, p[1] as f32, (p[2] - corner[1]) as f32], normal: [normal[0], normal[1], normal[2], 0], colour: clear, extra: [0; 4] });
            }
        }
    }
    if vertices.is_empty() {
        return None;
    }
    let (centre, radius) = ball(&vertices);
    Some(MeshData { indices: (0..vertices.len() as u32).collect(), vertices, centre, radius })
}

/// Splits a mesh into one for each block its triangles fall in, by `block_of` a triangle's corners.
fn by_block(vertices: &[Vertex], indices: &[u32], block_of: impl Fn([u32; 3]) -> Block) -> Vec<(Block, MeshData)> {
    // Each block's vertices, indices, and what each of the whole mesh's vertices is numbered there.
    type Part = (Vec<Vertex>, Vec<u32>, HashMap<u32, u32>);
    let mut blocks: BTreeMap<Block, Part> = BTreeMap::new();
    for triangle in indices.chunks_exact(3) {
        let corners = [triangle[0], triangle[1], triangle[2]];
        let (vertices_of, indices_of, renumbered) = blocks.entry(block_of(corners)).or_default();
        for corner in corners {
            let at = *renumbered.entry(corner).or_insert_with(|| {
                vertices_of.push(vertices[corner as usize]);
                vertices_of.len() as u32 - 1
            });
            indices_of.push(at);
        }
    }
    blocks
        .into_iter()
        .map(|(block, (vertices, indices, _))| {
            let (centre, radius) = ball(&vertices);
            (block, MeshData { vertices, indices, centre, radius })
        })
        .collect()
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
/// is the pattern (with its corner boards' colour over it) and the plinth (`pattern_of`), the building's
/// seed as a share of 65535 and the height of the foot of its walls, metres, and `ends` how
/// far along the wall its two ends are, metres (`BuildingMesh::custom` and `uvs`). The pattern goes
/// in the normal's spare byte, the plinth in the colour's (steps of `PLINTH_STEP`), and in the
/// four numbers more the seed, how far over the foot the vertex is and the two ends, centimetres.
fn walled(position: [f32; 3], normal: [i8; 4], c: &[f32], custom: &[f32], ends: &[f32]) -> Vertex {
    let centimetres = |metres: f32| (metres * 100.0).round().clamp(0.0, 65535.0) as u16;
    let (pattern, plinth) = pattern_of(custom[0]);
    Vertex {
        position,
        normal: [normal[0], normal[1], normal[2], pattern.min(127) as i8],
        colour: [packed_channel(c[0]), packed_channel(c[1]), packed_channel(c[2]), (plinth / PLINTH_STEP).round().clamp(0.0, 255.0) as u8],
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
    let mesh = terrain::terrain_mesh(&ground, GROUND_ERRORS[level], &errors);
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

    /// The block each building is in, by the middle of its footprint.
    fn blocks(&self, corner: [f64; 2]) -> Vec<Block> {
        self.buildings
            .iter()
            .map(|building| {
                let corners = building.footprint.len().max(1) as f64;
                let [x, z] = building.footprint.iter().fold([0.0, 0.0], |sum, p| [sum[0] + p[0], sum[1] + p[1]]);
                block_at(x / corners - corner[0], z / corners - corner[1])
            })
            .collect()
    }

    /// The buildings and bridges whole, as `worldmesh` draws them: walls with the windows cut, trim,
    /// doors and the rooms inside, a mesh and its glass for each block. A triangle that is no
    /// building's (a bridge's) goes by where its first corner is.
    /// Those in `gone` are left out; the glass of those `razed` goes with them, and the glass of those
    /// drawn by themselves, hurt, stays with the tile.
    #[allow(clippy::too_many_arguments)]
    fn whole(&self, corner: [f64; 2], salt: i32, gone: &[bool], razed: &BTreeSet<u32>, winter: bool, blocks: &[Block]) -> Vec<WholeBlock> {
        let Some(mesh) = building_mesh(&self.tile(), salt, gone, winter) else { return Vec::new() };
        let vertices: Vec<Vertex> = local(&mesh.positions, corner)
            .zip(mesh.normals.chunks_exact(3))
            .zip(mesh.colors.chunks_exact(3))
            .zip(mesh.custom.chunks_exact(4).zip(mesh.uvs.chunks_exact(2)))
            .map(|(((position, n), c), (custom, ends))| walled(position, packed_normal(n), c, custom, ends))
            .collect();
        let mut owner: Vec<Option<Block>> = vec![None; vertices.len()];
        for (building, range) in mesh.ranges.chunks_exact(2).enumerate() {
            for vertex in owner.iter_mut().skip(range[0] as usize).take(range[1] as usize) {
                *vertex = blocks.get(building).copied();
            }
        }
        let place = |vertex: u32| {
            let at = vertices[vertex as usize].position;
            owner[vertex as usize].unwrap_or_else(|| block_at(f64::from(at[0]), f64::from(at[2])))
        };
        let mut made: Vec<WholeBlock> = by_block(&vertices, &mesh.indices, |corners| place(corners[0])).into_iter().map(|(block, mesh)| WholeBlock { block, mesh, panes: Vec::new() }).collect();
        // The windows' panes: of each pane's vertices the first six are its sheet, two triangles; the
        // rest are for the teeth of a broken one, which are made from its window when it breaks. A
        // vertex's alpha is how solid the sheet is, and its normal's fourth byte the lamp behind it,
        // in hundredths. `panes` pairs each with its building.
        if let Some(glass) = &mesh.glass {
            for (pane, frame) in glass.frames.iter().enumerate() {
                let (Some(&building), Some(&opening)) = (glass.panes.get(pane * 2), glass.panes.get(pane * 2 + 1)) else { continue };
                if razed.contains(&building) {
                    continue;
                }
                let sheet = std::array::from_fn(|k| {
                    let v = pane * PANE_VERTICES + k;
                    let [x, y, z, _] = packed_normal(&glass.normals[v * 3..v * 3 + 3]);
                    let (c, lamp) = (&glass.colors[v * 4..v * 4 + 4], glass.custom[v * 4]);
                    Vertex {
                        position: [(f64::from(glass.positions[v * 3]) - corner[0]) as f32, glass.positions[v * 3 + 1], (f64::from(glass.positions[v * 3 + 2]) - corner[1]) as f32],
                        normal: [x, y, z, (lamp * 100.0).round().clamp(0.0, 127.0) as i8],
                        colour: [packed_channel(c[0]), packed_channel(c[1]), packed_channel(c[2]), (c[3].clamp(0.0, 1.0) * 255.0).round() as u8],
                        extra: [0; 4],
                    }
                });
                let block = blocks.get(building as usize).copied().unwrap_or_default();
                let pane = Pane { building, opening, frame: *frame, sheet };
                match made.iter_mut().find(|made| made.block == block) {
                    Some(made) => made.panes.push(pane),
                    None => made.push(WholeBlock { block, mesh: MeshData::default(), panes: vec![pane] }),
                }
            }
        }
        made
    }

    /// Building `index` as what a blast's holes are cut into: its own walls and roof, what stands in
    /// its rooms, and its cells, furnished as the server furnishes them. `None` for a building with
    /// no look of its own or too big to be cut into cells, which is drawn whole whatever hits it.
    fn hurt(&self, tile: &Tile, index: usize) -> Option<(Hurt, shared::carve::Shell)> {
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
        Some((hurt(&look, range, inside, cells, Finish::Plain), shell))
    }

    /// The rubble of building `index`'s cells in `removed` heaped round its foot on `ground`, about
    /// the tile's `corner`: `None` when none of them held anything.
    #[allow(clippy::too_many_arguments)]
    fn heap(&self, shell: &shared::carve::Shell, index: usize, removed: &BTreeSet<u32>, ground: &relief::Ground, corner: [f64; 2], salt: i32, winter: bool) -> Option<MeshData> {
        let &(wall, roof, _) = building_styles(&self.tile(), salt, winter).get(index)?;
        let cells: Vec<u32> = removed.iter().copied().filter(|&cell| shell.is_solid(cell)).collect();
        if cells.is_empty() {
            return None;
        }
        let centres: Vec<[f64; 3]> = cells.iter().map(|&cell| shell.centre(cell).map(|cm| f64::from(cm) / 100.0)).collect();
        let roofs: Vec<bool> = cells.iter().map(|&cell| shell.is_roof(cell)).collect();
        let soup = worldmesh::buildings::rubble::heap(&centres, &roofs, |x, z| relief::height_in(ground, x, z), linear(wall).map(|k| k as f32), linear(roof).map(|k| k as f32));
        let points: Vec<[f32; 3]> = local(&soup.positions, corner).collect();
        Some(crate::debris::faceted(&points, &soup.colours))
    }

    /// What a live blast broke off building `index`: its cells `blasted` and those that `fell`, cut
    /// into pieces, each with the ground under it, and the sections that fell cut out of its look to
    /// fall whole. `removed` is every cell gone from it, these with them.
    #[allow(clippy::too_many_arguments)]
    fn broken(&self, hurt: &Hurt, shell: &shared::carve::Shell, index: usize, throw: &Throw, removed: &BTreeSet<u32>, ground: &relief::Ground, salt: i32, winter: bool) -> Option<crate::debris::Blasted> {
        let &(wall, roof, style) = building_styles(&self.tile(), salt, winter).get(index)?;
        let (wall, roof) = (linear(wall), linear(roof));
        let pieces = |cells: &[u32], most: usize, falls: bool| -> Vec<crate::debris::Broken> {
            let solid: Vec<u32> = cells.iter().copied().filter(|&cell| shell.is_solid(cell)).collect();
            shell
                .clusters(&solid, most)
                .into_iter()
                .map(|group| {
                    let centres: Vec<[f64; 3]> = group.iter().map(|&cell| shell.centre(cell).map(|cm| f64::from(cm) / 100.0)).collect();
                    let pivot: [f64; 3] = std::array::from_fn(|k| centres.iter().map(|c| c[k]).sum::<f64>() / centres.len() as f64);
                    let roof_cells: Vec<[f64; 3]> = group.iter().zip(&centres).filter(|&(&cell, _)| shell.is_roof(cell)).map(|(_, &centre)| centre).collect();
                    let section = falls.then(|| {
                        let cells: Vec<usize> = group.iter().map(|&cell| cell as usize).collect();
                        let soup = hurt.chunk(&cells, pivot, wall, roof, &style);
                        let points: Vec<[f32; 3]> = soup.positions.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
                        (crate::debris::faceted(&points, &soup.colors), Arc::new(crate::debris::Reach::of(&points)))
                    });
                    crate::debris::Broken {
                        pivot,
                        ground: relief::height_in(ground, pivot[0], pivot[2]),
                        cells: group.len(),
                        roofs: roof_cells.len(),
                        lean: if falls { lean_of(shell, &group, removed) } else { None },
                        section: section.filter(|(mesh, _)| !mesh.indices.is_empty()),
                        roof_cells,
                    }
                })
                .collect()
        };
        let plated = matches!(style.roof, worldmesh::buildings::surface::TILES | worldmesh::buildings::surface::SHINGLES);
        Some(crate::debris::Blasted { point: throw.point, wall: wall.map(|k| k as f32), roof: roof.map(|k| k as f32), plated, blasted: pieces(&throw.blasted, THROWN_CELLS, false), fell: pieces(&throw.fell, FALLEN_CELLS, true) })
    }

    /// Building `index` as it stands with the cells `removed` gone: the holes cut into its own walls
    /// and roof, ragged and sooted, with the rooms behind them. `None` when nothing of it is left.
    #[allow(clippy::too_many_arguments)]
    fn fractured(&self, hurt: &Hurt, index: usize, removed: &BTreeSet<u32>, dents: &[(usize, f64)], corner: [f64; 2], salt: i32, winter: bool) -> Option<MeshData> {
        let &(wall, roof, style) = building_styles(&self.tile(), salt, winter).get(index)?;
        let removed: Vec<usize> = removed.iter().map(|&cell| cell as usize).collect();
        let soup = hurt.fracture(&removed, dents, linear(wall), linear(roof), &style);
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
    /// shadows. A mesh for each block, a building's by `blocks` and a bridge's triangle by where it is.
    /// Those in `razed` have come down, and are left out.
    fn shells(&self, corner: [f64; 2], salt: i32, razed: &BTreeSet<u32>, winter: bool, blocks: &[Block]) -> Vec<(Block, MeshData)> {
        let styles = building_styles(&self.tile(), salt, winter);
        let mut by: BTreeMap<Block, Vec<Vertex>> = BTreeMap::new();
        let mut faces = |mesh: (&[f32], &[u32]), first: u32, count: u32, colour: u32, (block, turned): (Option<Block>, bool)| {
            let colour = [(colour >> 16) as u8, (colour >> 8) as u8, colour as u8, 255];
            for triangle in mesh.1.chunks_exact(3).skip(first as usize).take(count as usize) {
                let mut corners: [[f32; 3]; 3] = std::array::from_fn(|k| {
                    let at = triangle[k] as usize * 3;
                    [(f64::from(mesh.0[at]) - corner[0]) as f32, mesh.0[at + 1], (f64::from(mesh.0[at + 2]) - corner[1]) as f32]
                });
                if turned {
                    corners.swap(1, 2);
                }
                let (u, v): ([f32; 3], [f32; 3]) = (std::array::from_fn(|k| corners[1][k] - corners[0][k]), std::array::from_fn(|k| corners[2][k] - corners[0][k]));
                let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                if length == 0.0 {
                    continue;
                }
                let normal = packed_normal(&n.map(|c| c / length));
                let block = block.unwrap_or_else(|| block_at(f64::from(corners[0][0]), f64::from(corners[0][2])));
                by.entry(block).or_default().extend(corners.map(|position| Vertex { position, normal, colour, extra: [0; 4] }));
            }
        };
        let collision = (&self.collision_vertices[..], &self.collision_triangles[..]);
        let look = (&self.look_vertices[..], &self.look_triangles[..]);
        for (index, (building, &(wall, roof, style))) in self.buildings.iter().zip(&styles).enumerate() {
            if razed.contains(&(index as u32)) {
                continue;
            }
            let (mesh, first, walls, roofs) = match &building.look {
                Some(range) => (look, range.first, range.walls, range.roof),
                None => (collision, building.first, building.walls, building.roof),
            };
            let block = blocks.get(index).copied();
            // The world file's triangles need not face out (its collision mesh cares not which way a
            // face looks), but drawn with their backs culled a building wound inside out is an open
            // box seen from above: one is turned out whole.
            let turned = inside_out(&Mesh { vertices: mesh.0, triangles: mesh.1 }, first, walls + roofs);
            // Each in its building's own tint, as the walls and roofs near by are.
            let own = (style.seed * f64::from(worldmesh::buildings::SEED_MOST)).round() as i32;
            faces(mesh, first, walls, own_tinted(wall, own, style.wall), (block, turned));
            faces(mesh, first + walls, roofs, own_tinted(roof, own, style.roof), (block, turned));
        }
        for bridge in &self.bridges {
            faces(collision, bridge.first, bridge.steel, STEEL, (None, false));
        }
        by.into_iter()
            .map(|(block, vertices)| {
                let (centre, radius) = ball(&vertices);
                (block, MeshData { indices: (0..vertices.len() as u32).collect(), vertices, centre, radius })
            })
            .collect()
    }
}

/// The first of the patterns (`walls_look` in `shaders/walls.slang`) that a building's own tint is not laid on:
/// the asphalt roofs, the planks and the ballast of bridges.
const ROOF_ASPHALT: u8 = 10;

/// A number from 0 to 1 for each whole point: `hash` in `shaders/frame.slang`, in the same floats.
fn shader_hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841);
    h = (h ^ (h >> 13)).wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h >> 8) as f32 / 16_777_216.0
}

/// `colour` (sRGB, 0xRRGGBB) in the tint of its own a building with the seed `own` (0 for none)
/// gives a surface of pattern `kind`: a little lighter or darker, warmer or cooler, as `walls_look`
/// tints its walls and roofs near by, so a far shell keeps its building's colour.
fn own_tinted(colour: u32, own: i32, kind: u8) -> u32 {
    if own == 0 || kind >= ROOF_ASPHALT {
        return colour;
    }
    // `wall_own(own, 1)`: the first two of its four numbers.
    let h = shader_hash(own, 7919 + 13);
    let (light, warm) = ((h * 1.0).fract(), (h * 23.0).fract());
    let warm = (warm - 0.5) * 0.08;
    let scale = 0.92 + 0.16 * light;
    let factors = [scale * (1.0 + warm), scale, scale * (1.0 - warm)];
    // The shader tints the linear colour; the vertex holds sRGB, which is linear to the 1/2.2.
    let [r, g, b] = [16, 8, 0].map(|shift| (colour >> shift) & 0xff);
    let tint = |c: u32, factor: f32| ((c as f32 * factor.powf(1.0 / 2.2)).round().clamp(0.0, 255.0)) as u32;
    (tint(r, factors[0]) << 16) | (tint(g, factors[1]) << 8) | tint(b, factors[2])
}

/// The texels of a tile's ground texture to a metre (`looks::paint::TEXELS_PER_METRE`): half the
/// browser's, for a quarter of the memory. Past the grass that is drawn, the ground's strokes are the
/// shader's.
pub const GROUND_TEXELS: f64 = looks::paint::TEXELS_PER_METRE.quest;

/// How bare `bowl` leaves the ground `(dx, dz)` centimetres from its middle, 0 to 1: all earth in a
/// crater's bowl and none at its rim, and all earth under the pads of a Titan's footprint.
fn bared(bowl: &Bowl, dx: f64, dz: f64) -> f64 {
    let radius = f64::from(bowl.radius.max(1));
    let Some(yaw) = bowl.print else { return ((1.0 - dx.hypot(dz) / radius) / SCAR_EDGE).clamp(0.0, 1.0) };
    if dx.abs().max(dz.abs()) > radius * PRINT_REACH {
        return 0.0;
    }
    let (sin, cos) = f64::from(shared::quant::from_mrad(yaw)).sin_cos();
    let (across, ahead) = ((dx * cos - dz * sin) / radius, (-dx * sin - dz * cos) / radius);
    (0.5 - f64::from(looks::footfall::off_pads(across as f32, ahead as f32)) / PRINT_EDGE).clamp(0.0, 1.0)
}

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
            let bare = scars.iter().map(|bowl| bared(bowl, x - f64::from(bowl.x), z - f64::from(bowl.z))).fold(0.0, f64::max);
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

/// What `loaded`'s ground is made of, a `SURFACE_CELL` a cell (`rasterSurface` in the browser's
/// `sim/surface.ts`): its cover, then its tracks' ballast, then its roads, and water deep enough over
/// all of them.
fn made_of_tile(grid: &Grid, corner: [f64; 2], loaded: &Loaded) -> TileSurface {
    let tile = &loaded.tile;
    let covers: Vec<Cover> = tile.cover.iter().map(|c| Cover { kind: c.kind, rings: c.rings.iter().map(|ring| ring.iter().map(metres).collect()).collect() }).collect();
    let roads: Vec<made_of::Road> = tile.roads.iter().map(|road| made_of::Road { width: f64::from(road.width) / 100.0, kind: road.kind, points: road.points.iter().map(metres).collect() }).collect();
    let rails: Vec<made_of::Rail> = tile
        .rails
        .iter()
        .map(|rail| made_of::Rail { gauge: f64::from(rail.gauge) / 100.0, kind: rail.kind, points: rail.points.iter().map(metres).collect(), tops: rail.deck.as_ref().map(|deck| deck.tops.iter().map(|&top| f64::from(top) / 100.0).collect()) })
        .collect();
    let water: Vec<f32> = tile.water.iter().map(|&level| if level == NO_WATER { made_of::NO_WATER } else { level as f32 / 100.0 }).collect();
    let ground = relief::Ground { x0: corner[0], z0: corner[1], cell: grid.cell, side: grid.side, heights: &loaded.heights };
    made_of::raster_surface(&SurfaceTile { cover: &covers, roads: &roads, rails: &rails, water: &water }, corner[0], corner[1], grid.size, Some(&ground), SURFACE_CELL)
}

/// Where `tile`'s trees stand, metres, each by its index in the tile: not its bushes, flags or
/// baskets, which make no wood.
fn woods_of(tile: &Tile) -> Woods {
    tile.trees.iter().enumerate().filter(|(_, tree)| !matches!(tree.kind, TREE_BUSH | TREE_FLAG | TREE_BASKET)).map(|(index, tree)| (index as u32, [tree.x as f32 / 100.0, tree.z as f32 / 100.0])).collect()
}

/// Where a tile's trees stand that make a wood, x and z, metres, each by its index in the tile.
type Woods = Vec<(u32, [f32; 2])>;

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

/// How far along its road an asphalt vertex is, in steps of this, metres (`ROAD_ALONG` in `shaders/roads.slang`).
pub const ROAD_ALONG: f32 = 0.1;
/// The length a road's distance along starts again after, metres: a whole number of the stretches the
/// shader lays its mended patches by (`ASPHALT_PATCH_STRETCH`, 11 m), so they lie the same after it.
/// The one triangle that spans the start is drawn wrong.
pub const ROAD_AGAIN: f32 = 6490.0;
/// What is added to how far right of its road's middle an asphalt vertex is, metres, so that it is
/// never under nought (`ROAD_ASIDE` in `shaders/roads.slang`).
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

/// A tile's trees and rocks in groves: those of one shape in one `GROVE` square of the tile, each
/// turned about its trunk by its place, and a rock carved, sunk and coloured by it, as the browser
/// places them (`spin` in `trees.ts`, `rockMeshes` in `rocks.ts`).
/// A tree in `felled` lies as a log (or is handed back standing to fall or sink by itself), is not
/// there once the log has sunk, and stands small while it grows back.
fn groves_of(corner: [f64; 2], tile: &Tile, felled: &BTreeMap<u32, Felled>) -> Trees {
    let mut groves: HashMap<(u8, i32, i32), Vec<engine::Tree>> = HashMap::new();
    let (mut falling, mut lying) = (Vec::new(), BTreeSet::new());
    for (index, tree) in tile.trees.iter().enumerate() {
        let index = index as u32;
        let fell = felled.get(&index);
        let grown = match fell.map(|fell| fell.stage) {
            None | Some(GROWN_WHOLE) => 1.0,
            Some(GROWN_YOUNG) => TREE_YOUNG_SCALE,
            Some(GROWN_SAPLING) => TREE_SAPLING_SCALE,
            Some(_) => fell.map_or(1.0, |fell| fell.size),
        };
        let [x, z] = metres(&[tree.x, tree.z]);
        let square = |v: f64, from: f64| ((v - from) / GROVE).floor() as i32;
        // A rock is one of its kind's carvings in one of the stones, turned, a little lighter or
        // darker than the next and sitting a little into the ground or proud of it.
        let rock = matches!(tree.kind, TREE_ROCK_BOULDER | TREE_ROCK_SLAB);
        let h = |salt| hash_at(tree.x, tree.z, salt) as f32;
        let (turn, sunk, stone, shade) = if rock {
            let sunk = (h(SALT_SINK) - SINK[0]) * SINK[1] * tree.height as f32 / 100.0;
            (h(SALT_TURN) * std::f32::consts::TAU, sunk, stone_of(hash_at(tree.x, tree.z, SALT_STONE)) as f32, STONE_SHADE[0] + h(SALT_SHADE) * STONE_SHADE[1])
        } else {
            (tree_turn(x, z) as f32, 0.0, engine::Tree::WHITE, 1.0)
        };
        let (sin, cos) = turn.sin_cos();
        let shape = crate::trees::shape_of(tree.kind, if rock { hash_at(tree.x, tree.z, SALT_CARVING) } else { 0.0 });
        let mut drawn = engine::Tree {
            position: [x as f32, tree.base as f32 / 100.0 - sunk, z as f32],
            turn_cos: cos,
            crown: tree.crown as f32 / 100.0 * grown,
            height: tree.height as f32 / 100.0 * grown,
            shade,
            turn_sin: sin,
            lean: [0.0; 3],
            stone,
        };
        if let Some(fell) = fell.filter(|fell| !matches!(fell.stage, GROWN_WHOLE | GROWN_YOUNG | GROWN_SAPLING)) {
            if !fell.lying {
                falling.push((index, shape, drawn));
                continue;
            }
            if fell.stage == GROWN_CLEARED {
                lying.insert(index);
                continue;
            }
            // A log lies where it landed, thrown or not, over on its crown.
            let (dx, dz) = (-fell.heading.sin(), -fell.heading.cos());
            drawn.position = [drawn.position[0] + dx * fell.thrown, drawn.position[1], drawn.position[2] + dz * fell.thrown];
            drawn.lean = engine::Tree::leant(fell.heading, crate::falling::LANDED);
            lying.insert(index);
        }
        groves.entry((shape, square(x, corner[0]), square(z, corner[1]))).or_default().push(drawn);
    }
    let mut groves: Vec<_> = groves.into_iter().collect();
    groves.sort_by_key(|&(key, _)| key);
    Trees { groves: groves.into_iter().map(|((kind, _, _), trees)| (kind, trees)).collect(), falling, lying }
}

/// The worker: reads tiles, keeps those round the one it is working on, and makes what is asked.
struct Worker {
    grid: Grid,
    refs: HashMap<(u16, u16), TileRef>,
    source: Source,
    held: HashMap<(u16, u16), Arc<Loaded>>,
    /// The buildings blasts have cut into, by tile and index, each as its holes are cut into it;
    /// `None` for one that cannot be cut.
    hurts: HashMap<(u16, u16, u32), Option<(Hurt, shared::carve::Shell)>>,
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
        let damage = job.damage.clone();
        let corner = grid.corner(key.0, key.1);
        // Where craters have been, the tile is made from its ground as they left it.
        let loaded = match job.dents.ground(key.0, key.1, &grid.patch(key.0, key.1), &loaded.tile.ground, (CRATER_MAX_DEPTH * 100.0) as i32) {
            Some(dug) => Arc::new(Loaded { tile: loaded.tile.clone(), heights: dug.iter().map(|&h| h as f32 / 100.0).collect() }),
            None => loaded,
        };
        let terrain = job.level.map(|level| (level, parts::cut(terrain_of(&grid, corner, &loaded.heights, level))));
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
        // A layer's place in the order is in the low five bits of its vertices' fourth normal byte.
        let ribbons = job.ribbons.then(|| draped_of(&grid, corner, &loaded, &around).map(|mesh| parts::cut_by(mesh, |v| (v.normal[3] & 31) as u32)));
        let water = job.water.then(|| water_of(&grid, corner, &loaded, &around).map(parts::cut));
        let surface = job.ground.then(|| (made_of_tile(&grid, corner, &loaded), woods_of(&loaded.tile)));
        // The salt the browser picks a tile's colours with (`tileSalt`), so both clients paint a house alike.
        let salt = i32::from(key.0) * 31 + i32::from(key.1) * 17;
        let damage = &damage;
        let houses = (job.shells || job.whole || !job.hurt.is_empty()).then(|| Houses::of(&loaded.tile));
        let blocks = houses.as_ref().map(|houses| houses.blocks(corner)).unwrap_or_default();
        let shells = houses.as_ref().filter(|_| job.shells).map(|houses| houses.shells(corner, salt, &damage.razed, grid.winter, &blocks));
        // A building with holes in it is drawn by itself, so the tile's mesh is made without it.
        if let Some(houses) = &houses {
            for &index in damage.carved.keys().chain(damage.dents.keys()) {
                self.hurts.entry((key.0, key.1, index)).or_insert_with(|| houses.hurt(&loaded.tile, index as usize));
            }
        }
        let apart = |index: u32| damage.razed.contains(&index) || (damage.apart(index) && self.hurts.get(&(key.0, key.1, index)).is_some_and(Option::is_some));
        let own = relief::Ground { x0: corner[0], z0: corner[1], cell: grid.cell, side: grid.side, heights: &loaded.heights };
        let whole = houses.as_ref().filter(|_| job.whole).map(|houses| {
            let gone: Vec<bool> = (0..houses.buildings.len() as u32).map(apart).collect();
            (houses.whole(corner, salt, &gone, &damage.razed, grid.winter, &blocks), blocks.clone(), loaded.tile.clone())
        });
        let hurt = houses.as_ref().map_or_else(Vec::new, |houses| {
            let none = BTreeSet::new();
            let drawn = |index: u32| {
                if damage.razed.contains(&index) || !damage.apart(index) {
                    return None;
                }
                let removed = damage.carved.get(&index).unwrap_or(&none);
                let dents: Vec<(usize, f64)> = damage.dents.get(&index).into_iter().flatten().map(|(&cell, &hp)| (cell as usize, hp)).collect();
                let (hurt, shell) = self.hurts.get(&(key.0, key.1, index))?.as_ref()?;
                Some((houses.fractured(hurt, index as usize, removed, &dents, corner, salt, grid.winter), houses.heap(shell, index as usize, removed, &own, corner, salt, grid.winter), reached_panes(hurt, shell, removed)))
            };
            job.hurt.iter().map(|&index| drawn(index).map_or((index, None, None, Vec::new()), |(mesh, heap, panes)| (index, mesh, heap, panes))).collect()
        });
        let blasted = houses.as_ref().map_or_else(Vec::new, |houses| {
            job.throws
                .iter()
                .filter_map(|throw| {
                    let removed = damage.carved.get(&throw.index)?;
                    let (hurt, shell) = self.hurts.get(&(key.0, key.1, throw.index))?.as_ref()?;
                    Some((throw.index, houses.broken(hurt, shell, throw.index as usize, throw, removed, &own, salt, grid.winter)?))
                })
                .collect()
        });
        let trees = job.trees.then(|| groves_of(corner, &loaded.tile, &damage.felled));
        let lines = job.lines.then(|| lines_of(&grid, corner, &loaded, &damage.broken));
        let tops = (job.level.is_some() || job.shells || job.trees).then(|| Arc::new(Tops::of(corner, grid.size, grid.cell, grid.side, &loaded.heights, &loaded.tile, &damage.razed, |index| damage.felled.contains_key(&index))));
        Ok(Prepared { key, terrain, ground, shells, whole, ribbons, water, trees, hurt, blasted, lines, damage: job.damage, dents: job.dents, tops, surface })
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
    /// What its ground is made of, once its ground has been made.
    surface: Option<TileSurface>,
    /// Where its trees stand that make a wood, likewise.
    woods: Woods,
    layer: Option<u32>,
    /// The buildings as shells and whole, by block; empty for a tile whose buildings were made and came
    /// to nothing. The shells always cast the shadows, and are seen where their block is not seen
    /// whole (`Streamer::blocks`).
    shells: Option<Vec<(Block, MeshId)>>,
    whole: Option<Vec<HeldBlock>>,
    /// The block each building is in, with the whole ones, and the tile's file they were made from:
    /// where a round struck a wall is found in it.
    block_of: Vec<Block>,
    file: Option<Arc<Tile>>,
    /// What is draped on its ground, and its water, likewise.
    ribbons: Option<Option<MeshId>>,
    water: Option<Option<MeshId>>,
    trees: Option<Vec<GroveId>>,
    /// The buildings with holes in them, each drawn by itself beside the whole ones.
    hurt: HashMap<u32, MeshId>,
    /// The heap of what each of them lost, and the seconds until it is shown: what fell is still
    /// falling until then.
    heaps: HashMap<u32, (MeshId, f32)>,
    /// Its fences, walls and power lines: the solid of them, and their wires and netting.
    lines: Option<[Option<MeshId>; 2]>,
    /// What has been hit since it was drawn, and is to be made again.
    stale: Stale,
}

/// One block of a tile's buildings whole in the engine.
struct HeldBlock {
    block: Block,
    mesh: Option<MeshId>,
    glass: Option<MeshId>,
    /// Its windows' panes, of which `glass` is drawn, made again when one breaks.
    panes: Vec<Pane>,
    /// Whether it is seen whole now, in place of its shells.
    near: bool,
}

impl HeldBlock {
    fn meshes(&self) -> impl Iterator<Item = MeshId> {
        self.mesh.into_iter().chain(self.glass)
    }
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
    /// The trees falling now, and those felled to fall, by tile and number, with how hard each was
    /// hit, whose trees the worker has still to hand back.
    falls: falling::Falls,
    felling: HashMap<(u16, u16, u32), f32>,
    /// What has been heard of the trees since `advance` was last called.
    heard: Vec<falling::Noise>,
    /// The pieces of buildings thrown and falling, and those smouldering.
    debris: crate::debris::Debris,
    /// What live blasts broke off buildings, by tile, for the worker to cut into pieces.
    throws: HashMap<(u16, u16), Vec<Throw>>,
    /// Everything was forgotten: the pieces are let go at the next `advance`.
    forgotten: bool,
    /// Glass heard breaking since `advance` was last called: where, and how many panes at once.
    shattered: Vec<([f64; 3], usize)>,
    /// Each drawn tile's tops, and a count bumped each time one changes, from which the far shadows are
    /// made on a thread of their own.
    tops: HashMap<(u16, u16), Arc<Tops>>,
    tops_version: u64,
    horizon: Horizon,
}

/// What is heard of the world breaking in a frame.
#[derive(Debug, Default)]
pub struct Heard {
    /// Trees struck, splitting and landing.
    pub trees: Vec<falling::Noise>,
    /// Pieces of buildings landing, or going into the water.
    pub landed: Vec<crate::debris::Landed>,
    /// Window panes breaking: where, metres in the world, and how many at once.
    pub glass: Vec<([f64; 3], usize)>,
}

/// A blast throws glass from this many of the panes it breaks at most, the nearest; the rest
/// break quietly. And at most this many shards from one blast (`glazing.ts`).
const LOUD_PANES: usize = 6;
const SHARDS_PER_BLAST: usize = 40;

/// A pane of a drawn tile: the tile, its block among the tile's whole ones, and the pane in it.
type PaneAt = ((u16, u16), usize, usize);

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
        Self { grid, tiles: manifest.tiles.clone(), jobs, done, asked: HashSet::new(), drawn: HashMap::new(), damage: HashMap::new(), dents: Arc::default(), falls: falling::Falls::default(), felling: HashMap::new(), heard: Vec::new(), debris: crate::debris::Debris::default(), throws: HashMap::new(), forgotten: false, shattered: Vec::new(), tops: HashMap::new(), tops_version: 0, horizon: Horizon::new() }
    }

    /// What is gone from tile `(col, row)`, to be changed, and what is drawn of the tile, to be marked.
    fn hit(&mut self, col: u16, row: u16) -> (&mut Damage, Option<&mut Stale>) {
        (Arc::make_mut(self.damage.entry((col, row)).or_default()), self.drawn.get_mut(&(col, row)).map(|drawn| &mut drawn.stale))
    }

    /// Tree `index` of tile `(col, row)` has been felled toward `heading` (radians, the server's
    /// `yaw`) as hard as `force` (0 to 1), or has sunk away or grown back to `stage` (`GROWN_*`): it is
    /// drawn so from the next time the worker has made the tile's trees. One felled where it is seen
    /// falls first if `fall`, and a log sinks; otherwise it lies or is gone at once, as for a joiner's
    /// catch-up.
    #[allow(clippy::too_many_arguments)]
    pub fn fell(&mut self, col: u16, row: u16, index: u32, stage: u8, heading: f32, force: f32, fall: bool) {
        let fall = fall && self.drawn.get(&(col, row)).is_some_and(|drawn| drawn.trees.is_some());
        for falling in self.falls.falls.iter_mut().filter(|falling| falling.tile == (col, row) && falling.index == index) {
            falling.gone = true;
        }
        let (damage, stale) = self.hit(col, row);
        let was = damage.felled.get(&index).copied();
        match stage {
            GROWN_WHOLE => {
                damage.felled.remove(&index);
            }
            GROWN_SAPLING | GROWN_YOUNG => {
                damage.felled.insert(index, Felled { stage, ..was.unwrap_or(Felled { stage, heading, size: 1.0, thrown: 0.0, lying: true }) });
            }
            GROWN_CLEARED => {
                // Only a log that lies there sinks; one still coming down is just gone.
                let sinks = fall && was.is_some_and(|was| was.lying);
                damage.felled.insert(index, Felled { stage, lying: !sinks, ..was.unwrap_or(Felled { stage, heading, size: 1.0, thrown: 0.0, lying: true }) });
            }
            // Already down; but a young tree growing back can be felled again, and lies young.
            _ if was.is_some_and(|was| was.stage != GROWN_YOUNG) => return,
            _ => {
                let size = if was.is_some() { TREE_YOUNG_SCALE } else { 1.0 };
                damage.felled.insert(index, Felled { stage, heading, size, thrown: 0.0, lying: !fall });
            }
        }
        if let Some(stale) = stale {
            stale.trees = true;
        }
        if fall && !matches!(stage, GROWN_WHOLE | GROWN_YOUNG | GROWN_SAPLING | GROWN_CLEARED) {
            self.felling.insert((col, row, index), force);
        }
    }

    /// What is breaking goes on, `seconds` later, seen from `eye` (metres in the world): falling trees
    /// come further down, and one that has landed is drawn lying in its tile's grove from then on; logs
    /// sink, and are no longer drawn once under;
    /// pieces of buildings fly, land and sink, and the heaps of what fell show once it has landed.
    /// Returns what is heard of it. The pieces come down on the ground and into the water
    /// `lookups` say is where they fall.
    ///
    /// # Errors
    ///
    /// Fails when the engine has no room for a tree.
    pub fn advance(&mut self, engine: &mut Engine, seconds: f32, eye: [f64; 3], lookups: crate::debris::Lookups) -> Result<Heard> {
        if std::mem::take(&mut self.forgotten) {
            self.debris.forget(engine);
        }
        let pieces = self.debris.advance(engine, seconds, eye, lookups);
        for tile in self.drawn.values_mut() {
            for (heap, wait) in tile.heaps.values_mut().filter(|(_, wait)| *wait > 0.0) {
                *wait -= seconds;
                if *wait <= 0.0 {
                    engine.set_role(*heap, Role::BOTH);
                }
            }
        }
        // A tree whose tile is no longer drawn is let go.
        for fall in &mut self.falls.falls {
            fall.gone |= self.drawn.get(&fall.tile).is_none_or(|drawn| drawn.trees.is_none());
        }
        let mut heard = std::mem::take(&mut self.heard);
        heard.extend(self.falls.advance(engine, seconds)?);
        let landed: Vec<((u16, u16), u32, f32)> = self.falls.falls.iter().filter(|fall| fall.done()).map(|fall| (fall.tile, fall.index, fall.thrown())).collect();
        for ((col, row), index, thrown) in landed {
            let (damage, stale) = self.hit(col, row);
            if let Some(felled) = damage.felled.get_mut(&index).filter(|felled| !felled.lying) {
                felled.lying = true;
                if felled.stage != GROWN_CLEARED {
                    felled.thrown = thrown;
                }
                if let Some(stale) = stale {
                    stale.trees = true;
                }
            }
        }
        Ok(Heard { trees: heard, landed: pieces, glass: std::mem::take(&mut self.shattered) })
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

    /// A blast took the cells `blasted` out of building `index` of tile `(col, row)` and left those
    /// that `fell` with nothing to hold them, on top of those already gone: it is drawn with the
    /// holes they leave. With the `point` it burst at (metres in the world), it is happening now and
    /// in sight: what it broke is thrown and falls, and the building smoulders.
    pub fn carve(&mut self, col: u16, row: u16, index: u32, blasted: &[u32], fell: &[u32], point: Option<[f64; 3]>) {
        let near = self.drawn.get(&(col, row)).is_some_and(|drawn| drawn.whole.is_some());
        let (damage, stale) = self.hit(col, row);
        let first = !damage.apart(index);
        let gone = damage.carved.entry(index).or_default();
        // Only what was not gone already is thrown.
        let fresh = |cells: &[u32]| cells.iter().copied().filter(|cell| !gone.contains(cell)).collect::<Vec<u32>>();
        let throw = point.filter(|_| near).map(|point| Throw { index, blasted: fresh(blasted), fell: fresh(fell), point });
        gone.extend(blasted.iter().chain(fell).copied());
        // A chipped cell that is gone is no longer chipped.
        if let Some(dents) = damage.dents.get_mut(&index) {
            dents.retain(|cell, _| !blasted.contains(cell) && !fell.contains(cell));
        }
        if let Some(stale) = stale {
            // The first hole or chip takes the building out of the tile's own mesh.
            stale.whole |= first;
            stale.hurt.insert(index);
        }
        if let Some(throw) = throw.filter(|throw| !throw.blasted.is_empty() || !throw.fell.is_empty()) {
            self.throws.entry((col, row)).or_default().push(throw);
        }
    }

    /// The cells (`shared::carve::Shell::index`) drawn as gone from building `index` of tile
    /// `(col, row)`, if it has any.
    pub fn carved(&self, col: u16, row: u16, index: u32) -> Option<&BTreeSet<u32>> {
        self.damage.get(&(col, row))?.carved.get(&index)
    }

    /// The cells `cells` of building `index` of tile `(col, row)` stand after all: they were drawn
    /// gone (`carve`) on a prediction the server did not bear out, as the browser's
    /// `BuildingDamage.mend` has it. The building is drawn with them again, and back in its tile's
    /// own mesh once no hole or chip is left in it. What was thrown of them already lies where it
    /// fell, and what was still to be thrown is not.
    ///
    /// A pane they broke stays broken, as in the browser. One that went with its wall is drawn
    /// broken in its frame again: the worker takes back out those whose wall is still gone when it
    /// draws the building's holes (`reached_panes`), and one whose wall stands again has its frame
    /// back.
    pub fn mend(&mut self, col: u16, row: u16, index: u32, cells: &[u32]) {
        if let Some(throws) = self.throws.get_mut(&(col, row)) {
            for throw in throws.iter_mut().filter(|throw| throw.index == index) {
                throw.blasted.retain(|cell| !cells.contains(cell));
                throw.fell.retain(|cell| !cells.contains(cell));
            }
            throws.retain(|throw| !throw.blasted.is_empty() || !throw.fell.is_empty());
        }
        if !self.carved(col, row, index).is_some_and(|gone| cells.iter().any(|cell| gone.contains(cell))) {
            return;
        }
        let (damage, stale) = self.hit(col, row);
        if let Some(gone) = damage.carved.get_mut(&index) {
            gone.retain(|cell| !cells.contains(cell));
            if gone.is_empty() {
                damage.carved.remove(&index);
            }
        }
        let fallen = damage.fallen.remove(&index).is_some();
        let rejoined = !damage.apart(index);
        if let Some(stale) = stale {
            // Back in the tile's own mesh, or its glass drawn again with the frames that came back.
            stale.whole |= rejoined || fallen;
            stale.hurt.insert(index);
        }
    }

    /// A round of `damage` (hit points) from this player ended at `at` (metres in the world). If it
    /// struck a building drawn whole, the piece of wall or roof it struck is drawn chipped by all it
    /// has taken, until the server breaks it out (`carve`). Only the player's own rounds do this,
    /// and only here, as the browser's `WorldView.chipped` has it.
    pub fn chipped(&mut self, at: [f64; 3], damage: f64) {
        /// How far round a building's box a round may end and still have struck it, metres.
        const MARGIN: f64 = 1.6;
        let grid = self.grid;
        let [col, row] = [at[0], at[2]].map(|v| ((v + grid.half) / grid.size).floor());
        if col < 0.0 || row < 0.0 {
            return;
        }
        let key = (col as u16, row as u16);
        let Some(file) = self.drawn.get(&key).and_then(|drawn| drawn.file.clone()) else { return };
        let none = Damage::default();
        let gone = self.damage.get(&key).map_or(&none, |damage| &**damage);
        let centimetres = at.map(|metres| (metres * 100.0).round() as i32);
        let mut best: Option<(f64, u32, u32)> = None;
        for (index, building) in file.buildings.iter().enumerate() {
            let index = index as u32;
            let (low, high) = building.footprint.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(low, high), p| ([0, 1].map(|k| low[k].min(f64::from(p[k]) / 100.0)), [0, 1].map(|k| high[k].max(f64::from(p[k]) / 100.0))));
            let (base, top) = (f64::from(building.base) / 100.0, f64::from(building.base + building.height) / 100.0);
            if gone.razed.contains(&index) || at[0] < low[0] - MARGIN || at[0] > high[0] + MARGIN || at[2] < low[1] - MARGIN || at[2] > high[1] + MARGIN || at[1] < base - MARGIN || at[1] > top + MARGIN {
                continue;
            }
            let Some(shell) = shared::carve::Shell::from_cells(&building.cells) else { continue };
            let removed = gone.carved.get(&index);
            let Some(cell) = shared::carve::nearest_standing(shell.origin, shell.dims, centimetres, |id| shell.is_solid(id) && !removed.is_some_and(|removed| removed.contains(&id))) else { continue };
            let centre = shell.centre(cell);
            let distance = (0..3).map(|k| (f64::from(centre[k]) / 100.0 - at[k]).powi(2)).sum::<f64>();
            if best.is_none_or(|(nearest, _, _)| distance < nearest) {
                best = Some((distance, index, cell));
            }
        }
        let Some((_, index, cell)) = best else { return };
        let (damage_done, stale) = self.hit(key.0, key.1);
        let first = !damage_done.apart(index);
        *damage_done.dents.entry(index).or_default().entry(cell).or_default() += damage;
        if let Some(stale) = stale {
            stale.whole |= first;
            stale.hurt.insert(index);
        }
    }

    /// Building `index` of tile `(col, row)` is hurt to `stage` (0 to `DAMAGE_STAGES`), with the mark
    /// of a blast at `mark` (metres in the world) if one left one: one about to come down smoulders
    /// from there.
    pub fn damaged(&mut self, stage: u8, mark: Option<[f64; 3]>) {
        if let Some(mark) = mark.filter(|_| stage >= shared::consts::DAMAGE_STAGES) {
            self.debris.smoulder(mark);
        }
    }

    /// A round ended at `at` (metres in the world), fired from `from`: if that is on a window of a
    /// building drawn whole, true, and if its pane was whole it breaks and its glass flies on the
    /// way the round went, to land on `ground` under it (the height of the ground or the floor under a
    /// place, metres). A round into a window is not a round into the wall: nothing else marks it.
    ///
    /// # Errors
    ///
    /// Fails when the engine has no room for the glass.
    pub fn glass_struck(&mut self, engine: &mut Engine, at: [f64; 3], from: Option<[f64; 3]>, ground: impl Fn([f64; 3]) -> f64) -> Result<bool> {
        let mut found: Option<(PaneAt, f64)> = None;
        for (&key, tile) in &self.drawn {
            for (block, held) in tile.whole.iter().flatten().enumerate() {
                for (index, pane) in held.panes.iter().enumerate() {
                    if !glazing::pane_struck(&pane.frame, at) {
                        continue;
                    }
                    let c = glazing::pane_centre(&pane.frame);
                    let d = (0..3).map(|k| (c[k] - at[k]).powi(2)).sum::<f64>();
                    if found.is_none_or(|(_, best)| d < best) {
                        found = Some(((key, block, index), d));
                    }
                }
            }
        }
        let Some((pane, _)) = found else { return Ok(false) };
        if self.shatter(pane) {
            self.glazed(engine, &[pane])?;
            self.thrown(engine, pane, from, &ground)?;
            self.shattered.push((at, 1));
        }
        Ok(true)
    }

    /// A blast of `radius` (metres) at `at` (metres in the world) breaks the panes near it
    /// (`pane_blasted`), throwing glass from the nearest few to land on `ground` under them.
    ///
    /// # Errors
    ///
    /// Fails when the engine has no room for the glass.
    pub fn glass_blast(&mut self, engine: &mut Engine, at: [f64; 3], radius: f64, ground: impl Fn([f64; 3]) -> f64) -> Result<()> {
        let mut hit: Vec<(PaneAt, f64)> = Vec::new();
        for (&key, tile) in &self.drawn {
            let broken = self.damage.get(&key).map(|damage| &damage.panes);
            for (block, held) in tile.whole.iter().flatten().enumerate() {
                for (index, pane) in held.panes.iter().enumerate() {
                    if broken.and_then(|broken| broken.get(&pane.building)).is_some_and(|openings| openings.contains(&pane.opening)) || !glazing::pane_blasted(&pane.frame, at, radius) {
                        continue;
                    }
                    let c = glazing::pane_centre(&pane.frame);
                    hit.push(((key, block, index), (0..3).map(|k| (c[k] - at[k]).powi(2)).sum::<f64>()));
                }
            }
        }
        hit.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut thrown = 0;
        let mut broke = Vec::with_capacity(hit.len());
        for (rank, &(pane, _)) in hit.iter().enumerate() {
            if !self.shatter(pane) {
                continue;
            }
            broke.push(pane);
            if rank < LOUD_PANES && thrown < SHARDS_PER_BLAST {
                thrown += crate::debris::SHARDS_PER_PANE;
                self.thrown(engine, pane, Some(at), &ground)?;
            }
        }
        if let Some(&first) = broke.first() {
            let centre = self.pane(first).map_or(at, |pane| glazing::pane_centre(&pane.frame));
            self.shattered.push((centre, broke.len()));
        }
        broke.sort_unstable();
        broke.dedup_by_key(|&mut (key, block, _)| (key, block));
        self.glazed(engine, &broke)
    }

    /// The middle of the pane nearest `at` (metres in the world) of the buildings drawn whole, if
    /// one is within `reach` metres: something to aim at.
    pub fn pane_near(&self, at: [f64; 3], reach: f64) -> Option<[f64; 3]> {
        let panes = self.drawn.values().flat_map(|tile| tile.whole.iter().flatten()).flat_map(|held| &held.panes);
        let distance = |c: [f64; 3]| (0..3).map(|k| (c[k] - at[k]).powi(2)).sum::<f64>().sqrt();
        panes.map(|pane| glazing::pane_centre(&pane.frame)).filter(|&c| distance(c) <= reach).min_by(|&a, &b| distance(a).total_cmp(&distance(b)))
    }

    /// The pane at `at`, if its tile is still drawn as it was.
    fn pane(&self, (key, block, index): PaneAt) -> Option<&Pane> {
        self.drawn.get(&key)?.whole.as_ref()?.get(block)?.panes.get(index)
    }

    /// Breaks the pane at `at` for good: true if it was whole.
    fn shatter(&mut self, at: PaneAt) -> bool {
        let Some(pane) = self.pane(at) else { return false };
        let (building, opening) = (pane.building, pane.opening);
        Arc::make_mut(self.damage.entry(at.0).or_default()).panes.entry(building).or_default().insert(opening)
    }

    /// Draws again the glass of the blocks the panes `at` are in, with their broken panes broken.
    fn glazed(&mut self, engine: &mut Engine, at: &[PaneAt]) -> Result<()> {
        let hidden = Role { eyes: false, shadow: false };
        for &(key, block, _) in at {
            let corner = self.grid.corner(key.0, key.1);
            let damage = self.damage.get(&key).map(|damage| &**damage);
            let Some(held) = self.drawn.get_mut(&key).and_then(|tile| tile.whole.as_mut()).and_then(|whole| whole.get_mut(block)) else { continue };
            if let Some(old) = held.glass.take() {
                engine.remove(old);
            }
            held.glass = glazed(&held.panes, damage, corner).map(|glass| engine.add(Kind::Glass, if held.near { Role::EYES } else { hidden }, &glass, [corner[0], 0.0, corner[1]])).transpose()?;
        }
        Ok(())
    }

    /// Throws the glass of the pane `at` out of its frame: in through the window when `from` (metres
    /// in the world) is outside, out when it is inside or not known.
    fn thrown(&mut self, engine: &mut Engine, at: PaneAt, from: Option<[f64; 3]>, ground: &impl Fn([f64; 3]) -> f64) -> Result<()> {
        let Some(pane) = self.pane(at) else { return Ok(()) };
        let (frame, c) = (pane.frame, glazing::pane_centre(&pane.frame));
        let n = frame.normal;
        let towards = if from.is_some_and(|from| (0..3).map(|k| (from[k] - c[k]) * n[k]).sum::<f64>() > 0.0) { -1.0 } else { 1.0 };
        let shards: Vec<([f64; 3], f32)> = glazing::glass_shards(&frame, crate::debris::SHARDS_PER_PANE).into_iter().map(|(at, size)| (at, size as f32)).collect();
        let under = ground([c[0] + n[0] * towards * 0.6, c[1], c[2] + n[2] * towards * 0.6]);
        self.debris.shatter(engine, &shards, n.map(|k| k as f32), towards as f32, under)
    }

    /// The pieces of buildings to draw this frame, as bodies.
    pub fn bodies(&self, out: &mut Vec<engine::Body>) {
        self.debris.bodies(out);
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

    /// What the ground at `(x, z)` is made of (`SURFACE_*` in `worldmesh::ground::surface`), or
    /// `None` where its tile's ground has not been made yet.
    pub fn surface_at(&self, x: f64, z: f64) -> Option<u8> {
        let (col, row) = (((x + self.grid.half) / self.grid.size).floor(), ((z + self.grid.half) / self.grid.size).floor());
        if col < 0.0 || row < 0.0 || col > f64::from(u16::MAX) || row > f64::from(u16::MAX) {
            return None;
        }
        let surface = self.drawn.get(&(col as u16, row as u16))?.surface.as_ref()?;
        let (column, line) = (((x - surface.x0) / SURFACE_CELL).floor(), ((z - surface.z0) / SURFACE_CELL).floor());
        let side = surface.side as f64;
        (column >= 0.0 && line >= 0.0 && column < side && line < side).then(|| surface.cells[line as usize * surface.side + column as usize])
    }

    /// How many trees stand within `radius` metres of `(x, z)` in the tiles whose ground is made:
    /// not bushes, nor a tree felled and grown back no further than a sapling (`treesNear`).
    pub fn trees_near(&self, x: f64, z: f64, radius: f64) -> usize {
        let tile = |at: f64| ((at + self.grid.half) / self.grid.size).floor();
        let (c0, c1, r0, r1) = (tile(x - radius), tile(x + radius), tile(z - radius), tile(z + radius));
        let r2 = (radius * radius) as f32;
        let mut count = 0;
        for row in r0.max(0.0) as u16..=r1.max(0.0) as u16 {
            for col in c0.max(0.0) as u16..=c1.max(0.0) as u16 {
                let Some(drawn) = self.drawn.get(&(col, row)) else { continue };
                let felled = self.damage.get(&(col, row)).map(|damage| &damage.felled);
                count += drawn
                    .woods
                    .iter()
                    .filter(|(index, [tx, tz])| (tx - x as f32).powi(2) + (tz - z as f32).powi(2) <= r2 && felled.and_then(|felled| felled.get(index)).is_none_or(|felled| felled.stage >= GROWN_YOUNG))
                    .count();
            }
        }
        count
    }

    /// Forgets everything said to be gone, for a new session whose server will say it all again.
    pub fn forget(&mut self) {
        for fall in &mut self.falls.falls {
            fall.gone = true;
        }
        self.felling.clear();
        self.throws.clear();
        self.shattered.clear();
        self.forgotten = true;
        if !self.dents.is_empty() {
            self.dents = Arc::default();
            for drawn in self.drawn.values_mut() {
                drawn.stale.ground = true;
            }
        }
        for (key, damage) in self.damage.drain() {
            if let Some(drawn) = self.drawn.get_mut(&key) {
                drawn.stale = Stale { ground: drawn.stale.ground, trees: !damage.felled.is_empty(), shells: !damage.razed.is_empty(), whole: !damage.razed.is_empty() || !damage.carved.is_empty() || !damage.dents.is_empty() || !damage.panes.is_empty(), lines: !damage.broken.is_empty(), hurt: BTreeSet::new() };
            }
        }
    }

    /// How many trees are falling now.
    pub fn falling(&self) -> usize {
        self.falls.falls.len()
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
            if let Some(tops) = &prepared.tops {
                self.tops.insert(prepared.key, tops.clone());
                self.tops_version += 1;
            }
            self.take(engine, prepared)?;
        }

        // What is too far away now.
        let grid = self.grid;
        self.drawn.retain(|&(col, row), tile| {
            let distance = grid.distance(col, row, x, z);
            if distance > WHOLE_RADIUS + KEEP
                && let Some(whole) = tile.whole.take()
            {
                tile.file = None;
                for mesh in whole.iter().flat_map(HeldBlock::meshes).chain(tile.hurt.drain().map(|(_, hurt)| hurt)).chain(tile.heaps.drain().map(|(_, (heap, _))| heap)) {
                    engine.remove(mesh);
                }
            }
            if distance > BUILDINGS_RADIUS + KEEP {
                for (_, shells) in tile.shells.take().into_iter().flatten() {
                    engine.remove(shells);
                }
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
            let blocks: Vec<MeshId> = tile.shells.take().into_iter().flatten().map(|(_, mesh)| mesh).chain(tile.whole.take().into_iter().flatten().flat_map(|held| held.meshes().collect::<Vec<_>>())).collect();
            for mesh in tile.terrain.take().map(|(_, mesh)| mesh).into_iter().chain(blocks).chain(tile.ribbons.take().flatten()).chain(tile.water.take().flatten()).chain(tile.hurt.drain().map(|(_, hurt)| hurt)).chain(tile.heaps.drain().map(|(_, (heap, _))| heap)) {
                engine.remove(mesh);
            }
            if let Some(layer) = tile.layer.take() {
                engine.remove_ground(layer);
            }
            false
        });

        let before = self.tops.len();
        self.tops.retain(|key, _| self.drawn.contains_key(key));
        if self.tops.len() != before {
            self.tops_version += 1;
        }
        let far = self.far_shadows(engine, x, z)?;

        self.near(x, z);
        self.blocks(engine);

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
                _ if whole => damage.hurt().into_iter().collect(),
                Some(d) if d.whole.is_some() => d.stale.hurt.iter().copied().collect(),
                _ => Vec::new(),
            };
            if level.is_some() || ground || shells || whole || ribbons || water || trees || lines || !hurt.is_empty() {
                let throws = self.throws.remove(&key).unwrap_or_default().into_iter().filter(|throw| hurt.contains(&throw.index)).collect();
                missing.push((distance, Job { tile: *tile, level, ground, shells, whole, ribbons, water, trees, lines, hurt, throws, damage, dents: self.dents.clone() }));
            }
        }
        missing.sort_by(|a, b| a.0.total_cmp(&b.0));
        let settled = missing.is_empty() && self.asked.is_empty() && far;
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

    /// Hands the engine the far shadows the horizon's thread has finished, and asks it for them again
    /// round the eyes at `(x, z)` when they have gone far, the sun has turned or the tiles have changed.
    /// Returns whether they are made for the eyes and the tiles as they are.
    fn far_shadows(&mut self, engine: &mut Engine, x: f64, z: f64) -> Result<bool> {
        if let Some(made) = self.horizon.take() {
            engine.set_horizon(&made)?;
        }
        let grid = self.grid;
        let tops = &self.tops;
        // The tiles any of whose texels fall in the square round `centre`.
        let round = |centre: [f64; 2]| {
            let reach = SPAN * 0.5;
            tops.iter()
                .filter(|&(&(col, row), _)| {
                    let [x0, z0] = grid.corner(col, row);
                    x0 < centre[0] + reach && x0 + grid.size > centre[0] - reach && z0 < centre[1] + reach && z0 + grid.size > centre[1] - reach
                })
                .map(|(_, tops)| tops.clone())
                .collect()
        };
        self.horizon.follow([x, z], engine.towards(), self.tops_version, round);
        Ok(self.horizon.settled())
    }

    /// Shows each block of buildings whole while `near` has it so, and as its shells otherwise; the
    /// shells cast the shadows either way.
    fn blocks(&self, engine: &mut Engine) {
        let hidden = Role { eyes: false, shadow: false };
        for tile in self.drawn.values() {
            let near_blocks: Vec<Block> = tile.whole.iter().flatten().filter(|held| held.near).map(|held| held.block).collect();
            for (block, shells) in tile.shells.iter().flatten() {
                engine.set_role(*shells, if near_blocks.contains(block) { Role::SHADOW } else { Role::BOTH });
            }
            for held in tile.whole.iter().flatten() {
                for mesh in held.meshes() {
                    engine.set_role(mesh, if held.near { Role::EYES } else { hidden });
                }
            }
        }
    }

    /// Decides which blocks are seen whole for the eye at `(x, z)`: those within `NEAR`, and any with a
    /// building that has holes in it, since its shell would stand over the holes.
    fn near(&mut self, x: f64, z: f64) {
        for (&(col, row), tile) in &mut self.drawn {
            let [x0, z0] = self.grid.corner(col, row);
            let hurt: Vec<Block> = tile.hurt.keys().filter_map(|&index| tile.block_of.get(index as usize).copied()).collect();
            for held in tile.whole.iter_mut().flatten() {
                let (low_x, low_z) = (x0 + f64::from(held.block.0) * BLOCK, z0 + f64::from(held.block.1) * BLOCK);
                let distance = (low_x - x).max(0.0).max(x - (low_x + BLOCK)).hypot((low_z - z).max(0.0).max(z - (low_z + BLOCK)));
                held.near = hurt.contains(&held.block) || distance < NEAR + if held.near { NEAR_KEEP } else { 0.0 };
            }
        }
    }

    /// What of a tile the worker has made was said to be gone, or dug, after it was asked for, and is
    /// to be made again. A tile drawn already was marked so as it was said; one drawn for the first
    /// time had nothing to mark, so a building holed then would stay whole, and be drawn whole under
    /// its holes once it was holed again.
    fn behind(&self, prepared: &Prepared) -> Stale {
        let none = Damage::default();
        let (made, now) = (&*prepared.damage, self.damage.get(&prepared.key).map_or(&none, |damage| &**damage));
        let whole = prepared.whole.is_some();
        Stale {
            ground: (prepared.ground.is_some() || prepared.terrain.is_some()) && !Arc::ptr_eq(&prepared.dents, &self.dents),
            trees: prepared.trees.is_some() && made.felled != now.felled,
            shells: prepared.shells.is_some() && made.razed != now.razed,
            whole: whole && (made.razed != now.razed || made.hurt() != now.hurt()),
            lines: prepared.lines.is_some() && made.broken != now.broken,
            hurt: now.hurt().into_iter().filter(|index| made.carved.get(index) != now.carved.get(index) || made.dents.get(index) != now.dents.get(index)).collect(),
        }
    }

    /// Puts what the worker made of a tile into the engine, in place of what was drawn of it.
    fn take(&mut self, engine: &mut Engine, prepared: Prepared) -> Result<()> {
        let [x0, z0] = self.grid.corner(prepared.key.0, prepared.key.1);
        let origin = [x0, 0.0, z0];
        let behind = self.behind(&prepared);
        let tile = self.drawn.entry(prepared.key).or_default();
        tile.stale.ground |= behind.ground;
        tile.stale.trees |= behind.trees;
        tile.stale.shells |= behind.shells;
        tile.stale.whole |= behind.whole;
        tile.stale.lines |= behind.lines;
        tile.stale.hurt.extend(behind.hurt);
        if let Some((surface, woods)) = prepared.surface {
            tile.surface = Some(surface);
            tile.woods = woods;
        }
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
            tile.terrain = Some((level, engine.add_cut(Kind::Terrain { layer }, Role::BOTH, &mesh, origin)?));
        }
        // Roles are given each frame by `blocks`: until then, shells as from afar and nothing whole.
        if let Some(shells) = prepared.shells {
            for (_, old) in tile.shells.take().into_iter().flatten() {
                engine.remove(old);
            }
            let mut held = Vec::new();
            for (block, mesh) in shells {
                held.push((block, engine.add(Kind::Buildings, Role::BOTH, &mesh, origin)?));
            }
            tile.shells = Some(held);
        }
        if let Some((whole, block_of, file)) = prepared.whole {
            let old: Vec<MeshId> = tile.whole.take().into_iter().flatten().flat_map(|held| held.meshes().collect::<Vec<_>>()).chain(tile.hurt.drain().map(|(_, hurt)| hurt)).chain(tile.heaps.drain().map(|(_, (heap, _))| heap)).collect();
            for old in old {
                engine.remove(old);
            }
            let hidden = Role { eyes: false, shadow: false };
            // The glass is made here, not by the worker, with every pane broken by now: one broken
            // while the worker was at it is drawn broken.
            let damage = self.damage.get(&prepared.key).map(|damage| &**damage);
            let mut held = Vec::new();
            for made in whole {
                let mesh = (!made.mesh.indices.is_empty()).then(|| engine.add(Kind::Buildings, hidden, &made.mesh, origin)).transpose()?;
                let glass = glazed(&made.panes, damage, [x0, z0]).map(|glass| engine.add(Kind::Glass, hidden, &glass, origin)).transpose()?;
                held.push(HeldBlock { block: made.block, mesh, glass, panes: made.panes, near: false });
            }
            tile.whole = Some(held);
            tile.block_of = block_of;
            tile.file = Some(file);
        }
        // A building's holes are drawn only beside the whole buildings it was taken out of.
        // A building that was just blasted has its heap shown once what fell of it has landed; the
        // pieces fly now.
        let thrown: BTreeSet<u32> = prepared.blasted.iter().map(|&(index, _)| index).collect();
        for (_, blasted) in prepared.blasted {
            self.debris.blasted(engine, blasted)?;
        }
        // The panes its holes reach break, and those whose wall is gone go; their blocks' glass is
        // drawn again once the tile is in.
        let mut reglazed: Vec<PaneAt> = Vec::new();
        for (index, mesh, heap, panes) in prepared.hurt {
            let mut changed = false;
            for (opening, stands) in panes {
                let damage = Arc::make_mut(self.damage.entry(prepared.key).or_default());
                changed |= damage.panes.entry(index).or_default().insert(opening);
                if !stands {
                    changed |= damage.fallen.entry(index).or_default().insert(opening);
                }
            }
            if let Some(block) = tile.block_of.get(index as usize).and_then(|&block| tile.whole.iter().flatten().position(|held| held.block == block)).filter(|_| changed) {
                reglazed.push((prepared.key, block, 0));
            }
            if let Some(old) = tile.hurt.remove(&index) {
                engine.remove(old);
            }
            let wait = tile.heaps.remove(&index).map_or(0.0, |(old, wait)| {
                engine.remove(old);
                wait
            });
            if let (Some(heap), Some(_)) = (heap, &tile.whole) {
                let wait = if thrown.contains(&index) { RUBBLE_DELAY } else { wait };
                tile.heaps.insert(index, (engine.add(Kind::Buildings, if wait > 0.0 { Role { eyes: false, shadow: false } } else { Role::BOTH }, &heap, origin)?, wait));
            }
            if let (Some(mesh), Some(_)) = (mesh, &tile.whole) {
                tile.hurt.insert(index, engine.add(Kind::Buildings, Role::EYES, &mesh, origin)?);
            }
        }
        if let Some(trees) = prepared.trees {
            for grove in tile.trees.take().into_iter().flatten() {
                engine.remove_grove(grove);
            }
            let mut held = Vec::new();
            for (kind, trees) in trees.groves {
                held.extend(engine.add_grove(kind, &trees)?);
            }
            tile.trees = Some(held);
            // A tree that lies in the groves now, or has sunk away, no longer moves by itself, and one
            // felled to fall or to sink starts down.
            let key = prepared.key;
            for fall in self.falls.falls.iter_mut().filter(|fall| fall.tile == key && trees.lying.contains(&fall.index)) {
                fall.gone = true;
            }
            for (index, kind, tree) in trees.falling {
                let felled = Arc::make_mut(self.damage.entry(key).or_default()).felled.get_mut(&index);
                let force = self.felling.remove(&(key.0, key.1, index));
                let in_flight = self.falls.falls.iter().any(|fall| fall.tile == key && fall.index == index && !fall.gone);
                match (felled, force) {
                    (Some(felled), Some(force)) if !in_flight && self.falls.room() => {
                        let (fall, noise) = falling::Fall::new(key, index, kind, tree, felled.heading, force);
                        self.falls.falls.push(fall);
                        self.heard.push(noise);
                    }
                    (_, _) if in_flight => {}
                    (Some(felled), _) if felled.stage == GROWN_CLEARED && self.falls.room() => {
                        self.falls.falls.push(falling::Fall::sinking(key, index, kind, tree, felled.heading, felled.thrown));
                    }
                    // No room to fall or sink, or felled out of sight: it lies, or is gone, at once.
                    (Some(felled), _) => {
                        felled.lying = true;
                        tile.stale.trees = true;
                    }
                    (None, _) => {}
                }
            }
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
                    Some(mesh) => Some(engine.add_cut(kind, Role::EYES, &mesh, origin)?),
                    None => None,
                });
            }
        }
        self.glazed(engine, &reglazed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_titans_footprint_bares_the_earth_under_its_toes_and_heel_and_not_beside_them() {
        // A quarter turn to the left: its toes toward -x.
        let print = Bowl { x: 0, z: 0, radius: 780, depth: 45, print: Some(shared::quant::to_mrad(std::f32::consts::FRAC_PI_2)) };
        assert_eq!(bared(&print, -450.0, 150.0), 1.0, "under a toe");
        assert_eq!(bared(&print, -450.0, -150.0), 1.0, "and the one beside it");
        assert_eq!(bared(&print, 550.0, 0.0), 1.0, "under its heel");
        assert_eq!(bared(&print, 0.0, 600.0), 0.0, "beside the foot the grass stands");
        assert_eq!(bared(&Bowl { print: None, ..print }, 0.0, 400.0), 1.0, "where a crater as wide would have bared it");
    }

    #[test]
    fn a_broken_pane_is_drawn_as_the_teeth_left_in_its_frame_clear_and_unlit_and_the_others_stay_whole() {
        // Two windows 1 m wide and 1.3 m tall side by side in a wall facing -z, 2 m into the tile.
        let corner = [100.0, -200.0];
        let window = |x: f64| Opening { corners: [[x, 41.0, -198.0], [x - 1.0, 41.0, -198.0], [x - 1.0, 42.3, -198.0], [x, 41.0 + 1.3, -198.0]], normal: [0.0, 0.0, -1.0], door: false, head: 0, open: false };
        let sheet = |x: f64| std::array::from_fn(|k| Vertex { position: [(x - corner[0]) as f32 - 0.5, 41.5 + k as f32 * 0.1, 2.0], normal: [0, 0, -127, 80], colour: [200, 180, 150, 220], extra: [0; 4] });
        let panes = vec![Pane { building: 3, opening: 0, frame: window(103.0), sheet: sheet(103.0) }, Pane { building: 3, opening: 2, frame: window(105.0), sheet: sheet(105.0) }];
        let whole = glazed(&panes, None, corner).unwrap();
        let broken = |panes: BTreeMap<u32, BTreeSet<u32>>| Damage { panes, ..Damage::default() };
        assert_eq!(whole.vertices.len(), 12, "two sheets of two triangles");
        let glass = glazed(&panes, Some(&broken(BTreeMap::from([(3, BTreeSet::from([2]))]))), corner).unwrap();
        let teeth = glazing::teeth_of(&window(105.0));
        assert!((2..=4).contains(&teeth.len()));
        assert_eq!(glass.vertices.len(), 6 + 3 * teeth.len());
        assert_eq!(glass.vertices[..6], panes[0].sheet, "the whole pane keeps its sheet, curtain and lamp");
        for (vertex, p) in glass.vertices[6..].iter().zip(teeth.iter().flatten()) {
            assert_eq!(vertex.position, [(p[0] - corner[0]) as f32, p[1] as f32, (p[2] - corner[1]) as f32], "about the tile's corner");
            assert_eq!(vertex.normal[3], 0, "no lamp lights a tooth");
            assert_eq!(vertex.colour[3], (GLASS_RGBA[3] * 255.0).round() as u8, "clear glass");
            // Each tooth stands in the frame of the window that broke, not the other.
            assert!((104.0..=105.0).contains(&p[0]) && (41.0..=42.3).contains(&p[1]));
        }
        // A pane of another building with the same number is not broken by it.
        assert_eq!(glazed(&panes, Some(&broken(BTreeMap::from([(4, BTreeSet::from([0, 2]))]))), corner).unwrap().vertices.len(), 12);
        // One whose wall was blasted from round it is not drawn at all, and the other is whole.
        let fallen = Damage { panes: BTreeMap::from([(3, BTreeSet::from([2]))]), fallen: BTreeMap::from([(3, BTreeSet::from([2]))]), ..Damage::default() };
        assert_eq!(glazed(&panes, Some(&fallen), corner).unwrap().vertices[..], panes[0].sheet);
    }

    #[test]
    fn a_tile_made_before_a_building_in_it_was_holed_or_its_ground_dug_is_made_again_once_drawn() {
        let manifest = Manifest { half_extent: 51_200, tile_size: 25_600, ground_cell: 200, ..Manifest::default() };
        let mut streamer = Streamer::new(&manifest, Box::new(|_| anyhow::bail!("no files in this test")));
        let made = |damage: Arc<Damage>, dents: Arc<Dents>| Prepared { key: (1, 1), terrain: None, ground: Some(Vec::new()), shells: Some(Vec::new()), whole: Some((Vec::new(), Vec::new(), Arc::default())), ribbons: None, water: None, trees: None, hurt: Vec::new(), blasted: Vec::new(), lines: None, damage, dents, tops: None, surface: None };
        let (asked, dug) = (Arc::new(Damage::default()), streamer.dents.clone());
        let behind = streamer.behind(&made(asked.clone(), dug.clone()));
        assert!(!behind.ground && !behind.shells && !behind.whole && behind.hurt.is_empty(), "nothing happened while it was made");
        // While the worker makes it for the first time, the server says a building in it is holed and its ground dug.
        streamer.carve(1, 1, 7, &[3, 4], &[], None);
        streamer.dug(1, 1, vec![0, 40]);
        let behind = streamer.behind(&made(asked, dug));
        assert!(behind.whole, "the building is taken out of the tile's own mesh");
        assert_eq!(behind.hurt, BTreeSet::from([7]), "and drawn with its holes");
        assert!(behind.ground, "the ground is made as it was dug");
        assert!(!behind.shells, "nothing came down");
        // Made with all of it, it is made once.
        let behind = streamer.behind(&made(streamer.damage[&(1, 1)].clone(), streamer.dents.clone()));
        assert!(!behind.ground && !behind.whole && behind.hurt.is_empty());
        // Holed again before the tile was made with the first hole, it is made with the hole it has now.
        let first = streamer.damage[&(1, 1)].clone();
        streamer.carve(1, 1, 7, &[5], &[], None);
        let behind = streamer.behind(&made(first, streamer.dents.clone()));
        assert!(!behind.whole && behind.hurt == BTreeSet::from([7]), "only its holes are made again");
    }

    #[test]
    fn cells_a_prediction_broke_and_the_server_never_did_stand_again_their_panes_stay_broken_and_the_building_rejoins_its_tile() {
        let manifest = Manifest { half_extent: 51_200, tile_size: 25_600, ground_cell: 200, ..Manifest::default() };
        let mut streamer = Streamer::new(&manifest, Box::new(|_| anyhow::bail!("no files in this test")));
        // A tile drawn whole, with building 7 in it holed by the server and a pane beside the hole
        // broken, and its wall gone from round another.
        streamer.drawn.insert((1, 1), Drawn { whole: Some(Vec::new()), ..Drawn::default() });
        streamer.carve(1, 1, 7, &[3], &[], None);
        let damage = Arc::make_mut(streamer.damage.get_mut(&(1, 1)).unwrap());
        damage.panes.insert(7, BTreeSet::from([0, 2]));
        damage.fallen.insert(7, BTreeSet::from([2]));
        // The driven vehicle is predicted to ram two more out of it, and a third to fall, in sight.
        streamer.carve(1, 1, 7, &[4, 5], &[9], Some([10.0, 1.0, 10.0]));
        streamer.drawn.get_mut(&(1, 1)).unwrap().stale = Stale::default();
        let thrown = |streamer: &Streamer| streamer.throws.get(&(1, 1)).into_iter().flatten().map(|throw| (throw.blasted.clone(), throw.fell.clone())).collect::<Vec<_>>();
        assert_eq!(thrown(&streamer), vec![(vec![4, 5], vec![9])]);

        // The server never says so of cell 4 or 9: they stand again, and are not thrown.
        streamer.mend(1, 1, 7, &[4, 9]);
        assert_eq!(streamer.carved(1, 1, 7), Some(&BTreeSet::from([3, 5])));
        assert_eq!(thrown(&streamer), vec![(vec![5], vec![])]);
        let damage = &streamer.damage[&(1, 1)];
        assert_eq!(damage.panes[&7], BTreeSet::from([0, 2]), "a broken pane stays broken");
        assert!(!damage.fallen.contains_key(&7), "the worker says again which panes have no wall round them");
        let stale = &streamer.drawn[&(1, 1)].stale;
        assert!(stale.whole, "the glass is drawn again");
        assert_eq!(stale.hurt, BTreeSet::from([7]), "and the building with fewer holes");

        // Cells that were never gone change nothing.
        streamer.drawn.get_mut(&(1, 1)).unwrap().stale = Stale::default();
        streamer.mend(1, 1, 7, &[40]);
        assert_eq!(streamer.carved(1, 1, 7), Some(&BTreeSet::from([3, 5])));
        assert!(!streamer.drawn[&(1, 1)].stale.whole && streamer.drawn[&(1, 1)].stale.hurt.is_empty());

        // With its last holes mended it is drawn whole in its tile's mesh again.
        streamer.mend(1, 1, 7, &[3, 5]);
        assert_eq!(streamer.carved(1, 1, 7), None);
        assert!(!streamer.damage[&(1, 1)].apart(7));
        assert!(thrown(&streamer).is_empty(), "nothing is left to throw");
        assert!(streamer.drawn[&(1, 1)].stale.whole, "it rejoins the tile's own mesh");
    }

    #[test]
    fn a_mesh_split_by_block_keeps_each_triangle_once_with_its_own_corners() {
        let at = |x: f32, z: f32| Vertex { position: [x, 0.0, z], normal: [0, 127, 0, 0], colour: [255; 4], extra: [0; 4] };
        // Two triangles in the first block and one in the block east of it, sharing a vertex.
        let vertices = [at(1.0, 1.0), at(10.0, 1.0), at(1.0, 10.0), at(10.0, 10.0), at(70.0, 1.0), at(80.0, 1.0)];
        let indices = [0, 2, 1, 1, 2, 3, 1, 5, 4];
        let blocks = by_block(&vertices, &indices, |corners| block_at(f64::from(vertices[corners[2] as usize].position[0]), f64::from(vertices[corners[2] as usize].position[2])));
        assert_eq!(blocks.iter().map(|(block, _)| *block).collect::<Vec<_>>(), [(0, 0), (1, 0)]);
        let (_, first) = &blocks[0];
        assert_eq!((first.vertices.len(), first.indices.len()), (4, 6), "the shared corners are kept once");
        let (_, east) = &blocks[1];
        let corners: Vec<[f32; 3]> = east.indices.iter().map(|&i| east.vertices[i as usize].position).collect();
        assert_eq!(corners, [[10.0, 0.0, 1.0], [80.0, 0.0, 1.0], [70.0, 0.0, 1.0]], "in its own order");
    }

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
        let v = walled([3.0, 43.9, -2.0], [0, 0, 127, 0], &[1.0, 0.5, 0.0], &[17.5, 4660.0 / 65535.0, 41.4, 0.0], &[0.0, 7.25]);
        assert_eq!((v.position, &v.normal[..3]), ([3.0, 43.9, -2.0], &[0i8, 0, 127][..]));
        assert_eq!(v.normal[3], 17, "the pattern and its corner boards");
        assert_eq!(v.colour[3], 25, "the plinth in steps of 2 cm");
        assert_eq!(v.extra, [4660, 1250, 0, 725], "the seed, then centimetres: over the foot with 10 m more, and to each end");
        // One under the foot still says how far, and a plain face says nothing.
        assert_eq!(walled([0.0, 40.4, 0.0], [0; 4], &[0.0; 3], &[17.5, 0.0, 41.4, 0.0], &[0.0, 0.0]).extra[1], 900);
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
    fn what_a_live_blast_leaves_unheld_falls_as_a_section_cut_from_the_walls_and_heaps_at_the_foot() {
        let (tile, houses, index) = cut_house();
        let (hurt, shell) = houses.hurt(&tile, index).unwrap();
        // The first blast low in the building that leaves some of it with nothing to hold it.
        let (cut, removed) = shell
            .solid_cells()
            .into_iter()
            .filter(|&cell| shell.coords(cell)[1] <= 1)
            .find_map(|cell| {
                let mut removed = shell.untouched();
                let cut = shell.blast(&mut removed, shell.centre(cell), 250);
                (!cut.fell.is_empty()).then_some((cut, removed))
            })
            .expect("a blast that drops part of the fixture house");
        let gone: BTreeSet<u32> = (0..removed.len() as u32).filter(|&cell| removed[cell as usize]).collect();
        let heights = vec![0.0f32; 9 * 9];
        let ground = relief::Ground { x0: -100.0, z0: -100.0, cell: 25.0, side: 9, heights: &heights };
        let throw = Throw { index: index as u32, blasted: cut.blasted.clone(), fell: cut.fell.clone(), point: shell.centre(cut.blasted[0]).map(|cm| f64::from(cm) / 100.0) };
        let broken = houses.broken(&hurt, &shell, index, &throw, &gone, &ground, 0, false).expect("pieces");
        assert!(!broken.blasted.is_empty(), "the blasted cells fly as pieces");
        assert!(broken.blasted.iter().all(|piece| piece.section.is_none() && piece.cells <= THROWN_CELLS));
        let (mesh, reach) = broken.fell.iter().find_map(|piece| piece.section.as_ref()).expect("a section that falls whole");
        assert!(mesh.indices.len() >= 3 && !reach.corners.is_empty());
        assert_eq!(broken.fell.iter().map(|piece| piece.cells).sum::<usize>(), cut.fell.iter().filter(|&&cell| shell.is_solid(cell)).count());
        // Each piece is about its own middle: its section's corners are within its cells' reach.
        let piece = broken.fell.iter().find(|piece| piece.section.is_some()).unwrap();
        let far = piece.section.as_ref().unwrap().1.corners.iter().map(|c| c.iter().map(|k| k * k).sum::<f32>().sqrt()).fold(0.0, f32::max);
        assert!(far < 0.72 * (piece.cells as f32).sqrt() * 4.0 + 2.0, "{far} m from its pivot");
        let heap = houses.heap(&shell, index, &gone, &ground, [0.0, 0.0], 0, false).expect("a heap");
        assert!(heap.vertices.iter().all(|v| v.position[1] > -0.5 && v.position[1] < 3.0), "the heap lies on the ground at 0");
    }

    #[test]
    fn a_hole_breaks_the_panes_beside_it_takes_those_whose_wall_went_and_leaves_the_rest_and_chips_break_none() {
        let (tile, houses, index) = cut_house();
        let (hurt, shell) = houses.hurt(&tile, index).unwrap();
        // A blast at the middle of one of its windows.
        let (window, o) = hurt.openings().iter().enumerate().find(|(_, o)| !o.door).expect("a window");
        let middle: [f64; 3] = std::array::from_fn(|k| o.corners.iter().map(|p| p[k]).sum::<f64>() / 4.0);
        let mut removed = shell.untouched();
        assert!(!shell.blast(&mut removed, middle.map(|m| (m * 100.0).round() as i32), 150).is_empty());
        let gone: BTreeSet<u32> = (0..removed.len() as u32).filter(|&cell| removed[cell as usize]).collect();
        let reached = reached_panes(&hurt, &shell, &gone);
        assert!(reached.contains(&(window as u32, false)), "its own pane goes with its wall: {reached:?}");
        let windows = hurt.openings().iter().filter(|o| !o.door).count();
        assert!(reached.len() < windows, "the windows far from the hole keep their glass: {} of {windows} reached", reached.len());
        assert!(reached_panes(&hurt, &shell, &BTreeSet::new()).is_empty(), "chips alone break no glass");
        // The building drawn by itself keeps its panes in the tile's glass; razed, it loses them.
        let blocks = houses.blocks([0.0, 0.0]);
        let mut apart = vec![false; tile.buildings.len()];
        apart[index] = true;
        let panes = |razed: &BTreeSet<u32>| houses.whole([0.0, 0.0], 0, &apart, razed, false, &blocks).iter().flat_map(|made| &made.panes).filter(|pane| pane.building == index as u32).count();
        assert_eq!(panes(&BTreeSet::new()), windows);
        assert_eq!(panes(&BTreeSet::from([index as u32])), 0);
        // Chips where rounds struck add to its walls.
        let cell = shell.solid_cells()[shell.solid_count() / 2] as usize;
        let plain = houses.fractured(&hurt, index, &BTreeSet::new(), &[], [0.0, 0.0], 0, false).unwrap();
        let chipped = houses.fractured(&hurt, index, &BTreeSet::new(), &[(cell, 80.0)], [0.0, 0.0], 0, false).unwrap();
        assert!(chipped.vertices.len() > plain.vertices.len(), "the chips are drawn");
    }

    #[test]
    fn a_blasted_building_is_drawn_with_a_hole_where_its_cells_went_and_left_out_of_the_tiles_own_mesh() {
        let (tile, houses, index) = cut_house();
        let (hurt, _) = houses.hurt(&tile, index).unwrap();
        let shell = shared::carve::Shell::from_cells(&tile.buildings[index].cells).unwrap();
        // A blast in the middle of one of its cells.
        let struck = shell.solid_cells()[shell.solid_count() / 2];
        let at = shell.centre(struck);
        let mut removed = shell.untouched();
        let cut = shell.blast(&mut removed, at, 150);
        assert!(!cut.is_empty());
        let gone: BTreeSet<u32> = (0..removed.len() as u32).filter(|&cell| removed[cell as usize]).collect();
        let whole = houses.fractured(&hurt, index, &BTreeSet::new(), &[], [0.0, 0.0], 0, false).unwrap();
        let holed = houses.fractured(&hurt, index, &gone, &[], [0.0, 0.0], 0, false).unwrap();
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
        let blocks = houses.blocks([0.0, 0.0]);
        let mut apart = vec![false; tile.buildings.len()];
        let vertices = |apart: &[bool]| houses.whole([0.0, 0.0], 0, apart, &BTreeSet::new(), false, &blocks).iter().map(|made| made.mesh.vertices.len()).sum::<usize>();
        let all = vertices(&apart);
        apart[index] = true;
        assert!(vertices(&apart) < all);
        let shells = |razed: &BTreeSet<u32>| houses.shells([0.0, 0.0], 0, razed, false, &blocks).iter().map(|(_, mesh)| mesh.vertices.len()).sum::<usize>();
        assert!(shells(&BTreeSet::from([index as u32])) < shells(&BTreeSet::new()));
    }

    #[test]
    fn a_felled_tree_falls_by_itself_then_lies_where_it_landed_and_one_growing_back_stands_small() {
        let (tile, _, _) = cut_house();
        let felled = |stage: u8, lying: bool| BTreeMap::from([(0, Felled { stage, heading: 0.0, size: 1.0, thrown: 2.0, lying })]);
        let standing = |trees: &Trees| trees.groves.iter().flat_map(|(_, trees)| trees.iter()).filter(|tree| tree.lean == [0.0; 3]).count();
        let heights = |trees: &Trees| trees.groves.iter().flat_map(|(_, trees)| trees.iter().map(|tree| tree.height)).sum::<f32>();
        let whole = groves_of([0.0, 0.0], &tile, &BTreeMap::new());
        assert!(standing(&whole) > 0, "the fixture tile has trees");
        let falling = groves_of([0.0, 0.0], &tile, &felled(shared::consts::GROWN_LOG, false));
        assert_eq!(standing(&falling), standing(&whole) - 1, "a falling tree is out of its grove");
        assert_eq!(falling.falling.len(), 1, "and handed back to fall");
        let lying = groves_of([0.0, 0.0], &tile, &felled(shared::consts::GROWN_LOG, true));
        assert_eq!(standing(&lying), standing(&whole) - 1);
        assert_eq!(lying.lying, BTreeSet::from([0]), "it lies in its grove");
        let log = lying.groves.iter().flat_map(|(_, trees)| trees.iter()).find(|tree| tree.lean != [0.0; 3]).expect("a log");
        let stood = falling.falling[0].2;
        assert!((log.position[2] - (stood.position[2] - 2.0)).abs() < 1e-4, "thrown 2 m toward -z");
        let drawn = |trees: &Trees| trees.groves.iter().map(|(_, trees)| trees.len()).sum::<usize>();
        let sinking = groves_of([0.0, 0.0], &tile, &felled(GROWN_CLEARED, false));
        assert_eq!((drawn(&sinking), sinking.falling.len()), (drawn(&whole) - 1, 1), "a sinking log is handed back too");
        let sunk = groves_of([0.0, 0.0], &tile, &felled(GROWN_CLEARED, true));
        assert_eq!((drawn(&sunk), sunk.falling.len()), (drawn(&whole) - 1, 0), "and then nothing is there");
        assert_eq!(sunk.lying, BTreeSet::from([0]), "so that it is let go");
        let young = groves_of([0.0, 0.0], &tile, &felled(GROWN_YOUNG, true));
        assert_eq!(standing(&young), standing(&whole));
        assert!(heights(&young) < heights(&whole));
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
    fn a_tiles_ground_is_asphalt_under_its_road_water_where_it_is_deep_and_grass_elsewhere() {
        use shared::world::{ROAD_MAJOR, Road as TileRoad};
        use worldmesh::ground::surface::{SURFACE_ASPHALT, SURFACE_GRASS, SURFACE_WATER};
        // A road 6 m wide along z at x = -8 m, 8 m in from the tile's corner, and water 1 m deep
        // over its last column of samples.
        let road = TileRoad { width: 600, kind: ROAD_MAJOR, points: vec![[-800, -1600], [-800, 1600]], ..TileRoad::default() };
        let level = (0..81).map(|i| if i % 9 == 8 { 0 } else { NO_WATER }).collect();
        let ground = (0..81).map(|i| if i % 9 == 8 { -100 } else { 0 }).collect();
        let tile = Tile { roads: vec![road], water: level, ground, ..Tile::default() };
        let heights = tile.ground.iter().map(|&h| h as f32 / 100.0).collect();
        let surface = made_of_tile(&grid(), [-16.0, -16.0], &Loaded { tile: Arc::new(tile), heights });
        let at = |x: f64, z: f64| surface.cells[((z + 16.0) / SURFACE_CELL) as usize * surface.side + ((x + 16.0) / SURFACE_CELL) as usize];
        assert_eq!(at(-8.0, 0.0), SURFACE_ASPHALT);
        assert_eq!(at(4.0, 0.0), SURFACE_GRASS);
        assert_eq!(at(15.5, 0.0), SURFACE_WATER);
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
