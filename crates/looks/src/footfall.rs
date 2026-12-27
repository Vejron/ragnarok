//! A Titan's foot coming down (TITAN.md, "The feet"), as both clients show it: the shape of the print
//! it leaves, the dust it drives out from under it, how far it is heard and how hard it shakes what is
//! near. The sound itself is the recipe `titan_step`.

use crate::ByClient;
use crate::effects::{DUST, HAZE_SHARE, blend, thrown};
use crate::tyres::{PLOUGHED, SNOW};

/// One of the pads a Titan's sole stands on, a box with its corners rounded, in radii of the print
/// (`TITAN_PRINT_RADIUS`) from the middle of the sole: `[across, ahead]`, and half its size the same way.
/// A pad off the middle has another like it on the other side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pad {
    pub at: [f32; 2],
    pub half: [f32; 2],
}

/// The sole of the drawn foot (`tools/vehicles/build_titan.py`): two long toes, a shorter one outside
/// each, and the heel. The browser's engine has the same (`PRINT_PADS` and `PRINT_ROUND` in `engine/src/scene/craters.ts`).
pub const PADS: [Pad; 3] = [Pad { at: [0.212, 0.442], half: [0.18, 0.513] }, Pad { at: [0.36, 0.218], half: [0.153, 0.282] }, Pad { at: [0.0, -0.699], half: [0.333, 0.264] }];
/// How round the pads' corners are, in radii of the print.
pub const PAD_ROUND: f32 = 0.09;

/// How far `across` and `ahead` of the middle of a print is outside its nearest pad, or, less than
/// nothing, how far inside it: all in radii of the print.
pub fn off_pads(across: f32, ahead: f32) -> f32 {
    PADS.iter()
        .map(|pad| {
            let (x, y) = ((across.abs() - pad.at[0]).abs() - pad.half[0], (ahead - pad.at[1]).abs() - pad.half[1]);
            let (x, y) = (x + PAD_ROUND, y + PAD_ROUND);
            x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0) - PAD_ROUND
        })
        .fold(f32::INFINITY, f32::min)
}

/// The dust a foot drives out along the ground: a low ring of puffs from the edge of the sole
/// (`step_dust` is their colour). Each range is the least and the most.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepDust {
    /// How many puffs. The Quest's are two thirds of the browser's, for its GPU.
    pub puffs: ByClient<usize>,
    /// How far from the middle of the sole they start, metres.
    pub from: [f32; 2],
    /// How fast they go out along the ground, and up, m/s.
    pub out: [f32; 2],
    pub up: [f32; 2],
    /// How long they last, seconds.
    pub life: [f32; 2],
    /// How wide a puff is as it starts, and the least and the most it swells to, metres.
    pub size: [f32; 3],
    pub alpha: f32,
    pub drag: f32,
}

pub const STEP_DUST: StepDust = StepDust { puffs: ByClient { browser: 60, quest: 40 }, from: [3.5, 7.0], out: [8.0, 20.0], up: [0.5, 3.4], life: [1.4, 3.0], size: [2.0, 6.0, 11.0], alpha: 0.6, drag: 1.9 };

/// The colour of the dust off ground `surface` (`SURFACE_*`), in a `winter` world or not, sRGB: the
/// earth a blast there throws up, paled as its haze is, or the snow. `None` for water, which splashes.
pub fn step_dust(surface: u8, winter: bool) -> Option<u32> {
    let earth = thrown(Some(surface))?;
    Some(if winter && surface != PLOUGHED { SNOW.cloud } else { blend(earth, DUST, HAZE_SHARE) })
}

/// How far a foot coming down is heard, metres.
pub const STEP_HEARD: f32 = 700.0;
/// How far from a foot coming down it is felt, metres: the browser's view shakes, and a Quest player's
/// hands do, the less the further off.
pub const STEP_FELT: f32 = 110.0;
/// How hard it shakes the browser's view right beside it (`Chase.kick`), and a Quest player's hands,
/// 0 to 1.
pub const STEP_SHAKE: ByClient<f32> = ByClient { browser: 0.45, quest: 0.4 };
/// A Titan going through a wall (`WEAPON_SMASH`) is heard as a piece of it this big coming down, metres.
pub const SMASHED: f32 = 5.0;

#[cfg(test)]
mod tests {
    use super::*;
    use shared::consts::{TITAN_PRINT_RADIUS, TITAN_SOLE_AHEAD};

    #[test]
    fn the_prints_pads_are_the_drawn_sole() {
        // The foot of `titan.glb` from its ankle: 4 m either side, its toes 9.85 m ahead and its heel 5.1 m behind.
        let ends = PADS.map(|pad| [pad.at[0] + pad.half[0], pad.at[1] + pad.half[1], pad.at[1] - pad.half[1]].map(|v| v * TITAN_PRINT_RADIUS));
        let most = |k: usize| ends.iter().map(|end| end[k]).fold(f32::NEG_INFINITY, f32::max);
        assert!((most(0) - 4.0).abs() < 0.05, "as wide as the sole: {ends:?}");
        assert!((most(1) + TITAN_SOLE_AHEAD - 9.85).abs() < 0.05, "to the tips of its toes: {ends:?}");
        assert!((ends.iter().map(|end| end[2]).fold(f32::INFINITY, f32::min) + TITAN_SOLE_AHEAD + 5.1).abs() < 0.05, "to its heel: {ends:?}");
        assert!(off_pads(0.2, 0.5) < 0.0 && off_pads(-0.2, 0.5) < 0.0, "under a toe on either side");
        assert!(off_pads(0.0, 0.8) > 0.0, "between the toes");
        assert!((off_pads(1.0, -0.699) - 0.667).abs() < 1e-3, "beside the heel");
    }
}
