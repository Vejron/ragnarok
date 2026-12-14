//! A car's steering wheel in the driver's hands ([docs/VEHICLES.md#cockpits](../../../docs/VEHICLES.md#steering-wheel-and-speedometer)).
//!
//! A grip that closes on the wheel's rim takes hold of it, and the wheel turns as far round its column
//! as the hand goes round it. With both hands on it, it turns by what they do together. It steers
//! as the thumbstick does: the turn over the most it turns (`STEERING_RATIO` times the front wheels'
//! lock) is the input's steer axis, clockwise to the right as the driver sees it. Let go, it springs
//! back to the middle and the thumbstick steers again.
//!
//! Positions here are in the hull's frame, metres (+x right, +y up, -z ahead); the column runs along z.

use shared::cockpit::WHEEL_REACH;
use std::f32::consts::{PI, TAU};

/// The driver's hands on the wheel, from frame to frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Wheel {
    /// Where round the hub each hand (left, right) holding the rim was last frame, radians
    /// anticlockwise from the right as the driver sees it.
    holds: [Option<f32>; 2],
    /// Whether each hand's grip was closed last frame: only a grip that closes takes hold.
    closed: [bool; 2],
    /// How far the wheel is turned anticlockwise from straight, radians.
    angle: f32,
}

/// What the hands did with the wheel this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Turned {
    /// The steer axis it asks for, -1 full left ..= 1 full right, while a hand holds it.
    pub steer: Option<f32>,
    /// Which hands took hold of it or let go of it this frame, to be felt.
    pub changed: [bool; 2],
}

/// Where round a wheel whose hub is at `hub` a hand at `hand` is, radians anticlockwise from the
/// right as the driver sees it, if it is on the rim of `radius`.
fn on_rim(hub: [f32; 3], radius: f32, hand: [f32; 3]) -> Option<f32> {
    let (x, y, z) = (hand[0] - hub[0], hand[1] - hub[1], hand[2] - hub[2]);
    (z.abs() <= WHEEL_REACH && (x.hypot(y) - radius).abs() <= WHEEL_REACH).then(|| y.atan2(x))
}

/// `angle` brought into -π ..= π.
fn wrapped(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}

impl Wheel {
    /// One frame of the hands: where each closed grip is (`None` for an open one), on a wheel whose
    /// hub is at `hub` and whose rim is `radius` out, which turns at most `full` radians either way.
    pub fn work(&mut self, hub: [f32; 3], radius: f32, hands: [Option<[f32; 3]>; 2], full: f32) -> Turned {
        let mut turned = Turned::default();
        let mut moves = Vec::with_capacity(2);
        for (side, &hand) in hands.iter().enumerate() {
            match (hand, self.holds[side]) {
                (Some(at), None) if !self.closed[side] => {
                    if let Some(round) = on_rim(hub, radius, at) {
                        self.holds[side] = Some(round);
                        turned.changed[side] = true;
                    }
                }
                // Held, the hand turns the wheel however far it strays from the rim, so long as it
                // stays round the hub.
                (Some(at), Some(was)) => {
                    let round = (at[1] - hub[1]).atan2(at[0] - hub[0]);
                    moves.push(wrapped(round - was));
                    self.holds[side] = Some(round);
                }
                (None, Some(_)) => {
                    self.holds[side] = None;
                    turned.changed[side] = true;
                }
                _ => {}
            }
            self.closed[side] = hand.is_some();
        }
        if self.holds.iter().all(Option::is_none) {
            self.angle = 0.0;
            return turned;
        }
        if !moves.is_empty() {
            self.angle = (self.angle + moves.iter().sum::<f32>() / moves.len() as f32).clamp(-full, full);
        }
        turned.steer = Some(-self.angle / full.max(1e-3));
        turned
    }

    /// Whether a hand holds the wheel.
    pub fn held(&self) -> bool {
        self.holds.iter().any(Option::is_some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HUB: [f32; 3] = [-0.38, 0.2, -0.6];
    const RADIUS: f32 = 0.18;
    const FULL: f32 = 2.4;

    /// A hand on the rim at `round` radians anticlockwise from the right.
    fn at(round: f32) -> [f32; 3] {
        [HUB[0] + RADIUS * round.cos(), HUB[1] + RADIUS * round.sin(), HUB[2]]
    }

    #[test]
    fn a_grip_on_the_rim_takes_the_wheel_and_one_at_the_hub_or_well_off_it_takes_nothing() {
        let mut wheel = Wheel::default();
        let turned = wheel.work(HUB, RADIUS, [Some(at(PI)), None], FULL);
        assert_eq!((turned.changed, turned.steer), ([true, false], Some(0.0)));
        let mut wheel = Wheel::default();
        assert_eq!(wheel.work(HUB, RADIUS, [Some(HUB), None], FULL).steer, None);
        let mut wheel = Wheel::default();
        let out = [HUB[0], HUB[1] + RADIUS + 0.2, HUB[2]];
        assert_eq!(wheel.work(HUB, RADIUS, [None, Some(out)], FULL).steer, None);
    }

    #[test]
    fn turned_a_quarter_clockwise_it_steers_right_by_a_quarter_over_its_whole_turn() {
        let mut wheel = Wheel::default();
        wheel.work(HUB, RADIUS, [None, Some(at(0.0))], FULL);
        // Down the right side, in small steps as a hand goes: clockwise as the driver sees it.
        let mut steer = None;
        for step in 1..=10 {
            steer = wheel.work(HUB, RADIUS, [None, Some(at(-PI / 2.0 * step as f32 / 10.0))], FULL).steer;
        }
        assert!((steer.unwrap() - PI / 2.0 / FULL).abs() < 1e-4, "{steer:?}");
    }

    #[test]
    fn it_turns_no_further_than_its_lock_and_through_the_bottom_without_a_jump() {
        let mut wheel = Wheel::default();
        wheel.work(HUB, RADIUS, [Some(at(PI / 2.0)), None], FULL);
        // Anticlockwise from the top round past the bottom: left, and held at full.
        let mut steer = None;
        for step in 1..=40 {
            steer = wheel.work(HUB, RADIUS, [Some(at(PI / 2.0 + 1.5 * PI * step as f32 / 40.0)), None], FULL).steer;
        }
        assert_eq!(steer, Some(-1.0));
    }

    #[test]
    fn two_hands_turning_opposite_ways_hold_it_straight() {
        let mut wheel = Wheel::default();
        wheel.work(HUB, RADIUS, [Some(at(PI)), Some(at(0.0))], FULL);
        // Both hands rise: the left goes clockwise, the right anticlockwise.
        let turned = wheel.work(HUB, RADIUS, [Some(at(PI - 0.3)), Some(at(0.3))], FULL);
        assert!(turned.steer.unwrap().abs() < 1e-5, "{turned:?}");
    }

    #[test]
    fn let_go_it_springs_back_to_the_middle() {
        let mut wheel = Wheel::default();
        wheel.work(HUB, RADIUS, [Some(at(PI)), None], FULL);
        wheel.work(HUB, RADIUS, [Some(at(PI - 0.5)), None], FULL);
        let turned = wheel.work(HUB, RADIUS, [None, None], FULL);
        assert_eq!((turned.steer, turned.changed, wheel.held()), (None, [true, false], false));
        // Taken again, it is straight.
        assert_eq!(wheel.work(HUB, RADIUS, [Some(at(PI)), None], FULL).steer, Some(0.0));
    }

    #[test]
    fn a_grip_closed_before_it_reached_the_rim_takes_nothing() {
        let mut wheel = Wheel::default();
        wheel.work(HUB, RADIUS, [Some(HUB), None], FULL);
        assert_eq!(wheel.work(HUB, RADIUS, [Some(at(PI)), None], FULL).steer, None);
    }
}
