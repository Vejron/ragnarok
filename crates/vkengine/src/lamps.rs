//! The lights that shine on what is near them, besides the sun and the sky: a vehicle's headlights
//! and searchlights, held each frame they are on, and the flash of a gun's muzzle or a blast, which
//! dies away by itself (the browser's `PointLights` in `engine/src/scene/lights.ts`). They light every
//! surface drawn but the water, the wires and the particles, without shadows.
//!
//! The browser bins up to 256 of them into a grid over the ground. The headset's frame holds
//! `LAMPS` of them, those nearest the eyes whose light reaches into the view, and every pixel looks at
//! each of them: a frame with none costs nothing, and the lamps a night's street has fit.

use crate::maths;

/// The most lamps that light one frame.
pub const LAMPS: usize = 8;

/// A light at a place, shining every way or along a beam.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    /// Where it is in the world, metres.
    pub at: [f64; 3],
    /// Its light on a surface facing it at its foot, linear, in the units the sun's is: what a
    /// surface's colour is multiplied by.
    pub colour: [f32; 3],
    /// How far from it its light has fallen to nothing, metres.
    pub reach: f32,
    /// The beam it is held to, or none for a light that shines every way.
    pub beam: Option<Beam>,
}

/// Which way a lamp shines, and how wide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beam {
    /// The way it points, a unit vector.
    pub way: [f32; 3],
    /// Its half-angle, radians: nothing outside it is lit.
    pub angle: f32,
    /// The share of `angle` over which its edge softens, 0 (hard) to 1.
    pub soft: f32,
}

impl Lamp {
    /// A lamp as the browser gives one: an sRGB colour (0xrrggbb) and a strength (`intensity`, the
    /// light added to a surface facing it at its foot as a multiple of white), reaching `reach`
    /// metres. The browser lights a surface by its colour over π, and the headset's light is baked
    /// so, so the strength is divided by π here.
    pub fn browser(at: [f64; 3], colour: u32, intensity: f32, reach: f32) -> Self {
        let linear = |k: u32| ((colour >> (16 - 8 * k)) & 0xff) as f32 / 255.0;
        let colour = [0, 1, 2].map(|k| srgb_to_linear(linear(k)) * intensity / std::f32::consts::PI);
        Self { at, colour, reach, beam: None }
    }

    /// As it is, held to `beam`.
    pub fn along(self, beam: Beam) -> Self {
        Self { beam: Some(beam), ..self }
    }

    /// As it is, at `share` of its strength.
    pub fn dimmed(self, share: f32) -> Self {
        Self { colour: self.colour.map(|c| c * share), ..self }
    }

    /// Its three records as the shader reads them (`lamplight` in `world.wgsl`), about `origin`:
    /// where it is and its reach; its colour and the cosine of its beam's outer half-angle (-2 for
    /// one that shines every way); the way its beam points and the cosine of its inner half-angle.
    pub fn records(&self, origin: [f64; 3]) -> [[f32; 4]; 3] {
        let at: [f32; 3] = std::array::from_fn(|k| (self.at[k] - origin[k]) as f32);
        let (way, outer, inner) = match self.beam {
            Some(beam) => {
                let angle = beam.angle.clamp(0.0, std::f32::consts::PI);
                let outer = angle.cos();
                let inner = (angle * (1.0 - beam.soft.clamp(0.0, 1.0))).cos().max(outer + 1e-4);
                (beam.way, outer, inner)
            }
            None => ([0.0; 3], -2.0, -1.0),
        };
        [[at[0], at[1], at[2], self.reach], [self.colour[0], self.colour[1], self.colour[2], outer], [way[0], way[1], way[2], inner]]
    }
}

/// sRGB to linear, as the browser's `Color.setHex` converts.
fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// A lamp that flashes and dies away: a muzzle, a blast.
#[derive(Clone, Copy, Debug)]
struct Flash {
    lamp: Lamp,
    /// Seconds since it flashed, and how long it lasts.
    age: f32,
    life: f32,
}

/// The flashes alive, which age with the particles (`Pool::advance`).
#[derive(Clone, Debug, Default)]
pub struct Flashes {
    live: Vec<Flash>,
}

/// The most flashes alive at once: past it, the oldest goes.
const FLASHES: usize = 32;

impl Flashes {
    /// `lamp` flashes, at its full strength now and gone in `life` seconds.
    pub fn flash(&mut self, lamp: Lamp, life: f32) {
        if self.live.len() >= FLASHES {
            let oldest = (0..self.live.len()).max_by(|&a, &b| (self.live[a].age / self.live[a].life).total_cmp(&(self.live[b].age / self.live[b].life))).unwrap_or(0);
            self.live.swap_remove(oldest);
        }
        self.live.push(Flash { lamp, age: 0.0, life: life.max(1e-3) });
    }

    /// `seconds` go by.
    pub fn advance(&mut self, seconds: f32) {
        for flash in &mut self.live {
            flash.age += seconds;
        }
        self.live.retain(|flash| flash.age < flash.life);
    }

    /// Each flash alive as it shines now: its strength falling as the square of what is left of its life.
    pub fn lit(&self) -> impl Iterator<Item = Lamp> + '_ {
        self.live.iter().map(|flash| {
            let left = 1.0 - (flash.age / flash.life).min(1.0);
            flash.lamp.dimmed(left * left)
        })
    }
}

/// The lamps that light a frame, at most `LAMPS`: of those whose light reaches into the view of
/// either eye (`planes`, about `origin`), the nearest to `head`, a lamp's nearness the way from the
/// head to the edge of its reach. Returns their records (`Lamp::records`) and how many there are.
pub fn pick(lamps: impl Iterator<Item = Lamp>, origin: [f64; 3], head: [f64; 3], planes: &[[[f32; 4]; 5]; 2]) -> ([[f32; 4]; 3 * LAMPS], usize) {
    let mut near: Vec<(f64, Lamp)> = lamps
        .filter(|lamp| lamp.reach > 0.0 && lamp.colour.iter().any(|&c| c > 0.0))
        .filter(|lamp| {
            let centre: [f32; 3] = std::array::from_fn(|k| (lamp.at[k] - origin[k]) as f32);
            planes.iter().any(|eye| maths::ball_inside(eye, centre, lamp.reach))
        })
        .map(|lamp| {
            let apart = (0..3).map(|k| (lamp.at[k] - head[k]).powi(2)).sum::<f64>().sqrt();
            ((apart - f64::from(lamp.reach)).max(0.0), lamp)
        })
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut records = [[0.0; 4]; 3 * LAMPS];
    let count = near.len().min(LAMPS);
    for (n, (_, lamp)) in near.iter().take(LAMPS).enumerate() {
        records[n * 3..n * 3 + 3].copy_from_slice(&lamp.records(origin));
    }
    (records, count)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Planes that let everything through: a view that sees all round.
    const EVERYWHERE: [[f32; 4]; 5] = [[0.0, 0.0, 0.0, 1.0]; 5];

    #[test]
    fn the_shader_holds_as_many_lamps_as_a_frame_keeps() {
        assert!(include_str!("shaders/world.wgsl").contains(&format!("lamps: array<vec4<f32>, {}>,", 3 * LAMPS)));
    }

    #[test]
    fn a_browser_lamp_is_its_linear_colour_times_its_strength_over_pi() {
        let lamp = Lamp::browser([0.0; 3], 0xffffff, std::f32::consts::PI, 10.0);
        assert!(lamp.colour.iter().all(|&c| (c - 1.0).abs() < 1e-5), "{:?}", lamp.colour);
        let warm = Lamp::browser([0.0; 3], 0xfff1d6, 5.0, 40.0);
        assert!(warm.colour[0] > warm.colour[1] && warm.colour[1] > warm.colour[2], "warm white: {:?}", warm.colour);
    }

    #[test]
    fn a_lamp_shining_every_way_lets_every_direction_through_and_a_beam_softens_inside_its_angle() {
        let point = Lamp::browser([1.0, 2.0, 3.0], 0xffffff, 1.0, 5.0).records([1.0, 0.0, 0.0]);
        assert_eq!(point[0], [0.0, 2.0, 3.0, 5.0]);
        assert_eq!((point[1][3], point[2][3]), (-2.0, -1.0));
        let beam = Lamp::browser([0.0; 3], 0xffffff, 1.0, 5.0).along(Beam { way: [0.0, 0.0, -1.0], angle: 0.5, soft: 0.5 }).records([0.0; 3]);
        assert!((beam[1][3] - 0.5f32.cos()).abs() < 1e-6);
        assert!((beam[2][3] - 0.25f32.cos()).abs() < 1e-6);
        assert_eq!(&beam[2][..3], &[0.0, 0.0, -1.0]);
    }

    #[test]
    fn a_flash_fades_as_the_square_of_what_is_left_of_its_life_and_is_gone_after_it() {
        let mut flashes = Flashes::default();
        flashes.flash(Lamp::browser([0.0; 3], 0xffffff, std::f32::consts::PI, 10.0), 1.0);
        flashes.advance(0.5);
        let lit: Vec<Lamp> = flashes.lit().collect();
        assert_eq!(lit.len(), 1);
        assert!((lit[0].colour[0] - 0.25).abs() < 1e-5, "{:?}", lit[0].colour);
        flashes.advance(0.5);
        assert_eq!(flashes.lit().count(), 0);
    }

    #[test]
    fn a_frame_keeps_the_nearest_lamps_whose_light_reaches_into_the_view() {
        let lamp = |x: f64, reach: f32| Lamp::browser([x, 0.0, 0.0], 0xffffff, 1.0, reach);
        let far: Vec<Lamp> = (0..20).map(|n| lamp(100.0 + f64::from(n), 5.0)).collect();
        let lamps = far.iter().copied().chain([lamp(500.0, 600.0), lamp(3.0, 1.0)]);
        let (records, count) = pick(lamps, [0.0; 3], [0.0; 3], &[EVERYWHERE; 2]);
        assert_eq!(count, LAMPS);
        // The one that reaches the head comes first, then the near one, then the nearest of the rest.
        assert_eq!(records[0][0], 500.0);
        assert_eq!(records[3][0], 3.0);
        assert_eq!(records[6][0], 100.0);
        // A view looking down -z (a plane keeping z < 0) loses a lamp behind it, unless it reaches round.
        let ahead = [[0.0, 0.0, -1.0, 0.0]; 5];
        let behind = |reach: f32| Lamp::browser([0.0, 0.0, 10.0], 0xffffff, 1.0, reach);
        assert_eq!(pick([behind(5.0)].into_iter(), [0.0; 3], [0.0; 3], &[ahead; 2]).1, 0);
        assert_eq!(pick([behind(15.0)].into_iter(), [0.0; 3], [0.0; 3], &[ahead; 2]).1, 1);
    }
}
