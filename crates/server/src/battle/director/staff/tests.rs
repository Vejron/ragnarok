use super::*;
use crate::battle::tests::{army_of, joined, no_enemy, put_down, steps};
use crate::game::Outgoing;
use crate::mechanics::{Harm, damage_entity, damage_vehicle};
use lift::Lift;
use shared::airfield::{Field, HEART};
use shared::consts::{KIND_COMMANDER, KIND_DRONE, PLAYER_MAX_HP};
use shared::protocol::{ALARM_ATTACK, ALARM_BOMBERS, Earned, NOTICE_ALARM, NOTICE_ORDER, Notice, ORDER_ATTACK, PROJECTILE_AMV_BOMB, S_EARNED, S_FRONT, S_NOTICE, WEAPON_RIFLE, decode, peek_tag};
use shared::ranks::OFFICERS;
use shared::world::{Airfield, WORLD_VERSION, WorldFile};
use tokio::sync::mpsc::Receiver;

/// The numbers of the two checkpoints of [`front`] in [`Battle::places`], blue's and red's.
const POSTS: [usize; 2] = [1, 2];

/// A front on flat ground 3 km across: an airfield at each end, 1400 m apart, and a checkpoint before each, "blue post" and "red post". Each side has these
/// `platoons` at its airfield and a helicopter. No side starts anything of itself, but what [`now`] says it is time for.
fn front(platoons: &[&[u8]]) -> Game {
    front_with(Army { helicopters: 1, ..army_of(platoons) })
}

/// The same with this `army` a side.
pub fn front_with(army: Army) -> Game {
    front_among(army, Vec::new())
}

/// The same with these `trees` in the country.
pub fn front_among(army: Army, trees: Vec<shared::world::Tree>) -> Game {
    let airfields = vec![Airfield { at: [-70_000, 0], yaw: 0, base: 0 }, Airfield { at: [70_000, 0], yaw: 3_142, base: 0 }];
    let base = |name: &str, n: usize| Place { name: name.into(), at: Field::of(&airfields[n]).world(HEART), radius: 88.0 };
    let post = |name: &str, x: f32| vec![Place { name: name.into(), at: [x, 0.0], radius: 45.0 }];
    let battle = Battle::front_between([base("blue field", 0), base("red field", 1)], [post("blue post", -250.0), post("red post", 250.0)], 40.0);
    let mut game = Game::new(WorldFile { version: WORLD_VERSION, half_extent: 150_000, spawns: vec![[0, 20_000]], airfields, trees, ..Default::default() }, 0).unwrap();
    game.start_battle(battle, army);
    for side in [0, 1] {
        desk(&mut game, side).due = [u32::MAX; 4];
    }
    game
}

fn desk(game: &mut Game, side: usize) -> &mut Desk {
    game.director.as_mut().unwrap().desk(side).unwrap()
}

/// It is time for `side`'s next attack, shelling, drone team or raid.
pub fn now(game: &mut Game, side: usize, what: usize) {
    desk(game, side).due[what] = 0;
}

/// What `side` has going, and how far that has come.
fn going(game: &Game, side: usize) -> Vec<(Kind, Phase)> {
    game.director.as_ref().unwrap().front.as_ref().unwrap().desks[side].operations.iter().map(|operation| (operation.kind, operation.phase)).collect()
}

fn battle(game: &Game) -> &Battle {
    game.world.battle.as_ref().unwrap()
}

/// Steps `game` until `done`, for at most `seconds`; whether it came to that.
pub fn within(game: &mut Game, seconds: u32, done: impl Fn(&Game) -> bool) -> bool {
    (0..seconds * 4).any(|_| {
        steps(game, 0.25);
        done(game)
    })
}

/// The bots of `side` who are alive, and where each is.
fn bots(game: &Game, side: usize) -> Vec<(u32, [f32; 2])> {
    let world = &game.world;
    let theirs = |&(id, player): &(u32, &Player)| player.team == SIDES[side] && world.entities.has::<Bot>(id) && world.entities.alive(id);
    world.entities.all::<Player>().filter(theirs).filter_map(|(id, _)| Some((id, flat(world, id)?))).collect()
}

/// Those of them in place `n`.
fn there(game: &Game, side: usize, n: usize) -> Vec<u32> {
    bots(game, side).into_iter().filter(|&(_, at)| battle(game).place(n).holds(at)).map(|(id, _)| id).collect()
}

/// Kills everyone `side` has at place `n`, and wrecks their vehicles.
fn wiped_out(game: &mut Game, side: usize, n: usize) {
    let place = battle(game).place(n).clone();
    let vehicles: Vec<u32> = game.world.entities.all::<Enlisted>().filter(|(_, enlisted)| enlisted.0 == SIDES[side]).map(|(vid, _)| vid).filter(|&vid| flat(&game.world, vid).is_some_and(|at| place.holds(at))).collect();
    for vid in vehicles {
        damage_vehicle(&mut game.world, vid, u8::MAX, None);
    }
    for id in there(game, side, n) {
        damage_entity(&mut game.world, id, Harm::new(PLAYER_MAX_HP, None, WEAPON_RIFLE));
    }
}

/// What the one with this `inbox` has been told since the last time: what was called out to them, what they earned, and how the front stands.
#[derive(Default)]
struct Heard {
    notices: Vec<(u8, String)>,
    earned: Vec<(u16, String)>,
    front: Option<shared::protocol::Front>,
}

fn heard(inbox: &mut Receiver<Outgoing>) -> Heard {
    let mut heard = Heard::default();
    while let Ok(sent) = inbox.try_recv() {
        let Outgoing::Reliable(bytes) = sent else { continue };
        match peek_tag(&bytes) {
            Some(S_NOTICE) => heard.notices.extend(decode::<Notice>(&bytes).map(|notice| (notice.kind, notice.text))),
            Some(S_EARNED) => heard.earned.extend(decode::<Earned>(&bytes).map(|earned| (earned.merit, earned.what))),
            Some(S_FRONT) => heard.front = decode(&bytes),
            _ => {}
        }
    }
    heard
}

#[test]
fn people_come_on_at_their_airfield_out_of_the_way_of_its_planes_and_not_in_its_flagpole() {
    let mut game = front(&[]);
    let (id, _inbox) = joined(&mut game, "red");
    let (spawn, battle) = (game.world.entities.of::<Player>(id).spawns[0].map(|v| v as f32 / 100.0), battle(&game));
    let pole = battle.poles[battle.poles.len() - 1];
    assert!(battle.bases[1].holds(spawn) && far(spawn, pole) > 1.0, "at {spawn:?}, and the pole at {pole:?}");
    assert!(!game.world.map.airfields.iter().any(|airfield| Field::of(airfield).rolled_on(spawn, 1.0)), "at {spawn:?}");
}

#[test]
fn everyone_is_shown_who_is_an_officer() {
    let game = front(&[]);
    let mut officers: Vec<u32> = game.world.entities.all::<Commander>().map(|(id, _)| id).collect();
    let mut shown: Vec<u32> = game.replicated().into_iter().filter(|(_, shown)| shown.public().kind.is_some_and(|kind| kind.kind == KIND_COMMANDER)).map(|(id, _)| id).collect();
    officers.sort_unstable();
    shown.sort_unstable();
    // The general, the colonel and a major at the only checkpoint, of both sides.
    assert_eq!((shown.len(), shown), (6, officers));
}

#[test]
fn one_ambulance_goes_along_on_an_attack_and_the_other_to_a_checkpoint_where_someone_has_passed_out() {
    let mut game = front_with(Army { ambulances: 2, ..army_of(&[&[KIND_RG32; 2]]) });
    no_enemy(&mut game);
    steps(&mut game, 1.0);
    let vids: Vec<u32> = game.director.as_ref().unwrap().units[0].iter().filter(|unit| unit.kind == KIND_BV206).map(|unit| unit.vid).collect();
    let at = |game: &Game, n: usize| flat(&game.world, vids[n]).unwrap();
    let home = at(&game, 1);
    now(&mut game, 0, ATTACK);
    assert!(within(&mut game, 60, |game| going(game, 0) == [(Kind::Attack, Phase::UnderWay)]));
    let whom = there(&game, 0, POSTS[0]).into_iter().find(|&id| game.world.entities.of::<Player>(id).seat.is_none()).unwrap();
    game.world.entities.get_mut::<crate::entities::Health>(whom).unwrap().hp = 40;
    crate::mechanics::faint::for_tests::knock_out(&mut game.world, whom, 180);
    assert!(within(&mut game, 180, |game| !crate::mechanics::aid::ails(&game.world, whom)), "they are at {:?} and {:?}", at(&game, 0), at(&game, 1));
    assert!(far(at(&game, 1), battle(&game).place(POSTS[0]).at) < 60.0, "it was the other that came: {:?}", at(&game, 1));
    assert!(within(&mut game, 180, |game| at(game, 0)[0] > 0.0), "the first goes past it, for the enemy's: {:?}", at(&game, 0));
    assert!(within(&mut game, 180, |game| far(at(game, 1), home) < 20.0), "with nobody else to see to it parks where it started: {:?}", at(&game, 1));
}

#[test]
fn a_crew_left_far_from_their_vehicle_at_the_airfield_are_in_it_again_once_nobody_is_near_enough_to_see_them_go() {
    let mut game = front(&[&[KIND_RG32]]);
    no_enemy(&mut game);
    let (person, _inbox) = joined(&mut game, "blue");
    steps(&mut game, 1.0);
    let vid = game.director.as_ref().unwrap().units[0][0].vid;
    let aboard = |game: &Game| game.world.entities.of::<Seats>(vid).riders().collect::<Vec<u32>>();
    let crew = aboard(&game);
    for &id in &crew {
        alight(&mut game.world, id);
        put_down(&mut game, id, [0.0, 500.0]);
    }
    put_down(&mut game, person, [150.0, 500.0]);
    assert!(!within(&mut game, 5, |game| !aboard(game).is_empty()), "someone stands by and watches");
    put_down(&mut game, person, [600.0, 500.0]);
    assert!(within(&mut game, 2, |game| aboard(game) == crew), "{crew:?}: {:?}", aboard(&game));
}

#[test]
fn an_attack_is_called_out_to_its_own_side_alone_and_waits_for_whoever_wants_to_come() {
    let mut game = front(&[&[KIND_RG32; 2]]);
    let [(_, mut ours), (_, mut theirs)] = ["blue", "red"].map(|side| joined(&mut game, side));
    steps(&mut game, 1.0);
    heard(&mut ours);
    heard(&mut theirs);
    now(&mut game, 0, ATTACK);
    steps(&mut game, 1.0);
    let told = heard(&mut ours);
    assert_eq!(told.notices, [(NOTICE_ORDER, "Attack on red post: climb aboard at blue field".to_owned())]);
    let orders = told.front.unwrap().orders;
    assert_eq!(orders.iter().map(|order| (order.kind, usize::from(order.place))).collect::<Vec<_>>(), [(ORDER_ATTACK, POSTS[1])]);
    assert!((1..=GATHERS as u8).contains(&orders[0].left), "it says when: {}", orders[0].left);
    let told = heard(&mut theirs);
    assert!(told.notices.is_empty() && told.front.unwrap().orders.is_empty(), "the enemy hears nothing of it");
    let gone = |game: &Game| {
        let director = game.director.as_ref().unwrap();
        director.platoons[0][0].units.iter().filter(|&&u| flat(&game.world, director.units[0][u].vid).is_some_and(|at| at[0] > -500.0)).count()
    };
    steps(&mut game, GATHERS as f32 - 3.0);
    assert_eq!((going(&game, 0), gone(&game)), (vec![(Kind::Attack, Phase::Gathers)], 0));
    assert!(within(&mut game, 45, |game| gone(game) == 2), "and then it sets out: {}", game.director.as_ref().unwrap().platoons(0));
}

#[test]
fn those_who_hold_a_checkpoint_are_warned_once_one_of_them_sees_an_attack_come() {
    let mut game = front(&[]);
    let [(_, mut ours), (_, mut theirs)] = ["blue", "red"].map(|side| joined(&mut game, side));
    steps(&mut game, 1.0);
    let place = battle(&game).place(POSTS[1]).clone();
    for (n, id) in there(&game, 0, POSTS[0]).into_iter().filter(|&id| game.world.entities.of::<Player>(id).seat.is_none()).take(REAL).collect::<Vec<_>>().into_iter().enumerate() {
        put_down(&mut game, id, [place.at[0] - place.radius - 60.0, 6.0 * n as f32]);
    }
    assert!(within(&mut game, 8, |game| !game.director.as_ref().unwrap().front.as_ref().unwrap().desks[1].attacked.is_empty()));
    steps(&mut game, 1.0);
    let told = heard(&mut theirs);
    assert_eq!(told.notices, [(NOTICE_ALARM, "red post is under attack".to_owned())]);
    assert_eq!(told.front.unwrap().places[POSTS[1]].alarm, ALARM_ATTACK);
    let told = heard(&mut ours);
    assert!(told.notices.is_empty() && told.front.unwrap().places.iter().all(|place| place.alarm == 0), "those who attack are not told that they are seen");
}

#[test]
fn a_raid_on_an_airfield_is_an_alarm_there_once_the_bombers_are_in_the_air() {
    let mut game = front(&[]);
    let [(_, mut ours), (_, mut theirs)] = ["blue", "red"].map(|side| joined(&mut game, side));
    steps(&mut game, 1.0);
    // Every third raid from the second on is on the airfield.
    desk(&mut game, 0).raids = 1;
    now(&mut game, 0, RAID);
    steps(&mut game, 1.0);
    assert_eq!(heard(&mut ours).notices, [(NOTICE_ORDER, "Our bombers take off for red field".to_owned())]);
    let told = heard(&mut theirs);
    assert!(told.notices.is_empty() && told.front.unwrap().places.iter().all(|place| place.alarm == 0), "they still stand at their own");
    let up = |game: &Game| {
        let director = game.director.as_ref().unwrap();
        (0..director.units[0].len()).filter(|&u| director.units[0][u].kind == KIND_PE2 && director.pilot(&game.world, 0, u).is_some_and(|(_, mission)| mission.stage == Stage::Flies)).count()
    };
    assert!(within(&mut game, 120, |game| up(game) > 0));
    steps(&mut game, 1.0);
    let told = heard(&mut theirs);
    assert_eq!(told.notices, [(NOTICE_ALARM, "Bombers are on their way to red field: take cover".to_owned())]);
    assert_eq!(told.front.unwrap().places.last().unwrap().alarm, ALARM_BOMBERS);
}

#[test]
fn whoever_kills_the_general_earns_more_and_stops_the_attacks_of_that_side_for_a_while() {
    let mut game = front(&[&[KIND_RG32; 2]]);
    let (red, mut inbox) = joined(&mut game, "red");
    steps(&mut game, 1.0);
    let general = game.world.entities.all::<Commander>().find(|&(id, grade)| grade.0 == GENERAL && game.world.entities.of::<Player>(id).team == SIDES[0]).unwrap().0;
    damage_entity(&mut game.world, general, Harm::new(PLAYER_MAX_HP, Some(red), WEAPON_RIFLE));
    steps(&mut game, 1.0);
    let told = heard(&mut inbox);
    assert!(told.earned.iter().any(|(merit, _)| *merit >= OFFICERS[GENERAL].1), "{:?}", told.earned);
    assert!(told.notices.contains(&(NOTICE_SAY, "The general of Blue has fallen, and the colonel takes over".to_owned())), "{:?}", told.notices);
    now(&mut game, 0, ATTACK);
    steps(&mut game, 30.0);
    assert!(going(&game, 0).is_empty());
    assert!(!game.world.entities.alive(general), "and nobody takes the general's place");
    desk(&mut game, 0).leaderless = 1;
    steps(&mut game, 1.0);
    assert_eq!(going(&game, 0), [(Kind::Attack, Phase::Gathers)]);
}

#[test]
fn a_checkpoint_that_is_lost_is_won_back_by_a_platoon_from_the_airfield() {
    let mut game = front(&[&[KIND_RG32; 2]]);
    steps(&mut game, 1.0);
    wiped_out(&mut game, 0, POSTS[0]);
    let lost = game.world.battle.as_mut().unwrap();
    (lost.sectors[POSTS[0]].owner, lost.held) = (1, [0, 2]);
    steps(&mut game, 1.0);
    let when = &mut desk(&mut game, 0).lost;
    assert_eq!(when.iter().map(|&(n, _)| n).collect::<Vec<_>>(), [POSTS[0]]);
    when[0].1 = 0;
    steps(&mut game, 1.0);
    assert_eq!(going(&game, 0), [(Kind::Counter, Phase::Gathers)]);
    assert!(within(&mut game, 120, |game| battle(game).holder(POSTS[0]) == Some(0)), "{}", game.director.as_ref().unwrap().platoons(0));
    steps(&mut game, 1.0);
    assert_eq!(going(&game, 0), [(Kind::Counter, Phase::There)], "and they hold it until its garrison is back");
}

#[test]
fn those_who_fall_at_a_checkpoint_come_back_at_the_airfield_and_drive_out_to_it_again() {
    let mut game = front(&[]);
    steps(&mut game, 1.0);
    // But for an officer, who does not come back.
    let garrison: Vec<u32> = there(&game, 0, POSTS[0]).into_iter().filter(|&id| !game.world.entities.has::<Commander>(id)).collect();
    wiped_out(&mut game, 0, POSTS[0]);
    steps(&mut game, 1.0);
    assert!(there(&game, 0, POSTS[0]).is_empty());
    let back = |game: &Game| bots(game, 0).into_iter().filter(|(id, _)| garrison.contains(id)).map(|(_, at)| at).collect::<Vec<_>>();
    assert!(within(&mut game, 40, |game| back(game).len() == garrison.len()));
    assert!(back(&game).into_iter().all(|at| at[0] < -500.0), "at the airfield: {:?}", back(&game));
    assert!(within(&mut game, 150, |game| there(game, 0, POSTS[0]).len() * 2 > garrison.len()), "{} of {}", there(&game, 0, POSTS[0]).len(), garrison.len());
}

#[test]
fn a_team_with_drones_is_set_down_within_reach_of_a_checkpoint_harries_it_and_is_fetched_home() {
    let mut game = front(&[]);
    no_enemy(&mut game);
    // But for some on foot there, who cannot reach it.
    for id in there(&game, 1, POSTS[1]) {
        game.world.entities.of_mut::<Player>(id).surrendered = false;
    }
    let u = game.director.as_ref().unwrap().units[0].iter().position(|unit| unit.lift.is_some()).unwrap();
    let vid = game.director.as_ref().unwrap().units[0][u].vid;
    let about = |game: &Game| game.director.as_ref().unwrap().units[0][u].lift.unwrap();
    let aboard = |game: &Game| game.world.entities.of::<Seats>(vid).riders().count();
    let all = aboard(&game);
    now(&mut game, 0, TEAM);
    assert!(within(&mut game, 90, |game| matches!(about(game), Lift::Waits { .. })), "{:?}", about(&game));
    let off = far(flat(&game.world, vid).unwrap(), battle(&game).place(POSTS[1]).at);
    assert!((150.0..450.0).contains(&off) && aboard(&game) == 2, "{off} m from it, with {} aboard", aboard(&game));
    assert!(within(&mut game, 60, |game| game.world.entities.all::<Vehicle>().any(|(id, vehicle)| vehicle.kind == KIND_DRONE && flat(&game.world, id).is_some_and(|at| far(at, battle(game).place(POSTS[1]).at) < 120.0))), "a drone comes to it");
    if let Some(Lift::Waits { left, .. }) = &mut game.director.as_mut().unwrap().units[0][u].lift {
        *left = 0;
    }
    assert!(within(&mut game, 90, |game| matches!(about(game), Lift::Returns)), "{:?}", about(&game));
    assert!(aboard(&game) > 2, "with those of the team who live: {} of {all}", aboard(&game));
    assert!(within(&mut game, 90, |game| about(game) == Lift::Boards) && !game.world.entities.dead(vid));
}

#[test]
fn mortars_drive_out_with_a_guard_and_shell_a_checkpoint_though_nobody_there_is_seen() {
    let mut game = front(&[&[KIND_RG32; 2], &[KIND_AMV; 2]]);
    let (_, mut inbox) = joined(&mut game, "blue");
    no_enemy(&mut game);
    now(&mut game, 0, SHELLING);
    steps(&mut game, 1.0);
    assert_eq!(game.director.as_ref().unwrap().operations(0).iter().map(|(kind, place, _, parts)| (kind.as_str(), *place, *parts)).collect::<Vec<_>>(), [("Shelling", POSTS[1], [2, 0])]);
    let place = battle(&game).place(POSTS[1]).clone();
    // One of their bombs on its way down over it.
    let comes_down = |game: &Game| game.world.in_flight().into_iter().any(|(_, round)| round.kind == PROJECTILE_AMV_BOMB && round.velocity[1] < -40.0 && far([round.position[0], round.position[2]], place.at) < place.radius);
    assert!(within(&mut game, 120, comes_down), "{}", game.director.as_ref().unwrap().platoons(0));
    assert!(heard(&mut inbox).notices.contains(&(NOTICE_ORDER, "Our mortars open fire on red post".to_owned())));
}

#[test]
fn two_platoons_sent_to_the_same_checkpoint_come_at_it_by_different_ways() {
    let mut game = front(&[&[KIND_RG32; 2], &[KIND_RG32; 2]]);
    let (now, mut director) = (battle(&game).clone(), game.director.take().unwrap());
    let to = now.place(POSTS[1]).at;
    for _ in 0..5 {
        director.find_ways(&mut game.world, &now, 0, &[0, 1], POSTS[1]);
        for _ in 0..2_000 {
            director.look_over(&mut game.world);
        }
        // Where each of them is some way from it.
        let [a, b] = [0, 1].map(|p| director.platoons[0][p].track.points().min_by(|&a, &b| (far(a, to) - 250.0).abs().total_cmp(&(far(b, to) - 250.0).abs())).unwrap());
        assert!(far(a, b) > ELSEWHERE / 2.0, "{a:?} and {b:?}");
    }
}

#[test]
fn every_vehicle_of_a_garrison_keeps_its_gunner_aboard_while_its_riders_stand_about() {
    use crate::game::Seats;
    let mut game = front(&[&[KIND_RG32]]);
    steps(&mut game, 10.0);
    let world = &game.world;
    let director = game.director.as_ref().unwrap();
    let units: Vec<&Unit> = director.platoons.iter().zip(&director.units).flat_map(|(platoons, units)| platoons.iter().filter(|platoon| platoon.garrison).flat_map(|platoon| &platoon.units).map(|&u| &units[u])).collect();
    assert!(units.iter().any(|unit| unit.kind == KIND_RG32));
    for unit in units {
        let seats = world.entities.of::<Seats>(unit.vid);
        let sat: Vec<usize> = (0..seats.len()).filter(|&index| seats.rider(index).is_some()).collect();
        let mut crew = vec![DRIVER, gunner_seat(unit.kind).unwrap()];
        crew.sort();
        assert_eq!(sat, crew, "a {}", vehicle_def(unit.kind).name);
    }
}
