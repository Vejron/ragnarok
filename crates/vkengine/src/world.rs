//! A world's tiles in the engine: each tile near the player is read, meshed with `worldmesh` on a worker
//! thread, and handed to the engine as its terrain at a level of detail, its ground's texture and its
//! buildings. The frame only copies what the worker finished.

use crate::arena::Vertex;
use crate::light::Season;
use crate::engine::{Engine, Kind, MeshData, MeshId, Role, mip_sizes};
use anyhow::{Context, Result};
use shared::world::{COVER_ASPHALT, COVER_FARM, COVER_GARDEN, COVER_GOLF_BUNKER, COVER_GOLF_FAIRWAY, COVER_GOLF_GREEN, COVER_GOLF_TEE, COVER_INDUSTRIAL, COVER_MARSH, COVER_MARSH_DEEP, COVER_MARSH_FAINT, COVER_PARK, COVER_ROCK, COVER_SAND, COVER_THICKET_FIGHT, COVER_THICKET_SLOW, COVER_THICKET_WALK, COVER_URBAN, COVER_WATER, COVER_WOOD, DECK_ASPHALT, Manifest, NO_WATER, THEME_WINTER, Tile, TileRef};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use worldmesh::buildings::{Bridge, Building, BuildingTile, LookRange, Mesh, building_mesh, building_styles};
use worldmesh::ground::{Cover, NONE, cover_ids};
use worldmesh::relief::{self, Around};
use worldmesh::terrain::{self, TERRAIN_LOD_ERRORS};

/// How near a tile's nearest edge must be for its ground to be drawn, metres.
pub const TERRAIN_RADIUS: f64 = 1200.0;
/// How near for its buildings.
pub const BUILDINGS_RADIUS: f64 = 700.0;
/// How near for its buildings whole, with their windows, trim and rooms; further off they are shells.
pub const WHOLE_RADIUS: f64 = 100.0;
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

/// Grass where nothing covers the ground (`GRASS_COLOR` in `terrainmesh.ts`), sRGB.
const GRASS: u32 = 0x799f55;
/// Open water until its surface is drawn, and snow and ice in a winter world, sRGB.
const WATER: u32 = 0x3f6f8f;
const SNOW: u32 = 0xe9edf2;
const ICE: u32 = 0xd3dee9;

/// A cover's colour from above (`COVER_COLORS` in `terrainmesh.ts`), sRGB.
fn cover_colour(kind: u8) -> u32 {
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

/// A tile read and decoded, with its ground as the meshing takes it.
struct Loaded {
    tile: Tile,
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
    pub fn distance(&self, col: u16, row: u16, x: f64, z: f64) -> f64 {
        let [x0, z0] = self.corner(col, row);
        let dx = (x0 - x).max(0.0).max(x - (x0 + self.size));
        let dz = (z0 - z).max(0.0).max(z - (z0 + self.size));
        dx.hypot(dz)
    }

    /// The texels along a side of a tile's ground texture: one a cell.
    pub fn ground_side(&self) -> u32 {
        (self.side - 1) as u32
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
#[derive(Clone, Copy, Debug)]
struct Job {
    tile: TileRef,
    /// The terrain at this level of detail, if it is wanted.
    level: Option<usize>,
    ground: bool,
    /// The buildings as shells, and whole.
    shells: bool,
    whole: bool,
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
    whole: Option<Option<MeshData>>,
}

/// A float normal as the arena stores it.
fn packed_normal(n: &[f32]) -> [i8; 4] {
    [(n[0] * 127.0).round() as i8, (n[1] * 127.0).round() as i8, (n[2] * 127.0).round() as i8, 0]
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
    let vertices: Vec<Vertex> = local(&mesh.positions, corner).zip(mesh.normals.chunks_exact(3)).map(|(position, n)| Vertex { position, normal: packed_normal(n), colour: [255; 4] }).collect();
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
    fn whole(&self, corner: [f64; 2], salt: i32, winter: bool) -> Option<MeshData> {
        let mesh = building_mesh(&self.tile(), salt, &[], winter)?;
        let vertices: Vec<Vertex> = local(&mesh.positions, corner)
            .zip(mesh.normals.chunks_exact(3))
            .zip(mesh.colors.chunks_exact(3))
            .map(|((position, n), c)| Vertex { position, normal: packed_normal(n), colour: [packed_channel(c[0]), packed_channel(c[1]), packed_channel(c[2]), 255] })
            .collect();
        let (centre, radius) = ball(&vertices);
        Some(MeshData { vertices, indices: mesh.indices, centre, radius })
    }

    /// The buildings and bridges as shells: each one's own walls and roof in its two colours and
    /// nothing else, a tenth of the triangles. What they are seen as from afar, and what casts their
    /// shadows. `None` for a tile with nothing to draw.
    fn shells(&self, corner: [f64; 2], salt: i32, winter: bool) -> Option<MeshData> {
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
                vertices.extend(corners.map(|position| Vertex { position, normal, colour }));
            }
        };
        let collision = (&self.collision_vertices[..], &self.collision_triangles[..]);
        let look = (&self.look_vertices[..], &self.look_triangles[..]);
        for (building, &(wall, roof, _)) in self.buildings.iter().zip(&styles) {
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

/// A tile's ground from above, every mip level in turn, RGBA: each cell's colour from what covers it,
/// and in alpha half the tone `worldmesh::relief` bakes from the ground's shape there and round it.
fn ground_of(grid: &Grid, corner: [f64; 2], loaded: &Loaded, around: &Around) -> Vec<u8> {
    let n = grid.side - 1;
    let covers: Vec<Cover> = loaded.tile.cover.iter().map(|c| Cover { kind: c.kind, rings: c.rings.iter().map(|ring| ring.iter().map(|p| [f64::from(p[0]) / 100.0, f64::from(p[1]) / 100.0]).collect()).collect() }).collect();
    let ids = cover_ids(&covers, corner[0], corner[1], grid.size, n);
    let ground = relief::Ground { x0: corner[0], z0: corner[1], cell: grid.cell, side: grid.side, heights: &loaded.heights };
    let tones = relief::relief_pixels(&ground, Some(around), &[], None);
    let tile = &loaded.tile;
    let wet = |row: usize, column: usize| {
        let at = row * grid.side + column;
        tile.water.get(at).is_some_and(|&water| water != NO_WATER && tile.ground.get(at).is_some_and(|&bed| water > bed))
    };
    let mut texels = Vec::with_capacity(n * n * 4 * 4 / 3 + 16);
    for row in 0..n {
        for column in 0..n {
            let id = ids[row * n + column];
            let colour = match (wet(row, column) || id == COVER_WATER, grid.winter) {
                (true, true) if !grid.open_water => ICE,
                (true, _) => WATER,
                (false, true) if id != COVER_ASPHALT => SNOW,
                (false, _) if id == NONE => GRASS,
                (false, _) => cover_colour(id),
            };
            texels.extend([(colour >> 16) as u8, (colour >> 8) as u8, colour as u8, tones[(row * n + column) * 4 + 3]]);
        }
    }
    // Each further level is the mean of four texels of the one before.
    let sizes = mip_sizes(n as u32);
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

/// The worker: reads tiles, keeps those round the one it is working on, and makes what is asked.
struct Worker {
    grid: Grid,
    refs: HashMap<(u16, u16), TileRef>,
    source: Source,
    held: HashMap<(u16, u16), Arc<Loaded>>,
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
        let loaded = Arc::new(Loaded { tile, heights });
        self.held.insert(key, loaded.clone());
        Ok(Some(loaded))
    }

    fn make(&mut self, job: Job) -> Result<Prepared> {
        let key = (job.tile.col, job.tile.row);
        let grid = self.grid;
        // Tiles far from this one are dropped: the player has moved on.
        self.held.retain(|&(col, row), _| col.abs_diff(key.0) <= 6 && row.abs_diff(key.1) <= 6);
        let loaded = self.load(key)?.context("a tile the manifest does not list")?;
        let corner = grid.corner(key.0, key.1);
        let terrain = job.level.map(|level| (level, terrain_of(&grid, corner, &loaded.heights, level)));
        let ground = if job.ground {
            // The tone looks past the tile's edge, into the tiles round it.
            let mut round = Vec::new();
            for (dc, dr) in (-1i32..=1).flat_map(|dc| (-1i32..=1).map(move |dr| (dc, dr))) {
                let (Ok(col), Ok(row)) = (u16::try_from(i32::from(key.0) + dc), u16::try_from(i32::from(key.1) + dr)) else { continue };
                if let Some(neighbour) = self.load((col, row))? {
                    round.push(((col, row), neighbour));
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
            Some(ground_of(&grid, corner, &loaded, &around))
        } else {
            None
        };
        // The salt the browser picks a tile's colours with (`tileSalt`), so both clients paint a house alike.
        let salt = i32::from(key.0) * 31 + i32::from(key.1) * 17;
        let houses = (job.shells || job.whole).then(|| Houses::of(&loaded.tile));
        let shells = houses.as_ref().filter(|_| job.shells).map(|houses| houses.shells(corner, salt, grid.winter));
        let whole = houses.as_ref().filter(|_| job.whole).map(|houses| houses.whole(corner, salt, grid.winter));
        Ok(Prepared { key, terrain, ground, shells, whole })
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
}

/// Keeps the tiles round the player in the engine.
pub struct Streamer {
    pub grid: Grid,
    tiles: Vec<TileRef>,
    jobs: Sender<Job>,
    done: Receiver<Result<Prepared>>,
    asked: HashSet<(u16, u16)>,
    drawn: HashMap<(u16, u16), Drawn>,
}

impl Streamer {
    /// Starts the worker for the world `manifest` describes, its files read through `source`.
    pub fn new(manifest: &Manifest, source: Source) -> Self {
        let grid = Grid::of(manifest);
        let (jobs, asked) = channel::<Job>();
        let (finished, done) = channel();
        let mut worker = Worker { grid, refs: manifest.tiles.iter().map(|t| ((t.col, t.row), *t)).collect(), source, held: HashMap::new() };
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
        Self { grid, tiles: manifest.tiles.clone(), jobs, done, asked: HashSet::new(), drawn: HashMap::new() }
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
                if let Some(Some(shells)) = tile.shells {
                    engine.set_role(shells, Role::BOTH);
                }
            }
            if distance > BUILDINGS_RADIUS + KEEP
                && let Some(Some(shells)) = tile.shells.take()
            {
                engine.remove(shells);
            }
            if distance <= TERRAIN_RADIUS + KEEP {
                return true;
            }
            for mesh in tile.terrain.take().map(|(_, mesh)| mesh).into_iter().chain(tile.shells.take().flatten()).chain(tile.whole.take().flatten()) {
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
                Some(_) => None,
            };
            let ground = drawn.is_none_or(|d| d.layer.is_none());
            let shells = distance < BUILDINGS_RADIUS && drawn.is_none_or(|d| d.shells.is_none());
            let whole = distance < WHOLE_RADIUS && drawn.is_none_or(|d| d.whole.is_none());
            if level.is_some() || ground || shells || whole {
                missing.push((distance, Job { tile: *tile, level, ground, shells, whole }));
            }
        }
        missing.sort_by(|a, b| a.0.total_cmp(&b.0));
        let settled = missing.is_empty() && self.asked.is_empty();
        for (_, job) in missing {
            if self.asked.len() >= ASKED {
                break;
            }
            self.asked.insert((job.tile.col, job.tile.row));
            self.jobs.send(job).ok().context("the tile worker has gone")?;
        }
        Ok(settled)
    }

    /// Puts what the worker made of a tile into the engine, in place of what was drawn of it.
    fn take(&mut self, engine: &mut Engine, prepared: Prepared) -> Result<()> {
        let [x0, z0] = self.grid.corner(prepared.key.0, prepared.key.1);
        let origin = [x0, 0.0, z0];
        let tile = self.drawn.entry(prepared.key).or_default();
        if let Some(texels) = prepared.ground
            && tile.layer.is_none()
        {
            tile.layer = Some(engine.add_ground(&texels)?);
        }
        if let (Some((level, mesh)), Some(layer)) = (prepared.terrain, tile.layer) {
            if let Some((_, old)) = tile.terrain.take() {
                engine.remove(old);
            }
            tile.terrain = Some((level, engine.add(Kind::Terrain { layer }, Role::BOTH, &mesh, origin)?));
        }
        if let Some(shells) = prepared.shells
            && tile.shells.is_none()
        {
            let role = if matches!(tile.whole, Some(Some(_))) { Role::SHADOW } else { Role::BOTH };
            tile.shells = Some(match shells {
                Some(mesh) => Some(engine.add(Kind::Buildings, role, &mesh, origin)?),
                None => None,
            });
        }
        if let Some(whole) = prepared.whole
            && tile.whole.is_none()
        {
            tile.whole = Some(match whole {
                Some(mesh) => Some(engine.add(Kind::Buildings, Role::EYES, &mesh, origin)?),
                None => None,
            });
            if let (Some(Some(_)), Some(Some(shells))) = (tile.whole, tile.shells) {
                engine.set_role(shells, Role::SHADOW);
            }
        }
        Ok(())
    }
}
