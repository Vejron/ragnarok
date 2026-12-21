//! A machine with two forms: the Skua folding between its jet and its robot.

use super::*;
use crate::entities::Health;
use crate::game::{Command, Game, Seat};
use crate::mechanics::vehicles::add_vehicle;
use shared::mounts::Show;
use shared::protocol::{InputFrame, KIND_SKUA, KIND_SKUA_ROBOT};
use shared::world::{WORLD_VERSION, WorldFile};
use tokio::sync::{mpsc, oneshot};

/// A flat world with a Skua landed in the middle of it and its pilot aboard, settled.
fn piloted() -> (Game, u32, u32, u32) {
    let map = WorldFile { version: WORLD_VERSION, half_extent: 30_000, spawns: vec![[-20_000, 6_000]], ..Default::default() };
    let mut game = Game::new(map, 0).unwrap();
    let vid = add_vehicle(&mut game.world, KIND_SKUA, [0.0, SKUA_RIDE_HEIGHT + 0.2, 0.0], 0.0);
    let pilot = join(&mut game);
    seat(&mut game, pilot, vid, 0);
    let mut seq = 0;
    hold(&mut game, pilot, &mut seq, 0, 90);
    (game, pilot, vid, seq)
}

fn join(game: &mut Game) -> u32 {
    let (outbox, inbox): (_, mpsc::Receiver<crate::game::Outgoing>) = mpsc::channel(4096);
    std::mem::forget(inbox);
    let (reply, mut response) = oneshot::channel();
    game.handle(Command::Join { outbox, reply, profile: Default::default() });
    response.try_recv().unwrap().unwrap()
}

fn seat(game: &mut Game, id: u32, vid: u32, index: usize) {
    game.world.entities.get_mut::<Seats>(vid).unwrap()[index] = Some(id);
    game.world.entities.get_mut::<Player>(id).unwrap().seat = Some(Seat { vehicle: vid, index, remote: false, from: None });
}

/// Feeds `ticks` frames of `buttons` from `id`, looking along -Z, stepping after each.
fn hold(game: &mut Game, id: u32, seq: &mut u32, buttons: u32, ticks: u32) {
    for _ in 0..ticks {
        *seq += 1;
        game.handle(Command::Input(id, 0, vec![InputFrame { seq: *seq, strafe: 0, forward: 0, yaw: 0, buttons, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
        game.step();
    }
}

fn kind(game: &Game, vid: u32) -> u8 {
    game.world.entities.of::<Vehicle>(vid).kind
}

/// The ticks a fold is drawn for.
const FOLD_TICKS: u32 = (SKUA_FOLD_SECONDS * TICK_RATE as f32) as u32 + 1;

#[test]
fn one_press_folds_once_and_holding_does_not_fold_again() {
    let (mut game, pilot, vid, mut seq) = piloted();
    hold(&mut game, pilot, &mut seq, BUTTON_FOLD, 2 * FOLD_TICKS);
    assert_eq!(kind(&game, vid), KIND_SKUA_ROBOT, "it folded, and stays folded while the button is held");
    assert_eq!(game.seen(vid).unwrap().kind.unwrap().kind, KIND_SKUA_ROBOT, "and everyone is told its new kind");
    // Let go and pressed again, it folds back.
    hold(&mut game, pilot, &mut seq, 0, 5);
    hold(&mut game, pilot, &mut seq, BUTTON_FOLD, 5);
    assert_eq!(kind(&game, vid), KIND_SKUA);
}

#[test]
fn a_second_press_waits_for_the_fold_to_be_done() {
    let (mut game, pilot, vid, mut seq) = piloted();
    hold(&mut game, pilot, &mut seq, BUTTON_FOLD, 5);
    hold(&mut game, pilot, &mut seq, 0, 5);
    hold(&mut game, pilot, &mut seq, BUTTON_FOLD, 5);
    assert_eq!(kind(&game, vid), KIND_SKUA_ROBOT, "half a second into the fold, a press does nothing");
    hold(&mut game, pilot, &mut seq, 0, FOLD_TICKS);
    hold(&mut game, pilot, &mut seq, BUTTON_FOLD, 5);
    assert_eq!(kind(&game, vid), KIND_SKUA, "once it is done, one folds it back");
}

#[test]
fn an_underrun_while_the_button_is_held_does_not_fold_twice() {
    let (mut game, pilot, vid, mut seq) = piloted();
    hold(&mut game, pilot, &mut seq, BUTTON_FOLD, FOLD_TICKS + 10);
    // No input arrives for a moment: the server goes on with the last frame it has, less the buttons
    // that are one press each. The fold's is left in it, so the press is not seen let go and made again.
    for _ in 0..8 {
        game.step();
    }
    hold(&mut game, pilot, &mut seq, BUTTON_FOLD, 30);
    assert_eq!(kind(&game, vid), KIND_SKUA_ROBOT, "one long press is one fold");
}

#[test]
fn a_fold_keeps_the_pilot_health_damage_and_fuel_and_stands_it_up_where_it_was() {
    let (mut game, pilot, vid, mut seq) = piloted();
    game.world.entities.of_mut::<Health>(vid).hp = 77;
    game.world.entities.of_mut::<Vehicle>(vid).fuel = 0.4;
    let before = game.world.physics.car_pose(vid).unwrap();
    hold(&mut game, pilot, &mut seq, BUTTON_FOLD, 1);
    hold(&mut game, pilot, &mut seq, 0, 3 * FOLD_TICKS);
    assert_eq!(kind(&game, vid), KIND_SKUA_ROBOT);
    assert_eq!(game.world.entities.of::<Health>(vid).hp, 77);
    assert!((game.world.entities.of::<Vehicle>(vid).fuel - 0.4).abs() < 0.01, "it burns its fuel on, and gains none");
    assert_eq!(game.world.entities.of::<Seats>(vid).rider(0), Some(pilot));
    assert_eq!(game.world.entities.of::<Player>(pilot).seat.map(|seat| seat.vehicle), Some(vid));
    let pose = game.world.physics.car_pose(vid).unwrap();
    assert!((pose.position[0] - before.position[0]).hypot(pose.position[2] - before.position[2]) < 0.5, "where it landed: {pose:?}");
    assert!(pose.up_y > 0.97 && pose.position[1] > SKUA_LEG_LENGTH, "stood up on its legs: {pose:?}");
}

#[test]
fn a_fast_jet_folds_only_high_up_and_the_robot_folds_at_any_speed() {
    let (mut game, pilot, vid, mut seq) = piloted();
    let pose = game.world.physics.car_pose(vid).unwrap();
    let fast = sim::CarMotion { linvel: [0.0, 0.0, -SKUA_TOP_SPEED], angvel: [0.0; 3], steer: 0.0, spin: 0.0 };
    // Flat out with too little room under it for the robot to slow down in.
    game.world.physics.set_car_state(vid, [0.0, SKUA_FOLD_CLEAR - 5.0, 150.0], pose.rotation, fast, Some(1.0));
    hold(&mut game, pilot, &mut seq, BUTTON_FOLD, 2);
    assert_eq!(kind(&game, vid), KIND_SKUA, "too fast so low");
    hold(&mut game, pilot, &mut seq, 0, 2);
    // Higher, it folds at that speed, and the robot's feet slow it.
    game.world.physics.set_car_state(vid, [0.0, SKUA_FOLD_CLEAR + 20.0, 150.0], pose.rotation, fast, Some(1.0));
    hold(&mut game, pilot, &mut seq, BUTTON_FOLD, 2);
    assert_eq!(kind(&game, vid), KIND_SKUA_ROBOT, "fast, with room under it");
    hold(&mut game, pilot, &mut seq, 0, FOLD_TICKS);
    let slowed = game.world.physics.car_pose(vid).unwrap();
    assert!(slowed.forward_speed < SKUA_TOP_SPEED - 40.0 && slowed.up_y > 0.97, "braking on its feet: {slowed:?}");
    // The robot folds back however fast and low it is, and the jet flies on at that speed.
    let quick = sim::CarMotion { linvel: [0.0, 0.0, -40.0], ..fast };
    game.world.physics.set_car_state(vid, [0.0, 10.0, 100.0], pose.rotation, quick, None);
    hold(&mut game, pilot, &mut seq, BUTTON_FOLD, 2);
    assert_eq!(kind(&game, vid), KIND_SKUA, "the robot at any speed");
    let flying = game.world.physics.car_pose(vid).unwrap();
    assert!(flying.forward_speed > 35.0, "it keeps its speed: {flying:?}");
}

#[test]
fn no_fold_while_rolled_over_or_wrecked() {
    let (mut game, pilot, vid, mut seq) = piloted();
    let pose = game.world.physics.car_pose(vid).unwrap();
    let fast = sim::CarMotion { linvel: [0.0; 3], angvel: [0.0; 3], steer: 0.0, spin: 0.0 };
    // On its side.
    let still = sim::CarMotion { linvel: [0.0; 3], ..fast };
    let side = std::f32::consts::FRAC_1_SQRT_2;
    game.world.physics.set_car_state(vid, [0.0, 40.0, 0.0], [0.0, 0.0, side, side], still, Some(0.0));
    hold(&mut game, pilot, &mut seq, BUTTON_FOLD, 1);
    assert_eq!(kind(&game, vid), KIND_SKUA, "rolled over");
    hold(&mut game, pilot, &mut seq, 0, 2);
    // Level again, but with its health gone.
    game.world.physics.set_car_state(vid, [0.0, 40.0, 0.0], pose.rotation, still, Some(0.0));
    game.world.entities.of_mut::<Health>(vid).hp = 0;
    hold(&mut game, pilot, &mut seq, BUTTON_FOLD, 1);
    assert_eq!(kind(&game, vid), KIND_SKUA, "wrecked");
}

#[test]
fn each_form_keeps_its_own_rounds_and_heat() {
    let (mut game, pilot, vid, mut seq) = piloted();
    let heat = |game: &Game, show: Show| game.world.entities.of::<Mounts>(vid).shown(show).unwrap().heat;
    hold(&mut game, pilot, &mut seq, BUTTON_FIRE, 40);
    let hot = heat(&game, Show::Guns);
    assert!(hot > 20.0, "the jet's cannon are hot from firing: {hot}");
    hold(&mut game, pilot, &mut seq, BUTTON_FOLD, 1);
    hold(&mut game, pilot, &mut seq, 0, 5);
    assert_eq!(kind(&game, vid), KIND_SKUA_ROBOT);
    assert_eq!(heat(&game, Show::Turret), 0.0, "the robot's own guns are cold");
    hold(&mut game, pilot, &mut seq, 0, FOLD_TICKS);
    hold(&mut game, pilot, &mut seq, BUTTON_FOLD, 1);
    hold(&mut game, pilot, &mut seq, 0, 3);
    assert_eq!(kind(&game, vid), KIND_SKUA);
    let now = heat(&game, Show::Guns);
    assert!(now > 0.0 && now <= hot, "folded back, the jet's cannon are as they were left, less what they have cooled since: {now} of {hot}");
}

#[test]
fn a_passenger_cannot_fold_and_nor_can_an_empty_one() {
    let (mut game, pilot, vid, mut seq) = piloted();
    // Out of the seat, with the button still down on the way.
    game.world.entities.get_mut::<Seats>(vid).unwrap()[0] = None;
    game.world.entities.get_mut::<Player>(pilot).unwrap().seat = None;
    hold(&mut game, pilot, &mut seq, BUTTON_FOLD, 5);
    assert_eq!(kind(&game, vid), KIND_SKUA);
}

#[test]
fn a_wreck_comes_back_as_the_kind_it_was_placed_as() {
    let (mut game, pilot, vid, mut seq) = piloted();
    hold(&mut game, pilot, &mut seq, BUTTON_FOLD, 1);
    hold(&mut game, pilot, &mut seq, 0, 2 * FOLD_TICKS);
    assert_eq!(kind(&game, vid), KIND_SKUA_ROBOT);
    crate::mechanics::vehicles::restore(&mut game.world, vid, false);
    assert_eq!(kind(&game, vid), KIND_SKUA, "put back as new, it is the jet it was placed as");
    assert_eq!(game.world.entities.of::<Mounts>(vid).defs.len(), vehicle_def(KIND_SKUA).mounts.len());
    assert!(game.world.entities.of::<Mounts>(vid).turret().is_none(), "with the jet's weapons");
    hold(&mut game, pilot, &mut seq, 0, 30);
    assert_eq!(kind(&game, vid), KIND_SKUA);
}
