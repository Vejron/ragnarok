//! The wind: the same function of server tick everywhere. It blows the way the long swells run
//! (`crate::waves`), veering slowly either side of that. A helicopter flies in it (the sim's
//! `vehicle::flight`). `client/src/sim/wind.ts` mirrors it, and a test holds the two together: the
//! client blows rain, smoke, trees, grass and clouds along it.
//!
//! Like the waves it loops, over `LOOP_TICKS`, so the clock keeps full precision however long a
//! server runs.

use crate::consts::{TICK_DT, TICK_RATE};

/// Which way the wind blows towards, radians from +X towards +Z: with the main swell.
pub const HEADING: f32 = 0.3;
/// How far it veers either side of that, radians, and how long it takes to swing there and back, seconds.
pub const VEER: f32 = 0.6;
pub const LOOP_SECONDS: u32 = 512;
pub const LOOP_TICKS: u32 = LOOP_SECONDS * TICK_RATE;
/// How hard the wind blows over the land, m/s, and how far its gusts take it either side of that, as a
/// share. A helicopter flies in it (the sim's `vehicle::flight`); the client has no need of it.
pub const SPEED: f32 = 6.0;
pub const GUSTS: f32 = 0.3;

/// How hard the wind blows at `tick`, m/s: a slow swell and a quicker gust on top, both whole within the
/// loop, so it does not jump as the loop comes round.
pub fn speed(tick: u32) -> f32 {
    let t = (tick % LOOP_TICKS) as f32 * TICK_DT;
    let tau = std::f32::consts::TAU;
    let swell = 0.6 * (tau * t / 32.0).sin() + 0.4 * (tau * t / 8.0 + 1.3).sin();
    SPEED * (1.0 + GUSTS * swell)
}

/// Which way the wind blows at `tick`, a unit `[x, z]`.
pub fn wind(tick: u32) -> [f32; 2] {
    let t = (tick % LOOP_TICKS) as f32 * TICK_DT;
    let heading = HEADING + VEER * (std::f32::consts::TAU * t / LOOP_SECONDS as f32).sin();
    let (sin, cos) = heading.sin_cos();
    [cos, sin]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wind_loops_and_veers_about_the_swell() {
        assert_eq!(wind(LOOP_TICKS + 77), wind(77));
        let mut widest = 0.0f32;
        for tick in (0..LOOP_TICKS).step_by(60) {
            let [x, z] = wind(tick);
            assert!(((x * x + z * z) - 1.0).abs() < 1e-5);
            widest = widest.max((z.atan2(x) - HEADING).abs());
        }
        assert!((widest - VEER).abs() < 0.01, "it veers {widest}");
        assert_eq!(LOOP_TICKS % crate::waves::LOOP_TICKS, 0, "a whole number of the waves' loops");
    }
}
