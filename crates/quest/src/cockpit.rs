//! A pilot's cockpit in the headset (`shared::cockpit`): the stick and the throttle lever the
//! player's hands close on and move, and how the stick, the lever and the dials' needles are drawn
//! for what they show ([docs/COCKPIT.md](../../../docs/COCKPIT.md)).
//!
//! - **The stick** is taken by a grip that closes round its handle. Moved ahead the nose goes down,
//!   to the side it turns that way: the same as the right thumbstick pushed as far
//!   (`flying::fly`). Let go, it springs back to the middle.
//! - **The lever** is taken the same way. Pushed ahead it opens the throttle, pulled back it shuts
//!   it, and let go it stays. The throttle is not on the wire: what is sent is the rate the
//!   thumbstick sends, as much as takes the throttle the craft is predicted to have to where the
//!   lever is. Left alone the lever follows the throttle, so the thumbstick works it too.
//! - **An aeroplane's lever** clicks into three notches, as its throttle has three settings: pulled
//!   back it cuts the engine, upright it cruises and pushed ahead it runs at full. It starts at cruise
//!   and is sent as the buttons the browser's Shift and Space are.
//!
//! Positions here are in the hull's frame, metres (+x right, +y up, -z ahead).

use shared::cockpit::{Cockpit, DIALS_FROM_EYE, GRAB_REACH, HEIGHT_DIAL_TOP, SPEED_DIAL_TOP, STICK_TILT, STICK_TRAVEL, THROTTLE_LENGTH, THROTTLE_SWEEP, needle, throttle_lean};
use shared::consts::{BUTTON_JUMP, BUTTON_RUN, TICK_DT};
use shared::quat::{rotate, times};

use crate::turret::Moved;

/// What a hand can take hold of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Stick,
    Throttle,
}

/// A hand closed on a control: which, where the hand was as it closed, and where the lever stood then.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Grasp {
    control: Control,
    from: [f32; 3],
    start: f32,
}

/// The pilot's hands on the controls, from frame to frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pilot {
    /// What each hand (left, right) holds.
    grasps: [Option<Grasp>; 2],
    /// Whether each hand's grip was closed last frame: only a grip that closes takes hold.
    closed: [bool; 2],
    /// Where the lever has been put, 0 shut ..= 1 full, until the throttle has come to it.
    set: Option<f32>,
    /// Where the lever stands, 0 ..= 1, and how far the stick leans to the right and ahead, -1 ..= 1:
    /// what is drawn.
    pub lever: f32,
    pub stick: [f32; 2],
    /// Whether the lever clicks into an aeroplane's notches rather than setting a throttle.
    notched: bool,
}

/// Where an aeroplane's lever stands at cruise, its middle notch.
pub const CRUISE: f32 = 0.5;

/// What the hands did with the controls this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Worked {
    /// The stick held, and how far it leans right and ahead, -1 ..= 1: the right thumbstick's place.
    pub stick: Option<[f32; 2]>,
    /// The input's forward axis that brings the throttle to the lever, while it is on its way there.
    pub forward: Option<f32>,
    /// Which hand holds the stick: its trigger fires and its thumbstick climbs and pushes aside.
    pub stick_hand: Option<usize>,
    /// Which hands took hold of a control or let go of one this frame, to be felt.
    pub changed: [bool; 2],
    /// An aeroplane's lever as the buttons that hold its throttle full (`BUTTON_JUMP`) or cut
    /// (`BUTTON_RUN`); nothing at cruise.
    pub buttons: u32,
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt()
}

impl Pilot {
    /// The seat is taken with the throttle at `throttle`: nothing held, the lever where the throttle is.
    pub fn take(throttle: f32) -> Self {
        Self { lever: throttle, ..Self::default() }
    }

    /// The seat of an aeroplane is taken: its lever clicks into notches, and stands at cruise.
    pub fn aeroplane() -> Self {
        Self { lever: CRUISE, notched: true, ..Self::default() }
    }

    /// Whether this is an aeroplane's lever, with notches.
    pub fn is_notched(&self) -> bool {
        self.notched
    }

    /// The control a grip closing at `hand` takes, if one is within reach and the other hand
    /// does not hold it: the nearer of the two.
    pub fn grab(&self, cockpit: &Cockpit, hand: [f32; 3], other: Option<Control>) -> Option<Control> {
        [(Control::Stick, cockpit.stick_grip()), (Control::Throttle, cockpit.throttle_knob(self.lever))]
            .into_iter()
            .filter(|(control, _)| Some(*control) != other)
            .map(|(control, at)| (control, distance(hand, at)))
            .filter(|(_, away)| *away <= GRAB_REACH)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(control, _)| control)
    }

    /// One frame of the hands: where each closed grip is (`None` for an open one), and the throttle
    /// the craft is predicted to have, 0 ..= 1, which its engines change by at most `rate` a second.
    /// `thumbed` says the thumbstick asks for the throttle to move: it takes over from a lever let go
    /// before the throttle reached it.
    pub fn work(&mut self, cockpit: &Cockpit, hands: [Option<[f32; 3]>; 2], throttle: f32, rate: f32, thumbed: bool) -> Worked {
        let mut worked = Worked::default();
        for (side, &hand) in hands.iter().enumerate() {
            let other = self.grasps[1 - side].map(|grasp| grasp.control);
            match (hand, self.grasps[side]) {
                (Some(at), None) if !self.closed[side] => {
                    if let Some(control) = self.grab(cockpit, at, other) {
                        self.grasps[side] = Some(Grasp { control, from: at, start: self.lever });
                        worked.changed[side] = true;
                    }
                }
                (None, Some(_)) => {
                    self.grasps[side] = None;
                    worked.changed[side] = true;
                }
                _ => {}
            }
            self.closed[side] = hand.is_some();
        }
        self.stick = [0.0; 2];
        let mut lever_held = false;
        for (side, grasp) in self.grasps.iter().enumerate() {
            let (Some(grasp), Some(at)) = (grasp, hands[side]) else { continue };
            let moved: [f32; 3] = std::array::from_fn(|k| at[k] - grasp.from[k]);
            match grasp.control {
                Control::Stick => {
                    self.stick = [(moved[0] / STICK_TRAVEL).clamp(-1.0, 1.0), (-moved[2] / STICK_TRAVEL).clamp(-1.0, 1.0)];
                    worked.stick = Some(self.stick);
                    worked.stick_hand = Some(side);
                }
                Control::Throttle => {
                    // The knob's whole swing is an arc of the lever's length.
                    self.set = Some((grasp.start - moved[2] / (THROTTLE_LENGTH * THROTTLE_SWEEP)).clamp(0.0, 1.0));
                    lever_held = true;
                }
            }
        }
        // An aeroplane's lever follows the hand and drops into the nearest notch when let go.
        if self.notched {
            self.lever = match (lever_held, self.set.take()) {
                (true, Some(set)) => set,
                _ => notch(self.lever),
            };
            worked.buttons = notch_buttons(self.lever);
            return worked;
        }
        // A lever let go stays put until the throttle has come to it, or the thumbstick moves it.
        if !lever_held && (thumbed || self.set.is_some_and(|set| (set - throttle).abs() < 0.005)) {
            self.set = None;
        }
        match self.set {
            Some(set) => {
                self.lever = set;
                worked.forward = Some(forward(set, throttle, rate));
            }
            None => self.lever = throttle,
        }
        worked
    }

    /// What a hand holds, if anything.
    pub fn holds(&self, side: usize) -> Option<Control> {
        self.grasps[side].map(|grasp| grasp.control)
    }
}

/// The notch nearest a lever at `lever`: cut (0), cruise or full (1).
pub fn notch(lever: f32) -> f32 {
    (lever.clamp(0.0, 1.0) * 2.0).round() / 2.0
}

/// The buttons an aeroplane's lever at `lever` holds: full ahead of the cruise notch's reach, cut behind it.
fn notch_buttons(lever: f32) -> u32 {
    if lever > 0.75 {
        BUTTON_JUMP
    } else if lever < 0.25 {
        BUTTON_RUN
    } else {
        0
    }
}

/// The input's forward axis, -1 ..= 1, that moves a throttle at `throttle` to `lever` as fast as its
/// `rate` a second allows, and no further in a tick.
pub fn forward(lever: f32, throttle: f32, rate: f32) -> f32 {
    ((lever - throttle) / (rate * TICK_DT).max(1e-6)).clamp(-1.0, 1.0)
}

/// What the dials read: the craft's speed, m/s, and its height over the ground or the water, metres.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Readings {
    pub speed: f32,
    pub height: f32,
}

/// The way out of the dash's face, towards the pilot's eye.
pub fn dash_normal() -> [f32; 3] {
    let [_, down, ahead] = DIALS_FROM_EYE[0];
    let length = down.hypot(ahead);
    [0.0, -down / length, -ahead / length]
}

/// The way up the dash's face.
pub fn dash_up() -> [f32; 3] {
    let [_, y, z] = dash_normal();
    [0.0, z, -y]
}

/// A turn of `angle` radians about the unit `axis`.
fn about(axis: [f32; 3], angle: f32) -> [f32; 4] {
    let (sin, cos) = (angle * 0.5).sin_cos();
    [axis[0] * sin, axis[1] * sin, axis[2] * sin, cos]
}

/// A part turned by `turn` about the point `pivot` of its model.
pub fn turned(pivot: [f32; 3], turn: [f32; 4]) -> Moved {
    let swung = rotate(turn, pivot);
    Moved { turn, offset: std::array::from_fn(|k| pivot[k] - swung[k]) }
}

/// How the stick is turned about its foot leaning `stick` (right, ahead), -1 ..= 1.
pub fn stick_turn(stick: [f32; 2]) -> [f32; 4] {
    // Leaning ahead is a turn about -x, and to the right one about -z.
    times(about([0.0, 0.0, 1.0], -stick[0] * STICK_TILT), about([1.0, 0.0, 0.0], -stick[1] * STICK_TILT))
}

/// How the lever is turned about its pivot with the throttle at `lever`, 0 ..= 1, from upright.
pub fn lever_turn(lever: f32) -> [f32; 4] {
    about([1.0, 0.0, 0.0], -throttle_lean(lever))
}

/// How the speed needle (0) and the height needle (1) are turned on their dials for `readings`.
pub fn needle_turns(readings: Readings) -> [[f32; 4]; 2] {
    let shares = [readings.speed / SPEED_DIAL_TOP, readings.height / HEIGHT_DIAL_TOP];
    // A needle turns clockwise as the pilot looks at it: about the dash's normal, the other way.
    shares.map(|share| about(dash_normal(), -needle(share)))
}

/// What the dials say in figures, under each needle: "212 km/h" and "84 m".
pub fn figures(readings: Readings) -> [String; 2] {
    [format!("{:.0} km/h", readings.speed * 3.6), format!("{:.0} m", readings.height.max(0.0))]
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::cockpit::cockpit;
    use shared::consts::KIND_ION;

    fn ion() -> Cockpit {
        cockpit(KIND_ION).unwrap()
    }

    fn plus(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|k| a[k] + b[k])
    }

    #[test]
    fn a_grip_closing_on_the_stick_takes_it_and_one_out_of_reach_takes_nothing() {
        let cockpit = ion();
        let mut pilot = Pilot::take(0.0);
        let worked = pilot.work(&cockpit, [Some(plus(cockpit.stick_grip(), [0.03, 0.0, 0.0])), Some([0.0, 0.0, 0.5])], 0.0, 0.5, false);
        assert_eq!((pilot.holds(0), pilot.holds(1)), (Some(Control::Stick), None));
        assert_eq!(worked.changed, [true, false]);
        assert_eq!(worked.stick_hand, Some(0));
    }

    #[test]
    fn a_grip_closed_before_it_reached_a_control_takes_nothing() {
        let cockpit = ion();
        let mut pilot = Pilot::take(0.0);
        pilot.work(&cockpit, [Some([0.0, 0.0, 0.5]), None], 0.0, 0.5, false);
        pilot.work(&cockpit, [Some(cockpit.stick_grip()), None], 0.0, 0.5, false);
        assert_eq!(pilot.holds(0), None);
    }

    #[test]
    fn the_stick_pushed_ahead_and_right_leans_that_way_and_springs_back_let_go() {
        let cockpit = ion();
        let mut pilot = Pilot::take(0.0);
        let grip = cockpit.stick_grip();
        pilot.work(&cockpit, [None, Some(grip)], 0.0, 0.5, false);
        let worked = pilot.work(&cockpit, [None, Some(plus(grip, [STICK_TRAVEL * 2.0, 0.0, -STICK_TRAVEL / 2.0]))], 0.0, 0.5, false);
        let [right, ahead] = worked.stick.unwrap();
        assert!(right == 1.0 && (ahead - 0.5).abs() < 1e-5, "{worked:?}");
        let worked = pilot.work(&cockpit, [None, None], 0.0, 0.5, false);
        assert_eq!((worked.stick, pilot.stick), (None, [0.0; 2]));
    }

    #[test]
    fn the_lever_pushed_ahead_brings_the_throttle_to_it_and_it_stays_there_let_go() {
        let cockpit = ion();
        let rate = 0.5;
        let mut pilot = Pilot::take(0.0);
        let knob = cockpit.throttle_knob(0.0);
        let mut throttle = 0.0f32;
        // Pushed ahead 60 % of its swing.
        let ahead = -0.6 * THROTTLE_LENGTH * THROTTLE_SWEEP;
        pilot.work(&cockpit, [None, Some(knob)], throttle, rate, false);
        for tick in 0..400 {
            let hand = (tick < 10).then_some(plus(knob, [0.0, 0.0, ahead]));
            let worked = pilot.work(&cockpit, [None, hand], throttle, rate, false);
            let forward = worked.forward.unwrap_or(0.0);
            throttle = (throttle + forward * rate * TICK_DT).clamp(0.0, 1.0);
        }
        assert!((throttle - 0.6).abs() < 0.01, "{throttle}");
        assert!((pilot.lever - throttle).abs() < 0.01, "{pilot:?}");
    }

    #[test]
    fn an_aeroplanes_lever_starts_at_cruise_and_pushed_ahead_clicks_into_full_and_stays() {
        let cockpit = cockpit(shared::consts::KIND_PLANE).unwrap();
        let mut pilot = Pilot::aeroplane();
        assert_eq!(pilot.work(&cockpit, [None, None], 0.0, 1.0, false).buttons, 0);
        let knob = cockpit.throttle_knob(CRUISE);
        pilot.work(&cockpit, [Some(knob), None], 0.0, 1.0, false);
        // Pushed most of the way to full, and let go.
        let worked = pilot.work(&cockpit, [Some(plus(knob, [0.0, 0.0, -0.4 * THROTTLE_LENGTH * THROTTLE_SWEEP])), None], 0.0, 1.0, false);
        assert_eq!(worked.buttons, BUTTON_JUMP);
        let worked = pilot.work(&cockpit, [None, None], 0.0, 1.0, false);
        assert_eq!((worked.buttons, pilot.lever, worked.forward), (BUTTON_JUMP, 1.0, None));
        // Pulled back to the first notch it cuts the engine.
        let knob = cockpit.throttle_knob(1.0);
        pilot.work(&cockpit, [Some(knob), None], 0.0, 1.0, false);
        pilot.work(&cockpit, [Some(plus(knob, [0.0, 0.0, 0.9 * THROTTLE_LENGTH * THROTTLE_SWEEP])), None], 0.0, 1.0, false);
        assert_eq!(pilot.work(&cockpit, [None, None], 0.0, 1.0, false).buttons, BUTTON_RUN);
        assert_eq!(pilot.lever, 0.0);
    }

    #[test]
    fn left_alone_the_lever_follows_the_throttle_the_thumbstick_sets() {
        let cockpit = ion();
        let mut pilot = Pilot::take(0.0);
        let worked = pilot.work(&cockpit, [None, None], 0.42, 0.5, true);
        assert_eq!((worked.forward, pilot.lever), (None, 0.42));
    }

    #[test]
    fn a_needle_at_the_middle_of_its_scale_points_straight_up_the_dash() {
        let [speed, height] = needle_turns(Readings { speed: SPEED_DIAL_TOP / 2.0, height: 0.0 });
        let up = rotate(speed, dash_up());
        assert!((0..3).all(|k| (up[k] - dash_up()[k]).abs() < 1e-5), "{up:?}");
        // Faster, or higher, it turns clockwise as the pilot sees it: towards the right.
        assert!(rotate(needle_turns(Readings { speed: SPEED_DIAL_TOP, height: 0.0 })[0], dash_up())[0] > 0.5);
        assert!(rotate(height, dash_up())[0] < -0.5, "on the ground the height needle is at the bottom left");
    }

    #[test]
    fn the_stick_pushed_ahead_leans_its_top_ahead_and_pushed_right_to_the_right() {
        let cockpit = ion();
        let top = |stick| {
            let moved = turned(cockpit.stick, stick_turn(stick));
            let at = rotate(moved.turn, cockpit.stick_grip());
            plus(at, moved.offset)
        };
        assert!(top([0.0, 1.0])[2] < cockpit.stick_grip()[2]);
        assert!(top([1.0, 0.0])[0] > cockpit.stick_grip()[0]);
    }
}
