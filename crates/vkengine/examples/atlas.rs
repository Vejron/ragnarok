//! Makes the HUD's atlas (`vkengine::hud`): the letters of a rounded font as distance fields and the
//! hotbar's item icons as pictures, packed into one image, and the table that says where each is.
//!
//! ```sh
//! cargo run -p vkengine --example atlas
//! ```
//!
//! It reads the font in `tools/hud/` (Nunito, under the SIL Open Font License beside it) and the
//! browser's icons (`client/src/hotbarIcons.ts`), and writes `crates/vkengine/src/hud/atlas.generated.png`
//! and `glyphs.generated.bin`. Run it again after changing either, or the characters below.
//!
//! A letter's texel holds, in its alpha, how far the texel is from the letter's edge: 0.5 on it, more
//! inside, reaching 0 and 1 `SPREAD` texels out and in. The shader draws the edge sharp from that at
//! any size. Its colour channels are white. An icon's texels are its picture, its colour multiplied by
//! its alpha. Every cell starts and ends on a multiple of eight texels, so the atlas's smaller levels
//! (`hud::ATLAS_LEVELS`) never blend two cells.

use anyhow::{Context, Result, bail};
use resvg::{tiny_skia, usvg};
use std::path::Path;
use ttf_parser::{Face, OutlineBuilder, Tag};

/// The characters the atlas holds besides the printable ASCII ones.
const MORE: &str = "ÅÄÖåäöÜüÉéØøÆæ×·–—…°";
/// How many texels an em of the font is, how far from its edge a letter's distance reaches, in
/// texels, and how many times finer its outline is drawn before the distances are measured.
const EM: f32 = 48.0;
const SPREAD: f32 = 6.0;
const FINER: usize = 8;
/// The font's weight, on its scale from 200 to 1000: between bold and extra bold, as the browser's
/// HUD writes in a rounded face at 700 to 800.
const WEIGHT: f32 = 750.0;
/// How many texels an icon is drawn across, and the clear border round it.
const ICON: u32 = 64;
const BORDER: u32 = 4;
/// The width of the atlas, texels.
const WIDTH: u32 = 1024;
/// The first character an icon is kept under: an item's icon is this plus its id.
const ICONS_FROM: u32 = 0xE000;

/// A cell to be packed: its pixels (RGBA, premultiplied), its size, and what the table says of it.
struct Cell {
    code: u32,
    pixels: Vec<u8>,
    width: u32,
    height: u32,
    /// From the pen to the cell's left edge and from the baseline up to its bottom edge, and the pen's
    /// advance past it, ems; for an icon, all zero.
    left: f32,
    bottom: f32,
    advance: f32,
    picture: bool,
}

/// The outline of a glyph as a path, scaled to `scale` texels a font unit with y down from `top`
/// and x from `left`, in font units.
struct Outline {
    builder: tiny_skia::PathBuilder,
    scale: f32,
    left: f32,
    top: f32,
}

impl Outline {
    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        ((x - self.left) * self.scale, (self.top - y) * self.scale)
    }
}

impl OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.at(x, y);
        self.builder.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.at(x, y);
        self.builder.line_to(x, y);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (x1, y1) = self.at(x1, y1);
        let (x, y) = self.at(x, y);
        self.builder.quad_to(x1, y1, x, y);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (x1, y1) = self.at(x1, y1);
        let (x2, y2) = self.at(x2, y2);
        let (x, y) = self.at(x, y);
        self.builder.cubic_to(x1, y1, x2, y2, x, y);
    }
    fn close(&mut self) {
        self.builder.close();
    }
}

/// The squared distance from each point of a row to the nearest point where `f` was 0, by the lower
/// envelope of parabolas (Felzenszwalb and Huttenlocher), in place. `f` is 0 or a great distance.
fn row_distances(f: &mut [f64], v: &mut [usize], z: &mut [f64]) {
    let n = f.len();
    let mut k = 0;
    v[0] = 0;
    z[0] = f64::NEG_INFINITY;
    z[1] = f64::INFINITY;
    for q in 1..n {
        let mut s;
        loop {
            let p = v[k];
            s = ((f[q] + (q * q) as f64) - (f[p] + (p * p) as f64)) / (2.0 * (q as f64 - p as f64));
            if s > z[k] {
                break;
            }
            k -= 1;
        }
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = f64::INFINITY;
    }
    let copy = f.to_vec();
    k = 0;
    for (q, out) in f.iter_mut().enumerate() {
        while z[k + 1] < q as f64 {
            k += 1;
        }
        let p = v[k];
        *out = (q as f64 - p as f64).powi(2) + copy[p];
    }
}

/// The distance from each texel of a `width` × `height` grid to the nearest texel where `on` is true,
/// texels.
fn distances(on: &[bool], width: usize, height: usize) -> Vec<f32> {
    const FAR: f64 = 1e12;
    let mut grid: Vec<f64> = on.iter().map(|&on| if on { 0.0 } else { FAR }).collect();
    let longest = width.max(height);
    let (mut line, mut v, mut z) = (vec![0.0; longest], vec![0; longest], vec![0.0; longest + 1]);
    for y in 0..height {
        line[..width].copy_from_slice(&grid[y * width..(y + 1) * width]);
        if line[..width].iter().any(|&d| d < FAR) {
            row_distances(&mut line[..width], &mut v, &mut z);
        }
        grid[y * width..(y + 1) * width].copy_from_slice(&line[..width]);
    }
    for x in 0..width {
        for y in 0..height {
            line[y] = grid[y * width + x];
        }
        if line[..height].iter().any(|&d| d < FAR) {
            row_distances(&mut line[..height], &mut v, &mut z);
        }
        for y in 0..height {
            grid[y * width + x] = line[y];
        }
    }
    grid.into_iter().map(|d| d.sqrt() as f32).collect()
}

/// A character's cell: its outline drawn `FINER` times finer, the distance of each texel from its
/// edge measured there, and every `FINER`th one kept.
fn letter(face: &Face, code: char) -> Result<Cell> {
    let id = face.glyph_index(code).with_context(|| format!("the font has no {code:?}"))?;
    let per_em = f32::from(face.units_per_em());
    let advance = f32::from(face.glyph_hor_advance(id).unwrap_or(0)) / per_em;
    let margin = SPREAD / EM * per_em;
    let mut outline = Outline { builder: tiny_skia::PathBuilder::new(), scale: 0.0, left: 0.0, top: 0.0 };
    let Some(bounds) = face.outline_glyph(id, &mut outline) else {
        // A space: nothing to draw, only its advance.
        return Ok(Cell { code: code as u32, pixels: Vec::new(), width: 0, height: 0, left: 0.0, bottom: 0.0, advance, picture: false });
    };
    // The cell reaches `SPREAD` texels past the outline's bounds, rounded out to whole eights.
    let texel = per_em / EM;
    let snap = |units: f32| (units / texel / 8.0).ceil() as u32 * 8;
    let width = snap(f32::from(bounds.x_max - bounds.x_min) + 2.0 * margin);
    let height = snap(f32::from(bounds.y_max - bounds.y_min) + 2.0 * margin);
    let left = f32::from(bounds.x_min) - margin;
    let bottom = f32::from(bounds.y_min) - margin;
    let top = bottom + height as f32 * texel;
    let scale = EM * FINER as f32 / per_em;
    let mut outline = Outline { builder: tiny_skia::PathBuilder::new(), scale, left, top };
    face.outline_glyph(id, &mut outline);
    let path = outline.builder.finish().context("an empty outline")?;
    let (fine_w, fine_h) = (width as usize * FINER, height as usize * FINER);
    let mut mask = tiny_skia::Mask::new(fine_w as u32, fine_h as u32).context("a mask")?;
    mask.fill_path(&path, tiny_skia::FillRule::Winding, false, tiny_skia::Transform::identity());
    let inside: Vec<bool> = mask.data().iter().map(|&a| a > 127).collect();
    let outside: Vec<bool> = inside.iter().map(|&on| !on).collect();
    let to_inside = distances(&inside, fine_w, fine_h);
    let to_outside = distances(&outside, fine_w, fine_h);
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height as usize {
        for x in 0..width as usize {
            let k = (y * FINER + FINER / 2) * fine_w + x * FINER + FINER / 2;
            // Signed, texels of the atlas: negative inside.
            let signed = if inside[k] { -(to_outside[k] - 0.5) } else { to_inside[k] - 0.5 } / FINER as f32;
            let alpha = (0.5 - signed / (2.0 * SPREAD)).clamp(0.0, 1.0);
            pixels.extend_from_slice(&[255, 255, 255, (alpha * 255.0).round() as u8]);
        }
    }
    Ok(Cell { code: code as u32, pixels, width, height, left: left / per_em, bottom: bottom / per_em, advance, picture: false })
}

/// An item's icon, its SVG drawn `ICON` texels across in white, with a clear border.
fn icon(item: u32, inside: &str) -> Result<Cell> {
    let svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="{ICON}" height="{ICON}" color="#ffffff">{inside}</svg>"##);
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default(), &usvg::Resolvers::default()).with_context(|| format!("item {item}'s icon"))?;
    let side = ICON + 2 * BORDER;
    let mut pixmap = tiny_skia::Pixmap::new(side, side).context("a pixmap")?;
    resvg::render(&tree, tiny_skia::Transform::from_translate(BORDER as f32, BORDER as f32), &mut pixmap.as_mut());
    Ok(Cell { code: ICONS_FROM + item, pixels: pixmap.data().to_vec(), width: side, height: side, left: 0.0, bottom: 0.0, advance: 0.0, picture: true })
}

/// The browser's icons: each item's id and the inside of its SVG, read from `hotbarIcons.ts`.
fn icons(source: &str) -> Result<Vec<(u32, String)>> {
    let mut found = Vec::new();
    for line in source.lines() {
        let line = line.trim();
        let Some((id, rest)) = line.split_once(": '") else { continue };
        let Ok(id) = id.parse::<u32>() else { continue };
        let inside = rest.strip_suffix("',").or_else(|| rest.strip_suffix('\'')).with_context(|| format!("item {id}'s icon is on one line"))?;
        found.push((id, inside.to_owned()));
    }
    if found.is_empty() {
        bail!("no icons in hotbarIcons.ts");
    }
    Ok(found)
}

fn main() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let font = std::fs::read(root.join("tools/hud/Nunito.ttf")).context("tools/hud/Nunito.ttf")?;
    let mut face = Face::parse(&font, 0)?;
    face.set_variation(Tag::from_bytes(b"wght"), WEIGHT).context("the font has no weights")?;
    let per_em = f32::from(face.units_per_em());
    let cap = f32::from(face.capital_height().context("the font has no cap height")?) / per_em;

    let mut cells = Vec::new();
    for code in (' '..='~').chain(MORE.chars()) {
        cells.push(letter(&face, code)?);
    }
    for (item, inside) in icons(&std::fs::read_to_string(root.join("client/src/hotbarIcons.ts"))?)? {
        cells.push(icon(item, &inside)?);
    }

    // Packed in shelves, the tallest first, each cell on a multiple of eight texels.
    let mut order: Vec<usize> = (0..cells.len()).collect();
    order.sort_by_key(|&k| std::cmp::Reverse((cells[k].height, cells[k].width)));
    let mut places = vec![(0u32, 0u32); cells.len()];
    let (mut x, mut y, mut shelf) = (0, 0, 0);
    for &k in &order {
        let cell = &cells[k];
        if cell.width == 0 {
            continue;
        }
        if x + cell.width > WIDTH {
            (x, y, shelf) = (0, y + shelf, 0);
        }
        places[k] = (x, y);
        x += cell.width;
        shelf = shelf.max(cell.height);
    }
    let height = (y + shelf).div_ceil(64) * 64;
    let mut atlas = vec![0u8; (WIDTH * height * 4) as usize];
    for (cell, &(x, y)) in cells.iter().zip(&places) {
        for row in 0..cell.height {
            let from = (row * cell.width * 4) as usize;
            let to = (((y + row) * WIDTH + x) * 4) as usize;
            atlas[to..to + (cell.width * 4) as usize].copy_from_slice(&cell.pixels[from..from + (cell.width * 4) as usize]);
        }
    }

    let out = root.join("crates/vkengine/src/hud");
    std::fs::create_dir_all(&out)?;
    let file = std::fs::File::create(out.join("atlas.generated.png"))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), WIDTH, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::High);
    encoder.write_header()?.write_image_data(&atlas)?;

    // The table: a header, then a record a cell (`hud::Atlas`).
    let mut table = Vec::new();
    table.extend_from_slice(b"HUDA");
    for value in [EM, SPREAD, cap, ICON as f32, BORDER as f32] {
        table.extend_from_slice(&value.to_le_bytes());
    }
    table.extend_from_slice(&(cells.len() as u32).to_le_bytes());
    for (cell, &(x, y)) in cells.iter().zip(&places) {
        table.extend_from_slice(&cell.code.to_le_bytes());
        for value in [x, y, cell.width, cell.height] {
            table.extend_from_slice(&(value as u16).to_le_bytes());
        }
        for value in [cell.left, cell.bottom, cell.advance] {
            table.extend_from_slice(&value.to_le_bytes());
        }
        table.extend_from_slice(&[u8::from(cell.picture), 0, 0, 0]);
    }
    std::fs::write(out.join("glyphs.generated.bin"), table)?;
    println!("{} cells in {WIDTH}×{height}", cells.len());
    Ok(())
}
