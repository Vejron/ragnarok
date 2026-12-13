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
pub const THRUSTER_RATE: ByClient<f32> = ByClient { browser: 70.0, quest: 46.0 };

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

/// The colour of what a blast throws up off each kind of ground (`SURFACE_*`): asphalt's grey, a
/// track's brown, sand, and mud darker the deeper it is. Ground not named throws up `EARTH`.
pub const GROUND_THROWN: [(u8, u32); 6] = [(SURFACE_ASPHALT, 0x8d8d8d), (SURFACE_DIRT, 0x7a5f3f), (SURFACE_SAND, 0xd2bd88), (SURFACE_MUD_FAINT, 0x4a3b28), (SURFACE_MUD, 0x3e3122), (SURFACE_MUD_DEEP, 0x33291c)];
/// The colour of bare earth thrown up, where nothing says what the ground is, sRGB.
pub const EARTH: u32 = 0x5a4a30;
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

/// What a blast throws up off ground `surface` (`SURFACE_*`, if known): its earth's colour, or `None`
/// for water, which throws spray.
pub fn thrown(surface: Option<u8>) -> Option<u32> {
    match surface {
        Some(SURFACE_WATER) => None,
        Some(surface) => Some(GROUND_THROWN.iter().find(|(ground, _)| *ground == surface).map_or(EARTH, |(_, colour)| *colour)),
        None => Some(EARTH),
    }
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
    fn a_crowded_pool_takes_fewer_and_the_quest_thins_later() {
        assert_eq!(room(CROWD.browser, 800), 1.0);
        assert_eq!(room(CROWD.browser, 801), 0.65);
        assert_eq!(room(CROWD.browser, 1501), 0.4);
        assert_eq!(room(CROWD.quest, 1500), 1.0);
        assert_eq!(room(CROWD.quest, 2000), 0.65);
    }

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
