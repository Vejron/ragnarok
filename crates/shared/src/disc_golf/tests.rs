use super::*;
use crate::golf::strike;
use crate::items::{ITEM_DISC_DRIVER, ITEM_DISC_PUTTER, disc};

/// Flat ground at y = 0, and nothing else.
fn flat(from: [f32; 3], dir: [f32; 3], max: f32) -> Option<(f32, [f32; 3])> {
    if dir[1] >= 0.0 || from[1] < 0.0 {
        return None;
    }
    let t = -from[1] / dir[1];
    (t <= max).then_some((t, [0.0, 1.0, 0.0]))
}

/// Flat ground, and a wall across the way at z = -20, facing the thrower.
fn walled(from: [f32; 3], dir: [f32; 3], max: f32) -> Option<(f32, [f32; 3])> {
    let wall = (dir[2] < 0.0 && from[2] > -20.0).then(|| (-20.0 - from[2]) / dir[2]).filter(|t| *t <= max).map(|t| (t, [0.0, 0.0, 1.0]));
    match (wall, flat(from, dir, max)) {
        (Some(wall), Some(ground)) => Some(if wall.0 < ground.0 { wall } else { ground }),
        (wall, ground) => wall.or(ground),
    }
}

const DRY: fn(f32, f32) -> Option<f32> = |_, _| None;

/// A throw along -Z from a standing eye, on the flat: where it comes to lie, the highest it flew and
/// the furthest right of its line (+X) it got on the way.
fn thrown(item: u8, power: f32, error: i32, high: bool) -> ([f32; 3], f32, f32) {
    let disc = disc(item).unwrap();
    let mut flight = release(&disc, [0.0, 1.5, 0.0], 0.0, 0.0, strike(power, error), high, 0.0, &flat);
    let (mut apex, mut right) = (0.0f32, 0.0f32);
    for _ in 0..DISC_PATH_TICKS {
        if step(&disc, &mut flight, TICK_DT, &flat) == Met::Rest {
            break;
        }
        apex = apex.max(flight.position[1]);
        right = right.max(flight.position[0]);
    }
    assert_eq!(flight.velocity, [0.0; 3], "it lies still in the end");
    (flight.position, apex, right)
}

#[test]
fn a_full_drive_flies_about_ninety_metres_and_a_putt_a_quarter_of_it() {
    let (drive, apex, _) = thrown(ITEM_DISC_DRIVER, 1.0, 0, false);
    let (putt, putt_apex, _) = thrown(ITEM_DISC_PUTTER, 1.0, 0, false);
    println!("drive {drive:?} apex {apex}, putt {putt:?} apex {putt_apex}");
    assert!((80.0..110.0).contains(&-drive[2]), "a full drive went {} m", -drive[2]);
    assert!((18.0..30.0).contains(&-putt[2]), "a full putt went {} m", -putt[2]);
    assert!(apex < 12.0, "a flat drive stays under the trees' crowns, it rose to {apex} m");
    assert!(putt_apex < 3.5, "a putt stays low, it rose to {putt_apex} m");
}

#[test]
fn a_drive_turns_right_while_it_is_fast_and_fades_left_as_it_slows() {
    let (end, _, right) = thrown(ITEM_DISC_DRIVER, 1.0, 0, false);
    assert!(right > 0.3, "it turned {right} m to the right on the way");
    assert!(end[0] < -1.0, "it faded to end {} m to the left", -end[0]);
}

#[test]
fn a_putt_flies_all_but_straight() {
    let (end, ..) = thrown(ITEM_DISC_PUTTER, 1.0, 0, false);
    assert!(end[0].abs() < 1.5, "it ended {} m off its line", end[0]);
}

#[test]
fn let_go_early_is_a_hyzer_to_the_left_and_late_an_anhyzer_to_the_right() {
    let (pure, ..) = thrown(ITEM_DISC_DRIVER, 1.0, 0, false);
    let (early, ..) = thrown(ITEM_DISC_DRIVER, 1.0, -7, false);
    let (late, ..) = thrown(ITEM_DISC_DRIVER, 1.0, 7, false);
    println!("early {early:?} pure {pure:?} late {late:?}");
    assert!(early[0] < pure[0] - 5.0, "a hyzer ends well left: {} against {}", early[0], pure[0]);
    assert!(late[0] > pure[0] + 5.0, "an anhyzer ends well right: {} against {}", late[0], pure[0]);
}

#[test]
fn thrown_high_it_rises_higher() {
    let (_, flat_apex, _) = thrown(ITEM_DISC_DRIVER, 1.0, 0, false);
    let (_, high_apex, _) = thrown(ITEM_DISC_DRIVER, 1.0, 0, true);
    assert!(high_apex > flat_apex + 3.0, "{high_apex} m against {flat_apex} m");
}

#[test]
fn half_the_power_goes_well_short_and_an_overswing_a_little_long() {
    let (full, ..) = thrown(ITEM_DISC_DRIVER, 1.0, 0, false);
    let (half, ..) = thrown(ITEM_DISC_DRIVER, 0.5, 0, false);
    let (over, ..) = thrown(ITEM_DISC_DRIVER, 1.1, 0, false);
    println!("half {half:?} full {full:?} over {over:?}");
    assert!(-half[2] < -full[2] * 0.5);
    assert!(-over[2] > -full[2]);
}

#[test]
fn a_mishit_wobbles_and_falls_short() {
    let (full, ..) = thrown(ITEM_DISC_DRIVER, 1.0, 0, false);
    let (mishit, ..) = thrown(ITEM_DISC_DRIVER, 1.0, 12, false);
    println!("mishit {mishit:?}");
    assert!(-mishit[2] < -full[2] * 0.25, "it went {} m", -mishit[2]);
}

#[test]
fn a_disc_skids_a_little_where_it_lands_and_lies_still() {
    let disc = disc(ITEM_DISC_DRIVER).unwrap();
    let mut flight = release(&disc, [0.0, 1.5, 0.0], 0.0, 0.0, strike(1.0, 0), false, 0.0, &flat);
    let mut landed = None;
    for _ in 0..DISC_PATH_TICKS {
        match step(&disc, &mut flight, TICK_DT, &flat) {
            Met::Ground if landed.is_none() => landed = Some(flight.position),
            Met::Rest => break,
            _ => {}
        }
    }
    let landed = landed.expect("it came down");
    let skid = vec3::distance(landed, flight.position);
    assert!((0.2..8.0).contains(&skid), "it skidded {skid} m");
    assert!(flight.position[1] < 0.1, "it lies on the ground");
}

#[test]
fn a_disc_into_a_wall_drops_at_its_foot() {
    let disc = disc(ITEM_DISC_DRIVER).unwrap();
    let mut flight = release(&disc, [0.0, 1.5, 0.0], 0.0, 0.0, strike(1.0, 0), false, 0.0, &walled);
    let mut hit = false;
    for _ in 0..DISC_PATH_TICKS {
        match step(&disc, &mut flight, TICK_DT, &walled) {
            Met::Obstacle => hit = true,
            Met::Rest => break,
            _ => {}
        }
    }
    assert!(hit && flight.tumbling);
    assert!((-20.0..-10.0).contains(&flight.position[2]), "it lies {} m short of the wall", flight.position[2] + 20.0);
}

#[test]
fn the_path_ends_where_the_flight_does() {
    let disc = disc(ITEM_DISC_DRIVER).unwrap();
    let flight = release(&disc, [0.0, 1.5, 0.0], 0.0, 0.0, strike(1.0, 0), false, 0.0, &flat);
    let (points, flying) = path(&disc, flight, &flat, &DRY, 4);
    let (end, ..) = thrown(ITEM_DISC_DRIVER, 1.0, 0, false);
    assert_eq!(*points.last().unwrap(), end);
    assert!(flying > 10 && flying < points.len(), "{flying} of {} points are in the air", points.len());
    assert!(points.len() < 120, "{} points", points.len());
}

#[test]
fn the_path_stops_at_open_water() {
    let disc = disc(ITEM_DISC_DRIVER).unwrap();
    let flight = release(&disc, [0.0, 1.5, 0.0], 0.0, 0.0, strike(1.0, 0), false, 0.0, &flat);
    // A lake from 30 m out, its surface half a metre above the bed.
    let lake = |_: f32, z: f32| (z < -30.0).then_some(0.5);
    let (points, _) = path(&disc, flight, &flat, &lake, 4);
    let end = points.last().unwrap();
    assert!(end[2] < -30.0 && end[1] < 0.5 && end[2] > -95.0, "it ended at {end:?}");
}

#[test]
fn chains_catch_a_disc_from_the_side_and_from_above_but_not_one_passing_by() {
    let foot = [10.0, 2.0, -5.0];
    assert!(chains_meet(foot, [9.0, 3.0, -5.0], [10.1, 3.0, -5.0]), "into the chains from the side");
    assert!(chains_meet(foot, [9.6, 3.0, -5.2], [10.4, 3.0, -4.9]), "through them in one step");
    assert!(chains_meet(foot, [10.0, 3.6, -5.0], [10.05, 3.1, -5.0]), "dropping in from above");
    assert!(!chains_meet(foot, [9.0, 3.0, -4.5], [11.0, 3.0, -4.5]), "past them, half a metre wide");
    assert!(!chains_meet(foot, [9.0, 2.3, -5.0], [11.0, 2.3, -5.0]), "under the tray");
    assert!(!chains_meet(foot, [9.0, 3.6, -5.0], [11.0, 3.6, -5.0]), "over the band");
}

#[test]
fn a_caught_disc_lies_in_the_tray_on_the_side_it_came_from() {
    let at = caught_at([10.0, 2.0, -5.0], [0.0, -1.0, -8.0]);
    assert!(at[2] > -5.0 && at[2] < -5.0 + BASKET_RADIUS && at[0] == 10.0);
    assert!((at[1] - (2.0 + BASKET_TRAY)).abs() < 0.05);
}
