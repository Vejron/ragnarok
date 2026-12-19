//! What the player reads in the world: the panels of `looks::panel`, which both clients draw, and how
//! this engine keeps the atlas of letters and icons they are written from. The marks are drawn after
//! everything else in the eyes' pass, all in one draw (`hud_*` in `shaders/hud.slang`).

pub use looks::panel::*;

/// How many levels of the atlas the engine keeps, each half the last: the atlas's cells start and end
/// on whole eights of texels, so none of them blends two cells.
pub const ATLAS_LEVELS: u32 = 4;

/// The atlas's texels, RGBA, and those of each smaller level after them, `ATLAS_LEVELS` in all.
pub fn atlas_texels() -> Vec<u8> {
    let decoder = png::Decoder::new(std::io::Cursor::new(ATLAS_PICTURE));
    let mut reader = decoder.read_info().expect("the atlas is a PNG");
    let mut texels = vec![0; reader.output_buffer_size().expect("a size")];
    let info = reader.next_frame(&mut texels).expect("the atlas reads");
    texels.truncate(info.buffer_size());
    levels(texels, info.width, info.height, ATLAS_LEVELS)
}

/// `texels`, RGBA `width` × `height`, followed by each smaller level, each the average of four texels
/// of the one before, `count` levels in all.
pub fn levels(texels: Vec<u8>, width: u32, height: u32, count: u32) -> Vec<u8> {
    let mut all = texels;
    let (mut from, mut w, mut h) = (0, width as usize, height as usize);
    for _ in 1..count {
        let (half_w, half_h) = ((w / 2).max(1), (h / 2).max(1));
        let mut next = Vec::with_capacity(half_w * half_h * 4);
        for y in 0..half_h {
            for x in 0..half_w {
                for c in 0..4 {
                    let at = |dx: usize, dy: usize| u32::from(all[from + (((2 * y + dy).min(h - 1)) * w + (2 * x + dx).min(w - 1)) * 4 + c]);
                    next.push(((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8);
                }
            }
        }
        from = all.len();
        all.extend_from_slice(&next);
        (w, h) = (half_w, half_h);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_atlas_and_its_smaller_levels_are_read_whole_and_each_level_averages_four_texels_of_the_last() {
        let atlas = atlas();
        let texels = atlas_texels();
        let whole: u32 = (0..ATLAS_LEVELS).map(|level| (atlas.width >> level) * (atlas.height >> level) * 4).sum();
        assert_eq!(texels.len(), whole as usize);
        let quad = vec![0, 0, 0, 0, 4, 8, 12, 16, 0, 0, 0, 0, 8, 8, 8, 8];
        assert_eq!(levels(quad, 2, 2, 2)[16..], [3, 4, 5, 6]);
    }
}
