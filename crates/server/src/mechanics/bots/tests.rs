use super::*;
use crate::game::{Command, Game, MAX_BOTS, Profile, Role, TEAM_BOTS, TEAM_NONE, Temper};
use crate::entities::Health;
use crate::mechanics::life::{Harm, damage_entity};
use shared::protocol::{ItemSlot, KIND_SOLDIER, PROJECTILE_GRENADE};
use shared::world::{CollisionMesh, WORLD_VERSION, WorldFile};
use tokio::sync::{mpsc, oneshot};

/// A flat 200 m square. `wall` adds a long 10 m tall wall across x = 10..12 m, z = -30..30 m.
fn game(wall: bool) -> Game {
    if wall { walled([10, -30, 12, 30], 10.0) } else { on_the_flat(CollisionMesh::default()) }
}

/// The same with a wall over `[min x, min z, max x, max z]`, `tall` metres high.
fn walled([x0, z0, x1, z1]: [i32; 4], tall: f32) -> Game {
    let v = |x: i32, y: i32, z: i32| [x * 100, y, z * 100];
    let vertices = [0, (tall * 100.0) as i32].into_iter().flat_map(|y| [v(x0, y, z0), v(x1, y, z0), v(x1, y, z1), v(x0, y, z1)]).collect();
    let triangles = vec![
        [0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6],
        [3, 0, 4], [3, 4, 7], [4, 5, 6], [4, 6, 7], [0, 2, 1], [0, 3, 2],
    ];
    on_the_flat(CollisionMesh { vertices, triangles })
}

fn on_the_flat(collision: CollisionMesh) -> Game {
    Game::new(WorldFile { version: WORLD_VERSION, half_extent: 10_000, spawns: vec![[-5_000, -5_000]], collision, ..Default::default() }, 0).unwrap()
}

fn join(game: &mut Game) -> u32 {
    let (outbox, inbox) = mpsc::channel(4096);
    std::mem::forget(inbox);
    let (reply, mut response) = oneshot::channel();
    game.handle(Command::Join { outbox, reply, profile: Profile::default() });
    response.try_recv().unwrap().unwrap()
}

/// Puts player `id` standing at `[x, z]`.
fn put(game: &mut Game, id: u32, [x, z]: [f32; 2]) {
    let y = game.world.map.ground.height_at(x, z) + sim::STANDING_Y;
    game.world.entities.get_mut::<Player>(id).unwrap().character.position = [x, y, z];
}

fn feet(game: &Game, id: u32) -> [f32; 3] {
    game.world.entities.of::<Player>(id).character.position
}

fn run(game: &mut Game, seconds: f32) {
    for _ in 0..(seconds * TICK_RATE as f32) as u32 {
        game.step();
    }
}

#[test]
fn a_bot_under_orders_whose_post_is_parked_on_takes_the_ground_beside_the_vehicle() {
    let mut game = game(false);
    let id = game.add_bot([20.0, -10.0], TEAM_BOTS, vec![[20.0, -10.0]]).unwrap();
    game.world.entities.get_mut::<Bot>(id).unwrap().march = true;
    crate::mechanics::vehicles::park(&mut game.world, shared::protocol::KIND_PBV, [21.5, -10.0], 0.0).unwrap();
    run(&mut game, 6.0);
    let stood = feet(&game, id);
    for _ in 0..4 * TICK_RATE {
        game.step();
        assert_eq!(game.world.entities.of::<Player>(id).hit_cooldown, 0, "still pushed about");
    }
    assert!(distance_2d(stood, feet(&game, id)) < 0.1 && distance_2d(stood, [20.0, 0.0, -10.0]) < 5.0, "it stands beside it, at {stood:?}");
}

#[test]
fn the_crew_of_a_burning_helicopter_jump_and_come_down_under_their_canopies_near_where_they_were_going() {
    let mut game = game(false);
    let crew = [[60.0, 0.0], [62.0, 0.0]].map(|home| game.add_bot(home, TEAM_BOTS, vec![home]).unwrap());
    let vid = crate::mechanics::for_tests::add_vehicle(&mut game.world, shared::protocol::KIND_HELI, [0.0, 90.0, 0.0], 0.0);
    for (index, id) in crew.into_iter().enumerate() {
        assert!(crate::mechanics::seat(&mut game.world, id, vid, index));
    }
    crate::mechanics::damage_vehicle(&mut game.world, vid, 255, None);
    let mut opened = [false; 2];
    let mut landed = [None; 2];
    let mut fastest = 0.0f32;
    for _ in 0..30 * TICK_RATE {
        let hung = crew.map(|id| game.world.entities.of::<Player>(id).character.chute);
        game.step();
        for (n, &id) in crew.iter().enumerate() {
            let player = game.world.entities.of::<Player>(id);
            assert!(player.seat.is_none(), "out at once");
            opened[n] |= player.character.chute;
            fastest = fastest.max(-player.character.vy);
            if player.character.grounded {
                landed[n].get_or_insert(player.character.position);
            }
            assert!(!hung[n] || player.input.buttons() & (BUTTON_FIRE | BUTTON_CHUTE) == 0, "hanging, it neither fires nor cuts its lines");
        }
    }
    assert_eq!(opened, [true; 2]);
    for (id, at) in crew.into_iter().zip(landed) {
        assert_eq!(game.world.entities.of::<Health>(id).hp, PLAYER_MAX_HP, "down and well");
        assert!(at.is_some_and(|at| distance_2d(at, [60.0, 0.0, 0.0]) < 25.0), "near where it was going: {at:?}");
    }
    assert!(fastest < 25.0, "it fell for a second at most: {fastest} m/s");
}

#[test]
fn a_bot_is_a_player_on_the_bot_team_seen_as_a_soldier_at_home() {
    let mut game = game(false);
    let id = game.add_bot([20.0, -10.0], 0, vec![]).unwrap();
    let player = &game.world.entities.of::<Player>(id);
    assert_eq!(player.team, TEAM_BOTS, "a bot is never on no team");
    let [x, _, z] = player.character.position;
    assert!((x - 20.0).abs() < 0.01 && (z + 10.0).abs() < 0.01, "spawned at {x}, {z}");
    assert!(game.seen_people(KIND_SOLDIER).iter().any(|(seen, _)| *seen == id));
}

#[test]
fn bots_have_their_own_room_and_never_keep_people_out() {
    let mut game = game(false);
    for n in 0..MAX_BOTS {
        assert!(game.add_bot([n as f32 - 32.0, 20.0], TEAM_BOTS, vec![]).is_some());
    }
    assert!(game.add_bot([0.0, 0.0], TEAM_BOTS, vec![]).is_none(), "no more than MAX_BOTS");
    for _ in 0..MAX_PLAYERS {
        join(&mut game);
    }
    let (outbox, _inbox) = mpsc::channel(4096);
    let (reply, mut response) = oneshot::channel();
    game.handle(Command::Join { outbox, reply, profile: Profile::default() });
    assert_eq!(response.try_recv().unwrap(), None, "no more than MAX_PLAYERS people");
    assert_eq!(game.world.entities.count::<Player>(), MAX_BOTS + MAX_PLAYERS);
}

#[test]
fn it_walks_its_route_round_and_round() {
    let mut game = game(false);
    let id = game.add_bot([0.0, 0.0], TEAM_BOTS, vec![[0.0, 0.0], [12.0, 0.0], [12.0, 12.0]]).unwrap();
    let mut visited = [false; 3];
    for _ in 0..(40 * TICK_RATE) {
        game.step();
        let next = game.world.entities.of::<Bot>(id).next;
        visited[next] = true;
        assert_eq!(game.world.entities.of::<Bot>(id).mode, BotMode::Patrol);
    }
    assert_eq!(visited, [true; 3], "went to every waypoint");
    let [x, _, z] = feet(&game, id);
    assert!(x > -2.0 && x < 14.0 && z > -2.0 && z < 14.0, "stays on its route: {x}, {z}");
}

#[test]
fn it_makes_up_a_route_near_home_when_given_none() {
    let mut game = game(false);
    let id = game.add_bot([0.0, 0.0], TEAM_BOTS, vec![]).unwrap();
    game.step();
    let route = &game.world.entities.of::<Bot>(id).route;
    assert!(route.len() > 1, "route {route:?}");
    assert!(route.iter().all(|p| p[0].hypot(p[1]) <= ROUTE_RADIUS + 0.01));
}

/// Takes every item off player `id`.
fn disarm(game: &mut Game, id: u32) {
    game.world.entities.get_mut::<Player>(id).unwrap().hands.hotbar = Default::default();
}

/// A bot guarding `[0, 0]`, facing -Z (yaw 0), as good a shot as `skill`.
fn guard(game: &mut Game, skill: f32) -> u32 {
    let bot = game.add_bot([0.0, 0.0], TEAM_BOTS, vec![[0.0, 0.0]]).unwrap();
    let mut mind = game.world.entities.get_mut::<Bot>(bot).unwrap();
    mind.aim.skill = skill;
    // Tempers are rolled from the clock: these tests are about what every bot does.
    mind.temper = Temper::EVEN;
    bot
}

fn rounds_left(game: &Game, id: u32) -> u8 {
    game.world.entities.of::<Player>(id).held().ammo
}

#[test]
fn an_unarmed_bot_spots_someone_in_front_and_runs_at_them() {
    let mut game = game(false);
    // Facing -Z (yaw 0), guarding its spot.
    let bot = game.add_bot([0.0, 0.0], TEAM_BOTS, vec![[0.0, 0.0]]).unwrap();
    disarm(&mut game, bot);
    let human = join(&mut game);
    put(&mut game, human, [0.0, -30.0]);
    run(&mut game, 0.5);
    assert_eq!(game.world.entities.of::<Bot>(bot).mode, BotMode::Pursue);
    assert_eq!(game.world.entities.of::<Bot>(bot).sight.target, Some(human));
    run(&mut game, 5.0);
    let gap = distance_2d(feet(&game, bot), feet(&game, human));
    assert!(gap < CLOSE_IN + 0.5, "closed in to {gap} m");
}

#[test]
fn a_calm_bot_does_not_see_behind_it_or_through_walls() {
    let mut game = game(true);
    let bot = game.add_bot([0.0, 0.0], TEAM_BOTS, vec![[0.0, 0.0]]).unwrap();
    let behind = join(&mut game);
    put(&mut game, behind, [0.0, 30.0]);
    let walled = join(&mut game);
    // East of the wall, which stands between them.
    put(&mut game, walled, [30.0, 0.0]);
    game.world.entities.get_mut::<Bot>(bot).unwrap().yaw = -PI / 2.0; // Facing +X, at the wall.
    run(&mut game, 1.0);
    assert_eq!(game.world.entities.of::<Bot>(bot).mode, BotMode::Patrol, "saw {:?}", game.world.entities.of::<Bot>(bot).sight.target);
}

#[test]
fn it_goes_to_where_it_lost_them_looks_round_and_goes_back_to_its_route() {
    let mut game = game(true);
    let bot = game.add_bot([0.0, 0.0], TEAM_BOTS, vec![[0.0, 0.0]]).unwrap();
    let human = join(&mut game);
    put(&mut game, human, [0.0, -20.0]);
    run(&mut game, 0.5);
    assert_eq!(game.world.entities.of::<Bot>(bot).mode, BotMode::Pursue);
    // They slip behind the wall.
    put(&mut game, human, [40.0, 0.0]);
    run(&mut game, 6.0);
    assert_eq!(game.world.entities.of::<Bot>(bot).mode, BotMode::Search);
    let near_last_seen = distance_2d(feet(&game, bot), [0.0, 0.0, -20.0]);
    assert!(near_last_seen < 3.0, "{near_last_seen} m from where they were seen");
    run(&mut game, 8.0);
    assert_eq!(game.world.entities.of::<Bot>(bot).mode, BotMode::Patrol);
}

#[test]
fn bots_ignore_their_own_team_and_cannot_hurt_it() {
    let mut game = game(false);
    let a = game.add_bot([0.0, 0.0], TEAM_BOTS, vec![[0.0, 0.0]]).unwrap();
    let b = game.add_bot([0.0, -10.0], TEAM_BOTS, vec![[0.0, -10.0]]).unwrap();
    run(&mut game, 1.0);
    assert_eq!(game.world.entities.of::<Bot>(a).mode, BotMode::Patrol);
    damage_entity(&mut game.world, b, Harm::new(50, Some(a), 0));
    assert_eq!(game.world.entities.of::<crate::entities::Health>(b).hp, PLAYER_MAX_HP);
    // People are on no team: they still hurt each other, and bots.
    let human = join(&mut game);
    let other = join(&mut game);
    assert_eq!(game.world.entities.of::<Player>(human).team, TEAM_NONE);
    damage_entity(&mut game.world, other, Harm::new(10, Some(human), 0));
    damage_entity(&mut game.world, b, Harm::new(10, Some(human), 0));
    assert_eq!(game.world.entities.of::<crate::entities::Health>(other).hp, PLAYER_MAX_HP - 10);
    assert_eq!(game.world.entities.of::<crate::entities::Health>(b).hp, PLAYER_MAX_HP - 10);
}

#[test]
fn a_killed_bot_comes_back_at_home_on_patrol() {
    let mut game = game(false);
    let bot = game.add_bot([5.0, 5.0], TEAM_BOTS, vec![[5.0, 5.0], [15.0, 5.0]]).unwrap();
    let human = join(&mut game);
    put(&mut game, human, [5.0, -10.0]);
    run(&mut game, 0.5);
    assert_eq!(game.world.entities.of::<Bot>(bot).mode, BotMode::Pursue);
    put(&mut game, human, [-80.0, 80.0]);
    damage_entity(&mut game.world, bot, Harm::new(PLAYER_MAX_HP, Some(human), 0));
    run(&mut game, RESPAWN_TICKS as f32 / TICK_RATE as f32 + 0.2);
    assert!(game.world.entities.alive(bot));
    assert_eq!(game.world.entities.of::<Bot>(bot).mode, BotMode::Patrol);
    assert!(distance_2d(feet(&game, bot), [5.0, 0.0, 5.0]) < 2.0, "back home");
}


#[test]
fn it_takes_a_moment_to_react() {
    let mut game = game(false);
    let bot = guard(&mut game, 0.0);
    game.step();
    let full = rounds_left(&game, bot);
    let human = join(&mut game);
    put(&mut game, human, [0.0, -25.0]);
    // Not fired on for REACT_POOR after it has seen them, and it takes that in over a moment too.
    run(&mut game, REACT_POOR - 0.15);
    assert_eq!(game.world.entities.of::<Bot>(bot).mode, BotMode::Pursue);
    assert_eq!(rounds_left(&game, bot), full, "fired before it had reacted");
    run(&mut game, 2.5);
    assert!(rounds_left(&game, bot) < full, "never fired");
}

#[test]
fn a_better_shot_hits_more() {
    // Ten seconds against someone who cannot die, running back and forth across its front at 25 m.
    let damage_done = |skill: f32, seed: u64| {
        let mut game = game(false);
        game.world.rng = crate::rng::Rng::from_seed(seed);
        let bot = guard(&mut game, skill);
        let human = join(&mut game);
        let mut dealt = 0u32;
        for tick in 0..10 * TICK_RATE {
            let t = tick as f32 / TICK_RATE as f32;
            // A triangle wave between x = -10 and 10 at 4 m/s.
            let x = 10.0 - ((t * 4.0) % 40.0 - 20.0).abs();
            put(&mut game, human, [x, -25.0]);
            game.step();
            let hp = game.world.entities.of::<crate::entities::Health>(human).hp;
            dealt += u32::from(PLAYER_MAX_HP - hp);
            game.world.entities.get_mut::<crate::entities::Health>(human).unwrap().hp = PLAYER_MAX_HP;
        }
        let _ = bot;
        dealt
    };
    let mut hit_at_all = 0;
    let mut hit_well = 0;
    for seed in 1..=8 {
        hit_at_all += damage_done(0.0, seed);
        hit_well += damage_done(1.0, seed);
    }
    assert!(hit_well > hit_at_all * 2, "skill 1 did {hit_well}, skill 0 did {hit_at_all}");
    assert!(hit_at_all > 0, "skill 0 never hit at all");
}

#[test]
fn it_leads_a_moving_target_and_aims_over_the_drop() {
    let gun = shared::items::def(shared::items::ITEM_AK5).unwrap();
    let eye = [0.0, 1.0, 0.0];
    let still = aim_point(eye, [0.0, 0.7, -140.0], [0.0; 3], gun, 1.0);
    // Half a second's flight: a quarter of `GRAVITY * BULLET_GRAVITY_SCALE` metres of drop.
    let flight = 140.0 / BULLET_SPEED;
    assert!((still[1] - (0.7 + CHEST) - 0.5 * GRAVITY * BULLET_GRAVITY_SCALE * flight * flight).abs() < 0.02, "{still:?}");
    let running = aim_point(eye, [0.0, 0.7, -140.0], [5.0, 0.0, 0.0], gun, 1.0);
    assert!((running[0] - 5.0 * flight).abs() < 0.02, "{running:?}");
    let half = aim_point(eye, [0.0, 0.7, -140.0], [5.0, 0.0, 0.0], gun, 0.5);
    assert!((half[0] - 2.5 * flight).abs() < 0.02, "{half:?}");
    let shotgun = shared::items::def(shared::items::ITEM_SHOTGUN).unwrap();
    assert_eq!(aim_point(eye, [0.0, 0.7, -10.0], [5.0, 0.0, 0.0], shotgun, 1.0), [0.0, 0.7 + CHEST, -10.0], "a hitscan round needs no lead");
}

#[test]
fn it_fights_with_its_k98_rather_than_a_revolver_or_a_sniper() {
    let mut game = game(false);
    let bot = guard(&mut game, 0.5);
    let items = [shared::items::ITEM_REVOLVER, shared::items::ITEM_SNIPER, shared::items::ITEM_K98, 0, 0];
    game.world.entities.get_mut::<Player>(bot).unwrap().hands.hotbar = crate::game::hotbar_of(items);
    let human = join(&mut game);
    put(&mut game, human, [0.0, -40.0]);
    run(&mut game, 0.5);
    assert_eq!(game.world.entities.of::<Player>(bot).held().item, shared::items::ITEM_K98);
}

#[test]
fn it_takes_the_shotgun_up_close_and_a_rifle_further_out() {
    let mut game = game(false);
    let bot = guard(&mut game, 0.5);
    // The standard loadout has no shotgun: one is carried in the last slot.
    game.world.entities.get_mut::<Player>(bot).unwrap().hands.hotbar[4] = ItemSlot { item: shared::items::ITEM_SHOTGUN, count: 1, ammo: shared::items::def(shared::items::ITEM_SHOTGUN).unwrap().mag };
    let human = join(&mut game);
    put(&mut game, human, [0.0, -6.0]);
    run(&mut game, 0.5);
    assert_eq!(game.world.entities.of::<Player>(bot).held().item, shared::items::ITEM_SHOTGUN);
    put(&mut game, human, [0.0, -40.0]);
    run(&mut game, 0.5);
    assert_eq!(game.world.entities.of::<Player>(bot).held().item, shared::items::ITEM_AK5);
}

#[test]
fn it_stands_off_at_the_distance_its_gun_is_good_at() {
    let mut game = game(false);
    let bot = guard(&mut game, 0.5);
    let human = join(&mut game);
    put(&mut game, human, [0.0, -45.0]);
    run(&mut game, 0.3);
    // Someone who cannot die, standing still.
    for _ in 0..8 * TICK_RATE {
        game.world.entities.get_mut::<crate::entities::Health>(human).unwrap().hp = PLAYER_MAX_HP;
        game.step();
    }
    let gap = distance_2d(feet(&game, bot), feet(&game, human));
    assert!(gap > 10.0 && gap < 20.0, "stood off at {gap} m");
}

#[test]
fn it_reloads_when_empty_and_tops_up_between_fights() {
    let mut game = game(false);
    let bot = guard(&mut game, 0.5);
    game.step();
    let slot = game.world.entities.of::<Player>(bot).hands.selected.unwrap();
    let mag = shared::items::def(game.world.entities.of::<Player>(bot).held().item).unwrap().mag;
    game.world.entities.get_mut::<Player>(bot).unwrap().hands.hotbar[slot].ammo = 3;
    run(&mut game, 4.0);
    assert_eq!(rounds_left(&game, bot), mag, "topped up with no one about");
    let human = join(&mut game);
    put(&mut game, human, [0.0, -25.0]);
    game.world.entities.get_mut::<Player>(bot).unwrap().hands.hotbar[slot].ammo = 0;
    run(&mut game, 0.5);
    assert!(game.world.entities.of::<Player>(bot).hands.reload_left > 0, "reloading in the middle of a fight");
}

#[test]
fn it_shoots_from_its_eye_along_its_look() {
    let mut game = game(false);
    let bot = guard(&mut game, 1.0);
    let human = join(&mut game);
    put(&mut game, human, [0.0, -25.0]);
    let spawn = (0..TICK_RATE)
        .find_map(|_| {
            game.step();
            game.world.bullets.iter().find(|b| b.shooter == bot).copied()
        })
        .expect("fired");
    // Kneeling or standing: its eye, wherever that is.
    let eye = game.world.entities.of::<Player>(bot).eye()[1];
    assert!((shared::quant::from_cm(spawn.y) - eye).abs() < 0.06, "from {} m, eye at {eye} m", shared::quant::from_cm(spawn.y));
    assert!(spawn.vx.unsigned_abs() < spawn.vz.unsigned_abs() / 10, "straight down its look: {spawn:?}");
}

/// How high over the ground the rounds of a bot kept in `stance` pass someone 12 m off who holds `buttons`, on the
/// average once its aim has settled, metres.
fn rounds_pass(stance: u32, buttons: u32) -> f32 {
    let mut game = game(false);
    game.world.rng = crate::rng::Rng::from_seed(5);
    let bot = guard(&mut game, 1.0);
    // The rifle alone: a grenade would throw them off their feet.
    arm(&mut game, bot, false);
    let human = join(&mut game);
    disarm(&mut game, human);
    let mut heights = Vec::new();
    for seq in 1..12 * TICK_RATE {
        put(&mut game, human, [0.0, -12.0]);
        game.world.entities.get_mut::<Health>(human).unwrap().hp = PLAYER_MAX_HP;
        {
            let mut mind = game.world.entities.get_mut::<Bot>(bot).unwrap();
            (mind.pose, mind.pose_left, mind.nerve) = (stance, 100, 1.0);
        }
        game.handle(Command::Input(human, 0, vec![InputFrame { seq, buttons, ..Default::default() }]));
        game.world.bullets.clear();
        game.step();
        if seq > 4 * TICK_RATE {
            heights.extend(game.world.bullets.iter().filter(|b| b.shooter == bot).map(|b| {
                let away = -12.0 - shared::quant::from_cm(b.z);
                shared::quant::from_cm(b.y) + away * f32::from(b.vy) / f32::from(b.vz)
            }));
        }
    }
    assert!(heights.len() > 15, "only {} rounds", heights.len());
    heights.iter().sum::<f32>() / heights.len() as f32
}

#[test]
fn its_rounds_go_for_the_chest_whichever_of_them_kneels() {
    for stance in [0, BUTTON_CROUCH] {
        for (buttons, chest) in [(0, sim::STANDING_Y + CHEST), (BUTTON_CROUCH, sim::STANDING_Y + CHEST - KNEEL_DROP)] {
            let height = rounds_pass(stance, buttons);
            assert!((height - chest).abs() < 0.1, "from stance {stance} at one holding {buttons}: {height} m up, not {chest}");
        }
    }
}

#[test]
fn behind_a_wall_it_can_see_over_but_not_fire_over_on_its_knee_it_stands_to_fire() {
    // Between its eye on its knee, 1.15 m up, and on its feet, 1.45 m.
    let mut game = walled([-10, -3, 10, -2], 1.25);
    let bot = guard(&mut game, 1.0);
    arm(&mut game, bot, false);
    let human = join(&mut game);
    disarm(&mut game, human);
    let mut fired = 0;
    for _ in 0..15 * TICK_RATE {
        put(&mut game, bot, [0.0, 0.0]);
        put(&mut game, human, [0.0, -14.0]);
        game.world.entities.get_mut::<Health>(human).unwrap().hp = PLAYER_MAX_HP;
        game.step();
        let buttons = game.world.entities.of::<Player>(bot).input.buttons();
        if buttons & BUTTON_FIRE != 0 {
            fired += 1;
            assert_eq!(buttons & BUTTON_CROUCH, 0, "firing into the wall");
        }
    }
    assert!(fired > 0, "it never fired");
}

#[test]
fn it_walks_round_a_wall_across_its_route() {
    let mut game = game(true);
    // Either side of the wall at x = 10..12, which runs from z = -30 to 30.
    let bot = game.add_bot([0.0, 0.0], TEAM_BOTS, vec![[0.0, 0.0], [25.0, 0.0]]).unwrap();
    let mut furthest: f32 = 0.0;
    for _ in 0..(60 * TICK_RATE) {
        game.step();
        let [x, _, z] = feet(&game, bot);
        assert!(!(x > 9.5 && x < 12.5 && z.abs() < 29.5), "in the wall at {x}, {z}");
        furthest = furthest.max(x);
        if distance_2d(feet(&game, bot), [25.0, 0.0, 0.0]) < REACHED {
            return;
        }
    }
    panic!("never got round: furthest x {furthest}, at {:?}", feet(&game, bot));
}

/// The flat world with a fence or wall of `kind` right across it at x = 10.
fn lined(kind: u8) -> Game {
    let points: Vec<[i32; 2]> = (-33..=33).map(|n| [1_000, n * 300]).collect();
    let line = shared::world::Line { kind, base: vec![0; points.len()], points, end: true };
    Game::new(WorldFile { version: WORLD_VERSION, half_extent: 10_000, spawns: vec![[-5_000, -5_000]], lines: vec![(0, 0, line)], ..Default::default() }, 0).unwrap()
}

#[test]
fn a_soldier_jumps_a_guard_rail_or_a_low_wall_with_no_way_round_and_not_a_fence() {
    for (kind, over) in [(shared::world::LINE_GUARDRAIL, true), (shared::world::LINE_WALL, true), (shared::world::LINE_FENCE, false)] {
        let mut game = lined(kind);
        let bot = game.add_bot([0.0, 0.0], TEAM_BOTS, vec![[0.0, 0.0], [25.0, 0.0]]).unwrap();
        game.world.entities.get_mut::<Bot>(bot).unwrap().march = true;
        run(&mut game, 7.0);
        assert_eq!(feet(&game, bot)[0] > 20.0, over, "line of kind {kind}: at {:?}", feet(&game, bot));
    }
}

#[test]
fn a_soldier_goes_round_vehicles_parked_across_its_way_without_running_into_them() {
    let mut game = game(false);
    // Three abreast, broadside on.
    for z in [-7.0, 0.0, 7.0] {
        crate::mechanics::vehicles::park(&mut game.world, shared::protocol::KIND_PBV, [12.0, z], 0.0).unwrap();
    }
    run(&mut game, 2.0);
    let bot = game.add_bot([0.0, 0.0], TEAM_BOTS, vec![[0.0, 0.0], [25.0, 0.0]]).unwrap();
    game.world.entities.get_mut::<Bot>(bot).unwrap().march = true;
    let mut last = feet(&game, bot);
    for second in 0..9 {
        run(&mut game, 1.0);
        let now = feet(&game, bot);
        assert!(distance_2d(last, now) > 1.5 || now[0] > 22.0, "held up at {now:?} after {second} s");
        last = now;
    }
    assert!(last[0] > 22.0, "at {last:?}");
}

/// A flat world 400 m wide with a house 6 m high over x = 10 to 20 and z = -15 to 15, and its id.
fn housed() -> (Game, shared::world::ObjId) {
    use shared::world::{Building, ObjId};
    let corners = [[1_000, -1_500], [2_000, -1_500], [2_000, 1_500], [1_000, 1_500]];
    let vertices = [0, 600].into_iter().flat_map(|y| corners.map(|[x, z]| [x, y, z])).collect();
    let triangles = vec![[0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7], [4, 5, 6], [4, 6, 7], [0, 2, 1], [0, 3, 2]];
    let house = Building { height: 600, footprint: corners.to_vec(), base: 0, first: 0, walls: 8, roof: 2, ..Default::default() };
    let id = ObjId { col: 0, row: 0, index: 0 };
    let map = WorldFile { version: WORLD_VERSION, half_extent: 20_000, spawns: vec![[-5_000, -5_000]], buildings: vec![house], building_ids: vec![id], building_triangles: vec![[0, 12]], collision: CollisionMesh { vertices, triangles }, ..Default::default() };
    (Game::new(map, 0).unwrap(), id)
}

/// The way on foot from `from` to `to`, from one end of the house to beyond the other.
fn way(game: &mut Game, from: [f32; 2], to: [f32; 2]) -> Option<Vec<[f32; 2]>> {
    let world = &mut game.world;
    world.nav.find_path(&world.physics, &world.map, [from[0], 0.0, from[1]], [to[0], 0.0, to[1]], &mut 1_000_000)
}

#[test]
fn a_way_leads_through_a_house_by_the_holes_shot_in_it() {
    let (mut game, house) = housed();
    let (from, to) = ([5.0, 0.0], [25.0, 0.0]);
    assert!(way(&mut game, from, [15.0, 0.0]).is_none(), "nobody gets into a whole house");
    let length = |way: Vec<[f32; 2]>| std::iter::once(from).chain(way).collect::<Vec<_>>().windows(2).map(|leg| (leg[1][0] - leg[0][0]).hypot(leg[1][1] - leg[0][1])).sum::<f32>();
    let round = way(&mut game, from, to).map(length).expect("a way round");
    for x in [10.0, 20.0] {
        game.world.carve(house, [x, 1.0, 0.0], 2.0).expect("a hole");
    }
    run(&mut game, 0.1);
    let through = way(&mut game, from, to).map(length).expect("a way through");
    assert!(round > 30.0 && through < 24.0, "{round} m round it and {through} m through it");
}

/// A bot in a corner of the house, with somewhere to be outside it. It `came_in` by a hole too narrow for the grid, or the house is whole and it
/// was always in there.
fn indoors(came_in: bool) -> (Game, u32) {
    let (mut game, house) = housed();
    for y in [0.2, 0.9, 1.6].into_iter().filter(|_| came_in) {
        game.world.carve(house, [10.0, y, 0.0], 0.9).expect("a hole");
    }
    let bot = game.add_bot([-20.0, 0.0], TEAM_BOTS, vec![[-20.0, 0.0]]).unwrap();
    game.world.entities.get_mut::<Bot>(bot).unwrap().march = true;
    run(&mut game, 0.5);
    assert!(way(&mut game, [18.0, 13.0], [-20.0, 0.0]).is_none(), "the grid knows no way out");
    if came_in {
        for x in [8.0, 12.0] {
            put(&mut game, bot, [x, 0.0]);
            game.step();
        }
    } else {
        game.world.entities.get_mut::<Bot>(bot).unwrap().walk = Walk::new();
    }
    put(&mut game, bot, [18.0, 13.0]);
    (game, bot)
}

#[test]
fn a_soldier_leaves_a_house_by_the_hole_it_came_in_by() {
    let (mut game, bot) = indoors(true);
    run(&mut game, 14.0);
    assert!(feet(&game, bot)[0] < -15.0, "at {:?}", feet(&game, bot));
}

#[test]
fn a_soldier_shut_in_is_set_down_outside_once_nobody_is_there_to_see_it() {
    let (mut game, bot) = indoors(false);
    let human = join(&mut game);
    put(&mut game, human, [40.0, 40.0]);
    game.world.entities.get_mut::<Player>(human).unwrap().team = TEAM_BOTS;
    run(&mut game, 40.0);
    assert!(feet(&game, bot)[0] > 10.0, "it is still in there");
    put(&mut game, human, [-190.0, -190.0]);
    run(&mut game, 30.0);
    assert!(feet(&game, bot)[0] < 10.0, "at {:?}", feet(&game, bot));
}

#[test]
fn a_calm_bot_shot_from_behind_turns_round_and_fights_back() {
    let mut game = game(false);
    let bot = guard(&mut game, 0.5);
    let human = join(&mut game);
    put(&mut game, human, [0.0, 30.0]);
    run(&mut game, 1.0);
    assert_eq!(game.world.entities.of::<Bot>(bot).mode, BotMode::Patrol, "it does not see behind it");
    damage_entity(&mut game.world, bot, Harm::new(10, Some(human), 0));
    run(&mut game, 1.0);
    let mind = &game.world.entities.of::<Bot>(bot);
    assert_eq!((mind.mode, mind.sight.target, mind.sight.sees), (BotMode::Pursue, Some(human), true));
}

#[test]
fn it_goes_to_look_where_it_heard_a_gunshot_and_searches_there() {
    let mut game = game(true);
    let bot = guard(&mut game, 0.5);
    disarm(&mut game, bot);
    // Behind the wall, out of sight: only heard.
    let shot = [25.0, sim::STANDING_Y, 0.0];
    make_noise(&mut game.world, shot, None, HEAR_SHOT);
    game.step();
    assert_eq!(game.world.entities.of::<Bot>(bot).mode, BotMode::Pursue);
    assert_eq!(game.world.entities.of::<Bot>(bot).sight.target, None, "it has seen no one");
    for _ in 0..(25 * TICK_RATE) {
        game.step();
        if game.world.entities.of::<Bot>(bot).mode != BotMode::Pursue {
            assert_eq!(game.world.entities.of::<Bot>(bot).mode, BotMode::Search);
            let gap = distance_2d(feet(&game, bot), shot);
            assert!(gap < 2.0 + 25.0 * 0.25, "searching {gap} m from the shot");
            return;
        }
    }
    panic!("never got there: at {:?}", feet(&game, bot));
}

#[test]
fn a_blast_carries_further_than_a_gunshot_and_its_own_shots_are_not_news() {
    let mut game = game(false);
    let bot = guard(&mut game, 0.5);
    let far = [0.0, sim::STANDING_Y, 95.0];
    make_noise(&mut game.world, far, None, HEAR_SHOT);
    make_noise(&mut game.world, [0.0, 0.0, 0.0], Some(bot), HEAR_SHOT);
    game.step();
    assert_eq!(game.world.entities.of::<Bot>(bot).mode, BotMode::Patrol);
    crate::mechanics::combat::blast(
        &mut game.world,
        crate::mechanics::combat::Blast { point: far, radius: 1.0, damage: 0.0, knock: 0.0, dir: [0.0, 0.0, 1.0], attacker: None, weapon: 0 },
    );
    game.step();
    assert_eq!(game.world.entities.of::<Bot>(bot).mode, BotMode::Pursue);
    let rough = 0.13 * distance_2d(feet(&game, bot), far);
    assert!(distance_2d(game.world.entities.of::<Bot>(bot).sight.last_seen, far) < rough);
}

#[test]
fn a_bot_in_a_fight_is_not_drawn_off_by_noises() {
    let mut game = game(false);
    let bot = guard(&mut game, 0.5);
    disarm(&mut game, bot);
    let human = join(&mut game);
    put(&mut game, human, [0.0, -20.0]);
    run(&mut game, 0.5);
    assert!(game.world.entities.of::<Bot>(bot).sight.sees);
    for _ in 0..TICK_RATE {
        make_noise(&mut game.world, [0.0, sim::STANDING_Y, 30.0], None, HEAR_BLAST);
        game.step();
    }
    let mind = &game.world.entities.of::<Bot>(bot);
    assert_eq!((mind.sight.target, mind.sight.sees), (Some(human), true));
    assert!(distance_2d(mind.sight.last_seen, feet(&game, human)) < 0.5);
}

#[test]
fn a_teammate_firing_behind_a_wall_brings_it_running() {
    let mut game = game(true);
    // One bot fights someone in front of it; another, past the wall and facing away, cannot see either.
    let fighter = guard(&mut game, 1.0);
    let human = join(&mut game);
    put(&mut game, human, [0.0, -25.0]);
    let helper = game.add_bot([30.0, 0.0], TEAM_BOTS, vec![[30.0, 0.0]]).unwrap();
    game.world.entities.get_mut::<Bot>(helper).unwrap().yaw = -PI / 2.0;
    let mut stood = Vec::new();
    for _ in 0..(2 * TICK_RATE) {
        stood.push(feet(&game, fighter));
        game.step();
    }
    let mind = &game.world.entities.of::<Bot>(helper);
    assert_eq!(mind.mode, BotMode::Pursue, "heard nothing");
    assert!(stood.iter().any(|&at| distance_2d(mind.sight.last_seen, at) < 8.0), "went to look at {:?}, not where the fighter fired from", mind.sight.last_seen);
}

#[test]
fn others_close_by_push_a_bot_away_and_far_ones_do_not() {
    let crowd = [(1, [0.0, 0.0]), (2, [1.0, 0.0]), (3, [50.0, 0.0])];
    let [x, z] = push(1, [0.0, 0.0, 0.0], &crowd);
    assert!(x < -0.5 && z.abs() < 1e-6, "pushed west by the one at 1 m east: {x}, {z}");
    assert_eq!(push(3, [50.0, 0.0, 0.0], &crowd), [0.0, 0.0], "nobody near");
    // Two on one spot are pushed in opposite directions.
    let same = [(1, [5.0, 5.0]), (2, [5.0, 5.0])];
    let (a, b) = (push(1, [5.0, 0.0, 5.0], &same), push(2, [5.0, 0.0, 5.0], &same));
    assert!(a[0].hypot(a[1]) > 0.9 && (a[0] + b[0]).abs() < 1e-6 && (a[1] + b[1]).abs() < 1e-6, "{a:?} {b:?}");
    // However many crowd round, the push is never more than 1.
    let many: Vec<(u32, [f32; 2])> = (0..9).map(|i| (10 + i, [0.5, 0.0])).collect();
    let [x, z] = push(1, [0.0, 0.0, 0.0], &many);
    assert!(x.hypot(z) <= 1.0 + 1e-6);
}

/// The smallest gap between any two of `ids`.
fn closest(game: &Game, ids: &[u32]) -> f32 {
    let mut least = f32::MAX;
    for (n, &a) in ids.iter().enumerate() {
        for &b in &ids[n + 1..] {
            least = least.min(distance_2d(feet(game, a), feet(game, b)));
        }
    }
    least
}

#[test]
fn bots_that_start_on_one_spot_spread_out_instead_of_walking_as_one() {
    let mut game = game(false);
    let route = vec![[0.0, 0.0], [30.0, 0.0], [30.0, 30.0]];
    let ids: Vec<u32> = (0..3).map(|_| game.add_bot([0.0, 0.0], TEAM_BOTS, route.clone()).unwrap()).collect();
    run(&mut game, 8.0);
    let gap = closest(&game, &ids);
    assert!(gap > 1.0, "the closest two are {gap} m apart");
}

/// A bot of temper `temper` at the origin, and someone 20 m off that it has seen.
fn in_a_fight(wall: bool, temper: Temper) -> (Game, u32, u32) {
    let mut game = game(wall);
    let bot = game.add_bot([0.0, 0.0], TEAM_BOTS, vec![]).unwrap();
    game.world.entities.get_mut::<Bot>(bot).unwrap().temper = temper;
    let human = join(&mut game);
    put(&mut game, human, [0.0, -20.0]);
    run(&mut game, 0.5);
    (game, bot, human)
}

fn shoot_at(game: &mut Game, victim: u32, attacker: u32) {
    let harm = Harm::new(10, Some(attacker), 0);
    damage_entity(&mut game.world, victim, harm);
    game.step();
}

#[test]
fn a_round_passing_close_shakes_it_but_one_going_elsewhere_does_not() {
    let (mut game, bot, human) = in_a_fight(false, Temper::EVEN);
    let at = feet(&game, bot);
    let eye = [at[0], at[1], at[2] - 20.0];
    make_shot(&mut game.world, eye, Some(human), [1.0, 0.0, 0.0]);
    game.step();
    assert!(game.world.entities.of::<Bot>(bot).nerve >= 0.99, "wide of it");
    make_shot(&mut game.world, eye, Some(human), [0.0, 0.0, 1.0]);
    game.step();
    assert!(game.world.entities.of::<Bot>(bot).nerve < 0.95, "right past it");
}

#[test]
fn a_teammates_round_does_not_shake_it() {
    let (mut game, bot, _) = in_a_fight(false, Temper::EVEN);
    let friend = game.add_bot([0.0, -40.0], TEAM_BOTS, vec![]).unwrap();
    make_shot(&mut game.world, [0.0, 1.0, -20.0], Some(friend), [0.0, 0.0, 1.0]);
    game.step();
    assert!(game.world.entities.of::<Bot>(bot).nerve >= 0.99);
}

#[test]
fn nerve_comes_back_with_time() {
    let (mut game, bot, human) = in_a_fight(false, Temper::EVEN);
    put(&mut game, human, [0.0, 90.0]);
    game.world.entities.get_mut::<Bot>(bot).unwrap().nerve = 0.5;
    run(&mut game, 2.0);
    assert!(game.world.entities.of::<Bot>(bot).nerve > 0.55);
}

#[test]
fn broken_with_no_cover_it_stops_and_goes_flat() {
    let (mut game, bot, human) = in_a_fight(false, Temper::EVEN);
    put(&mut game, human, [0.0, -50.0]);
    game.world.entities.get_mut::<Bot>(bot).unwrap().nerve = 0.1;
    let start = feet(&game, bot);
    run(&mut game, 0.5);
    assert!(game.world.entities.of::<Player>(bot).character.prone, "flat on open ground");
    assert_eq!(game.world.entities.of::<Bot>(bot).mode, BotMode::Pursue, "nowhere to go");
    assert!(distance_2d(start, feet(&game, bot)) < 1.5, "it does not advance");
}

#[test]
fn a_bot_with_no_fear_never_breaks() {
    let (mut game, bot, _) = in_a_fight(false, Temper { courage: 1.0, aggression: 0.5, patience: 0.5 });
    game.world.entities.get_mut::<Bot>(bot).unwrap().nerve = 0.0;
    game.step();
    let mind = &game.world.entities.of::<Bot>(bot);
    assert!(!nerve::broken(mind) && !nerve::frozen(mind));
}

#[test]
fn the_same_fire_breaks_a_coward_and_not_a_brave_soldier() {
    let shaken = |courage: f32| {
        let mut bot = Bot::new([0.0; 2], vec![]);
        bot.temper.courage = courage;
        for _ in 0..3 {
            nerve::shake(&mut bot, 0.2);
        }
        nerve::broken(&bot)
    };
    assert!(shaken(0.0) && !shaken(0.8));
}

/// A broken bot of full patience at `[x, z]`, with one round left, and someone unarmed at `threat`.
fn broken_bot(game: &mut Game, at: [f32; 2], threat: [f32; 2]) -> u32 {
    let bot = game.add_bot(at, TEAM_BOTS, vec![]).unwrap();
    game.world.entities.get_mut::<Bot>(bot).unwrap().temper = Temper { courage: 0.0, aggression: 0.5, patience: 1.0 };
    let human = join(game);
    put(game, human, threat);
    game.world.entities.get_mut::<Player>(human).unwrap().hands.hotbar = Default::default();
    // Calm, it sees only what is in front of it.
    game.world.entities.get_mut::<Bot>(bot).unwrap().yaw = heading([at[0], 0.0, at[1]], [threat[0], 0.0, threat[1]]);
    run(game, 0.7);
    assert!(game.world.entities.of::<Bot>(bot).sight.sees, "it has seen them");
    game.world.entities.get_mut::<Bot>(bot).unwrap().nerve = 0.1;
    let slot = game.world.entities.of::<Bot>(bot).slot as usize;
    game.world.entities.get_mut::<Player>(bot).unwrap().hands.hotbar[slot].ammo = 1;
    bot
}

#[test]
fn broken_by_the_end_of_a_wall_it_gets_behind_it_and_reloads_there() {
    // The wall runs across x = 10..12 and ends at z = 30, a few steps away.
    for seed in 1..=8 {
        let mut game = game(true);
        game.world.rng = crate::rng::Rng::from_seed(seed);
        let bot = broken_bot(&mut game, [8.0, 27.0], [-15.0, 27.0]);
        let mut hidden = false;
        for _ in 0..(8 * TICK_RATE) {
            game.step();
            let mind = game.world.entities.of::<Bot>(bot);
            hidden |= mind.mode == BotMode::Cover && feet(&game, bot)[0] > 12.0 && feet(&game, bot)[2] < 30.0;
            if hidden {
                break;
            }
        }
        assert!(hidden, "seed {seed}: ended at {:?}, {:?}", feet(&game, bot), game.world.entities.of::<Bot>(bot).mode);
        run(&mut game, 3.0);
        assert!(game.world.entities.of::<Player>(bot).held().ammo > 1, "seed {seed}: reloaded behind the wall");
    }
}

#[test]
fn the_far_side_of_a_wall_too_long_to_get_round_is_no_cover_and_a_coward_runs_instead() {
    for seed in 1..=8 {
        let mut game = game(true);
        game.world.rng = crate::rng::Rng::from_seed(seed);
        let bot = broken_bot(&mut game, [8.0, 0.0], [-10.0, 0.0]);
        let start = feet(&game, bot);
        run(&mut game, 2.0);
        assert_ne!(game.world.entities.of::<Bot>(bot).mode, BotMode::Cover, "seed {seed}");
        assert_eq!(game.world.entities.of::<Bot>(bot).mode, BotMode::Evade, "seed {seed}: it runs");
        assert!(distance_2d(start, feet(&game, bot)) > 4.0, "seed {seed}: away from where it was");
    }
}

#[test]
fn it_comes_out_of_cover_once_steady() {
    let mut game = game(false);
    let bot = game.add_bot([0.0, 0.0], TEAM_BOTS, vec![]).unwrap();
    {
        let mut mind = game.world.entities.get_mut::<Bot>(bot).unwrap();
        mind.mode = BotMode::Cover;
        mind.mode_left = 1000;
        mind.cover = Some([0.0, 0.0, 0.0]);
        mind.sight.last_seen = [20.0, 1.0, 0.0];
    }
    run(&mut game, 0.2);
    let mind = game.world.entities.of::<Bot>(bot);
    assert_eq!(mind.mode, BotMode::Pursue);
    assert!(mind.cover.is_none());
    assert!((mind.sight.last_seen[2]).abs() >= 3.0, "comes out to one side: {:?}", mind.sight.last_seen);
}

#[test]
fn its_first_rounds_go_wide_and_walk_in() {
    let (mut game, bot, human) = in_a_fight(false, Temper { courage: 1.0, aggression: 0.0, patience: 0.5 });
    game.world.entities.get_mut::<Bot>(bot).unwrap().aim.skill = 1.0;
    let off = |game: &Game| {
        let mind = game.world.entities.of::<Bot>(bot);
        (shared::quant::wrap_angle(mind.yaw - heading(feet(game, bot), feet(game, human)))).abs()
    };
    {
        let mut mind = game.world.entities.get_mut::<Bot>(bot).unwrap();
        mind.aim.side = [1.0, 0.0];
        mind.aim.tracked = 0;
    }
    run(&mut game, 0.2);
    let early = off(&game);
    run(&mut game, 3.0);
    let late = off(&game);
    assert!(early > 0.03, "wide at first: {early}");
    assert!(late < 0.02, "on them later: {late}");
}

#[test]
fn it_dies_calm_of_mind() {
    let (mut game, bot, human) = in_a_fight(false, Temper::EVEN);
    game.world.entities.get_mut::<Bot>(bot).unwrap().nerve = 0.1;
    shoot_at(&mut game, bot, human);
    game.world.entities.get_mut::<Bot>(bot).unwrap().cover = Some([1.0, 0.0, 1.0]);
    damage_entity(&mut game.world, bot, Harm::new(250, Some(human), 0));
    game.step();
    game.step();
    let mind = game.world.entities.of::<Bot>(bot);
    assert_eq!((mind.nerve, mind.cover), (1.0, None));
}

#[test]
fn it_can_hit_someone_lying_down() {
    let mut game = game(false);
    game.world.rng = crate::rng::Rng::from_seed(5);
    let bot = guard(&mut game, 1.0);
    let human = join(&mut game);
    put(&mut game, human, [0.0, -20.0]);
    let mut struck = 0;
    for seq in 1..=6 * TICK_RATE {
        game.handle(Command::Input(human, 0, vec![InputFrame { seq, buttons: BUTTON_PRONE, ..Default::default() }]));
        game.step();
        let health = game.world.entities.of::<crate::entities::Health>(human).hp;
        struck = struck.max(u32::from(PLAYER_MAX_HP - health));
        game.world.entities.get_mut::<crate::entities::Health>(human).unwrap().hp = PLAYER_MAX_HP;
    }
    assert!(game.world.entities.of::<Player>(human).character.prone && game.world.entities.of::<Bot>(bot).sight.sees);
    assert!(struck > 0, "never hit them");
}

/// `count` steady bots of skill 0 in a line 30 m from someone unarmed at the origin, all facing them.
fn crowd_on(game: &mut Game, count: usize) -> (u32, Vec<u32>) {
    game.world.rng = crate::rng::Rng::from_seed(9);
    let human = join(game);
    put(game, human, [0.0, 0.0]);
    game.world.entities.get_mut::<Player>(human).unwrap().hands.hotbar = Default::default();
    let bots: Vec<u32> = (0..count)
        .map(|n| {
            let id = guard(game, 0.0);
            put(game, id, [(n as f32 - count as f32 / 2.0) * 4.0, -30.0]);
            let mut mind = game.world.entities.get_mut::<Bot>(id).unwrap();
            mind.home = [(n as f32 - count as f32 / 2.0) * 4.0, -30.0];
            mind.route = vec![mind.home];
            mind.yaw = std::f32::consts::PI;
            id
        })
        .collect();
    (human, bots)
}

fn keep_alive(game: &mut Game, human: u32, seconds: f32) {
    for _ in 0..(seconds * TICK_RATE as f32) as u32 {
        game.world.entities.get_mut::<crate::entities::Health>(human).unwrap().hp = PLAYER_MAX_HP;
        game.step();
    }
}

fn with_role(game: &Game, bots: &[u32], role: Role) -> Vec<u32> {
    bots.iter().copied().filter(|&id| game.world.entities.of::<Bot>(id).role == role).collect()
}

#[test]
fn only_a_few_of_a_crowd_attack_and_the_rest_keep_busy() {
    let mut game = game(false);
    let (human, bots) = crowd_on(&mut game, 8);
    keep_alive(&mut game, human, 2.0);
    let attackers = with_role(&game, &bots, Role::Attacker);
    let distant = attackers.iter().filter(|&&id| distance_2d(feet(&game, id), feet(&game, human)) > 8.0).count();
    assert!(distant <= 2, "{distant} attackers at skill 0");
    assert_eq!(with_role(&game, &bots, Role::Flanker).len(), 2);
    assert!(!with_role(&game, &bots, Role::Suppressor).is_empty());
}

#[test]
fn an_attacker_dying_hands_its_token_on() {
    let mut game = game(false);
    let (human, bots) = crowd_on(&mut game, 8);
    keep_alive(&mut game, human, 1.5);
    let waiting = with_role(&game, &bots, Role::Suppressor);
    for id in with_role(&game, &bots, Role::Attacker) {
        damage_entity(&mut game.world, id, Harm::new(PLAYER_MAX_HP, Some(human), 0));
    }
    keep_alive(&mut game, human, 1.0);
    assert!(waiting.iter().any(|&id| game.world.entities.of::<Bot>(id).role == Role::Attacker), "someone stepped up");
}

#[test]
fn a_flanker_gets_round_the_side_and_is_next_for_a_token() {
    let mut game = game(false);
    let (human, bots) = crowd_on(&mut game, 8);
    keep_alive(&mut game, human, 1.5);
    let flankers = with_role(&game, &bots, Role::Flanker);
    assert_eq!(flankers.len(), 2);
    keep_alive(&mut game, human, 9.0);
    let round = flankers.iter().filter(|&&id| feet(&game, id)[2] > -12.0 || game.world.entities.of::<Bot>(id).role == Role::Attacker).count();
    assert!(round > 0, "at {:?}", flankers.iter().map(|&id| feet(&game, id)).collect::<Vec<_>>());
}

#[test]
fn right_next_to_the_target_a_bot_fights_token_or_no_token() {
    let mut game = game(false);
    let (human, bots) = crowd_on(&mut game, 8);
    keep_alive(&mut game, human, 1.0);
    let waiting = with_role(&game, &bots, Role::Suppressor)[0];
    put(&mut game, waiting, [3.0, 3.0]);
    keep_alive(&mut game, human, 0.8);
    assert_eq!(game.world.entities.of::<Bot>(waiting).role, Role::Attacker);
}

/// How many seconds a calm bot at the origin, facing -Z, takes to see someone at 45 m ahead holding
/// `buttons`, at `tick`; none within 10 s.
fn time_to_see(buttons: u32, lamp: bool, tick: u32) -> Option<f32> {
    let mut game = game(false);
    game.world.tick = tick;
    let bot = guard(&mut game, 0.5);
    let human = join(&mut game);
    put(&mut game, human, [0.0, -45.0]);
    game.world.entities.get_mut::<Player>(human).unwrap().character.chute = false;
    game.world.entities.get_mut::<Player>(human).unwrap().lamp = lamp;
    (1..=10 * TICK_RATE).find_map(|step| {
        game.handle(Command::Input(human, 0, vec![InputFrame { seq: step, buttons, ..Default::default() }]));
        game.step();
        put(&mut game, human, [0.0, -45.0]);
        game.world.entities.of::<Bot>(bot).sight.sees.then_some(step as f32 / TICK_RATE as f32)
    })
}

#[test]
fn a_soldier_told_to_stay_put_rests_while_all_is_quiet_and_a_noise_a_car_against_them_or_an_enemy_wakes_them() {
    let mut game = game(false);
    let id = game.add_bot([20.0, -10.0], TEAM_BOTS, vec![[20.0, -10.0]]).unwrap();
    {
        let mut bot = game.world.entities.get_mut::<Bot>(id).unwrap();
        (bot.march, bot.rest) = (true, Rest::Awake(0));
    }
    let rests = |game: &Game| game.world.entities.of::<Bot>(id).rest == Rest::Resting;
    run(&mut game, 4.0);
    assert!(rests(&game), "nobody is near");
    make_noise(&mut game.world, [60.0, 0.0, -10.0], None, HEAR_SHOT);
    run(&mut game, 0.1);
    assert!(!rests(&game), "a shot wakes it");
    run(&mut game, 15.0);
    assert!(rests(&game), "and it is quiet again");
    crate::mechanics::vehicles::park(&mut game.world, shared::protocol::KIND_PBV, [21.5, -10.0], 0.0).unwrap();
    run(&mut game, 3.0);
    assert!(distance_2d(feet(&game, id), [20.0, 0.0, -10.0]) > 0.5, "it gets out from under a car: {:?}", feet(&game, id));
    run(&mut game, 15.0);
    assert!(rests(&game), "and rests where it stands now");
    let enemy = join(&mut game);
    put(&mut game, enemy, [-60.0, 40.0]);
    run(&mut game, 1.0);
    assert!(!rests(&game), "someone is about");
}

#[test]
fn a_soldier_told_to_stay_put_gets_to_their_post_before_they_rest() {
    let mut game = game(false);
    let id = game.add_bot([40.0, -10.0], TEAM_BOTS, vec![[0.0, -10.0]]).unwrap();
    {
        let mut bot = game.world.entities.get_mut::<Bot>(id).unwrap();
        (bot.march, bot.rest) = (true, Rest::Awake(0));
    }
    run(&mut game, 30.0);
    assert!(distance_2d(feet(&game, id), [0.0, 0.0, -10.0]) < 3.0, "at their post: {:?}", feet(&game, id));
    assert_eq!(game.world.entities.of::<Bot>(id).rest, Rest::Resting, "and at rest there");
}

#[test]
fn two_bots_walking_at_each_other_are_as_easy_to_see_for_each_other() {
    let mut game = game(false);
    // The first to think and the last.
    let ids = [(shared::consts::TEAM_RED, 0.0, -90.0), (shared::consts::TEAM_BLUE, -40.0, 90.0)].map(|(team, z, to)| {
        let id = game.add_bot([0.0, z], team, vec![[0.0, to]]).unwrap();
        disarm(&mut game, id);
        id
    });
    let mut taken_in = [0.0f32; 2];
    for _ in 0..TICK_RATE {
        for (n, id) in ids.into_iter().enumerate() {
            put(&mut game, id, [[0.0, 0.0], [0.0, -40.0]][n]);
            let mut bot = game.world.entities.get_mut::<Bot>(id).unwrap();
            (bot.yaw, bot.mode) = ([0.0, std::f32::consts::PI][n], BotMode::Patrol);
            taken_in[n] = taken_in[n].max(bot.sight.aware);
            bot.sight.aware = 0.0;
        }
        game.step();
        assert!(ids.iter().all(|&id| game.world.entities.of::<Player>(id).input.forward != 0), "both walk");
    }
    assert!(taken_in[0] > 0.0 && (taken_in[0] - taken_in[1]).abs() < 0.01, "a look takes in {taken_in:?} of them");
}

const MIDNIGHT: u32 = (shared::consts::DAY_SECONDS * 0.64 * TICK_RATE as f32) as u32;

#[test]
fn it_takes_someone_in_slower_the_harder_they_are_to_see() {
    let standing = time_to_see(0, false, 0).expect("standing");
    let crouched = time_to_see(BUTTON_CROUCH, false, 0).expect("crouched");
    let lying = time_to_see(BUTTON_PRONE, false, 0).expect("lying");
    let night = time_to_see(0, false, MIDNIGHT).expect("at night");
    let lamp = time_to_see(0, true, MIDNIGHT).expect("with a lamp");
    assert!(standing < crouched && crouched < lying, "{standing} {crouched} {lying}");
    assert!(standing < night, "{standing} {night}");
    assert!(lamp < standing, "a lamp gives them away: {lamp} {standing}");
}

/// A flat 200 m square, one tile, with wheat over everything north of z = -20 m.
fn game_with_a_field(theme: u8) -> Game {
    let wheat = (0..100 * 100).map(|cell| if cell / 100 < 40 { shared::world::CROP_WHEAT } else { shared::world::CROP_NONE }).collect();
    let map = WorldFile { version: WORLD_VERSION, half_extent: 10_000, tile_size: 20_000, spawns: vec![[-5_000, -5_000]], theme, crops: vec![(0, 0, wheat)], ..Default::default() };
    
    Game::new(map, 0).unwrap()
}

/// How many seconds a calm bot at `[0, from]`, facing -Z, takes to see someone at `[0, z]` holding
/// `buttons` and walking if `forward` is not 0, in `game_with_a_field`; none within 10 s.
fn time_to_see_in_wheat(theme: u8, from: f32, z: f32, buttons: u32, forward: i8) -> Option<f32> {
    let mut game = game_with_a_field(theme);
    let bot = guard(&mut game, 0.5);
    put(&mut game, bot, [0.0, from]);
    let human = join(&mut game);
    put(&mut game, human, [0.0, z]);
    game.world.entities.get_mut::<Player>(human).unwrap().character.chute = false;
    (1..=10 * TICK_RATE).find_map(|step| {
        game.handle(Command::Input(human, 0, vec![InputFrame { seq: step, buttons, forward, ..Default::default() }]));
        game.step();
        // Held where they are, at the height their stance has them.
        {
            let mut player = game.world.entities.get_mut::<Player>(human).unwrap();
            (player.character.position[0], player.character.position[2]) = (0.0, z);
        }
        game.world.entities.of::<Bot>(bot).sight.sees.then_some(step as f32 / TICK_RATE as f32)
    })
}

#[test]
fn wheat_hides_someone_low_and_still_in_it_and_half_hides_someone_on_their_feet() {
    use shared::world::THEME_PLAIN;
    let open = time_to_see(0, false, 0).expect("standing in the open");
    let standing = time_to_see_in_wheat(THEME_PLAIN, 0.0, -45.0, 0, 0).expect("standing in the wheat");
    assert!(standing > open * 1.5, "head and shoulders show: {standing} {open}");
    assert_eq!(time_to_see_in_wheat(THEME_PLAIN, 0.0, -45.0, BUTTON_CROUCH, 0), None, "crouched and still");
    assert_eq!(time_to_see_in_wheat(THEME_PLAIN, 0.0, -45.0, BUTTON_PRONE, 0), None, "lying down");
    assert_eq!(time_to_see_in_wheat(THEME_PLAIN, 0.0, -45.0, BUTTON_PRONE, 1), None, "crawling");
    let sneaking = time_to_see_in_wheat(THEME_PLAIN, 0.0, -45.0, BUTTON_CROUCH, 1).expect("crouched and moving parts the wheat");
    assert!(sneaking > standing * 2.0, "{sneaking} {standing}");
}

#[test]
fn wheat_hides_no_one_at_its_edge_under_a_bots_nose_or_in_winter() {
    use shared::world::{THEME_PLAIN, THEME_WINTER};
    // The field ends at z = -20: a metre inside it there is none between them and the bot.
    assert!(time_to_see_in_wheat(THEME_PLAIN, 0.0, -21.0, BUTTON_CROUCH, 0).is_some(), "at the field's edge");
    assert!(time_to_see_in_wheat(THEME_PLAIN, -43.0, -45.0, BUTTON_CROUCH, 0).is_some(), "two metres off");
    assert!(time_to_see_in_wheat(THEME_WINTER, 0.0, -45.0, BUTTON_CROUCH, 0).is_some(), "stubble hides no one");
}

#[test]
fn someone_it_is_watching_is_lost_when_they_drop_into_the_wheat() {
    let mut game = game_with_a_field(shared::world::THEME_PLAIN);
    let bot = guard(&mut game, 0.5);
    let human = join(&mut game);
    put(&mut game, human, [0.0, -45.0]);
    game.world.entities.get_mut::<Player>(human).unwrap().character.chute = false;
    game.world.entities.get_mut::<Player>(human).unwrap().hands.hotbar = Default::default();
    let mut seq = 0;
    let mut hold = |game: &mut Game, buttons: u32, seconds: f32| {
        for _ in 0..(seconds * TICK_RATE as f32) as u32 {
            seq += 1;
            game.handle(Command::Input(human, 0, vec![InputFrame { seq, buttons, ..Default::default() }]));
            game.world.entities.get_mut::<crate::entities::Health>(human).unwrap().hp = PLAYER_MAX_HP;
            game.step();
            put(game, human, [0.0, -45.0]);
        }
    };
    hold(&mut game, 0, 4.0);
    assert!(game.world.entities.of::<Bot>(bot).sight.sees, "it saw them standing in the field");
    hold(&mut game, BUTTON_CROUCH, 1.0);
    let mind = game.world.entities.of::<Bot>(bot);
    assert!(!mind.sight.sees, "they went down into the wheat");
    assert_eq!(mind.mode, BotMode::Pursue, "and it goes to look where they were");
}

#[test]
fn half_aware_on_patrol_it_stops_and_stares() {
    let mut game = game(false);
    let bot = game.add_bot([0.0, 0.0], TEAM_BOTS, vec![[0.0, 0.0], [0.0, 30.0]]).unwrap();
    {
        let mut mind = game.world.entities.get_mut::<Bot>(bot).unwrap();
        mind.next = 1;
        mind.sight.aware = 0.9;
        mind.sight.last_seen = [40.0, 1.0, 0.0];
    }
    run(&mut game, 0.5);
    assert!(feet(&game, bot)[2].abs() < 0.2, "it stopped");
    let mind = game.world.entities.of::<Bot>(bot);
    assert!(shared::quant::wrap_angle(mind.yaw - heading([0.0; 3], [40.0, 0.0, 0.0])).abs() < 0.2, "and looks that way");
}

#[test]
fn hurt_in_cover_it_bandages_itself() {
    let mut game = game(false);
    let bot = game.add_bot([0.0, 0.0], TEAM_BOTS, vec![]).unwrap();
    {
        let mut player = game.world.entities.get_mut::<Player>(bot).unwrap();
        player.hands.hotbar[3] = ItemSlot { item: shared::items::ITEM_BANDAGE, ammo: 0, count: 2 };
    }
    game.world.entities.get_mut::<crate::entities::Health>(bot).unwrap().hp = 50;
    {
        let mut mind = game.world.entities.get_mut::<Bot>(bot).unwrap();
        mind.mode = BotMode::Cover;
        mind.mode_left = 30 * TICK_RATE;
        mind.cover = Some(feet_of([0.0, 0.0]));
        mind.sight.last_seen = [30.0, 1.0, 0.0];
    }
    run(&mut game, 8.0);
    assert!(game.world.entities.of::<crate::entities::Health>(bot).hp > 50, "bandaged");
}

fn feet_of([x, z]: [f32; 2]) -> [f32; 3] {
    [x, sim::STANDING_Y, z]
}

/// A frozen bot of `temper`, alone and in the open, 15 m from someone unarmed.
fn cornered(temper: Temper) -> (Game, u32, u32) {
    let mut game = game(false);
    game.world.rng = crate::rng::Rng::from_seed(11);
    let bot = game.add_bot([0.0, 0.0], TEAM_BOTS, vec![]).unwrap();
    game.world.entities.get_mut::<Bot>(bot).unwrap().temper = temper;
    let human = join(&mut game);
    put(&mut game, human, [0.0, -15.0]);
    game.world.entities.get_mut::<Player>(human).unwrap().hands.hotbar = Default::default();
    run(&mut game, 0.7);
    assert!(game.world.entities.of::<Bot>(bot).sight.sees);
    game.world.entities.get_mut::<Bot>(bot).unwrap().nerve = 0.0;
    (game, bot, human)
}

#[test]
fn cornered_a_timid_bot_puts_its_hands_up_stops_firing_and_later_goes_on() {
    let (mut game, bot, _) = cornered(Temper { courage: 0.0, aggression: 0.5, patience: 0.0 });
    run(&mut game, 1.5);
    assert_eq!(game.world.entities.of::<Bot>(bot).mode, BotMode::Surrender);
    assert!(game.world.entities.of::<Player>(bot).surrendered);
    let rounds = rounds_left(&game, bot);
    run(&mut game, 3.0);
    assert_eq!(rounds_left(&game, bot), rounds, "it does not fire");
    run(&mut game, 20.0);
    assert!(!game.world.entities.of::<Player>(bot).surrendered, "it does not keep it up for ever");
}

#[test]
fn other_bots_leave_one_that_has_surrendered_alone() {
    let (mut game, bot, _) = cornered(Temper { courage: 0.0, aggression: 0.5, patience: 0.0 });
    run(&mut game, 1.5);
    let foe = game.add_bot([0.0, 10.0], TEAM_BOTS + 1, vec![]).unwrap();
    game.world.entities.get_mut::<Bot>(foe).unwrap().yaw = PI;
    run(&mut game, 2.0);
    assert_ne!(game.world.entities.of::<Bot>(foe).sight.target, Some(bot));
}

#[test]
fn a_bot_playing_dead_lies_still_until_someone_comes_close() {
    let (mut game, bot, human) = cornered(Temper { courage: 0.6, aggression: 0.5, patience: 1.0 });
    game.world.entities.get_mut::<Bot>(bot).unwrap().temper.courage = 0.5;
    run(&mut game, 1.5);
    assert_eq!(game.world.entities.of::<Bot>(bot).mode, BotMode::PlayDead);
    assert!(game.world.entities.of::<Player>(bot).character.prone);
    put(&mut game, human, [0.0, -4.0]);
    run(&mut game, 0.5);
    let mind = game.world.entities.of::<Bot>(bot);
    assert_eq!(mind.mode, BotMode::Pursue);
    assert!(mind.nerve >= 0.5);
}

#[test]
fn with_friends_by_it_a_timid_bot_does_not_surrender() {
    let (mut game, bot, _) = cornered(Temper { courage: 0.0, aggression: 0.5, patience: 0.0 });
    game.add_bot([3.0, 3.0], TEAM_BOTS, vec![]).unwrap();
    run(&mut game, 1.5);
    assert_ne!(game.world.entities.of::<Bot>(bot).mode, BotMode::Surrender);
}

#[test]
fn flankers_go_round_opposite_sides() {
    let mut game = game(false);
    let (human, bots) = crowd_on(&mut game, 8);
    keep_alive(&mut game, human, 1.5);
    let points: Vec<[f32; 3]> = with_role(&game, &bots, Role::Flanker).iter().filter_map(|&id| game.world.entities.of::<Bot>(id).flank).collect();
    assert_eq!(points.len(), 2);
    assert!(points[0][0] * points[1][0] < 0.0, "{points:?}");
}

#[test]
fn the_first_flanker_goes_round_the_side_out_of_their_view() {
    let game = game(false);
    // Coming from the north at someone looking east, the west side is behind them.
    let mut bot = Bot::new([0.0; 2], vec![]);
    assert!(tokens::send_flanking(&game.world, &mut bot, [0.0, sim::STANDING_Y, 0.0], -PI / 2.0, [0.0, sim::STANDING_Y, -30.0], None));
    assert!(bot.flank.unwrap()[0] < 0.0, "{:?}", bot.flank);
    let mut other = Bot::new([0.0; 2], vec![]);
    assert!(tokens::send_flanking(&game.world, &mut other, [0.0, sim::STANDING_Y, 0.0], PI / 2.0, [0.0, sim::STANDING_Y, -30.0], None));
    assert!(other.flank.unwrap()[0] > 0.0, "{:?}", other.flank);
}

/// A vehicle of `kind` standing at `[x, z]` facing `yaw`, with nobody in it.
fn vehicle(game: &mut Game, kind: u8, [x, z]: [f32; 2], yaw: f32) -> u32 {
    let y = game.world.map.ground.height_at(x, z) + crate::mechanics::vehicles::drop_height(kind);
    let vid = crate::mechanics::for_tests::add_vehicle(&mut game.world, kind, [x, y, z], yaw);
    run(game, 1.0);
    vid
}

/// Someone who joins and sits at the wheel of `vid`, with nothing to hand.
fn driver(game: &mut Game, vid: u32) -> u32 {
    let id = join(game);
    disarm(game, id);
    assert!(crate::mechanics::seat(&mut game.world, id, vid, 0));
    id
}

/// Gives bot `id` an AK5 and nothing else, or that and a Carl Gustaf.
fn arm(game: &mut Game, id: u32, launcher: bool) {
    let items = if launcher { [ITEM_AK5, ITEM_CARL_GUSTAF, 0, 0, 0] } else { [ITEM_AK5, 0, 0, 0, 0] };
    let mut player = game.world.entities.get_mut::<Player>(id).unwrap();
    player.hands.hotbar = crate::game::hotbar_of(items);
}

#[test]
fn a_bot_sees_and_fires_on_a_player_driving_a_car_by_aiming_through_the_glass() {
    let mut game = game(false);
    let car = vehicle(&mut game, KIND_VOLVO_240, [3.0, -25.0], 0.0);
    let bot = guard(&mut game, 1.0);
    arm(&mut game, bot, false);
    let target = driver(&mut game, car);
    run(&mut game, 6.0);
    let mind = game.world.entities.of::<Bot>(bot);
    assert_eq!((mind.sight.target, mind.sight.vehicle, mind.sight.threat), (Some(target), Some(car), Threat::Soft));
    let hull = game.world.physics.car_pose(car).unwrap();
    assert!(mind.sight.mark[1] > hull.position[1], "it aims at the head over the door: {:?} against {:?} up {}", mind.sight.mark, hull.position, hull.up_y);
    assert!(game.world.entities.of::<crate::entities::Health>(target).hp < PLAYER_MAX_HP || !game.world.entities.alive(target), "rounds went through the glass into them");
}

#[test]
fn without_an_anti_tank_weapon_a_bot_keeps_away_from_a_tank_and_fires_on_it_now_and_then_from_there() {
    let mut game = game(false);
    let tank = vehicle(&mut game, KIND_TANK, [0.0, -30.0], 0.0);
    let bot = guard(&mut game, 1.0);
    arm(&mut game, bot, false);
    let target = driver(&mut game, tank);
    let (mut evaded, mut shots, mut was) = (false, 0, def(ITEM_AK5).unwrap().mag);
    let seconds = 25;
    for _ in 0..(seconds * TICK_RATE) {
        game.step();
        evaded |= game.world.entities.of::<Bot>(bot).mode == BotMode::Evade;
        let left = rounds_left(&game, bot);
        if left < was {
            shots += was - left;
            let away = distance_2d(feet(&game, bot), [0.0, 0.0, -30.0]);
            assert!(away > 40.0, "it fired from {away} m, before it had got away");
        }
        was = left;
    }
    let mind = game.world.entities.of::<Bot>(bot);
    assert_eq!((mind.sight.target, mind.sight.threat), (Some(target), Threat::Armour), "it knows who is in it");
    assert!(evaded, "it got away");
    let away = distance_2d(feet(&game, bot), [0.0, 0.0, -30.0]);
    assert!(away > 45.0, "it is {away} m from the tank");
    let rate = 1.0 / def(ITEM_AK5).unwrap().cooldown_ticks as f32 * TICK_RATE as f32;
    assert!(shots > 0, "it fired on the tank all the same");
    assert!((shots as f32) < rate * seconds as f32 / 4.0, "now and then, not all the while: {shots} rounds");
}

#[test]
fn a_bot_with_a_carl_gustaf_too_near_a_tank_gets_away_and_then_fires_it_from_further_off() {
    let mut game = game(false);
    let tank = vehicle(&mut game, KIND_TANK, [0.0, -12.0], 0.0);
    let bot = guard(&mut game, 1.0);
    arm(&mut game, bot, true);
    driver(&mut game, tank);
    let mut evaded = false;
    for _ in 0..(20 * TICK_RATE) {
        game.step();
        evaded |= game.world.entities.of::<Bot>(bot).mode == BotMode::Evade;
        if game.world.entities.of::<Player>(bot).hands.hotbar[1].count < 3 {
            break;
        }
    }
    assert!(evaded, "it got away first");
    assert!(game.world.entities.of::<Player>(bot).hands.hotbar[1].count < 3, "and fired the Carl Gustaf from further off");
    let away = distance_2d(feet(&game, bot), [0.0, 0.0, -12.0]);
    assert!(away > TOO_CLOSE, "fired from {away} m");
}

#[test]
fn a_bot_with_a_carl_gustaf_fires_it_at_a_tank_and_never_at_a_soldier() {
    let mut game = game(false);
    let tank = vehicle(&mut game, KIND_TANK, [0.0, -45.0], 0.0);
    let bot = guard(&mut game, 1.0);
    arm(&mut game, bot, true);
    driver(&mut game, tank);
    let hp = game.world.entities.of::<crate::entities::Health>(tank).hp;
    run(&mut game, 10.0);
    let tube = game.world.entities.of::<Player>(bot).hands.hotbar[1];
    assert!(tube.count < 3, "it fired the Carl Gustaf: {} left", tube.count);
    assert_eq!(rounds_left(&game, bot), def(ITEM_AK5).unwrap().mag, "and not the rifle");
    assert!(game.world.entities.of::<crate::entities::Health>(tank).hp < hp, "and hit the tank");
    // A soldier on foot it fights with the rifle.
    let mut game = self::game(false);
    let bot = guard(&mut game, 1.0);
    arm(&mut game, bot, true);
    let soldier = join(&mut game);
    disarm(&mut game, soldier);
    put(&mut game, soldier, [0.0, -30.0]);
    let mut fewest = u8::MAX;
    for _ in 0..6 * TICK_RATE {
        game.step();
        fewest = fewest.min(rounds_left(&game, bot));
    }
    assert_eq!(game.world.entities.of::<Player>(bot).hands.hotbar[1].count, 3);
    assert!(fewest < def(ITEM_AK5).unwrap().mag);
}

/// Player `id` presses on, as their client would send it.
fn drive(game: &mut Game, id: u32) {
    let seq = game.world.tick + 1;
    let frame = InputFrame { seq, forward: 127, view: seq as u16, ..Default::default() };
    game.handle(Command::Input(id, seq.saturating_sub(2), vec![frame]));
}

#[test]
fn a_bot_hears_a_tank_driven_past_out_of_sight_and_goes_to_look() {
    let mut game = game(false);
    let tank = vehicle(&mut game, KIND_TANK, [0.0, 80.0], std::f32::consts::FRAC_PI_2);
    let bot = guard(&mut game, 0.5);
    let target = driver(&mut game, tank);
    let mut heard = false;
    for _ in 0..(6 * TICK_RATE) {
        drive(&mut game, target);
        game.step();
        let mind = game.world.entities.of::<Bot>(bot);
        heard |= mind.mode != BotMode::Patrol && distance_2d(mind.sight.last_seen, [0.0, 0.0, 80.0]) < 30.0;
    }
    assert!(heard, "it heard the engine 80 m off and went to look");
}

#[test]
fn a_bot_jumps_out_of_the_way_of_a_car_driven_at_it() {
    let mut game = game(false);
    let bot = guard(&mut game, 0.5);
    disarm(&mut game, bot);
    // Driven straight at it from 45 m off with nobody at the wheel, flat out.
    let car = vehicle(&mut game, KIND_VOLVO_240, [0.0, -45.0], std::f32::consts::PI);
    game.world.entities.insert(car, crate::game::Autopilot(sim::CarControls { throttle: 1.0, powered: true, ..sim::CarControls::IDLE }));
    let mut dodged = false;
    for _ in 0..(6 * TICK_RATE) {
        game.step();
        dodged |= game.world.entities.of::<Bot>(bot).dodge > 0;
    }
    assert!(dodged, "it saw it coming");
    assert_eq!(game.world.entities.of::<crate::entities::Health>(bot).hp, PLAYER_MAX_HP, "and was not run down");
    assert!(feet(&game, bot)[0].abs() > 2.0, "it is off the car's line: {:?}", feet(&game, bot));
}

#[test]
fn a_bot_gets_out_from_under_the_feet_of_a_titan_walking_at_it() {
    let mut game = game(false);
    let bot = guard(&mut game, 0.5);
    disarm(&mut game, bot);
    // It walks with one foot right over where the bot stands, and nobody at its controls.
    let titan = vehicle(&mut game, KIND_TITAN, [TITAN_FOOT_HALF, -60.0], std::f32::consts::PI);
    run(&mut game, 3.0);
    game.world.entities.insert(titan, crate::game::Autopilot(sim::CarControls { throttle: 1.0, powered: true, ..sim::CarControls::IDLE }));
    let mut dodged = false;
    for _ in 0..(12 * TICK_RATE) {
        game.step();
        dodged |= game.world.entities.of::<Bot>(bot).dodge > 0;
    }
    let walked = game.world.physics.car_pose(titan).unwrap().position;
    assert!(walked[2] > 10.0, "it walked over the spot: {walked:?}");
    assert!(dodged && game.world.entities.alive(bot), "the bot saw it coming and was not trodden on");
}

#[test]
fn a_titans_footfall_draws_its_enemies_to_look_and_not_its_own_side() {
    let mut game = game(false);
    let bot = guard(&mut game, 0.5);
    let friend = game.add_bot([60.0, 60.0], TEAM_BOTS, vec![]).unwrap();
    let step = [0.0, 0.0, 90.0];
    make_noise(&mut game.world, step, Some(friend), HEAR_STOMP);
    game.step();
    assert_eq!(game.world.entities.of::<Bot>(bot).mode, BotMode::Patrol, "its own side's");
    make_noise(&mut game.world, step, None, HEAR_STOMP);
    game.step();
    assert_eq!(game.world.entities.of::<Bot>(bot).mode, BotMode::Pursue, "somebody else's");
}

#[test]
fn a_bot_far_off_closes_in_bounds_down_on_one_knee_to_fire_between_runs() {
    let mut game = game(false);
    let bot = guard(&mut game, 0.5);
    arm(&mut game, bot, false);
    let human = join(&mut game);
    disarm(&mut game, human);
    put(&mut game, human, [0.0, -45.0]);
    let (mut ran, mut knelt_firing, mut ran_firing) = (0, 0, 0);
    for _ in 0..(12 * TICK_RATE) {
        put(&mut game, human, [0.0, -45.0]);
        game.world.entities.get_mut::<crate::entities::Health>(human).unwrap().hp = PLAYER_MAX_HP;
        game.step();
        let input = game.world.entities.of::<Player>(bot).input;
        let firing = input.buttons() & BUTTON_FIRE != 0;
        if input.forward > 0 {
            ran += 1;
            ran_firing += u32::from(firing);
        }
        knelt_firing += u32::from(firing && input.buttons() & BUTTON_CROUCH != 0);
    }
    assert!(ran > TICK_RATE, "it ran some of the way");
    assert!(knelt_firing > 0, "and fired kneeling");
    assert_eq!(ran_firing, 0, "never on the run");
    assert!(distance_2d(feet(&game, bot), [0.0, 0.0, -45.0]) < 30.0, "it got nearer");
}

#[test]
fn its_aim_is_further_off_while_it_moves_than_while_it_stands() {
    const SETTLED: u32 = 10 * TICK_RATE;
    let mut game = game(false);
    game.world.rng = crate::rng::Rng::from_seed(3);
    let bot = guard(&mut game, 0.0);
    arm(&mut game, bot, false);
    let human = join(&mut game);
    disarm(&mut game, human);
    // Kept as far off as it closes in from, running and kneeling by turns, its aim settled on them all the while.
    let mut furthest = [0.0f32; 2];
    for _ in 0..60 * TICK_RATE {
        put(&mut game, bot, [0.0, 0.0]);
        put(&mut game, human, [0.0, -45.0]);
        let moved = game.world.entities.of::<Player>(bot).input.forward != 0;
        let before = {
            let mut mind = game.world.entities.get_mut::<Bot>(bot).unwrap();
            mind.aim.tracked = SETTLED;
            mind.aim.error
        };
        game.step();
        let mind = game.world.entities.of::<Bot>(bot);
        let error = mind.aim.error;
        // Catching sight of them again, or taking its turn to attack, it has to settle anew.
        if mind.aim.tracked >= SETTLED && error != before {
            let off = &mut furthest[usize::from(moved)];
            *off = off.max(error[0].abs()).max(error[1].abs());
        }
    }
    let [standing, moving] = furthest;
    assert!(standing > 0.8 * AIM_POOR && standing < 1.01 * AIM_POOR, "at most {standing} rad off while it stands");
    assert!(moving > 1.1 * AIM_POOR && moving < 1.26 * AIM_POOR, "at most {moving} rad off while it moves");
}

#[test]
fn one_half_of_a_squad_is_down_and_fires_while_the_other_runs() {
    let mut game = game(false);
    let men = [0, 1].map(|half| {
        let id = guard(&mut game, 0.5);
        arm(&mut game, id, false);
        let at = [half as f32 * 5.0 - 2.5, 0.0];
        put(&mut game, id, at);
        let mut bot = game.world.entities.get_mut::<Bot>(id).unwrap();
        (bot.route, bot.squad) = (vec![at], Some(crate::game::Squad { id: 0, half, facing: 0.0, eases: false }));
        bot.temper.courage = 1.0;
        id
    });
    let human = join(&mut game);
    disarm(&mut game, human);
    let (mut ran, mut fired, mut together) = ([0; 2], [0; 2], 0);
    for _ in 0..(14 * TICK_RATE) {
        put(&mut game, human, [0.0, -45.0]);
        game.world.entities.get_mut::<crate::entities::Health>(human).unwrap().hp = PLAYER_MAX_HP;
        game.step();
        let runs = men.map(|id| game.world.entities.of::<Player>(id).input.forward > 0);
        together += u32::from(runs == [true; 2]);
        for (n, &id) in men.iter().enumerate() {
            ran[n] += u32::from(runs[n] && !runs[1 - n]);
            fired[n] += u32::from(runs[1 - n] && game.world.entities.of::<Player>(id).input.buttons() & BUTTON_FIRE != 0);
        }
    }
    assert!(ran.iter().all(|&ticks| ticks > 2 * TICK_RATE), "each ran while the other did not: {ran:?} ticks");
    assert!(fired.iter().all(|&ticks| ticks > TICK_RATE / 4), "and fired while the other ran: {fired:?} ticks");
    assert!(together < TICK_RATE, "they hardly ran at the same time: {together} ticks");
}

#[test]
fn standing_off_a_bot_moves_round_to_another_spot_now_and_then() {
    let mut game = game(false);
    let bot = guard(&mut game, 0.5);
    arm(&mut game, bot, false);
    let human = join(&mut game);
    disarm(&mut game, human);
    put(&mut game, human, [0.0, -14.0]);
    let (mut moved, mut aside) = (false, 0.0f32);
    for _ in 0..(15 * TICK_RATE) {
        put(&mut game, human, [0.0, -14.0]);
        game.world.entities.get_mut::<crate::entities::Health>(human).unwrap().hp = PLAYER_MAX_HP;
        game.step();
        moved |= game.world.entities.of::<Bot>(bot).shift.is_some();
        aside = aside.max(feet(&game, bot)[0].abs());
    }
    assert!(moved, "it went for another spot");
    assert!(aside > 2.0, "round to the side of them: {aside} m at the most");
}

#[test]
fn out_of_rounds_even_an_impatient_bot_reloads_in_cover() {
    let mut game = game(true);
    // By the end of the wall, which it can get behind in a few steps.
    let bot = broken_bot(&mut game, [8.0, 27.0], [-15.0, 27.0]);
    {
        let mut mind = game.world.entities.get_mut::<Bot>(bot).unwrap();
        (mind.nerve, mind.temper) = (1.0, Temper { courage: 0.5, aggression: 0.5, patience: 0.0 });
    }
    let slot = game.world.entities.of::<Bot>(bot).slot as usize;
    game.world.entities.get_mut::<Player>(bot).unwrap().hands.hotbar[slot].ammo = 0;
    let mut hid = false;
    for _ in 0..(4 * TICK_RATE) {
        game.step();
        hid |= game.world.entities.of::<Bot>(bot).mode == BotMode::Cover;
    }
    assert!(hid, "it went for cover to reload");
}

/// A guard watching someone 45 m in front of it, held there and kept alive, and a feed of their input.
fn watched() -> (Game, u32, u32) {
    let mut game = game(false);
    let bot = guard(&mut game, 0.5);
    let human = join(&mut game);
    put(&mut game, human, [0.0, -45.0]);
    game.world.entities.get_mut::<Player>(human).unwrap().character.chute = false;
    game.world.entities.get_mut::<Player>(human).unwrap().hands.hotbar = Default::default();
    (game, bot, human)
}

fn stand(game: &mut Game, human: u32, seq: &mut u32, seconds: f32) {
    for _ in 0..(seconds * TICK_RATE as f32) as u32 {
        *seq += 1;
        game.handle(Command::Input(human, 0, vec![InputFrame { seq: *seq, ..Default::default() }]));
        game.world.entities.get_mut::<crate::entities::Health>(human).unwrap().hp = PLAYER_MAX_HP;
        game.step();
        put(game, human, [0.0, -45.0]);
    }
}

/// A smoke canister at rest on the ground at `[x, z]`, `ttl` ticks from going out.
fn smoke(game: &mut Game, [x, z]: [f32; 2], ttl: u32) -> u32 {
    let y = game.world.map.ground.height_at(x, z);
    let canister = game.world.launch(crate::mechanics::projectiles::Flying::new(shared::protocol::PROJECTILE_SMOKE, 0, [x, y, z], [0.0; 3], SMOKE_TICKS));
    game.world.entities.get_mut::<crate::mechanics::projectiles::Projectile>(canister).unwrap().ttl = ttl;
    canister
}

#[test]
fn a_bot_loses_someone_behind_smoke() {
    let (mut game, bot, human) = watched();
    let mut seq = 0;
    stand(&mut game, human, &mut seq, 4.0);
    assert!(game.world.entities.of::<Bot>(bot).sight.sees, "it saw them in the open");
    smoke(&mut game, [0.0, -25.0], SMOKE_TICKS - SMOKE_BLOOM_TICKS);
    stand(&mut game, human, &mut seq, 1.0);
    assert!(!game.world.entities.of::<Bot>(bot).sight.sees, "the smoke hides them");
}

#[test]
fn a_bot_sees_them_again_once_the_smoke_clears() {
    let (mut game, bot, human) = watched();
    let mut seq = 0;
    smoke(&mut game, [0.0, -25.0], SMOKE_THIN_TICKS + TICK_RATE * 2);
    stand(&mut game, human, &mut seq, 1.5);
    assert!(!game.world.entities.of::<Bot>(bot).sight.sees, "nobody to see through the smoke");
    stand(&mut game, human, &mut seq, 8.0);
    assert!(game.world.entities.of::<Bot>(bot).sight.sees, "the smoke thinned away and there they are");
}

/// The grenades in the air: where each is.
fn grenades(game: &Game) -> Vec<[f32; 3]> {
    grenade::live(&game.world).into_iter().map(|(at, _)| at).collect()
}

/// Where the grenade bursts that a bot at the origin throws at someone who walks in behind a wall 3 m tall, 14 m off, if it throws one. Somebody of
/// its own side stands at `friend`.
fn thrown_over_a_wall(friend: [f32; 2]) -> Option<[f32; 3]> {
    let mut game = walled([10, -6, 11, 6], 3.0);
    let bot = guard(&mut game, 0.5);
    game.world.entities.of_mut::<Bot>(bot).toss.wait = 0;
    let human = join(&mut game);
    disarm(&mut game, human);
    let own = join(&mut game);
    game.world.entities.of_mut::<Player>(own).team = TEAM_BOTS;
    put(&mut game, own, friend);
    // It sees them by the end of the wall, and then they go in behind it.
    let mut z = -14.0;
    let mut last = None;
    for _ in 0..8 * TICK_RATE {
        if game.world.entities.of::<Bot>(bot).sight.target == Some(human) {
            z = f32::min(z + 4.0 / TICK_RATE as f32, -4.0);
        }
        put(&mut game, human, [14.0, z]);
        // Where it stands it stays.
        put(&mut game, bot, [0.0, 0.0]);
        keep_alive(&mut game, human, TICK_DT);
        match grenades(&game).first() {
            Some(&at) => last = Some(at),
            None if last.is_some() => break,
            None => {}
        }
    }
    last
}

#[test]
fn a_bot_throws_a_grenade_over_the_wall_at_someone_who_has_just_gone_behind_it() {
    let [x, _, z] = thrown_over_a_wall([-20.0, 0.0]).expect("it threw none");
    assert!(x > 11.0 && (x - 14.0).hypot(z + 4.0) < shared::items::GRENADE_BLAST_RADIUS, "it burst at {x}, {z}");
}

#[test]
fn a_bot_throws_no_grenade_where_it_would_hurt_one_of_its_own() {
    assert_eq!(thrown_over_a_wall([17.0, -6.0]), None);
}

#[test]
fn bots_run_from_a_grenade_that_comes_down_by_them() {
    use shared::items::{GRENADE_BLAST_RADIUS, GRENADE_FUSE_TICKS};
    let mut game = game(false);
    let bots = [[0.0, 0.0], [2.0, 1.0], [-2.0, 2.0]].map(|at| {
        let id = guard(&mut game, 0.5);
        put(&mut game, id, at);
        id
    });
    let id = game.world.alloc_id();
    let owner = join(&mut game);
    let at = [0.5, 0.2, -2.0];
    game.world.launch_as(id, crate::mechanics::for_tests::Flying { kind: PROJECTILE_GRENADE, owner, source: 0, position: at, velocity: [0.0; 3], ttl: GRENADE_FUSE_TICKS, item: 0, back: 0, flown: 0.0, hits: None });
    while !grenades(&game).is_empty() {
        game.step();
    }
    for bot in bots {
        let off = distance_2d(feet(&game, bot), at);
        assert!(off > GRENADE_BLAST_RADIUS && game.world.entities.of::<crate::entities::Health>(bot).hp == PLAYER_MAX_HP, "one was {off} m from it");
    }
}

/// Has person `id` go from `from` towards `to` for `seconds`, holding `buttons`.
fn goes(game: &mut Game, id: u32, from: [f32; 2], to: [f32; 2], buttons: u32, seconds: f32) {
    put(game, id, from);
    let yaw = to_mrad(heading([from[0], 0.0, from[1]], [to[0], 0.0, to[1]]));
    for _ in 0..(seconds * TICK_RATE as f32) as u32 {
        let seq = game.world.tick + 1;
        game.handle(Command::Input(id, 0, vec![InputFrame { seq, buttons, yaw, forward: 127, ..Default::default() }]));
        game.step();
    }
}

#[test]
fn a_bot_hears_someone_run_up_behind_it_but_not_creep_nor_through_a_house() {
    // It looks along -Z, and they pass behind it.
    let heard = |wall: bool, buttons: u32| {
        let mut game = game(wall);
        let bot = guard(&mut game, 0.5);
        disarm(&mut game, bot);
        let human = join(&mut game);
        goes(&mut game, human, [15.0, 10.0], [15.0, 0.0], buttons, 1.3);
        let mind = game.world.entities.of::<Bot>(bot);
        mind.turned_to.is_some() || mind.mode == BotMode::Pursue
    };
    assert!(heard(false, BUTTON_RUN), "it hears somebody who runs");
    assert!(!heard(false, BUTTON_CROUCH), "nothing of somebody who creeps");
    assert!(!heard(true, BUTTON_RUN), "nor of somebody who runs behind a house");
}

#[test]
fn a_bot_without_orders_stops_at_a_step_and_goes_to_look_at_the_next() {
    // They run along the far side of a wall, near enough to be heard through it.
    let mut game = walled([5, -30, 6, 30], 4.0);
    let bot = guard(&mut game, 0.5);
    disarm(&mut game, bot);
    let human = join(&mut game);
    goes(&mut game, human, [8.0, 5.0], [8.0, -5.0], BUTTON_RUN, 1.2);
    {
        let mind = game.world.entities.of::<Bot>(bot);
        assert_eq!((mind.mode, mind.turned_to.is_some(), mind.sight.sees), (BotMode::Patrol, true, false), "it listens");
    }
    goes(&mut game, human, [8.0, 5.0], [8.0, -5.0], BUTTON_RUN, 1.4);
    let mind = game.world.entities.of::<Bot>(bot);
    assert_eq!((mind.mode, mind.sight.target), (BotMode::Pursue, None), "it goes to look for whom it has not seen");
    assert!(distance_2d(mind.sight.last_seen, [8.0, 0.0, 0.0]) < 8.0, "at {:?}", mind.sight.last_seen);
}

#[test]
fn a_soldier_under_orders_turns_to_a_step_and_looks_and_then_marches_on() {
    let mut game = game(false);
    let bot = guard(&mut game, 0.5);
    {
        let mut mind = game.world.entities.of_mut::<Bot>(bot);
        (mind.march, mind.route, mind.next) = (true, vec![[0.0, -60.0]], 0);
    }
    let human = join(&mut game);
    run(&mut game, 1.0);
    let at = feet(&game, bot);
    assert!(at[2] < -2.0, "it is on its way: {at:?}");
    // They run up behind it, and are gone.
    goes(&mut game, human, [4.0, at[2] + 18.0], [4.0, at[2]], BUTTON_RUN, 1.0);
    put(&mut game, human, [-90.0, 90.0]);
    let mut turned = false;
    for _ in 0..TICK_RATE {
        game.step();
        turned |= game.world.entities.of::<Bot>(bot).yaw.cos() < -0.5;
    }
    assert!(turned, "it turned round");
    run(&mut game, 14.0);
    assert!(feet(&game, bot)[2] < -55.0, "and went on to {:?}", feet(&game, bot));
}
