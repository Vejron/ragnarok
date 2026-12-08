//! How an ape moves (APE.md): by its hands alone. The server and the client's prediction both run
//! it, through `sim::Physics::step_character`; what the hands meet is the physics' to say, and what
//! is here is the arithmetic round it.

use crate::consts::*;

/// Where an input frame's `hands` put an ape's two hands, left then right, metres from the middle of
/// its capsule along the world's axes, each brought in to `APE_REACH`.
pub fn hands(wire: [i16; 6]) -> [[f32; 3]; 2] {
    let hand = |at: usize| {
        let offset: [f32; 3] = std::array::from_fn(|axis| f32::from(wire[at + axis]) / 1000.0);
        let length = offset.iter().map(|v| v * v).sum::<f32>().sqrt();
        if length > APE_REACH { offset.map(|v| v * APE_REACH / length) } else { offset }
    };
    [hand(0), hand(3)]
}

/// Two hands' offsets as an input frame carries them, millimetres.
pub fn to_wire(hands: [[f32; 3]; 2]) -> [i16; 6] {
    std::array::from_fn(|i| (hands[i / 3][i % 3] * 1000.0).round().clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16)
}

/// `velocity` held to `APE_MAX_SPEED`, m/s.
pub fn capped(velocity: [f32; 3]) -> [f32; 3] {
    let speed = velocity.iter().map(|v| v * v).sum::<f32>().sqrt();
    if speed > APE_MAX_SPEED { velocity.map(|v| v * APE_MAX_SPEED / speed) } else { velocity }
}

/// An ape's velocity after a tick, m/s, from the one it began the tick with. `moved` is how far its
/// body went this tick, metres, gravity's pull included; `held` and `was_held` say whether a hand is
/// on something now and was the tick before, and `grounded` whether the body rests on the ground.
///
/// Held, the velocity follows the body, eased (`APE_VELOCITY_BLEND`), so a hand that stops dead does
/// not stop a swing. The tick the last hand lets go it is thrown (`APE_FLING`). In the air it is
/// what the body really did, so a wall takes away what went into it; sitting on the ground it slides
/// to a stop (`APE_GROUND_KEEP`).
pub fn velocity_after(velocity: [f32; 3], moved: [f32; 3], held: bool, was_held: bool, grounded: bool, dt: f32) -> [f32; 3] {
    let actual = moved.map(|d| d / dt);
    if held {
        return capped(std::array::from_fn(|i| velocity[i] + (actual[i] - velocity[i]) * APE_VELOCITY_BLEND));
    }
    if was_held {
        return capped(velocity.map(|v| v * APE_FLING));
    }
    if grounded {
        return [actual[0] * APE_GROUND_KEEP, 0.0, actual[2] * APE_GROUND_KEEP];
    }
    capped(actual)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hands_cross_the_wire_to_the_millimetre_and_are_brought_in_to_an_arms_reach() {
        let near = [[0.3, -0.25, -0.5], [-0.3, 0.1234, 0.2]];
        let back = hands(to_wire(near));
        for (a, b) in near.iter().flatten().zip(back.iter().flatten()) {
            assert!((a - b).abs() <= 0.0005, "{a} {b}");
        }
        let [far, _] = hands(to_wire([[0.0, 3.0, -4.0], [0.0; 3]]));
        let length = far.iter().map(|v| v * v).sum::<f32>().sqrt();
        assert!((length - APE_REACH).abs() < 1e-4, "{length}");
        assert!(far[1] > 0.0 && far[2] < 0.0, "in the same direction");
    }

    #[test]
    fn a_hand_letting_go_throws_the_ape_no_faster_than_its_top_speed() {
        let dt = 1.0 / TICK_RATE as f32;
        let mut velocity = [0.0; 3];
        // A hand moves the body 5 cm a tick, 3 m/s, for a quarter of a second.
        for _ in 0..15 {
            velocity = velocity_after(velocity, [0.0, 0.0, -0.05], true, true, false, dt);
        }
        assert!((velocity[2] + 3.0).abs() < 0.05, "{velocity:?}");
        let thrown = velocity_after(velocity, [0.0, 0.0, -0.05], false, true, false, dt);
        assert!((thrown[2] / velocity[2] - APE_FLING).abs() < 1e-4);
        let fast = velocity_after([0.0, 0.0, -20.0], [0.0; 3], false, true, false, dt);
        assert!((fast[2] + APE_MAX_SPEED).abs() < 1e-4, "{fast:?}");
    }

    #[test]
    fn an_ape_sitting_on_the_ground_slides_to_a_stop() {
        let dt = 1.0 / TICK_RATE as f32;
        let mut velocity = [2.0, 0.0, 0.0];
        // Two seconds.
        for _ in 0..120 {
            velocity = velocity_after(velocity, [velocity[0] * dt, 0.0, 0.0], false, false, true, dt);
        }
        assert!(velocity[0].abs() < 0.01, "{velocity:?}");
    }
}
