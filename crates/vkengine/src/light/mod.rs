//! The light a frame is drawn in: where the sun or the moon is, its colour, the sky's fill, the sky
//! itself and the haze. The engine has no atmosphere of its own. The browser's day is baked into a
//! table of the light at each quarter of an hour and a small picture of the sky at each
//! (`client/src/__tests__/quest-sky.spec.ts` writes both and fails when they are stale), and a frame
//! reads the two steps round its time of day.

// A baked number may happen to be near a constant of mathematics.
#[allow(clippy::approx_constant)]
#[rustfmt::skip]
#[path = "table.generated.rs"]
mod table;

pub use table::{SKY_COLUMNS, SKY_ROWS, STEPS};

/// The sky at every step of the day: `STEPS` pictures of `SKY_ROWS` rows of `SKY_COLUMNS` texels,
/// four half floats each (red, green, blue, nothing), the atmosphere's radiance before `Light::tint`.
/// A column is a bearing from the sun's to opposite it, a row a height whose square root runs evenly
/// from the horizon to straight up.
pub const SKY: &[u8] = include_bytes!("sky.generated.bin");

/// Which of the baked days: the browser lights a winter world under a paler, snow-lit sky.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Season {
    Summer,
    Winter,
}

/// The light of one moment. Colours are linear, and a surface's colour times the light on it is what
/// the eye gets before the exposure.
#[derive(Clone, Copy, Debug)]
pub struct Light {
    /// The unit vector towards what lights the world: the sun by day, the moon by night.
    pub towards: [f32; 3],
    /// Its light on a surface facing it.
    pub colour: [f32; 3],
    /// The fill on a surface facing up, from the sky, and on one facing down, off the ground.
    pub sky: [f32; 3],
    pub ground: [f32; 3],
    /// What the baked sky's radiance is multiplied by, and the night's own glow added to it.
    pub tint: [f32; 3],
    pub night: [f32; 3],
    /// How bright the sun's disc is drawn; nothing once it is down.
    pub disc: [f32; 3],
    /// The unit vectors towards the sun, wherever it is, and the moon.
    pub sun: [f32; 3],
    pub moon: [f32; 3],
    /// How much of the moon shows, 0 to 1.
    pub moon_shown: f32,
    /// What the colours are multiplied by before they are tone mapped: 1 by day, more as it darkens,
    /// as an eye adapts.
    pub exposure: f32,
    /// How fast the haze thickens, 1/metres.
    pub haze: f32,
    /// The sunlight on a white cloud, 1800 m up.
    pub cloud: [f32; 3],
    /// How much of the sun's light a cloud's shadow takes, 0 to 1.
    pub shade: f32,
    /// The time of day, 0 to 1 from midnight, which picks the sky's picture.
    pub phase: f32,
}

/// How fast the haze thickens on a clear day, 1/metres.
const HAZE: f32 = 0.0009;
/// How much of the sun's light a cloud's shadow takes, and on a winter's snow, under a paler sky: the
/// browser's `CLOUD_SHADOW` and `WINTER_CLOUD_SHADOW` in `render/scene.ts`.
const CLOUD_SHADE: f32 = 0.55;
const WINTER_CLOUD_SHADE: f32 = 0.3;

impl Light {
    /// The light at `phase` of the day: 0 midnight, 0.25 sunrise, 0.5 noon, 0.75 sunset.
    pub fn at(phase: f32, season: Season) -> Self {
        let table = match season {
            Season::Summer => &table::SUMMER,
            Season::Winter => &table::WINTER,
        };
        let phase = phase.rem_euclid(1.0);
        let at = phase * STEPS as f32;
        let (a, b) = (&table[at as usize % STEPS], &table[(at as usize + 1) % STEPS]);
        let t = at.fract();
        let colour = |i: usize| -> [f32; 3] { std::array::from_fn(|k| a[i + k] + (b[i + k] - a[i + k]) * t) };
        // A direction between two steps. Where the light passes from the sun to the moon the two are
        // far apart, and it is as good as dark: the nearer step's is taken whole.
        let towards = |i: usize| -> [f32; 3] {
            let dot: f32 = (0..3).map(|k| a[i + k] * b[i + k]).sum();
            let v = if dot < 0.5 { std::array::from_fn(|k| if t < 0.5 { a[i + k] } else { b[i + k] }) } else { colour(i) };
            let length = v.iter().map(|c| c * c).sum::<f32>().sqrt();
            v.map(|c| c / length)
        };
        Self {
            towards: towards(0),
            colour: colour(3),
            sky: colour(6),
            ground: colour(9),
            tint: colour(12),
            night: colour(15),
            disc: colour(18),
            sun: towards(21),
            moon: towards(24),
            moon_shown: a[27] + (b[27] - a[27]) * t,
            exposure: a[28] + (b[28] - a[28]) * t,
            haze: HAZE,
            cloud: colour(29),
            shade: match season {
                Season::Summer => CLOUD_SHADE,
                Season::Winter => WINTER_CLOUD_SHADE,
            },
            phase,
        }
    }

    /// Noon on a summer's day.
    pub fn noon() -> Self {
        Self::at(0.5, Season::Summer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_baked_sky_has_a_picture_for_every_step() {
        assert_eq!(SKY.len(), STEPS * (SKY_ROWS * SKY_COLUMNS) as usize * 8);
    }

    #[test]
    fn noon_is_lit_by_a_sun_35_degrees_up_and_midnight_by_the_moon() {
        let noon = Light::noon();
        assert!((noon.towards[1] - 35.0f32.to_radians().sin()).abs() < 1e-3);
        assert_eq!(noon.towards, noon.sun);
        assert!((noon.exposure - 1.0).abs() < 1e-3);
        let midnight = Light::at(0.0, Season::Summer);
        assert!(midnight.sun[1] < 0.0 && midnight.towards[1] > 0.0);
        assert_eq!(midnight.disc, [0.0; 3]);
        assert!(midnight.colour[1] < noon.colour[1] * 0.2);
        // A cloud at noon is about as bright as white, and at midnight the sun does not reach it.
        assert!(noon.cloud[1] > 0.8 && noon.cloud[1] < 2.0, "{:?}", noon.cloud);
        assert_eq!(midnight.cloud, [0.0; 3]);
    }

    #[test]
    fn the_light_between_two_steps_is_between_theirs_and_its_directions_are_unit() {
        for i in 0..STEPS * 4 {
            let phase = i as f32 / (STEPS * 4) as f32;
            let light = Light::at(phase, Season::Winter);
            for v in [light.towards, light.sun, light.moon] {
                assert!((v.iter().map(|c| c * c).sum::<f32>() - 1.0).abs() < 1e-4, "at {phase}");
            }
            assert!(light.towards[1] >= -1e-3, "the light comes from under the ground at {phase}");
        }
        let (a, b, between) = (Light::at(0.5, Season::Summer), Light::at(0.5 + 1.0 / STEPS as f32, Season::Summer), Light::at(0.5 + 0.5 / STEPS as f32, Season::Summer));
        assert!((between.colour[0] - (a.colour[0] + b.colour[0]) * 0.5).abs() < 1e-5);
    }
}
