//! The grain of the ground: small square pictures that repeat, worked out once and read by the terrain's
//! shader at several sizes at once (`grain.wgsl.ts` in the browser's engine), so that there is something to
//! see in the ground from the eye's own feet to the horizon. Each texel has how the ground tips there, how
//! light it is and which of its two colours it leans to. All four average to a half over a picture, so ground
//! seen from so far that a whole picture is a pixel has the colour it was painted in. `walls` has those of
//! what buildings are built of.

pub mod walls;

/// Texels along a side of a picture.
pub const SIDE: usize = 512;

/// What a picture is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grain {
    /// Grass: tufts of blades leaning out from their middle, over dark gaps.
    Turf,
    /// Bare ground: soil in clods, with stones in it.
    Soil,
}

/// How steep a picture's heights are drawn: how far a slope of one, in texels, tips the ground.
const STEEP: f32 = 7.0;
/// How far round a texel its surroundings are looked at for whether it lies in a hollow, texels, and how
/// dark a hollow as deep as the picture is high would be.
const HOLLOW_REACH: usize = 7;
const HOLLOW_DARK: f32 = 1.6;

/// Random numbers, the same ones every time.
struct Dice(u32);

impl Dice {
    fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / 16_777_216.0
    }

    fn between(&mut self, from: f32, to: f32) -> f32 {
        from + (to - from) * self.roll()
    }
}

/// Smooth noise over a picture, 0 to 1, with `cells` lumps along a side, which meets itself at the edges.
fn lumps(cells: usize, dice: &mut Dice) -> Vec<f32> {
    streaks([cells; 2], dice)
}

/// The same with so many lumps across the picture and so many down it.
fn streaks([wide, high]: [usize; 2], dice: &mut Dice) -> Vec<f32> {
    let lattice: Vec<f32> = (0..wide * high).map(|_| dice.roll()).collect();
    let at = |x: usize, y: usize| lattice[(y % high) * wide + x % wide];
    let mut out = Vec::with_capacity(SIDE * SIDE);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (px, py) = (x as f32 / SIDE as f32 * wide as f32, y as f32 / SIDE as f32 * high as f32);
            let (cx, cy) = (px as usize, py as usize);
            let ease = |f: f32| f * f * (3.0 - 2.0 * f);
            let (u, v) = (ease(px.fract()), ease(py.fract()));
            let top = at(cx, cy) * (1.0 - u) + at(cx + 1, cy) * u;
            let low = at(cx, cy + 1) * (1.0 - u) + at(cx + 1, cy + 1) * u;
            out.push(top * (1.0 - v) + low * v);
        }
    }
    out
}

/// A picture being made: its heights (0 to about 1), how light it is (1 as painted) and its second colour's share.
struct Relief {
    height: Vec<f32>,
    light: Vec<f32>,
    tint: Vec<f32>,
}

/// The texel `(x, y)`, taken round the edges.
fn texel(x: i32, y: i32) -> usize {
    y.rem_euclid(SIDE as i32) as usize * SIDE + x.rem_euclid(SIDE as i32) as usize
}

impl Relief {
    /// Lays something within `reach` texels of `(x, y)` over what is lower: `shape` gives its height, light
    /// and tint at so many texels from there, or nothing where it is not.
    fn lay(&mut self, x: f32, y: f32, reach: f32, shape: impl Fn(f32, f32) -> Option<[f32; 3]>) {
        for ty in (y - reach).floor() as i32..=(y + reach).ceil() as i32 {
            for tx in (x - reach).floor() as i32..=(x + reach).ceil() as i32 {
                let Some([height, light, tint]) = shape(tx as f32 - x, ty as f32 - y) else { continue };
                let at = texel(tx, ty);
                if height > self.height[at] {
                    (self.height[at], self.light[at], self.tint[at]) = (height, light, tint);
                }
            }
        }
    }

    /// The picture's texels, RGBA: how it tips along x and along y, how light it is, and its tint, all of them about a half.
    fn texels(mut self) -> Vec<u8> {
        let tint = mean(&self.tint);
        self.tint.iter_mut().for_each(|t| *t = 0.5 + 0.5 * (*t - tint));
        self.packed([STEEP; 2], HOLLOW_DARK, 1.0)
    }

    /// The same with the tint as it is, `steep` how far a slope of one, in texels, tips it along x and y, `dark` how
    /// dark a hollow is, and `level` how light it is on average.
    fn packed(mut self, steep: [f32; 2], dark: f32, level: f32) -> Vec<u8> {
        let around = blurred(&blurred(&self.height));
        for (at, light) in self.light.iter_mut().enumerate() {
            *light *= (1.0 - dark * (around[at] - self.height[at])).clamp(0.35, 1.25);
        }
        let light = mean(&self.light) / level;
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        let mut out = Vec::with_capacity(SIDE * SIDE * 4);
        for y in 0..SIDE as i32 {
            for x in 0..SIDE as i32 {
                let slope = |a: usize, b: usize, steep: f32| (self.height[a] - self.height[b]) * 0.5 * steep;
                let at = texel(x, y);
                out.extend([
                    byte(0.5 + 0.5 * slope(texel(x - 1, y), texel(x + 1, y), steep[0])),
                    byte(0.5 + 0.5 * slope(texel(x, y - 1), texel(x, y + 1), steep[1])),
                    byte(0.5 * self.light[at] / light),
                    byte(self.tint[at]),
                ]);
            }
        }
        out
    }
}

fn mean(values: &[f32]) -> f32 {
    values.iter().sum::<f32>() / values.len() as f32
}

/// `values` each averaged with those `HOLLOW_REACH` round it.
fn blurred(values: &[f32]) -> Vec<f32> {
    let reach = HOLLOW_REACH as i32;
    let across = |values: &[f32], step: &dyn Fn(i32, i32, i32) -> usize| -> Vec<f32> {
        let mut out = vec![0.0; values.len()];
        for line in 0..SIDE as i32 {
            let mut sum: f32 = (-reach..=reach).map(|i| values[step(line, 0, i)]).sum();
            for along in 0..SIDE as i32 {
                out[step(line, along, 0)] = sum / (2 * reach + 1) as f32;
                sum += values[step(line, along, reach + 1)] - values[step(line, along, -reach)];
            }
        }
        out
    };
    let rows = across(values, &|line, along, by| texel(along + by, line));
    across(&rows, &|line, along, by| texel(line, along + by))
}

fn turf() -> Relief {
    let mut dice = Dice(0x51ed_270b);
    let clumps = lumps(5, &mut dice);
    let small = lumps(12, &mut dice);
    let clump: Vec<f32> = clumps.iter().zip(&small).map(|(a, b)| 0.65 * a + 0.35 * b).collect();
    let mut made = Relief { height: clump.iter().map(|c| 0.25 * c).collect(), light: clump.iter().map(|c| 0.62 + 0.2 * c).collect(), tint: vec![0.0; SIDE * SIDE] };
    for _ in 0..9000 {
        let (x, y) = (dice.between(0.0, SIDE as f32), dice.between(0.0, SIDE as f32));
        let here = |dx: i32, dy: i32| clump[texel(x as i32 + dx, y as i32 + dy)];
        let thick = here(0, 0);
        if dice.roll() > 0.25 + 1.1 * thick {
            continue;
        }
        // Out from the middle of its tuft, more or less.
        let out = (here(0, -9) - here(0, 9)).atan2(here(-9, 0) - here(9, 0));
        let (sin, cos) = (out + dice.between(-1.9, 1.9)).sin_cos();
        let long = dice.between(22.0, 46.0) * (0.7 + 0.6 * thick);
        let wide = dice.between(2.2, 3.8);
        let bright = dice.between(0.86, 1.14);
        let tall = 0.3 * thick + dice.between(0.35, 0.6);
        made.lay(x, y, long, |dx, dy| {
            let s = (dx * cos + dy * sin) / long;
            if !(0.0..=1.0).contains(&s) {
                return None;
            }
            // It bends down again toward its tip.
            let across = (dy * cos - dx * sin).abs() / (wide * (1.0 - 0.75 * s));
            (across < 1.0).then_some([0.25 * thick + tall * (1.7 * s - 0.9 * s * s) - 0.1 * across * across, bright * (0.8 + 0.34 * s), s * s])
        });
    }
    made
}

fn soil() -> Relief {
    let mut dice = Dice(0x2f6e_2b1d);
    let layers: Vec<(f32, Vec<f32>)> = [(6, 0.42), (13, 0.28), (29, 0.17), (61, 0.09), (170, 0.04)].into_iter().map(|(cells, share)| (share, lumps(cells, &mut dice))).collect();
    let ground: Vec<f32> = (0..SIDE * SIDE).map(|at| layers.iter().map(|(share, layer)| share * layer[at]).sum()).collect();
    let mut made = Relief { height: ground.iter().map(|h| 0.8 * h).collect(), light: ground.iter().map(|h| 0.75 + 0.5 * h).collect(), tint: vec![0.0; SIDE * SIDE] };
    for _ in 0..1500 {
        let (x, y) = (dice.between(0.0, SIDE as f32), dice.between(0.0, SIDE as f32));
        // Most of the stones are small.
        let size = 1.3 + 9.0 * dice.roll().powi(9);
        let (long, (sin, cos)) = (size * dice.between(1.0, 1.5), dice.between(0.0, std::f32::consts::PI).sin_cos());
        let light = dice.between(0.85, 1.45);
        let foot = made.height[texel(x as i32, y as i32)];
        let grey = dice.between(0.5, 1.0);
        made.lay(x, y, long, |dx, dy| {
            let r = ((dx * cos + dy * sin) / long).powi(2) + ((dy * cos - dx * sin) / size).powi(2);
            // Sunk in to its middle, flat on top.
            (r < 1.0).then(|| [foot - 0.04 + 0.022 * size.min(9.0) * (1.0 - r * r).sqrt(), light, grey])
        });
    }
    made
}

/// `grain`'s picture: `SIDE` texels square, RGBA (`Relief::texels`).
pub fn picture(grain: Grain) -> Vec<u8> {
    match grain {
        Grain::Turf => turf(),
        Grain::Soil => soil(),
    }
    .texels()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ground_far_off_keeps_the_colour_it_was_painted_in() {
        for grain in [Grain::Turf, Grain::Soil] {
            let picture = picture(grain);
            for channel in 0..4 {
                let mean = picture.iter().skip(channel).step_by(4).map(|&v| f64::from(v)).sum::<f64>() / (SIDE * SIDE) as f64;
                assert!((mean - 127.5).abs() < 3.0, "{grain:?} averages {mean:.1} in channel {channel}");
            }
        }
    }
}
