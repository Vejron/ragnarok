//! The controls and instruments inside a pilot's cockpit: a stick in the middle, a throttle lever to
//! the left of the seat and a dash with two dials, speed on the left and height on the right.
//!
//! They are laid out from the pilot's eye (`seat_heads[0]`), so one layout fits every craft that has
//! them. The Blender scripts build them from the same numbers (`tools/vehicles/common.py`,
//! `cockpit`), and the headset's player reaches for them where these say they are
//! ([docs/COCKPIT.md](../../../docs/COCKPIT.md)). Positions are in the hull frame (+x right, +y up,
//! -z ahead), metres.

use crate::consts::{KIND_ANVIL, KIND_ION, KIND_PLANE, KIND_SEAPLANE};
use crate::vehicles::vehicle_def;

/// Where the stick's foot is from the pilot's eye, metres: it pivots there.
pub const STICK_FROM_EYE: [f32; 3] = [0.0, -0.78, -0.30];
/// How long the stick is from its foot to the top of its grip, metres.
pub const STICK_LENGTH: f32 = 0.36;
/// How far the grip is held below the stick's top, metres: where a hand closes on it.
pub const STICK_HOLD: f32 = 0.05;
/// How far the stick leans over at full deflection, radians.
pub const STICK_TILT: f32 = 0.35;
/// How far a hand moves the grip to lean the stick right over, metres.
pub const STICK_TRAVEL: f32 = 0.10;

/// Where the throttle lever's pivot is from the pilot's eye, metres: to the left of the seat, where
/// the left hand falls on it and leaves the right for the stick.
pub const THROTTLE_FROM_EYE: [f32; 3] = [-0.28, -0.72, -0.10];
/// How long the lever is from its pivot to the middle of its knob, metres.
pub const THROTTLE_LENGTH: f32 = 0.28;
/// How far the lever swings from shut (leaning back) to full (leaning ahead), radians.
pub const THROTTLE_SWEEP: f32 = 0.9;

/// Where the middles of the two dials are from the pilot's eye, metres: speed on the left, height
/// on the right.
pub const DIALS_FROM_EYE: [[f32; 3]; 2] = [[-0.16, -0.36, -0.48], [0.16, -0.36, -0.48]];
/// How far the dash leans back towards the pilot from upright, radians: its face looks at the eye.
pub const DASH_LEAN: f32 = 0.6435;
/// The radius of each dial's face, metres.
pub const DIAL_RADIUS: f32 = 0.065;
/// How far a needle sweeps from the bottom of its scale to the top, radians: from down and to the
/// left round over the top to down and to the right.
pub const DIAL_SWEEP: f32 = 4.712389;
/// The speed at the top of the speed dial's scale, metres a second (300 km/h).
pub const SPEED_DIAL_TOP: f32 = 83.33333;
/// The height over the ground at the top of the height dial's scale, metres.
pub const HEIGHT_DIAL_TOP: f32 = 500.0;
/// How far a hand closing its grip may be from a control's handle and still take it, metres.
pub const GRAB_REACH: f32 = 0.12;

/// A cockpit as it sits in one kind's hull.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cockpit {
    /// The pilot's eye.
    pub eye: [f32; 3],
    /// Where the stick pivots at its foot.
    pub stick: [f32; 3],
    /// Where the throttle lever pivots.
    pub throttle: [f32; 3],
    /// The middles of the speed dial and the height dial.
    pub dials: [[f32; 3]; 2],
}

fn plus(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

impl Cockpit {
    /// Where a hand holds the stick standing upright.
    pub fn stick_grip(&self) -> [f32; 3] {
        plus(self.stick, [0.0, STICK_LENGTH - STICK_HOLD, 0.0])
    }

    /// Where the throttle lever's knob is with the throttle at `share` (0 shut ..= 1 full).
    pub fn throttle_knob(&self, share: f32) -> [f32; 3] {
        let lean = throttle_lean(share);
        plus(self.throttle, [0.0, THROTTLE_LENGTH * lean.cos(), -THROTTLE_LENGTH * lean.sin()])
    }
}

/// How far the lever leans ahead of upright with the throttle at `share`, radians: back when shut.
pub fn throttle_lean(share: f32) -> f32 {
    (share.clamp(0.0, 1.0) - 0.5) * THROTTLE_SWEEP
}

/// Which way a needle points with its dial reading `share` of its scale, radians, turned clockwise
/// from straight up as the pilot looks at it.
pub fn needle(share: f32) -> f32 {
    (share.clamp(0.0, 1.0) - 0.5) * DIAL_SWEEP
}

/// The cockpit of a `kind`'s pilot, if it has one.
pub fn cockpit(kind: u8) -> Option<Cockpit> {
    if !matches!(kind, KIND_ION | KIND_ANVIL | KIND_PLANE | KIND_SEAPLANE) {
        return None;
    }
    let eye = *vehicle_def(kind).seat_heads.first()?;
    Some(Cockpit { eye, stick: plus(eye, STICK_FROM_EYE), throttle: plus(eye, THROTTLE_FROM_EYE), dials: DIALS_FROM_EYE.map(|dial| plus(eye, dial)) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ion_the_anvil_and_the_aeroplanes_have_cockpits_and_a_jeep_has_none() {
        for kind in [KIND_ION, KIND_ANVIL, KIND_PLANE, KIND_SEAPLANE] {
            assert!(cockpit(kind).is_some(), "{kind}");
        }
        assert!(cockpit(crate::consts::KIND_JEEP).is_none());
    }

    #[test]
    fn the_dash_faces_the_pilots_eye() {
        let [_, down, ahead] = DIALS_FROM_EYE[0];
        assert!((DASH_LEAN - (-down / -ahead).atan()).abs() < 1e-3);
    }

    #[test]
    fn everything_in_the_ions_cockpit_is_inside_its_ball() {
        let cockpit = cockpit(KIND_ION).unwrap();
        let ball = crate::vehicles::ion::ION_BALL_RADIUS;
        for point in [cockpit.stick, cockpit.stick_grip(), cockpit.throttle, cockpit.throttle_knob(0.0), cockpit.throttle_knob(1.0), cockpit.dials[0], cockpit.dials[1]] {
            assert!(point.iter().map(|k| k * k).sum::<f32>().sqrt() < ball - 0.05, "{point:?}");
        }
    }

    #[test]
    fn the_lever_is_to_the_left_of_the_stick() {
        let cockpit = cockpit(KIND_ION).unwrap();
        assert!(cockpit.throttle_knob(0.5)[0] < cockpit.stick_grip()[0] - 0.2);
    }

    #[test]
    fn everything_in_an_aeroplanes_cockpit_is_inside_its_fuselage() {
        for kind in [KIND_PLANE, KIND_SEAPLANE] {
            let cockpit = cockpit(kind).unwrap();
            let half = vehicle_def(kind).half_extents();
            for point in [cockpit.stick, cockpit.throttle, cockpit.throttle_knob(0.0), cockpit.throttle_knob(1.0)] {
                assert!(point[0].abs() < half[0] - 0.1 && point[1] > -half[1], "{kind} {point:?}");
            }
        }
    }

    #[test]
    fn the_lever_leans_back_shut_and_ahead_full() {
        let cockpit = cockpit(KIND_ION).unwrap();
        assert!(cockpit.throttle_knob(0.0)[2] > cockpit.throttle[2]);
        assert!(cockpit.throttle_knob(1.0)[2] < cockpit.throttle[2]);
    }
}
