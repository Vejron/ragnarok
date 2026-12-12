//! A Titan's rotary cannon as its rounds leave it, as the browser's `TitanModel.kick` has it: each
//! round kicks the fist back along the forearm, and it swings back on a soft spring, and the three
//! barrels come round to the next. A round is told by the gun's count of them in its `turret`
//! component going up.
//!
//! A vehicle's gun runs back on its slide when it fires and is pushed home again (`Slide`), as the
//! browser's `TankModel.recoil` and its like have it.

use shared::consts::{KIND_AMV, KIND_CB90, KIND_HELI, KIND_PBV, KIND_PLANE, KIND_POLICE_HELI, KIND_SEAPLANE, KIND_STRF, KIND_STRV, KIND_STRV122, KIND_TANK, KIND_TECHNICAL};
use shared::vehicles::titan::TITAN_GUN_BARRELS;
use std::collections::HashMap;
use std::f32::consts::TAU;

/// How fast a round leaving the gun kicks its fist back along the forearm, m/s.
pub const GUN_KICK: f32 = 6.0;
/// How fast the arm swings back, Hz, and how much of each swing is lost.
pub const ARM_SWAY_HZ: f32 = 1.4;
pub const ARM_SWAY_DAMPING: f32 = 0.3;
/// The furthest the fist is kicked, metres.
pub const ARM_KICK_MOST: f32 = 3.0;
/// How quickly the barrels come round to the next one after a round, per second: most of the way in
/// a tenth of a second.
pub const BARREL_TURN_RATE: f32 = 25.0;
/// The longest step the spring takes at once, seconds, so a slow frame does not throw it.
const LONGEST: f32 = 0.05;

/// One Titan's gun.
#[derive(Clone, Copy, Debug, Default)]
pub struct Kick {
    /// The gun's count of rounds when it was last seen, modulo 256.
    shots: Option<u8>,
    /// How far the fist is kicked back along the forearm, metres, and how fast, m/s.
    back: f32,
    speed: f32,
    /// How far the barrels are turned about the forearm's line, radians, and how far they are still
    /// to turn.
    pub turn: f32,
    owed: f32,
}

impl Kick {
    /// The gun `seconds` on, its count of rounds now `shots`: the rounds since it was last seen each
    /// kick, and none at its first sight. Answers how far the fist is kicked back, metres.
    pub fn step(&mut self, shots: u8, seconds: f32) -> f32 {
        let fired = self.shots.map_or(0, |before| shots.wrapping_sub(before));
        self.shots = Some(shots);
        self.speed += GUN_KICK * f32::from(fired);
        self.owed += TAU / TITAN_GUN_BARRELS as f32 * f32::from(fired);
        let dt = seconds.min(LONGEST);
        let w = TAU * ARM_SWAY_HZ;
        self.speed = (self.speed - self.back * w * w * dt) * (1.0 - 2.0 * ARM_SWAY_DAMPING * w * dt).max(0.0);
        self.back = (self.back + self.speed * dt).clamp(-ARM_KICK_MOST, ARM_KICK_MOST);
        let step = self.owed * (1.0 - (-BARREL_TURN_RATE * seconds).exp());
        self.turn = (self.turn + step) % TAU;
        self.owed -= step;
        self.back
    }

    /// How far the fist is kicked back along the forearm, metres.
    pub fn back(&self) -> f32 {
        self.back
    }
}

/// Every Titan's gun that was drawn in the frame before, by its entity.
#[derive(Default)]
pub struct Kicks {
    kicks: HashMap<u32, (bool, Kick)>,
}

impl Kicks {
    /// Forgets the guns that were not drawn in the frame before, and starts a frame.
    pub fn begin(&mut self) {
        self.kicks.retain(|_, (drawn, _)| std::mem::take(drawn));
    }

    /// Titan `id`'s gun this frame (`Kick::step`).
    pub fn step(&mut self, id: u32, shots: u8, seconds: f32) -> Kick {
        let (drawn, kick) = self.kicks.entry(id).or_default();
        *drawn = true;
        kick.step(shots, seconds);
        *kick
    }
}

/// How a kind's gun runs back when it fires.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slide {
    /// How far back the gun is at the shot, metres.
    pub stroke: f32,
    /// How long it takes to come home, seconds.
    pub seconds: f32,
    /// Whether it comes home fast at first and slower at the end, as a cannon on its recuperator
    /// does, or at one speed, as a machine gun's.
    pub eased: bool,
    /// Whether it runs back along its barrel's own line, however that is raised, or level in the
    /// frame of the turret it sits in.
    pub along: bool,
}

impl Slide {
    /// The slide of kind `kind`'s main gun (the `RECOIL_STROKE` and `RECOIL_SECONDS` of the
    /// browser's `tank.ts`, `amv.ts`, `heli.ts`, `policeheli.ts`, `technical.ts` and `plane.ts`, and
    /// the tanks' own `recoilStroke`), or `None` for a kind whose gun does not run back.
    pub fn of(kind: u8) -> Option<Self> {
        let cannon = |stroke: f32| Self { stroke, seconds: 0.35, eased: true, along: false };
        let gun = |stroke: f32, seconds: f32| Self { stroke, seconds, eased: false, along: false };
        Some(match kind {
            KIND_TANK | KIND_STRV => cannon(0.5),
            KIND_STRV122 => cannon(0.4),
            KIND_STRF => cannon(0.18),
            KIND_CB90 => cannon(0.12),
            KIND_PBV => cannon(0.1),
            KIND_AMV => Self { stroke: 0.25, seconds: 0.35, eased: false, along: true },
            KIND_TECHNICAL => gun(0.09, 0.12),
            KIND_HELI => gun(0.08, 0.06),
            KIND_PLANE | KIND_SEAPLANE => gun(0.05, 0.05),
            KIND_POLICE_HELI => gun(0.04, 0.05),
            _ => return None,
        })
    }

    /// How far back the gun is `since` seconds after its last round, metres.
    pub fn back(&self, since: f32) -> f32 {
        let left = (1.0 - since / self.seconds).clamp(0.0, 1.0);
        self.stroke * if self.eased { left * left } else { left }
    }
}

/// How long ago each vehicle's main gun last fired, seconds, for those still running back.
#[derive(Default)]
pub struct Slides {
    since: HashMap<u32, f32>,
}

/// The longest any gun takes to come home, seconds: one that fired longer ago is forgotten.
const LONGEST_SLIDE: f32 = 1.0;

impl Slides {
    /// A frame `seconds` long has passed.
    pub fn step(&mut self, seconds: f32) {
        self.since.retain(|_, since| {
            *since += seconds;
            *since < LONGEST_SLIDE
        });
    }

    /// Vehicle `id`'s main gun fired this frame.
    pub fn fired(&mut self, id: u32) {
        self.since.insert(id, 0.0);
    }

    /// How far back vehicle `id`'s gun, of kind `kind`, is now, metres, and whether that is along
    /// its barrel (`Slide::along`).
    pub fn back(&self, id: u32, kind: u8) -> Option<(f32, bool)> {
        let slide = Slide::of(kind)?;
        let back = slide.back(*self.since.get(&id)?);
        (back > 0.0).then_some((back, slide.along))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tanks_barrel_is_at_its_full_stroke_as_it_fires_comes_home_fast_at_first_and_rests_after() {
        let slide = Slide::of(KIND_TANK).expect("a tank's gun runs back");
        assert_eq!(slide.back(0.0), 0.5);
        // Half its time on it has a quarter of the way left: it is eased.
        assert!((slide.back(0.175) - 0.125).abs() < 1e-6, "{}", slide.back(0.175));
        assert_eq!(slide.back(0.35), 0.0);
        assert_eq!(slide.back(5.0), 0.0);
        // A machine gun's comes home at one speed.
        let gun = Slide::of(KIND_TECHNICAL).expect("a technical's gun runs back");
        assert!((gun.back(0.06) - 0.045).abs() < 1e-6, "{}", gun.back(0.06));
        assert_eq!(Slide::of(shared::consts::KIND_TITAN), None, "a Titan's gun kicks its fist instead");
    }

    #[test]
    fn a_gun_that_fired_is_back_until_it_is_home_and_one_that_never_fired_is_not() {
        let mut slides = Slides::default();
        assert_eq!(slides.back(7, KIND_TANK), None);
        slides.fired(7);
        assert_eq!(slides.back(7, KIND_TANK), Some((0.5, false)));
        slides.step(0.175);
        assert!(slides.back(7, KIND_TANK).is_some_and(|(back, _)| (back - 0.125).abs() < 1e-6));
        // Fired again on its way home, it is at its full stroke again.
        slides.fired(7);
        assert_eq!(slides.back(7, KIND_TANK).map(|(back, _)| back), Some(0.5));
        slides.step(0.4);
        assert_eq!(slides.back(7, KIND_TANK), None, "home");
        slides.step(1.0);
        assert!(slides.since.is_empty(), "forgotten");
    }

    #[test]
    fn a_gun_first_seen_has_not_fired_and_each_round_after_kicks_the_fist_back_and_swings_it_home() {
        let mut kick = Kick::default();
        assert_eq!(kick.step(255, 0.011), 0.0, "first seen");
        // Two rounds, the count going round past 255.
        kick.step(1, 0.011);
        let mut furthest: f32 = 0.0;
        for _ in 0..30 {
            furthest = furthest.max(kick.step(1, 0.011));
        }
        assert!((0.2..ARM_KICK_MOST).contains(&furthest), "{furthest}");
        for _ in 0..600 {
            kick.step(1, 0.011);
        }
        assert!(kick.back().abs() < 0.01, "home again: {}", kick.back());
        // The barrels came round by two of their three.
        assert!((kick.turn - 2.0 * TAU / 3.0).abs() < 1e-3, "{}", kick.turn);
    }

    #[test]
    fn a_titan_not_drawn_for_a_frame_is_forgotten_and_its_gun_seen_afresh() {
        let mut kicks = Kicks::default();
        kicks.begin();
        kicks.step(7, 10, 0.011);
        kicks.begin();
        kicks.begin();
        // Seen again with ten more rounds counted, which went while it was out of sight.
        assert_eq!(kicks.step(7, 20, 0.011).back(), 0.0);
    }
}
