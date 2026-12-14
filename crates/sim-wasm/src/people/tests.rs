use super::*;
use client_core::figure::gait::Figures;

fn people() -> People {
    let path = format!("{}/../../client/public/models/player.glb", env!("CARGO_MANIFEST_DIR"));
    People::new(&std::fs::read(path).unwrap(), 4).unwrap()
}

/// What is seen of a soldier standing at (x, 0.85, z) on foot, moving at `vz`, for a frame of `dt`.
fn on_foot(people: &mut People, x: f64, z: f64, vz: f64, dt: f64) {
    people.seen.fill(0.0);
    people.seen[seen::AT..seen::AT + 3].copy_from_slice(&[x, 0.85, z]);
    people.seen[seen::VZ] = vz;
    people.seen[seen::GROUNDED] = 1.0;
    people.seen[SEEN_DT] = dt;
}

#[test]
fn a_far_soldier_is_posed_and_placed_in_the_slot_it_is_drawn_in() {
    let mut people = people();
    let joints = people.joints();
    assert_eq!(joints, 48);
    let head = people.joint("head");
    assert!(head >= 0 && people.joint("no such joint") == -1);
    // Soldier 2, its head gone, posed far off and drawn in slot 1 at (0, 0, 3).
    people.add(2, 5);
    people.tell(2, Tell::Decapitate, 0.0, 0.0, 0.0, 0.0);
    on_foot(&mut people, 0.0, 3.0, 0.0, 1.0 / 60.0);
    assert!(people.update(2, false, false));
    let place = [2.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 3.0, 1.0];
    people.places[PLACED..2 * PLACED].copy_from_slice(&place);
    assert_eq!(people.frame(2), 2);
    // The head's matrix squashes everything to next to nothing.
    let at = (joints + head as usize) * 16;
    assert!(people.out[at..at + 3].iter().all(|x| x.abs() < 1e-2));
    assert!(people.out[joints * 16..2 * joints * 16].iter().any(|&x| x != 0.0));
    assert!(people.out[..joints * 16].iter().all(|&x| x == 0.0), "slot 0 is nobody's");
    let mut locals = vec![0.0; joints * LOCAL];
    assert!(people.locals_of(2, &mut locals));
    assert!(locals[head as usize * LOCAL + 7..head as usize * LOCAL + 10].iter().all(|&s| s < 1e-2));
    people.forget(2, false);
    assert!(!people.locals_of(2, &mut locals));
}

#[test]
fn a_soldier_walking_is_posed_as_its_gait_poses_it_on_its_bones_and_with_the_far_crowd() {
    let mut people = people();
    let joints = people.joints();
    // The same soldier twice: key 0 drawn on its bones, key 1 with the far crowd.
    let path = format!("{}/../../client/public/models/player.glb", env!("CARGO_MANIFEST_DIR"));
    let mut figures = Figures::new(&Rig::from_glb(&std::fs::read(path).unwrap()).unwrap());
    people.add(0, 7);
    people.add(1, 7);
    people.tell(0, Tell::Aiming, 1.0, 0.0, 0.0, 0.0);
    people.tell(1, Tell::Aiming, 1.0, 0.0, 0.0, 0.0);
    figures.figure(7).set_aiming(true);
    let mut steps = 0;
    for frame in 0..180 {
        for key in [1, 0] {
            on_foot(&mut people, 0.0, -0.025 * f64::from(frame), -1.5, 1.0 / 60.0);
            assert!(people.update(key, key == 0, false));
            steps += people.news[news::STEPS] as usize;
        }
        let seen = Seen { position: [0.0, 0.85, -0.025 * f64::from(frame)], vz: -1.5, grounded: true, ..Seen::default() };
        let (table, figure) = figures.with(7);
        assert!(figure.update(table, &seen, 1.0 / 60.0));
    }
    assert!(steps >= 4, "each came down on both feet: {steps}");
    // The ops after the squared trunk, as the gait gives them.
    let figure = figures.figure(7);
    let square = figure.ops.iter().take_while(|op| matches!(op, Op::Square { .. })).count();
    assert_eq!(square, 1, "aimed, the trunk is squared");
    assert_eq!(people.news[news::OPS] as usize, figure.ops.len() - 1);
    assert_eq!(&people.ops[..far::OP], &op_numbers(&figure.ops[1]));
    // With the far crowd: the whole pose, which the bones' pose and its ops make.
    let mut far = vec![0.0; joints * LOCAL];
    assert!(people.locals_of(1, &mut far));
    let mut whole = Vec::new();
    people.poses.mix_gait(&figure.clips, &figure.ops, &mut whole);
    for (j, local) in whole.iter().enumerate() {
        let at = j * LOCAL;
        let numbers: Vec<f32> = local.translation.iter().chain(&local.rotation).chain(&local.scale).copied().collect();
        assert!(numbers.iter().zip(&far[at..at + LOCAL]).all(|(a, b)| (a - b).abs() < 1e-6), "joint {j}");
    }
    // On its bones, not near the camera: the same pose, the ops laid on after the squared trunk.
    assert!(far.iter().zip(&people.locals).all(|(a, b)| (a - b).abs() < 1e-5));
    // Where it stands and how it is turned.
    assert_eq!(people.news[news::OFFSET..news::OFFSET + 3], figure.news.offset);
    assert_eq!(people.news[news::ORIENTATION..news::ORIENTATION + 4], figure.news.orientation);
    assert!(people.news[news::RAISED] > 0.95);
}

#[test]
fn words_come_back_as_news_and_answers() {
    let mut people = people();
    people.add(3, 1);
    // A rifle shows from the start; a revolver's swap shows the revolver.
    assert_eq!(people.news[news::SHOWN], 1.0, "the news is of it as it starts");
    people.tell(3, Tell::Held, f64::from(shared::items::ITEM_REVOLVER), 0.0, 0.0, 0.0);
    assert_eq!(people.news[news::SHOWN], 1.0);
    // The first word of limbs is not news; the next one's new limb is.
    assert_eq!(people.tell(3, Tell::Limbs, 1.0, 0.0, 0.0, 0.0), 0.0);
    assert_eq!(people.tell(3, Tell::Limbs, 5.0, 0.0, 0.0, 0.0), 4.0);
    // An old hit's first word is not news; a new count is.
    assert_eq!(people.tell(3, Tell::Struck, 2.0, 0.0, 10.0, 0.0), 0.0);
    assert_eq!(people.tell(3, Tell::Struck, 3.0, 0.0, 10.0, 0.0), 1.0);
    assert_eq!(people.tell(3, Tell::Struck, f64::NAN, 0.0, 0.0, 0.0), 0.0);
    // A reload runs on by itself and is heard.
    people.tell(3, Tell::ReloadOn, 1.0, f64::NAN, 0.0, 0.0);
    assert_eq!(people.news[news::RELOAD], 0.0);
    let mut heard = 0;
    for _ in 0..240 {
        on_foot(&mut people, 0.0, 0.0, 0.0, 1.0 / 60.0);
        people.update(3, true, false);
        heard += people.news[news::HANDLINGS] as usize;
    }
    assert!(people.news[news::RELOAD] > 0.9);
    assert!(heard >= 2, "{heard}");
    people.tell(3, Tell::ReloadOn, 0.0, f64::NAN, 0.0, 0.0);
    assert_eq!(people.news[news::RELOAD], -1.0);
    // Gone, it tells nothing.
    people.forget(3, true);
    assert_eq!(people.tell(3, Tell::Limbs, 15.0, 0.0, 0.0, 0.0), 0.0);
    assert!(!people.update(3, true, false));
}

#[test]
fn the_browser_reads_the_news_where_it_is_written() {
    // people.ts names where each number of the news and of what is seen is, which it writes and reads
    // by those names: the same places as here.
    let ts = include_str!("../../../../client/src/render/people.ts");
    let value = |name: &str| -> usize {
        let line = ts.lines().find(|line| line.contains(&format!("const {name} = "))).unwrap_or_else(|| panic!("{name} in people.ts"));
        line.split('=').nth(1).unwrap().trim().parse().unwrap_or_else(|_| panic!("{line}"))
    };
    let expected = [
        ("NEWS_OFFSET", news::OFFSET),
        ("NEWS_ORIENTATION", news::ORIENTATION),
        ("NEWS_RAISED", news::RAISED),
        ("NEWS_READY", news::READY),
        ("NEWS_SHOWN", news::SHOWN),
        ("NEWS_PACK_Y", news::PACK_Y),
        ("NEWS_PARCEL_Z", news::PARCEL_Z),
        ("NEWS_ARMS_ONLY", news::ARMS_ONLY),
        ("NEWS_HERRING", news::HERRING),
        ("NEWS_SKI_RISE", news::SKI_RISE),
        ("NEWS_CROUCH", news::CROUCH),
        ("NEWS_PHASE", news::PHASE),
        ("NEWS_POLES", news::POLES),
        ("NEWS_RELOAD", news::RELOAD),
        ("NEWS_RISING", news::RISING),
        ("NEWS_DT", news::DT),
        ("NEWS_OPS", news::OPS),
        ("NEWS_STEPS", news::STEPS),
        ("NEWS_HANDLINGS", news::HANDLINGS),
        ("NEWS_LOWERED", news::LOWERED),
        ("NEWS_STEP", news::STEP),
        ("NEWS_HANDLING", news::HANDLING),
        ("NEWS_HELD", news::HELD),
        ("NEWS_BONES", news::BONES),
        ("NEWS_DOLL_AT", news::DOLL_AT),
        ("NEWS_DOLL_TURN", news::DOLL_TURN),
        ("NEWS_DOLL_PELVIS", news::DOLL_PELVIS),
        ("NEWS_LEN", news::LEN),
        ("APE_KEY", APE as usize),
        ("SEEN", SEEN),
        ("SEEN_DT", SEEN_DT),
        ("SEEN_SEATED", seen::SEATED),
        ("SEEN_AT", seen::AT),
        ("SEEN_YAW", seen::YAW),
        ("SEEN_VX", seen::VX),
        ("SEEN_VZ", seen::VZ),
        ("SEEN_VY", seen::VY),
        ("SEEN_GROUNDED", seen::GROUNDED),
        ("SEEN_PITCH", seen::PITCH),
        ("SEEN_CROUCHING", seen::CROUCHING),
        ("SEEN_SLIDING", seen::SLIDING),
        ("SEEN_PRONE", seen::PRONE),
        ("SEEN_CHUTE", seen::CHUTE),
        ("SEEN_SKIP", seen::SKIP),
        ("SEEN_HEAD", seen::HEAD),
        ("SEEN_ROTATION", seen::ROTATION),
        ("SEEN_SEAT_YAW", seen::SEAT_YAW),
        ("SEEN_SEAT_PITCH", seen::SEAT_PITCH),
        ("SEEN_STANDING", seen::STANDING),
        ("SEEN_SEAT_SKIP", seen::SEAT_SKIP),
        ("SEEN_DOOR", seen::DOOR),
        ("SEEN_DOOR_STEP", seen::DOOR_STEP),
        ("SEEN_DOOR_SIDE", seen::DOOR_SIDE),
        ("SEEN_DOOR_SPOT", seen::DOOR_SPOT),
        ("BONE_OPS", MOST_OPS),
    ];
    for (name, at) in expected {
        assert_eq!(value(name), at, "{name}");
    }
    // The gun's sounds by their codes, in `Handling`'s order.
    let names = ts.lines().find(|line| line.contains("const HANDLINGS")).expect("HANDLINGS in people.ts");
    use client_core::figure::gait::Handling::*;
    for (code, handling) in [MagOut, MagIn, Rack, Release, Shell, Pump, CylinderOut, CylinderIn].into_iter().enumerate() {
        assert_eq!(handling as usize, code);
        assert!(names.contains(&format!("'{}'", handling.name())), "{}", handling.name());
    }
    let order: Vec<&str> = names.split('\'').skip(1).step_by(2).collect();
    assert_eq!(order, ["mag_out", "mag_in", "rack", "release", "shell", "pump", "cylinder_out", "cylinder_in"]);
}

#[test]
fn a_soldier_near_the_camera_is_laid_here_its_feet_stood_on_the_slope_and_one_further_off_is_not() {
    let mut people = people();
    let joints = people.joints();
    // Rising 0.3 m a metre along +x, across the way it faces.
    people.set_ground_with(Some(Box::new(|x, _| 0.3 * x)));
    people.add(0, 1);
    people.add(1, 1);
    for _ in 0..60 {
        on_foot(&mut people, 0.0, 0.0, 0.0, 1.0 / 60.0);
        assert!(people.update(0, true, true));
    }
    let lowered = people.news[news::LOWERED];
    let near = people.locals.clone();
    assert!(lowered < -0.01, "the hips come down onto the lower foot: {lowered}");
    for _ in 0..60 {
        on_foot(&mut people, 0.0, 0.0, 0.0, 1.0 / 60.0);
        assert!(people.update(1, true, false));
    }
    assert_eq!(people.news[news::LOWERED], 0.0, "further off the feet are left as the clips stand them");
    let turned = |name: &str| {
        let at = people.joint(name) as usize * LOCAL;
        (3..7).map(|i| (near[at + i] - people.locals[at + i]).abs()).fold(0.0f32, f32::max)
    };
    let most = ["thigh_L", "shin_L", "thigh_R", "shin_R"].map(turned);
    assert!(most.iter().any(|&d| d > 1e-3), "the near one's legs are fitted: {most:?}");
    assert_eq!(people.locals.len(), joints * LOCAL);
    // Without a ground, nothing is known of it: the feet are let go.
    people.set_ground_with(None);
    on_foot(&mut people, 0.0, 0.0, 0.0, 1.0 / 60.0);
    assert!(people.update(0, true, true));
    assert_eq!(people.news[news::LOWERED], 0.0);
    // Let go of, and gone.
    people.unlayer(0);
    people.forget(0, true);
    people.unlayer(0);
    assert!(!people.update(0, true, true));
}
