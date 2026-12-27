//! The colours and budgets of effects: what blood is, how many particles each client lets a blast or a
//! thruster make, what the ground throws up, the glow round a light, and a splash's water.

use crate::ByClient;
use worldmesh::ground::surface::{SURFACE_ASPHALT, SURFACE_DIRT, SURFACE_MUD, SURFACE_MUD_DEEP, SURFACE_MUD_FAINT, SURFACE_SAND, SURFACE_WATER};

/// The colour of blood as it leaves the body, sRGB.
pub const BLOOD: u32 = 0x7a0606;
/// The colour of blood thinned in the air, as a drop of it fades, sRGB.
pub const BLOOD_THIN: u32 = 0x4a0303;

/// How many particles a client may have alive before it thins what it adds: past the first, it adds
/// `CROWD_SHARES[0]` of what is asked for, and past the second `CROWD_SHARES[1]`. The Quest's particles
/// are moved by the GPU and cost less, so it thins later.
pub const CROWD: ByClient<[usize; 2]> = ByClient { browser: [800, 1500], quest: [1500, 2500] };
/// The share of what is asked for that a client adds past each of `CROWD`.
pub const CROWD_SHARES: [f32; 2] = [0.65, 0.4];

/// How many puffs a second a thruster at full blast breathes out. The Quest's is two thirds of the
/// browser's, for its GPU.
pub const THRUSTER_RATE: ByClient<f32> = ByClient { browser: 45.0, quest: 30.0 };

/// The share of what is asked for that a client whose crowd is `crowd` adds when `alive` particles are
/// alive.
pub fn room(crowd: [usize; 2], alive: usize) -> f32 {
    if alive > crowd[1] {
        CROWD_SHARES[1]
    } else if alive > crowd[0] {
        CROWD_SHARES[0]
    } else {
        1.0
    }
}

/// What a blast throws up off a kind of ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Soil {
    /// Its colour, sRGB.
    pub colour: u32,
    /// How many of a blast's fingers and clods it gives, and how high they go, against bare earth.
    pub clods: f32,
    /// How thick and wide its dust goes out along the ground and hangs, against bare earth's.
    pub dust: f32,
    /// How many of a blast's sparks fly off it, against bare earth.
    pub sparks: f32,
}

const fn soil(colour: u32, clods: f32, dust: f32, sparks: f32) -> Soil {
    Soil { colour, clods, dust, sparks }
}

/// What a blast throws up off each kind of ground (`SURFACE_*`): asphalt a pale dust and sparks, a track
/// its brown, sand a broad pale cloud, and mud heavy clods, darker and with less dust the deeper it is.
/// Ground not named throws up `BARE`.
pub const GROUND_THROWN: [(u8, Soil); 6] = [
    (SURFACE_ASPHALT, soil(0x8d8d8d, 0.55, 1.1, 1.6)),
    (SURFACE_DIRT, soil(0x7a5f3f, 0.9, 1.3, 1.0)),
    (SURFACE_SAND, soil(0xd2bd88, 0.8, 1.6, 0.7)),
    (SURFACE_MUD_FAINT, soil(0x4a3b28, 1.1, 0.7, 0.8)),
    (SURFACE_MUD, soil(0x3e3122, 1.25, 0.5, 0.6)),
    (SURFACE_MUD_DEEP, soil(0x33291c, 1.35, 0.35, 0.5)),
];
/// The colour of bare earth thrown up, where nothing says what the ground is, sRGB.
pub const EARTH: u32 = 0x5a4a30;
/// Bare earth, under grass or where nothing says what the ground is.
pub const BARE: Soil = soil(EARTH, 1.0, 1.0, 1.0);
/// What a blast throws off a wall, a roof or a hull: a little of its dust, and sparks.
pub const STRUCK: Soil = soil(0x958e83, 0.5, 0.8, 1.7);
/// The snow a blast throws up over the earth in a winter world, off all but the ploughed roads.
pub const SNOW_THROWN: Soil = soil(0xe6ecf3, 1.0, 1.5, 0.6);
/// The colour of the spray a blast throws up off water, sRGB.
pub const WATER_THROWN: u32 = 0xdfeaf0;
/// The colour of the soot and metal a vehicle going up throws where another blast throws earth, sRGB.
pub const WRECK_THROWN: u32 = 0x2b2b2b;
/// What dust hanging in the air pales toward: it scatters the light, where the ground it came from
/// soaks it up, sRGB.
pub const DUST: u32 = 0xc4baa6;
/// How far toward `DUST` the haze that hangs after a blast is paled from the earth it threw up.
pub const HAZE_SHARE: f32 = 0.55;
/// The haze that hangs after a vehicle went up, sRGB.
pub const WRECK_HAZE: u32 = 0x3a3835;

/// What a blast throws up off ground `surface` (`SURFACE_*`, if known), or `None` for water, which
/// throws spray.
pub fn soil_of(surface: Option<u8>) -> Option<Soil> {
    match surface {
        Some(SURFACE_WATER) => None,
        Some(surface) => Some(GROUND_THROWN.iter().find(|(ground, _)| *ground == surface).map_or(BARE, |(_, soil)| *soil)),
        None => Some(BARE),
    }
}

/// The colour of that (`soil_of`).
pub fn thrown(surface: Option<u8>) -> Option<u32> {
    soil_of(surface).map(|soil| soil.colour)
}

/// `colour` a `share` of the way to `toward`, both sRGB.
pub fn blend(colour: u32, toward: u32, share: f32) -> u32 {
    let channel = |shift: u32| ((((colour >> shift) & 255) as f32 * (1.0 - share) + ((toward >> shift) & 255) as f32 * share).round() as u32) << shift;
    channel(16) | channel(8) | channel(0)
}

/// The glow round a light: it is `spread` times as wide as the light, but reaches no more than `reach`
/// metres past it; it is `strength` as bright as its light at its heart, and lasts `linger` times as
/// long, so that a flash dies away and does not blink.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Halo {
    pub spread: f32,
    pub reach: f32,
    pub strength: f32,
    pub linger: f32,
}

pub const HALO: Halo = Halo { spread: 4.0, reach: 3.5, strength: 0.16, linger: 1.6 };

/// Splashes further from the eye than this are not seen, metres.
pub const SPLASH_RANGE: f32 = 120.0;
/// The most droplets one splash throws.
pub const SPLASH_DROPS: usize = 40;
/// The colour of a splash's droplets, and of a wheel's spray, sRGB.
pub const SPRAY: u32 = 0xeaf5ff;
/// The colour of the mist a big splash leaves, sRGB.
pub const MIST: u32 = 0xf2fbff;

/// The green of an Ion's or an Anvil's blaster: its bolt's streak as it cools, the flash at its
/// muzzle and the light it throws, and the sparks where it strikes.
pub const BOLT_GREEN: u32 = 0x3cff50;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blast_throws_up_the_grounds_own_colour_and_spray_off_water() {
        use worldmesh::ground::surface::SURFACE_GRASS;
        assert_eq!(thrown(Some(SURFACE_ASPHALT)), Some(0x8d8d8d));
        assert_eq!(thrown(Some(SURFACE_SAND)), Some(0xd2bd88));
        assert_eq!(thrown(Some(SURFACE_GRASS)), Some(EARTH));
        assert_eq!(thrown(None), Some(EARTH));
        assert_eq!(thrown(Some(SURFACE_WATER)), None);
        assert_eq!(blend(0x000000, 0xffffff, 0.5), 0x808080);
    }
}
