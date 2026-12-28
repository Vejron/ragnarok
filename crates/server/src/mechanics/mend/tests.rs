use super::*;
use crate::game::{Command, Game, Outgoing, TEAM_BOTS};
use crate::mechanics::Wounds;
use crate::mechanics::for_tests::{Harm, damage_entity};
use shared::protocol::{LIMB_ARM_L, WEAPON_RIFLE};
use shared::world::{WORLD_VERSION, WorldFile};
use tokio::sync::{mpsc, oneshot};

/// A soldier standing on a flat 400 m square.
fn soldier() -> (Game, u32, mpsc::Receiver<Outgoing>) {
    let map = WorldFile { version: WORLD_VERSION, half_extent: 20_000, spawns: vec![[0, 0]], ..Default::default() };
    let mut game = Game::new(map, 0).unwrap();
    let (outbox, inbox) = mpsc::channel(1 << 16);
    let (reply, mut response) = oneshot::channel();
    game.handle(Command::Join { outbox, reply, profile: Default::default() });
    let id = response.try_recv().unwrap().unwrap();
    let mut player = game.world.entities.of_mut::<Player>(id);
    player.character.position = [40.0, sim::STANDING_Y, 40.0];
    player.character.vy = 0.0;
    (game, id, inbox)
}

fn run(game: &mut Game, seconds: f32) {
    for _ in 0..(seconds * TICK_RATE as f32).round() as u32 {
        game.step();
    }
}

fn hp(game: &Game, id: u32) -> u8 {
    game.world.entities.of::<Health>(id).hp
}

#[test]
fn a_hurt_soldier_waits_then_heals_to_full_in_a_minute() {
    let (mut game, id, _inbox) = soldier();
    game.world.entities.get_mut::<Health>(id).unwrap().hp = 1;
    run(&mut game, MEND_DELAY_SECONDS - 0.1);
    assert_eq!(hp(&game, id), 1, "no healing while the hurt is fresh");
    run(&mut game, 0.1 + MEND_SECONDS / 2.0);
    let half = hp(&game, id) as i32;
    assert!((half - (1 + PLAYER_MAX_HP as i32 / 2)).abs() <= 1, "half way after half a minute: {half}");
    run(&mut game, MEND_SECONDS / 2.0 + 0.1);
    assert_eq!(hp(&game, id), PLAYER_MAX_HP);
}

#[test]
fn a_hurt_bot_stays_hurt() {
    let (mut game, _, _inbox) = soldier();
    let bot = game.add_bot([-150.0, -150.0], TEAM_BOTS, vec![[-150.0, -150.0]]).unwrap();
    game.world.entities.get_mut::<Health>(bot).unwrap().hp = 50;
    run(&mut game, MEND_DELAY_SECONDS + 10.0);
    assert_eq!(hp(&game, bot), 50);
}

#[test]
fn the_head_mends_but_the_limbs_do_not() {
    let (mut game, id, _inbox) = soldier();
    game.world.entities.insert(id, Wounds { lost: LIMB_ARM_L, bleeding: 0, taken: [0, 0, 20, 0, HEAD_HP - 1] });
    run(&mut game, MEND_DELAY_SECONDS + MEND_SECONDS + 0.1);
    let wounds = game.world.entities.of::<Wounds>(id);
    assert_eq!(wounds.taken[4], 0, "the head is whole");
    assert_eq!(wounds.taken[2], 20, "the leg is still hurt");
    assert_eq!(wounds.lost, LIMB_ARM_L, "the arm is still gone");
}

#[test]
fn being_hurt_again_starts_the_wait_over() {
    let (mut game, id, _inbox) = soldier();
    game.world.entities.get_mut::<Health>(id).unwrap().hp = 50;
    run(&mut game, MEND_DELAY_SECONDS + 10.0);
    let healing = hp(&game, id);
    assert!(healing > 50, "healing under way");
    damage_entity(&mut game.world, id, Harm::new(10, None, WEAPON_RIFLE));
    let hurt = hp(&game, id);
    run(&mut game, MEND_DELAY_SECONDS - 0.5);
    assert_eq!(hp(&game, id), hurt, "the wait begins again");
}

/// The soldier in a tank in a battle, and the tank.
fn in_a_tank(at_war: bool) -> (Game, u32, u32) {
    let (mut game, id, inbox) = soldier();
    std::mem::forget(inbox);
    let vid = crate::mechanics::park(&mut game.world, KIND_TANK, [60.0, 60.0], 0.0).unwrap();
    assert!(crate::mechanics::seat(&mut game.world, id, vid, 0));
    if at_war {
        let place = |x: f32| crate::battle::Place { name: String::new(), at: [x, 150.0], radius: 10.0 };
        game.world.battle = Some(crate::battle::Battle::new([place(-150.0), place(150.0)], vec![place(0.0)], 60.0));
    }
    (game, id, vid)
}

#[test]
fn in_a_battle_a_persons_vehicle_mends_once_it_has_been_left_alone_and_its_tracks_with_it() {
    let (mut game, id, vid) = in_a_tank(true);
    run(&mut game, 0.1);
    let track = shared::armor::Part::TrackLeft.slot().unwrap();
    let full = game.world.entities.of::<Health>(vid).max;
    game.world.entities.of_mut::<Health>(vid).hp = 1;
    crate::mechanics::for_tests::hit_part(&mut game.world, vid, track, 200.0, None);
    let part = |game: &Game| game.world.entities.of::<Vehicle>(vid).parts[track];
    run(&mut game, VEHICLE_DELAY - 0.2);
    assert_eq!((hp(&game, vid), part(&game)), (1, 0), "not while the hurt is fresh");
    run(&mut game, 0.2 + VEHICLE_SECONDS / 2.0);
    assert!((i32::from(hp(&game, vid)) - 1 - i32::from(full) / 2).abs() <= 2 && part(&game) > 20, "half way: {} and {}", hp(&game, vid), part(&game));
    // With nobody in it, it stays as it is.
    crate::mechanics::alight(&mut game.world, id);
    let left = hp(&game, vid);
    run(&mut game, 20.0);
    assert_eq!(hp(&game, vid), left);
}

#[test]
fn outside_a_battle_a_vehicle_does_not_mend() {
    let (mut game, _, vid) = in_a_tank(false);
    game.world.entities.of_mut::<Health>(vid).hp = 100;
    run(&mut game, 20.0);
    assert_eq!(hp(&game, vid), 100);
}

#[test]
fn a_fire_in_a_persons_vehicle_goes_out_in_a_battle_and_burns_it_down_elsewhere() {
    for (at_war, lives) in [(true, true), (false, false)] {
        let (mut game, _, vid) = in_a_tank(at_war);
        crate::mechanics::for_tests::hit_part(&mut game.world, vid, shared::armor::Part::Fuel.slot().unwrap(), 200.0, None);
        assert!(game.world.entities.has::<Burning>(vid));
        run(&mut game, 7.0);
        assert_eq!(game.world.entities.has::<Burning>(vid), !lives);
        run(&mut game, 37.0);
        assert_eq!(game.world.entities.alive(vid), lives);
    }
}
