//! Gun rounds flown from where they left, with the cases of the browser's `ballistics.spec.ts` and the
//! rounds' half of `prompt.spec.ts` carried over when its `sim/ballistics.ts` and `events.ts` moved here.

use super::*;
use shared::items::{ITEM_AK5, ITEM_SNIPER};
use shared::protocol::{S_SNAPSHOT, WEAPON_GRENADE};

/// A rifle round fired level along -z from 1.5 m up at 300 m/s, on tick 100.
fn spawn(id: u32) -> BulletSpawn {
    BulletSpawn { id, shooter: 7, item: ITEM_AK5, x: 0, y: 150, z: 0, vx: 0, vy: 0, vz: -30000, tick: 100, reach: 0 }
}

/// Round `id`'s end at `z` metres along its line, as the server tells it.
fn end(id: u32, z: f64) -> ShotEvent {
    ShotEvent { shooter: id, weapon: WEAPON_BULLET, x: 0, y: 150, z: (z * 100.0).round() as i32, yaw: 0, dip: 0 }
}

/// Snapshot `tick` listing `bullets` and `shots`, and nothing else.
fn snapshot(tick: u32, bullets: Vec<BulletSpawn>, shots: Vec<ShotEvent>) -> Snapshot {
    Snapshot { tag: S_SNAPSHOT, tick, baseline: 0, ack: 0, ride: 0, updates: Vec::new(), removed: Vec::new(), shots, bullets }
}

/// Rounds that have heard `spawns`, each as new.
fn heard(spawns: &[BulletSpawn]) -> Rounds {
    let mut rounds = Rounds::default();
    for spawn in spawns {
        assert!(rounds.fired(spawn));
    }
    rounds
}

/// Where the rounds in the air are at `tick`, with no listener, each told it left first.
fn at(rounds: &mut Rounds, tick: f64) -> Vec<Flying> {
    rounds.leaving(tick);
    rounds.fly(tick, None).flying.clone()
}

#[test]
fn a_round_is_where_the_server_steps_it_tick_by_tick() {
    let spawn = BulletSpawn { id: 9, shooter: 1, item: ITEM_AK5, x: 1000, y: 170, z: -400, vx: 300, vy: 150, vz: -27900, tick: 0, reach: 0 };
    let mut rounds = heard(&[spawn]);
    for n in [0, 1, 5, 20, 43] {
        // The server's step: a little gravity on the velocity, then the move.
        let (mut p, mut vy) = ([10.0f32, 1.7, -4.0], 1.5f32);
        for _ in 0..n {
            vy -= FALL * TICK_DT;
            p = [p[0] + 3.0 * TICK_DT, p[1] + vy * TICK_DT, p[2] - 279.0 * TICK_DT];
        }
        let flying = at(&mut rounds, f64::from(n));
        for k in 0..3 {
            assert!((flying[0].position[k] - f64::from(p[k])).abs() < 1e-3, "tick {n}: {:?} against the server's {p:?}", flying[0].position);
        }
    }
}

#[test]
fn a_level_round_drops_half_a_metre_to_two_and_a_half_over_43_ticks_and_heads_down() {
    let mut rounds = heard(&[BulletSpawn { id: 9, shooter: 1, item: ITEM_AK5, x: 1000, y: 170, z: -400, vx: 300, vy: 0, vz: -27900, tick: 0, reach: 0 }]);
    let flying = at(&mut rounds, 43.0);
    let drop = 1.7 - flying[0].position[1];
    assert!(drop > 0.5 && drop < 2.5, "it fell {drop} m");
    assert!(flying[0].heading[1] < 0.0, "it heads down along its fall: {:?}", flying[0].heading);
}

#[test]
fn a_round_lives_its_guns_range_and_one_struck_at_its_twelfth_tick_ends_there() {
    let spawn = BulletSpawn { id: 9, shooter: 1, item: ITEM_AK5, x: 1000, y: 170, z: -400, vx: 300, vy: 150, vz: -27900, tick: 0, reach: 0 };
    let mut rounds = heard(&[spawn]);
    assert_eq!(at(&mut rounds, 30.0).len(), 1, "it flies on for more than 30 ticks");
    let mut rounds = heard(&[spawn]);
    let there = at(&mut rounds, 12.0)[0].position;
    let mut rounds = heard(&[spawn]);
    assert!(rounds.shot(&ShotEvent { shooter: 9, weapon: WEAPON_BULLET, x: (there[0] * 100.0).round() as i32, y: (there[1] * 100.0).round() as i32, z: (there[2] * 100.0).round() as i32, yaw: 0, dip: 0 }));
    assert_eq!(at(&mut rounds, 11.5).len(), 1, "still on its way");
    let flown = rounds.fly(12.5, None);
    assert!(flown.flying.is_empty());
    assert_eq!(flown.struck.len(), 1, "it got there about its twelfth tick");
}

#[test]
fn a_round_listed_in_two_snapshots_is_flown_and_told_once_and_ends_where_the_server_says() {
    let mut rounds = Rounds::default();
    let (mut new, mut unclaimed) = (Vec::new(), Vec::new());
    let round = BulletSpawn { id: 4, shooter: 3, ..spawn(4) };
    rounds.hear(&snapshot(100, vec![round], Vec::new()), |s| new.push(s.id), |s| unclaimed.push(*s));
    rounds.hear(&snapshot(102, vec![round], vec![end(4, -20.0)]), |s| new.push(s.id), |s| unclaimed.push(*s));
    assert_eq!(new, [4], "told once");
    assert!(unclaimed.is_empty(), "its end was claimed");
    assert_eq!(rounds.leaving(101.0).len(), 1);
    assert_eq!(rounds.fly(101.0, None).flying.len(), 1);
    assert!(rounds.leaving(103.0).is_empty(), "it left once");
    assert_eq!(rounds.fly(103.0, None).flying.len(), 1);
    // 20 m at 300 m/s is 4 ticks: there by 104.5.
    let flown = rounds.fly(104.5, None);
    assert!(flown.flying.is_empty());
    assert_eq!(flown.struck, [Struck { id: 4, shooter: 3, item: ITEM_AK5, at: [0.0, 1.5, -20.0] }]);
}

#[test]
fn a_round_flies_from_where_it_left_along_its_velocity_and_falls() {
    let mut rounds = heard(&[spawn(1)]);
    assert!(rounds.leaving(99.0).is_empty() && rounds.fly(99.0, None).flying.is_empty(), "it has not been fired yet");
    let at = at(&mut rounds, 106.0);
    let [x, y, z] = at[0].position;
    let gone = 300.0 * 6.0 * f64::from(TICK_DT);
    assert!(x.abs() < 1e-6 && (z + gone).abs() < 1e-3, "it has gone {gone} m along -z: {x}, {z}");
    // Six ticks of falling, as the server steps it.
    let drop = 0.5 * f64::from(FALL * TICK_DT * TICK_DT) * 6.0 * 7.0;
    assert!((y - (1.5 - drop)).abs() < 1e-4, "it has fallen {drop} m: {y}");
    assert!(at[0].heading[2] < -0.99 && at[0].heading[1] < 0.0, "it heads the way it goes, a little down: {:?}", at[0].heading);
    assert!((at[0].flown - gone as f32).abs() < 1e-3);
}

#[test]
fn a_round_that_struck_something_is_flown_as_far_as_there_and_no_further() {
    let mut rounds = heard(&[spawn(1)]);
    // It struck 30 m out, which is 6 ticks at 60 Hz and 300 m/s.
    assert!(rounds.shot(&end(1, -30.0)));
    let ticks = f64::from(30.0 / (300.0 * TICK_DT));
    assert_eq!(at(&mut rounds, 100.0 + ticks - 1.0).len(), 1, "it is still on its way");
    let flown = rounds.fly(100.0 + ticks + 0.01, None);
    assert!(flown.flying.is_empty(), "it has arrived");
    assert_eq!(flown.struck, [Struck { id: 1, shooter: 7, item: ITEM_AK5, at: [0.0, 1.5, -30.0] }]);
    let flown = rounds.fly(100.0 + ticks + 1.0, None);
    assert!(flown.struck.is_empty() && flown.gone.is_empty(), "it strikes once");
}

#[test]
fn a_round_that_strikes_nothing_is_gone_when_its_guns_range_runs_out() {
    let mut rounds = heard(&[spawn(1)]);
    let range = items::def(ITEM_AK5).unwrap().range;
    let life = f64::from(range / 300.0 * TICK_RATE as f32);
    assert_eq!(at(&mut rounds, 100.0 + life - 2.0).len(), 1);
    let flown = rounds.fly(100.0 + life + 1.0, None);
    assert!(flown.flying.is_empty() && flown.struck.is_empty());
    assert_eq!(flown.gone, [1]);
}

#[test]
fn a_round_is_said_to_leave_its_gun_once_when_its_firing_is_reached() {
    let mut rounds = heard(&[spawn(1)]);
    let mut left = Vec::new();
    for tick in [99.0, 100.5, 101.5, 102.5] {
        left.extend_from_slice(rounds.leaving(tick));
        rounds.fly(tick, None);
    }
    assert_eq!(left, [Leaving { id: 1, shooter: 7, item: ITEM_AK5, from: [0.0, 1.5, 0.0], heading: [0.0, 0.0, -1.0] }]);
    assert_eq!(rounds.last_leaving(), [], "the last frame told of none");
}

#[test]
fn a_round_is_drawn_on_one_straight_line_from_the_muzzle_to_where_it_strikes() {
    let mut rounds = heard(&[spawn(1)]);
    // It strikes 60 m out, and its shooter is drawn half a metre to the right of where the server fired from.
    assert!(rounds.shot(&end(1, -60.0)));
    assert_eq!(rounds.leaving(100.0).len(), 1);
    rounds.drawn_from(1, [0.5, 1.5, 0.0]);
    let first = rounds.fly(100.0, None).flying[0];
    assert!((first.position[0] - 0.5).abs() < 1e-6, "it leaves the drawn muzzle: {:?}", first.position);
    // 2 ticks at 300 m/s is 10 m of the 60, so five sixths of the difference is left.
    let early = rounds.fly(102.0, None).flying[0];
    assert!((early.position[0] - 0.5 * 5.0 / 6.0).abs() < 1e-3, "{:?}", early.position);
    // 9 ticks is 45 m, a quarter left: still on the line from the muzzle to the end.
    let late = rounds.fly(109.0, None).flying[0];
    assert!((late.position[0] - 0.125).abs() < 1e-3, "{:?}", late.position);
}

#[test]
fn a_round_whose_end_is_not_known_closes_by_where_its_range_runs_out() {
    let mut rounds = heard(&[spawn(1)]);
    rounds.leaving(100.0);
    rounds.drawn_from(1, [0.5, 1.5, 0.0]);
    let range = rounds.live[0].closing.to;
    let n = range / 2.0 / (300.0 * TICK_DT);
    let halfway = rounds.fly(100.0 + f64::from(n), None).flying[0];
    assert!((halfway.position[0] - 0.25).abs() < 1e-3, "half the difference is left halfway along its range: {:?}", halfway.position);
}

#[test]
fn a_round_closes_by_where_the_server_saw_its_line_meet_something_before_its_end_is_heard() {
    // The server saw a wall 40 m along its line.
    let mut rounds = heard(&[BulletSpawn { reach: 400, ..spawn(1) }]);
    rounds.leaving(100.0);
    rounds.drawn_from(1, [0.5, 1.5, 0.0]);
    // 4 ticks is 20 m, halfway there.
    let halfway = rounds.fly(104.0, None).flying[0];
    assert!((halfway.position[0] - 0.25).abs() < 1e-3, "{:?}", halfway.position);
}

#[test]
fn a_round_whose_end_is_heard_in_flight_turns_for_it_without_jumping() {
    let mut rounds = heard(&[spawn(1)]);
    rounds.leaving(100.0);
    rounds.drawn_from(1, [0.5, 1.5, 0.0]);
    let before = rounds.fly(102.0, None).flying[0];
    assert!(rounds.shot(&end(1, -30.0)));
    let after = rounds.fly(102.0, None).flying[0];
    assert!((after.position[0] - before.position[0]).abs() < 1e-9, "no jump: {:?} then {:?}", before.position, after.position);
    // Then it closes on the end: 20 m flown is halfway from the 10 m it had flown when it was heard.
    let near = rounds.fly(104.0, None).flying[0];
    assert!((near.position[0] - before.position[0] * 0.5).abs() < 1e-3, "{:?}", near.position);
}

#[test]
fn a_round_past_its_range_by_its_first_frame_never_leaves() {
    let mut rounds = heard(&[spawn(1)]);
    assert!(rounds.leaving(300.0).is_empty(), "a stale round goes off unheard");
    let flown = rounds.fly(300.0, None);
    assert!(flown.flying.is_empty());
    assert_eq!(flown.gone, [1]);
}

#[test]
fn a_claimed_round_past_its_end_by_its_first_frame_strikes_without_leaving() {
    let mut rounds = heard(&[spawn(1)]);
    assert!(rounds.shot(&end(1, -10.0)));
    assert!(rounds.leaving(103.0).is_empty(), "no bang for a round already there");
    let flown = rounds.fly(103.0, None);
    assert!(flown.flying.is_empty() && flown.gone.is_empty());
    assert_eq!(flown.struck.len(), 1, "but its impact is shown");
}

#[test]
fn a_spawn_and_its_end_in_one_snapshot_are_heard_spawn_first_and_the_end_is_claimed() {
    let mut rounds = Rounds::default();
    let (mut new, mut unclaimed) = (0, 0);
    rounds.hear(&snapshot(100, vec![spawn(1)], vec![end(1, -2.0)]), |_| new += 1, |_| unclaimed += 1);
    assert_eq!((new, unclaimed), (1, 0));
    assert_eq!(rounds.leaving(100.0).len(), 1);
    assert_eq!(rounds.fly(100.0, None).flying.len(), 1);
    assert_eq!(rounds.fly(100.5, None).struck.len(), 1, "2 m is 0.4 of a tick");
}

#[test]
fn another_weapons_shot_and_an_unknown_rounds_end_are_left_unclaimed() {
    let mut rounds = heard(&[spawn(1)]);
    let grenade = ShotEvent { shooter: 1, weapon: WEAPON_GRENADE, x: 0, y: 150, z: -300, yaw: 0, dip: 0 };
    assert!(!rounds.shot(&grenade), "a grenade names its thrower, not a round");
    assert!(!rounds.shot(&end(2, -3.0)), "no round 2 was told");
    let mut unclaimed = Vec::new();
    rounds.hear(&snapshot(102, Vec::new(), vec![grenade, end(2, -3.0)]), |_| panic!("no round"), |s| unclaimed.push(*s));
    assert_eq!(unclaimed, [grenade, end(2, -3.0)], "both are left to be shown as shots");
    assert_eq!(at(&mut rounds, 110.0).len(), 1, "and round 1 flies on");
}

#[test]
fn a_round_going_by_within_six_metres_cracks_once_where_it_passes_nearest_never_on_its_first_frame_nor_for_its_own_shooter() {
    let ear = [0.0, 1.6, 0.0];
    assert_eq!(passing([-50.0, 1.6, 2.0], [50.0, 1.6, 2.0], ear).map(|by| by.map(|c| (c * 1e6).round() / 1e6)), Some([0.0, 1.6, 2.0]), "nearest the head");
    assert_eq!(passing([-50.0, 1.6, 10.0], [50.0, 1.6, 10.0], ear), None, "10 m off is not close");
    assert_eq!(passing([-50.0, 1.6, 2.0], [-20.0, 1.6, 2.0], ear), None, "it has not reached the head yet");

    // Along +x, 2 m in front of the head, from 3 m to its left: within reach on its first frame.
    let by = BulletSpawn { id: 1, shooter: 7, item: ITEM_AK5, x: -300, y: 160, z: -200, vx: 30000, vy: 0, vz: 0, tick: 100, reach: 0 };
    let mut rounds = heard(&[by]);
    rounds.leaving(100.0);
    assert!(rounds.fly(100.0, Some((ear, None))).cracks.is_empty(), "not on its first frame");
    let cracks = rounds.fly(101.0, Some((ear, None))).cracks.clone();
    assert_eq!(cracks.len(), 1);
    assert!(cracks[0][0].abs() < 1e-3 && (cracks[0][2] + 2.0).abs() < 1e-6, "where it passed nearest: {cracks:?}");
    assert!(rounds.fly(101.5, Some((ear, None))).cracks.is_empty(), "once");

    let mut own = heard(&[by]);
    for tick in [100.0, 101.0, 102.0] {
        assert!(own.fly(tick, Some((ear, Some(7)))).cracks.is_empty(), "one's own round is not heard going by");
    }
    let mut far = heard(&[BulletSpawn { z: -1000, ..by }]);
    for tick in [100.0, 101.0, 102.0] {
        assert!(far.fly(tick, Some((ear, None))).cracks.is_empty(), "10 m off");
    }
}

#[test]
fn clearing_forgets_the_rounds_told_so_a_restarted_servers_ids_fly_again() {
    let mut rounds = heard(&[spawn(1)]);
    assert!(!rounds.fired(&spawn(1)), "told before");
    rounds.clear();
    assert!(rounds.fly(105.0, None).flying.is_empty(), "nothing is in the air");
    assert!(rounds.fired(&BulletSpawn { tick: 3, ..spawn(1) }), "a new server's round 1 is a new round");
    assert_eq!(at(&mut rounds, 4.0).len(), 1);
}

#[test]
fn a_client_that_never_flies_drops_rounds_whose_life_ran_out_as_snapshots_come() {
    let mut rounds = Rounds::default();
    let mut told = 0;
    for k in 0..600u32 {
        let tick = 100 + 2 * k;
        rounds.hear(&snapshot(tick, vec![BulletSpawn { id: k, tick, ..spawn(k) }, BulletSpawn { id: 10_000 + k, tick, item: ITEM_SNIPER, ..spawn(k) }], Vec::new()), |_| told += 1, |_| {});
    }
    assert_eq!(told, 1200, "every round is told, though none is flown");
    assert!(rounds.live.len() < 200, "those past their range are dropped: {} held", rounds.live.len());
    // One that had left, dropped by a snapshot, is said to be gone by the next frame.
    let mut rounds = heard(&[spawn(1)]);
    rounds.leaving(100.0);
    rounds.hear(&snapshot(400, Vec::new(), Vec::new()), |_| {}, |_| {});
    assert_eq!(rounds.fly(150.0, None).gone, [1]);
}
