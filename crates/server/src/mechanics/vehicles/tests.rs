use shared::vec3;
use super::*;
use crate::entities::{Health, HurtBy};
use crate::game::{Command, Game, Outgoing};
use sim::STANDING_Y;
use shared::protocol::{FLAG_LAMP, FLAG_SIREN, InputFrame, KIND_AIR_AMBULANCE, KIND_POLICE_HELI, KIND_DRONE, THRUST_AIR, THRUST_BOOST, THRUST_LIFT};
use shared::world::{Road, WORLD_VERSION, WorldFile};
use tokio::sync::{mpsc, oneshot};

/// A flat world with one road along X, and spawn points on it.
fn game() -> Game {
    let spawns: Vec<[i32; 2]> = [[-25_000, 0], [25_000, 0]].into_iter().chain((0..12).map(|i| [i * 2500 - 13_750, 0])).collect();
    let map = WorldFile {
        version: WORLD_VERSION,
        half_extent: 30_000,
        // Twelve spots in the middle for the cars, tanks, helicopter and walker, and one far out at each end
        // for the planes, all placed the way the editor would. Players start on the first six.
        placed_vehicles: crate::mechanics::for_tests::parked(&spawns, &[KIND_JEEP, KIND_SPORTS, KIND_JEEP, KIND_SPORTS, KIND_JEEP, KIND_SPORTS, KIND_ROADSTER, KIND_TANK, KIND_TANK, KIND_STRV, KIND_HELI, KIND_WALKER, KIND_PLANE, KIND_PLANE]),
        spawns,
        roads: vec![Road { width: 800, kind: 0, carried: false, points: vec![[-30_000, 0], [30_000, 0]], ..Default::default() }],
        ..Default::default()
    };
    
    Game::new(map, 0).unwrap()
}

fn join(game: &mut Game) -> (u32, mpsc::Receiver<Outgoing>) {
    let (outbox, inbox) = mpsc::channel(4096);
    let (reply, mut response) = oneshot::channel();
    game.handle(Command::Join { outbox, reply, profile: Default::default() });
    (response.try_recv().unwrap().unwrap(), inbox)
}

/// Feeds one frame per tick, with the frame counter owned by the caller.
fn press(game: &mut Game, id: u32, seq: &mut u32, axes: (i8, i8), buttons: u32, ticks: u32) {
    for _ in 0..ticks {
        *seq += 1;
        game.handle(Command::Input(id, 0, vec![InputFrame { seq: *seq, strafe: axes.0, forward: axes.1, yaw: 0, buttons, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
        game.step();
    }
}

/// Feeds one frame per tick with a helicopter pilot's collective lever at `lever` (0..=1), looking ahead.
fn collective(game: &mut Game, id: u32, seq: &mut u32, lever: f32, ticks: u32) {
    for _ in 0..ticks {
        *seq += 1;
        let collective = (lever * 255.0).round() as u8;
        game.handle(Command::Input(id, 0, vec![InputFrame { seq: *seq, collective, ..Default::default() }]));
        game.step();
    }
}

/// Settles the jitter buffer: two frames must queue before any is consumed.
fn idle(game: &mut Game, id: u32, seq: &mut u32, ticks: u32) {
    press(game, id, seq, (0, 0), 0, ticks);
}

fn move_player_next_to_a_car(game: &mut Game, id: u32) -> u32 {
    let (vid, _) = game.world.entities.all::<Vehicle>().next().unwrap();
    let pose = game.world.physics.car_pose(vid).unwrap();
    let mut player = game.world.entities.get_mut::<Player>(id).unwrap();
    player.character.position = [pose.position[0] + 2.0, STANDING_Y, pose.position[2]];
    vid
}

#[test]
fn use_boards_the_nearest_car_and_use_again_leaves() {
    let mut game = game();
    let (id, _inbox) = join(&mut game);
    let mut seq = 0;
    idle(&mut game, id, &mut seq, 30);
    let vid = move_player_next_to_a_car(&mut game, id);

    press(&mut game, id, &mut seq, (0, 0), BUTTON_USE, 1);
    idle(&mut game, id, &mut seq, 3);
    assert_eq!(game.world.entities.of::<Seats>(vid)[0], Some(id));
    assert!(game.seen_people(shared::protocol::KIND_SOLDIER).is_empty(), "a seated player is not a soldier on foot");
    assert_eq!(game.seen(id).unwrap().seated, Some(shared::replicated::Seated { vehicle: vid, seat: 0, step: 0 }));
    assert!(game.seen(id).unwrap().place.is_none(), "they are where their seat is");

    press(&mut game, id, &mut seq, (0, 0), BUTTON_USE, 1);
    idle(&mut game, id, &mut seq, 3);
    assert!(game.world.entities.of::<Seats>(vid).vacant());
    let states = game.seen_people(shared::protocol::KIND_SOLDIER);
    assert_eq!(states.len(), 1);
    // The soldier stands beside the car, not inside it.
    let pose = game.world.physics.car_pose(vid).unwrap();
    let place = states[0].1.place.unwrap();
    let (dx, dz) = (place.x as f32 / 100.0 - pose.position[0], place.z as f32 / 100.0 - pose.position[2]);
    assert!(dx.hypot(dz) > 1.5, "{dx} {dz}");
}

#[test]
fn a_player_out_of_reach_does_not_board() {
    let mut game = game();
    let (id, _inbox) = join(&mut game);
    let mut seq = 0;
    idle(&mut game, id, &mut seq, 30);
    game.world.entities.get_mut::<Player>(id).unwrap().character.position = [0.0, STANDING_Y, 15.0];
    press(&mut game, id, &mut seq, (0, 0), BUTTON_USE, 1);
    idle(&mut game, id, &mut seq, 3);
    assert!(game.world.entities.of::<Player>(id).seat.is_none());
}

#[test]
fn the_driver_steers_and_passengers_ride_along() {
    let mut game = game();
    let (driver, _a) = join(&mut game);
    let (rider, _b) = join(&mut game);
    let (mut seq_a, mut seq_b) = (0, 0);
    idle(&mut game, driver, &mut seq_a, 3);
    idle(&mut game, rider, &mut seq_b, 3);
    let vid = move_player_next_to_a_car(&mut game, driver);
    move_player_next_to_a_car(&mut game, rider);

    // Drivers board first so they take seat 0.
    press(&mut game, driver, &mut seq_a, (0, 0), BUTTON_USE, 1);
    idle(&mut game, driver, &mut seq_a, 3);
    press(&mut game, rider, &mut seq_b, (0, 0), BUTTON_USE, 1);
    idle(&mut game, rider, &mut seq_b, 3);
    assert_eq!(game.world.entities.of::<Seats>(vid)[..2], [Some(driver), Some(rider)]);

    let start = game.world.physics.car_pose(vid).unwrap().position;
    for _ in 0..180 {
        seq_a += 1;
        seq_b += 1;
        game.handle(Command::Input(driver, 0, vec![InputFrame { seq: seq_a, strafe: 0, forward: 127, yaw: 0, buttons: 0, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
        // A passenger's stick does nothing.
        game.handle(Command::Input(rider, 0, vec![InputFrame { seq: seq_b, strafe: 127, forward: -127, yaw: 0, buttons: 0, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
        game.step();
    }
    let end = game.world.physics.car_pose(vid).unwrap();
    let travelled = (end.position[0] - start[0]).hypot(end.position[2] - start[2]);
    assert!(travelled > 5.0, "the car drove {travelled} m");
    let rider_at = game.world.entities.of::<Player>(rider).character.position;
    assert_eq!(rider_at, end.position, "passengers move with the car");

    // Only the driver is told the car's exact motion, so they can predict it.
    let drive = game.told(driver, vid).and_then(|car| car.drive).expect("the driver gets the car's motion");
    let speed_cm = (drive.vx as f32).hypot(drive.vz as f32);
    assert!(speed_cm > 500.0, "driving at over 5 m/s: {drive:?}");
    assert_eq!(game.told(rider, vid).expect("the rider sees the car").drive, None);
}

#[test]
fn the_drivers_lamp_button_switches_the_lamps_for_everyone_and_leaving_puts_them_out() {
    let mut game = game();
    let (driver, _a) = join(&mut game);
    let (rider, _b) = join(&mut game);
    let (mut seq_a, mut seq_b) = (0, 0);
    idle(&mut game, driver, &mut seq_a, 3);
    idle(&mut game, rider, &mut seq_b, 3);
    let vid = move_player_next_to_a_car(&mut game, driver);
    move_player_next_to_a_car(&mut game, rider);
    press(&mut game, driver, &mut seq_a, (0, 0), BUTTON_USE, 1);
    idle(&mut game, driver, &mut seq_a, 3);
    press(&mut game, rider, &mut seq_b, (0, 0), BUTTON_USE, 1);
    idle(&mut game, rider, &mut seq_b, 3);
    let lit = |game: &Game| game.told(rider, vid).and_then(|car| car.flags).is_some_and(|flags| flags.flags & FLAG_LAMP != 0);
    assert!(!lit(&game), "the lamps start off");

    press(&mut game, driver, &mut seq_a, (0, 0), BUTTON_LAMP, 10);
    assert!(lit(&game), "held for ten ticks, the driver's press switched them on once");
    assert!(!game.world.entities.of::<Player>(driver).lamp, "and not the driver's own headlamp");
    press(&mut game, rider, &mut seq_b, (0, 0), BUTTON_LAMP, 2);
    assert!(lit(&game), "a passenger's press is their own headlamp's");
    assert!(game.world.entities.of::<Player>(rider).lamp);
    idle(&mut game, driver, &mut seq_a, 2);
    press(&mut game, driver, &mut seq_a, (0, 0), BUTTON_LAMP, 2);
    assert!(!lit(&game), "and off again");

    idle(&mut game, driver, &mut seq_a, 2);
    press(&mut game, driver, &mut seq_a, (0, 0), BUTTON_LAMP, 2);
    assert!(lit(&game));
    press(&mut game, driver, &mut seq_a, (0, 0), BUTTON_USE, 1);
    idle(&mut game, driver, &mut seq_a, 3);
    assert!(!lit(&game), "the driver got out and they went out");
}

#[test]
fn the_police_helicopters_pilot_switches_its_siren_for_everyone_and_it_stays_on_until_everyone_has_left() {
    let mut game = game();
    let vid = super::add_vehicle(&mut game.world, KIND_POLICE_HELI, [0.0, 1.35, 60.0], 0.0);
    let (pilot, _a) = join(&mut game);
    let (watcher, _b) = join(&mut game);
    let (mut seq, mut other) = (0, 0);
    idle(&mut game, pilot, &mut seq, 30);
    idle(&mut game, watcher, &mut other, 3);
    let pose = game.world.physics.car_pose(vid).unwrap();
    game.world.entities.get_mut::<Player>(pilot).unwrap().character.position = [pose.position[0] + 2.2, STANDING_Y, pose.position[2]];
    game.world.entities.get_mut::<Player>(watcher).unwrap().character.position = [pose.position[0] + 12.0, STANDING_Y, pose.position[2]];
    press(&mut game, pilot, &mut seq, (0, 0), BUTTON_USE, 1);
    idle(&mut game, pilot, &mut seq, 3);
    assert_eq!(game.world.entities.of::<Seats>(vid).rider(0), Some(pilot), "the pilot is at the controls");
    let sounding = |game: &Game| game.told(watcher, vid).and_then(|heli| heli.flags).is_some_and(|flags| flags.flags & FLAG_SIREN != 0);
    assert!(!sounding(&game), "the siren starts off");

    press(&mut game, pilot, &mut seq, (0, 0), BUTTON_SIREN, 10);
    idle(&mut game, pilot, &mut seq, 2);
    assert!(sounding(&game), "held for ten ticks, the press switched it on once, and those outside see it");
    press(&mut game, pilot, &mut seq, (0, 0), BUTTON_SIREN, 2);
    idle(&mut game, pilot, &mut seq, 2);
    assert!(!sounding(&game), "and off again");
    press(&mut game, pilot, &mut seq, (0, 0), BUTTON_SIREN, 2);
    idle(&mut game, pilot, &mut seq, 2);
    assert!(sounding(&game));
    press(&mut game, pilot, &mut seq, (0, 0), BUTTON_RELOAD, 1);
    idle(&mut game, pilot, &mut seq, 3);
    assert_eq!(game.world.entities.of::<Seats>(vid)[..], [None, Some(pilot)]);
    assert!(sounding(&game), "over at the door gun, the pilot leaves it on");
    press(&mut game, pilot, &mut seq, (0, 0), BUTTON_USE, 1);
    idle(&mut game, pilot, &mut seq, 3);
    assert!(!sounding(&game), "the pilot got out and it stopped");
}

#[test]
fn a_car_without_a_siren_has_none_to_switch() {
    let mut game = game();
    let (driver, _a) = join(&mut game);
    let mut seq = 0;
    idle(&mut game, driver, &mut seq, 3);
    let vid = move_player_next_to_a_car(&mut game, driver);
    press(&mut game, driver, &mut seq, (0, 0), BUTTON_USE, 1);
    idle(&mut game, driver, &mut seq, 3);
    assert!(!shared::vehicles::has_siren(game.world.entities.of::<Vehicle>(vid).kind));
    press(&mut game, driver, &mut seq, (0, 0), BUTTON_SIREN, 2);
    idle(&mut game, driver, &mut seq, 2);
    assert!(!game.world.entities.of::<Vehicle>(vid).siren);
}

#[test]
fn a_pilot_lifts_off_with_one_passenger() {
    let mut game = game();
    let (pilot, _a) = join(&mut game);
    let (rider, _b) = join(&mut game);
    let (third, _c) = join(&mut game);
    let (mut seq_a, mut seq_b, mut seq_c) = (0, 0, 0);
    for (id, seq) in [(pilot, &mut seq_a), (rider, &mut seq_b), (third, &mut seq_c)] {
        idle(&mut game, id, seq, 3);
    }
    let (vid, _) = game.world.entities.all::<Vehicle>().find(|(_, vehicle)| vehicle.kind == KIND_HELI).expect("a helicopter is placed");
    let start = game.world.physics.car_pose(vid).unwrap();
    for id in [pilot, rider, third] {
        game.world.entities.get_mut::<Player>(id).unwrap().character.position = [start.position[0] + 2.5, STANDING_Y, start.position[2]];
    }
    for (id, seq) in [(pilot, &mut seq_a), (rider, &mut seq_b), (third, &mut seq_c)] {
        press(&mut game, id, seq, (0, 0), BUTTON_USE, 1);
        idle(&mut game, id, seq, 3);
    }
    assert_eq!(game.world.entities.of::<Seats>(vid)[..], [Some(pilot), Some(rider)], "two seats, and the pilot first");
    assert!(game.world.entities.of::<Player>(third).seat.is_none());

    // With the lever up, the rotor spins up before it lifts off, then it climbs.
    collective(&mut game, pilot, &mut seq_a, 1.0, 60);
    let spinning = game.world.physics.car_pose(vid).unwrap();
    assert!(spinning.position[1] < start.position[1] + 0.5, "still on the ground at {}", spinning.position[1]);
    collective(&mut game, pilot, &mut seq_a, 1.0, 60 * 5);
    let end = game.world.physics.car_pose(vid).unwrap();
    assert!(end.position[1] > start.position[1] + 12.0, "climbed from {} to {}", start.position[1], end.position[1]);
    assert_eq!(game.world.entities.of::<Player>(rider).character.position, end.position, "the passenger goes up with it");
    let drive = game.told(pilot, vid).and_then(|heli| heli.drive).expect("the pilot gets the motion");
    assert!(drive.vy > 500, "climbing at over 5 m/s: {drive:?}");
    let thrust = game.told(pilot, vid).and_then(|heli| heli.thrust).expect("everyone is told the rotor's speed");
    assert!(thrust.air > 245, "{thrust:?}");

    // The lever where it hovers: it settles and holds its height.
    collective(&mut game, pilot, &mut seq_a, HELI_HOVER_LEVER, 60 * 6);
    let hover = game.world.physics.car_pose(vid).unwrap();
    collective(&mut game, pilot, &mut seq_a, HELI_HOVER_LEVER, 60);
    let later = game.world.physics.car_pose(vid).unwrap();
    assert!((later.position[1] - hover.position[1]).abs() < 0.5, "hovering: {} -> {}", hover.position[1], later.position[1]);
}

#[test]
fn a_pilot_who_moves_to_another_seat_leaves_the_helicopter_hovering_and_one_who_gets_out_stops_it() {
    let mut game = game();
    let (pilot, _a) = join(&mut game);
    let mut seq = 0;
    idle(&mut game, pilot, &mut seq, 3);
    let (vid, _) = game.world.entities.all::<Vehicle>().find(|(_, vehicle)| vehicle.kind == KIND_HELI).expect("a helicopter is placed");
    let start = game.world.physics.car_pose(vid).unwrap();
    game.world.entities.get_mut::<Player>(pilot).unwrap().character.position = [start.position[0] + 2.5, STANDING_Y, start.position[2]];
    press(&mut game, pilot, &mut seq, (0, 0), BUTTON_USE, 1);
    idle(&mut game, pilot, &mut seq, 3);
    collective(&mut game, pilot, &mut seq, 1.0, 60 * 5);
    collective(&mut game, pilot, &mut seq, HELI_HOVER_LEVER, 60 * 2);
    let up = game.world.physics.car_pose(vid).unwrap();
    assert!(up.position[1] > start.position[1] + 10.0, "airborne: {up:?}");

    // Over to the gunner's seat: nobody flies it, and it holds itself where it was.
    press(&mut game, pilot, &mut seq, (0, 0), BUTTON_RELOAD, 1);
    idle(&mut game, pilot, &mut seq, 3);
    assert_eq!(game.world.entities.of::<Seats>(vid)[..], [None, Some(pilot)]);
    idle(&mut game, pilot, &mut seq, 60 * 8);
    let held = game.world.physics.car_pose(vid).unwrap();
    let moved = (held.position[0] - up.position[0]).hypot(held.position[2] - up.position[2]);
    let speed = vec3::length(held.velocity);
    assert!((held.position[1] - up.position[1]).abs() < 3.0 && moved < 30.0 && speed < 1.0 && held.up_y > 0.99, "hovering: {up:?} -> {held:?}");
    assert!(game.world.physics.car_thrust(vid).unwrap().0 > 0.95, "its engine runs on");

    // Back to the controls, and it answers its pilot again.
    press(&mut game, pilot, &mut seq, (0, 0), BUTTON_RELOAD, 1);
    idle(&mut game, pilot, &mut seq, 3);
    assert_eq!(game.world.entities.of::<Seats>(vid)[..], [Some(pilot), None]);
    collective(&mut game, pilot, &mut seq, 1.0, 60 * 2);
    assert!(game.world.physics.car_pose(vid).unwrap().position[1] > held.position[1] + 5.0, "the lever up climbs it");

    // Out of it altogether: the engine stops and it comes down.
    press(&mut game, pilot, &mut seq, (0, 0), BUTTON_USE, 1);
    idle(&mut game, pilot, &mut seq, 3);
    assert!(game.world.entities.of::<Seats>(vid).vacant(), "the pilot got out");
    idle(&mut game, pilot, &mut seq, 60 * 3);
    assert!(game.world.physics.car_thrust(vid).unwrap().0 < 0.9, "its rotor runs down: {:?}", game.world.physics.car_thrust(vid));
}

/// An air ambulance settled on its skids clear of everything, and `people` players standing at its door.
#[allow(clippy::type_complexity)]
fn ambulance_crew(game: &mut Game, people: usize) -> (u32, Vec<(u32, u32, mpsc::Receiver<Outgoing>)>) {
    let vid = super::add_vehicle(&mut game.world, KIND_AIR_AMBULANCE, [0.0, 1.3, 60.0], 0.0);
    let mut crew: Vec<(u32, u32, mpsc::Receiver<Outgoing>)> = (0..people)
        .map(|_| {
            let (id, inbox) = join(game);
            (id, 0, inbox)
        })
        .collect();
    for (id, seq, _) in &mut crew {
        idle(game, *id, seq, 30);
    }
    let pose = game.world.physics.car_pose(vid).unwrap();
    for (id, seq, _) in &mut crew {
        game.world.entities.get_mut::<Player>(*id).unwrap().character.position = [pose.position[0] + 2.2, STANDING_Y, pose.position[2]];
        press(game, *id, seq, (0, 0), BUTTON_USE, 1);
        idle(game, *id, seq, 3);
    }
    (vid, crew)
}

#[test]
fn an_air_ambulance_takes_a_pilot_and_three_passengers_up_and_a_fifth_stays_behind() {
    let mut game = game();
    let (vid, mut crew) = ambulance_crew(&mut game, 5);
    let aboard: Vec<Option<u32>> = crew[..4].iter().map(|(id, ..)| Some(*id)).collect();
    assert_eq!(game.world.entities.of::<Seats>(vid)[..], aboard[..], "four seats, and the pilot first");
    assert!(game.world.entities.of::<Player>(crew[4].0).seat.is_none());

    let start = game.world.physics.car_pose(vid).unwrap();
    let (pilot, seq, _) = &mut crew[0];
    collective(&mut game, *pilot, seq, 1.0, 60 * 7);
    let end = game.world.physics.car_pose(vid).unwrap();
    assert!(end.position[1] > start.position[1] + 10.0, "climbed from {} to {}", start.position[1], end.position[1]);
    let told = game.told(*pilot, vid).expect("the pilot is told of it");
    assert!(told.thrust.as_ref().is_some_and(|thrust| thrust.air > 240), "with the rotor's speed: {:?}", told.thrust);
    assert!(told.drive.as_ref().is_some_and(|drive| drive.vy > 400), "and its motion: {:?}", told.drive);
    assert!(told.turret.is_none() && told.arms.is_none(), "and of no gun");
    for (id, ..) in &crew[..4] {
        assert_eq!(game.world.entities.of::<Player>(*id).character.position, end.position, "everyone aboard goes up with it");
    }
}

#[test]
fn nobody_aboard_an_air_ambulance_can_fire_though_they_carry_a_gun() {
    let mut game = game();
    let (vid, mut crew) = ambulance_crew(&mut game, 4);
    for (id, seq, _) in &mut crew {
        {
            let mut player = game.world.entities.of_mut::<Player>(*id);
            player.hands.hotbar[0] = shared::protocol::ItemSlot { item: shared::items::ITEM_AK5, count: 1, ammo: 30 };
            player.hands.selected = Some(0);
            assert!(player.seat.is_some_and(|seat| seat.vehicle == vid));
        }
        press(&mut game, *id, seq, (0, 0), BUTTON_FIRE, 30);
        assert_eq!(game.world.entities.of::<Player>(*id).hands.hotbar[0].ammo, 30, "not a round gone");
        assert!(game.seen_projectiles().is_empty(), "and nothing in the air");
    }
}

#[test]
fn everyone_gets_out_of_an_air_ambulance_clear_of_its_cabin_and_tail() {
    let mut game = game();
    let (vid, mut crew) = ambulance_crew(&mut game, 4);
    for (id, seq, _) in &mut crew {
        press(&mut game, *id, seq, (0, 0), BUTTON_USE, 1);
        idle(&mut game, *id, seq, 3);
        let out = game.world.entities.of::<Player>(*id).character.position;
        assert!(game.world.entities.of::<Player>(*id).seat.is_none());
        let pose = game.world.physics.car_pose(vid).unwrap();
        let (x, z) = (out[0] - pose.position[0], out[2] - pose.position[2]);
        assert!(x.abs() > AIR_AMBULANCE_HALF_EXTENTS[0] + CAPSULE_RADIUS, "beside the cabin, not in it or under the tail: {x} {z}");
        assert!(out[1] < pose.position[1] + 1.0, "on the ground, not up by the rotor: {out:?}");
    }
}

#[test]
fn leaving_the_game_frees_the_seat() {
    let mut game = game();
    let (id, _inbox) = join(&mut game);
    let mut seq = 0;
    idle(&mut game, id, &mut seq, 30);
    let vid = move_player_next_to_a_car(&mut game, id);
    press(&mut game, id, &mut seq, (0, 0), BUTTON_USE, 1);
    idle(&mut game, id, &mut seq, 3);
    assert_eq!(game.world.entities.of::<Seats>(vid)[0], Some(id));
    game.handle(Command::Leave(id));
    assert!(game.world.entities.of::<Seats>(vid).vacant());
}

#[test]
fn a_car_on_its_roof_is_put_back_on_its_wheels() {
    let mut game = game();
    let (vid, _) = game.world.entities.all::<Vehicle>().next().unwrap();
    let pose = game.world.physics.car_pose(vid).unwrap();
    // Flip it by resetting the body upside down.
    game.world.physics.set_car_roll(vid, std::f32::consts::PI, [pose.position[0], 1.5, pose.position[2]]);
    for _ in 0..(UNFLIP_TICKS + 240) {
        game.step();
    }
    assert!(game.world.physics.car_pose(vid).unwrap().up_y > 0.9);
}

#[test]
fn a_fallen_walker_is_stood_on_its_feet_and_unhurt() {
    let mut game = game();
    let vid = game.world.entities.all::<Vehicle>().find(|(_, vehicle)| vehicle.kind == KIND_WALKER).unwrap().0;
    let hp = game.world.entities.of::<Health>(vid).hp;
    let pose = game.world.physics.car_pose(vid).unwrap();
    // On its back, its hull on the ground, where its get-up pull cannot turn it.
    game.world.physics.set_car_roll(vid, std::f32::consts::PI, [pose.position[0], 1.3, pose.position[2]]);
    for _ in 0..(UNFLIP_TICKS + 5 * TICK_RATE) {
        game.step();
    }
    let after = game.world.physics.car_pose(vid).unwrap();
    let ground = game.world.map.ground.height_at(after.position[0], after.position[2]);
    assert!(after.up_y > 0.95, "back on its feet: {after:?}");
    assert!(after.position[1] > ground + WALKER_LEG_LENGTH - 1.0, "standing, not sunk: {after:?}");
    assert!(game.world.entities.of::<Health>(vid).hp + 10 >= hp, "standing up did not hurt it: {} of {hp}", game.world.entities.of::<Health>(vid).hp);
}

#[test]
fn a_driven_car_knocks_back_a_player_in_its_way() {
    let mut game = game();
    let (driver, _a) = join(&mut game);
    let (victim, _b) = join(&mut game);
    let (mut seq_a, mut seq_b) = (0, 0);
    idle(&mut game, driver, &mut seq_a, 3);
    idle(&mut game, victim, &mut seq_b, 3);
    let vid = move_player_next_to_a_car(&mut game, driver);
    press(&mut game, driver, &mut seq_a, (0, 0), BUTTON_USE, 1);
    idle(&mut game, driver, &mut seq_a, 3);
    assert_eq!(game.world.entities.of::<Seats>(vid)[0], Some(driver));

    // Stand the victim 12 m ahead of the nose.
    let pose = game.world.physics.car_pose(vid).unwrap();
    let (sin, cos) = pose.yaw().sin_cos();
    let ahead = [-sin, -cos];
    let spot = [pose.position[0] + ahead[0] * 12.0, STANDING_Y, pose.position[2] + ahead[1] * 12.0];
    game.world.entities.get_mut::<Player>(victim).unwrap().character.position = spot;

    let mut peak_knock: f32 = 0.0;
    let mut hopped = false;
    let mut lowest_hp = PLAYER_MAX_HP;
    let mut was_down = false;
    for _ in 0..240 {
        seq_a += 1;
        seq_b += 1;
        game.handle(Command::Input(driver, 0, vec![InputFrame { seq: seq_a, strafe: 0, forward: 127, yaw: 0, buttons: 0, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
        game.handle(Command::Input(victim, 0, vec![InputFrame { seq: seq_b, strafe: 0, forward: 0, yaw: 0, buttons: 0, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
        game.step();
        let character = game.world.entities.of::<Player>(victim).character;
        peak_knock = peak_knock.max(character.knock[0].hypot(character.knock[1]));
        hopped |= character.position[1] > STANDING_Y + 0.3;
        was_down |= character.down > 0;
        lowest_hp = lowest_hp.min(game.world.entities.of::<crate::entities::Health>(victim).hp);
    }
    assert!(lowest_hp < PLAYER_MAX_HP, "a car at speed hurts: lowest hp {lowest_hp}");
    assert!(peak_knock > KNOCK_MIN_PUSH, "peak knockback {peak_knock}");
    assert!(hopped, "a hit sends the player up");
    assert!(was_down, "a car at full speed knocks them down");
    let character = game.world.entities.of::<Player>(victim).character;
    let moved = (character.position[0] - spot[0]) * ahead[0] + (character.position[2] - spot[2]) * ahead[1];
    assert!(moved > 2.0, "thrown {moved} m along the car's heading");
    assert!(game.world.entities.of::<Player>(victim).seat.is_none());
    // And it shows on the wire.
    assert!(game.seen(victim).is_some());
}

/// A driver in a car and a second player standing on its roof.
struct RoofScene {
    vid: u32,
    driver: u32,
    rider: u32,
    /// Where the car started, `[x, z]`.
    start: [f32; 2],
    /// The next input sequence numbers of the driver and the rider.
    seqs: (u32, u32),
    _inboxes: (mpsc::Receiver<Outgoing>, mpsc::Receiver<Outgoing>),
}

fn driver_and_roof_rider(game: &mut Game) -> RoofScene {
    let (driver, a) = join(game);
    let (rider, b) = join(game);
    let (mut seq_a, mut seq_b) = (0, 0);
    idle(game, driver, &mut seq_a, 3);
    idle(game, rider, &mut seq_b, 3);
    let vid = move_player_next_to_a_car(game, driver);
    press(game, driver, &mut seq_a, (0, 0), BUTTON_USE, 1);
    idle(game, driver, &mut seq_a, 3);
    let pose = game.world.physics.car_pose(vid).unwrap();
    // Drop the rider on the roof; it settles a tick or two later.
    let top = pose.position[1] + JEEP_HALF_EXTENTS[1] + STANDING_Y + 0.05;
    game.world.entities.get_mut::<Player>(rider).unwrap().character.position = [pose.position[0], top, pose.position[2]];
    for _ in 0..30 {
        seq_a += 1;
        seq_b += 1;
        game.handle(Command::Input(driver, 0, vec![InputFrame { seq: seq_a, strafe: 0, forward: 0, yaw: 0, buttons: 0, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
        game.handle(Command::Input(rider, 0, vec![InputFrame { seq: seq_b, strafe: 0, forward: 0, yaw: 0, buttons: 0, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
        game.step();
    }
    RoofScene { vid, driver, rider, start: [pose.position[0], pose.position[2]], seqs: (seq_a, seq_b), _inboxes: (a, b) }
}

#[test]
fn a_player_on_the_roof_rides_along() {
    let mut game = game();
    let RoofScene { vid, driver, rider, start, seqs: (mut seq_a, mut seq_b), .. } = driver_and_roof_rider(&mut game);
    assert_eq!(game.world.entities.of::<Player>(rider).character.ride, vid, "standing on the roof");
    for _ in 0..240 {
        seq_a += 1;
        seq_b += 1;
        game.handle(Command::Input(driver, 0, vec![InputFrame { seq: seq_a, strafe: 0, forward: 127, yaw: 0, buttons: 0, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
        game.handle(Command::Input(rider, 0, vec![InputFrame { seq: seq_b, strafe: 0, forward: 0, yaw: 0, buttons: 0, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
        game.step();
    }
    let car = game.world.physics.car_pose(vid).unwrap();
    let on = game.world.entities.of::<Player>(rider).character;
    let travelled = (car.position[0] - start[0]).hypot(car.position[2] - start[1]);
    assert!(travelled > 8.0, "the car drove {travelled} m");
    assert_eq!(on.ride, vid);
    let apart = (on.position[0] - car.position[0]).hypot(on.position[2] - car.position[2]);
    assert!(apart < 1.5, "the rider is {apart} m from the car's centre");
    assert!(on.position[1] > car.position[1] + 0.8, "still on top: {:?} vs {:?}", on.position, car.position);
    assert_eq!(game.world.entities.of::<Player>(rider).hit_cooldown, 0, "a rider is never run over by their own car");
}

#[test]
fn jumping_off_a_moving_car_keeps_its_speed() {
    let mut game = game();
    let RoofScene { vid, driver, rider, seqs: (mut seq_a, mut seq_b), .. } = driver_and_roof_rider(&mut game);
    for _ in 0..180 {
        seq_a += 1;
        seq_b += 1;
        game.handle(Command::Input(driver, 0, vec![InputFrame { seq: seq_a, strafe: 0, forward: 127, yaw: 0, buttons: 0, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
        game.handle(Command::Input(rider, 0, vec![InputFrame { seq: seq_b, strafe: 0, forward: 0, yaw: 0, buttons: 0, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
        game.step();
    }
    let speed = game.world.physics.car_pose(vid).unwrap().velocity;
    let speed = speed[0].hypot(speed[2]);
    assert!(speed > 6.0, "the car is moving at {speed}");
    seq_a += 1;
    seq_b += 1;
    game.handle(Command::Input(driver, 0, vec![InputFrame { seq: seq_a, strafe: 0, forward: 127, yaw: 0, buttons: 0, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
    game.handle(Command::Input(rider, 0, vec![InputFrame { seq: seq_b, strafe: 0, forward: 0, yaw: 0, buttons: BUTTON_JUMP, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
    game.step();
    // The jitter buffer holds one frame back, so the jump is applied on the next tick.
    seq_a += 1;
    seq_b += 1;
    game.handle(Command::Input(driver, 0, vec![InputFrame { seq: seq_a, strafe: 0, forward: 127, yaw: 0, buttons: 0, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
    game.handle(Command::Input(rider, 0, vec![InputFrame { seq: seq_b, strafe: 0, forward: 0, yaw: 0, buttons: 0, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
    game.step();
    let left = game.world.entities.of::<Player>(rider).character;
    assert_eq!(left.ride, 0);
    assert!(!left.grounded);
    let knock = left.knock[0].hypot(left.knock[1]);
    assert!((knock - speed).abs() < 2.0, "carries {knock} m/s of the car's {speed}");
}

#[test]
fn a_tank_has_a_driver_a_gunner_and_a_machine_gunner_and_no_fourth_seat() {
    let mut game = game();
    let vid = game.world.entities.all::<Vehicle>().find(|(_, vehicle)| vehicle.kind == KIND_TANK).unwrap().0;
    let pose = game.world.physics.car_pose(vid).unwrap();
    let mut crew = Vec::new();
    for _ in 0..4 {
        let (id, inbox) = join(&mut game);
        crew.push((id, inbox, 0));
    }
    for (id, _, seq) in &mut crew {
        idle(&mut game, *id, seq, 3);
    }
    for (id, _, seq) in &mut crew {
        game.world.entities.get_mut::<Player>(*id).unwrap().character.position = [pose.position[0] + 2.5, STANDING_Y, pose.position[2]];
        press(&mut game, *id, seq, (0, 0), BUTTON_USE, 1);
        idle(&mut game, *id, seq, 3);
    }
    let seated: Vec<_> = crew.iter().map(|(id, ..)| game.world.entities.of::<Player>(*id).seat.map(|seat| (seat.vehicle, seat.index))).collect();
    assert_eq!(seated, [Some((vid, 0)), Some((vid, 1)), Some((vid, 2)), None], "three seats, the fourth stays outside");
    let state = game.seen(vid).unwrap();
    assert_eq!(game.seen_riders(vid).len(), 3);
    assert!(state.turret.is_some() && state.pintle.is_some(), "a tank reports its turret and its roof gun");
}

#[test]
fn a_lone_crewman_can_switch_round_every_seat() {
    let mut game = game();
    let vid = game.world.entities.all::<Vehicle>().find(|(_, vehicle)| vehicle.kind == KIND_TANK).unwrap().0;
    let pose = game.world.physics.car_pose(vid).unwrap();
    let (id, _inbox) = join(&mut game);
    let mut seq = 0;
    idle(&mut game, id, &mut seq, 3);
    game.world.entities.get_mut::<Player>(id).unwrap().character.position = [pose.position[0] + 2.5, STANDING_Y, pose.position[2]];
    press(&mut game, id, &mut seq, (0, 0), BUTTON_USE, 1);
    idle(&mut game, id, &mut seq, 3);
    assert_eq!(game.world.entities.of::<Seats>(vid)[..3], [Some(id), None, None]);

    press(&mut game, id, &mut seq, (0, 0), BUTTON_RELOAD, 1);
    idle(&mut game, id, &mut seq, 3);
    assert_eq!(game.world.entities.of::<Seats>(vid)[..3], [None, Some(id), None]);
    assert_eq!(game.world.entities.of::<Player>(id).seat, Some(Seat { vehicle: vid, index: 1, remote: false, from: None }));

    press(&mut game, id, &mut seq, (0, 0), BUTTON_RELOAD, 1);
    idle(&mut game, id, &mut seq, 3);
    assert_eq!(game.world.entities.of::<Seats>(vid)[..3], [None, None, Some(id)]);

    press(&mut game, id, &mut seq, (0, 0), BUTTON_RELOAD, 1);
    idle(&mut game, id, &mut seq, 3);
    assert_eq!(game.world.entities.of::<Seats>(vid)[..3], [Some(id), None, None]);
}

#[test]
fn a_full_tank_has_nowhere_to_switch_to() {
    let mut game = game();
    let vid = game.world.entities.all::<Vehicle>().find(|(_, vehicle)| vehicle.kind == KIND_TANK).unwrap().0;
    let pose = game.world.physics.car_pose(vid).unwrap();
    let mut crew = Vec::new();
    for _ in 0..3 {
        let (id, inbox) = join(&mut game);
        crew.push((id, inbox, 0));
    }
    for (id, _, seq) in &mut crew {
        idle(&mut game, *id, seq, 3);
        game.world.entities.get_mut::<Player>(*id).unwrap().character.position = [pose.position[0] + 2.5, STANDING_Y, pose.position[2]];
        press(&mut game, *id, seq, (0, 0), BUTTON_USE, 1);
        idle(&mut game, *id, seq, 3);
    }
    let (first, _, seq) = &mut crew[0];
    press(&mut game, *first, seq, (0, 0), BUTTON_RELOAD, 1);
    idle(&mut game, *first, seq, 3);
    let seats = game.world.entities.of::<Seats>(vid);
    assert_eq!(seats[..3], [Some(crew[0].0), Some(crew[1].0), Some(crew[2].0)]);
}

/// Two cars off the road, `a` facing -Z towards the flank of `b` 12 m ahead, settled.
fn two_cars(game: &mut Game) -> (u32, u32) {
    let mut cars = game.world.entities.all::<Vehicle>().filter(|(_, v)| v.kind == KIND_JEEP).map(|(id, _)| id);
    let (a, b) = (cars.next().unwrap(), cars.next().unwrap());
    game.world.physics.reset_car(a, [15.0, 1.0, 30.0], 0.0);
    game.world.physics.reset_car(b, [15.0, 1.0, 18.0], std::f32::consts::FRAC_PI_2);
    for _ in 0..60 {
        Vehicles.on_tick(&mut game.world, TICK_DT);
    }
    (a, b)
}

/// Steps the vehicles until `ticks` have passed, and returns the crash and scrape events seen.
fn crash_events(game: &mut Game, ticks: u32) -> Vec<ShotEvent> {
    let mut seen = vec![];
    for _ in 0..ticks {
        Vehicles.on_tick(&mut game.world, TICK_DT);
        seen.extend(game.world.shots.drain(..).filter(|shot| shot.weapon == WEAPON_CRASH || shot.weapon == WEAPON_SCRAPE));
    }
    seen
}

#[test]
fn ramming_a_car_hurts_both_and_blames_the_driver() {
    let mut game = game();
    let (id, _inbox) = join(&mut game);
    let (a, b) = two_cars(&mut game);
    game.world.entities.get_mut::<Seats>(a).unwrap()[0] = Some(id);
    game.world.entities.get_mut::<Player>(id).unwrap().seat = Some(Seat { vehicle: a, index: 0, remote: false, from: None });
    game.world.physics.kick_car(a, [0.0, 0.0, -22.0]);
    let events = crash_events(&mut game, 60);
    let (rammer, rammed) = (&game.world.entities.of::<Vehicle>(a), &game.world.entities.of::<Vehicle>(b));
    let hp = |vid| game.world.entities.of::<Health>(vid).hp;
    assert!(hp(a) < vehicle_hp(KIND_JEEP) && hp(b) < vehicle_hp(KIND_JEEP), "{} {}", hp(a), hp(b));
    assert!(rammer.damage[DAMAGE_FRONT] > 50, "the rammer's nose: {:?}", rammer.damage);
    // `b` faces -X, so its left side faces +Z, where `a` came from.
    assert!(rammed.damage[DAMAGE_LEFT] > 50 && rammed.damage[DAMAGE_RIGHT] == 0, "the rammed car's flank: {:?}", rammed.damage);
    assert_eq!(game.world.entities.get::<HurtBy>(b), Some(&HurtBy(id)));
    assert!(events.iter().any(|shot| shot.shooter == a && shot.weapon == WEAPON_CRASH), "{events:?}");
    let hit = events.iter().find(|shot| shot.weapon == WEAPON_CRASH).unwrap();
    assert!((hit.z as f32 / 100.0 - 19.0).abs() < 2.0, "where they met: {hit:?}");
}

#[test]
fn a_nudge_does_no_harm() {
    let mut game = game();
    let (a, b) = two_cars(&mut game);
    game.world.physics.kick_car(a, [0.0, 0.0, -3.0]);
    let events = crash_events(&mut game, 300);
    assert_eq!((game.world.entities.of::<Health>(a).hp, game.world.entities.of::<Health>(b).hp), (vehicle_hp(KIND_JEEP), vehicle_hp(KIND_JEEP)));
    assert_eq!(game.world.entities.of::<Vehicle>(b).damage, [0; shared::protocol::DAMAGE_SLOTS]);
    assert!(events.iter().all(|shot| shot.weapon != WEAPON_CRASH), "{events:?}");
}

#[test]
fn a_wheel_takes_a_hit_beside_it_and_a_wreck_comes_back_whole() {
    let mut damage = [0; shared::protocol::DAMAGE_SLOTS];
    // Just behind the front left wheel, on the left side.
    dent(KIND_JEEP, &mut damage, [-JEEP_HALF_EXTENTS[0], 0.0, -JEEP_AXLE_Z + 0.4], 15.0);
    assert!(damage[DAMAGE_LEFT] > 100 && damage[DAMAGE_RIGHT] == 0, "{damage:?}");
    assert!(damage[DAMAGE_WHEELS] > 100, "the front left wheel: {damage:?}");
    assert_eq!(damage[DAMAGE_WHEELS + 3], 0, "the far rear wheel is untouched: {damage:?}");
    dent(KIND_JEEP, &mut damage, [-JEEP_HALF_EXTENTS[0], 0.0, -JEEP_AXLE_Z], 30.0);
    assert_eq!(damage[DAMAGE_WHEELS], shared::protocol::WHEEL_GONE, "a second hit takes it off: {damage:?}");

    let mut game = game();
    let (a, _) = two_cars(&mut game);
    game.world.entities.get_mut::<Vehicle>(a).unwrap().damage = damage;
    game.world.entities.insert(a, HurtBy(7));
    super::super::combat::damage_vehicle(&mut game.world, a, 255, None);
    for _ in 0..DOOM_TICKS + WRECK_TICKS + 2 {
        Vehicles.on_tick(&mut game.world, TICK_DT);
    }
    assert_eq!((game.world.entities.of::<Health>(a).hp, game.world.entities.of::<Vehicle>(a).damage), (vehicle_hp(KIND_JEEP), [0; shared::protocol::DAMAGE_SLOTS]));
    assert!(game.world.entities.get::<HurtBy>(a).is_none(), "nobody is blamed for a fresh one");
}

#[test]
fn gunfire_at_a_wheel_bends_it_and_a_second_round_takes_it_off_but_the_middle_is_safe() {
    let mut game = game();
    let (a, b) = two_cars(&mut game);
    let pose = game.world.physics.car_pose(a).unwrap();
    let kind = game.world.entities.of::<Vehicle>(a).kind;
    let front_left = wheel_spots(kind)[0];
    // A revolver round (35) on the front left wheel bends it; two sniper rounds (90) take it off.
    let at = pose.world_point([front_left[0], 0.0, front_left[1]]);
    shoot_wheels(&mut game.world, a, at, 35.0, BULLET_WHEEL_REACH);
    let first = game.world.entities.of::<Vehicle>(a).damage[DAMAGE_WHEELS];
    assert!(first > 40, "one round bends it: {first}");
    assert_eq!(game.world.entities.of::<Vehicle>(a).damage[DAMAGE_WHEELS + 3], 0);
    shoot_wheels(&mut game.world, a, at, 90.0, BULLET_WHEEL_REACH);
    shoot_wheels(&mut game.world, a, at, 90.0, BULLET_WHEEL_REACH);
    assert_eq!(game.world.entities.of::<Vehicle>(a).damage[DAMAGE_WHEELS], shared::protocol::WHEEL_GONE);
    // Fire into the middle of the car: no wheel is within a bullet's reach.
    let middle = game.world.physics.car_pose(b).unwrap().position;
    shoot_wheels(&mut game.world, b, middle, 90.0, BULLET_WHEEL_REACH);
    assert_eq!(game.world.entities.of::<Vehicle>(b).damage[DAMAGE_WHEELS..DAMAGE_WHEELS + 4], [0; 4]);
}

#[test]
fn a_pilot_and_a_gunner_take_a_plane_off_and_a_third_stays_behind() {
    let mut game = game();
    let (vid, _) = game.world.entities.all::<Vehicle>().find(|(_, vehicle)| vehicle.kind == KIND_PLANE).expect("a plane is placed");
    let start = game.world.physics.car_pose(vid).unwrap();
    let mut crew = Vec::new();
    for _ in 0..3 {
        let (id, inbox) = join(&mut game);
        crew.push((id, inbox, 0));
    }
    for (id, _, seq) in &mut crew {
        idle(&mut game, *id, seq, 3);
        game.world.entities.get_mut::<Player>(*id).unwrap().character.position = [start.position[0], STANDING_Y, start.position[2] + 3.0];
        press(&mut game, *id, seq, (0, 0), BUTTON_USE, 1);
        idle(&mut game, *id, seq, 3);
    }
    let seated: Vec<_> = crew.iter().map(|(id, ..)| game.world.entities.of::<Player>(*id).seat.map(|seat| seat.index)).collect();
    assert_eq!(seated, [Some(0), Some(1), None], "a pilot, a gunner, and nobody else");
    let state = game.seen(vid).unwrap();
    assert_eq!(state.arms, Some(shared::replicated::Arms { shots: 0, heat: 0, rear_heat: 0, bombs: PLANE_BOMBS, flags: 0 }), "the plane reports its weapons");

    // Space for full throttle and a little back stick (S) to lift off, along the road.
    let (pilot, gunner, mut seq) = (crew[0].0, crew[1].0, crew[0].2);
    let yaw = shared::quant::to_mrad(start.yaw());
    for _ in 0..60 * 7 {
        seq += 1;
        game.handle(Command::Input(pilot, 0, vec![InputFrame { seq, strafe: 0, forward: -90, yaw, buttons: BUTTON_JUMP, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
        game.step();
    }
    let flying = game.world.physics.car_pose(vid).unwrap();
    assert!(flying.position[1] > start.position[1] + 5.0 && flying.forward_speed > PLANE_STALL_SPEED, "{start:?} -> {flying:?}");
    assert_eq!(game.world.entities.of::<Player>(gunner).character.position, flying.position, "the gunner goes up with it");
    assert!(game.told(pilot, vid).and_then(|plane| plane.drive).is_some(), "the pilot predicts the plane");
}

#[test]
fn a_gentle_landing_does_no_harm() {
    let mut game = game();
    let (vid, _) = game.world.entities.all::<Vehicle>().find(|(_, vehicle)| vehicle.kind == KIND_PLANE).unwrap();
    let pose = game.world.physics.car_pose(vid).unwrap();
    // Coming in at 22 m/s and sinking at a metre and a half a second.
    game.world.physics.set_car_dive(vid, [pose.position[0], 3.0, pose.position[2]], pose.yaw(), -0.07, 22.0);
    let events = crash_events(&mut game, 180);
    assert_eq!(game.world.entities.of::<Health>(vid).hp, vehicle_hp(KIND_PLANE), "{events:?}");
    let landed = game.world.physics.car_pose(vid).unwrap();
    assert!(landed.up_y > 0.95 && landed.position[1] < 1.5, "{landed:?}");
}

#[test]
fn flying_a_plane_into_the_ground_wrecks_it() {
    let mut game = game();
    let (vid, _) = game.world.entities.all::<Vehicle>().find(|(_, vehicle)| vehicle.kind == KIND_PLANE).unwrap();
    let pose = game.world.physics.car_pose(vid).unwrap();
    // Diving at 45° and 30 m/s, a few metres up.
    game.world.physics.set_car_dive(vid, [pose.position[0], 6.0, pose.position[2]], pose.yaw(), -0.8, 30.0);
    for _ in 0..120 {
        Vehicles.on_tick(&mut game.world, TICK_DT);
    }
    assert!(game.world.entities.dead(vid), "hp {}", game.world.entities.of::<Health>(vid).hp);
}

/// The player `id` climbed into the driver's seat of `vid` by its door and settled there.
fn drive(game: &mut Game, id: u32, seq: &mut u32, vid: u32) {
    let kind = game.world.entities.of::<Vehicle>(vid).kind;
    let (_, door) = shared::vehicles::door_of(kind, 0).unwrap();
    let spot = game.world.physics.car_pose(vid).unwrap().world_point(door.spot());
    game.world.entities.get_mut::<Player>(id).unwrap().character.position = [spot[0], STANDING_Y, spot[2]];
    press(game, id, seq, (0, 0), BUTTON_USE, 1);
    idle(game, id, seq, 3);
    assert_eq!(game.world.entities.of::<Seats>(vid)[0], Some(id));
    // It drives only once in, after the climb.
    idle(game, id, seq, (STEP_OUT_S * TICK_RATE as f32) as u32 + 10);
}

#[test]
fn a_sentinel_driver_hops_on_run_and_brakes_on_jump() {
    let mut game = game();
    let (id, _inbox) = join(&mut game);
    let mut seq = 0;
    idle(&mut game, id, &mut seq, 30);
    let at = game.world.entities.get::<Player>(id).unwrap().character.position;
    let position = start_position(&game.world, KIND_SCANNER, at[0] + 12.0, at[2]).unwrap();
    let vid = add_vehicle(&mut game.world, KIND_SCANNER, position, 0.0);
    idle(&mut game, id, &mut seq, 30);
    drive(&mut game, id, &mut seq, vid);

    // Rolling forward, then braking on jump: it stays on its wheels.
    press(&mut game, id, &mut seq, (0, 127), 0, 60);
    let ground = game.world.physics.car_pose(vid).unwrap().position[1];
    let moving = vec3::length(game.world.physics.car_pose(vid).unwrap().velocity);
    assert!(moving > 5.0, "{moving}");
    press(&mut game, id, &mut seq, (0, 0), BUTTON_JUMP, 40);
    let controls = game.world.entities.of::<Vehicle>(vid).controls;
    assert!(controls.handbrake && !controls.hop && !controls.boost, "{controls:?}");
    let pose = game.world.physics.car_pose(vid).unwrap();
    assert!(pose.position[1] < ground + 0.3, "it stays on its wheels: {} from {ground}", pose.position[1]);
    assert!(vec3::length(pose.velocity) < moving - 3.0, "it brakes: {} from {moving}", vec3::length(pose.velocity));

    // Run hops it off the ground, and the lift nozzles drain the tank.
    press(&mut game, id, &mut seq, (0, 0), BUTTON_RUN, 30);
    let controls = game.world.entities.of::<Vehicle>(vid).controls;
    assert!(controls.hop && !controls.boost && !controls.handbrake && controls.lift == 0.0, "{controls:?}");
    assert!(game.world.physics.car_pose(vid).unwrap().position[1] > ground + 2.0, "it hopped");
    let thrust = game.seen(vid).unwrap().thrust.expect("a Sentinel sends its tank");
    assert_eq!(thrust.flags, THRUST_LIFT);
    assert!(thrust.air < 255, "hovering drains the tank: {}", thrust.air);
    // Only a kind with a tank carries one (a car's boost, a hen's stamina, a helicopter's rotor speed), and a drone its battery.
    assert!(game.seen_vehicles().iter().filter(|(_, v)| { let kind = v.kind.as_ref().unwrap().kind; kind != KIND_DRONE && shared::vehicles::vehicle_def(kind).spec.tank.is_none() }).all(|(_, v)| v.thrust.is_none()));
}

#[test]
fn a_gullwing_driver_brakes_on_jump_and_boosts_on_run() {
    let mut game = game();
    let (id, _inbox) = join(&mut game);
    let mut seq = 0;
    idle(&mut game, id, &mut seq, 30);
    let (vid, _) = game.world.entities.all::<Vehicle>().find(|(_, vehicle)| vehicle.kind == KIND_ROADSTER).expect("a Gullwing is placed");
    // In by the driver's gull wing.
    drive(&mut game, id, &mut seq, vid);

    press(&mut game, id, &mut seq, (0, 0), BUTTON_RUN, 30);
    let controls = game.world.entities.of::<Vehicle>(vid).controls;
    assert!(controls.boost && !controls.hop && !controls.handbrake, "{controls:?}");
    assert_eq!(game.seen(vid).unwrap().thrust.expect("a Gullwing sends its boost").flags, THRUST_BOOST);
    let ground = game.world.physics.car_pose(vid).unwrap().position[1];
    let moving = vec3::length(game.world.physics.car_pose(vid).unwrap().velocity);
    assert!(moving > 5.0, "{moving}");

    press(&mut game, id, &mut seq, (0, 0), BUTTON_JUMP, 60);
    let controls = game.world.entities.of::<Vehicle>(vid).controls;
    assert!(controls.handbrake && !controls.hop, "{controls:?}");
    let pose = game.world.physics.car_pose(vid).unwrap();
    assert!(pose.position[1] < ground + 0.3, "it stays on its wheels: {} from {ground}", pose.position[1]);
    assert!(vec3::length(pose.velocity) < moving - 3.0, "it brakes: {} from {moving}", vec3::length(pose.velocity));
}

/// A game with one pine just in front of where a vehicle of `kind` is set down facing it, and the
/// vehicle's speed (m/s) one tick before and the tick the tree fell, and what it lost the tick before
/// that, which is only the brake of a vehicle with nobody in it.
fn drive_into_a_pine(kind: u8, speed: f32) -> Option<(f32, f32, f32)> {
    use shared::world::{ObjId, TREE_PINE, Tree};
    let map = WorldFile {
        version: WORLD_VERSION,
        half_extent: 30_000,
        spawns: (0..14).map(|i| [i * 2500 - 15_000, 20_000]).collect(),
        placed_vehicles: vec![shared::world::PlacedVehicle { kind, at: [0, 20_000], yaw: 0.0 }],
        trees: vec![Tree { x: 1500, z: 100, base: 0, height: 1600, crown: 300, kind: TREE_PINE, solid: true }],
        tree_ids: vec![ObjId { col: 2, row: 3, index: 0 }],
        ..Default::default()
    };
    let mut game = Game::new(map, 0).unwrap();
    let vid = game.world.entities.all::<Vehicle>().find(|(_, vehicle)| vehicle.kind == kind).unwrap().0;
    game.world.physics.reset_car(vid, [15.0, 1.3, 3.55 + sim::half_extents(kind)[2]], 0.0);
    for _ in 0..60 {
        Vehicles.on_tick(&mut game.world, TICK_DT);
    }
    game.world.physics.kick_car(vid, [0.0, 0.0, -speed]);
    let flat = |velocity: [f32; 3]| velocity[0].hypot(velocity[2]);
    let mut braked = 0.0;
    for _ in 0..120 {
        let before = flat(game.world.physics.car_pose(vid)?.velocity);
        Vehicles.on_tick(&mut game.world, TICK_DT);
        let after = flat(game.world.physics.car_pose(vid)?.velocity);
        if !game.world.destroyed.is_empty() {
            return Some((before, after, braked));
        }
        braked = before - after;
    }
    None
}

#[test]
fn a_tank_and_an_amv_plow_through_a_tree_without_slowing() {
    for (kind, speed) in [(KIND_TANK, 10.0), (KIND_AMV, 10.0), (KIND_AMV, 7.0)] {
        let (before, after, braked) = drive_into_a_pine(kind, speed).expect("it felled the pine");
        // It loses no more than its own brake takes off it each tick.
        assert!(before - after < braked + 0.05, "{kind} at {speed}: {before} -> {after}, against {braked} the tick before");
    }
}

#[test]
fn a_jeep_is_jolted_by_the_tree_it_fells() {
    let (before, after, _) = drive_into_a_pine(KIND_JEEP, 20.0).expect("the jeep felled the pine");
    assert!(after < before * 0.8, "{before} -> {after}");
}

/// As `drive_into_a_pine`, with a fence or wall of `line` across the vehicle's way in 3 m pieces
/// instead of the pine: its speeds one tick before and the tick the first piece broke, and what it
/// lost the tick before that.
fn drive_into_a_line(kind: u8, speed: f32, line: u8) -> Option<(f32, f32, f32)> {
    let points: Vec<[i32; 2]> = (0..=10).map(|i| [i * 300, 100]).collect();
    let map = WorldFile {
        version: WORLD_VERSION,
        half_extent: 30_000,
        spawns: (0..14).map(|i| [i * 2500 - 15_000, 20_000]).collect(),
        placed_vehicles: vec![shared::world::PlacedVehicle { kind, at: [0, 20_000], yaw: 0.0 }],
        lines: vec![(2, 3, shared::world::Line { kind: line, base: vec![0; points.len()], points, end: true })],
        ..Default::default()
    };
    let mut game = Game::new(map, 0).unwrap();
    let vid = game.world.entities.all::<Vehicle>().find(|(_, vehicle)| vehicle.kind == kind).unwrap().0;
    game.world.physics.reset_car(vid, [15.0, 1.3, 3.55 + sim::half_extents(kind)[2]], 0.0);
    for _ in 0..60 {
        Vehicles.on_tick(&mut game.world, TICK_DT);
    }
    game.world.physics.kick_car(vid, [0.0, 0.0, -speed]);
    let flat = |velocity: [f32; 3]| velocity[0].hypot(velocity[2]);
    let mut braked = 0.0;
    for _ in 0..120 {
        let before = flat(game.world.physics.car_pose(vid)?.velocity);
        Vehicles.on_tick(&mut game.world, TICK_DT);
        let after = flat(game.world.physics.car_pose(vid)?.velocity);
        if !game.world.destroyed.is_empty() {
            assert!(game.world.destroyed.iter().all(|felled| matches!(felled.object, Obj::Line(id) if (id.col, id.row) == (2, 3))));
            return Some((before, after, braked));
        }
        braked = before - after;
    }
    None
}

#[test]
fn a_car_breaks_the_fence_it_drives_through_and_barely_slows() {
    use shared::world::{LINE_FENCE, LINE_FENCE_HIGH};
    for line in [LINE_FENCE, LINE_FENCE_HIGH] {
        let (before, after, braked) = drive_into_a_line(KIND_JEEP, 10.0, line).expect("the jeep broke the fence");
        let lost = before - after - braked;
        assert!(lost > 0.2 && lost < 1.0, "{before} -> {after}, against {braked} the tick before");
    }
    // Slowly too, braking as it comes: a fence is in no vehicle's way.
    assert!(drive_into_a_line(KIND_JEEP, 6.0, LINE_FENCE).is_some());
    // A tank does not feel it at all.
    let (before, after, braked) = drive_into_a_line(KIND_TANK, 8.0, LINE_FENCE).expect("the tank broke the fence");
    assert!(before - after < braked + 0.05, "{before} -> {after}, against {braked} the tick before");
}

#[test]
fn a_fast_car_breaks_a_low_wall_and_a_slow_one_stops_at_it() {
    use shared::world::{LINE_WALL, LINE_WALL_HIGH};
    let (before, after, _) = drive_into_a_line(KIND_JEEP, 20.0, LINE_WALL).expect("the jeep broke the wall");
    assert!(after < before * 0.8 && after > before * 0.4, "{before} -> {after}");
    assert_eq!(drive_into_a_line(KIND_JEEP, 3.0, LINE_WALL), None, "too slow to break it");
    assert_eq!(drive_into_a_line(KIND_JEEP, 20.0, LINE_WALL_HIGH), None, "a high wall stands");
    // A tank goes through either without slowing.
    let (before, after, braked) = drive_into_a_line(KIND_TANK, 8.0, LINE_WALL_HIGH).expect("the tank broke the wall");
    assert!(before - after < braked + 0.05, "{before} -> {after}, against {braked} the tick before");
}

#[test]
fn a_hen_driver_leaps_on_jump_and_the_snapshot_carries_its_stamina() {
    let mut game = game();
    let (id, _inbox) = join(&mut game);
    let mut seq = 0;
    idle(&mut game, id, &mut seq, 30);
    let ground = game.world.map.ground.height_at(0.0, 60.0);
    let vid = add_vehicle(&mut game.world, KIND_HEN, [0.0, ground + drop_height(KIND_HEN), 60.0], 0.0);
    idle(&mut game, id, &mut seq, 60);
    let stand = game.world.physics.car_pose(vid).unwrap().position[1];
    let state = game.seen(vid).unwrap();
    assert_eq!(state.thrust.map(|thrust| thrust.air), Some(255), "a hen sends its stamina, full");
    assert_eq!(state.arms.map(|arms| arms.bombs), Some(HEN_EGGS), "and its clutch");

    let pose = game.world.physics.car_pose(vid).unwrap();
    game.world.entities.get_mut::<Player>(id).unwrap().character.position = [pose.position[0], STANDING_Y + ground, pose.position[2] + 3.0];
    press(&mut game, id, &mut seq, (0, 0), BUTTON_USE, 1);
    idle(&mut game, id, &mut seq, 3);
    assert_eq!(game.world.entities.of::<Seats>(vid)[0], Some(id));

    press(&mut game, id, &mut seq, (0, 0), BUTTON_JUMP, 20);
    let controls = game.world.entities.of::<Vehicle>(vid).controls;
    assert!(controls.hop && !controls.handbrake && controls.lift == 0.0 && !controls.boost, "{controls:?}");
    assert!(game.world.physics.car_pose(vid).unwrap().position[1] > stand + 2.0, "it leapt");
    let thrust = game.seen(vid).unwrap().thrust.unwrap();
    assert!(thrust.flags & THRUST_AIR != 0 && thrust.flags & THRUST_LIFT != 0 && thrust.air < 255, "{thrust:?}");
}

mod doors;

#[test]
fn troops_in_a_strf_leave_by_the_rear_ramp() {
    use shared::protocol::KIND_STRF;
    let mut game = game();
    let (id, _inbox) = join(&mut game);
    let mut seq = 0;
    idle(&mut game, id, &mut seq, 30);
    let vid = add_vehicle(&mut game.world, KIND_STRF, [0.0, STRF_RIDE_HEIGHT + 0.2, 30.0], 0.0);
    idle(&mut game, id, &mut seq, 60);
    game.world.entities.get_mut::<Seats>(vid).unwrap()[3] = Some(id);
    game.world.entities.get_mut::<Player>(id).unwrap().seat = Some(crate::game::Seat { vehicle: vid, index: 3, remote: false, from: None });
    idle(&mut game, id, &mut seq, 3);

    press(&mut game, id, &mut seq, (0, 0), BUTTON_USE, 1);
    idle(&mut game, id, &mut seq, 3);
    assert!(game.world.entities.of::<Seats>(vid).vacant());
    let pose = game.world.physics.car_pose(vid).unwrap();
    let at = game.world.entities.of::<Player>(id).character.position;
    // Behind the tail, in line with the hull: the hull faces -Z, so behind is +Z.
    let (dx, dz) = (at[0] - pose.position[0], at[2] - pose.position[2]);
    assert!(dz > STRF_HALF_EXTENTS[2] && dx.abs() < 0.5, "out of the ramp: {dx} {dz}");
}

#[test]
fn troops_in_a_pbv_leave_by_the_rear_doors() {
    use shared::protocol::KIND_PBV;
    let mut game = game();
    let (id, _inbox) = join(&mut game);
    let mut seq = 0;
    idle(&mut game, id, &mut seq, 30);
    let vid = add_vehicle(&mut game.world, KIND_PBV, [0.0, PBV_RIDE_HEIGHT + 0.2, 30.0], 0.0);
    idle(&mut game, id, &mut seq, 60);
    game.world.entities.get_mut::<Seats>(vid).unwrap()[3] = Some(id);
    game.world.entities.get_mut::<Player>(id).unwrap().seat = Some(crate::game::Seat { vehicle: vid, index: 3, remote: false, from: None });
    idle(&mut game, id, &mut seq, 3);

    press(&mut game, id, &mut seq, (0, 0), BUTTON_USE, 1);
    idle(&mut game, id, &mut seq, 3);
    assert!(game.world.entities.of::<Seats>(vid).vacant());
    let pose = game.world.physics.car_pose(vid).unwrap();
    let at = game.world.entities.of::<Player>(id).character.position;
    // Behind the tail, in line with the hull: the hull faces -Z, so behind is +Z.
    let (dx, dz) = (at[0] - pose.position[0], at[2] - pose.position[2]);
    assert!(dz > PBV_HALF_EXTENTS[2] && dx.abs() < 0.5, "out of the doors: {dx} {dz}");
}

#[test]
fn a_snowracer_driven_nose_first_into_the_ground_comes_off_unhurt_where_a_jeep_would_not() {
    let slam = |kind: u8| {
        let mut game = game();
        let vid = add_vehicle(&mut game.world, kind, [15.0, 8.0, 30.0], 0.0);
        // Pointed steeply down, at 25 m/s along its nose.
        game.world.physics.set_car_dive(vid, [15.0, 8.0, 30.0], 0.0, -1.0, 25.0);
        let events = crash_events(&mut game, 120);
        let crashed = events.iter().any(|shot| shot.shooter == vid && shot.weapon == WEAPON_CRASH);
        (crashed, game.world.entities.of::<Health>(vid).hp, game.world.entities.of::<Vehicle>(vid).damage)
    };
    let (jeep_crashed, jeep_hp, _) = slam(KIND_JEEP);
    assert!(jeep_crashed && jeep_hp < vehicle_hp(KIND_JEEP), "it is a crash that hurts a jeep: {jeep_hp}");
    let (crashed, hp, damage) = slam(KIND_SNOWRACER);
    assert!(crashed, "the sled crashes too");
    assert_eq!((hp, damage), (vehicle_hp(KIND_SNOWRACER), [0; shared::protocol::DAMAGE_SLOTS]), "but takes no harm");
}

/// A `kind` let go level, `height` m over where it rests on flat ground: its health once it has
/// landed, its wheels' damage, and whether the landing was a crash.
fn dropped(kind: u8, height: f32) -> (u8, [u8; 4], bool) {
    let mut game = game();
    let vid = add_vehicle(&mut game.world, kind, [15.0, 2.0, 30.0], 0.0);
    crash_events(&mut game, 120);
    let rest = game.world.physics.car_pose(vid).unwrap().position[1];
    game.world.physics.reset_car(vid, [15.0, rest + height, 30.0], 0.0);
    let events = crash_events(&mut game, 300);
    let wheels = std::array::from_fn(|wheel| game.world.entities.of::<Vehicle>(vid).damage[DAMAGE_WHEELS + wheel]);
    (game.world.entities.of::<Health>(vid).hp, wheels, events.iter().any(|shot| shot.shooter == vid && shot.weapon == WEAPON_CRASH))
}

#[test]
fn a_car_that_lands_hard_on_its_wheels_is_unhurt_and_a_long_fall_still_hurts_it() {
    // Five metres down onto its belly: a jump off a bank, which its springs and underbody take.
    for kind in [KIND_SPORTS, KIND_ROADSTER, KIND_SCANNER, KIND_GOLF_CART, KIND_JEEP, KIND_TECHNICAL, KIND_BUS] {
        assert_eq!(dropped(kind, 5.0), (vehicle_hp(kind), [0; 4], false), "kind {kind}");
    }
    // Off a cliff, it does not.
    let (hp, wheels, crashed) = dropped(KIND_SPORTS, 40.0);
    assert!(crashed && hp < vehicle_hp(KIND_SPORTS) && wheels.iter().any(|&wheel| wheel > 0), "{hp} {wheels:?}");
}

#[test]
fn a_plane_dropped_flat_onto_its_wheels_is_hurt_as_before() {
    let (hp, _, crashed) = dropped(KIND_PLANE, 5.0);
    assert!(crashed && hp < vehicle_hp(KIND_PLANE), "{hp}");
}

#[test]
fn a_low_car_driven_fast_over_a_kerb_is_unhurt() {
    use shared::world::CollisionMesh;
    // A slab a quarter of a metre high across the way, 40 m deep, so that a car braking to a stop on it
    // stays on it: well over what a sports car clears.
    let v = |x: f32, y: f32, z: f32| [(x * 100.0) as i32, (y * 100.0) as i32, (z * 100.0) as i32];
    let vertices = vec![v(0.0, 0.0, -40.0), v(30.0, 0.0, -40.0), v(30.0, 0.0, 0.0), v(0.0, 0.0, 0.0), v(0.0, 0.25, -40.0), v(30.0, 0.25, -40.0), v(30.0, 0.25, 0.0), v(0.0, 0.25, 0.0)];
    let triangles = vec![[0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7], [4, 5, 6], [4, 6, 7], [0, 2, 1], [0, 3, 2]];
    // Each at about the best it does on the flat.
    for (kind, speed) in [(KIND_SPORTS, 20.0), (KIND_ROADSTER, 20.0), (KIND_GOLF_CART, 10.0)] {
        let map = WorldFile {
            version: WORLD_VERSION,
            half_extent: 30_000,
            spawns: (0..14).map(|i| [i * 2500 - 15_000, 20_000]).collect(),
        placed_vehicles: vec![shared::world::PlacedVehicle { kind, at: [0, 20_000], yaw: 0.0 }],
            collision: CollisionMesh { vertices: vertices.clone(), triangles: triangles.clone() },
            ..Default::default()
        };
        let mut game = Game::new(map, 0).unwrap();
        let vid = add_vehicle(&mut game.world, kind, [15.0, 1.0, 5.0], 0.0);
        crash_events(&mut game, 60);
        // Up onto it, where with nobody at the wheel it brakes to a stop.
        game.world.physics.kick_car(vid, [0.0, 0.0, -speed]);
        let events = crash_events(&mut game, 240);
        let pose = game.world.physics.car_pose(vid).unwrap();
        // The kerb's edge is at z = 0: at least its front wheels are up on it.
        assert!(pose.position[2] < -0.5 && pose.position[1] > 0.45 && pose.up_y > 0.9, "kind {kind} got up onto it: {pose:?}");
        assert!(!events.iter().any(|shot| shot.shooter == vid && shot.weapon == WEAPON_CRASH), "kind {kind} did not crash");
        assert_eq!(game.world.entities.of::<Health>(vid).hp, vehicle_hp(kind), "kind {kind}");
        assert_eq!(game.world.entities.of::<Vehicle>(vid).damage, [0; shared::protocol::DAMAGE_SLOTS], "kind {kind}");
    }
}

/// A sports car run along a guard rail at `speed` m/s, `angle` radians into it: whether any piece of
/// the rail broke, its speed after 1.5 s, and the health it lost.
fn graze_a_guard_rail(speed: f32, angle: f32) -> (bool, f32, u8) {
    use shared::world::LINE_GUARDRAIL;
    let points: Vec<[i32; 2]> = (0..=60).map(|i| [i * 200, 100]).collect();
    let map = WorldFile {
        version: WORLD_VERSION,
        half_extent: 30_000,
        spawns: vec![[0, 20_000]],
        lines: vec![(2, 3, shared::world::Line { kind: LINE_GUARDRAIL, base: vec![0; points.len()], points, end: true })],
        ..Default::default()
    };
    let mut game = Game::new(map, 0).unwrap();
    let [hx, _, _] = sim::half_extents(KIND_SPORTS);
    // Heading along +x, turned `angle` towards the rail (towards -z), about a metre clear of it.
    let vid = add_vehicle(&mut game.world, KIND_SPORTS, [10.0, 1.0, 1.0 + 0.1 + hx + 1.0], -std::f32::consts::FRAC_PI_2 + angle);
    for _ in 0..60 {
        Vehicles.on_tick(&mut game.world, TICK_DT);
    }
    let hp = game.world.entities.of::<Health>(vid).hp;
    game.world.physics.kick_car(vid, [speed * angle.cos(), 0.0, -speed * angle.sin()]);
    let mut broke = false;
    for _ in 0..90 {
        Vehicles.on_tick(&mut game.world, TICK_DT);
        broke |= !game.world.destroyed.is_empty();
    }
    let velocity = game.world.physics.car_pose(vid).unwrap().velocity;
    (broke, velocity[0].hypot(velocity[2]), hp - game.world.entities.of::<Health>(vid).hp)
}

#[test]
fn a_car_grazing_a_guard_rail_slides_along_it_unhurt_and_a_square_hit_breaks_it() {
    // Up to about 17 degrees at 108 km/h the rail turns the car aside: no piece breaks, the car
    // keeps its health and most of its speed, and never catches on a joint between two pieces.
    for angle in [0.05, 0.15, 0.3] {
        let (broke, after, lost) = graze_a_guard_rail(30.0, angle);
        assert!(!broke && lost == 0 && after > 13.0, "at {angle} rad: broke {broke}, {after} m/s, lost {lost} hp");
    }
    // Nearly square on, it is a crash: the rail gives way and the car is wrecked, not thrown over it.
    let (broke, after, lost) = graze_a_guard_rail(30.0, 1.5);
    assert!(broke && lost > 50 && after < 10.0, "square on: broke {broke}, {after} m/s, lost {lost} hp");
}

/// A 10 m house 6 m tall round `(60, 0)`, on flat ground with nothing else: its near wall faces -X at x = 55.
fn game_with_a_house() -> (Game, shared::world::ObjId) {
    use shared::world::{Building, CollisionMesh, ObjId};
    let v = |x: f32, y: f32, z: f32| [(x * 100.0) as i32, (y * 100.0) as i32, (z * 100.0) as i32];
    let vertices = vec![v(55.0, 0.0, -5.0), v(65.0, 0.0, -5.0), v(65.0, 0.0, 5.0), v(55.0, 0.0, 5.0), v(55.0, 6.0, -5.0), v(65.0, 6.0, -5.0), v(65.0, 6.0, 5.0), v(55.0, 6.0, 5.0)];
    let triangles = vec![[0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7], [4, 5, 6], [4, 6, 7], [0, 2, 1], [0, 3, 2]];
    let house = Building { height: 600, footprint: vec![[5500, -500], [6500, -500], [6500, 500], [5500, 500]], base: 0, first: 0, walls: 8, roof: 2, ..Default::default() };
    let id = ObjId { col: 1, row: 1, index: 0 };
    let map = WorldFile {
        version: WORLD_VERSION,
        half_extent: 40_000,
        spawns: vec![[30_000, 30_000]],
        buildings: vec![house],
        building_ids: vec![id],
        building_triangles: vec![[0, 12]],
        collision: CollisionMesh { vertices, triangles },
        ..Default::default()
    };
    let game = Game::new(map, 0).unwrap();
    (game, id)
}

/// Drives a vehicle of `kind` at the house's wall at `speed` m/s and steps until it has rammed it:
/// the speed along +X it came in with and the speed it has the tick after, and whether the wall broke.
fn ram_the_house(kind: u8, speed: f32) -> (f32, f32, bool) {
    let (mut game, house) = game_with_a_house();
    // Nobody is in it, so it holds its handbrake: it starts two metres short of the wall, to get there at speed.
    let start = 55.0 - sim::half_extents(kind)[2] - 2.0;
    let vid = add_vehicle(&mut game.world, kind, [start, 1.5, 0.0], -std::f32::consts::FRAC_PI_2);
    for _ in 0..120 {
        Vehicles.on_tick(&mut game.world, TICK_DT);
    }
    let facing = game.world.physics.car_pose(vid).unwrap();
    assert!(facing.position[0] > start - 1.0 && facing.velocity[0].hypot(facing.velocity[2]) < 0.2, "it stands facing the house: {facing:?}");
    game.world.physics.set_car_velocity(vid, [speed, 0.0, 0.0]);
    let mut last = speed;
    for _ in 0..90 {
        Vehicles.on_tick(&mut game.world, TICK_DT);
        game.world.flush_buildings();
        let now = game.world.physics.car_pose(vid).unwrap().velocity[0];
        if now < last - 2.0 || game.world.carves.contains_key(&house) {
            let broke = game.world.carves.get(&house).is_some_and(|carving| carving.removed.iter().filter(|&&gone| gone).count() > 4);
            return (last, now, broke);
        }
        last = now;
    }
    panic!("it never reached the wall");
}

#[test]
fn a_jeep_breaks_through_a_house_wall_at_speed_keeping_half_of_it_and_a_slow_one_is_stopped() {
    let (came_in, goes_on, broke) = ram_the_house(KIND_JEEP, 15.0);
    assert!(broke, "the wall breaks");
    assert!((goes_on - came_in * 0.5).abs() < 0.5, "came in at {came_in} m/s, goes on at {goes_on}");
    let (came_in, goes_on, broke) = ram_the_house(KIND_JEEP, 6.0);
    assert!(!broke && goes_on < 1.0, "at {came_in} m/s the wall holds and stops it: {goes_on} m/s");
}

#[test]
fn a_tank_goes_through_a_house_wall_losing_little() {
    let (came_in, goes_on, broke) = ram_the_house(KIND_TANK, 8.0);
    assert!(broke, "the wall breaks");
    assert!(goes_on > came_in * 0.8, "came in at {came_in} m/s, goes on at {goes_on}");
}

#[test]
fn a_doomed_car_cannot_be_driven_and_its_driver_who_gets_out_and_runs_lives() {
    let mut game = game();
    let (id, _inbox) = join(&mut game);
    let mut seq = 0;
    idle(&mut game, id, &mut seq, 30);
    let vid = move_player_next_to_a_car(&mut game, id);
    press(&mut game, id, &mut seq, (0, 0), BUTTON_USE, 1);
    idle(&mut game, id, &mut seq, 3);
    assert_eq!(game.world.entities.of::<Seats>(vid)[0], Some(id));

    super::super::combat::damage_vehicle(&mut game.world, vid, 255, None);
    // Its health is gone: full throttle does nothing, and nobody else can get in.
    press(&mut game, id, &mut seq, (0, 1), 0, TICK_RATE / 2);
    let speed = vec3::length(game.world.physics.car_pose(vid).unwrap().velocity);
    assert!(speed < 0.5, "it does not answer the throttle ({speed} m/s)");
    assert!(game.world.entities.alive(id) && game.world.entities.of::<Seats>(vid)[0] == Some(id), "the driver is still in it, alive");

    // Out, and away from it as fast as they can.
    press(&mut game, id, &mut seq, (0, 0), BUTTON_USE, 1);
    press(&mut game, id, &mut seq, (0, 1), BUTTON_RUN, DOOM_TICKS);
    assert!(game.world.entities.has::<Wreck>(vid), "it has gone up");
    let (player, pose) = (game.world.entities.of::<Player>(id).character.position, game.world.physics.car_pose(vid).unwrap());
    assert!(game.world.entities.alive(id), "they got clear, {} m away", vec3::distance(player, pose.position));
}

#[test]
fn a_wrecked_tank_burns_where_it_stands_and_is_not_thrown() {
    let mut game = game();
    let vid = game.world.entities.all::<Vehicle>().find(|(_, vehicle)| vehicle.kind == KIND_TANK).unwrap().0;
    for _ in 0..TICK_RATE {
        game.step();
    }
    let start = game.world.physics.car_pose(vid).unwrap().position;
    super::super::combat::damage_vehicle(&mut game.world, vid, 255, None);
    let mut highest = start[1];
    let mut fastest_turn = 0.0f32;
    for _ in 0..DOOM_TICKS + 2 * TICK_RATE {
        game.step();
        highest = highest.max(game.world.physics.car_pose(vid).unwrap().position[1]);
        fastest_turn = fastest_turn.max(vec3::length(game.world.physics.car_motion(vid).unwrap().angvel));
    }
    assert!(game.world.entities.has::<Wreck>(vid), "it has gone up");
    let pose = game.world.physics.car_pose(vid).unwrap();
    assert!(highest - start[1] < 0.6, "it hardly left the ground ({} m)", highest - start[1]);
    assert!(fastest_turn < 1.0, "it was not sent tumbling ({fastest_turn} rad/s)");
    assert!(pose.up_y > 0.9 && (pose.position[0] - start[0]).hypot(pose.position[2] - start[2]) < 0.5, "it lies where it stood, upright: {pose:?}");
}

#[test]
fn run_alone_spins_a_740_round_and_everyone_is_told_its_tyres_spin_and_its_brakes_lock() {
    let spawns: Vec<[i32; 2]> = vec![[0, 0], [2500, 0]];
    let map = WorldFile {
        version: WORLD_VERSION,
        half_extent: 30_000,
        placed_vehicles: vec![shared::world::PlacedVehicle { kind: KIND_VOLVO_740, at: [0, 2500], yaw: 0.0 }],
        spawns,
        ..Default::default()
    };
    let mut game = Game::new(map, 0).unwrap();
    let (driver, _a) = join(&mut game);
    let (watcher, _b) = join(&mut game);
    let mut seq = 0;
    idle(&mut game, driver, &mut seq, 3);
    // On its left, the driver's side.
    let (vid, _) = game.world.entities.all::<Vehicle>().next().unwrap();
    game.world.entities.get_mut::<Player>(driver).unwrap().character.position = [-2.0, STANDING_Y, 25.0];
    press(&mut game, driver, &mut seq, (0, 0), BUTTON_USE, 1);
    // Through its door and into the seat.
    idle(&mut game, driver, &mut seq, 120);
    assert_eq!(game.world.entities.of::<Seats>(vid)[0], Some(driver), "the driver is at the wheel");
    // Run held and the wheel hard over, with the stick not pushed ahead.
    press(&mut game, driver, &mut seq, (127, 0), BUTTON_RUN, 60);
    let steer = game.told(watcher, vid).and_then(|car| car.steer).expect("the watcher sees the car's steering");
    assert!(steer.throttle > 100, "Run alone floors it: {steer:?}");
    assert!(steer.slip > 64, "its tyres spin: {steer:?}");
    // Driven off and stood on the brake, its wheels lock, and the watcher sees them stop.
    press(&mut game, driver, &mut seq, (0, 127), 0, 180);
    press(&mut game, driver, &mut seq, (0, -127), 0, 30);
    let steer = game.told(watcher, vid).and_then(|car| car.steer).expect("the watcher sees the car's steering");
    assert!(steer.slip < -100, "its wheels lock: {steer:?}");
}
