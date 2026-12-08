use shared::vec3;
use super::*;
use crate::mechanics::combat::hitscan;
use crate::entities::Health;
use crate::game::{Command, Game, Seat};
use sim::STANDING_Y;
use shared::items::Falloff;
use shared::mounts::{Dial, Show};
use shared::vehicles::vehicle_def;
use shared::protocol::{PROJECTILE_BULLET, PROJECTILE_ROCKET, PROJECTILE_TORPEDO, KIND_ANVIL, KIND_HELI, KIND_HEN, KIND_ION, WEAPON_BLASTER, KIND_MORTAR, KIND_TUPP, KIND_PAK, KIND_PLANE, KIND_SEAPLANE, KIND_STRV, KIND_TANK, KIND_WALKER, PROJECTILE_BOMB, PROJECTILE_CANNON, PROJECTILE_EGG, PROJECTILE_SHELL, PROJECTILE_SMOKE, WEAPON_BOMB, WEAPON_AUTOCANNON, WEAPON_LASER, WEAPON_MG};
use shared::quant::to_mrad;
use shared::world::{Road, WORLD_VERSION, WorldFile};
use tokio::sync::{mpsc, oneshot};

fn game() -> Game {
    use shared::world::PlacedVehicle;
    // All facing along the road, +X: a jeep in the middle, the tank 30 m west of it, the Strv and the
    // helicopter further west, the walker out east and a plane at the far west end with the road to run on.
    let quarter = -std::f32::consts::FRAC_PI_2;
    let placed = [(KIND_JEEP, 0), (KIND_TANK, -3000), (KIND_STRV, -9000), (KIND_HELI, -12_000), (KIND_WALKER, 25_000), (KIND_PLANE, -25_000)];
    let map = WorldFile {
        version: WORLD_VERSION,
        half_extent: 30_000,
        placed_vehicles: placed.into_iter().map(|(kind, x)| PlacedVehicle { kind, at: [x, 0], yaw: quarter }).collect(),
        // Players start on the first spawn points, well clear of the vehicles.
        spawns: (0..11).map(|i| [i * 3000 - 12_000, 6_000]).collect(),
        roads: vec![Road { width: 800, kind: 0, carried: false, points: vec![[-30_000, 0], [30_000, 0]], ..Default::default() }],
        ..Default::default()
    };
    Game::new(map, 0).unwrap()
}

fn join(game: &mut Game) -> (u32, mpsc::Receiver<crate::game::Outgoing>) {
    let (outbox, inbox) = mpsc::channel(4096);
    let (reply, mut response) = oneshot::channel();
    game.handle(Command::Join { outbox, reply, profile: Default::default() });
    (response.try_recv().unwrap().unwrap(), inbox)
}

/// Puts `id` straight into a seat of vehicle `vid`.
fn seat(game: &mut Game, id: u32, vid: u32, index: usize) {
    game.world.entities.get_mut::<Seats>(vid).unwrap()[index] = Some(id);
    game.world.entities.get_mut::<Player>(id).unwrap().seat = Some(Seat { vehicle: vid, index, remote: false, from: None });
}

/// What vehicle `vid`'s mount shown as `show` is doing.
fn shown(game: &Game, vid: u32, show: Show) -> Mount {
    *game.world.entities.of::<Mounts>(vid).shown(show).expect("it has that mount")
}

fn turret(game: &Game, vid: u32) -> Mount {
    shown(game, vid, Show::Turret)
}

fn tank(game: &Game) -> u32 {
    game.world.entities.all::<Vehicle>().find(|(_, vehicle)| vehicle.kind == KIND_TANK).expect("tanks are placed").0
}

fn heli(game: &Game) -> u32 {
    game.world.entities.all::<Vehicle>().find(|(_, vehicle)| vehicle.kind == KIND_HELI).expect("a helicopter is placed").0
}

/// Feeds the gunner's look and trigger for `ticks` ticks.
fn aim_and_hold(game: &mut Game, id: u32, seq: &mut u32, yaw: f32, pitch: f32, buttons: u32, ticks: u32) {
    for _ in 0..ticks {
        *seq += 1;
        game.handle(Command::Input(id, 0, vec![InputFrame { seq: *seq, strafe: 0, forward: 0, yaw: to_mrad(yaw), buttons, pitch: to_mrad(pitch), view: 0, slot: 0, collective: 0, hands: None }]));
        game.step();
    }
}

/// The hull-frame yaw (from the turret, for a roof gun) and pitch that mount `index` of `vid` turns to
/// for its occupant's look as it stands: at what the reticle camera's ray meets (`wanted`).
fn wanted_angles(game: &Game, vid: u32, index: usize, occupant: u32) -> (f32, f32) {
    let pose = game.world.physics.car_pose(vid).unwrap();
    let mounts = game.world.entities.of::<Mounts>(vid);
    let def = &mounts.defs[index];
    let turret_yaw = mounts.turret().map_or(0.0, |turret| turret.yaw);
    let input = game.world.entities.get::<Player>(occupant).unwrap().input;
    let pivot = pose.world_point(super::pivot(def.muzzle, &mounts.state[index], turret_yaw));
    let mut reach = mounts.state[index].reach;
    let (yaw, pitch) = super::angles(pose.local_dir(super::wanted(&game.world, vid, def, occupant, &input, pivot, &mut reach, 0.0)));
    let from = if matches!(def.aim, Aim::Pintle { .. }) { turret_yaw } else { 0.0 };
    (wrap_angle(yaw - from), pitch)
}

/// How far the round of mount `index` of `vid` passes from what its occupant's reticle is on, metres,
/// and how far off that is: the reticle camera's ray (`eye` behind the pivot) followed to the first
/// wall, vehicle or the ground. A round falls from the barrel's line: a shell under `GRAVITY`, a
/// machine gun's bullet under a share of it.
fn reticle_miss(game: &Game, vid: u32, index: usize, occupant: u32, eye: Eye) -> (f32, f32) {
    let pose = game.world.physics.car_pose(vid).unwrap();
    let mounts = game.world.entities.of::<Mounts>(vid);
    let (def, mount) = (&mounts.defs[index], mounts.state[index]);
    let turret_yaw = mounts.turret().map_or(0.0, |turret| turret.yaw);
    let input = game.world.entities.get::<Player>(occupant).unwrap().input;
    let look_dir = look(from_mrad(input.yaw), from_mrad(input.pitch()));
    let pivot = pose.world_point(super::pivot(def.muzzle, &mount, turret_yaw));
    let camera = eye.inside.map_or_else(|| super::eye_at(&game.world, pivot, look_dir, eye.back, eye.up), |at| pose.world_point(at));
    let t = game.world.physics.cast_ray(camera, look_dir, MOUNT_AIM_RANGE, vid).expect("the reticle is on something");
    let target = vec3::along(camera, look_dir, t);
    let yaw = if matches!(def.aim, Aim::Pintle { .. }) { turret_yaw + mount.yaw } else { mount.yaw };
    let (origin, dir) = aim_from(&pose, super::pivot(def.muzzle, &mount, turret_yaw), yaw, mount.pitch);
    let to = vec3::sub(target, origin);
    let falls = match def.fire {
        Fire::Shell { speed, .. } => Some((speed, GRAVITY)),
        Fire::Bullet { .. } => Some((BULLET_SPEED, GRAVITY * BULLET_GRAVITY_SCALE)),
        _ => None,
    };
    let miss = match falls {
        Some((speed, gravity)) => {
            // Across the ground to the target in the barrel's plane, how high the shell is there, and how
            // far the target stands to the side of that plane.
            let flat = dir[0].hypot(dir[2]);
            let (ahead, side) = ((to[0] * dir[0] + to[2] * dir[2]) / flat, (to[0] * dir[2] - to[2] * dir[0]) / flat);
            let along = ahead / flat;
            let height = dir[1] * along - 0.5 * gravity * (along / speed).powi(2);
            (height - to[1]).hypot(side)
        }
        _ => vec3::length(vec3::sub(to, dir.map(|v| v * vec3::dot(to, dir)))),
    };
    (miss, vec3::length(to))
}

/// The point `t` metres along the reticle camera's ray of mount `index` of `vid` for a look along
/// `look_dir`, counted from abreast of the gun's pivot: where to stand something for the reticle to be on it.
fn on_reticle(game: &Game, vid: u32, index: usize, look_dir: [f32; 3], t: f32) -> [f32; 3] {
    let pose = game.world.physics.car_pose(vid).unwrap();
    let mounts = game.world.entities.of::<Mounts>(vid);
    let (def, mount) = (&mounts.defs[index], mounts.state[index]);
    let turret_yaw = mounts.turret().map_or(0.0, |turret| turret.yaw);
    let Eye { back, up, .. } = def.eye.unwrap();
    let pivot = pose.world_point(super::pivot(def.muzzle, &mount, turret_yaw));
    vec3::along(super::eye_at(&game.world, pivot, look_dir, back, up), look_dir, back + t)
}

/// Feeds the gunner's look and trigger for `ticks` ticks, as `aim_and_hold`, holding each of `held` where it is put.
#[allow(clippy::too_many_arguments)]
fn aim_holding(game: &mut Game, id: u32, seq: &mut u32, yaw: f32, pitch: f32, buttons: u32, ticks: u32, held: &[(u32, [f32; 3])]) {
    for _ in 0..ticks {
        for &(who, at) in held {
            game.world.entities.get_mut::<Player>(who).unwrap().character.position = at;
        }
        aim_and_hold(game, id, seq, yaw, pitch, buttons, 1);
    }
}

/// A tank with a gunner in seat 1, settled, with the gunner's first frames queued.
fn crewed() -> (Game, u32, u32, u32) {
    let mut game = game();
    let (gunner, _inbox) = join(&mut game);
    let vid = tank(&game);
    seat(&mut game, gunner, vid, 1);
    let mut seq = 0;
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, 0, 90);
    (game, gunner, vid, seq)
}

#[test]
fn the_turret_follows_the_gunner_and_the_barrel_is_limited() {
    let (mut game, gunner, vid, mut seq) = crewed();
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, hull + 1.0, 0.3, 0, 180);
    let gun = turret(&game, vid);
    let (yaw, pitch) = wanted_angles(&game, vid, 0, gunner);
    assert!((yaw - 1.0).abs() < 0.05 && pitch >= 0.3, "towards the look, raised for the fall if anything: {yaw} {pitch}");
    assert!((gun.yaw - yaw).abs() < 0.02 && (gun.pitch - pitch).abs() < 0.02, "{gun:?}");
    // Looking far up asks for more than the barrel can do.
    aim_and_hold(&mut game, gunner, &mut seq, hull + 1.0, 1.2, 0, 180);
    assert!((turret(&game, vid).pitch - TANK_BARREL_MAX).abs() < 0.01);
    aim_and_hold(&mut game, gunner, &mut seq, hull - 2.5, 0.0, 0, 120);
    let turned = turret(&game, vid).yaw;
    assert!(turned < 1.0, "the turret slews at a limited rate, the short way round: {turned}");
}

#[test]
fn turret_slew_is_rate_limited() {
    let (mut game, gunner, vid, mut seq) = crewed();
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, hull + 2.0, 0.0, 0, 30);
    let yaw = turret(&game, vid).yaw;
    // 30 ticks is half a second: at most 0.7 rad, plus the jitter buffer's lag.
    assert!(yaw > 0.3 && yaw <= TANK_TURRET_SLEW * 0.5 + 0.01, "{yaw}");
}

/// A tank with a machine gunner in seat 2, settled.
fn mg_crewed() -> (Game, u32, u32, u32) {
    let mut game = game();
    let (gunner, inbox) = join(&mut game);
    std::mem::forget(inbox);
    let vid = tank(&game);
    seat(&mut game, gunner, vid, TANK_MG_SEAT);
    let mut seq = 0;
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, 0, 90);
    (game, gunner, vid, seq)
}

#[test]
fn the_roof_gun_holds_its_look_within_ninety_degrees_of_the_cannon() {
    let (mut game, gunner, vid, mut seq) = mg_crewed();
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, hull + 1.0, 0.5, 0, 120);
    let gun = shown(&game, vid, Show::Pintle);
    assert!((gun.yaw - 1.0).abs() < 0.02 && (gun.pitch - 0.5).abs() < 0.02, "{gun:?}");
    assert_eq!(turret(&game, vid).yaw, 0.0, "the cannon has not moved");
    // Further round than it goes.
    aim_and_hold(&mut game, gunner, &mut seq, hull + 2.5, 2.0, 0, 120);
    let gun = shown(&game, vid, Show::Pintle);
    assert!((gun.yaw - TANK_MG_YAW_LIMIT).abs() < 0.001 && (gun.pitch - TANK_MG_PITCH_MAX).abs() < 0.01, "{gun:?}");

    // The cannon turning towards the look gives the gun back what it needed: it stays on the look.
    game.world.entities.get_mut::<Mounts>(vid).unwrap().state[0].yaw = 1.5;
    aim_and_hold(&mut game, gunner, &mut seq, hull + 2.5, 0.0, 0, 120);
    assert!((shown(&game, vid, Show::Pintle).yaw - 1.0).abs() < 0.02);
    // And turning away pushes it along at the end of its arc.
    game.world.entities.get_mut::<Mounts>(vid).unwrap().state[0].yaw = -1.5;
    aim_and_hold(&mut game, gunner, &mut seq, hull + 2.5, 0.0, 0, 2);
    assert!(shown(&game, vid, Show::Pintle).yaw.abs() <= TANK_MG_YAW_LIMIT);
}

#[test]
fn the_three_seats_of_a_tank_work_apart() {
    let (mut game, gunner, vid, mut seq) = mg_crewed();
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    let (cannon, _inbox) = join(&mut game);
    seat(&mut game, cannon, vid, 1);
    for _ in 0..30 {
        seq += 1;
        game.handle(Command::Input(gunner, 0, vec![InputFrame { seq, strafe: 0, forward: 0, yaw: to_mrad(hull), buttons: BUTTON_FIRE, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
        game.handle(Command::Input(cannon, 0, vec![InputFrame { seq, strafe: 0, forward: 0, yaw: to_mrad(hull + 1.0), buttons: 0, pitch: 0, view: 0, slot: 0, collective: 0, hands: None }]));
        game.step();
    }
    assert!(shown(&game, vid, Show::Pintle).shots >= 4, "the machine gun fires");
    assert_eq!(turret(&game, vid).shots, 0, "and not the cannon");
    assert!(turret(&game, vid).yaw > 0.3, "whose gunner turns the turret");
}

#[test]
fn the_roof_gun_leaves_from_the_turret_and_turns_with_it() {
    let (mut game, gunner, vid, mut seq) = mg_crewed();
    let (victim, _inbox) = join(&mut game);
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    let quarter = std::f32::consts::FRAC_PI_2;
    // The cannon a quarter round to the left and the gun a little past it, looking there.
    game.world.entities.get_mut::<Mounts>(vid).unwrap().state[0].yaw = quarter;
    aim_and_hold(&mut game, gunner, &mut seq, hull + quarter + 0.5, 0.0, 0, 60);
    let pose = game.world.physics.car_pose(vid).unwrap();
    let (root, dir) = aim_from(&pose, on_turret(TANK_TURRET_PIVOT, TANK_MG_AT, quarter), quarter + 0.5, 0.0);
    game.world.entities.get_mut::<Player>(victim).unwrap().character.position = vec3::sub(vec3::along(root, dir, 20.0), [0.0, 0.3, 0.0]);
    aim_and_hold(&mut game, gunner, &mut seq, hull + quarter + 0.5, 0.0, BUTTON_FIRE, 60);
    assert!(game.world.entities.of::<crate::entities::Health>(victim).hp < PLAYER_MAX_HP || game.world.entities.has::<crate::mechanics::Wounds>(victim), "hit somewhere");
    assert_eq!(on_turret([0.0; 3], [1.0, 2.0, 0.0], 0.0), [1.0, 2.0, 0.0]);
    let [x, _, z] = on_turret([0.0; 3], [1.0, 0.0, 0.0], quarter);
    assert!(x.abs() < 1e-5 && (z + 1.0).abs() < 1e-5, "yaw + turns left, so the right side swings ahead: {x} {z}");
}

#[test]
fn the_roof_gun_jams_when_hot_shows_it_and_clears() {
    let (mut game, gunner, vid, mut seq) = mg_crewed();
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    let mut jammed_at = None;
    for tick in 0..60 * 10 {
        aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, BUTTON_FIRE, 1);
        if shown(&game, vid, Show::Pintle).jammed {
            jammed_at = Some(tick);
            break;
        }
    }
    let jammed_at = jammed_at.expect("the gun jams");
    assert!((60 * 4..60 * 8).contains(&jammed_at), "after about six seconds: {jammed_at} ticks");
    assert!(game.seen(vid).unwrap().pintle.unwrap().flags & shared::protocol::PINTLE_JAMMED != 0);
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, 0, 60 * 4);
    assert!(!shown(&game, vid, Show::Pintle).jammed, "cool again");
}

#[test]
fn the_roof_gun_goes_with_the_turret_but_not_with_the_breech() {
    let (mut game, gunner, vid, mut seq) = mg_crewed();
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    let slot = shared::armor::Part::Breech.slot().unwrap();
    let def = shared::vehicles::vehicle_def(KIND_TANK);
    assert!(def.armor.module(slot).is_some());
    assert!(def.mounts[1].needs == [shared::mounts::Need::Turret], "only the turret stops it");
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, BUTTON_FIRE, 30);
    let shots = shown(&game, vid, Show::Pintle).shots;
    assert!(shots > 0);
    crate::mechanics::armor::damage_turret(&mut game.world, vid, 255, None);
    assert!(!game.world.entities.alive(gunner), "the gunner went with it");
    assert_eq!(game.world.entities.of::<Seats>(vid).rider(TANK_MG_SEAT), None);
    assert_eq!(shown(&game, vid, Show::Pintle).shots, shots);
}

/// Loads the tank gun of `vid` with high explosive, its round against people.
fn load_he(game: &mut Game, vid: u32) {
    game.world.entities.get_mut::<Mounts>(vid).unwrap().state[0].alt = true;
}

#[test]
fn the_ammo_button_swaps_the_round_once_a_press_and_reloads_the_gun() {
    let (mut game, gunner, vid, mut seq) = crewed();
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, hull, 0.0, BUTTON_AMMO, 10);
    let gun = *game.world.entities.of::<Mounts>(vid).turret().unwrap();
    assert!(gun.alt, "held for ten ticks, it swapped once");
    assert!(gun.cooldown > 0, "and the gun is being loaded");
    aim_and_hold(&mut game, gunner, &mut seq, hull, 0.0, 0, 2);
    aim_and_hold(&mut game, gunner, &mut seq, hull, 0.0, BUTTON_AMMO, 3);
    assert!(!game.world.entities.of::<Mounts>(vid).turret().unwrap().alt, "and back");
}

#[test]
fn an_armour_piercing_shot_kills_whoever_it_strikes_but_bursts_small() {
    let (mut game, gunner, vid, mut seq) = crewed();
    let (victim, _inbox) = join(&mut game);
    let (near, _inbox2) = join(&mut game);
    let pose = game.world.physics.car_pose(vid).unwrap();
    let gun = turret(&game, vid);
    let (origin, dir) = aim(&pose, gun.yaw, gun.pitch);
    let at = |metres: f32, side: f32| std::array::from_fn::<f32, 3, _>(|i| origin[i] + dir[i] * metres + if i == 0 { side } else { 0.0 });
    game.world.entities.get_mut::<Player>(victim).unwrap().character.position = at(25.0, 0.0);
    game.world.entities.get_mut::<Player>(near).unwrap().character.position = at(25.0, 5.0);
    aim_and_hold(&mut game, gunner, &mut seq, pose.yaw(), 0.0, BUTTON_FIRE, 40);
    assert!(!game.world.entities.alive(victim));
    assert_eq!(game.world.entities.of::<crate::entities::Health>(near).hp, PLAYER_MAX_HP, "5 m off is out of its little burst");
}

#[test]
fn firing_hits_and_throws_a_soldier_in_the_line_of_fire() {
    let (mut game, gunner, vid, mut seq) = crewed();
    load_he(&mut game, vid);
    let (victim, _inbox) = join(&mut game);
    let pose = game.world.physics.car_pose(vid).unwrap();
    let gun = turret(&game, vid);
    let (origin, dir) = aim(&pose, gun.yaw, gun.pitch);
    game.world.entities.get_mut::<Player>(victim).unwrap().character.position = vec3::along(origin, dir, 25.0);

    aim_and_hold(&mut game, gunner, &mut seq, pose.yaw(), 0.0, BUTTON_FIRE, 3);
    assert_eq!(turret(&game, vid).shots, 1);
    // 25 m at 140 m/s is about ten ticks: the shell is on its way, and nobody is hurt yet.
    assert_eq!(game.world.in_flight().len(), 1, "the shell is in flight");
    assert_eq!(game.world.entities.of::<Player>(victim).character.knock, [0.0, 0.0]);
    aim_and_hold(&mut game, gunner, &mut seq, pose.yaw(), 0.0, 0, 30);
    assert!(game.world.in_flight().is_empty(), "and then it has burst");
    let character = &game.world.entities.of::<Player>(victim).character;
    let speed = character.knock[0].hypot(character.knock[1]);
    assert!(speed > 10.0, "blast knockback {speed}");
    // Thrown away from the tank, along the shell's way.
    assert!(character.knock[0] * dir[0] + character.knock[1] * dir[2] > 0.0);
    // At full health they live through a shell at their feet, and are knocked flat by it.
    assert!(game.world.entities.alive(victim));
    assert!(character.down > 0);
}

#[test]
fn a_direct_hit_kills_someone_wounded_and_the_gunner_gets_the_credit() {
    let (mut game, gunner, vid, mut seq) = crewed();
    load_he(&mut game, vid);
    let (victim, _inbox) = join(&mut game);
    let (near, _inbox2) = join(&mut game);
    let pose = game.world.physics.car_pose(vid).unwrap();
    let gun = turret(&game, vid);
    let (origin, dir) = aim(&pose, gun.yaw, gun.pitch);
    let at = |metres: f32, side: f32| std::array::from_fn::<f32, 3, _>(|i| origin[i] + dir[i] * metres + if i == 0 { side } else { 0.0 });
    game.world.entities.get_mut::<Player>(victim).unwrap().character.position = at(25.0, 0.0);
    // Caught at the edge of the blast: hurt, not dead.
    game.world.entities.get_mut::<Player>(near).unwrap().character.position = at(25.0, 5.0);
    // A shell at their feet is short of a soldier's full health; one already hurt it kills.
    game.world.entities.get_mut::<crate::entities::Health>(victim).unwrap().hp = 100;

    aim_and_hold(&mut game, gunner, &mut seq, pose.yaw(), 0.0, BUTTON_FIRE, 40);
    assert!(!game.world.entities.alive(victim));
    assert_eq!(game.world.entities.of::<Player>(gunner).score.kills, 1);
    let bystander = game.world.entities.of::<crate::entities::Health>(near).hp;
    assert!(game.world.entities.alive(near) && bystander < PLAYER_MAX_HP, "{bystander}");
}

#[test]
fn the_gun_reloads_between_shots_and_a_soldier_far_away_is_unharmed() {
    let (mut game, gunner, vid, mut seq) = crewed();
    let (bystander, _inbox) = join(&mut game);
    game.world.entities.get_mut::<Player>(bystander).unwrap().character.position = [0.0, STANDING_Y, 150.0];
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, BUTTON_FIRE, 60);
    assert_eq!(turret(&game, vid).shots, 1, "trigger held for a second: one shell");
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, BUTTON_FIRE, 60);
    assert_eq!(turret(&game, vid).shots, 2, "reloaded after a second and a half");
    assert_eq!(game.world.entities.of::<Player>(bystander).character.knock, [0.0, 0.0]);
}

#[test]
fn firing_kicks_the_tank_backwards() {
    let (mut game, gunner, vid, mut seq) = crewed();
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    let before = game.world.physics.car_pose(vid).unwrap();
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, BUTTON_FIRE, 3);
    let after = game.world.physics.car_pose(vid).unwrap();
    // The barrel points along the hull's nose, so the recoil is along its tail.
    assert!(after.forward_speed < -0.5, "{}", after.forward_speed);
    assert!(before.forward_speed.abs() < 0.1);
}

#[test]
fn a_lone_tank_driver_aims_and_fires_the_turret() {
    let mut game = game();
    let (driver, _inbox) = join(&mut game);
    let vid = tank(&game);
    seat(&mut game, driver, vid, 0);
    let mut seq = 0;
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, driver, &mut seq, hull + 1.0, 0.0, 0, 180);
    let (yaw, _) = wanted_angles(&game, vid, 0, driver);
    assert!((yaw - 1.0).abs() < 0.05, "towards the driver's look: {yaw}");
    assert!((turret(&game, vid).yaw - yaw).abs() < 0.02, "{:?}", turret(&game, vid));
    aim_and_hold(&mut game, driver, &mut seq, hull + 1.0, 0.0, BUTTON_FIRE, 3);
    assert_eq!(turret(&game, vid).shots, 1);
}

#[test]
fn a_gunner_climbing_in_takes_the_turret_from_the_driver() {
    let (mut game, gunner, vid, mut seq) = crewed();
    let (driver, _inbox) = join(&mut game);
    seat(&mut game, driver, vid, 0);
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    let mut driver_seq = 0;
    for _ in 0..120 {
        aim_and_hold(&mut game, driver, &mut driver_seq, hull + 1.5, 0.0, BUTTON_FIRE, 1);
        aim_and_hold(&mut game, gunner, &mut seq, hull, 0.0, 0, 1);
    }
    let gun = turret(&game, vid);
    assert_eq!(gun.shots, 0, "the driver's trigger does nothing");
    assert!(gun.yaw.abs() < 0.05, "the gun follows the gunner's look: {gun:?}");
}

#[test]
fn a_lone_strf_driver_fires_its_cannon() {
    let (mut game, gunner, vid, _) = strf_crewed();
    // The gunner gets out and the driver is alone in the hull.
    game.world.entities.get_mut::<Seats>(vid).unwrap()[1] = None;
    game.world.entities.get_mut::<Player>(gunner).unwrap().seat = None;
    let (driver, _inbox) = join(&mut game);
    seat(&mut game, driver, vid, 0);
    let mut driver_seq = 0;
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, driver, &mut driver_seq, yaw, 0.0, BUTTON_FIRE, 3);
    assert!(turret(&game, vid).shots >= 1);
}

#[test]
fn an_empty_tank_does_not_fire() {
    let mut game = game();
    let vid = tank(&game);
    for _ in 0..120 {
        game.step();
    }
    assert_eq!(turret(&game, vid).shots, 0);
}

#[test]
fn the_shell_stops_at_the_first_thing_it_meets() {
    let (mut game, gunner, vid, mut seq) = crewed();
    let (blocker, _a) = join(&mut game);
    let (behind, _b) = join(&mut game);
    let pose = game.world.physics.car_pose(vid).unwrap();
    // Both on the reticle's line: the gun is laid on the first.
    let ahead = look(pose.yaw(), 0.0);
    let held = [(blocker, on_reticle(&game, vid, 0, ahead, 15.0)), (behind, on_reticle(&game, vid, 0, ahead, 40.0))];
    aim_holding(&mut game, gunner, &mut seq, pose.yaw(), 0.0, 0, 60, &held);
    aim_holding(&mut game, gunner, &mut seq, pose.yaw(), 0.0, BUTTON_FIRE, 40, &held);
    let blocker_hp = game.world.entities.of::<crate::entities::Health>(blocker).hp;
    assert!(blocker_hp < PLAYER_MAX_HP, "{blocker_hp}");
    assert!(game.world.in_flight().is_empty());
    assert_eq!(game.world.entities.of::<Player>(behind).character.knock, [0.0, 0.0], "outside the blast radius");
}

#[test]
fn a_shell_takes_time_falls_and_lands_where_the_reticle_is() {
    let (mut game, gunner, vid, mut seq) = crewed();
    let pose = game.world.physics.car_pose(vid).unwrap();
    // Down at the ground some way ahead, inside the zero; the barrel comes up to throw the shell onto it.
    let pitch = -0.05;
    aim_and_hold(&mut game, gunner, &mut seq, pose.yaw(), pitch, 0, 120);
    let (miss, range) = reticle_miss(&game, vid, 0, gunner, Eye { back: GUNNER_BACK, up: GUNNER_UP, inside: None });
    assert!(range > 50.0 && range < MOUNT_ZERO_RANGE && miss < 0.1, "laid on it: {miss} m off at {range} m");
    assert!(turret(&game, vid).pitch > pitch + 0.02, "raised above the look for the fall: {:?}", turret(&game, vid));
    let ahead = look(pose.yaw(), pitch);
    let mark = game.world.physics.cast_ray(on_reticle(&game, vid, 0, ahead, 0.0), ahead, MOUNT_AIM_RANGE, vid).map(|t| on_reticle(&game, vid, 0, ahead, t)).unwrap();
    aim_and_hold(&mut game, gunner, &mut seq, pose.yaw(), pitch, BUTTON_FIRE, 1);
    let (mut last, mut ticks) = ([0.0; 3], 0);
    while ticks < 600 {
        match game.world.in_flight().values().next() {
            Some(shell) => last = shell.position,
            None if ticks > 0 => break,
            None => {}
        }
        aim_and_hold(&mut game, gunner, &mut seq, pose.yaw(), pitch, 0, 1);
        ticks += 1;
    }
    assert!(ticks > 10, "it is not instant: {ticks} ticks");
    // Last seen within a tick's flight (SHELL_SPEED / TICK_RATE) of where it was aimed, give or take the
    // few metres the lay runs long at this range (it measured 4 m over at 67 m on open ground; this test
    // used to pass only because a parked car stopped the shell short).
    let off = vec3::length(vec3::sub(last, mark));
    assert!(off < SHELL_SPEED / TICK_RATE as f32 + 5.0, "it lands on the mark: {off} m off, {last:?} against {mark:?}");
}

#[test]
fn a_shell_in_flight_is_in_the_snapshot_and_falls() {
    let (mut game, gunner, vid, mut seq) = crewed();
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, BUTTON_FIRE, 3);
    let listed = game.seen_projectiles();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].1.projectile.as_ref().unwrap().kind, PROJECTILE_SHELL);
    let before = game.world.in_flight().values().next().unwrap().velocity;
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, 0, 5);
    let after = game.world.in_flight().values().next().unwrap().velocity;
    assert!(after[1] < before[1] - 1.0, "gravity pulls it down: {before:?} to {after:?}");
}

/// A helicopter with a gunner in seat 1, settled on the ground, with the gunner's first frames queued.
fn heli_crewed() -> (Game, u32, u32, u32) {
    let mut game = game();
    let (gunner, _inbox) = join(&mut game);
    let vid = heli(&game);
    seat(&mut game, gunner, vid, 1);
    let mut seq = 0;
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, 0, 90);
    (game, gunner, vid, seq)
}

#[test]
fn the_nose_gun_follows_the_gunner_within_its_travel() {
    let (mut game, gunner, vid, mut seq) = heli_crewed();
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, hull + 0.5, -0.3, 0, 60);
    let gun = turret(&game, vid);
    let (yaw, pitch) = wanted_angles(&game, vid, 0, gunner);
    assert!((yaw - 0.5).abs() < 0.1 && pitch < 0.0, "near the look, at the ground it is on: {yaw} {pitch}");
    assert!((gun.yaw - yaw).abs() < 0.03 && (gun.pitch - pitch).abs() < 0.03, "{gun:?}");
    // Looking behind or high above asks for more than the mount can do.
    aim_and_hold(&mut game, gunner, &mut seq, hull + 2.5, 1.0, 0, 120);
    let gun = turret(&game, vid);
    assert!((gun.yaw - HELI_GUN_YAW_LIMIT).abs() < 0.01, "{gun:?}");
    assert!((gun.pitch - HELI_GUN_PITCH_MAX).abs() < 0.01, "{gun:?}");
}

#[test]
fn the_nose_gun_fires_a_burst_at_its_rate_and_only_for_the_gunner() {
    let (mut game, gunner, vid, mut seq) = heli_crewed();
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, BUTTON_FIRE, 60);
    let fired = turret(&game, vid).shots;
    let expected = (60 / PBV_CANNON_COOLDOWN_TICKS) as u8;
    assert!(fired.abs_diff(expected) <= 1, "{fired} rounds in a second, the Pbv's ten: expected about {expected}");
    // The Pbv's 20 mm rounds fly as bullets, which the client draws from the gun's counter: no shell.
    assert!(game.seen_projectiles().is_empty());

    // The pilot holding fire works nothing: only seat 1 has the gun.
    let mut alone = self::game();
    let (pilot, _inbox) = join(&mut alone);
    let vid = heli(&alone);
    seat(&mut alone, pilot, vid, 0);
    let mut seq = 0;
    aim_and_hold(&mut alone, pilot, &mut seq, 0.0, 0.0, BUTTON_FIRE, 30);
    assert_eq!(turret(&alone, vid).shots, 0);
}

#[test]
fn the_pilot_fires_rockets_that_accelerate_straight_ahead() {
    let mut game = game();
    let (pilot, _inbox) = join(&mut game);
    let vid = heli(&game);
    seat(&mut game, pilot, vid, 0);
    let mut seq = 0;
    aim_and_hold(&mut game, pilot, &mut seq, 0.0, 0.0, BUTTON_FIRE, 6);
    let fired = shown(&game, vid, Show::Hidden).shots;
    assert!(fired >= 1, "the pilot's trigger fires the pods");
    assert_eq!(turret(&game, vid).shots, 0, "the nose gun is the gunner's");
    let speed = |game: &Game| {
        game.world.in_flight().values().filter(|r| r.kind == PROJECTILE_ROCKET).map(|r| vec3::length(r.velocity)).fold(0.0, f32::max)
    };
    let early = speed(&game);
    aim_and_hold(&mut game, pilot, &mut seq, 0.0, 0.0, 0, 10);
    let later = speed(&game);
    assert!(early > 0.0 && later > early, "{early} then {later}");
    for rocket in game.world.in_flight().values().filter(|r| r.kind == PROJECTILE_ROCKET) {
        assert!(rocket.velocity[1].abs() < rocket.velocity[0].abs().max(rocket.velocity[2].abs()), "no arc: {rocket:?}");
    }
}

#[test]
fn the_walkers_driver_aims_with_the_upper_body_within_thirty_degrees_and_fires() {
    let mut game = game();
    let (driver, _inbox) = join(&mut game);
    let vid = game.world.entities.all::<Vehicle>().find(|(_, vehicle)| vehicle.kind == KIND_WALKER).expect("a walker is placed").0;
    seat(&mut game, driver, vid, 0);
    let mut seq = 0;
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, driver, &mut seq, hull, 0.0, 0, 90);
    // A look inside its travel is followed, whichever way the legs face.
    aim_and_hold(&mut game, driver, &mut seq, hull + 0.3, 0.1, 0, 90);
    let gun = turret(&game, vid);
    let (yaw, pitch) = wanted_angles(&game, vid, 0, driver);
    assert!((yaw - 0.3).abs() < 0.1, "near the look: {yaw}");
    assert!((gun.yaw - yaw).abs() < 0.03 && (gun.pitch - pitch).abs() < 0.03, "{gun:?}");
    // And one beyond it stops at the limit.
    aim_and_hold(&mut game, driver, &mut seq, hull + 1.5, 0.0, 0, 120);
    let gun = turret(&game, vid);
    assert!((gun.yaw - WALKER_TORSO_LIMIT).abs() < 0.01, "{gun:?}");
    // The driver's trigger fires the guns, at their rate, and a round is in the air.
    aim_and_hold(&mut game, driver, &mut seq, hull + 0.3, 0.0, BUTTON_FIRE, 60);
    let fired = turret(&game, vid).shots;
    let expected = (60 / WALKER_GUN_COOLDOWN_TICKS) as u8;
    assert!(fired.abs_diff(expected) <= 2, "{fired} rounds in a second, expected about {expected}");
}

fn strv(game: &Game) -> u32 {
    game.world.entities.all::<Vehicle>().find(|(_, vehicle)| vehicle.kind == KIND_STRV).expect("a Strv S is placed").0
}

#[test]
fn a_strv_driver_fires_the_hull_gun_and_only_elevation_follows_the_look() {
    let mut game = game();
    let (driver, _inbox) = join(&mut game);
    let vid = strv(&game);
    assert_eq!(game.world.entities.of::<Seats>(vid).iter().flatten().count(), 0);
    seat(&mut game, driver, vid, 0);
    let mut seq = 0;
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, driver, &mut seq, hull, 0.0, 0, 90);
    // Looking sideways does nothing to the gun, and looking up lifts the barrel to its limit.
    aim_and_hold(&mut game, driver, &mut seq, hull + 1.0, 1.2, 0, 120);
    let gun = turret(&game, vid);
    assert!(gun.yaw.abs() < 1e-6, "{gun:?}");
    assert!((gun.pitch - STRV_BARREL_MAX).abs() < 0.01, "{gun:?}");
    aim_and_hold(&mut game, driver, &mut seq, hull, -1.0, 0, 120);
    let gun = turret(&game, vid);
    assert!((gun.pitch - STRV_BARREL_MIN).abs() < 0.01, "{gun:?}");
    // The driver's trigger fires a shell, at the shell's cooldown, and kicks the hull back.
    aim_and_hold(&mut game, driver, &mut seq, hull, 0.0, BUTTON_FIRE, 3);
    assert_eq!(turret(&game, vid).shots, 1);
    assert!(game.world.physics.car_pose(vid).unwrap().forward_speed < -0.5);
    aim_and_hold(&mut game, driver, &mut seq, hull, 0.0, BUTTON_FIRE, SHELL_COOLDOWN_TICKS);
    assert_eq!(turret(&game, vid).shots, 2);
}

#[test]
fn an_empty_strv_does_not_fire() {
    let mut game = game();
    let vid = strv(&game);
    for _ in 0..60 {
        game.step();
    }
    assert_eq!(turret(&game, vid).shots, 0);
}

fn plane(game: &Game) -> u32 {
    game.world.entities.all::<Vehicle>().find(|(_, vehicle)| vehicle.kind == KIND_PLANE).expect("a plane is placed").0
}

/// A parked plane with a crewman in `seat`, settled, with their first frames queued looking along the nose.
fn plane_crewed(index: usize) -> (Game, u32, u32, u32) {
    let mut game = game();
    let (crewman, _inbox) = join(&mut game);
    let vid = plane(&game);
    seat(&mut game, crewman, vid, index);
    let mut seq = 0;
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, crewman, &mut seq, yaw, 0.0, 0, 90);
    (game, crewman, vid, seq)
}

/// The shot events of `weapon` seen while looking level along `yaw` and holding `buttons` for `ticks`.
fn hold_watching(game: &mut Game, id: u32, seq: &mut u32, yaw: f32, buttons: u32, ticks: u32, weapon: u8) -> Vec<ShotEvent> {
    let mut seen = vec![];
    for _ in 0..ticks {
        aim_and_hold(game, id, seq, yaw, 0.0, buttons, 1);
        seen.extend(game.world.shots.drain(..).filter(|shot| shot.weapon == weapon));
    }
    seen
}

#[test]
fn the_forward_guns_take_turns_and_hit_what_is_ahead_of_the_nose() {
    let (mut game, pilot, vid, mut seq) = plane_crewed(0);
    let (victim, _inbox) = join(&mut game);
    let pose = game.world.physics.car_pose(vid).unwrap();
    let (muzzle, dir) = aim_from(&pose, PLANE_GUN_PIVOTS[0], 0.0, 0.0);
    game.world.entities.get_mut::<Player>(victim).unwrap().character.position = vec3::sub(vec3::along(muzzle, dir, 25.0), [0.0, 0.3, 0.0]);
    let hp = game.world.entities.of::<Health>(vid).hp;

    let hits = hold_watching(&mut game, pilot, &mut seq, pose.yaw(), BUTTON_FIRE, 30, WEAPON_AUTOCANNON);
    let arms = shown(&game, vid, Show::Guns);
    let expected = (30 / PBV_CANNON_COOLDOWN_TICKS) as u8;
    assert!(arms.shots.abs_diff(expected) <= 1, "{} rounds in half a second, expected about {expected}", arms.shots);
    assert!(game.world.entities.of::<crate::entities::Health>(victim).hp < PLAYER_MAX_HP || game.world.entities.has::<crate::mechanics::Wounds>(victim), "the soldier ahead is hit");
    assert!(!hits.is_empty() && hits.iter().all(|shot| shot.shooter == vid), "{hits:?}");
    assert_eq!(game.world.entities.of::<Health>(vid).hp, hp, "its own guns never hurt the plane");
    assert!(game.world.in_flight().values().all(|round| round.kind == PROJECTILE_BULLET && round.hits.is_some()), "rounds are the gun's own bullets");
}

#[test]
fn the_forward_guns_jam_when_hot_and_clear_when_cool() {
    let (mut game, pilot, vid, mut seq) = plane_crewed(0);
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    let mut jammed_at = None;
    for tick in 0..60 * 8 {
        aim_and_hold(&mut game, pilot, &mut seq, yaw, 0.0, BUTTON_FIRE, 1);
        if shown(&game, vid, Show::Guns).jammed {
            jammed_at = Some(tick);
            break;
        }
    }
    let jammed_at = jammed_at.expect("the guns jam");
    assert!((60 * 3..60 * 6).contains(&jammed_at), "after about four seconds: {jammed_at} ticks");
    let shots = shown(&game, vid, Show::Guns).shots;
    aim_and_hold(&mut game, pilot, &mut seq, yaw, 0.0, BUTTON_FIRE, 60);
    assert_eq!(shown(&game, vid, Show::Guns).shots, shots, "a jammed gun does not fire");
    assert!(game.seen(vid).unwrap().arms.unwrap().flags & shared::protocol::ARMS_JAMMED != 0);
    aim_and_hold(&mut game, pilot, &mut seq, yaw, 0.0, 0, 60 * 3);
    assert!(!shown(&game, vid, Show::Guns).jammed, "cool again");
    aim_and_hold(&mut game, pilot, &mut seq, yaw, 0.0, BUTTON_FIRE, 20);
    assert!(shown(&game, vid, Show::Guns).shots != shots, "and firing");
}

#[test]
fn a_bomb_leaves_with_the_planes_speed_and_bursts_where_it_lands() {
    let (mut game, pilot, vid, mut seq) = plane_crewed(0);
    let pose = game.world.physics.car_pose(vid).unwrap();
    // Lift it up off the road and send it along at speed, then let one go.
    game.world.physics.reset_car(vid, [pose.position[0], 40.0, 60.0], pose.yaw());
    let (sin, cos) = pose.yaw().sin_cos();
    game.world.physics.kick_car(vid, [-sin * 30.0, 0.0, -cos * 30.0]);
    aim_and_hold(&mut game, pilot, &mut seq, pose.yaw(), 0.0, BUTTON_CROUCH, 1);
    aim_and_hold(&mut game, pilot, &mut seq, pose.yaw(), 0.0, 0, 1);
    let bombs: Vec<_> = game.world.in_flight().values().filter(|rocket| rocket.kind == PROJECTILE_BOMB).copied().collect();
    assert_eq!(bombs.len(), 1, "{:?}", game.world.in_flight());
    assert_eq!(shown(&game, vid, Show::Rack).ammo, PLANE_BOMBS - 1);
    let along = -sin * bombs[0].velocity[0] - cos * bombs[0].velocity[2];
    assert!(along > 25.0, "it carries the plane's speed: {:?}", bombs[0].velocity);
    let dropped_at = bombs[0].position;

    let bursts = hold_watching(&mut game, pilot, &mut seq, pose.yaw(), 0, 120, WEAPON_BOMB);
    assert_eq!(bursts.len(), 1, "it lands and bursts");
    let at = [bursts[0].x, bursts[0].y, bursts[0].z].map(|cm| cm as f32 / 100.0);
    let ahead = -sin * (at[0] - dropped_at[0]) - cos * (at[2] - dropped_at[2]);
    assert!(ahead > 20.0 && at[1] < 2.0, "well ahead of where it was let go, on the ground: {at:?}");
}

#[test]
fn the_rack_holds_four_bombs_and_fills_again_on_the_ground() {
    let (mut game, pilot, vid, mut seq) = plane_crewed(0);
    let pose = game.world.physics.car_pose(vid).unwrap();
    // On the ground the rack holds on to them.
    aim_and_hold(&mut game, pilot, &mut seq, pose.yaw(), 0.0, BUTTON_CROUCH, 60);
    assert_eq!(shown(&game, vid, Show::Rack).ammo, PLANE_BOMBS);
    // High up, held crouch drops one every half second, and the fifth is not there.
    game.world.physics.reset_car(vid, [pose.position[0], 120.0, 60.0], pose.yaw());
    let mut dropped = 0;
    for _ in 0..PLANE_BOMB_COOLDOWN_TICKS * 5 + 5 {
        let before: Vec<u32> = game.world.in_flight().keys().copied().collect();
        aim_and_hold(&mut game, pilot, &mut seq, pose.yaw(), 0.0, BUTTON_CROUCH, 1);
        dropped += game.world.in_flight().iter().filter(|(id, r)| r.kind == PROJECTILE_BOMB && !before.contains(id)).count();
    }
    assert_eq!((dropped, shown(&game, vid, Show::Rack).ammo), (PLANE_BOMBS as usize, 0));
    // Back home and standing still, the ground crew loads it again.
    game.world.physics.reset_car(vid, pose.position, pose.yaw());
    aim_and_hold(&mut game, pilot, &mut seq, pose.yaw(), 0.0, 0, PLANE_REARM_TICKS + 90);
    assert_eq!(shown(&game, vid, Show::Rack).ammo, PLANE_BOMBS);
}

#[test]
fn the_rear_gun_turns_all_the_way_round_but_never_fires_at_the_pilot() {
    let (mut game, gunner, vid, mut seq) = plane_crewed(1);
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    // Looking ahead over the pilot's head: the ring follows, the trigger does nothing.
    aim_and_hold(&mut game, gunner, &mut seq, hull, 0.2, BUTTON_FIRE, 60);
    let gun = turret(&game, vid);
    assert!(gun.yaw.abs() < 0.05 && (gun.pitch - 0.2).abs() < 0.05, "{gun:?}");
    assert_eq!(gun.shots, 0);
    // Straight behind, and up high.
    aim_and_hold(&mut game, gunner, &mut seq, hull + std::f32::consts::PI, 1.4, BUTTON_FIRE, 90);
    let gun = turret(&game, vid);
    assert!(wrap_angle(gun.yaw - std::f32::consts::PI).abs() < 0.05, "{gun:?}");
    assert!((gun.pitch - PLANE_REAR_PITCH_MAX).abs() < 0.01, "{gun:?}");
    assert!(gun.shots > 3, "{gun:?}");
    assert_eq!(shown(&game, vid, Show::Guns).shots, 0, "the gunner's trigger is not the pilot's");
}

#[test]
fn the_rear_gun_hits_a_soldier_behind_and_only_its_gunner_works_it() {
    let (mut game, gunner, vid, mut seq) = plane_crewed(1);
    let (victim, _inbox) = join(&mut game);
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, hull + std::f32::consts::PI, 0.0, 0, 60);
    let pose = game.world.physics.car_pose(vid).unwrap();
    let gun = turret(&game, vid);
    let (ring, dir) = aim_from(&pose, PLANE_REAR_PIVOT, gun.yaw, gun.pitch);
    // The plane sits tail down, so a level look sends the rounds over a standing soldier's head. The
    // victim is held up in the line of fire each tick, or they would fall out of it between rounds.
    let held = vec3::sub(vec3::along(ring, dir, 20.0), [0.0, 0.3, 0.0]);
    for _ in 0..30 {
        {
            let mut player = game.world.entities.get_mut::<Player>(victim).unwrap();
            player.character.position = held;
            player.character.vy = 0.0;
        }
        aim_and_hold(&mut game, gunner, &mut seq, hull + std::f32::consts::PI, 0.0, BUTTON_FIRE, 1);
    }
    assert!(game.world.entities.of::<crate::entities::Health>(victim).hp < PLAYER_MAX_HP || game.world.entities.has::<crate::mechanics::Wounds>(victim), "hit somewhere");

    // A pilot alone works only the forward guns.
    let (mut game, pilot, vid, mut seq) = plane_crewed(0);
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, pilot, &mut seq, yaw + std::f32::consts::PI, 0.0, BUTTON_FIRE, 30);
    assert_eq!(turret(&game, vid).shots, 0);
}

#[test]
fn machine_gun_rounds_hurt_a_plane_more_than_a_car() {
    let mut game = game();
    let (shooter, _inbox) = join(&mut game);
    let target = plane(&game);
    let car = game.world.entities.all::<Vehicle>().find(|(_, v)| v.kind == shared::protocol::KIND_JEEP).unwrap().0;
    // The broad-phase learns of the vehicles in the first step.
    game.step();
    let round = Round { damage: PLANE_GUN_DAMAGE, vehicle: PLANE_GUN_VEHICLE_DAMAGE, plane: PLANE_GUN_PLANE_DAMAGE, weapon: WEAPON_MG, range: 50.0, falloff: Falloff::NONE, pen: shared::armor::Pen::ball(10.0, 10.0, 1.0, 7.92) };
    for vid in [target, car] {
        let at = game.world.physics.car_pose(vid).unwrap().position;
        let origin = [at[0], at[1] + 20.0, at[2]];
        let (_, struck) = hitscan(&mut game.world, shooter, origin, [0.0, -1.0, 0.0], &round, 0, 0);
        assert!(struck);
    }
    assert_eq!(game.world.entities.of::<Health>(target).hp, shared::protocol::vehicle_hp(KIND_PLANE) - PLANE_GUN_PLANE_DAMAGE);
    assert_eq!(game.world.entities.of::<Health>(car).hp, 100 - PLANE_GUN_VEHICLE_DAMAGE);
}

#[test]
fn a_mortar_bomb_arcs_up_and_lands_on_the_range_it_was_dialled_to() {
    let mut game = game();
    let (gunner, _inbox) = join(&mut game);
    let vid = crate::mechanics::vehicles::add_vehicle(&mut game.world, KIND_MORTAR, [0.0, 1.0, 20.0], 0.0);
    seat(&mut game, gunner, vid, 0);
    let mut seq = 0;
    // Straight ahead, and the dial left where it starts.
    aim_and_hold(&mut game, gunner, &mut seq, 0.0, 0.0, BUTTON_FIRE, 2);
    assert_eq!(turret(&game, vid).shots, 1, "one bomb away");
    // It bursts where it meets the ground, and is gone the tick after. Track it until then.
    let (mut apex, mut last) = (0.0_f32, None);
    for _ in 0..900 {
        aim_and_hold(&mut game, gunner, &mut seq, 0.0, 0.0, 0, 1);
        match game.world.in_flight().values().next() {
            Some(rocket) => {
                apex = apex.max(rocket.position[1]);
                last = Some(rocket.position);
            }
            None => break,
        }
    }
    let [x, y, z] = last.expect("the bomb was in flight");
    assert!(game.world.in_flight().is_empty(), "and it has burst");
    assert!(apex > 10.0 && apex < 170.0, "it lobs high, to {apex} m");
    assert!(y < 3.0, "and bursts on the ground, not in the sky: {y} m up");
    let range = x.hypot(z - 20.0);
    assert!((range - MORTAR_RANGE_START).abs() < 10.0, "it was dialled to {MORTAR_RANGE_START} m and lands {range} m out");
}

#[test]
fn the_range_dial_walks_the_lob_and_the_elevation_follows_it() {
    let mut game = game();
    let (gunner, _inbox) = join(&mut game);
    let vid = crate::mechanics::vehicles::add_vehicle(&mut game.world, KIND_MORTAR, [0.0, 1.0, 20.0], 0.0);
    seat(&mut game, gunner, vid, 0);
    let mut seq = 0;
    // Dialled all the way out, the longest lob is the lowest elevation.
    aim_and_hold(&mut game, gunner, &mut seq, 0.0, 0.0, BUTTON_RANGE_UP, 600);
    let gun = turret(&game, vid);
    assert_eq!(gun.range, MORTAR_RANGE_MAX);
    assert!((gun.pitch - MORTAR_PITCH_MIN).abs() < 0.01, "45 degrees at the longest range: {}", gun.pitch);
    // And all the way in, it is nearly vertical, but never past the top of the travel.
    aim_and_hold(&mut game, gunner, &mut seq, 0.0, 0.0, BUTTON_RANGE_DOWN, 600);
    let gun = turret(&game, vid);
    assert_eq!(gun.range, MORTAR_RANGE_MIN);
    assert!(gun.pitch > 1.4 && gun.pitch <= MORTAR_PITCH_MAX, "nearly vertical at the shortest: {}", gun.pitch);
}

/// The field mortar's range dial.
fn mortar_dial() -> Dial {
    let Aim::Lob { dial, .. } = vehicle_def(KIND_MORTAR).mounts[0].aim else { panic!("the mortar lobs") };
    dial
}

#[test]
fn a_dials_range_undoes_its_pitch() {
    let dial = mortar_dial();
    for range in [MORTAR_RANGE_MIN, 80.0, MORTAR_RANGE_START, 200.0, MORTAR_RANGE_MAX] {
        let back = dial.range(dial.pitch(range));
        assert!((back - range).abs() < 0.5, "{range} m lays to {} rad and back to {back} m", dial.pitch(range));
    }
}

#[test]
fn a_mortar_gunner_holding_aim_lays_the_elevation_they_send_within_the_dials_band() {
    let mut game = game();
    let (gunner, _inbox) = join(&mut game);
    let vid = crate::mechanics::vehicles::add_vehicle(&mut game.world, KIND_MORTAR, [0.0, 1.0, 20.0], 0.0);
    seat(&mut game, gunner, vid, 0);
    let mut seq = 0;
    // The first tick puts the tube to its first lob; from there it rises at its slew.
    aim_and_hold(&mut game, gunner, &mut seq, 0.0, 0.0, 0, 1);
    let before = turret(&game, vid).pitch;
    aim_and_hold(&mut game, gunner, &mut seq, 0.0, 0.9, BUTTON_ALT, 30);
    let moved = (turret(&game, vid).pitch - before).abs();
    assert!((moved - MORTAR_ELEVATION_SLEW * 0.5).abs() < 0.01, "it takes its time: {moved} rad in half a second");
    aim_and_hold(&mut game, gunner, &mut seq, 0.0, 1.2, BUTTON_ALT, 120);
    let gun = turret(&game, vid);
    assert!((gun.pitch - 1.2).abs() < 0.002, "laid to what was sent: {}", gun.pitch);
    assert!((gun.range - mortar_dial().range(1.2)).abs() < 0.5, "and the dial shows its range: {}", gun.range);
    // Past either end of the dial it stops there.
    aim_and_hold(&mut game, gunner, &mut seq, 0.0, 0.3, BUTTON_ALT, 360);
    assert!((turret(&game, vid).pitch - mortar_dial().pitch(MORTAR_RANGE_MAX)).abs() < 0.002);
    aim_and_hold(&mut game, gunner, &mut seq, 0.0, 1.55, BUTTON_ALT, 360);
    assert!((turret(&game, vid).pitch - mortar_dial().pitch(MORTAR_RANGE_MIN)).abs() < 0.002);
}

#[test]
fn letting_go_of_aim_keeps_the_range_laid_from_above() {
    let mut game = game();
    let (gunner, _inbox) = join(&mut game);
    let vid = crate::mechanics::vehicles::add_vehicle(&mut game.world, KIND_MORTAR, [0.0, 1.0, 20.0], 0.0);
    seat(&mut game, gunner, vid, 0);
    let mut seq = 0;
    aim_and_hold(&mut game, gunner, &mut seq, 0.0, 1.3, BUTTON_ALT, 120);
    let laid = turret(&game, vid);
    // The look's pitch means nothing to the tube once aim is let go.
    aim_and_hold(&mut game, gunner, &mut seq, 0.0, -0.4, 0, 30);
    let gun = turret(&game, vid);
    assert!((gun.range - laid.range).abs() < 0.2 && (gun.pitch - laid.pitch).abs() < 0.005, "{laid:?} then {gun:?}");
}

#[test]
fn a_pak_is_laid_by_the_look_within_its_traverse_and_fires_a_tank_shell_flat() {
    let mut game = game();
    let (gunner, _inbox) = join(&mut game);
    let vid = crate::mechanics::vehicles::add_vehicle(&mut game.world, KIND_PAK, [0.0, 1.0, 20.0], 0.0);
    seat(&mut game, gunner, vid, 0);
    let mut seq = 0;
    aim_and_hold(&mut game, gunner, &mut seq, 0.0, 0.0, 0, 60);
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    // A little off the centre line it follows the look; far off it stops at the end of its traverse.
    aim_and_hold(&mut game, gunner, &mut seq, hull + 0.3, 0.1, 0, 90);
    let gun = turret(&game, vid);
    let (yaw, pitch) = wanted_angles(&game, vid, 0, gunner);
    assert!((yaw - 0.3).abs() < 0.1, "near the look: {yaw}");
    assert!((gun.yaw - yaw).abs() < 0.03 && (gun.pitch - pitch).abs() < 0.03, "laid on what the reticle is on: {} {}", gun.yaw, gun.pitch);
    aim_and_hold(&mut game, gunner, &mut seq, hull + 1.5, 1.0, 0, 120);
    let gun = turret(&game, vid);
    assert!((gun.yaw - PAK_TRAVERSE).abs() < 0.01 && (gun.pitch - PAK_PITCH_MAX).abs() < 0.01, "held at its travel: {} {}", gun.yaw, gun.pitch);

    aim_and_hold(&mut game, gunner, &mut seq, hull, 0.0, 0, 90);
    aim_and_hold(&mut game, gunner, &mut seq, hull, 0.0, BUTTON_FIRE, 2);
    assert_eq!(turret(&game, vid).shots, 1, "one shell away");
    let shell = *game.world.in_flight().values().next().expect("a shell in flight");
    assert_eq!(shell.kind, PROJECTILE_SHELL);
    let speed = vec3::length(shell.velocity);
    assert!((speed - SHELL_SPEED).abs() < 5.0, "at a tank shell's speed: {speed}");
    assert!(shell.velocity[2] < -0.95 * speed, "straight out of the muzzle, down -Z: {:?}", shell.velocity);
}

/// A hen standing off the road, `height` metres up, with a driver aboard and their first frames queued.
fn hen_crewed(height: f32) -> (Game, u32, u32, u32) {
    let mut game = game();
    let (driver, _inbox) = join(&mut game);
    let ground = game.world.map.ground.height_at(0.0, 60.0);
    let vid = super::super::vehicles::add_vehicle(&mut game.world, KIND_HEN, [0.0, ground + WALKER_LEG_LENGTH + WALKER_HALF_EXTENTS[1] + 0.2, 60.0], 0.0);
    seat(&mut game, driver, vid, 0);
    let mut seq = 0;
    aim_and_hold(&mut game, driver, &mut seq, 0.0, 0.0, 0, 60);
    if height > 0.0 {
        game.world.physics.reset_car(vid, [0.0, ground + height, 60.0], 0.0);
    }
    (game, driver, vid, seq)
}

fn eggs(game: &Game) -> Vec<Flying> {
    game.world.in_flight().values().filter(|rocket| rocket.kind == PROJECTILE_EGG).copied().collect()
}

#[test]
fn a_hen_lays_an_egg_behind_it_that_bursts_when_its_fuse_runs_out() {
    let (mut game, driver, vid, mut seq) = hen_crewed(0.0);
    let pose = game.world.physics.car_pose(vid).unwrap();
    aim_and_hold(&mut game, driver, &mut seq, 0.0, 0.0, BUTTON_FIRE, 1);
    aim_and_hold(&mut game, driver, &mut seq, 0.0, 0.0, 0, 1);
    let laid = eggs(&game);
    assert_eq!(laid.len(), 1, "{:?}", game.world.in_flight());
    let clutch = shown(&game, vid, Show::Rack);
    assert_eq!((clutch.ammo, clutch.shots), (HEN_EGGS - 1, 1));
    // Under the tail, which is behind the hull (+Z when it faces -Z).
    assert!(laid[0].position[2] > pose.position[2] + 1.5 && laid[0].position[1] < pose.position[1], "{:?} vs {pose:?}", laid[0].position);

    // Laid from a standing hen it lands too softly to smash, and goes off on its fuse.
    aim_and_hold(&mut game, driver, &mut seq, 0.0, 0.0, 0, HEN_EGG_FUSE_TICKS - 10);
    let resting = eggs(&game);
    assert_eq!(resting.len(), 1, "not before its fuse");
    assert!(resting[0].position[1] < 1.0, "it lies on the ground: {:?}", resting[0].position);
    aim_and_hold(&mut game, driver, &mut seq, 0.0, 0.0, 0, 20);
    assert!(eggs(&game).is_empty(), "it has burst");
}

#[test]
fn an_egg_dropped_from_high_up_smashes_where_it_lands() {
    let (mut game, driver, _, mut seq) = hen_crewed(25.0);
    aim_and_hold(&mut game, driver, &mut seq, 0.0, 0.0, BUTTON_FIRE, 1);
    aim_and_hold(&mut game, driver, &mut seq, 0.0, 0.0, 0, 1);
    assert_eq!(eggs(&game).len(), 1);
    // Watched until it is gone: it smashed on the ground with time left on its fuse.
    let mut last = eggs(&game)[0];
    for _ in 0..HEN_EGG_FUSE_TICKS {
        aim_and_hold(&mut game, driver, &mut seq, 0.0, 0.0, 0, 1);
        match eggs(&game).first() {
            Some(&egg) => last = egg,
            None => break,
        }
    }
    assert!(eggs(&game).is_empty(), "it burst");
    assert!(last.ttl > 20 && last.position[1] < 5.0, "on landing, well before its fuse: {last:?}");
}

#[test]
fn a_clutch_is_six_eggs_laid_one_at_a_time_and_grows_back() {
    let (mut game, driver, vid, mut seq) = hen_crewed(0.0);
    // Held for a second, it lays at its rate; the clutch runs out after six.
    aim_and_hold(&mut game, driver, &mut seq, 0.0, 0.0, BUTTON_FIRE, TICK_RATE);
    let expected = TICK_RATE.div_ceil(HEN_EGG_COOLDOWN_TICKS) as u8;
    assert_eq!(shown(&game, vid, Show::Rack).shots, expected);
    aim_and_hold(&mut game, driver, &mut seq, 0.0, 0.0, BUTTON_FIRE, TICK_RATE * 3);
    let clutch = shown(&game, vid, Show::Rack);
    assert!(clutch.ammo <= 1 && clutch.shots >= HEN_EGGS, "{clutch:?}");
    // Let go, and they come back one at a time.
    let before = clutch.ammo;
    aim_and_hold(&mut game, driver, &mut seq, 0.0, 0.0, 0, HEN_EGG_REGROW_TICKS + 1);
    assert_eq!(shown(&game, vid, Show::Rack).ammo, before + 1);
}

#[test]
fn a_mount_made_of_parts_no_vehicle_has_works() {
    // A rocket launcher on a ring behind a jeep's passenger: two rockets, one more a second.
    const LAUNCHER: &[MountDef] = &[MountDef {
        seat: 1,
        aim: Aim::Mount { centre: 0.0, yaw_limit: None, pitch: (-0.2, 0.6), slew: 2.0 },
        muzzle: Muzzle::One([0.0, 1.2, 0.5]),
        fire: Fire::Rocket { kind: PROJECTILE_ROCKET, speed: 20.0, ttl: ROCKET_TTL_TICKS },
        trigger: BUTTON_FIRE,
        cooldown: 10,
        spread: 0.0,
        recoil: 0.0,
        heat: 0.0,
        ammo: Some(Ammo { full: 2, refill: Refill::Regrow(TICK_RATE) }),
        needs: &[],
        show: Show::Hidden,
        eye: None,
        sight: false,
        stand_in: None,
    }];
    let mut game = game();
    let (passenger, _inbox) = join(&mut game);
    let ground = game.world.map.ground.height_at(0.0, 60.0);
    let vid = super::super::vehicles::add_vehicle(&mut game.world, shared::protocol::KIND_JEEP, [0.0, ground + 1.0, 60.0], 0.0);
    // Bolted on: the jeep is armed by having the component, and the room's own tick works it.
    game.world.entities.insert(vid, Mounts::fresh(LAUNCHER).unwrap());
    seat(&mut game, passenger, vid, 1);
    let mut seq = 0;
    aim_and_hold(&mut game, passenger, &mut seq, 0.0, 0.0, 0, 30);
    let launcher = |game: &Game| game.world.entities.of::<Mounts>(vid).state[0];
    assert_eq!(launcher(&game).shots, 0, "nothing fires without the trigger");

    // Looking straight back over the tailgate, trigger held.
    let behind = wrap_angle(game.world.physics.car_pose(vid).unwrap().yaw() + std::f32::consts::PI);
    aim_and_hold(&mut game, passenger, &mut seq, behind, 0.0, BUTTON_FIRE, TICK_RATE);
    assert_eq!((launcher(&game).shots, launcher(&game).ammo), (2, 0), "it runs out");
    // The second comes back a second after the first was fired, and goes at once.
    aim_and_hold(&mut game, passenger, &mut seq, behind, 0.0, BUTTON_FIRE, TICK_RATE - 5);
    assert_eq!(launcher(&game).shots, 3, "it gets one back a second after it began to run low");
    let yaw = launcher(&game).yaw;
    assert!((yaw.abs() - std::f32::consts::PI).abs() < 0.05, "it turned to look behind: {yaw}");
    assert!(game.world.in_flight().values().filter(|p| p.kind == PROJECTILE_ROCKET).all(|rocket| rocket.owner == passenger && rocket.source == vid));
}

/// A tupp off the road with a driver aboard, on a tick that puts its hits on odd ones: a hit on a
/// snapshot's tick goes out with it, before `hold_watching` can see it.
fn tupp_crewed() -> (Game, u32, u32, u32) {
    let mut game = game();
    let (driver, _inbox) = join(&mut game);
    let ground = game.world.map.ground.height_at(0.0, 60.0);
    let vid = super::super::vehicles::add_vehicle(&mut game.world, KIND_TUPP, [0.0, ground + WALKER_LEG_LENGTH + WALKER_HALF_EXTENTS[1] + 0.2, 60.0], 0.0);
    seat(&mut game, driver, vid, 0);
    let mut seq = 0;
    aim_and_hold(&mut game, driver, &mut seq, 0.0, 0.0, 0, 60);
    (game, driver, vid, seq)
}

#[test]
fn a_tupp_charges_then_burns_whatever_the_trigger_does_then_cools() {
    let (mut game, driver, vid, mut seq) = tupp_crewed();
    let early = hold_watching(&mut game, driver, &mut seq, 0.0, BUTTON_FIRE, TUPP_LASER_CHARGE_TICKS - 2, WEAPON_LASER);
    assert!(early.is_empty() && turret(&game, vid).charge > 0, "nothing while it charges");
    aim_and_hold(&mut game, driver, &mut seq, 0.0, 0.0, BUTTON_FIRE, 3);
    assert!(turret(&game, vid).beam > 0, "lit");
    // Letting go changes nothing now.
    let beams = hold_watching(&mut game, driver, &mut seq, 0.0, 0, TUPP_LASER_BURN_TICKS, WEAPON_LASER);
    let expected = (TUPP_LASER_BURN_TICKS / TUPP_LASER_HIT_TICKS) as usize;
    assert!(beams.len().abs_diff(expected) <= 2, "{} beams in a burn, expected about {expected}", beams.len());
    assert!(beams.iter().all(|shot| shot.shooter == vid), "{beams:?}");
    assert_eq!((turret(&game, vid).beam, turret(&game, vid).charge), (0, 0), "out");
    aim_and_hold(&mut game, driver, &mut seq, 0.0, 0.0, BUTTON_FIRE, TUPP_LASER_RECOVER_TICKS / 2);
    assert_eq!(turret(&game, vid).charge, 0, "still cooling");
    assert!(game.world.in_flight().is_empty(), "a beam is a hitscan");
}

/// A beam of the tupp's along -Z from 40 m out, level with a standing soldier's chest.
fn fire_beam(game: &mut Game, shooter: u32) -> ([f32; 3], bool) {
    // Long enough that no rewound picture still has anyone where they were.
    for _ in 0..=MAX_REWIND_TICKS {
        game.step();
    }
    let round = Round { damage: 30, vehicle: 14, plane: 30, weapon: WEAPON_LASER, range: 250.0, falloff: Falloff::NONE, pen: shared::armor::Pen::ap(60.0, 60.0, 1.0, 20.0) };
    beam(&mut game.world, shooter, [0.0, STANDING_Y + 0.5, 40.0], [0.0, 0.0, -1.0], &round, 0, 0, TUPP_LASER_RADIUS)
}

#[test]
fn a_beam_reaches_a_soldier_it_only_grazes() {
    let mut game = game();
    let (shooter, _a) = join(&mut game);
    let (grazed, _b) = join(&mut game);
    game.world.entities.get_mut::<Player>(shooter).unwrap().character.position = [-40.0, STANDING_Y, 40.0];
    game.world.entities.get_mut::<Player>(grazed).unwrap().character.position = [1.1, STANDING_Y, 15.0];
    let (end, _) = fire_beam(&mut game, shooter);
    assert!((end[2] - 15.0).abs() < 1.0, "it ends on the soldier 1.1 m off its middle: {end:?}");
}

#[test]
fn a_beam_passes_a_soldier_outside_it() {
    let mut game = game();
    let (shooter, _a) = join(&mut game);
    let (clear, _b) = join(&mut game);
    game.world.entities.get_mut::<Player>(shooter).unwrap().character.position = [-40.0, STANDING_Y, 40.0];
    game.world.entities.get_mut::<Player>(clear).unwrap().character.position = [3.0, STANDING_Y, 15.0];
    let (end, _) = fire_beam(&mut game, shooter);
    assert!(end[2] < 14.0, "3 m off is not in it: {end:?}");
}

#[test]
fn a_beam_stops_at_what_its_middle_meets() {
    let mut game = game();
    let (shooter, _a) = join(&mut game);
    let (front, _b) = join(&mut game);
    let (behind, _c) = join(&mut game);
    game.world.entities.get_mut::<Player>(shooter).unwrap().character.position = [-40.0, STANDING_Y, 40.0];
    game.world.entities.get_mut::<Player>(front).unwrap().character.position = [0.0, STANDING_Y, 25.0];
    game.world.entities.get_mut::<Player>(behind).unwrap().character.position = [1.0, STANDING_Y, 5.0];
    let (end, _) = fire_beam(&mut game, shooter);
    assert!((end[2] - 25.0).abs() < 1.0, "one target a stroke: {end:?}");
}

#[test]
fn letting_go_early_wastes_a_tupps_charge() {
    let (mut game, driver, vid, mut seq) = tupp_crewed();
    aim_and_hold(&mut game, driver, &mut seq, 0.0, 0.0, BUTTON_FIRE, TUPP_LASER_CHARGE_TICKS / 2);
    aim_and_hold(&mut game, driver, &mut seq, 0.0, 0.0, 0, 2);
    assert_eq!(turret(&game, vid).charge, 0);
}

/// A technical with a gunner on its machine gun (seat 2), settled.
fn technical_crewed() -> (Game, u32, u32, u32) {
    let mut game = game();
    let (gunner, inbox) = join(&mut game);
    std::mem::forget(inbox);
    let vid = crate::mechanics::vehicles::add_vehicle(&mut game.world, shared::protocol::KIND_TECHNICAL, [0.0, 2.0, 20.0], 0.0);
    seat(&mut game, gunner, vid, TECHNICAL_MG_SEAT);
    let mut seq = 0;
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, 0, 90);
    (game, gunner, vid, seq)
}

#[test]
fn a_technicals_gun_turns_all_the_way_round_and_only_its_gunner_fires_it() {
    let (mut game, gunner, vid, mut seq) = technical_crewed();
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    // Over the tailgate, then round over the cab.
    aim_and_hold(&mut game, gunner, &mut seq, hull + 3.0, 0.2, 0, 120);
    let gun = turret(&game, vid);
    assert!(wrap_angle(gun.yaw - 3.0).abs() < 0.02 && (gun.pitch - 0.2).abs() < 0.02, "{gun:?}");
    aim_and_hold(&mut game, gunner, &mut seq, hull - 0.5, 0.0, BUTTON_FIRE, 120);
    let gun = turret(&game, vid);
    assert!(wrap_angle(gun.yaw + 0.5).abs() < 0.02, "{gun:?}");
    assert!(gun.shots >= 4, "it fires: {gun:?}");
    assert!(!shared::vehicles::crew_gun(shared::protocol::KIND_TECHNICAL, TECHNICAL_MG_SEAT), "its gunner has no hands free for their own gun");
    assert!(shared::vehicles::crew_gun(shared::protocol::KIND_TECHNICAL, 1), "but the passenger does");
}

#[test]
fn a_technicals_gun_jams_when_hot_shows_it_and_clears() {
    let (mut game, gunner, vid, mut seq) = technical_crewed();
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    let mut jammed_at = None;
    for tick in 0..60 * 10 {
        aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, BUTTON_FIRE, 1);
        if turret(&game, vid).jammed {
            jammed_at = Some(tick);
            break;
        }
    }
    let jammed_at = jammed_at.expect("the gun jams");
    assert!((60 * 3..60 * 6).contains(&jammed_at), "after about four seconds: {jammed_at} ticks");
    let seen = game.seen(vid).unwrap().turret.unwrap();
    assert!(seen.flags & shared::protocol::TURRET_JAMMED != 0 && seen.heat > 240, "the gunner sees it: {seen:?}");
    let shots = turret(&game, vid).shots;
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, BUTTON_FIRE, 30);
    assert_eq!(turret(&game, vid).shots, shots, "a jammed gun does not fire");
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, 0, 60 * 4);
    assert!(!turret(&game, vid).jammed, "cool again");
    assert_eq!(game.seen(vid).unwrap().turret.unwrap().flags & shared::protocol::TURRET_JAMMED, 0);
}


/// A police helicopter on its skids with a gunner at its door gun (seat 1), settled, looking out of the door.
fn door_gun_crewed() -> (Game, u32, u32, u32) {
    let mut game = game();
    let (gunner, inbox) = join(&mut game);
    std::mem::forget(inbox);
    let vid = crate::mechanics::vehicles::add_vehicle(&mut game.world, shared::protocol::KIND_POLICE_HELI, [0.0, 1.35, 20.0], 0.0);
    assert!((turret(&game, vid).yaw - POLICE_HELI_GUN_YAW_CENTRE).abs() < 1e-6, "a fresh door gun points out of its door");
    seat(&mut game, gunner, vid, POLICE_HELI_GUN_SEAT);
    let mut seq = 0;
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, yaw + POLICE_HELI_GUN_YAW_CENTRE, 0.2, 0, 90);
    (game, gunner, vid, seq)
}

#[test]
fn the_door_gun_swings_round_the_right_side_and_stops_short_of_the_nose_and_the_tail() {
    let (mut game, gunner, vid, mut seq) = door_gun_crewed();
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    let gun = turret(&game, vid);
    assert!(wrap_angle(gun.yaw - POLICE_HELI_GUN_YAW_CENTRE).abs() < 0.02 && (gun.pitch - 0.2).abs() < 0.02, "out of the door: {gun:?}");
    let front = POLICE_HELI_GUN_YAW_CENTRE + POLICE_HELI_GUN_YAW_LIMIT;
    let back = POLICE_HELI_GUN_YAW_CENTRE - POLICE_HELI_GUN_YAW_LIMIT;
    // The nose, then the tail: it stops at the ends of its arc rather than fire through the airframe.
    aim_and_hold(&mut game, gunner, &mut seq, hull, 0.2, 0, 120);
    assert!((turret(&game, vid).yaw - front).abs() < 0.02, "{:?}", turret(&game, vid));
    aim_and_hold(&mut game, gunner, &mut seq, hull + std::f32::consts::PI, 0.2, 0, 180);
    assert!((turret(&game, vid).yaw - back).abs() < 0.02, "the long way round, not through the cabin: {:?}", turret(&game, vid));
    // The left side is out of its reach: it rests at whichever end it reached.
    aim_and_hold(&mut game, gunner, &mut seq, hull + 1.5, 0.2, 0, 120);
    let gun = turret(&game, vid);
    assert!((gun.yaw - front).abs() < 0.02 || (gun.yaw - back).abs() < 0.02, "{gun:?}");
    // Steeply down, to shoot from a hover.
    aim_and_hold(&mut game, gunner, &mut seq, hull + POLICE_HELI_GUN_YAW_CENTRE, -1.4, 0, 120);
    assert!((turret(&game, vid).pitch - POLICE_HELI_GUN_PITCH_MIN).abs() < 0.02, "{:?}", turret(&game, vid));
}

#[test]
fn the_door_gun_fires_jams_when_hot_shows_it_and_clears() {
    let (mut game, gunner, vid, mut seq) = door_gun_crewed();
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw() + POLICE_HELI_GUN_YAW_CENTRE;
    assert!(!shared::vehicles::crew_gun(shared::protocol::KIND_POLICE_HELI, POLICE_HELI_GUN_SEAT), "its gunner has their hands on the gun");
    let mut jammed_at = None;
    for tick in 0..60 * 12 {
        aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.2, BUTTON_FIRE, 1);
        if turret(&game, vid).jammed {
            jammed_at = Some(tick);
            break;
        }
    }
    let jammed_at = jammed_at.expect("the gun jams");
    assert!((60 * 4..60 * 8).contains(&jammed_at), "after about six seconds: {jammed_at} ticks");
    assert!(turret(&game, vid).shots > 40, "it fired ten a second until then");
    let seen = game.seen(vid).unwrap().turret.unwrap();
    assert!(seen.flags & shared::protocol::TURRET_JAMMED != 0 && seen.heat > 240, "the gunner sees it: {seen:?}");
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.2, 0, 60 * 5);
    assert!(!turret(&game, vid).jammed, "cool again");
}

#[test]
fn the_door_gunner_sits_inboard_of_the_gun_and_swings_with_it() {
    let pivot = POLICE_HELI_GUN_PIVOT;
    let out = shared::vehicles::seat_head(shared::protocol::KIND_POLICE_HELI, POLICE_HELI_GUN_SEAT, POLICE_HELI_GUN_YAW_CENTRE).unwrap();
    assert!(out[0] < pivot[0] - 0.5 && (out[2] - pivot[2]).abs() < 0.01, "behind the gun, facing out of the door: {out:?}");
    let forward = shared::vehicles::seat_head(shared::protocol::KIND_POLICE_HELI, POLICE_HELI_GUN_SEAT, POLICE_HELI_GUN_YAW_CENTRE + POLICE_HELI_GUN_YAW_LIMIT).unwrap();
    assert!(forward[2] > out[2] + 0.4 && forward[0] < POLICE_HELI_HALF_EXTENTS[0], "behind it again with it swung forward, and still aboard: {forward:?}");
}

#[test]
fn the_cannon_points_at_what_the_reticle_is_on_not_along_the_look() {
    let (mut game, gunner, vid, mut seq) = crewed();
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    // Down at the ground ahead: the camera is above and behind the gun, so a gun parallel to the look
    // would put the shell well short of the reticle.
    aim_and_hold(&mut game, gunner, &mut seq, hull, -0.06, 0, 240);
    let (miss, range) = reticle_miss(&game, vid, 0, gunner, Eye { back: GUNNER_BACK, up: GUNNER_UP, inside: None });
    assert!(range < 200.0, "the reticle is on the ground ahead: {range} m");
    assert!(miss < 0.1, "the barrel's line meets it: {miss} m off at {range} m");
}

#[test]
fn looking_down_the_sight_the_shell_lands_on_the_crosshair() {
    let (mut game, gunner, vid, mut seq) = crewed();
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, hull, -0.03, BUTTON_ALT, 240);
    let (miss, range) = reticle_miss(&game, vid, 0, gunner, Eye { back: 0.0, up: SIGHT_EYE_UP, inside: None });
    assert!(range < 200.0, "the crosshair is on the ground ahead: {range} m");
    assert!(miss < 0.1, "the round meets it: {miss} m off at {range} m");
}

#[test]
fn in_first_person_a_gunner_lays_the_gun_from_its_sights_eye() {
    // The roof gun has no sight to look down, but in first person its gunner looks from over its pivot.
    let (mut game, gunner, vid, mut seq) = mg_crewed();
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, hull + 0.4, -0.12, BUTTON_FIRST_PERSON, 240);
    let (miss, range) = reticle_miss(&game, vid, 1, gunner, Eye { back: 0.0, up: SIGHT_EYE_UP, inside: None });
    assert!(range < 200.0, "the crosshair is on the ground ahead: {range} m");
    assert!(miss < 0.1, "the round meets it: {miss} m off at {range} m");
}

#[test]
fn the_nose_gunners_first_person_reticle_is_where_the_round_lands() {
    let (mut game, gunner, vid, mut seq) = heli_crewed();
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, hull + 0.3, -0.15, BUTTON_FIRST_PERSON, 240);
    let eye = Eye { back: 0.0, up: 0.0, inside: Some(HELI_GUNNER_EYE) };
    let (miss, range) = reticle_miss(&game, vid, 0, gunner, eye);
    assert!(range < 100.0, "the crosshair is on the ground ahead: {range} m");
    assert!(miss < 0.1, "the round meets it: {miss} m off at {range} m");
}

#[test]
fn a_shell_is_laid_high_enough_to_fall_onto_its_mark() {
    // 200 m out on the level a shell falls about 20 m, so the barrel is raised about 6°.
    let dir = super::lay([0.0, 0.0, -200.0], SHELL_SPEED, GRAVITY).unwrap();
    assert!(dir[1] > 0.09 && dir[1] < 0.12, "{dir:?}");
    assert!(dir[0].abs() < 1e-6);
    // Further than it can throw, there is no arc.
    assert!(super::lay([0.0, 0.0, -5000.0], SHELL_SPEED, GRAVITY).is_none());
}

#[test]
fn the_roof_gun_and_a_technicals_gun_point_at_what_the_reticle_is_on() {
    let (mut game, gunner, vid, mut seq) = mg_crewed();
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, hull + 0.4, -0.12, 0, 240);
    let (miss, range) = reticle_miss(&game, vid, 1, gunner, Eye { back: ROOF_AIM_BACK, up: ROOF_AIM_UP, inside: None });
    assert!(range < 100.0 && miss < 0.1, "the roof gun: {miss} m off at {range} m");

    let (mut game, gunner, vid, mut seq) = technical_crewed();
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, hull - 0.3, -0.15, 0, 240);
    let (miss, range) = reticle_miss(&game, vid, 0, gunner, Eye { back: GUNNER_BACK, up: GUNNER_UP, inside: None });
    assert!(range < 100.0 && miss < 0.1, "the technical's gun: {miss} m off at {range} m");
}

#[test]
fn past_the_zero_a_shell_falls_short_of_the_reticle_and_the_gunner_aims_high() {
    let (mut game, gunner, vid, mut seq) = crewed();
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, hull, -0.02, 0, 120);
    let (miss, range) = reticle_miss(&game, vid, 0, gunner, Eye { back: GUNNER_BACK, up: GUNNER_UP, inside: None });
    assert!(range > 150.0, "far off: {range} m");
    // Only the first `MOUNT_ZERO_RANGE` of the fall is made up for: at 200 m about 10 m of it is not.
    assert!(miss > 4.0 && miss < 20.0, "it falls short: {miss} m at {range} m");
    let raised = turret(&game, vid).pitch;
    let (_, zeroed) = super::angles(super::lay([0.0, 0.0, -MOUNT_ZERO_RANGE], SHELL_SPEED, GRAVITY).unwrap());
    assert!(raised > -0.02 && raised < -0.02 + zeroed + 0.03, "raised for the zero's fall and no more: {raised}");
}

#[test]
fn the_lay_eases_to_a_new_distance_rather_than_jumping() {
    let (mut game, gunner, vid, mut seq) = crewed();
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    // On the ground close ahead, then up at what is far off, as when the reticle slides off a rise.
    aim_and_hold(&mut game, gunner, &mut seq, hull, -0.12, 0, 120);
    let near = turret(&game, vid).reach;
    assert!(near < 60.0, "{near}");
    aim_and_hold(&mut game, gunner, &mut seq, hull, 0.05, 0, 3);
    let soon = turret(&game, vid).reach;
    assert!(soon > near && soon < near * 2.0, "a few ticks on it has only begun to reach out: {near} to {soon}");
    aim_and_hold(&mut game, gunner, &mut seq, hull, 0.05, 0, 120);
    let up = look(hull, 0.05);
    let far = game.world.physics.cast_ray(on_reticle(&game, vid, 0, up, 0.0), up, MOUNT_AIM_RANGE, vid).unwrap_or(MOUNT_AIM_RANGE);
    let settled = turret(&game, vid).reach;
    assert!(far > near * 4.0 && (settled / far - 1.0).abs() < 0.01, "two seconds on it is laid on what is there: {settled} against {far}");
}

#[test]
fn a_technicals_bullets_fly_fall_and_land_on_the_reticle() {
    let (mut game, gunner, vid, mut seq) = technical_crewed();
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, hull, -0.06, 0, 240);
    let (miss, range) = reticle_miss(&game, vid, 0, gunner, Eye { back: GUNNER_BACK, up: GUNNER_UP, inside: None });
    assert!(range > 30.0 && range < MOUNT_ZERO_RANGE && miss < 0.1, "laid on it, fall and all: {miss} m off at {range} m");
    let mut round = None;
    for _ in 0..30 {
        aim_and_hold(&mut game, gunner, &mut seq, hull, -0.06, BUTTON_FIRE, 1);
        round = game.world.in_flight().values().next().copied();
        if round.is_some() {
            break;
        }
    }
    let round = round.expect("the round is a bullet in flight");
    assert_eq!(round.kind, PROJECTILE_BULLET);
    assert_eq!(round.hits.map(|hits| hits.damage), Some(TECHNICAL_MG_DAMAGE), "with the gun's own damage");
    assert!((vec3::length(round.velocity) - BULLET_SPEED).abs() < 0.1);
}

/// Flat ground at 0 over 600 m in 5 m cells, with a lake 10 m deep within 200 m of the middle, a
/// seaplane placed in the middle of it and another ashore, both heading -Z.
fn lake() -> Game {
    let side = 121u32;
    let wet = |i: u32, j: u32| {
        let (x, z) = (i as f32 * 5.0 - 300.0, j as f32 * 5.0 - 300.0);
        x.abs() <= 200.0 && z.abs() <= 200.0
    };
    let (mut heights, mut water) = (Vec::new(), Vec::new());
    for j in 0..side {
        for i in 0..side {
            heights.push(if wet(i, j) { -1000 } else { 0 });
            water.push(if wet(i, j) { 0 } else { shared::world::NO_WATER });
        }
    }
    let place = |x: i32| shared::world::PlacedVehicle { kind: KIND_SEAPLANE, at: [x, 0], yaw: 0.0 };
    let map = WorldFile {
        version: WORLD_VERSION,
        half_extent: 30_000,
        ground: shared::terrain::Ground { origin: -30_000, cell: 500, side, heights },
        water,
        spawns: vec![[-28_000, 0]],
        placed_vehicles: vec![place(0), place(-25_000)],
        ..Default::default()
    };
    
    Game::new(map, 0).unwrap()
}

/// The seaplanes of `lake`: the one afloat, then the one ashore.
fn seaplanes(game: &Game) -> [u32; 2] {
    let mut found: Vec<(u32, f32)> =
        game.world.entities.all::<Vehicle>().filter(|(_, vehicle)| vehicle.kind == KIND_SEAPLANE).map(|(id, _)| (id, game.world.physics.car_pose(id).unwrap().position[0])).collect();
    found.sort_by(|a, b| b.1.total_cmp(&a.1));
    [found[0].0, found[1].0]
}

/// The seaplane afloat on `lake` with a crewman in seat `index`, settled, looking along the nose.
fn seaplane_crewed(index: usize) -> (Game, u32, u32, u32) {
    let mut game = lake();
    let (crewman, _inbox) = join(&mut game);
    let [vid, _] = seaplanes(&game);
    seat(&mut game, crewman, vid, index);
    let mut seq = 0;
    aim_and_hold(&mut game, crewman, &mut seq, 0.0, 0.0, 0, 90);
    (game, crewman, vid, seq)
}

#[test]
fn a_seaplane_placed_on_a_lake_starts_afloat_and_one_ashore_stands_on_its_wheels() {
    let mut game = lake();
    for _ in 0..180 {
        game.step();
    }
    let [afloat, ashore] = seaplanes(&game).map(|vid| game.world.physics.car_pose(vid).unwrap());
    let rest = SEAPLANE_KEEL - SEAPLANE_DRAFT;
    assert!(afloat.position[0].abs() < 1.0 && (afloat.position[1] - rest).abs() < 0.8 && afloat.up_y > 0.95, "it rides the swell at its draft: {afloat:?}");
    assert!((ashore.position[1] - SEAPLANE_RIDE_HEIGHT).abs() < 0.05 && ashore.up_y > 0.99, "it stands on its wheels: {ashore:?}");
    assert!(game.world.entities.all::<Vehicle>().all(|(id, _)| !game.world.entities.dead(id)), "neither is hurt by it");
}

#[test]
fn a_seaplanes_guns_fire_from_both_seats() {
    let (mut game, pilot, vid, mut seq) = seaplane_crewed(0);
    aim_and_hold(&mut game, pilot, &mut seq, 0.0, 0.0, BUTTON_FIRE, 30);
    let expected = (30 / PBV_CANNON_COOLDOWN_TICKS) as u8;
    assert!(shown(&game, vid, Show::Guns).shots.abs_diff(expected) <= 1, "{} rounds in half a second", shown(&game, vid, Show::Guns).shots);

    let (mut game, gunner, vid, mut seq) = seaplane_crewed(1);
    // Looking aft, clear of the pilot.
    aim_and_hold(&mut game, gunner, &mut seq, std::f32::consts::PI, 0.0, 0, 90);
    aim_and_hold(&mut game, gunner, &mut seq, std::f32::consts::PI, 0.0, BUTTON_FIRE, 40);
    assert!(turret(&game, vid).shots >= 3, "the ring gun fires aft: {:?}", turret(&game, vid));
    assert!(game.seen(vid).unwrap().turret.is_some() && game.seen(vid).unwrap().arms.is_some(), "the snapshot shows its ring gun and its pilot's arms");
}

#[test]
fn a_seaplanes_rack_holds_its_bombs_afloat_and_fills_again_there() {
    let (mut game, pilot, vid, mut seq) = seaplane_crewed(0);
    let pose = game.world.physics.car_pose(vid).unwrap();
    // Afloat it is down, however deep the lake: the rack holds on to them.
    aim_and_hold(&mut game, pilot, &mut seq, 0.0, 0.0, BUTTON_CROUCH, 60);
    assert_eq!(shown(&game, vid, Show::Rack).ammo, PLANE_BOMBS);
    // High up and well away from where it lay, held crouch drops them all.
    game.world.physics.reset_car(vid, [0.0, 120.0, 150.0], 0.0);
    aim_and_hold(&mut game, pilot, &mut seq, 0.0, 0.0, BUTTON_CROUCH, PLANE_BOMB_COOLDOWN_TICKS * 5 + 5);
    assert_eq!(shown(&game, vid, Show::Rack).ammo, 0);
    // Back on the water and lying still, it is loaded again.
    game.world.physics.reset_car(vid, pose.position, 0.0);
    aim_and_hold(&mut game, pilot, &mut seq, 0.0, 0.0, 0, PLANE_REARM_TICKS + 240);
    assert_eq!(shown(&game, vid, Show::Rack).ammo, PLANE_BOMBS, "{:?}", game.world.physics.car_pose(vid));
}

/// A Strf 90 off the road with a gunner in its turret, settled and looking where the hull points.
fn strf_crewed() -> (Game, u32, u32, u32) {
    let mut game = game();
    let (gunner, _inbox) = join(&mut game);
    let vid = crate::mechanics::vehicles::add_vehicle(&mut game.world, shared::protocol::KIND_STRF, [0.0, STRF_RIDE_HEIGHT + 0.2, 25.0], 0.0);
    seat(&mut game, gunner, vid, 1);
    let mut seq = 0;
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, 0, 90);
    (game, gunner, vid, seq)
}

#[test]
fn a_strf_gunner_fires_armour_piercing_rounds_five_a_second_and_swaps_to_high_explosive() {
    let (mut game, gunner, vid, mut seq) = strf_crewed();
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, BUTTON_FIRE, 2);
    let listed = game.seen_projectiles();
    assert_eq!(listed[0].1.projectile.as_ref().unwrap().kind, shared::protocol::PROJECTILE_CANNON_AP, "armour-piercing first");
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, BUTTON_FIRE, 58);
    let fired = turret(&game, vid).shots;
    let expected = (60 / STRF_CANNON_COOLDOWN_TICKS) as u8;
    assert!(fired.abs_diff(expected) <= 1, "{fired} rounds in a second, expected about {expected}");

    // Let the rounds land, swap, and the next one is high explosive.
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, 0, 6 * 60);
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, BUTTON_AMMO, 2);
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, 0, STRF_CANNON_COOLDOWN_TICKS + 2);
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, BUTTON_FIRE, 2);
    let kinds: Vec<u8> = game.seen_projectiles().iter().map(|(_, seen)| seen.projectile.as_ref().unwrap().kind).collect();
    assert_eq!(kinds, [PROJECTILE_CANNON], "high explosive now");
    assert!(game.seen(vid).unwrap().turret.unwrap().flags & shared::protocol::TURRET_ALT != 0);
}

#[test]
fn a_strf_cannon_jams_when_hot_shows_it_and_clears() {
    let (mut game, gunner, vid, mut seq) = strf_crewed();
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    let mut jammed_at = None;
    for tick in 0..60 * 10 {
        aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, BUTTON_FIRE, 1);
        if turret(&game, vid).jammed {
            jammed_at = Some(tick);
            break;
        }
    }
    let jammed_at = jammed_at.expect("the cannon jams");
    assert!((60 * 3..60 * 7).contains(&jammed_at), "after about five seconds: {jammed_at} ticks");
    assert!(game.seen(vid).unwrap().turret.unwrap().flags & shared::protocol::TURRET_JAMMED != 0);
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, 0, 60 * 5);
    assert!(!turret(&game, vid).jammed, "cool again");
}

#[test]
fn a_strf_armour_piercing_round_goes_through_light_plate_but_not_a_tanks_glacis() {
    use crate::mechanics::projectiles::pen_of;
    let pen = pen_of(shared::protocol::PROJECTILE_CANNON_AP);
    let (he, tank_shell) = (pen_of(PROJECTILE_CANNON), pen_of(PROJECTILE_SHELL));
    assert!(pen.near > 30.0 && pen.near < 50.0, "through 30 mm, not 50: {pen:?}");
    assert!(pen.near > he.near && pen.near < tank_shell.near);
}

/// A Pbv 302 off the road with a gunner in its turret, settled and looking where the hull points.
fn pbv_crewed() -> (Game, u32, u32, u32) {
    let mut game = game();
    let (gunner, _inbox) = join(&mut game);
    let vid = crate::mechanics::vehicles::add_vehicle(&mut game.world, shared::protocol::KIND_PBV, [0.0, PBV_RIDE_HEIGHT + 0.2, 25.0], 0.0);
    seat(&mut game, gunner, vid, 1);
    let mut seq = 0;
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, 0, 90);
    (game, gunner, vid, seq)
}

#[test]
fn a_pbv_gunner_fires_solid_rounds_ten_a_second() {
    let (mut game, gunner, vid, mut seq) = pbv_crewed();
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, BUTTON_FIRE, 60);
    let fired = turret(&game, vid).shots;
    let expected = (60 / PBV_CANNON_COOLDOWN_TICKS) as u8;
    assert!(fired.abs_diff(expected) <= 1, "{fired} rounds in a second, expected about {expected}");
    // They fly as bullets, which the client draws from the gun's counter: no shell is replicated.
    assert!(game.seen_projectiles().is_empty());
}

#[test]
fn a_pbv_cannon_jams_when_hot_shows_it_and_clears() {
    let (mut game, gunner, vid, mut seq) = pbv_crewed();
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    let mut jammed_at = None;
    for tick in 0..60 * 10 {
        aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, BUTTON_FIRE, 1);
        if turret(&game, vid).jammed {
            jammed_at = Some(tick);
            break;
        }
    }
    let jammed_at = jammed_at.expect("the cannon jams");
    assert!((60 * 3..60 * 6).contains(&jammed_at), "after about four seconds: {jammed_at} ticks");
    assert!(game.seen(vid).unwrap().turret.unwrap().flags & shared::protocol::TURRET_JAMMED != 0);
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, 0, 60 * 5);
    assert!(!turret(&game, vid).jammed, "cool again");
}

#[test]
fn a_pbv_round_goes_through_another_pbv_and_a_strfs_side_but_no_side_of_a_tank() {
    use shared::mounts::Fire;
    use shared::vehicles::vehicle_def;
    let Fire::Bullet { pen, .. } = vehicle_def(shared::protocol::KIND_PBV).mounts[0].fire else { panic!("the Pbv 302 fires bullets") };
    let thinnest = |kind: u8| vehicle_def(kind).armor.plates.iter().filter(|plate| !plate.slit && plate.face == Some(shared::armor::Zone::Side)).map(|plate| plate.mm).fold(f32::MAX, f32::min);
    assert!(pen.near > thinnest(shared::protocol::KIND_PBV) && pen.near > thinnest(shared::protocol::KIND_STRF));
    assert!(pen.near < thinnest(shared::protocol::KIND_TANK), "{pen:?}");
}

/// An AMV off the road with its mortar operator in seat 1, settled and looking where the hull points.
fn amv_crewed() -> (Game, u32, u32, u32) {
    let mut game = game();
    let (operator, _inbox) = join(&mut game);
    let vid = crate::mechanics::vehicles::add_vehicle(&mut game.world, shared::protocol::KIND_AMV, [0.0, AMV_RIDE_HEIGHT + 0.2, 25.0], 0.0);
    seat(&mut game, operator, vid, 1);
    let mut seq = 0;
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, operator, &mut seq, yaw, 0.0, 0, 90);
    (game, operator, vid, seq)
}

#[test]
fn an_amvs_mortar_fires_a_pair_in_quick_succession_then_reloads_for_three_seconds() {
    let (mut game, operator, vid, mut seq) = amv_crewed();
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    // Held: the first round goes at once and the second a third of a second later.
    let mut fired_at = Vec::new();
    for tick in 0..60 * 5 {
        let before = turret(&game, vid).shots;
        aim_and_hold(&mut game, operator, &mut seq, yaw, 0.0, BUTTON_FIRE, 1);
        if turret(&game, vid).shots != before {
            fired_at.push(tick);
        }
    }
    assert!(fired_at.len() >= 3, "a pair, and the next pair: {fired_at:?}");
    assert_eq!(fired_at[1] - fired_at[0], AMV_COOLDOWN_TICKS, "the pair: {fired_at:?}");
    let gap = fired_at[2] - fired_at[1];
    assert!(gap.abs_diff(AMV_RELOAD_TICKS) <= 1, "then three seconds of loading: {gap} ticks");
    assert_eq!(fired_at[3] - fired_at[2], AMV_COOLDOWN_TICKS, "and another pair: {fired_at:?}");
}

#[test]
fn an_empty_amv_shows_it_is_loading_and_a_round_left_in_the_tubes_is_kept() {
    let (mut game, operator, vid, mut seq) = amv_crewed();
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    let flags = |game: &Game| game.seen(vid).unwrap().turret.unwrap().flags;
    // A press reaches the gun the tick after it is sent.
    aim_and_hold(&mut game, operator, &mut seq, yaw, 0.0, BUTTON_FIRE, 2);
    aim_and_hold(&mut game, operator, &mut seq, yaw, 0.0, 0, 30);
    assert_eq!(turret(&game, vid).ammo, 1, "one round fired, one left");
    assert_eq!(flags(&game) & shared::protocol::TURRET_EMPTY, 0, "not empty yet");
    aim_and_hold(&mut game, operator, &mut seq, yaw, 0.0, BUTTON_FIRE, 2);
    assert_eq!(turret(&game, vid).ammo, 0);
    assert_ne!(flags(&game) & shared::protocol::TURRET_EMPTY, 0, "it shows it is loading");
    aim_and_hold(&mut game, operator, &mut seq, yaw, 0.0, 0, AMV_RELOAD_TICKS + 1);
    assert_eq!(turret(&game, vid).ammo, AMV_ROUNDS, "both tubes loaded");
    assert_eq!(flags(&game) & shared::protocol::TURRET_EMPTY, 0);
}

#[test]
fn an_amvs_bombs_land_on_the_dialled_range_well_short_of_a_field_mortars_reach() {
    let (mut game, operator, vid, mut seq) = amv_crewed();
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    let start = game.world.physics.car_pose(vid).unwrap().position;
    // Dialled all the way out, so the tubes stand at 45 degrees.
    aim_and_hold(&mut game, operator, &mut seq, yaw, 0.0, BUTTON_RANGE_UP, 300);
    assert_eq!(turret(&game, vid).range, AMV_RANGE_MAX);
    let mut last = None;
    aim_and_hold(&mut game, operator, &mut seq, yaw, 0.0, BUTTON_FIRE, AMV_COOLDOWN_TICKS + 1);
    for _ in 0..900 {
        let flying: Vec<_> = game.world.in_flight().values().map(|bomb| (bomb.kind, bomb.position)).collect();
        if flying.is_empty() {
            break;
        }
        assert!(flying.iter().all(|&(kind, _)| kind == shared::protocol::PROJECTILE_AMV_BOMB));
        last = Some(flying[0].1);
        aim_and_hold(&mut game, operator, &mut seq, yaw, 0.0, 0, 1);
    }
    let [x, y, z] = last.expect("the bombs flew");
    assert!(y < 4.0, "they burst on the ground: {y} m up");
    let range = (x - start[0]).hypot(z - start[2]);
    assert!((range - AMV_RANGE_MAX).abs() < 15.0, "dialled to {AMV_RANGE_MAX} m, landed {range} m out");
    assert!(range < MORTAR_RANGE_MAX - 50.0, "well short of the field mortar's reach");
}

#[test]
fn an_amvs_bomb_bursts_smaller_than_a_field_mortars() {
    use super::projectiles::burst_of;
    let (amv, mortar) = (burst_of(shared::protocol::PROJECTILE_AMV_BOMB).unwrap(), burst_of(shared::protocol::PROJECTILE_MORTAR).unwrap());
    assert!(amv.radius < mortar.radius && amv.damage < mortar.damage && amv.knock < mortar.knock);
    assert!(amv.radius > 0.75 * mortar.radius && amv.damage > 0.75 * mortar.damage, "but only a little");
}

/// A Stridsbåt 90 on dry ground with its driver and its gunner aboard, settled and both looking where
/// the hull points.
fn cb90_crewed() -> (Game, u32, u32, u32, u32) {
    let mut game = game();
    let (driver, inbox) = join(&mut game);
    std::mem::forget(inbox);
    let (gunner, inbox) = join(&mut game);
    std::mem::forget(inbox);
    let vid = crate::mechanics::vehicles::add_vehicle(&mut game.world, shared::protocol::KIND_CB90, [0.0, CB90_HALF_EXTENTS[1] + 0.2, 30.0], 0.0);
    seat(&mut game, driver, vid, 0);
    seat(&mut game, gunner, vid, 1);
    let mut seq = 0;
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    for _ in 0..90 {
        aim_and_hold(&mut game, driver, &mut seq, yaw, 0.0, 0, 1);
        aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, 0, 1);
    }
    (game, driver, gunner, vid, seq)
}

#[test]
fn a_cb90s_cannon_turns_all_the_way_round_and_only_its_gunner_fires_it() {
    let (mut game, driver, gunner, vid, mut seq) = cb90_crewed();
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    // Round over the stern, and up.
    aim_and_hold(&mut game, gunner, &mut seq, hull + 3.0, 0.3, 0, 150);
    let gun = turret(&game, vid);
    assert!(wrap_angle(gun.yaw - 3.0).abs() < 0.05 && (gun.pitch - 0.3).abs() < 0.05, "{gun:?}");
    aim_and_hold(&mut game, gunner, &mut seq, hull + 3.0, 0.3, BUTTON_FIRE, 60);
    let fired = turret(&game, vid).shots;
    let expected = (60 / CB90_CANNON_COOLDOWN_TICKS) as u8;
    assert!(fired.abs_diff(expected) <= 1, "{fired} rounds in a second, expected about {expected}");
    assert_eq!(shown(&game, vid, Show::Pintle).shots, 0, "the gunner's trigger is not the driver's");
    assert!(game.seen(vid).unwrap().turret.is_some());
    // The driver's trigger fires the machine guns, not the cannon.
    aim_and_hold(&mut game, driver, &mut seq, hull, 0.0, BUTTON_FIRE, 30);
    assert_eq!(turret(&game, vid).shots, fired);
    assert!(shown(&game, vid, Show::Pintle).shots >= 8, "the machine guns fire");
    // Neither of the two at the guns has a hand free for their own; the riders on the after deck do.
    let kind = shared::protocol::KIND_CB90;
    assert!(!shared::vehicles::crew_gun(kind, 0) && !shared::vehicles::crew_gun(kind, 1));
    assert!(shared::vehicles::crew_gun(kind, 2) && shared::vehicles::crew_gun(kind, 3));
}

#[test]
fn a_cb90s_machine_guns_only_tilt_and_the_boat_aims_them() {
    let (mut game, driver, _, vid, mut seq) = cb90_crewed();
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    // Looking off to the side does not turn them: they stay fixed ahead, tilting only as far as they go.
    aim_and_hold(&mut game, driver, &mut seq, hull + 1.0, 0.6, 0, 120);
    let guns = shown(&game, vid, Show::Pintle);
    assert!(guns.yaw.abs() < 1e-4, "{guns:?}");
    assert!((guns.pitch - CB90_MG_PITCH_MAX).abs() < 0.02, "{guns:?}");
    let seen = game.seen(vid).unwrap().pintle.expect("the machine guns are replicated");
    assert_eq!(seen.yaw, 0);
    aim_and_hold(&mut game, driver, &mut seq, hull, -0.6, 0, 120);
    assert!((shown(&game, vid, Show::Pintle).pitch - CB90_MG_PITCH_MIN).abs() < 0.02);
    // The two barrels take turns.
    aim_and_hold(&mut game, driver, &mut seq, hull, 0.0, BUTTON_FIRE, 60);
    let fired = shown(&game, vid, Show::Pintle).shots;
    let expected = (60 / CB90_MG_COOLDOWN_TICKS) as u8;
    assert!(fired.abs_diff(expected) <= 1, "{fired} rounds in a second, expected about {expected}");
}

#[test]
fn a_cb90s_gunner_stands_out_in_the_ring_and_turns_with_the_cannon() {
    let (mut game, _, gunner, vid, mut seq) = cb90_crewed();
    let kind = shared::protocol::KIND_CB90;
    assert!(shared::vehicles::crew_shows(kind, 1));
    let ahead = shared::vehicles::seat_head(kind, 1, 0.0).unwrap();
    assert!(ahead[1] > CB90_TROOP_AT[1] + CB90_TROOP_HALF[1] + 0.5, "their head is out of the hatch: {ahead:?}");
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, hull + std::f32::consts::FRAC_PI_2, 0.0, 0, 150);
    let yaw = turret(&game, vid).yaw;
    let turned = shared::vehicles::seat_head(kind, 1, yaw).unwrap();
    assert!(turned[0] > 0.5, "turned to the left, they stand to the right of the gun: {turned:?}");
}

#[test]
fn a_cb90s_machine_guns_jam_when_hot_and_clear() {
    let (mut game, driver, _, vid, mut seq) = cb90_crewed();
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    let mut jammed_at = None;
    for tick in 0..60 * 10 {
        aim_and_hold(&mut game, driver, &mut seq, yaw, 0.0, BUTTON_FIRE, 1);
        if shown(&game, vid, Show::Pintle).jammed {
            jammed_at = Some(tick);
            break;
        }
    }
    let jammed_at = jammed_at.expect("the machine guns jam");
    assert!((60 * 4..60 * 7).contains(&jammed_at), "after about five seconds: {jammed_at} ticks");
    assert!(game.seen(vid).unwrap().pintle.unwrap().flags & shared::protocol::PINTLE_JAMMED != 0);
    aim_and_hold(&mut game, driver, &mut seq, yaw, 0.0, 0, 60 * 5);
    assert!(!shown(&game, vid, Show::Pintle).jammed, "cool again");
}

#[test]
fn a_cb90s_machine_guns_point_at_what_the_drivers_reticle_is_on_ahead() {
    let (mut game, driver, _, vid, mut seq) = cb90_crewed();
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, driver, &mut seq, hull, -0.12, 0, 240);
    let (miss, range) = reticle_miss(&game, vid, 1, driver, Eye { back: CB90_AIM_BACK, up: CB90_AIM_UP, inside: None });
    assert!(range < 150.0, "the reticle is on the ground ahead: {range} m");
    assert!(miss < 0.3, "the bullets meet it: {miss} m off at {range} m");
}

/// A Strv 122 off the road with a gunner (seat 1) or the commander (seat 2) aboard, settled.
fn strv122_crewed(seat_index: usize) -> (Game, u32, u32, u32) {
    let mut game = game();
    let (crew, inbox) = join(&mut game);
    std::mem::forget(inbox);
    let vid = crate::mechanics::vehicles::add_vehicle(&mut game.world, shared::protocol::KIND_STRV122, [0.0, STRV122_RIDE_HEIGHT + 0.2, 25.0], 0.0);
    seat(&mut game, crew, vid, seat_index);
    let mut seq = 0;
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, crew, &mut seq, yaw, 0.0, 0, 90);
    (game, crew, vid, seq)
}

#[test]
fn a_strv122_gunner_turns_the_turret_and_fires_the_120_mm_gun_slowly() {
    let (mut game, gunner, vid, mut seq) = strv122_crewed(1);
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, hull + 1.0, 0.1, 0, 120);
    let gun = turret(&game, vid);
    assert!((gun.yaw - 1.0).abs() < 0.05 && gun.pitch >= 0.1, "turned round and raised for the shell's drop: {gun:?}");
    aim_and_hold(&mut game, gunner, &mut seq, hull + 1.0, 0.1, BUTTON_FIRE, 2);
    assert_eq!(game.seen_projectiles().len(), 1, "one shell in the air");
    assert_eq!(turret(&game, vid).shots, 1);
    // The next round waits for the reload.
    aim_and_hold(&mut game, gunner, &mut seq, hull + 1.0, 0.1, BUTTON_FIRE, SHELL_COOLDOWN_TICKS / 2);
    assert_eq!(turret(&game, vid).shots, 1, "still reloading");
}

#[test]
fn a_strv122_commander_fires_the_roof_gun_which_jams_when_hot_and_clears() {
    let (mut game, commander, vid, mut seq) = strv122_crewed(STRV122_MG_SEAT);
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, commander, &mut seq, hull + 1.0, 0.3, 0, 120);
    let gun = shown(&game, vid, Show::Pintle);
    assert!((gun.yaw - 1.0).abs() < 0.02 && (gun.pitch - 0.3).abs() < 0.02, "{gun:?}");
    assert_eq!(turret(&game, vid).yaw, 0.0, "the cannon has not moved");
    let mut jammed_at = None;
    for tick in 0..60 * 12 {
        aim_and_hold(&mut game, commander, &mut seq, hull + 1.0, 0.3, BUTTON_FIRE, 1);
        if shown(&game, vid, Show::Pintle).jammed {
            jammed_at = Some(tick);
            break;
        }
    }
    let jammed_at = jammed_at.expect("the roof gun jams");
    assert!((60 * 3..60 * 10).contains(&jammed_at), "after some seconds: {jammed_at} ticks");
    aim_and_hold(&mut game, commander, &mut seq, hull + 1.0, 0.3, 0, 60 * 5);
    assert!(!shown(&game, vid, Show::Pintle).jammed, "cool again");
}

/// The smoke dischargers of vehicle `vid`, as they stand.
fn dischargers(game: &Game, vid: u32) -> Mount {
    let mounts = game.world.entities.of::<Mounts>(vid);
    let index = mounts.defs.iter().position(|def| matches!(def.fire, Fire::Salvo { .. })).expect("it has smoke dischargers");
    mounts.state[index]
}

/// The smoke canisters about, by id.
fn canisters(game: &Game) -> Vec<Flying> {
    game.world.in_flight().into_values().filter(|flying| flying.kind == PROJECTILE_SMOKE).collect()
}

#[test]
fn a_tank_gunner_pops_a_fan_of_smoke_canisters_ahead_of_the_turret() {
    let (mut game, gunner, vid, mut seq) = crewed();
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    // The turret swung a radian off the nose: the salvo goes where it points, not where the hull does.
    aim_and_hold(&mut game, gunner, &mut seq, hull + 1.0, 0.0, 0, 180);
    let facing = shared::quant::wrap_angle(hull + turret(&game, vid).yaw);
    aim_and_hold(&mut game, gunner, &mut seq, hull + 1.0, 0.0, BUTTON_SMOKE, 3);
    let thrown = canisters(&game);
    assert_eq!(thrown.len(), usize::from(SMOKE_CANISTERS), "one salvo");
    assert_eq!(dischargers(&game, vid).ammo, SMOKE_SALVOS - 1, "and it is spent");
    for canister in &thrown {
        let [x, y, z] = canister.velocity;
        let heading = (-x).atan2(-z);
        assert!(shared::quant::wrap_angle(heading - facing).abs() <= SMOKE_FAN / 2.0 + 0.05, "thrown ahead of the turret: {heading} against {facing}");
        assert!(y > 0.0, "and up: {:?}", canister.velocity);
    }
    let tank_at = game.world.physics.car_pose(vid).unwrap().position;
    aim_and_hold(&mut game, gunner, &mut seq, hull + 1.0, 0.0, 0, 150);
    for canister in canisters(&game) {
        assert_eq!(canister.velocity, [0.0; 3], "come to rest");
        let out = canister.position[0].hypot(canister.position[2]) - tank_at[0].hypot(tank_at[2]);
        let off = (canister.position[0] - tank_at[0]).hypot(canister.position[2] - tank_at[2]);
        assert!((10.0..45.0).contains(&off), "landed out ahead: {off} m ({out})");
    }
}

#[test]
fn the_dischargers_hold_two_salvos_then_the_crew_reloads_them() {
    let (mut game, gunner, vid, mut seq) = crewed();
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, BUTTON_SMOKE, SMOKE_COOLDOWN_TICKS + 5);
    assert_eq!(canisters(&game).len(), 2 * usize::from(SMOKE_CANISTERS), "two salvos, the second once the first is clear");
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, BUTTON_SMOKE, SMOKE_COOLDOWN_TICKS + 5);
    assert_eq!(dischargers(&game, vid).ammo, 0);
    assert_eq!(canisters(&game).len(), 2 * usize::from(SMOKE_CANISTERS), "and no more");
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, 0, SMOKE_RELOAD_TICKS + 5);
    assert_eq!(dischargers(&game, vid).ammo, SMOKE_SALVOS, "loaded again");
}

#[test]
fn smoke_canisters_go_out_after_their_time_and_hurt_nobody() {
    let (mut game, gunner, vid, mut seq) = crewed();
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    let hp = game.world.entities.of::<Health>(vid).hp;
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, BUTTON_SMOKE, 3);
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, 0, SMOKE_TICKS - 60);
    assert_eq!(canisters(&game).len(), usize::from(SMOKE_CANISTERS), "still smoking");
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.0, 0, 70);
    assert!(canisters(&game).is_empty(), "gone out");
    assert_eq!(game.world.entities.of::<Health>(vid).hp, hp);
}

#[test]
fn a_strv_driver_throws_smoke_along_the_hull() {
    let mut game = game();
    let (driver, _inbox) = join(&mut game);
    let vid = game.world.entities.all::<Vehicle>().find(|(_, vehicle)| vehicle.kind == KIND_STRV).unwrap().0;
    seat(&mut game, driver, vid, 0);
    let mut seq = 0;
    let hull = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, driver, &mut seq, hull, 0.0, 0, 60);
    aim_and_hold(&mut game, driver, &mut seq, hull + 1.5, 0.0, BUTTON_SMOKE, 3);
    let thrown = canisters(&game);
    assert_eq!(thrown.len(), usize::from(SMOKE_CANISTERS));
    for canister in &thrown {
        let [x, _, z] = canister.velocity;
        assert!(shared::quant::wrap_angle((-x).atan2(-z) - hull).abs() <= SMOKE_FAN / 2.0 + 0.05, "along the nose, whatever the look");
    }
}

#[test]
fn four_20_mm_rounds_shoot_a_planes_wing_off_and_the_next_goes_through_where_it_was() {
    use shared::armor::Part;
    let mut game = game();
    let (shooter, _inbox) = join(&mut game);
    let target = plane(&game);
    game.step();
    let round = Round {
        damage: PBV_CANNON_DAMAGE,
        vehicle: PBV_CANNON_VEHICLE_DAMAGE,
        plane: PBV_CANNON_PLANE_DAMAGE,
        weapon: WEAPON_AUTOCANNON,
        range: 50.0,
        falloff: Falloff::NONE,
        pen: shared::armor::Pen::ball(28.0, 16.0, 400.0, 20.0),
    };
    let [_, wy, wz] = PLANE_WING_CENTRE;
    let left = |game: &Game| {
        let at = game.world.physics.car_pose(target).unwrap().world_point([-2.5, wy, wz]);
        [at[0], at[1] + 10.0, at[2]]
    };
    let slot = Part::WingLeft.slot().unwrap();
    for shot in 1..=4 {
        let from = left(&game);
        let (_, struck) = hitscan(&mut game.world, shooter, from, [0.0, -1.0, 0.0], &round, 0, 0);
        assert!(struck, "round {shot} strikes the wing");
        game.step();
    }
    assert_eq!(game.world.entities.of::<Vehicle>(target).parts[slot], 0, "the left wing is gone");
    let full = shared::protocol::vehicle_hp(KIND_PLANE);
    assert_eq!(game.world.entities.of::<Health>(target).hp, full, "the wing took it all, and the fuselage none");
    let from = left(&game);
    hitscan(&mut game.world, shooter, from, [0.0, -1.0, 0.0], &round, 0, 0);
    assert_eq!(game.world.entities.of::<Health>(target).hp, full, "nothing is left there to hit");
    assert_eq!(game.world.entities.of::<Vehicle>(target).parts[Part::WingRight.slot().unwrap()], shared::consts::PLANE_WING_HP, "the right wing is untouched");
    // A round into the fuselage hurts the plane itself.
    let middle = game.world.physics.car_pose(target).unwrap().world_point([0.0, 0.0, 1.5]);
    hitscan(&mut game.world, shooter, [middle[0], middle[1] + 10.0, middle[2]], [0.0, -1.0, 0.0], &round, 0, 0);
    assert_eq!(game.world.entities.of::<Health>(target).hp, full - PBV_CANNON_PLANE_DAMAGE, "the fuselage takes its own");
}

#[test]
fn an_ions_wing_comes_off_under_its_own_kinds_bolts_and_rounds_then_pass_where_it_was() {
    use shared::armor::Part;
    let mut game = game();
    let (shooter, _inbox) = join(&mut game);
    let target = crate::mechanics::vehicles::add_vehicle(&mut game.world, KIND_ION, [0.0, ION_PANEL_HALF[1] + 0.2, 60.0], 0.0);
    game.step();
    let round = Round { damage: ION_GUN_DAMAGE, vehicle: ION_GUN_VEHICLE_DAMAGE, plane: ION_GUN_PLANE_DAMAGE, weapon: WEAPON_BLASTER, range: 50.0, falloff: Falloff::NONE, pen: shared::armor::Pen::ball(20.0, 12.0, 400.0, 14.0) };
    // Head on into the right wing's lower blade, from 20 m ahead of it.
    let line = |game: &Game| {
        let pose = game.world.physics.car_pose(target).unwrap();
        (pose.world_point([ION_BLADE_X, -0.8, -20.0]), pose.world_dir([0.0, 0.0, 1.0]))
    };
    let slot = Part::WingRight.slot().unwrap();
    let mut rounds = 0;
    while game.world.entities.of::<Vehicle>(target).parts[slot] > 0 && rounds < 20 {
        let (from, dir) = line(&game);
        let (_, struck) = hitscan(&mut game.world, shooter, from, dir, &round, 0, 0);
        assert!(struck, "round {rounds} strikes the wing");
        rounds += 1;
        game.step();
    }
    assert_eq!(game.world.entities.of::<Vehicle>(target).parts[slot], 0, "the right wing is gone after {rounds} bolts");
    assert!((3..=8).contains(&rounds), "a handful of bolts: {rounds}");
    let full = shared::protocol::vehicle_hp(KIND_ION);
    assert_eq!(game.world.entities.of::<Health>(target).hp, full, "the wing took it all, and the ball none");
    let (from, dir) = line(&game);
    assert!(game.world.physics.cast_ray_hit(from, dir, 40.0, 0).is_none_or(|(_, hit)| hit != Some(target)), "nothing is left there to meet");
    assert_eq!(game.world.entities.of::<Vehicle>(target).parts[Part::WingLeft.slot().unwrap()], ION_WING_HP, "the left wing is untouched");
}

#[test]
fn rounds_into_an_air_ambulances_tail_fan_shoot_it_away() {
    use shared::armor::Part;
    let mut game = game();
    let (shooter, _inbox) = join(&mut game);
    let target = crate::mechanics::for_tests::add_vehicle(&mut game.world, shared::protocol::KIND_AIR_AMBULANCE, [0.0, 1.3, 60.0], 0.0);
    game.step();
    let round = Round {
        damage: PBV_CANNON_DAMAGE,
        vehicle: PBV_CANNON_VEHICLE_DAMAGE,
        plane: PBV_CANNON_PLANE_DAMAGE,
        weapon: WEAPON_AUTOCANNON,
        range: 50.0,
        falloff: Falloff::NONE,
        pen: shared::armor::Pen::ball(28.0, 16.0, 400.0, 20.0),
    };
    let slot = Part::TailRotor.slot().unwrap();
    for shot in 1..=4 {
        let fan = game.world.physics.car_pose(target).unwrap().world_point(shared::consts::AIR_AMBULANCE_FAN_HUB);
        let (_, struck) = hitscan(&mut game.world, shooter, [fan[0] + 10.0, fan[1], fan[2]], [-1.0, 0.0, 0.0], &round, 0, 0);
        assert!(struck, "round {shot} strikes the fin");
        game.step();
    }
    assert_eq!(game.world.entities.of::<Vehicle>(target).parts[slot], 0, "the fan is gone");
    assert_eq!(game.world.entities.of::<Health>(target).hp, shared::protocol::vehicle_hp(shared::protocol::KIND_AIR_AMBULANCE), "and the airframe took none of it");
}

/// An Ion standing on its wings on the road, facing -Z, with a pilot in it looking along its nose.
fn ion_crewed() -> (Game, u32, u32, u32) {
    let mut game = game();
    let vid = crate::mechanics::vehicles::add_vehicle(&mut game.world, KIND_ION, [0.0, ION_PANEL_HALF[1] + 0.2, 40.0], 0.0);
    let (pilot, _inbox) = join(&mut game);
    seat(&mut game, pilot, vid, 0);
    let mut seq = 0;
    aim_and_hold(&mut game, pilot, &mut seq, 0.0, 0.0, 0, 90);
    (game, pilot, vid, seq)
}

#[test]
fn an_ions_blasters_take_turns_and_strike_what_is_where_they_cross_as_bolts() {
    let (mut game, pilot, vid, mut seq) = ion_crewed();
    let (victim, _inbox) = join(&mut game);
    let pose = game.world.physics.car_pose(vid).unwrap();
    // Every gun is toed in to the same point on the centre line ahead.
    let crossing = [0.0, 0.0, ION_GUN_PIVOTS[0][2] - ION_GUN_CONVERGE];
    for pivot in ION_GUN_PIVOTS {
        let way = super::toed_in(pivot, ION_GUN_CONVERGE);
        let reaches = vec3::along(pivot, way, vec3::distance(pivot, crossing));
        assert!(vec3::distance(reaches, crossing) < 1e-3, "the gun at {pivot:?} crosses at {reaches:?}");
    }
    game.world.entities.get_mut::<Player>(victim).unwrap().character.position = vec3::sub(pose.world_point(crossing), [0.0, 0.3, 0.0]);
    let hp = game.world.entities.of::<Health>(vid).hp;

    let hits = hold_watching(&mut game, pilot, &mut seq, pose.yaw(), BUTTON_FIRE, 30, WEAPON_BLASTER);
    let expected = (30 / ION_GUN_COOLDOWN_TICKS) as u8;
    let arms = shown(&game, vid, Show::Guns);
    assert!(arms.shots.abs_diff(expected) <= 1, "{} bolts in half a second, expected about {expected}", arms.shots);
    assert!(game.world.entities.of::<Health>(victim).hp < PLAYER_MAX_HP || game.world.entities.has::<crate::mechanics::Wounds>(victim), "the soldier ahead is hit");
    assert!(!hits.is_empty() && hits.iter().all(|shot| shot.shooter == vid), "struck as the Ion's blaster: {hits:?}");
    assert_eq!(game.world.entities.of::<Health>(vid).hp, hp, "its own bolts never hurt it");
    assert!(game.seen(vid).unwrap().arms.is_some() && game.seen(vid).unwrap().turret.is_none(), "the snapshot shows its guns as a pilot's");
}

#[test]
fn an_ions_blasters_jam_after_a_few_seconds_held_and_clear() {
    let (mut game, pilot, vid, mut seq) = ion_crewed();
    let mut jammed_at = None;
    for tick in 0..60 * 8 {
        aim_and_hold(&mut game, pilot, &mut seq, 0.0, 0.0, BUTTON_FIRE, 1);
        if shown(&game, vid, Show::Guns).jammed {
            jammed_at = Some(tick);
            break;
        }
    }
    let jammed_at = jammed_at.expect("the blasters jam");
    assert!((60 * 3..60 * 5).contains(&jammed_at), "after about three and a half seconds: {jammed_at} ticks");
    aim_and_hold(&mut game, pilot, &mut seq, 0.0, 0.0, 0, 60 * 4);
    assert!(!shown(&game, vid, Show::Guns).jammed, "cool again");
}

/// An Anvil standing 40 m out with its nose away from the middle of the test world, with `crewman` in
/// `seat_index`.
fn anvil_crewed(seat_index: usize) -> (Game, u32, u32, u32) {
    let mut game = game();
    let vid = crate::mechanics::vehicles::add_vehicle(&mut game.world, KIND_ANVIL, [0.0, ANVIL_POD_HALF[1] + 0.2, 40.0], std::f32::consts::PI);
    let (crewman, _inbox) = join(&mut game);
    seat(&mut game, crewman, vid, seat_index);
    let mut seq = 0;
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, crewman, &mut seq, yaw, 0.0, 0, 90);
    (game, crewman, vid, seq)
}

/// The fastest torpedo in flight, m/s.
fn torpedo_speed(game: &Game) -> f32 {
    game.world.in_flight().values().filter(|r| r.kind == PROJECTILE_TORPEDO).map(|r| vec3::length(r.velocity)).fold(0.0, f32::max)
}

#[test]
fn an_anvils_torpedo_leaves_slowly_and_speeds_up_to_a_third_of_a_rockets_speed_then_bursts_on_what_it_meets() {
    let (mut game, pilot, vid, mut seq) = anvil_crewed(0);
    // A jeep parked side on 200 m down its line, for the torpedo to meet once it is flying flat out: its
    // body comes down low enough for a torpedo skimming the ground, which passes under a tank's belly.
    let target = crate::mechanics::vehicles::add_vehicle(&mut game.world, KIND_JEEP, [0.0, 1.0, 240.0], std::f32::consts::FRAC_PI_2);
    let target_hp = game.world.entities.of::<Health>(target).hp;
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    aim_and_hold(&mut game, pilot, &mut seq, yaw, 0.0, BUTTON_ALT, 1);
    aim_and_hold(&mut game, pilot, &mut seq, yaw, 0.0, 0, 3);
    let torpedoes: Vec<_> = game.world.in_flight().values().filter(|r| r.kind == PROJECTILE_TORPEDO).copied().collect();
    assert_eq!(torpedoes.len(), 1, "one leaves its tube");
    assert!(torpedoes.iter().all(|t| t.owner == pilot && t.source == vid), "fired by the pilot from the Anvil");
    assert!(torpedo_speed(&game) < ANVIL_TORPEDO_SPEED + 5.0, "it leaves slowly: {}", torpedo_speed(&game));
    assert_eq!(shown(&game, vid, Show::Rack).ammo, ANVIL_TORPEDOES - 1);
    // It speeds up to its top speed, and bursts on the jeep well before its time is up.
    let (mut top, mut flew) = (0.0f32, None);
    for tick in 0..TORPEDO_TTL_TICKS {
        aim_and_hold(&mut game, pilot, &mut seq, yaw, 0.0, 0, 1);
        let speed = torpedo_speed(&game);
        top = top.max(speed);
        if speed == 0.0 {
            flew = Some(tick);
            break;
        }
    }
    assert!((TORPEDO_MAX_SPEED - 1.0..=TORPEDO_MAX_SPEED + 1.0).contains(&top) && top < ROCKET_MAX_SPEED / 2.0, "then flies at its top speed: {top}");
    assert!(flew.is_some_and(|ticks| ticks < TORPEDO_TTL_TICKS * 3 / 4), "it is gone before its time is up: {flew:?}");
    assert!(game.world.entities.get::<Health>(target).is_none_or(|health| health.hp < target_hp), "it burst on the jeep");
}

#[test]
fn an_anvil_carries_eight_torpedoes_fires_them_a_second_apart_and_one_comes_back_at_a_time() {
    let (mut game, pilot, vid, mut seq) = anvil_crewed(0);
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    assert_eq!(shown(&game, vid, Show::Rack).ammo, ANVIL_TORPEDOES);
    aim_and_hold(&mut game, pilot, &mut seq, yaw, 0.0, BUTTON_ALT, 3 * TICK_RATE + 30);
    assert_eq!(shown(&game, vid, Show::Rack).ammo, ANVIL_TORPEDOES - 4, "one a second while it is held");
    aim_and_hold(&mut game, pilot, &mut seq, yaw, 0.0, BUTTON_ALT, 6 * TICK_RATE);
    assert_eq!(shown(&game, vid, Show::Rack).ammo, 0, "all gone");
    aim_and_hold(&mut game, pilot, &mut seq, yaw, 0.0, 0, ANVIL_TORPEDO_REGROW_TICKS + 10);
    assert_eq!(shown(&game, vid, Show::Rack).ammo, 1, "one more comes back");
    assert!(game.seen(vid).unwrap().arms.is_some_and(|arms| arms.bombs == 1), "and the snapshot shows it");
}

#[test]
fn an_anvils_gunner_turns_the_blasters_all_the_way_round_and_fires_bolts_but_not_over_the_canopy() {
    let (mut game, gunner, vid, mut seq) = anvil_crewed(1);
    let yaw = game.world.physics.car_pose(vid).unwrap().yaw();
    // Over its tail.
    aim_and_hold(&mut game, gunner, &mut seq, yaw + std::f32::consts::PI, 0.3, 0, 2 * TICK_RATE);
    let shots = turret(&game, vid).shots;
    hold_watching(&mut game, gunner, &mut seq, yaw + std::f32::consts::PI, BUTTON_FIRE, 30, WEAPON_BLASTER);
    let seen = f32::from(game.seen(vid).unwrap().turret.expect("its turret is shown").yaw) / 1000.0;
    assert!((seen.abs() - std::f32::consts::PI).abs() < 0.1, "turned to the tail: {seen}");
    assert!(turret(&game, vid).shots >= shots + 3, "it fires bolts");
    // Straight ahead it is over the pilot's canopy, and holds fire.
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.3, 0, 2 * TICK_RATE);
    let shots = turret(&game, vid).shots;
    aim_and_hold(&mut game, gunner, &mut seq, yaw, 0.3, BUTTON_FIRE, 30);
    assert_eq!(turret(&game, vid).shots, shots, "not over the canopy");
}
