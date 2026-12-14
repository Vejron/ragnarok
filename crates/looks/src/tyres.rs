//! What a vehicle's tyres and tracks leave on the ground and throw up (the browser's `tyres.ts`,
//! `slip.ts` and `skidmarks.ts`; the Quest's `quest/tyres.rs` and `vkengine::ruts`): the marks, how
//! long they last and where they are laid, how hard a tyre is seen to slide, and the smoke, dust,
//! gravel, mud and spray that come off it. How wide a kind's mark is, is its `KindLook::marks`.

use crate::ByClient;
use worldmesh::ground::surface::{SURFACE_ASPHALT, SURFACE_DIRT, SURFACE_GRASS, SURFACE_MUD, SURFACE_MUD_DEEP, SURFACE_MUD_FAINT, SURFACE_SAND};

/// The mark a tyre leaves on a kind of ground and the dust it throws off it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marked {
    /// The mark's colour, 0xRRGGBB, and how much of the ground it hides at its darkest.
    pub mark: u32,
    pub alpha: f32,
    /// The colour of the cloud of smoke or dust off it, 0xRRGGBB.
    pub cloud: u32,
}

/// Grass: a faint green-brown rut and khaki dust; what any ground not listed takes.
pub const GRASS: Marked = Marked { mark: 0x3f4a22, alpha: 0.38, cloud: 0x8c8a5c };

/// Each kind of ground's marks and dust: rubber and white smoke on asphalt, and off it the ground's own
/// colour, wet ruts darker the wetter.
pub const MARKS: [(u8, Marked); 7] = [
    (SURFACE_ASPHALT, Marked { mark: 0x161616, alpha: 0.6, cloud: 0xe4e4e4 }),
    (SURFACE_DIRT, Marked { mark: 0x4e3b26, alpha: 0.45, cloud: 0xb39874 }),
    (SURFACE_SAND, Marked { mark: 0x9c8455, alpha: 0.4, cloud: 0xdcc795 }),
    (SURFACE_GRASS, GRASS),
    (SURFACE_MUD_FAINT, Marked { mark: 0x33281a, alpha: 0.5, cloud: 0x5e4a32 }),
    (SURFACE_MUD, Marked { mark: 0x2a2116, alpha: 0.58, cloud: 0x5e4a32 }),
    (SURFACE_MUD_DEEP, Marked { mark: 0x221b12, alpha: 0.64, cloud: 0x5e4a32 }),
];

/// In a winter world everything off the ploughed roads is under snow: packed, blue-grey ruts and powder
/// for dust.
pub const SNOW: Marked = Marked { mark: 0x9fb0c2, alpha: 0.5, cloud: 0xf4f8ff };
/// The ground the snow is ploughed off in winter (`SURFACE_*`).
pub const PLOUGHED: u8 = SURFACE_ASPHALT;

/// The marks and dust of `surface` (`SURFACE_*`), in a `winter` world or not.
pub fn marked(surface: u8, winter: bool) -> Marked {
    if winter && surface != PLOUGHED {
        return SNOW;
    }
    MARKS.iter().find(|(kind, _)| *kind == surface).map_or(GRASS, |(_, marked)| *marked)
}

/// How long a mark takes to fade away, seconds.
pub const MARK_LIFE: f32 = 15.0;
/// The shortest piece of a mark, metres: a wheel lays a new quad once it has moved this far.
pub const MARK_STEP: f32 = 0.35;
/// A wheel that jumps further than this between marks starts a new strip, metres: a respawn.
pub const MARK_JUMP: f32 = 4.0;
/// A vehicle drawn moving faster than this between two frames was put somewhere else (a respawn, a
/// snapshot after a gap), m/s: what its wheels did between them means nothing, so its marks lift and
/// its speed is measured afresh.
pub const JUMP: f32 = 150.0;
/// How far over the ground a mark lies, metres.
pub const MARK_LIFT: f32 = 0.03;
/// The pieces of marks kept at most: the oldest gives way. The Quest keeps half as many.
pub const MARKS_KEPT: ByClient<usize> = ByClient { browser: 4000, quest: 2048 };
/// Vehicles further from the eye than this lay no marks, metres, and further than `TYRE_PARTICLES`
/// throw nothing up.
pub const MARK_RANGE: f32 = 200.0;
pub const TYRE_PARTICLES: f32 = 120.0;

/// How hard a tyre is seen to slide, worked out from how the vehicle is drawn moving (`tyre_slip`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slip {
    /// The speed of the contact across the wheel under which the tyre grips, m/s, and how much
    /// faster it slides flat out.
    pub grip: f32,
    pub slide: f32,
    /// The braking (m/s²) over which the wheels lock, the speed it needs, m/s, how much more braking
    /// locks them fully, and how locked they are as they start to.
    pub lock: f32,
    pub lock_speed: f32,
    pub lock_span: f32,
    pub lock_from: f32,
    /// The acceleration (m/s²) over which a launch spins the driven wheels, the speed under which it
    /// can, m/s, the speed it must already be going (a car standing still spins nothing), how much
    /// more spins them fully, and how spun they are as they start to.
    pub spin: f32,
    pub spin_speed: f32,
    pub spin_moving: f32,
    pub spin_span: f32,
    pub spin_from: f32,
}

pub const SLIP: Slip = Slip { grip: 1.8, slide: 5.0, lock: 8.0, lock_speed: 5.0, lock_span: 6.0, lock_from: 0.4, spin: 8.5, spin_speed: 14.0, spin_moving: 0.5, spin_span: 3.0, spin_from: 0.3 };

/// How hard a tyre is sliding, 0 gripping to 1 flat out: `sideways` is the speed of its contact point
/// across the wheel, m/s, `speed` the vehicle's along its nose and `accel` how fast that changes,
/// m/s². `driven` wheels also spin on a hard launch. The browser's `tyreSlip` is held to it by the
/// cases in its copy (`slipChecks`).
pub fn tyre_slip(sideways: f32, speed: f32, accel: f32, driven: bool) -> f32 {
    let s = SLIP;
    let slide = ((sideways.abs() - s.grip) / s.slide).clamp(0.0, 1.0);
    let braking = -accel * speed.signum();
    let locked = if speed.abs() > s.lock_speed && braking > s.lock { ((braking - s.lock) / s.lock_span + s.lock_from).min(1.0) } else { 0.0 };
    let spun = if driven && speed.abs() > s.spin_moving && speed.abs() < s.spin_speed && accel > s.spin { ((accel - s.spin) / s.spin_span + s.spin_from).min(1.0) } else { 0.0 };
    slide.max(locked).max(spun)
}

/// Cases of `tyre_slip` for the browser's copy to be held to: sideways, speed, acceleration, whether
/// driven.
pub const SLIP_CASES: [(f32, f32, f32, bool); 10] = [
    (0.0, 10.0, 0.0, true),
    (1.5, 10.0, 0.0, false),
    (4.0, 10.0, 0.0, false),
    (-9.0, 10.0, 0.0, false),
    (0.0, 12.0, -10.0, false),
    (0.0, -12.0, 12.0, false),
    (0.0, 3.0, -20.0, false),
    (0.0, 4.0, 10.0, true),
    (0.0, 4.0, 10.0, false),
    (2.5, 0.2, 12.0, true),
];

/// How deep a rut soft ground takes from a wheel that is not sliding, and from how fast.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rut {
    /// A marsh's, from anything rolling faster than `wet_speed`, m/s.
    pub wet: f32,
    pub wet_speed: f32,
    /// Other soft ground's, from a track rolling faster than `tracked_speed` and a tyre faster than
    /// `rolling_speed`, m/s.
    pub soft: f32,
    pub tracked_speed: f32,
    pub rolling_speed: f32,
    /// A wheel marks the ground once its slip or rut is over `from`, `boost` darker than that.
    pub from: f32,
    pub boost: f32,
}

pub const RUT: Rut = Rut { wet: 0.6, wet_speed: 0.5, soft: 0.35, tracked_speed: 0.5, rolling_speed: 8.0, from: 0.12, boost: 0.2 };

/// Puffs of smoke or dust off a sliding tyre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kick {
    /// Puffs a second at full slip, and the slip under which there are none.
    pub rate: f32,
    pub from: f32,
    /// How opaque a puff is, how big when it leaves the tyre and when it dies, metres, and about how
    /// long it lasts, seconds.
    pub alpha: f32,
    pub size: [f32; 2],
    pub life: f32,
}

/// White smoke off a tyre sliding on asphalt.
pub const TYRE_SMOKE: Kick = Kick { rate: 45.0, from: 0.15, alpha: 0.45, size: [0.5, 3.2], life: 2.2 };
/// Dust off a tyre sliding off the road: a hard turn, a lock or a spin pulling away, none off a car
/// rolling along. Off grass it is thinner (`GRASS_DUST`).
pub const DUST: Kick = Kick { rate: 22.0, from: 0.0, alpha: 0.4, size: [0.7, 3.6], life: 2.0 };
pub const GRASS_DUST: f32 = 0.28;
/// Stones flung back off a tyre sliding on dirt or sand, a second at full slip, and the slip under
/// which there are none; in their two colours.
pub const GRAVEL_RATE: f32 = 60.0;
pub const GRAVEL_FROM: f32 = 0.2;
pub const STONES: [u32; 2] = [0x3d3022, 0x6b5a45];
/// Clods of mud flung off the tyres in a marsh, a second at full slip, and as much again for each
/// `CLOD_SPAN` m/s faster than `CLOD_SPEED` it goes; in their two colours.
pub const CLOD_RATE: f32 = 40.0;
pub const CLOD_SPEED: f32 = 4.0;
pub const CLOD_SPAN: f32 = 12.0;
pub const CLODS: [u32; 2] = [0x2b2116, 0x3c3020];
/// Spray off a wheel in water faster than `SPRAY_SPEED`, m/s: this many throws a second for each m/s.
pub const SPRAY_SPEED: f32 = 3.0;
pub const SPRAY_RATE: f32 = 1.2;
/// A helicopter higher than this over the ground stirs no dust, metres.
pub const DOWNWASH_HEIGHT: f32 = 14.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asphalt_takes_rubber_mud_darker_the_wetter_and_winter_snow_off_the_road() {
        assert_eq!(marked(SURFACE_ASPHALT, true).mark, 0x161616, "a ploughed road keeps its rubber");
        assert_eq!(marked(SURFACE_DIRT, true), SNOW);
        assert!(marked(SURFACE_MUD_DEEP, false).alpha > marked(SURFACE_MUD_FAINT, false).alpha);
        assert_eq!(marked(200, false), GRASS, "ground not listed is grass");
    }

    #[test]
    fn a_tyre_grips_slides_across_locks_under_hard_braking_and_spins_on_a_hard_launch() {
        assert_eq!(tyre_slip(1.5, 10.0, 0.0, false), 0.0);
        assert_eq!(tyre_slip(-9.0, 10.0, 0.0, false), 1.0);
        assert!(tyre_slip(0.0, 12.0, -10.0, false) > 0.4, "braking hard going forwards");
        assert!(tyre_slip(0.0, -12.0, 12.0, false) > 0.4, "and going backwards");
        assert_eq!(tyre_slip(0.0, 3.0, -20.0, false), 0.0, "too slow to lock");
        assert!(tyre_slip(0.0, 4.0, 10.0, true) > 0.3 && tyre_slip(0.0, 4.0, 10.0, false) == 0.0, "only a driven wheel spins");
        assert!((tyre_slip(2.5, 0.2, 12.0, true) - 0.7 / 5.0).abs() < 1e-6, "a car standing still spins nothing, only slides");
    }
}
