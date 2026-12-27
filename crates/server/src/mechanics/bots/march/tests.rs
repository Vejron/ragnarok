use super::*;
use crate::game::{Crew, Drill, Game, TEAM_BOTS};
use crate::mechanics::for_tests::houses;
use crate::mechanics::seat;
use shared::consts::{KIND_PBV, KIND_STRF, KIND_TANK};
use shared::world::{WORLD_VERSION, WorldFile};

/// A flat world with a house over each `[min x, min z, max x, max z]`, metres.
fn town(over: &[[i32; 4]]) -> Game {
    let map = WorldFile { version: WORLD_VERSION, half_extent: 30_000, spawns: vec![[-25_000, -25_000]], collision: houses(over), ..Default::default() };
    Game::new(map, 0).unwrap()
}

/// A vehicle of `kind` at `at` facing `yaw`, with a bot at the wheel under orders to drive `route`.
fn driven(game: &mut Game, kind: u8, at: [f32; 2], yaw: f32, route: &[[f32; 2]]) -> u32 {
    let vid = crate::mechanics::park(&mut game.world, kind, at, yaw).unwrap();
    let id = game.add_bot([at[0] + 30.0, at[1]], TEAM_BOTS, vec![at]).unwrap();
    assert!(seat(&mut game.world, id, vid, DRIVER));
    let mut bot = game.world.entities.of_mut::<Bot>(id);
    (bot.crew, bot.march, bot.route, bot.next) = (Some(Crew { vehicle: vid, seat: DRIVER }), true, route.to_vec(), 0);
    vid
}

fn drill(game: &mut Game, vid: u32, drill: Drill) {
    let id = game.world.entities.of::<Seats>(vid).rider(DRIVER).unwrap();
    game.world.entities.of_mut::<Bot>(id).drill = drill;
}

fn place(game: &Game, vid: u32) -> [f32; 2] {
    let at = game.world.physics.car_pose(vid).unwrap().position;
    [at[0], at[2]]
}

/// Steps `seconds`, and says whether anything on wheels or tracks touched another, or a house, in them.
fn touches(game: &mut Game, seconds: f32) -> bool {
    (0..(seconds * TICK_RATE as f32) as u32).any(|_| {
        game.step();
        game.world.physics.car_impacts().iter().any(|impact| impact.other_car.is_some() || matches!(impact.object, Some(sim::Obj::Building(_))))
    })
}

#[test]
fn a_column_halted_in_a_street_between_houses_stands_in_it_and_nobody_touches() {
    // A street 9 m wide.
    let mut game = town(&[[-20, -160, -5, 20], [4, -160, 20, 20]]);
    let end = [-0.5, -230.0];
    let column = [(KIND_STRF, 40.0), (KIND_TANK, 60.0), (KIND_PBV, 80.0)].map(|(kind, z)| driven(&mut game, kind, [-0.5, z], 0.0, &[end]));
    for pair in column.windows(2) {
        drill(&mut game, pair[1], Drill { behind: Some(pair[0]), ..Drill::default() });
    }
    assert!(!touches(&mut game, 8.0));
    assert!(place(&game, column[0])[1] < -10.0, "the first of them is in the street: {:?}", place(&game, column[0]));
    // Whoever is in front stands still for longer than it takes the others to come up to it.
    drill(&mut game, column[0], Drill { halt: true, ..Drill::default() });
    assert!(!touches(&mut game, 12.0), "they stop behind it");
    for &vid in &column {
        assert!((place(&game, vid)[0] + 0.5).abs() < 1.5, "in the street: {:?}", place(&game, vid));
    }
    drill(&mut game, column[0], Drill::default());
    assert!(!touches(&mut game, 45.0), "and go on when it does");
    for &vid in &column {
        assert!(place(&game, vid)[1] < -170.0, "through it: {:?}", place(&game, vid));
    }
}

#[test]
fn two_tanks_that_meet_in_a_street_get_past_each_other() {
    // 13 m wide: they need 7 of it.
    let mut game = town(&[[-20, -100, -6, 100], [7, -100, 20, 100]]);
    let one = driven(&mut game, KIND_TANK, [0.5, 70.0], 0.0, &[[0.5, -140.0]]);
    let other = driven(&mut game, KIND_TANK, [0.5, -70.0], PI, &[[0.5, 140.0]]);
    let mut touched = 0;
    for _ in 0..40 {
        touched += u32::from(touches(&mut game, 1.0));
    }
    let (a, b) = (place(&game, one), place(&game, other));
    assert!(a[1] < -100.0 && b[1] > 100.0, "both are through: {a:?} and {b:?}");
    assert!(touched <= 1, "they touched in {touched} seconds of it");
}

#[test]
fn a_driver_that_has_to_back_out_does_not_back_into_the_friend_behind_it() {
    // A yard shut on three sides, and its way goes on behind the end of it.
    let mut game = town(&[[-5, -30, 5, -20], [-15, -30, -5, 0], [5, -30, 15, 0]]);
    let first = driven(&mut game, KIND_TANK, [0.0, -8.0], 0.0, &[[0.0, -60.0]]);
    let second = driven(&mut game, KIND_TANK, [0.0, 3.0], 0.0, &[[0.0, -60.0]]);
    let mut backed = false;
    for _ in 0..30 {
        for _ in 0..TICK_RATE {
            game.step();
            assert!(game.world.physics.car_impacts().iter().all(|impact| impact.other_car.is_none()), "{:?} and {:?}", place(&game, first), place(&game, second));
        }
        let id = game.world.entities.of::<Seats>(first).rider(DRIVER).unwrap();
        backed |= game.world.entities.of::<Bot>(id).walk.backs();
    }
    assert!(backed, "it was stuck and tried to get out");
}

#[test]
fn a_vehicle_with_its_engine_shot_out_stands_still_and_the_one_behind_it_goes_past_at_once() {
    let mut game = town(&[]);
    let first = driven(&mut game, KIND_TANK, [0.0, 0.0], 0.0, &[[0.0, -100.0]]);
    let second = driven(&mut game, KIND_STRF, [0.0, 25.0], 0.0, &[[0.0, -100.0]]);
    crate::mechanics::for_tests::hit_part(&mut game.world, first, shared::armor::Part::Engine.slot().unwrap(), 255.0);
    assert!(!touches(&mut game, 14.0), "it goes round it");
    let id = game.world.entities.of::<Seats>(first).rider(DRIVER).unwrap();
    assert!(!game.world.entities.of::<Bot>(id).walk.backs(), "it knows that it goes nowhere");
    assert!(place(&game, first)[1].abs() < 1.0 && place(&game, second)[1] < -40.0, "{:?} and {:?}", place(&game, first), place(&game, second));
}
