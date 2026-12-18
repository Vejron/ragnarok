use shared::vec3;
use super::*;
use crate::entities::Health;
use crate::game::{Command, Game, Outgoing, Profile, starting_hotbar};
use sim::STANDING_Y;
use shared::protocol::{C_AIM, HIT_BODY, HIT_DEALT, HIT_KILL, HIT_TAKEN, InputFrame, LIMB_ALL, LIMB_ARM_L, LIMB_ARM_R, LIMB_BLEED_SHIFT, LIMB_LEG_L, LIMB_LEG_R, LIMB_LEGS, Snapshot, WEAPON_SNIPER, WEAPON_GRENADE, WEAPON_LAUNCHER, WEAPON_ROCKET, WEAPON_BULLET, WEAPON_FLARE, WEAPON_REVOLVER, WEAPON_PELLET, WEAPON_SHOTGUN, decode};
use shared::quant::{to_mrad, to_tenth_mrad};
use shared::world::{WORLD_VERSION, WorldFile};
use tokio::sync::{mpsc, oneshot};

fn game() -> Game {
    let map = WorldFile { version: WORLD_VERSION, half_extent: 20_000, spawns: vec![[0, 0]], placed_vehicles: vec![shared::world::PlacedVehicle { kind: shared::protocol::KIND_JEEP, at: [0, 0], yaw: 0.0 }], ..Default::default() };
    let mut game = Game::new(map, 0).unwrap();
    // A gun's spread the same every run: where on the body a round lands decides what it does.
    game.world.rng = crate::rng::Rng::from_seed(7);
    game
}

fn join(game: &mut Game) -> (u32, mpsc::Receiver<Outgoing>) {
    let (outbox, inbox) = mpsc::channel(4096);
    let (reply, mut response) = oneshot::channel();
    game.handle(Command::Join { outbox, reply, profile: Default::default() });
    (response.try_recv().unwrap().unwrap(), inbox)
}

/// The camera is above and to the right of the eye, so a shooter aims a little down to put the
/// crosshair on a target 20 m away at the same height.
const AIM_20M: f32 = -ON_FOOT_HEIGHT / 20.0;

/// How a player aims with `slot` in hand: a gun's crosshair on a target 20 m away, anything else level.
fn aim_for(game: &Game, id: u32, slot: usize) -> f32 {
    let item = game.world.entities.of::<Player>(id).hands.hotbar[slot].item;
    if def(item).is_some_and(|d| d.kind == ItemKind::Gun) { AIM_20M } else { 0.0 }
}

/// Feeds `ticks` frames of `buttons`, facing `yaw`.
fn hold(game: &mut Game, id: u32, seq: &mut u32, yaw: f32, buttons: u32, ticks: u32) {
    let aim = aim_for(game, id, 0);
    for _ in 0..ticks {
        *seq += 1;
        game.handle(Command::Input(id, 0, vec![InputFrame { seq: *seq, strafe: 0, forward: 0, yaw: to_mrad(yaw), buttons, pitch: to_mrad(aim), view: 0, slot: 0, collective: 0, hands: None }]));
        game.step();
    }
}

/// Lets a bullet land: a round takes a few ticks to cross 20 m, so tests that fire look a moment later.
fn settle(game: &mut Game, id: u32, seq: &mut u32) {
    hold(game, id, seq, 0.0, 0, 12);
}

/// Two players 20 m apart on flat ground, clear of the car that parks on the spawn point, the
/// first facing the second (-Z), both settled. The target stands where the shooter's shoulder
/// camera looks, as a player turns until the crosshair is on someone.
fn duel() -> (Game, u32, u32, u32, u32) {
    let mut game = game();
    let (shooter, _a) = join(&mut game);
    let (target, _b) = join(&mut game);
    std::mem::forget((_a, _b));
    game.world.entities.get_mut::<Player>(shooter).unwrap().character.position = [100.0, STANDING_Y, 0.0];
    game.world.entities.get_mut::<Player>(target).unwrap().character.position = [100.0 + ON_FOOT_SHOULDER, STANDING_Y, -20.0];
    // The shooter carries an AK5 in slot 0, which is where `hold` keeps the selection.
    give(&mut game, shooter, 0, ITEM_AK5, 1);
    let (mut sa, mut sb) = (0, 0);
    hold(&mut game, shooter, &mut sa, 0.0, 0, 3);
    hold(&mut game, target, &mut sb, 0.0, 0, 1);
    (game, shooter, target, sa, sb)
}

fn give(game: &mut Game, id: u32, slot: usize, item: u8, count: u8) {
    let mag = def(item).map_or(0, |d| d.mag);
    game.world.entities.get_mut::<Player>(id).unwrap().hands.hotbar[slot] = ItemSlot { item, count, ammo: mag };
}

/// One tick of `buttons` with `slot` selected, looking `pitch` radians up.
fn press(game: &mut Game, id: u32, seq: &mut u32, buttons: u32, slot: u8, pitch: f32) {
    *seq += 1;
    game.handle(Command::Input(id, 0, vec![InputFrame { seq: *seq, strafe: 0, forward: 0, yaw: 0, buttons, pitch: to_mrad(pitch), view: 0, slot, collective: 0, hands: None }]));
    game.step();
}

fn ak5() -> &'static ItemDef {
    def(ITEM_AK5).unwrap()
}

#[test]
fn a_ray_meets_a_capsule_on_its_side_and_misses_wide() {
    let centre = [0.0, 1.0, -10.0];
    let t = ray_capsule([0.0, 1.0, 0.0], [0.0, 0.0, -1.0], centre, 0.5, 0.35, 100.0).unwrap();
    assert!((t - 9.65).abs() < 1e-4, "{t}");
    assert_eq!(ray_capsule([0.5, 1.0, 0.0], [0.0, 0.0, -1.0], centre, 0.5, 0.35, 100.0), None, "0.5 m to the side");
    assert_eq!(ray_capsule([0.0, 1.0, 0.0], [0.0, 0.0, -1.0], centre, 0.5, 0.35, 5.0), None, "out of range");
    assert_eq!(ray_capsule([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], centre, 0.5, 0.35, 100.0), None, "behind");
    // Over the head is over the head; just inside the rounded cap is a hit.
    assert_eq!(ray_capsule([0.0, 2.0, 0.0], [0.0, 0.0, -1.0], centre, 0.5, 0.35, 100.0), None);
    assert!(ray_capsule([0.0, 1.8, 0.0], [0.0, 0.0, -1.0], centre, 0.5, 0.35, 100.0).is_some());
}

#[test]
fn the_ak5_hurts_what_it_points_at_and_credits_the_shooter() {
    let (mut game, shooter, target, mut seq, _) = duel();
    hold(&mut game, shooter, &mut seq, 0.0, BUTTON_FIRE, 3);
    settle(&mut game, shooter, &mut seq);
    let hp = game.world.entities.of::<crate::entities::Health>(target).hp;
    assert_eq!(hp, PLAYER_MAX_HP - ak5().damage, "one shot while held for three ticks");
    assert_eq!(game.world.entities.of::<crate::entities::Health>(shooter).hp, PLAYER_MAX_HP);

    // Tapped, every round is a first shot and goes true; let the bloom settle between.
    let shots_needed = PLAYER_MAX_HP.div_ceil(ak5().damage) as u32;
    hold(&mut game, shooter, &mut seq, 0.0, 0, TICK_RATE / 2);
    for _ in 0..shots_needed {
        hold(&mut game, shooter, &mut seq, 0.0, BUTTON_FIRE, 1);
        hold(&mut game, shooter, &mut seq, 0.0, 0, TICK_RATE / 4);
    }
    settle(&mut game, shooter, &mut seq);
    assert!(!game.world.entities.alive(target));
    assert_eq!(game.world.entities.of::<Player>(shooter).score.kills, 1);
    assert_eq!(game.world.entities.of::<Player>(target).score.deaths, 1);
}

#[test]
fn a_shot_at_the_ground_hits_nobody_and_ends_on_it() {
    let (mut game, shooter, target, _, _) = duel();
    game.world.entities.get_mut::<Player>(shooter).unwrap().input = InputFrame { seq: 1, strafe: 0, forward: 0, yaw: 0, buttons: BUTTON_FIRE, pitch: to_mrad(-0.8), view: 0, slot: 0, collective: 0, hands: None };
    game.world.shots.clear();
    fire_gun(&mut game.world, shooter, ak5());
    for _ in 0..10 {
        projectiles::step(&mut game.world, 1.0 / TICK_RATE as f32, Stage::Hands);
    }
    assert_eq!(game.world.entities.of::<crate::entities::Health>(target).hp, PLAYER_MAX_HP);
    let end = game.world.shots.last().expect("a shot was recorded");
    assert!(end.y.abs() < 20, "ends on the ground, y = {} cm", end.y);
    assert!(end.z < 0 && end.z > -2000, "a little ahead of the shooter: z = {} cm", end.z);
}

#[test]
fn a_shot_goes_where_the_shoulder_camera_crosshair_is() {
    let (mut game, shooter, _, _, _) = duel();
    // The pivot is to the right; a target whose centre is on that line is under the crosshair,
    // and one 5 m off to the side is not.
    game.world.entities.get_mut::<Player>(shooter).unwrap().input = InputFrame { seq: 1, strafe: 0, forward: 0, yaw: 0, buttons: BUTTON_FIRE, pitch: 0, view: 0, slot: 0, collective: 0, hands: None };
    let c = game.world.entities.of::<Player>(shooter).character;
    let pivot_y = c.position[1] + ON_FOOT_HEIGHT;
    let eye = [c.position[0], c.position[1] + EYE_HEIGHT, c.position[2]];
    let pivot = [c.position[0] + ON_FOOT_SHOULDER, pivot_y, c.position[2]];
    let dir = crosshair_dir(&game.world, shooter, 0, pivot, eye, look(0.0, 0.0), 100.0, 0);
    // At the target, 20 m off, the line from the eye crosses the camera's ray, to the right of it and above.
    let at = |t: f32| [eye[0] + dir[0] * t, eye[1] + dir[1] * t];
    assert!((at(20.0)[0] - (c.position[0] + ON_FOOT_SHOULDER)).abs() < 0.05, "x {}", at(20.0)[0]);
    assert!((at(20.0)[1] - pivot_y).abs() < 0.1, "y {}", at(20.0)[1]);
    assert!(dir[2] < -0.99, "still forwards: {dir:?}");
}

/// Puts `target` 4 m off with the crosshair `beside` metres to the right of their middle, chest high, and
/// fires four rounds at them from the hip.
fn fire_beside(beside: f32) -> (Game, u32) {
    let (mut game, shooter, target, mut seq, _) = duel();
    game.world.entities.get_mut::<Player>(target).unwrap().character.position = [100.0 + ON_FOOT_SHOULDER - beside, STANDING_Y, -4.0];
    for _ in 0..=MAX_REWIND_TICKS {
        game.step();
    }
    let pitch = -((ON_FOOT_HEIGHT - 0.3) / 4.0).atan();
    for _ in 0..4 {
        press(&mut game, shooter, &mut seq, BUTTON_FIRE, 0, pitch);
        hold_slot(&mut game, shooter, &mut seq, 0, 0, 8);
    }
    (game, target)
}

#[test]
fn up_close_an_arm_under_the_crosshair_is_the_arm_that_is_hit() {
    for beside in [0.3, -0.3, 0.4, -0.4] {
        let (game, target) = fire_beside(beside);
        assert_eq!(hp_of(&game, target), PLAYER_MAX_HP, "the torso is untouched, {beside} m off");
        assert!(wounds_of(&game, target).taken.iter().any(|&taken| taken > 0), "an arm is hurt, {beside} m off");
    }
}

#[test]
fn up_close_a_crosshair_beside_the_body_misses_it() {
    for beside in [0.6, -0.6] {
        let (game, target) = fire_beside(beside);
        assert_eq!(hp_of(&game, target), PLAYER_MAX_HP, "{beside} m off");
        assert!(wounds_of(&game, target).taken.iter().all(|&taken| taken == 0), "{beside} m off");
    }
}

/// Puts `target` 4 m off, `beside` metres to the right of the line straight ahead of the shooter's eye,
/// and fires four aimed rounds at their chest in first person.
fn fire_first_person(beside: f32) -> (Game, u32) {
    let (mut game, shooter, target, mut seq, _) = duel();
    game.world.entities.get_mut::<Player>(target).unwrap().character.position = [100.0 + beside, STANDING_Y, -4.0];
    for _ in 0..=MAX_REWIND_TICKS {
        game.step();
    }
    let pitch = -((EYE_HEIGHT - 0.3) / 4.0).atan();
    for _ in 0..4 {
        press(&mut game, shooter, &mut seq, BUTTON_FIRE | BUTTON_ALT | BUTTON_FIRST_PERSON, 0, pitch);
        hold_slot(&mut game, shooter, &mut seq, 0, 0, 8);
    }
    (game, target)
}

#[test]
fn in_first_person_a_shot_leaves_the_eye_along_the_look() {
    // The crosshair is on the line from the eye: a body straight ahead of it is hit up close,
    let (game, target) = fire_first_person(0.0);
    assert!(hp_of(&game, target) < PLAYER_MAX_HP, "straight ahead of the eye");
    // and one under where the shoulder camera's crosshair would be is not.
    let (game, target) = fire_first_person(ON_FOOT_SHOULDER);
    assert_eq!(hp_of(&game, target), PLAYER_MAX_HP, "on the shoulder's line");
    assert!(wounds_of(&game, target).taken.iter().all(|&taken| taken == 0), "on the shoulder's line");
}

/// Puts `target` 4 m off, `beside` metres to the right of the line straight ahead of the shooter, and
/// fires four rounds with the gun held where `barrel` says, the look straight ahead all the while.
fn fire_from_the_hands(beside: f32, barrel: ClientAim) -> (Game, u32) {
    let (mut game, shooter, target, mut seq, _) = duel();
    game.world.entities.get_mut::<Player>(target).unwrap().character.position = [100.0 + beside, STANDING_Y, -4.0];
    for _ in 0..=MAX_REWIND_TICKS {
        game.step();
    }
    for _ in 0..4 {
        for buttons in [BUTTON_FIRE | BUTTON_ALT, 0, 0, 0, 0, 0, 0, 0, 0] {
            game.handle(Command::Aim(shooter, barrel));
            press(&mut game, shooter, &mut seq, buttons, 0, 0.0);
        }
    }
    (game, target)
}

#[test]
fn a_gun_held_in_the_hands_fires_from_its_muzzle_along_its_barrel() {
    // Half a metre to the left of the shooter and level with the chest of someone standing there,
    // where neither the eye's line nor the shoulder camera's goes.
    let left = ClientAim { tag: C_AIM, x: -50, y: 30, z: -50, yaw: 0, pitch: 0, speed: 0 };
    let (game, target) = fire_from_the_hands(-0.5, left);
    assert!(hp_of(&game, target) < PLAYER_MAX_HP, "ahead of the muzzle");
    // The same muzzle with the barrel turned a quarter of a turn away hits nobody.
    let (game, target) = fire_from_the_hands(-0.5, ClientAim { yaw: to_tenth_mrad(-std::f32::consts::FRAC_PI_2), ..left });
    assert_eq!(hp_of(&game, target), PLAYER_MAX_HP, "beside the barrel");
    // And nobody who stands straight ahead of the eye, where the gun is not.
    let (game, target) = fire_from_the_hands(0.6, left);
    assert_eq!(hp_of(&game, target), PLAYER_MAX_HP, "ahead of the eye");
}

#[test]
fn a_gun_held_in_the_hands_is_not_scattered_from_the_hip_or_under_held_fire() {
    let (mut game, shooter, _, mut seq, _) = duel();
    // Level, and a little to the left of straight ahead: a line no whole milliradian names.
    let yaw = 0.01234;
    let barrel = ClientAim { tag: C_AIM, x: 0, y: 30, z: -50, yaw: to_tenth_mrad(yaw), pitch: 0, speed: 0 };
    // The trigger held with the aim button up, long enough for the cone of a gun aimed by the look to
    // have opened as far as it goes.
    let mut rounds = std::collections::BTreeMap::new();
    for _ in 0..ak5().cooldown_ticks * 12 {
        game.handle(Command::Aim(shooter, barrel));
        press(&mut game, shooter, &mut seq, BUTTON_FIRE, 0, 0.0);
        for spawn in &game.world.bullets {
            rounds.insert(spawn.id, [spawn.vx, spawn.vy, spawn.vz]);
        }
    }
    assert!(rounds.len() >= 8, "a burst was fired: {}", rounds.len());
    // Every round left along the barrel, to the centimetre a second its velocity is told in: the
    // gun's cone would have put them hundreds of those apart.
    let along = look(yaw, 0.0).map(|v| v * BULLET_SPEED * 100.0);
    for velocity in rounds.values() {
        for axis in 0..3 {
            assert!((f32::from(velocity[axis]) - along[axis]).abs() <= 2.0, "{velocity:?} along {along:?}");
        }
    }
}

#[test]
fn a_shotgun_held_in_the_hands_still_spreads_its_pellets() {
    let (mut game, shooter, _, mut seq, _) = duel();
    give(&mut game, shooter, 1, ITEM_SHOTGUN, 1);
    let barrel = ClientAim { tag: C_AIM, x: 0, y: 30, z: -50, yaw: 0, pitch: 0, speed: 0 };
    let mut ends = Vec::new();
    for buttons in [0, 0, BUTTON_FIRE, 0, 0, 0] {
        game.handle(Command::Aim(shooter, barrel));
        press(&mut game, shooter, &mut seq, buttons, 1, 0.0);
        ends.extend(game.world.shots.iter().filter(|shot| shot.shooter == shooter).map(|shot| (shot.weapon, [shot.x, shot.y, shot.z])));
    }
    let first = ends.iter().find(|(weapon, _)| *weapon == WEAPON_SHOTGUN).expect("the shotgun fired").1;
    let pellets: Vec<_> = ends.iter().filter(|(weapon, _)| *weapon == WEAPON_PELLET).collect();
    assert!(!pellets.is_empty(), "with its pellets");
    assert!(pellets.iter().any(|(_, end)| *end != first), "which land round the barrel's line, not all on it");
}

#[test]
fn a_muzzle_said_to_be_far_from_the_shooter_is_taken_as_within_their_reach() {
    // Ten metres out and under the ground, past someone standing four metres off: a muzzle there
    // would shoot away from them. Taken as two metres from the eye on the same line, which is chest
    // high in front of the shooter, it hits them.
    let (game, target) = fire_from_the_hands(0.0, ClientAim { tag: C_AIM, x: 0, y: -150, z: -1000, yaw: 0, pitch: 0, speed: 0 });
    assert!(hp_of(&game, target) < PLAYER_MAX_HP);
}

#[test]
fn a_player_who_stops_saying_where_their_gun_is_aims_by_their_look_again() {
    let (mut game, shooter, _, mut seq, _) = duel();
    game.handle(Command::Aim(shooter, ClientAim { tag: C_AIM, x: -50, y: 30, z: -50, yaw: 0, pitch: 0, speed: 0 }));
    hold(&mut game, shooter, &mut seq, 0.0, 0, BARREL_STALE_TICKS - 1);
    assert!(game.world.entities.of::<Player>(shooter).barrel.is_some(), "still held");
    hold(&mut game, shooter, &mut seq, 0.0, 0, 2);
    assert!(game.world.entities.of::<Player>(shooter).barrel.is_none(), "let go");
}

#[test]
fn a_hit_is_reported_to_the_shooter_and_the_victim_with_a_bearing() {
    let (mut game, shooter, target, _, _) = duel();
    game.world.entities.get_mut::<Player>(shooter).unwrap().character.position = [0.0, STANDING_Y, 0.0];
    game.world.entities.get_mut::<Player>(target).unwrap().character.position = [0.0, STANDING_Y, -20.0];
    crate::events::update(&mut game.world.entities.ecs);
    damage_entity(&mut game.world, target, Harm::new(30, Some(shooter), WEAPON_RIFLE));
    let hits = crate::game::feedback::hits(&game.world);
    assert_eq!(hits.len(), 2);
    // The shooter is straight ahead of nobody: from the victim at -20 the shooter is at +z.
    assert_eq!((hits[0].0, hits[0].1.role, hits[0].1.kind, hits[0].1.amount, hits[0].1.bearing, hits[0].1.target), (target, HIT_TAKEN, HIT_BODY, 30, Some(to_mrad(std::f32::consts::PI)), target));
    assert_eq!((hits[1].0, hits[1].1.role, hits[1].1.amount, hits[1].1.bearing, hits[1].1.target), (shooter, HIT_DEALT, 30, None, target));
    // The number belongs at the target's chest.
    assert_eq!(hits[1].1.z, to_cm(-20.0));
    // The finishing blow is a kill, and amounts are what was actually lost.
    crate::events::update(&mut game.world.entities.ecs);
    damage_entity(&mut game.world, target, Harm::new(255, Some(shooter), WEAPON_RIFLE));
    let hits = crate::game::feedback::hits(&game.world);
    let last = &hits[1].1;
    assert_eq!((last.role, last.kind, last.amount), (HIT_DEALT, HIT_KILL, PLAYER_MAX_HP - 30));
}

#[test]
fn hurting_yourself_reports_no_dealt_hit() {
    let (mut game, shooter, _, _, _) = duel();
    crate::events::update(&mut game.world.entities.ecs);
    damage_entity(&mut game.world, shooter, Harm::new(5, Some(shooter), WEAPON_RIFLE));
    let hits = crate::game::feedback::hits(&game.world);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].1.role, HIT_TAKEN);
    assert_eq!(hits[0].1.bearing, None);
}

#[test]
fn dead_players_do_not_fire_and_cannot_be_hit_until_they_respawn() {
    let (mut game, shooter, target, mut seq, mut seq_t) = duel();
    damage_entity(&mut game.world, target, Harm::new(PLAYER_MAX_HP, Some(shooter), WEAPON_RIFLE));
    let died: Vec<_> = game.world.happened::<crate::game::Died>().collect();
    assert_eq!(died.len(), 1);
    assert_eq!(died[0].killer, Some(shooter));
    // The dead hold fire at the shooter; nothing happens.
    hold(&mut game, target, &mut seq_t, std::f32::consts::PI, BUTTON_FIRE, 30);
    assert_eq!(game.world.entities.of::<crate::entities::Health>(shooter).hp, PLAYER_MAX_HP);
    // And are not hit again while down.
    hold(&mut game, shooter, &mut seq, 0.0, BUTTON_FIRE, 30);
    assert_eq!(game.world.entities.of::<Player>(target).score.deaths, 1);
    assert_eq!(game.world.entities.of::<Player>(shooter).score.kills, 1);

    // Back as a ghost, which gives itself up for a drop at an entry point.
    hold(&mut game, target, &mut seq_t, 0.0, 0, RESPAWN_TICKS + 1);
    assert!(!game.world.entities.alive(target), "a ghost is still dead");
    hold(&mut game, target, &mut seq_t, 0.0, BUTTON_CHUTE, 1);
    hold(&mut game, target, &mut seq_t, 0.0, 0, 2);
    assert!(game.world.entities.alive(target));
    assert_eq!(game.world.entities.of::<Health>(target).hp, PLAYER_MAX_HP);
}

#[test]
fn falling_out_of_the_world_is_a_death_with_no_killer() {
    let (mut game, shooter, target, _, mut seq_t) = duel();
    game.world.entities.get_mut::<Player>(target).unwrap().character.position[1] = KILL_Y - 1.0;
    hold(&mut game, target, &mut seq_t, 0.0, 0, 1);
    assert!(!game.world.entities.alive(target));
    assert_eq!(game.world.entities.of::<Player>(target).score.deaths, 1);
    assert_eq!(game.world.entities.of::<Player>(shooter).score.kills, 0);
}

#[test]
fn snapshots_carry_own_health_and_shot_events() {
    let mut game = game();
    let (shooter, mut inbox) = join(&mut game);
    game.world.entities.get_mut::<Player>(shooter).unwrap().character.position = [100.0, STANDING_Y, 0.0];
    let mut seq = 0;
    give(&mut game, shooter, 0, ITEM_AK5, 1);
    hold(&mut game, shooter, &mut seq, 0.0, BUTTON_FIRE, 6);
    settle(&mut game, shooter, &mut seq);
    let snapshots: Vec<Snapshot> = std::iter::from_fn(|| inbox.try_recv().ok())
        .filter_map(|out| match out {
            Outgoing::Datagram(bytes) => decode(&bytes),
            Outgoing::Reliable(_) => None,
        })
        .collect();
    assert!(!snapshots.is_empty());
    // Own health and hotbar come as the shooter's own components, whole when they change.
    let mine: Vec<_> = snapshots.iter().filter_map(|s| s.updates.iter().find(|update| update.id == shooter)).collect();
    assert!(mine[0].vitals.is_some() && mine[0].hotbar.is_some(), "the first brings them");
    assert!(mine.iter().filter_map(|update| update.vitals.as_ref()).all(|vitals| vitals.hp == PLAYER_MAX_HP));
    let hotbar = mine.iter().rev().find_map(|update| update.hotbar.as_ref()).unwrap();
    assert_eq!(hotbar.slots[0], ItemSlot { item: ITEM_AK5, count: 1, ammo: ak5().mag - 1 }, "own hotbar, with a round fired");
    let shots: Vec<_> = snapshots.iter().flat_map(|s| s.shots.iter()).collect();
    assert_eq!(shots.len(), 1, "one shot in six ticks at this cooldown, announced where it landed");
    assert_eq!(shots[0].weapon, WEAPON_BULLET);
    let bullets: Vec<_> = snapshots.iter().flat_map(|s| s.bullets.iter()).collect();
    assert!(!bullets.is_empty(), "a bullet leaving the gun is announced, once or twice");
    assert!(bullets.iter().all(|b| b.id == bullets[0].id && b.shooter == shooter && b.item == ITEM_AK5));
    assert_eq!(shots[0].shooter, bullets[0].id, "its end names the bullet");
}

/// The one car in the test world, and a player sitting in its driver seat.
fn driver_in_the_car(game: &mut Game) -> (u32, u32) {
    let (vid, _) = game.world.entities.all::<Vehicle>().next().expect("the test world places a jeep at the spawn point");
    let (id, inbox) = join(game);
    std::mem::forget(inbox);
    game.world.entities.get_mut::<Seats>(vid).unwrap()[0] = Some(id);
    game.world.entities.get_mut::<Player>(id).unwrap().seat = Some(crate::game::Seat { vehicle: vid, index: 0, remote: false, from: None });
    (vid, id)
}

#[test]
fn a_rocket_flies_and_bursts_on_the_target_and_hurts_it() {
    let (mut game, shooter, target, mut seq, _) = duel();
    // Down the sight a rocket flies along the look direction from the eye, so it is the target that stands in its line.
    game.world.entities.get_mut::<Player>(target).unwrap().character.position[0] = 100.0;
    game.world.entities.get_mut::<Player>(shooter).unwrap().input = InputFrame { seq: 0, strafe: 0, forward: 0, yaw: 0, buttons: BUTTON_ALT, pitch: 0, view: 0, slot: 0, collective: 0, hands: None };
    fire_rocket(&mut game.world, shooter, ITEM_CARL_GUSTAF);
    // 20 m at 45 m/s is under half a second.
    for _ in 0..40 {
        seq += 1;
        game.handle(Command::Input(shooter, 0, vec![InputFrame { seq, strafe: 0, forward: 0, yaw: 0, buttons: 0, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
        game.step();
        if game.world.entities.of::<crate::entities::Health>(target).hp < PLAYER_MAX_HP {
            break;
        }
    }
    let hp = game.world.entities.of::<crate::entities::Health>(target).hp;
    assert!(hp < PLAYER_MAX_HP, "the rocket landed");
    assert!(hp <= PLAYER_MAX_HP - 90, "a direct hit is nearly lethal: {hp}");
    assert!(game.world.in_flight().is_empty(), "a burst rocket is gone");
    assert_eq!(game.world.entities.of::<crate::entities::Health>(shooter).hp, PLAYER_MAX_HP, "20 m away is outside the blast");
}

#[test]
fn a_rocket_into_a_wall_next_to_you_hurts_you_and_credits_nobody() {
    let (mut game, shooter, _, mut seq, _) = duel();
    // Straight down at the feet: bursts a metre or so away.
    game.world.entities.get_mut::<Player>(shooter).unwrap().input = InputFrame { seq: 1, strafe: 0, forward: 0, yaw: 0, buttons: BUTTON_ALT, pitch: to_mrad(-1.4), view: 0, slot: 0, collective: 0, hands: None };
    fire_rocket(&mut game.world, shooter, ITEM_CARL_GUSTAF);
    for _ in 0..4 {
        seq += 1;
        game.handle(Command::Input(shooter, 0, vec![InputFrame { seq, strafe: 0, forward: 0, yaw: 0, buttons: 0, pitch: to_mrad(-1.4), view: 0, slot: 0, collective: 0, hands: None }]));
        game.step();
    }
    assert!(game.world.entities.of::<crate::entities::Health>(shooter).hp < PLAYER_MAX_HP, "hit by your own blast");
    assert_eq!(game.world.entities.of::<Player>(shooter).score.kills, 0);
}

#[test]
fn the_ak5_chips_a_vehicle_and_a_wreck_kills_the_crew() {
    let mut game = game();
    let (vid, driver) = driver_in_the_car(&mut game);
    let (shooter, _inbox) = join(&mut game);
    std::mem::forget(_inbox);
    give(&mut game, shooter, 0, ITEM_AK5, 1);
    let pose = game.world.physics.car_pose(vid).unwrap();
    game.world.entities.get_mut::<Player>(shooter).unwrap().character.position = [pose.position[0], STANDING_Y, pose.position[2] + 15.0];
    let mut seq = 0;
    hold(&mut game, shooter, &mut seq, 0.0, 0, 3);
    // The eye is above the roof; look a little down at the car.
    for _ in 0..3 {
        seq += 1;
        game.handle(Command::Input(shooter, 0, vec![InputFrame { seq, strafe: 0, forward: 0, yaw: 0, buttons: BUTTON_FIRE, pitch: to_mrad(-0.05), view: 0, slot: 0, collective: 0, hands: None }]));
        game.step();
    }
    let max = shared::protocol::vehicle_hp(shared::protocol::KIND_JEEP);
    settle(&mut game, shooter, &mut seq);
    assert_eq!(game.world.entities.of::<Health>(vid).hp, max - (ak5().damage / 4).max(1));

    damage_vehicle(&mut game.world, vid, max, Some(shooter));
    assert!(game.world.entities.dead(vid));
    // It burns a while before it goes up, and the crew is still in it, alive, with the time to get out.
    game.step();
    assert!(game.world.entities.alive(driver) && !game.world.entities.of::<Seats>(vid).vacant(), "the driver has the time to get out");
    assert!(!game.world.shots.iter().any(|shot| shot.weapon == WEAPON_WRECK), "and it has not gone up yet");
    go_up(&mut game, vid);
    assert!(game.world.entities.of::<Seats>(vid).vacant(), "the crew is out of their seats");
    assert!(!game.world.entities.alive(driver), "and dead");
    assert_eq!(game.world.entities.of::<Player>(shooter).score.kills, 1, "the credit goes to whoever wrecked it");
}

#[test]
fn a_round_on_a_vehicle_shows_its_number_where_it_struck_not_in_the_middle() {
    let mut game = game();
    let (vid, _driver) = driver_in_the_car(&mut game);
    let (shooter, mut inbox) = join(&mut game);
    give(&mut game, shooter, 0, ITEM_AK5, 1);
    let pose = game.world.physics.car_pose(vid).unwrap();
    game.world.entities.get_mut::<Player>(shooter).unwrap().character.position = [pose.position[0], STANDING_Y, pose.position[2] + 15.0];
    let mut seq = 0;
    hold(&mut game, shooter, &mut seq, 0.0, 0, 3);
    while inbox.try_recv().is_ok() {}
    for _ in 0..3 {
        seq += 1;
        game.handle(Command::Input(shooter, 0, vec![InputFrame { seq, strafe: 0, forward: 0, yaw: 0, buttons: BUTTON_FIRE, pitch: to_mrad(-0.05), view: 0, slot: 0, collective: 0, hands: None }]));
        game.step();
    }
    settle(&mut game, shooter, &mut seq);
    let mut dealt = Vec::new();
    while let Ok(outgoing) = inbox.try_recv() {
        if let Outgoing::Reliable(bytes) = outgoing
            && shared::protocol::peek_tag(&bytes) == Some(shared::protocol::S_HIT)
        {
            let hit = decode::<shared::protocol::Hit>(&bytes).unwrap();
            if hit.role == HIT_DEALT && hit.target == vid {
                dealt.push(hit.z);
            }
        }
    }
    assert!(!dealt.is_empty(), "the shooter is told of the hit");
    // The rounds came from +z, so they struck the near end of the car, a metre or more from its middle.
    let pose = game.world.physics.car_pose(vid).unwrap();
    for z in dealt {
        let near = z as f32 / 100.0 - pose.position[2];
        assert!(near > 1.0, "the number is on the side the round struck, {near} m from the middle");
    }
}

/// Steps `game` until vehicle `vid`, whose health is gone, has burnt its `DOOM_TICKS` and gone up: what
/// it did that tick can be read as it is left.
fn go_up(game: &mut Game, vid: u32) {
    for _ in 0..=DOOM_TICKS {
        if !game.world.entities.has::<crate::game::Doomed>(vid) {
            break;
        }
        game.step();
    }
    assert!(game.world.entities.has::<Wreck>(vid), "it has gone up");
}

#[test]
fn a_wreck_tumbles_as_it_is_thrown_up() {
    let mut game = game();
    let (vid, _driver) = driver_in_the_car(&mut game);
    damage_vehicle(&mut game.world, vid, 255, None);
    go_up(&mut game, vid);
    let motion = game.world.physics.car_motion(vid).unwrap();
    let spin = vec3::length(motion.angvel);
    assert!(spin > 3.0, "a wreck is sent turning over, not just straight up (spin {spin})");
    assert!(motion.linvel[1] > 5.0);
}

#[test]
fn a_wreck_cannot_be_boarded_and_comes_back_whole() {
    let mut game = game();
    let (vid, _driver) = driver_in_the_car(&mut game);
    damage_vehicle(&mut game.world, vid, 255, None);
    assert!(game.world.entities.dead(vid));
    let (id, inbox) = join(&mut game);
    std::mem::forget(inbox);
    let pose = game.world.physics.car_pose(vid).unwrap();
    game.world.entities.get_mut::<Player>(id).unwrap().character.position = [pose.position[0] + 2.0, STANDING_Y, pose.position[2]];
    let mut seq = 0;
    hold(&mut game, id, &mut seq, 0.0, 0, 3);
    hold(&mut game, id, &mut seq, 0.0, BUTTON_USE, 1);
    hold(&mut game, id, &mut seq, 0.0, 0, 3);
    assert!(game.world.entities.of::<Player>(id).seat.is_none(), "nobody boards a wreck");

    for _ in 0..DOOM_TICKS + WRECK_TICKS {
        game.step();
    }
    assert!(!game.world.entities.dead(vid));
    assert_eq!(game.world.entities.of::<Health>(vid).hp, shared::protocol::vehicle_hp(shared::protocol::KIND_JEEP));
    assert!(!game.world.entities.has::<Wreck>(vid), "and is no wreck any more");
}

#[test]
fn a_rocket_in_flight_is_in_the_snapshot() {
    let (mut game, shooter, _, mut seq, _) = duel();
    game.world.entities.get_mut::<Player>(shooter).unwrap().input = InputFrame { seq: 0, strafe: 0, forward: 0, yaw: 0, buttons: BUTTON_ALT, pitch: 0, view: 0, slot: 0, collective: 0, hands: None };
    fire_rocket(&mut game.world, shooter, ITEM_CARL_GUSTAF);
    hold(&mut game, shooter, &mut seq, 0.0, 0, 1);
    let rockets = game.seen_projectiles();
    assert_eq!(rockets.len(), 1);
    let (kind, z, vz) = (rockets[0].1.projectile.as_ref().unwrap().kind, rockets[0].1.place.unwrap().z, rockets[0].1.velocity.unwrap().vz);
    assert_eq!(kind, PROJECTILE_ROCKET);
    assert!(z < 0, "flying towards -Z from the shooter at z = 0: {z}");
    // The motor has pushed it past its launch speed, straight ahead, and no further than its top speed.
    let speed = -(vz as f32) / 100.0;
    assert!(speed > ROCKET_SPEED && speed <= ROCKET_MAX_SPEED, "{vz}");
}

/// The target steps 5 m aside, then the shooter fires a frame whose picture was `lag` ticks old.
/// Returns the target's health afterwards.
fn shoot_at_a_target_that_has_moved(lag: u32) -> u8 {
    let (mut game, shooter, target, mut seq, _) = duel();
    for _ in 0..3 {
        game.step();
    }
    let tick_before = game.world.tick;
    game.world.entities.get_mut::<Player>(target).unwrap().character.position = [105.0, STANDING_Y, -20.0];
    hold(&mut game, shooter, &mut seq, 0.0, 0, 4);
    // The picture on the shooter's screen was `lag` ticks behind the server.
    let view = game.world.tick.wrapping_sub(lag);
    assert!(view <= tick_before + 8, "the test means to look at a moment around the move");
    seq += 1;
    game.handle(Command::Input(shooter, 0, vec![InputFrame { seq, strafe: 0, forward: 0, yaw: 0, buttons: BUTTON_FIRE, pitch: to_mrad(aim_for(&game, shooter, 0)), view: view as u16, slot: 0, collective: 0, hands: None }]));
    settle(&mut game, shooter, &mut seq);
    game.world.entities.of::<crate::entities::Health>(target).hp
}

#[test]
fn a_shot_hits_where_the_shooter_saw_the_target() {
    // Seen 10 ticks ago, when the target still stood in line, and the round (about five ticks over 20 m)
    // was there before the target stepped aside as the shooter saw it.
    assert_eq!(shoot_at_a_target_that_has_moved(10), PLAYER_MAX_HP - ak5().damage);
    // Seen right now, the target is 5 m to the side.
    assert_eq!(shoot_at_a_target_that_has_moved(0), PLAYER_MAX_HP);
}

#[test]
fn rewinding_is_capped_and_never_forwards() {
    assert_eq!(rewind_ticks(1000, 1000), 0);
    assert_eq!(rewind_ticks(1000, 994), 6);
    assert_eq!(rewind_ticks(1000, 900), MAX_REWIND_TICKS, "a very old picture is capped");
    assert_eq!(rewind_ticks(1000, 1010), 0, "a picture from the future is no picture");
    // The wire carries the tick modulo 65536.
    assert_eq!(rewind_ticks(65_540, 65_534), 6);
    assert_eq!(rewind_ticks(70_000, (69_994 % 65_536) as u16), 6);
}

#[test]
fn an_empty_hand_does_nothing() {
    let (mut game, shooter, target, mut seq, _) = duel();
    give(&mut game, shooter, 4, ITEM_NONE, 0);
    hold_slot(&mut game, shooter, &mut seq, BUTTON_FIRE, 4, 10);
    assert_eq!(game.world.entities.of::<crate::entities::Health>(target).hp, PLAYER_MAX_HP);
    assert!(game.world.shots.is_empty());
}

fn hold_slot(game: &mut Game, id: u32, seq: &mut u32, buttons: u32, slot: u8, ticks: u32) {
    for _ in 0..ticks {
        press(game, id, seq, buttons, slot, aim_for(game, id, slot as usize));
    }
}

#[test]
fn the_revolver_needs_a_press_per_shot_and_hits_hard() {
    let (mut game, shooter, target, mut seq, _) = duel();
    give(&mut game, shooter, 1, ITEM_REVOLVER, 1);
    let revolver = def(ITEM_REVOLVER).unwrap();
    // Held down for a second: still one shot.
    hold_slot(&mut game, shooter, &mut seq, BUTTON_FIRE, 1, TICK_RATE);
    assert_eq!(game.world.entities.of::<crate::entities::Health>(target).hp, PLAYER_MAX_HP - revolver.damage);
    assert_eq!(game.world.entities.of::<Player>(shooter).hands.hotbar[1].ammo, revolver.mag - 1);
    // Let go and press again once the hammer is back.
    hold_slot(&mut game, shooter, &mut seq, 0, 1, revolver.cooldown_ticks);
    hold_slot(&mut game, shooter, &mut seq, BUTTON_FIRE, 1, 1);
    hold_slot(&mut game, shooter, &mut seq, 0, 1, 12);
    assert_eq!(game.world.entities.of::<crate::entities::Health>(target).hp, PLAYER_MAX_HP - 2 * revolver.damage);
    assert!(game.world.shots.iter().all(|shot| shot.weapon == WEAPON_REVOLVER) || game.world.shots.is_empty());
}

#[test]
fn a_scoped_sniper_shot_goes_true_along_the_look_direction() {
    let (mut game, shooter, target, mut seq, _) = duel();
    let sniper = def(ITEM_SNIPER).unwrap();
    give(&mut game, shooter, 1, ITEM_SNIPER, 1);
    // Straight ahead of the eye, not off to the side where the over-the-shoulder crosshair
    // would find a target.
    game.world.entities.get_mut::<Player>(target).unwrap().character.position = [100.0, STANDING_Y, -20.0];
    // Long enough that no rewound picture still has it anywhere else.
    hold(&mut game, shooter, &mut seq, 0.0, 0, MAX_REWIND_TICKS + 1);
    press(&mut game, shooter, &mut seq, BUTTON_ALT | BUTTON_FIRE, 1, 0.0);
    // A round in flight, not an instant hit.
    assert_eq!(game.world.entities.of::<crate::entities::Health>(target).hp, PLAYER_MAX_HP);
    assert!(game.world.in_flight().values().any(|r| r.kind == PROJECTILE_BULLET));
    // 20 m at twice a tank shell's speed is a handful of ticks.
    let mut landed = false;
    for _ in 0..TICK_RATE / 4 {
        press(&mut game, shooter, &mut seq, BUTTON_ALT, 1, 0.0);
        landed |= game.world.shots.iter().any(|shot| shot.weapon == WEAPON_BULLET);
    }
    assert!(landed);
    // Straight ahead of the eye is the head: double damage, and a headshot kill.
    let expected = PLAYER_MAX_HP.saturating_sub(sniper.damage * 2);
    assert_eq!(game.world.entities.of::<crate::entities::Health>(target).hp, expected);
    assert_eq!(game.world.entities.of::<Player>(shooter).hands.hotbar[1].ammo, sniper.mag - 1);
}

#[test]
fn an_aimed_ak5_shot_leaves_the_eye_along_the_look_as_its_scope_shows() {
    // Straight ahead of the eye, where the lens of its scope looks: hit.
    let (mut game, shooter, target, mut seq, _) = duel();
    game.world.entities.get_mut::<Player>(target).unwrap().character.position = [100.0, STANDING_Y, -20.0];
    hold(&mut game, shooter, &mut seq, 0.0, 0, MAX_REWIND_TICKS + 1);
    press(&mut game, shooter, &mut seq, BUTTON_ALT | BUTTON_FIRE, 0, 0.0);
    for _ in 0..12 {
        press(&mut game, shooter, &mut seq, BUTTON_ALT, 0, 0.0);
    }
    assert!(wounds_of(&game, target).taken.iter().any(|&taken| taken > 0), "straight ahead of the eye");
    // Where the over-the-shoulder crosshair would find one, off to the side: missed.
    let (mut game, shooter, target, mut seq, _) = duel();
    press(&mut game, shooter, &mut seq, BUTTON_ALT | BUTTON_FIRE, 0, AIM_20M);
    for _ in 0..12 {
        press(&mut game, shooter, &mut seq, BUTTON_ALT, 0, AIM_20M);
    }
    assert_eq!(hp_of(&game, target), PLAYER_MAX_HP, "on the shoulder's line");
    assert!(wounds_of(&game, target).taken.iter().all(|&taken| taken == 0), "on the shoulder's line");
}

#[test]
fn aiming_tightens_a_bots_or_a_shotguns_spread_and_one_arm_widens_it() {
    let shotgun = def(ITEM_SHOTGUN).unwrap();
    assert_eq!(effective_spread(shotgun, 0, false), shotgun.spread);
    assert_eq!(effective_spread(shotgun, BUTTON_ALT | BUTTON_FIRE, false), shotgun.spread * AIM_SPREAD_SCALE);
    // Held in one hand it wanders wider, and aiming does not steady it.
    assert_eq!(effective_spread(shotgun, BUTTON_ALT, true), shotgun.spread + ONE_ARM_SPREAD);
}

#[test]
fn a_players_held_fire_goes_true_along_the_look_from_the_hip() {
    let (mut game, shooter, _, mut seq, _) = duel();
    // First person, so the crosshair's line is the eye's and every round goes along the look.
    let mut rounds = std::collections::BTreeMap::new();
    for _ in 0..ak5().cooldown_ticks * 12 {
        press(&mut game, shooter, &mut seq, BUTTON_FIRE | BUTTON_FIRST_PERSON, 0, 0.0);
        for spawn in &game.world.bullets {
            rounds.insert(spawn.id, [spawn.vx, spawn.vy, spawn.vz]);
        }
    }
    assert!(rounds.len() >= 8, "a burst was fired: {}", rounds.len());
    let along = look(0.0, 0.0).map(|v| v * BULLET_SPEED * 100.0);
    for velocity in rounds.values() {
        for axis in 0..3 {
            assert!((f32::from(velocity[axis]) - along[axis]).abs() <= 2.0, "{velocity:?} along {along:?}");
        }
    }
}

#[test]
fn aim_without_a_scoped_gun_changes_nothing() {
    let (mut game, shooter, target, mut seq, _) = duel();
    // The revolver has no scope: aim held leaves the over-the-shoulder crosshair, which finds the
    // target the duel sets up to the side.
    give(&mut game, shooter, 0, ITEM_REVOLVER, 1);
    let pitch = aim_for(&game, shooter, 0);
    press(&mut game, shooter, &mut seq, BUTTON_ALT | BUTTON_FIRE, 0, pitch);
    settle(&mut game, shooter, &mut seq);
    assert!(game.world.entities.of::<crate::entities::Health>(target).hp < PLAYER_MAX_HP);
}

#[test]
fn a_gun_runs_dry_reloads_and_fires_again() {
    let (mut game, shooter, target, mut seq, _) = duel();
    game.world.entities.get_mut::<Player>(shooter).unwrap().hands.hotbar[0].ammo = 1;
    hold(&mut game, shooter, &mut seq, 0.0, BUTTON_FIRE, 1);
    assert_eq!(game.world.entities.of::<Player>(shooter).hands.hotbar[0].ammo, 0);
    settle(&mut game, shooter, &mut seq);
    let hp = game.world.entities.of::<crate::entities::Health>(target).hp;
    // Dry: pulling the trigger starts a reload instead of a shot.
    hold(&mut game, shooter, &mut seq, 0.0, BUTTON_FIRE, ak5().cooldown_ticks + 1);
    assert_eq!(game.world.entities.of::<crate::entities::Health>(target).hp, hp);
    assert!(game.world.entities.of::<Player>(shooter).hands.reload_left > 0);
    hold(&mut game, shooter, &mut seq, 0.0, 0, ak5().reload_ticks + 1);
    assert_eq!(game.world.entities.of::<Player>(shooter).hands.hotbar[0].ammo, ak5().mag);
    hold(&mut game, shooter, &mut seq, 0.0, BUTTON_FIRE, 1);
    settle(&mut game, shooter, &mut seq);
    assert_eq!(game.world.entities.of::<crate::entities::Health>(target).hp, hp - ak5().damage);
}

#[test]
fn switching_slots_drops_a_reload() {
    let (mut game, shooter, _, mut seq, _) = duel();
    game.world.entities.get_mut::<Player>(shooter).unwrap().hands.hotbar[0].ammo = 3;
    hold_slot(&mut game, shooter, &mut seq, BUTTON_RELOAD, 0, 2);
    assert!(game.world.entities.of::<Player>(shooter).hands.reload_left > 0);
    hold_slot(&mut game, shooter, &mut seq, 0, 3, 1);
    assert_eq!(game.world.entities.of::<Player>(shooter).hands.reload_left, 0);
    assert_eq!(game.world.entities.of::<Player>(shooter).hands.hotbar[0].ammo, 3, "it never finished");
}

#[test]
fn a_grenade_arcs_falls_and_bursts_when_the_fuse_is_out() {
    let (mut game, shooter, target, mut seq, _) = duel();
    give(&mut game, shooter, 2, ITEM_GRENADE, 2);
    // Thrown level at a target 20 m away: it lands short of them, then the fuse takes it.
    hold_slot(&mut game, shooter, &mut seq, BUTTON_FIRE, 2, 1);
    assert_eq!(game.world.entities.of::<Player>(shooter).hands.hotbar[2].count, 1, "one thrown");
    assert_eq!(game.world.in_flight().len(), 1);
    let grenade = *game.world.in_flight().values().next().unwrap();
    assert_eq!(grenade.kind, PROJECTILE_GRENADE);
    hold_slot(&mut game, shooter, &mut seq, 0, 2, 20);
    let grenade = *game.world.in_flight().values().next().expect("still in flight");
    assert!(grenade.position[1] < 3.0, "gravity pulls it down: y = {}", grenade.position[1]);
    hold_slot(&mut game, shooter, &mut seq, 0, 2, GRENADE_FUSE_TICKS);
    assert!(game.world.in_flight().is_empty(), "burst");
    assert!(game.world.shots.iter().any(|s| s.weapon == WEAPON_GRENADE) || game.world.entities.of::<crate::entities::Health>(target).hp <= PLAYER_MAX_HP);
}

/// Throws a grenade from the hand `hand` says (a headset's), looking straight ahead all the while,
/// and answers the grenade as it was the tick it left.
fn throw_from_the_hand(hand: ClientAim) -> Flying {
    let (mut game, shooter, _, mut seq, _) = duel();
    give(&mut game, shooter, 2, ITEM_GRENADE, 2);
    for buttons in [BUTTON_FIRE, 0, 0, 0] {
        game.handle(Command::Aim(shooter, hand));
        press(&mut game, shooter, &mut seq, buttons, 2, 0.0);
        if let Some(grenade) = game.world.in_flight().into_values().next() {
            return grenade;
        }
    }
    panic!("nothing was thrown");
}

#[test]
fn a_grenade_leaves_a_throwing_hand_the_way_and_as_fast_as_it_moves_and_drops_from_one_that_only_opens() {
    // The hand half a metre to the left and level with the chest, swung to the right at 8 m/s, while
    // the look is straight ahead (-Z).
    let swung = ClientAim { tag: C_AIM, x: -50, y: 30, z: -30, yaw: to_tenth_mrad(-std::f32::consts::FRAC_PI_2), pitch: 0, speed: 800 };
    let grenade = throw_from_the_hand(swung);
    assert_eq!(grenade.kind, PROJECTILE_GRENADE);
    assert!((grenade.position[0] - 99.5).abs() < 0.2 && (grenade.position[2] + 0.3).abs() < 0.2, "from the hand: {:?}", grenade.position);
    assert!((grenade.velocity[0] - 8.0).abs() < 0.3 && grenade.velocity[2].abs() < 0.3, "to the right at 8 m/s: {:?}", grenade.velocity);
    // A hand that only opens lets it fall where it is.
    let grenade = throw_from_the_hand(ClientAim { speed: 0, ..swung });
    assert!(grenade.velocity[0].abs() < 0.3 && grenade.velocity[2].abs() < 0.3, "dropped: {:?}", grenade.velocity);
    // And nobody throws faster than an arm can.
    let grenade = throw_from_the_hand(ClientAim { speed: 6000, ..swung });
    assert!(vec3::length(grenade.velocity) <= GRENADE_THROW_MAX + 0.5, "{:?}", grenade.velocity);
}

#[test]
fn a_flare_leaves_the_pistol_in_the_hand_along_its_barrel() {
    let (mut game, shooter, _, mut seq, _) = duel();
    give(&mut game, shooter, 2, ITEM_FLARE, 2);
    // The pistol held out to the left, pointed straight up, while the look is level and ahead.
    let up = ClientAim { tag: C_AIM, x: -50, y: 30, z: -30, yaw: 0, pitch: to_tenth_mrad(1.4), speed: 0 };
    for buttons in [BUTTON_FIRE, 0, 0, 0] {
        game.handle(Command::Aim(shooter, up));
        press(&mut game, shooter, &mut seq, buttons, 2, 0.0);
    }
    let flare = game.world.in_flight().into_values().find(|flying| flying.kind == PROJECTILE_FLARE).expect("fired");
    assert!(flare.position[0] < 99.7, "from the hand on the left: {:?}", flare.position);
    assert!(flare.velocity[1] > 4.0 * flare.velocity[2].abs(), "up along the barrel: {:?}", flare.velocity);
}

#[test]
fn a_grenade_at_your_feet_hurts_and_one_beside_a_target_kills_them() {
    let (mut game, shooter, target, _, _) = duel();
    let at = game.world.entities.of::<Player>(target).character.position;
    let id = game.world.alloc_id();
    game.world.launch_as(id, Flying { kind: PROJECTILE_GRENADE, owner: shooter, source: 0, position: [at[0] + 1.0, at[1], at[2]], velocity: [0.0; 3], ttl: 1, item: 0, back: 0, flown: 0.0, hits: None });
    game.step();
    assert!(game.world.in_flight().is_empty());
    assert!(game.world.entities.of::<crate::entities::Health>(target).hp < PLAYER_MAX_HP - 50, "{}", game.world.entities.of::<crate::entities::Health>(target).hp);
    assert_eq!(game.world.entities.of::<crate::entities::Health>(shooter).hp, PLAYER_MAX_HP, "20 m clear of the blast");
}

#[test]
fn a_flare_gun_spends_a_flare_and_fires_it() {
    let (mut game, shooter, _, mut seq, _) = duel();
    give(&mut game, shooter, 2, ITEM_FLARE, 2);
    hold_slot(&mut game, shooter, &mut seq, BUTTON_FIRE, 2, 1);
    assert_eq!(game.world.entities.of::<Player>(shooter).hands.hotbar[2].count, 1, "one fired");
    let flare = *game.world.in_flight().values().next().expect("in flight");
    assert_eq!(flare.kind, PROJECTILE_FLARE);
    // Aimed level, it still goes up steeply.
    let speed = vec3::length(flare.velocity);
    assert!((flare.velocity[1] / speed - FLARE_LOFT.sin()).abs() < 0.02, "{:?}", flare.velocity);
    assert!(game.world.shots.iter().any(|s| s.weapon == WEAPON_FLARE && s.shooter == shooter));
}

#[test]
fn a_carl_gustaf_fires_three_rockets_a_reload_apart_and_is_gone() {
    let (mut game, shooter, _, mut seq, _) = duel();
    give(&mut game, shooter, 2, ITEM_CARL_GUSTAF, def(ITEM_CARL_GUSTAF).unwrap().stack);
    let cooldown = def(ITEM_CARL_GUSTAF).unwrap().cooldown_ticks;
    let mut launched = 0;
    for left in (0..3).rev() {
        let before = game.world.in_flight().len();
        hold_slot(&mut game, shooter, &mut seq, BUTTON_FIRE | BUTTON_ALT, 2, 1);
        launched += game.world.in_flight().len() - before;
        assert_eq!(game.world.entities.of::<Player>(shooter).hands.hotbar[2].count, left);
        // Held, or pressed again before the next round is loaded, it does not fire.
        hold_slot(&mut game, shooter, &mut seq, 0, 2, 1);
        hold_slot(&mut game, shooter, &mut seq, BUTTON_FIRE, 2, 1);
        assert_eq!(game.world.entities.of::<Player>(shooter).hands.hotbar[2].count, left);
        hold_slot(&mut game, shooter, &mut seq, 0, 2, cooldown);
    }
    assert_eq!(game.world.entities.of::<Player>(shooter).hands.hotbar[2].item, ITEM_NONE, "the empty tube is dropped");
    assert_eq!(launched, 3, "a rocket for every round");
}

#[test]
fn a_carl_gustaf_launch_is_announced_where_the_rocket_leaves() {
    let (mut game, shooter, _, _, _) = duel();
    game.world.entities.get_mut::<Player>(shooter).unwrap().input = InputFrame { seq: 0, strafe: 0, forward: 0, yaw: 0, buttons: BUTTON_ALT, pitch: 0, view: 0, slot: 0, collective: 0, hands: None };
    game.world.shots.clear();
    fire_rocket(&mut game.world, shooter, ITEM_CARL_GUSTAF);
    let shot = game.world.shots.iter().find(|s| s.weapon == WEAPON_LAUNCHER).expect("the launch is announced");
    let (&id, &rocket) = game.world.in_flight().iter().find(|(_, p)| p.kind == PROJECTILE_ROCKET).expect("in flight");
    assert_eq!(shot.shooter, shooter);
    assert_eq!([shot.x, shot.y, shot.z], rocket.position.map(to_cm));
    // Its blast is the launcher's, harder than a helicopter rocket's.
    assert_eq!(game.world.entities.get::<projectiles::Burst>(id).unwrap().damage, f32::from(def(ITEM_CARL_GUSTAF).unwrap().damage));
    assert_eq!(projectiles::burst_for(PROJECTILE_ROCKET, 0).unwrap().damage, ROCKET_DAMAGE);
}

#[test]
fn a_flare_climbs_then_sinks_slowly_and_burns_out_in_the_air() {
    let (mut game, shooter, target, _, _) = duel();
    let id = game.world.alloc_id();
    game.world.launch_as(id, Flying { kind: PROJECTILE_FLARE, owner: shooter, source: 0, position: [100.0, 2.0, 10.0], velocity: [5.0, FLARE_SPEED, 0.0], ttl: FLARE_BURN_TICKS, item: 0, back: 0, flown: 0.0, hits: None });
    let mut top = 0.0f32;
    let mut ticks = 0;
    while game.world.in_flight()[&id].velocity[1] > 0.0 {
        game.step();
        ticks += 1;
        top = top.max(game.world.in_flight()[&id].position[1]);
    }
    assert!(top > 50.0, "it climbs high: {top}");
    // Under its parachute it sinks no faster than `FLARE_SINK` and its drift dies away.
    for _ in 0..2 * TICK_RATE {
        game.step();
        ticks += 1;
    }
    let hanging = game.world.in_flight()[&id];
    assert!((hanging.velocity[1] + FLARE_SINK).abs() < 1e-3, "sinks at {}", hanging.velocity[1]);
    assert!(hanging.velocity[0].abs() < 0.5, "drift dies away: {}", hanging.velocity[0]);
    assert!(hanging.position[1] > top - 2.0 * FLARE_SINK - 2.0, "slowly: {} from {top}", hanging.position[1]);
    for _ in ticks..FLARE_BURN_TICKS - 1 {
        game.step();
    }
    let last = game.world.in_flight()[&id];
    assert!(last.position[1] > 10.0 && last.velocity[1] < 0.0, "still hanging just before it burns out: {last:?}");
    game.step();
    assert!(!game.world.in_flight().contains_key(&id), "burnt out");
    assert_eq!(game.world.entities.of::<crate::entities::Health>(target).hp, PLAYER_MAX_HP, "light, not harm");
}

#[test]
fn a_flare_that_comes_down_burns_where_it_lands() {
    let (mut game, shooter, _, _, _) = duel();
    let id = game.world.alloc_id();
    game.world.launch_as(id, Flying { kind: PROJECTILE_FLARE, owner: shooter, source: 0, position: [100.0, 3.0, 10.0], velocity: [0.0, -1.0, 0.0], ttl: FLARE_BURN_TICKS, item: 0, back: 0, flown: 0.0, hits: None });
    let mut ticks = 0;
    while game.world.in_flight()[&id].velocity != [0.0; 3] {
        game.step();
        ticks += 1;
        assert!(ticks < 3 * TICK_RATE, "still falling");
    }
    let landed = game.world.in_flight()[&id].position;
    assert!(landed[1] < 1.0, "on the ground: {landed:?}");
    for _ in 0..TICK_RATE {
        game.step();
    }
    assert_eq!(game.world.in_flight()[&id].position, landed, "it burns where it lies");
}

#[test]
fn a_bandage_heals_after_a_pause_and_is_used_up() {
    let (mut game, shooter, _, mut seq, _) = duel();
    give(&mut game, shooter, 3, ITEM_BANDAGE, 1);
    game.world.entities.get_mut::<crate::entities::Health>(shooter).unwrap().hp = 30;
    hold_slot(&mut game, shooter, &mut seq, BUTTON_FIRE, 3, 1);
    assert_eq!(game.world.entities.of::<crate::entities::Health>(shooter).hp, 30, "not yet");
    assert!(game.world.entities.of::<Player>(shooter).hands.channel_left > 0);
    hold_slot(&mut game, shooter, &mut seq, 0, 3, BANDAGE_TICKS + 1);
    assert_eq!(game.world.entities.of::<crate::entities::Health>(shooter).hp, 30 + def(ITEM_BANDAGE).unwrap().damage);
    assert_eq!(game.world.entities.of::<Player>(shooter).hands.hotbar[3], ItemSlot { item: ITEM_NONE, count: 0, ammo: 0 });
}

#[test]
fn being_hit_spoils_a_bandage_and_full_health_does_not_start_one() {
    let (mut game, shooter, target, mut seq, _) = duel();
    give(&mut game, shooter, 3, ITEM_BANDAGE, 2);
    hold_slot(&mut game, shooter, &mut seq, BUTTON_FIRE, 3, 1);
    assert_eq!(game.world.entities.of::<Player>(shooter).hands.channel_left, 0, "nothing to heal");

    game.world.entities.get_mut::<crate::entities::Health>(shooter).unwrap().hp = 50;
    hold_slot(&mut game, shooter, &mut seq, 0, 3, 5);
    hold_slot(&mut game, shooter, &mut seq, BUTTON_FIRE, 3, 1);
    assert!(game.world.entities.of::<Player>(shooter).hands.channel_left > 0);
    damage_entity(&mut game.world, shooter, Harm::new(5, Some(target), WEAPON_RIFLE));
    assert_eq!(game.world.entities.of::<Player>(shooter).hands.channel_left, 0);
    hold_slot(&mut game, shooter, &mut seq, 0, 3, BANDAGE_TICKS + 1);
    assert_eq!(game.world.entities.of::<crate::entities::Health>(shooter).hp, 45);
    assert_eq!(game.world.entities.of::<Player>(shooter).hands.hotbar[3].count, 2, "not spent");
}

#[test]
fn a_drop_at_an_entry_point_starts_with_the_standard_loadout() {
    let (mut game, shooter, target, mut seq, mut seq_t) = duel();
    give(&mut game, target, 4, ITEM_BANDAGE, 2);
    damage_entity(&mut game.world, target, Harm::new(PLAYER_MAX_HP, Some(shooter), WEAPON_RIFLE));
    hold(&mut game, target, &mut seq_t, 0.0, 0, RESPAWN_TICKS + 1);
    hold(&mut game, target, &mut seq_t, 0.0, BUTTON_CHUTE, 1);
    hold(&mut game, target, &mut seq_t, 0.0, 0, 2);
    assert!(game.world.entities.alive(target));
    let hotbar = game.world.entities.of::<Player>(target).hands.hotbar;
    assert_eq!(hotbar, starting_hotbar());
    let items: Vec<u8> = hotbar.iter().map(|slot| slot.item).collect();
    assert_eq!(items, [ITEM_AK5, ITEM_SNIPER, ITEM_FLARE, ITEM_DRONE, ITEM_BRICKS]);
    assert_eq!(hotbar[0].ammo, def(ITEM_AK5).unwrap().mag, "magazines are full");
    assert_eq!(hotbar[2].count, def(ITEM_FLARE).unwrap().stack, "a full stack of flares");
    let _ = &mut seq;
}
#[test]
fn a_chosen_loadout_is_held_on_joining_and_again_after_a_drop_at_an_entry_point() {
    let mut game = game();
    let (outbox, _inbox) = mpsc::channel(4096);
    let (reply, mut id) = tokio::sync::oneshot::channel();
    let items = [ITEM_SHOTGUN, ITEM_NONE, ITEM_GRENADE, ITEM_AT_RIFLE, ITEM_BANDAGE];
    game.handle(Command::Join { outbox, reply, profile: Profile { loadout: Some(items), ..Default::default() } });
    let id = id.try_recv().unwrap().unwrap();
    let carried = |game: &Game| game.world.entities.of::<Player>(id).hands.hotbar;
    assert_eq!(carried(&game).map(|slot| slot.item), items);
    assert_eq!(carried(&game)[2].count, def(ITEM_GRENADE).unwrap().stack, "a full stack of grenades");
    assert_eq!(carried(&game)[0].ammo, def(ITEM_SHOTGUN).unwrap().mag, "a full magazine");
    assert_eq!((carried(&game)[1].count, carried(&game)[1].ammo), (0, 0), "an empty slot holds nothing");
    let fresh = carried(&game);

    damage_entity(&mut game.world, id, Harm::new(PLAYER_MAX_HP, None, WEAPON_RIFLE));
    let mut seq = 0;
    hold(&mut game, id, &mut seq, 0.0, 0, RESPAWN_TICKS + 1);
    hold(&mut game, id, &mut seq, 0.0, BUTTON_CHUTE, 1);
    hold(&mut game, id, &mut seq, 0.0, 0, 2);
    assert!(game.world.entities.alive(id));
    assert_eq!(carried(&game), fresh);
}

/// A game on a world with one solid pine at (10, 0), identified as tile (2, 3) index 0.
fn game_with_tree() -> (Game, Obj) {
    use shared::world::{ObjId, TREE_PINE, Tree};
    let tree = Tree { x: 1000, z: 0, base: 0, height: 1600, crown: 300, kind: TREE_PINE, solid: true };
    let id = ObjId { col: 2, row: 3, index: 0 };
    let map = WorldFile { version: WORLD_VERSION, half_extent: 20_000, spawns: vec![[0, 0]], trees: vec![tree], tree_ids: vec![id], ..Default::default() };
    let game = Game::new(map, 0).unwrap();
    (game, Obj::Tree(id))
}

#[test]
fn a_rock_blocks_bullets_but_cannot_be_felled() {
    use shared::world::{ObjId, TREE_ROCK_BOULDER, Tree};
    let rock = Tree { x: 1000, z: 0, base: 0, height: 150, crown: 100, kind: TREE_ROCK_BOULDER, solid: true };
    let id = ObjId { col: 0, row: 0, index: 0 };
    let map = WorldFile { version: WORLD_VERSION, half_extent: 20_000, spawns: vec![[0, 0]], trees: vec![rock], tree_ids: vec![id], ..Default::default() };
    let mut game = Game::new(map, 0).unwrap();
    // The rock is in the way of a shot along the ground, so there is a collider...
    let hit = game.world.physics.cast_ray_object([0.0, 0.5, 0.0], [1.0, 0.0, 0.0], 30.0);
    let (distance, object) = hit.expect("the rock is solid");
    assert!((distance - 9.2).abs() < 0.1, "{distance}");
    // ...but it is no object, so a shot, a blast or a car cannot fell it.
    assert_eq!(object, None);
    assert!(game.world.physics.objects_near([10.0, 0.5, 0.0], 5.0).is_empty());
    hit_object(&mut game.world, [0.0, 0.5, 0.0], [1.0, 0.0, 0.0], 30.0, 255, None);
    assert!(game.world.destroyed.is_empty());
}

#[test]
fn rifle_rounds_wear_a_tree_down_until_it_falls_away_from_the_shooter() {
    let (mut game, tree) = game_with_tree();
    let hp = game.world.tree(match tree { Obj::Tree(id) => id, _ => unreachable!() }).unwrap().hp();
    let rounds = hp.div_ceil(12);
    for _ in 0..rounds - 1 {
        damage_object(&mut game.world, tree, 12, [0.0, 1.5, 0.0], None);
    }
    assert!(game.world.destroyed.is_empty(), "fell after {} rounds, wanted {rounds}", rounds - 1);
    damage_object(&mut game.world, tree, 12, [0.0, 1.5, 0.0], None);
    assert_eq!(game.world.destroyed.len(), 1);
    // The shooter is at x = 0 and the tree at x = +10, so it falls towards +X: yaw -90°.
    let yaw = from_mrad(game.world.destroyed[0].yaw);
    assert!((yaw + std::f32::consts::FRAC_PI_2).abs() < 0.01, "{yaw}");
    // Nothing happens twice.
    damage_object(&mut game.world, tree, 255, [0.0, 1.5, 0.0], None);
    assert_eq!(game.world.destroyed.len(), 1);
}

#[test]
fn a_car_at_speed_fells_the_tree_it_drives_into() {
    use shared::world::{ObjId, TREE_PINE, Tree};
    // The car's heading is not worth working out: trees stand 30 m off on every side.
    let trees: Vec<Tree> = [[3000, 0], [-3000, 0], [0, 3000], [0, -3000]]
        .into_iter()
        .map(|[x, z]| Tree { x, z, base: 0, height: 1600, crown: 300, kind: TREE_PINE, solid: true })
        .collect();
    let tree_ids = (0..4).map(|index| ObjId { col: 2, row: 3, index }).collect();
    let map = WorldFile { version: WORLD_VERSION, half_extent: 20_000, spawns: vec![[0, 0]], placed_vehicles: vec![shared::world::PlacedVehicle { kind: shared::protocol::KIND_JEEP, at: [0, 0], yaw: 0.0 }], trees, tree_ids, ..Default::default() };
    let mut game = Game::new(map, 0).unwrap();
    let (_, driver) = driver_in_the_car(&mut game);
    for seq in 1..=TICK_RATE * 6 {
        game.handle(Command::Input(driver, 0, vec![InputFrame { seq, strafe: 0, forward: 127, yaw: 0, buttons: 0, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
        game.step();
    }
    assert!(!game.world.destroyed.is_empty(), "the car drove 6 s and felled nothing");
}

#[test]
fn a_blast_fells_a_tree_in_reach_and_everyone_hears_of_it() {
    let (mut game, _) = game_with_tree();
    let (id, mut inbox) = join(&mut game);
    while inbox.try_recv().is_ok() {}
    let point = [10.0, 1.0, 1.5];
    assert_eq!(game.world.physics.cast_ray_object([10.0, 1.0, 5.0], [0.0, 0.0, -1.0], 10.0).map(|(_, o)| o.is_some()), Some(true));
    blast(&mut game.world, Blast { point, radius: 5.0, damage: 100.0, knock: 0.0, dir: [0.0, 1.0, 0.0], attacker: Some(id), weapon: WEAPON_ROCKET });
    game.step();
    assert_eq!(game.world.destroyed.len(), 1);
    let mut told = false;
    while let Ok(Outgoing::Reliable(bytes)) = inbox.try_recv() {
        if shared::protocol::peek_tag(&bytes) == Some(shared::protocol::S_DESTROYED) {
            let message: shared::protocol::Destroyed = decode(&bytes).unwrap();
            assert_eq!(message.objects.len(), 1);
            let tree = &message.objects[0];
            assert_eq!((tree.kind, tree.col, tree.row, tree.index), (shared::protocol::OBJ_TREE, 2, 3, 0));
            told = true;
        }
    }
    assert!(told, "no Destroyed message");
    // Its trunk no longer stops a ray, and a player who joins now is told it is gone.
    assert!(game.world.physics.cast_ray_object([10.0, 1.0, 5.0], [0.0, 0.0, -1.0], 10.0).is_none());
    let (_, mut late) = join(&mut game);
    let mut late_told = false;
    while let Ok(Outgoing::Reliable(bytes)) = late.try_recv() {
        late_told |= shared::protocol::peek_tag(&bytes) == Some(shared::protocol::S_DESTROYED);
    }
    assert!(late_told, "a late joiner was not told");
}

/// A game on a world with a low wall along x = 10 m and a fence along x = 20 m, each from z = -6 m to
/// 6 m in four 3 m pieces, in tile (2, 3).
fn game_with_a_wall_and_a_fence() -> Game {
    use shared::world::{LINE_FENCE, LINE_WALL, Line};
    let line = |kind, x: i32| Line { kind, points: (-2..=2).map(|i| [x, i * 300]).collect(), base: vec![0; 5], end: true };
    let map = WorldFile { version: WORLD_VERSION, half_extent: 20_000, spawns: vec![[0, 0]], lines: vec![(2, 3, line(LINE_WALL, 1000)), (2, 3, line(LINE_FENCE, 2000))], ..Default::default() };
    
    Game::new(map, 0).unwrap()
}

#[test]
fn a_blast_breaks_the_pieces_near_it_and_a_late_joiner_is_told_which_are_gone() {
    use shared::protocol::{Destroyed, OBJ_LINE, S_DESTROYED};
    let mut game = game_with_a_wall_and_a_fence();
    let (id, mut inbox) = join(&mut game);
    while inbox.try_recv().is_ok() {}
    // Against the wall, by its second piece (z -3 to 0): that piece goes and the far ones stand.
    blast(&mut game.world, Blast { point: [9.5, 0.5, -1.5], radius: 4.0, damage: 100.0, knock: 0.0, dir: [0.0, 1.0, 0.0], attacker: Some(id), weapon: WEAPON_ROCKET });
    game.step();
    let gone: Vec<u32> = game.world.destroyed.iter().map(|felled| match felled.object { Obj::Line(id) => id.index, other => panic!("{other:?}") }).collect();
    assert!(gone.contains(&1) && !gone.contains(&3), "{gone:?}");
    assert!(gone.iter().all(|index| index >> 16 == 0), "the fence 10 m off stands: {gone:?}");
    // The gap lets a ray through, and the piece beside it does not.
    assert!(game.world.physics.cast_ray_object([0.0, 0.5, -1.5], [1.0, 0.0, 0.0], 15.0).is_none());
    assert!(game.world.physics.cast_ray_object([0.0, 0.5, 4.5], [1.0, 0.0, 0.0], 15.0).is_some());
    let told = |inbox: &mut tokio::sync::mpsc::Receiver<Outgoing>| {
        let mut pieces = Vec::new();
        while let Ok(Outgoing::Reliable(bytes)) = inbox.try_recv() {
            if shared::protocol::peek_tag(&bytes) == Some(S_DESTROYED) {
                let message: Destroyed = decode(&bytes).unwrap();
                pieces.extend(message.objects.iter().map(|object| (object.kind, object.col, object.row, object.index)));
            }
        }
        pieces
    };
    assert!(told(&mut inbox).contains(&(OBJ_LINE, 2, 3, 1)));
    let (_, mut late) = join(&mut game);
    assert!(told(&mut late).contains(&(OBJ_LINE, 2, 3, 1)), "a late joiner was not told");
    // A blast by the fence takes its pieces out too: wire and posts go easily.
    blast(&mut game.world, Blast { point: [19.0, 0.5, 0.0], radius: 4.0, damage: 40.0, knock: 0.0, dir: [0.0, 1.0, 0.0], attacker: Some(id), weapon: WEAPON_ROCKET });
    assert!(game.world.destroyed.iter().any(|felled| matches!(felled.object, Obj::Line(id) if id.index >> 16 == 1)));
}

#[test]
fn rifle_rounds_chip_a_wall_down_and_go_through_a_fence() {
    let mut game = game_with_a_wall_and_a_fence();
    // 60 hit points at a third of a round's 30: six rounds.
    for round in 0..6 {
        assert!(game.world.destroyed.is_empty(), "the wall broke after {round} rounds");
        let (distance, _) = game.world.physics.cast_ray_object([0.0, 0.5, 1.5], [1.0, 0.0, 0.0], 30.0).expect("the wall is in the way");
        hit_object(&mut game.world, [0.0, 0.5, 1.5], [1.0, 0.0, 0.0], distance, 30, None);
    }
    assert_eq!(game.world.destroyed.len(), 1);
    game.step();
    // Through the gap the round carries on through the fence behind it, which stands.
    assert!(game.world.physics.cast_ray_object([0.0, 0.5, 1.5], [1.0, 0.0, 0.0], 30.0).is_none());
    hit_object(&mut game.world, [0.0, 0.5, 1.5], [1.0, 0.0, 0.0], 30.0, 255, None);
    assert_eq!(game.world.destroyed.len(), 1);
}

#[test]
fn a_blast_out_of_reach_leaves_the_tree_standing() {
    let (mut game, _) = game_with_tree();
    blast(&mut game.world, Blast { point: [10.0, 1.0, 30.0], radius: 5.0, damage: 100.0, knock: 0.0, dir: [0.0, 1.0, 0.0], attacker: None, weapon: WEAPON_ROCKET });
    game.step();
    assert!(game.world.destroyed.is_empty());
}
/// A 10 x 10 m, 6 m tall house with its middle at (20, 0), as a closed box mesh, in tile (1, 1).
fn game_with_house() -> (Game, Obj) {
    use shared::world::{Building, CollisionMesh, ObjId};
    let v = |x: f32, y: f32, z: f32| [(x * 100.0) as i32, (y * 100.0) as i32, (z * 100.0) as i32];
    let vertices = vec![
        v(15.0, 0.0, -5.0), v(25.0, 0.0, -5.0), v(25.0, 0.0, 5.0), v(15.0, 0.0, 5.0),
        v(15.0, 6.0, -5.0), v(25.0, 6.0, -5.0), v(25.0, 6.0, 5.0), v(15.0, 6.0, 5.0),
    ];
    let triangles = vec![
        [0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6],
        [3, 0, 4], [3, 4, 7], [4, 5, 6], [4, 6, 7], [0, 2, 1], [0, 3, 2],
    ];
    let building = Building {
        height: 600,
        footprint: vec![[1500, -500], [2500, -500], [2500, 500], [1500, 500]],
        base: 0,
        first: 0,
        walls: 8,
        roof: 2,
        ..Default::default()
    };
    let id = ObjId { col: 1, row: 1, index: 0 };
    let map = WorldFile {
        version: WORLD_VERSION,
        half_extent: 20_000,
        spawns: vec![[0, 0]],
        buildings: vec![building],
        building_ids: vec![id],
        building_triangles: vec![[0, 12]],
        collision: CollisionMesh { vertices, triangles },
        ..Default::default()
    };
    let game = Game::new(map, 0).unwrap();
    (game, Obj::Building(id))
}

fn rocket_at(game: &mut Game, point: [f32; 3]) {
    blast(&mut game.world, Blast { point, radius: ROCKET_BLAST_RADIUS, damage: ROCKET_DAMAGE, knock: 0.0, dir: [0.0, 1.0, 0.0], attacker: None, weapon: WEAPON_ROCKET });
}

#[test]
fn a_house_takes_any_beating_and_is_still_standing() {
    let (mut game, house) = game_with_house();
    let Obj::Building(id) = house else { unreachable!() };
    assert_eq!(game.world.building(id).unwrap().hp(), 150, "a 10 x 10 x 6 m house");
    for _ in 0..5 {
        rocket_at(&mut game, [14.0, 1.0, 0.0]);
    }
    damage_object(&mut game.world, house, u16::MAX, [0.0, 1.5, 0.0], None);
    game.step();
    assert!(game.world.destroyed.is_empty(), "the house came down");
    assert_eq!(game.world.object_hp.get(&house), Some(&1), "it is left at its last stage");
    assert_eq!(game.world.damage_stage(house), Some(DAMAGE_STAGES));
    assert!(game.world.physics.cast_ray_object([12.0, 1.0, 0.0], [1.0, 0.0, 0.0], 40.0).is_some(), "the walls stop nothing");
}

#[test]
fn a_rocket_on_the_wall_hurts_but_one_across_the_street_does_not() {
    let (mut game, house) = game_with_house();
    rocket_at(&mut game, [30.0, 1.0, 0.0]);
    game.step();
    assert!(game.world.object_hp.is_empty() && game.world.destroyed.is_empty(), "5 m from the wall is out of reach: {:?}", game.world.object_hp);
    rocket_at(&mut game, [27.0, 1.0, 0.0]);
    assert!(game.world.object_hp.get(&house).is_some_and(|&hp| hp < 150));
}

/// What `Damaged` entries (stage, marked, x, y, z in cm) `inbox` has been sent.
fn damaged_told(inbox: &mut mpsc::Receiver<Outgoing>) -> Vec<(u8, u8, i32, i32, i32)> {
    let mut out = Vec::new();
    while let Ok(Outgoing::Reliable(bytes)) = inbox.try_recv() {
        if shared::protocol::peek_tag(&bytes) == Some(shared::protocol::S_DAMAGED) {
            out.extend(decode::<shared::protocol::Damaged>(&bytes).unwrap().buildings.into_iter().map(|e| {
                let [x, y, z] = e.mark.unwrap_or([0; 3]);
                (e.stage, e.mark.is_some() as u8, x, y, z)
            }));
        }
    }
    out
}

#[test]
fn a_shell_leaves_a_mark_and_each_stage_is_announced_once() {
    let (mut game, house) = game_with_house();
    let (_, mut inbox) = join(&mut game);
    while inbox.try_recv().is_ok() {}
    // 150 HP: stages begin at 99, 49.5 and 22.5 left. A 30-damage blast leaves a mark but no stage.
    damage_object(&mut game.world, house, 30, [14.0, 1.0, 0.0], None);
    game.step();
    assert_eq!(damaged_told(&mut inbox), vec![(0, 1, 1400, 100, 0)]);
    // 30 more: 90 left, stage 1; a mark too.
    damage_object(&mut game.world, house, 30, [14.0, 1.0, 0.0], None);
    game.step();
    assert_eq!(damaged_told(&mut inbox), vec![(1, 1, 1400, 100, 0)]);
    // Rifle chips of 4 leave no mark, and say nothing until they cross into stage 2 (46 left).
    for _ in 0..11 {
        damage_object(&mut game.world, house, 4, [0.0, 1.5, 0.0], None);
    }
    game.step();
    assert_eq!(damaged_told(&mut inbox), vec![(2, 0, 0, 0, 0)]);
}

#[test]
fn a_joiner_is_told_how_hurt_a_standing_house_is() {
    let (mut game, house) = game_with_house();
    damage_object(&mut game.world, house, 140, [14.0, 1.0, 0.0], None);
    let (_, mut late) = join(&mut game);
    assert_eq!(damaged_told(&mut late), vec![(3, 0, 0, 0, 0)]);
}

#[test]
fn a_killing_blow_on_a_house_is_its_last_stage() {
    let (mut game, house) = game_with_house();
    game.world.fresh.damaged.clear();
    damage_object(&mut game.world, house, 150, [14.0, 1.0, 0.0], None);
    assert_eq!(game.world.fresh.damaged.len(), 1);
    assert_eq!(game.world.fresh.damaged[0].1, DAMAGE_STAGES);
}

/// The target is moved to `distance` metres in front of the shooter, and left long enough that no
/// rewound picture still has it anywhere else.
fn stand_at(game: &mut Game, id: u32, distance: f32) {
    game.world.entities.get_mut::<Player>(id).unwrap().character.position = [100.0 + ON_FOOT_SHOULDER, STANDING_Y, -distance];
    for _ in 0..=MAX_REWIND_TICKS {
        game.step();
    }
}

/// One ray of `item` from `distance` metres away, straight down -Z at the target at z = -20.
fn one_round_from(game: &mut Game, shooter: u32, item: u8, distance: f32) {
    let gun = def(item).unwrap();
    let round = Round { damage: gun.damage, vehicle: 1, plane: 1, weapon: gun.weapon, range: gun.range, falloff: gun.falloff, pen: gun.pen };
    let origin = [100.0 + ON_FOOT_SHOULDER, STANDING_Y, -20.0 + distance];
    hitscan(&mut game.world, shooter, origin, [0.0, 0.0, -1.0], &round, 0, 0);
}

#[test]
fn two_shotgun_blasts_kill_at_point_blank_and_credit_the_shooter() {
    let (mut game, shooter, target, mut seq, _) = duel();
    give(&mut game, shooter, 4, ITEM_SHOTGUN, 1);
    stand_at(&mut game, target, 3.0);
    // The shoulder camera is above the target's centre, so the crosshair on it at three metres is down a little.
    // Aimed, so the spread is tight enough that every pellet is on the body and the kill is not down to luck.
    for _ in 0..6 {
        press(&mut game, shooter, &mut seq, BUTTON_FIRE | BUTTON_ALT, 4, -(ON_FOOT_HEIGHT / 3.0).atan());
    }
    assert!(game.world.entities.alive(target), "ten pellets are short of a soldier's full health");
    // Let go, wait out the pump, and again.
    for _ in 0..70 {
        press(&mut game, shooter, &mut seq, BUTTON_ALT, 4, -(ON_FOOT_HEIGHT / 3.0).atan());
    }
    for _ in 0..6 {
        press(&mut game, shooter, &mut seq, BUTTON_FIRE | BUTTON_ALT, 4, -(ON_FOOT_HEIGHT / 3.0).atan());
    }
    assert_eq!(game.world.entities.of::<crate::entities::Health>(target).hp, 0, "twenty at three metres are lethal");
    assert_eq!(game.world.entities.of::<Player>(shooter).score.kills, 1);
}

#[test]
fn a_shotgun_pull_announces_every_pellet() {
    let (mut game, shooter, _, _, _) = duel();
    game.world.entities.get_mut::<Player>(shooter).unwrap().input = InputFrame { seq: 1, strafe: 0, forward: 0, yaw: 0, buttons: BUTTON_FIRE, pitch: to_mrad(AIM_20M), view: 0, slot: 4, collective: 0, hands: None };
    game.world.shots.clear();
    fire_gun(&mut game.world, shooter, def(ITEM_SHOTGUN).unwrap());
    let gun = def(ITEM_SHOTGUN).unwrap();
    let shots = &game.world.shots;
    assert_eq!(shots.len(), usize::from(gun.pellets));
    assert_eq!(shots[0].weapon, WEAPON_SHOTGUN);
    assert!(shots[1..].iter().all(|s| s.weapon == WEAPON_PELLET));
}

#[test]
fn a_shotgun_pellet_is_a_scratch_from_far_away() {
    let gun = def(ITEM_SHOTGUN).unwrap();
    let (mut near, shooter, target, ..) = duel();
    one_round_from(&mut near, shooter, ITEM_SHOTGUN, 5.0);
    assert_eq!(near.world.entities.of::<crate::entities::Health>(target).hp, PLAYER_MAX_HP - gun.damage);
    let (mut far, shooter, target, ..) = duel();
    one_round_from(&mut far, shooter, ITEM_SHOTGUN, 38.0);
    let lost = PLAYER_MAX_HP - far.world.entities.of::<crate::entities::Health>(target).hp;
    assert!(lost > 0 && lost < gun.damage / 2, "{lost}");
}

#[test]
fn a_shotgun_pull_costs_one_round_and_needs_a_fresh_press() {
    let (mut game, shooter, target, mut seq, _) = duel();
    give(&mut game, shooter, 4, ITEM_SHOTGUN, 1);
    stand_at(&mut game, target, 35.0);
    // Held for two seconds: the cooldown is a second, but a pump gun still wants a fresh press.
    hold_slot(&mut game, shooter, &mut seq, BUTTON_FIRE, 4, 2 * TICK_RATE);
    let gun = def(ITEM_SHOTGUN).unwrap();
    assert_eq!(game.world.entities.of::<Player>(shooter).hands.hotbar[4].ammo, gun.mag - 1);
}

#[test]
fn guns_lose_damage_with_distance_and_keep_it_up_close() {
    for item in [ITEM_AK5, ITEM_REVOLVER] {
        let gun = def(item).unwrap();
        let (mut close, shooter, target, ..) = duel();
        one_round_from(&mut close, shooter, item, gun.falloff.start);
        assert_eq!(close.world.entities.of::<crate::entities::Health>(target).hp, PLAYER_MAX_HP - gun.damage, "{}", gun.name);
        let (mut far, shooter, target, ..) = duel();
        one_round_from(&mut far, shooter, item, gun.range - 1.0);
        let lost = PLAYER_MAX_HP - far.world.entities.of::<crate::entities::Health>(target).hp;
        assert!(lost < gun.damage && lost >= gun.damage / 2, "{}: {lost}", gun.name);
    }
}

#[test]
fn a_gun_round_flies_and_is_announced_once_instead_of_listed_every_snapshot() {
    let (mut game, shooter, target, mut seq, _) = duel();
    let aim = aim_for(&game, shooter, 0);
    press(&mut game, shooter, &mut seq, BUTTON_FIRE, 0, aim);
    assert_eq!(game.world.entities.of::<crate::entities::Health>(target).hp, PLAYER_MAX_HP, "it has to get there first");
    let flying = game.world.in_flight();
    let bullet = flying.iter().find(|(_, r)| r.kind == PROJECTILE_BULLET).expect("the round is in flight");
    assert_eq!(bullet.1.item, ITEM_AK5);
    assert_eq!(game.world.bullets.len(), 1);
    let spawn = game.world.bullets[0];
    assert_eq!((spawn.id, spawn.shooter, spawn.item), (*bullet.0, shooter, ITEM_AK5));
    assert!((spawn.vz as f32 / 100.0 + BULLET_SPEED).abs() < 1.0, "fired along -Z at the bullet speed: {}", spawn.vz);
    assert!(game.seen_projectiles().is_empty(), "flown by the clients, not listed in every snapshot");
}

#[test]
fn a_round_that_has_flown_far_hits_for_less() {
    for (flown, full) in [(0.0, true), (190.0, false)] {
        let (mut game, shooter, target, ..) = duel();
        let gun = ak5();
        let id = game.world.alloc_id();
        game.world.launch_as(
            id,
            Flying {
                kind: PROJECTILE_BULLET,
                owner: shooter,
                source: 0,
                position: [100.0 + ON_FOOT_SHOULDER, STANDING_Y, -15.0],
                velocity: [0.0, 0.0, -BULLET_SPEED],
                ttl: 10,
                item: ITEM_AK5,
                back: 0,
                flown,
                hits: None,
            },
        );
        projectiles::step(&mut game.world, 1.0 / TICK_RATE as f32, Stage::Hands);
        let lost = PLAYER_MAX_HP - game.world.entities.of::<crate::entities::Health>(target).hp;
        if full {
            assert_eq!(lost, gun.damage);
        } else {
            assert!(lost < gun.damage && lost >= gun.damage / 2, "{lost}");
        }
        assert!(game.world.shots.iter().any(|s| s.weapon == WEAPON_BULLET && s.shooter == id), "its end names the bullet");
    }
}

/// What `Carved` entries `(live, blasted, fell)` `inbox` has been sent.
fn carved_told(inbox: &mut mpsc::Receiver<Outgoing>) -> Vec<(u8, usize, usize)> {
    let mut out = Vec::new();
    while let Ok(Outgoing::Reliable(bytes)) = inbox.try_recv() {
        if shared::protocol::peek_tag(&bytes) == Some(shared::protocol::S_CARVED) {
            let message = decode::<shared::protocol::Carved>(&bytes).unwrap();
            out.extend(message.buildings.into_iter().map(|e| (message.live as u8, e.blasted.len(), e.fell.len())));
        }
    }
    out
}

#[test]
fn a_house_with_most_of_its_walls_gone_sheds_its_roof_a_moment_later() {
    let (mut game, house) = game_with_house();
    let Obj::Building(id) = house else { unreachable!() };
    let (_, mut inbox) = join(&mut game);
    while inbox.try_recv().is_ok() {}
    // Three walls bitten down to head height, the roof left on the fourth.
    for point in [[15.0, 1.0, 0.0], [25.0, 1.0, 0.0], [20.0, 1.0, -5.0]] {
        game.world.carve(id, point, 5.0);
    }
    game.step();
    let first = carved_told(&mut inbox);
    assert!(first.iter().all(|&(live, _, _)| live == 1) && !first.is_empty());
    assert!(first.iter().all(|&(_, blasted, _)| blasted > 0), "only the blasts so far: {first:?}");
    let mut later = Vec::new();
    for _ in 0..600 {
        game.step();
        later.extend(carved_told(&mut inbox));
    }
    assert!(later.iter().any(|&(live, blasted, fell)| live == 1 && blasted == 0 && fell > 0), "nothing crumbled by itself: {later:?}");
    assert!(game.world.strained.is_empty(), "and it settles");
}

/// Two players, one under the house's roof and one well away from it, after three walls are bitten out
/// and the house has had ten seconds to come down: their health.
fn rubble_toll() -> (u8, u8) {
    let (mut game, house) = game_with_house();
    let Obj::Building(id) = house else { unreachable!() };
    let (inside, _inbox) = join(&mut game);
    let (outside, _other) = join(&mut game);
    game.world.entities.get_mut::<Player>(inside).unwrap().character.position = [20.0, STANDING_Y, 0.0];
    game.world.entities.get_mut::<Player>(outside).unwrap().character.position = [-30.0, STANDING_Y, 0.0];
    for point in [[15.0, 1.0, 0.0], [25.0, 1.0, 0.0], [20.0, 1.0, -5.0]] {
        game.world.carve(id, point, 5.0);
    }
    for _ in 0..600 {
        game.step();
    }
    let hp = |id| game.world.entities.of::<crate::entities::Health>(id).hp;
    (hp(inside), hp(outside))
}

#[test]
fn a_roof_coming_down_hurts_whoever_is_under_it_and_nobody_else() {
    let (inside, outside) = rubble_toll();
    assert_eq!(outside, PLAYER_MAX_HP, "nothing fell on them");
    assert!(inside < PLAYER_MAX_HP, "the roof came down on them: {inside}");
}

#[test]
fn a_rocket_bites_a_hole_in_the_wall_that_a_ray_goes_through() {
    let (mut game, house) = game_with_house();
    let (_, mut inbox) = join(&mut game);
    while inbox.try_recv().is_ok() {}
    let (hit, _) = game.world.physics.cast_ray_object([12.0, 1.0, 0.0], [1.0, 0.0, 0.0], 40.0).unwrap();
    assert!((hit - 2.4).abs() < 0.1, "the near wall is at x = 14.4, where its cubes start: {hit}");
    rocket_at(&mut game, [14.5, 1.0, 0.0]);
    game.step();
    // The new collider is made at the end of the tick and taken by the physics in the next.
    game.step();
    // The wall is open at the hole, and the ray carries on to the far wall: its cubes, x = 24.48 to 25.2.
    let (hit, _) = game.world.physics.cast_ray_object([12.0, 1.0, 0.0], [1.0, 0.0, 0.0], 40.0).unwrap();
    assert!((hit - 12.48).abs() < 0.1, "the bite did not open the wall: {hit}");
    assert!(game.world.destroyed.is_empty(), "a bite is not a collapse");
    assert!(game.world.object_hp.get(&house).is_some_and(|&hp| hp < 150), "and it still hurts");
    let told = carved_told(&mut inbox);
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].0, 1, "it is news");
    assert!(told[0].1 > 5, "{told:?}");
    // Next to it the wall is still there.
    let (hit, _) = game.world.physics.cast_ray_object([12.0, 1.0, 4.0], [1.0, 0.0, 0.0], 40.0).unwrap();
    assert!((hit - 2.4).abs() < 0.1, "the wall beside the hole went too: {hit}");
}

#[test]
fn a_joiner_is_told_which_cells_are_gone() {
    let (mut game, _) = game_with_house();
    rocket_at(&mut game, [14.5, 1.0, 0.0]);
    game.step();
    let (_, mut late) = join(&mut game);
    let told = carved_told(&mut late);
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].0, 0, "it is state, not news");
    assert!(told[0].1 > 5 && told[0].2 == 0);
}

#[test]
fn cutting_the_foot_of_a_house_drops_what_stood_on_it() {
    let (mut game, house) = game_with_house();
    let Obj::Building(id) = house else { unreachable!() };
    let mut fell = 0;
    // A band of blasts a metre up, all the way round the walls.
    for step in 0..=10 {
        let t = step as f32;
        for point in [[15.0 + t, 0.5, -5.0], [15.0 + t, 0.5, 5.0], [15.0, 0.5, -5.0 + t], [25.0, 0.5, -5.0 + t]] {
            if let Some(cut) = game.world.carve(id, point, 1.4) {
                fell += cut.fell.len();
            }
        }
    }
    assert!(fell > 0, "nothing came down");
}

#[test]
fn a_piece_of_wall_takes_a_few_rounds_and_then_breaks_out() {
    let (mut game, _) = game_with_house();
    let ray = |game: &Game, z: f32| game.world.physics.cast_ray_object([12.0, 1.3, z], [1.0, 0.0, 0.0], 40.0).unwrap().0;
    // Rounds from the west at the wall, 3 m away.
    for round in 1..=3 {
        hit_object(&mut game.world, [12.0, 1.3, 0.2], [1.0, 0.0, 0.0], 3.0, 12, None);
        game.step();
        assert!((ray(&game, 0.2) - 2.4).abs() < 0.1, "round {round} already broke it");
    }
    hit_object(&mut game.world, [12.0, 1.3, 0.2], [1.0, 0.0, 0.0], 3.0, 12, None);
    game.step();
    // The new collider is made at the end of the tick and taken by the physics in the next.
    game.step();
    assert!(ray(&game, 0.2) > 11.0, "the fourth round left no hole");
    // It is a small one: two metres to the side the wall stands.
    assert!((ray(&game, 2.4) - 2.4).abs() < 0.1);
    assert!(game.world.destroyed.is_empty());
}

/// A vehicle of `kind` parked away from the spawn point, with a player in seat `index`, settled.
fn rider_in(kind: u8, index: usize) -> (Game, u32, u32) {
    let mut game = game();
    let vid = crate::mechanics::vehicles::add_vehicle(&mut game.world, kind, [60.0, 2.0, 0.0], 0.0);
    let (rider, inbox) = join(&mut game);
    std::mem::forget(inbox);
    assert!(crate::mechanics::vehicles::seat(&mut game.world, rider, vid, index));
    for _ in 0..60 {
        game.step();
    }
    (game, vid, rider)
}

/// A round of 20 damage that does 5 to a vehicle, out to 50 m.
fn round() -> Round {
    Round { damage: 20, vehicle: 5, plane: 5, weapon: WEAPON_RIFLE, range: 50.0, falloff: Falloff::NONE, pen: shared::armor::Pen::ball(8.0, 8.0, 1.0, 5.56) }
}

/// Fires `round` from 10 m out on the vehicle's right (+X), level, at height `y`, through its centre's
/// depth `z`; returns what the rider and the vehicle lost.
fn shoot_from_the_side(game: &mut Game, vid: u32, rider: u32, y: f32, z: f32) -> (u8, u8) {
    let (shooter, inbox) = join(game);
    std::mem::forget(inbox);
    let at = game.world.physics.car_pose(vid).unwrap().position;
    let (hp, car) = (game.world.entities.of::<crate::entities::Health>(rider).hp, game.world.entities.of::<Health>(vid).hp);
    hitscan(&mut game.world, shooter, [at[0] + 10.0, y, z], [-1.0, 0.0, 0.0], &round(), 0, 0);
    (hp - game.world.entities.of::<crate::entities::Health>(rider).hp, car - game.world.entities.of::<Health>(vid).hp)
}

#[test]
fn a_jeep_passengers_head_shows_above_the_hull_and_can_be_shot() {
    let (mut game, vid, rider) = rider_in(shared::protocol::KIND_JEEP, 1);
    let (_, head) = game.world.seated_head(rider).expect("a jeep's crew show");
    let (lost, chipped) = shoot_from_the_side(&mut game, vid, rider, head[1], head[2]);
    assert_eq!(lost, 0, "a round at the head spares the torso");
    assert_eq!(wounds_of(&game, rider).left()[0], HEAD_HP - 20, "and is a headshot");
    assert_eq!(chipped, 0, "and goes over the hull");
}

#[test]
fn the_hull_stops_a_round_aimed_at_a_seated_players_legs() {
    let (mut game, vid, rider) = rider_in(shared::protocol::KIND_JEEP, 1);
    let (_, head) = game.world.seated_head(rider).unwrap();
    let centre = game.world.physics.car_pose(vid).unwrap().position;
    let (lost, chipped) = shoot_from_the_side(&mut game, vid, rider, centre[1], head[2]);
    assert_eq!(lost, 0, "the door is in the way");
    assert_eq!(chipped, 5, "and takes the round");
}

#[test]
fn a_tanks_crew_cannot_be_shot() {
    let (mut game, vid, rider) = rider_in(shared::protocol::KIND_TANK, 0);
    assert!(game.world.seated_head(rider).is_none());
    let top = game.world.physics.car_pose(vid).unwrap().position[1] + TANK_HALF_EXTENTS[1] + 0.2;
    let (lost, _) = shoot_from_the_side(&mut game, vid, rider, top, 0.0);
    assert_eq!(lost, 0);
}

#[test]
fn a_tanks_machine_gunner_can_be_shot_from_any_side_as_the_turret_turns() {
    let (mut game, vid, rider) = rider_in(shared::protocol::KIND_TANK, TANK_MG_SEAT);
    // Their gun looks over the turret, wherever that points.
    for yaw in [0.0, 1.2, -2.4] {
        game.world.entities.get_mut::<crate::game::Mounts>(vid).unwrap().state[0].yaw = yaw;
        let (_, head) = game.world.seated_head(rider).unwrap();
        game.world.entities.get_mut::<crate::entities::Health>(rider).unwrap().hp = PLAYER_MAX_HP;
        let shooter = join(&mut game).0;
        let before = game.world.entities.of::<crate::entities::Health>(rider).hp;
        hitscan(&mut game.world, shooter, [head[0] + 10.0, head[1] - 0.15, head[2]], [-1.0, 0.0, 0.0], &round(), 0, 0);
        hitscan(&mut game.world, shooter, [head[0], head[1] - 0.15, head[2] + 10.0], [0.0, 0.0, -1.0], &round(), 0, 0);
        let left = game.world.entities.of::<crate::entities::Health>(rider).hp;
        assert!(left < before, "yaw {yaw}: hit from the side and from behind, {before} to {left}");
    }
    assert!(game.seen(rider).unwrap().look.is_some(), "and they show");
}

#[test]
fn an_air_ambulances_crew_are_shot_through_the_glass_but_not_the_gunships() {
    let (mut game, vid, rider) = rider_in(shared::protocol::KIND_AIR_AMBULANCE, 1);
    let (_, head) = game.world.seated_head(rider).unwrap();
    let (lost, chipped) = shoot_from_the_side(&mut game, vid, rider, head[1] - 0.3, head[2]);
    assert_eq!(lost, 20, "the round goes on through to the body");
    assert_eq!(chipped, 0, "and the airframe is unhurt");

    // The gunship's crew show behind armoured glass, which a rifle round does not get through.
    let (mut game, vid, rider) = rider_in(shared::protocol::KIND_HELI, 1);
    let (_, head) = game.world.seated_head(rider).expect("the gunship's crew show");
    let (lost, chipped) = shoot_from_the_side(&mut game, vid, rider, head[1] - 0.3, head[2]);
    assert_eq!((lost, chipped), (0, 0), "stopped on the glass");
}

#[test]
fn a_round_through_a_cars_windscreen_tells_where_on_the_drivers_head_it_struck() {
    let (mut game, _, rider) = rider_in(KIND_VOLVO_240, 0);
    let (_, head) = game.world.seated_head(rider).unwrap();
    let (shooter, inbox) = join(&mut game);
    std::mem::forget(inbox);
    // From 10 m ahead of the car (it faces -Z), level with the driver's head, through the windscreen.
    hitscan(&mut game.world, shooter, [head[0], head[1], head[2] - 10.0], [0.0, 0.0, 1.0], &round(), 0, 0);
    let struck = *game.world.entities.get::<crate::mechanics::Struck>(rider).expect("the round reached the driver");
    assert_eq!(struck.part, shared::protocol::PART_HEAD, "{struck:?}");
    // Told from the head, as a seated soldier is drawn from it: on its front, near it, not all zero.
    assert_ne!(struck.at, [0; 3], "{struck:?}");
    assert!(struck.at[2] < 0, "the front of the head, towards the shooter: {struck:?}");
    assert!(struck.at.iter().all(|cm| cm.abs() < 30), "{struck:?}");
}

#[test]
fn a_seated_players_head_is_rewound_like_a_standing_ones() {
    let (game, _, rider) = rider_in(shared::protocol::KIND_JEEP, 1);
    let (_, now) = game.world.seated_head(rider).unwrap();
    let (trail, tick) = (game.world.entities.of::<crate::entities::Trail>(rider), game.world.tick.wrapping_sub(1));
    let then = trail.at(tick, true).expect("the record has them seated");
    assert!((0..3).all(|i| (now[i] - then[i]).abs() < 0.05), "a parked jeep has not moved: {now:?} {then:?}");
    assert!(trail.at(tick, false).is_none(), "and not standing");
}

#[test]
fn a_passenger_shot_dead_falls_out_of_the_seat() {
    let (mut game, vid, rider) = rider_in(shared::protocol::KIND_JEEP, 1);
    damage_entity(&mut game.world, rider, Harm::new(PLAYER_MAX_HP, None, WEAPON_RIFLE));
    assert!(!game.world.entities.alive(rider));
    assert!(game.world.entities.of::<Player>(rider).seat.is_none());
    assert_eq!(game.world.entities.of::<Seats>(vid)[1], None);
}

#[test]
fn a_jeep_passenger_fires_their_own_gun_out_of_the_car() {
    let (mut game, vid, rider) = rider_in(shared::protocol::KIND_JEEP, 1);
    give(&mut game, rider, 0, ITEM_AK5, 1);
    let (_, head) = game.world.seated_head(rider).unwrap();
    // A target ahead, where the passenger's shoulder camera looks.
    let (target, inbox) = join(&mut game);
    std::mem::forget(inbox);
    let pivot = [head[0] + PASSENGER_SHOULDER, head[1] + PASSENGER_HEIGHT, head[2]];
    game.world.entities.get_mut::<Player>(target).unwrap().character.position = [pivot[0], STANDING_Y, head[2] - 20.0];
    let pitch = ((STANDING_Y - pivot[1]) / 20.0).atan();
    let mut seq = 0;
    for _ in 0..3 {
        press(&mut game, rider, &mut seq, BUTTON_FIRE, 0, pitch);
    }
    for _ in 0..12 {
        press(&mut game, rider, &mut seq, 0, 0, pitch);
    }
    assert!(game.world.entities.of::<crate::entities::Health>(target).hp < PLAYER_MAX_HP, "the round landed");
    assert_eq!(game.world.entities.of::<Health>(vid).hp, vehicle_def(shared::protocol::KIND_JEEP).hp, "and left through the car without hurting it");
    assert!(game.world.entities.of::<Player>(rider).hands.hotbar[0].ammo < ak5().mag);
}

#[test]
fn a_driver_does_not_fire_their_gun() {
    let (mut game, _, rider) = rider_in(shared::protocol::KIND_JEEP, 0);
    give(&mut game, rider, 0, ITEM_AK5, 1);
    let mut seq = 0;
    for _ in 0..10 {
        press(&mut game, rider, &mut seq, BUTTON_FIRE, 0, 0.0);
    }
    assert_eq!(game.world.entities.of::<Player>(rider).hands.hotbar[0].ammo, ak5().mag);
}

#[test]
fn a_passenger_reloads_a_gun_that_is_not_full_and_otherwise_changes_seat() {
    let (mut game, vid, rider) = rider_in(shared::protocol::KIND_JEEP, 1);
    give(&mut game, rider, 0, ITEM_AK5, 1);
    game.world.entities.get_mut::<Player>(rider).unwrap().hands.hotbar[0].ammo = 3;
    let mut seq = 0;
    press(&mut game, rider, &mut seq, BUTTON_RELOAD, 0, 0.0);
    // Frames wait a moment in the jitter buffer before they are played.
    for _ in 0..6 {
        press(&mut game, rider, &mut seq, 0, 0, 0.0);
    }
    assert_eq!(game.world.entities.of::<Player>(rider).seat.map(|seat| seat.index), Some(1), "still in their seat");
    assert!(game.world.entities.of::<Player>(rider).hands.reload_left > 0, "reloading");
    for _ in 0..ak5().reload_ticks + 2 {
        press(&mut game, rider, &mut seq, 0, 0, 0.0);
    }
    assert_eq!(game.world.entities.of::<Player>(rider).hands.hotbar[0].ammo, ak5().mag);
    press(&mut game, rider, &mut seq, BUTTON_RELOAD, 0, 0.0);
    for _ in 0..6 {
        press(&mut game, rider, &mut seq, 0, 0, 0.0);
    }
    let seat = game.world.entities.of::<Player>(rider).seat.unwrap();
    assert_eq!(seat.vehicle, vid);
    assert_ne!(seat.index, 1, "with a full gun, reload moves them on");
}

#[test]
fn two_kills_in_one_tick_are_told_with_the_score_after_each() {
    let (mut game, shooter, target, _, _) = duel();
    let (other, _inbox) = join(&mut game);
    std::mem::forget(_inbox);
    crate::events::update(&mut game.world.entities.ecs);
    damage_entity(&mut game.world, target, Harm::new(PLAYER_MAX_HP, Some(shooter), WEAPON_RIFLE));
    damage_entity(&mut game.world, other, Harm::new(PLAYER_MAX_HP, Some(shooter), WEAPON_RIFLE));
    let mut scores = crate::mechanics::Scores;
    crate::mechanics::Mechanic::react(&mut scores, &mut game.world);
    let kills = crate::game::feedback::kills(&game.world);
    assert_eq!(kills.iter().map(|kill| (kill.killer, kill.victim, kill.killer_kills, kill.victim_deaths)).collect::<Vec<_>>(), [(shooter, target, 1, 1), (shooter, other, 2, 1)]);
}

fn wounds_of(game: &Game, id: u32) -> crate::mechanics::Wounds {
    game.world.entities.get::<crate::mechanics::Wounds>(id).copied().unwrap_or_default()
}

fn hp_of(game: &Game, id: u32) -> u8 {
    game.world.entities.of::<crate::entities::Health>(id).hp
}

#[test]
fn five_rifle_rounds_in_a_leg_take_it_off_and_four_do_not() {
    let (mut game, shooter, target, _, _) = duel();
    let round = ak5().damage;
    for _ in 0..4 {
        damage_entity(&mut game.world, target, Harm::new(round, Some(shooter), WEAPON_RIFLE).limb(Some(LIMB_LEG_L)));
    }
    assert_eq!(wounds_of(&game, target).lost, 0);
    assert_eq!(wounds_of(&game, target).left()[3], LIMB_HP - 4 * round, "the leg took it");
    assert_eq!(hp_of(&game, target), PLAYER_MAX_HP, "and the torso none of it");
    damage_entity(&mut game.world, target, Harm::new(round, Some(shooter), WEAPON_RIFLE).limb(Some(LIMB_LEG_L)));
    let limbs = wounds_of(&game, target);
    assert_eq!((limbs.lost, limbs.bleeding), (LIMB_LEG_L, LIMB_LEG_L));
    // It goes on to the next tick's movement and the snapshot.
    let mut seq = 100;
    hold(&mut game, target, &mut seq, 0.0, 0, 1);
    assert_eq!(game.world.entities.of::<Player>(target).character.lost, LIMB_LEG_L);
    let shown = game.replicated().into_iter().find(|(id, _)| *id == target).unwrap().1;
    assert_eq!(shown.limbs.map(|limbs| limbs.lost), Some(LIMB_LEG_L | (LIMB_LEG_L << LIMB_BLEED_SHIFT)));
    assert_eq!(shown.vitals.map(|vitals| vitals.parts), Some([HEAD_HP, LIMB_HP, LIMB_HP, 0, LIMB_HP]));
    assert_eq!(shown.struck.map(|struck| (struck.count, struck.part)), Some((5, LIMB_LEG_L)), "everyone sees it flinch");
}

#[test]
fn limbs_never_kill_however_hard_they_are_hit() {
    let (mut game, shooter, target, _, _) = duel();
    for limb in [LIMB_ARM_L, LIMB_ARM_R, LIMB_LEG_L, LIMB_LEG_R] {
        assert!(!damage_entity(&mut game.world, target, Harm::new(u8::MAX, Some(shooter), WEAPON_SNIPER).limb(Some(limb))));
    }
    assert!(game.world.entities.alive(target));
    assert_eq!(hp_of(&game, target), PLAYER_MAX_HP);
    assert_eq!(wounds_of(&game, target).lost, LIMB_ALL);
}

#[test]
fn the_head_has_health_of_its_own_and_kills_when_it_runs_out() {
    let (mut game, shooter, target, _, _) = duel();
    let round = ak5().damage;
    for _ in 0..6 {
        assert!(!damage_entity(&mut game.world, target, Harm::new(round, Some(shooter), WEAPON_RIFLE).head(true)));
    }
    assert_eq!(hp_of(&game, target), PLAYER_MAX_HP, "the torso is untouched");
    assert_eq!(wounds_of(&game, target).left()[0], HEAD_HP - 6 * round);
    assert!(damage_entity(&mut game.world, target, Harm::new(round, Some(shooter), WEAPON_RIFLE).head(true)), "the seventh kills");
    assert!(!game.world.entities.alive(target));
    // One sniper round does it alone.
    let (mut game, shooter, target, _, _) = duel();
    assert!(damage_entity(&mut game.world, target, Harm::new(def(ITEM_SNIPER).unwrap().damage, Some(shooter), WEAPON_SNIPER).head(true)));
}

#[test]
fn a_bandage_heals_the_head_and_the_limbs_too() {
    let (mut game, shooter, target, _, mut seq) = duel();
    damage_entity(&mut game.world, target, Harm::new(30, Some(shooter), WEAPON_RIFLE).head(true));
    damage_entity(&mut game.world, target, Harm::new(30, Some(shooter), WEAPON_RIFLE).limb(Some(LIMB_ARM_R)));
    assert_eq!(hp_of(&game, target), PLAYER_MAX_HP, "the torso is whole, but a bandage still goes on");
    give(&mut game, target, 3, ITEM_BANDAGE, 1);
    hold_slot(&mut game, target, &mut seq, BUTTON_FIRE, 3, 1);
    hold_slot(&mut game, target, &mut seq, 0, 3, BANDAGE_TICKS + 1);
    assert_eq!(wounds_of(&game, target), Default::default(), "every part whole again");
}

#[test]
fn a_sniper_round_takes_an_arm_off_at_once_and_drops_the_reload() {
    let (mut game, shooter, target, _, _) = duel();
    game.world.entities.get_mut::<Player>(target).unwrap().hands.reload_left = 30;
    damage_entity(&mut game.world, target, Harm::new(def(ITEM_SNIPER).unwrap().damage, Some(shooter), WEAPON_SNIPER).limb(Some(LIMB_ARM_R)));
    assert!(game.world.entities.alive(target));
    assert_eq!(wounds_of(&game, target).lost, LIMB_ARM_R);
    assert_eq!(game.world.entities.of::<Player>(target).hands.reload_left, 0);
}

#[test]
fn a_rifle_round_low_on_the_body_lands_in_a_leg() {
    let (mut game, shooter, target, mut seq, _) = duel();
    // Low on the body at 20 m.
    for _ in 0..4 {
        press(&mut game, shooter, &mut seq, BUTTON_FIRE, 0, AIM_20M - 0.03);
        hold_slot(&mut game, shooter, &mut seq, 0, 0, 8);
    }
    let limbs = wounds_of(&game, target);
    assert!(limbs.lost & LIMB_LEGS != 0 || limbs.taken[2..4].iter().any(|&taken| taken > 0), "{limbs:?}, hp {}", hp_of(&game, target));
}

/// The first hit `target` takes from `shooter` aiming `pitch` off level, up to four tries.
fn first_struck(pitch: f32) -> crate::mechanics::Struck {
    let (mut game, shooter, target, mut seq, _) = duel();
    for _ in 0..4 {
        press(&mut game, shooter, &mut seq, BUTTON_FIRE, 0, pitch);
        hold_slot(&mut game, shooter, &mut seq, 0, 0, 8);
        if let Some(struck) = game.world.entities.get::<crate::mechanics::Struck>(target) {
            return *struck;
        }
    }
    panic!("never hit");
}

#[test]
fn a_round_is_told_where_on_the_body_it_struck() {
    // Low: the leg, well below where the soldier is drawn from, and on the near side of the body.
    let low = first_struck(AIM_20M - 0.03);
    assert!(low.at[1] < -20, "{low:?}");
    assert!(low.at[2] > 0, "the side facing the shooter, who is to the +z: {low:?}");
    assert!(low.at[0].abs() < 40, "{low:?}");
    // High: the head, well above it.
    let high = first_struck(AIM_20M + 0.035);
    assert_eq!(high.part, shared::protocol::PART_HEAD, "{high:?}");
    assert!(high.at[1] > 40, "{high:?}");
}

#[test]
fn a_blast_does_not_say_where_on_the_body() {
    let (mut game, shooter, target, _, _) = duel();
    damage_entity(&mut game.world, target, Harm::new(10, Some(shooter), WEAPON_GRENADE));
    assert_eq!(game.world.entities.of::<crate::mechanics::Struck>(target).at, [0; 3]);
}

#[test]
fn a_stump_bleeds_without_hurting_until_a_bandage_stops_it_and_puts_a_leg_back_first() {
    let (mut game, shooter, target, _, mut seq) = duel();
    damage_entity(&mut game.world, target, Harm::new(LIMB_HP, Some(shooter), WEAPON_SNIPER).limb(Some(LIMB_ARM_L)));
    damage_entity(&mut game.world, target, Harm::new(LIMB_HP, Some(shooter), WEAPON_SNIPER).limb(Some(LIMB_LEG_R)));
    assert_eq!(wounds_of(&game, target).lost, LIMB_ARM_L | LIMB_LEG_R);
    assert_eq!(wounds_of(&game, target).bleeding, LIMB_ARM_L | LIMB_LEG_R);
    let before = hp_of(&game, target);
    hold(&mut game, target, &mut seq, 0.0, 0, 2 * TICK_RATE);
    assert_eq!(hp_of(&game, target), before, "bleeding is for show");
    // A bandage goes on one-handed.
    give(&mut game, target, 3, ITEM_BANDAGE, 1);
    hold_slot(&mut game, target, &mut seq, BUTTON_FIRE, 3, 1);
    hold_slot(&mut game, target, &mut seq, 0, 3, BANDAGE_TICKS + 1);
    let limbs = wounds_of(&game, target);
    assert_eq!((limbs.lost, limbs.bleeding), (LIMB_ARM_L, 0), "the leg first, and no more bleeding");
}

#[test]
fn with_no_arms_nothing_fires_and_one_arm_reloads_slowly() {
    let (mut game, shooter, target, mut seq, _) = duel();
    damage_entity(&mut game.world, shooter, Harm::new(LIMB_HP, Some(target), WEAPON_SNIPER).limb(Some(LIMB_ARM_L)));
    game.world.entities.get_mut::<Player>(shooter).unwrap().hands.hotbar[0].ammo = 0;
    hold_slot(&mut game, shooter, &mut seq, BUTTON_RELOAD, 0, 1);
    assert_eq!(game.world.entities.of::<Player>(shooter).hands.reload_left, ak5().reload_ticks * ONE_ARM_RELOAD, "twice as long");
    hold_slot(&mut game, shooter, &mut seq, 0, 0, ak5().reload_ticks * ONE_ARM_RELOAD + 1);
    damage_entity(&mut game.world, shooter, Harm::new(LIMB_HP, Some(target), WEAPON_SNIPER).limb(Some(LIMB_ARM_R)));
    let ammo = game.world.entities.of::<Player>(shooter).hands.hotbar[0].ammo;
    assert_eq!(ammo, ak5().mag);
    hold_slot(&mut game, shooter, &mut seq, BUTTON_FIRE, 0, 10);
    assert_eq!(game.world.entities.of::<Player>(shooter).hands.hotbar[0].ammo, ammo, "no hands, no shot");
}

#[test]
fn a_new_life_has_every_limb() {
    let (mut game, shooter, target, _, mut seq) = duel();
    damage_entity(&mut game.world, target, Harm::new(LIMB_HP, Some(shooter), WEAPON_SNIPER).limb(Some(LIMB_LEG_L)));
    damage_entity(&mut game.world, target, Harm::new(PLAYER_MAX_HP, Some(shooter), WEAPON_RIFLE));
    hold(&mut game, target, &mut seq, 0.0, 0, RESPAWN_TICKS + 1);
    assert_eq!(wounds_of(&game, target), Default::default(), "the ghost is whole");
    hold(&mut game, target, &mut seq, 0.0, BUTTON_CHUTE, 1);
    hold(&mut game, target, &mut seq, 0.0, 0, 2);
    assert!(game.world.entities.alive(target));
    assert_eq!(wounds_of(&game, target), Default::default());
    assert_eq!(game.world.entities.of::<Player>(target).character.lost, 0);
}

#[test]
fn a_grenade_beside_someone_that_does_not_kill_them_can_take_a_leg() {
    let (mut game, shooter, target, _, _) = duel();
    let feet = game.world.entities.of::<Player>(target).character.position;
    // Low down on their left, near enough to hurt badly but not to kill.
    let point = [feet[0] - 0.4, feet[1] - 0.8, feet[2]];
    super::super::limbs::blasted(&mut game.world, target, point, LIMB_HP, Some(shooter));
    assert_eq!(wounds_of(&game, target).lost, LIMB_LEG_L);
}

/// A blast with `knock` at its centre and no damage, `away` metres from `id` on the ground's level.
fn shove(game: &mut Game, id: u32, away: f32, knock: f32) {
    let at = game.world.entities.of::<Player>(id).character.position;
    blast(&mut game.world, Blast { point: [at[0] - away, at[1], at[2]], radius: 6.0, damage: 0.0, knock, dir: [1.0, 0.0, 0.0], attacker: None, weapon: WEAPON_GRENADE });
}

fn down_of(game: &Game, id: u32) -> u8 {
    game.world.entities.of::<Player>(id).character.down
}

#[test]
fn a_blast_knocks_down_for_longer_the_closer_it_was_and_not_at_all_far_off() {
    let mut downs = Vec::new();
    // The blast hurts out to 6 m and throws out to twice that.
    for away in [0.5, 7.0, 11.5] {
        let (mut game, _, target, _, _) = duel();
        shove(&mut game, target, away, KNOCK_MAX_SPEED);
        downs.push(down_of(&game, target));
    }
    assert!(downs[0] > downs[1] && downs[1] > 0, "past where it hurts it still knocks down: {downs:?}");
    assert_eq!(downs[2], 0, "at the edge of its reach it only shoves: {downs:?}");
    assert!(downs[0] <= KNOCKDOWN_MAX_TICKS);
}

#[test]
fn knocked_down_a_soldier_is_thrown_and_can_do_nothing_until_they_are_up() {
    let (mut game, _, target, _, mut seq) = duel();
    give(&mut game, target, 0, ITEM_AK5, 1);
    let ammo = game.world.entities.of::<Player>(target).hands.hotbar[0].ammo;
    let before = game.world.entities.of::<Player>(target).character.position;
    shove(&mut game, target, 0.5, KNOCK_MAX_SPEED);
    assert!(down_of(&game, target) > 0);
    // Firing, walking and jumping all come to nothing while down.
    let mut flew = 0;
    while down_of(&game, target) > 0 {
        seq += 1;
        // Up when the count runs out, and free to shoot then: a frame is played a tick after it is
        // sent, so the trigger is let go a little before.
        let buttons = if down_of(&game, target) > 3 { BUTTON_FIRE | BUTTON_JUMP } else { 0 };
        game.handle(Command::Input(target, 0, vec![InputFrame { seq, strafe: 0, forward: -127, yaw: 0, buttons, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
        game.step();
        flew += 1;
        assert!(flew < 600, "never got up");
    }
    let after = game.world.entities.of::<Player>(target).character;
    assert_eq!(game.world.entities.of::<Player>(target).hands.hotbar[0].ammo, ammo, "not a shot fired");
    assert!(after.position[0] - before[0] > 2.0, "thrown away from the blast: {:?} to {:?}", before, after.position);
    assert!(after.grounded);
    // Up again, they walk.
    let up = after.position;
    hold(&mut game, target, &mut seq, 0.0, 0, 1);
    for _ in 0..30 {
        seq += 1;
        game.handle(Command::Input(target, 0, vec![InputFrame { seq, strafe: 0, forward: 127, yaw: 0, buttons: 0, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
        game.step();
    }
    assert!(game.world.entities.of::<Player>(target).character.position[2] < up[2] - 1.0);
}

#[test]
fn knocked_down_shows_as_its_own_stance_and_the_owner_is_told_how_long() {
    let (mut game, _, target, _, _) = duel();
    shove(&mut game, target, 0.5, KNOCK_MAX_SPEED);
    let shown = game.replicated().into_iter().find(|(id, _)| *id == target).unwrap().1;
    assert_eq!(shown.flags.map(|flags| flags.stance), Some(STANCE_DOWN));
    assert_eq!(shown.vitals.map(|vitals| vitals.down), Some(down_of(&game, target)));
}

/// One sniper round from `origin` along `dir`.
fn sniper_round(game: &mut Game, shooter: u32, origin: [f32; 3], dir: [f32; 3]) {
    let gun = def(ITEM_SNIPER).unwrap();
    let round = Round { damage: gun.damage, vehicle: 1, plane: 1, weapon: gun.weapon, range: gun.range, falloff: gun.falloff, pen: gun.pen };
    hitscan(&mut game.world, shooter, origin, dir, &round, 0, 0);
}

#[test]
fn a_soldier_sniped_limb_by_limb_lives_and_rounds_go_through_where_the_limbs_were() {
    let (mut game, shooter, target, _, _) = duel();
    let [x, y, z] = game.world.entities.of::<Player>(target).character.position;
    // They face -z, so their right is +x. From behind them, at 10 m.
    let legs = [[x + 0.15, y - 0.5, z + 10.0], [x - 0.15, y - 0.5, z + 10.0]];
    let arms = [[x + 0.3, y + 0.2, z + 10.0], [x - 0.3, y + 0.2, z + 10.0]];
    let back = [0.0, 0.0, -1.0];
    for origin in legs.iter().chain(&arms) {
        sniper_round(&mut game, shooter, *origin, back);
    }
    assert_eq!(wounds_of(&game, target).lost, LIMB_ALL, "a sniper round takes each limb off");
    assert!(game.world.entities.alive(target));
    assert_eq!(hp_of(&game, target), PLAYER_MAX_HP, "and none of it reached the torso");
    // Again, through where the limbs were: nothing there to hit.
    for origin in legs.iter().chain(&arms) {
        sniper_round(&mut game, shooter, *origin, back);
    }
    assert_eq!(hp_of(&game, target), PLAYER_MAX_HP, "rounds through empty space miss");
    // From the side through where the right arm was, the round goes on into the chest.
    sniper_round(&mut game, shooter, [x + 10.0, y + 0.2, z], [-1.0, 0.0, 0.0]);
    assert_eq!(hp_of(&game, target), PLAYER_MAX_HP - def(ITEM_SNIPER).unwrap().damage);
    assert!(game.world.entities.alive(target));
}

/// Someone standing at the origin, and the height of their capsule's centre.
fn target(game: &mut Game) -> (u32, f32) {
    let (id, inbox) = join(game);
    std::mem::forget(inbox);
    let mut player = game.world.entities.get_mut::<Player>(id).unwrap();
    player.character.position = [0.0, STANDING_Y, 0.0];
    player.character.chute = false;
    (id, STANDING_Y)
}

fn crouch(game: &mut Game, id: u32, down: bool) {
    game.world.entities.get_mut::<Player>(id).unwrap().input = InputFrame { buttons: if down { BUTTON_CROUCH } else { 0 }, ..Default::default() };
}

/// What a level round at height `y`, coming along x, meets.
fn struck_at(game: &Game, y: f32) -> Option<u32> {
    crate::mechanics::life::first_hurtbox_hit(&game.world, [-5.0, y, 0.0], [1.0, 0.0, 0.0], 10.0, None, 0, None).map(|(id, _)| id)
}

#[test]
fn a_round_over_a_crouching_soldiers_head_misses_and_one_at_their_feet_does_not() {
    let mut game = game();
    let (id, centre) = target(&mut game);
    let top = centre + CAPSULE_HALF_HEIGHT + CAPSULE_RADIUS;
    let (over, chest, shins) = (top - 0.15, centre - 0.1, centre - 0.7);
    assert_eq!([over, chest, shins].map(|y| struck_at(&game, y)), [Some(id); 3], "on their feet");
    crouch(&mut game, id, true);
    assert_eq!([over, chest, shins].map(|y| struck_at(&game, y)), [None, Some(id), Some(id)], "crouched");
}

#[test]
fn crouching_lowers_the_head_the_mark_and_the_limbs_with_the_feet_where_they_were() {
    let mut game = game();
    let (id, centre) = target(&mut game);
    let up = crate::mechanics::life::body(&game.world, id, 0).unwrap();
    crouch(&mut game, id, true);
    let down = crate::mechanics::life::body(&game.world, id, 0).unwrap();
    assert!((up.head_y.unwrap() - down.head_y.unwrap() - CROUCH_DROP).abs() < 1e-5);
    assert!((up.mark[1] - down.mark[1] - CROUCH_DROP).abs() < 1e-5);
    let feet = |b: &crate::mechanics::life::Body| b.centre[1] - b.half_height;
    assert!((feet(&up) - feet(&down)).abs() < 1e-5);
    // A point just below the standing hips is above the crouching ones.
    let point = [0.05, centre + HIP_ZONE_Y - 0.1, 0.0];
    assert!(crate::mechanics::limbs::limb_at(up.zones, 0.0, false, point).is_some());
    assert_eq!(crate::mechanics::limbs::limb_at(down.zones, 0.0, false, point), None);
}

#[test]
fn a_lagging_shooter_hits_the_crouch_they_saw() {
    let mut game = game();
    let (id, _) = target(&mut game);
    let mut seq = 0;
    settle(&mut game, id, &mut seq);
    hold(&mut game, id, &mut seq, 0.0, BUTTON_CROUCH, 4);
    hold(&mut game, id, &mut seq, 0.0, 0, 4);
    let height = |game: &Game, back: u32| crate::mechanics::life::body(&game.world, id, back).unwrap().half_height;
    let (up, down) = (CAPSULE_HALF_HEIGHT, CAPSULE_HALF_HEIGHT - CROUCH_DROP / 2.0);
    assert_eq!(height(&game, 0), up, "on their feet again");
    assert!((1..=8).any(|back| (height(&game, back) - down).abs() < 1e-5), "as they were when the shooter saw them");
}

#[test]
fn lying_down_or_a_lost_leg_is_no_crouch() {
    let mut game = game();
    let (id, _) = target(&mut game);
    crouch(&mut game, id, true);
    assert!(game.world.entities.of::<Player>(id).crouched());
    game.world.entities.get_mut::<Player>(id).unwrap().character.lost = LIMB_LEG_L;
    assert!(!game.world.entities.of::<Player>(id).crouched());
    let mut player = game.world.entities.get_mut::<Player>(id).unwrap();
    player.character.lost = 0;
    player.character.prone = true;
    assert!(!player.crouched());
}

/// Someone lying at the origin facing -Z, with `hold` having put them down as a client would.
fn lying(game: &mut Game) -> (u32, [f32; 3]) {
    let (id, _) = target(game);
    let mut seq = 0;
    settle(game, id, &mut seq);
    hold(game, id, &mut seq, 0.0, BUTTON_PRONE, 4);
    let player = game.world.entities.of::<Player>(id);
    assert!(player.character.prone);
    (id, player.character.position)
}

fn ray_hits(game: &Game, id: u32, from: [f32; 3], dir: [f32; 3]) -> bool {
    crate::mechanics::life::body(&game.world, id, 0).unwrap().ray(from, dir, 20.0).is_some()
}

#[test]
fn a_soldier_lying_down_is_long_and_low() {
    let mut game = game();
    let (id, c) = lying(&mut game);
    let east = [1.0, 0.0, 0.0];
    assert!(ray_hits(&game, id, [-5.0, c[1], c[2]], east), "across the middle");
    assert!(ray_hits(&game, id, [-5.0, c[1], c[2] + 0.7], east), "across the legs, behind the centre");
    assert!(ray_hits(&game, id, [-5.0, c[1], c[2] - 0.7], east), "across the head, ahead of it");
    assert!(!ray_hits(&game, id, [-5.0, c[1] + 0.5, c[2]], east), "over the back");
    assert!(!ray_hits(&game, id, [-5.0, c[1], c[2] + 1.0], east), "past the feet");
    assert!(ray_hits(&game, id, [0.0, c[1], -5.0], [0.0, 0.0, 1.0]), "head on");
    assert!(ray_hits(&game, id, [0.0, 5.0, c[2] + 0.6], [0.0, -1.0, 0.0]), "from above, on the legs");
}

#[test]
fn it_turns_as_the_soldier_does() {
    let mut game = game();
    let (id, c) = lying(&mut game);
    game.world.entities.get_mut::<Player>(id).unwrap().character.yaw = std::f32::consts::FRAC_PI_2;
    // Facing -X, it lies along x now.
    assert!(!ray_hits(&game, id, [-5.0, c[1], c[2] + 0.7], [1.0, 0.0, 0.0]));
    assert!(ray_hits(&game, id, [c[0] + 0.7, c[1], -5.0], [0.0, 0.0, 1.0]));
}

#[test]
fn the_head_of_someone_lying_down_is_at_the_front_and_the_legs_at_the_back() {
    let mut game = game();
    let (id, c) = lying(&mut game);
    let body = crate::mechanics::life::body(&game.world, id, 0).unwrap();
    assert!(body.is_head([c[0], c[1], c[2] - 0.6]));
    assert!(!body.is_head([c[0], c[1] + 0.3, c[2]]), "the back is no head, however high");
    assert!(!body.is_head([c[0], c[1], c[2] + 0.6]));
    assert!(matches!(body.limb_at(0.0, [c[0] + 0.1, c[1], c[2] + 0.5]), Some(LIMB_LEG_L | LIMB_LEG_R)));
}

#[test]
fn a_lagging_shooter_hits_them_lying_as_they_lay() {
    let mut game = game();
    let (id, _) = lying(&mut game);
    game.world.entities.get_mut::<Player>(id).unwrap().character.prone = false;
    let was_lying = |back: u32| crate::mechanics::life::body(&game.world, id, back).unwrap().lying.is_some();
    assert!(!was_lying(0), "up again");
    assert!(was_lying(2), "as the shooter saw them");
}

#[test]
fn lying_down_a_soldier_sees_and_shoots_from_the_head_at_the_front_of_their_body() {
    let mut game = game();
    let (id, at) = lying(&mut game);
    // The eye is over the front of the lying body, where its head is, not over its middle.
    let eye = game.world.entities.of::<Player>(id).eye();
    assert!((eye[2] - (at[2] - PRONE_EYE_AHEAD)).abs() < 0.05 && (eye[0] - at[0]).abs() < 0.05, "{eye:?} from {at:?}");
    assert!((eye[1] - (at[1] + PRONE_EYE_HEIGHT)).abs() < 1e-4);
    let body = crate::mechanics::life::body(&game.world, id, 0).unwrap();
    assert!(eye[2] < body.centre[2] - HEAD_ZONE_Y && eye[2] > body.centre[2] - body.half_height - body.radius, "in the head's zone of the body");
    // A round fired in first person leaves from there.
    give(&mut game, id, 0, ITEM_AK5, 1);
    let mut seq = 100;
    hold(&mut game, id, &mut seq, 0.0, BUTTON_PRONE | BUTTON_FIRE | BUTTON_FIRST_PERSON, 3);
    let spawn = *game.world.bullets.last().expect("a round was fired");
    let from = [spawn.x, spawn.y, spawn.z].map(|cm| cm as f32 / 100.0);
    // Within the few centimetres the body settles by while the input waits in the jitter buffer.
    assert!(vec3::distance(from, game.world.entities.of::<Player>(id).eye()) < 0.1, "{from:?}");
}

#[test]
fn knocked_down_a_soldier_is_low_and_flat_where_they_lie() {
    let mut game = game();
    let (id, centre) = target(&mut game);
    game.world.entities.get_mut::<Player>(id).unwrap().character.down = 30;
    let body = crate::mechanics::life::body(&game.world, id, 0).unwrap();
    assert!(body.lying.is_some());
    let floor = centre - STAND_CENTRE;
    assert!((body.centre[1] - (floor + PRONE_CENTRE)).abs() < 1e-4);
    assert_eq!(struck_at(&game, floor + 1.0), None, "over them");
    assert_eq!(struck_at(&game, floor + 0.3), Some(id));
}

/// How the last to die of `id` went down (`DEATH_*`), this tick.
fn died_as(game: &Game, id: u32) -> Option<u8> {
    game.world.happened::<Died>().filter(|died| died.victim == id).map(|died| died.style).last()
}

#[test]
fn a_blast_that_kills_takes_off_the_limb_nearest_it_and_throws_the_body_rather_than_bursting_it() {
    let (mut game, shooter, target, _, _) = duel();
    let feet = game.world.entities.of::<Player>(target).character.position;
    // At their left foot: enough to kill, not twice over.
    let point = [feet[0] - 0.3, feet[1] - 0.8, feet[2]];
    blast(&mut game.world, Blast { point, radius: 4.0, damage: 200.0, knock: 20.0, dir: [0.0, 1.0, 0.0], attacker: Some(shooter), weapon: WEAPON_GRENADE });
    assert!(game.world.entities.dead(target));
    assert_ne!(wounds_of(&game, target).lost & LIMB_LEGS, 0, "a leg came off as it killed them");
    assert_eq!(died_as(&game, target), Some(shared::protocol::DEATH_BLAST));
}

#[test]
fn only_a_blast_far_past_what_was_left_bursts_the_body() {
    let (mut game, shooter, target, _, _) = duel();
    game.world.entities.get_mut::<crate::entities::Health>(target).unwrap().hp = 40;
    let feet = game.world.entities.of::<Player>(target).character.position;
    blast(&mut game.world, Blast { point: feet, radius: 4.0, damage: 200.0, knock: 20.0, dir: [0.0, 1.0, 0.0], attacker: Some(shooter), weapon: shared::protocol::WEAPON_SHELL });
    assert_eq!(died_as(&game, target), Some(shared::protocol::DEATH_OVERKILL));
}
