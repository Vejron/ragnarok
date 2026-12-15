//! Shots from the vehicle one drives drawn leaving its drawn barrel.

use super::*;
use shared::quat::{NO_TURN, about_y};

/// A hull sampled at the origin facing -z, drawn 1.5 m further on along -z and turned by `turn`
/// radians about +y.
fn hull(turn: f32) -> Hull {
    Hull { sampled: Pose { position: [0.0; 3], rotation: NO_TURN }, drawn: Pose { position: [0.0, 0.0, -1.5], rotation: about_y(turn) } }
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    distance(a, b) < 1e-4
}

#[test]
fn a_shell_from_the_hull_one_drives_leaves_its_drawn_barrel_and_closes_to_its_true_path() {
    let mut shells = Shells::default();
    // First seen 6 m ahead of the sampled hull, 2 m up: as the drawn hull carries it, 1.5 m on.
    assert!(near(shells.drawn(1, [0.0, 2.0, -6.0], Some(hull(0.0))), [0.0, 2.0, -7.5]));
    // Half way to `CLOSES`, half the offset is left; past it, none.
    assert!(near(shells.drawn(1, [0.0, 2.0, -6.0 - CLOSES / 2.0], Some(hull(0.0))), [0.0, 2.0, -6.75 - CLOSES / 2.0]));
    assert!(near(shells.drawn(1, [0.0, 2.0, -6.0 - CLOSES - 10.0], Some(hull(0.0))), [0.0, 2.0, -16.0 - CLOSES]));
}

#[test]
fn a_shell_from_a_turning_hull_leaves_the_barrel_as_it_is_drawn_turned() {
    let mut shells = Shells::default();
    // The drawn hull has turned a quarter left: a shell 6 m ahead of it is 6 m to its -x.
    let drawn = shells.drawn(1, [0.0, 2.0, -6.0], Some(hull(std::f32::consts::FRAC_PI_2)));
    assert!(near(drawn, [-6.0, 2.0, -1.5]), "{drawn:?}");
}

#[test]
fn a_shot_far_from_the_hull_or_with_nobody_driving_is_drawn_where_it_is() {
    let mut shells = Shells::default();
    assert_eq!(shells.drawn(1, [0.0, 2.0, -(NEAR + 5.0)], Some(hull(0.0))), [0.0, 2.0, -(NEAR + 5.0)]);
    assert_eq!(shells.drawn(2, [0.0, 2.0, -6.0], None), [0.0, 2.0, -6.0]);
    // What was decided at first sight holds, whoever drives later.
    assert_eq!(shells.drawn(2, [0.0, 2.0, -8.0], Some(hull(0.0))), [0.0, 2.0, -8.0]);
}

#[test]
fn a_shot_gone_is_forgotten_and_a_new_one_of_its_id_is_seen_afresh() {
    let mut shells = Shells::default();
    shells.drawn(1, [0.0, 2.0, -6.0], None);
    shells.retain(|id| id != 1);
    assert!(near(shells.drawn(1, [0.0, 2.0, -6.0], Some(hull(0.0))), [0.0, 2.0, -7.5]));
    shells.gone(1);
    assert_eq!(shells.drawn(1, [0.0, 2.0, -6.0], None), [0.0, 2.0, -6.0]);
}
