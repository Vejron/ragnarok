//! The player's own forearms and hands on the headset, and what they hold, where the controllers
//! are. They are the soldier's own outfit posed by the same rig as everyone else (`figures`), with
//! every joint but the forearms' and the hands' drawn down to a point, as the browser's first person
//! shows the arms alone (`ARMS_ONLY` in `character.ts`). Each arm rides its controller whole: the
//! elbow does not bend to reach a shoulder, since there is no body to reach.
//!
//! What is held is held as its own hold has it (`client_core::figure::ik::Hold`), the fingers closed on
//! it, and a gun is turned so its barrel lies along the controller's aim. Where its muzzle then is and the way it
//! points is what the server fires it by (`ClientAim`).

use crate::figures::hold_prefix;
use client_core::figure::ik::Hold;
use looks::figure::{WEAPONS, weapon_of};
use vkengine::maths::rotate;
use vkengine::rig::{Affine, Mix, Rig, apply, mul};

/// How far the barrel is tipped down from the way the controller points, radians: a hand closed
/// round a Touch controller points it a little above where a pistol's grip would put a barrel.
const BARREL_TIP: f32 = 0.0;
/// Where the eye is behind a gun's sights from its muzzle, metres back along the barrel at the
/// nearest and the furthest, and how far over the barrel's line (`SIGHTS` in `character.ts` has each
/// gun's own; this is all of them).
const SIGHT_BACK: [f32; 2] = [0.25, 1.5];
const SIGHT_UP: f32 = 0.08;
/// How far from that line an eye still looks down the sights, metres.
const SIGHT_NEAR: f32 = 0.09;

/// A controller as it is tracked, in the frame its figure is drawn in: the world's axes, metres from
/// the figure's origin.
#[derive(Clone, Copy, Debug)]
pub struct Held {
    /// The middle of the palm (OpenXR's grip pose).
    pub palm: [f32; 3],
    /// The way it points, a unit quaternion x, y, z, w that turns -z to along it and +y to its top
    /// (OpenXR's aim pose).
    pub aim: [f32; 4],
}

/// A gun in the hands: where its muzzle is from the figure's origin, metres, and the way its barrel
/// points and its top faces, unit vectors.
#[derive(Clone, Copy, Debug)]
pub struct Gun {
    pub muzzle: [f32; 3],
    pub along: [f32; 3],
    pub up: [f32; 3],
}

impl Gun {
    /// The barrel's heading and climb, radians, as the game has a look: a yaw of 0 faces -z and
    /// grows to the left, + pitch is up.
    pub fn look(&self) -> (f32, f32) {
        ((-self.along[0]).atan2(-self.along[2]), self.along[1].clamp(-1.0, 1.0).asin())
    }

    /// Whether an eye at `eye` looks down the gun's sights: behind them, close to their line.
    pub fn sighted(&self, eye: [f32; 3]) -> bool {
        let from: [f32; 3] = std::array::from_fn(|k| eye[k] - self.muzzle[k] - self.up[k] * SIGHT_UP);
        let back = -dot(from, self.along);
        let off: [f32; 3] = std::array::from_fn(|k| from[k] + self.along[k] * back);
        (SIGHT_BACK[0]..=SIGHT_BACK[1]).contains(&back) && dot(off, off).sqrt() < SIGHT_NEAR
    }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// A turn as three columns: where it takes +x, +y and +z.
type Turn = [[f32; 3]; 3];

/// The turn that is `b`'s and then `a`'s.
fn turns(a: &Turn, b: &Turn) -> Turn {
    b.map(|column| std::array::from_fn(|row| a[0][row] * column[0] + a[1][row] * column[1] + a[2][row] * column[2]))
}

fn of_quaternion(q: [f32; 4]) -> Turn {
    [rotate(q, [1.0, 0.0, 0.0]), rotate(q, [0.0, 1.0, 0.0]), rotate(q, [0.0, 0.0, 1.0])]
}

/// The turn of a joint's place, taken as having no scale.
fn of_affine(m: &Affine) -> Turn {
    std::array::from_fn(|column| std::array::from_fn(|row| m[row * 4 + column]))
}

fn transposed(turn: &Turn) -> Turn {
    std::array::from_fn(|column| std::array::from_fn(|row| turn[row][column]))
}

/// The matrix that turns by `turn` about the origin and then takes the point `from` to `to`.
fn carried(turn: &Turn, from: [f32; 3], to: [f32; 3]) -> Affine {
    let mut m = [0.0; 12];
    for row in 0..3 {
        for (column, axis) in turn.iter().enumerate() {
            m[row * 4 + column] = axis[row];
        }
        m[row * 4 + 3] = to[row] - (turn[0][row] * from[0] + turn[1][row] * from[1] + turn[2][row] * from[2]);
    }
    m
}

/// The matrix that undoes `m`, a joint's place, taken as having no scale.
fn undone(m: &Affine) -> Affine {
    carried(&transposed(&of_affine(m)), [m[3], m[7], m[11]], [0.0; 3])
}

/// The matrix that draws everything down to the point `at`.
fn drawn_in(at: [f32; 3]) -> Affine {
    [0.0, 0.0, 0.0, at[0], 0.0, 0.0, 0.0, at[1], 0.0, 0.0, 0.0, at[2]]
}

/// One arm's joints in the rig: the forearm and all of the hand, the elbow first.
struct Arm {
    joints: Vec<usize>,
    forearm: usize,
    hand: usize,
    palm: usize,
    /// The joints over the elbow, which are drawn down to it so the sleeve ends there.
    above: Vec<usize>,
    /// Where an open hand's joint is turned to when the controller points along -z with its top up:
    /// the fingers ahead, the thumb on top, the palm facing the other hand.
    open: Turn,
}

/// The rig's arms, and every hold's pose to carry them in.
pub struct Hands {
    left: Arm,
    right: Arm,
    /// Each joint's place in the model with the arms as each hold's `idle` clip starts, by the
    /// hold's prefix (`figures::hold_prefix`).
    poses: Vec<(&'static str, Vec<Affine>)>,
    /// The same with the right hand closed on each item that has a hold (`ITEM_*`): the weapon where the
    /// clip has it, and the arm moved whole to where the hand then is.
    held: Vec<(u8, Vec<Affine>)>,
}

impl Hands {
    /// The arms of `rig`, the soldier's. `None` if it is not: a joint or a clip is not there.
    pub fn new(rig: &Rig) -> Option<Self> {
        let arm = |side: &str, open: Turn| -> Option<Arm> {
            let named = |name: &str| rig.joint(&format!("{name}_{side}"));
            let (forearm, hand, palm) = (named("forearm")?, named("hand")?, named("palm")?);
            // Everything that hangs off the forearm: the hand, its fingers, and what it holds; not the
            // end a thrown forearm is closed by, which is never drawn on a body.
            let mut joints = vec![forearm];
            for (index, joint) in rig.joints.iter().enumerate() {
                if joint.parent.is_some_and(|parent| joints.contains(&parent)) && !joint.name.starts_with("stump_") {
                    joints.push(index);
                }
            }
            Some(Arm { joints, forearm, hand, palm, above: vec![named("clavicle")?, named("upper_arm")?], open })
        };
        let mut poses = Vec::new();
        let mut mix = Mix::default();
        for prefix in ["", "pistol_", "hold_", "shoulder_", "free_"] {
            mix.clear();
            mix.add(rig.clip(&format!("{prefix}idle"))?, 0.0, 1.0);
            poses.push((prefix, rig.placed(&mix.pose(rig))));
        }
        let gun = rig.joint("gun")?;
        let mut held = Vec::new();
        for (item, mesh) in WEAPONS {
            let Some(hold) = Hold::of(rig, mesh) else { continue };
            let prefix = hold_prefix(item);
            mix.clear();
            mix.add(rig.clip(&format!("{prefix}idle"))?, 0.0, 1.0);
            let mut pose = mix.pose(rig);
            let there = rig.placed(&pose)[gun];
            hold.close_right(rig, &mut pose);
            let mut placed = rig.placed(&pose);
            let back = mul(&there, &undone(&placed[gun]));
            for joint in &mut placed {
                *joint = mul(&back, joint);
            }
            held.push((item, placed));
        }
        Some(Self {
            // A hand's joint has its fingers along its own +y and its thumb to one side, +x on the
            // left hand and -x on the right.
            left: arm("L", [[0.0, 1.0, 0.0], [0.0, 0.0, -1.0], [-1.0, 0.0, 0.0]])?,
            right: arm("R", [[0.0, -1.0, 0.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]])?,
            poses,
            held,
        })
    }

    fn pose(&self, prefix: &str) -> &[Affine] {
        &self.poses.iter().find(|(named, _)| *named == prefix).unwrap_or(&self.poses[0]).1
    }

    /// The right arm's pose with `item` in its hand.
    fn holding(&self, item: u8) -> &[Affine] {
        self.held.iter().find(|(held, _)| *held == item).map_or_else(|| self.pose(hold_prefix(item)), |(_, placed)| placed)
    }

    /// Adds to `joints` the matrices that draw the arms of someone holding `item` (`ITEM_*`) with
    /// their controllers at `left` and `right`, an arm whose controller is not tracked not at all,
    /// and says where the gun in the right hand is, if there is one.
    pub fn place(&self, rig: &Rig, item: u8, left: Option<Held>, right: Option<Held>, joints: &mut Vec<Affine>) -> Option<Gun> {
        let start = joints.len();
        // Whatever no arm claims is drawn down to a point at the first elbow there is.
        joints.resize(start + rig.joints.len(), drawn_in([0.0; 3]));
        let palette = &mut joints[start..];
        let mut gun = None;
        let mut elbows = Vec::new();
        for (arm, held, mine) in [(&self.left, left, false), (&self.right, right, true)] {
            let Some(held) = held else { continue };
            // The left hand is empty, whatever the right holds.
            let placed = if mine { self.holding(item) } else { self.pose("free_") };
            let muzzle = weapon_of(item).filter(|_| mine).and_then(|node| rig.joint(&format!("muzzle_{}", &node["weapon_".len()..])));
            let aim = of_quaternion(held.aim);
            let palm = apply(&placed[arm.palm], [0.0; 3]);
            let carry = match muzzle {
                // A gun is modelled along the model's own axes in its hold, its barrel along +z:
                // turned half round, and tipped, it lies along the controller's aim.
                Some(muzzle) => {
                    let (sin, cos) = BARREL_TIP.sin_cos();
                    let tipped = turns(&aim, &[[1.0, 0.0, 0.0], [0.0, cos, -sin], [0.0, sin, cos]]);
                    let turn = turns(&tipped, &[[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]]);
                    let carry = carried(&turn, palm, held.palm);
                    gun = Some(Gun { muzzle: apply(&mul(&carry, &placed[muzzle]), [0.0; 3]), along: tipped[2].map(|c| -c), up: tipped[1] });
                    carry
                }
                // An empty hand, or one with something small in it, points its fingers along the aim.
                None => carried(&turns(&turns(&aim, &arm.open), &transposed(&of_affine(&placed[arm.hand]))), palm, held.palm),
            };
            for &joint in &arm.joints {
                palette[joint] = mul(&mul(&carry, &placed[joint]), &rig.joints[joint].inverse_bind);
            }
            let elbow = apply(&mul(&carry, &placed[arm.forearm]), [0.0; 3]);
            for &joint in &arm.above {
                palette[joint] = drawn_in(elbow);
            }
            elbows.push((arm, elbow));
        }
        if let Some((_, elbow)) = elbows.first() {
            let claimed: Vec<usize> = elbows.iter().flat_map(|(arm, _)| arm.joints.iter().chain(&arm.above).copied()).collect();
            for (joint, matrix) in palette.iter_mut().enumerate() {
                if !claimed.contains(&joint) {
                    *matrix = drawn_in(*elbow);
                }
            }
        }
        gun
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::items::{ITEM_AK5, ITEM_NONE};
    use std::path::Path;
    use vkengine::engine::FigureData;
    use vkengine::models::Model;

    const LEVEL: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

    fn soldier() -> (Rig, Hands, FigureData, FigureData) {
        let bytes = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models/player.glb")).expect("the soldier");
        let model = Model::read(&bytes).unwrap();
        let rig = model.rig().unwrap();
        let hands = Hands::new(&rig).expect("the soldier's arms");
        (rig, hands, model.figure(|name| name == "body_soldier_man").unwrap(), model.figure(|name| name == "weapon_ak5").unwrap())
    }

    /// Where `figure`'s vertices are when moved by `joints`, as `figure_vs` moves them.
    fn moved(figure: &FigureData, joints: &[Affine]) -> Vec<[f32; 3]> {
        (figure.mesh.vertices.iter().zip(&figure.skin))
            .map(|(vertex, skin)| {
                let mut at = [0.0; 3];
                for (joint, weight) in skin.joints.iter().zip(skin.weights) {
                    let by = apply(&joints[*joint as usize], vertex.position);
                    for k in 0..3 {
                        at[k] += by[k] * f32::from(weight) / 255.0;
                    }
                }
                at
            })
            .collect()
    }

    fn bounds(points: &[[f32; 3]]) -> ([f32; 3], [f32; 3]) {
        points.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(low, high), p| (std::array::from_fn(|k| low[k].min(p[k])), std::array::from_fn(|k| high[k].max(p[k]))))
    }

    fn joint_at(rig: &Rig, joints: &[Affine], name: &str) -> [f32; 3] {
        let joint = rig.joint(name).unwrap();
        // A joint's matrix takes where it was bound to where it is: the fourth column of the
        // inverse of its inverse bind is where it was bound.
        let bind = &rig.joints[joint].inverse_bind;
        let turn = transposed(&of_affine(bind));
        let bound: [f32; 3] = std::array::from_fn(|row| -(turn[0][row] * bind[3] + turn[1][row] * bind[7] + turn[2][row] * bind[11]));
        apply(&joints[joint], bound)
    }

    #[test]
    fn a_rifle_lies_along_the_way_the_right_controller_points_with_its_grip_in_the_palm() {
        let (rig, hands, _, rifle) = soldier();
        let mut joints = Vec::new();
        let palm = [0.2, 1.2, -0.3];
        let gun = hands.place(&rig, ITEM_AK5, None, Some(Held { palm, aim: LEVEL }), &mut joints).expect("a gun");
        assert_eq!(joints.len(), rig.joints.len());
        let (low, high) = bounds(&moved(&rifle, &joints));
        // Nearly a metre long ahead and behind, as wide as a rifle and no wider, and as tall with
        // its magazine and its sight.
        assert!(high[2] - low[2] > 0.85, "{low:?} {high:?}");
        assert!(high[0] - low[0] < 0.1, "{low:?} {high:?}");
        assert!((0.15..0.4).contains(&(high[1] - low[1])), "{low:?} {high:?}");
        // The muzzle is the far end of it, ahead of the palm and a little over it, and the barrel
        // points where the controller does.
        assert!((gun.muzzle[2] - low[2]).abs() < 0.02, "{:?} {low:?}", gun.muzzle);
        assert!(gun.muzzle[2] < palm[2] - 0.4 && (gun.muzzle[0] - palm[0]).abs() < 0.08 && gun.muzzle[1] > palm[1], "{:?}", gun.muzzle);
        assert!((0.5 * (low[0] + high[0]) - gun.muzzle[0]).abs() < 0.03, "the barrel is down the middle");
        assert_eq!(gun.along, [0.0, 0.0, -1.0]);
        assert_eq!(gun.look(), (0.0, 0.0));
        // The palm's joint is where the controller's palm is.
        let at = joint_at(&rig, &joints, "palm_R");
        assert!(at.iter().zip(palm).all(|(a, b)| (a - b).abs() < 1e-4), "{at:?}");
    }

    #[test]
    fn a_rifle_turned_with_the_controller_points_and_looks_that_way() {
        let (rig, hands, _, _) = soldier();
        let mut joints = Vec::new();
        // A quarter turn to the left about +y, then tipped up by 0.3 rad.
        let (left, up) = ([0.0, (0.25 * std::f32::consts::PI).sin(), 0.0, (0.25 * std::f32::consts::PI).cos()], [0.15f32.sin(), 0.0, 0.0, 0.15f32.cos()]);
        let aim = [
            left[3] * up[0] + left[1] * up[2],
            left[1] * up[3],
            -left[1] * up[0],
            left[3] * up[3],
        ];
        let gun = hands.place(&rig, ITEM_AK5, None, Some(Held { palm: [0.0, 1.0, 0.0], aim }), &mut joints).expect("a gun");
        let (yaw, pitch) = gun.look();
        assert!((yaw - std::f32::consts::FRAC_PI_2).abs() < 1e-3 && (pitch - 0.3).abs() < 1e-3, "{yaw} {pitch}");
        assert!(gun.muzzle[0] < -0.4 && gun.muzzle[1] > 1.1, "{:?}", gun.muzzle);
    }

    #[test]
    fn empty_hands_point_their_fingers_along_the_controllers_with_their_thumbs_on_top() {
        let (rig, hands, _, _) = soldier();
        let mut joints = Vec::new();
        let (left, right) = ([-0.2, 1.1, -0.3], [0.2, 1.1, -0.3]);
        let gun = hands.place(&rig, ITEM_NONE, Some(Held { palm: left, aim: LEVEL }), Some(Held { palm: right, aim: LEVEL }), &mut joints);
        assert!(gun.is_none());
        for (side, palm) in [("L", left), ("R", right)] {
            let at = |name: &str| joint_at(&rig, &joints, &format!("{name}_{side}"));
            let (hand, fingers, thumb, forearm) = (at("hand"), at("fingers"), at("thumb2"), at("forearm"));
            assert!(at("palm").iter().zip(palm).all(|(a, b)| (a - b).abs() < 1e-4), "{side}");
            assert!(fingers[2] < hand[2] - 0.1 && (fingers[0] - hand[0]).abs() < 0.06, "{side}: fingers {fingers:?} from {hand:?}");
            assert!(thumb[1] > hand[1] + 0.02, "{side}: thumb {thumb:?} over {hand:?}");
            assert!(forearm[2] > hand[2] + 0.15, "{side}: the elbow {forearm:?} behind {hand:?}");
        }
    }

    #[test]
    fn nothing_of_the_outfit_is_drawn_but_the_forearms_and_hands() {
        let (rig, hands, outfit, _) = soldier();
        let mut joints = Vec::new();
        let (left, right) = ([-0.2, 1.1, -0.3], [0.2, 1.1, -0.3]);
        hands.place(&rig, ITEM_NONE, Some(Held { palm: left, aim: LEVEL }), Some(Held { palm: right, aim: LEVEL }), &mut joints);
        // Every vertex is within a forearm and a hand of one of the palms: no head, chest or legs.
        let (low, high) = bounds(&moved(&outfit, &joints));
        assert!(low[0] > -0.35 && high[0] < 0.35 && low[1] > 0.9 && high[1] < 1.3 && low[2] > -0.55 && high[2] < 0.2, "{low:?} {high:?}");
        // With one controller lost that arm is gone too.
        joints.clear();
        hands.place(&rig, ITEM_NONE, None, Some(Held { palm: right, aim: LEVEL }), &mut joints);
        let (low, _) = bounds(&moved(&outfit, &joints));
        assert!(low[0] > 0.05, "{low:?}");
    }

    #[test]
    fn each_scopes_lens_sits_in_the_back_of_the_sight_its_gun_is_modelled_with() {
        use crate::scope::{Mounted, sight_of};
        use shared::items::{ITEM_CARL_GUSTAF, ITEM_SNIPER};
        let bytes = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/public/models/player.glb")).expect("the soldier");
        let model = Model::read(&bytes).unwrap();
        let (rig, hands, _, _) = soldier();
        for (item, named) in [(ITEM_SNIPER, "weapon_sniper"), (ITEM_AK5, "weapon_ak5"), (ITEM_CARL_GUSTAF, "weapon_carl_gustaf")] {
            let mut joints = Vec::new();
            let gun = hands.place(&rig, item, None, Some(Held { palm: [0.2, 1.2, -0.3], aim: LEVEL }), &mut joints).expect("a gun");
            let sight = sight_of(item).expect("a scope");
            let (middle, _) = sight.lens(&gun);
            let points = moved(&model.figure(|name| name == named).unwrap(), &joints);
            // The gun points along -z: the sight's tube ends just ahead of the lens, with its wall
            // all the way round it and no more than a few millimetres outside its glass.
            let wall: Vec<[f32; 2]> = points.iter().filter(|p| (0.0..0.012).contains(&(middle[2] - p[2]))).map(|p| [p[0] - middle[0], p[1] - middle[1]]).filter(|p| p[0].hypot(p[1]) < sight.radius + 0.006).collect();
            assert!(wall.len() >= 5, "{named}: {} points of a tube's end at the lens", wall.len());
            assert!(wall.iter().all(|p| p[0].hypot(p[1]) > sight.radius - 0.001), "{named}: the glass is inside its tube: {wall:?}");
            for side in [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]] {
                assert!(wall.iter().any(|p| p[0] * side[0] + p[1] * side[1] > sight.radius * 0.6), "{named}: no wall to {side:?}");
            }
            // Nothing of the gun behind the lens is in the way of any of it.
            assert!(!points.iter().any(|p| p[2] > middle[2] + 0.004 && (p[0] - middle[0]).hypot(p[1] - middle[1]) < sight.radius), "{named}");
        }
    }

    #[test]
    fn an_eye_behind_the_sights_looks_down_them_and_one_beside_the_gun_does_not() {
        let gun = Gun { muzzle: [0.0, 1.5, -0.8], along: [0.0, 0.0, -1.0], up: [0.0, 1.0, 0.0] };
        assert!(gun.sighted([0.0, 1.58, 0.0]));
        assert!(gun.sighted([0.03, 1.6, -0.1]));
        assert!(!gun.sighted([0.0, 1.9, 0.0]), "at the hip");
        assert!(!gun.sighted([0.25, 1.58, 0.0]), "beside it");
        assert!(!gun.sighted([0.0, 1.58, -1.5]), "ahead of it");
    }
}
