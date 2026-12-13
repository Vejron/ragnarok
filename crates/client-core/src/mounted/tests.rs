//! A vehicle's gun's rounds flown on the client, with the cases of the browser's `rounds.spec.ts`
//! carried over when its `Rounds` and `arcTime` moved here.

use super::*;
use crate::world::{DirSource, World};
use shared::consts::KIND_JEEP;
use shared::protocol::{WEAPON_AUTOCANNON, WEAPON_BLASTER, WEAPON_MG};
use shared::quant::from_cm;
use std::path::PathBuf;

const NORTH: [f32; 3] = [0.0, 0.0, -1.0];
const FROM: [f64; 3] = [0.0, 2.0, 0.0];

/// Nothing is met anywhere.
fn open(_: [f32; 3], _: [f32; 3], _: f32) -> Option<f32> {
    None
}

/// A wall across the way north, `z` metres along it (a negative number): how far a ray goes to it.
fn wall(z: f32) -> impl Fn([f32; 3], [f32; 3], f32) -> Option<f32> {
    move |origin, direction, max| (direction[2] < 0.0).then(|| (origin[2] - z) / -direction[2]).filter(|&t| t <= max)
}

/// Flat ground at height `y`, metres: how far a ray goes to it.
fn ground(y: f32) -> impl Fn([f32; 3], [f32; 3], f32) -> Option<f32> {
    move |origin, direction, max| (direction[1] < 0.0).then(|| (origin[1] - y) / -direction[1]).filter(|&t| t <= max)
}

fn close(a: f64, b: f64, within: f64) -> bool {
    (a - b).abs() < within
}

#[test]
fn the_browser_fires_at_most_as_many_rounds_a_frame_as_the_quest() {
    let browser = include_str!("../../../../client/src/entities/presenters/guns.ts");
    assert!(browser.contains(&format!("const MAX_ROUNDS = {MOST_ROUNDS}\n")), "presenters/guns.ts's MAX_ROUNDS is not {MOST_ROUNDS}");
}

#[test]
fn a_round_flies_from_its_muzzle_at_a_bullets_speed_falling_and_sparks_where_it_stops_on_something() {
    let mut mounted = Mounted::default();
    let speed = f64::from(BULLET_SPEED);
    let id = mounted.fire_with(7, FROM, NORTH, 400.0, WEAPON_MG, wall(-BULLET_SPEED)).expect("a round");
    assert_ne!(id, 0);
    let (flying, ended) = mounted.fly(0.5);
    assert!(ended.is_empty());
    let [x, y, z] = flying[0].position;
    assert!(x.abs() < 1e-6 && close(z, -speed * 0.5, 1e-3), "half a second along -z: {x}, {z}");
    assert!(close(y, 2.0 - 0.5 * f64::from(FALL) * 0.25, 1e-4), "it has fallen: {y}");
    assert!(flying[0].heading[2] < -0.99 && flying[0].heading[1] < 0.0, "it heads the way it goes, a little down");
    assert!((flying[0].flown - BULLET_SPEED * 0.5).abs() < 1e-3);
    assert_eq!(flying[0].id, id);
    let (flying, ended) = mounted.fly(0.6);
    assert!(flying.is_empty());
    assert_eq!(ended.len(), 1);
    assert!(ended[0].sparks && ended[0].id == id && !ended[0].bolt);
    assert!(close(ended[0].position[2], -speed, 1e-2) && close(ended[0].position[1], 2.0 - 0.5 * f64::from(FALL), 1e-2), "at the wall: {:?}", ended[0].position);
    assert!(mounted.is_empty());
}

#[test]
fn a_round_into_the_open_ends_at_its_guns_range_without_a_spark() {
    let mut mounted = Mounted::default();
    mounted.fire_with(7, FROM, [1.0, 0.0, 0.0], 28.0, WEAPON_MG, open);
    assert_eq!(mounted.fly(0.099).0.len(), 1);
    let (flying, ended) = mounted.fly(1.0);
    assert!(flying.is_empty());
    assert_eq!(ended.len(), 1);
    assert!(!ended[0].sparks);
    assert!(close(ended[0].position[0], 28.0, 1e-3) && (ended[0].flown - 28.0).abs() < 1e-3, "its last point is at the end of its range: {:?}", ended[0].position);
}

#[test]
fn a_round_fired_down_at_the_ground_ends_there_with_a_spark() {
    let mut mounted = Mounted::default();
    mounted.fire_with(7, FROM, [0.0, -0.6, -0.8], 400.0, WEAPON_MG, ground(0.0));
    assert_eq!(mounted.fly(0.005).0.len(), 1, "still over the ground");
    let (flying, ended) = mounted.fly(0.02);
    assert!(flying.is_empty(), "it went into the ground");
    assert!(ended[0].sparks && ended[0].position[1].abs() < 1e-2, "on the ground: {:?}", ended[0].position);
}

#[test]
fn a_round_that_meets_something_where_it_leaves_is_not_flown() {
    let mut mounted = Mounted::default();
    assert_eq!(mounted.fire_with(7, FROM, NORTH, 400.0, WEAPON_MG, |_, _, _| Some(0.0)), None, "a muzzle inside a wall");
    assert_eq!(mounted.fire_with(7, FROM, NORTH, 0.0, WEAPON_MG, open), None, "a gun with no range");
    assert!(mounted.is_empty());
}

#[test]
fn a_hit_the_server_reports_cuts_the_round_short_there() {
    let mut mounted = Mounted::default();
    mounted.fire_with(7, [0.0; 3], NORTH, 300.0, WEAPON_MG, open);
    let t = 40.0 / BULLET_SPEED;
    assert!(mounted.struck(7, [0.3, f64::from(-0.5 * FALL * t * t), -40.0], true));
    let (flying, ended) = mounted.fly(1.0);
    assert!(flying.is_empty());
    assert_eq!(ended.len(), 1);
    assert!(ended[0].sparks && close(ended[0].position[2], -40.0, 1e-2), "it sparks there: {:?}", ended[0].position);
}

#[test]
fn a_hit_with_no_round_in_flight_near_it_is_for_the_caller_to_spark() {
    let mut mounted = Mounted::default();
    assert!(!mounted.struck(7, [5.0, 5.0, 5.0], true));
}

#[test]
fn the_arc_follows_the_fall_down_to_the_ground_which_a_level_ray_never_meets() {
    let (time, hit) = arc([0.0; 3], NORTH, 2000.0, ground(-2.0));
    assert!(hit);
    // Two metres down under the fall: t = sqrt(2 h / g).
    assert!((time - (4.0 / FALL).sqrt()).abs() < 0.005, "{time}");
    assert_eq!(arc([0.0; 3], NORTH, 280.0, open), (280.0 / BULLET_SPEED, false));
}

#[test]
fn a_bolt_is_flown_and_ended_as_a_bolt() {
    let mut mounted = Mounted::default();
    mounted.fire_with(7, [0.0; 3], NORTH, 400.0, WEAPON_BLASTER, wall(-0.2 * BULLET_SPEED));
    assert!(mounted.fly(0.1).0[0].bolt);
    let (_, ended) = mounted.fly(0.2);
    assert!(ended[0].bolt && ended[0].sparks);
}

#[test]
fn a_hit_takes_the_round_of_that_vehicle_that_is_there_and_no_other() {
    let mut mounted = Mounted::default();
    // Three rounds of one gun a tenth of a second apart, and another vehicle's beside them.
    let mut ids = Vec::new();
    for _ in 0..3 {
        ids.extend(mounted.fire_with(7, FROM, NORTH, 400.0, WEAPON_BLASTER, open));
        mounted.fly(0.1);
    }
    mounted.fire_with(8, [0.5, 2.0, 0.0], NORTH, 400.0, WEAPON_MG, open);
    mounted.fly(0.2);
    // The middle round is 0.4 s out.
    let point = at(FROM, NORTH, 0.4);
    assert!(!mounted.struck(9, point, true), "a vehicle with no round in the air");
    assert!(!mounted.struck(7, [30.0, 2.0, point[2]], true), "nowhere near its line");
    assert!(mounted.struck(7, point, true));
    let (flying, ended) = mounted.fly(0.0);
    assert_eq!(flying.len(), 3);
    assert_eq!(ended.len(), 1);
    assert_eq!(ended[0].id, ids[1], "the round that was there is the one that ends");
    assert!(ended[0].sparks && close(ended[0].position[2], point[2], 1e-3));
}

#[test]
fn a_hit_a_round_has_already_passed_ends_it_without_a_spark_and_the_caller_sparks() {
    let mut mounted = Mounted::default();
    mounted.fire_with(7, FROM, NORTH, 400.0, WEAPON_MG, open);
    mounted.fly(0.5);
    assert!(!mounted.struck(7, at(FROM, NORTH, 0.4), true), "it is 28 m past");
    let (flying, ended) = mounted.fly(0.0);
    assert!(flying.is_empty());
    assert!(!ended[0].sparks && close(ended[0].position[2], -0.5 * f64::from(BULLET_SPEED), 1e-3), "where it was: {:?}", ended[0].position);
}

#[test]
fn a_hit_that_does_not_spark_there_an_autocannons_burst_or_water_cuts_the_round_without_a_spark() {
    let mut mounted = Mounted::default();
    mounted.fire_with(7, FROM, NORTH, 400.0, WEAPON_MG, open);
    mounted.fly(0.2);
    assert!(mounted.struck(7, at(FROM, NORTH, 0.3), false));
    let (flying, ended) = mounted.fly(0.2);
    assert!(flying.is_empty());
    assert!(!ended[0].sparks && close(ended[0].position[2], -0.3 * f64::from(BULLET_SPEED), 1e-3));
}

#[test]
fn a_hit_beyond_where_a_round_already_stops_is_not_that_round() {
    let mut mounted = Mounted::default();
    mounted.fire_with(7, FROM, NORTH, 400.0, WEAPON_MG, wall(-50.0));
    mounted.fly(0.15);
    // 60 m out, a few hundredths of a second ahead of the round, but behind the wall it stops on.
    assert!(!mounted.struck(7, at(FROM, NORTH, 60.0 / BULLET_SPEED), true));
    let (_, ended) = mounted.fly(0.1);
    assert!(ended[0].sparks && close(ended[0].position[2], -50.0, 1e-2), "it stops at the wall still");
}

#[test]
fn a_hit_where_a_round_just_sparked_does_not_spark_again() {
    let mut mounted = Mounted::default();
    let wall_at = at(FROM, NORTH, 28.0 / BULLET_SPEED);
    mounted.fire_with(7, FROM, NORTH, 400.0, WEAPON_MG, wall(-28.0));
    assert!(mounted.fly(0.2).1[0].sparks);
    assert!(!mounted.struck(8, wall_at, true), "another vehicle's");
    assert!(mounted.struck(7, wall_at, true), "the server's word of the same hit");
    assert!(!mounted.struck(7, wall_at, true), "a second hit there");
    // Once a moment has gone by, a hit there is another round's.
    mounted.fire_with(7, FROM, NORTH, 400.0, WEAPON_MG, wall(-28.0));
    mounted.fly(0.2);
    mounted.fly(0.2);
    assert!(!mounted.struck(7, wall_at, true));
}

#[test]
fn a_round_passes_through_its_own_vehicle_and_stops_on_another() {
    let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/world"));
    let mut world = World::open(Box::new(DirSource(dir))).expect("the fixture world");
    let [x, z] = world.manifest.spawns[0].map(from_cm);
    world.stream_around(x, z).expect("its tiles");
    let y = world.physics.ground_under([x, 0.0, z]).expect("ground at the spawn") + 1.0;
    // The firing jeep round its muzzle, and another 20 m north of it, both as a snapshot leaves them.
    let upright = [0.0, 0.0, 0.0, 1.0];
    world.physics.set_obstacle(4, KIND_JEEP, [x, y, z], upright, [0.0; 3], true);
    world.physics.set_obstacle(5, KIND_JEEP, [x, y, z - 20.0], upright, [0.0; 3], true);
    world.physics.refresh();
    let muzzle = [f64::from(x), f64::from(y), f64::from(z)];
    let mut mounted = Mounted::default();
    mounted.fire(&world.physics, 4, muzzle, NORTH, 400.0, WEAPON_MG).expect("a round out of its own jeep");
    let (_, ended) = mounted.fly(1.0);
    assert!(ended[0].sparks, "it met the other jeep");
    let gone = muzzle[2] - ended[0].position[2];
    assert!((15.0..20.0).contains(&gone), "at the other jeep's near side: {gone} m");
    assert_eq!(mounted.fire(&world.physics, 5, muzzle, NORTH, 400.0, WEAPON_MG), None, "another's round from inside the jeep meets it at once");
}

#[test]
fn every_round_of_a_burst_at_what_the_client_does_not_see_ends_there_with_a_spark() {
    // A CB 90's machine gun, 20 rounds a second, at a soldier 42 m off in the open, whom the client's
    // physics does not hold: each hit is told on the frame its round gets there, or a frame or four
    // before.
    const DT: f32 = 1.0 / 60.0;
    let t = 42.0 / BULLET_SPEED;
    let point = at(FROM, NORTH, t);
    let arrives = (t / DT).ceil() as usize - 1;
    for early in [0, 1, 4] {
        let mut mounted = Mounted::default();
        let mut ended = Vec::new();
        let mut fired = Vec::new();
        for frame in 0..120 {
            if frame >= arrives - early && (frame + early - arrives).is_multiple_of(3) && (frame + early - arrives) / 3 < fired.len() {
                assert!(mounted.struck(7, point, true), "{early} frames early, frame {frame}: the round on its way there is that hit's");
            }
            if frame.is_multiple_of(3) && frame < 30 {
                fired.extend(mounted.fire_with(7, FROM, NORTH, 400.0, WEAPON_MG, open));
            }
            ended.extend_from_slice(mounted.fly(DT).1);
        }
        assert_eq!(fired.len(), 10);
        assert_eq!(ended.iter().map(|end| end.id).collect::<Vec<_>>(), fired, "{early} frames early: every round ends, in turn");
        for end in &ended {
            assert!(end.sparks && close(end.position[2], point[2], 1e-3), "{early} frames early: it sparks at the soldier: {end:?}");
        }
    }
}

#[test]
fn a_round_the_server_has_told_of_sparks_no_hit_away_from_the_next_round() {
    let mut mounted = Mounted::default();
    // Two rounds of one gun a twentieth of a second apart, at a point the client does not see.
    let t = 42.0 / BULLET_SPEED;
    let point = at(FROM, NORTH, t);
    mounted.fire_with(7, FROM, NORTH, 400.0, WEAPON_MG, open);
    mounted.fly(0.05);
    mounted.fire_with(7, FROM, NORTH, 400.0, WEAPON_MG, open);
    mounted.fly(t - 0.05 - 0.01);
    // The first's hit, told a hundredth of a second before it gets there.
    assert!(mounted.struck(7, point, true));
    let (_, ended) = mounted.fly(0.02);
    assert!(ended.len() == 1 && ended[0].sparks, "the first sparks there");
    mounted.fly(0.02);
    // The second's, as early: still its own round's, which stops there and sparks.
    assert!(mounted.struck(7, point, true), "the second hit is the second round's");
    let (flying, ended) = mounted.fly(0.02);
    assert!(flying.is_empty() && ended.len() == 1 && ended[0].sparks && close(ended[0].position[2], point[2], 1e-3), "{ended:?}");
}

#[test]
fn an_autocannons_round_stops_on_what_it_meets_with_no_spark_its_burst_being_the_servers() {
    let mut mounted = Mounted::default();
    let wall_at = at(FROM, NORTH, 28.0 / BULLET_SPEED);
    mounted.fire_with(7, FROM, NORTH, 400.0, WEAPON_AUTOCANNON, wall(-28.0));
    let (_, ended) = mounted.fly(0.2);
    assert!(ended.len() == 1 && !ended[0].sparks && close(ended[0].position[2], -28.0, 1e-2), "at the wall, with no spark: {ended:?}");
    assert!(!ended[0].bolt);
    // The server's burst there, told after: nothing of the round's is left to take it.
    assert!(!mounted.struck(7, wall_at, false));
    // And told before it gets there, the same.
    mounted.fire_with(7, FROM, NORTH, 400.0, WEAPON_AUTOCANNON, wall(-28.0));
    mounted.fly(0.02);
    assert!(mounted.struck(7, wall_at, false));
    let (_, ended) = mounted.fly(0.2);
    assert!(ended.len() == 1 && !ended[0].sparks);
}
