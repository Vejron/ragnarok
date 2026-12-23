//! The insignia of a battle's ranks (GAME-MODES.md#ranks), after the Swedish army's shoulder marks: chevrons for the
//! junior ranks, buttons for the specialist officers and stars for the officers, a crown over them for the senior of
//! each, and stars on gold for the generals. The badge of the regiment under them is left out. Each is a slide with
//! strokes on it, so that either client draws it with what it draws lines with.

use shared::ranks::RANKS;

/// How wide a slide is and how round its corners, of its height.
pub const SLIDE_WIDTH: f32 = 0.56;
pub const SLIDE_CORNER: f32 = 0.07;

const CLOTH: u32 = 0x3d464b;
const GOLD: u32 = 0xffcf4a;
/// A general's stars, and the star on a button: dark enough to show on gold.
const ON_GOLD: u32 = 0x6e4a00;

/// A stroke with round ends, a dot where the two are one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    /// Its ends from the middle of the slide, x to the right and y up, and how wide it is, of the slide's height.
    pub from: [f32; 2],
    pub to: [f32; 2],
    pub width: f32,
    /// sRGB.
    pub colour: u32,
}

impl Stroke {
    /// It `times` larger, the whole slide's signs about its middle. To a thousandth, so that the browser's copy is
    /// the same whatever machine writes it.
    fn sized(self, times: f32) -> Self {
        let sized = |v: f32| (v * times * 1000.0).round() / 1000.0;
        Self { from: self.from.map(sized), to: self.to.map(sized), width: sized(self.width), ..self }
    }
}

/// A rank's insignia.
#[derive(Clone, Debug, PartialEq)]
pub struct Insignia {
    /// The colour of the slide, sRGB.
    pub slide: u32,
    pub strokes: Vec<Stroke>,
}

/// What is on a slide, one over another from its foot up.
#[derive(Clone, Copy)]
enum Sign {
    Chevron,
    Button,
    Star,
    Crown,
    Wreath,
}
use Sign::{Button, Chevron, Crown, Star, Wreath};

/// Each rank's signs, and whether it is a general's. In the order of `RANKS`.
const SIGNS: [(&[Sign], bool); RANKS.len()] = [
    (&[], false),
    (&[Chevron], false),
    (&[Chevron; 2], false),
    (&[Chevron; 3], false),
    (&[Chevron; 4], false),
    (&[Button], false),
    (&[Button; 2], false),
    (&[Button; 3], false),
    (&[Wreath, Button, Button, Button], false),
    (&[Button, Crown], false),
    (&[Button, Button, Crown], false),
    (&[Star], false),
    (&[Star; 2], false),
    (&[Star; 3], false),
    (&[Star, Crown], false),
    (&[Star, Star, Crown], false),
    (&[Star, Star, Star, Crown], false),
    (&[Star], true),
    (&[Star; 2], true),
    (&[Star; 3], true),
    (&[Star; 4], true),
];

/// How far apart the signs are, with four on a slide.
const STEP: f32 = 0.225;
/// How many times larger buttons, stars and crowns are where there are fewer.
const FEWER: f32 = 1.33;
/// From the middle of a star to its points.
const REACH: f32 = 0.105;

/// The insignia of `rank`, an index in `RANKS`; the highest's for one past them.
pub fn insignia(rank: usize) -> Insignia {
    let (signs, general) = SIGNS[rank.min(SIGNS.len() - 1)];
    let size = if signs.len() > 3 || matches!(signs, [Chevron, ..]) { 1.0 } else { FEWER };
    let foot = -STEP * signs.len().saturating_sub(1) as f32 / 2.0;
    let strokes = signs.iter().enumerate().flat_map(|(n, sign)| strokes(*sign, foot + STEP * n as f32, if general { ON_GOLD } else { GOLD })).map(|stroke| stroke.sized(size)).collect();
    Insignia { slide: if general { GOLD } else { CLOTH }, strokes }
}

/// `sign` with its middle at `y`.
fn strokes(sign: Sign, y: f32, colour: u32) -> Vec<Stroke> {
    let at = |[x, up]: [f32; 2]| [x, y + up];
    let line = |from: [f32; 2], to: [f32; 2], width: f32| Stroke { from: at(from), to: at(to), width, colour };
    let star = |reach: f32, width: f32, colour: u32| -> Vec<Stroke> {
        let point = |k: usize| {
            let (sin, cos) = (k as f32 * std::f32::consts::TAU / 5.0).sin_cos();
            [sin * reach, cos * reach]
        };
        (0..5).map(|k| Stroke { colour, ..line(point(k), point((k + 2) % 5), width) }).chain([Stroke { colour, ..line([0.0; 2], [0.0; 2], reach * 0.9) }]).collect()
    };
    match sign {
        Chevron => [-0.19, 0.19].map(|x| line([x, -0.07], [0.0, 0.07], 0.085)).to_vec(),
        Star => star(REACH, 0.04, colour),
        Button => std::iter::once(line([0.0; 2], [0.0; 2], 0.2)).chain(star(0.055, 0.02, ON_GOLD)).collect(),
        Crown => {
            // A band with three prongs, each with a pearl at its tip.
            let prongs = [([-0.08, -0.06], [-0.125, 0.045]), ([0.0, -0.06], [0.0, 0.075]), ([0.08, -0.06], [0.125, 0.045])];
            let pearls = prongs.map(|(_, tip)| line(tip, tip, 0.065));
            [line([-0.09, -0.06], [0.09, -0.06], 0.06)].into_iter().chain(prongs.map(|(foot, tip)| line(foot, tip, 0.05))).chain(pearls).collect()
        }
        // Two sprigs, open at the top round the button above.
        Wreath => {
            let sprig = [[0.0, -0.05], [0.09, -0.025], [0.16, 0.03], [0.19, 0.11]];
            sprig.windows(2).flat_map(|ends| [1.0, -1.0].map(|side| line([ends[0][0] * side, ends[0][1]], [ends[1][0] * side, ends[1][1]], 0.05))).collect()
        }
    }
}
