use super::far::{self, FarPoses};
use super::gait::Drawn;
use super::turns;
use shared::consts::{CROUCH_DROP, KNEEL_DROP};
use rig::{Affine, Local, Mix, Rig, apply, mul};
use std::f32::consts::FRAC_PI_2;

fn soldier() -> Rig {
    let path = format!("{}/../../client/public/models/player.glb", env!("CARGO_MANIFEST_DIR"));
    Rig::from_glb(&std::fs::read(path).expect("the soldier's model")).expect("the soldier's rig")
}

fn near(a: &[f32], b: &[f32], by: f32) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < by)
}

/// The turn part of `m`, a unit vector `v` taken through it.
fn turned(m: &Affine, v: [f32; 3]) -> [f32; 3] {
    let o = apply(m, [0.0; 3]);
    let p = apply(m, v);
    std::array::from_fn(|k| p[k] - o[k])
}

#[test]
fn a_turn_about_the_models_up_turns_the_bone_about_it_wherever_its_parents_point() {
    let rig = soldier();
    let chest = rig.joint("chest").unwrap();
    let mut mix = Mix::default();
    mix.add(rig.clip("walk_fwd").unwrap(), 0.3, 1.0);
    let mut locals = mix.pose(&rig);
    let before = rig.placed(&locals)[chest];
    turns::turn(&rig, turns::turn_of(&rig.base), &mut locals, chest, [0.0, 1.0, 0.0], FRAC_PI_2);
    let after = rig.placed(&locals)[chest];
    // Whatever pointed along the bone's own axes now points a quarter turn further round the model's y.
    for axis in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] {
        let [x, y, z] = turned(&before, axis);
        assert!(near(&turned(&after, axis), &[z, y, -x], 1e-5), "{axis:?}");
    }
    // It stays where it was, turned about its own joint.
    assert!(near(&apply(&after, [0.0; 3]), &apply(&before, [0.0; 3]), 1e-6));
}

#[test]
fn a_squared_trunk_stands_over_the_hips_as_at_rest_whatever_the_legs_turn_them_by() {
    let rig = soldier();
    let (hips, pelvis) = (rig.joint("hips").unwrap(), rig.joint("pelvis").unwrap());
    let mut mix = Mix::default();
    mix.add(rig.clip("crouch_fwd").unwrap(), 0.4, 1.0);
    let mut locals = mix.pose(&rig);
    turns::square(&rig, &mut locals, hips, pelvis, 1.0);
    let at_rest: Vec<Local> = rig.joints.iter().map(|joint| joint.rest).collect();
    let (posed, rest) = (rig.placed(&locals), rig.placed(&at_rest));
    // The hips' turn and the pelvis's together are the rest's: the trunk points as it does at rest,
    // the root's turn apart.
    let trunk = |world: &[Affine]| {
        let root = world[rig.joints[hips].parent.unwrap()];
        let inverse_root: Affine = [root[0], root[4], root[8], 0.0, root[1], root[5], root[9], 0.0, root[2], root[6], root[10], 0.0];
        mul(&inverse_root, &world[pelvis])
    };
    for axis in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] {
        assert!(near(&turned(&trunk(&posed), axis), &turned(&trunk(&rest), axis), 1e-4), "{axis:?}");
    }
    // Half way, it is between the two.
    let mut half = mix.pose(&rig);
    turns::square(&rig, &mut half, hips, pelvis, 0.5);
    assert!(half[pelvis].rotation != locals[pelvis].rotation && half[pelvis].rotation != mix.pose(&rig)[pelvis].rotation);
}

#[test]
fn a_crouch_is_drawn_as_low_as_the_server_has_the_body_a_round_meets() {
    let rig = soldier();
    let at_rest: Vec<Local> = rig.joints.iter().map(|joint| joint.rest).collect();
    let rest = rig.placed(&at_rest);
    for (clip, drop) in [("crouch_idle", KNEEL_DROP), ("pistol_crouch_idle", KNEEL_DROP), ("crouch_fwd", CROUCH_DROP), ("crouch_left", CROUCH_DROP)] {
        for joint in ["chest", "head"].map(|name| rig.joint(name).unwrap()) {
            let lower = [0.0, 0.15, 0.3, 0.45].map(|time| {
                let mut mix = Mix::default();
                mix.add(rig.clip(clip).unwrap(), time, 1.0);
                apply(&rest[joint], [0.0; 3])[1] - apply(&rig.placed(&mix.pose(&rig))[joint], [0.0; 3])[1]
            });
            let mean = lower.iter().sum::<f32>() / 4.0;
            assert!((mean - drop).abs() < 0.04, "{clip}: {} is drawn {mean} m lower, not {drop}", rig.joints[joint].name);
        }
    }
}

#[test]
fn a_far_soldiers_gait_poses_it_as_its_clips_and_ops_would_and_places_it_in_the_world() {
    let rig = soldier();
    let walk = rig.clip("walk_fwd").unwrap();
    let run = rig.clip("run_fwd").unwrap();
    let aim = rig.clip("aim").unwrap();
    let [hips, pelvis, chest, head, stump] = ["hips", "pelvis", "chest", "head", "stump_chest"].map(|name| rig.joint(name).unwrap());
    let clips = [
        Drawn { clip: walk, time: 0.31, weight: 0.7, layer: Layer::Base },
        Drawn { clip: run, time: 0.12, weight: 0.3, layer: Layer::Base },
        Drawn { clip: aim, time: 0.5, weight: 0.8, layer: Layer::Over },
    ];
    let ops = [
        Op::Square { hips, pelvis, share: 0.8 },
        Op::Turn { joint: chest, axis: 1, angle: 0.4 },
        Op::Turn { joint: chest, axis: 0, angle: -0.2 },
        Op::Scale { joint: head, scale: [0.001; 3] },
        Op::Place { joint: stump, at: [0.0, 0.1, 0.0] },
    ];
    let mut poses = FarPoses::new(rig.clone());
    poses.pose_gait(3, &clips, &ops);
    // A key past the most kept is no soldier's.
    poses.pose_gait(far::MOST, &clips, &ops);

    // The same by hand.
    let mut mix = Mix::default();
    mix.add(walk, 0.31, 0.7);
    mix.add(run, 0.12, 0.3);
    mix.over(aim, 0.5, 0.8);
    let mut locals = mix.pose(&rig);
    let above = turns::turn_of(&rig.base);
    turns::square(&rig, &mut locals, hips, pelvis, 0.8);
    turns::turn(&rig, above, &mut locals, chest, [0.0, 1.0, 0.0], 0.4);
    turns::turn(&rig, above, &mut locals, chest, [1.0, 0.0, 0.0], -0.2);
    locals[head].scale = [0.001; 3];
    locals[stump].translation = [0.0, 0.1, 0.0];
    assert_eq!(poses.locals(3).unwrap(), locals.as_slice());
    assert!(poses.locals(7).is_none());
    // The same pose for a soldier on its own bones, with nothing kept.
    let mut own = Vec::new();
    poses.mix_gait(&clips, &ops, &mut own);
    assert_eq!(own, locals);

    let joints = rig.joints.len();
    let mut skin = vec![0.0; joints * 16];
    rig.skin_columns(&rig.placed(&locals), &mut skin);
    // Slot 0 is someone else's, written by the browser; slot 1 is this soldier, 5 m along x and turned
    // half round y.
    let model = [-1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 5.0, 0.0, 0.0, 1.0];
    let mut places = vec![-1.0; far::PLACED];
    places.push(3.0);
    places.extend(model);
    let mut out = vec![7.0; 2 * joints * 16];
    poses.place(&places, 2, &mut out);
    assert!(out[..joints * 16].iter().all(|&x| x == 7.0), "the browser's slot is left alone");
    for b in 0..joints {
        let s = &skin[b * 16..b * 16 + 16];
        let o = &out[(joints + b) * 16..(joints + b + 1) * 16];
        // Each column turned half round y and, the last, moved 5 m along x.
        let expected: Vec<f32> = (0..4).flat_map(|c| [-s[c * 4] + if c == 3 { 5.0 } else { 0.0 }, s[c * 4 + 1], -s[c * 4 + 2], s[c * 4 + 3]]).collect();
        assert!(near(o, &expected, 1e-5), "joint {b}: {o:?} against {expected:?}");
    }

    // Forgotten, it is not placed, and not given a pose to copy back.
    poses.forget(3);
    let mut again = vec![7.0; 2 * joints * 16];
    poses.place(&places, 2, &mut again);
    assert!(again.iter().all(|&x| x == 7.0));
    assert!(poses.locals(3).is_none());
}

#[test]
fn a_soldier_given_its_skin_is_placed_by_it_until_it_is_posed_again() {
    let rig = soldier();
    let joints = rig.joints.len();
    let mut poses = FarPoses::new(rig.clone());
    // Every joint moved a metre up.
    let up: Vec<f32> = (0..joints).flat_map(|_| [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 1.0]).collect();
    poses.set_skin(9, &up);
    assert!(poses.locals(9).is_none(), "a skin is not a pose");
    let mut places = vec![9.0];
    places.extend([1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 2.0, 1.0]);
    let mut out = vec![0.0; joints * 16];
    poses.place(&places, 1, &mut out);
    assert!(near(&out[12..16], &[0.0, 1.0, 2.0, 1.0], 1e-6));
    poses.pose_gait(9, &[], &[]);
    poses.place(&places, 1, &mut out);
    let rest: Vec<Local> = rig.joints.iter().map(|joint| joint.rest).collect();
    let mut skin = vec![0.0; joints * 16];
    rig.skin_columns(&rig.placed(&rest), &mut skin);
    assert!(near(&out[12..16], &[skin[12], skin[13], skin[14] + 2.0, 1.0], 1e-5));
}

// The gait (`gait`), held to the browser's `Character` it is the port of, and to what
// character.spec.ts asks of it.

use super::gait::{Door, Figure, Handling, Op, Seat, Seen, Table, way_and_warp};
use rig::Layer;
use shared::items::*;
use shared::protocol::{LIMB_ARM_R, LIMB_LEG_L, PART_HEAD};

/// The pose of `clips` (`[clip, time, weight, over]`) and `ops` after them, as the far crowd poses it.
fn posed(rig: &Rig, clips: &[(usize, f32, f32, Layer)], ops: &[Op]) -> Vec<Local> {
    let mut mix = Mix::default();
    for &(clip, time, weight, layer) in clips {
        mix.layer(clip, time, weight, layer);
    }
    let mut locals = mix.pose(rig);
    let above = turns::turn_of(&rig.base);
    for op in ops {
        match *op {
            Op::Turn { joint, axis, angle } => {
                let mut along = [0.0; 3];
                along[usize::from(axis)] = 1.0;
                turns::turn(rig, above, &mut locals, joint, along, angle as f32);
            }
            Op::Square { hips, pelvis, share } => turns::square(rig, &mut locals, hips, pelvis, share as f32),
            Op::Scale { joint, scale } => turns::scale(&mut locals, joint, scale.map(|x| x as f32)),
            Op::Place { joint, at } => turns::place(&mut locals, joint, at.map(|x| x as f32)),
        }
    }
    locals
}

/// The angle between two turns, radians, either sign of each, from the chord between them on the
/// sphere: the arccosine of their dot product reads a millionth's rounding as a thousandth of a radian.
fn angle_between(a: [f32; 4], b: [f32; 4]) -> f64 {
    angle_apart(a.map(f64::from), b.map(f64::from))
}

/// `angle_between` in doubles.
fn angle_apart(a: [f64; 4], b: [f64; 4]) -> f64 {
    let length = |a: [f64; 4]| a.iter().map(|x| x * x).sum::<f64>().sqrt();
    let (la, lb) = (length(a), length(b));
    let chord = |sign: f64| length(std::array::from_fn(|k| a[k] / la - sign * b[k] / lb));
    4.0 * (chord(1.0).min(chord(-1.0)) / 2.0).min(1.0).asin()
}

/// How far apart two poses are: the furthest a joint is moved, metres, turned, radians, and scaled.
fn apart(a: &[Local], b: &[Local]) -> (f64, f64, f64, usize) {
    let mut worst = (0.0f64, 0.0f64, 0.0f64, 0);
    for (joint, (a, b)) in a.iter().zip(b).enumerate() {
        let moved = (0..3).map(|i| f64::from((a.translation[i] - b.translation[i]).abs())).fold(0.0, f64::max);
        let turned = angle_between(a.rotation, b.rotation);
        let scaled = (0..3).map(|i| f64::from((a.scale[i] - b.scale[i]).abs())).fold(0.0, f64::max);
        if moved > worst.0 || turned > worst.1 || scaled > worst.2 {
            worst = (worst.0.max(moved), worst.1.max(turned), worst.2.max(scaled), joint);
        }
    }
    worst
}

// What character.spec.ts asks of the browser's gait, asked of this one.

/// A soldier on its own: its rig, the gait's table of it, and the gait of one figure.
struct Soldier {
    rig: Rig,
    table: Table,
    figure: Figure,
}

impl Soldier {
    fn new() -> Self {
        let rig = soldier();
        let table = Table::new(&rig);
        let figure = Figure::new(&table, 1);
        Self { rig, table, figure }
    }

    /// How much clip `name` counts in the blend.
    fn weight(&self, name: &str) -> f64 {
        self.figure.weight(self.rig.clip(name).unwrap_or_else(|| panic!("no clip {name}")))
    }

    /// What every clip in the blend counts for together.
    fn total(&self) -> f64 {
        (0..self.rig.clips.len()).map(|clip| self.figure.weight(clip)).sum()
    }

    /// Goes on as `seen` says for `seconds`, a frame a sixtieth, and the steps it takes.
    fn go(&mut self, seen: Seen, seconds: f64) -> Vec<f64> {
        let mut steps = Vec::new();
        let mut t = 0.0;
        while t < seconds {
            self.figure.update(&self.table, &seen, 1.0 / 60.0);
            steps.extend(self.figure.take_steps());
            t += 1.0 / 60.0;
        }
        steps
    }

    /// Moves along the ground at (`vx`, `vz`), m/s, facing `yaw`, for `seconds`, as the spec's `run`.
    fn run(&mut self, yaw: f64, vx: f64, vz: f64, seconds: f64) -> Vec<f64> {
        self.go(afoot(yaw, vx, vz), seconds)
    }

    /// Sits for `seconds` as `seat` says.
    fn sit(&mut self, seat: &Seat, seconds: f64) {
        let mut t = 0.0;
        while t < seconds {
            self.figure.seat(&self.table, seat, 1.0 / 60.0);
            t += 1.0 / 60.0;
        }
    }

    /// Where the legs face, the game's yaw (0 faces -z, a turn to the right lowers it), from the turn
    /// the model is given, which faces +z.
    fn legs(&self) -> f64 {
        let [x, y, z, w] = self.figure.news.orientation;
        let ahead = [2.0 * (x * z + w * y), 1.0 - 2.0 * (x * x + y * y)];
        (-ahead[0]).atan2(-ahead[1])
    }

    /// The last scale the gait gives the joint named `name` this frame.
    fn scaled(&self, name: &str) -> [f64; 3] {
        let joint = self.rig.joint(name).unwrap();
        self.figure
            .ops
            .iter()
            .rev()
            .find_map(|op| match *op {
                Op::Scale { joint: j, scale } if j == joint => Some(scale),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{name} is not scaled"))
    }

    /// The pose this frame, mixed and turned.
    fn pose(&self) -> Vec<Local> {
        let clips: Vec<(usize, f32, f32, Layer)> = self.figure.clips.iter().map(|c| (c.clip, c.time as f32, c.weight as f32, c.layer)).collect();
        posed(&self.rig, &clips, &self.figure.ops)
    }
}

/// Standing on the ground, its capsule's centre 0.85 m up, facing `yaw` and moving at (`vx`, `vz`).
fn afoot(yaw: f64, vx: f64, vz: f64) -> Seen {
    Seen { position: [0.0, 0.85, 0.0], yaw, vx, vz, grounded: true, ..Seen::default() }
}

/// Sitting upright in a seat whose head point is `head`, looking `yaw` round from the vehicle's nose.
fn seated(head: [f64; 3], yaw: f64, door: Option<Door>) -> Seat {
    Seat { head, rotation: [0.0, 0.0, 0.0, 1.0], yaw, pitch: 0.0, standing: false, door, skip: false }
}

#[test]
fn the_gait_blends_into_the_stance_of_what_it_holds_and_keeps_the_weights_summing_to_one() {
    let mut s = Soldier::new();
    s.run(0.0, 0.0, 0.0, 1.0);
    assert!(s.weight("idle") > 0.9);
    s.figure.set_held(&s.table, ITEM_REVOLVER);
    s.run(0.0, 0.0, 0.0, 1.0);
    assert!(s.weight("pistol_idle") > 0.9);
    s.run(0.0, 0.0, -3.0, 1.0);
    assert!(s.weight("pistol_walk_fwd") > 0.9);
    s.figure.set_held(&s.table, ITEM_GRENADE);
    s.run(0.0, 0.0, -7.5, 1.0);
    assert!(s.weight("hold_run_fwd") > 0.9);
    assert!((s.total() - 1.0).abs() < 1e-5, "{}", s.total());
}

#[test]
fn the_gait_keeps_the_blend_weights_summing_to_one() {
    let mut s = Soldier::new();
    for i in 0..120 {
        let i = f64::from(i);
        let seen = Seen { grounded: i % 40.0 <= 30.0, ..afoot(i * 0.05, (i * 0.2).sin() * 6.0, (i * 0.13).cos() * 6.0) };
        s.figure.update(&s.table, &seen, 1.0 / 60.0);
        assert!((s.total() - 1.0).abs() < 1e-5, "frame {i}: {}", s.total());
    }
}

#[test]
fn the_gait_plays_the_strafe_clip_for_sideways_movement_and_the_walk_clip_for_forward_movement() {
    let mut s = Soldier::new();
    for (yaw, vx, vz, clip) in [
        (0.0, 1.5, 0.0, "walk_right"),
        (0.0, -1.5, 0.0, "walk_left"),
        (0.0, 0.0, -3.0, "walk_fwd"),
        (0.0, 0.0, 3.0, "walk_back"),
        // Turning the body turns what counts as forward.
        (FRAC_PI_2_64, -3.0, 0.0, "walk_fwd"),
        (0.0, 0.0, -7.5, "run_fwd"),
        (0.0, 0.0, 0.0, "idle"),
    ] {
        s.run(yaw, vx, vz, 1.0);
        assert!(s.weight(clip) > 0.9, "{clip} at {}", s.weight(clip));
    }
}

/// A quarter turn, radians, in doubles as the gait works in.
const FRAC_PI_2_64: f64 = std::f64::consts::FRAC_PI_2;

/// Going at `speed` m/s `angle` radians right of where it looks, which is -z.
fn going(s: &mut Soldier, angle: f64, speed: f64, seconds: f64) {
    s.run(0.0, speed * angle.sin(), -speed * angle.cos(), seconds);
}

#[test]
fn the_gait_steps_in_the_way_nearest_where_it_goes_and_turns_the_legs_by_what_is_left() {
    let mut s = Soldier::new();
    s.figure.set_held(&s.table, ITEM_AK5);
    // Straight along one of its eight ways, the legs face the look.
    for (angle, clip) in [(FRAC_PI_2_64, "walk_right"), (3.0 * std::f64::consts::FRAC_PI_4, "walk_back_right"), (-std::f64::consts::FRAC_PI_4, "walk_fwd_left")] {
        going(&mut s, angle, 4.0, 1.0);
        assert!(s.weight(clip) > 0.9, "{clip} at {}", s.weight(clip));
        assert!(s.legs().abs() < 0.02, "{clip}: {}", s.legs());
    }
    // Between two, the nearer steps, and the legs turn the rest of the way.
    going(&mut s, 0.0, 4.0, 1.0);
    going(&mut s, 0.35, 4.0, 1.0);
    assert!(s.weight("walk_fwd") > 0.9);
    assert!((s.legs() + 0.35).abs() < 0.02, "{}", s.legs());
    going(&mut s, 0.55, 4.0, 1.0);
    assert!(s.weight("walk_fwd_right") > 0.9);
    assert!((s.legs() - (std::f64::consts::FRAC_PI_4 - 0.55)).abs() < 0.02, "{}", s.legs());
    // Sprinting and crouching step the same ways.
    going(&mut s, -FRAC_PI_2_64, 7.5, 1.0);
    assert!(s.weight("run_left") > 0.9);
    s.go(Seen { crouching: true, ..afoot(0.0, 2.0 * 0.7, 2.0 * 0.7) }, 1.0);
    assert!(s.weight("crouch_back_right") > 0.9);
}

#[test]
fn the_gait_keeps_its_clip_through_a_wobble_on_a_direction_boundary() {
    let mut s = Soldier::new();
    let half = std::f64::consts::FRAC_PI_8;
    going(&mut s, half - 0.05, 4.0, 1.0);
    assert!(s.weight("walk_fwd") > 0.9);
    for i in 0..60 {
        going(&mut s, half + if i % 2 == 0 { 0.06 } else { -0.06 }, 4.0, 0.05);
    }
    assert!(s.weight("walk_fwd") > 0.9, "{}", s.weight("walk_fwd"));
    going(&mut s, half + 0.3, 4.0, 1.0);
    assert!(s.weight("walk_fwd_right") > 0.9);
}

#[test]
fn the_legs_turn_to_the_nearest_way_a_gait_has_a_clip_for() {
    let only_ahead_and_back = [true, false, false, false, true, false, false, false];
    let (way, warp) = way_and_warp(only_ahead_and_back, 0.0, 4.0, None);
    assert_eq!(way, 0);
    assert!((warp - FRAC_PI_2_64).abs() < 1e-9);
    let (way, warp) = way_and_warp(only_ahead_and_back, -1.0, 4.0, None);
    assert_eq!(way, 4);
    assert!((warp + (std::f64::consts::PI - 4.0f64.atan2(-1.0))).abs() < 1e-9, "{warp}");
    let every = [true; 8];
    assert_eq!(way_and_warp(every, -3.0, -3.0, None).0, 5);
    assert_eq!(way_and_warp([false; 8], 1.0, 0.0, None), (0, 0.0));
}

#[test]
fn the_gait_switches_clips_at_once_near_the_camera_and_asks_for_them_to_be_eased() {
    for near in [true, false] {
        let mut s = Soldier::new();
        s.go(Seen { near, ..afoot(0.0, 0.0, -4.0) }, 1.0);
        assert!(s.weight("walk_fwd") > 0.9);
        s.go(Seen { near, ..afoot(0.0, 4.0, 0.0) }, 1.0 / 60.0);
        assert_eq!(s.figure.news.ease, near);
        if near {
            assert!(s.weight("walk_right") > 0.99, "{}", s.weight("walk_right"));
        } else {
            assert!(s.weight("walk_right") < 0.5, "{}", s.weight("walk_right"));
        }
        s.go(Seen { near, ..afoot(0.0, 4.0, 0.0) }, 1.0 / 60.0);
        assert!(!s.figure.news.ease);
    }
}

#[test]
fn the_gait_switches_at_once_near_the_camera_on_starting_stopping_and_crouching() {
    let mut s = Soldier::new();
    let near = |seen: Seen| Seen { near: true, ..seen };
    s.go(near(afoot(0.0, 0.0, 0.0)), 1.0);
    assert!(s.weight("idle") > 0.99);
    // Starting off: walking at once.
    s.go(near(afoot(0.0, 0.0, -4.0)), 1.0 / 60.0);
    assert!(s.figure.news.ease && s.weight("walk_fwd") > 0.99, "{}", s.weight("walk_fwd"));
    // Crouching on the move: crouched at once.
    s.go(Seen { crouching: true, ..near(afoot(0.0, 0.0, -1.5)) }, 1.0 / 60.0);
    assert!(s.figure.news.ease && s.weight("crouch_fwd") > 0.99, "{}", s.weight("crouch_fwd"));
    s.go(Seen { crouching: true, ..near(afoot(0.0, 0.0, -1.5)) }, 1.0 / 60.0);
    assert!(!s.figure.news.ease);
    // Stopping: crouched still at once.
    s.go(Seen { crouching: true, ..near(afoot(0.0, 0.0, 0.0)) }, 1.0 / 60.0);
    assert!(s.figure.news.ease && s.weight("crouch_idle") > 0.99, "{}", s.weight("crouch_idle"));
}

#[test]
fn far_from_the_camera_a_switch_blends_quicker_than_a_drift() {
    let mut s = Soldier::new();
    s.go(afoot(0.0, 0.0, 0.0), 1.0);
    s.go(afoot(0.0, 0.0, -4.0), 0.1);
    assert!(!s.figure.news.ease);
    // A tenth of a second at `GAIT.switch` (25 a second) closes nine tenths of the gap; at `GAIT.blend`
    // (12) it would have closed under three quarters.
    assert!(s.weight("walk_fwd") > 0.85, "{}", s.weight("walk_fwd"));
}

#[test]
fn the_gait_stands_shambles_and_claws_as_a_zombie_and_crawls_as_a_soldier_does() {
    let mut s = Soldier::new();
    s.figure.set_held(&s.table, ITEM_NONE);
    s.figure.set_zombie(true);
    s.run(0.0, 0.0, 0.0, 1.5);
    assert!(s.weight("zombie_idle") > 0.8);
    s.run(0.0, 0.0, -1.2, 1.5);
    assert!(s.weight("zombie_walk") > 0.8);
    assert!(s.weight("free_walk_fwd") < 0.05);
    s.figure.set_clawing(true);
    s.run(0.0, 0.0, 0.0, 0.3);
    assert!(s.weight("zombie_claw") > 0.5);
    // Still said to be clawing, it does not start over: the claw plays out once, then it stands again.
    s.run(0.0, 0.0, 0.0, 1.2);
    assert!(s.weight("zombie_claw") < 0.05);
    for _ in 0..90 {
        let seen = Seen { position: [0.0, 0.3, 0.0], prone: true, ..afoot(0.0, 0.0, -1.5) };
        s.figure.update(&s.table, &seen, 1.0 / 60.0);
    }
    assert!(s.weight("free_crawl_fwd") > 0.8);
    s.figure.set_zombie(false);
    s.run(0.0, 0.0, 0.0, 1.5);
    assert!(s.weight("free_idle") > 0.8);
}

#[test]
fn the_gait_climbs_out_of_the_grave_in_one_clip_while_the_server_says_so_then_stands_as_a_zombie() {
    let mut s = Soldier::new();
    s.figure.set_held(&s.table, ITEM_NONE);
    s.figure.set_zombie(true);
    s.figure.set_grave_rise(true);
    s.run(0.0, 0.0, 0.0, 0.1);
    assert_eq!(s.weight("zombie_rise"), 1.0);
    // Still said to be rising, it does not start over, and walking does not take it out of the ground.
    s.figure.set_grave_rise(true);
    s.run(0.0, 0.0, -1.2, 2.0);
    assert_eq!(s.weight("zombie_rise"), 1.0);
    s.figure.set_grave_rise(false);
    s.run(0.0, 0.0, 0.0, 1.5);
    assert!(s.weight("zombie_idle") > 0.8);
    assert!(s.weight("zombie_rise") < 0.05);
}

#[test]
fn the_gait_treads_water_still_strokes_on_the_move_and_dives_under_the_surface() {
    let mut s = Soldier::new();
    let swim = |s: &mut Soldier, mode: u8, vx: f64, vy: f64| {
        s.figure.swim = mode;
        for _ in 0..90 {
            let seen = Seen { position: [0.0; 3], vy, ..afoot(0.0, vx, 0.0) };
            s.figure.update(&s.table, &seen, 1.0 / 60.0);
        }
    };
    swim(&mut s, 1, 0.0, 0.0);
    assert!(s.weight("swim_tread") > 0.8);
    swim(&mut s, 1, 2.0, 0.0);
    assert!(s.weight("swim_fwd") > 0.8);
    swim(&mut s, 2, 0.0, 0.0);
    assert!(s.weight("dive_idle") > 0.8);
    swim(&mut s, 2, 1.5, -1.0);
    assert!(s.weight("dive_fwd") > 0.8);
    assert!(s.weight("jump_air") < 0.05);
    swim(&mut s, 0, 0.0, 0.0);
    assert!(s.weight("idle") > 0.5);
}

#[test]
fn the_gait_lies_down_into_the_crawl_clips_and_crawls_in_them() {
    let mut s = Soldier::new();
    s.run(0.0, 0.0, 0.0, 1.0);
    let lying = |vx: f64, vz: f64| Seen { position: [0.0, 0.3, 0.0], prone: true, ..afoot(0.0, vx, vz) };
    s.go(lying(0.0, 0.0), 1.0);
    assert!(s.weight("crawl_idle") > 0.9);
    assert!(s.weight("idle") < 0.05);
    s.go(lying(0.0, -1.5), 1.0);
    assert!(s.weight("crawl_fwd") > 0.9);
    assert!(s.weight("crouch_fwd") < 0.05);
    // Getting up hands back to the standing clips.
    s.run(0.0, 0.0, 0.0, 1.0);
    assert!(s.weight("idle") > 0.9);
    assert!(s.weight("crawl_idle") < 0.05);
}

#[test]
fn the_gait_slides_along_its_heading_whatever_way_the_camera_faces() {
    let mut s = Soldier::new();
    s.go(Seen { crouching: true, sliding: true, ..afoot(0.0, 6.0, 0.0) }, 1.0);
    assert!(s.weight("slide") > 0.9);
    // The camera faces -z, but it slides towards +x: the body faces that way.
    assert!((s.legs() + FRAC_PI_2_64).abs() < 0.05, "{}", s.legs());
}

#[test]
fn the_gait_hangs_in_the_harness_under_the_canopy_falls_flat_with_it_shut_and_jumps_a_short_hop() {
    let fly = |s: &mut Soldier, vy: f64, chute: bool, seconds: f64| {
        s.go(Seen { position: [0.0, 100.0, 0.0], grounded: false, chute, vy, ..afoot(0.0, 0.0, 0.0) }, seconds);
    };
    let mut s = Soldier::new();
    fly(&mut s, -5.0, true, 1.0);
    assert!(s.weight("chute") > 0.9);
    fly(&mut s, -30.0, false, 1.0);
    assert!(s.weight("freefall") > 0.9);
    let mut hop = Soldier::new();
    fly(&mut hop, 2.0, false, 0.4);
    assert!(hop.weight("jump_air") > hop.weight("freefall"));
}

#[test]
fn the_hands_stay_on_the_toggles_as_the_body_swings_under_the_canopy_and_hands_up_are_another_clip() {
    let mut s = Soldier::new();
    let hang = |yaw: f64, vx: f64, vz: f64| Seen { position: [3.0, 60.0, -7.0], grounded: false, chute: true, vy: -5.0, ..afoot(yaw, vx, vz) };
    s.go(hang(0.0, 0.0, 0.0), 1.5);
    let mut swung: f64 = 0.0;
    for step in 0..90 {
        // Speeding up ahead while turning left.
        let (yaw, speed) = (f64::from(step) / 60.0, f64::from(step.min(60)) / 4.0);
        s.go(hang(yaw, -speed * yaw.sin(), -speed * yaw.cos()), 1e-6);
        swung = swung.max(s.figure.canopy.swing()[0].hypot(s.figure.canopy.swing()[1]));
        let placed = s.rig.placed(&s.pose());
        let shown = s.figure.canopy.shown().unwrap();
        let [out, up, ahead] = shared::consts::CHUTE_GRIP.map(f64::from);
        for (hand, side) in [("hand_L", -1.0), ("hand_R", 1.0)] {
            let wrist = apply(&placed[s.rig.joint(hand).unwrap()], [0.0; 3]).map(f64::from);
            let wrist = super::gait::rotate(wrist, s.figure.news.orientation);
            let wrist: [f64; 3] = std::array::from_fn(|k| [3.0, 60.0, -7.0][k] + s.figure.news.offset[k] + wrist[k]);
            let toggle = super::gait::rotate([side * out, up, -ahead].map(|c| c * shown.scale), shown.turn);
            let off = (0..3).map(|k| (wrist[k] - shown.at[k] - toggle[k]).powi(2)).sum::<f64>().sqrt();
            assert!(off < 0.12, "{hand} is {off} m from its toggle, {step} frames in");
        }
    }
    assert!(swung > 0.2, "it swung by {swung}");

    let mut caught = Soldier::new();
    caught.figure.set_surrendering(&caught.table, true);
    caught.go(afoot(0.0, 0.0, 0.0), 1.0);
    assert!(caught.weight("surrender") > 0.9 && caught.weight("chute") == 0.0);
}

#[test]
fn the_gait_springs_off_rises_and_falls_through_a_jump_by_its_vertical_speed() {
    let mut s = Soldier::new();
    s.figure.set_held(&s.table, ITEM_AK5);
    let jump = |s: &mut Soldier, vy: f64, seconds: f64| s.go(Seen { position: [0.0, 1.5, 0.0], grounded: false, vy, near: true, ..afoot(0.0, 0.0, 0.0) }, seconds);
    s.go(Seen { near: true, ..afoot(0.0, 0.0, 0.0) }, 0.5);
    jump(&mut s, 8.0, 0.05);
    assert!(s.weight("jump_start") > 0.9, "{}", s.weight("jump_start"));
    jump(&mut s, 3.0, 0.45);
    assert!(s.weight("jump_air") > 0.9, "{}", s.weight("jump_air"));
    jump(&mut s, -5.0, 0.2);
    assert!(s.weight("jump_fall") > 0.9, "{}", s.weight("jump_fall"));
    assert!(s.weight("jump_start") < 0.01);
}

#[test]
fn the_gait_walks_off_a_ledge_into_the_fall_without_springing() {
    let mut s = Soldier::new();
    s.go(Seen { near: true, ..afoot(0.0, 0.0, -4.0) }, 0.5);
    for vy in [0.0, -1.0, -3.0] {
        s.go(Seen { position: [0.0, 1.5, 0.0], grounded: false, vy, near: true, ..afoot(0.0, 0.0, -4.0) }, 0.1);
        assert_eq!(s.weight("jump_start"), 0.0);
    }
    assert!(s.weight("jump_fall") > 0.5, "{}", s.weight("jump_fall"));
}

#[test]
fn the_gait_twists_the_trunk_to_a_small_look_round_and_steps_round_for_a_big_one() {
    let mut s = Soldier::new();
    s.run(0.0, 0.0, 0.0, 0.5);
    // A little to the left: the trunk turns that way at once, the legs stay.
    s.run(0.5, 0.0, 0.0, 0.1);
    let body = &s.table.body;
    let trunk = [body.spine, body.chest, body.neck];
    let twisted: f64 = s
        .figure
        .ops
        .iter()
        .filter_map(|op| match *op {
            Op::Turn { joint, axis: 1, angle } if trunk.contains(&Some(joint)) => Some(angle),
            _ => None,
        })
        .sum();
    assert!(twisted > 0.3, "{twisted}");
    assert!(s.weight("idle") > 0.8);
    assert!(s.legs().abs() < 0.2, "{}", s.legs());
    // A half turn: it steps round.
    let mut stepped: f64 = 0.0;
    for _ in 0..60 {
        s.go(afoot(std::f64::consts::PI - 0.01, 0.0, 0.0), 1.0 / 60.0);
        stepped = stepped.max(s.weight("walk_left") + s.weight("walk_right"));
    }
    assert!(stepped > 0.1, "{stepped}");
    assert!(s.legs().abs() > FRAC_PI_2_64, "{}", s.legs());
}

#[test]
fn the_gait_flinches_at_a_new_hit_but_not_at_the_first_word_of_an_old_one() {
    let [mut s, mut twin] = [Soldier::new(), Soldier::new()];
    for s in [&mut s, &mut twin] {
        s.run(0.0, 0.0, 0.0, 0.5);
    }
    let apart_now = |s: &Soldier, twin: &Soldier| apart(&s.pose(), &twin.pose()).1;
    assert!(!s.figure.set_struck(Some((3.0, PART_HEAD, 30.0, 0.0))));
    for s in [&mut s, &mut twin] {
        s.run(0.0, 0.0, 0.0, 0.05);
    }
    assert!(apart_now(&s, &twin) < 1e-6, "{}", apart_now(&s, &twin));
    assert!(s.figure.set_struck(Some((4.0, PART_HEAD, 30.0, 0.0))));
    for s in [&mut s, &mut twin] {
        s.run(0.0, 0.0, 0.0, 0.08);
    }
    assert!(apart_now(&s, &twin) > 0.05, "{}", apart_now(&s, &twin));
    for s in [&mut s, &mut twin] {
        s.run(0.0, 0.0, 0.0, 1.5);
    }
    assert!(apart_now(&s, &twin) < 0.01, "{}", apart_now(&s, &twin));
}

#[test]
fn the_gait_cuts_a_lost_limb_short_to_a_stub_and_says_what_is_new() {
    let mut s = Soldier::new();
    s.figure.set_held(&s.table, ITEM_AK5);
    s.run(0.0, 0.0, 0.0, 0.1);
    assert_eq!(s.scaled("stump_thigh_L"), [0.0; 3], "no end shows on a whole body");
    assert_eq!(s.figure.set_limbs(LIMB_LEG_L), 0, "the first word is not news");
    s.run(0.0, 0.0, 0.0, 0.1);
    // Halfway down the thigh: the thigh is squashed to half its length, the shin goes, the end shows.
    let thigh = s.scaled("thigh_L");
    assert!(thigh[1] > 0.3 && thigh[1] < 0.7 && thigh[0] == 1.0, "{thigh:?}");
    assert!(s.scaled("shin_L")[0] < 0.01);
    assert_eq!(s.scaled("thigh_R")[1], 1.0);
    assert!((s.scaled("stump_thigh_L")[1] * thigh[1] - 1.0).abs() < 1e-9, "the end is its own size");
    // The right arm goes: that is new.
    assert_eq!(s.figure.set_limbs(LIMB_LEG_L | LIMB_ARM_R), LIMB_ARM_R);
    s.run(0.0, 0.0, 0.0, 0.1);
    assert!(s.scaled("upper_arm_R")[1] < 0.5, "just below the shoulder");
    assert!(s.scaled("forearm_R")[0] < 0.01);
    assert_eq!(s.figure.news.grip, 0.0, "no left hand on a gun the right has dropped");
    // Respawned whole.
    s.figure.set_dead(true);
    s.figure.set_dead(false);
    s.run(0.0, 0.0, 0.0, 1.0 / 60.0);
    assert_eq!(s.scaled("thigh_L")[1], 1.0);
    assert_eq!(s.scaled("stump_thigh_L"), [0.0; 3]);
}

#[test]
fn the_gait_puts_a_foot_down_twice_a_stride_harder_running_than_walking_and_none_standing_still() {
    let mut s = Soldier::new();
    s.run(0.0, 0.0, 0.0, 1.0);
    assert!(s.run(0.0, 0.0, 0.0, 3.0).is_empty());
    s.run(0.0, 0.0, -3.8, 1.0);
    let walking = s.run(0.0, 0.0, -3.8, 4.0);
    s.run(0.0, 0.0, -7.3, 1.0);
    let running = s.run(0.0, 0.0, -7.3, 4.0);
    assert!(walking.len() > 4);
    assert!(running.len() > walking.len());
    assert!(running.iter().copied().fold(f64::MAX, f64::min) > walking.iter().copied().fold(0.0, f64::max));
}

#[test]
fn the_gait_takes_no_steps_in_the_air_on_skis_or_swimming() {
    let mut s = Soldier::new();
    let aloft = Seen { grounded: false, ..afoot(0.0, 0.0, -5.0) };
    s.go(aloft, 1.0);
    assert!(s.go(aloft, 3.0).is_empty());
    s.figure.set_skis(&s.table, true);
    s.run(0.0, 0.0, -5.0, 1.0);
    assert!(s.run(0.0, 0.0, -5.0, 3.0).is_empty());
    s.figure.set_skis(&s.table, false);
    s.figure.swim = 1;
    s.run(0.0, 0.0, -1.5, 1.0);
    assert!(s.run(0.0, 0.0, -1.5, 3.0).is_empty());
}

/// Falls for a third of a second at 6 m/s, then lands moving at (`vx`, `vz`), and goes on `after`
/// seconds on the ground, as the spec's `fall`.
fn fall(s: &mut Soldier, vx: f64, vz: f64, after: f64) {
    s.run(0.0, vx, vz, 0.5);
    s.go(Seen { position: [0.0, 2.0, 0.0], grounded: false, vy: -6.0, ..afoot(0.0, vx, vz) }, 0.33);
    s.run(0.0, vx, vz, after);
}

#[test]
fn the_gait_lands_standing_in_the_landing_and_on_the_move_lays_it_over_the_stride() {
    let mut s = Soldier::new();
    s.figure.set_held(&s.table, ITEM_AK5);
    fall(&mut s, 0.0, 0.0, 0.2);
    assert!(s.weight("jump_land") > 0.5);
    s.run(0.0, 0.0, 0.0, 1.5);
    assert!(s.weight("jump_land") < 0.02);
    assert!(s.weight("idle") > 0.9);
    let mut moving = Soldier::new();
    moving.figure.set_held(&moving.table, ITEM_AK5);
    fall(&mut moving, 0.0, -4.0, 0.1);
    assert!(moving.weight("jump_land") < 0.05);
    let land = moving.rig.clip("jump_land").unwrap();
    let added = moving.figure.clips.iter().find(|c| c.clip == land && c.layer == Layer::Add).expect("the landing laid over the stride");
    assert!(added.weight > 0.5, "{}", added.weight);
    moving.run(0.0, 0.0, -4.0, 1.0);
    assert!(!moving.figure.clips.iter().any(|c| c.layer == Layer::Add));
}

#[test]
fn the_gait_brings_the_rifle_up_while_aim_is_held_and_keeps_the_left_hand_on_it() {
    let mut s = Soldier::new();
    s.figure.set_held(&s.table, ITEM_AK5);
    s.run(0.0, 0.0, 0.0, 1.0);
    assert!(s.figure.news.grip > 0.99, "a rifle is held in both hands, aimed or not: {}", s.figure.news.grip);
    s.figure.set_aiming(true);
    s.run(0.0, 0.0, 0.0, 0.6);
    assert!(s.figure.news.raised > 0.95);
    assert!(s.figure.news.grip > 0.99, "{}", s.figure.news.grip);
    assert!(s.figure.clips.iter().any(|c| c.layer == Layer::Over && s.rig.clips[c.clip].name == "aim" && c.weight > 0.95));
    s.figure.set_aiming(false);
    s.run(0.0, 0.0, 0.0, 0.8);
    assert!(s.figure.news.raised < 0.05);
}

#[test]
fn lying_down_aim_raises_the_rifle_the_crawl_holds_at_the_face_without_the_standing_aim() {
    let mut s = Soldier::new();
    s.figure.set_held(&s.table, ITEM_AK5);
    let lying = Seen { position: [0.0, 0.3, 0.0], prone: true, ..afoot(0.0, 0.0, 0.0) };
    s.go(lying, 1.0);
    s.figure.set_aiming(true);
    s.go(lying, 0.6);
    // The client brings the view in behind the scope as far as this says the gun is up.
    assert!(s.figure.news.raised > 0.95, "{}", s.figure.news.raised);
    assert!(s.weight("crawl_idle") > 0.9);
    assert!(!s.figure.clips.iter().any(|c| c.layer == Layer::Over && s.rig.clips[c.clip].name == "aim" && c.weight > 0.05));
    s.figure.set_aiming(false);
    s.go(lying, 0.8);
    assert!(s.figure.news.raised < 0.05);
}

#[test]
fn the_gait_kicks_the_gun_back_and_its_muzzle_up_when_it_fires_and_settles_it_within_a_quarter_of_a_second() {
    let mut s = Soldier::new();
    s.figure.set_held(&s.table, ITEM_SNIPER);
    s.run(0.0, 0.0, 0.0, 1.0);
    assert_eq!(s.figure.news.kick, [0.0; 2]);
    s.figure.fire();
    s.run(0.0, 0.0, 0.0, 0.04);
    let [back, flip] = s.figure.news.kick;
    assert!(back > 0.03 && flip > 0.05, "{back} m back, {flip} rad up");
    s.run(0.0, 0.0, 0.0, 0.25);
    let [back, flip] = s.figure.news.kick;
    assert!(back.abs() < 0.003 && flip.abs() < 0.005, "{back} m back, {flip} rad up");
}

/// Plays a reload from its start until it has got to `progress`, as the spec's `reloadTo`.
fn reload_to(s: &mut Soldier, progress: f64) {
    if s.figure.reload().is_none() {
        s.figure.reload_on(true, None);
    }
    for _ in 0..600 {
        if s.figure.reload().unwrap() >= progress {
            break;
        }
        s.run(0.0, 0.0, 0.0, 1.0 / 60.0);
    }
}

#[test]
fn the_gait_takes_the_left_hand_off_the_rifle_through_a_reload_and_swaps_the_magazine_into_it() {
    let mut s = Soldier::new();
    s.figure.set_held(&s.table, ITEM_AK5);
    s.run(0.0, 0.0, 0.0, 1.0);
    assert!(s.figure.news.mag_in_gun && !s.figure.news.mag_loose);
    reload_to(&mut s, 0.5);
    // Between the pouch and the gun, a new magazine in the left hand and none in the gun.
    assert!(!s.figure.news.mag_in_gun && s.figure.news.mag_loose);
    assert!(s.figure.clips.iter().any(|c| c.layer == Layer::Over && s.rig.clips[c.clip].name == "reload" && c.weight > 0.9));
    reload_to(&mut s, 0.8);
    assert!(s.figure.news.mag_in_gun && !s.figure.news.mag_loose);
    s.figure.reload_on(false, None);
    s.figure.set_aiming(true);
    s.run(0.0, 0.0, 0.0, 0.5);
    assert!(s.figure.news.grip > 0.99, "{}", s.figure.news.grip);
}

#[test]
fn the_gait_is_heard_working_the_gun_through_a_reload() {
    let mut s = Soldier::new();
    s.figure.set_held(&s.table, ITEM_AK5);
    s.figure.reload_on(true, None);
    let mut heard = Vec::new();
    for _ in 0..200 {
        s.run(0.0, 0.0, 0.0, 1.0 / 60.0);
        heard.extend(s.figure.take_handlings().into_iter().map(Handling::name));
    }
    assert_eq!(heard, ["mag_out", "mag_in", "rack", "release"]);
}

#[test]
fn each_gun_takes_as_long_to_reload_as_its_reload_clip_runs() {
    let rig = soldier();
    for (item, clip) in
        [(ITEM_AK5, "reload"), (ITEM_SNIPER, "reload"), (ITEM_K98, "reload"), (ITEM_AT_RIFLE, "reload"), (ITEM_SHOTGUN, "reload_shell"), (ITEM_REVOLVER, "pistol_reload")]
    {
        let seconds = f64::from(def(item).unwrap().reload_ticks) / f64::from(shared::consts::TICK_RATE);
        let duration = f64::from(rig.clips[rig.clip(clip).unwrap()].duration);
        assert!((seconds - duration).abs() < 0.005, "{clip}: {seconds} s against {duration} s");
    }
}

#[test]
fn the_gait_runs_a_reload_on_by_itself_over_the_guns_reload_time_from_when_it_began() {
    let mut s = Soldier::new();
    s.figure.set_held(&s.table, ITEM_AK5);
    s.figure.reload_on(true, None);
    s.run(0.0, 0.0, 0.0, 1.0);
    // The AK5 takes 2 s.
    assert!((s.figure.reload().unwrap() - 0.5).abs() < 0.05, "{:?}", s.figure.reload());
    s.figure.reload_on(true, Some(0.9));
    assert!((s.figure.reload().unwrap() - 0.9).abs() < 1e-5);
    s.figure.reload_on(false, None);
    assert_eq!(s.figure.reload(), None);
}

#[test]
fn the_gait_seen_from_its_own_eyes_shows_only_the_arms_on_foot_and_holds_a_gun_low_and_ready() {
    let mut s = Soldier::new();
    s.figure.set_held(&s.table, ITEM_AK5);
    s.run(0.0, 0.0, 0.0, 1.0);
    assert!(s.figure.news.raised < 0.05);
    assert!(!s.figure.news.arms_only);
    s.figure.eyes_inside = true;
    s.run(0.0, 0.0, 0.0, 1.0);
    assert!(s.figure.news.arms_only);
    assert!(s.figure.news.raised > 0.3 && s.figure.news.raised < 0.4, "{}", s.figure.news.raised);
    // Nothing with sights in hand, nothing is brought up.
    s.figure.set_held(&s.table, ITEM_BANDAGE);
    s.run(0.0, 0.0, 0.0, 1.0);
    assert!(s.figure.news.raised < 0.05);
    s.figure.eyes_inside = false;
    s.run(0.0, 0.0, 0.0, 0.1);
    assert!(!s.figure.news.arms_only);
}

#[test]
fn the_gait_sitting_seen_from_its_own_eyes_hides_only_the_head() {
    let mut s = Soldier::new();
    s.figure.eyes_inside = true;
    s.sit(&seated([0.0, 1.0, 0.0], 0.0, None), 0.2);
    assert!(!s.figure.news.arms_only);
    assert!(s.scaled("neck")[0] < 0.01);
}

#[test]
fn the_gait_sits_in_a_seat_and_climbs_out_by_its_door() {
    let mut s = Soldier::new();
    let seat = [-0.38, 1.2, 0.0];
    s.sit(&seated(seat, 0.0, None), 1.0);
    assert!(s.weight("sit") > 0.9);
    // The first frame of a climb takes the step as it is.
    let door = |step: f64| Some(Door { step, side: -1.0, spot: [-1.4, 0.0, 0.5] });
    s.sit(&seated(seat, 0.0, door(0.01)), 1.0);
    assert!((s.weight("car_out") - 1.0).abs() < 1e-3, "{}", s.weight("car_out"));
    s.sit(&seated(seat, 0.0, door(1.0)), 1.0);
    assert!((s.weight("car_out") - 1.0).abs() < 1e-3);
    // Sitting still again: the sitting clip.
    s.sit(&seated(seat, 0.0, None), 1.0);
    assert!(s.weight("sit") > 0.9);
}

#[test]
fn the_gait_on_skis_blends_the_armed_clips_with_a_gun_in_hand_and_the_poles_without() {
    let mut s = Soldier::new();
    s.figure.set_held(&s.table, ITEM_AK5);
    s.figure.set_skis(&s.table, true);
    s.run(0.0, 0.0, -6.0, 1.0);
    assert!(s.figure.news.weapon);
    assert!(s.weight("armed_glide") + s.weight("armed_skate") > 0.8);
    assert!(s.weight("ski_pole") < 0.05);
    let mut bare = Soldier::new();
    bare.figure.set_held(&bare.table, ITEM_AK5);
    bare.figure.set_skis(&bare.table, true);
    bare.figure.set_held(&bare.table, ITEM_NONE);
    bare.run(0.0, 0.0, -6.0, 1.0);
    assert!(!bare.figure.news.weapon);
    assert!(bare.weight("armed_glide") < 0.05);
}

#[test]
fn a_figure_told_to_lay_lies_in_the_crawl_and_holds_it() {
    let mut s = Soldier::new();
    s.run(0.0, 0.0, 0.0, 1.0);
    assert!(s.weight("idle") > 0.9);
    // Dead, it holds the pose it died in: its gait poses it no more.
    s.figure.set_dead(true);
    assert!(!s.figure.update(&s.table, &afoot(0.0, 0.0, 0.0), 1.0 / 60.0));
    // Told to lie down (no ragdoll was had), its next pose is the crawl's, all of it, and then it holds that.
    s.figure.lay();
    assert!(s.figure.update(&s.table, &afoot(0.0, 0.0, 0.0), 1.0 / 60.0));
    assert!(s.weight("crawl_idle") > 0.99, "{}", s.weight("crawl_idle"));
    assert!(!s.figure.update(&s.table, &afoot(0.0, 0.0, 0.0), 1.0 / 60.0));
    s.figure.lay();
    assert!(!s.figure.update(&s.table, &afoot(0.0, 0.0, 0.0), 1.0 / 60.0), "laid once");
    // Respawned, it stands again; dead again, it holds what it died in until told.
    s.figure.set_dead(false);
    s.run(0.0, 0.0, 0.0, 1.0);
    assert!(s.weight("idle") > 0.9);
    s.figure.set_dead(true);
    assert!(!s.figure.update(&s.table, &afoot(0.0, 0.0, 0.0), 1.0 / 60.0));
}

#[test]
fn a_figure_laid_where_it_stood_lies_on_the_ground_under_its_feet_and_one_laid_prone_on_the_ground_under_the_ball() {
    use shared::consts::{CAPSULE_HALF_HEIGHT, CAPSULE_RADIUS, PRONE_RADIUS};
    // Dead where it stood, the soldier's place is the middle of the standing capsule: the model goes to
    // the feet under it, as standing, and not to the prone ball's bottom, which would leave it in the air.
    let mut s = Soldier::new();
    s.figure.set_dead(true);
    assert!(s.figure.update(&s.table, &afoot(0.0, 0.0, 0.0), 1.0 / 60.0));
    let feet = -f64::from(CAPSULE_HALF_HEIGHT + CAPSULE_RADIUS);
    assert!((s.figure.news.offset[1] - feet).abs() < 1e-3, "{} against {feet}", s.figure.news.offset[1]);
    // Dead lying down, its place is the middle of the prone ball.
    let mut s = Soldier::new();
    s.figure.set_dead(true);
    assert!(s.figure.update(&s.table, &Seen { prone: true, ..afoot(0.0, 0.0, 0.0) }, 1.0 / 60.0));
    let ball = -f64::from(PRONE_RADIUS);
    assert!((s.figure.news.offset[1] - ball).abs() < 1e-3, "{} against {ball}", s.figure.news.offset[1]);
}
