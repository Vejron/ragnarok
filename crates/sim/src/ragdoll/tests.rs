use super::*;
use shared::world::{CollisionMesh, WORLD_VERSION, WorldFile};

fn flat() -> Physics {
    Physics::new(&WorldFile { version: WORLD_VERSION, half_extent: 10_000, ..Default::default() }).unwrap()
}

/// Flat ground with a 2 m tall box from (5, 0, -1) to (6, 2, 1).
fn walled() -> Physics {
    let v = |x: f32, y: f32, z: f32| [(x * 100.0) as i32, (y * 100.0) as i32, (z * 100.0) as i32];
    let vertices = vec![
        v(5.0, 0.0, -1.0), v(6.0, 0.0, -1.0), v(6.0, 0.0, 1.0), v(5.0, 0.0, 1.0),
        v(5.0, 2.0, -1.0), v(6.0, 2.0, -1.0), v(6.0, 2.0, 1.0), v(5.0, 2.0, 1.0),
    ];
    let triangles = vec![
        [0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6],
        [3, 0, 4], [3, 4, 7], [4, 5, 6], [4, 6, 7], [0, 2, 1], [0, 3, 2],
    ];
    Physics::new(&WorldFile { version: WORLD_VERSION, half_extent: 10_000, collision: CollisionMesh { vertices, triangles }, ..Default::default() }).unwrap()
}

/// A soldier standing with their feet at `(x, 0, 0)`, facing -z (their right is +x), as segments.
fn standing(x: f32) -> Vec<f32> {
    let parts: [([f32; 3], [f32; 3]); PARTS] = [
        ([-0.1, 0.95, 0.0], [0.1, 0.95, 0.0]),
        ([0.0, 1.0, 0.0], [0.0, 1.45, 0.0]),
        ([0.0, 1.5, 0.0], [0.0, 1.75, 0.0]),
        ([-0.2, 1.42, 0.0], [-0.2, 1.12, 0.0]),
        ([-0.2, 1.12, 0.0], [-0.2, 0.85, 0.0]),
        ([0.2, 1.42, 0.0], [0.2, 1.12, 0.0]),
        ([0.2, 1.12, 0.0], [0.2, 0.85, 0.0]),
        ([-0.1, 0.95, 0.0], [-0.1, 0.5, 0.0]),
        ([-0.1, 0.5, 0.0], [-0.1, 0.08, 0.0]),
        ([0.1, 0.95, 0.0], [0.1, 0.5, 0.0]),
        ([0.1, 0.5, 0.0], [0.1, 0.08, 0.0]),
    ];
    parts.iter().flat_map(|(a, b)| [a[0] + x, a[1], a[2], b[0] + x, b[1], b[2]]).collect()
}

fn run(dolls: &mut Ragdolls, physics: &Physics, seconds: f32) {
    for _ in 0..(seconds * 60.0) as u32 {
        dolls.step(physics, 1.0 / 60.0);
    }
}

fn pose_of(dolls: &Ragdolls, key: u32) -> Vec<[f32; 7]> {
    let mut out = vec![0.0; PARTS * POSE_FLOATS];
    assert!(dolls.pose(key, &mut out));
    out.chunks(POSE_FLOATS).map(|c| c.try_into().unwrap()).collect()
}

#[test]
fn its_joints_hold_together() {
    let physics = flat();
    let mut dolls = Ragdolls::new();
    let segments = standing(0.0);
    dolls.spawn(&physics, 1, &segments, [1.0, 0.0, 0.0], [12.0, 8.0, 3.0], [4.0, 2.0, -9.0], 0);
    let length = |part: usize| {
        let s = &segments[part * SEGMENT_FLOATS..];
        Vector::new(s[3] - s[0], s[4] - s[1], s[5] - s[2]).length()
    };
    for _ in 0..12 {
        run(&mut dolls, &physics, 0.25);
        let pose = pose_of(&dolls, 1);
        for part in 1..PARTS {
            let parent = PARENT[part];
            let gap = Vector::new(pose[part][0] - pose[parent][0], pose[part][1] - pose[parent][1], pose[part][2] - pose[parent][2]).length();
            // The pelvis is a crosspiece and the shoulders hang off the torso's side.
            assert!(gap < (length(part) + length(parent)) * 0.5 + 0.3, "part {part} came off its parent: {gap}");
        }
    }
}

#[test]
fn the_pelvis_is_pulled_to_where_the_soldier_is() {
    let physics = flat();
    let mut dolls = Ragdolls::new();
    dolls.spawn(&physics, 1, &standing(0.0), [1.0, 0.0, 0.0], [10.0, 4.0, 0.0], [0.0, 0.0, -5.0], 0);
    dolls.set_target(1, [3.0, 0.85, 1.0], [0.0; 2]);
    run(&mut dolls, &physics, 3.0);
    let pelvis = pose_of(&dolls, 1)[PELVIS];
    assert!((pelvis[0] - 3.0).hypot(pelvis[2] - 1.0) < 0.5, "{pelvis:?}");
}

#[test]
fn a_ragdoll_thrown_at_a_wall_stops_at_it() {
    let physics = walled();
    let mut dolls = Ragdolls::new();
    dolls.spawn(&physics, 1, &standing(3.0), [1.0, 0.0, 0.0], [20.0, 2.0, 0.0], [0.0, 0.0, -8.0], 0);
    run(&mut dolls, &physics, 2.0);
    for (part, p) in pose_of(&dolls, 1).iter().enumerate() {
        assert!(p[0] < 5.05 || p[1] > 2.0, "part {part} went into the wall: {p:?}");
    }
}

#[test]
fn lost_limbs_are_left_out_and_take_their_parents_pose() {
    let physics = flat();
    let mut dolls = Ragdolls::new();
    dolls.spawn(&physics, 1, &standing(0.0), [1.0, 0.0, 0.0], [0.0; 3], [0.0; 3], LIMB_LEG_L | LIMB_ARM_R);
    assert_eq!(dolls.dolls[&1].parts.iter().flatten().count(), PARTS - 2, "the stumps stay");
    let pose = pose_of(&dolls, 1);
    assert_eq!(pose[8], pose[7], "the left shin goes with its thigh");
    assert_eq!(pose[6], pose[5], "the right forearm with its upper arm");
    dolls.remove(1);
    assert!(dolls.is_empty());
    assert_eq!(dolls.bodies.len(), 0);
}

#[test]
fn scenery_is_brought_in_near_ragdolls_and_let_go_after() {
    let physics = walled();
    let mut dolls = Ragdolls::new();
    dolls.spawn(&physics, 1, &standing(3.0), [1.0, 0.0, 0.0], [0.0; 3], [0.0; 3], 0);
    assert!(!dolls.scenery.is_empty());
    dolls.remove(1);
    dolls.bring_scenery(&physics);
    assert!(dolls.scenery.is_empty());
    assert_eq!(dolls.colliders.len(), 0);
}

/// The angle between the lines of parts `a` and `b`, radians.
fn bend(pose: &[[f32; 7]], a: usize, b: usize) -> f32 {
    let axis = |p: &[f32; 7]| Rotation::from_xyzw(p[3], p[4], p[5], p[6]) * Vector::Y;
    axis(&pose[a]).dot(axis(&pose[b])).clamp(-1.0, 1.0).acos()
}

/// How far each part of ragdoll 1 is bent past its joint's range now, radians.
fn past_range(dolls: &Ragdolls) -> [f32; PARTS] {
    let mut past = [0.0; PARTS];
    for (_, joint) in dolls.joints.iter() {
        let part = dolls.dolls[&1].parts.iter().position(|part| *part == Some(joint.body2())).unwrap();
        let turn = |body: RigidBodyHandle, frame: Pose| *dolls.bodies[body].rotation() * frame.rotation;
        let bent = bend_of(JOINT[part], turn(joint.body1(), joint.data.local_frame1), turn(joint.body2(), joint.data.local_frame2));
        let limit = joint.data.limits(JointAxis::AngX).unwrap();
        // The shorter way round from the middle of the range.
        let off = (bent - (limit.min + limit.max) * 0.5 + PI).rem_euclid(TAU) - PI;
        past[part] = off.abs() - (limit.max - limit.min) * 0.5;
    }
    past
}

/// One crouched with a rifle at the shoulder, facing -z, twisted at the waist: every joint far from straight.
fn crouched() -> Vec<f32> {
    let parts: [([f32; 3], [f32; 3]); PARTS] = [
        ([-0.09, 0.55, 0.05], [0.09, 0.55, -0.05]),
        ([0.0, 0.6, 0.0], [0.02, 1.0, -0.2]),
        ([0.02, 1.05, -0.22], [0.02, 1.28, -0.28]),
        ([-0.16, 0.97, -0.25], [-0.2, 0.8, -0.46]),
        ([-0.2, 0.8, -0.46], [-0.02, 0.92, -0.72]),
        ([0.2, 0.97, -0.15], [0.4, 0.8, -0.2]),
        ([0.4, 0.8, -0.2], [0.14, 0.95, -0.42]),
        ([-0.09, 0.55, 0.05], [-0.25, 0.48, -0.35]),
        ([-0.25, 0.48, -0.35], [-0.2, 0.08, -0.25]),
        ([0.09, 0.55, -0.05], [0.3, 0.2, 0.1]),
        ([0.3, 0.2, 0.1], [0.25, 0.1, 0.5]),
    ];
    parts.iter().flat_map(|(a, b)| [a[0], a[1], a[2], b[0], b[1], b[2]]).collect()
}

#[test]
fn a_ragdoll_thrown_at_blast_speed_keeps_every_joint_within_its_range() {
    let physics = walled();
    for (pose, segments) in [("standing", standing(2.0)), ("crouched", crouched())] {
        let mut dolls = Ragdolls::new();
        // As hard as a blast throws anyone, into a wall, spinning.
        dolls.spawn(&physics, 1, &segments, [1.0, 0.0, 0.0], [shared::consts::KNOCK_MAX_SPEED, 9.0, 2.0], [0.3, 0.0, -3.0], 0);
        for (part, past) in past_range(&dolls).iter().enumerate() {
            assert!(*past < 0.01, "{pose}: part {part} starts {past} rad past its range");
        }
        for step in 0..180 {
            dolls.step(&physics, TICK_DT);
            for (part, past) in past_range(&dolls).iter().enumerate() {
                assert!(*past < 0.6, "{pose}: part {part} is {past} rad past its range at step {step}");
            }
        }
        for (part, past) in past_range(&dolls).iter().enumerate() {
            assert!(*past < 0.15, "{pose}: part {part} lies {past} rad past its range");
        }
    }
}

#[test]
fn an_untethered_ragdoll_comes_to_rest_and_says_so() {
    let physics = flat();
    // Now and then one goes on shivering for longer.
    let mut lie = 0;
    for n in 0..60 {
        let mut dolls = Ragdolls::new();
        dolls.spawn(&physics, 1, &standing(0.0), [1.0, 0.0, 0.0], [5.0 + n as f32 * 0.1, 4.0, 0.0], [0.0, 0.0, -5.0], 0);
        dolls.set_target(1, [0.0, 0.85, 0.0], [0.0; 2]);
        dolls.clear_target(1);
        run(&mut dolls, &physics, 0.1);
        assert!(!dolls.asleep(1), "still flying");
        lie += u32::from((0..360).any(|_| {
            dolls.step(&physics, TICK_DT);
            dolls.asleep(1)
        }));
        assert!(pose_of(&dolls, 1)[PELVIS][0] > 1.0, "where it was thrown, not pulled back");
    }
    println!("{lie} of 60 lie still");
    assert!(lie >= 50, "{lie} of 60 lie still within 6 s");
}

#[test]
fn one_lying_unconscious_is_stepped_no_more_until_struck_or_moved() {
    let physics = flat();
    let mut dolls = Ragdolls::new();
    let held = |dolls: &mut Ragdolls, x: f32, seconds: f32| {
        for _ in 0..(seconds * 60.0) as u32 {
            dolls.set_target(1, [x, 0.85, 0.0], [0.0; 2]);
            dolls.step(&physics, 1.0 / 60.0);
        }
    };
    // The capsule the server has lies about where the body fell.
    dolls.spawn(&physics, 1, &standing(0.0), [1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 0.0, -2.0], 0);
    held(&mut dolls, 0.5, 6.0);
    assert!(dolls.asleep(1), "it comes to rest though it is held where it lies");
    let lay = pose_of(&dolls, 1);
    held(&mut dolls, 0.55, 3.0);
    assert_eq!(pose_of(&dolls, 1), lay, "it does not stir, nor for the server's drift");
    // A round into it moves it, and it settles again.
    dolls.push(1, [0.0, 2.0, 4.0], None);
    held(&mut dolls, 0.5, 0.2);
    assert!(pose_of(&dolls, 1)[PELVIS][2] > lay[PELVIS][2] + 0.1, "struck, it is thrown");
    held(&mut dolls, 0.5, 6.0);
    assert!(dolls.asleep(1));
    // Dragged off by a blast, it goes along.
    held(&mut dolls, 3.0, 3.0);
    assert!((pose_of(&dolls, 1)[PELVIS][0] - 3.0).abs() < 0.5, "{:?}", pose_of(&dolls, 1)[PELVIS]);
}

#[test]
fn a_push_after_the_ragdoll_is_made_carries_it_and_one_to_the_head_snaps_it_back() {
    let physics = flat();
    let mut dolls = Ragdolls::new();
    dolls.spawn(&physics, 1, &standing(0.0), [1.0, 0.0, 0.0], [0.0; 3], [0.0; 3], 0);
    dolls.push(1, [0.0, 0.0, 5.0], Some(2));
    run(&mut dolls, &physics, 0.1);
    let pose = pose_of(&dolls, 1);
    assert!(pose[2][2] - pose[PELVIS][2] > 0.05, "the head goes first: {:?}", pose[2]);
    dolls.push(1, [6.0, 2.0, 0.0], None);
    run(&mut dolls, &physics, 1.0);
    assert!(pose_of(&dolls, 1)[PELVIS][0] > 1.0, "the whole body is carried");
}

#[test]
fn a_severed_limb_leaves_the_ragdoll_and_the_rest_holds_together() {
    let physics = flat();
    let mut dolls = Ragdolls::new();
    dolls.spawn(&physics, 1, &standing(0.0), [1.0, 0.0, 0.0], [8.0, 5.0, 0.0], [0.0, 0.0, -6.0], 0);
    run(&mut dolls, &physics, 0.2);
    let bodies = dolls.bodies.len();
    dolls.sever(1, LIMB_ARM_L);
    assert_eq!(dolls.bodies.len(), bodies - 1, "the forearm goes, the upper arm stays");
    run(&mut dolls, &physics, 2.0);
    let pose = pose_of(&dolls, 1);
    assert_eq!(pose[4], pose[3], "the lost forearm takes its upper arm's pose");
    for part in [2, 3, 5, 7, 9] {
        let gap = Vector::new(pose[part][0] - pose[PARENT[part]][0], pose[part][1] - pose[PARENT[part]][1], pose[part][2] - pose[PARENT[part]][2]).length();
        assert!(gap < 0.7, "part {part} is still on: {gap}");
    }
}

/// The cost of `DOLLS` ragdolls thrown at once, from the throw to rest: microseconds a step, over
/// the first `SECONDS`. Run it with `--release --ignored`.
#[test]
#[ignore]
fn a_crowd_of_ragdolls_step_cost() {
    const DOLLS: u32 = 20;
    const SECONDS: f32 = 3.0;
    let physics = walled();
    let mut dolls = Ragdolls::new();
    for key in 0..DOLLS {
        let x = (key % 5) as f32 * 1.5 - 4.0;
        let z = (key / 5) as f32 * 1.5 - 2.0;
        let mut segments = standing(x);
        segments.chunks_mut(3).for_each(|point| point[2] += z);
        assert!(dolls.spawn(&physics, key, &segments, [1.0, 0.0, 0.0], [9.0, 6.0, 1.0], [0.0, 2.0, -7.0], 0));
    }
    let steps = (SECONDS * 60.0) as u32;
    let start = std::time::Instant::now();
    run(&mut dolls, &physics, SECONDS);
    let each = start.elapsed().as_secs_f64() * 1e6 / f64::from(steps);
    let resting = (0..DOLLS).filter(|&key| dolls.asleep(key)).count();
    eprintln!("ragdolls: {each:.1} us a step, {resting} of {DOLLS} at rest");
}

#[test]
fn no_ragdoll_of_many_leaps_up_from_where_it_lies() {
    let physics = flat();
    for n in 0..300 {
        let (velocity, spin) = thrown(n);
        let mut dolls = Ragdolls::new();
        dolls.spawn(&physics, 1, &standing(0.0), [1.0, 0.0, 0.0], velocity, spin, 0);
        // Every other is alive, and pulled to where the server has it.
        if n % 2 == 0 {
            dolls.set_target(1, [velocity[0] * 0.35, 0.85, velocity[2] * 0.35], [0.0; 2]);
        }
        let mut speed = f32::MAX;
        for _ in 0..240 {
            dolls.step(&physics, TICK_DT);
            let now = dolls.dolls[&1].parts.iter().flatten().map(|&part| dolls.bodies[part].linvel().length()).fold(0.0, f32::max);
            assert!(now < speed + 3.0, "body {n} is flung from {speed} to {now} m/s in a step");
            speed = now;
        }
        for p in pose_of(&dolls, 1) {
            assert!(p[1] > 0.0 && p[1] < 0.8, "body {n} lies on the ground: {p:?}");
        }
    }
}

/// How body `n` of many is thrown: the way and as hard as a round, a grenade or a car does, m/s, and its spin, rad/s.
fn thrown(n: u32) -> ([f32; 3], [f32; 3]) {
    let (turn, speed) = (n as f32 * 2.4, 2.0 + (n % 10) as f32);
    let velocity = [turn.cos() * speed, 1.0 + (n % 5) as f32, turn.sin() * speed];
    (velocity, [velocity[2] * 0.25, 0.0, -velocity[0] * 0.25])
}

#[test]
fn a_body_lies_stretched_out_and_not_in_a_heap() {
    let physics = flat();
    let mut stretched = Vec::new();
    for n in 0..200 {
        let (velocity, spin) = thrown(n);
        let mut dolls = Ragdolls::new();
        dolls.spawn(&physics, 1, &standing(0.0), [1.0, 0.0, 0.0], velocity, spin, 0);
        run(&mut dolls, &physics, 4.0);
        let pose = pose_of(&dolls, 1);
        let at = |part: usize| Vector::new(pose[part][0], pose[part][1], pose[part][2]);
        // From the head to the middle of the shins, as a share of how far it is standing.
        stretched.push((at(2) - (at(8) + at(10)) * 0.5).length() / 1.335);
        let lean = (bend(&pose, TORSO, PELVIS) - std::f32::consts::FRAC_PI_2).abs();
        assert!(lean < 0.8, "body {n} is folded over one hip: {lean} rad");
    }
    stretched.sort_by(f32::total_cmp);
    println!("stretched: a tenth under {:.2}, half under {:.2}", stretched[20], stretched[100]);
    assert!(stretched[20] > 0.45 && stretched[100] > 0.7, "a tenth under {}, half under {}", stretched[20], stretched[100]);
}

#[test]
fn a_body_let_go_of_is_pulled_no_more() {
    let physics = flat();
    let mut dolls = Ragdolls::new();
    dolls.spawn(&physics, 1, &standing(0.0), [1.0, 0.0, 0.0], [0.0; 3], [0.0; 3], 0);
    dolls.set_target(1, [5.0, 0.85, 0.0], [0.0; 2]);
    run(&mut dolls, &physics, 0.1);
    dolls.clear_target(1);
    run(&mut dolls, &physics, 4.0);
    let pelvis = pose_of(&dolls, 1)[PELVIS];
    assert!(pelvis[0] < 3.0, "it died down, and still goes to where the server had it: {pelvis:?}");
    assert!(dolls.asleep(1));
}
