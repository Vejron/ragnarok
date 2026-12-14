//! The ground as it is heard: what each kind of ground (`SURFACE_*`) sounds like underfoot or under a
//! wheel, how wet the marsh is, and when a foot is wading or on a floor. The Quest reads these as they
//! are; the browser's `groundOf` (`sim/groundsound.ts`) and `surfaceWetness` (`sim/surface.ts`) stay
//! TypeScript, held to the cases `the_browsers_copy_is_current` writes (`groundChecks`).

use serde::Deserialize;
use worldmesh::ground::surface::{SURFACE_ASPHALT, SURFACE_DIRT, SURFACE_MUD, SURFACE_MUD_DEEP, SURFACE_MUD_FAINT, SURFACE_SAND, SURFACE_WATER};

/// What is underfoot or under the wheels, as it is heard (`Ground` in the browser).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Ground {
    Tarmac,
    Gravel,
    Grass,
    Sand,
    Mud,
    Snow,
    Ice,
    Water,
}

impl Ground {
    /// Every ground, in the order the browser lists them.
    pub const ALL: [Ground; 8] = [Ground::Tarmac, Ground::Gravel, Ground::Grass, Ground::Sand, Ground::Mud, Ground::Snow, Ground::Ice, Ground::Water];

    /// Its name, as the browser's `Ground` spells it.
    pub fn name(self) -> &'static str {
        match self {
            Ground::Tarmac => "tarmac",
            Ground::Gravel => "gravel",
            Ground::Grass => "grass",
            Ground::Sand => "sand",
            Ground::Mud => "mud",
            Ground::Snow => "snow",
            Ground::Ice => "ice",
            Ground::Water => "water",
        }
    }
}

/// How wet `surface` (`SURFACE_*`) is, 0 to 1 (`surfaceWetness`): 0 for anything but marsh.
pub fn wetness(surface: u8) -> f32 {
    match surface {
        SURFACE_MUD_DEEP => 1.0,
        SURFACE_MUD => 0.65,
        SURFACE_MUD_FAINT => 0.35,
        _ => 0.0,
    }
}

/// How `surface` (`SURFACE_*`) is heard underfoot or under a wheel (`groundOf`). Dirt is gravel: the
/// tracks and farm roads are gravel. In a `winter` world everything off the ploughed roads is snow and
/// the marsh is frozen, and so is the water where it is `iced`.
pub fn ground_of(surface: u8, winter: bool, iced: bool) -> Ground {
    match surface {
        SURFACE_WATER if iced => Ground::Ice,
        SURFACE_WATER => Ground::Water,
        SURFACE_ASPHALT => Ground::Tarmac,
        _ if winter => {
            if wetness(surface) > 0.0 {
                Ground::Ice
            } else {
                Ground::Snow
            }
        }
        _ if wetness(surface) > 0.0 => Ground::Mud,
        SURFACE_DIRT => Ground::Gravel,
        SURFACE_SAND => Ground::Sand,
        _ => Ground::Grass,
    }
}

/// Water deeper than this over the feet is waded through, metres.
pub const STEP_WADE: f32 = 0.08;
/// Feet this far over the bare ground are on a floor (a house's, a deck's), metres.
pub const STEP_FLOOR: f32 = 0.35;

/// The kinds of ground the browser's copy is checked over: every `SURFACE_*` and one past them.
pub const SURFACES: std::ops::RangeInclusive<u8> = 0..=8;

#[cfg(test)]
mod tests {
    use super::*;
    use worldmesh::ground::surface::SURFACE_GRASS;

    #[test]
    fn the_marsh_is_mud_in_summer_and_ice_in_winter_and_the_roads_stay_tarmac() {
        assert_eq!(ground_of(SURFACE_MUD_FAINT, false, false), Ground::Mud);
        assert_eq!(ground_of(SURFACE_MUD_FAINT, true, false), Ground::Ice);
        assert_eq!(ground_of(SURFACE_GRASS, true, false), Ground::Snow);
        assert_eq!(ground_of(SURFACE_ASPHALT, true, true), Ground::Tarmac);
        assert_eq!(ground_of(SURFACE_WATER, true, false), Ground::Water, "open water in winter until the lakes freeze");
        assert_eq!(ground_of(SURFACE_WATER, false, true), Ground::Ice);
        assert_eq!(ground_of(SURFACE_DIRT, false, false), Ground::Gravel);
    }

    #[test]
    fn only_the_marsh_is_wet_and_its_deepest_most() {
        assert_eq!(wetness(SURFACE_GRASS), 0.0);
        assert!(wetness(SURFACE_MUD_DEEP) > wetness(SURFACE_MUD) && wetness(SURFACE_MUD) > wetness(SURFACE_MUD_FAINT) && wetness(SURFACE_MUD_FAINT) > 0.0);
    }
}
