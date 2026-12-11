//! A Titan's rotary cannon as its rounds leave it, as the browser's `TitanModel.kick` has it: each
//! round kicks the fist back along the forearm, and it swings back on a soft spring, and the three
//! barrels come round to the next. A round is told by the gun's count of them in its `turret`
//! component going up.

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

#[cfg(test)]
mod tests {
    use super::*;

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
