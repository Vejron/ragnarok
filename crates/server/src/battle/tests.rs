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
    /// How often two or more of those were on the ground there with an enemy, and how often some of them
    /// were more than 50 degrees round the place from others.
    round: (u32, u32),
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
            // Only where there is an enemy to come at.
            if there.len() < 3 || count(world, &Place { radius: 150.0, ..battle.target(side).clone() })[1 - side] == 0 {
                continue;
            }
            for (n, &at) in there.iter().enumerate() {
                self.apart.push(there.iter().enumerate().filter(|other| other.0 != n).map(|other| far(at, *other.1)).fold(f32::MAX, f32::min));
            }
            let ways: Vec<f32> = there.iter().filter(|&&at| (20.0..200.0).contains(&far(at, target))).map(|at| (at[1] - target[1]).atan2(at[0] - target[0])).collect();
            if ways.len() >= 2 {
                self.round.0 += 1;
                let wide = |a: f32, b: f32| (a - b).cos() < 50f32.to_radians().cos();
                self.round.1 += u32::from(ways.iter().any(|&a| ways.iter().filter(|&&b| wide(a, b)).count() >= 2));
            }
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
            "LOOKS within 8 m {:.1}% within 5 m {:.1}% | at the target: {:.1} m to the nearest friend (p10 {:.1}), from two sides {:.0}% of the time | on foot near vehicles: {:.0} s a death ({} deaths)",
            share(self.vehicles[1]),
            share(self.vehicles[2]),
            self.apart.get(self.apart.len() / 2).unwrap_or(&0.0),
            self.apart.get(self.apart.len() / 10).unwrap_or(&0.0),
            100.0 * self.round.1 as f32 / self.round.0.max(1) as f32,
            self.exposed as f32 / self.fell.max(1) as f32,
            self.fell
        );
    }
}

/// What the mortar carriers did in a battle.
#[derive(Default)]
struct Mortars {
    /// Pairs of seconds a crewed one was out of its base, and of those how many it stood within an enemy's 250 m.
    out: u32,
    seen: u32,
    /// Bombs that landed, by how many enemies on foot and in vehicles were within the burst, and friends.
    flying: std::collections::BTreeMap<u32, ([f32; 3], u8)>,
    landed: u32,
    by_foes: u32,
    by_friends: u32,
    /// How often one was wrecked, and how far each is from the point its side goes for, metres.
    wrecked: u32,
    dead: std::collections::HashSet<u32>,
    off: Vec<f32>,
    /// Kills by their gunners, and what each had when last looked at.
    kills: u32,
    scored: std::collections::HashMap<u32, u16>,
    /// Seconds one that could drive, and whose driver wanted it to, got nowhere, out on the road, and where each was.
    was: std::collections::HashMap<u32, [f32; 2]>,
    stuck: u32,
    moved: u32,
}

impl Mortars {
    fn fell(&mut self, world: &World) {
        use shared::protocol::PROJECTILE_AMV_BOMB;
        let now: std::collections::BTreeMap<u32, ([f32; 3], u8)> = world.in_flight().into_iter().filter(|(_, round)| round.kind == PROJECTILE_AMV_BOMB).map(|(id, round)| (id, (round.position, world.entities.get::<Player>(round.owner).map_or(0, |player| player.team)))).collect();
        for (id, (at, team)) in &self.flying {
            if now.contains_key(id) {
                continue;
            }
            self.landed += 1;
            for (other, player) in world.entities.all::<Player>() {
                let Some(there) = crate::mechanics::position_of(world, other) else { continue };
                if (there[0] - at[0]).hypot(there[2] - at[2]) < shared::vehicles::amv::AMV_BOMB_RADIUS {
                    if player.team == *team { self.by_friends += 1 } else { self.by_foes += 1 }
                }
            }
        }
        self.flying = now;
        for (vid, _) in world.entities.all::<Enlisted>().filter(|&(vid, _)| world.entities.of::<Vehicle>(vid).kind == shared::consts::KIND_AMV) {
            let Some(id) = world.entities.of::<crate::game::Seats>(vid).rider(1) else { continue };
            let Some(kills) = world.entities.get::<Player>(id).map(|player| player.score.kills) else { continue };
            self.kills += u32::from(kills.saturating_sub(self.scored.insert(id, kills).unwrap_or(kills)));
        }
    }

    fn at(&mut self, world: &World) {
        let Some(battle) = world.battle.as_ref().filter(|battle| battle.ended.is_none()) else { return };
        let of = |mortar: bool| world.entities.all::<Enlisted>().filter(move |&(vid, _)| (world.entities.of::<Vehicle>(vid).kind == shared::consts::KIND_AMV) == mortar);
        let flat = |vid: u32| world.physics.car_pose(vid).map(|pose| [pose.position[0], pose.position[2]]);
        let far = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        for (vid, team) in of(true) {
            if world.entities.dead(vid) {
                self.wrecked += u32::from(self.dead.insert(vid));
                continue;
            }
            self.dead.remove(&vid);
            let (Some(at), Some(side)) = (flat(vid), side_of(team.0)) else { continue };
            let was = self.was.insert(vid, at).unwrap_or(at);
            if battle.bases[side].holds(at) || world.entities.of::<crate::game::Seats>(vid).vacant() {
                continue;
            }
            self.out += 1;
            self.off.push(far(at, battle.target(side).at));
            self.seen += u32::from(of(false).any(|(foe, other)| other.0 != team.0 && !world.entities.dead(foe) && flat(foe).is_some_and(|foe| far(foe, at) < 250.0)));
            let driver = world.entities.of::<crate::game::Seats>(vid).rider(0).and_then(|id| world.entities.get::<Player>(id)).is_some_and(|player| player.input.forward > 30);
            // With its engine or its transmission shot out it goes nowhere, whatever the driver does.
            let parts = shared::armor::unpack([8, 9].map(|slot| world.entities.of::<Vehicle>(vid).damage[slot]));
            let driver = driver && parts[..2].iter().all(|&part| part != shared::armor::State::Gone);
            self.moved += u32::from(driver);
            self.stuck += u32::from(driver && far(was, at) < 0.7);
        }
    }

    fn print(&mut self) {
        self.off.sort_by(f32::total_cmp);
        let part = |share: usize| self.off.get(self.off.len() * share / 100).copied().unwrap_or(0.0);
        println!("MORTARS out {} s, an enemy vehicle within 250 m {} s, from the target {:.0} / {:.0} / {:.0} m (p10, 50, 90) | {} bombs, {} foes and {} friends within the burst, {} kills | wrecked {} | drove {} s, got nowhere {} s", self.out, self.seen, part(10), part(50), part(90), self.landed, self.by_foes, self.by_friends, self.kills, self.wrecked, self.moved, self.stuck);
    }
}

/// What the drone operators did in a battle.
#[derive(Default)]
struct Drones {
    /// How far through what has been hurt it has read.
    heard: bevy_ecs::message::MessageCursor<crate::game::Damaged>,
    /// Drones in the air: their owner, where, and whether they were still linked.
    flying: std::collections::BTreeMap<u32, (u32, [f32; 3], bool)>,
    launched: u32,
    /// How they ended: by an enemy within the blast, with nobody there, with the link lost, and given up.
    by_foes: u32,
    alone: u32,
    cut: u32,
    recalled: u32,
    /// Whom they killed: on foot, in an open vehicle, and in a shut one; and friends among them.
    killed: [u32; 3],
    friends: u32,
    /// Operators who fell, by what weapon, and how long they were at their stand, of the seconds they lived.
    fell: std::collections::BTreeMap<u8, u32>,
    there: [u32; 2],
}

impl Drones {
    fn tick(&mut self, world: &World) {
        use crate::game::{Bot, Damaged, Drone};
        for damaged in self.heard.read(world.events::<Damaged>()).filter(|damaged| damaged.killed) {
            if world.entities.get::<Bot>(damaged.victim).is_some_and(|bot| bot.operator.is_some()) {
                *self.fell.entry(damaged.weapon).or_default() += 1;
            }
            let Some(player) = world.entities.get::<Player>(damaged.victim).filter(|_| damaged.weapon == shared::protocol::WEAPON_DRONE) else { continue };
            let ridden = player.seat.filter(|seat| !seat.remote).and_then(|seat| world.entities.get::<Vehicle>(seat.vehicle));
            self.killed[ridden.map_or(0, |vehicle| 1 + usize::from(vehicle_def(vehicle.kind).crew.shut()))] += 1;
            self.friends += u32::from(damaged.attacker.and_then(|id| world.entities.get::<Player>(id)).is_some_and(|by| by.team == player.team));
        }
        let now: std::collections::BTreeMap<u32, (u32, [f32; 3], bool)> = world.entities.all::<Drone>().filter_map(|(vid, drone)| Some((vid, (drone.owner, world.physics.car_pose(vid)?.position, drone.linked)))).collect();
        self.launched += now.keys().filter(|vid| !self.flying.contains_key(vid)).count() as u32;
        for (_, (owner, at, linked)) in self.flying.iter().filter(|(vid, _)| !now.contains_key(vid)) {
            let team = world.entities.get::<Player>(*owner).map(|player| player.team);
            let near = world.entities.all::<Player>().filter(|(_, player)| Some(player.team) != team).filter_map(|(id, _)| crate::mechanics::position_of(world, id)).any(|there| shared::vec3::distance(there, *at) < 5.0);
            let given_up = world.entities.get::<Bot>(*owner).and_then(|bot| bot.operator).is_some_and(|operator| operator.target.is_none());
            *(if !linked { &mut self.cut } else if near { &mut self.by_foes } else if given_up { &mut self.recalled } else { &mut self.alone }) += 1;
        }
        self.flying = now;
        if world.tick.is_multiple_of(TICK_RATE) {
            for (id, bot) in world.entities.all::<Bot>().filter(|(id, _)| world.entities.alive(*id)) {
                let Some(operator) = bot.operator else { continue };
                self.there[0] += 1;
                self.there[1] += u32::from(operator.stand.zip(crate::mechanics::position_of(world, id)).is_some_and(|([x, z], at)| (at[0] - x).hypot(at[2] - z) < 6.0));
            }
        }
    }

    fn print(&self) {
        println!("DRONES {} up: {} by a foe, {} by nobody, {} lost the link, {} given up | killed {:?} on foot, in the open, shut in ({} friends) | operators fell {:?}, at their stand {} of {} s", self.launched, self.by_foes, self.alone, self.cut, self.recalled, self.killed, self.friends, self.fell, self.there[1], self.there[0]);
    }
}

/// Prints how the ground looks after a battle: how much of it is dug, how deep, and how much steeper the shelled ground got.
fn dug(world: &World) {
    let ground = &world.map.ground;
    let mut deep: Vec<i32> = world.pristine.iter().zip(&ground.heights).map(|(was, now)| was - now).filter(|&dug| dug > 0).collect();
    deep.sort_unstable();
    let side = ground.side as usize;
    let mut slopes: Vec<f32> = (0..world.pristine.len()).filter(|at| at % side > 0).map(|at| ((world.pristine[at] - ground.heights[at]) - (world.pristine[at - 1] - ground.heights[at - 1])).abs() as f32 / ground.cell as f32).filter(|&slope| slope > 0.0).collect();
    slopes.sort_by(f32::total_cmp);
    if let (Some(deepest), Some(steepest)) = (deep.last(), slopes.last()) {
        println!("GROUND {} samples dug, median {} cm, p90 {} cm, deepest {deepest} cm | added slope median {:.2}, p90 {:.2}, most {steepest:.2}", deep.len(), deep[deep.len() / 2], deep[deep.len() * 9 / 10], slopes[slopes.len() / 2], slopes[slopes.len() * 9 / 10]);
    }
}

/// What the battle cost each side, and the merit and ranks its best fighters and its middling ones have come to.
fn print_merit(world: &World) {
    let battle = world.battle.as_ref().unwrap();
    let losses = shared::ranks::LOSSES.iter().zip(battle.lost).map(|(&(kind, _), [blue, red])| format!("{} {blue}/{red}", if kind == shared::consts::KIND_SOLDIER { "men" } else { vehicle_def(kind).name }));
    println!("LOST {}", losses.collect::<Vec<_>>().join(", "));
    let mut merits: Vec<(u16, String)> = world.entities.all::<Player>().map(|(id, player)| (merit_of(world, id).points, player.name.clone())).collect();
    merits.sort_by(|a, b| b.cmp(a));
    let told = |n: usize| merits.get(n).map(|(points, name)| format!("{}. {name} {points} {}", n + 1, shared::ranks::RANKS[shared::ranks::rank_of(*points)].name)).unwrap_or_default();
    println!("RANKS {}", [0, 1, 2, 5, 10, 20, 40, 60, 80].map(told).join(" | "));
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
    let names = game.parts();
    // Every tick's parts, for the mean of each and what the slowest were slow for.
    let mut parts: Vec<Vec<std::time::Duration>> = Vec::new();
    // Soldiers on foot, and those of them who stand still, summed over the seconds.
    let (mut on_foot, mut still) = (0, 0);
    let mut seconds = 0;
    let mut held = [0; 2];
    let mut looks = Looks::default();
    let mut mortars = Mortars::default();
    let mut drones = Drones::default();
    let mut ambulances = Ambulances::default();
    let mut hueys = Hueys::default();
    while seconds < setting("MINUTES", 21) * 60 {
        for _ in 0..TICK_RATE {
            let started = std::time::Instant::now();
            game.step();
            took.push(started.elapsed());
            parts.push(game.took().to_vec());
            mortars.fell(&game.world);
            drones.tick(&game.world);
            ambulances.tick(&game);
            hueys.tick(&game);
            let now = game.world.battle.as_ref().unwrap().held;
            if now != held {
                held = now;
                println!("  {:.0} s: {held:?}", seconds as f32);
            }
        }
        seconds += 1;
        for (_, player) in game.world.entities.all::<Player>().filter(|(id, player)| player.seat.is_none() && game.world.entities.alive(*id)) {
            on_foot += 1;
            still += usize::from(player.input.forward == 0 && player.input.strafe == 0 && player.character.grounded);
        }
        looks.at(&game.world);
        mortars.at(&game.world);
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
            let platoons = game.director.as_ref().unwrap().platoons(side);
            line += &format!(" | {alive} alive {home} home {far:4.0} m out, {rolling} crewed {wrecks} wrecks, {platoons}");
        }
        println!("{:2}:{:02} held {:?} taking {:.1?} kills {:?}{line}", seconds / 60, seconds % 60, battle.held, battle.taking, battle.kills);
        if let Some((outcome, _)) = battle.ended {
            println!("RESULT {outcome:?} at {:.1} min", seconds as f32 / 60.0);
            break;
        }
    }
    looks.print();
    mortars.print();
    drones.print();
    ambulances.print();
    hueys.print();
    print_merit(&game.world);
    dug(&game.world);
    let ticks = took.len();
    println!("on foot {:.1} at a time, {:.1} of them standing still", on_foot as f32 / seconds as f32, still as f32 / seconds as f32);
    let dearest = |of: &[std::time::Duration], most: usize| {
        let mut dearest: Vec<_> = names.iter().zip(of).collect();
        dearest.sort_by_key(|&(_, took)| std::cmp::Reverse(took));
        dearest.iter().take(most).map(|(name, took)| format!("{name} {:.3}", took.as_secs_f64() * 1e3)).collect::<Vec<_>>().join(", ")
    };
    let means: Vec<_> = (0..names.len()).map(|part| parts.iter().map(|tick| tick[part]).sum::<std::time::Duration>() / ticks as u32).collect();
    println!("mean ms of a tick's parts: {}", dearest(&means, 12));
    let worst: Vec<_> = (0..names.len()).map(|part| parts.iter().map(|tick| tick[part]).max().unwrap_or_default()).collect();
    println!("worst ms of each part: {}", dearest(&worst, 12));
    let mut slowest: Vec<usize> = (0..ticks).collect();
    slowest.sort_by_key(|&tick| std::cmp::Reverse(took[tick]));
    for &tick in &slowest[..12.min(ticks)] {
        println!("  slow: tick {tick} took {:?}: {}", took[tick], dearest(&parts[tick], 3));
    }
    println!("mean {:?}", took.iter().sum::<std::time::Duration>() / ticks as u32);
    took.sort();
    println!("a tick: p50 {:?} p99 {:?} worst {:?}", took[took.len() / 2], took[took.len() * 99 / 100], took[took.len() - 1]);
}

/// What the ambulances of both sides did.
#[derive(Default)]
struct Ambulances {
    /// How far through what they have done it has read.
    treated: bevy_ecs::message::MessageCursor<crate::events::Treated>,
    health: u32,
    limbs: u32,
    /// Whoever got anything of it, by the minute, so that one healed twice counts twice.
    healed: std::collections::HashSet<(u32, u32)>,
    /// How often one set out to fetch somebody, and how often somebody walked to one.
    fetches: u32,
    walks: u32,
    out: [Vec<u32>; 2],
    walking: [usize; 2],
    /// Ticks one was out, and ticks soldiers had a leg gone.
    fetching: u32,
    legless: u32,
}

impl Ambulances {
    fn tick(&mut self, game: &crate::game::Game) {
        for treated in self.treated.read(game.world.events::<crate::events::Treated>()) {
            self.health += u32::from(treated.health);
            self.limbs += u32::from(treated.limb);
            self.healed.insert((treated.victim, game.world.tick / (60 * TICK_RATE)));
        }
        let director = game.director.as_ref().unwrap();
        for side in [0, 1] {
            let out = director.fetching(side);
            self.fetches += out.iter().filter(|whom| !self.out[side].contains(whom)).count() as u32;
            self.fetching += out.len() as u32;
            self.out[side] = out;
            let walking = director.walking_wounded(side);
            self.walks += walking.saturating_sub(self.walking[side]) as u32;
            self.walking[side] = walking;
        }
        let legs = shared::protocol::LIMB_LEGS;
        self.legless += game.world.entities.all::<Player>().filter(|(id, _)| game.world.entities.alive(*id) && crate::mechanics::limbs_lost(&game.world, *id) & legs != 0).count() as u32;
    }

    fn print(&self) {
        let seconds = |ticks: u32| ticks / TICK_RATE;
        println!("AMBULANCES healed {} soldiers of {} health and {} limbs, fetched {} in {} s, {} walked to one; {} s with a leg gone", self.healed.len(), self.health, self.limbs, self.fetches, seconds(self.fetching), self.walks, seconds(self.legless));
    }
}

/// What the Hueys of both sides did.
#[derive(Default)]
struct Hueys {
    heard: bevy_ecs::message::MessageCursor<crate::game::Damaged>,
    /// What each was about at the last look, and since when, ticks.
    about: std::collections::BTreeMap<u32, (String, u32)>,
    /// How often one set out with a squad and how long it took to get there, how many riflemen got out, and ticks over the fight.
    out: u32,
    there: Vec<u32>,
    landed: u32,
    supports: u32,
    /// How each was lost: what it was about, for how long, and what whoever did it was in.
    lost: Vec<String>,
    /// Harm done to them by what, and how many their gunners and their squads killed, on foot and in vehicles or the vehicles themselves.
    harm: std::collections::BTreeMap<String, u32>,
    kills: [[u32; 2]; 2],
    /// Rounds their gunners fired, and the harm these did to soldiers and to vehicles.
    fired: u32,
    hits: [u32; 2],
}

impl Hueys {
    fn tick(&mut self, game: &crate::game::Game) {
        let world = &game.world;
        let ridden = |id: u32| world.entities.get::<Player>(id).and_then(|player| player.seat).filter(|seat| !seat.remote).and_then(|seat| world.entities.get::<Vehicle>(seat.vehicle)).map(|vehicle| vehicle.kind);
        for damaged in self.heard.read(world.events::<crate::game::Damaged>()) {
            let by = damaged.attacker.map_or("nobody".to_string(), |id| ridden(id).map_or(format!("on foot with {}", damaged.weapon), |kind| vehicle_def(kind).name.to_string()));
            if world.entities.get::<Vehicle>(damaged.victim).is_some_and(|vehicle| vehicle.kind == shared::consts::KIND_HUEY) && world.battle.as_ref().is_some_and(|battle| battle.ended.is_none()) {
                *self.harm.entry(by.clone()).or_default() += u32::from(damaged.lost);
                if damaged.killed && let Some((about, since)) = self.about.get(&damaged.victim) {
                    let height = damaged.at[1] - world.map.ground.height_at(damaged.at[0], damaged.at[2]);
                    self.lost.push(format!("{} after {} s at {height:.0} m by {by}", &about[..about.len().min(8)], (world.tick - since) / TICK_RATE));
                }
            }
            let Some(name) = damaged.attacker.and_then(|id| world.entities.get::<Player>(id)).map(|player| player.name.as_str()).filter(|name| name.starts_with(vehicle_def(shared::consts::KIND_HUEY).name)) else { continue };
            let on_foot = world.entities.has::<Player>(damaged.victim) && ridden(damaged.victim).is_none();
            if name.contains("gunner") {
                self.hits[usize::from(!world.entities.has::<Player>(damaged.victim))] += u32::from(damaged.lost);
            }
            if !damaged.killed {
                continue;
            }
            self.kills[usize::from(name.contains("rifle"))][usize::from(!on_foot)] += 1;
        }
        for side in [0, 1] {
            for (vid, about) in game.director.as_ref().unwrap().lifts(side) {
                let gunner = world.entities.get::<crate::game::Seats>(vid).and_then(|seats| seats.rider(1)).and_then(|id| world.entities.get::<Player>(id));
                self.fired += u32::from(gunner.is_some_and(|player| player.input.buttons() & shared::consts::BUTTON_FIRE != 0));
                self.supports += u32::from(about == "Supports");
                let was = self.about.get(&vid).cloned();
                if was.as_ref().is_some_and(|(was, _)| was[..6] == about[..6]) {
                    continue;
                }
                let since = was.as_ref().map_or(0, |(_, since)| world.tick - since);
                self.out += u32::from(about.starts_with("GoesIn"));
                if about == "Unloads" {
                    self.there.push(since / TICK_RATE);
                    self.landed += squad_of(world, SIDES[side], true).len() as u32;
                }
                self.about.insert(vid, (about, world.tick));
            }
        }
    }

    fn print(&self) {
        println!("HUEYS set out with a squad {} times, landed after {:?} s, put {} down, over the fight {} s | gunners fired {} rounds, harm {:?} to soldiers, vehicles, killed {:?} and squads {:?} on foot, in vehicles", self.out, self.there, self.landed, self.supports / TICK_RATE, self.fired, self.hits, self.kills[0], self.kills[1]);
        println!("  lost {}: {}", self.lost.len(), self.lost.join("; "));
        println!("  harm by {:?}", self.harm);
    }
}

/// The riflemen of `team`'s Hueys who are aboard one, or not.
fn squad_of(world: &World, team: u8, rides: bool) -> Vec<u32> {
    let brought = |name: &str| name.starts_with(vehicle_def(shared::consts::KIND_HUEY).name) && name.contains("rifle");
    world.entities.all::<Player>().filter(|(id, player)| player.team == team && brought(&player.name) && world.entities.alive(*id) && player.seat.is_some() == rides).map(|(id, _)| id).collect()
}

/// A flat world 600 m across with a battle for the point in the middle, two RG-32s and four
/// soldiers a side.
fn field() -> crate::game::Game {
    field_of(Army { platoons: vec![vec![shared::consts::KIND_RG32; 2]], planes: 0, infantry: 4, drones: 0, ambulances: 0, helicopters: 0 }, 300)
}

/// The same with such armies, in a world that reaches `half` metres from its middle.
fn field_of(army: Army, half: i32) -> crate::game::Game {
    field_with(army, half, |_, _| 0)
}

/// The same on ground as high as `height` says, centimetres, for a point `[x, z]` in metres.
fn field_with(army: Army, half: i32, height: impl Fn(i32, i32) -> i32) -> crate::game::Game {
    let place = |name: &str, x: f32, radius: f32| Place { name: name.into(), at: [x, 0.0], radius };
    field_between(army, half, height, Battle::new([place("blue", -200.0, 40.0), place("red", 200.0, 40.0)], vec![place("middle", 0.0, 30.0)], 10.0))
}

/// The same for `battle`.
fn field_between(army: Army, half: i32, height: impl Fn(i32, i32) -> i32, battle: Battle) -> crate::game::Game {
    wooded(army, half, height, battle, Vec::new())
}

/// The same with `trees` standing in it.
fn wooded(army: Army, half: i32, height: impl Fn(i32, i32) -> i32, battle: Battle, trees: Vec<shared::world::Tree>) -> crate::game::Game {
    use shared::world::{WORLD_VERSION, WorldFile};
    let side = 121u32;
    let half = half * 100;
    let ground = shared::terrain::Ground { origin: -half, cell: half / 60, side, heights: (0..side * side).map(|n| height(((n % side) as i32 * (half / 60) - half) / 100, ((n / side) as i32 * (half / 60) - half) / 100) as _).collect() };
    let map = WorldFile { version: WORLD_VERSION, half_extent: half, ground, spawns: vec![[0, 20_000]], tree_ids: (0..trees.len() as u32).map(|index| shared::world::ObjId { col: 0, row: 0, index }).collect(), trees, ..Default::default() };
    let mut game = crate::game::Game::new(map, 0).unwrap();
    game.start_battle(battle, army);
    game
}

fn join(game: &mut crate::game::Game, side: &'static str) -> u32 {
    let (id, inbox) = joined(game, side);
    std::mem::forget(inbox);
    id
}

/// Joins on `side`, with what the server sends them.
fn joined(game: &mut crate::game::Game, side: &'static str) -> (u32, tokio::sync::mpsc::Receiver<crate::game::Outgoing>) {
    let (outbox, inbox) = tokio::sync::mpsc::channel(1 << 16);
    let (reply, mut response) = tokio::sync::oneshot::channel();
    game.handle(crate::game::Command::Join { outbox, reply, profile: crate::profile::Profile::from_query([("side", side)]) });
    (response.try_recv().unwrap().unwrap(), inbox)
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
    let (mut taken, mut fallen) = (false, false);
    for _ in 0..240 {
        steps(&mut game, 1.0);
        let battle = game.world.battle.as_ref().unwrap();
        taken |= battle.held != [0, 0];
        fallen |= battle.kills != [0, 0];
        if taken && fallen {
            break;
        }
    }
    let battle = game.world.battle.as_ref().unwrap();
    assert!(taken, "nobody took the point: {battle:?}");
    assert!(fallen, "nobody fell: {battle:?}");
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
fn the_bases_and_the_way_the_spitfire_takes_off_are_cleared_of_trees_for_good() {
    use shared::consts::{GROWN_CLEARED, KIND_SPITFIRE, REGROW_WHOLE_SECONDS};
    use shared::world::{ObjId, TREE_PINE, TREE_ROCK_BOULDER, Tree};
    use sim::Obj;
    // A wood over the whole field, every other tree of it scenery, and a boulder in blue's base.
    let mut trees: Vec<Tree> = (-24..=24).flat_map(|i| (-10..=10).map(move |j| (i, j))).map(|(i, j)| Tree { x: i * 1200 + 300, z: j * 1200 + 300, base: 0, height: 1500, crown: 300, kind: TREE_PINE, solid: (i + j) % 2 == 0 }).collect();
    trees.push(Tree { x: -21_700, z: 700, height: 100, crown: 100, kind: TREE_ROCK_BOULDER, solid: true, ..Default::default() });
    let boulder = trees.len() - 1;
    let place = |name: &str, x: f32, radius: f32| Place { name: name.into(), at: [x, 0.0], radius };
    let battle = Battle::new([place("blue", -200.0, 40.0), place("red", 200.0, 40.0)], vec![place("middle", 0.0, 30.0)], 10.0);
    let bases = battle.bases.clone();
    let mut game = wooded(Army { platoons: vec![], planes: 1, infantry: 0, drones: 0, ambulances: 0, helicopters: 0 }, 400, |_, _| 0, battle, trees.clone());
    let planes: Vec<[f32; 2]> = game.world.entities.all::<Vehicle>().filter(|(_, vehicle)| vehicle.kind == KIND_SPITFIRE).filter_map(|(vid, _)| super::director::flat(&game.world, vid)).collect();
    let [blue, red] = [0, 1].map(|side| planes.iter().copied().find(|&at| bases[side].holds(at)).expect("a Spitfire in each base"));
    let gone = |game: &crate::game::Game, index: usize| game.world.felled.contains(&Obj::Tree(ObjId { col: 0, row: 0, index: index as u32 }));
    let mut lane = 0;
    for (index, tree) in trees.iter().enumerate().filter(|&(index, _)| index != boulder) {
        let foot = [tree.x as f32 / 100.0, tree.z as f32 / 100.0];
        let based = bases.iter().any(|base| base.holds(foot));
        // Blue's takes off to the east and red's to the west.
        let ahead = [(blue, 1.0), (red, -1.0)].iter().any(|&(from, way)| (0.0..=200.0).contains(&((foot[0] - from[0]) * way)) && (foot[1] - from[1]).abs() <= 15.0);
        lane += u32::from(ahead && !based);
        assert_eq!(gone(&game, index), based || ahead, "the tree at {foot:?}");
    }
    assert!(lane > 0, "the lane goes on past the base");
    assert!(!gone(&game, boulder), "a rock stays");
    steps(&mut game, 0.1);
    let still = |game: &crate::game::Game, index: usize| game.world.physics.objects_near([trees[index].x as f32 / 100.0, 1.0, trees[index].z as f32 / 100.0], 0.5).iter().any(|object| matches!(object, Obj::Tree(_)));
    assert!((0..boulder).all(|index| still(&game, index) == (trees[index].solid && !gone(&game, index))));
    // It stays so, with nobody there to see it grow, and that is what someone who joins is told.
    let cleared = game.world.destroyed.len();
    game.world.tick += REGROW_WHOLE_SECONDS * TICK_RATE * 2;
    assert!(!game.world.regrowing() && game.world.regrow(&[], &[]).is_empty());
    assert!(game.world.destroyed.len() == cleared && game.world.destroyed.iter().all(|felled| felled.stage == GROWN_CLEARED));
}

#[test]
fn planes_are_sent_up_over_the_base_and_fly_for_minutes_without_meeting_the_ground() {
    use crate::game::{Seats, Vehicle};
    // No guns on the ground, so that all there is to fly into is the ground.
    let mut game = field_of(Army { platoons: vec![], planes: 2, infantry: 0, drones: 0, ambulances: 0, helicopters: 0 }, 1200);
    let of = |kind: u8| game.world.entities.all::<Vehicle>().filter(|(_, vehicle)| vehicle.kind == kind).map(|(id, _)| id).collect::<Vec<u32>>();
    let (planes, spare) = (of(shared::consts::KIND_PLANE), of(shared::consts::KIND_SPITFIRE));
    assert_eq!((planes.len(), spare.len()), (4, 2), "two a side with a pilot, and a Spitfire each for people");
    steps(&mut game, 2.0);
    let flown: Vec<u32> = planes.into_iter().filter(|&vid| !game.world.entities.of::<Seats>(vid).vacant()).collect();
    assert_eq!(flown.len(), 4);
    assert!(spare.iter().all(|&vid| game.world.entities.of::<Seats>(vid).vacant()), "nobody takes the spare ones");
    for second in 0..300 {
        steps(&mut game, 1.0);
        for &vid in &flown {
            let pose = game.world.physics.car_pose(vid).unwrap();
            assert!(!game.world.entities.dead(vid) && pose.position[1] > 8.0, "{vid} at {:?} after {second} s", pose.position);
        }
    }
}

#[test]
fn a_pilot_lets_its_bombs_go_over_the_enemys_armour_and_not_all_at_once() {
    use shared::consts::KIND_TANK;
    use shared::protocol::PROJECTILE_BOMB;
    let mut game = field_of(Army { platoons: vec![vec![KIND_TANK, KIND_TANK]], planes: 2, infantry: 0, drones: 0, ambulances: 0, helicopters: 0 }, 600);
    let mut falling = std::collections::BTreeMap::new();
    let mut fell = Vec::new();
    for _ in 0..240 * TICK_RATE {
        let now: std::collections::BTreeMap<u32, _> = game.world.in_flight().into_iter().filter(|(_, round)| round.kind == PROJECTILE_BOMB).collect();
        for (id, round) in &falling {
            let round: &crate::mechanics::for_tests::Flying = round;
            if !now.contains_key(id) {
                let near = game.world.entities.all::<Enlisted>().filter(|(vid, _)| vehicle_def(game.world.entities.of::<Vehicle>(*vid).kind).crew.shut()).filter_map(|(vid, _)| game.world.physics.car_pose(vid)).map(|pose| (pose.position[0] - round.position[0]).hypot(pose.position[2] - round.position[2])).fold(f32::MAX, f32::min);
                fell.push(near);
            }
        }
        falling = now;
        game.step();
    }
    let near = fell.iter().filter(|&&off| off < 12.0).count();
    // Four planes, for four minutes.
    assert!((8..=32).contains(&fell.len()), "{fell:?}");
    assert!(near * 3 >= fell.len() * 2, "most fall by a tank: {fell:?}");
}

/// Blue's vehicles that its bots man on the ground, with where they are.
fn blues(game: &crate::game::Game) -> Vec<(u32, [f32; 2])> {
    let mut all: Vec<(u32, [f32; 2])> = game.world.entities.all::<Enlisted>().filter(|&(vid, side)| side.0 == TEAM_BLUE && game.world.entities.of::<Vehicle>(vid).kind != shared::consts::KIND_HIMARS && !vehicle_def(game.world.entities.of::<Vehicle>(vid).kind).body.flies).map(|(vid, _)| vid).filter_map(|vid| game.world.physics.car_pose(vid).map(|pose| (vid, [pose.position[0], pose.position[2]]))).collect();
    all.sort_by_key(|&(vid, _)| vid);
    all
}

#[test]
fn a_rocket_launcher_for_people_stands_in_each_base_clear_of_the_planes_and_stays_there_as_the_front_moves() {
    use shared::consts::{KIND_HIMARS, KIND_SPITFIRE};
    let mut game = field_of(army_of(&[]), 600);
    let of = |game: &crate::game::Game, kind: u8| [0, 1].map(|side| {
        let mut all = game.world.entities.all::<Enlisted>().filter(|&(vid, team)| team.0 == SIDES[side] && game.world.entities.of::<Vehicle>(vid).kind == kind).filter_map(|(vid, _)| director::flat(&game.world, vid));
        let one = all.next().expect("one a side");
        assert!(all.next().is_none(), "and no more");
        one
    });
    let (launchers, planes) = (of(&game, KIND_HIMARS), of(&game, KIND_SPITFIRE));
    for (side, way) in [(0, 1.0), (1, -1.0)] {
        let ([x, z], [from, lane]) = (launchers[side], planes[side]);
        assert!(game.world.battle.as_ref().unwrap().bases[side].holds([x, z]));
        assert!((x - from) * way < 0.0 || (z - lane).abs() > 15.0, "{side}: in the way of the plane at {:?}: {:?}", planes[side], [x, z]);
    }
    // Blue holds the point in the middle, where the rest of what it leaves standing would be taken.
    game.world.battle.as_mut().unwrap().held = [1, 0];
    steps(&mut game, 30.0);
    for (was, is) in launchers.into_iter().zip(of(&game, KIND_HIMARS)) {
        assert!((was[0] - is[0]).hypot(was[1] - is[1]) < 1.0, "from {was:?} to {is:?}");
    }
}

/// Takes red's bots and vehicles out of the fight, so that blue does as it is told undisturbed.
fn no_enemy(game: &mut crate::game::Game) {
    let vehicles: Vec<u32> = game.world.entities.all::<Enlisted>().filter(|(_, side)| side.0 == TEAM_RED).map(|(vid, _)| vid).collect();
    for vid in vehicles {
        crate::mechanics::remove_vehicle(&mut game.world, vid);
    }
    let bots: Vec<u32> = game.world.entities.all::<Player>().filter(|(_, player)| player.team == TEAM_RED).map(|(id, _)| id).collect();
    for id in bots {
        if let Some(mut bot) = game.world.entities.get_mut::<crate::game::Bot>(id) {
            bot.aim.skill = 0.0;
        }
        let mut player = game.world.entities.of_mut::<Player>(id);
        player.surrendered = true;
    }
}

fn army_of(platoons: &[&[u8]]) -> Army {
    Army { platoons: platoons.iter().map(|kinds| kinds.to_vec()).collect(), planes: 0, infantry: 0, drones: 0, ambulances: 0, helicopters: 0 }
}

#[test]
fn platoons_stand_apart_in_the_base_and_set_out_one_after_the_other() {
    use shared::consts::{KIND_STRF, KIND_TANK};
    let mut game = field_of(army_of(&[&[KIND_TANK, KIND_STRF], &[KIND_TANK, KIND_STRF], &[KIND_TANK, KIND_STRF]]), 600);
    no_enemy(&mut game);
    let start = blues(&game);
    let far = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    for pair in start.chunks(2) {
        assert!(far(pair[0].1, pair[1].1) < 20.0, "a platoon stands together: {start:?}");
    }
    let mut left = [f32::MAX; 6];
    for half in 0..160 {
        steps(&mut game, 0.5);
        for (n, &(_, at)) in blues(&game).iter().enumerate() {
            if left[n] == f32::MAX && far(at, start[n].1) > 8.0 {
                left[n] = half as f32 / 2.0;
            }
        }
    }
    for n in [1, 2] {
        assert!(left[2 * n] - left[2 * n - 2] > 15.0, "the next platoon waits until the one before is clear: {left:?}");
        assert!((left[2 * n + 1] - left[2 * n]).abs() < 10.0, "and leaves together: {left:?}");
    }
}

#[test]
fn a_lost_vehicle_waits_at_the_rally_until_a_platoon_leaves_from_there() {
    use shared::consts::{KIND_STRF, KIND_TANK};
    let mut game = field_of(army_of(&[&[KIND_TANK, KIND_TANK, KIND_STRF]]), 600);
    no_enemy(&mut game);
    steps(&mut game, 25.0);
    let lost = blues(&game)[1].0;
    crate::mechanics::cook_off(&mut game.world, lost, None);
    assert!(game.world.entities.dead(lost));
    // Wrecked, burnt out and back whole with its crew, it stands by for the other two, who fight on.
    let mut back = 0;
    for _ in 0..150 {
        steps(&mut game, 1.0);
        let whole = !game.world.entities.dead(lost) && !game.world.entities.of::<crate::game::Seats>(lost).vacant();
        let at = game.world.physics.car_pose(lost).unwrap();
        if whole {
            back += 1;
            let battle = game.world.battle.as_ref().unwrap();
            assert!(battle.bases[0].at[0] + 60.0 > at.position[0] || battle.held[0] > 0, "it went out by itself, to {:?}", at.position);
        }
    }
    assert!(back > 20, "its crew never got back in it");
}

#[test]
fn the_last_of_a_platoon_finds_its_way_back_though_its_driver_has_lost_it() {
    use shared::consts::KIND_TANK;
    let mut game = field_of(army_of(&[&[KIND_TANK, KIND_TANK]]), 600);
    no_enemy(&mut game);
    let doing = |game: &crate::game::Game| game.director.as_ref().unwrap().platoons(0);
    steps(&mut game, 17.0);
    let start = game.world.battle.as_ref().unwrap().bases[0].clone();
    let (lost, left) = (blues(&game)[1].0, blues(&game)[0].0);
    let away = |game: &crate::game::Game| {
        let at = game.world.physics.car_pose(left).unwrap().position;
        (at[0] - start.at[0]).hypot(at[2] - start.at[1]) - start.radius
    };
    crate::mechanics::cook_off(&mut game.world, lost, None);
    steps(&mut game, 1.0);
    assert!(doing(&game).starts_with("back") && away(&game) > 40.0, "{} {}", doing(&game), away(&game));
    // As when the driver falls and another takes the wheel.
    let bots: Vec<u32> = game.world.entities.all::<crate::game::Bot>().map(|(id, _)| id).collect();
    for id in bots {
        game.world.entities.of_mut::<crate::game::Bot>(id).route.clear();
    }
    let back = (0..60).any(|_| {
        steps(&mut game, 1.0);
        !doing(&game).starts_with("back")
    });
    assert!(back && away(&game) < 30.0, "{} {}", doing(&game), away(&game));
}

#[test]
fn a_carriers_troops_ride_until_the_platoon_spreads_out_and_then_fight_on_foot() {
    use shared::consts::{KIND_STRF, KIND_TANK};
    let mut game = field_of(army_of(&[&[KIND_TANK, KIND_STRF]]), 600);
    no_enemy(&mut game);
    let (carrier, _) = blues(&game)[1];
    let troops = |game: &crate::game::Game| [2, 3].iter().filter(|&&seat| game.world.entities.of::<crate::game::Seats>(carrier).rider(seat).is_some()).count();
    steps(&mut game, 1.0);
    assert_eq!(troops(&game), 2);
    let mut out_at = None;
    for _ in 0..120 {
        steps(&mut game, 0.5);
        if troops(&game) == 0 {
            out_at = Some(game.world.physics.car_pose(carrier).unwrap().position);
            break;
        }
    }
    let at = out_at.expect("they never got out");
    assert!(at[0] > -170.0 && at[0] < -20.0, "on the way in, short of the point: {at:?}");
    steps(&mut game, 5.0);
    assert_eq!(troops(&game), 0, "and they stay out");
}

/// How the platoons of blue that spread out by the point come at it, over two minutes against an enemy
/// standing on it: the wings named, and how far round it from each other any two vehicles got, radians.
fn comes_at(game: &mut crate::game::Game) -> (String, f32) {
    let red = join(game, "red");
    let (mut wings, mut widest) = (String::new(), 0.0f32);
    for _ in 0..120 {
        game.world.entities.of_mut::<Player>(red).character.position = [0.0, sim::STANDING_Y, 0.0];
        game.world.entities.of_mut::<crate::entities::Health>(red).hp = 100;
        // Nobody gets to take it.
        game.world.battle.as_mut().unwrap().taking = [0.0; 2];
        steps(game, 1.0);
        let doing = game.director.as_ref().unwrap().platoons(0);
        wings.extend(doing.split(' ').filter(|platoon| platoon.starts_with("line") || platoon.starts_with("in")).filter_map(|platoon| platoon.chars().last()));
        let ways: Vec<[f32; 2]> = blues(game).into_iter().map(|(_, at)| at).filter(|at| (15.0..150.0).contains(&at[0].hypot(at[1]))).collect();
        for a in &ways {
            for b in &ways {
                widest = widest.max(((a[0] * b[0] + a[1] * b[1]) / (a[0].hypot(a[1]) * b[0].hypot(b[1]))).clamp(-1.0, 1.0).acos());
            }
        }
    }
    (wings, widest)
}

#[test]
fn the_second_platoon_at_a_point_goes_round_its_side() {
    use shared::consts::KIND_TANK;
    let mut game = field_of(army_of(&[&[KIND_TANK, KIND_TANK], &[KIND_TANK, KIND_TANK], &[KIND_TANK], &[KIND_TANK, KIND_TANK]]), 600);
    no_enemy(&mut game);
    let (wings, widest) = comes_at(&mut game);
    assert!(wings.contains('F') && (wings.contains('L') || wings.contains('R')), "{wings}");
    assert!(widest > 0.9, "they all came from the same side: {widest}");
}

#[test]
fn with_no_way_round_every_platoon_comes_from_the_front() {
    use shared::consts::KIND_TANK;
    // A valley along the line, between walls of rock.
    let mut game = field_with(army_of(&[&[KIND_TANK, KIND_TANK], &[KIND_TANK, KIND_TANK], &[KIND_TANK], &[KIND_TANK, KIND_TANK]]), 600, |_, z| if z.abs() > 60 { 4_000 } else { 0 });
    no_enemy(&mut game);
    let (wings, _) = comes_at(&mut game);
    assert!(wings.contains('F') && !wings.contains(['L', 'R']), "{wings}");
}

#[test]
fn one_rifleman_of_each_squad_has_a_carl_gustaf_in_every_life_and_no_crewman_has() {
    use crate::entities::{Health, Respawn};
    use shared::consts::{KIND_PBV, KIND_STRF, KIND_TANK};
    use shared::consts::PLAYER_MAX_HP;
    use shared::items::ITEM_CARL_GUSTAF;
    let mut game = field_of(Army { platoons: vec![vec![KIND_TANK, KIND_STRF], vec![KIND_PBV]], planes: 1, infantry: 5, drones: 0, ambulances: 0, helicopters: 0 }, 600);
    no_enemy(&mut game);
    let tubes = |game: &crate::game::Game| -> Vec<(String, u8)> {
        let mut all: Vec<(String, u8)> = game.world.entities.all::<Player>().filter(|(_, player)| player.team == TEAM_BLUE).filter_map(|(_, player)| Some((player.name.clone(), player.hands.hotbar.iter().find(|slot| slot.item == ITEM_CARL_GUSTAF)?.count))).collect();
        all.sort();
        all
    };
    let mut squads: Vec<(String, u8)> = [format!("{} 1 rifle", vehicle_def(KIND_STRF).name), format!("{} 1 rifle", vehicle_def(KIND_PBV).name), "Rifleman 1".into(), "Rifleman 5".into()].map(|name| (name, 3)).to_vec();
    squads.sort();
    assert_eq!(tubes(&game), squads);
    // Fired, and fallen, they come back with three more.
    let blues: Vec<u32> = game.world.entities.all::<Player>().filter(|(_, player)| player.team == TEAM_BLUE && player.hands.hotbar.iter().any(|slot| slot.item == ITEM_CARL_GUSTAF)).map(|(id, _)| id).collect();
    for &id in &blues {
        game.world.entities.of_mut::<Player>(id).hands.hotbar = Default::default();
        game.world.entities.of_mut::<Respawn>(id).delay = TICK_RATE;
        crate::mechanics::alight(&mut game.world, id);
        crate::mechanics::damage_entity(&mut game.world, id, crate::mechanics::Harm { unsparing: true, ..crate::mechanics::Harm::new(PLAYER_MAX_HP, None, 0) });
        assert_eq!(game.world.entities.of::<Health>(id).hp, 0);
    }
    steps(&mut game, 5.0);
    assert_eq!(tubes(&game), squads);
}

#[test]
fn a_battery_and_the_drone_operators_stay_far_behind_the_platoons_and_move_up_when_the_front_does() {
    use shared::consts::{KIND_AMV, KIND_TANK};
    let place = |name: &str, x: f32, radius: f32| Place { name: name.into(), at: [x, 0.0], radius };
    let battle = Battle::new([place("blue", -520.0, 60.0), place("red", 520.0, 60.0)], vec![place("near", -150.0, 30.0), place("far", 200.0, 30.0)], 10.0);
    let mut game = field_between(Army { drones: 2, ..army_of(&[&[KIND_TANK, KIND_TANK], &[KIND_AMV, KIND_AMV]]) }, 900, |_, _| 0, battle);
    no_enemy(&mut game);
    let of = |game: &crate::game::Game, kind: u8| -> Vec<[f32; 2]> { blues(game).into_iter().filter(|&(vid, _)| game.world.entities.of::<Vehicle>(vid).kind == kind).map(|(_, at)| at).collect() };
    let operators = |game: &crate::game::Game| -> Vec<[f32; 2]> { game.world.entities.all::<crate::game::Bot>().filter(|(id, bot)| bot.operator.is_some() && game.world.entities.of::<Player>(*id).team == TEAM_BLUE).filter_map(|(id, _)| crate::mechanics::position_of(&game.world, id)).map(|at| [at[0], at[2]]).collect() };
    let off = |at: &[f32; 2], x: f32| (at[0] - x).hypot(at[1]);
    for (n, point) in [-150.0, 200.0].into_iter().enumerate() {
        let mut stood = 0;
        for second in 0..90 {
            // The points fall when the test says so.
            let battle = game.world.battle.as_mut().unwrap();
            (battle.held, battle.taking) = ([n, 0], [0.0; 2]);
            steps(&mut game, 1.0);
            let stand = of(&game, KIND_AMV);
            assert!(stand.iter().all(|at| off(at, point) > 215.0), "{stand:?} after {second} s");
            let fly_from = operators(&game);
            assert!(fly_from.len() == 2 && fly_from.iter().all(|at| off(at, point) > 215.0), "{fly_from:?} after {second} s");
            stood += u32::from(stand.iter().chain(&fly_from).all(|at| off(at, point) < 290.0));
        }
        assert!(stood > 20, "they never came within reach of point {n}: {:?} {}", of(&game, KIND_AMV), game.director.as_ref().unwrap().platoons(0));
    }
}

/// Two people's tanks of either side 120 m apart on open ground with nobody else about, and blue's and red's vehicles.
fn two_tanks() -> (crate::game::Game, [u32; 2], [u32; 2]) {
    let mut game = field_of(army_of(&[]), 300);
    let people = [join(&mut game, "blue"), join(&mut game, "red")];
    let tanks = [[0.0, 60.0], [0.0, -60.0]].map(|at| crate::mechanics::park(&mut game.world, shared::consts::KIND_TANK, at, 0.0).unwrap());
    for side in [0, 1] {
        assert!(crate::mechanics::seat(&mut game.world, people[side], tanks[side], 0));
    }
    (game, people, tanks)
}

fn marked(game: &crate::game::Game, vid: u32, side: usize) -> bool {
    game.world.entities.get::<Spotted>(vid).is_some_and(|spotted| spotted.marked(side, game.world.tick))
}

#[test]
fn an_enemys_vehicle_in_the_open_is_marked_behind_ones_back_too_and_not_for_long_once_it_is_out_of_sight() {
    let (mut game, _, [blue, red]) = two_tanks();
    steps(&mut game, 0.6);
    // Both face north: red's is ahead of blue's, and blue's behind red's.
    assert!(marked(&game, red, 0) && marked(&game, blue, 1));
    assert!(!marked(&game, red, 1) && !marked(&game, blue, 0), "nobody's own are");
    // Out of sight, further off than anyone sees.
    game.world.physics.reset_car(red, [280.0, 2.0, -280.0], 0.0);
    steps(&mut game, 3.0);
    assert!(marked(&game, red, 0), "it is kept a while");
    steps(&mut game, 2.0);
    assert!(!marked(&game, red, 0) && !marked(&game, blue, 1));
}

#[test]
fn an_enemys_vehicle_behind_a_hill_is_marked_only_when_a_friend_sees_it() {
    // A ridge 12 m high across the middle, and the tanks off the lines of the ground's grid: a ray that starts on one goes through.
    let mut game = field_with(army_of(&[]), 300, |_, z| if z.abs() < 15 { 1200 } else { 0 });
    let (blue, red) = (join(&mut game, "blue"), join(&mut game, "red"));
    let tanks = [[2.3, 61.3], [2.3, -61.3]].map(|at| crate::mechanics::park(&mut game.world, shared::consts::KIND_TANK, at, 0.0).unwrap());
    assert!(crate::mechanics::seat(&mut game.world, blue, tanks[0], 0) && crate::mechanics::seat(&mut game.world, red, tanks[1], 0));
    steps(&mut game, 1.1);
    assert!(!marked(&game, tanks[1], 0), "the ridge is in the way");
    let friend = game.add_bot([60.0, -60.0], TEAM_BLUE, vec![[60.0, -60.0]]).unwrap();
    for _ in 0..TICK_RATE {
        {
            let mut bot = game.world.entities.of_mut::<crate::game::Bot>(friend);
            (bot.sight.sees, bot.sight.target) = (true, Some(red));
        }
        game.step();
    }
    assert!(marked(&game, tanks[1], 0));
}

/// A battle on open ground whose second platoon, an RG-32 alone, has orders to hold the point blue has, with a person of
/// blue's who stands at `at`. Returns the game, the person and the RG-32.
fn with_a_person_at(at: [f32; 2]) -> (crate::game::Game, u32, u32) {
    use shared::consts::KIND_RG32;
    let place = |name: &str, x: f32, radius: f32| Place { name: name.into(), at: [x, 0.0], radius };
    let mut battle = Battle::new([place("blue", -500.0, 40.0), place("red", 500.0, 40.0)], vec![place("west", -150.0, 30.0), place("east", 150.0, 30.0)], 20.0);
    battle.held = [1, 0];
    let mut game = field_between(army_of(&[&[KIND_RG32], &[KIND_RG32]]), 600, |_, _| 0, battle);
    no_enemy(&mut game);
    let vid = blues(&game).iter().map(|&(vid, _)| vid).max().unwrap();
    let person = join(&mut game, "blue");
    hold_at(&mut game, person, at, 45.0);
    (game, person, vid)
}

/// Steps `game` for `seconds` with person `id` kept at `at`, unhurt.
fn hold_at(game: &mut crate::game::Game, id: u32, [x, z]: [f32; 2], seconds: f32) {
    for _ in 0..(seconds * TICK_RATE as f32) as u32 {
        if game.world.entities.has::<crate::mechanics::Ghost>(id) {
            game.world.entities.remove::<crate::mechanics::Ghost>(id);
        }
        game.world.entities.of_mut::<Player>(id).character.position = [x, sim::STANDING_Y, z];
        game.step();
    }
}

fn led(game: &crate::game::Game) -> Vec<Option<u32>> {
    game.director.as_ref().unwrap().led(0)
}

#[test]
fn a_platoon_near_a_person_who_pushes_on_goes_with_them_and_lets_go_when_they_turn_back() {
    // In the last place the side holds nobody leads anyone.
    let (mut game, person, _) = with_a_person_at([-150.0, 0.0]);
    assert!(led(&game).iter().all(Option::is_none));
    // Out ahead of it, towards the next.
    hold_at(&mut game, person, [-90.0, 0.0], 3.0);
    assert_eq!(led(&game).iter().flatten().count(), 1, "one platoon and no more");
    let p = led(&game).iter().position(Option::is_some).unwrap();
    assert_eq!(game.director.as_ref().unwrap().bound_for(0, p).as_deref(), Some("east"));
    // They go back and stay there: it waits a while, and is let go.
    hold_at(&mut game, person, [-150.0, 0.0], 15.0);
    assert_eq!(led(&game)[p], Some(person));
    hold_at(&mut game, person, [-150.0, 0.0], 8.0);
    assert!(led(&game).iter().all(Option::is_none));
}

#[test]
fn a_places_flagpole_stands_beside_the_road_inside_its_circle_clear_of_the_parked_army_and_of_the_trees() {
    use shared::world::{Road, Tree};
    // Two roads that cross in the middle of the point, one of which runs on through both bases, and trees at the crossing.
    let mut game = field();
    let road = |points: Vec<[i32; 2]>| Road { points, width: 800, ..Default::default() };
    game.world.map.roads = vec![road(vec![[-30_000, 0], [30_000, 0]]), road(vec![[0, -30_000], [0, 30_000]])];
    game.world.map.trees = [[700, 700], [-700, 700], [700, -700], [-700, -700]].map(|[x, z]| Tree { x, z, height: 900, crown: 300, ..Default::default() }).to_vec();
    let mut battle = game.world.battle.take().unwrap();
    battle.plant(&game.world);
    assert_eq!(battle.poles.len(), 3);
    let parked: Vec<[f32; 2]> = game.world.entities.all::<Enlisted>().filter_map(|(vid, _)| director::flat(&game.world, vid)).collect();
    assert!(!parked.is_empty());
    for (place, &pole) in battle.places().zip(&battle.poles) {
        assert!(director::far(pole, place.at) < place.radius, "{} at {pole:?}", place.name);
        assert!(director::off_roads(&game.world.map, pole) > 0.0, "{} at {pole:?}", place.name);
        assert!(parked.iter().all(|&at| director::far(at, pole) > 5.0), "{} at {pole:?}", place.name);
        assert!(game.world.map.trees.iter().all(|tree| director::far([tree.x, tree.z].map(|v| v as f32 / 100.0), pole) > 6.0), "{} at {pole:?}", place.name);
    }
}

/// An army's vehicle of side `side`, emptied of its crew.
fn emptied(game: &mut crate::game::Game, side: usize) -> u32 {
    let vid = game.world.entities.all::<Enlisted>().find(|(vid, enlisted)| enlisted.0 == SIDES[side] && !game.world.entities.dead(*vid)).unwrap().0;
    let crew: Vec<u32> = game.world.entities.of::<crate::game::Seats>(vid).riders().collect();
    for bot in crew {
        crate::mechanics::alight(&mut game.world, bot);
    }
    vid
}

/// What `side` has lost of `kind`.
fn lost(game: &crate::game::Game, side: usize, kind: u8) -> u16 {
    game.world.battle.as_ref().unwrap().lost[shared::ranks::loss_of(kind).unwrap()][side]
}

#[test]
fn a_vehicle_destroyed_is_its_armys_loss_once_and_raises_whoever_of_the_enemy_did_it_in_rank() {
    use shared::consts::KIND_RG32;
    use shared::protocol::{Promoted, S_PROMOTED, S_TOLL, Toll, decode, peek_tag};
    let mut game = field();
    let (blue, mut inbox) = joined(&mut game, "blue");
    let vid = emptied(&mut game, 1);
    assert_eq!(merit_of(&game.world, blue).points, 0);
    crate::mechanics::damage_vehicle(&mut game.world, vid, u8::MAX, Some(blue));
    // It burns, and goes up a while later.
    steps(&mut game, 6.0);
    assert_eq!([lost(&game, 0, KIND_RG32), lost(&game, 1, KIND_RG32)], [0, 1]);
    let merit = merit_of(&game.world, blue);
    assert_eq!(merit.downed[shared::ranks::loss_of(KIND_RG32).unwrap()], 1);
    let rank = shared::ranks::rank_of(merit.points);
    assert!(rank > 0, "{merit:?}");
    // And they are told so.
    let (mut risen, mut toll) = (None, None);
    while let Ok(sent) = inbox.try_recv() {
        let crate::game::Outgoing::Reliable(bytes) = sent else { continue };
        match peek_tag(&bytes) {
            Some(S_PROMOTED) => risen = decode::<Promoted>(&bytes).filter(|promoted| promoted.id == blue).or(risen),
            Some(S_TOLL) => toll = decode::<Toll>(&bytes),
            _ => {}
        }
    }
    assert_eq!(risen.map(|promoted| usize::from(promoted.rank)), Some(rank));
    let toll = toll.unwrap();
    let row = toll.losses.iter().find(|loss| loss.kind == KIND_RG32).unwrap();
    assert_eq!((toll.merit, row.blue, row.red, row.yours), (merit.points, 0, 1, 1));
}

#[test]
fn a_vehicle_lost_to_nobody_and_a_soldier_who_falls_are_losses_to_no_ones_credit() {
    use shared::consts::{KIND_SOLDIER, KIND_RG32};
    let mut game = field();
    let red = join(&mut game, "red");
    let vid = emptied(&mut game, 0);
    crate::mechanics::damage_vehicle(&mut game.world, vid, u8::MAX, None);
    let fell = game.world.entities.all::<Player>().find(|(_, player)| player.team == TEAM_BLUE && player.seat.is_none()).unwrap().0;
    crate::mechanics::damage_entity(&mut game.world, fell, crate::mechanics::Harm::new(shared::consts::PLAYER_MAX_HP, None, 0));
    game.step();
    assert_eq!((lost(&game, 0, KIND_RG32), lost(&game, 0, KIND_SOLDIER)), (1, 1));
    assert_eq!((merit_of(&game.world, red).points, game.world.battle.as_ref().unwrap().kills), (0, [0, 0]));
}

#[test]
fn every_vehicle_an_army_can_have_is_counted_when_it_is_lost() {
    let game = field_of(Army { platoons: vec![KINDS.map(|(_, kind)| kind).to_vec()], planes: 1, infantry: 0, drones: 0, ambulances: 1, helicopters: 1 }, 300);
    for (vid, _) in game.world.entities.all::<Enlisted>() {
        let kind = game.world.entities.of::<crate::game::Vehicle>(vid).kind;
        assert!(shared::ranks::loss_of(kind).is_some(), "{}", vehicle_def(kind).name);
    }
}

/// A battle on open ground 1100 m from base to base, blue holding the first of two points, with a platoon of two tanks,
/// `infantry` riflemen and an ambulance a side; and blue's ambulance.
fn with_an_ambulance(infantry: usize) -> (crate::game::Game, u32) {
    let place = |name: &str, x: f32, radius: f32| Place { name: name.into(), at: [x, 0.0], radius };
    let mut battle = Battle::new([place("blue", -520.0, 60.0), place("red", 520.0, 60.0)], vec![place("near", -150.0, 30.0), place("far", 200.0, 30.0)], 20.0);
    battle.held = [1, 0];
    let mut game = field_between(Army { infantry, ambulances: 1, ..army_of(&[&[shared::consts::KIND_TANK; 2]]) }, 900, |_, _| 0, battle);
    no_enemy(&mut game);
    let vid = ambulance_of(&game, TEAM_BLUE).unwrap();
    (game, vid)
}

fn ambulance_of(game: &crate::game::Game, team: u8) -> Option<u32> {
    game.world.entities.all::<Enlisted>().find(|&(vid, side)| side.0 == team && game.world.entities.of::<Vehicle>(vid).kind == shared::consts::KIND_BV206).map(|(vid, _)| vid)
}

fn middle(game: &crate::game::Game, vid: u32) -> [f32; 2] {
    director::flat(&game.world, vid).unwrap()
}

/// Steps `game` with the front held where it is until `done`, for at most `seconds`; whether it came to that.
fn until(game: &mut crate::game::Game, seconds: u32, done: impl Fn(&crate::game::Game) -> bool) -> bool {
    let held = game.world.battle.as_ref().unwrap().held;
    (0..seconds * 4).any(|_| {
        steps(game, 0.25);
        let battle = game.world.battle.as_mut().unwrap();
        (battle.held, battle.taking) = (held, [0.0; 2]);
        done(game)
    })
}

/// Stands ambulance `vid` out at its stand behind the point its side goes for.
fn stood(game: &mut crate::game::Game, vid: u32) -> [f32; 2] {
    assert!(until(game, 150, |game| middle(game, vid)[0] > -160.0 && crate::mechanics::aid::stands(&game.world, vid)), "it stands at {:?}: {}", middle(game, vid), game.director.as_ref().unwrap().platoons(0));
    middle(game, vid)
}

/// A rifleman of blue's on foot, put at `at` with `lost` gone and `hp` left.
fn hurt_rifleman(game: &mut crate::game::Game, at: [f32; 2], lost: u8, hp: u8) -> u32 {
    let id = game.world.entities.all::<Player>().filter(|(_, player)| player.team == TEAM_BLUE && player.name.starts_with("Rifleman")).map(|(id, _)| id).min().unwrap();
    put_down(game, id, at);
    game.world.entities.get_mut::<crate::entities::Health>(id).unwrap().hp = hp;
    let taken = std::array::from_fn(|part| if part < 4 && lost & (1 << part) != 0 { shared::consts::LIMB_HP } else { 0 });
    game.world.entities.insert(id, crate::mechanics::Wounds { lost, bleeding: lost, taken });
    id
}

fn put_down(game: &mut crate::game::Game, id: u32, [x, z]: [f32; 2]) {
    game.world.entities.of_mut::<Player>(id).character.position = [x, sim::STANDING_Y, z];
}

#[test]
fn an_ambulance_stands_behind_the_front_and_goes_to_a_soldier_who_has_lost_a_leg() {
    use shared::protocol::LIMB_LEG_L;
    let (mut game, vid) = with_an_ambulance(1);
    let stand = stood(&mut game, vid);
    assert!((130.0..200.0).contains(&(200.0 - stand[0])), "{stand:?}");
    let down = [stand[0] - 110.0, stand[1] + 30.0];
    let id = hurt_rifleman(&mut game, down, LIMB_LEG_L, 60);
    assert!(until(&mut game, 10, |game| game.director.as_ref().unwrap().fetching(0) == [id]), "it sets out");
    assert!(until(&mut game, 60, |game| !crate::mechanics::aid::ails(&game.world, id)), "{id} at {:?}, the ambulance at {:?}", crate::mechanics::position_of(&game.world, id), middle(&game, vid));
    assert!(game.world.entities.alive(id));
    let at = crate::mechanics::position_of(&game.world, id).unwrap();
    assert!((at[0] - down[0]).hypot(at[2] - down[1]) < 5.0, "it was they who were fetched: {at:?}");
    // And back to where it stood.
    assert!(until(&mut game, 60, |game| director::far(middle(game, vid), stand) < 25.0), "{:?}", middle(&game, vid));
}

#[test]
fn an_ambulance_does_not_go_to_someone_with_an_enemys_tank_near() {
    use shared::protocol::LIMB_LEG_L;
    let (mut game, vid) = with_an_ambulance(1);
    let stand = stood(&mut game, vid);
    let down = [stand[0] - 110.0, stand[1]];
    // One of red's with its crew in it, 60 m from there.
    let tank = crate::mechanics::park(&mut game.world, shared::consts::KIND_TANK, [down[0] + 20.0, down[1] + 60.0], 0.0).unwrap();
    let driver = game.world.entities.all::<Player>().find(|(id, player)| player.team == TEAM_RED && game.world.entities.alive(*id)).unwrap().0;
    crate::mechanics::alight(&mut game.world, driver);
    assert!(crate::mechanics::seat(&mut game.world, driver, tank, 0));
    let id = hurt_rifleman(&mut game, down, LIMB_LEG_L, 60);
    assert!(!until(&mut game, 8, |game| !game.director.as_ref().unwrap().fetching(0).is_empty()));
    crate::mechanics::remove_vehicle(&mut game.world, tank);
    put_down(&mut game, driver, [500.0, 0.0]);
    put_down(&mut game, id, down);
    assert!(until(&mut game, 8, |game| game.director.as_ref().unwrap().fetching(0) == [id]), "once that is gone it does");
}

#[test]
fn a_badly_hurt_rifleman_walks_to_the_ambulance_and_back_to_the_fight() {
    use shared::protocol::LIMB_ARM_R;
    let (mut game, vid) = with_an_ambulance(1);
    let stand = stood(&mut game, vid);
    let id = hurt_rifleman(&mut game, [stand[0] + 70.0, stand[1] + 10.0], LIMB_ARM_R, 25);
    assert!(until(&mut game, 60, |game| !crate::mechanics::aid::ails(&game.world, id)), "at {:?}, the ambulance at {:?}", crate::mechanics::position_of(&game.world, id), middle(&game, vid));
    assert!(game.world.entities.alive(id));
    assert!(until(&mut game, 60, |game| crate::mechanics::position_of(&game.world, id).is_some_and(|at| at[0] > stand[0] + 60.0)), "and on again");
}

#[test]
fn no_bot_fires_at_an_ambulance_or_its_crew_and_those_in_it_take_no_ground() {
    use crate::game::{Bot, Seats};
    let (mut game, vid) = with_an_ambulance(2);
    let red: Vec<u32> = game.world.entities.all::<Player>().filter(|(_, player)| player.team == TEAM_RED).map(|(id, _)| id).collect();
    for id in &red {
        game.world.entities.of_mut::<Player>(*id).surrendered = false;
    }
    // A tank of red's and a rifleman look at it from 40 m off in the open, and a person of blue's sits in the back.
    let person = join(&mut game, "blue");
    game.world.entities.remove::<crate::mechanics::Ghost>(person);
    assert!(crate::mechanics::seat(&mut game.world, person, vid, 3));
    let far_off = [-520.0, -400.0];
    // It is held there: its driver would be off to the stand.
    let hold = |game: &mut crate::game::Game, foot: u32| {
        game.world.physics.set_car_dive(vid, [far_off[0], shared::consts::BV206_RIDE_HEIGHT, far_off[1]], 0.0, 0.0, 0.0);
        put_down(game, foot, [far_off[0] + 30.0, far_off[1] + 10.0]);
        game.step();
    };
    hold(&mut game, red[0]);
    let tank = crate::mechanics::park(&mut game.world, shared::consts::KIND_TANK, [far_off[0] + 40.0, far_off[1]], 0.0).unwrap();
    let foes: Vec<u32> = red.iter().copied().filter(|&id| game.world.entities.get::<Bot>(id).is_some_and(|bot| !bot.medic)).take(3).collect();
    for (&id, index) in foes[..2].iter().zip(0..) {
        crate::mechanics::alight(&mut game.world, id);
        assert!(crate::mechanics::seat(&mut game.world, id, tank, index));
        game.world.entities.get_mut::<Bot>(id).unwrap().crew = Some(crate::game::Crew { vehicle: tank, seat: index });
    }
    crate::mechanics::alight(&mut game.world, foes[2]);
    let aboard: Vec<u32> = game.world.entities.of::<Seats>(vid).riders().collect();
    assert_eq!(aboard.len(), 3);
    let place = Place { name: String::new(), at: far_off, radius: 20.0 };
    assert_eq!(count(&game.world, &place), [0, 0]);
    let after = |game: &crate::game::Game, whom: &[u32]| foes.iter().any(|&id| game.world.entities.get::<Bot>(id).and_then(|bot| bot.sight.target.filter(|_| bot.sight.sees)).is_some_and(|target| whom.contains(&target)));
    for _ in 0..8 * TICK_RATE {
        hold(&mut game, foes[2]);
        assert!(!after(&game, &aboard));
    }
    // Put out of it the medic is let be, and the person is not.
    let medic = aboard.iter().copied().find(|&id| id != person && game.world.entities.of::<Player>(id).seat.is_some_and(|seat| seat.index == 1)).unwrap();
    crate::mechanics::alight(&mut game.world, medic);
    for _ in 0..3 * TICK_RATE {
        hold(&mut game, foes[2]);
        assert!(!after(&game, &aboard));
    }
    crate::mechanics::alight(&mut game.world, person);
    assert_eq!(count(&game.world, &place), [1, 0]);
    assert!(until(&mut game, 8, |game| after(game, &[person])));
}

#[test]
fn a_person_at_the_wheel_of_an_ambulance_earns_merit_by_the_wounded_but_not_by_themselves() {
    use shared::protocol::{LIMB_ARM_L, LIMB_LEG_L};
    let (mut game, vid) = with_an_ambulance(1);
    let person = join(&mut game, "blue");
    game.world.entities.remove::<crate::mechanics::Ghost>(person);
    let driver = game.world.entities.of::<crate::game::Seats>(vid).rider(0).unwrap();
    crate::mechanics::alight(&mut game.world, driver);
    assert!(crate::mechanics::seat(&mut game.world, person, vid, 0));
    game.world.entities.get_mut::<crate::entities::Health>(person).unwrap().hp = 10;
    steps(&mut game, 12.0);
    assert_eq!(merit_of(&game.world, person).points, 0);
    let at = middle(&game, vid);
    let id = game.world.entities.all::<Player>().filter(|(_, player)| player.team == TEAM_BLUE && player.name.starts_with("Rifleman")).map(|(id, _)| id).min();
    // With a person on the side there may be no rifleman left: anyone else of it on foot will do.
    let id = id.unwrap_or(driver);
    for _ in 0..2 {
        put_down(&mut game, id, [at[0] + 5.0, at[1]]);
        game.world.entities.insert(id, crate::mechanics::Wounds { lost: LIMB_ARM_L | LIMB_LEG_L, bleeding: 0, taken: [0; 5] });
        game.world.entities.get_mut::<crate::entities::Health>(id).unwrap().hp = shared::consts::PLAYER_MAX_HP - 55;
        for _ in 0..17 * TICK_RATE {
            put_down(&mut game, id, [at[0] + 5.0, at[1]]);
            game.step();
        }
        assert!(!crate::mechanics::aid::ails(&game.world, id));
    }
    // Four limbs, and twice 55 health.
    assert_eq!(merit_of(&game.world, person).points, 5);
}

/// A battle on open ground with a Huey a side and nobody else, for the points at `points` between bases 700 m either side
/// of the middle; and blue's Huey.
fn with_a_huey(points: &[f32]) -> (crate::game::Game, u32) {
    let place = |name: &str, x: f32, radius: f32| Place { name: name.into(), at: [x, 0.0], radius };
    let battle = Battle::new([place("blue", -700.0, 60.0), place("red", 700.0, 60.0)], points.iter().map(|&x| place("point", x, 45.0)).collect(), 20.0);
    let mut game = field_between(Army { helicopters: 1, ..army_of(&[]) }, 1000, |_, _| 0, battle);
    no_enemy(&mut game);
    let vid = game.world.entities.all::<Enlisted>().find(|&(vid, side)| side.0 == TEAM_BLUE && game.world.entities.of::<Vehicle>(vid).kind == shared::consts::KIND_HUEY).unwrap().0;
    (game, vid)
}

#[test]
fn a_huey_sets_its_squad_down_by_the_next_point_and_they_take_it() {
    let (mut game, vid) = with_a_huey(&[-250.0, 200.0]);
    assert_eq!(squad_of(&game.world, TEAM_BLUE, true).len(), 4);
    let mut second = 0;
    while !squad_of(&game.world, TEAM_BLUE, true).is_empty() {
        steps(&mut game, 1.0);
        second += 1;
        assert!(second < 60 && !game.world.entities.dead(vid), "{:?} {:?}", middle(&game, vid), game.director.as_ref().unwrap().lifts(0));
    }
    assert!(director::far(middle(&game, vid), [-250.0, 0.0]) < 45.0, "{:?}", middle(&game, vid));
    assert_eq!(squad_of(&game.world, TEAM_BLUE, false).len(), 4);
    steps(&mut game, 30.0);
    assert_eq!(game.world.battle.as_ref().unwrap().held, [1, 0]);
}

#[test]
fn a_huey_then_circles_over_the_fight_with_its_gun_on_whoever_is_below_and_never_touches_the_ground() {
    let (mut game, vid) = with_a_huey(&[-250.0, 200.0]);
    let up = |game: &crate::game::Game| game.world.physics.car_pose(vid).unwrap().position[1];
    assert!(until(&mut game, 90, |game| squad_of(&game.world, TEAM_BLUE, true).is_empty() && up(game) > 30.0));
    // Someone of red's stands in the open at the point, and neither falls nor lies down.
    let foe = game.world.entities.all::<Player>().find(|(id, player)| player.team == TEAM_RED && game.world.entities.alive(*id)).unwrap().0;
    crate::mechanics::alight(&mut game.world, foe);
    let gunner = game.world.entities.of::<crate::game::Seats>(vid).rider(1).unwrap();
    let mut fired = 0;
    let (mut lowest, mut highest, mut furthest, mut right_side) = (f32::MAX, f32::MIN, 0.0f32, 0);
    for second in 0..120 {
        for _ in 0..TICK_RATE {
            {
                let mut player = game.world.entities.of_mut::<Player>(foe);
                (player.surrendered, player.character.prone) = (false, false);
            }
            game.world.entities.get_mut::<crate::entities::Health>(foe).unwrap().hp = shared::consts::PLAYER_MAX_HP;
            put_down(&mut game, foe, [-250.0, 0.0]);
            game.step();
            fired += u32::from(game.world.entities.of::<Player>(gunner).input.buttons() & shared::consts::BUTTON_FIRE != 0);
        }
        let battle = game.world.battle.as_mut().unwrap();
        (battle.held, battle.taking) = ([0, 0], [0.0; 2]);
        let pose = game.world.physics.car_pose(vid).unwrap();
        assert!(!game.world.entities.dead(vid) && pose.up_y > 0.7, "{:?} after {second} s", pose.position);
        (lowest, highest) = (lowest.min(pose.position[1]), highest.max(pose.position[1]));
        let to_foe = [-250.0 - pose.position[0], -pose.position[2]];
        furthest = furthest.max(to_foe[0].hypot(to_foe[1]));
        // The door gun is on the right.
        let right = pose.world_dir([1.0, 0.0, 0.0]);
        right_side += u32::from(to_foe[0] * right[0] + to_foe[1] * right[2] > 0.0);
    }
    assert!(lowest > 20.0 && highest < 60.0, "{lowest} to {highest}");
    assert!(furthest < 200.0 && right_side > 80, "up to {furthest} m off, with its gun on their side for {right_side} s of 120");
    assert!(fired > 100, "{fired} rounds");
}

#[test]
fn a_huey_that_is_lost_is_followed_by_another_with_a_squad_aboard() {
    let (mut game, vid) = with_a_huey(&[-250.0, 200.0]);
    assert!(until(&mut game, 90, |game| squad_of(&game.world, TEAM_BLUE, true).is_empty()));
    crate::mechanics::damage_vehicle(&mut game.world, vid, u8::MAX, None);
    assert!(until(&mut game, 60, |game| !game.world.entities.dead(vid) && director::far(middle(game, vid), [-700.0, 0.0]) < 60.0), "{:?}", middle(&game, vid));
    assert!(until(&mut game, 60, |game| squad_of(&game.world, TEAM_BLUE, true).len() == 4), "{:?}", squad_of(&game.world, TEAM_BLUE, false));
    assert!(until(&mut game, 90, |game| squad_of(&game.world, TEAM_BLUE, true).is_empty()));
    assert!(director::far(middle(&game, vid), [-250.0, 0.0]) < 45.0, "{:?}", middle(&game, vid));
}
