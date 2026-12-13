//! How the ground's cover is painted from above: each cover's colour and the layers of drifts and
//! patches over it, a wood's floors under its stands and what each tree drops, the gravel round a
//! garden's houses, straw under crops, flower beds, and the shade at the foot of walls and under lone
//! trees. The Quest paints with them in `worldmesh::ground::paint`, where they live because `looks`
//! reads `worldmesh`; the browser's canvas painter (`terrainmesh.ts`) reads the same through
//! `looks.generated.json`.

use crate::ByClient;
pub use worldmesh::ground::paint::{
    APRON_WIDTH, FLOORS, FOOT_SHADE, FOOT_SHADE_REACH, GRASS, GRAVEL, LITTER, LITTER_MIN, Layer, MEADOW, OPEN, STRAW, TREE_SHADE, TREE_SHADE_REACH, cover_colour, cover_layers, layer_salt, layer_tile,
};

/// A garden's flower bed (`gardenplan.ts`): dug soil, and its edge a shade darker, sRGB. Only the
/// browser plans gardens yet, so only it paints them.
pub const BED: u32 = 0x4d3b2b;
pub const BED_EDGE: u32 = 0x3a2c20;
/// How wide a bed's edge is drawn, metres (never under one texel).
pub const BED_EDGE_WIDTH: f64 = 0.08;

/// Texels a metre of a tile's painted cover. The Quest's are half the browser's, for a quarter of
/// the memory: 512 a 256 m tile, 1.4 MB with its mips.
pub const TEXELS_PER_METRE: ByClient<f64> = ByClient { browser: 4.0, quest: 2.0 };

/// Layer noise tiles to check the browser's `layerNoise` against, bit for bit once quantised: their
/// cells, their salt and a texel of each.
pub const NOISE_CASES: [(i32, i32, usize); 5] = [(12, -16, 0), (20, -15, 777), (14, 32, 40_000), (26, 66, 65_535), (44, 187, 12_345)];

#[cfg(test)]
mod tests {
    use super::*;
    use shared::world::{COVER_PARK, COVER_WOOD};

    #[test]
    fn a_parks_drifts_are_the_meadows_round_it() {
        assert_eq!(layer_salt(COVER_PARK), OPEN);
        assert_eq!(layer_salt(COVER_WOOD), i32::from(COVER_WOOD));
        assert_eq!(cover_layers(COVER_PARK).len(), MEADOW.len());
    }

    #[test]
    fn the_quest_paints_a_quarter_of_the_browsers_texels() {
        assert_eq!(TEXELS_PER_METRE.quest * 2.0, TEXELS_PER_METRE.browser);
    }
}
