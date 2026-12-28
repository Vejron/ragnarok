//! What a round does to a soldier's body by what it goes through (SOLDIER.md#body-parts): the organs, the head
//! and the limbs as ellipsoids fitted to the people's skeleton (`tools/character/dummy.py`), and what each is worth.
//! All of it comes off the one health a soldier has.
//!
//! Points are in the body's own frame, metres from the centre of the standing capsule: to its right, up along
//! it, and ahead of it. A body lying down has the same frame, its up the way its head lies.

use crate::protocol::*;

/// What a round through a part does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Worth {
    /// It is the end of them, whatever the gun.
    Outright,
    /// The round's damage this many times over.
    Times(f32),
}

/// A part of the body as a round meets it: an ellipsoid.
struct Organ {
    part: u8,
    centre: [f32; 3],
    half: [f32; 3],
}

const fn organ(part: u8, centre: [f32; 3], half: [f32; 3]) -> Organ {
    Organ { part, centre, half }
}

/// The body, left and right as the soldier's own.
const BODY: [Organ; 14] = [
    // From the brow up, and down to the ears at the back.
    organ(PART_BRAIN, [0.0, 0.79, -0.005], [0.075, 0.075, 0.095]),
    organ(PART_FACE, [0.0, 0.685, 0.005], [0.075, 0.08, 0.1]),
    organ(PART_NECK, [0.0, 0.585, 0.0], [0.055, 0.055, 0.055]),
    // Behind the breastbone, a little to the left.
    organ(PART_HEART, [-0.02, 0.4, 0.025], [0.05, 0.06, 0.045]),
    organ(PART_LUNGS, [-0.085, 0.41, 0.0], [0.06, 0.13, 0.08]),
    organ(PART_LUNGS, [0.085, 0.41, 0.0], [0.06, 0.13, 0.08]),
    // Under the right lung and across the middle.
    organ(PART_LIVER, [0.055, 0.235, 0.02], [0.09, 0.05, 0.075]),
    organ(PART_GUT, [0.0, 0.1, 0.02], [0.11, 0.09, 0.075]),
    // The rest of the chest and the hips: flesh and bone.
    organ(PART_TORSO, [0.0, 0.33, 0.0], [0.175, 0.26, 0.12]),
    organ(PART_TORSO, [0.0, 0.05, 0.0], [0.17, 0.13, 0.11]),
    organ(LIMB_ARM_L, [-0.24, 0.26, 0.0], [0.065, 0.3, 0.09]),
    organ(LIMB_ARM_R, [0.24, 0.26, 0.0], [0.065, 0.3, 0.09]),
    organ(LIMB_LEG_L, [-0.1, -0.42, 0.0], [0.085, 0.45, 0.11]),
    organ(LIMB_LEG_R, [0.1, -0.42, 0.0], [0.085, 0.45, 0.11]),
];

/// A round with less damage than this left in it, such as a shotgun's pellet far off, is no certain end through the
/// heart or the brain either: it does `SPENT_VITAL` times its damage there.
pub const SPENT: u8 = 6;
const SPENT_VITAL: f32 = 6.0;
/// What a round through the heart or the brain does to a person when a bot fired it, and the most that one round of a
/// bot's takes off them anywhere: nobody goes from whole to dead by a bot's one lucky shot.
const SPARED_VITAL: f32 = 2.5;
pub const SPARED_MOST: u8 = 90;

/// What a round through `part` (`PART_*`, or a limb's `LIMB_*`) does. `PART_HEAD` alone is one that struck the head's
/// zone wide of the skull itself, and an ape's head.
pub fn worth(part: u8) -> Worth {
    match part {
        PART_BRAIN | PART_HEART => Worth::Outright,
        PART_FACE => Worth::Times(3.0),
        PART_NECK | PART_LUNGS | PART_LIVER => Worth::Times(2.5),
        PART_HEAD => Worth::Times(2.0),
        PART_GUT => Worth::Times(1.5),
        LIMB_LEG_L | LIMB_LEG_R => Worth::Times(0.6),
        LIMB_ARM_L | LIMB_ARM_R => Worth::Times(0.5),
        _ => Worth::Times(1.0),
    }
}

/// What the shooter is told of a hit that counted: the part (`PART_*`) and its word. The browser reads them from
/// `client/src/sim/tables.generated.json`.
pub const CALLED: [(u8, &str); 7] = [
    (PART_BRAIN, "Headshot"),
    (PART_FACE, "Headshot"),
    (PART_HEAD, "Headshot"),
    (PART_NECK, "Neck"),
    (PART_HEART, "Heart"),
    (PART_LUNGS, "Lung"),
    (PART_LIVER, "Liver"),
];

/// The word for a hit on `part`; none for one on flesh and bone.
pub fn called(part: u8) -> Option<&'static str> {
    CALLED.iter().find(|(of, _)| *of == part).map(|(_, word)| *word)
}

/// How bad a round through `part` is beside one through another.
fn deadliness(part: u8) -> f32 {
    match worth(part) {
        Worth::Outright => f32::INFINITY,
        Worth::Times(times) => times,
    }
}

/// What a round with `damage` left takes off a soldier whose `part` it went through: all there can be when that is
/// the end of them. `spared` is a person shot by a bot.
pub fn dealt(part: u8, damage: u8, spared: bool) -> u8 {
    if damage == 0 {
        return 0;
    }
    let times = match worth(part) {
        Worth::Times(times) => times,
        Worth::Outright if spared => SPARED_VITAL,
        Worth::Outright if damage < SPENT => SPENT_VITAL,
        Worth::Outright => return u8::MAX,
    };
    let dealt = (f32::from(damage) * times).round().clamp(1.0, 255.0) as u8;
    if spared { dealt.min(SPARED_MOST) } else { dealt }
}

/// Whether a ray from `from` along `dir` meets `organ` within `far` metres.
fn meets(organ: &Organ, from: [f32; 3], dir: [f32; 3], far: f32) -> bool {
    // Where the ellipsoid is a ball of radius 1.
    let o: [f32; 3] = std::array::from_fn(|i| (from[i] - organ.centre[i]) / organ.half[i]);
    let d: [f32; 3] = std::array::from_fn(|i| dir[i] / organ.half[i]);
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let (a, b, c) = (dot(d, d), dot(o, d), dot(o, o) - 1.0);
    let under = b * b - a * c;
    if under < 0.0 || a < 1e-12 {
        return false;
    }
    let root = under.sqrt();
    (-b + root) / a >= 0.0 && (-b - root) / a <= far
}

/// The deadliest part a round goes through on its way from `from` along the unit `dir`, `far` metres at the most:
/// through an arm and on into the chest, it is what it met in the chest. None if it meets no part itself.
pub fn struck(from: [f32; 3], dir: [f32; 3], far: f32) -> Option<u8> {
    BODY.iter().filter(|organ| meets(organ, from, dir, far)).map(|organ| organ.part).max_by(|&a, &b| deadliness(a).total_cmp(&deadliness(b)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::consts::PLAYER_MAX_HP;
    use crate::items::*;

    const AHEAD: [f32; 3] = [0.0, 0.0, 1.0];

    /// Shot from the front at `x` to their right and `y` up.
    fn from_the_front(x: f32, y: f32) -> Option<u8> {
        struck([x, y, 5.0], AHEAD.map(|v| -v), f32::INFINITY)
    }

    #[test]
    fn a_round_does_what_it_went_through_not_what_it_entered_by() {
        assert_eq!(from_the_front(0.0, 0.8), Some(PART_BRAIN), "the forehead");
        assert_eq!(from_the_front(-0.02, 0.4), Some(PART_HEART));
        assert_eq!(from_the_front(0.1, 0.42), Some(PART_LUNGS));
        assert_eq!(from_the_front(0.1, 0.22), Some(PART_LIVER), "on their right");
        assert_eq!(from_the_front(-0.1, 0.22), Some(PART_TORSO), "and not their left");
        assert_eq!(from_the_front(0.24, 0.2), Some(LIMB_ARM_R));
        assert_eq!(from_the_front(-0.1, -0.5), Some(LIMB_LEG_L));
        assert_eq!(from_the_front(0.6, 0.4), None);
        // From their right, through the arm and on.
        let side = |y: f32, far: f32| struck([5.0, y, 0.02], [-1.0, 0.0, 0.0], far);
        assert_eq!(side(0.5, f32::INFINITY), Some(PART_LUNGS));
        assert_eq!(side(0.4, f32::INFINITY), Some(PART_HEART));
        assert_eq!(side(0.4, 4.75), Some(LIMB_ARM_R), "stopped by a wall in the arm");
        // Behind the gun there is nobody.
        assert_eq!(struck([0.0, 0.4, 5.0], AHEAD, f32::INFINITY), None);
    }

    #[test]
    fn any_gun_kills_outright_through_the_heart_or_the_brain_but_a_bots_does_not_kill_a_person() {
        for gun in [ITEM_AK5, ITEM_K98, ITEM_REVOLVER, ITEM_SNIPER] {
            let damage = def(gun).unwrap().damage;
            for part in [PART_HEART, PART_BRAIN] {
                assert!(dealt(part, damage, false) >= PLAYER_MAX_HP);
                assert!(dealt(part, damage, true) < PLAYER_MAX_HP);
            }
        }
        assert!(dealt(PART_HEART, SPENT - 1, false) < PLAYER_MAX_HP, "a pellet that has flown far does not");
        assert!(dealt(LIMB_ARM_L, 1, false) > 0, "what hits does some harm");
    }
}
