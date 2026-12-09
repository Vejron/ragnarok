//! The world the client predicts in: its manifest and the tiles near the player, put into the same
//! streamed physics the browser's prediction runs as WASM (TILE-STREAMING.md). Tiles come from a
//! `WorldSource`: a directory, on the headset the mirror of the server's files `files` keeps.

use anyhow::{Context, Result, ensure};
use shared::consts::CRATER_MAX_DEPTH;
use shared::quant::{from_cm, to_cm};
use shared::terrain::{Bowl, Dents, Patch};
use shared::world::{Manifest, Tile, TileRef, WORLD_VERSION, world_hash};
use sim::{Obj, Physics};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::PathBuf;

/// How far from the player tiles are kept in the physics, metres. The prediction needs only what the
/// soldier can touch before the next tile arrives.
pub const KEEP_RADIUS: f32 = 300.0;
/// Buildings within this distance of the player are always solid, metres.
const SOLID_NEAR: f32 = 80.0;
/// Further buildings made solid a refresh, nearest first.
const SOLID_EACH: usize = 4;

/// Where a world's files are read from, by their path relative to `world.msgpack`.
pub trait WorldSource {
    fn read(&self, path: &str) -> Result<Vec<u8>>;
}

/// A world on disk: the directory holding its `world.msgpack` and `tiles/`.
pub struct DirSource(pub PathBuf);

impl WorldSource for DirSource {
    fn read(&self, path: &str) -> Result<Vec<u8>> {
        let file = self.0.join(path);
        std::fs::read(&file).with_context(|| format!("reading {}", file.display()))
    }
}

/// The world's manifest and the physics of the tiles round the player.
pub struct World {
    pub manifest: Manifest,
    /// FNV-1a of `world.msgpack`, which the server's `welcome` must match.
    pub hash: u32,
    pub physics: Physics,
    source: Box<dyn WorldSource + Send>,
    loaded: BTreeSet<(u16, u16)>,
    /// Everything the server says is gone, kept so a tile streamed in later loses it too.
    destroyed: HashSet<Obj>,
    /// The cells blasts took out of each standing building, by `(col, row, index)`, all of them.
    carved: BTreeMap<(u16, u16, u32), BTreeSet<u32>>,
    /// What craters have done to the ground, and the ground each tile here has in its file,
    /// centimetres: a tile's ground in the physics is the one with the other dug into it.
    dents: Dents,
    pristine: BTreeMap<(u16, u16), Vec<i32>>,
}

impl World {
    pub fn open(source: Box<dyn WorldSource + Send>) -> Result<Self> {
        let bytes = source.read("world.msgpack")?;
        let manifest = Manifest::decode(&bytes).context("decoding world.msgpack")?;
        ensure!(manifest.version == WORLD_VERSION, "world version {}, expected {WORLD_VERSION}", manifest.version);
        let physics = Physics::streamed(&manifest);
        Ok(Self { hash: world_hash(&bytes), manifest, physics, source, loaded: BTreeSet::new(), destroyed: HashSet::new(), carved: BTreeMap::new(), dents: Dents::default(), pristine: BTreeMap::new() })
    }

    /// A building, tree or piece of fence the server says is gone. It stops colliding at the next
    /// `refresh`, and stays gone when its tile is streamed in again.
    pub fn destroy(&mut self, object: Obj) {
        self.physics.destroy(object);
        self.destroyed.insert(object);
    }

    /// Cells a blast took out of building `index` of tile `(col, row)`, on top of those already gone.
    pub fn carve(&mut self, col: u16, row: u16, index: u32, cells: impl IntoIterator<Item = u32>) {
        let removed = self.carved.entry((col, row, index)).or_default();
        removed.extend(cells);
        let removed: Vec<u32> = removed.iter().copied().collect();
        self.physics.carve_building(col, row, index, &removed);
    }

    /// The grid of tile `(col, row)`'s own ground.
    fn patch(&self, col: u16, row: u16) -> Patch {
        let manifest = &self.manifest;
        Patch { x0: -manifest.half_extent + i32::from(col) * manifest.tile_size, z0: -manifest.half_extent + i32::from(row) * manifest.tile_size, cell: manifest.ground_cell, side: manifest.tile_samples() as usize }
    }

    /// Gives the physics the ground tile `(col, row)` has now, if the tile is here: its file's with
    /// the craters dug into it.
    fn reground(&mut self, col: u16, row: u16) {
        let Some(pristine) = self.pristine.get(&(col, row)) else { return };
        let dug = self.dents.ground(col, row, &self.patch(col, row), pristine, to_cm(CRATER_MAX_DEPTH));
        self.physics.set_tile_ground(&self.manifest, col, row, dug.as_ref().unwrap_or(pristine));
    }

    /// A blast has just dug a crater: the ground under it is lowered in every tile here it reaches.
    pub fn crater(&mut self, bowl: Bowl) {
        self.dents.crater(bowl);
        let reached: Vec<(u16, u16)> = self.pristine.keys().copied().filter(|&(col, row)| self.patch(col, row).reached_by(&bowl)).collect();
        for (col, row) in reached {
            self.reground(col, row);
        }
    }

    /// Tile `(col, row)`'s ground as craters left it before this session: `runs` is its difference
    /// from its file (`DugTile`).
    pub fn dug(&mut self, col: u16, row: u16, runs: Vec<i32>) {
        self.dents.dug(col, row, runs);
        self.reground(col, row);
    }

    /// Tile `(col, row)`'s craters have healed: its ground is its file's again.
    pub fn healed(&mut self, col: u16, row: u16) {
        self.dents.healed(col, row);
        self.reground(col, row);
    }

    /// Forgets everything a session said was gone, and the tiles that lost it: the next session's
    /// catch-up says it all again, and that server may have started over. The tiles come back whole
    /// with the next `stream_around`.
    pub fn forget(&mut self) {
        if self.destroyed.is_empty() && self.carved.is_empty() && self.dents.is_empty() {
            return;
        }
        self.destroyed.clear();
        self.carved.clear();
        self.dents = Dents::default();
        self.pristine.clear();
        for (col, row) in std::mem::take(&mut self.loaded) {
            self.physics.remove_tile(col, row);
        }
        self.physics.refresh();
    }

    /// Takes out of a tile just streamed in what the server has said is gone from it.
    fn reapply(&mut self, col: u16, row: u16) {
        let tile = |object: &Obj| match object {
            Obj::Building(id) | Obj::Tree(id) | Obj::Line(id) => (id.col, id.row) == (col, row),
        };
        for object in self.destroyed.iter().filter(|object| tile(object)) {
            self.physics.destroy(*object);
        }
        for (&(_, _, index), cells) in self.carved.range((col, row, 0)..=(col, row, u32::MAX)) {
            let cells: Vec<u32> = cells.iter().copied().collect();
            self.physics.carve_building(col, row, index, &cells);
        }
    }

    /// The tile `(x, z)` metres is in, if the grid has one there.
    pub fn tile_at(&self, x: f32, z: f32) -> Option<(u16, u16)> {
        let (half, size) = (from_cm(self.manifest.half_extent), from_cm(self.manifest.tile_size));
        let (col, row) = (((x + half) / size).floor(), ((z + half) / size).floor());
        (col >= 0.0 && row >= 0.0).then_some((col as u16, row as u16))
    }

    /// The tiles of the world within `KEEP_RADIUS` of `(x, z)`, by how far their nearest edge is.
    fn wanted(&self, x: f32, z: f32) -> Vec<&TileRef> {
        let (half, size) = (from_cm(self.manifest.half_extent), from_cm(self.manifest.tile_size));
        self.manifest
            .tiles
            .iter()
            .filter(|tile| {
                let (x0, z0) = (-half + f32::from(tile.col) * size, -half + f32::from(tile.row) * size);
                let dx = (x0 - x).max(0.0).max(x - (x0 + size));
                let dz = (z0 - z).max(0.0).max(z - (z0 + size));
                dx.hypot(dz) <= KEEP_RADIUS
            })
            .collect()
    }

    /// Brings the tiles round `(x, z)` in and drops the ones too far away, then makes the nearest
    /// buildings solid. Returns how many tiles came in.
    pub fn stream_around(&mut self, x: f32, z: f32) -> Result<usize> {
        let wanted: BTreeSet<(u16, u16)> = self.wanted(x, z).into_iter().map(|tile| (tile.col, tile.row)).collect();
        let gone: Vec<_> = self.loaded.difference(&wanted).copied().collect();
        for (col, row) in gone {
            self.physics.remove_tile(col, row);
            self.loaded.remove(&(col, row));
            self.pristine.remove(&(col, row));
        }
        let mut added = 0;
        for tile in self.manifest.tiles.clone() {
            let key = (tile.col, tile.row);
            if !wanted.contains(&key) || self.loaded.contains(&key) {
                continue;
            }
            let bytes = self.source.read(&tile.path())?;
            ensure!(world_hash(&bytes) == tile.hash, "{} does not match the manifest", tile.path());
            let decoded = Tile::decode(&bytes).with_context(|| format!("decoding {}", tile.path()))?;
            let ground = decoded.ground.clone();
            self.physics.add_tile(&self.manifest, tile.col, tile.row, decoded)?;
            self.reapply(tile.col, tile.row);
            // The file's ground is whole: the physics is given the dug one where craters have been.
            let dented = self.dents.ground(tile.col, tile.row, &self.patch(tile.col, tile.row), &ground, to_cm(CRATER_MAX_DEPTH)).is_some();
            self.pristine.insert(key, ground);
            if dented {
                self.reground(tile.col, tile.row);
            }
            self.loaded.insert(key);
            added += 1;
        }
        self.physics.build_pending(x, z, SOLID_NEAR, SOLID_EACH);
        self.physics.refresh();
        Ok(added)
    }

    /// The tiles in the physics now.
    pub fn loaded(&self) -> usize {
        self.loaded.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> World {
        let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/world"));
        World::open(Box::new(DirSource(dir))).expect("the fixture world")
    }

    #[test]
    fn a_crater_lowers_the_ground_the_soldier_is_predicted_on_and_a_healed_tile_is_whole_again() {
        let mut world = fixture();
        let [x, z] = world.manifest.spawns[0].map(from_cm);
        world.stream_around(x, z).unwrap();
        let ground = |world: &World| world.physics.ground_under([x, 0.0, z]).expect("ground at the spawn");
        let whole = ground(&world);
        world.crater(Bowl { x: to_cm(x), z: to_cm(z), radius: 600, depth: 150 });
        world.physics.refresh();
        let dug = ground(&world);
        assert!((0.5..=1.5).contains(&(whole - dug)), "{whole} m before and {dug} m after");
        // The crater is still there when the tiles have been away and come back.
        let half = from_cm(world.manifest.half_extent);
        world.stream_around(half * 3.0, half * 3.0).unwrap();
        assert_eq!(world.loaded(), 0);
        world.stream_around(x, z).unwrap();
        assert_eq!(ground(&world), dug);
        let (col, row) = world.tile_at(x, z).unwrap();
        for (col, row) in [(col, row), (col.saturating_sub(1), row), (col, row.saturating_sub(1)), (col.saturating_sub(1), row.saturating_sub(1))] {
            world.healed(col, row);
        }
        world.physics.refresh();
        assert_eq!(ground(&world), whole);
    }

    #[test]
    fn the_tiles_round_a_spawn_are_streamed_in_and_out() {
        let mut world = fixture();
        let [x, z] = world.manifest.spawns[0].map(from_cm);
        assert!(world.stream_around(x, z).unwrap() > 0);
        assert!(world.tile_at(x, z).is_some());
        let near = world.loaded();
        assert_eq!(world.stream_around(x, z).unwrap(), 0, "nothing new where it already was");
        // Far out at a corner of the world, the spawn's tiles have gone unless the world is small.
        let half = from_cm(world.manifest.half_extent);
        world.stream_around(half - 1.0, half - 1.0).unwrap();
        assert!(world.loaded() <= near.max(world.manifest.tiles.len()));
    }
}
