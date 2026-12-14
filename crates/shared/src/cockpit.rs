//! The controls and instruments inside a pilot's cockpit: a stick in the middle, a throttle lever to
//! the left of the seat, a lift lever beside it that is raised to climb, and a dash with two dials,
//! speed on the left and height on the right. Each kind has the levers it flies with: the Ion and the
//! Anvil both, an aeroplane the throttle alone and a helicopter the lift lever alone, which is its
//! collective.
//!
//! They are laid out from the pilot's eye (`seat_heads[0]`), so one layout fits every craft that has
//! them. The Blender scripts build them from the same numbers (`tools/vehicles/common.py`,
//! `cockpit`), and the headset's player reaches for them where these say they are
//! ([docs/VEHICLES.md#cockpits](../../../docs/VEHICLES.md#cockpits)). Positions are in the hull frame (+x right, +y up,
//! -z ahead), metres.

use crate::consts::{KIND_AIR_AMBULANCE, KIND_ANVIL, KIND_HELI, KIND_ION, KIND_PLANE, KIND_POLICE_HELI, KIND_SEAPLANE};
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

/// Where the lift lever's hinge is from the pilot's eye, metres: further out to the left than the
/// throttle and behind its grip, so the arm runs ahead from it to the hand, as a helicopter's
/// collective does.
pub const LIFT_FROM_EYE: [f32; 3] = [-0.42, -0.66, 0.02];
/// How long the lift lever is from its hinge to the middle of its grip, metres.
pub const LIFT_LENGTH: f32 = 0.34;
/// How far the lift lever's arm rises over level with it in the middle of its travel, radians.
pub const LIFT_REST: f32 = 0.45;
/// How far the lift lever swings from right down to right up, radians: its grip rises 0.3 m, the
/// reach of the hand that works a helicopter's collective (`LIFT_LENGTH` times this).
pub const LIFT_SWEEP: f32 = 0.88;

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
/// The speed at the top of a car's speedometer, metres a second (160 km/h, as the browser's).
pub const CAR_DIAL_TOP: f32 = 44.44444;
/// How far a hand closing its grip may be from a car's steering wheel's rim, out of its plane or in
/// it, and still take hold of the wheel, metres.
pub const WHEEL_REACH: f32 = 0.08;

/// A cockpit as it sits in one kind's hull.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cockpit {
    /// The pilot's eye.
    pub eye: [f32; 3],
    /// Where the stick pivots at its foot.
    pub stick: [f32; 3],
    /// Where the throttle lever pivots, if the kind has one.
    pub throttle: Option<[f32; 3]>,
    /// Where the lift lever's hinge is, if the kind has one.
    pub lift: Option<[f32; 3]>,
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
    pub fn throttle_knob(&self, share: f32) -> Option<[f32; 3]> {
        let lean = throttle_lean(share);
        Some(plus(self.throttle?, [0.0, THROTTLE_LENGTH * lean.cos(), -THROTTLE_LENGTH * lean.sin()]))
    }

    /// Where the lift lever's grip is with the lever at `share` of its travel (0 right down ..= 1
    /// right up).
    pub fn lift_grip(&self, share: f32) -> Option<[f32; 3]> {
        let rise = lift_rise(share);
        Some(plus(self.lift?, [0.0, LIFT_LENGTH * rise.sin(), -LIFT_LENGTH * rise.cos()]))
    }
}

/// How far the lift lever's arm rises over level at `share` of its travel, radians.
pub fn lift_rise(share: f32) -> f32 {
    LIFT_REST + (share.clamp(0.0, 1.0) - 0.5) * LIFT_SWEEP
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
    // Which levers it has: a throttle, and a lift lever.
    let (throttle, lift) = match kind {
        KIND_ION | KIND_ANVIL => (true, true),
        KIND_PLANE | KIND_SEAPLANE => (true, false),
        KIND_HELI | KIND_POLICE_HELI | KIND_AIR_AMBULANCE => (false, true),
        _ => return None,
    };
    let eye = *vehicle_def(kind).seat_heads.first()?;
    Some(Cockpit {
        eye,
        stick: plus(eye, STICK_FROM_EYE),
        throttle: throttle.then(|| plus(eye, THROTTLE_FROM_EYE)),
        lift: lift.then(|| plus(eye, LIFT_FROM_EYE)),
        dials: DIALS_FROM_EYE.map(|dial| plus(eye, dial)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ion_the_anvil_the_aeroplanes_and_the_helicopters_have_cockpits_and_a_jeep_has_none() {
        for kind in [KIND_ION, KIND_ANVIL, KIND_PLANE, KIND_SEAPLANE, KIND_HELI, KIND_POLICE_HELI, KIND_AIR_AMBULANCE] {
            assert!(cockpit(kind).is_some(), "{kind}");
        }
        assert!(cockpit(crate::consts::KIND_JEEP).is_none());
    }

    #[test]
    fn the_ion_has_both_levers_an_aeroplane_a_throttle_and_a_helicopter_a_collective() {
        let levers = |kind| cockpit(kind).map(|cockpit| (cockpit.throttle.is_some(), cockpit.lift.is_some())).unwrap();
        assert_eq!(levers(KIND_ION), (true, true));
        assert_eq!(levers(KIND_PLANE), (true, false));
        assert_eq!(levers(KIND_HELI), (false, true));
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
        let levers = [cockpit.throttle, cockpit.throttle_knob(0.0), cockpit.throttle_knob(1.0), cockpit.lift, cockpit.lift_grip(0.0), cockpit.lift_grip(1.0)].map(Option::unwrap);
        for point in [cockpit.stick, cockpit.stick_grip(), cockpit.dials[0], cockpit.dials[1]].into_iter().chain(levers) {
            assert!(point.iter().map(|k| k * k).sum::<f32>().sqrt() < ball - 0.05, "{point:?}");
        }
    }

    #[test]
    fn the_levers_are_to_the_left_of_the_stick_and_clear_of_each_other() {
        let cockpit = cockpit(KIND_ION).unwrap();
        let knob = |share| cockpit.throttle_knob(share).unwrap();
        let grip = |share| cockpit.lift_grip(share).unwrap();
        assert!(knob(0.5)[0] < cockpit.stick_grip()[0] - 0.2);
        assert!(grip(0.5)[0] < knob(0.5)[0] - 0.1, "the lift lever is further out");
        // The throttle's knob is 9 cm across and the lift lever's grip 4.4 cm thick, and each swings
        // only ahead and back and up and down: they never meet.
        assert!(knob(0.5)[0] - 0.045 > grip(0.5)[0] + 0.022 + 0.01);
        // Grips far enough apart that a hand on one is out of reach of the other, wherever they stand.
        for a in [0.0, 0.5, 1.0] {
            for b in [0.0, 0.5, 1.0] {
                assert!(distance(knob(a), grip(b)) > GRAB_REACH, "{a} {b}");
            }
        }
    }

    #[test]
    fn the_lift_lever_rises_its_hands_reach_from_right_down_to_right_up() {
        let cockpit = cockpit(KIND_HELI).unwrap();
        let [down, up] = [0.0, 1.0].map(|share| cockpit.lift_grip(share).unwrap());
        assert!((up[1] - down[1] - 0.27).abs() < 0.04, "{down:?} {up:?}");
        assert!(up[2] < cockpit.lift.unwrap()[2] && down[2] < cockpit.lift.unwrap()[2], "the grip is ahead of the hinge");
    }

    #[test]
    fn a_helicopters_cockpit_is_inside_its_hull() {
        for kind in [KIND_HELI, KIND_POLICE_HELI, KIND_AIR_AMBULANCE] {
            let cockpit = cockpit(kind).unwrap();
            let half = vehicle_def(kind).half_extents();
            for point in [cockpit.stick, cockpit.stick_grip(), cockpit.lift.unwrap(), cockpit.lift_grip(0.0).unwrap(), cockpit.lift_grip(1.0).unwrap(), cockpit.dials[0], cockpit.dials[1]] {
                assert!((0..3).all(|k| point[k].abs() < half[k] - 0.05), "{kind} {point:?}");
            }
        }
    }

    #[test]
    fn everything_in_an_aeroplanes_cockpit_is_inside_its_fuselage() {
        for kind in [KIND_PLANE, KIND_SEAPLANE] {
            let cockpit = cockpit(kind).unwrap();
            let half = vehicle_def(kind).half_extents();
            for point in [cockpit.stick, cockpit.throttle.unwrap(), cockpit.throttle_knob(0.0).unwrap(), cockpit.throttle_knob(1.0).unwrap()] {
                assert!(point[0].abs() < half[0] - 0.1 && point[1] > -half[1], "{kind} {point:?}");
            }
        }
    }

    #[test]
    fn the_lever_leans_back_shut_and_ahead_full() {
        let cockpit = cockpit(KIND_ION).unwrap();
        let pivot = cockpit.throttle.unwrap();
        assert!(cockpit.throttle_knob(0.0).unwrap()[2] > pivot[2]);
        assert!(cockpit.throttle_knob(1.0).unwrap()[2] < pivot[2]);
    }

    fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
        (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt()
    }
}
