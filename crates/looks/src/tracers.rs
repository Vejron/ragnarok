//! What a round leaves behind it in the air (the browser's `trails.ts`): a hot streak of light, a
//! tracer, and a line of smoke that hangs, widens and drifts, each a ribbon laid where the round went
//! and fading as it ages. The browser lays them as ribbons (its engine's `ribbons.ts`). The Quest
//! draws the hot one as a streak from the round back as far as it flew in the ribbon's life
//! (`vkengine::streaks`), and the smoke as puffs left along the way (`vkengine::effects::wake`).

use crate::ByClient;
use crate::effects::BOLT_GREEN;
use shared::protocol::{
    PROJECTILE_AMV_BOMB, PROJECTILE_BALL, PROJECTILE_BOMB, PROJECTILE_BULLET, PROJECTILE_CANNON, PROJECTILE_CANNON_AP, PROJECTILE_DISC_DRIVER, PROJECTILE_DISC_PUTTER, PROJECTILE_EGG, PROJECTILE_FLARE,
    PROJECTILE_GOLF_BALL, PROJECTILE_GRENADE, PROJECTILE_HE, PROJECTILE_MORTAR, PROJECTILE_ROCKET, PROJECTILE_ROTARY, PROJECTILE_SHELL, PROJECTILE_SMOKE, PROJECTILE_TORPEDO,
};

/// A driver disc's orange: its paint, and the streak it leaves.
pub const DISC_DRIVER: u32 = 0xff6a1a;
/// A putter disc's blue.
pub const DISC_PUTTER: u32 = 0x2a7fd6;

/// How many times as wide as its core a hot streak's sheath is, the soft glow of the colour it cools
/// to laid round it, and how bright the sheath is along its middle against the core.
pub const SHEATH_WIDTH: f32 = 5.0;
pub const SHEATH_GLOW: f32 = 0.12;

/// The least a hot streak with no `least` of its own is drawn wide, pixels. The browser lets one
/// go thinner than a pixel far off; a streak that thin flickers in the Quest's eyes, so it keeps two.
pub const LEAST_PIXELS: ByClient<f32> = ByClient { browser: 0.0, quest: 2.0 };

/// One ribbon a round leaves (the browser's `RibbonStyle`): the same along its whole length, its
/// age doing the changing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ribbon {
    /// Its colour where it is laid and what it has aged to at its tail, 0xRRGGBB.
    pub colour: u32,
    pub colour_end: u32,
    /// How many times brighter than paint it is: past 1 it burns towards white.
    pub glow: f32,
    /// How opaque it is where it is laid; it fades to nothing at its tail.
    pub alpha: f32,
    /// How long a piece of it lasts, seconds.
    pub life: f32,
    /// How wide it is where it is laid, metres: a hot streak with a `true_width` is drawn this wide
    /// at most, to be followed far off.
    pub width: f32,
    /// How wide it is at its tail against where it is laid: below 1 a streak that narrows, above 1
    /// smoke that spreads as it hangs.
    pub taper: f32,
    /// How wide it really is, seen up close, metres, if it is drawn wider far off.
    pub true_width: Option<f32>,
    /// The least it is narrowed to on screen, pixels, if it has a `true_width`.
    pub least: Option<f32>,
    /// How far from the eye it is whole, metres, if it fades out nearer: a round's tracer is then a line
    /// drawn out towards what it was fired at, and no bar of light beside the shooter's own gun.
    pub near_fade: Option<f32>,
    /// Light added to what is behind it (a hot streak), not paint laid over it (smoke).
    pub added: bool,
    /// Whether a hot streak has a sheath laid round it in the browser (`SHEATH_WIDTH`). A round's thin
    /// tracer has none: round so fine a line the sheath would show as a second, fatter streak.
    pub sheath: bool,
    /// Whether it is drawn as light with no edge, brightest along its middle and fading to nothing at
    /// its sides, rather than as a solid line (the browser's `soft`; the Quest draws its streak as it
    /// draws any).
    pub soft: bool,
    /// Whether it swells from a rounded point at its head to its full width, rather than ending square
    /// (the browser's `round`; the Quest draws its streak as it draws any).
    pub round: bool,
    /// Whether the haze of distance falls over it; a hot streak glows through.
    pub fog: bool,
    /// How far the round goes before another piece is laid, metres.
    pub step: f32,
    /// How far it has strayed from where it was laid by the end of its life, metres.
    pub wander: f32,
    /// How much of the wind carries it off, 0 to 1.
    pub drift: f32,
}

impl Ribbon {
    /// A ribbon of plain grey paint with nothing else to it, to build the others from.
    const PLAIN: Ribbon = Ribbon {
        colour: 0x808080,
        colour_end: 0x808080,
        glow: 1.0,
        alpha: 1.0,
        life: 1.0,
        width: 0.1,
        taper: 0.0,
        true_width: None,
        least: None,
        near_fade: None,
        added: false,
        sheath: false,
        soft: false,
        round: false,
        fog: true,
        step: 0.5,
        wander: 0.0,
        drift: 0.0,
    };
    /// A hot streak: light added, glowing through the haze, narrowing to a tenth at its tail.
    const HOT: Ribbon = Ribbon { added: true, sheath: true, fog: false, taper: 0.1, ..Ribbon::PLAIN };

    /// How wide its core is drawn up close, metres.
    pub fn near(&self) -> f32 {
        self.true_width.unwrap_or(self.width)
    }
}

/// What a kind of round leaves behind it: its ribbons, the smoke under the streak.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tracer {
    /// Its name in the browser's copy.
    pub name: &'static str,
    pub ribbons: &'static [Ribbon],
}

impl Tracer {
    /// Its hot streak, if it has one.
    pub fn hot(&self) -> Option<&'static Ribbon> {
        self.ribbons.iter().find(|ribbon| ribbon.added)
    }

    /// Its smoke, if it leaves any.
    pub fn smoke(&self) -> Option<&'static Ribbon> {
        self.ribbons.iter().find(|ribbon| !ribbon.added)
    }
}

/// A white-hot core and a pale smoke line behind a rocket: the flame is short, the smoke hangs.
pub const ROCKET: Tracer = Tracer {
    name: "rocket",
    ribbons: &[
        Ribbon { colour: 0xd8d8d2, colour_end: 0x8a8a86, alpha: 0.5, life: 2.4, width: 0.45, taper: 4.0, step: 0.6, wander: 0.9, drift: 1.0, ..Ribbon::PLAIN },
        Ribbon { colour: 0xfff4c8, colour_end: 0xff5a10, glow: 6.0, life: 0.3, width: 0.5, step: 0.35, ..Ribbon::HOT },
    ],
};
/// A tank's or a mortar's shell: a hot streak, and a wake of smoke that widens, kinks and drifts off
/// where it hangs. The streak is as wide as the round up close, and widens only as it draws away
/// from the eye, as the shell itself does.
pub const SHELL: Tracer = Tracer {
    name: "shell",
    ribbons: &[
        Ribbon { colour: 0x6a6a68, colour_end: 0x9a9a96, alpha: 0.42, life: 3.0, width: 0.6, taper: 4.0, step: 1.5, wander: 1.1, drift: 1.0, ..Ribbon::PLAIN },
        Ribbon { colour: 0xffd890, colour_end: 0xff4a10, glow: 4.0, life: 0.28, width: 0.55, true_width: Some(0.12), least: Some(6.0), step: 0.5, ..Ribbon::HOT },
    ],
};
/// An autocannon's or a rotary cannon's round: a hot streak and a thin, short wisp behind it.
pub const CANNON: Tracer = Tracer {
    name: "cannon",
    ribbons: &[
        Ribbon { colour: 0x7a7a78, colour_end: 0xa4a4a0, alpha: 0.22, life: 0.9, width: 0.22, taper: 3.0, step: 2.5, wander: 0.4, drift: 1.0, ..Ribbon::PLAIN },
        Ribbon { colour: 0xffe0a0, colour_end: 0xff5a10, glow: 5.0, life: 0.16, width: 0.24, true_width: Some(0.05), least: Some(4.0), step: 0.4, ..Ribbon::HOT },
    ],
};
/// An Ion's blaster bolt: a short, thick streak, white-green at its heart and green round it, and
/// no smoke.
pub const BOLT: Tracer = Tracer {
    name: "bolt",
    ribbons: &[Ribbon { colour: 0xd8ffd0, colour_end: BOLT_GREEN, glow: 9.0, life: 0.06, width: 0.22, true_width: Some(0.12), least: Some(5.0), step: 0.4, ..Ribbon::HOT }],
};
/// An Anvil's torpedo: a long red-orange tail of light that fades as it hangs, and no smoke.
pub const TORPEDO: Tracer = Tracer {
    name: "torpedo",
    ribbons: &[Ribbon { colour: 0xffd0a0, colour_end: 0xff3a18, glow: 7.0, life: 0.5, width: 0.7, taper: 0.2, step: 0.4, ..Ribbon::HOT }],
};
/// A gun's round: a rifle's, a machine gun's. A soft streak of light that hangs a moment where the
/// round flew and fades out behind it, brightest along its middle with no edge to its sides and rounded
/// at its head: 4 cm wide up close and never under four pixels far off, orange at its head as the other
/// tracers are and cooling to a dim red-brown, so its tail is faint long before it is gone, and faded
/// out within a step of the eye.
pub const BULLET: Tracer = Tracer {
    name: "bullet",
    ribbons: &[Ribbon {
        colour: 0xffb060,
        colour_end: 0x3c1004,
        glow: 6.0,
        life: 0.1,
        width: 0.14,
        taper: 0.3,
        true_width: Some(0.04),
        least: Some(4.0),
        near_fade: Some(1.5),
        sheath: false,
        soft: true,
        round: true,
        step: 0.6,
        ..Ribbon::HOT
    }],
};
/// Round shot: no tracer, only a thin grey smudge of powder smoke behind the iron.
pub const BALL: Tracer = Tracer {
    name: "ball",
    ribbons: &[Ribbon { colour: 0x8a8a86, colour_end: 0xb4b4ae, alpha: 0.28, life: 0.9, width: 0.3, taper: 2.5, step: 0.6, wander: 0.4, drift: 1.0, ..Ribbon::PLAIN }],
};
/// A bomb falling: a faint grey line.
pub const BOMB: Tracer = Tracer {
    name: "bomb",
    ribbons: &[Ribbon { colour: 0x707070, colour_end: 0x9a9a9a, alpha: 0.25, life: 1.2, width: 0.15, taper: 3.0, ..Ribbon::PLAIN }],
};
/// A golf ball in flight: a faint white streak, to follow it against the sky.
pub const GOLF: Tracer = Tracer {
    name: "golf",
    ribbons: &[Ribbon { colour: 0xffffff, colour_end: 0xe8ecef, alpha: 0.35, life: 0.6, width: 0.05, taper: 1.5, ..Ribbon::PLAIN }],
};
/// A disc golf disc in flight: a faint streak of its own colour, to follow its line through the trees.
pub const DISC_DRIVER_WAKE: Tracer = Tracer {
    name: "discDriver",
    ribbons: &[Ribbon { colour: DISC_DRIVER, colour_end: 0xffd0a8, alpha: 0.4, life: 0.8, width: 0.06, taper: 1.5, step: 0.4, ..Ribbon::PLAIN }],
};
pub const DISC_PUTTER_WAKE: Tracer = Tracer {
    name: "discPutter",
    ribbons: &[Ribbon { colour: DISC_PUTTER, colour_end: 0xb8d8f4, alpha: 0.4, life: 0.8, width: 0.06, taper: 1.5, step: 0.4, ..Ribbon::PLAIN }],
};
/// A grenade's faint wake, and a hen's egg's.
pub const GRENADE: Tracer = Tracer {
    name: "grenade",
    ribbons: &[Ribbon { colour: 0x909090, colour_end: 0xb0b0b0, alpha: 0.22, life: 0.7, width: 0.08, taper: 2.0, step: 0.4, ..Ribbon::PLAIN }],
};
/// A smoke canister's arc: a white streak that hangs a moment, the screen's first smoke.
pub const SMOKE: Tracer = Tracer {
    name: "smoke",
    ribbons: &[Ribbon { colour: 0xeceae4, colour_end: 0xd0cec8, alpha: 0.45, life: 2.5, width: 0.25, taper: 2.0, step: 0.4, wander: 0.6, drift: 0.4, ..Ribbon::PLAIN }],
};
/// A flare's climb: a hot streak, and a pale smoke line that hangs where it went up.
pub const FLARE: Tracer = Tracer {
    name: "flare",
    ribbons: &[
        Ribbon { colour: 0xe6e2da, colour_end: 0xa8a6a0, alpha: 0.4, life: 6.0, width: 0.35, taper: 3.0, step: 0.8, wander: 1.4, drift: 1.0, ..Ribbon::PLAIN },
        Ribbon { colour: 0xfff2d0, colour_end: 0xff7020, glow: 6.0, life: 0.35, width: 0.3, step: 0.4, ..Ribbon::HOT },
    ],
};

/// Every tracer, for the browser's copy.
pub const TRACERS: [&Tracer; 14] = [&ROCKET, &SHELL, &CANNON, &BOLT, &TORPEDO, &BULLET, &BALL, &BOMB, &GOLF, &DISC_DRIVER_WAKE, &DISC_PUTTER_WAKE, &GRENADE, &SMOKE, &FLARE];

/// Which tracer each kind of projectile (`PROJECTILE_*`) leaves. One not listed leaves a rocket's.
pub const TRACER_OF: [(u8, &Tracer); 19] = [
    (PROJECTILE_ROCKET, &ROCKET),
    (PROJECTILE_TORPEDO, &TORPEDO),
    (PROJECTILE_SHELL, &SHELL),
    (PROJECTILE_HE, &SHELL),
    (PROJECTILE_MORTAR, &SHELL),
    (PROJECTILE_AMV_BOMB, &SHELL),
    (PROJECTILE_CANNON, &CANNON),
    (PROJECTILE_CANNON_AP, &CANNON),
    (PROJECTILE_ROTARY, &CANNON),
    (PROJECTILE_BULLET, &BULLET),
    (PROJECTILE_BOMB, &BOMB),
    (PROJECTILE_BALL, &BALL),
    (PROJECTILE_GOLF_BALL, &GOLF),
    (PROJECTILE_DISC_DRIVER, &DISC_DRIVER_WAKE),
    (PROJECTILE_DISC_PUTTER, &DISC_PUTTER_WAKE),
    (PROJECTILE_GRENADE, &GRENADE),
    (PROJECTILE_EGG, &GRENADE),
    (PROJECTILE_SMOKE, &SMOKE),
    (PROJECTILE_FLARE, &FLARE),
];

/// The tracer a `PROJECTILE_*` leaves.
pub fn tracer_of(projectile: u8) -> &'static Tracer {
    TRACER_OF.iter().find(|(kind, _)| *kind == projectile).map_or(&ROCKET, |(_, tracer)| tracer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shell_leaves_a_streak_and_smoke_a_torpedo_light_alone_and_a_grenade_smoke_alone() {
        assert_eq!(tracer_of(PROJECTILE_HE).name, "shell");
        assert!(tracer_of(PROJECTILE_SHELL).hot().is_some() && tracer_of(PROJECTILE_SHELL).smoke().is_some());
        assert!(tracer_of(PROJECTILE_TORPEDO).hot().is_some() && tracer_of(PROJECTILE_TORPEDO).smoke().is_none());
        assert!(tracer_of(PROJECTILE_GRENADE).hot().is_none() && tracer_of(PROJECTILE_GRENADE).smoke().is_some());
        assert_eq!(tracer_of(PROJECTILE_EGG), &GRENADE);
    }

    #[test]
    fn every_projectile_is_listed_once_and_every_tracer_has_a_name_of_its_own() {
        for (i, (kind, _)) in TRACER_OF.iter().enumerate() {
            assert!(TRACER_OF[..i].iter().all(|(other, _)| other != kind), "projectile {kind} twice");
        }
        for (i, tracer) in TRACERS.iter().enumerate() {
            assert!(TRACERS[..i].iter().all(|other| other.name != tracer.name), "{} twice", tracer.name);
            assert!(tracer.ribbons.iter().filter(|ribbon| ribbon.added).count() <= 1, "{} has one hot streak at most", tracer.name);
        }
        for (_, tracer) in TRACER_OF {
            assert!(TRACERS.contains(&tracer), "{} is in the browser's copy", tracer.name);
        }
    }

    #[test]
    fn a_streak_drawn_wider_far_off_is_its_true_width_up_close() {
        let hot = SHELL.hot().unwrap();
        assert_eq!(hot.near(), 0.12);
        assert_eq!(BULLET.hot().unwrap().near(), 0.04, "a bullet's is a few centimetres of light up close");
        assert_eq!(ROCKET.hot().unwrap().near(), ROCKET.hot().unwrap().width, "a rocket's flame is as wide near as far");
    }

    #[test]
    fn only_a_rounds_tracer_fades_near_the_eye_and_is_soft_light_without_a_sheath() {
        assert!(BULLET.hot().unwrap().near_fade.is_some());
        assert!(!BULLET.hot().unwrap().sheath && SHELL.hot().unwrap().sheath);
        assert!(TRACERS.iter().filter(|tracer| **tracer != &BULLET).flat_map(|tracer| tracer.ribbons).all(|ribbon| ribbon.near_fade.is_none() && !ribbon.soft && !ribbon.round));
        assert!(BULLET.hot().unwrap().soft && BULLET.hot().unwrap().round, "it is a soft streak of light in its own right, rounded at its head");
    }
}
