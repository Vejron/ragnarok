use super::*;
use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2, FRAC_PI_8};

fn near(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-4)
}

/// A turn of `angle` radians about +z.
fn about_z(angle: f32) -> [f32; 4] {
    [0.0, 0.0, (angle / 2.0).sin(), (angle / 2.0).cos()]
}

/// How far `q` turns about +z, radians.
fn angle_of(q: [f32; 4]) -> f32 {
    2.0 * q[2].atan2(q[3])
}

/// An arm of two bones, each a metre long along +y, the second on the end of the first, with a
/// clip that bends the elbow a quarter turn about +z over a second, one that holds nothing, and one
/// that lifts the upper arm a quarter turn about +z and leaves the elbow alone.
fn arm() -> Rig {
    let bone = |name: &str, parent, y: f32| Joint {
        name: name.into(),
        parent,
        rest: Local { translation: [0.0, if parent.is_some() { 1.0 } else { 0.0 }, 0.0], ..Local::REST },
        inverse_bind: [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -y, 0.0, 0.0, 1.0, 0.0],
    };
    let bend = Keys { times: vec![0.0, 1.0], values: vec![[0.0, 0.0, 0.0, 1.0], [0.0, 0.0, FRAC_1_SQRT_2, FRAC_1_SQRT_2]], step: false };
    let clip = Clip { name: "bend".into(), duration: 1.0, tracks: vec![Track::default(), Track { rotation: Some(bend), ..Track::default() }] };
    let still = Clip { name: "still".into(), duration: 1.0, tracks: vec![Track::default(), Track::default()] };
    let up = Keys { times: vec![0.0], values: vec![about_z(FRAC_PI_2)], step: false };
    let lift = Clip { name: "lift".into(), duration: 1.0, tracks: vec![Track { rotation: Some(up), ..Track::default() }, Track::default()] };
    Rig::new(vec![bone("upper", None, 0.0), bone("fore", Some(0), 1.0)], IDENTITY, vec![clip, still, lift])
}

#[test]
fn a_rig_at_rest_leaves_every_vertex_where_it_was_bound() {
    let rig = arm();
    let mut palette = Vec::new();
    rig.skin(&Mix::default().pose(&rig), &mut palette);
    for matrix in &palette {
        assert!(near(apply(matrix, [0.3, 1.7, -0.2]), [0.3, 1.7, -0.2]), "{matrix:?}");
    }
}

#[test]
fn a_bent_elbow_swings_the_hand_about_it_and_leaves_the_upper_arm() {
    let rig = arm();
    let mut mix = Mix::default();
    mix.add(rig.clip("bend").unwrap(), 1.0, 1.0);
    let mut palette = Vec::new();
    rig.skin(&mix.pose(&rig), &mut palette);
    // The hand, two metres up the straight arm, is now a metre out to -x from the elbow.
    assert!(near(apply(&palette[1], [0.0, 2.0, 0.0]), [-1.0, 1.0, 0.0]), "{:?}", apply(&palette[1], [0.0, 2.0, 0.0]));
    assert!(near(apply(&palette[0], [0.0, 0.5, 0.0]), [0.0, 0.5, 0.0]));
}

#[test]
fn two_clips_mixed_evenly_meet_half_way() {
    let rig = arm();
    let mut mix = Mix::default();
    mix.add(rig.clip("bend").unwrap(), 1.0, 0.5);
    mix.add(rig.clip("still").unwrap(), 0.0, 0.5);
    let mut palette = Vec::new();
    rig.skin(&mix.pose(&rig), &mut palette);
    // An eighth of a turn: the hand is up and out by the same.
    let hand = apply(&palette[1], [0.0, 2.0, 0.0]);
    assert!(near(hand, [-FRAC_1_SQRT_2, 1.0 + FRAC_1_SQRT_2, 0.0]), "{hand:?}");
}

#[test]
fn a_clip_counts_only_on_the_joints_it_moves() {
    // Bending the elbow and lifting the upper arm, each at a whole weight: neither pulls the joint
    // the other moves back toward its rest, as the browser's animator mixes them.
    let rig = arm();
    let mut mix = Mix::default();
    mix.add(rig.clip("bend").unwrap(), 1.0, 1.0);
    mix.add(rig.clip("lift").unwrap(), 0.0, 1.0);
    let pose = mix.pose(&rig);
    assert!((angle_of(pose[0].rotation) - FRAC_PI_2).abs() < 1e-5, "{:?}", pose[0]);
    assert!((angle_of(pose[1].rotation) - FRAC_PI_2).abs() < 1e-5, "{:?}", pose[1]);
}

#[test]
fn a_clip_weighing_less_than_one_is_topped_up_with_the_rest() {
    let rig = arm();
    let mut mix = Mix::default();
    mix.add(rig.clip("bend").unwrap(), 1.0, 0.5);
    let pose = mix.pose(&rig);
    assert!((angle_of(pose[1].rotation) - FRAC_PI_2 / 2.0).abs() < 1e-5, "{:?}", pose[1]);
    // Over one, the weights are a mean.
    mix.clear();
    mix.add(rig.clip("bend").unwrap(), 1.0, 1.5);
    mix.add(rig.clip("bend").unwrap(), 0.0, 1.5);
    assert!((angle_of(mix.pose(&rig)[1].rotation) - FRAC_PI_2 / 2.0).abs() < 1e-5);
}

#[test]
fn a_turn_between_two_keys_runs_along_the_sphere_at_an_even_pace() {
    let keys = Keys { times: vec![0.0, 1.0], values: vec![about_z(0.0), about_z(FRAC_PI_2)], step: false };
    // A quarter of the way in time is a quarter of the way round; straight between the two keys it
    // would be some 1.3 degrees past it.
    let turn = keys.at(0.25).unwrap();
    assert!((angle_of(turn) - FRAC_PI_8).abs() < 1e-6, "{}", angle_of(turn).to_degrees());
    assert!((dot(&turn, &turn) - 1.0).abs() < 1e-6);
    // Keys on opposite sides of the sphere go the short way round between them.
    let flipped = Keys { times: vec![0.0, 1.0], values: vec![about_z(0.0), about_z(FRAC_PI_2).map(|c| -c)], step: false };
    let turn = flipped.at(0.5).unwrap();
    assert!((angle_of(turn) - FRAC_PI_2 / 2.0).abs() < 1e-6, "{}", angle_of(turn).to_degrees());
}

#[test]
fn a_clip_is_held_at_its_ends_and_runs_straight_between_its_keys() {
    let keys = Keys { times: vec![1.0, 2.0], values: vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0]], step: false };
    assert_eq!(keys.at(0.0), Some([0.0, 0.0, 0.0]));
    assert_eq!(keys.at(1.5), Some([1.0, 0.0, 0.0]));
    assert_eq!(keys.at(9.0), Some([2.0, 0.0, 0.0]));
    let held = Keys { step: true, ..keys };
    assert_eq!(held.at(1.9), Some([0.0, 0.0, 0.0]));
    assert_eq!(Keys::<3>::default().at(0.5), None);
}

#[test]
fn the_skin_as_columns_is_the_skin_as_rows_with_its_last_row_put_back() {
    let rig = arm();
    let mut mix = Mix::default();
    mix.add(rig.clip("bend").unwrap(), 0.7, 0.8);
    mix.add(rig.clip("lift").unwrap(), 0.0, 0.3);
    let pose = mix.pose(&rig);
    let mut rows = Vec::new();
    rig.skin(&pose, &mut rows);
    let mut world = Vec::new();
    rig.placed_into(&pose, &mut world);
    let mut columns = vec![f32::NAN; rig.joints.len() * 16];
    rig.skin_columns(&world, &mut columns);
    for (rows, columns) in rows.iter().zip(columns.chunks_exact(16)) {
        for column in 0..4 {
            for row in 0..3 {
                assert_eq!(columns[column * 4 + row], rows[row * 4 + column]);
            }
            assert_eq!(columns[column * 4 + 3], if column == 3 { 1.0 } else { 0.0 });
        }
    }
}

#[test]
fn posing_again_reuses_what_the_pose_is_written_into() {
    let rig = arm();
    let mut mix = Mix::default();
    let mut pose = Vec::new();
    mix.add(rig.clip("bend").unwrap(), 0.5, 1.0);
    mix.pose_into(&rig, &mut pose);
    let (at, room) = (pose.as_ptr(), pose.capacity());
    mix.clear();
    mix.add(rig.clip("lift").unwrap(), 0.0, 1.0);
    mix.pose_into(&rig, &mut pose);
    assert_eq!((pose.as_ptr(), pose.capacity()), (at, room));
    assert!((angle_of(pose[0].rotation) - FRAC_PI_2).abs() < 1e-5 && pose[1] == rig.joints[1].rest);
}

/// A stream of numbers in 0..1 that is the same every run, as `animator.spec.ts`'s.
fn random(mut seed: u32) -> impl FnMut() -> f32 {
    move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (f64::from(seed) / 4_294_967_296.0) as f32
    }
}

/// The bones of `animator.spec.ts`'s rig, in a chain.
const BONES: [&str; 4] = ["hips", "spine", "head", "arm"];

/// `animator.spec.ts`'s rig: `BONES` in a chain, each a little off its parent, with `count` clips of
/// three keys, each turning and moving some of the bones, turns on either side of the sphere.
fn chain(count: usize, next: &mut impl FnMut() -> f32) -> Rig {
    let joints = (0..BONES.len())
        .map(|i| Joint {
            name: BONES[i].into(),
            parent: i.checked_sub(1),
            rest: Local { translation: [0.1 * i as f32, 0.2, -0.05 * i as f32], rotation: [0.0, (0.1 * i as f32).sin(), 0.0, (0.1 * i as f32).cos()], scale: [1.0; 3] },
            inverse_bind: IDENTITY,
        })
        .collect();
    let times = vec![0.0, 0.5, 1.0];
    let clips = (0..count)
        .map(|c| {
            let tracks = BONES
                .iter()
                .map(|_| {
                    if next() < 0.25 {
                        return Track::default();
                    }
                    let values = (0..3).map(|_| normalised(std::array::from_fn(|_| next() - 0.5))).collect();
                    let rotation = Some(Keys { times: times.clone(), values, step: false });
                    let translation = (next() < 0.5).then(|| Keys { times: times.clone(), values: (0..3).map(|_| std::array::from_fn(|_| next() - 0.5)).collect(), step: false });
                    Track { translation, rotation, scale: None }
                })
                .collect();
            Clip { name: format!("clip{c}"), duration: 1.0, tracks }
        })
        .collect();
    Rig::new(joints, IDENTITY, clips)
}

/// The pose worked out a property at a time from every clip's track in order, as
/// `animator.spec.ts`'s `expected` does: the rule the mix is held to.
fn expected(rig: &Rig, playing: &[(usize, f32, f32)]) -> Vec<Local> {
    let mut pose: Vec<Local> = rig.joints.iter().map(|joint| joint.rest).collect();
    for (joint, local) in pose.iter_mut().enumerate() {
        let (mut turn, mut turns) = ([0.0f32; 4], 0.0f32);
        let (mut moved, mut moves) = ([0.0f32; 3], 0.0f32);
        for &(clip, time, weight) in playing {
            let track = &rig.clips[clip].tracks[joint];
            if let Some(mut sample) = track.rotation.as_ref().and_then(|keys| keys.at(time)) {
                if turns > 0.0 && dot(&turn, &sample) < 0.0 {
                    sample = sample.map(|c| -c);
                }
                (0..4).for_each(|k| turn[k] += sample[k] * weight);
                turns += weight;
            }
            if let Some(sample) = track.translation.as_ref().and_then(|keys| keys.at(time)) {
                (0..3).for_each(|k| moved[k] += sample[k] * weight);
                moves += weight;
            }
        }
        if turns > 0.0 {
            if turns < 1.0 {
                let rest = local.rotation;
                let sign = if dot(&turn, &rest) < 0.0 { -1.0 } else { 1.0 };
                (0..4).for_each(|k| turn[k] += rest[k] * (1.0 - turns) * sign);
            }
            local.rotation = normalised(turn);
        }
        if moves > 0.0 {
            if moves < 1.0 {
                (0..3).for_each(|k| moved[k] += local.translation[k] * (1.0 - moves));
                moves = 1.0;
            }
            local.translation = moved.map(|c| c / moves);
        }
    }
    pose
}

#[test]
fn the_pose_is_the_weighted_mix_of_the_clips_that_play_whatever_the_others_hold() {
    let mut next = random(11);
    let rig = chain(40, &mut next);
    let mut mix = Mix::default();
    for round in 0..50 {
        // A handful playing, at weights that sum to one, to less, or to nothing at all; the rest
        // hold a time and are not mixed in.
        let share = if round % 5 == 0 {
            0.0
        } else if round % 3 == 0 {
            0.6
        } else {
            1.0
        };
        let count = 1 + (next() * 4.0) as usize;
        let mut chosen: Vec<usize> = (0..count).map(|_| (next() * rig.clips.len() as f32) as usize).collect();
        chosen.sort_unstable();
        chosen.dedup();
        let mut playing = Vec::new();
        mix.clear();
        // Asked of the mix out of the clips' order, which it mixes them in all the same.
        for clip in (0..rig.clips.len()).rev() {
            let time = next();
            if chosen.contains(&clip) {
                let weight = share / chosen.len() as f32;
                playing.push((clip, time, weight));
                mix.add(clip, time, weight);
            } else {
                next();
            }
        }
        playing.reverse();
        let want = expected(&rig, &playing.iter().copied().filter(|&(_, _, weight)| weight > 0.0).collect::<Vec<_>>());
        for (got, want) in mix.pose(&rig).iter().zip(&want) {
            assert!(got.rotation.iter().zip(&want.rotation).all(|(a, b)| (a - b).abs() < 1e-6), "round {round}: {got:?} for {want:?}");
            assert!(got.translation.iter().zip(&want.translation).all(|(a, b)| (a - b).abs() < 1e-6), "round {round}: {got:?} for {want:?}");
        }
    }
}

#[test]
fn an_overlay_is_laid_over_the_mix_on_the_bones_it_drives_only_by_its_weight() {
    let still = |angle: f32| Some(Keys { times: vec![0.0, 1.0], values: vec![about_z(angle); 2], step: false });
    let mut rig = chain(0, &mut random(1));
    let legs = Clip { name: "legs".into(), duration: 1.0, tracks: vec![Track { rotation: still(0.4), ..Track::default() }, Track { rotation: still(0.2), ..Track::default() }, Track::default(), Track::default()] };
    let aim = Clip { name: "aim".into(), duration: 1.0, tracks: vec![Track::default(), Track { rotation: still(-0.6), ..Track::default() }, Track::default(), Track::default()] };
    rig = Rig::new(rig.joints, IDENTITY, vec![legs, aim]);
    let mut mix = Mix::default();
    for (weight, spine) in [(0.0, 0.2), (0.5, -0.2), (1.0, -0.6), (3.0, -0.6)] {
        mix.clear();
        mix.over(1, 0.5, weight);
        mix.add(0, 0.5, 1.0);
        let pose = mix.pose(&rig);
        assert!((angle_of(pose[0].rotation) - 0.4).abs() < 1e-5, "{weight}");
        assert!((angle_of(pose[1].rotation) - spine).abs() < 5e-3, "{weight}: {}", angle_of(pose[1].rotation));
        // The head, which neither moves, stays at its rest.
        assert_eq!(pose[2], rig.joints[2].rest);
    }
}

#[test]
fn an_added_clip_turns_and_moves_the_mix_on_by_what_it_has_done_since_its_start() {
    let keys = |a: f32, b: f32| Some(Keys { times: vec![0.0, 1.0], values: vec![about_z(a), about_z(b)], step: false });
    let mut rig = chain(0, &mut random(1));
    let legs = Clip { name: "legs".into(), duration: 1.0, tracks: vec![Track { rotation: keys(0.4, 0.4), ..Track::default() }, Track::default(), Track::default(), Track::default()] };
    let sink = Clip {
        name: "sink".into(),
        duration: 1.0,
        tracks: vec![
            Track { rotation: keys(1.0, 1.3), translation: Some(Keys { times: vec![0.0, 1.0], values: vec![[0.0, 2.0, 0.0], [0.0, 1.8, 0.0]], step: false }), ..Track::default() },
            Track::default(),
            Track::default(),
            Track::default(),
        ],
    };
    rig = Rig::new(rig.joints, IDENTITY, vec![legs, sink]);
    let mut mix = Mix::default();
    for (time, weight, turned, lowered) in [(0.0, 1.0, 0.4, 0.0), (1.0, 1.0, 0.7, 0.2), (1.0, 0.5, 0.55, 0.1), (0.5, 3.0, 0.55, 0.1)] {
        mix.clear();
        mix.add_on(1, time, weight);
        mix.add(0, 0.5, 1.0);
        let pose = mix.pose(&rig);
        assert!((angle_of(pose[0].rotation) - turned).abs() < 1e-4, "{time} {weight}: {}", angle_of(pose[0].rotation));
        assert!((rig.joints[0].rest.translation[1] - pose[0].translation[1] - lowered).abs() < 1e-5, "{time} {weight}");
        assert_eq!(pose[1], rig.joints[1].rest);
    }
}

#[test]
fn the_soldiers_rig_is_read_from_its_file_with_a_skeleton_from_the_hips_out_and_every_clip_the_game_plays() {
    let path = format!("{}/../../client/public/models/player.glb", env!("CARGO_MANIFEST_DIR"));
    let rig = Rig::from_glb(&std::fs::read(&path).expect("the soldier")).unwrap();
    assert!(rig.joints.len() > 30 && rig.joint("head").is_some() && rig.joint("hand_R").is_some());
    assert_eq!(rig.joints[0].parent, None);
    assert!(rig.joints.iter().enumerate().all(|(at, joint)| joint.parent.is_none_or(|parent| parent < at)));
    for name in ["idle", "walk_fwd", "run_fwd", "free_idle", "crouch_idle", "crawl_fwd", "chute", "freefall", "swim_fwd", "sit"] {
        let clip = &rig.clips[rig.clip(name).unwrap_or_else(|| panic!("no clip {name}"))];
        assert!(clip.duration > 0.1 && clip.tracks.iter().any(|track| track.rotation.is_some()), "{name}");
    }
    assert!(Rig::from_glb(b"not a model").is_err());
}

#[test]
fn an_accessor_read_into_arrays_holds_what_its_rows_do_and_refuses_another_width() {
    let path = format!("{}/../../client/public/models/player.glb", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).expect("the soldier");
    let glb = glb::Glb::read(&bytes).unwrap();
    let accessors = glb.json["accessors"].as_array().unwrap().len();
    let mut read = [0; 3];
    for index in 0..accessors {
        let index = serde_json::Value::from(index);
        let rows = glb.rows(&index).unwrap();
        // Floats and integers both: the keys, the joints a vertex follows, the indices.
        match rows.first().map_or(0, Vec::len) {
            1 => assert!(glb.values::<1>(&index).unwrap().iter().zip(&rows).all(|(value, row)| value[..] == row[..])),
            3 => assert!(glb.values::<3>(&index).unwrap().iter().zip(&rows).all(|(value, row)| value[..] == row[..])),
            4 => assert!(glb.values::<4>(&index).unwrap().iter().zip(&rows).all(|(value, row)| value[..] == row[..])),
            _ => continue,
        }
        read[rows[0].len() / 2] += 1;
        assert!(glb.values::<2>(&index).is_err());
    }
    assert!(read.iter().all(|&count| count > 0), "{read:?}");
}
