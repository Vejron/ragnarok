use super::*;
use crate::battle::{Battle, Place};
use crate::game::Game;
use crate::mechanics::{Wounds, alight, park, seat};
use shared::protocol::{LIMB_ARM_L, LIMB_LEG_R};
use shared::world::{WORLD_VERSION, WorldFile};

/// A battle on a flat 600 m square with nobody in it but blue's ambulance at the origin.
fn game() -> (Game, u32) {
    let map = WorldFile { version: WORLD_VERSION, half_extent: 30_000, spawns: vec![[-25_000, -25_000]], ..Default::default() };
    let mut game = Game::new(map, 0).unwrap();
    let place = |name: &str, x: f32| Place { name: name.into(), at: [x, 250.0], radius: 20.0 };
    game.world.battle = Some(Battle::new([place("a", -200.0), place("b", 200.0)], vec![place("c", 0.0)], 60.0));
    let vid = park(&mut game.world, KIND_BV206, [0.0, 0.0], 0.0).unwrap();
    game.world.entities.insert(vid, Enlisted(TEAM_BLUE));
    run(&mut game, 1.0);
    (game, vid)
}

fn run(game: &mut Game, seconds: f32) {
    for _ in 0..(seconds * TICK_RATE as f32).round() as u32 {
        game.step();
    }
}

/// A soldier of `team` who stands at `at` with a leg and an arm gone and 50 health left.
fn wounded(game: &mut Game, team: u8, at: [f32; 2]) -> u32 {
    let id = game.add_bot(at, team, vec![at]).unwrap();
    game.world.entities.get_mut::<Health>(id).unwrap().hp = 50;
    game.world.entities.insert(id, Wounds { lost: LIMB_LEG_R | LIMB_ARM_L, bleeding: LIMB_LEG_R | LIMB_ARM_L, taken: [LIMB_HP, 0, 0, LIMB_HP, 20] });
    id
}

fn hp(game: &Game, id: u32) -> u8 {
    game.world.entities.of::<Health>(id).hp
}

#[test]
fn a_soldier_beside_a_standing_ambulance_of_their_side_gets_their_health_and_their_limbs_back() {
    let (mut game, _) = game();
    let friend = wounded(&mut game, TEAM_BLUE, [5.0, 3.0]);
    let further = wounded(&mut game, TEAM_BLUE, [20.0, 3.0]);
    let enemy = wounded(&mut game, TEAM_RED, [-5.0, 3.0]);
    // Surrendered, so that nobody fights here.
    for id in [friend, further, enemy] {
        game.world.entities.of_mut::<Player>(id).surrendered = true;
    }
    run(&mut game, AID_DELAY as f32 - 0.2);
    assert_eq!(hp(&game, friend), 50, "not while the hurt is fresh");
    run(&mut game, 1.0 + AID_LIMB as f32);
    let wounds = *game.world.entities.of::<Wounds>(friend);
    assert_eq!((wounds.lost, wounds.bleeding), (LIMB_ARM_L, 0), "the leg first, and the bleeding stops");
    // Their health takes longer than the arm: 100 of it at 8 a second.
    run(&mut game, 100.0 / AID_BESIDE - AID_LIMB as f32 + 1.0);
    assert!(!ails(&game.world, friend), "{} {:?}", hp(&game, friend), game.world.entities.get::<Wounds>(friend).copied());
    for other in [further, enemy] {
        assert_eq!((hp(&game, other), game.world.entities.of::<Wounds>(other).lost), (50, LIMB_LEG_R | LIMB_ARM_L));
    }
}

#[test]
fn on_the_move_only_those_aboard_are_treated_and_a_fresh_wound_stops_it() {
    let (mut game, vid) = game();
    let beside = wounded(&mut game, TEAM_BLUE, [5.0, 0.0]);
    let aboard = wounded(&mut game, TEAM_BLUE, [8.0, 0.0]);
    assert!(seat(&mut game.world, aboard, vid, BV206_REAR_SEAT));
    for _ in 0..8 * TICK_RATE {
        // Rolling over the same spot all the time.
        game.world.physics.set_car_dive(vid, [0.0, BV206_RIDE_HEIGHT, 0.0], 0.0, 0.0, 6.0);
        game.step();
    }
    assert_eq!(hp(&game, beside), 50);
    assert!(hp(&game, aboard) > 90, "{}", hp(&game, aboard));
    alight(&mut game.world, aboard);
    game.world.entities.get_mut::<Health>(aboard).unwrap().hp = 30;
    run(&mut game, AID_DELAY as f32 - 0.2);
    assert_eq!(hp(&game, aboard), 30, "hurt again, they wait again");
}
