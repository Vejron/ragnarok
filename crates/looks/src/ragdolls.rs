//! How a body knocked down or killed is carried by a ragdoll (the browser's `render/rigdoll.ts`,
//! `sim/ragdoll.ts` and `render/gore.ts`; the Quest's `quest/ragdoll.rs`, [KNOCKDOWN.md](../../../docs/KNOCKDOWN.md)):
//! which joints of the figure each of the sim's parts runs between and drives, how many move at once,
//! how a killing blow throws the body and how getting up eases out of it. The ragdoll's physics is one
//! copy already, `crates/sim/src/ragdoll.rs`; what is here is how a figure is laid on it.
//!
//! The soldier and the ape share the tables: the ape's skeleton carries the soldier's names for the
//! joints they both have (APE.md).

use shared::protocol::{DEATH_BLAST, DEATH_BODY, DEATH_HEAD, DEATH_OVERKILL, DEATH_ROADKILL};

/// Each of the sim's ragdoll parts, in its order (pelvis, torso, head, the left arm's two, the right
/// arm's, the left leg's, the right leg's), as the joints its segment runs between. The head's second
/// end is its figure's head length along its own joint (`HEAD_LENGTH`). A forearm runs on to the
/// knuckles (`palm_*`), so the hand it carries lies inside it and not in the ground.
pub const SEGMENTS: [(&str, Option<&str>); 11] = [
    ("thigh_L", Some("thigh_R")),
    ("spine", Some("neck")),
    ("head", None),
    ("upper_arm_L", Some("forearm_L")),
    ("forearm_L", Some("palm_L")),
    ("upper_arm_R", Some("forearm_R")),
    ("forearm_R", Some("palm_R")),
    ("thigh_L", Some("shin_L")),
    ("shin_L", Some("foot_L")),
    ("thigh_R", Some("shin_R")),
    ("shin_R", Some("foot_R")),
];

/// The joints a ragdoll drives, parents first, each with the part it rides on. Every other joint goes
/// with the nearest of these above it.
pub const DRIVEN: [(&str, usize); 13] = [
    ("hips", 0),
    ("spine", 1),
    ("chest", 1),
    ("neck", 1),
    ("head", 2),
    ("upper_arm_L", 3),
    ("forearm_L", 4),
    ("upper_arm_R", 5),
    ("forearm_R", 6),
    ("thigh_L", 7),
    ("shin_L", 8),
    ("thigh_R", 9),
    ("shin_R", 10),
];

/// The head's part: the one a headshot snaps back.
pub const HEAD: usize = 2;
/// How far the head's part runs along the head's joint, metres, the rig having no joint past it: to the
/// soldier's crown, and to the ape's crest.
pub const HEAD_LENGTH: f32 = 0.15;
pub const APE_HEAD_LENGTH: f32 = 0.3;

/// The most ragdolls moving at once: a knockdown past it just lies down, and a death past it freezes
/// the body dead longest, as it lies, to make room.
pub const CAP: usize = 8;
/// How long getting up eases out of the pose the ragdoll left, seconds.
pub const GETUP_BLEND: f32 = 0.3;
/// How fast a thrown body turns head over heels, rad/s for each m/s it was thrown at.
pub const SPIN_PER_SPEED: f32 = 0.45;

/// How a killing blow throws the body, on top of how it was moving: along the blow for each m/s of its
/// power, up, and up for each m/s of power; and the head on top of that, along and up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Throw {
    pub name: &'static str,
    pub along: f32,
    pub lift: f32,
    pub lift_per_power: f32,
    pub head_along: f32,
    pub head_lift: f32,
}

/// A round knocks the body back off its feet, the chest first.
pub const ROUND: Throw = Throw { name: "round", along: 0.7, lift: 0.8, lift_per_power: 0.1, head_along: 0.0, head_lift: 0.0 };
/// A headshot snaps the head back harder than the body goes.
pub const HEADSHOT: Throw = Throw { name: "headshot", along: 0.5, lift: 0.6, lift_per_power: 0.0, head_along: 1.2, head_lift: 0.8 };

/// What each way of dying (`DEATH_*`) throws the body by. A blast or a car has thrown it already, as it
/// was moving, so they add nothing, and overkill blows it apart.
pub const THROWS: [(u8, Option<Throw>); 5] = [(DEATH_BODY, Some(ROUND)), (DEATH_HEAD, Some(HEADSHOT)), (DEATH_BLAST, None), (DEATH_ROADKILL, None), (DEATH_OVERKILL, None)];

/// What a death of `style` throws the body by; a style not listed is a round's.
pub fn throw_of(style: u8) -> Option<Throw> {
    THROWS.iter().find(|(listed, _)| *listed == style).map_or(Some(ROUND), |(_, throw)| *throw)
}

impl Throw {
    /// The velocity the blow adds to the body and the head's on top, m/s, the blow going along `way`
    /// (x and z, a unit vector) at `power` m/s.
    pub fn of(&self, way: [f32; 2], power: f32) -> ([f32; 3], [f32; 3]) {
        let [x, z] = way;
        (
            [x * power * self.along, self.lift + power * self.lift_per_power, z * power * self.along],
            [x * power * self.head_along, self.head_lift, z * power * self.head_along],
        )
    }
}

/// Blows the browser's throw is checked against: the style, the way (x, z) and the power, m/s.
pub const THROW_CASES: [(u8, [f32; 2], f32); 4] = [(DEATH_BODY, [0.6, -0.8], 8.0), (DEATH_HEAD, [-1.0, 0.0], 12.0), (DEATH_BODY, [0.0, 1.0], 0.0), (DEATH_BLAST, [1.0, 0.0], 20.0)];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_head_rides_the_head_part_and_every_driven_joint_a_part_that_is() {
        assert_eq!(SEGMENTS[HEAD], ("head", None));
        assert_eq!(DRIVEN.iter().find(|(joint, _)| *joint == "head").map(|(_, part)| *part), Some(HEAD));
        assert!(DRIVEN.iter().all(|(_, part)| *part < SEGMENTS.len()));
    }

    #[test]
    fn a_round_knocks_the_body_back_a_headshot_snaps_the_head_and_a_blast_adds_nothing() {
        let (body, head) = throw_of(DEATH_BODY).unwrap().of([0.0, -1.0], 10.0);
        assert!(body.iter().zip([0.0, 1.8, -7.0]).all(|(got, want)| (got - want).abs() < 1e-5), "{body:?}");
        assert_eq!(head, [0.0; 3]);
        let (body, head) = throw_of(DEATH_HEAD).unwrap().of([1.0, 0.0], 10.0);
        assert!(head[0] > body[0] && head[1] > body[1]);
        assert_eq!(throw_of(DEATH_BLAST), None);
        assert_eq!(throw_of(DEATH_OVERKILL), None);
    }
}
