use super::*;
use crate::game::{Crew, Game};
use crate::mechanics::{DRIVER, park, seat};
use shared::airfield::STANDS;
use shared::world::{Airfield, WORLD_VERSION, WorldFile};

/// A flat world 3 km across with an airfield in the middle of it, its strips running north.
fn airfield() -> Game {
    let world = WorldFile { version: WORLD_VERSION, half_extent: 150_000, spawns: vec![[-90_000, -90_000]], airfields: vec![Airfield { at: [0, 0], yaw: 0, base: 0 }], ..Default::default() };
    Game::new(world, 0).unwrap()
}

/// An aircraft on stand `n` of the airfield with its pilot aboard: the vehicle and the pilot.
fn based(game: &mut Game, n: usize) -> (u32, u32) {
    let field = Field::of(&game.world.map.airfields[0]);
    let stand = STANDS[n];
    let spot = field.world(stand.at);
    let vid = park(&mut game.world, stand.kind, spot, field.yaw + PI / 2.0).unwrap();
    let id = game.add_bot([spot[0] + 5.0, spot[1]], 1, vec![spot]).unwrap();
    seat(&mut game.world, id, vid, DRIVER);
    let mut bot = game.world.entities.get_mut::<Bot>(id).unwrap();
    (bot.march, bot.crew, bot.mission) = (true, Some(Crew { vehicle: vid, seat: DRIVER }), Some(Mission::at(0, stand.at)));
    (vid, id)
}

fn give(game: &mut Game, id: u32, task: Task) {
    game.world.entities.get_mut::<Bot>(id).unwrap().mission.as_mut().unwrap().task = task;
}

fn stage(game: &Game, id: u32) -> Stage {
    game.world.entities.get::<Bot>(id).unwrap().mission.unwrap().stage
}

/// Runs `game` until the pilot is at `wanted`, for at most `seconds`.
fn until(game: &mut Game, id: u32, wanted: Stage, seconds: u32) {
    for _ in 0..seconds * TICK_RATE {
        game.step();
        if stage(game, id) == wanted {
            return;
        }
    }
    panic!("{:?} after {seconds} s, not {wanted:?}", stage(game, id));
}

fn bombs(game: &Game, vid: u32) -> u8 {
    game.world.entities.of::<Mounts>(vid).state.iter().map(|mount| mount.ammo).max().unwrap()
}

#[test]
fn a_bomber_drops_all_its_bombs_lands_is_armed_again_and_flies_on_the_next_raid() {
    let mut game = airfield();
    let (vid, id) = based(&mut game, 4);
    let full = bombs(&game, vid);
    let place = [700.0, -500.0];
    give(&mut game, id, Task::Bombs(place));
    until(&mut game, id, Stage::ComesHome, 300);
    assert_eq!(bombs(&game, vid), 0);
    until(&mut game, id, Stage::Stands, 300);
    let pose = game.world.physics.car_pose(vid).unwrap();
    let [u, v] = Field::of(&game.world.map.airfields[0]).local([pose.position[0], pose.position[2]]);
    assert!((u - STANDS[4].at[0]).abs() < 6.0 && (v - STANDS[4].at[1]).abs() < 3.0, "parked at {u}, {v}");
    give(&mut game, id, Task::Bombs(place));
    until(&mut game, id, Stage::Flies, 120);
    assert_eq!(bombs(&game, vid), full);
}

#[test]
fn an_airfields_aircraft_sent_out_together_come_back_to_their_stands_without_a_scratch() {
    let mut game = airfield();
    let transport = STANDS.iter().position(|stand| stand.kind == shared::consts::KIND_CARGO_PLANE).unwrap();
    let all: Vec<(u32, u32)> = (0..6).chain([transport]).map(|n| based(&mut game, n)).collect();
    let (_, drops) = all[6];
    give(&mut game, drops, Task::Drops(Run { at: [900.0, 100.0], yaw: 0.0, level: 80.0 }));
    for (n, &(_, id)) in all.iter().enumerate().take(6) {
        give(&mut game, id, if n < 4 { Task::Covers([700.0, -500.0]) } else { Task::Bombs([700.0, -500.0]) });
    }
    game.step();
    let mut ran = false;
    for _ in 0..720 * TICK_RATE {
        game.step();
        // The pilot of the transport flies its run until they are told that the load is out.
        let on_run = game.world.entities.get::<Bot>(drops).unwrap().mission.unwrap().on_run();
        let past = game.world.entities.get::<Player>(drops).unwrap().character.position[2] < 0.0;
        if on_run && past && !ran {
            ran = true;
            give(&mut game, drops, Task::None);
        }
        if all.iter().all(|&(_, id)| stage(&game, id) == Stage::Stands) {
            break;
        }
    }
    for &(vid, id) in &all {
        let health = *game.world.entities.of::<Health>(vid);
        assert_eq!((stage(&game, id), health.hp), (Stage::Stands, health.max), "{:?}", game.world.physics.car_pose(vid));
    }
}

#[test]
fn a_fighter_badly_hit_or_with_a_wing_hurt_comes_home_and_is_mended_on_the_apron() {
    let wing = shared::armor::Part::WingLeft.slot().unwrap();
    for winged in [false, true] {
        let mut game = airfield();
        let (vid, id) = based(&mut game, 0);
        give(&mut game, id, Task::Covers([700.0, -500.0]));
        until(&mut game, id, Stage::Flies, 120);
        if winged {
            crate::mechanics::for_tests::hit_part(&mut game.world, vid, wing, f32::from(shared::vehicles::plane::PLANE_WING_HP) * 0.6, None);
        } else {
            game.world.entities.of_mut::<Health>(vid).hp = 40;
        }
        until(&mut game, id, Stage::ComesHome, 5);
        until(&mut game, id, Stage::Stands, 300);
        for _ in 0..30 * TICK_RATE {
            game.step();
        }
        let health = *game.world.entities.of::<Health>(vid);
        assert_eq!((health.hp, game.world.entities.of::<Vehicle>(vid).parts[wing]), (health.max, shared::vehicles::plane::PLANE_WING_HP));
    }
}

#[test]
fn a_persons_plane_gets_its_bombs_back_only_on_the_apron() {
    let mut game = airfield();
    let field = Field::of(&game.world.map.airfields[0]);
    let kind = STANDS[0].kind;
    let home = park(&mut game.world, kind, field.world(STANDS[0].at), field.yaw).unwrap();
    let away = park(&mut game.world, kind, [600.0, 600.0], 0.0).unwrap();
    for vid in [home, away] {
        for mount in &mut game.world.entities.of_mut::<Mounts>(vid).state {
            mount.ammo = 0;
        }
    }
    for _ in 0..30 * TICK_RATE {
        game.step();
    }
    assert!(bombs(&game, home) > 0);
    assert_eq!(bombs(&game, away), 0);
}
