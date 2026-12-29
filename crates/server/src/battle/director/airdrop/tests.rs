use super::staff::ATTACK;
use super::staff::tests::{front_among, front_with, now, within};
use super::*;
use crate::battle::tests::{army_of, joined, put_down, steps};
use crate::entities::Health;
use crate::game::Outgoing;
use crate::mechanics::{damage_vehicle, for_tests};
use shared::protocol::{Notice, S_NOTICE, decode, peek_tag};
use shared::world::Tree;

/// Where whoever calls it stands: by blue's checkpoint.
const HERE: [f32; 2] = [-250.0, 120.0];

/// A tank platoon a side, with the garrisons, the officers and the pilots.
fn army() -> Army {
    army_of(&[&[KIND_TANK, KIND_TANK]])
}

/// One of blue at [`HERE`] in `game`, once the pilots are in their seats.
fn caller(game: &mut Game) -> (u32, tokio::sync::mpsc::Receiver<Outgoing>) {
    let (id, inbox) = joined(game, "blue");
    put_down(game, id, HERE);
    steps(game, 1.0);
    (id, inbox)
}

fn director(game: &Game) -> &Director {
    game.director.as_ref().unwrap()
}

/// The transport plane of `side`.
fn transport(game: &Game, side: usize) -> u32 {
    let director = director(game);
    director.units[side][director.transport(side).unwrap()].vid
}

/// Player `id` calls the drop, as a tap on their phone does. What they are told.
fn call(game: &mut Game, id: u32, inbox: &mut tokio::sync::mpsc::Receiver<Outgoing>) -> Vec<String> {
    while inbox.try_recv().is_ok() {}
    let mut director = game.director.take().unwrap();
    director.call_airdrop(game, id);
    game.director = Some(director);
    std::iter::from_fn(|| inbox.try_recv().ok()).filter_map(|sent| match sent {
        Outgoing::Reliable(bytes) if peek_tag(&bytes) == Some(S_NOTICE) => decode::<Notice>(&bytes).map(|notice| notice.text),
        _ => None,
    }).collect()
}

/// The vehicles of blue that came by parachute, and the soldiers.
fn squad(game: &Game) -> (Vec<u32>, Vec<u32>) {
    let director = director(game);
    (director.units[0].iter().filter(|unit| unit.dropped).map(|unit| unit.vid).collect(), director.posts[0].iter().filter(|post| post.dropped).filter_map(|post| post.bot).collect())
}

fn told(game: &Game, side: usize) -> u8 {
    director(game).drop_told(&game.world, side).0
}

#[test]
fn a_called_drop_brings_two_crewed_vehicles_and_four_riflemen_down_whole_near_whoever_called_it_once_a_battle() {
    let mut game = front_with(army());
    let (id, mut inbox) = caller(&mut game);
    assert_eq!(told(&game, 0), DROP_READY);
    assert!(call(&mut game, id, &mut inbox)[0].contains("has called the air drop"));
    // The bots go easy on the aeroplane and on what hangs under the canopies, but no more on what stands on the ground.
    let spared = |game: &Game, vid: u32| crate::battle::favour::favoured(&game.world, vid);
    assert!(within(&mut game, 150, |game| !squad(game).0.is_empty()) && spared(&game, transport(&game, 0)) && squad(&game).0.into_iter().all(|vid| spared(&game, vid)));
    assert!(within(&mut game, 60, |game| matches!(director(game).drops[0], State::Holds { .. })), "{:?}", director(&game).drops[0]);
    // The riflemen are down a little after their vehicles.
    steps(&mut game, 15.0);
    let (vehicles, soldiers) = squad(&game);
    assert_eq!((vehicles.len(), soldiers.len()), (2, 8));
    for vid in vehicles {
        assert!(!spared(&game, vid));
        let (pose, health) = (game.world.physics.car_pose(vid).unwrap(), *game.world.entities.of::<Health>(vid));
        let off = far([pose.position[0], pose.position[2]], HERE);
        assert!(health.hp == health.max && pose.up_y > 0.95 && (OFF_PEOPLE - 5.0..90.0).contains(&off), "{off} m off with {health:?}: {pose:?}");
        assert_eq!(game.world.entities.of::<Seats>(vid).riders().count(), 2, "its driver and its gunner");
    }
    for soldier in soldiers {
        let hp = *game.world.entities.of::<Health>(soldier);
        assert!(hp.hp == hp.max && far(flat(&game.world, soldier).unwrap(), HERE) < 90.0 && position_of(&game.world, soldier).unwrap()[1] < 3.0);
    }
    assert!(call(&mut game, id, &mut inbox)[0].contains("yours has been used"));
    assert_eq!([told(&game, 0), told(&game, 1)], [DROP_SPENT, DROP_READY], "red has its own");
}

#[test]
fn a_drop_with_no_open_ground_near_is_refused_and_not_used_up() {
    let n = 45;
    let trees = (-n..=n).flat_map(|i| (-n..=n).map(move |j| Tree { x: (HERE[0] + i as f32 * 8.0) as i32 * 100, z: (HERE[1] + j as f32 * 8.0) as i32 * 100, height: 1_200, crown: 300, ..Default::default() })).collect();
    let mut game = front_among(army(), trees);
    let (id, mut inbox) = caller(&mut game);
    assert!(call(&mut game, id, &mut inbox)[0].contains("no open ground"));
    assert_eq!(told(&game, 0), DROP_READY);
}

#[test]
fn a_transport_shot_down_after_the_call_takes_the_drop_and_those_still_in_its_hold_with_it() {
    for dropping in [false, true] {
        let mut game = front_with(army());
        let (id, mut inbox) = caller(&mut game);
        call(&mut game, id, &mut inbox);
        let vid = transport(&game, 0);
        assert!(within(&mut game, 150, |game| if dropping { matches!(director(game).drops[0], State::Drops(..)) } else { game.world.physics.car_pose(vid).unwrap().position[1] > 40.0 }));
        let (vehicles, soldiers) = squad(&game);
        assert_eq!((vehicles.len(), soldiers.len()), if dropping { (2, 8) } else { (0, 4) });
        for _ in 0..4 {
            damage_vehicle(&mut game.world, vid, 255, None);
        }
        steps(&mut game, 1.0);
        assert_eq!(told(&game, 0), DROP_SPENT);
        assert!(vehicles.iter().all(|&vid| game.world.physics.car_pose(vid).is_none()));
        // The crews in the hold are gone, while the riflemen on the flight deck have jumped.
        assert_eq!(soldiers.iter().filter(|&&id| game.world.entities.alive(id)).count(), 4);
        steps(&mut game, 30.0);
        assert!(call(&mut game, id, &mut inbox)[0].contains("yours has been used"));
    }
}

#[test]
fn a_person_rides_along_but_never_at_the_stick_and_jumps_off_the_ramp() {
    let mut game = front_with(army());
    let (id, mut inbox) = caller(&mut game);
    let (vid, seat_of) = (transport(&game, 0), |game: &Game, id| game.world.entities.of::<Player>(id).seat);
    let door = game.world.physics.car_pose(vid).unwrap().world_point(shared::consts::CARGO_PLANE_EXIT);
    put_down(&mut game, id, [door[0], door[2]]);
    for_tests::board(&mut game.world, id);
    assert_eq!(seat_of(&game, id).map(|seat| (seat.vehicle, seat.index)), Some((vid, 1)));
    call(&mut game, id, &mut inbox);
    assert!(within(&mut game, 90, |game| game.world.physics.car_pose(vid).unwrap().position[1] > 60.0));
    assert_ne!(seat_of(&game, id).unwrap().index, DRIVER);
    crate::mechanics::alight(&mut game.world, id);
    let (pose, at) = (game.world.physics.car_pose(vid).unwrap(), game.world.entities.of::<Player>(id).character.position);
    assert!(vec3::distance(pose.world_point(shared::consts::CARGO_PLANE_JUMP), at) < 0.1);
}

#[test]
fn the_staff_of_a_side_with_no_people_calls_its_own_drop_to_an_attack_and_never_that_of_a_side_with_people() {
    let mut game = front_with(army());
    caller(&mut game);
    game.director.as_mut().unwrap().fought = STAFF_CALLS * TICK_RATE;
    for side in [0, 1] {
        now(&mut game, side, ATTACK);
    }
    assert!(within(&mut game, 100, |game| told(game, 1) == DROP_COMING), "{:?}", director(&game).operations(1));
    let State::Comes(called) = director(&game).drops[1] else { panic!("{:?}", director(&game).drops[1]) };
    // Behind blue's checkpoint at -250, as red sees it.
    assert!(called.zone.middle()[0] > -230.0 && far(called.zone.middle(), HERE) < 500.0, "{called:?}");
    assert_eq!(told(&game, 0), DROP_READY);
}
