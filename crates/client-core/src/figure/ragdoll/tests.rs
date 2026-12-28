//! The ragdolls on `player.glb` and a flat world: who gets one and when, what is told to the physics,
//! how a body flies, lands, lies frozen and gets up, and the rules both clients settled on.
//!
//! The rules both clients keep are the tests below: one first seen dead is laid and not
//! thrown, deaths past the cap in one frame lay the newcomer, a death with no ragdoll to be had is laid,
//! a killing blow told after the fall pushes the body, and knockdowns past the cap are the nearest the
//! camera.

use super::*;
use crate::figure::gait::{Figure, Seen, Table};
use rig::Mix;
use shared::consts::{GETUP_TICKS, KNOCKDOWN_SETTLE_TICKS};
use shared::protocol::{DEATH_BLAST, DEATH_BODY, DEATH_HEAD, InputFrame, LIMB_ARM_L};
use shared::world::{WORLD_VERSION, WorldFile};
use std::collections::HashMap;

fn soldier() -> Rig {
    let path = format!("{}/../../client/public/models/player.glb", env!("CARGO_MANIFEST_DIR"));
    Rig::from_glb(&std::fs::read(path).expect("the soldier's model")).expect("the soldier's rig")
}

fn flat() -> Physics {
    Physics::new(&WorldFile { version: WORLD_VERSION, half_extent: 10_000, ..Default::default() }).unwrap()
}

/// Where the middle of a standing soldier is over their feet, metres.
fn standing_y() -> f64 {
    stand_centre()
}

const DT: f32 = 1.0 / 60.0;

/// One soldier as drawn: its gait, its last pose and where its model stood.
struct Kept {
    figure: Figure,
    locals: Vec<Local>,
    at: [f64; 3],
    turn: [f64; 4],
}

/// Soldiers on foot, posed by their gaits as the browser's `People` poses them for their own bones, and
/// laid on their ragdolls as it does.
struct Crowd {
    rig: Rig,
    table: Table,
    carriage: Carriage,
    posing: Posing,
    mix: Mix,
    above: [f32; 4],
    kept: HashMap<u32, Kept>,
}

impl Bodies for Crowd {
    fn body(&mut self, key: u32) -> Option<Body<'_>> {
        let Self { carriage, posing, kept, .. } = self;
        let kept = kept.get(&key).filter(|kept| !kept.locals.is_empty())?;
        Some(Body { carriage, posing, locals: &kept.locals, at: kept.at, turn: kept.turn })
    }
}

impl Crowd {
    fn new() -> Self {
        let rig = soldier();
        let table = Table::new(&rig);
        let carriage = Carriage::of(&rig, looks::ragdolls::HEAD_LENGTH).expect("the soldier's rig has every joint a ragdoll needs");
        let posing = crate::figure::ik::Ik::new(&rig).posing();
        let above = crate::figure::turns::turn_of(&rig.base);
        Self { rig, table, carriage, posing, mix: Mix::default(), above, kept: HashMap::new() }
    }

    /// Soldier `key` standing (or `dead`) at `at`, facing -z, moved on a frame by its gait unless a
    /// ragdoll has it; then seen by `dolls`.
    #[allow(clippy::too_many_arguments)]
    fn see(&mut self, dolls: &mut Dolls, key: u32, at: [f64; 3], down: bool, dead: bool, velocity: [f64; 3], lost: u8) {
        let held = dolls.holds(key);
        let Self { rig, table, mix, above, kept, .. } = self;
        let (rig, table, above) = (&*rig, &*table, *above);
        let kept = kept.entry(key).or_insert_with(|| Kept { figure: Figure::new(table, key), locals: Vec::new(), at: [0.0; 3], turn: [0.0, 0.0, 0.0, 1.0] });
        kept.figure.set_dead(dead);
        let seen = Seen { position: at, grounded: true, ragdolled: held, ..Seen::default() };
        if kept.figure.update(table, &seen, f64::from(DT)) {
            crate::figure::far::mix_gait(rig, above, mix, &kept.figure.clips, &kept.figure.ops, &mut kept.locals);
            let n = &kept.figure.news;
            kept.at = [at[0] + n.offset[0], at[1] + n.offset[1], at[2] + n.offset[2]];
            kept.turn = n.orientation;
        }
        dolls.see(Fallen { key, intact: true, down, dead, at, velocity, lost });
    }

    /// The ragdolls brought into line and run on a frame, what they tell the gaits told, and each
    /// figure they hold posed by them. What each key was held as.
    fn frame(&mut self, dolls: &mut Dolls, physics: Option<&Physics>, camera: [f64; 3]) -> HashMap<u32, Held> {
        dolls.update(physics, camera, DT, self);
        let rises: Vec<Rise> = dolls.rises().collect();
        for rise in rises {
            let table = &self.table;
            if let Some(kept) = self.kept.get_mut(&rise.key) {
                kept.figure.rise(table, rise.back, rise.yaw);
            }
        }
        let laid: Vec<u32> = dolls.laid().collect();
        for key in laid {
            if let Some(kept) = self.kept.get_mut(&key) {
                kept.figure.lay();
            }
        }
        let mut held = HashMap::new();
        let keys: Vec<u32> = self.kept.keys().copied().collect();
        for key in keys {
            let Self { carriage, posing, kept, .. } = self;
            let kept = kept.get_mut(&key).unwrap();
            let mut out = kept.locals.clone();
            let h = dolls.drive(key, carriage, posing, &mut out);
            if let Held::Made { at, turn, .. } | Held::Moving { at, turn, .. } = h {
                kept.locals = out;
                kept.at = at;
                kept.turn = turn;
            }
            held.insert(key, h);
        }
        held
    }

    /// Where joint `name` of soldier `key` is in the world, metres, as last drawn.
    fn joint(&mut self, key: u32, name: &str) -> [f64; 3] {
        let joint = self.rig.joint(name).unwrap();
        let Self { posing, kept, .. } = self;
        let kept = &kept[&key];
        posing.load(&kept.locals);
        posing.place(kept.at, kept.turn);
        posing.world_position(joint)
    }

    /// How high soldier `key`'s head is over where its model stands, metres: under half a metre lying down.
    fn head_height(&mut self, key: u32) -> f64 {
        self.joint(key, "head")[1] - self.kept[&key].at[1]
    }

    /// The weight of clip `name` in soldier `key`'s blend.
    fn weight(&self, key: u32, name: &str) -> f64 {
        self.rig.clip(name).map_or(0.0, |clip| self.kept[&key].figure.weight(clip))
    }
}

fn origin() -> [f64; 3] {
    [0.0, standing_y(), 0.0]
}

/// The calls of the log, by kind and key, without their numbers.
fn calls(log: &[Logged]) -> Vec<String> {
    log.iter()
        .map(|logged| match logged {
            Logged::Spawn { key, made, .. } => format!("spawn {key} {made}"),
            Logged::Target { key, .. } => format!("target {key}"),
            Logged::Free { key } => format!("free {key}"),
            Logged::Push { key, part, .. } => format!("push {key} {part:?}"),
            Logged::Sever { key, limbs } => format!("sever {key} {limbs}"),
            Logged::Remove { key } => format!("remove {key}"),
            Logged::Asleep { key } => format!("asleep {key}"),
            Logged::Step => "step".into(),
        })
        .collect()
}

#[test]
fn a_killing_blow_throws_the_body_back_a_headshot_snaps_the_head_and_a_blast_adds_nothing() {
    // The blow goes towards yaw 0, which faces -z.
    let (body, head) = throw(DEATH_BODY, 0.0, 10.0).unwrap();
    assert!((body[2] + 7.0).abs() < 1e-5 && body[0].abs() < 1e-9 && (body[1] - 1.8).abs() < 1e-5, "{body:?}");
    assert_eq!(head, [0.0; 3]);
    let (body, head) = throw(DEATH_HEAD, -std::f64::consts::FRAC_PI_2, 10.0).unwrap();
    assert!(head[0] > body[0] && head[1] > body[1] && body[0] > 0.0, "{body:?} {head:?}");
    assert_eq!(throw(DEATH_BLAST, 0.0, 20.0), None);
}

#[test]
fn a_knockdown_is_a_ragdoll_until_up_then_it_gets_up() {
    let physics = flat();
    let (mut crowd, mut dolls) = (Crowd::new(), Dolls::default());
    for _ in 0..10 {
        crowd.see(&mut dolls, 1, origin(), false, false, [0.0; 3], 0);
        crowd.frame(&mut dolls, Some(&physics), [0.0, 5.0, 10.0]);
    }
    let standing = crowd.joint(1, "hips");
    assert!(!dolls.holds(1), "the living on their feet are their gaits'");
    // Thrown along +x at 8 m/s; the server's capsule slides there too.
    let mut at = origin();
    for i in 0..120 {
        at[0] = (f64::from(i) * 0.08).min(4.0);
        crowd.see(&mut dolls, 1, at, true, false, [8.0, 5.0, 0.0], 0);
        let held = crowd.frame(&mut dolls, Some(&physics), [0.0, 5.0, 10.0]);
        assert!(matches!(held[&1], Held::Made { .. } if i == 0) || matches!(held[&1], Held::Moving { .. }), "{i}: {:?}", held[&1]);
    }
    let lying = crowd.joint(1, "hips");
    assert!(lying[0] > 2.5, "thrown the way it was knocked: {lying:?}");
    assert!(lying[1] < standing[1] - 0.4, "lying down: {lying:?} against {standing:?}");
    assert_eq!(dolls.moving(), 1, "a knocked-down body is never frozen");
    // Up again: told to get up once, through the clip, back on its feet over the capsule. A frame is a
    // tick here, and the clip lasts `GETUP_TICKS`.
    for i in 0..GETUP_TICKS + 30 {
        crowd.see(&mut dolls, 1, at, false, false, [0.0; 3], 0);
        crowd.frame(&mut dolls, Some(&physics), [0.0, 5.0, 10.0]);
        if i == 0 {
            assert!(!dolls.holds(1) && dolls.rise_clock(1) == Some(0.0), "let go to get up");
        }
    }
    let up = crowd.joint(1, "hips");
    assert!((up[1] - standing[1]).abs() < 0.1, "{up:?} against {standing:?}");
    assert!((up[0] - at[0]).hypot(up[2] - at[2]) < 0.3, "{up:?} over {at:?}");
    assert!(crowd.weight(1, "getup_back") < 0.5 && crowd.weight(1, "getup_front") < 0.5);
}

#[test]
fn a_person_thrown_gets_up_as_their_body_comes_to_rest_and_from_where_it_lies() {
    let physics = flat();
    for (power, hop, way) in [(7.0f32, 4.0f32, 0.0f32), (12.0, 6.5, 2.1), (20.0, 7.0, 4.2)] {
        let (mut crowd, mut dolls) = (Crowd::new(), Dolls::default());
        // The server's soldier, thrown as a blast throws one.
        let mut soldier = sim::Character { position: [0.0, sim::STANDING_Y, 0.0], grounded: true, ..Default::default() };
        crowd.see(&mut dolls, 1, soldier.position.map(f64::from), false, false, [0.0; 3], 0);
        crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
        (soldier.knock, soldier.vy, soldier.grounded) = ([power * way.sin(), -power * way.cos()], hop, false);
        physics.knock_down(&mut soldier, KNOCKDOWN_SETTLE_TICKS);
        let (mut lay, mut before, mut rising, mut landed) = ([0.0; 3], [0.0; 3], 0, 0);
        while soldier.down > 0 {
            physics.step_character(&mut soldier, &InputFrame::default(), DT, 1.0, false, None);
            landed += u32::from(soldier.grounded && soldier.lying());
            assert!(landed < 60, "thrown at {power} m/s they lie there for a second");
            crowd.see(&mut dolls, 1, soldier.position.map(f64::from), soldier.lying(), false, [f64::from(soldier.knock[0]), f64::from(soldier.vy), f64::from(soldier.knock[1])], 0);
            crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
            if soldier.lying() {
                (before, lay) = (lay, crowd.joint(1, "hips"));
                continue;
            }
            rising += 1;
            if rising == 1 {
                let speed = (lay[0] - before[0]).hypot(lay[2] - before[2]) / f64::from(DT);
                assert!(speed < 1.5 && lay[1] < 0.4, "thrown at {power} m/s the body still goes {speed} m/s, {} m up", lay[1]);
            } else if let Some(time) = crowd.kept[&1].figure.rising() {
                let Crowd { carriage, posing, kept, .. } = &mut crowd;
                let kept = kept.get_mut(&1).unwrap();
                dolls.get_up(1, time, carriage, posing, kept.at, kept.turn, &mut kept.locals);
                let hips = crowd.joint(1, "hips");
                let off = (hips[0] - lay[0]).hypot(hips[2] - lay[2]);
                assert!(rising > 20 || off < 0.15, "thrown at {power} m/s the body slides {off} m as it starts to get up");
            }
        }
        // The last of these ticks finds them on their feet.
        assert_eq!(rising - 1, u32::from(GETUP_TICKS), "held where they are for as long as the clip lasts");
        let up = crowd.joint(1, "hips");
        let off = (up[0] - f64::from(soldier.position[0])).hypot(up[2] - f64::from(soldier.position[2]));
        assert!(off < 0.15, "and up where the server has them: {off} m off");
    }
}

#[test]
fn getting_up_eases_out_of_how_the_ragdoll_left_it_into_the_clip() {
    let physics = flat();
    let (mut crowd, mut dolls) = (Crowd::new(), Dolls::default());
    crowd.see(&mut dolls, 1, origin(), false, false, [0.0; 3], 0);
    crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
    for _ in 0..150 {
        crowd.see(&mut dolls, 1, origin(), true, false, [0.0, 3.0, 4.0], 0);
        crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
    }
    let left = crowd.kept[&1].locals.clone();
    let (at, turn) = (crowd.kept[&1].at, crowd.kept[&1].turn);
    crowd.see(&mut dolls, 1, origin(), false, false, [0.0; 3], 0);
    crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
    let rising = crowd.kept[&1].figure.rising();
    assert_eq!(rising, Some(0.0), "told to get up, from its next pose on");
    // Its next pose is the clip's; eased all of the way at no time, it is drawn as the ragdoll left it.
    crowd.see(&mut dolls, 1, origin(), false, false, [0.0; 3], 0);
    let clip = crowd.kept[&1].locals.clone();
    let (clip_at, clip_turn) = (crowd.kept[&1].at, crowd.kept[&1].turn);
    let mut eased = clip.clone();
    dolls.ease(1, 0.0, &crowd.carriage, &mut crowd.posing, clip_at, clip_turn, &mut eased);
    let world = |crowd: &mut Crowd, locals: &[Local], at, turn| {
        crowd.posing.load(locals);
        crowd.posing.place(at, turn);
        crowd.carriage.driven.map(|(joint, _)| crowd.posing.world_position(joint))
    };
    let was = world(&mut crowd, &left, at, turn);
    let now = world(&mut crowd, &eased, clip_at, clip_turn);
    for (a, b) in was.iter().zip(&now) {
        assert!((0..3).all(|k| (a[k] - b[k]).abs() < 1e-4), "{a:?} {b:?}");
    }
    // At the end of the blend it is the clip's alone.
    let mut eased = clip.clone();
    dolls.ease(1, f64::from(GETUP_BLEND), &crowd.carriage, &mut crowd.posing, clip_at, clip_turn, &mut eased);
    assert_eq!(eased, clip);
}

#[test]
fn a_body_that_dies_down_is_let_go_without_getting_up() {
    let physics = flat();
    let (mut crowd, mut dolls) = (Crowd::new(), Dolls::default());
    dolls.keep_log(true);
    crowd.see(&mut dolls, 1, origin(), true, false, [0.0; 3], 0);
    crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
    crowd.see(&mut dolls, 1, origin(), false, true, [0.0; 3], 0);
    crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
    assert!(dolls.falling(1));
    assert_eq!(calls(&dolls.log()), ["spawn 1 true", "target 1", "step", "free 1", "step"], "let go of where the server has them");
    // Blown apart: let go, and not to get up.
    dolls.see(Fallen { key: 1, intact: false, down: false, dead: true, at: origin(), velocity: [0.0; 3], lost: 0 });
    crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
    assert!(!dolls.holds(1));
    assert_eq!(dolls.rises().count(), 0);
    assert_eq!(dolls.rise_clock(1), None);
}

#[test]
fn a_death_is_thrown_by_the_blow_as_well_as_by_how_it_moved() {
    let physics = flat();
    let (mut crowd, mut dolls) = (Crowd::new(), Dolls::default());
    dolls.keep_log(true);
    crowd.see(&mut dolls, 1, origin(), false, false, [0.0; 3], 0);
    crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
    dolls.log();
    // A headshot from +x, the blow going towards -x.
    dolls.kill(1, DEATH_HEAD, std::f64::consts::FRAC_PI_2, 10.0);
    let (blow, head) = throw(DEATH_HEAD, std::f64::consts::FRAC_PI_2, 10.0).unwrap();
    crowd.see(&mut dolls, 1, origin(), false, true, [6.0, 4.0, 0.0], 0);
    crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
    let log = dolls.log();
    assert_eq!(calls(&log), ["spawn 1 true", "free 1", "push 1 Some(2)", "step"]);
    let Logged::Spawn { velocity, spin, .. } = &log[0] else { unreachable!() };
    let want = [6.0 + blow[0], 4.0 + blow[1], blow[2]];
    assert!((0..3).all(|k| (velocity[k] - want[k]).abs() < 1e-5), "{velocity:?} against {want:?}");
    assert!(spin[2] != 0.0 && spin[1] == 0.0, "head over heels across the way it was thrown: {spin:?}");
    let Logged::Push { velocity, .. } = &log[2] else { unreachable!() };
    assert!((0..3).all(|k| (velocity[k] - head[k]).abs() < 1e-5));
}

#[test]
fn a_kill_told_after_the_fall_pushes_the_body_and_a_limb_lost_in_flight_comes_off() {
    let physics = flat();
    let (mut crowd, mut dolls) = (Crowd::new(), Dolls::default());
    dolls.keep_log(true);
    crowd.see(&mut dolls, 1, origin(), false, false, [0.0; 3], 0);
    crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
    crowd.see(&mut dolls, 1, origin(), false, true, [0.0; 3], 0);
    crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
    dolls.log();
    dolls.kill(1, DEATH_BODY, 0.0, 5.0);
    crowd.see(&mut dolls, 1, origin(), false, true, [0.0; 3], LIMB_ARM_L);
    crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
    assert_eq!(calls(&dolls.log()), [format!("sever 1 {LIMB_ARM_L}"), "push 1 None".into(), "step".into()]);
}

#[test]
fn a_kill_waits_for_its_body_and_is_forgotten_at_respawn() {
    let physics = flat();
    let (mut crowd, mut dolls) = (Crowd::new(), Dolls::default());
    dolls.keep_log(true);
    crowd.see(&mut dolls, 1, origin(), false, false, [0.0; 3], 0);
    crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
    // Killed, but the blow is told before the body is seen dead (the render delay): it waits for it.
    dolls.kill(1, DEATH_BODY, 0.0, 5.0);
    crowd.see(&mut dolls, 1, origin(), false, false, [0.0; 3], 0);
    crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
    assert!(!dolls.holds(1));
    dolls.log();
    crowd.see(&mut dolls, 1, origin(), false, true, [0.0; 3], 0);
    crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
    let log = dolls.log();
    let Logged::Spawn { velocity, .. } = &log[0] else { panic!("{log:?}") };
    assert!(velocity[2] < -3.0, "thrown by the blow it waited for: {velocity:?}");
    // A blow for a body that respawns before it is seen dead is forgotten: the next death is its own.
    dolls.respawned(1);
    crowd.see(&mut dolls, 1, origin(), false, false, [0.0; 3], 0);
    crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
    dolls.kill(1, DEATH_BODY, 0.0, 5.0);
    dolls.respawned(1);
    crowd.see(&mut dolls, 1, origin(), false, false, [0.0; 3], 0);
    crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
    dolls.log();
    crowd.see(&mut dolls, 1, origin(), false, true, [0.0; 3], 0);
    crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
    let log = dolls.log();
    let Logged::Spawn { velocity, .. } = &log[0] else { panic!("{log:?}") };
    assert_eq!(*velocity, [0.0; 3], "no old blow taken");
}

#[test]
fn a_body_lying_still_is_frozen_and_no_more_is_made_of_it() {
    let physics = flat();
    let (mut crowd, mut dolls) = (Crowd::new(), Dolls::default());
    dolls.keep_log(true);
    for _ in 0..10 {
        crowd.see(&mut dolls, 1, origin(), false, false, [0.0; 3], 0);
        crowd.frame(&mut dolls, Some(&physics), [0.0, 5.0, 10.0]);
    }
    let standing = crowd.joint(1, "hips");
    // A round from the front (-z) knocks it back along +z.
    dolls.kill(1, DEATH_BODY, std::f64::consts::PI, 5.0);
    let mut frozen_after = None;
    for frame in 0..900 {
        crowd.see(&mut dolls, 1, origin(), false, true, [0.0; 3], 0);
        crowd.frame(&mut dolls, Some(&physics), [0.0, 5.0, 10.0]);
        if !dolls.falling(1) {
            frozen_after = Some(frame);
            break;
        }
    }
    assert!(frozen_after.is_some(), "it came to rest and was frozen");
    assert!(dolls.frozen(1));
    let lying = crowd.joint(1, "hips");
    assert!(lying[2] > 0.5, "knocked back the way the blow went: {lying:?}");
    assert!(lying[1] < standing[1] - 0.4, "lying down: {lying:?}");
    // Every joint of the body lies low, near the pelvis.
    let names: Vec<String> = crowd.rig.joints.iter().map(|joint| joint.name.clone()).collect();
    for name in names.iter().filter(|name| *name != "root" && *name != "gun" && *name != "grip" && !name.starts_with("muzzle_")) {
        let p = crowd.joint(1, name);
        assert!(p[1] > -0.05 && p[1] < 0.6 && (p[0] - lying[0]).hypot(p[2] - lying[2]) < 1.3, "{name} lies on the ground: {p:?}");
    }
    // Frozen, it stays as it lies, and nothing more is made of it.
    dolls.log();
    for _ in 0..30 {
        crowd.see(&mut dolls, 1, origin(), false, true, [0.0; 3], 0);
        let held = crowd.frame(&mut dolls, Some(&physics), [0.0, 5.0, 10.0]);
        assert!(matches!(held[&1], Held::Lying { .. }));
    }
    assert!(dolls.log().is_empty());
    // Respawned: on its feet again.
    dolls.respawned(1);
    for _ in 0..10 {
        crowd.see(&mut dolls, 1, origin(), false, false, [0.0; 3], 0);
        crowd.frame(&mut dolls, Some(&physics), [0.0, 5.0, 10.0]);
    }
    assert!(!dolls.holds(1));
    assert!((crowd.joint(1, "hips")[1] - standing[1]).abs() < 0.1);
}

#[test]
fn a_death_at_the_cap_freezes_the_one_dead_longest() {
    let physics = flat();
    let (mut crowd, mut dolls) = (Crowd::new(), Dolls::new(2));
    let at = |key: u32| [f64::from(key) * 3.0, standing_y(), 0.0];
    let frame = |crowd: &mut Crowd, dolls: &mut Dolls, dead: &[u32]| {
        for key in 1..=3 {
            crowd.see(dolls, key, at(key), false, dead.contains(&key), [0.0; 3], 0);
        }
        crowd.frame(dolls, Some(&physics), [0.0; 3])
    };
    frame(&mut crowd, &mut dolls, &[]);
    frame(&mut crowd, &mut dolls, &[1]);
    frame(&mut crowd, &mut dolls, &[1, 2]);
    assert_eq!(dolls.moving(), 2);
    frame(&mut crowd, &mut dolls, &[1, 2, 3]);
    assert!(dolls.frozen(1) && dolls.falling(2) && dolls.falling(3));
}

#[test]
fn deaths_past_the_cap_in_one_frame_lay_the_newcomer_rather_than_freeze_one_still_falling() {
    let physics = flat();
    let (mut crowd, mut dolls) = (Crowd::new(), Dolls::new(2));
    let at = |key: u32| [f64::from(key) * 3.0, standing_y(), 0.0];
    for dead in [false, true] {
        for key in 1..=3 {
            crowd.see(&mut dolls, key, at(key), false, dead, [0.0; 3], 0);
        }
        crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
    }
    assert!(dolls.falling(1) && dolls.falling(2), "the first two to die fall");
    assert!(!dolls.holds(3) && !dolls.frozen(1) && !dolls.frozen(2), "none frozen upright");
    // The third is laid by its gait instead, in the crawl's pose.
    crowd.see(&mut dolls, 3, at(3), false, true, [0.0; 3], 0);
    assert!(crowd.head_height(3) < 0.5 && crowd.weight(3, "crawl_idle") > 0.99, "lying down in the crawl's pose");
}

#[test]
fn knockdowns_past_the_cap_are_the_nearest_the_camera() {
    let physics = flat();
    let (mut crowd, mut dolls) = (Crowd::new(), Dolls::new(2));
    let xs = [30.0, 5.0, 10.0, 50.0];
    for down in [false, true] {
        for (i, x) in xs.iter().enumerate() {
            crowd.see(&mut dolls, i as u32 + 1, [*x, standing_y(), 0.0], down, false, [0.0; 3], 0);
        }
        crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
    }
    assert!(dolls.falling(2) && dolls.falling(3) && !dolls.holds(1) && !dolls.holds(4));
}

#[test]
fn one_first_seen_dead_is_laid_and_not_thrown() {
    let physics = flat();
    let (mut crowd, mut dolls) = (Crowd::new(), Dolls::default());
    dolls.keep_log(true);
    dolls.kill(1, DEATH_BODY, 0.0, 8.0);
    for _ in 0..5 {
        crowd.see(&mut dolls, 1, origin(), false, true, [0.0; 3], 0);
        crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
    }
    assert!(!dolls.holds(1));
    assert!(dolls.log().is_empty(), "nothing made of it");
    assert!(crowd.head_height(1) < 0.5 && crowd.weight(1, "crawl_idle") > 0.99, "lying in the crawl's pose");
}

#[test]
fn a_death_with_no_ragdoll_to_be_had_is_laid_not_left_standing() {
    let (mut crowd, mut dolls) = (Crowd::new(), Dolls::default());
    crowd.see(&mut dolls, 1, origin(), false, false, [0.0; 3], 0);
    crowd.frame(&mut dolls, None, [0.0; 3]);
    assert!(crowd.head_height(1) > 1.4, "standing");
    // No physics to make it in: laid, once, and held so.
    let mut laid = 0;
    for _ in 0..5 {
        crowd.see(&mut dolls, 1, origin(), false, true, [0.0; 3], 0);
        dolls.update(None, [0.0; 3], DT, &mut crowd);
        laid += dolls.laid().map(|key| crowd.kept.get_mut(&key).unwrap().figure.lay()).count();
    }
    assert_eq!(laid, 1);
    assert!(!dolls.holds(1));
    assert!(crowd.head_height(1) < 0.5 && crowd.weight(1, "crawl_idle") > 0.99, "lying down in the crawl's pose");
}

#[test]
fn a_body_lying_on_its_back_gets_up_off_it_and_one_on_its_belly_off_that_facing_the_way_it_lies() {
    // Knocked down backwards (thrown along +z) it lands on its back and gets up facing away from its
    // head; thrown forwards, on its belly, facing its head. Where it ends up lying is the physics' say
    // (a body may roll over its arms as it settles), so the facing is judged by how it lies at the end.
    for (velocity, back_wanted) in [([0.0, 2.0, 4.0], true), ([0.0, 2.0, -4.0], false)] {
        let physics = flat();
        let (mut crowd, mut dolls) = (Crowd::new(), Dolls::default());
        crowd.see(&mut dolls, 1, origin(), false, false, [0.0; 3], 0);
        crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
        for _ in 0..180 {
            crowd.see(&mut dolls, 1, origin(), true, false, velocity, 0);
            crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
        }
        let (head, hips) = (crowd.joint(1, "head"), crowd.joint(1, "hips"));
        crowd.see(&mut dolls, 1, origin(), false, false, [0.0; 3], 0);
        dolls.update(Some(&physics), [0.0; 3], DT, &mut crowd);
        let rises: Vec<Rise> = dolls.rises().collect();
        assert_eq!(rises.len(), 1);
        let Rise { back, yaw, .. } = rises[0];
        assert_eq!(back, back_wanted, "{velocity:?}");
        let yaw = yaw.expect("it lies along the ground");
        // Yaw 0 faces -z. On its belly it faces its head; on its back, away from it.
        let sign = if back { 1.0 } else { -1.0 };
        let wanted = (sign * (head[0] - hips[0])).atan2(sign * (head[2] - hips[2]));
        let off = (yaw - wanted + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
        assert!(off.abs() < 0.3, "facing along its body: {yaw} against {wanted}, {velocity:?}");
    }
}


#[test]
fn a_body_let_drop_out_of_any_pose_is_not_wrenched_by_its_own_joints() {
    let physics = flat();
    for clip in ["idle", "free_idle", "aim", "shoulder_aim", "walk_fwd", "run_fwd", "crouch_idle", "crouch_fwd"] {
        for time in [0.0, 0.35, 0.7] {
            let (mut crowd, mut dolls) = (Crowd::new(), Dolls::default());
            // High enough to fall freely, and turned by nothing but its joints.
            let at = [0.0, standing_y() + 2.0, 0.0];
            crowd.see(&mut dolls, 1, at, false, false, [0.0; 3], 0);
            crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
            let Crowd { rig, mix, kept, .. } = &mut crowd;
            mix.clear();
            mix.add(rig.clip(clip).unwrap(), time, 1.0);
            mix.pose_into(rig, &mut kept.get_mut(&1).unwrap().locals);
            dolls.see(Fallen { key: 1, intact: true, down: false, dead: true, at, velocity: [0.0; 3], lost: 0 });
            crowd.frame(&mut dolls, Some(&physics), [0.0; 3]);
            let turns = |dolls: &mut Dolls| {
                let mut pose = [0.0; RAGDOLL_PARTS * RAGDOLL_POSE_FLOATS];
                assert!(dolls.world.pose(1, &mut pose));
                std::array::from_fn::<[f32; 4], RAGDOLL_PARTS, _>(|part| std::array::from_fn(|k| pose[part * RAGDOLL_POSE_FLOATS + 3 + k]))
            };
            let from = turns(&mut dolls);
            dolls.world.step(&physics, 0.1);
            for (part, (a, b)) in from.iter().zip(turns(&mut dolls)).enumerate() {
                let turned = 2.0 * a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>().abs().min(1.0).acos();
                assert!(turned < 0.2, "{clip} at {time} s: part {part} is turned {turned} rad in a tenth of a second");
            }
        }
    }
}
