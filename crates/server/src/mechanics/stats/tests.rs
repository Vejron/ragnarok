use super::*;
use crate::accounts::account_of;
use crate::game::{Command, Game, Profile, Seat, Seats};
use crate::mechanics::damage_vehicle;
use crate::mechanics::life::{Harm, damage_entity};
use shared::consts::PLAYER_MAX_HP;
use shared::protocol::{KIND_JEEP, WEAPON_RIFLE};
use shared::world::{PlacedVehicle, Tree, WORLD_VERSION, WorldFile};
use sim::Obj;
use tokio::sync::{mpsc, oneshot};

/// A flat world with a jeep at the spawn point.
fn game() -> Game {
    let map = WorldFile { version: WORLD_VERSION, half_extent: 20_000, spawns: vec![[0, 0]], placed_vehicles: vec![PlacedVehicle { kind: KIND_JEEP, at: [0, 0], yaw: 0.0 }], ..Default::default() };
    Game::new(map, 0).unwrap()
}

fn join_as(game: &mut Game, account: Option<&str>) -> u32 {
    let (outbox, inbox) = mpsc::channel(4096);
    std::mem::forget(inbox);
    let (reply, mut response) = oneshot::channel();
    let profile = Profile { account: account.map(|sub| (account_of(sub), Box::default())), ..Default::default() };
    game.handle(Command::Join { outbox, reply, profile });
    response.try_recv().unwrap().unwrap()
}

fn stats(game: &Game, id: u32) -> &Stats {
    &game.world.entities.of::<Account>(id).stats
}

fn kill(game: &mut Game, victim: u32, by: u32) {
    damage_entity(&mut game.world, victim, Harm::new(PLAYER_MAX_HP, Some(by), WEAPON_RIFLE).through(PART_BRAIN));
    game.step();
}

#[test]
fn a_signed_in_player_who_kills_a_bot_counts_a_bot_kill_with_its_weapon_and_a_headshot() {
    let mut game = game();
    let player = join_as(&mut game, Some("alice"));
    let bot = game.add_bot([30.0, 30.0], crate::game::TEAM_BOTS, Vec::new()).unwrap();
    kill(&mut game, bot, player);
    let stats = stats(&game, player);
    assert_eq!(stats.kills.get("bot"), Some(&1));
    assert_eq!(stats.weapons.get("rifle"), Some(&1));
    assert_eq!((stats.headshots, stats.best_streak), (1, 1));
}

#[test]
fn killing_a_person_counts_a_player_kill_and_their_death_ends_the_streak() {
    let mut game = game();
    let alice = join_as(&mut game, Some("alice"));
    let bob = join_as(&mut game, Some("bob"));
    kill(&mut game, bob, alice);
    assert_eq!(stats(&game, alice).kills.get("player"), Some(&1));
    assert_eq!(stats(&game, bob).deaths, 1);
    assert_eq!(game.world.entities.of::<Account>(alice).streak, 1);
}

#[test]
fn an_anonymous_player_has_no_account_and_their_kills_count_nowhere() {
    let mut game = game();
    let anonymous = join_as(&mut game, None);
    let alice = join_as(&mut game, Some("alice"));
    kill(&mut game, alice, anonymous);
    assert!(!game.world.entities.has::<Account>(anonymous));
    assert_eq!(stats(&game, alice).deaths, 1, "the signed-in victim's death still counts");
}

#[test]
fn wrecking_a_vehicle_counts_it_by_its_kinds_name() {
    let mut game = game();
    let player = join_as(&mut game, Some("alice"));
    let (vid, _) = game.world.entities.all::<Vehicle>().next().unwrap();
    damage_vehicle(&mut game.world, vid, 255, Some(player));
    game.step();
    let name = shared::vehicles::vehicle_def(KIND_JEEP).name;
    assert_eq!(stats(&game, player).vehicles.get(name), Some(&1));
}

#[test]
fn wrecking_the_vehicle_you_ride_in_counts_nothing() {
    let mut game = game();
    let player = join_as(&mut game, Some("alice"));
    let (vid, _) = game.world.entities.all::<Vehicle>().next().unwrap();
    game.world.entities.get_mut::<Seats>(vid).unwrap()[0] = Some(player);
    game.world.entities.get_mut::<Player>(player).unwrap().seat = Some(Seat { vehicle: vid, index: 0, remote: false, from: None });
    damage_vehicle(&mut game.world, vid, 255, Some(player));
    game.step();
    assert!(stats(&game, player).vehicles.is_empty());
}

#[test]
fn leaving_sends_the_statistics_to_the_writer() {
    let mut game = game();
    let (writer, mut saves) = mpsc::unbounded_channel();
    game.stats_writer = Some(writer);
    let player = join_as(&mut game, Some("alice"));
    let bot = game.add_bot([30.0, 30.0], crate::game::TEAM_BOTS, Vec::new()).unwrap();
    kill(&mut game, bot, player);
    game.handle(Command::Leave(player));
    let (account, saved) = saves.try_recv().expect("saved on leaving");
    assert_eq!(account, account_of("alice"));
    assert_eq!(saved.kills.get("bot"), Some(&1));
    assert!(saved.first_seen > 0 && saved.last_seen >= saved.first_seen);
}

#[test]
fn a_player_in_the_game_is_asked_for_their_statistics_as_they_stand() {
    let mut game = game();
    let player = join_as(&mut game, Some("alice"));
    let bot = game.add_bot([30.0, 30.0], crate::game::TEAM_BOTS, Vec::new()).unwrap();
    kill(&mut game, bot, player);
    let (reply, mut live) = oneshot::channel();
    game.handle(Command::Stats { account: account_of("alice"), reply });
    assert_eq!(live.try_recv().unwrap().unwrap().kills.get("bot"), Some(&1));
    let (reply, mut live) = oneshot::channel();
    game.handle(Command::Stats { account: account_of("bob"), reply });
    assert_eq!(live.try_recv().unwrap(), None, "one not playing is read from their file");
}

#[test]
fn felling_a_tree_counts_for_whoever_felled_it_and_once_only() {
    let map = WorldFile { version: WORLD_VERSION, half_extent: 20_000, spawns: vec![[0, 0]], trees: vec![Tree { x: 1000, z: 0, solid: true, ..Default::default() }], tree_ids: vec![Default::default()], ..Default::default() };
    let mut game = Game::new(map, 0).unwrap();
    let player = join_as(&mut game, Some("alice"));
    let tree = Obj::Tree(game.world.map.tree_ids[0]);
    assert!(crate::mechanics::damage_object(&mut game.world, tree, u16::MAX, [0.0, 1.0, 0.0], Some(player)));
    assert!(!crate::mechanics::damage_object(&mut game.world, tree, u16::MAX, [0.0, 1.0, 0.0], Some(player)), "a fallen tree falls no further");
    assert_eq!(stats(&game, player).trees, 1);
}
