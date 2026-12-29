use super::*;
use crate::game::{Command, Game, Profile, TEAM_BOTS};
use crate::mechanics::combat::damage_vehicle;
use shared::world::{CollisionMesh, Road, WORLD_VERSION};
use tokio::sync::{mpsc, oneshot};

/// A flat 600 m square. `wall` adds a 10 m tall wall across x = 20..22 m, z = -30..30 m.
fn game(wall: bool, roads: Vec<Road>) -> Game {
    let mut map = WorldFile { version: WORLD_VERSION, half_extent: 30_000, spawns: vec![[-25_000, -25_000]], roads, ..Default::default() };
    if wall {
        let v = |x: i32, y: i32, z: i32| [x * 100, y * 100, z * 100];
        let vertices = vec![
            v(20, 0, -30), v(22, 0, -30), v(22, 0, 30), v(20, 0, 30),
            v(20, 10, -30), v(22, 10, -30), v(22, 10, 30), v(20, 10, 30),
        ];
        let triangles = vec![
            [0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6],
            [3, 0, 4], [3, 4, 7], [4, 5, 6], [4, 6, 7], [0, 2, 1], [0, 3, 2],
        ];
        map.collision = CollisionMesh { vertices, triangles };
    }
    
    Game::new(map, 0).unwrap()
}

fn crew(game: &mut Game, at: [f32; 2], route: Vec<[f32; 2]>) -> (u32, [u32; 2]) {
    game.add_crew(["Driver".into(), "Gunner".into()], at, TEAM_BOTS, route).expect("room for a crew")
}

fn join(game: &mut Game) -> u32 {
    let (outbox, inbox) = mpsc::channel(4096);
    std::mem::forget(inbox);
    let (reply, mut response) = oneshot::channel();
    game.handle(Command::Join { outbox, reply, profile: Profile::default() });
    response.try_recv().unwrap().unwrap()
}

fn put(game: &mut Game, id: u32, [x, z]: [f32; 2]) {
    let y = game.world.map.ground.height_at(x, z) + sim::STANDING_Y;
    game.world.entities.get_mut::<Player>(id).unwrap().character.position = [x, y, z];
}

fn run(game: &mut Game, seconds: f32) {
    for _ in 0..(seconds * TICK_RATE as f32) as u32 {
        game.step();
    }
}

fn tank(game: &Game, vid: u32) -> CarPose {
    game.world.physics.car_pose(vid).unwrap()
}

fn seated(game: &Game, id: u32) -> Option<(u32, usize)> {
    game.world.entities.of::<Player>(id).seat.map(|seat| (seat.vehicle, seat.index))
}

fn shells_fired(game: &Game, vid: u32) -> u8 {
    game.world.entities.of::<crate::game::Mounts>(vid).turret().unwrap().shots
}

/// A road from (-200, -20) east to (200, -20), then north to (200, 100).
fn road() -> Road {
    Road { width: 600, kind: 0, carried: false, points: vec![[-20_000, -2_000], [-10_000, -2_000], [0, -2_000], [10_000, -2_000], [20_000, -2_000], [20_000, 10_000]], ..Default::default() }
}

/// How far `[x, z]` is from the polyline `points` (metres).
fn off_road(points: &[[f32; 2]], [x, z]: [f32; 2]) -> f32 {
    points
        .windows(2)
        .map(|pair| {
            let ([ax, az], [bx, bz]) = (pair[0], pair[1]);
            let (dx, dz) = (bx - ax, bz - az);
            let t = (((x - ax) * dx + (z - az) * dz) / (dx * dx + dz * dz)).clamp(0.0, 1.0);
            (x - ax - dx * t).hypot(z - az - dz * t)
        })
        .fold(f32::MAX, f32::min)
}

#[test]
fn a_route_made_along_a_road_goes_out_both_ways_and_back() {
    let map = WorldFile { roads: vec![road()], ..Default::default() };
    let route = road_route(&map, [0.0, 0.0]);
    let points: Vec<[f32; 2]> = road().points.iter().map(|p| [p[0] as f32 / 100.0, p[1] as f32 / 100.0]).collect();
    assert!(route.iter().all(|&p| off_road(&points, p) < 0.01), "every waypoint is on the road: {route:?}");
    assert!(route.windows(2).all(|w| (w[0][0] - w[1][0]).hypot(w[0][1] - w[1][1]) >= ROAD_SPACING - 0.01));
    let xs: Vec<f32> = route.iter().map(|p| p[0]).collect();
    assert!(xs.iter().any(|&x| x <= -100.0) && xs.iter().any(|&x| x >= 100.0), "goes out both ways: {xs:?}");
    // There and back: the second half retraces the first.
    let n = route.len();
    assert!(n > 4);
    assert_eq!(route[n - 1], route[1], "comes back to just after where it started the loop");
    assert_eq!(road_route(&WorldFile::default(), [3.0, 4.0]), vec![[3.0, 4.0]], "with no road it stays put");
}

#[test]
fn a_road_route_goes_on_straight_through_junctions_of_roads_that_meet_end_to_end() {
    // An avenue along z = 0 in 100 m pieces, with a side street off it at x = 0.
    let piece = |a: [i32; 2], b: [i32; 2]| Road { width: 600, kind: 0, carried: false, points: vec![a, b], ..Default::default() };
    let roads = vec![
        piece([-30_000, 0], [-20_000, 0]),
        piece([-20_000, 0], [-10_000, 0]),
        piece([-10_000, 0], [0, 0]),
        piece([0, 0], [0, 10_000]),
        piece([10_000, 0], [0, 0]),
        piece([10_000, 0], [20_000, 0]),
        piece([20_000, 0], [30_000, 0]),
    ];
    let map = WorldFile { roads, ..Default::default() };
    let route = road_route(&map, [5.0, 1.0]);
    assert!(route.iter().all(|p| p[1].abs() < 0.01), "never down the side street: {route:?}");
    let xs: Vec<f32> = route.iter().map(|p| p[0]).collect();
    assert!(xs.contains(&-300.0) && xs.contains(&300.0), "the length of the avenue both ways: {xs:?}");
}

#[test]
fn with_no_route_it_drives_along_the_nearest_road() {
    let mut game = game(false, vec![road()]);
    let (vid, [driver, _]) = crew(&mut game, [0.0, -20.0], vec![]);
    let points: Vec<[f32; 2]> = road().points.iter().map(|p| [p[0] as f32 / 100.0, p[1] as f32 / 100.0]).collect();
    assert!(game.world.entities.of::<Bot>(driver).route.len() > 4);
    let start = tank(&game, vid).position;
    let mut furthest: f32 = 0.0;
    for _ in 0..60 {
        run(&mut game, 1.0);
        let [x, _, z] = tank(&game, vid).position;
        assert!(off_road(&points, [x, z]) < 6.0, "keeps to the road: {x}, {z}");
        furthest = furthest.max((x - start[0]).hypot(z - start[2]));
    }
    assert!(furthest > 100.0, "drove along it, {furthest} m");
}

#[test]
fn the_shell_laid_for_a_mark_lands_on_it() {
    for (from, to) in [([0.0, 2.0, 0.0], [80.0, 0.0, 0.0]), ([0.0, 2.0, 0.0], [0.0, 10.0, -110.0]), ([0.0, 20.0, 0.0], [30.0, 0.0, 30.0])] {
        let way = lay(vec3::sub(to, from), SHELL_SPEED, GRAVITY).expect("within reach");
        let d = distance_2d(from, to);
        let (vh, vy) = (SHELL_SPEED * way[0].hypot(way[2]), SHELL_SPEED * way[1]);
        let t = d / vh;
        let height = from[1] + vy * t - 0.5 * GRAVITY * t * t;
        assert!((height - to[1]).abs() < 0.05, "{from:?} to {to:?}: at {height}");
    }
}

#[test]
fn the_gunner_shells_someone_it_sees_all_round_and_the_tank_holds_still() {
    let mut game = game(false, vec![]);
    let (vid, [_, gunner]) = crew(&mut game, [0.0, 0.0], vec![[0.0, 0.0], [0.0, -60.0]]);
    game.world.entities.get_mut::<Bot>(gunner).unwrap().aim.skill = 1.0;
    let person = join(&mut game);
    // Behind the tank, which first heads the other way.
    put(&mut game, person, [10.0, 70.0]);
    let mut halted = false;
    for _ in 0..(20 * TICK_RATE) {
        game.step();
        let fighting = game.world.entities.of::<Bot>(gunner).sight.sees;
        if fighting && tank(&game, vid).forward_speed.abs() < 0.3 {
            halted = true;
        }
        if !game.world.entities.alive(person) {
            break;
        }
        put(&mut game, person, [10.0, 70.0]);
    }
    assert!(shells_fired(&game, vid) > 0, "it fired");
    assert!(!game.world.entities.alive(person), "and got them in the end");
    assert!(halted, "the driver held still while the gunner fought");
}

#[test]
fn it_leaves_its_own_team_alone() {
    let mut game = game(false, vec![]);
    let (vid, _) = crew(&mut game, [0.0, 0.0], vec![[0.0, 0.0]]);
    let friend = game.add_bot([0.0, -40.0], TEAM_BOTS, vec![[0.0, -40.0]]).unwrap();
    run(&mut game, 8.0);
    assert_eq!(shells_fired(&game, vid), 0);
    assert!(game.world.entities.alive(friend));
}

#[test]
fn it_does_not_fire_on_someone_close_enough_for_the_burst_to_reach_it() {
    let mut game = game(false, vec![]);
    let (vid, [_, gunner]) = crew(&mut game, [0.0, 0.0], vec![[0.0, 0.0]]);
    game.world.entities.get_mut::<Bot>(gunner).unwrap().aim.skill = 1.0;
    let person = join(&mut game);
    for _ in 0..(6 * TICK_RATE) {
        put(&mut game, person, [6.0, -6.0]);
        game.step();
    }
    assert!(game.world.entities.of::<Bot>(gunner).sight.sees, "it sees them");
    assert_eq!(shells_fired(&game, vid), 0, "but holds its fire");
}

#[test]
fn a_tank_goes_round_a_wall_on_the_way_to_its_next_waypoint() {
    let mut game = game(true, vec![]);
    let (vid, [driver, _]) = crew(&mut game, [0.0, 0.0], vec![[0.0, 0.0], [40.0, 0.0]]);
    for _ in 0..40 {
        run(&mut game, 1.0);
        let [x, _, z] = tank(&game, vid).position;
        if (x - 40.0).hypot(z) < WAYPOINT_REACHED + 1.0 {
            assert_eq!(game.world.entities.of::<Bot>(driver).walk.tries, 0, "it did not have to run up against it first");
            return;
        }
    }
    panic!("at {:?}", tank(&game, vid).position);
}

#[test]
fn a_tank_gives_up_a_waypoint_it_has_no_way_to() {
    // The second waypoint is in a house.
    let map = WorldFile { version: WORLD_VERSION, half_extent: 30_000, spawns: vec![[-25_000, -25_000]], collision: crate::mechanics::for_tests::houses(&[[20, -30, 60, 30]]), ..Default::default() };
    let mut game = Game::new(map, 0).unwrap();
    let (vid, _) = crew(&mut game, [0.0, 0.0], vec![[0.0, 0.0], [40.0, 0.0], [0.0, -50.0]]);
    let mut reversed = false;
    for _ in 0..80 {
        run(&mut game, 1.0);
        reversed |= game.world.entities.of::<Seats>(vid).rider(DRIVER).is_some_and(|driver| game.world.entities.of::<Bot>(driver).walk.tries > 0);
        let [x, _, z] = tank(&game, vid).position;
        assert!(x < 20.0, "never into the house: {x}");
        if x.hypot(z + 50.0) < WAYPOINT_REACHED + 1.0 {
            assert!(reversed, "it tried");
            return;
        }
    }
    panic!("tried {reversed}, at {:?}", tank(&game, vid).position);
}

#[test]
fn a_crew_gets_out_of_their_doomed_tank_and_back_in_when_it_comes_back() {
    let mut game = game(false, vec![]);
    let (vid, [driver, gunner]) = crew(&mut game, [0.0, 0.0], vec![[0.0, 0.0]]);
    run(&mut game, 1.0);
    damage_vehicle(&mut game.world, vid, 255, None);
    // They climb out while it burns, and live through it going up beside them.
    run(&mut game, DOOM_TICKS as f32 / TICK_RATE as f32 + 0.5);
    assert!(game.world.entities.has::<crate::game::Wreck>(vid), "it has gone up");
    assert!(game.world.entities.alive(driver) && game.world.entities.alive(gunner), "the crew got out");
    assert_eq!(seated(&game, driver), None);
    assert_eq!(seated(&game, gunner), None);
}

#[test]
fn a_crew_gets_back_in_when_their_wrecked_tank_comes_back() {
    let mut game = game(false, vec![]);
    let (vid, [driver, gunner]) = crew(&mut game, [0.0, 0.0], vec![[0.0, 0.0]]);
    run(&mut game, 1.0);
    // Its ammunition goes up: there is no getting out of that.
    crate::mechanics::cook_off(&mut game.world, vid, None);
    game.step();
    assert!(!game.world.entities.alive(driver) && !game.world.entities.alive(gunner), "the crew die in the wreck");
    assert_eq!(seated(&game, driver), None);
    // They come back in 3 s, beside it; the tank is put back after `WRECK_TICKS`.
    run(&mut game, WRECK_TICKS as f32 / TICK_RATE as f32 + 6.0);
    assert_eq!(seated(&game, driver), Some((vid, DRIVER)));
    assert_eq!(seated(&game, gunner), Some((vid, GUNNER)));
}

#[test]
fn a_crew_whose_own_guns_are_half_empty_stays_in_its_seats() {
    let mut game = game(false, Vec::new());
    let (vid, ids) = crew(&mut game, [0.0, 0.0], vec![[0.0, 0.0]]);
    for id in ids {
        let mut player = game.world.entities.get_mut::<Player>(id).unwrap();
        for held in player.hands.hotbar.iter_mut().filter(|held| held.ammo > 1) {
            held.ammo = 1;
        }
    }
    for _ in 0..TICK_RATE {
        game.step();
        assert_eq!(ids.map(|id| seated(&game, id)), [Some((vid, DRIVER)), Some((vid, GUNNER))]);
    }
}

#[test]
fn a_crewman_straight_behind_or_before_a_long_carrier_walks_round_to_its_side_and_gets_in() {
    for (n, off) in [-9.0, 9.0].into_iter().enumerate() {
        let mut game = game(false, Vec::new());
        let vid = crate::mechanics::park(&mut game.world, shared::consts::KIND_AMV, [0.0, 0.0], 0.0).unwrap();
        run(&mut game, 1.0);
        let driver = game.add_bot([0.0, off], TEAM_BOTS, vec![[0.0, off]]).unwrap();
        put(&mut game, driver, [0.0, off]);
        game.world.entities.of_mut::<Bot>(driver).crew = Some(Crew { vehicle: vid, seat: DRIVER });
        run(&mut game, 8.0);
        assert_eq!(seated(&game, driver), Some((vid, DRIVER)), "end {n}");
    }
}

#[test]
fn a_crewman_put_out_of_reach_of_its_tank_fights_on_foot() {
    let mut game = game(false, vec![]);
    let (vid, [driver, _]) = crew(&mut game, [0.0, 0.0], vec![[0.0, 0.0]]);
    crate::mechanics::remove_vehicle(&mut game.world, vid);
    put(&mut game, driver, [0.0, 10.0]);
    let person = join(&mut game);
    put(&mut game, person, [0.0, -10.0]);
    run(&mut game, 5.0);
    assert_eq!(seated(&game, driver), None);
    let hp = game.world.entities.of::<crate::entities::Health>(person).hp;
    assert!(hp < shared::consts::PLAYER_MAX_HP || game.world.entities.of::<Player>(person).score.deaths > 0, "it shot them on foot");
}

#[test]
fn a_gunner_left_alone_far_from_home_drives_the_tank_on() {
    let mut game = game(false, vec![]);
    let (vid, [driver, gunner]) = crew(&mut game, [0.0, 0.0], vec![[0.0, 0.0], [0.0, -150.0]]);
    run(&mut game, 15.0);
    let [_, _, z] = tank(&game, vid).position;
    assert!(z < -70.0, "it is on its way: {z}");
    // It comes back to life by where it started from.
    crate::mechanics::for_tests::kill(&mut game.world, driver);
    run(&mut game, 8.0);
    assert_eq!(seated(&game, gunner), Some((vid, DRIVER)));
    run(&mut game, 10.0);
    assert!((tank(&game, vid).position[2] - z).abs() > 20.0, "at {:?}", tank(&game, vid).position);
}

/// Not a regression test: tank crews let loose on the committed fixture city with no one about, to
/// see how they get on along its real roads. `RAGNAROK_WORLD` picks another world.
#[test]
#[ignore]
fn tanks_drive_the_fixture_city() {
    let fixture = std::env::var_os("RAGNAROK_WORLD")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/world/world.msgpack"));
    let (map, _) = crate::read_world(&fixture).expect("the fixture world");
    let mut game = Game::new(map, 0).unwrap();
    let spawns: Vec<[f32; 2]> = game.world.map.spawns.iter().map(|s| [s[0] as f32 / 100.0, s[1] as f32 / 100.0]).collect();
    let mut crews = Vec::new();
    for &at in spawns.iter().rev().take(40) {
        if crews.len() == 6 {
            break;
        }
        if let Some((vid, [driver, _])) = game.add_crew(["Driver".into(), "Gunner".into()], at, TEAM_BOTS, vec![]) {
            crews.push((vid, driver, tank(&game, vid).position, 0.0f32, 0u32));
        }
    }
    for _ in 0..120 {
        let before: Vec<[f32; 3]> = crews.iter().map(|c| tank(&game, c.0).position).collect();
        run(&mut game, 1.0);
        for (crew, was) in crews.iter_mut().zip(before) {
            let now = tank(&game, crew.0).position;
            crew.3 += (now[0] - was[0]).hypot(now[2] - was[2]);
            crew.4 = crew.4.max(game.world.entities.of::<Bot>(crew.1).walk.tries);
        }
    }
    for (vid, driver, start, driven, tries) in crews {
        let bot = &game.world.entities.of::<Bot>(driver);
        let pose = tank(&game, vid);
        println!(
            "tank {vid}: {} waypoints, at {} now, drove {driven:.0} m, {:.0} m from start, most tries {tries}, upright {:.2}",
            bot.route.len(),
            bot.next,
            (pose.position[0] - start[0]).hypot(pose.position[2] - start[2]),
            pose.up_y
        );
    }
}

#[test]
fn the_tank_gunner_leaves_civilians_and_the_police_alone() {
    let mut game = game(false, Vec::new());
    let (_, [_, gunner]) = crew(&mut game, [0.0, 0.0], vec![[0.0, 0.0]]);
    // Someone to see them, or the civilian is gone.
    let watcher = join(&mut game);
    put(&mut game, watcher, [-200.0, -200.0]);
    let id = game.world.alloc_id();
    game.world.traffic_calls.push(crate::mechanics::TrafficCall::Afoot { driver: id, feet: [30.0, 0.0, 0.0], yaw: 0.0, hands_up: 0, threat: [60.0, 0.0, 0.0] });
    for _ in 0..(4 * TICK_RATE) {
        put(&mut game, watcher, [100.0, -100.0]);
        game.step();
    }
    assert!(game.world.entities.has::<crate::mechanics::Civilian>(id));
    assert_eq!(game.world.entities.of::<Bot>(gunner).sight.target, None, "a civilian is nobody's target");
}

#[test]
fn a_tank_on_its_route_goes_round_a_house_in_its_way_instead_of_into_it() {
    // A house 10 m square right on the line between its two waypoints.
    let v = |x: i32, y: i32, z: i32| [x * 100, y * 100, z * 100];
    let vertices = vec![v(15, 0, -5), v(25, 0, -5), v(25, 0, 5), v(15, 0, 5), v(15, 6, -5), v(25, 6, -5), v(25, 6, 5), v(15, 6, 5)];
    let triangles = vec![[0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7], [4, 5, 6], [4, 6, 7], [0, 2, 1], [0, 3, 2]];
    let map = WorldFile { version: WORLD_VERSION, half_extent: 30_000, spawns: vec![[-25_000, -25_000]], collision: CollisionMesh { vertices, triangles }, ..Default::default() };
    let mut game = Game::new(map, 0).unwrap();
    let (vid, [driver, _]) = crew(&mut game, [0.0, 0.0], vec![[0.0, 0.0], [45.0, 0.0]]);
    let mut reversed = false;
    for _ in 0..(40 * TICK_RATE) {
        game.step();
        reversed |= tank(&game, vid).forward_speed < -1.0;
        if game.world.entities.of::<Bot>(driver).next == 0 {
            assert!(!reversed, "it went round without backing out");
            return;
        }
    }
    panic!("never got past the house: at {:?}", tank(&game, vid).position);
}

/// Makes `game` a battle, as far as its gunners know, for whoever is in it already.
fn at_war(game: &mut Game) {
    let place = |name: &str, x: f32| crate::battle::Place { name: name.into(), at: [x, 250.0], radius: 20.0 };
    game.world.battle = Some(crate::battle::Battle::new([place("a", -200.0), place("b", 200.0)], vec![place("c", 0.0)], 60.0));
}

/// A vehicle of `kind` at the origin that stands still, with a gunner as good as those of an army.
fn manned(game: &mut Game, kind: u8) -> (u32, u32) {
    manned_at(game, kind, 0.0)
}

/// The same `x` metres to the east.
fn manned_at(game: &mut Game, kind: u8, x: f32) -> (u32, u32) {
    let vid = crate::mechanics::park(&mut game.world, kind, [x, 0.0], 0.0).unwrap();
    let id = game.add_bot([x + 4.0, 0.0], TEAM_BOTS, vec![[x + 4.0, 0.0]]).unwrap();
    let seat_of_gun = gunner_seat(kind).unwrap();
    assert!(seat(&mut game.world, id, vid, seat_of_gun));
    let mut bot = game.world.entities.get_mut::<Bot>(id).unwrap();
    (bot.crew, bot.aim.skill, bot.march) = (Some(Crew { vehicle: vid, seat: seat_of_gun }), 0.45, true);
    (vid, id)
}

/// How many of 15 times a person lives through `seconds` in the open `off` metres in front of a gun of `kind`, in a
/// battle or not, going to and fro over 40 m at `pace` m/s.
fn lives_through(kind: u8, battle: bool, off: f32, seconds: f32, pace: f32) -> u32 {
    let map = WorldFile { version: WORLD_VERSION, half_extent: 30_000, spawns: vec![[-25_000, -25_000]], ..Default::default() };
    let lives = |n: u32| {
        // A world of its own each time, with its own chances.
        let mut game = Game::starting_at(map.clone(), 0, 1 + 1000 * n).unwrap();
        manned(&mut game, kind);
        let person = join(&mut game);
        if battle {
            at_war(&mut game);
        }
        let way = if n.is_multiple_of(2) { 1.0 } else { -1.0 };
        (0..(seconds * TICK_RATE as f32) as u32).all(|tick| {
            let along = (tick as f32 / TICK_RATE as f32 * pace) % 80.0;
            put(&mut game, person, [way * (along.min(80.0 - along) - 20.0), -off]);
            game.step();
            // Shot dead, they are a ghost at once.
            game.world.entities.alive(person) && !game.world.entities.has::<crate::mechanics::Ghost>(person)
        })
    };
    (0..15).filter(|&n| lives(n)).count() as u32
}

#[test]
fn in_a_battle_a_dash_past_a_gun_mostly_comes_off_and_standing_in_its_sight_mostly_does_not() {
    let kinds = [KIND_TANK, KIND_STRF, KIND_PBV];
    let (dash, stand) = (kinds.map(|kind| lives_through(kind, true, 80.0, 7.3, 5.5)), kinds.map(|kind| lives_through(kind, true, 60.0, 40.0, 0.0)));
    println!("of 15 lived: a dash {dash:?}, standing {stand:?}");
    assert!(dash.iter().all(|&lived| lived >= 11), "{dash:?} of 15 each lived through a dash");
    assert!(stand.iter().all(|&lived| lived <= 5), "{stand:?} of 15 each lived though they stood there");
    // Outside a battle a tank fires as fast as it loads.
    assert!(lives_through(KIND_TANK, false, 80.0, 7.3, 5.5) < dash[0]);
}

#[test]
fn in_a_battle_a_gun_pauses_between_shots_and_between_bursts() {
    for (kind, burst, pause) in [(KIND_TANK, 1, 5.9), (KIND_STRF, 6, 2.4), (KIND_PBV, 6, 2.4)] {
        let mut game = game(false, vec![]);
        let (vid, _) = manned(&mut game, kind);
        let person = join(&mut game);
        at_war(&mut game);
        let mut shots: Vec<f32> = Vec::new();
        for tick in 0..30 * TICK_RATE {
            // On the move, so that it takes a while to hit them.
            put(&mut game, person, [(tick as f32 / 60.0).sin() * 15.0, -70.0]);
            game.world.entities.of_mut::<crate::entities::Health>(person).hp = 100;
            let before = shells_fired(&game, vid);
            game.step();
            if shells_fired(&game, vid) != before {
                shots.push(tick as f32 / TICK_RATE as f32);
            }
        }
        let mut bursts = vec![1];
        for pair in shots.windows(2) {
            if pair[1] - pair[0] >= pause { bursts.push(1) } else { *bursts.last_mut().unwrap() += 1 }
        }
        assert!(bursts.len() >= 3 && bursts.iter().all(|&rounds| rounds <= burst), "kind {kind} fired {bursts:?} at {shots:?}");
    }
}

#[test]
fn in_a_battle_a_gunner_takes_a_vehicle_before_someone_nearer_on_foot_and_loads_for_it() {
    let mut game = game(false, vec![]);
    let (vid, gunner) = manned(&mut game, KIND_STRF);
    let (walker, rider) = (join(&mut game), join(&mut game));
    at_war(&mut game);
    let loaded = |game: &Game| game.world.entities.of::<crate::game::Mounts>(vid).turret().unwrap().alt;
    for _ in 0..4 * TICK_RATE {
        put(&mut game, walker, [0.0, -60.0]);
        put(&mut game, rider, [-250.0, 250.0]);
        game.world.entities.of_mut::<crate::entities::Health>(walker).hp = 100;
        game.step();
    }
    assert_eq!(game.world.entities.of::<Bot>(gunner).sight.target, Some(walker));
    assert!(loaded(&game), "high explosive for someone on foot");
    let tank = crate::mechanics::park(&mut game.world, KIND_TANK, [30.0, -120.0], 0.0).unwrap();
    assert!(seat(&mut game.world, rider, tank, 0));
    // A person's vehicle takes a while to notice.
    for _ in 0..5 * TICK_RATE {
        put(&mut game, walker, [0.0, -60.0]);
        game.world.entities.of_mut::<crate::entities::Health>(walker).hp = 100;
        game.step();
    }
    assert_eq!(game.world.entities.of::<Bot>(gunner).sight.target, Some(rider));
    assert!(!loaded(&game), "armour-piercing for a tank");
}

#[test]
fn a_strfs_gunner_fires_at_an_aircraft_and_a_tanks_does_not() {
    for (kind, fires) in [(KIND_STRF, true), (KIND_TANK, false)] {
        let mut game = game(false, vec![]);
        let (vid, _) = manned(&mut game, kind);
        let pilot = join(&mut game);
        let plane = crate::mechanics::park(&mut game.world, KIND_PLANE, [0.0, -200.0], 0.0).unwrap();
        assert!(seat(&mut game.world, pilot, plane, 0));
        at_war(&mut game);
        for _ in 0..8 * TICK_RATE {
            game.world.physics.reset_car(plane, [0.0, 45.0, -110.0], 0.0);
            game.step();
        }
        assert_eq!(shells_fired(&game, vid) > 0, fires, "kind {kind}");
    }
}

#[test]
fn a_cannon_lets_a_helicopter_come_nearer_than_a_plane_before_it_fires() {
    use shared::consts::{KIND_HUEY, KIND_PLANE};
    // 200 m off, well within its sight, and 80 m.
    for (kind, off, fires) in [(KIND_PLANE, 195.0, true), (KIND_HUEY, 195.0, false), (KIND_HUEY, 70.0, true)] {
        let mut game = game(false, vec![]);
        let (vid, _) = manned(&mut game, KIND_STRF);
        let pilot = join(&mut game);
        let aircraft = crate::mechanics::park(&mut game.world, kind, [0.0, -200.0], 0.0).unwrap();
        assert!(seat(&mut game.world, pilot, aircraft, 0));
        at_war(&mut game);
        for _ in 0..8 * TICK_RATE {
            game.world.physics.reset_car(aircraft, [0.0, 40.0, -off], 0.0);
            game.step();
        }
        assert_eq!(shells_fired(&game, vid) > 0, fires, "kind {kind} {off} m off");
    }
}

/// An AMV of a battle at the origin with a wall 20 m in front, a tank with a person in it 150 m out behind that, and a friend of
/// the gunner far to the side who has the tank in sight. Returns how many bombs it fired in `seconds`, and the tank and its
/// health at the end, with another friend at `beside` if one is there.
fn shelled(seconds: u32, beside: Option<[f32; 2]>) -> (u32, i32, i32) {
    use shared::consts::KIND_AMV;
    let mut game = game(true, vec![]);
    let (mortar, _) = manned(&mut game, KIND_AMV);
    let spotter = game.add_bot([0.0, 200.0], TEAM_BOTS, vec![[0.0, 200.0]]).unwrap();
    let friend = beside.map(|at| (join(&mut game), at));
    if let Some((id, _)) = friend {
        game.world.entities.of_mut::<Player>(id).team = TEAM_BOTS;
    }
    let person = join(&mut game);
    let tank = crate::mechanics::park(&mut game.world, KIND_TANK, [150.0, 0.0], 0.0).unwrap();
    assert!(seat(&mut game.world, person, tank, 0));
    at_war(&mut game);
    let hp = |game: &Game| i32::from(game.world.entities.of::<crate::entities::Health>(tank).hp);
    let start = hp(&game);
    let (mut fired, mut shots) = (0, shells_fired(&game, mortar));
    for _ in 0..seconds * TICK_RATE {
        {
            let mut bot = game.world.entities.of_mut::<Bot>(spotter);
            (bot.sight.sees, bot.sight.target) = (true, Some(person));
        }
        if let Some((id, at)) = friend {
            put(&mut game, id, at);
        }
        game.step();
        let now = shells_fired(&game, mortar);
        fired += u32::from(now != shots);
        shots = now;
        if game.world.entities.dead(tank) {
            return (fired, start, 0);
        }
    }
    (fired, start, hp(&game))
}

/// Whether an AMV under orders gets to a place 60 m behind it within a minute, with a boulder at `[x, z]` centimetres
/// from its middle: it would push a tree over.
fn turns_back_past_a_boulder([x, z]: [i32; 2]) -> bool {
    use shared::world::{ObjId, TREE_ROCK_BOULDER, Tree};
    let map = WorldFile {
        version: WORLD_VERSION,
        half_extent: 30_000,
        spawns: vec![[-25_000, -25_000]],
        trees: vec![Tree { x, z, base: 0, height: 250, crown: 25, kind: TREE_ROCK_BOULDER, solid: true }],
        tree_ids: vec![ObjId { col: 2, row: 2, index: 0 }],
        ..Default::default()
    };
    let mut game = Game::new(map, 0).unwrap();
    let vid = crate::mechanics::park(&mut game.world, shared::consts::KIND_AMV, [0.0, 0.0], 0.0).unwrap();
    let id = game.add_bot([4.0, 0.0], TEAM_BOTS, vec![[4.0, 0.0]]).unwrap();
    assert!(seat(&mut game.world, id, vid, DRIVER));
    let end = [-10.0, 60.0];
    {
        let mut bot = game.world.entities.get_mut::<Bot>(id).unwrap();
        (bot.crew, bot.march, bot.route, bot.next) = (Some(Crew { vehicle: vid, seat: DRIVER }), true, vec![[-4.0, 9.0], [-8.0, 20.0], [-10.0, 40.0], end], 0);
    }
    // Most take a quarter of that, and a few have to back out again and again.
    (0..60).any(|_| {
        run(&mut game, 1.0);
        let at = tank(&game, vid).position;
        (at[0] - end[0]).hypot(at[2] - end[1]) < 8.0
    })
}

#[test]
fn an_amv_told_to_turn_back_gets_past_a_boulder_wherever_it_lies_beside_it() {
    let boulders = [-240, -200, -175].into_iter().flat_map(|x| [-480, -380, -300, -200, -100, 0, 150, 300].map(|z| [x, z]));
    let held: Vec<[i32; 2]> = boulders.filter(|&at| !turns_back_past_a_boulder(at)).collect();
    assert!(held.is_empty(), "it never got past the boulder at {held:?}");
}

#[test]
fn a_mortars_gunner_hits_a_tank_behind_a_wall_that_only_a_friend_sees() {
    let (fired, start, left) = shelled(75, None);
    assert!((4..=16).contains(&fired), "in pairs with long pauses: {fired} bombs");
    assert!(left < start, "none of {fired} bombs hurt it: {left} of {start}");
}

#[test]
fn a_mortars_gunner_holds_its_fire_with_a_friend_by_the_mark() {
    assert_eq!(shelled(25, Some([150.0, 12.0])).0, 0);
    assert!(shelled(25, Some([150.0, 40.0])).0 > 0);
}

#[test]
fn two_mortars_do_not_keep_each_other_firing_at_someone_nobody_sees_any_more() {
    use shared::consts::KIND_AMV;
    let mut game = game(false, vec![]);
    let (_, first) = manned(&mut game, KIND_AMV);
    let other = crate::mechanics::park(&mut game.world, KIND_AMV, [30.0, 0.0], 0.0).unwrap();
    let second = game.add_bot([34.0, 0.0], TEAM_BOTS, vec![[34.0, 0.0]]).unwrap();
    assert!(seat(&mut game.world, second, other, 1));
    game.world.entities.of_mut::<Bot>(second).crew = Some(Crew { vehicle: other, seat: 1 });
    let person = join(&mut game);
    put(&mut game, person, [0.0, -200.0]);
    at_war(&mut game);
    for id in [first, second] {
        let mut bot = game.world.entities.of_mut::<Bot>(id);
        (bot.sight.sees, bot.sight.target) = (true, Some(person));
    }
    run(&mut game, 0.5);
    for id in [first, second] {
        assert!(!game.world.entities.of::<Bot>(id).sight.sees);
    }
}

/// A person at the wheel of a vehicle of `kind`, `off` metres in front of `enemies` standing in a line, all of it a battle in a world of
/// its own chances `n`.
fn person_before(kind: u8, off: f32, enemies: &[u8], n: u32) -> (Game, u32, u32, Vec<(u32, u32)>) {
    let map = WorldFile { version: WORLD_VERSION, half_extent: 30_000, spawns: vec![[-25_000, -25_000]], ..Default::default() };
    let mut game = Game::starting_at(map, 0, 1 + 1000 * n).unwrap();
    // Every test's dice start the same: these are thrown `n` times first.
    for _ in 0..n {
        game.world.rng.next_f64();
    }
    let line = enemies.iter().enumerate().map(|(k, &enemy)| manned_at(&mut game, enemy, (k as f32 - (enemies.len() as f32 - 1.0) / 2.0) * 27.0)).collect();
    let person = join(&mut game);
    let vid = crate::mechanics::park(&mut game.world, kind, [0.0, -off], PI).unwrap();
    assert!(seat(&mut game.world, person, vid, DRIVER));
    at_war(&mut game);
    (game, person, vid, line)
}

/// What `of` makes of each of 15 worlds, worked out side by side.
fn fifteen<T: Send>(of: impl Fn(u32) -> T + Sync) -> Vec<T> {
    std::thread::scope(|scope| {
        let each: Vec<_> = (0..15).map(|n| scope.spawn({ let of = &of; move || of(n) })).collect();
        each.into_iter().map(|one| one.join().unwrap()).collect()
    })
}

/// How long a person's tank stands still in the open 150 m before two tanks and a Strf 90 with the person alive in it, seconds,
/// `most` at the longest, in each of 15 worlds.
fn stands_before_a_platoon(most: u32) -> Vec<f32> {
    fifteen(|n| {
        let (mut game, person, vid, _) = person_before(KIND_TANK, 150.0, &[KIND_TANK, KIND_TANK, KIND_STRF], n);
        for tick in 0..most * TICK_RATE {
            game.step();
            if game.world.entities.dead(vid) || seated(&game, person).is_none() {
                return tick as f32 / TICK_RATE as f32;
            }
        }
        most as f32
    })
}

#[test]
fn a_persons_tank_lives_a_while_before_a_platoon_but_not_for_ever() {
    let mut lived = stands_before_a_platoon(180);
    lived.sort_by(f32::total_cmp);
    println!("lived, seconds: {lived:.1?}");
    assert!(lived[3] >= 25.0, "12 of 15 stand there for 25 s and live: {lived:.1?}");
    assert!(lived[8] < 180.0, "and most are lost within three minutes: {lived:.1?}");
}

/// Lays the gun of vehicle `vid` with person `id` alone in it on `mark`, as someone who aims true does, and fires once it is
/// there with `fires`: their frame `seq`. `look` is how high they look, which they raise or lower until the gun lies right: it is
/// raised for the shell's fall by itself.
fn aims(game: &mut Game, id: u32, seq: u32, vid: u32, mark: [f32; 3], fires: bool, look: &mut f32) {
    let weapon = Gun::of(KIND_TANK).unwrap();
    let (pose, turret) = (tank(game, vid), *game.world.entities.of::<Mounts>(vid).turret().unwrap());
    let eye = pose.world_point(pivot(weapon.def.muzzle, &turret, turret.yaw));
    let (yaw, pitch) = (heading(eye, mark), weapon.elevation(eye, mark));
    let laid = wrap_angle(pose.yaw() + turret.yaw - yaw).abs() < 0.01 && (turret.pitch - pitch).abs() < 0.01;
    let buttons = if fires && laid { BUTTON_FIRE } else { 0 };
    *look += (pitch - turret.pitch) * 0.05;
    game.handle(Command::Input(id, 0, vec![InputFrame { seq, yaw: to_mrad(yaw), pitch: to_mrad(*look), buttons, ..Default::default() }]));
}

#[test]
fn a_person_who_aims_true_beats_a_bots_tank_alone() {
    let won = fifteen(|n| {
        let (mut game, person, vid, line) = person_before(KIND_TANK, 150.0, &[KIND_TANK], n);
        let mut look = 0.0;
        for tick in 0..120 * TICK_RATE {
            let mark = tank(&game, line[0].0).position;
            // It takes them two seconds to find it.
            aims(&mut game, person, tick + 1, vid, mark, tick > 2 * TICK_RATE, &mut look);
            game.step();
            if game.world.entities.dead(vid) || seated(&game, person).is_none() {
                return false;
            }
            // Beaten when it can fire no more.
            if game.world.entities.dead(line[0].0) || seated(&game, line[0].1).is_none() {
                return true;
            }
        }
        false
    });
    let wins = won.iter().filter(|&&won| won).count();
    println!("{wins} of 15 won");
    assert!(wins >= 12, "{wins} of 15 won");
}

#[test]
fn the_first_two_shells_at_a_persons_tank_miss_and_none_comes_before_it_is_noticed() {
    let hurt = fifteen(|n| {
        let (mut game, _, vid, line) = person_before(KIND_TANK, 150.0, &[KIND_TANK], n);
        let whole = game.world.entities.of::<crate::entities::Health>(vid).hp;
        let (mut fired, mut last) = (Vec::new(), 0);
        for tick in 0..30 * TICK_RATE {
            game.step();
            let shots = shells_fired(&game, line[0].0);
            if shots != last {
                (last, fired) = (shots, [fired, vec![tick as f32 / TICK_RATE as f32]].concat());
            }
            // As the third is fired, both the first have landed.
            if fired.len() == 3 {
                break;
            }
        }
        (whole - game.world.entities.of::<crate::entities::Health>(vid).hp, fired)
    });
    for (hurt, fired) in hurt {
        assert_eq!(fired.len(), 3, "{fired:?}");
        assert_eq!(hurt, 0, "shells at {fired:?} s");
        assert!(fired[0] > 2.5, "the first came at {} s", fired[0]);
        assert!(fired.windows(2).all(|pair| pair[1] - pair[0] >= 4.9), "{fired:?}");
    }
}

#[test]
fn no_more_than_two_guns_are_on_a_persons_tank_and_all_of_them_on_a_bots() {
    for (persons, most) in [(true, 2), (false, 4)] {
        let (mut game, person, vid, line) = person_before(KIND_TANK, 120.0, &[KIND_TANK, KIND_STRF, KIND_STRF, KIND_TANK], 0);
        if !persons {
            let bot = game.add_bot([0.0, -250.0], 9, vec![[0.0, -250.0]]).unwrap();
            crate::mechanics::alight(&mut game.world, person);
            put(&mut game, person, [-250.0, 250.0]);
            assert!(seat(&mut game.world, bot, vid, DRIVER));
        }
        let mut at_once = 0;
        for _ in 0..15 * TICK_RATE {
            game.step();
            at_once = at_once.max(line.iter().filter(|&&(_, gunner)| game.world.entities.of::<Bot>(gunner).sight.sees).count());
        }
        assert_eq!(at_once, most, "a person's: {persons}");
    }
}

#[test]
fn no_one_shell_of_a_bots_kills_a_person_or_wrecks_their_tank() {
    use shared::protocol::PROJECTILE_SHELL;
    // Fired point blank at every part of the hull and turret, from in front, behind and both sides.
    for favoured in [true, false] {
        let mut lost = 0;
        for (dx, dz) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            for (along, high) in (-3..=3).flat_map(|along| [0.9, 1.3, 2.2].map(|high| (along as f32, high))) {
                let (mut game, person, vid, line) = person_before(KIND_TANK, 100.0, &[KIND_TANK], 0);
                if !favoured {
                    game.world.battle = None;
                }
                let at = [dx * 9.0 + dz * along, high, -100.0 + dz * 9.0 + dx * along];
                game.world.launch(crate::mechanics::for_tests::Flying::new(PROJECTILE_SHELL, line[0].1, at, [-dx * 140.0, 0.0, -dz * 140.0], 60));
                run(&mut game, 0.3);
                lost += u32::from(game.world.entities.dead(vid) || seated(&game, person).is_none());
            }
        }
        assert_eq!(lost == 0, favoured, "{lost} were lost to one shell");
    }
}

#[test]
fn a_bv206_under_orders_gets_round_a_corner_and_to_a_place_behind_it() {
    // One that only bent where it stands would never leave.
    let map = WorldFile { version: WORLD_VERSION, half_extent: 30_000, spawns: vec![[-25_000, -25_000]], ..Default::default() };
    let mut game = Game::new(map, 0).unwrap();
    let vid = crate::mechanics::park(&mut game.world, shared::consts::KIND_BV206, [0.0, 0.0], 0.0).unwrap();
    let id = game.add_bot([4.0, 0.0], TEAM_BOTS, vec![[4.0, 0.0]]).unwrap();
    assert!(seat(&mut game.world, id, vid, DRIVER));
    for (route, end) in [(vec![[0.0, -50.0], [60.0, -50.0]], [60.0, -50.0]), (vec![[0.0, -50.0]], [0.0, -50.0]), (vec![[3.0, -10.0]], [3.0, -10.0])] {
        {
            let mut bot = game.world.entities.get_mut::<Bot>(id).unwrap();
            (bot.crew, bot.march, bot.route, bot.next) = (Some(Crew { vehicle: vid, seat: DRIVER }), true, route, 0);
        }
        let there = (0..30).any(|_| {
            run(&mut game, 1.0);
            let at = tank(&game, vid).position;
            (at[0] - end[0]).hypot(at[2] - end[1]) < 10.0
        });
        assert!(there, "not at {end:?} but at {:?}", tank(&game, vid).position);
    }
}
