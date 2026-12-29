//! The layer near the camera, on chains of nodes and on the soldier's own rig. `ik.spec.ts`'s cases of
//! the solver and the inertia are here, and the layer's behaviour on `player.glb`.

use super::*;
use crate::figure::far::mix_gait;
use crate::figure::gait::{News, Seen, Table};
use crate::figure::turns;
use rig::{Joint, Mix};
use shared::consts::{ON_FOOT_HEIGHT, ON_FOOT_SHOULDER};
use shared::items::{ITEM_AK5, ITEM_AT_RIFLE, ITEM_CARL_GUSTAF, ITEM_GRENADE, ITEM_K98, ITEM_REVOLVER, ITEM_SHOTGUN, ITEM_SNIPER};
use std::f64::consts::PI;

fn soldier() -> Rig {
    let path = format!("{}/../../client/public/models/player.glb", env!("CARGO_MANIFEST_DIR"));
    Rig::from_glb(&std::fs::read(path).expect("the soldier's model")).expect("the soldier's rig")
}

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// Where a chain's middle and end go once `root` and `mid` (world turns) are applied to it.
fn solved(a: V3, b: V3, c: V3, root: Q, mid: Q) -> (V3, V3) {
    let knee = add(rotate(sub(b, a), root), a);
    let end = add(rotate(rotate(sub(c, b), mid), root), knee);
    (knee, end)
}

/// A pose of nodes made of `joints`, each a name and its parent, at rest, over a model at the origin.
fn chain(joints: &[(&str, Option<usize>)]) -> (Ik, Posing) {
    let joints = joints
        .iter()
        .map(|&(name, parent)| Joint { name: name.into(), parent, rest: Local::REST, inverse_bind: rig::IDENTITY })
        .collect();
    let rig = Rig::new(joints, rig::IDENTITY, Vec::new());
    let ik = Ik::new(&rig);
    let posing = ik.posing();
    (ik, posing)
}

/// A leg of nodes, as the spec's `leg()`: a hip turned off square, a knee 0.45 m below it and an ankle
/// 0.43 m below that, under a model turned 0.7 rad about y.
fn leg() -> Posing {
    let (_, mut posing) = chain(&[("hip", None), ("knee", Some(0)), ("ankle", Some(1))]);
    posing.place([0.0; 3], about([0.0, 1.0, 0.0], 0.7));
    posing.set_t(0, [0.1, 0.9, 0.0]);
    posing.set_q(0, about([1.0, 0.0, 0.0], 0.2));
    posing.set_t(1, [0.0, -0.45, 0.0]);
    posing.set_q(1, about([1.0, 0.0, 0.0], -0.4));
    posing.set_t(2, [0.0, -0.43, 0.0]);
    posing
}

#[test]
fn two_bone_ik_reaches_straight_towards_a_target_too_far_away() {
    let (a, b, c) = ([0.0, 1.0, 0.0], [0.0, 0.5, 0.05], [0.0, 0.0, 0.0]);
    let target = [0.0, -2.0, 0.5];
    let (root, mid) = two_bone(a, b, c, target, [0.0, 0.0, 1.0]);
    let (_, end) = solved(a, b, c, root, mid);
    let way = normalize(sub(target, a));
    assert!(dot(normalize(sub(end, a)), way) > 0.9999);
    assert!(distance(end, a) > distance(a, b) + distance(b, c) - 0.002);
}

#[test]
fn two_bone_ik_bends_a_straight_chain_the_way_it_is_told() {
    let (a, b, c) = ([0.0, 1.0, 0.0], [0.0, 0.5, 0.0], [0.0, 0.0, 0.0]);
    let (root, mid) = two_bone(a, b, c, [0.0, 0.3, 0.0], [0.0, 0.0, -1.0]);
    let (knee, end) = solved(a, b, c, root, mid);
    assert!(knee[2] < -0.1, "{knee:?}");
    assert!(distance(end, [0.0, 0.3, 0.0]) < 1e-4);
}

#[test]
fn two_bone_ik_turns_the_bones_of_a_posed_turned_model_so_its_ankle_lands_on_the_target() {
    let mut posing = leg();
    let target = add(posing.world_position(2), [0.05, 0.12, -0.04]);
    let (hip, knee, ankle) = (posing.world_position(0), posing.world_position(1), posing.world_position(2));
    let (root, mid) = two_bone(hip, knee, ankle, target, [0.0, 0.0, -1.0]);
    posing.turn_world(1, mid);
    posing.turn_world(0, root);
    assert!(distance(posing.world_position(2), target) < 1e-4);
}

#[test]
fn the_rotation_is_read_out_of_a_scaled_matrix() {
    let q = about(normalize([1.0, 2.0, 3.0]), 2.4);
    let m = compose([1.0, 2.0, 3.0], q, [0.5, 2.0, 3.0]);
    assert!((dot4(rotation_of(&m), q).abs() - 1.0).abs() < 5e-6);
}

/// How far apart two turns are, radians.
fn angle(q: Q, to: Q) -> f64 {
    2.0 * dot4(q, to).abs().min(1.0).acos()
}

#[test]
fn the_inertia_eases_a_bone_out_of_a_snap_instead_of_jumping_and_settles_on_the_new_pose() {
    let (_, mut posing) = chain(&[("bone", None)]);
    let mut inertia = Inertia::default();
    let before = NONE;
    for _ in 0..5 {
        posing.set_q(0, before);
        inertia.apply(&mut posing, &[0], &[], 1.0 / 60.0);
    }
    let after = about([0.0, 1.0, 0.0], PI / 2.0);
    posing.set_q(0, after);
    inertia.apply(&mut posing, &[0], &[], 1.0 / 60.0);
    assert!(inertia.easing());
    // The first frame after the snap still shows almost the old pose.
    assert!(angle(posing.bones[0].q, before) < 0.05);
    let mut last = angle(posing.bones[0].q, after);
    for _ in 0..30 {
        posing.set_q(0, after);
        inertia.apply(&mut posing, &[0], &[], 1.0 / 60.0);
        let now = angle(posing.bones[0].q, after);
        assert!(now <= last + 1e-6, "{now} after {last}");
        last = now;
    }
    assert!(last < 0.02, "{last}");
}

#[test]
fn the_inertia_eases_out_of_a_change_it_is_told_of_even_a_small_one() {
    let (_, mut posing) = chain(&[("bone", None)]);
    let mut inertia = Inertia::default();
    for _ in 0..5 {
        posing.set_q(0, NONE);
        inertia.apply(&mut posing, &[0], &[], 1.0 / 60.0);
    }
    // Too small a change to be taken for a jump, but the clips were switched at once.
    let after = about([0.0, 1.0, 0.0], 0.3);
    posing.set_q(0, after);
    inertia.trigger();
    inertia.apply(&mut posing, &[0], &[], 1.0 / 60.0);
    assert!(inertia.easing());
    assert!(angle(posing.bones[0].q, NONE) < 0.02);
    for _ in 0..30 {
        posing.set_q(0, after);
        inertia.apply(&mut posing, &[0], &[], 1.0 / 60.0);
    }
    assert!(angle(posing.bones[0].q, after) < 0.01);
    // Told once, it is not told again.
    posing.set_q(0, NONE);
    inertia.apply(&mut posing, &[0], &[], 1.0 / 60.0);
    assert!(angle(posing.bones[0].q, NONE) < 1e-6);
}

#[test]
fn the_inertia_leaves_a_pose_that_moves_smoothly_alone() {
    let (_, mut posing) = chain(&[("bone", None)]);
    let mut inertia = Inertia::default();
    for i in 0..60 {
        let q = about([1.0, 0.0, 0.0], (f64::from(i) / 10.0).sin());
        posing.set_q(0, q);
        inertia.apply(&mut posing, &[0], &[], 1.0 / 60.0);
        assert!((dot4(posing.bones[0].q, q).abs() - 1.0).abs() < 5e-7, "frame {i}");
    }
    assert!(!inertia.easing());
}

#[test]
fn hypot_is_the_browsers_scaled_and_compensated_sum_keeping_nan_and_infinity_as_it_does() {
    assert_eq!(hypot(&[3.0, 4.0]), 5.0);
    assert_eq!(hypot(&[0.0, -0.0, 0.0]), 0.0);
    assert!(hypot(&[1.0, f64::NAN]).is_nan());
    // An infinite one wins over a NaN, as in the browser.
    assert_eq!(hypot(&[f64::NAN, f64::NEG_INFINITY]), f64::INFINITY);
    assert!((hypot(&[1e200, 1e200]) - 1e200 * 2f64.sqrt()).abs() < 1e186, "no overflow");
    assert!(jmin(1.0, f64::NAN).is_nan() && jmax(f64::NAN, 0.0).is_nan() && clamp(f64::NAN, 0.0, 1.0).is_nan());
}

#[test]
fn every_joint_the_layer_reads_is_one_of_the_soldiers_and_nothing_stands_above_the_skeleton() {
    let rig = soldier();
    assert_eq!(rig.base, rig::IDENTITY);
    for name in INERTIA_BONES.iter().chain(&[
        "root",
        "gun",
        "grip",
        "muzzle_ak5",
        "muzzle_at_rifle",
        "muzzle_carl_gustaf",
        "muzzle_k98",
        "muzzle_revolver",
        "muzzle_shotgun",
        "muzzle_sniper",
    ]) {
        assert!(rig.joint(name).is_some(), "{name}");
    }
    let ik = Ik::new(&rig);
    assert!(ik.legs.is_some() && ik.left_arm.is_some() && ik.right_arm.is_some());
    assert!(ik.hips.is_some() && ik.neck.is_some() && ik.head.is_some());
    assert_eq!((ik.inertia.len(), ik.moved.len()), (SMOOTHED, MOVED));
    // Everything that shows in the hands has a hold of its own, all but the grenade's in both.
    for (item, mesh) in WEAPONS {
        let hold = ik.holds[usize::from(item)].as_ref().unwrap_or_else(|| panic!("{mesh} has no hold"));
        assert_eq!((hold.right.len(), hold.left.len()), if item == ITEM_GRENADE { (5, 0) } else { (5, 5) }, "{mesh}");
        assert_eq!(hold.grip.is_some(), item != ITEM_GRENADE, "{mesh}");
    }
    // Every gun has its muzzle, which goes with the gun.
    let gun = rig.joint("gun");
    for item in [ITEM_AK5, ITEM_SNIPER, ITEM_K98, ITEM_REVOLVER, ITEM_SHOTGUN, ITEM_CARL_GUSTAF, ITEM_AT_RIFLE] {
        let muzzle = ik.muzzles[usize::from(item)].unwrap_or_else(|| panic!("item {item} has no muzzle"));
        assert_eq!(rig.joints[muzzle].parent, gun, "item {item}");
    }
}

#[test]
fn the_layers_range_and_the_solvers_epsilon_are_the_browsers() {
    // The browser decides who is near (`LAYER_RANGE` in `character.ts`), and keeps its own copy of the
    // solver for an ape's pull (`twoBone` in `ik.ts`).
    let character = include_str!("../../../../../client/src/render/character.ts");
    let ik = include_str!("../../../../../client/src/render/ik.ts");
    let read = |source: &str, name: &str| -> f64 {
        let line = source.lines().find(|line| line.starts_with(&format!("const {name} = "))).unwrap_or_else(|| panic!("no {name}"));
        line.split(" = ").nth(1).unwrap().trim().parse().unwrap_or_else(|_| panic!("{line}"))
    };
    assert_eq!(read(character, "LAYER_RANGE"), LAYER_RANGE);
    assert_eq!(read(ik, "EPS"), EPS);
}

/// A soldier near the camera on `player.glb`, its gait mixed for its own bones and the layer laid on.
struct Near {
    rig: Rig,
    table: Table,
    figure: Figure,
    ik: Ik,
    layer: Layer,
    posing: Posing,
    mix: Mix,
    above: [f32; 4],
    pose: Vec<Local>,
}

/// The terrain under (x, z), metres.
type Ground<'a> = &'a mut dyn FnMut(f64, f64) -> f64;

impl Near {
    fn new() -> Self {
        let rig = soldier();
        let table = Table::new(&rig);
        let figure = Figure::new(&table, 1);
        let ik = Ik::new(&rig);
        let layer = Layer::new(&ik);
        let posing = ik.posing();
        let above = turns::turn_of(&rig.base);
        Self { rig, table, figure, ik, layer, posing, mix: Mix::default(), above, pose: Vec::new() }
    }

    /// The gait moved on a sixtieth of a second as `seen` says, and the frame laid. How far the feet
    /// lowered the model.
    fn frame(&mut self, seen: &Seen, near: bool, ground: Option<Ground>) -> f64 {
        if !self.figure.update(&self.table, seen, 1.0 / 60.0) {
            self.layer.unlayer();
            return 0.0;
        }
        let square = self.figure.squared();
        mix_gait(&self.rig, self.above, &mut self.mix, &self.figure.clips, &self.figure.ops[..square], &mut self.pose);
        self.ik.lay(&mut self.layer, &mut self.posing, &Told::of(&self.figure, near, true), ground, &mut self.pose)
    }

    /// Stands still facing -z with its capsule's centre at `at`, aiming `pitch` up, for `seconds`. How far the feet lowered the model on the last frame.
    fn stand(&mut self, at: [f64; 3], seconds: f64, pitch: f64, ground: Ground) -> f64 {
        let seen = Seen { position: at, grounded: true, pitch, ..Seen::default() };
        let (mut t, mut lowered) = (0.0, 0.0);
        while t < seconds {
            lowered = self.frame(&seen, true, Some(&mut *ground));
            t += 1.0 / 60.0;
        }
        lowered
    }

    /// Where joint `name` is in the world, metres, as last laid.
    fn at(&mut self, name: &str) -> V3 {
        let joint = self.rig.joint(name).unwrap_or_else(|| panic!("no {name}"));
        self.posing.world_position(joint)
    }
}

#[test]
fn the_layer_stands_each_foot_on_the_slope_under_it_and_lowers_the_hips_onto_the_lower_one() {
    let mut level = Near::new();
    level.stand([0.0, 0.85, 0.0], 1.0, 0.0, &mut |_, _| 0.0);
    let (left, right, hips) = (level.at("foot_L"), level.at("foot_R"), level.at("hips"));

    // Rising 0.3 m per metre along +x, across the way it faces: one foot stands higher than the other.
    let slope = |x: f64| 0.3 * x;
    let mut s = Near::new();
    let lowered = s.stand([0.0, 0.85, 0.0], 1.0, 0.0, &mut |x, _| slope(x));
    for (name, before) in [("foot_L", left), ("foot_R", right)] {
        let after = s.at(name);
        // As high over its own ground as it stood over the flat.
        assert!((after[1] - slope(after[0]) - before[1]).abs() < 0.02, "{name}: {after:?} against {before:?}");
    }
    assert!(s.at("hips")[1] < hips[1] - 0.01);
    assert!(lowered < -0.01, "the model lowered by {lowered}");
}

#[test]
fn the_layer_keeps_off_a_floor_the_terrain_is_far_below() {
    let mut s = Near::new();
    // A first floor 3 m over the ground: the terrain says nothing about where the feet stand.
    let lowered = s.stand([0.0, 0.85, 0.0], 1.0, 0.0, &mut |x, _| -3.0 + 0.3 * x);
    let mut level = Near::new();
    level.stand([0.0, 0.85, 0.0], 1.0, 0.0, &mut |_, _| -3.0);
    for name in ["foot_L", "foot_R"] {
        assert!((s.at(name)[1] - level.at(name)[1]).abs() < 0.002, "{name}");
    }
    assert_eq!(lowered, 0.0);
    assert_eq!(s.layer.feet().0, 0.0);
}

#[test]
fn the_layer_holds_a_planted_foot_still_when_the_body_shifts_a_little_under_it() {
    let mut s = Near::new();
    let mut flat = |_: f64, _: f64| 0.0;
    s.stand([0.0, 0.85, 0.0], 1.0, 0.0, &mut flat);
    let before = s.at("foot_L");
    // A small correction moves the body 6 cm; the planted feet stay where they were.
    s.stand([0.06, 0.85, 0.0], 0.1, 0.0, &mut flat);
    let after = s.at("foot_L");
    assert!((after[0] - before[0]).hypot(after[2] - before[2]) < 0.01, "{after:?} from {before:?}");
}

#[test]
fn a_crouched_stride_swings_its_low_foot_through_smoothly_rather_than_held_in_steps() {
    let mut s = Near::new();
    let mut flat = |_: f64, _: f64| 0.0;
    // Crouched, walking ahead (-z) at the crouch's speed: its foot swings forward a few centimetres off
    // the ground, low enough to pass for planted by its height alone.
    let speed = f64::from(shared::consts::CROUCH_SPEED);
    let (mut z, mut was, mut worst, mut held) = (0.0, None, 0.0f64, 0);
    for frame in 0..180 {
        z -= speed / 60.0;
        let seen = Seen { position: [0.0, 0.85, z], vz: -speed, grounded: true, crouching: true, ..Seen::default() };
        s.frame(&seen, true, Some(&mut flat));
        let foot = s.at("foot_L");
        if frame >= 60 {
            let step = was.map_or(0.0, |w: V3| (foot[0] - w[0]).hypot(foot[2] - w[2]));
            worst = worst.max(step);
            held += usize::from(step < 0.002);
        }
        was = Some(foot);
    }
    // The swing peaks at about three times the body's step a frame, never a hop to catch up; and standing still
    // while down, for about half of each stride.
    assert!(worst < 4.0 * speed / 60.0, "the foot jumped {worst} m in a frame");
    assert!(held > 40, "held still for {held} of 120 frames");
}

#[test]
fn the_layer_lets_go_of_the_feet_at_once_when_the_body_is_moved_a_long_way() {
    let mut s = Near::new();
    let mut flat = |_: f64, _: f64| 0.0;
    s.stand([0.0, 0.85, 0.0], 1.0, 0.0, &mut flat);
    // A respawn or a big correction: the feet go with the body, not back to where they stood.
    s.stand([5.0, 0.85, 0.0], 1.0 / 60.0, 0.0, &mut flat);
    let (foot, hips) = (s.at("foot_L"), s.at("hips"));
    assert!((foot[0] - hips[0]).hypot(foot[2] - hips[2]) < 0.5, "{foot:?} under {hips:?}");
}

#[test]
fn the_layer_keeps_the_left_hand_on_an_aimed_rifles_grip_as_it_aims_up_and_flinches() {
    let mut s = Near::new();
    let mut flat = |_: f64, _: f64| 0.0;
    s.figure.set_held(&s.table, ITEM_AK5);
    s.figure.set_aiming(true);
    s.stand([0.0, 0.85, 0.0], 1.0, 0.7, &mut flat);
    assert!(distance(s.at("hand_L"), s.at("grip")) < 0.005);
    s.figure.flinch(LIMB_ARM_L, 0.0, 40.0);
    s.stand([0.0, 0.85, 0.0], 0.05, 0.7, &mut flat);
    assert!(distance(s.at("hand_L"), s.at("grip")) < 0.005);
    // Without the arm the hand is not laid on the gun.
    s.figure.set_limbs(LIMB_ARM_L);
    s.stand([0.0, 0.85, 0.0], 0.2, 0.7, &mut flat);
    assert!(distance(s.at("hand_L"), s.at("grip")) > 0.01);
}

#[test]
fn the_layer_drives_the_gun_and_the_right_hand_on_it_back_along_the_barrel_as_it_kicks() {
    let mut s = Near::new();
    let mut flat = |_: f64, _: f64| 0.0;
    s.figure.set_held(&s.table, ITEM_SNIPER);
    s.figure.set_aiming(true);
    s.stand([0.0, 0.85, 0.0], 1.0, 0.0, &mut flat);
    s.figure.fire();
    let seen = Seen { position: [0.0, 0.85, 0.0], grounded: true, ..Seen::default() };
    assert!(s.figure.update(&s.table, &seen, 1.0 / 60.0) && s.figure.update(&s.table, &seen, 1.0 / 60.0));
    let [back, flip] = s.figure.news.kick;
    assert!(back > 0.01 && flip > 0.01, "{back} m back, {flip} rad up");
    let square = s.figure.squared();
    mix_gait(&s.rig, s.above, &mut s.mix, &s.figure.clips, &s.figure.ops[..square], &mut s.pose);
    // The same frame laid twice, once without the kick.
    let mut still = s.figure.news.clone();
    still.kick = [0.0; 2];
    let told = Told::of(&s.figure, true, true);
    let (mut layer, mut posing, mut pose) = (s.layer.clone(), s.posing.clone(), s.pose.clone());
    s.ik.lay(&mut layer, &mut posing, &Told { news: &still, ..told }, Some(&mut flat), &mut pose);
    let [hand, gun, muzzle] = ["hand_R", "gun", "muzzle_sniper"].map(|name| s.rig.joint(name).unwrap());
    let (held, along) = (posing.world_position(gun), normalize(sub(posing.world_position(muzzle), posing.world_position(gun))));
    let barrel = posing.world_position(muzzle)[1] - held[1];
    let in_hand = distance(posing.world_position(hand), held);
    s.ik.lay(&mut s.layer, &mut s.posing, &told, Some(&mut flat), &mut s.pose);
    let kicked = s.posing.world_position(gun);
    let moved = sub(kicked, held);
    assert!((dot(moved, along) + back).abs() < 1e-3, "{moved:?} along {along:?}, {back} m back");
    assert!(length(sub(moved, [along[0] * -back, along[1] * -back, along[2] * -back])) < 1e-3);
    assert!((distance(s.posing.world_position(hand), kicked) - in_hand).abs() < 1e-5);
    // And the muzzle tipped up about it.
    assert!(s.posing.world_position(muzzle)[1] - kicked[1] > barrel + 0.01);
}

#[test]
fn a_ground_not_known_under_the_body_fades_the_feet_out() {
    let mut s = Near::new();
    s.stand([0.0, 0.85, 0.0], 1.0, 0.0, &mut |_, _| 0.0);
    assert!(s.layer.feet().0 > 0.99);
    // Its tile not loaded: the layer goes off over under a second, the model's height a number all along.
    let lowered = s.stand([0.0, 0.85, 0.0], 0.1, 0.0, &mut |_, _| f64::NAN);
    assert!(lowered.is_finite());
    let lowered = s.stand([0.0, 0.85, 0.0], 0.8, 0.0, &mut |_, _| f64::NAN);
    assert_eq!((lowered, s.layer.feet()), (0.0, (0.0, -0.0)));
    assert!(s.pose.iter().all(|local| local.rotation.iter().chain(&local.translation).all(|x| x.is_finite())));
}

#[test]
fn a_ground_not_known_under_one_foot_stands_it_level_and_the_feet_fit_again_once_it_is_known() {
    // Rising 0.3 m per metre along +x, across the way it faces: the foot on +x stands higher.
    let slope = |x: f64| 0.3 * x;
    // Stood as long on ground known all along, so its clip is at the same frame.
    let mut known = Near::new();
    let fitted = known.stand([0.0, 0.85, 0.0], 4.0, 0.0, &mut |x, _| slope(x));
    let (high, low) = if known.at("foot_L")[0] > known.at("foot_R")[0] { ("foot_L", "foot_R") } else { ("foot_R", "foot_L") };
    assert!(known.at(high)[0] > 0.05 && known.at(low)[0] < 0.0, "{:?} and {:?}", known.at(high), known.at(low));

    // The higher foot's tile not loaded, the ground under the body known: the layer stays on, its
    // numbers numbers, the hips still coming down onto the lower foot.
    let mut s = Near::new();
    let lowered = s.stand([0.0, 0.85, 0.0], 3.0, 0.0, &mut |x, _| if x > 0.05 { f64::NAN } else { slope(x) });
    assert!(lowered.is_finite() && lowered < -0.01, "the model lowered by {lowered}");
    assert!(s.layer.feet().0 > 0.99);
    assert!(s.pose.iter().all(|local| local.rotation.iter().chain(&local.translation).all(|x| x.is_finite())));
    // The tile comes: the feet stand as they do on ground known all along.
    let lowered = s.stand([0.0, 0.85, 0.0], 1.0, 0.0, &mut |x, _| slope(x));
    assert!((lowered - fitted).abs() < 1e-3, "{lowered} against {fitted}");
    for name in [high, low] {
        let (got, want) = (s.at(name), known.at(name));
        assert!((0..3).all(|k| (got[k] - want[k]).abs() < 2e-3), "{name}: {got:?} against {want:?}");
    }
}

#[test]
fn without_a_ground_or_its_legs_the_feet_are_left_as_the_clips_stand_them() {
    let mut s = Near::new();
    let seen = Seen { position: [0.0, 0.85, 0.0], grounded: true, ..Seen::default() };
    for _ in 0..30 {
        assert_eq!(s.frame(&seen, true, None), 0.0);
    }
    assert_eq!(s.layer.feet().0, 0.0);
    s.stand([0.0, 0.85, 0.0], 0.5, 0.0, &mut |_, _| 0.0);
    assert!(s.layer.feet().0 > 0.9);
    s.figure.set_limbs(LIMB_LEG_R);
    s.stand([0.0, 0.85, 0.0], 1.0 / 60.0, 0.0, &mut |_, _| 0.0);
    assert_eq!(s.layer.feet().0, 0.0);
}

#[test]
fn far_from_the_camera_the_layer_lays_only_the_ops_as_the_gaits_own_mix_does() {
    let mut s = Near::new();
    s.figure.set_held(&s.table, ITEM_AK5);
    s.figure.set_aiming(true);
    let seen = Seen { position: [0.0, 0.85, 0.0], yaw: 0.4, vz: -2.0, grounded: true, pitch: 0.3, ..Seen::default() };
    let mut flat = |_: f64, _: f64| 0.0;
    for _ in 0..40 {
        assert_eq!(s.frame(&seen, false, Some(&mut flat)), 0.0);
    }
    let mut whole = Vec::new();
    mix_gait(&s.rig, s.above, &mut s.mix, &s.figure.clips, &s.figure.ops, &mut whole);
    for (j, (a, b)) in s.pose.iter().zip(&whole).enumerate() {
        let apart = a.translation.iter().zip(&b.translation).chain(a.rotation.iter().zip(&b.rotation)).chain(a.scale.iter().zip(&b.scale)).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(apart < 1e-5, "{} apart by {apart}", s.rig.joints[j].name);
    }
    assert!(!s.layer.easing() && s.layer.feet().0 == 0.0);
}

#[test]
fn the_inertia_is_forgotten_on_coming_near_and_eases_a_pose_that_jumps_near_the_camera() {
    let mut s = Near::new();
    let mut flat = |_: f64, _: f64| 0.0;
    s.stand([0.0, 0.85, 0.0], 0.5, 0.0, &mut flat);
    // Far off, a crouch snaps in: coming near, it is not eased from the pose drawn before.
    let crouched = Seen { position: [0.0, 0.85, 0.0], grounded: true, crouching: true, ..Seen::default() };
    for _ in 0..30 {
        s.frame(&crouched, false, Some(&mut flat));
    }
    s.frame(&crouched, true, Some(&mut flat));
    assert!(!s.layer.easing());
    // Near, the zombie's climb out of the grave snapped in is eased.
    s.figure.set_zombie(true);
    s.figure.set_grave_rise(true);
    s.frame(&crouched, true, Some(&mut flat));
    s.frame(&crouched, true, Some(&mut flat));
    assert!(s.layer.easing());
}

/// How far the barrel of the gun whose muzzle is joint `muzzle` is off a look `pitch` up along -z, radians.
fn off_the_look(s: &mut Near, muzzle: &str, pitch: f64) -> f64 {
    let m = s.posing.world(s.rig.joint(muzzle).unwrap());
    let barrel = normalize([-f64::from(m[4]), -f64::from(m[5]), -f64::from(m[6])]);
    dot(barrel, [0.0, pitch.sin(), -pitch.cos()]).clamp(-1.0, 1.0).acos()
}

#[test]
fn a_gun_held_ready_before_its_own_eyes_lies_along_the_look_with_the_left_hand_on_it() {
    let mut flat = |_: f64, _: f64| 0.0;
    for (item, muzzle) in [
        (ITEM_AK5, "muzzle_ak5"),
        (ITEM_SNIPER, "muzzle_sniper"),
        (ITEM_K98, "muzzle_k98"),
        (ITEM_SHOTGUN, "muzzle_shotgun"),
        (ITEM_AT_RIFLE, "muzzle_at_rifle"),
        (ITEM_REVOLVER, "muzzle_revolver"),
    ] {
        for pitch in [0.0, 0.5, -0.5] {
            let mut s = Near::new();
            s.figure.set_held(&s.table, item);
            // Seen from behind it is carried at the hip as the clips have it.
            s.stand([0.0, 0.85, 0.0], 1.0, pitch, &mut flat);
            assert_eq!(s.figure.news.level, 0.0);
            // Part of the way up to the eye, the clips' blend alone points it well off to the right.
            s.figure.eyes_inside = true;
            s.stand([0.0, 0.85, 0.0], 1.0, pitch, &mut flat);
            assert!(off_the_look(&mut s, muzzle, pitch) < 0.002, "{muzzle} at {pitch}: {} rad off", off_the_look(&mut s, muzzle, pitch));
            let unlevelled = News { level: 0.0, ..s.figure.news.clone() };
            let (mut layer, mut posing, mut pose) = (s.layer.clone(), s.posing.clone(), s.pose.clone());
            let square = s.figure.squared();
            mix_gait(&s.rig, s.above, &mut s.mix, &s.figure.clips, &s.figure.ops[..square], &mut pose);
            s.ik.lay(&mut layer, &mut posing, &Told { news: &unlevelled, ..Told::of(&s.figure, true, true) }, Some(&mut flat), &mut pose);
            std::mem::swap(&mut s.posing, &mut posing);
            assert!(off_the_look(&mut s, muzzle, pitch) > 0.15, "{muzzle} at {pitch}");
            std::mem::swap(&mut s.posing, &mut posing);
            assert!(distance(s.at("hand_L"), s.at("grip")) < 0.005, "{muzzle} at {pitch}");
            // A reload turns the gun over in the hands: it is not held to the look through it.
            s.figure.reload_on(true, Some(0.5));
            s.stand([0.0, 0.85, 0.0], 0.1, pitch, &mut flat);
            assert_eq!(s.figure.news.level, 0.0);
        }
    }
}

#[test]
fn an_elbow_never_jumps_as_a_gun_is_raised_and_lowered() {
    let mut flat = |_: f64, _: f64| 0.0;
    for (item, mesh) in WEAPONS {
        for pitch in [-0.7, 0.0, 0.7] {
            let mut s = Near::new();
            s.figure.set_held(&s.table, item);
            s.stand([0.0, 0.85, 0.0], 0.5, pitch, &mut flat);
            let mut last = [s.at("forearm_L"), s.at("forearm_R")];
            for frame in 0..60 {
                s.figure.set_aiming(frame < 30);
                s.stand([0.0, 0.85, 0.0], 1.0 / 60.0, pitch, &mut flat);
                let elbows = [s.at("forearm_L"), s.at("forearm_R")];
                // The hands themselves go some 5 cm a frame.
                for (was, is) in last.into_iter().zip(elbows) {
                    assert!(distance(was, is) < 0.15, "{mesh}, looking {pitch}: {:.0} cm in frame {frame}", distance(was, is) * 100.0);
                }
                last = elbows;
            }
        }
    }
}

#[test]
fn a_rifle_is_aimed_with_the_elbow_down_out_of_the_crosshair_and_the_wrist_unbroken() {
    let mut flat = |_: f64, _: f64| 0.0;
    let centre = [0.0, 0.85, 0.0];
    for (item, mesh) in [(ITEM_AK5, "ak5"), (ITEM_SNIPER, "sniper"), (ITEM_K98, "k98"), (ITEM_SHOTGUN, "shotgun"), (ITEM_AT_RIFLE, "at_rifle")] {
        for pitch in [-0.7_f64, 0.0, 0.7] {
            let mut s = Near::new();
            s.figure.set_held(&s.table, item);
            s.figure.set_aiming(true);
            s.stand(centre, 1.0, pitch, &mut flat);
            // The crosshair's line runs through this point beside the head, along the look.
            let beside = add(centre, [f64::from(ON_FOOT_SHOULDER), f64::from(ON_FOOT_HEIGHT), 0.0]);
            let (elbow, wrist) = (s.at("forearm_R"), s.at("hand_R"));
            let under = -dot(sub(elbow, beside), [0.0, pitch.cos(), pitch.sin()]);
            assert!(under > 0.15, "{mesh}, looking {pitch}: the elbow is {:.0} cm under the crosshair", under * 100.0);
            let hand = s.rig.joint("hand_R").unwrap();
            let fingers = rotate([0.0, 1.0, 0.0], s.posing.world_rotation(hand));
            let bend = dot(normalize(sub(wrist, elbow)), fingers).acos();
            assert!(bend < WRIST_BEND + 0.05, "{mesh}, looking {pitch}: the wrist bends {bend:.2} rad");
        }
    }
}
