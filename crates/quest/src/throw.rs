//! A grenade thrown from the hand. The trigger is closed round it and let go to throw it, and it
//! leaves the hand the way and about as fast as the hand was moving as it opened: the controller's
//! own velocity at the fastest of its swing just before, which the app sends as the hand's `Barrel`
//! with the press that throws (`ClientAim::speed`). A hand that only opens drops it.

use client_core::Barrel;
use std::collections::VecDeque;

/// How many of the hand's velocities running a throw is the mean of, about 33 ms at 90 Hz: one
/// frame's is noisy.
pub const SWING_FRAMES: usize = 3;
/// How far back from the trigger opening the fastest of the swing is looked for, seconds: a hand lets
/// go late, as the arm is already slowing at the end of the throw, and it is the swing before that
/// the grenade leaves with.
pub const SWING_WINDOW: f64 = 0.15;
/// How much faster a grenade leaves than the hand that throws it: nothing weighs in a controller,
/// so a swing that feels hard is gentler than an arm throwing a real one. Measured on the headset, a
/// hard overarm swing of an ape's arm reaches 6 to 7.5 m/s, which this makes 22 to 29 m/s, over the
/// server's `GRENADE_THROW_MAX` of 20 (about 40 m): the player asked for three times the 1.3 first
/// tried, whose hard throws went 5 to 9 m.
pub const THROW_GAIN: f32 = 3.9;
/// How long the hand as it let go is sent in place of where it is now, seconds: the press that
/// throws is acted on a couple of ticks after the hand that went with it arrives (the server's jitter
/// buffer), and the hand would have moved on by then.
pub const LATCHED: f64 = 0.2;
/// Slower than this, m/s, a hand is still and the way it moves means nothing.
const STILL: f32 = 0.05;

/// The hand that throws, frame by frame.
#[derive(Debug, Default)]
pub struct Throw {
    /// The hand's velocities over the last `SWING_WINDOW`, m/s along the world's axes, with when
    /// each was, seconds, newest last.
    recent: VecDeque<(f64, [f32; 3])>,
    /// The trigger is closed round a grenade.
    held: bool,
    /// The hand as it let go, and until when it is sent, seconds.
    latched: Option<(Barrel, f64)>,
}

/// What the frame sends of the hand: the `Barrel` in place of a gun's, if there is one, and whether
/// this is the frame the grenade is let go of, which presses fire once.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sent {
    pub barrel: Option<Barrel>,
    pub thrown: bool,
}

impl Throw {
    /// One frame at `now` seconds: `grenade` while a grenade is in the hand and the player plays,
    /// `pulled` while the trigger is held, and the hand, if it is tracked: where it is from the middle
    /// of the capsule and its velocity, metres and m/s along the world's axes.
    pub fn frame(&mut self, now: f64, grenade: bool, pulled: bool, hand: Option<([f32; 3], [f32; 3])>) -> Sent {
        if let Some((barrel, until)) = self.latched {
            if now < until {
                return Sent { barrel: Some(barrel), thrown: false };
            }
            self.latched = None;
        }
        let Some((at, velocity)) = hand.filter(|_| grenade) else {
            self.held = false;
            self.recent.clear();
            return Sent::default();
        };
        self.recent.push_back((now, velocity));
        while self.recent.front().is_some_and(|&(then, _)| now - then > SWING_WINDOW) {
            self.recent.pop_front();
        }
        let still = Barrel { muzzle: at, ..Barrel::default() };
        if pulled {
            self.held = true;
            return Sent { barrel: Some(still), thrown: false };
        }
        if !std::mem::take(&mut self.held) {
            return Sent { barrel: Some(still), thrown: false };
        }
        let swing = fastest(&self.recent).map(|v| v * THROW_GAIN);
        let speed = (swing[0] * swing[0] + swing[1] * swing[1] + swing[2] * swing[2]).sqrt();
        // Yaw 0 faces -z and grows to the left; + pitch is up.
        let barrel = match speed > STILL {
            true => Barrel { muzzle: at, yaw: (-swing[0]).atan2(-swing[2]), pitch: (swing[1] / speed).clamp(-1.0, 1.0).asin(), speed },
            false => still,
        };
        self.latched = Some((barrel, now + LATCHED));
        Sent { barrel: Some(barrel), thrown: true }
    }
}

/// The fastest of the swing in `recent`: the mean of the `SWING_FRAMES` velocities running whose mean
/// is fastest, or of all of them if there are fewer.
fn fastest(recent: &VecDeque<(f64, [f32; 3])>) -> [f32; 3] {
    let velocities: Vec<[f32; 3]> = recent.iter().map(|&(_, v)| v).collect();
    let mean = |run: &[[f32; 3]]| -> [f32; 3] { std::array::from_fn(|k| run.iter().map(|v| v[k]).sum::<f32>() / run.len().max(1) as f32) };
    let speed = |v: [f32; 3]| v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    velocities.windows(SWING_FRAMES.min(velocities.len()).max(1)).map(mean).max_by(|a, b| speed(*a).total_cmp(&speed(*b))).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const HAND: [f32; 3] = [0.3, 0.4, -0.2];

    #[test]
    fn a_grenade_is_thrown_as_the_trigger_opens_the_way_and_as_fast_as_the_hand_was_swinging() {
        let mut throw = Throw::default();
        // Closed round it, the hand at rest: nothing goes.
        let sent = throw.frame(0.0, true, true, Some((HAND, [0.0; 3])));
        assert_eq!(sent, Sent { barrel: Some(Barrel { muzzle: HAND, ..Barrel::default() }), thrown: false });
        // Swung forward (-z) and up at 10 m/s, then let go.
        let swing = [0.0, 6.0, -8.0];
        for frame in 1..4 {
            assert!(!throw.frame(f64::from(frame) * 0.011, true, true, Some((HAND, swing))).thrown);
        }
        let sent = throw.frame(0.044, true, false, Some((HAND, swing)));
        assert!(sent.thrown);
        let barrel = sent.barrel.unwrap();
        assert!((barrel.speed - 10.0 * THROW_GAIN).abs() < 1e-3, "{barrel:?}");
        assert!(barrel.yaw.abs() < 1e-4 && (barrel.pitch - 0.6435).abs() < 1e-3, "ahead and up: {barrel:?}");
        // The hand as it let go is sent on for a moment wherever it goes after, and throws nothing more.
        let after = throw.frame(0.1, true, false, Some(([0.0; 3], [0.0, -3.0, 0.0])));
        assert_eq!(after, Sent { barrel: Some(barrel), thrown: false });
        let later = throw.frame(0.3, true, false, Some(([0.0; 3], [0.0; 3])));
        assert!(!later.thrown && later.barrel.unwrap().speed == 0.0);
    }

    #[test]
    fn a_grenade_let_go_of_as_the_arm_slows_leaves_as_fast_as_the_swing_was_at_its_fastest() {
        let mut throw = Throw::default();
        // A swing forward that peaks at 12 m/s and has slowed to 2 m/s when the trigger opens, 90 Hz.
        let speeds: [f32; 11] = [1.0, 4.0, 8.0, 12.0, 12.0, 12.0, 9.0, 6.0, 4.0, 3.0, 2.0];
        for (frame, speed) in speeds.iter().enumerate() {
            throw.frame(frame as f64 / 90.0, true, true, Some((HAND, [0.0, 0.0, -speed])));
        }
        let sent = throw.frame(speeds.len() as f64 / 90.0, true, false, Some((HAND, [0.0, 0.0, -2.0])));
        let barrel = sent.barrel.unwrap();
        assert!(sent.thrown && (barrel.speed - 12.0 * THROW_GAIN).abs() < 1e-3, "{barrel:?}");
        // What the hand did longer ago than the window is forgotten.
        let mut throw = Throw::default();
        throw.frame(0.0, true, true, Some((HAND, [0.0, 0.0, -15.0])));
        for frame in 1..30 {
            throw.frame(f64::from(frame) / 90.0, true, true, Some((HAND, [0.0, 0.0, -3.0])));
        }
        let sent = throw.frame(30.0 / 90.0, true, false, Some((HAND, [0.0, 0.0, -3.0])));
        assert!((sent.barrel.unwrap().speed - 3.0 * THROW_GAIN).abs() < 1e-3);
    }

    #[test]
    fn a_hand_that_only_opens_drops_it_and_a_pull_with_no_grenade_throws_nothing() {
        let mut throw = Throw::default();
        throw.frame(0.0, true, true, Some((HAND, [0.0; 3])));
        let sent = throw.frame(0.011, true, false, Some((HAND, [0.0; 3])));
        assert!(sent.thrown && sent.barrel.unwrap().speed == 0.0);
        let mut throw = Throw::default();
        assert_eq!(throw.frame(0.0, false, true, Some((HAND, [0.0; 3]))), Sent::default());
        assert_eq!(throw.frame(0.011, false, false, Some((HAND, [5.0, 0.0, 0.0]))), Sent::default());
    }

    #[test]
    fn a_grenade_put_away_or_a_hand_lost_while_the_trigger_is_closed_is_not_thrown() {
        let mut throw = Throw::default();
        throw.frame(0.0, true, true, Some((HAND, [0.0; 3])));
        // The menu opened, or the slot changed, with the trigger still closed.
        throw.frame(0.011, false, false, Some((HAND, [0.0; 3])));
        assert!(!throw.frame(0.022, true, false, Some((HAND, [0.0; 3]))).thrown);
        throw.frame(0.033, true, true, Some((HAND, [0.0; 3])));
        throw.frame(0.044, true, true, None);
        assert!(!throw.frame(0.055, true, false, Some((HAND, [0.0; 3]))).thrown);
    }
}
