//! The light a frame is drawn in: where the sun is, its colour, the sky's fill and the haze. For now
//! one time of day, noon; the plan's sky and fill baked for each hour come from the browser's atmosphere.

/// The light of one moment. Colours are linear.
#[derive(Clone, Copy, Debug)]
pub struct Light {
    /// The unit vector towards the sun.
    pub sun: [f32; 3],
    pub sun_colour: [f32; 3],
    /// The fill on a surface facing up, from the sky, and on one facing down, off the ground.
    pub sky: [f32; 3],
    pub ground: [f32; 3],
    /// The sky at the horizon, which the haze fades to, and overhead.
    pub horizon: [f32; 3],
    pub zenith: [f32; 3],
    /// How fast the haze thickens, 1/metres.
    pub haze: f32,
    /// What the colours are multiplied by before they are tone mapped.
    pub exposure: f32,
}

impl Light {
    /// Noon as the browser lights it: the sun 35° up on the bearing `(70, 55)` (`daynight.ts`).
    pub fn noon() -> Self {
        let elevation = 35.0f32.to_radians();
        let bearing = [70.0 / 89.022_47, 55.0 / 89.022_47];
        Self {
            sun: [bearing[0] * elevation.cos(), elevation.sin(), bearing[1] * elevation.cos()],
            sun_colour: [3.0, 2.8, 2.5],
            sky: [0.50, 0.62, 0.85],
            ground: [0.22, 0.21, 0.17],
            horizon: [0.62, 0.74, 0.90],
            zenith: [0.16, 0.34, 0.72],
            haze: 0.0009,
            exposure: 0.55,
        }
    }
}
