//! The world's map round the player, for the HUD's map (`hud::Fill::Map`): the importer's tiles
//! (`osm-import`'s `maptiles.rs`, a pyramid of squares `TILE_PX` across), at the level nearest a
//! texel a metre, the nine about the player kept in the engine's map texture.
//!
//! A tile's layer is fixed by where it lies: its column and row each taken modulo three, so the
//! nine about any tile always fall in nine different layers and a step into the next tile replaces
//! only the three left behind. The tiles are read and decoded on a thread of their own.

use crate::engine::{Engine, MapWindow};
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

/// A map tile's side, texels: the importer's `TILE_PX`.
pub const TILE_PX: u32 = 512;
/// How many tiles the engine keeps: three by three about the player.
pub const LAYERS: u32 = 9;
/// How many metres a texel of the level kept should cover, as near as the pyramid has it.
const METRES_PER_TEXEL: f64 = 1.0;

/// How the pyramid lies (`maptiles/index.json`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Index {
    pub levels: u32,
    pub tile_px: u32,
    /// The side of a level-0 tile, metres; each level below halves it.
    pub top_metres: f64,
    /// The world point at the north-west corner of every level, metres `[x, z]`.
    pub origin: [f64; 2],
}

impl Index {
    /// The level whose texel is nearest `METRES_PER_TEXEL`.
    pub fn level(&self) -> u32 {
        let wanted = (self.top_metres / f64::from(self.tile_px) / METRES_PER_TEXEL).log2().round();
        (wanted.max(0.0) as u32).min(self.levels.saturating_sub(1))
    }

    /// The side of a tile of `level`, metres.
    pub fn tile_metres(&self, level: u32) -> f64 {
        self.top_metres / f64::from(1u32 << level)
    }
}

/// The layer of the map texture the tile at column `x` and row `y` is kept in.
pub fn layer(x: i32, y: i32) -> u32 {
    (x.rem_euclid(3) + 3 * y.rem_euclid(3)) as u32
}

/// A tile read: where it lies, and its texels (RGBA, `TILE_PX` square), or none where the world has
/// no ground and the map is plain paper.
type Read = ((i32, i32), Option<Vec<u8>>);

/// The map's tiles round the player.
pub struct Map {
    index: Index,
    level: u32,
    /// What each layer is wanted for and what it holds, and whether what it holds has a picture.
    wanted: [Option<(i32, i32)>; LAYERS as usize],
    held: [Option<((i32, i32), bool)>; LAYERS as usize],
    asks: Sender<(i32, i32)>,
    answers: Receiver<Read>,
}

impl Map {
    /// The map of the world in `world` (its folder, which holds `maptiles/`).
    ///
    /// # Errors
    ///
    /// Fails when the world has no map tiles.
    pub fn open(world: &Path) -> Result<Self> {
        let dir = world.join("maptiles");
        let text = std::fs::read_to_string(dir.join("index.json")).with_context(|| format!("{}", dir.join("index.json").display()))?;
        let json: serde_json::Value = serde_json::from_str(&text)?;
        let number = |key: &str| json[key].as_f64().with_context(|| format!("index.json has no {key}"));
        let origin = json["origin"].as_array().context("index.json has no origin")?;
        let index = Index {
            levels: number("levels")? as u32,
            tile_px: number("tile_px")? as u32,
            top_metres: number("top_metres")?,
            origin: [origin[0].as_f64().context("origin x")?, origin[1].as_f64().context("origin z")?],
        };
        anyhow::ensure!(index.tile_px == TILE_PX, "map tiles are {} texels, not {TILE_PX}", index.tile_px);
        let level = index.level();
        let (asks, wanted) = channel::<(i32, i32)>();
        let (answer, answers) = channel();
        let folder: PathBuf = dir.join(level.to_string());
        std::thread::Builder::new().name("map".into()).spawn(move || {
            for (x, y) in wanted {
                let texels = std::fs::read(folder.join(format!("{x}_{y}.webp"))).ok().and_then(|bytes| decode(&bytes).map_err(|error| log::warn!("map tile {x}_{y}: {error:#}")).ok());
                if answer.send(((x, y), texels)).is_err() {
                    break;
                }
            }
        })?;
        Ok(Self { index, level, wanted: [None; LAYERS as usize], held: [None; LAYERS as usize], asks, answers })
    }

    /// Keeps the nine tiles about the world's point `x`, `z` (metres) in `engine`: asks for those it
    /// lacks, hands it those that have been read, and tells it which it holds.
    ///
    /// # Errors
    ///
    /// Fails when the engine cannot take a tile.
    pub fn follow(&mut self, engine: &mut Engine, x: f64, z: f64) -> Result<()> {
        let metres = self.index.tile_metres(self.level);
        let centre = [((x - self.index.origin[0]) / metres).floor() as i32, ((z - self.index.origin[1]) / metres).floor() as i32];
        for dy in -1..=1 {
            for dx in -1..=1 {
                let tile = (centre[0] + dx, centre[1] + dy);
                let layer = layer(tile.0, tile.1) as usize;
                if self.wanted[layer] != Some(tile) {
                    self.wanted[layer] = Some(tile);
                    // Gone when the thread is: the map then stays as it is.
                    let _ = self.asks.send(tile);
                }
            }
        }
        while let Ok((tile, texels)) = self.answers.try_recv() {
            let layer = layer(tile.0, tile.1);
            if self.wanted[layer as usize] != Some(tile) {
                continue;
            }
            if let Some(texels) = &texels {
                engine.put_map(layer, texels)?;
            }
            self.held[layer as usize] = Some((tile, texels.is_some()));
        }
        let ready = (0..LAYERS as usize).filter(|&k| matches!(self.held[k], Some((tile, true)) if Some(tile) == self.wanted[k])).fold(0, |mask, k| mask | (1 << k));
        engine.map = Some(MapWindow { origin: self.index.origin, tile_metres: metres, centre, ready });
        Ok(())
    }
}

/// A tile's texels, RGBA, from its WebP.
fn decode(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut decoder = image_webp::WebPDecoder::new(std::io::Cursor::new(bytes))?;
    let (width, height) = decoder.dimensions();
    anyhow::ensure!(width == TILE_PX && height == TILE_PX, "a map tile is {width}×{height}");
    let mut texels = vec![0; decoder.output_buffer_size().context("too large")?];
    decoder.read_image(&mut texels)?;
    if decoder.has_alpha() {
        return Ok(texels);
    }
    Ok(texels.chunks_exact(3).flat_map(|rgb| [rgb[0], rgb[1], rgb[2], 255]).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_level_kept_is_the_one_nearest_a_metre_a_texel_and_the_nine_about_any_tile_fill_nine_layers() {
        // Umeå's pyramid: 16 384 m at the top, seven levels of 512-texel tiles.
        let index = Index { levels: 7, tile_px: 512, top_metres: 16384.0, origin: [-4352.0, -4352.0] };
        assert_eq!(index.level(), 5);
        assert_eq!(index.tile_metres(5), 512.0);
        assert_eq!(Index { levels: 3, ..index }.level(), 2, "the finest there is");
        for (cx, cy) in [(0, 0), (7, -3), (-1, 12)] {
            let mut layers: Vec<u32> = (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| layer(cx + dx, cy + dy))).collect();
            layers.sort_unstable();
            assert_eq!(layers, (0..LAYERS).collect::<Vec<_>>());
        }
    }

    #[test]
    fn the_fixture_worlds_pyramid_is_read_and_a_tile_of_it_decodes_whole() {
        let world = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/world");
        let map = Map::open(&world).expect("the fixture world has map tiles");
        assert_eq!(map.index, Index { levels: 3, tile_px: 512, top_metres: 1024.0, origin: [-300.0, -300.0] });
        assert_eq!(map.level, 1, "512 m tiles, a metre a texel");
        let texels = decode(&std::fs::read(world.join("maptiles/1/1_1.webp")).expect("a tile")).expect("it decodes");
        assert_eq!(texels.len(), (TILE_PX * TILE_PX * 4) as usize);
    }
}
