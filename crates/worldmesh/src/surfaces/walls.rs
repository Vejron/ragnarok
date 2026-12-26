//! What walls and roofs are built of: a small square picture that repeats for each pattern a building's faces
//! can have (`buildings::surface`), of how the surface tips there, how light it is and how much of it is
//! mortar. The shader lays each out by the metre along a face and gives every board, brick and tile a shade
//! of its own over it (`wallsLook` in the browser's engine). A picture's x runs along the wall or across the
//! roof, its y up the wall or down the roof.

use super::{Dice, Relief, SIDE, lumps, streaks};

/// A picture's size and depth.
struct Cut {
    /// How far it reaches along and up, metres (`WALL_SIZES` in `walls.wgsl.ts`).
    metres: [f32; 2],
    /// How far its highest stands over its lowest, metres.
    deep: f32,
    /// How dark a hollow as deep as that is.
    dark: f32,
}

/// How many of the patterns have a picture: 1, upright boards, to 9, wooden shingles.
pub const PICTURES: usize = 9;

/// Every picture's size and depth, in the order of the patterns.
const CUTS: [Cut; PICTURES] = [
    // Upright boards, eight across, with a batten over each joint.
    Cut { metres: [1.52, 4.0], deep: 0.022, dark: 0.9 },
    // Lap boards, eight up.
    Cut { metres: [4.0, 1.32], deep: 0.018, dark: 0.5 },
    // Brick, eight along and 24 courses.
    Cut { metres: [2.0, 1.8], deep: 0.008, dark: 0.45 },
    Cut { metres: [3.0, 3.0], deep: 0.007, dark: 0.2 },
    // Tiles, eight across and six courses down.
    Cut { metres: [1.76, 1.98], deep: 0.055, dark: 1.3 },
    // Sheet, four seams across.
    Cut { metres: [2.0, 2.0], deep: 0.022, dark: 0.5 },
    // Felt, in lengths a metre wide.
    Cut { metres: [2.0, 2.0], deep: 0.006, dark: 0.5 },
    // Cut stone, five along and nine courses.
    Cut { metres: [3.0, 2.88], deep: 0.014, dark: 0.6 },
    // Shingles, 16 across and ten courses down.
    Cut { metres: [1.92, 1.8], deep: 0.02, dark: 0.8 },
];

/// How light a picture is on average, of the paint: its gaps and joints are darker than it.
const LEVEL: f32 = 0.95;

/// From 0 at `from` to 1 at `to`, smoothly.
fn rise(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `count` random numbers, looked up by any whole number.
fn shuffled(count: usize, dice: &mut Dice) -> impl Fn(usize) -> f32 + use<> {
    let rolls: Vec<f32> = (0..count).map(|_| dice.roll()).collect();
    move |i| rolls[i % count]
}

/// A picture whose texel `at`, so far along and up it (0 to 1), has the height (0 to 1), light and mortar `of` says.
fn drawn(of: impl Fn(usize, f32, f32) -> [f32; 3]) -> Relief {
    let mut made = Relief { height: Vec::with_capacity(SIDE * SIDE), light: Vec::with_capacity(SIDE * SIDE), tint: Vec::with_capacity(SIDE * SIDE) };
    for at in 0..SIDE * SIDE {
        let [height, light, mortar] = of(at, ((at % SIDE) as f32 + 0.5) / SIDE as f32, ((at / SIDE) as f32 + 0.5) / SIDE as f32);
        made.height.push(height);
        made.light.push(light);
        made.tint.push(mortar);
    }
    made
}

/// `x` of a cell's `count` along a side: which it is in and how far across it.
fn cell(x: f32, count: usize) -> (usize, f32) {
    let x = x * count as f32;
    (x as usize % count, x.fract())
}

fn upright(dice: &mut Dice) -> Relief {
    let (coarse, fine) = (streaks([48, 5], dice), streaks([190, 12], dice));
    drawn(|at, u, _| {
        let across = cell(u, 8).1 * 0.19;
        let grain = 0.5 * coarse[at] + 0.5 * fine[at];
        // The batten over the joint stands proud of the boards either side of it.
        let batten = rise(0.0, 0.006, across) * (1.0 - rise(0.042, 0.048, across));
        // A line of shadow where it lies on them.
        let line = 1.0 - rise(0.0, 0.007, across.min(0.19 - across).min((across - 0.05).abs()));
        [0.3 + 0.55 * batten + 0.12 * grain, (0.9 + 0.2 * grain) * (1.0 - 0.4 * line), 0.0]
    })
}

fn lap(dice: &mut Dice) -> Relief {
    let (coarse, fine) = (streaks([5, 48], dice), streaks([12, 190], dice));
    let joints = shuffled(8, dice);
    drawn(|at, u, v| {
        let (row, up) = cell(v, 8);
        let grain = 0.5 * coarse[at] + 0.5 * fine[at];
        // Each leans out over the one below, which is in its shadow at the top.
        let shadow = 0.5 * rise(0.86, 0.97, up);
        let joint = 1.0 - rise(0.004, 0.012, (u - 0.1 - 0.8 * joints(row)).abs() * 4.0);
        [0.9 * (1.0 - up) + 0.08 * grain - 0.1 * joint, (0.92 + 0.16 * grain) * (1.0 - shadow) * (1.0 - 0.45 * joint), 0.0]
    })
}

fn brick(dice: &mut Dice) -> Relief {
    let (rough, fine) = (lumps(60, dice), lumps(170, dice));
    let proud = shuffled(8 * 24, dice);
    drawn(|at, u, v| {
        let (course, up) = cell(v, 24);
        let (brick, along) = cell(u + 0.0625 * (course % 2) as f32, 8);
        let edge = (along.min(1.0 - along) * 0.25).min(up.min(1.0 - up) * 0.075);
        let face = rise(0.003, 0.0085, edge);
        let grit = 0.6 * rough[at] + 0.4 * fine[at];
        [face * (0.7 + 0.2 * proud(course * 8 + brick)) + 0.12 * grit, 0.9 + 0.2 * grit, 1.0 - rise(0.003, 0.0075, edge)]
    })
}

fn render(dice: &mut Dice) -> Relief {
    let layers = [lumps(4, dice), lumps(17, dice), lumps(60, dice), lumps(180, dice)];
    drawn(|at, _, _| {
        let [broad, trowel, grit, fine] = [0, 1, 2, 3].map(|k| layers[k][at]);
        [0.5 * trowel + 0.2 * grit + 0.3 * fine, 0.92 + 0.09 * broad + 0.05 * trowel + 0.02 * fine, 0.0]
    })
}

fn tiles(dice: &mut Dice) -> Relief {
    let (blotch, fine) = (lumps(24, dice), lumps(150, dice));
    let laid = shuffled(8 * 6, dice);
    drawn(|at, u, v| {
        let (tile, across) = cell(u, 8);
        let own = laid(tile * 6 + (v * 6.0) as usize);
        let (_, down) = cell(v + 0.004 * (own - 0.5), 6);
        // A pantile: a roll up one side of it, and a shallow trough. Each course lies over the next one down.
        let wave = if across < 0.42 { (across / 0.42 * std::f32::consts::PI).sin().powi(2) } else { -0.12 * ((across - 0.42) / 0.58 * std::f32::consts::PI).sin() };
        let shadow = 0.6 * (1.0 - rise(0.02, 0.17, down));
        let trough = 0.3 * rise(0.3, -0.12, wave);
        [0.12 + 0.45 * wave + 0.36 * down + 0.05 * own, (0.9 + 0.12 * blotch[at] + 0.08 * fine[at]) * (1.0 - shadow) * (1.0 - trough), 0.0]
    })
}

fn sheet(dice: &mut Dice) -> Relief {
    let (buckled, stain) = (lumps(6, dice), streaks([40, 5], dice));
    drawn(|at, u, v| {
        let across = cell(u, 4).1;
        // A standing seam between each two sheets, and a fold across them all where the next length begins.
        let beside = across.min(1.0 - across) * 0.5;
        let seam = 1.0 - rise(0.005, 0.013, beside);
        let shadow = 0.45 * (1.0 - rise(0.02, 0.035, beside)) * (1.0 - seam);
        let fold = 1.0 - rise(0.004, 0.014, (v - 0.5).abs() * 2.0);
        [0.25 * buckled[at] + 0.72 * seam + 0.1 * fold, (0.95 + 0.08 * stain[at] + 0.25 * seam) * (1.0 - 0.15 * fold) * (1.0 - shadow), 0.0]
    })
}

fn felt(dice: &mut Dice) -> Relief {
    let (broad, patch, grit) = (lumps(3, dice), lumps(9, dice), lumps(200, dice));
    drawn(|at, u, _| {
        let across = cell(u, 2).1;
        // One length lies a hand over the next, its edge sealed in a darker line.
        let over = 1.0 - rise(0.09, 0.1, across);
        let seal = 1.0 - rise(0.006, 0.02, (across - 0.095).abs());
        [0.35 * over + 0.2 * patch[at] + 0.35 * grit[at], (0.86 + 0.1 * broad[at] + 0.1 * patch[at] + 0.1 * grit[at]) * (1.0 - 0.3 * seal), 0.0]
    })
}

fn ashlar(dice: &mut Dice) -> Relief {
    let (blotch, rough, fine) = (lumps(9, dice), lumps(48, dice), lumps(160, dice));
    drawn(|at, u, v| {
        let (course, up) = cell(v, 9);
        let along = cell(u + (course % 3) as f32 / 15.0, 5).1;
        let edge = (along.min(1.0 - along) * 0.6).min(up.min(1.0 - up) * 0.32);
        let worn = 0.5 * rough[at] + 0.5 * fine[at];
        [0.65 * rise(0.002, 0.018, edge) + 0.35 * worn, (0.88 + 0.12 * blotch[at] + 0.1 * worn) * (0.62 + 0.38 * rise(0.003, 0.009, edge)), 0.0]
    })
}

fn shingles(dice: &mut Dice) -> Relief {
    let (coarse, fine) = (streaks([64, 8], dice), streaks([220, 30], dice));
    let laid = shuffled(16 * 10, dice);
    drawn(|at, u, v| {
        let (tile, across) = cell(u + 0.03125 * ((v * 10.0) as usize % 2) as f32, 16);
        let own = laid(tile * 10 + (v * 10.0) as usize);
        let down = (cell(v, 10).1 - 0.12 * own).rem_euclid(1.0);
        let split = 1.0 - rise(0.002, 0.007, across.min(1.0 - across) * 0.12);
        let grain = 0.5 * coarse[at] + 0.5 * fine[at];
        let shadow = 0.5 * (1.0 - rise(0.03, 0.2, down));
        [(0.6 * down + 0.2 * own + 0.15 * grain) * (1.0 - 0.6 * split), (0.86 + 0.24 * grain) * (1.0 - shadow) * (1.0 - 0.35 * split), 0.0]
    })
}

/// The picture of pattern `kind`, 1 to `PICTURES`: `SIDE` texels square, RGBA. Red and green are how it tips
/// along and up it, as the slope there about a half, blue half how light it is, and alpha the share of mortar.
pub fn picture(kind: usize) -> Vec<u8> {
    let mut dice = Dice(0x6b43_a9b5 ^ (kind as u32).wrapping_mul(0x9e37_79b1));
    let made = [upright, lap, brick, render, tiles, sheet, felt, ashlar, shingles][kind - 1](&mut dice);
    let Cut { metres, deep, dark } = CUTS[kind - 1];
    made.packed(metres.map(|m| deep * SIDE as f32 / m), dark, LEVEL)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wall_far_off_is_even_and_a_little_darker_than_its_paint() {
        for kind in 1..=PICTURES {
            let picture = picture(kind);
            let mean = |channel: usize| picture.iter().skip(channel).step_by(4).map(|&v| f64::from(v)).sum::<f64>() / (SIDE * SIDE) as f64 / 255.0;
            assert!((mean(2) * 2.0 - f64::from(LEVEL)).abs() < 0.02, "pattern {kind} is {:.2} as light as its paint", mean(2) * 2.0);
            // Steep edges are cut off as they are stored, and those of a step face one way.
            assert!((mean(0) - 0.5).abs() < 0.03 && (mean(1) - 0.5).abs() < 0.08, "pattern {kind} leans by {:.2} and {:.2}", mean(0) - 0.5, mean(1) - 0.5);
        }
    }

    #[test]
    fn the_shader_lays_each_picture_out_as_large_as_it_was_drawn() {
        let browser = include_str!("../../../../engine/src/materials/walls.wgsl.ts");
        let list = browser.split("WALL_SIZES: readonly (readonly [number, number])[] = [").nth(1).and_then(|rest| rest.split("\n]").next()).expect("WALL_SIZES");
        let sizes: Vec<f32> = list.split(|c: char| !(c.is_ascii_digit() || c == '.')).filter_map(|n| n.parse().ok()).collect();
        assert_eq!(sizes, CUTS.iter().flat_map(|cut| cut.metres).collect::<Vec<_>>());
    }
}
