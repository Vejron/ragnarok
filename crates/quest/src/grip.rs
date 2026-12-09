//! A soldier in the player's own hands (APE.md, "Tearing"): the server hangs them from the hand that
//! took hold (`replicated::Gripped`), and here they are drawn hung from it without the wait for the
//! server's word of where that put them, and what the other hand holds of them, a limb or the head,
//! is drawn out to that hand, stretched as far as it is pulled, until the server has it come off.

use shared::consts::APE_TEAR;
use shared::protocol::{GRIP_NONE, LIMB_ARM_L, LIMB_ARM_R, LIMB_LEG_L, LIMB_LEG_R, PART_HEAD};
use shared::replicated::Gripped;
use std::collections::HashMap;
use vkengine::rig::{Affine, Rig};

/// The most a limb is drawn out, times its own length: past that the picture would be of nothing.
const MOST: f32 = 4.0;
/// The least, times its own length, for a hand that pushes a limb in on itself.
const LEAST: f32 = 0.5;
/// How far over the head's joint the middle of the head is, metres: where a hand has it.
const HEAD_MIDDLE: f32 = 0.12;

/// A part of the soldier's rig a hand pulls: the joints that go with it, the point it turns and
/// stretches about, and the point of it the hand has, each the joint that carries it and where it
/// was as the model was bound, metres.
#[derive(Clone, Debug)]
pub struct Pull {
    pub part: u8,
    pub joints: Vec<usize>,
    pub root: (usize, [f32; 3]),
    pub end: (usize, [f32; 3]),
}

/// Where the joint whose inverse bind matrix is `m` was as the model was bound.
fn bound(rig: &Rig, joint: usize) -> [f32; 3] {
    crate::gibs::bound_at(&rig.joints[joint].inverse_bind)
}

/// The parts of `rig` a hand can pull: the arms from the shoulder with the hand at the end, the legs
/// from the hip with the foot, and the head from the neck. Those the rig has.
pub fn pulls(rig: &Rig) -> Vec<Pull> {
    let limbs = [(LIMB_ARM_L, "upper_arm_L", "hand_L", [2, 3]), (LIMB_ARM_R, "upper_arm_R", "hand_R", [4, 5]), (LIMB_LEG_L, "thigh_L", "foot_L", [6, 7]), (LIMB_LEG_R, "thigh_R", "foot_R", [8, 9])];
    let pieces = crate::gibs::joint_pieces(rig);
    let of = |wanted: &[usize]| (0..rig.joints.len()).filter(|&joint| wanted.contains(&pieces[joint])).collect::<Vec<_>>();
    let mut pulls: Vec<Pull> = limbs
        .iter()
        .filter_map(|&(part, top, tip, wanted)| {
            let (top, tip) = (rig.joint(top)?, rig.joint(tip)?);
            // The shoulder or the hip is carried by what the limb hangs from, which stays.
            let parent = rig.joints[top].parent?;
            Some(Pull { part, joints: of(&wanted), root: (parent, bound(rig, top)), end: (tip, bound(rig, tip)) })
        })
        .collect();
    if let Some(head) = rig.joint("head") {
        let neck = rig.joint("neck").unwrap_or(head);
        let [x, y, z] = bound(rig, head);
        let root = rig.joints[neck].parent.map_or((neck, bound(rig, neck)), |parent| (parent, bound(rig, neck)));
        pulls.push(Pull { part: PART_HEAD, joints: of(&[1]), root, end: (head, [x, y + HEAD_MIDDLE, z]) });
    }
    pulls
}

fn apply(m: &Affine, [x, y, z]: [f32; 3]) -> [f32; 3] {
    [m[0] * x + m[1] * y + m[2] * z + m[3], m[4] * x + m[5] * y + m[6] * z + m[7], m[8] * x + m[9] * y + m[10] * z + m[11]]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn length(v: [f32; 3]) -> f32 {
    dot(v, v).sqrt()
}

/// `v` turned by the quaternion `q` (x, y, z, w).
fn rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let u = [q[0], q[1], q[2]];
    let t = cross(u, v).map(|c| 2.0 * c);
    let w = cross(u, t);
    [v[0] + q[3] * t[0] + w[0], v[1] + q[3] * t[1] + w[1], v[2] + q[3] * t[2] + w[2]]
}

/// The turn by the least arc that takes the unit vector `from` to the unit vector `to`, as a matrix
/// by rows.
fn turn(from: [f32; 3], to: [f32; 3]) -> [[f32; 3]; 3] {
    let (axis, cos) = (cross(from, to), dot(from, to));
    if cos < -0.9999 {
        // Straight back: half a turn about anything square to it.
        let side = if from[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
        let about = cross(from, side);
        let about = about.map(|c| c / length(about));
        return std::array::from_fn(|i| std::array::from_fn(|j| 2.0 * about[i] * about[j] - if i == j { 1.0 } else { 0.0 }));
    }
    // Rodrigues' formula with the sine folded into the axis.
    let k = 1.0 / (1.0 + cos);
    let [x, y, z] = axis;
    [[cos + k * x * x, k * x * y - z, k * x * z + y], [k * x * y + z, cos + k * y * y, k * y * z - x], [k * x * z - y, k * y * z + x, cos + k * z * z]]
}

/// Draws the part `pull` of a figure posed by `palette` out to a hand at `hand`, metres in the
/// world, the figure standing at `position` turned by `orientation`: the part is turned about its
/// root and stretched along itself so that its end is in the hand.
pub fn draw_out(palette: &mut [Affine], pull: &Pull, position: [f64; 3], orientation: [f32; 4], hand: [f64; 3]) {
    let (Some(root), Some(end)) = (palette.get(pull.root.0), palette.get(pull.end.0)) else { return };
    let (root, end) = (apply(root, pull.root.1), apply(end, pull.end.1));
    // The hand as the figure has it: the figure's turn undone.
    let back = [-orientation[0], -orientation[1], -orientation[2], orientation[3]];
    let hand = rotate(back, std::array::from_fn(|k| (hand[k] - position[k]) as f32));
    let (was, to) = (sub(end, root), sub(hand, root));
    let (span, wanted) = (length(was), length(to));
    if span < 1e-4 || wanted < 1e-4 {
        return;
    }
    let (along, towards) = (was.map(|c| c / span), to.map(|c| c / wanted));
    let stretch = (wanted / span).clamp(LEAST, MOST);
    let turned = turn(along, towards);
    // Stretched along itself, then turned: `turned · (1 + (stretch − 1) along alongᵀ)`.
    let towards_scaled = towards.map(|c| c * (stretch - 1.0));
    let linear: [[f32; 3]; 3] = std::array::from_fn(|i| std::array::from_fn(|j| turned[i][j] + towards_scaled[i] * along[j]));
    for &joint in &pull.joints {
        let Some(m) = palette.get_mut(joint) else { continue };
        let was = *m;
        for row in 0..3 {
            for column in 0..3 {
                m[row * 4 + column] = (0..3).map(|k| linear[row][k] * was[k * 4 + column]).sum();
            }
            let from_root = [was[3] - root[0], was[7] - root[1], was[11] - root[2]];
            m[row * 4 + 3] = root[row] + dot(linear[row], from_root);
        }
    }
}

/// How a soldier in the player's hands is drawn this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Carried {
    /// Where the middle of their capsule is, metres in the world.
    pub at: [f64; 3],
    /// What the hand they do not hang from pulls, and where that hand is, metres in the world.
    pub pulled: Option<(u8, [f64; 3])>,
    /// How near what is pulled is to coming off: 0 slack, 1 as it goes.
    pub strain: f32,
    /// This is the frame they were taken hold of.
    pub taken: bool,
}

/// A soldier as they hang: the hand they hang from, where their middle is from it, metres, and how
/// far apart the hands were when the second took hold, metres.
#[derive(Clone, Copy, Debug)]
struct Hung {
    anchor: u8,
    from: [f64; 3],
    apart: Option<f64>,
}

/// Every soldier in the player's own hands, by id.
#[derive(Default)]
pub struct Grips {
    hung: HashMap<u32, Hung>,
}

impl Grips {
    /// Soldier `id`, whom the server has at `at`, is `gripped` by the player's hands at `hands`,
    /// metres in the world (None when they are in nobody's hands, or not in the player's): where to
    /// draw them and what is pulled. They hang from the hand as they were to it when it was first
    /// seen to hold them.
    pub fn carried(&mut self, id: u32, gripped: Option<(&Gripped, [[f64; 3]; 2])>, at: [f64; 3]) -> Option<Carried> {
        let Some((gripped, hands)) = gripped else {
            self.hung.remove(&id);
            return None;
        };
        let anchor = gripped.anchor.min(1);
        let hand = hands[usize::from(anchor)];
        let taken = !self.hung.contains_key(&id);
        let hung = self.hung.entry(id).or_insert(Hung { anchor, from: [0.0; 3], apart: None });
        if taken || hung.anchor != anchor {
            *hung = Hung { anchor, from: std::array::from_fn(|k| at[k] - hand[k]), apart: hung.apart };
        }
        let other = usize::from(1 - anchor);
        let part = [gripped.left, gripped.right][other];
        let spread = (0..3).map(|k| (hands[1][k] - hands[0][k]).powi(2)).sum::<f64>().sqrt();
        let strain = if part == GRIP_NONE {
            hung.apart = None;
            0.0
        } else {
            let apart = *hung.apart.get_or_insert(spread);
            (((spread - apart) as f32) / APE_TEAR).clamp(0.0, 1.0)
        };
        Some(Carried { at: std::array::from_fn(|k| hand[k] + hung.from[k]), pulled: (part != GRIP_NONE).then_some((part, hands[other])), strain, taken })
    }

    /// Lets everyone go, for a new session.
    pub fn forget(&mut self) {
        self.hung.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::protocol::PART_TORSO;

    const STILL: Affine = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    const NO_TURN: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

    /// An arm of two joints hanging 0.6 m down from a shoulder at (0.2, 1.4, 0), carried by joint 0.
    fn arm() -> Pull {
        Pull { part: LIMB_ARM_L, joints: vec![1, 2], root: (0, [0.2, 1.4, 0.0]), end: (2, [0.2, 0.8, 0.0]) }
    }

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        length(sub(a, b)) < 1e-3
    }

    #[test]
    fn a_limb_drawn_out_ends_in_the_hand_stretched_when_the_hand_is_farther_than_it_is_long_and_its_root_stays() {
        for hand in [[0.9, 1.4, 0.0], [0.2, 1.4, -1.5], [0.5, 2.0, 0.3], [0.2, 0.5, 0.0]] {
            let mut palette = [STILL; 3];
            draw_out(&mut palette, &arm(), [0.0; 3], NO_TURN, hand.map(f64::from));
            assert!(close(apply(&palette[2], [0.2, 0.8, 0.0]), hand), "the end is in the hand at {hand:?}");
            assert!(close(apply(&palette[1], [0.2, 1.4, 0.0]), [0.2, 1.4, 0.0]), "the shoulder stays");
            assert_eq!(palette[0], STILL, "and so does the body");
        }
    }

    #[test]
    fn the_soldiers_rig_has_four_limbs_and_a_head_to_pull_each_some_way_long() {
        let bytes = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models/player.glb")).expect("the soldier");
        let rig = vkengine::models::Model::read(&bytes).unwrap().rig().unwrap();
        let pulls = pulls(&rig);
        assert_eq!(pulls.iter().map(|pull| pull.part).collect::<Vec<_>>(), [LIMB_ARM_L, LIMB_ARM_R, LIMB_LEG_L, LIMB_LEG_R, PART_HEAD]);
        for pull in &pulls {
            let span = length(sub(pull.end.1, pull.root.1));
            let least = if pull.part == PART_HEAD { 0.1 } else { 0.4 };
            assert!(span > least && span < 1.1, "part {} is {span} m long", pull.part);
            assert!(!pull.joints.is_empty() && !pull.joints.contains(&pull.root.0), "its root is carried by what stays");
        }
    }

    #[test]
    fn a_limb_is_drawn_out_to_the_hand_wherever_the_figure_stands_and_faces() {
        // Turned a quarter to the left about y and stood at (10, 0, 5): the figure's +x is the world's -z.
        let quarter = [0.0, std::f32::consts::FRAC_1_SQRT_2, 0.0, std::f32::consts::FRAC_1_SQRT_2];
        let mut palette = [STILL; 3];
        draw_out(&mut palette, &arm(), [10.0, 0.0, 5.0], quarter, [10.0, 1.4, 4.0]);
        assert!(close(apply(&palette[2], [0.2, 0.8, 0.0]), [1.0, 1.4, 0.0]), "{:?}", apply(&palette[2], [0.2, 0.8, 0.0]));
    }

    #[test]
    fn a_soldier_hangs_from_the_hand_as_they_were_to_it_and_what_the_other_pulls_strains_as_the_hands_part() {
        let mut grips = Grips::default();
        let one = Gripped { ape: 1, left: GRIP_NONE, right: PART_TORSO, anchor: 1 };
        let held = grips.carried(7, Some((&one, [[0.0, 1.0, 0.0], [0.5, 1.0, 0.0]])), [0.6, 0.9, -0.3]).unwrap();
        assert_eq!((held.at, held.pulled, held.strain, held.taken), ([0.6, 0.9, -0.3], None, 0.0, true));
        // The hand goes up and the server's word of where that put them is late: they go with the hand.
        let held = grips.carried(7, Some((&one, [[0.0, 1.0, 0.0], [0.5, 1.5, 0.0]])), [0.6, 0.9, -0.3]).unwrap();
        assert_eq!((held.at, held.taken), ([0.6, 1.4, -0.3], false));
        let both = Gripped { left: LIMB_ARM_L, ..one };
        let held = grips.carried(7, Some((&both, [[0.0, 1.5, 0.0], [0.5, 1.5, 0.0]])), [0.6, 1.4, -0.3]).unwrap();
        assert_eq!((held.pulled, held.strain), (Some((LIMB_ARM_L, [0.0, 1.5, 0.0])), 0.0));
        let held = grips.carried(7, Some((&both, [[-0.2, 1.5, 0.0], [0.5, 1.5, 0.0]])), [0.6, 1.4, -0.3]).unwrap();
        assert!((held.strain - 0.2 / APE_TEAR).abs() < 1e-4, "{}", held.strain);
        assert_eq!(grips.carried(7, None, [0.0; 3]), None);
        assert!(grips.carried(7, Some((&one, [[0.0; 3]; 2])), [0.0; 3]).unwrap().taken, "let go of and taken again");
    }
}
