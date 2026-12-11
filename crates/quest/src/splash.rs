//! When something goes into the water, heard as the browser hears it: someone's feet going in or
//! coming out (`Surroundings.wade`), a vehicle driving or dropping in (`splashIn` in
//! `client/src/render/tyres.ts`), and a round or a blast meeting the water. The Quest throws no
//! water up yet; a splash is only heard ([`crate::sound::Sound::splash`]).

use std::collections::HashMap;

/// How deep feet must be under the surface to be in the water, metres.
const WADE_DEPTH: f64 = 0.15;
/// Going into the water slower than this, m/s, throws no splash; and a hull must have been out of
/// it this long, seconds, before going back in splashes again: not every wave a hull skips over.
const ENTRY_SPEED: f64 = 1.5;
const ENTRY_DRY: f32 = 0.25;
/// A speed past which a change of place is a jump, not a move, m/s.
const JUMP: f64 = 300.0;

/// A splash: where on the surface, metres; about how big round what went in, metres (0.3 for a
/// bullet, 0.5 for a boot, 5 for a shell), and how hard it came down, m/s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Splash {
    pub at: [f64; 3],
    pub size: f32,
    pub speed: f32,
}

/// What is known of someone's feet or a hull from frame to frame.
struct Followed {
    /// Where it was, metres, and how fast it went, m/s.
    at: [f64; 3],
    velocity: [f64; 3],
    /// Whether it was in the water, and for how long it has been out of it, seconds.
    wet: bool,
    dry_for: f32,
    /// Whether it was seen this frame.
    seen: bool,
}

/// Follows feet and hulls in and out of the water.
#[derive(Default)]
pub struct Splashes {
    followed: HashMap<u32, Followed>,
    /// The splashes since this was last emptied.
    pub heard: Vec<Splash>,
}

impl Splashes {
    /// Starts a frame: what is not seen in it is forgotten at `sweep`.
    pub fn begin(&mut self) {
        for followed in self.followed.values_mut() {
            followed.seen = false;
        }
    }

    /// Forgets what was not seen this frame.
    pub fn sweep(&mut self) {
        self.followed.retain(|_, followed| followed.seen);
    }

    /// Follows `id` to `at`, `seconds` after the frame before, wet or not: whether it was seen
    /// before, and whether it was wet then, how long it had been dry, and how fast it goes now.
    fn follow(&mut self, id: u32, at: [f64; 3], wet: bool, seconds: f32) -> Option<(bool, f32, [f64; 3])> {
        let dt = f64::from(seconds).max(1e-4);
        match self.followed.get_mut(&id) {
            None => {
                self.followed.insert(id, Followed { at, velocity: [0.0; 3], wet, dry_for: 0.0, seen: true });
                None
            }
            Some(followed) => {
                let raw: [f64; 3] = std::array::from_fn(|k| (at[k] - followed.at[k]) / dt);
                if raw.iter().map(|v| v * v).sum::<f64>().sqrt() < JUMP {
                    followed.velocity = raw;
                }
                let was = (followed.wet, followed.dry_for, followed.velocity);
                followed.at = at;
                followed.wet = wet;
                followed.dry_for = if wet { 0.0 } else { followed.dry_for + seconds };
                followed.seen = true;
                Some(was)
            }
        }
    }

    /// Person `id`'s feet at `feet`, metres, with the water's surface at `level` over them if there
    /// is any: a splash as they go in, and a small one as they come out on the move.
    pub fn wade(&mut self, id: u32, feet: [f64; 3], level: Option<f32>, seconds: f32) {
        let level = level.map(f64::from);
        let wet = level.is_some_and(|level| level - feet[1] > WADE_DEPTH);
        let Some((was, _, velocity)) = self.follow(id, feet, wet, seconds) else { return };
        let speed = velocity.iter().map(|v| v * v).sum::<f64>().sqrt();
        let surface = [feet[0], level.unwrap_or(feet[1]), feet[2]];
        if wet && !was {
            self.heard.push(Splash { at: surface, size: 0.45, speed: 2.0 + speed.min(8.0) as f32 });
        } else if !wet && was && speed > 1.0 {
            self.heard.push(Splash { at: surface, size: 0.3, speed: 1.0 });
        }
    }

    /// Vehicle `id` at `at`, its bottom `bottom` metres up and `half_width` metres half as wide, with
    /// the water's surface at `level` if there is any: a splash as it drives or drops in, the bigger
    /// the harder it comes.
    pub fn hull(&mut self, id: u32, at: [f64; 3], bottom: f32, half_width: f32, level: Option<f32>, seconds: f32) {
        let wet = level.is_some_and(|level| bottom < level);
        // Its dry time is read before this frame's, as the browser reads it.
        let Some((was, dry_for, velocity)) = self.follow(id, at, wet, seconds) else { return };
        let (Some(level), true, false) = (level, wet, was) else { return };
        if dry_for < ENTRY_DRY {
            return;
        }
        let across = velocity[0].hypot(velocity[2]);
        let hard = across.max(-velocity[1]);
        if hard < ENTRY_SPEED {
            return;
        }
        let size = (half_width.max(0.6) * 1.2).min(0.5 + hard as f32 * 0.12);
        self.heard.push(Splash { at: [at[0], f64::from(level), at[2]], size, speed: hard as f32 });
    }

    /// A round, or what a blast threw, met the water at `at` (`level` its surface there, if any):
    /// whether it did, and so was heard as a splash of `size` at `speed`.
    pub fn struck(&mut self, at: [f64; 3], level: Option<f32>, size: f32, speed: f32) -> bool {
        let Some(level) = level.filter(|&level| at[1] <= f64::from(level) + 0.05) else { return false };
        self.heard.push(Splash { at: [at[0], f64::from(level), at[2]], size, speed });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: f32 = 1.0 / 90.0;

    #[test]
    fn feet_going_in_splash_coming_out_on_the_move_splash_less_and_first_seen_wet_does_not() {
        let mut splashes = Splashes::default();
        splashes.wade(1, [0.0, 0.0, 0.0], Some(1.0), STEP);
        assert!(splashes.heard.is_empty(), "already in the water when first seen");
        splashes.wade(2, [0.0, 1.0, 0.0], Some(1.0), STEP);
        splashes.wade(2, [0.03, 0.8, 0.0], Some(1.0), STEP);
        assert_eq!(splashes.heard.len(), 1);
        assert!(splashes.heard[0].size == 0.45 && splashes.heard[0].at[1] == 1.0);
        splashes.wade(2, [0.06, 1.0, 0.0], Some(1.0), STEP);
        assert_eq!(splashes.heard.len(), 2, "out again, walking");
        assert!(splashes.heard[1].size < splashes.heard[0].size);
    }

    #[test]
    fn a_hull_driven_in_hard_splashes_but_one_rolling_in_slowly_or_skipping_a_wave_does_not() {
        let mut splashes = Splashes::default();
        for n in 0..30 {
            splashes.hull(1, [f64::from(n) * 0.2, 0.0, 0.0], if n < 29 { 0.5 } else { -0.1 }, 1.0, Some(0.0), STEP);
        }
        assert_eq!(splashes.heard.len(), 1, "18 m/s in");
        assert!(splashes.heard[0].size > 1.0 && splashes.heard[0].speed > 15.0, "{:?}", splashes.heard[0]);
        splashes.heard.clear();
        splashes.hull(1, [6.0, 0.0, 0.0], 0.5, 1.0, Some(0.0), STEP);
        splashes.hull(1, [6.2, 0.0, 0.0], -0.1, 1.0, Some(0.0), STEP);
        assert!(splashes.heard.is_empty(), "out of it for a frame is a wave skipped over");
        for n in 0..30 {
            splashes.hull(2, [f64::from(n) * 0.005, 0.0, 0.0], if n < 29 { 0.5 } else { -0.1 }, 1.0, Some(0.0), STEP);
        }
        assert!(splashes.heard.is_empty(), "rolled in at walking pace");
        assert!(splashes.struck([0.0, -0.5, 0.0], Some(0.0), 0.25, 10.0) && !splashes.struck([0.0, 0.5, 0.0], Some(0.0), 0.25, 10.0));
    }
}
