//! A Titan as it is drawn, and as a pilot in a headset moves it. Mirrors the browser's
//! `client/src/render/titan.ts` (the limbs bent to where the server has its fists and feet) and
//! `client/src/xr/hands.ts` (the pilot's own hands asking for its fists), with no drawing in it.

use shared::consts::*;
use shared::protocol::{ClientHands, HANDS_GRIP_LEFT, HANDS_GRIP_RIGHT, HANDS_REACH_LEFT, HANDS_REACH_RIGHT};
use shared::quant::{from_cm_i16, from_mrad, to_cm_i16};
use shared::quat::{NO_TURN, about_y, from_axes, rotate, times, undone};
use shared::replicated::Titan;
use shared::vehicles::Step;
use shared::vehicles::titan::bend;
use std::f32::consts::{PI, TAU};

/// Where a Titan's limbs are, as one frame draws them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limbs {
    /// The middle of each fist (left, right) in the hull's frame, metres.
    pub fists: [[f32; 3]; 2],
    /// Which hands are closed.
    pub closed: [bool; 2],
    /// The underside of each foot (left, right) from the middle of the hull, metres along the
    /// world's axes: lifted, for the one that is stepping.
    pub soles: [[f32; 3]; 2],
    /// Where it is in its walk.
    pub step: Step,
    /// How its head is turned from its hull, radians: to the left, and up.
    pub head: [f32; 2],
}

/// How high the foot that is stepping is over the ground the server has it over, metres.
fn lift(step: Step, foot: usize) -> f32 {
    match step.swinging() {
        Some((stepping, progress)) if stepping == foot => TITAN_STEP_LIFT * (PI * progress).sin(),
        _ => 0.0,
    }
}

impl Limbs {
    /// As a snapshot's `titan` component has them.
    pub fn of(titan: &Titan) -> Self {
        let step = Step::from_byte(titan.step);
        let soles = [[titan.flx, titan.fly, titan.flz], [titan.frx, titan.fry, titan.frz]].map(|sole| sole.map(from_cm_i16));
        Self {
            fists: [[titan.lx, titan.ly, titan.lz], [titan.rx, titan.ry, titan.rz]].map(|fist| fist.map(from_cm_i16)),
            closed: [titan.flags & HANDS_GRIP_LEFT != 0, titan.flags & HANDS_GRIP_RIGHT != 0],
            soles: std::array::from_fn(|foot| [soles[foot][0], soles[foot][1] + lift(step, foot), soles[foot][2]]),
            step,
            head: [from_mrad(titan.head_yaw), from_mrad(titan.head_pitch)],
        }
    }

    /// Of a Titan the server has said nothing of yet, whose hull is turned by `rotation`: its arms
    /// hang and its legs stand straight under its hips.
    pub fn hanging(rotation: [f32; 4]) -> Self {
        let side = |index: usize| if index == 0 { -1.0 } else { 1.0 };
        Self {
            fists: std::array::from_fn(|index| [side(index) * TITAN_FIST_REST[0], TITAN_FIST_REST[1], TITAN_FIST_REST[2]]),
            closed: [false; 2],
            soles: std::array::from_fn(|index| {
                let [x, _, z] = rotate(rotation, [side(index) * TITAN_FOOT_HALF, -TITAN_HALF_EXTENTS[1], 0.0]);
                [x, -TITAN_RIDE_HEIGHT, z]
            }),
            step: Step::Planted,
            head: [0.0; 2],
        }
    }

    /// `share` of the way from `self` to `to`, which is the newer: what is not a place is `to`'s.
    pub fn towards(&self, to: &Limbs, share: f32) -> Limbs {
        let mix = |a: [f32; 3], b: [f32; 3]| std::array::from_fn(|k| a[k] + (b[k] - a[k]) * share);
        Limbs {
            fists: std::array::from_fn(|index| mix(self.fists[index], to.fists[index])),
            soles: std::array::from_fn(|index| mix(self.soles[index], to.soles[index])),
            head: std::array::from_fn(|axis| self.head[axis] + (to.head[axis] - self.head[axis]) * share),
            ..*to
        }
    }
}

/// The way each of a Titan's feet points, radians about +y: on the ground as it was put down, while
/// the Titan turns over it, and in the air coming round to the way the Titan faces.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Footing {
    pointing: Option<[f32; 2]>,
}

impl Footing {
    /// Takes a frame of a Titan whose hull is turned by `rotation` and whose walk is at `step`,
    /// and says the way each foot points in it.
    pub fn step(&mut self, rotation: [f32; 4], step: Step) -> [f32; 2] {
        let nose = rotate(rotation, [0.0, 0.0, -1.0]);
        let facing = (-nose[0]).atan2(-nose[2]);
        let pointing = self.pointing.get_or_insert([facing; 2]);
        if let Some((foot, progress)) = step.swinging() {
            pointing[foot] += ((facing - pointing[foot] + PI).rem_euclid(TAU) - PI) * progress.clamp(0.0, 1.0);
        }
        *pointing
    }
}

/// A part of the Titan's model (`tools/vehicles/build_titan.py`) that is placed by itself. An arm
/// or a leg is 0 for the left and 1 for the right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Torso,
    Head,
    Upper(usize),
    Fore(usize),
    Fist(usize),
    Thigh(usize),
    Shin(usize),
    Foot(usize),
}

/// Where a part is in the hull's frame: the point its node is at, metres, and how it is turned
/// about that point from how the model has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub part: Part,
    pub at: [f32; 3],
    pub turn: [f32; 4],
}

/// A Titan's parts as its limbs are bent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Posed {
    pub parts: [Placed; 14],
    /// Each elbow (left, right) in the hull's frame, metres: the forearm, and the gun in the right
    /// fist with it, points from there to the fist.
    pub elbows: [[f32; 3]; 2],
}

/// The turn of a part that hangs down its own -y with its front to -z, hung from `from` towards
/// `to` with its back as near `back` as that allows.
fn hang(from: [f32; 3], to: [f32; 3], back: [f32; 3]) -> [f32; 4] {
    let unit = |v: [f32; 3]| {
        let length = v.iter().map(|c| c * c).sum::<f32>().sqrt();
        (length > 1e-4).then(|| v.map(|c| c / length))
    };
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let y = unit(std::array::from_fn(|k| from[k] - to[k])).unwrap_or([0.0, 1.0, 0.0]);
    let across = |v: [f32; 3]| unit(std::array::from_fn(|k| v[k] - y[k] * dot(v, y)));
    let z = across(back).or_else(|| across([0.0, 1.0, 0.0])).unwrap_or([0.0, 0.0, 1.0]);
    let x = [y[1] * z[2] - y[2] * z[1], y[2] * z[0] - y[0] * z[2], y[0] * z[1] - y[1] * z[0]];
    from_axes(x, y, z)
}

/// Where every part of a Titan is, in its hull's frame, for its `limbs`, a hull turned by
/// `rotation` and feet pointing as `footing` says (`Footing::step`).
pub fn posed(limbs: &Limbs, rotation: [f32; 4], footing: [f32; 2]) -> Posed {
    const BACK: [f32; 3] = [0.0, 0.0, 1.0];
    let unturn = undone(rotation);
    let mut parts = [Placed { part: Part::Torso, at: [0.0; 3], turn: NO_TURN }; 14];
    let [yaw, pitch] = limbs.head;
    parts[1] = Placed { part: Part::Head, at: TITAN_HEAD_PIVOT, turn: times(about_y(yaw), [(pitch * 0.5).sin(), 0.0, 0.0, (pitch * 0.5).cos()]) };
    let mut elbows = [[0.0; 3]; 2];
    for index in 0..2 {
        let side = if index == 0 { -1.0 } else { 1.0 };
        let mirrored = |[x, y, z]: [f32; 3]| [side * x, y, z];
        // The arm: shoulder to the fist, the elbow out, down and back.
        let shoulder = mirrored(TITAN_SHOULDER);
        let (elbow, end) = bend(shoulder, limbs.fists[index], TITAN_UPPER_ARM_LENGTH, TITAN_FOREARM_LENGTH, mirrored(TITAN_ELBOW_POLE));
        elbows[index] = elbow;
        // The fist goes on along the forearm.
        let on: [f32; 3] = std::array::from_fn(|k| 2.0 * end[k] - elbow[k]);
        // The leg: hip to the ankle over where the foot stands, the knee forward.
        let hip = [side * TITAN_FOOT_HALF, -TITAN_HALF_EXTENTS[1], 0.0];
        let [x, y, z] = limbs.soles[index];
        let ankle = rotate(unturn, [x, y + TITAN_ANKLE_HEIGHT, z]);
        let (knee, foot) = bend(hip, ankle, TITAN_THIGH_LENGTH, TITAN_SHIN_LENGTH, TITAN_KNEE_POLE);
        let limb = [
            Placed { part: Part::Upper(index), at: shoulder, turn: hang(shoulder, elbow, BACK) },
            Placed { part: Part::Fore(index), at: elbow, turn: hang(elbow, end, BACK) },
            Placed { part: Part::Fist(index), at: end, turn: hang(end, on, BACK) },
            Placed { part: Part::Thigh(index), at: hip, turn: hang(hip, knee, BACK) },
            Placed { part: Part::Shin(index), at: knee, turn: hang(knee, foot, BACK) },
            // The foot stays flat on the world's ground.
            Placed { part: Part::Foot(index), at: foot, turn: times(unturn, about_y(footing[index])) },
        ];
        parts[2 + index * 6..8 + index * 6].copy_from_slice(&limb);
    }
    Posed { parts, elbows }
}

/// A pilot's arm, shoulder to the middle of the fist round a controller, metres: a little short, so
/// that the Titan's reaches its full length before theirs does.
pub const PILOT_ARM: f32 = 0.6;
/// Where a pilot's shoulders are from their eyes, metres: this far to each side and this far down.
pub const PILOT_SHOULDER_OUT: f32 = 0.19;
pub const PILOT_SHOULDER_DOWN: f32 = 0.22;

/// One of the pilot's hands in a frame, in the headset's space (+x right, +y up).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PilotHand {
    /// Where the controller is, metres, or nothing while it is not tracked.
    pub at: Option<[f32; 3]>,
    /// Its grip is squeezed.
    pub closed: bool,
}

/// What the pilot's hands (left, right) ask of the Titan's fists: each controller, measured from
/// where the pilot's shoulder is taken to be, moves that fist the same way from the Titan's
/// shoulder, as many times further as its arm is longer than theirs. `head` is the pilot's eyes in
/// the headset's space, `facing` the way their body faces there (radians about +y, 0 facing -z),
/// and `to_hull` the turn from that space to the Titan's hull frame.
pub fn fists_from_hands(head: [f32; 3], hands: [PilotHand; 2], facing: f32, to_hull: [f32; 4]) -> ClientHands {
    let scale = TITAN_REACH / PILOT_ARM;
    let right = rotate(about_y(facing), [1.0, 0.0, 0.0]);
    let mut flags = 0;
    let fists: [[i16; 3]; 2] = std::array::from_fn(|index| {
        let Some(at) = hands[index].at else { return [0; 3] };
        let side = if index == 0 { -1.0 } else { 1.0 };
        flags |= [HANDS_REACH_LEFT, HANDS_REACH_RIGHT][index];
        if hands[index].closed {
            flags |= [HANDS_GRIP_LEFT, HANDS_GRIP_RIGHT][index];
        }
        let shoulder = [head[0] + side * PILOT_SHOULDER_OUT * right[0], head[1] - PILOT_SHOULDER_DOWN, head[2] + side * PILOT_SHOULDER_OUT * right[2]];
        let reach = rotate(to_hull, std::array::from_fn(|k| (at[k] - shoulder[k]) * scale));
        let from = [side * TITAN_SHOULDER[0], TITAN_SHOULDER[1], TITAN_SHOULDER[2]];
        std::array::from_fn(|k| to_cm_i16(from[k] + reach[k]))
    });
    let [[lx, ly, lz], [rx, ry, rz]] = fists;
    ClientHands { lx, ly, lz, rx, ry, rz, flags, ..ClientHands::default() }
}

/// What a Titan's walk did since the frame before, as the browser's `TitanModel.takeSteps` and
/// `takeSlam` tell it: the feet that came down (left, right), and where it landed out of the air, if
/// it did, with how fast it was coming down, m/s.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stomp {
    pub feet: [bool; 2],
    pub landed: Option<f32>,
}

/// One Titan's walk, frame by frame, to tell its footfalls and landings by.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stomping {
    /// Where it was in its walk in the frame before, and how high its hull was, metres.
    was: Option<(Step, f64)>,
    /// How fast it was coming down while off the ground, m/s.
    fall: f32,
}

impl Stomping {
    /// A frame `seconds` after the one before, with the Titan at `step` in its walk and its hull
    /// `height` metres up. A Titan first seen has done nothing.
    pub fn step(&mut self, step: Step, height: f64, seconds: f32) -> Stomp {
        let Some((was, before)) = self.was.replace((step, height)) else { return Stomp::default() };
        let mut stomp = Stomp::default();
        if let Some((foot, _)) = was.swinging() {
            stomp.feet[foot] = step.swinging().is_none_or(|(now, _)| now != foot) && step != Step::Airborne;
        }
        match (was, step) {
            (Step::Airborne, Step::Airborne) if seconds > 0.0 && seconds < 0.25 => self.fall = ((before - height) as f32 / seconds).max(0.0),
            (Step::Airborne, Step::Airborne) => {}
            (Step::Airborne, _) => stomp.landed = Some(std::mem::take(&mut self.fall)),
            _ => self.fall = 0.0,
        }
        stomp
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    fn near(a: [f32; 3], b: [f32; 3], within: f32) -> bool {
        a.iter().zip(&b).all(|(a, b)| (a - b).abs() < within)
    }

    #[test]
    fn a_foot_comes_down_as_its_step_ends_and_a_landing_out_of_the_air_says_how_fast_it_fell() {
        let mut stomping = Stomping::default();
        assert_eq!(stomping.step(Step::Swinging(0, 0.9), 30.0, 0.011), Stomp::default(), "first seen");
        assert_eq!(stomping.step(Step::Swinging(0, 0.98), 30.0, 0.011), Stomp::default());
        // The left foot down, the weight coming off the right.
        assert_eq!(stomping.step(Step::Shifting(1), 30.0, 0.011).feet, [true, false]);
        assert_eq!(stomping.step(Step::Swinging(1, 0.1), 30.0, 0.011), Stomp::default());
        // Straight from one foot's step into the other's.
        assert_eq!(stomping.step(Step::Swinging(0, 0.0), 30.0, 0.011).feet, [false, true]);
        // A leap takes the foot off the ground: no footfall. Coming down at 20 m/s, then landing.
        assert_eq!(stomping.step(Step::Airborne, 31.0, 0.011), Stomp::default());
        stomping.step(Step::Airborne, 30.0, 0.05);
        let stomp = stomping.step(Step::Planted, 29.5, 0.011);
        assert_eq!(stomp.feet, [false; 2]);
        assert!((stomp.landed.unwrap() - 20.0).abs() < 1e-3, "{stomp:?}");
        assert_eq!(stomping.step(Step::Planted, 29.5, 0.011), Stomp::default(), "once");
    }

    fn placed(posed: &Posed, part: Part) -> Placed {
        *posed.parts.iter().find(|placed| placed.part == part).expect("the part")
    }

    #[test]
    fn a_titan_nobody_has_spoken_of_hangs_its_arms_and_stands_on_bent_knees_with_every_bone_its_own_length() {
        let posed = posed(&Limbs::hanging(NO_TURN), NO_TURN, [0.0; 2]);
        // Each fist is where it hangs, and each bone is as long as it is built.
        for index in 0..2 {
            let side = if index == 0 { -1.0 } else { 1.0 };
            let fist = placed(&posed, Part::Fist(index));
            assert!(near(fist.at, [side * TITAN_FIST_REST[0], TITAN_FIST_REST[1], TITAN_FIST_REST[2]], 1e-3), "{:?}", fist.at);
            let (upper, fore) = (placed(&posed, Part::Upper(index)), placed(&posed, Part::Fore(index)));
            // A bone's own -y, its length long, ends where the next begins.
            let end = |bone: Placed, length: f32| {
                let down = rotate(bone.turn, [0.0, -length, 0.0]);
                std::array::from_fn(|k| bone.at[k] + down[k])
            };
            assert!(near(end(upper, TITAN_UPPER_ARM_LENGTH), fore.at, 1e-3));
            assert!(near(end(fore, TITAN_FOREARM_LENGTH), fist.at, 1e-3));
            // The fist goes on the way the forearm points.
            assert!(near(rotate(fist.turn, [0.0, -1.0, 0.0]), rotate(fore.turn, [0.0, -1.0, 0.0]), 1e-3));
            // It settles into its legs, so its knees are bent, forward: the ankle is over where the
            // foot stands, under the hip.
            let (thigh, shin, foot) = (placed(&posed, Part::Thigh(index)), placed(&posed, Part::Shin(index)), placed(&posed, Part::Foot(index)));
            assert!(near(thigh.at, [side * TITAN_FOOT_HALF, -TITAN_HALF_EXTENTS[1], 0.0], 1e-3));
            assert!(near(end(thigh, TITAN_THIGH_LENGTH), shin.at, 1e-3) && shin.at[2] < -1.0, "{:?}", shin.at);
            assert!(near(end(shin, TITAN_SHIN_LENGTH), foot.at, 1e-3));
            assert!(near(foot.at, [side * TITAN_FOOT_HALF, TITAN_ANKLE_HEIGHT - TITAN_RIDE_HEIGHT, 0.0], 1e-3), "{:?}", foot.at);
            assert_eq!(foot.turn, NO_TURN);
        }
        assert_eq!(placed(&posed, Part::Head).turn, NO_TURN);
    }

    #[test]
    fn a_foot_stays_flat_and_points_as_it_was_put_down_while_the_hull_turns_and_comes_round_as_it_steps() {
        let mut footing = Footing::default();
        assert_eq!(footing.step(NO_TURN, Step::Planted), [0.0; 2]);
        let turned = about_y(0.5);
        let pointing = footing.step(turned, Step::Planted);
        assert_eq!(pointing, [0.0; 2]);
        let posed = posed(&Limbs::hanging(turned), turned, pointing);
        let foot = placed(&posed, Part::Foot(0));
        // In the world the foot still points along -z, and its sole is level.
        assert!(near(rotate(times(turned, foot.turn), [0.0, 0.0, -1.0]), [0.0, 0.0, -1.0], 1e-4));
        // The left foot steps, and at the end of its step points the way the hull faces.
        let pointing = footing.step(turned, Step::Swinging(0, 1.0));
        assert!((pointing[0] - 0.5).abs() < 1e-4 && pointing[1] == 0.0, "{pointing:?}");
    }

    #[test]
    fn a_snapshots_limbs_lift_the_stepping_foot_and_are_blended_towards_the_newer() {
        let titan = Titan { lx: -1000, ly: -500, lz: -2000, rx: 1000, fly: -3300, fry: -3300, step: 51, flags: HANDS_GRIP_RIGHT, head_yaw: 500, ..Default::default() };
        let limbs = Limbs::of(&titan);
        assert_eq!(limbs.fists[0], [-10.0, -5.0, -20.0]);
        assert_eq!(limbs.closed, [false, true]);
        // Half way through its step the left foot is as high as it goes.
        assert!((limbs.soles[0][1] + 33.0 - TITAN_STEP_LIFT).abs() < 0.01 && limbs.soles[1][1] == -33.0, "{:?}", limbs.soles);
        let half = Limbs::hanging(NO_TURN).towards(&limbs, 0.5);
        assert!((half.fists[0][2] - (TITAN_FIST_REST[2] - 20.0) * 0.5).abs() < 1e-4 && half.closed == [false, true]);
        assert!((half.head[0] - 0.25).abs() < 1e-4);
    }

    #[test]
    fn a_pilots_hand_held_out_ahead_of_its_shoulder_puts_that_fist_as_many_times_further_ahead_of_the_titans() {
        let head = [0.1, 1.6, 0.2];
        // The right hand 0.3 m ahead of the right shoulder and 0.1 m over it; the left not tracked.
        let right = PilotHand { at: Some([head[0] + PILOT_SHOULDER_OUT, head[1] - PILOT_SHOULDER_DOWN + 0.1, head[2] - 0.3]), closed: true };
        let hands = fists_from_hands(head, [PilotHand::default(), right], 0.0, NO_TURN);
        assert_eq!(hands.flags, HANDS_REACH_RIGHT | HANDS_GRIP_RIGHT);
        let scale = TITAN_REACH / PILOT_ARM;
        let fist = [hands.rx, hands.ry, hands.rz].map(from_cm_i16);
        assert!(near(fist, [TITAN_SHOULDER[0], TITAN_SHOULDER[1] + 0.1 * scale, TITAN_SHOULDER[2] - 0.3 * scale], 0.02), "{fist:?}");
        // A pilot who faces the headset's -x, in a space that is a quarter turn to the right of the
        // hull, reaches ahead of the Titan by reaching the way they face.
        let ahead = PilotHand { at: Some([head[0] - 0.3, head[1] - PILOT_SHOULDER_DOWN, head[2] - PILOT_SHOULDER_OUT]), closed: false };
        let hands = fists_from_hands(head, [PilotHand::default(), ahead], FRAC_PI_2, about_y(-FRAC_PI_2));
        let fist = [hands.rx, hands.ry, hands.rz].map(from_cm_i16);
        assert!(near(fist, [TITAN_SHOULDER[0], TITAN_SHOULDER[1], TITAN_SHOULDER[2] - 0.3 * scale], 0.02), "{fist:?}");
    }
}
