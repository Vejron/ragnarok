use super::*;
use crate::entities::Health;
use crate::game::{Command, Game};
use shared::protocol::{ClientHands, HANDS_FULL_LEFT, HANDS_FULL_RIGHT, HANDS_GRIP_LEFT, HANDS_GRIP_RIGHT, HANDS_REACH_LEFT, HANDS_REACH_RIGHT, InputFrame, KIND_JEEP, KIND_MISSILE, KIND_TANK, KIND_TITAN, PROJECTILE_CANNON_AP, PROJECTILE_ROTARY};
use shared::quant::to_cm_i16;
use shared::world::{WORLD_VERSION, WorldFile};
use sim::Character;
use tokio::sync::{mpsc, oneshot};

fn game() -> Game {
    let map = WorldFile { version: WORLD_VERSION, half_extent: 40_000, spawns: vec![[30_000, 30_000]], ..Default::default() };
    
    Game::new(map, 0).unwrap()
}

fn join(game: &mut Game) -> u32 {
    let (outbox, _inbox) = mpsc::channel(4096);
    let (reply, mut response) = oneshot::channel();
    game.handle(Command::Join { outbox, reply, profile: Default::default() });
    response.try_recv().unwrap().unwrap()
}

/// A Titan standing at the origin, facing -Z, settled on its legs.
fn titan(game: &mut Game) -> u32 {
    let vid = crate::mechanics::vehicles::add_vehicle(&mut game.world, KIND_TITAN, [0.0, TITAN_LEG_LENGTH + TITAN_HALF_EXTENTS[1], 0.0], 0.0);
    for _ in 0..300 {
        game.step();
    }
    vid
}

/// Stands soldier `id` on the ground at `[x, z]`.
fn stand(game: &mut Game, id: u32, [x, z]: [f32; 2]) {
    game.world.entities.of_mut::<Player>(id).character = Character { position: [x, STAND_CENTRE, z], grounded: true, ..Default::default() };
}

/// `world`, a point in the world, in Titan `vid`'s hull frame, as a pilot sends it.
fn in_hull(game: &Game, vid: u32, world: [f32; 3]) -> [i16; 3] {
    let pose = game.world.physics.car_pose(vid).unwrap();
    pose.local_dir(vec3::sub(world, pose.position)).map(to_cm_i16)
}

/// One tick with `pilot` holding `buttons` and asking for its right fist at `right` (world), `closed` or not.
fn tick(game: &mut Game, vid: u32, pilot: u32, seq: &mut u32, buttons: u32, right: Option<[f32; 3]>, closed: bool) {
    tick_hand(game, vid, pilot, seq, buttons, 1, right, closed);
}

/// One tick with `pilot` holding `buttons` and asking for fist `hand` (0 the left, 1 the right) at `at`
/// (world), `closed` or not; the other hangs.
#[allow(clippy::too_many_arguments)]
fn tick_hand(game: &mut Game, vid: u32, pilot: u32, seq: &mut u32, buttons: u32, hand: usize, at: Option<[f32; 3]>, closed: bool) {
    *seq += 1;
    game.handle(Command::Input(pilot, 0, vec![InputFrame { seq: *seq, strafe: 0, forward: 0, yaw: 0, buttons, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
    let [x, y, z] = at.map_or([0; 3], |point| in_hull(game, vid, point));
    let (reach, grip) = [(HANDS_REACH_LEFT, HANDS_GRIP_LEFT), (HANDS_REACH_RIGHT, HANDS_GRIP_RIGHT)][hand];
    let flags = if at.is_some() { reach } else { 0 } | if closed { grip } else { 0 };
    let mut hands = ClientHands { tag: shared::protocol::C_HANDS, lx: 0, ly: 0, lz: 0, rx: 0, ry: 0, rz: 0, flags };
    if hand == 0 {
        (hands.lx, hands.ly, hands.lz) = (x, y, z);
    } else {
        (hands.rx, hands.ry, hands.rz) = (x, y, z);
    }
    game.handle(Command::Hands(pilot, hands));
    game.step();
}

fn hp(game: &Game, id: u32) -> u8 {
    game.world.entities.of::<Health>(id).hp
}

/// A game with a piloted Titan crouched at the origin: the Titan, its pilot and the pilot's input count.
fn crouched() -> (Game, u32, u32, u32) {
    let mut game = game();
    let pilot = join(&mut game);
    let vid = titan(&mut game);
    assert!(crate::mechanics::seat(&mut game.world, pilot, vid, 0));
    let mut seq = 0;
    for _ in 0..300 {
        tick(&mut game, vid, pilot, &mut seq, BUTTON_CROUCH, None, false);
    }
    let pose = game.world.physics.car_pose(vid).unwrap();
    assert!(pose.position[1] < TITAN_RIDE_HEIGHT - 0.8 * TITAN_CROUCH && pose.up_y > 0.85, "it crouches under its pilot: {pose:?}");
    (game, vid, pilot, seq)
}

#[test]
fn a_closed_hand_picks_a_soldier_up_carries_them_and_throws_them_when_it_opens() {
    let (mut game, vid, pilot, mut seq) = crouched();
    let victim = join(&mut game);
    let spot = [-TITAN_SHOULDER[0], -12.0];
    stand(&mut game, victim, spot);
    let over = [spot[0], TITAN_FIST_RADIUS + 0.2, spot[1]];
    // The open hand comes down beside them and does them no harm.
    for _ in 0..150 {
        stand(&mut game, victim, spot);
        tick_hand(&mut game, vid, pilot, &mut seq, BUTTON_CROUCH, 0, Some(over), false);
    }
    assert_eq!(game.world.entities.of::<Player>(victim).held, None);
    assert_eq!(hp(&game, victim), PLAYER_MAX_HP, "an open hand coming down on them does not hurt");
    // It closes on them.
    for _ in 0..5 {
        tick_hand(&mut game, vid, pilot, &mut seq, BUTTON_CROUCH, 0, Some(over), true);
    }
    assert_eq!(game.world.entities.of::<Player>(victim).held, Some(Fist { titan: vid, hand: 0 }), "picked up in the left hand");
    assert_eq!(game.seen(victim).unwrap().held, Some(shared::replicated::Held { vehicle: vid, hand: 0 }));
    assert!(game.seen(vid).unwrap().titan.unwrap().flags & HANDS_FULL_LEFT != 0, "everyone sees the hand is full");
    // The Titan stands, and lifts them high.
    for _ in 0..360 {
        let pose = game.world.physics.car_pose(vid).unwrap();
        let ahead = pose.world_point([-TITAN_SHOULDER[0], 0.0, -15.0]);
        tick_hand(&mut game, vid, pilot, &mut seq, 0, 0, Some(ahead), true);
    }
    let carried = game.world.entities.of::<Player>(victim).character;
    assert!(carried.position[1] > 25.0 && carried.down == 0, "carried high, on their feet: {carried:?}");
    let fist = game.world.physics.limbs(vid).unwrap().fists_world[0];
    assert!(vec3::distance(carried.position, held_at(fist)) < 1.5, "on the fist: {carried:?} against {fist:?}");
    // They can still shoot from up there.
    let ammo = game.world.entities.of::<Player>(victim).hands.hotbar[0].ammo;
    for n in 0..30 {
        game.handle(Command::Input(victim, 0, vec![InputFrame { seq: n + 1, strafe: 0, forward: 0, yaw: 0, buttons: BUTTON_FIRE, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
        let pose = game.world.physics.car_pose(vid).unwrap();
        tick_hand(&mut game, vid, pilot, &mut seq, 0, 0, Some(pose.world_point([-TITAN_SHOULDER[0], 0.0, -15.0])), true);
    }
    assert!(game.world.entities.of::<Player>(victim).hands.hotbar[0].ammo < ammo, "a held soldier fires their rifle");
    // Swung forward and let go, they fly.
    for _ in 0..14 {
        let pose = game.world.physics.car_pose(vid).unwrap();
        tick_hand(&mut game, vid, pilot, &mut seq, 0, 0, Some(pose.world_point([-TITAN_SHOULDER[0], 6.0, -40.0])), true);
    }
    let before = hp(&game, victim);
    let pose = game.world.physics.car_pose(vid).unwrap();
    tick_hand(&mut game, vid, pilot, &mut seq, 0, 0, Some(pose.world_point([-TITAN_SHOULDER[0], 6.0, -40.0])), false);
    let thrown = game.world.entities.of::<Player>(victim);
    let speed = thrown.character.knock[0].hypot(thrown.character.knock[1]);
    assert!(thrown.held.is_none() && speed > 20.0 && thrown.character.down > 0, "thrown as fast as the fist went: {speed} m/s, {:?}", thrown.character);
    assert!(thrown.character.knock[1] < 0.0, "the way the fist was going");
    let _ = thrown;
    assert!(hp(&game, victim) < before, "a hard throw hurts");
    assert!(game.seen(victim).unwrap().held.is_none());
}

#[test]
fn a_closed_fist_swung_through_a_soldier_throws_and_hurts_them() {
    let (mut game, vid, pilot, mut seq) = crouched();
    let victim = join(&mut game);
    let spot = [TITAN_SHOULDER[0], -12.0];
    let level = TITAN_FIST_RADIUS + 0.3;
    // The fist is drawn back to the right of them, then swung through where they stand.
    for _ in 0..90 {
        stand(&mut game, victim, spot);
        tick(&mut game, vid, pilot, &mut seq, BUTTON_CROUCH, Some([spot[0] + 9.0, level, spot[1]]), false);
    }
    assert_eq!(hp(&game, victim), PLAYER_MAX_HP);
    let mut struck = None;
    for step in 0..40 {
        tick(&mut game, vid, pilot, &mut seq, BUTTON_CROUCH, Some([spot[0] - 9.0, level, spot[1]]), true);
        if struck.is_none() && hp(&game, victim) < PLAYER_MAX_HP {
            struck = Some((step, game.world.entities.of::<Player>(victim).character));
        }
    }
    let (step, character) = struck.expect("the fist hit them");
    assert!(character.knock[0] < -8.0 && character.vy > 0.0 && !character.grounded, "thrown the way the fist went, at tick {step}: {character:?}");
    assert!(character.down > 0 || !game.world.entities.alive(victim), "knocked down");
    assert!(PLAYER_MAX_HP - hp(&game, victim) >= 40, "it hurts: {} left", hp(&game, victim));
}

#[test]
fn a_titans_arms_hang_unless_its_own_pilot_moves_them_and_when_the_pilot_stops() {
    let mut game = game();
    let (pilot, other) = (join(&mut game), join(&mut game));
    let vid = titan(&mut game);
    let rest = TITAN_FIST_REST;
    let ahead = ClientHands { tag: shared::protocol::C_HANDS, lx: 0, ly: 0, lz: 0, rx: 850, ry: 600, rz: -1800, flags: HANDS_REACH_RIGHT | HANDS_GRIP_RIGHT };
    // Somebody standing about asks for its fists: nothing.
    for _ in 0..60 {
        game.handle(Command::Hands(other, ahead));
        game.step();
    }
    let limbs = game.world.physics.limbs(vid).unwrap();
    assert!(vec3::distance(limbs.fists[1], rest) < 0.05 && limbs.closed == [false, false], "nobody aboard: {limbs:?}");
    // Its pilot does.
    assert!(crate::mechanics::seat(&mut game.world, pilot, vid, 0));
    for _ in 0..90 {
        game.handle(Command::Hands(pilot, ahead));
        game.step();
    }
    let limbs = game.world.physics.limbs(vid).unwrap();
    assert!(vec3::distance(limbs.fists[1], [8.5, 6.0, -18.0]) < 0.3 && limbs.closed == [false, true], "its pilot's fist goes out: {limbs:?}");
    let shown = game.seen(vid).unwrap().titan.unwrap();
    assert!((i32::from(shown.rz) + 1800).abs() < 30 && shown.flags & HANDS_GRIP_RIGHT != 0 && shown.flags & HANDS_FULL_RIGHT == 0, "and everyone sees it: {shown:?}");
    assert!((i32::from(shown.fly) + (TITAN_RIDE_HEIGHT * 100.0) as i32).abs() < 30 && shown.flx < 0 && shown.frx > 0, "with its feet on the ground under it: {shown:?}");
    // The pilot stops sending: the arm comes back to hang.
    for _ in 0..(HANDS_STALE_TICKS + 120) {
        game.step();
    }
    let limbs = game.world.physics.limbs(vid).unwrap();
    assert!(vec3::distance(limbs.fists[1], rest) < 0.05 && limbs.closed == [false, false], "let go of, it hangs: {limbs:?}");
}

#[test]
fn a_foot_coming_down_crushes_who_is_under_it_and_throws_those_around_it() {
    let mut game = game();
    let (pilot, under, near, far) = (join(&mut game), join(&mut game), join(&mut game), join(&mut game));
    let vid = titan(&mut game);
    let foot = [60.0, 0.0, 40.0];
    stand(&mut game, under, [foot[0] + 1.0, foot[2] - 1.0]);
    stand(&mut game, near, [foot[0] + 8.0, foot[2]]);
    stand(&mut game, far, [foot[0] + TITAN_STOMP_RADIUS + 3.0, foot[2]]);
    stomp(&mut game.world, vid, foot, Some(pilot));
    assert!(!game.world.entities.alive(under), "crushed");
    let thrown = game.world.entities.of::<Player>(near).character;
    assert!(thrown.knock[0] > 3.0 && thrown.vy > 0.0 && !thrown.grounded, "thrown outwards: {thrown:?}");
    assert_eq!(hp(&game, near), PLAYER_MAX_HP, "but not hurt");
    let untouched = game.world.entities.of::<Player>(far).character;
    assert!(untouched.knock == [0.0, 0.0] && untouched.grounded, "out of its reach: {untouched:?}");
}

#[test]
fn a_foot_wrecks_a_jeep_it_comes_down_on() {
    let mut game = game();
    let pilot = join(&mut game);
    let vid = titan(&mut game);
    let jeep = crate::mechanics::vehicles::add_vehicle(&mut game.world, KIND_JEEP, [60.0, 1.0, 40.0], 0.0);
    for _ in 0..60 {
        game.step();
    }
    stomp(&mut game.world, vid, [61.0, 0.0, 40.0], Some(pilot));
    assert!(game.world.entities.dead(jeep), "flattened: {} left", hp(&game, jeep));
}

#[test]
fn a_walking_titans_feet_press_their_prints_into_the_ground_toes_first_and_stand_in_them() {
    // Ground 3 m up, samples 2 m apart.
    let ground = shared::terrain::Ground { origin: -20_000, cell: 200, side: 201, heights: vec![300; 201 * 201] };
    let map = WorldFile { version: WORLD_VERSION, half_extent: 20_000, spawns: vec![[15_000, 15_000]], tile_size: 40_000, ground, ..Default::default() };
    let mut game = Game::new(map, 0).unwrap();
    let pilot = join(&mut game);
    let vid = crate::mechanics::vehicles::add_vehicle(&mut game.world, KIND_TITAN, [0.0, 3.0 + TITAN_LEG_LENGTH + TITAN_HALF_EXTENTS[1], 0.0], 0.0);
    for _ in 0..300 {
        game.step();
    }
    assert!(crate::mechanics::seat(&mut game.world, pilot, vid, 0));
    let settled = game.world.crater_marks().len();
    let mut seq = 0;
    for _ in 0..(8 * TICK_RATE) {
        drive(&mut game, pilot, &mut seq, 0, 127);
    }
    let prints = game.world.crater_marks().split_off(settled);
    assert!(prints.len() >= 3, "a print a step: {prints:?}");
    for print in &prints {
        assert!(print.print && print.solid, "a foot's print, with nothing burnt: {print:?}");
        assert!(from_mrad(print.yaw).abs() < 0.1 && print.dip == 0, "its toes the way it walks: {print:?}");
    }
    let limbs = game.world.physics.limbs(vid).unwrap();
    let standing = (0..2).filter(|&foot| limbs.step.swinging().is_none_or(|(swinging, _)| swinging != foot));
    for foot in standing {
        let [x, y, z] = limbs.planted[foot];
        let ground = game.world.map.ground.height_at(x, z);
        assert!(ground < 2.8 && (y - ground).abs() < 0.03, "the foot at {y} stands on the bottom of its print at {ground}");
    }
}

#[test]
fn a_foot_coming_down_jolts_a_jeep_near_it_a_tank_less_and_one_far_off_not_at_all() {
    let mut game = game();
    let pilot = join(&mut game);
    let vid = titan(&mut game);
    let near = crate::mechanics::vehicles::add_vehicle(&mut game.world, KIND_JEEP, [69.0, 1.0, 40.0], 0.0);
    let tank = crate::mechanics::vehicles::add_vehicle(&mut game.world, shared::protocol::KIND_TANK, [60.0, 1.5, 50.0], 0.0);
    let far = crate::mechanics::vehicles::add_vehicle(&mut game.world, KIND_JEEP, [60.0 + TITAN_JOLT_RADIUS + 5.0, 1.0, 40.0], 0.0);
    for _ in 0..180 {
        game.step();
    }
    let height = |game: &Game, car: u32| game.world.physics.car_pose(car).unwrap().position[1];
    let stood = [near, tank, far].map(|car| height(&game, car));
    stomp(&mut game.world, vid, [60.0, 0.0, 40.0], Some(pilot));
    let mut hopped = [0.0f32; 3];
    for _ in 0..40 {
        game.step();
        for (most, (car, stood)) in hopped.iter_mut().zip([near, tank, far].into_iter().zip(stood)) {
            *most = most.max(height(&game, car) - stood);
        }
    }
    assert!(hopped[0] > 0.08, "the jeep near it hops: {hopped:?}");
    assert!(hopped[1] < 0.5 * hopped[0], "the tank hardly stirs: {hopped:?}");
    assert!(hopped[2] < 0.01, "the one far off stands still: {hopped:?}");
    assert!(!game.world.entities.dead(near), "and none of them is hurt by it");
}

#[test]
fn a_titan_feels_a_tenth_of_a_shell_and_nothing_of_a_rifle() {
    let mut game = game();
    let vid = titan(&mut game);
    let full = hp(&game, vid);
    crate::mechanics::combat::damage_vehicle(&mut game.world, vid, 4, None);
    assert_eq!(hp(&game, vid), full, "small arms do nothing");
    crate::mechanics::combat::damage_vehicle(&mut game.world, vid, 100, None);
    assert_eq!(hp(&game, vid), full - 10, "a shell's hundred is ten to it");
    let jeep = crate::mechanics::vehicles::add_vehicle(&mut game.world, KIND_JEEP, [60.0, 1.0, 40.0], 0.0);
    let before = hp(&game, jeep);
    crate::mechanics::combat::damage_vehicle(&mut game.world, jeep, 4, None);
    assert_eq!(hp(&game, jeep), before - 4, "a jeep feels all of it, as before");
}

#[test]
fn a_fist_fells_a_tree_and_takes_a_bite_out_of_a_house() {
    use shared::world::{Building, CollisionMesh, ObjId, TREE_PINE, Tree};
    let v = |x: f32, y: f32, z: f32| [(x * 100.0) as i32, (y * 100.0) as i32, (z * 100.0) as i32];
    let vertices = vec![v(55.0, 0.0, -5.0), v(65.0, 0.0, -5.0), v(65.0, 0.0, 5.0), v(55.0, 0.0, 5.0), v(55.0, 6.0, -5.0), v(65.0, 6.0, -5.0), v(65.0, 6.0, 5.0), v(55.0, 6.0, 5.0)];
    let triangles = vec![[0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7], [4, 5, 6], [4, 6, 7], [0, 2, 1], [0, 3, 2]];
    let house = Building { height: 600, footprint: vec![[5500, -500], [6500, -500], [6500, 500], [5500, 500]], base: 0, first: 0, walls: 8, roof: 2, ..Default::default() };
    let (house_id, tree_id) = (ObjId { col: 1, row: 1, index: 0 }, ObjId { col: 2, row: 3, index: 0 });
    let map = WorldFile {
        version: WORLD_VERSION,
        half_extent: 40_000,
        spawns: vec![[30_000, 30_000]],
        buildings: vec![house],
        building_ids: vec![house_id],
        building_triangles: vec![[0, 12]],
        collision: CollisionMesh { vertices, triangles },
        trees: vec![Tree { x: 6000, z: 4000, base: 0, height: 1600, crown: 300, kind: TREE_PINE, solid: true }],
        tree_ids: vec![tree_id],
        ..Default::default()
    };
    let mut game = Game::new(map, 0).unwrap();
    let vid = titan(&mut game);
    strike(&mut game.world, vid, [60.0, 3.0, 40.0 - TITAN_FIST_RADIUS + 0.5], TITAN_FIST_RADIUS, [0.0, 0.0, 20.0], 80.0, None);
    assert!(game.world.felled.contains(&Obj::Tree(tree_id)), "the tree goes over");
    assert!(!game.world.carves.contains_key(&house_id), "the house is out of its reach");
    strike(&mut game.world, vid, [54.0, 3.0, 0.0], TITAN_FIST_RADIUS, [20.0, 0.0, 0.0], 80.0, None);
    assert!(game.world.carves.contains_key(&house_id), "a hole is knocked in the house");
}

#[test]
fn a_punch_bites_a_bridge_and_a_fist_set_down_on_it_does_not() {
    let (mut game, bridge) = with_house();
    game.world.map.buildings[0].kind = shared::world::BUILDING_BRIDGE;
    let vid = titan(&mut game);
    let lost = |game: &Game| game.world.carves.get(&bridge).map_or(0, |carving| carving.removed.iter().filter(|&&gone| gone).count());
    strike(&mut game.world, vid, [54.0, 3.0, 0.0], TITAN_FIST_RADIUS, [6.0, 0.0, 0.0], 80.0, None);
    assert_eq!(lost(&game), 0, "a fist set down does nothing");
    strike(&mut game.world, vid, [54.0, 3.0, 0.0], TITAN_FIST_RADIUS, [30.0, 0.0, 0.0], 80.0, None);
    let punched = lost(&game);
    assert!(punched > 0, "a punch knocks a hole in it");
    // A house takes a bigger hole from the same punch.
    let (mut game, house) = with_house();
    let vid = titan(&mut game);
    strike(&mut game.world, vid, [54.0, 3.0, 0.0], TITAN_FIST_RADIUS, [30.0, 0.0, 0.0], 80.0, None);
    let holed = game.world.carves.get(&house).map_or(0, |carving| carving.removed.iter().filter(|&&gone| gone).count());
    assert!(punched < holed, "a bridge {punched} cells, a house {holed}");
}

#[test]
fn a_pilot_who_leaves_a_crouched_titan_is_set_down_on_the_ground_and_not_under_it() {
    let (mut game, vid, pilot, mut seq) = crouched();
    tick(&mut game, vid, pilot, &mut seq, BUTTON_CROUCH | BUTTON_USE, None, false);
    for _ in 0..60 {
        tick(&mut game, vid, pilot, &mut seq, 0, None, false);
    }
    let player = game.world.entities.of::<Player>(pilot);
    assert!(player.seat.is_none(), "they are out");
    let [x, y, z] = player.character.position;
    let ground = game.world.map.ground.height_at(x, z);
    assert!(player.character.grounded && (y - ground - STAND_CENTRE).abs() < 0.3, "standing on the ground at {ground}: {:?}", player.character.position);
}

#[test]
fn a_placed_titan_stands_is_boarded_from_between_its_feet_walks_and_sets_its_pilot_down() {
    use shared::world::PlacedVehicle;
    let map = WorldFile { version: WORLD_VERSION, half_extent: 40_000, spawns: vec![[30_000, 30_000]], placed_vehicles: vec![PlacedVehicle { kind: KIND_TITAN, at: [0, 0], yaw: 0.0 }], ..Default::default() };
    let mut game = Game::new(map, 0).unwrap();
    let vid = game.world.entities.all::<Vehicle>().find(|(_, vehicle)| vehicle.kind == KIND_TITAN).map(|(id, _)| id).expect("placed");
    for _ in 0..300 {
        game.step();
    }
    let stood = game.world.physics.car_pose(vid).unwrap();
    assert!((stood.position[1] - TITAN_RIDE_HEIGHT).abs() < 0.2 && stood.up_y > 0.99, "it stands where it was placed: {stood:?}");
    // A soldier on the ground between its feet climbs in.
    let pilot = join(&mut game);
    stand(&mut game, pilot, [0.5, 0.5]);
    let mut seq = 0;
    let mut press = |game: &mut Game, buttons: u32, forward: i8, ticks: u32| {
        for _ in 0..ticks {
            seq += 1;
            game.handle(Command::Input(pilot, 0, vec![InputFrame { seq, strafe: 0, forward, yaw: 0, buttons, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
            game.step();
        }
    };
    press(&mut game, BUTTON_USE, 0, 1);
    press(&mut game, 0, 0, 4);
    assert_eq!(game.world.entities.of::<Player>(pilot).seat.map(|seat| (seat.vehicle, seat.index)), Some((vid, 0)), "boarded from the ground");
    press(&mut game, 0, 127, 360);
    let walked = game.world.physics.car_pose(vid).unwrap();
    assert!(walked.position[2] < -30.0 && walked.forward_speed > 0.8 * TITAN_MAX_SPEED && walked.up_y > 0.97, "it walks under its pilot: {walked:?}");
    press(&mut game, 0, 0, 240);
    press(&mut game, BUTTON_USE, 0, 1);
    press(&mut game, 0, 0, 30);
    let player = game.world.entities.of::<Player>(pilot);
    let at = game.world.physics.car_pose(vid).unwrap().position;
    assert!(player.seat.is_none() && player.character.position[1] < 3.0, "set down on the ground: {:?}", player.character);
    assert!((player.character.position[0] - at[0]).hypot(player.character.position[2] - at[2]) < 16.0, "by its feet: {:?} against {at:?}", player.character.position);
}

#[test]
fn a_slam_throws_and_hurts_soldiers_throws_a_jeep_fells_trees_and_brings_down_a_house() {
    use shared::world::{Building, CollisionMesh, ObjId, TREE_PINE, Tree};
    let v = |x: f32, y: f32, z: f32| [(x * 100.0) as i32, (y * 100.0) as i32, (z * 100.0) as i32];
    let vertices = vec![v(8.0, 0.0, -5.0), v(18.0, 0.0, -5.0), v(18.0, 0.0, 5.0), v(8.0, 0.0, 5.0), v(8.0, 6.0, -5.0), v(18.0, 6.0, -5.0), v(18.0, 6.0, 5.0), v(8.0, 6.0, 5.0)];
    let triangles = vec![[0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7], [4, 5, 6], [4, 6, 7], [0, 2, 1], [0, 3, 2]];
    let house = Building { height: 600, footprint: vec![[800, -500], [1800, -500], [1800, 500], [800, 500]], base: 0, first: 0, walls: 8, roof: 2, ..Default::default() };
    let (house_id, near_tree, far_tree) = (ObjId { col: 1, row: 1, index: 0 }, ObjId { col: 2, row: 3, index: 0 }, ObjId { col: 2, row: 3, index: 1 });
    let tree = |x: i32, z: i32| Tree { x, z, base: 0, height: 1600, crown: 300, kind: TREE_PINE, solid: true };
    let map = WorldFile {
        version: WORLD_VERSION,
        half_extent: 40_000,
        spawns: vec![[30_000, 30_000]],
        buildings: vec![house],
        building_ids: vec![house_id],
        building_triangles: vec![[0, 12]],
        collision: CollisionMesh { vertices, triangles },
        trees: vec![tree(-1500, 1000), tree(-9000, 0)],
        tree_ids: vec![near_tree, far_tree],
        ..Default::default()
    };
    let mut game = Game::new(map, 0).unwrap();
    let pilot = join(&mut game);
    let (near, edge, far) = (join(&mut game), join(&mut game), join(&mut game));
    // The Titan stands well away: only where it is said to land matters here.
    let vid = crate::mechanics::vehicles::add_vehicle(&mut game.world, KIND_TITAN, [300.0, TITAN_LEG_LENGTH + TITAN_HALF_EXTENTS[1], 300.0], 0.0);
    let jeep = crate::mechanics::vehicles::add_vehicle(&mut game.world, KIND_JEEP, [0.0, 1.0, -22.0], 0.0);
    for _ in 0..120 {
        game.step();
    }
    stand(&mut game, near, [0.0, 12.0]);
    stand(&mut game, edge, [0.0, 70.0]);
    stand(&mut game, far, [0.0, 110.0]);
    let (full, titan_hp) = (hp(&game, jeep), hp(&game, vid));
    // As hard as it lands: its feet either side of the origin.
    slam(&mut game.world, vid, [[-5.0, 0.0, 0.0], [5.0, 0.0, 0.0]], TITAN_SLAM_FULL, Some(pilot));
    let thrown = game.world.entities.of::<Player>(near).character;
    assert!(thrown.knock[1] > 10.0 && thrown.vy > 0.0 && thrown.down > 0, "thrown outwards and knocked down: {thrown:?}");
    assert!(hp(&game, near) < PLAYER_MAX_HP || !game.world.entities.alive(near), "and hurt");
    // Past where it hurts it still knocks them off their feet, and further out it does nothing.
    let shaken = game.world.entities.of::<Player>(edge).character;
    assert!(shaken.knock[1] > 1.0 && hp(&game, edge) == PLAYER_MAX_HP, "shaken but not hurt: {shaken:?}");
    let untouched = game.world.entities.of::<Player>(far).character;
    assert!(untouched.knock == [0.0, 0.0] && untouched.grounded, "out of its reach: {untouched:?}");
    assert!(hp(&game, jeep) < full / 2 || game.world.entities.dead(jeep), "the jeep is broken: {} of {full}", hp(&game, jeep));
    assert!(game.world.felled.contains(&Obj::Tree(near_tree)) && !game.world.felled.contains(&Obj::Tree(far_tree)), "the tree by it goes over, the far one stands");
    assert!(game.world.carves.contains_key(&house_id), "the house by it is broken open");
    assert_eq!(hp(&game, vid), titan_hp, "it does not feel its own landing");
    // The jeep flies.
    let before = game.world.physics.car_pose(jeep).unwrap().position;
    for _ in 0..30 {
        game.step();
    }
    let after = game.world.physics.car_pose(jeep).unwrap().position;
    assert!(after[2] < before[2] - 2.0 && after[1] > 1.5, "the jeep is thrown away from it and up: {before:?} -> {after:?}");
}

#[test]
fn a_titan_that_leaps_and_falls_slams_where_it_lands_and_one_set_down_gently_does_not() {
    for gentle in [false, true] {
        let mut game = game();
        let pilot = join(&mut game);
        let (bystander, held) = (join(&mut game), join(&mut game));
        let vid = titan(&mut game);
        assert!(crate::mechanics::seat(&mut game.world, pilot, vid, 0));
        let mut seq = 0;
        // Someone in its right fist goes up with it.
        game.world.entities.of_mut::<Player>(held).held = Some(Fist { titan: vid, hand: 1 });
        // Up on its thrusters for three seconds, then let go.
        for _ in 0..180 {
            tick(&mut game, vid, pilot, &mut seq, BUTTON_JUMP, None, true);
        }
        let high = game.world.physics.car_pose(vid).unwrap();
        assert!(high.position[1] > TITAN_RIDE_HEIGHT + 20.0, "it flew: {high:?}");
        stand(&mut game, bystander, [high.position[0] + 15.0, high.position[2]]);
        let mut impact: f32 = 0.0;
        for _ in 0..600 {
            // Set down gently, the thrusters are fired whenever it falls fast.
            let falling = game.world.physics.car_pose(vid).unwrap().velocity[1] < -4.0 && game.world.physics.limbs(vid).unwrap().step == shared::vehicles::Step::Airborne;
            tick(&mut game, vid, pilot, &mut seq, if gentle && falling { BUTTON_JUMP } else { 0 }, None, true);
            // The bystander waits where they were put until it lands.
            if impact == 0.0 {
                stand(&mut game, bystander, [high.position[0] + 15.0, high.position[2]]);
            }
            impact = impact.max(game.world.physics.limbs(vid).unwrap().impact);
        }
        let seen = game.world.entities.of::<Player>(bystander).character;
        println!("titan landed (gentle: {gentle}) at {impact} m/s; bystander {seen:?}, hp {}", hp(&game, bystander));
        if gentle {
            assert!(impact > 0.0 && impact < TITAN_SLAM_SPEED, "set down: {impact} m/s");
            // Its feet coming down still shake the ground under them, as any step of its does.
            assert!(hp(&game, bystander) == PLAYER_MAX_HP && (seen.position[0] - high.position[0] - 15.0).abs() < 5.0, "the bystander is unhurt and where they were, near enough: {seen:?}");
        } else {
            assert!(impact > TITAN_SLAM_SPEED + 5.0, "it came down hard: {impact} m/s");
            assert!(hp(&game, bystander) < PLAYER_MAX_HP || !game.world.entities.alive(bystander), "the bystander is hurt");
            assert!(seen.position[0] > high.position[0] + 17.0 || !game.world.entities.alive(bystander), "and thrown away from it: {seen:?}");
        }
        assert_eq!(hp(&game, held), PLAYER_MAX_HP, "whoever it holds comes down with it unhurt");
        assert!(game.world.entities.of::<Player>(held).held.is_some(), "and still in its fist");
        assert_eq!(hp(&game, vid), vehicle_def(KIND_TITAN).hp, "and it takes no harm itself");
    }
}

#[test]
fn a_blocked_ap_shell_still_knocks_the_vehicle() {
    use crate::mechanics::armor::{Outcome, armor_of};
    use crate::mechanics::projectiles::{Flying, pen_of};
    use shared::protocol::PROJECTILE_SHELL;
    let mut game = game();
    let vid = titan(&mut game);
    let pose = game.world.physics.car_pose(vid).unwrap();
    // At its chest from 12 m out, twenty degrees off its nose: too oblique for a shell to get through.
    let at = pose.world_point([0.0, 4.0, -4.0]);
    let off = 20f32.to_radians();
    let dir = pose.world_dir([-off.sin(), 0.0, off.cos()]);
    let from = vec3::along(at, dir, -12.0);
    let outcome = armor_of(&game.world, vid, from, dir, 20.0, pen_of(PROJECTILE_SHELL).near);
    assert!(matches!(outcome, Some(Outcome::Blocked { .. })), "the chest plate stops it: {outcome:?}");
    let still = game.world.physics.car_motion(vid).unwrap().angvel;
    assert!(vec3::length(still) < 0.01, "it stands still before: {still:?}");
    let id = game.world.alloc_id();
    game.world.launch_as(id, Flying::new(PROJECTILE_SHELL, 0, from, dir.map(|v| v * SHELL_SPEED), SHELL_TTL_TICKS));
    for _ in 0..10 {
        game.step();
    }
    assert!(!game.world.in_flight().contains_key(&id), "the shell is spent");
    let motion = game.world.physics.car_motion(vid).unwrap();
    let rocked = game.world.physics.car_pose(vid).unwrap();
    println!("titan after a blocked shell: {motion:?}, up {:?}", rocked.world_dir([0.0, 1.0, 0.0]));
    assert!(vec3::length(motion.angvel) > 0.02, "the hit rocks it although it did not get in: {motion:?}");
    assert!(rocked.world_dir([0.0, 1.0, 0.0])[2] > 0.0, "back, away from the hit: {rocked:?}");
}

/// A game with a piloted Titan standing at the origin: the Titan, its pilot and the pilot's input count.
fn piloted() -> (Game, u32, u32, u32) {
    let mut game = game();
    let pilot = join(&mut game);
    let vid = titan(&mut game);
    assert!(crate::mechanics::seat(&mut game.world, pilot, vid, 0));
    (game, vid, pilot, 0)
}

/// The shells in the air that Titan `vid` fired.
fn shells_from(game: &Game, vid: u32) -> Vec<crate::mechanics::projectiles::Flying> {
    game.world.in_flight().into_values().filter(|flying| flying.source == vid).collect()
}

/// Where the right fist is asked to be to hold the gun up ahead of the Titan at `vid`: out in front of
/// the right shoulder, a little low.
fn gun_up(game: &Game, vid: u32) -> [f32; 3] {
    game.world.physics.car_pose(vid).unwrap().world_point([TITAN_SHOULDER[0], TITAN_SHOULDER[1] - 4.0, -18.0])
}

#[test]
fn a_titans_cannon_fires_along_its_forearm_from_the_muzzle_beside_it() {
    let (mut game, vid, pilot, mut seq) = piloted();
    for _ in 0..120 {
        let at = gun_up(&game, vid);
        tick(&mut game, vid, pilot, &mut seq, 0, Some(at), false);
    }
    assert!(shells_from(&game, vid).is_empty(), "nothing fires until the trigger is pulled");
    let (abreast, along) = game.world.physics.arm_gun(vid, TITAN_GUN_HAND, TITAN_GUN_OUT).unwrap();
    let fist = game.world.physics.limbs(vid).unwrap().fists_world[TITAN_GUN_HAND];
    assert!(abreast[0] > fist[0] + 2.0 && (vec3::distance(abreast, fist) - TITAN_GUN_OUT).abs() < 0.01, "it is carried outside the right fist: {abreast:?} beside {fist:?}");
    // An input reaches the server's tick after it is sent.
    for _ in 0..2 {
        let at = gun_up(&game, vid);
        tick(&mut game, vid, pilot, &mut seq, BUTTON_ALT, Some(at), false);
    }
    let shells = shells_from(&game, vid);
    assert_eq!(shells.len(), 1, "one round: {shells:?}");
    let shell = shells[0];
    assert_eq!(shell.kind, PROJECTILE_ROTARY, "its heavy round");
    let heading = shell.velocity.map(|v| v / vec3::length(shell.velocity));
    assert!(vec3::dot(heading, along) > 0.99, "along the forearm: {heading:?} against {along:?}");
    let out = vec3::distance(shell.position, abreast);
    assert!(out > TITAN_GUN_LENGTH - 0.5 && out < TITAN_GUN_LENGTH + 5.0, "from the muzzle, {out} m along the gun");
    assert_eq!(game.seen(vid).unwrap().turret.unwrap().shots, 1, "everyone sees it fire");
    assert!((vec3::length(shell.velocity) - TITAN_ROUND_SPEED).abs() < 2.0, "{:?}", shell.velocity);
    // Held, it keeps firing, two and a half rounds a second.
    for _ in 0..2 * TICK_RATE {
        let at = gun_up(&game, vid);
        tick(&mut game, vid, pilot, &mut seq, BUTTON_ALT, Some(at), false);
    }
    let shots = game.seen(vid).unwrap().turret.unwrap().shots;
    assert!((5..=6).contains(&shots), "{shots} rounds in two seconds and a tick");
}

#[test]
fn a_titans_cannon_holds_fire_while_shift_throws_its_fist() {
    let (mut game, vid, pilot, mut seq) = piloted();
    for _ in 0..60 {
        let at = gun_up(&game, vid);
        tick(&mut game, vid, pilot, &mut seq, BUTTON_ALT | BUTTON_RUN, Some(at), true);
    }
    assert!(shells_from(&game, vid).is_empty(), "a punch is not a burst");
    assert_eq!(game.seen(vid).unwrap().turret.unwrap().shots, 0);
}

#[test]
fn a_titans_gun_hand_punches_but_never_grips() {
    let (mut game, vid, pilot, mut seq) = crouched();
    let victim = join(&mut game);
    let spot = [TITAN_SHOULDER[0], -12.0];
    stand(&mut game, victim, spot);
    let over = [spot[0], TITAN_FIST_RADIUS + 0.2, spot[1]];
    for _ in 0..150 {
        stand(&mut game, victim, spot);
        tick(&mut game, vid, pilot, &mut seq, BUTTON_CROUCH, Some(over), false);
    }
    for _ in 0..10 {
        tick(&mut game, vid, pilot, &mut seq, BUTTON_CROUCH, Some(over), true);
    }
    assert_eq!(game.world.entities.of::<Player>(victim).held, None, "the hand with the gun closes on nobody");
    assert_eq!(game.seen(vid).unwrap().titan.unwrap().flags & HANDS_FULL_RIGHT, 0);
}

/// One tick of `pilot` holding `buttons` and the stick `forward`, with no hands sent.
fn drive(game: &mut Game, pilot: u32, seq: &mut u32, buttons: u32, forward: i8) {
    *seq += 1;
    game.handle(Command::Input(pilot, 0, vec![InputFrame { seq: *seq, strafe: 0, forward, yaw: 0, buttons, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
    game.step();
}

#[test]
fn a_titans_shoulder_tube_launches_a_missile_its_pilot_flies_while_it_stands() {
    use crate::game::Seat;
    let (mut game, vid, pilot, mut seq) = piloted();
    assert_eq!(game.seen(vid).unwrap().arms.unwrap().bombs, TITAN_TUBES, "its tubes are loaded");
    // An input reaches the server's tick after it is sent.
    drive(&mut game, pilot, &mut seq, BUTTON_CHUTE, 0);
    drive(&mut game, pilot, &mut seq, BUTTON_CHUTE, 0);
    let missile = game.world.entities.all::<Vehicle>().find(|(_, vehicle)| vehicle.kind == KIND_MISSILE).map(|(id, _)| id).expect("a missile goes up");
    assert_eq!(game.world.entities.of::<Player>(pilot).seat, Some(Seat { vehicle: missile, index: 0, remote: true, from: Some((vid, 0)) }));
    assert_eq!(game.world.entities.of::<Seats>(vid).rider(0), Some(pilot), "their body stays in the Titan");
    assert_eq!(game.seen(vid).unwrap().arms.unwrap().bombs, TITAN_TUBES - 1);
    let pose = game.world.physics.car_pose(vid).unwrap();
    let up = pose.local_dir(vec3::sub(game.world.physics.car_pose(missile).unwrap().position, pose.position));
    assert!(up[0] < -5.0 && up[1] > 15.0, "out of the pod over the left shoulder: {up:?}");
    // Flying it, stick forward and the gun's trigger held, the Titan neither walks nor fires.
    let stood = pose.position;
    for _ in 0..90 {
        drive(&mut game, pilot, &mut seq, BUTTON_ALT, 127);
    }
    let moved = game.world.physics.car_pose(vid).unwrap().position;
    assert!(vec3::distance([moved[0], 0.0, moved[2]], [stood[0], 0.0, stood[2]]) < 1.0, "it stood: {stood:?} to {moved:?}");
    assert!(shells_from(&game, vid).is_empty(), "the missile's stick and trigger are not the Titan's");
    let flown = game.world.physics.car_pose(missile).unwrap().position;
    assert!(flown[1] > stood[1] + 20.0, "the missile climbed: {flown:?}");
    // A fresh press sets it off, and the pilot is back in the Titan.
    drive(&mut game, pilot, &mut seq, 0, 0);
    drive(&mut game, pilot, &mut seq, BUTTON_FIRE, 0);
    drive(&mut game, pilot, &mut seq, 0, 0);
    drive(&mut game, pilot, &mut seq, 0, 0);
    assert!(!game.world.entities.has::<Vehicle>(missile), "it went off");
    assert_eq!(game.world.entities.of::<Player>(pilot).seat, Some(Seat { vehicle: vid, index: 0, remote: false, from: None }));
    // The tube loads again.
    for _ in 0..TITAN_TUBE_RELOAD {
        game.step();
    }
    assert_eq!(game.seen(vid).unwrap().arms.unwrap().bombs, TITAN_TUBES, "loaded again");
}

#[test]
fn a_titan_empties_both_its_pods_a_tube_at_a_time_and_then_has_none_to_launch() {
    let (mut game, vid, pilot, mut seq) = piloted();
    let missile = |game: &Game| game.world.entities.all::<Vehicle>().find(|(_, vehicle)| vehicle.kind == KIND_MISSILE).map(|(id, _)| id);
    for (gone, tube) in TITAN_TUBE_AT.into_iter().enumerate() {
        drive(&mut game, pilot, &mut seq, BUTTON_CHUTE, 0);
        drive(&mut game, pilot, &mut seq, BUTTON_CHUTE, 0);
        let up = missile(&game).unwrap_or_else(|| panic!("missile {gone} goes"));
        let pose = game.world.physics.car_pose(vid).unwrap();
        let at = pose.local_dir(vec3::sub(game.world.physics.car_pose(up).unwrap().position, pose.position));
        assert!((at[0] - tube[0]).abs() < 0.5 && at[1] > tube[1] && at[2] < tube[2], "missile {gone} leaves its own tube, up and ahead: {at:?} from {tube:?}");
        assert_eq!(usize::from(game.seen(vid).unwrap().arms.unwrap().bombs), TITAN_TUBE_AT.len() - gone - 1);
        // Flown clear and set off, which puts the pilot back in the Titan for the next.
        for _ in 0..TITAN_TUBE_COOLDOWN {
            drive(&mut game, pilot, &mut seq, 0, 0);
        }
        drive(&mut game, pilot, &mut seq, BUTTON_FIRE, 0);
        for _ in 0..3 {
            drive(&mut game, pilot, &mut seq, 0, 0);
        }
        assert_eq!(missile(&game), None, "missile {gone} went off");
    }
    drive(&mut game, pilot, &mut seq, BUTTON_CHUTE, 0);
    drive(&mut game, pilot, &mut seq, BUTTON_CHUTE, 0);
    assert_eq!(missile(&game), None, "both pods are empty");
}

/// A game with a house 10 m square and 6 m high from x = 55 to 65 and z = -5 to 5, and its id.
fn with_house() -> (Game, shared::world::ObjId) {
    use shared::world::{Building, CollisionMesh, ObjId};
    let v = |x: f32, y: f32, z: f32| [(x * 100.0) as i32, (y * 100.0) as i32, (z * 100.0) as i32];
    let vertices = vec![v(55.0, 0.0, -5.0), v(65.0, 0.0, -5.0), v(65.0, 0.0, 5.0), v(55.0, 0.0, 5.0), v(55.0, 6.0, -5.0), v(65.0, 6.0, -5.0), v(65.0, 6.0, 5.0), v(55.0, 6.0, 5.0)];
    let triangles = vec![[0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7], [4, 5, 6], [4, 6, 7], [0, 2, 1], [0, 3, 2]];
    let house = Building { height: 600, footprint: vec![[5500, -500], [6500, -500], [6500, 500], [5500, 500]], base: 0, first: 0, walls: 8, roof: 2, ..Default::default() };
    let house_id = ObjId { col: 1, row: 1, index: 0 };
    let map = WorldFile { version: WORLD_VERSION, half_extent: 40_000, spawns: vec![[30_000, 30_000]], buildings: vec![house], building_ids: vec![house_id], building_triangles: vec![[0, 12]], collision: CollisionMesh { vertices, triangles }, ..Default::default() };
    let game = Game::new(map, 0).unwrap();
    (game, house_id)
}

/// How many of `house`'s cells a round of `kind` flying at `speed` takes out of its wall at x = 55, met
/// square on 3 m up.
fn cells_taken(kind: u8, speed: f32) -> usize {
    use crate::mechanics::projectiles::Flying;
    let (mut game, house) = with_house();
    let id = game.world.alloc_id();
    game.world.launch_as(id, Flying::new(kind, 0, [35.0, 3.0, 0.0], [speed, 0.0, 0.0], SHELL_TTL_TICKS));
    for _ in 0..30 {
        game.step();
    }
    game.world.carves.get(&house).map_or(0, |carving| carving.removed.iter().filter(|&&removed| removed).count())
}

#[test]
fn a_40mm_armour_piercing_round_punches_a_hole_in_a_house_wall() {
    use crate::mechanics::projectiles::burst_of;
    assert!(burst_of(PROJECTILE_CANNON_AP).unwrap().radius * crate::mechanics::combat::CARVE_REACH < 0.8, "its charge alone bites nothing");
    let gone = cells_taken(PROJECTILE_CANNON_AP, SHELL_SPEED);
    assert!(gone >= 1, "a piece of wall is gone: {gone} cells");
}

/// What a pilot sends for both fists of Titan `vid`: each at a point in the world or hanging, closed or not.
fn both_hands(game: &Game, vid: u32, left: Option<[f32; 3]>, right: Option<[f32; 3]>, closed: [bool; 2]) -> ClientHands {
    let [lx, ly, lz] = left.map_or([0; 3], |point| in_hull(game, vid, point));
    let [rx, ry, rz] = right.map_or([0; 3], |point| in_hull(game, vid, point));
    let flags = if left.is_some() { HANDS_REACH_LEFT } else { 0 } | if right.is_some() { HANDS_REACH_RIGHT } else { 0 } | if closed[0] { HANDS_GRIP_LEFT } else { 0 } | if closed[1] { HANDS_GRIP_RIGHT } else { 0 };
    ClientHands { tag: shared::protocol::C_HANDS, lx, ly, lz, rx, ry, rz, flags }
}

/// Two piloted Titans 28 m apart and facing each other, settled: the game, and each Titan with its pilot.
fn facing() -> (Game, [(u32, u32); 2]) {
    let mut game = game();
    let pilots = [join(&mut game), join(&mut game)];
    let one = titan(&mut game);
    let two = crate::mechanics::vehicles::add_vehicle(&mut game.world, KIND_TITAN, [0.0, TITAN_LEG_LENGTH + TITAN_HALF_EXTENTS[1], -28.0], std::f32::consts::PI);
    assert!(crate::mechanics::seat(&mut game.world, pilots[0], one, 0) && crate::mechanics::seat(&mut game.world, pilots[1], two, 0));
    for _ in 0..300 {
        game.step();
    }
    (game, [(one, pilots[0]), (two, pilots[1])])
}

/// Titan 1 punches Titan 2 in the head with its right fist from a guard, while Titan 2 holds `guard`
/// (its fists before its face) or not. Returns the health Titan 2 lost to each blow, tick by tick.
fn box_once(guard: bool) -> Vec<u8> {
    let (mut game, [(one, pilot), (two, other)]) = facing();
    let mut seq = [0; 2];
    let mut send = |game: &mut Game, punch: bool| {
        let head = game.world.physics.car_pose(two).unwrap().world_point([0.0, 11.3, -1.0]);
        let me = game.world.physics.car_pose(one).unwrap();
        let right = if punch {
            let shoulder = me.world_point(TITAN_SHOULDER);
            let way = vec3::sub(head, shoulder);
            std::array::from_fn(|i| head[i] + way[i] / vec3::length(way) * 10.0)
        } else {
            me.world_point([4.0, 9.0, -9.0])
        };
        let theirs = game.world.physics.car_pose(two).unwrap();
        let fists = guard.then(|| (theirs.world_point([-3.0, 10.0, -10.0]), theirs.world_point([3.0, 10.0, -10.0])));
        for (index, (pilot, hands)) in [(pilot, both_hands(game, one, None, Some(right), [false, punch])), (other, both_hands(game, two, fists.map(|f| f.0), fists.map(|f| f.1), [guard; 2]))].into_iter().enumerate() {
            seq[index] += 1;
            game.handle(Command::Input(pilot, 0, vec![InputFrame { seq: seq[index], strafe: 0, forward: 0, yaw: 0, buttons: 0, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
            game.handle(Command::Hands(pilot, hands));
        }
        game.step();
    };
    for _ in 0..120 {
        send(&mut game, false);
    }
    let mut blows = Vec::new();
    let mut before = hp(&game, two);
    for _ in 0..120 {
        send(&mut game, true);
        let now = hp(&game, two);
        if now < before {
            blows.push(before - now);
        }
        before = now;
    }
    blows
}

#[test]
fn a_titan_punching_another_hurts_it_once_per_blow_and_a_blocked_one_less() {
    let clean = box_once(false);
    let blocked = box_once(true);
    println!("clean {clean:?}, blocked {blocked:?}");
    assert_eq!(clean.len(), 1, "one punch is one blow, however long the fist rests on it: {clean:?}");
    assert!(clean[0] >= 10, "a punch to the head hurts it: {clean:?}");
    assert!(blocked.iter().map(|&lost| u32::from(lost)).sum::<u32>() * 3 <= u32::from(clean[0]), "the guard takes most of it: {blocked:?} against {clean:?}");
}

/// A Titan facing -Z struck down by a soldier standing `ahead` metres in front of it (behind it when
/// negative): which way its front faces once it has fallen, as the y of its forward axis.
fn struck_down_from(ahead: f32) -> f32 {
    let mut game = game();
    let vid = titan(&mut game);
    let shooter = join(&mut game);
    stand(&mut game, shooter, [0.0, -ahead]);
    game.world.entities.of_mut::<Health>(vid).hp = 1;
    crate::mechanics::damage_vehicle(&mut game.world, vid, u8::MAX, Some(shooter));
    assert!(game.world.entities.dead(vid));
    let mut rise = 0.0f32;
    let mut gone_up = None;
    for tick in 0..DOOM_TICKS + WRECK_TOPPLE_TICKS + TICK_RATE {
        game.step();
        rise = rise.max(game.world.physics.car_pose(vid).unwrap().velocity[1]);
        if gone_up.is_none() && game.world.entities.has::<crate::game::Wreck>(vid) {
            gone_up = Some((tick, game.world.physics.car_pose(vid).unwrap().up_y));
        }
    }
    // Its hull comes down hard on its hips and then its face, and bounces at 2 to 3.5 m/s.
    assert!(rise < 5.0, "it is not thrown up ({rise} m/s)");
    let (tick, up) = gone_up.expect("it went up");
    assert!(tick < DOOM_TICKS + WRECK_TOPPLE_TICKS && up <= WRECK_LIES_UP, "once it lay on the ground: at tick {tick}, up {up}");
    let pose = game.world.physics.car_pose(vid).unwrap();
    assert!(pose.up_y < 0.2, "it has fallen: {pose:?}");
    pose.world_dir([0.0, 0.0, -1.0])[1]
}

#[test]
fn a_titan_struck_down_from_the_front_falls_on_its_back() {
    let front = struck_down_from(60.0);
    assert!(front > 0.5, "its front faces the sky ({front})");
}

#[test]
fn a_titan_struck_down_from_behind_falls_on_its_face() {
    let front = struck_down_from(-60.0);
    assert!(front < -0.5, "its front faces the ground ({front})");
}

/// A world with a house 14 m square and `height` metres high over the way of the left foot of a Titan walking
/// from the origin, 40 to 54 m ahead, and a wood of pines 5 m apart beyond it.
fn town(height: i32) -> (Game, shared::world::ObjId) {
    use shared::world::{Building, CollisionMesh, ObjId, TREE_PINE, Tree};
    let corners = [[-1_400, -5_400], [0, -5_400], [0, -4_000], [-1_400, -4_000]];
    let vertices = [0, height * 100].into_iter().flat_map(|y| corners.map(|[x, z]| [x, y, z])).collect();
    let triangles = vec![[0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7], [4, 5, 6], [4, 6, 7], [0, 2, 1], [0, 3, 2]];
    let house = Building { height: height * 100, footprint: corners.to_vec(), base: 0, first: 0, walls: 8, roof: 2, ..Default::default() };
    let id = ObjId { col: 1, row: 1, index: 0 };
    let trees: Vec<Tree> = (0..9).flat_map(|row| (0..13).map(move |column| Tree { x: (column - 6) * 500, z: -7_000 - row * 500, base: 0, height: 1_600, crown: 300, kind: TREE_PINE, solid: true })).collect();
    let tree_ids = (0..trees.len() as u32).map(|index| ObjId { col: 2, row: 3, index }).collect();
    let map = WorldFile {
        version: WORLD_VERSION,
        half_extent: 40_000,
        spawns: vec![[30_000, 30_000]],
        buildings: vec![house],
        building_ids: vec![id],
        building_triangles: vec![[0, 12]],
        collision: CollisionMesh { vertices, triangles },
        trees,
        tree_ids,
        ..Default::default()
    };
    (Game::new(map, 0).unwrap(), id)
}

/// The share of building `id` that is gone.
fn gone(game: &Game, id: shared::world::ObjId) -> f32 {
    game.world.carves.get(&id).map_or(0.0, |carving| 1.0 - carving.shell.standing(&carving.removed) as f32 / carving.shell.solid_count() as f32)
}

#[test]
fn a_titan_walking_through_a_house_breaks_it_and_the_wood_behind_falls_before_its_legs() {
    for height in [7, 45] {
        let (mut game, house) = town(height);
        let pilot = join(&mut game);
        let vid = titan(&mut game);
        assert!(crate::mechanics::seat(&mut game.world, pilot, vid, 0));
        let mut seq = 0;
        for _ in 0..840 {
            drive(&mut game, pilot, &mut seq, 0, 127);
            let planted = game.world.physics.limbs(vid).unwrap().planted;
            assert!(planted.iter().all(|foot| foot[1] < 0.05), "its feet are on the ground: {planted:?}");
        }
        let pose = game.world.physics.car_pose(vid).unwrap();
        let felled: Vec<_> = game.world.destroyed.iter().collect();
        assert!(pose.position[2] < -90.0, "nothing stopped it: {pose:?}");
        assert!(gone(&game, house) > 0.5, "most of the house has come down");
        assert!((15..90).contains(&felled.len()), "what its legs met fell, and the rest stands: {}", felled.len());
        assert!(felled.iter().all(|tree| from_mrad(tree.yaw).abs() < 1.2), "they fall the way it walks");
    }
}

#[test]
fn a_titan_standing_in_the_ruin_of_a_house_takes_no_more_of_it_down() {
    let (mut game, house) = town(45);
    let pilot = join(&mut game);
    let vid = titan(&mut game);
    assert!(crate::mechanics::seat(&mut game.world, pilot, vid, 0));
    let mut seq = 0;
    while game.world.physics.car_pose(vid).unwrap().position[2] > -44.0 {
        drive(&mut game, pilot, &mut seq, 0, 127);
        assert!(seq < 1_200, "it gets there");
    }
    for _ in 0..(5 * TICK_RATE) {
        drive(&mut game, pilot, &mut seq, 0, 0);
    }
    let taken = gone(&game, house);
    assert!((0.05..0.95).contains(&taken), "it stands in a part of it: {taken}");
    for _ in 0..(5 * TICK_RATE) {
        drive(&mut game, pilot, &mut seq, 0, 0);
    }
    assert_eq!(gone(&game, house), taken);
}

#[test]
fn a_titan_walking_into_a_bridge_does_not_break_it() {
    let (mut game, bridge) = town(7);
    game.world.map.buildings[0].kind = shared::world::BUILDING_BRIDGE;
    let pilot = join(&mut game);
    let vid = titan(&mut game);
    assert!(crate::mechanics::seat(&mut game.world, pilot, vid, 0));
    let mut seq = 0;
    for _ in 0..480 {
        drive(&mut game, pilot, &mut seq, 0, 127);
    }
    assert!(!game.world.carves.contains_key(&bridge), "its legs leave it whole");
}

/// A Titan walks ten seconds ahead from the origin over vehicle `kind`, which stood at `at` (x, z): how far
/// that ended up from there, the lowest it was, metres, the fastest it went, m/s, and what health it lost.
fn walked_over(kind: u8, [x, z]: [f32; 2]) -> (f32, f32, f32, u8) {
    let mut game = game();
    let pilot = join(&mut game);
    let vid = titan(&mut game);
    let car = crate::mechanics::vehicles::add_vehicle(&mut game.world, kind, [x, 1.0, z], 0.4);
    for _ in 0..60 {
        game.step();
    }
    assert!(crate::mechanics::seat(&mut game.world, pilot, vid, 0));
    let (start, whole) = (game.world.physics.car_pose(car).unwrap().position, hp(&game, car));
    let (mut seq, mut lowest, mut fastest) = (0, f32::MAX, 0.0f32);
    for _ in 0..(10 * TICK_RATE) {
        drive(&mut game, pilot, &mut seq, 0, 127);
        let pose = game.world.physics.car_pose(car).unwrap();
        lowest = lowest.min(pose.position[1]);
        fastest = fastest.max(vec3::length(pose.velocity));
    }
    (vec3::distance(game.world.physics.car_pose(car).unwrap().position, start), lowest, fastest, whole - hp(&game, car))
}

#[test]
fn a_titan_treads_a_tank_down_where_it_stands_and_kicks_one_its_foot_swings_into() {
    // In the way of its left foot, the first where that comes down.
    let (moved, lowest, _, lost) = walked_over(KIND_TANK, [-7.0, -32.0]);
    assert!(moved < 2.0 && lowest > 0.5, "under the sole it stays where it is, on the ground: moved {moved}, down to {lowest}");
    assert!(lost >= 100, "crushed: {lost}");
    let (moved, lowest, fastest, lost) = walked_over(KIND_TANK, [-7.0, -20.0]);
    assert!(moved > 20.0 && lowest > 0.5 && lost > 0, "kicked: moved {moved}, down to {lowest}, lost {lost}");
    assert!((10.0..40.0).contains(&fastest), "at the foot's speed, not shot out from under it: {fastest}");
}

#[test]
fn a_leg_swinging_low_kicks_a_soldier_in_front_of_it_and_leaves_one_beside_it() {
    let mut game = game();
    let pilot = join(&mut game);
    let vid = titan(&mut game);
    assert!(crate::mechanics::seat(&mut game.world, pilot, vid, 0));
    let (kicked, beside) = (join(&mut game), join(&mut game));
    // The right foot steps first, and is low over this one just before it lands beyond them.
    stand(&mut game, kicked, [7.0, -28.0]);
    stand(&mut game, beside, [26.0, -28.0]);
    let full = hp(&game, kicked);
    let (mut seq, mut ahead) = (0, 0.0f32);
    for _ in 0..(4 * TICK_RATE) {
        drive(&mut game, pilot, &mut seq, 0, 127);
        ahead = ahead.max(-28.0 - game.world.entities.of::<Player>(kicked).character.position[2]);
    }
    assert!((1..full).contains(&hp(&game, kicked)) && ahead > 5.0, "it sends them flying the way it goes: {ahead} m");
    assert_eq!(hp(&game, beside), full);
}
