//! What the player reads in the world: panels of lines, words, icons and a map that hang where the
//! app puts them (the left wrist), drawn after everything else in the eyes' pass, all in one draw.
//!
//! A panel is a flat sheet of `Line`s. Most are shapes: the points within a distance of a box round a
//! segment, so a dot, a stroke, a bar, a ring and a plate with rounded corners are all one shape, and
//! its edge is worked out in the pixel from that distance. A letter or an icon is a box that shows
//! its cell of the atlas (`examples/atlas.rs`): a letter of a rounded font kept as how far each texel
//! is from its edge, drawn sharp at any size, and an icon as its picture. The map is a disc that
//! shows the world's map round a point, from the tiles `map::Map` keeps in the engine. A lens is a
//! disc that shows what the frame's scope sees.

use shared::quat::rotate;
use std::collections::HashMap;
use std::sync::OnceLock;

/// The lines every panel of a frame may hold together, at most: more are left out.
pub const MAX_MARKS: usize = 4096;

/// A shape on a panel, in the panel's own plane: metres from its middle, +x right and +y up. It covers
/// every point within `radius` of the box round the segment from `from` to `to` that reaches
/// `breadth` to each side of it: a stroke with round ends when `breadth` is 0, a dot when the two ends
/// are one, and a plate with corners rounded by `radius` otherwise. What it shows there is its `fill`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Line {
    pub from: [f32; 2],
    pub to: [f32; 2],
    pub radius: f32,
    pub breadth: f32,
    /// 0 for the whole shape, or how wide a band of its edge alone is drawn, metres: a ring, a frame.
    pub hollow: f32,
    /// Its colour, linear, and how much of what is behind it it hides, 0 to 1. A letter, an icon and
    /// the map are multiplied by it.
    pub colour: [f32; 4],
    pub fill: Fill,
}

/// What a line shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Fill {
    /// Its colour.
    #[default]
    Solid,
    /// A letter of the atlas, its cell's corners (left, top, right, bottom) as shares of the atlas: the
    /// line is a box with no radius, and the cell fills it.
    Letter([f32; 4]),
    /// An icon of the atlas, likewise.
    Picture([f32; 4]),
    /// The world's map: the point of the world at the line's middle, metres (x east, z south), and
    /// where in the world one metre to the panel's right lies from it, metres. One metre up the
    /// panel is that turned a quarter, so the map is never seen mirrored.
    Map { centre: [f32; 2], right: [f32; 2] },
    /// What the frame's scope sees (`engine::Scene::scope`), across a disc: the lens of a gun's scope.
    /// It is darker towards its rim, as a lens is, and dark glass in a frame with no scope.
    Scope,
}

impl Fill {
    /// Its kind as the shader reads it (`shape.w` of `Mark`), and the four numbers it carries.
    fn packed(self) -> (f32, [f32; 4]) {
        match self {
            Fill::Solid => (0.0, [0.0; 4]),
            Fill::Letter(cell) => (1.0, cell),
            Fill::Picture(cell) => (2.0, cell),
            Fill::Map { centre, right } => (3.0, [centre[0], centre[1], right[0], right[1]]),
            Fill::Scope => (4.0, [0.0; 4]),
        }
    }

    /// The fill `packed` gave `kind` and `data` for.
    fn unpacked(kind: f32, data: [f32; 4]) -> Self {
        match kind.round() as u32 {
            1 => Fill::Letter(data),
            2 => Fill::Picture(data),
            3 => Fill::Map { centre: [data[0], data[1]], right: [data[2], data[3]] },
            4 => Fill::Scope,
            _ => Fill::Solid,
        }
    }
}

/// How many little-endian floats a line is written as by `write_lines`.
const LINE_FLOATS: usize = 16;

/// `lines` as bytes, for a panel laid out in one program to be drawn by another (the quest crate's
/// `wrist` example and `shot`): each its two ends, radius, breadth, hollow band, colour, and what it
/// shows with the four numbers that carries, as little-endian floats.
pub fn write_lines(lines: &[Line]) -> Vec<u8> {
    lines
        .iter()
        .flat_map(|line| {
            let (kind, data) = line.fill.packed();
            let [r, g, b, a] = line.colour;
            [line.from[0], line.from[1], line.to[0], line.to[1], line.radius, line.breadth, line.hollow, r, g, b, a, kind, data[0], data[1], data[2], data[3]]
        })
        .flat_map(f32::to_le_bytes)
        .collect()
}

/// The lines `write_lines` wrote.
pub fn read_lines(bytes: &[u8]) -> Vec<Line> {
    bytes
        .chunks_exact(LINE_FLOATS * 4)
        .map(|line| {
            let f: [f32; LINE_FLOATS] = std::array::from_fn(|k| f32::from_le_bytes([line[k * 4], line[k * 4 + 1], line[k * 4 + 2], line[k * 4 + 3]]));
            Line { from: [f[0], f[1]], to: [f[2], f[3]], radius: f[4], breadth: f[5], hollow: f[6], colour: [f[7], f[8], f[9], f[10]], fill: Fill::unpacked(f[11], [f[12], f[13], f[14], f[15]]) }
        })
        .collect()
}

/// A colour as it is written (sRGB, 0xrrggbb) made linear, with `alpha`.
pub fn rgb(colour: u32, alpha: f32) -> [f32; 4] {
    let channel = |shift: u32| (((colour >> shift) & 0xff) as f32 / 255.0).powf(2.2);
    [channel(16), channel(8), channel(0), alpha]
}

/// How a line of text stands about the point it is written at: its left end, its middle or its right
/// end there, its foot on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Centre,
    Right,
}

/// The atlas, as `examples/atlas.rs` made it: the picture, RGBA, and the table of its cells.
const ATLAS_PICTURE: &[u8] = include_bytes!("hud/atlas.generated.png");
const ATLAS_TABLE: &[u8] = include_bytes!("hud/glyphs.generated.bin");
/// How many levels of the atlas the engine keeps, each half the last: the atlas's cells start and end
/// on whole eights of texels, so none of them blends two cells.
pub const ATLAS_LEVELS: u32 = 4;
/// The character an item's icon is kept under is this plus the item's id.
pub const ICONS_FROM: u32 = 0xE000;

/// A cell of the atlas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    /// Its corners, left, top, right and bottom, as shares of the atlas.
    pub corners: [f32; 4],
    /// Its width and height, texels.
    pub size: [f32; 2],
    /// From the pen to its left edge, and from the baseline up to its bottom edge, ems, and how far
    /// the pen moves on past it, ems. All 0 for an icon.
    pub left: f32,
    pub bottom: f32,
    pub advance: f32,
}

/// The atlas's table: the font's measures and every cell.
#[derive(Debug)]
pub struct Atlas {
    /// The atlas's width and height, texels.
    pub width: u32,
    pub height: u32,
    /// How many texels an em is, and the height of a capital, ems.
    pub em: f32,
    pub cap: f32,
    /// How many texels an icon's picture is across, and the clear border round it in its cell.
    pub icon: f32,
    pub border: f32,
    pub cells: HashMap<u32, Cell>,
}

/// The atlas's table, read once.
pub fn atlas() -> &'static Atlas {
    static ATLAS: OnceLock<Atlas> = OnceLock::new();
    ATLAS.get_or_init(|| {
        let decoder = png::Decoder::new(std::io::Cursor::new(ATLAS_PICTURE));
        let reader = decoder.read_info().expect("the atlas is a PNG");
        let (width, height) = (reader.info().width, reader.info().height);
        let table = ATLAS_TABLE;
        assert_eq!(&table[..4], b"HUDA", "the atlas's table");
        let float = |at: usize| f32::from_le_bytes(table[at..at + 4].try_into().expect("four bytes"));
        let short = |at: usize| f32::from(u16::from_le_bytes(table[at..at + 2].try_into().expect("two bytes")));
        let (em, cap, icon, border) = (float(4), float(12), float(16), float(20));
        let count = u32::from_le_bytes(table[24..28].try_into().expect("four bytes")) as usize;
        let cells = (0..count)
            .map(|k| {
                let at = 28 + k * 28;
                let code = u32::from_le_bytes(table[at..at + 4].try_into().expect("four bytes"));
                let (x, y, w, h) = (short(at + 4), short(at + 6), short(at + 8), short(at + 10));
                let corners = [x / width as f32, y / height as f32, (x + w) / width as f32, (y + h) / height as f32];
                (code, Cell { corners, size: [w, h], left: float(at + 12), bottom: float(at + 16), advance: float(at + 20) })
            })
            .collect();
        Atlas { width, height, em, cap, icon, border, cells }
    })
}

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

/// The cell `letter` is drawn from: its own, or `?`'s for one the atlas has not.
fn cell(letter: char) -> Option<&'static Cell> {
    let cells = &atlas().cells;
    cells.get(&(letter as u32)).or_else(|| cells.get(&('?' as u32)))
}

/// How wide `text` is written `height` tall (foot to cap), metres: the pen's advance over it.
pub fn width_of(text: &str, height: f32) -> f32 {
    let scale = height / atlas().cap;
    text.chars().filter_map(cell).map(|cell| cell.advance).sum::<f32>() * scale
}

/// The lines of one panel, made afresh each frame.
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub lines: Vec<Line>,
    /// Every piece of text written on it since it was last cleared, one to a line: what it says.
    said: String,
}

impl Sheet {
    /// Empties it for the next frame.
    pub fn clear(&mut self) {
        self.lines.clear();
        self.said.clear();
    }

    /// What has been written on it, a piece of text to a line.
    pub fn said(&self) -> &str {
        &self.said
    }

    /// A stroke `width` wide with round ends.
    pub fn line(&mut self, from: [f32; 2], to: [f32; 2], width: f32, colour: [f32; 4]) {
        self.lines.push(Line { from, to, radius: width * 0.5, breadth: 0.0, hollow: 0.0, colour, fill: Fill::Solid });
    }

    /// A round dot `width` across.
    pub fn dot(&mut self, at: [f32; 2], width: f32, colour: [f32; 4]) {
        self.line(at, at, width, colour);
    }

    /// A ring `width` across whose band is `band` wide.
    pub fn ring(&mut self, at: [f32; 2], width: f32, band: f32, colour: [f32; 4]) {
        self.lines.push(Line { from: at, to: at, radius: width * 0.5, breadth: 0.0, hollow: band, colour, fill: Fill::Solid });
    }

    /// A box `size` across and high about `centre`, its corners rounded by `corner`: filled, or with
    /// only a band `hollow` wide round its edge.
    pub fn plate(&mut self, centre: [f32; 2], size: [f32; 2], corner: f32, hollow: f32, colour: [f32; 4]) {
        let corner = corner.min(size[0] * 0.5).min(size[1] * 0.5);
        let reach = size[0] * 0.5 - corner;
        let from = [centre[0] - reach, centre[1]];
        let to = [centre[0] + reach, centre[1]];
        self.lines.push(Line { from, to, radius: corner, breadth: size[1] * 0.5 - corner, hollow, colour, fill: Fill::Solid });
    }

    /// A bar from `from`, `length` long to the right and `width` high, `share` of it (0 to 1) filled
    /// in `colour` and the rest in `empty`.
    pub fn bar(&mut self, from: [f32; 2], length: f32, width: f32, share: f32, colour: [f32; 4], empty: [f32; 4]) {
        let r = width * 0.5;
        let start = [from[0] + r, from[1]];
        let end = [from[0] + length - r, from[1]];
        self.line(start, end, width, empty);
        let share = share.clamp(0.0, 1.0);
        if share > 0.0 {
            self.line(start, [start[0] + (end[0] - start[0]) * share, from[1]], width, colour);
        }
    }

    /// `text` written `height` tall (foot to cap) at `at`, standing about it as `align` says. Gives
    /// how wide it is, metres.
    pub fn text(&mut self, at: [f32; 2], height: f32, colour: [f32; 4], text: &str, align: Align) -> f32 {
        self.said.push_str(text);
        self.said.push('\n');
        let width = width_of(text, height);
        let mut pen = match align {
            Align::Left => at[0],
            Align::Centre => at[0] - width * 0.5,
            Align::Right => at[0] - width,
        };
        let atlas = atlas();
        let scale = height / atlas.cap;
        for letter in text.chars() {
            let Some(cell) = cell(letter) else { continue };
            if cell.size[0] > 0.0 {
                let (w, h) = (cell.size[0] / atlas.em * scale, cell.size[1] / atlas.em * scale);
                let left = pen + cell.left * scale;
                let middle = at[1] + cell.bottom * scale + h * 0.5;
                self.lines.push(Line { from: [left, middle], to: [left + w, middle], radius: 0.0, breadth: h * 0.5, hollow: 0.0, colour, fill: Fill::Letter(cell.corners) });
            }
            pen += cell.advance * scale;
        }
        width
    }

    /// Item `item`'s icon, `size` across about `centre`, multiplied by `colour`: white for its own
    /// colours. Gives whether the atlas has one.
    pub fn icon(&mut self, item: u8, centre: [f32; 2], size: f32, colour: [f32; 4]) -> bool {
        let atlas = atlas();
        let Some(cell) = atlas.cells.get(&(ICONS_FROM + u32::from(item))) else { return false };
        let half = size * 0.5 * (atlas.icon + 2.0 * atlas.border) / atlas.icon;
        self.lines.push(Line { from: [centre[0] - half, centre[1]], to: [centre[0] + half, centre[1]], radius: 0.0, breadth: half, hollow: 0.0, colour, fill: Fill::Picture(cell.corners) });
        true
    }

    /// The world's map in a disc `width` across about `centre`, `metres` of the world across it, round
    /// the world's point `world` (x east, z south), turned so its north lies along `north`, a unit
    /// vector in the panel's plane. Multiplied by `colour`.
    pub fn map(&mut self, centre: [f32; 2], width: f32, metres: f32, world: [f32; 2], north: [f32; 2], colour: [f32; 4]) {
        // East lies a quarter turn clockwise from north as the map is seen, so one metre to the
        // panel's right is, in the world (x east, z south), `scale` times (north.y, -north.x).
        let scale = metres / width;
        let right = [north[1] * scale, -north[0] * scale];
        self.lines.push(Line { from: centre, to: centre, radius: width * 0.5, breadth: 0.0, hollow: 0.0, colour, fill: Fill::Map { centre: world, right } });
    }

    /// A scope's lens, a disc `width` across about `centre` that shows what the frame's scope sees,
    /// its top up the panel. Multiplied by `colour`.
    pub fn lens(&mut self, centre: [f32; 2], width: f32, colour: [f32; 4]) {
        self.lines.push(Line { from: centre, to: centre, radius: width * 0.5, breadth: 0.0, hollow: 0.0, colour, fill: Fill::Scope });
    }
}

/// A sheet hung in the world: where its middle is, metres, how it is turned (a unit quaternion x, y,
/// z, w that takes its +x to its right, +y to its up and +z out of its face), and how much of it shows,
/// 0 to 1.
#[derive(Clone, Copy, Debug)]
pub struct Panel<'a> {
    pub position: [f64; 3],
    pub orientation: [f32; 4],
    pub fade: f32,
    pub lines: &'a [Line],
}

/// A line as the shaders read it (`Mark` in `world.wgsl`), 96 bytes: its middle about the frame's
/// origin and half its length; the unit vector along it and its radius; the unit vector across it in
/// the panel's plane and its breadth; its colour; how wide its hollow band is and in w what it shows
/// (`Fill::packed`); and the four numbers its fill carries.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mark {
    pub centre: [f32; 4],
    pub along: [f32; 4],
    pub across: [f32; 4],
    pub colour: [f32; 4],
    pub shape: [f32; 4],
    pub fill: [f32; 4],
}

/// The lines of `panels` as marks for a frame drawn about `origin`, written into `out`, no more than
/// `MAX_MARKS`. A panel that does not show adds none.
pub fn marks(origin: [f64; 3], panels: &[Panel], out: &mut Vec<Mark>) {
    out.clear();
    for panel in panels.iter().filter(|panel| panel.fade > 0.0) {
        let middle: [f32; 3] = std::array::from_fn(|k| (panel.position[k] - origin[k]) as f32);
        let right = rotate(panel.orientation, [1.0, 0.0, 0.0]);
        for line in panel.lines.iter().take(MAX_MARKS - out.len()) {
            let centre = [(line.from[0] + line.to[0]) * 0.5, (line.from[1] + line.to[1]) * 0.5];
            let way = [line.to[0] - line.from[0], line.to[1] - line.from[1]];
            let length = way[0].hypot(way[1]);
            let along = if length > 1e-6 { rotate(panel.orientation, [way[0] / length, way[1] / length, 0.0]) } else { right };
            let across = if length > 1e-6 { rotate(panel.orientation, [-way[1] / length, way[0] / length, 0.0]) } else { rotate(panel.orientation, [0.0, 1.0, 0.0]) };
            let at = rotate(panel.orientation, [centre[0], centre[1], 0.0]);
            let (kind, fill) = line.fill.packed();
            out.push(Mark {
                centre: [middle[0] + at[0], middle[1] + at[1], middle[2] + at[2], length * 0.5],
                along: [along[0], along[1], along[2], line.radius],
                across: [across[0], across[1], across[2], line.breadth],
                colour: [line.colour[0], line.colour[1], line.colour[2], line.colour[3] * panel.fade.min(1.0)],
                shape: [line.hollow, 0.0, 0.0, kind],
                fill,
            });
        }
        if out.len() >= MAX_MARKS {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_atlas_holds_every_letter_written_and_the_items_icons_and_draws_a_character_it_lacks_as_a_question_mark() {
        let atlas = atlas();
        for letter in "AZaz09ÅÄÖåäöÉ×/%?! ".chars() {
            assert!(atlas.cells.contains_key(&(letter as u32)), "{letter}");
        }
        for item in [shared::items::ITEM_AK5, shared::items::ITEM_REVOLVER, shared::items::ITEM_GRENADE, shared::items::ITEM_BANDAGE] {
            assert!(atlas.cells.contains_key(&(ICONS_FROM + u32::from(item))), "item {item}'s icon");
        }
        for cell in atlas.cells.values() {
            assert!(cell.corners.iter().all(|share| (0.0..=1.0).contains(share)) && cell.corners[0] <= cell.corners[2] && cell.corners[1] <= cell.corners[3], "{cell:?}");
        }
        let mut sheet = Sheet::default();
        sheet.text([0.0, 0.0], 0.01, rgb(0xffffff, 1.0), "Ж", Align::Left);
        let mut question = Sheet::default();
        question.text([0.0, 0.0], 0.01, rgb(0xffffff, 1.0), "?", Align::Left);
        assert_eq!(sheet.lines, question.lines);
        assert!(sheet.icon(shared::items::ITEM_AK5, [0.0, 0.0], 0.01, rgb(0xffffff, 1.0)));
        assert!(matches!(sheet.lines.last().map(|line| line.fill), Some(Fill::Picture(_))));
        assert!(!sheet.icon(0, [0.0, 0.0], 0.01, rgb(0xffffff, 1.0)), "nothing in hand has no icon");
    }

    #[test]
    fn the_atlas_and_its_smaller_levels_are_read_whole_and_each_level_averages_four_texels_of_the_last() {
        let atlas = atlas();
        let texels = atlas_texels();
        let whole: u32 = (0..ATLAS_LEVELS).map(|level| (atlas.width >> level) * (atlas.height >> level) * 4).sum();
        assert_eq!(texels.len(), whole as usize);
        let quad = vec![0, 0, 0, 0, 4, 8, 12, 16, 0, 0, 0, 0, 8, 8, 8, 8];
        assert_eq!(levels(quad, 2, 2, 2)[16..], [3, 4, 5, 6]);
    }

    #[test]
    fn text_is_as_wide_as_its_letters_advance_and_stands_about_its_point_as_aligned() {
        let height = 0.006;
        let eight = atlas().cells[&('8' as u32)].advance * height / atlas().cap;
        assert!((width_of("88", height) - 2.0 * eight).abs() < 1e-7);
        let mut sheet = Sheet::default();
        let width = sheet.text([0.05, 0.0], height, rgb(0xffffff, 1.0), "Hp 87", Align::Right);
        let rightmost = sheet.lines.iter().map(|line| line.to[0]).fold(f32::MIN, f32::max);
        let leftmost = sheet.lines.iter().map(|line| line.from[0]).fold(f32::MAX, f32::min);
        // A letter's cell reaches past its ink by the atlas's spread, and its ink stands back from
        // its advance by a little: within a third of the height of the point either way.
        assert!((rightmost - 0.05).abs() < height * 0.35, "its right end is at the point: {rightmost}");
        assert!((leftmost - (0.05 - width)).abs() < height * 0.35, "its left end a width before it: {leftmost}");
        let capital = sheet.lines[0];
        assert!(capital.from[1] - capital.breadth < 0.0 && capital.from[1] + capital.breadth > height, "the H stands on the line and reaches the cap: {capital:?}");
        assert_eq!(sheet.lines.len(), 4, "a space draws nothing");
        assert_eq!(sheet.said(), "Hp 87\n");
        sheet.clear();
        assert!(sheet.lines.is_empty() && sheet.said().is_empty());
    }

    #[test]
    fn a_panels_lines_are_turned_and_moved_with_it_into_the_frame_and_one_that_does_not_show_adds_none() {
        let mut sheet = Sheet::default();
        sheet.line([0.0, 0.0], [0.1, 0.0], 0.002, rgb(0xff0000, 0.5));
        sheet.dot([0.0, 0.05], 0.004, rgb(0xffffff, 1.0));
        sheet.map([0.0, 0.0], 0.06, 300.0, [120.0, -40.0], [0.0, 1.0], rgb(0xffffff, 1.0));
        // Turned a quarter about +y: its right is the world's -z, and its face looks along +x.
        let quarter = [0.0, std::f32::consts::FRAC_PI_4.sin(), 0.0, std::f32::consts::FRAC_PI_4.cos()];
        let panel = Panel { position: [100.0, 2.0, 50.0], orientation: quarter, fade: 0.5, lines: &sheet.lines };
        let mut out = Vec::new();
        marks([100.0, 0.0, 50.0], &[panel], &mut out);
        assert_eq!(out.len(), 3);
        let stroke = out[0];
        assert!((stroke.centre[0]).abs() < 1e-6 && (stroke.centre[1] - 2.0).abs() < 1e-6 && (stroke.centre[2] + 0.05).abs() < 1e-6, "{stroke:?}");
        assert!((stroke.centre[3] - 0.05).abs() < 1e-6 && (stroke.along[2] + 1.0).abs() < 1e-6 && (stroke.across[1] - 1.0).abs() < 1e-6);
        assert!((stroke.colour[3] - 0.25).abs() < 1e-6, "faded with its panel");
        assert_eq!(out[1].centre[3], 0.0, "a dot has no length");
        assert_eq!(out[0].shape[3], 0.0, "a shape");
        // North up the panel: its right is east, 300 m over 6 cm.
        assert_eq!((out[2].shape[3], out[2].fill), (3.0, [120.0, -40.0, 5000.0, 0.0]), "the map");
        marks([0.0; 3], &[Panel { fade: 0.0, ..panel }], &mut out);
        assert!(out.is_empty());
        sheet.text([0.0, 0.0], 0.01, rgb(0xffffff, 1.0), "Å", Align::Left);
        sheet.icon(shared::items::ITEM_GRENADE, [0.0, 0.0], 0.01, rgb(0xffffff, 1.0));
        assert_eq!(read_lines(&write_lines(&sheet.lines)), sheet.lines, "written and read back for another program");
    }
}
