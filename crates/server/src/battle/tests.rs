use super::*;

/// Three points 100 m apart between two bases, for ten minutes.
fn battle() -> Battle {
    let place = |name: &str, x: f32| Place { name: name.into(), at: [x, 0.0], radius: 20.0 };
    Battle::new([place("blue", 0.0), place("red", 400.0)], vec![place("a", 100.0), place("b", 200.0), place("c", 300.0)], 10.0)
}

/// Runs `seconds` with `there` saying who is in each place, by name.
fn run(battle: &mut Battle, seconds: f32, there: impl Fn(&str) -> [usize; 2]) {
    for _ in 0..(seconds * TICK_RATE as f32).round() as u32 {
        battle.step(|place| there(&place.name));
    }
}

/// Only at `name`, `who` of each side.
fn only(name: &'static str, who: [usize; 2]) -> impl Fn(&str) -> [usize; 2] {
    move |place| if place == name { who } else { [0, 0] }
}

#[test]
fn one_fighter_alone_takes_the_next_point_in_twenty_seconds_and_a_crowd_in_eight() {
    let mut alone = battle();
    run(&mut alone, 19.5, only("a", [1, 0]));
    assert_eq!(alone.held, [0, 0]);
    run(&mut alone, 1.0, only("a", [1, 0]));
    assert_eq!((alone.held, alone.owner(0)), ([1, 0], Some(0)));
    let mut crowd = battle();
    run(&mut crowd, 7.5, only("c", [0, 20]));
    assert_eq!(crowd.held, [0, 0]);
    run(&mut crowd, 1.0, only("c", [0, 20]));
    assert_eq!((crowd.held, crowd.owner(2)), ([0, 1], Some(1)));
}

#[test]
fn a_point_further_down_the_line_cannot_be_taken_before_the_next_one() {
    let mut battle = battle();
    run(&mut battle, 60.0, only("b", [9, 0]));
    assert_eq!(battle.held, [0, 0]);
}

#[test]
fn equal_numbers_freeze_a_point_and_leaving_it_lets_it_slip_back() {
    let mut battle = battle();
    run(&mut battle, 10.0, only("a", [1, 0]));
    let half = battle.taking[0];
    assert!((half - 0.5).abs() < 0.01, "{half}");
    run(&mut battle, 10.0, only("a", [3, 3]));
    assert!((battle.taking[0] - half).abs() < 1e-4);
    assert!(battle.contested[0]);
    run(&mut battle, 5.0, only("a", [0, 0]));
    assert!((battle.taking[0] - 0.25).abs() < 0.01, "{}", battle.taking[0]);
}

#[test]
fn where_the_lines_meet_a_side_takes_the_enemys_last_point() {
    let mut battle = battle();
    battle.held = [1, 2];
    assert_eq!((battle.goal(0), battle.goal(1)), (Goal::Point(1), Goal::Point(0)));
    run(&mut battle, 21.0, only("b", [1, 0]));
    assert_eq!(battle.held, [2, 1]);
    assert_eq!((battle.target(0).name.as_str(), battle.front(0).name.as_str(), battle.front(1).name.as_str()), ("c", "b", "c"));
}

#[test]
fn the_base_falls_only_with_every_point_held_and_after_a_minute() {
    let mut battle = battle();
    battle.held = [2, 0];
    assert!(!battle.at_bay(1));
    run(&mut battle, 90.0, only("red", [9, 0]));
    assert_eq!(battle.ended, None);
    battle.held = [3, 0];
    assert!(battle.at_bay(1));
    run(&mut battle, 59.0, only("red", [9, 0]));
    assert_eq!(battle.ended, None);
    run(&mut battle, 2.0, only("red", [9, 0]));
    assert_eq!(battle.ended.map(|(outcome, _)| outcome), Some(Outcome::Won(0)));
    assert!(!battle.over(), "the result is shown first");
    run(&mut battle, 20.0, only("red", [9, 0]));
    assert!(battle.over());
}

#[test]
fn when_time_runs_out_the_most_points_win_then_the_most_kills_and_else_nobody() {
    for (held, kills, outcome) in [([2, 1], [0, 9], Outcome::Won(0)), ([1, 1], [4, 5], Outcome::Won(1)), ([1, 1], [5, 5], Outcome::Draw)] {
        let mut battle = battle();
        (battle.held, battle.kills, battle.left) = (held, kills, 2);
        run(&mut battle, 0.1, only("", [0, 0]));
        assert_eq!(battle.ended.map(|(outcome, _)| outcome), Some(outcome), "{held:?} {kills:?}");
    }
}

#[test]
fn a_soldier_comes_back_only_in_the_base_or_on_a_point_its_side_holds_with_no_enemy_there() {
    let mut battle = battle();
    battle.held = [1, 1];
    let nobody = |_: &Place| [0, 0];
    assert!(battle.may_return(0, [5.0, 5.0], nobody));
    assert!(battle.may_return(0, [100.0, 5.0], nobody));
    assert!(!battle.may_return(0, [200.0, 0.0], nobody), "nobody's");
    assert!(!battle.may_return(0, [300.0, 0.0], nobody), "the enemy's");
    assert!(!battle.may_return(0, [400.0, 0.0], nobody), "the enemy's base");
    assert!(!battle.may_return(0, [50.0, 0.0], nobody), "between two places");
    assert!(!battle.may_return(0, [100.0, 5.0], |_: &Place| [4, 1]), "contested");
}

/// How a battle looks, gathered once a second: whether the vehicles stand in heaps, whether those who
/// attack come from more than one side, and how long someone on foot lasts near an enemy's vehicle.
#[derive(Default)]
struct Looks {
    /// Crewed vehicles seen on the ground, and those with another vehicle's middle within 8 m, and within 5 m.
    vehicles: [u32; 3],
    /// How far it is from a vehicle near the point its side goes for to the nearest friend there, metres.
    apart: Vec<f32>,
    /// How far apart the ways are that those vehicles have come from, 0 all one way to 1 all round, and how often it was looked at.
    round: (f32, u32),
    /// Seconds soldiers have spent on foot within 120 m of an enemy's crewed vehicle, and how many died of it.
    exposed: u32,
    fell: u32,
    near: std::collections::HashSet<u32>,
}

impl Looks {
    fn at(&mut self, world: &World) {
        use crate::game::Seats;
        let Some(battle) = world.battle.as_ref().filter(|battle| battle.ended.is_none()) else { return };
        let flat = |vid: u32| world.physics.car_pose(vid).map(|pose| [pose.position[0], pose.position[2]]);
        let ground = |vid: u32| world.entities.get::<Vehicle>(vid).is_some_and(|vehicle| !vehicle_def(vehicle.kind).body.flies);
        let far = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        let all: Vec<(u32, [f32; 2])> = world.entities.all::<Vehicle>().filter(|&(vid, _)| ground(vid)).filter_map(|(vid, _)| Some((vid, flat(vid)?))).collect();
        let crewed: Vec<(u32, u8, [f32; 2])> = world.entities.all::<Enlisted>().filter(|&(vid, _)| ground(vid) && !world.entities.dead(vid) && world.entities.get::<Seats>(vid).is_some_and(|seats| !seats.vacant())).filter_map(|(vid, side)| Some((vid, side.0, flat(vid)?))).collect();
        for &(vid, side, at) in &crewed {
            // Those still parked in their base are not in a heap.
            if battle.bases[side_of(side).unwrap()].holds(at) {
                continue;
            }
            let nearest = all.iter().filter(|other| other.0 != vid).map(|other| far(at, other.1)).fold(f32::MAX, f32::min);
            self.vehicles[0] += 1;
            self.vehicles[1] += u32::from(nearest < 8.0);
            self.vehicles[2] += u32::from(nearest < 5.0);
        }
        for side in [0, 1] {
            let target = battle.target(side).at;
            let there: Vec<[f32; 2]> = crewed.iter().filter(|c| c.1 == SIDES[side] && far(c.2, target) < 250.0).map(|c| c.2).collect();
            if there.len() < 3 {
                continue;
            }
            for (n, &at) in there.iter().enumerate() {
                self.apart.push(there.iter().enumerate().filter(|other| other.0 != n).map(|other| far(at, *other.1)).fold(f32::MAX, f32::min));
            }
            let sum = there.iter().fold([0.0, 0.0], |sum, &at| {
                let d = far(at, target).max(1.0);
                [sum[0] + (at[0] - target[0]) / d, sum[1] + (at[1] - target[1]) / d]
            });
            self.round.0 += 1.0 - sum[0].hypot(sum[1]) / there.len() as f32;
            self.round.1 += 1;
        }
        self.fell += self.near.iter().filter(|&&id| world.entities.get::<Player>(id).is_some() && !world.entities.alive(id)).count() as u32;
        self.near = world
            .entities
            .all::<Player>()
            .filter(|(id, player)| player.seat.is_none() && world.entities.alive(*id))
            .filter(|(_, player)| {
                let at = [player.character.position[0], player.character.position[2]];
                crewed.iter().any(|c| c.1 != player.team && far(c.2, at) < 120.0)
            })
            .map(|(id, _)| id)
            .collect();
        self.exposed += self.near.len() as u32;
    }

    fn print(&mut self) {
        self.apart.sort_by(f32::total_cmp);
        let share = |n: u32| 100.0 * n as f32 / self.vehicles[0].max(1) as f32;
        println!(
            "LOOKS within 8 m {:.1}% within 5 m {:.1}% | at the target: {:.1} m to the nearest friend (p10 {:.1}), spread round it {:.2} | on foot near vehicles: {:.0} s a death ({} deaths)",
            share(self.vehicles[1]),
            share(self.vehicles[2]),
            self.apart.get(self.apart.len() / 2).unwrap_or(&0.0),
            self.apart.get(self.apart.len() / 10).unwrap_or(&0.0),
            self.round.0 / self.round.1.max(1) as f32,
            self.exposed as f32 / self.fell.max(1) as f32,
            self.fell
        );
    }
}

/// Not a regression test: a whole battle of the armies alone, minute by minute, on world
/// `RAGNAROK_WORLD` with the scenario beside it. `SEED` numbers its first entity, which makes it
/// another battle, and `MINUTES` cuts it short.
/// `RAGNAROK_WORLD=$PWD/worlds/holmsund/world.msgpack cargo test --release -p server -- --ignored --nocapture a_battle_of_the_armies_alone`
#[test]
#[ignore]
fn a_battle_of_the_armies_alone() {
    use crate::game::{Game, Seats};
    let setting = |name: &str, usual: u32| std::env::var(name).ok().map_or(usual, |n| n.parse().expect("a whole number"));
    let path = std::path::PathBuf::from(std::env::var_os("RAGNAROK_WORLD").expect("RAGNAROK_WORLD"));
    let (map, hash) = crate::read_world(&path).expect("a world");
    let mut game = Game::starting_at(map, hash, setting("SEED", 1)).unwrap();
    let mut scenario = crate::scenario::load(&path.with_file_name("scenario.json"), &game.world.map).unwrap().expect("a scenario");
    let (battle, army) = scenario.take_battle().expect("a battle");
    let started = std::time::Instant::now();
    game.start_battle(battle, army);
    println!("mustered in {:?}", started.elapsed());
    let mut took = Vec::new();
    let mut seconds = 0;
    let mut held = [0; 2];
    let mut looks = Looks::default();
    while seconds < setting("MINUTES", 21) * 60 {
        for _ in 0..TICK_RATE {
            let started = std::time::Instant::now();
            game.step();
            took.push(started.elapsed());
            let now = game.world.battle.as_ref().unwrap().held;
            if now != held {
                held = now;
                println!("  {:.0} s: {held:?}", seconds as f32);
            }
        }
        seconds += 1;
        looks.at(&game.world);
        let battle = game.world.battle.as_ref().unwrap();
        if seconds % 60 != 0 && battle.ended.is_none() {
            continue;
        }
        let mut line = String::new();
        for side in [0, 1] {
            let base = &battle.bases[side];
            let (mut alive, mut home, mut rolling, mut far) = (0, 0, 0, 0.0f32);
            for (id, player) in game.world.entities.all::<Player>() {
                if player.team == SIDES[side] && game.world.entities.alive(id) && let Some(p) = crate::mechanics::position_of(&game.world, id) {
                    let out = (p[0] - base.at[0]).hypot(p[2] - base.at[1]);
                    (alive, home, far) = (alive + 1, home + usize::from(out < base.radius + 25.0), far.max(out));
                }
            }
            let mut wrecks = 0;
            for (vid, enlisted) in game.world.entities.all::<Enlisted>() {
                if enlisted.0 == SIDES[side] {
                    wrecks += usize::from(game.world.entities.dead(vid));
                    rolling += usize::from(game.world.entities.get::<Seats>(vid).is_some_and(|seats| !seats.vacant()));
                }
            }
            line += &format!(" | {alive} alive {home} home {far:4.0} m out, {rolling} crewed {wrecks} wrecks");
        }
        println!("{:2}:{:02} held {:?} taking {:.1?} kills {:?}{line}", seconds / 60, seconds % 60, battle.held, battle.taking, battle.kills);
        if let Some((outcome, _)) = battle.ended {
            println!("RESULT {outcome:?} at {:.1} min", seconds as f32 / 60.0);
            break;
        }
    }
    looks.print();
    took.sort();
    println!("a tick: p50 {:?} p99 {:?} worst {:?}", took[took.len() / 2], took[took.len() * 99 / 100], took[took.len() - 1]);
}

/// A flat world 600 m across with a battle for the point in the middle, two technicals and four
/// soldiers a side.
fn field() -> crate::game::Game {
    field_of(Army { tanks: 0, pbvs: 0, technicals: 2, planes: 0, infantry: 4 }, 300)
}

/// The same with such armies, in a world that reaches `half` metres from its middle.
fn field_of(army: Army, half: i32) -> crate::game::Game {
    use shared::world::{WORLD_VERSION, WorldFile};
    let side = 121u32;
    let half = half * 100;
    let ground = shared::terrain::Ground { origin: -half, cell: half / 60, side, heights: vec![0; (side * side) as usize] };
    let map = WorldFile { version: WORLD_VERSION, half_extent: half, ground, spawns: vec![[0, 20_000]], ..Default::default() };
    let mut game = crate::game::Game::new(map, 0).unwrap();
    let place = |name: &str, x: f32, radius: f32| Place { name: name.into(), at: [x, 0.0], radius };
    let battle = Battle::new([place("blue", -200.0, 40.0), place("red", 200.0, 40.0)], vec![place("middle", 0.0, 30.0)], 10.0);
    game.start_battle(battle, army);
    game
}

fn join(game: &mut crate::game::Game, side: &'static str) -> u32 {
    let (outbox, inbox) = tokio::sync::mpsc::channel(1 << 16);
    std::mem::forget(inbox);
    let (reply, mut response) = tokio::sync::oneshot::channel();
    game.handle(crate::game::Command::Join { outbox, reply, profile: crate::profile::Profile::from_query([("side", side)]) });
    response.try_recv().unwrap().unwrap()
}

/// Everyone of `side`: people, and bots.
fn strength(game: &crate::game::Game, side: usize) -> [usize; 2] {
    let ids: Vec<u32> = game.world.entities.all::<Player>().filter(|(_, player)| player.team == SIDES[side]).map(|(id, _)| id).collect();
    let people = ids.iter().filter(|&&id| crate::mechanics::human(&game.world, id)).count();
    [people, ids.len() - people]
}

fn steps(game: &mut crate::game::Game, seconds: f32) {
    for _ in 0..(seconds * TICK_RATE as f32) as u32 {
        game.step();
    }
}

#[test]
fn a_joiner_gets_the_side_asked_for_or_the_smaller_one_and_takes_a_bots_place_until_they_leave() {
    let mut game = field();
    let asked = join(&mut game, "red");
    let sent = join(&mut game, "");
    let team = |game: &crate::game::Game, id| game.world.entities.of::<Player>(id).team;
    assert_eq!((team(&game, asked), team(&game, sent)), (TEAM_RED, TEAM_BLUE));
    let spawn = game.world.entities.of::<Player>(asked).spawns[0].map(|v| v as f32 / 100.0);
    assert!(game.world.battle.as_ref().unwrap().bases[1].holds(spawn), "in red's base: {spawn:?}");
    steps(&mut game, 1.0);
    assert_eq!([strength(&game, 0), strength(&game, 1)], [[1, 7], [1, 7]]);
    game.handle(crate::game::Command::Leave(asked));
    steps(&mut game, 1.0);
    assert_eq!([strength(&game, 0), strength(&game, 1)], [[1, 7], [0, 8]]);
}

#[test]
fn both_armies_leave_their_bases_and_fight_over_the_point() {
    let mut game = field();
    // How long they contest it is up to them.
    let taken = (0..240).any(|_| {
        steps(&mut game, 1.0);
        game.world.battle.as_ref().unwrap().held != [0, 0]
    });
    let battle = game.world.battle.as_ref().unwrap();
    assert!(taken, "nobody took the point: {battle:?}");
    assert!(battle.kills[0] + battle.kills[1] > 0, "{battle:?}");
}

#[test]
fn a_person_takes_a_friendly_bots_seat_but_not_one_among_the_enemy() {
    let mut game = field();
    let id = join(&mut game, "blue");
    steps(&mut game, 0.6);
    for (side, got_in) in [(1, false), (0, true)] {
        let vid = game.world.entities.all::<Enlisted>().find(|(_, enlisted)| enlisted.0 == SIDES[side]).unwrap().0;
        let at = game.world.physics.car_pose(vid).unwrap();
        let beside = at.world_point([-2.2, 0.0, 0.0]);
        game.world.entities.of_mut::<Player>(id).character = sim::Character { position: [beside[0], sim::STANDING_Y, beside[2]], grounded: true, ..Default::default() };
        crate::mechanics::for_tests::board(&mut game.world, id);
        assert_eq!(game.world.entities.of::<Player>(id).seat.map(|seat| seat.vehicle), got_in.then_some(vid), "side {side}");
    }
}

#[test]
fn an_armys_empty_vehicle_is_spared_by_its_own_side_only() {
    let mut game = field();
    let (blue, red) = (join(&mut game, "blue"), join(&mut game, "red"));
    let vid = game.world.entities.all::<Enlisted>().find(|(_, enlisted)| enlisted.0 == TEAM_BLUE).unwrap().0;
    let crew: Vec<u32> = game.world.entities.of::<crate::game::Seats>(vid).riders().collect();
    for bot in crew {
        crate::mechanics::alight(&mut game.world, bot);
    }
    assert!(crate::mechanics::for_tests::spares(&game.world, vid, Some(blue)));
    assert!(!crate::mechanics::for_tests::spares(&game.world, vid, Some(red)));
}

#[test]
fn planes_are_sent_up_over_the_base_and_fly_for_minutes_without_meeting_the_ground() {
    use crate::game::{Seats, Vehicle};
    // No guns on the ground, so that all there is to fly into is the ground.
    let mut game = field_of(Army { tanks: 0, pbvs: 0, technicals: 0, planes: 2, infantry: 0 }, 1200);
    let planes: Vec<u32> = game.world.entities.all::<Vehicle>().filter(|(_, vehicle)| vehicle.kind == shared::consts::KIND_PLANE).map(|(id, _)| id).collect();
    assert_eq!(planes.len(), 6, "two a side with a pilot, and one each for people");
    steps(&mut game, 2.0);
    let flown: Vec<u32> = planes.into_iter().filter(|&vid| !game.world.entities.of::<Seats>(vid).vacant()).collect();
    assert_eq!(flown.len(), 4);
    for second in 0..300 {
        steps(&mut game, 1.0);
        for &vid in &flown {
            let pose = game.world.physics.car_pose(vid).unwrap();
            assert!(!game.world.entities.dead(vid) && pose.position[1] > 8.0, "{vid} at {:?} after {second} s", pose.position);
        }
    }
}
