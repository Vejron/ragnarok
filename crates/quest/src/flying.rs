//! What a pilot's controllers ask of what they fly: a helicopter, an aeroplane, the Ion or a
//! submarine, made into the input the browser's keys and mouse send (`CarControls::driven` reads it
//! the same way).
//!
//! The browser flies these by the mouse's look: a helicopter turns to it, and an aeroplane and the Ion
//! fly towards it. In the headset the look is the head's, and the cabin turns with the hull, so a look
//! off the nose would turn it for ever after the look it carries round with it. Here the look sent is
//! the nose's own, moved off it only as far as a stick asks: the stick is a rate, as a real one is,
//! and the head looks round freely.
//!
//! - **The right stick** is the cyclic or the control column: pushed ahead the nose goes down, to
//!   the side it banks. The Ion's turns its nose to the side and up and down.
//! - **The left hand** is the lever and pedals: the left stick, or with the menu's "Right only" sticks (or whenever
//!   the player likes) the left grip squeezed round a lever that is not there, moved from where it
//!   closed. Up and down work a helicopter's collective (it stays where it is let go) and take the
//!   Ion and a submarine up and down; to the side are a helicopter's pedals and the Ion's sideways
//!   push; ahead and back are an aeroplane's throttle (full or cut) and the Ion's.
//! - A submarine's captain steers and drives it with **the right stick**, as a car is driven.
//!
//! The Ion, the Anvil, the aeroplanes and the helicopters have a cockpit with a stick and levers to
//! take hold of (`cockpit`): there the left grip is not a lever by itself, and the hands on those
//! stand in for the sticks. A helicopter's lift lever is this collective, moved as the hand on it is.

use shared::consts::{BUTTON_JUMP, BUTTON_RUN};
use shared::vehicles::{Lift, Rotorcraft, vehicle_def};

/// How far the left hand moves up or down to take a helicopter's collective over its whole travel,
/// metres.
pub const LEVER_TRAVEL: f32 = 0.3;
/// How far the left hand moves to the side for full pedal, or the Ion's full push sideways, metres.
pub const SIDE_TRAVEL: f32 = 0.12;
/// How far the left hand moves ahead or back for the Ion's full throttle up or down, metres.
pub const AHEAD_TRAVEL: f32 = 0.12;
/// How far the left hand moves ahead or back before an aeroplane's throttle goes to full or is cut,
/// or up or down before the Ion or a submarine climbs or sinks, metres: it holds there for as long as
/// the hand does.
pub const PUSHED: f32 = 0.05;
/// How far a stick is pushed before it asks for anything, of its full travel: the sticks of a worn
/// pair of controllers do not quite centre.
pub const DEAD: f32 = 0.12;
/// How far the left stick is pushed before an aeroplane's throttle goes to full or is cut, or a
/// submarine rises or dives, of its travel.
pub const STICK_PUSHED: f32 = 0.5;
/// A rotor turning faster than this share of its governed speed in the air counts as flying, and the
/// lever is taken up at the hover (the browser's `FLYING_ROTOR`).
pub const FLYING_ROTOR: f32 = 0.5;
/// Higher over the ground than this, metres, a helicopter counts as flying (the browser's `FLYING_HEIGHT`).
pub const FLYING_HEIGHT: f32 = 2.0;
/// The most the nose's look is moved off it by a full stick past what turns the craft at its fastest,
/// as a share of that: a little more, so a full stick holds the fastest turn.
const OVERREACH: f32 = 1.1;

/// What a pilot's seat flies, and so what the controls do.
#[derive(Clone, Copy, Debug)]
pub enum Way {
    /// A helicopter's rotor, worked with a collective lever.
    Rotor(&'static Rotorcraft),
    /// An aeroplane's wings.
    Wing,
    /// The Ion's engines, which turn its nose to the look at `aim_gain` of a radian off it.
    Fighter { aim_gain: f32 },
    /// A submarine's motor and rudder, and its tanks that take it up and down.
    Dive,
}

impl Way {
    /// How seat `seat` of a vehicle of `kind` is flown, if it is the pilot's seat of something that flies.
    pub fn of(kind: u8, seat: u8) -> Option<Way> {
        let spec = &vehicle_def(kind).spec;
        if seat != 0 {
            return None;
        }
        match spec.lift {
            Lift::Rotor => spec.rotor.as_ref().map(Way::Rotor),
            Lift::Wing => Some(Way::Wing),
            Lift::Fighter(fighter) => Some(Way::Fighter { aim_gain: fighter.aim_gain }),
            Lift::Dive => Some(Way::Dive),
            _ => None,
        }
    }
}

/// What the player does with the controllers this frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sticks {
    /// The right stick: +x to the right, +y pushed ahead, -1..=1.
    pub right: [f32; 2],
    /// The left stick, or nothing where it is not read (the menu's "Right only" sticks).
    pub left: [f32; 2],
    /// How far the left hand has moved since its grip closed on the lever, metres along the hull's
    /// own axes (right, up, ahead), or `None` while it is open.
    pub lever: Option<[f32; 3]>,
}

/// What the controls ask, as the input carries it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flown {
    /// The input's strafe and forward axes, -1..=1: the stick's roll and pitch, or the Ion's
    /// sideways push and throttle.
    pub strafe: f32,
    pub forward: f32,
    /// The look sent, radians: the way to fly or turn to (yaw 0 faces -z and grows to the left;
    /// pitch + is up).
    pub yaw: f32,
    pub pitch: f32,
    /// `BUTTON_JUMP` and `BUTTON_RUN` as the lever holds them: an aeroplane's full and cut throttle,
    /// the Ion's climb and sink, and a submarine's.
    pub buttons: u32,
    /// A helicopter's collective, 0..=255.
    pub collective: u8,
}

/// A helicopter's collective lever (the browser's `CollectiveLever`): it stays where it is left.
#[derive(Clone, Copy, Debug, Default)]
pub struct Lever {
    /// Where it is, 0 (down) ..= 1 (full up).
    pub value: f32,
    /// Where it was as the left hand closed on it.
    held_from: Option<f32>,
}

impl Lever {
    /// The pilot's seat is taken: on the ground the lever starts down; in the air (the rotor turning
    /// at `rotor` of its governed speed, `height` metres up) it starts at the hover, so the helicopter
    /// does not drop out from under them.
    pub fn take(&mut self, rotorcraft: &Rotorcraft, rotor: f32, height: f32) {
        self.value = if rotor > FLYING_ROTOR && height > FLYING_HEIGHT { rotorcraft.hover_lever } else { 0.0 };
        self.held_from = None;
    }

    /// One frame of `seconds` of the left hand on it: held, the lever follows the hand up and down
    /// from where it closed; the left stick moves it at the kind's `lever_rate` (the browser's Space and
    /// Shift).
    pub fn work(&mut self, rotorcraft: &Rotorcraft, sticks: &Sticks, seconds: f32) {
        match (sticks.lever, self.held_from) {
            (Some([_, up, _]), Some(from)) => self.value = from + up / LEVER_TRAVEL,
            (Some(_), None) => self.held_from = Some(self.value),
            (None, _) => {
                self.held_from = None;
                self.value += dead(sticks.left[1]) * rotorcraft.lever_rate * seconds;
            }
        }
        self.value = self.value.clamp(0.0, 1.0);
        // Moved past either end, it is taken from there, so the hand need not come back as far.
        if let (Some(from), Some([_, up, _])) = (self.held_from.as_mut(), sticks.lever) {
            *from = self.value - up / LEVER_TRAVEL;
        }
    }

    /// The lever on the wire.
    pub fn byte(&self) -> u8 {
        (self.value * 255.0).round() as u8
    }
}

/// The stick with its dead middle taken out, and what is left stretched back over the whole travel.
pub fn dead(axis: f32) -> f32 {
    let size = axis.abs();
    if size <= DEAD { 0.0 } else { axis.signum() * ((size - DEAD) / (1.0 - DEAD)).min(1.0) }
}

/// What the controllers ask of a craft flown `way`, whose nose heads `heading` and pitches `nose_pitch`
/// (radians), with its collective `lever` as it now is.
pub fn fly(way: Way, heading: f32, nose_pitch: f32, sticks: &Sticks, lever: &Lever) -> Flown {
    let right = sticks.right.map(dead);
    let left = sticks.left.map(dead);
    // Where the hand is on the lever, as shares of each way's travel; nothing while it is open.
    let hand = |travel: f32, axis: usize| sticks.lever.map_or(0.0, |moved| (moved[axis] / travel).clamp(-1.0, 1.0));
    // Pushed past `PUSHED` one way or the other on an axis, and the left stick past `STICK_PUSHED`.
    let held = |axis: usize, stick: f32| {
        let moved = sticks.lever.map_or(0.0, |moved| moved[axis]);
        if moved > PUSHED || stick > STICK_PUSHED {
            BUTTON_JUMP
        } else if moved < -PUSHED || stick < -STICK_PUSHED {
            BUTTON_RUN
        } else {
            0
        }
    };
    let level = Flown { strafe: right[0], forward: right[1], yaw: heading, pitch: 0.0, buttons: 0, collective: 0 };
    match way {
        // The pedals turn the nose towards a look off it to the side, as far off as turns it as
        // fast as the tail rotor can, or bank it round at speed.
        Way::Rotor(rotorcraft) => {
            let pedal = (left[0] + hand(SIDE_TRAVEL, 0)).clamp(-1.0, 1.0);
            let reach = OVERREACH * rotorcraft.yaw_rate / rotorcraft.yaw_gain;
            Flown { yaw: heading - pedal * reach, pitch: nose_pitch, collective: lever.byte(), ..level }
        }
        // The look is the nose's heading, level: let go, the aeroplane flies on level that way.
        Way::Wing => Flown { buttons: held(2, left[1]), ..level },
        // The right stick turns the nose (pushed ahead, down); the left hand pushes it along and
        // to the side, and up and down.
        Way::Fighter { aim_gain } => {
            let reach = OVERREACH / aim_gain;
            Flown {
                strafe: (left[0] + hand(SIDE_TRAVEL, 0)).clamp(-1.0, 1.0),
                forward: (left[1] + hand(AHEAD_TRAVEL, 2)).clamp(-1.0, 1.0),
                yaw: heading - right[0] * reach,
                pitch: (nose_pitch - right[1] * reach).clamp(-1.5, 1.5),
                buttons: held(1, 0.0),
                collective: 0,
            }
        }
        // The right stick is its rudder and its motor; the left hand takes it up and down.
        Way::Dive => Flown { buttons: held(1, left[1]), ..level },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::consts::TICK_DT;
    use shared::consts::{KIND_HELI, KIND_ION, KIND_PLANE, KIND_SUBMARINE};

    fn rotor() -> &'static Rotorcraft {
        let Some(Way::Rotor(rotorcraft)) = Way::of(KIND_HELI, 0) else { panic!("a helicopter is flown by its rotor") };
        rotorcraft
    }

    #[test]
    fn only_the_pilots_seat_of_what_flies_is_flown_with_these_controls() {
        assert!(matches!(Way::of(KIND_HELI, 0), Some(Way::Rotor(_))));
        assert!(matches!(Way::of(KIND_PLANE, 0), Some(Way::Wing)));
        assert!(matches!(Way::of(KIND_ION, 0), Some(Way::Fighter { .. })));
        assert!(Way::of(KIND_HELI, 1).is_none(), "the gunship's other seat has nothing to fly");
        assert!(matches!(Way::of(KIND_SUBMARINE, 0), Some(Way::Dive)));
        assert!(Way::of(KIND_SUBMARINE, 1).is_none(), "the officer turns the periscope by looking");
        assert!(Way::of(shared::consts::KIND_JEEP, 0).is_none());
    }

    #[test]
    fn let_go_the_look_sent_is_the_noses_own_so_turning_the_head_turns_nothing() {
        let sticks = Sticks::default();
        for way in [Way::of(KIND_HELI, 0), Way::of(KIND_PLANE, 0), Way::of(KIND_ION, 0)].map(Option::unwrap) {
            let flown = fly(way, 0.7, 0.0, &sticks, &Lever::default());
            assert_eq!((flown.yaw, flown.strafe, flown.forward), (0.7, 0.0, 0.0), "{way:?}");
        }
    }

    #[test]
    fn a_full_pedal_turns_a_helicopter_as_fast_as_its_tail_rotor_can_and_no_faster() {
        let rotorcraft = rotor();
        let right = fly(Way::Rotor(rotorcraft), 0.0, 0.0, &Sticks { left: [1.0, 0.0], ..Sticks::default() }, &Lever::default());
        // Right is a smaller yaw, and the look is off the nose by just over what the fastest turn takes.
        assert!(right.yaw < 0.0 && -right.yaw * rotorcraft.yaw_gain > rotorcraft.yaw_rate, "{right:?}");
        assert!(-right.yaw * rotorcraft.yaw_gain < 1.2 * rotorcraft.yaw_rate, "{right:?}");
        // The left hand to the side on the lever is the same pedal.
        let held = fly(Way::Rotor(rotorcraft), 0.0, 0.0, &Sticks { lever: Some([-SIDE_TRAVEL, 0.0, 0.0]), ..Sticks::default() }, &Lever::default());
        assert_eq!(held.yaw, -right.yaw);
    }

    #[test]
    fn the_collective_follows_the_hand_that_holds_it_and_stays_where_it_is_let_go() {
        let rotorcraft = rotor();
        let mut lever = Lever::default();
        lever.take(rotorcraft, 0.0, 0.0);
        assert_eq!(lever.byte(), 0, "on the ground it starts down");
        // Closed, then raised half its travel.
        lever.work(rotorcraft, &Sticks { lever: Some([0.0; 3]), ..Sticks::default() }, TICK_DT);
        lever.work(rotorcraft, &Sticks { lever: Some([0.0, LEVER_TRAVEL / 2.0, 0.0]), ..Sticks::default() }, TICK_DT);
        assert!((lever.value - 0.5).abs() < 1e-6, "{lever:?}");
        // Let go, it stays.
        lever.work(rotorcraft, &Sticks::default(), 1.0);
        assert!((lever.value - 0.5).abs() < 1e-6, "{lever:?}");
        // Held again lower down and pushed past the bottom, it stops there and comes up from there.
        lever.work(rotorcraft, &Sticks { lever: Some([0.0, -0.4, 0.0]), ..Sticks::default() }, TICK_DT);
        lever.work(rotorcraft, &Sticks { lever: Some([0.0, -0.4 - LEVER_TRAVEL, 0.0]), ..Sticks::default() }, TICK_DT);
        assert_eq!(lever.value, 0.0);
        lever.work(rotorcraft, &Sticks { lever: Some([0.0, -0.4 - LEVER_TRAVEL * 0.9, 0.0]), ..Sticks::default() }, TICK_DT);
        assert!((lever.value - 0.1).abs() < 1e-4, "{lever:?}");
    }

    #[test]
    fn the_left_stick_moves_the_collective_as_the_browsers_space_does_and_it_is_taken_at_the_hover_in_the_air() {
        let rotorcraft = rotor();
        let mut lever = Lever::default();
        lever.take(rotorcraft, 1.0, 40.0);
        assert_eq!(lever.value, rotorcraft.hover_lever);
        lever.work(rotorcraft, &Sticks { left: [0.0, 1.0], ..Sticks::default() }, 0.25);
        assert!((lever.value - rotorcraft.hover_lever - rotorcraft.lever_rate * 0.25).abs() < 1e-5, "{lever:?}");
    }

    #[test]
    fn an_aeroplanes_throttle_is_full_pushed_ahead_cut_pulled_back_and_cruises_between() {
        let wing = Way::Wing;
        let at = |lever: Option<[f32; 3]>, left: [f32; 2]| fly(wing, 0.0, 0.0, &Sticks { lever, left, ..Sticks::default() }, &Lever::default()).buttons;
        assert_eq!(at(Some([0.0, 0.0, 0.08]), [0.0; 2]), BUTTON_JUMP);
        assert_eq!(at(Some([0.0, 0.0, -0.08]), [0.0; 2]), BUTTON_RUN);
        assert_eq!(at(Some([0.0, 0.0, 0.02]), [0.0; 2]), 0);
        assert_eq!(at(None, [0.0, 0.9]), BUTTON_JUMP);
        assert_eq!(at(None, [0.0, -0.9]), BUTTON_RUN);
        // The right stick is the column: ahead is the browser's W, nose down.
        let column = fly(wing, 0.0, 0.0, &Sticks { right: [-1.0, 1.0], ..Sticks::default() }, &Lever::default());
        assert_eq!((column.strafe, column.forward), (-1.0, 1.0));
    }

    #[test]
    fn the_ions_stick_turns_its_nose_right_and_down_and_the_left_hand_pushes_it_along() {
        let Some(way @ Way::Fighter { aim_gain }) = Way::of(KIND_ION, 0) else { panic!() };
        let flown = fly(way, 0.0, 0.2, &Sticks { right: [1.0, 1.0], lever: Some([0.0, 0.08, AHEAD_TRAVEL]), ..Sticks::default() }, &Lever::default());
        assert!(flown.yaw < 0.0 && flown.pitch < 0.2, "{flown:?}");
        // A full stick asks for the fastest turn: the look is that far off and a little more.
        assert!((-flown.yaw * aim_gain - OVERREACH).abs() < 1e-5, "{flown:?}");
        assert_eq!((flown.forward, flown.buttons), (1.0, BUTTON_JUMP));
    }

    #[test]
    fn a_submarine_is_driven_with_the_right_stick_and_the_left_hand_takes_it_up_and_down() {
        let dive = |sticks: Sticks| fly(Way::Dive, 0.3, 0.0, &sticks, &Lever::default());
        let driven = dive(Sticks { right: [0.5, 1.0], ..Sticks::default() });
        assert_eq!((driven.strafe, driven.forward, driven.buttons), (dead(0.5), 1.0, 0));
        assert_eq!(dive(Sticks { lever: Some([0.0, 0.08, 0.0]), ..Sticks::default() }).buttons, BUTTON_JUMP);
        assert_eq!(dive(Sticks { lever: Some([0.0, -0.08, 0.0]), ..Sticks::default() }).buttons, BUTTON_RUN);
        assert_eq!(dive(Sticks { left: [0.0, -0.9], ..Sticks::default() }).buttons, BUTTON_RUN);
        assert_eq!(dive(Sticks { lever: Some([0.0, 0.02, 0.0]), ..Sticks::default() }).buttons, 0, "held still it holds its depth");
    }
}
