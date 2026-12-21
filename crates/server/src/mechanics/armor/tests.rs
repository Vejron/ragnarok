use shared::vec3;
use super::*;
use crate::entities::Health;
use super::super::projectiles::Flying;
use shared::armor::{Part, PenKind};
use crate::game::{Command, Game, Seat};
use shared::protocol::{KIND_ANVIL, KIND_HELI, KIND_ION, KIND_JEEP, KIND_PAK, KIND_WALKER, KIND_PLANE, KIND_STRF, KIND_STRV, KIND_TANK, KIND_TITAN, PROJECTILE_SHELL, PROJECTILE_TORPEDO, WEAPON_SHELL};
use shared::world::{Road, WORLD_VERSION, WorldFile};
use tokio::sync::{mpsc, oneshot};

fn strike(normal: [f32; 3], point: [f32; 3]) -> Strike {
    Strike { distance: 1.0, solid: None, normal, point }
}

fn on_turret(normal: [f32; 3], point: [f32; 3]) -> Strike {
    Strike { solid: Some(0), ..strike(normal, point) }
}

/// A unit vector `degrees` off straight into the front (+Z in the hull frame, towards the tail), turned
/// sideways about the vertical.
fn from_front(degrees: f32) -> [f32; 3] {
    let a = degrees.to_radians();
    [a.sin(), 0.0, a.cos()]
}

/// A tank gun's solid shot, and a rifle bullet, close in.
const SHOT: f32 = 90.0;
const BULLET: f32 = 8.0;

fn pierced(outcome: Outcome) -> f32 {
    match outcome {
        Outcome::Pierced { scale, .. } => scale,
        other => panic!("expected it to go through, got {other:?}"),
    }
}

fn blocked(outcome: Outcome) -> f32 {
    match outcome {
        Outcome::Blocked { mm, .. } => mm,
        other => panic!("expected the plate to stop it, got {other:?}"),
    }
}

/// Face `index` of a tracked `kind`'s outline, as a shot meets it on the hull's centre line: its outward
/// normal and its middle. Face 0 is the glacis.
fn face(kind: u8, index: usize) -> Strike {
    let profile = vehicle_def(kind).spec.profile;
    let ([z0, y0], [z1, y1]) = (profile[index], profile[(index + 1) % profile.len()]);
    let len = ((z1 - z0).powi(2) + (y1 - y0).powi(2)).sqrt();
    strike([0.0, (z1 - z0) / len, -(y1 - y0) / len], [0.0, (y0 + y1) / 2.0, (z0 + z1) / 2.0])
}

/// A unit vector into the front from `degrees` above level.
fn from_above(degrees: f32) -> [f32; 3] {
    let (sin, cos) = degrees.to_radians().sin_cos();
    [0.0, -sin, cos]
}

#[test]
fn a_level_shot_skids_off_the_strvs_long_glacis_and_one_plunging_onto_it_goes_through() {
    let glacis = face(KIND_STRV, 0);
    for degrees in [0.0, 5.0] {
        let level = judge(KIND_STRV, &glacis, from_above(degrees), SHOT, 0.0);
        assert!(matches!(level, Outcome::Ricochet { .. }), "{degrees} degrees down: {level:?}");
    }
    // So does one into the plate under the nose, and one from either front quarter.
    let under = judge(KIND_STRV, &face(KIND_STRV, 6), from_front(0.0), SHOT, 0.0);
    assert!(matches!(under, Outcome::Ricochet { .. }), "{under:?}");
    for degrees in [-50.0, 50.0] {
        let quarter = judge(KIND_STRV, &glacis, from_front(degrees), SHOT, 0.0);
        assert!(matches!(quarter, Outcome::Ricochet { .. }), "{quarter:?}");
    }
    // 40 mm lying 13 degrees above level is 180 mm along a level shot, for a round too big to turn aside.
    let mm = blocked(judge(KIND_STRV, &glacis, from_front(0.0), 150.0, 0.0));
    assert!((mm - 180.0).abs() < 5.0, "{mm}");
    // From 12 degrees up it bites and is stopped; from 25 it goes through.
    assert!(blocked(judge(KIND_STRV, &glacis, from_above(12.0), SHOT, 0.0)) > SHOT);
    let scale = pierced(judge(KIND_STRV, &glacis, from_above(25.0), SHOT, 0.0));
    assert!(scale > 0.5 && scale < 0.75, "with little to spare: {scale}");
}

#[test]
fn a_shell_goes_through_the_tanks_steeper_glacis_from_ahead_and_from_well_off_the_nose() {
    // 32 mm leaning back 57 degrees is 59 mm along a level shot.
    let glacis = face(KIND_TANK, 0);
    let mm = blocked(judge(KIND_TANK, &glacis, from_front(0.0), 50.0, 0.0));
    assert!((mm - 32.0 / 57f32.to_radians().cos()).abs() < 1.0, "{mm}");
    for degrees in [0.0, 35.0] {
        let shell = judge(KIND_TANK, &glacis, from_front(degrees), SHOT, 0.0);
        assert!(matches!(shell, Outcome::Pierced { plate: "glacis", .. }), "{shell:?}");
    }
    let grazing = judge(KIND_TANK, &glacis, from_front(60.0), SHOT, 0.0);
    assert!(matches!(grazing, Outcome::Ricochet { .. }), "{grazing:?}");
}

#[test]
fn a_shot_from_above_has_less_glacis_to_get_through_than_a_level_one() {
    let level = blocked(judge(KIND_TANK, &face(KIND_TANK, 0), from_front(0.0), 1.0, 0.0));
    let falling = blocked(judge(KIND_TANK, &face(KIND_TANK, 0), from_above(20.0), 1.0, 0.0));
    assert!(falling < level, "{falling} vs {level}");
}

#[test]
fn a_shot_into_the_plate_under_a_nose_or_a_tail_is_not_judged_as_belly() {
    for (kind, under_nose, under_tail) in [(KIND_TANK, 6, 4), (KIND_STRV, 6, 4), (shared::protocol::KIND_STRV122, 6, 4), (KIND_STRF, 5, 3), (KIND_PBV, 5, 3)] {
        let nose = judge(kind, &face(kind, under_nose), from_front(0.0), 1.0, 0.0);
        assert!(matches!(nose, Outcome::Blocked { plate: "lower front", .. } | Outcome::Ricochet { .. }), "{kind}: {nose:?}");
        let tail = judge(kind, &face(kind, under_tail), [0.0, 0.0, -1.0], 1.0, 0.0);
        assert!(matches!(tail, Outcome::Blocked { plate: "hull rear" | "rear ramp" | "rear doors", .. }), "{kind}: {tail:?}");
    }
}

#[test]
fn rifle_bullets_do_not_go_through_a_tank_anywhere_but_its_slits() {
    let glacis = face(KIND_TANK, 0);
    let faces = [
        (glacis.normal, glacis.point, [0.0, 0.0, 1.0]),
        ([1.0, 0.0, 0.0], [1.7, 0.0, 0.0], [-1.0, 0.0, 0.0]),
        ([0.0, 0.0, 1.0], [0.0, 0.0, 3.8], [0.0, 0.0, -1.0]),
        ([0.0, 1.0, 0.0], [0.0, 0.625, 0.0], [0.0, -1.0, 0.0]),
        ([0.0, 1.0, 0.0], [0.0, 0.625, 2.4], [0.0, -1.0, 0.0]),
    ];
    for (normal, point, dir) in faces {
        let outcome = judge(KIND_TANK, &strike(normal, point), dir, BULLET, 0.0);
        assert!(matches!(outcome, Outcome::Blocked { .. } | Outcome::Ricochet { .. }), "{point:?}: {outcome:?}");
        assert_eq!(outcome.share(shared::armor::PenKind::Ball), 0.0);
    }
    let visor = judge(KIND_TANK, &strike(glacis.normal, VISOR), [0.0, 0.0, 1.0], BULLET, 0.0);
    assert!(matches!(visor, Outcome::Pierced { slit: true, plate: "driver's visor", .. }), "{visor:?}");
    // The Strv's gunner's sight is a gap in its glacis too.
    let sight = judge(KIND_STRV, &strike(face(KIND_STRV, 0).normal, [-0.6, 0.6, -0.45]), [0.0, 0.0, 1.0], BULLET, 0.0);
    assert!(matches!(sight, Outcome::Pierced { slit: true, plate: "periscope", .. }), "{sight:?}");
}

/// Where the tank's driver's visor is in its glacis, in the hull frame.
const VISOR: [f32; 3] = [-0.7, 0.32, -3.15];

#[test]
fn a_shell_goes_through_the_side_easily_and_the_engine_grille_more_easily_than_the_roof() {
    let side = pierced(judge(KIND_TANK, &strike([1.0, 0.0, 0.0], [1.7, 0.0, 0.0]), [-1.0, 0.0, 0.0], SHOT, 0.0));
    let nose = pierced(judge(KIND_TANK, &face(KIND_TANK, 0), from_front(0.0), SHOT, 0.0));
    assert!(side > nose, "{side} vs {nose}");
    // A heavy machine gun's 15 mm goes through the 10 mm grille but not the 12 mm roof beside it.
    let grille = judge(KIND_TANK, &strike([0.0, 1.0, 0.0], [0.0, 0.625, 2.4]), [0.0, -1.0, 0.0], 11.0, 0.0);
    let roof = judge(KIND_TANK, &strike([0.0, 1.0, 0.0], [0.0, 0.625, -1.5]), [0.0, -1.0, 0.0], 11.0, 0.0);
    assert!(matches!(grille, Outcome::Pierced { .. }) && matches!(roof, Outcome::Blocked { .. }), "{grille:?} {roof:?}");
}

#[test]
fn a_jeeps_sheet_steel_is_no_match_for_anything_and_a_plane_is_less() {
    let side = strike([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
    let toward = |degrees: f32| {
        let a = degrees.to_radians();
        [-a.cos(), 0.0, a.sin()]
    };
    assert!(matches!(judge(KIND_JEEP, &side, toward(60.0), BULLET, 0.0), Outcome::Pierced { .. }));
    // Only a graze keeps a bullet out, and a pistol's skids off.
    assert!(matches!(judge(KIND_JEEP, &side, toward(86.0), BULLET, 0.0), Outcome::Blocked { .. }));
    assert!(matches!(judge(KIND_JEEP, &side, toward(86.0), 2.0, 0.0), Outcome::Ricochet { .. }));
    assert!(matches!(judge(KIND_JEEP, &side, toward(86.0), SHOT, 0.0), Outcome::Pierced { .. }), "a shell bites in");
    assert!(matches!(judge(KIND_PLANE, &side, toward(89.0), BULLET, 0.0), Outcome::Pierced { .. }));
}

#[test]
fn a_turrets_plates_turn_with_it() {
    // From the left, square onto the drum: its 30 mm side with the gun ahead...
    // Low on the drum, under the mantlet once it has turned.
    let hit = on_turret([-1.0, 0.0, 0.0], [-1.15, 0.75, -0.4]);
    let ahead = judge(KIND_TANK, &hit, [1.0, 0.0, 0.0], 40.0, 0.0);
    assert!(matches!(ahead, Outcome::Pierced { turret: true, plate: "turret side", .. }), "{ahead:?}");
    // ...its 50 mm front once it has turned to face the shot.
    let facing = judge(KIND_TANK, &hit, [1.0, 0.0, 0.0], 40.0, std::f32::consts::FRAC_PI_2);
    assert!(matches!(facing, Outcome::Blocked { turret: true, plate: "turret front", .. }), "{facing:?}");
    let a = 80f32.to_radians();
    assert!(matches!(judge(KIND_TANK, &hit, [a.cos(), 0.0, a.sin()], 40.0, 0.0), Outcome::Ricochet { .. }), "a grazing shot turns off the drum");
}

#[test]
fn the_paks_shield_stops_a_rifle_round_but_not_through_its_sight_gap() {
    let shield = on_turret([0.0, 0.0, -1.0], [-0.4, 0.2, -0.98]);
    assert!(matches!(judge(KIND_PAK, &shield, [0.0, 0.0, 1.0], BULLET, 0.0), Outcome::Blocked { .. }));
    let gap = on_turret([0.0, 0.0, -1.0], [0.25, 0.3, -0.98]);
    assert!(matches!(judge(KIND_PAK, &gap, [0.0, 0.0, 1.0], BULLET, 0.0), Outcome::Pierced { slit: true, .. }));
    let sniper = judge(KIND_PAK, &shield, [0.0, 0.0, 1.0], 12.0, 0.0);
    assert!(matches!(sniper, Outcome::Pierced { .. }), "{sniper:?}");
}

#[test]
fn reflecting_mirrors_about_the_normal() {
    let out = reflect([0.6, 0.0, 0.8], [0.0, 0.0, -1.0]);
    assert!((out[0] - 0.6).abs() < 1e-6 && (out[2] + 0.8).abs() < 1e-6, "{out:?}");
}

// --- in the game ---

fn game() -> Game {
    let spawns: Vec<[i32; 2]> = [[-25_000, 0], [25_000, 0]].into_iter().chain((0..11).map(|i| [i * 2700 - 12_000, 0])).collect();
    let map = WorldFile {
        version: WORLD_VERSION,
        half_extent: 30_000,
        placed_vehicles: crate::mechanics::for_tests::parked(&spawns, &[KIND_JEEP, KIND_TANK, KIND_STRV, KIND_HELI, KIND_WALKER]),
        spawns,
        roads: vec![Road { width: 800, kind: 0, carried: false, points: vec![[-30_000, 0], [30_000, 0]], ..Default::default() }],
        ..Default::default()
    };
    let mut game = Game::new(map, 0).unwrap();
    for _ in 0..90 {
        game.step();
    }
    game
}

fn of_kind(game: &Game, kind: u8) -> u32 {
    game.world.entities.all::<Vehicle>().find(|(_, v)| v.kind == kind).expect("placed").0
}

/// Fires a shell at the middle of vehicle `vid` from 12 m away in the hull-frame direction `local_from`.
fn shoot(game: &mut Game, vid: u32, local_from: [f32; 3]) -> Vec<ShotEvent> {
    shoot_at(game, vid, [0.0; 3], local_from)
}

/// Fires a shell at hull-frame point `target` on vehicle `vid` from 12 m away in the direction `local_from`,
/// and steps until it is gone. Returns the shot events it caused.
fn shoot_at(game: &mut Game, vid: u32, target: [f32; 3], local_from: [f32; 3]) -> Vec<ShotEvent> {
    let pose = game.world.physics.car_pose(vid).unwrap();
    let at = pose.world_point(target);
    let from = std::array::from_fn(|i| at[i] + pose.world_dir(local_from)[i] * 12.0);
    let flat = [at[0] - from[0], at[1] - from[1], at[2] - from[2]];
    let len = vec3::length(flat);
    let dir = flat.map(|v| v / len);
    let id = game.world.alloc_id();
    game.world.launch_as(id, Flying { kind: PROJECTILE_SHELL, owner: 0, source: 0, position: from, velocity: dir.map(|v| v * SHELL_SPEED), ttl: SHELL_TTL_TICKS, item: 0, back: 0, flown: 0.0, hits: None });
    let mut events = Vec::new();
    for _ in 0..40 {
        game.step();
        events.extend(game.world.shots.iter().copied());
        if !game.world.in_flight().contains_key(&id) {
            break;
        }
    }
    events
}

#[test]
fn a_shell_into_the_side_of_a_strv_hurts_and_one_into_its_glacis_glances_off() {
    let mut game = game();
    let vid = of_kind(&game, KIND_STRV);
    let full = game.world.entities.of::<Health>(vid).hp;
    // Square onto its left side.
    shoot(&mut game, vid, [-1.0, 0.0, 0.0]);
    let after_side = game.world.entities.of::<Health>(vid).hp;
    let side_damage = full - after_side;
    assert!(side_damage >= 40, "a square side hit hurts: {side_damage}");
    // Level at the glacis, from dead ahead and from 40 degrees off the nose: glancing blows.
    for degrees in [0f32, 40.0] {
        let (s, c) = degrees.to_radians().sin_cos();
        let events = shoot_at(&mut game, vid, [0.0, 0.3, -1.76], [s, 0.0, -c]);
        assert!(!events.iter().any(|e| matches!(e.weapon, WEAPON_SHELL | shared::protocol::WEAPON_AP)), "a ricochet does not burst: {events:?}");
        assert_eq!(game.world.entities.of::<Health>(vid).hp, after_side);
    }
}

#[test]
fn a_shell_from_behind_a_strv_goes_in_where_one_into_its_nose_skids_off() {
    let mut game = game();
    let vid = of_kind(&game, KIND_STRV);
    let full = game.world.entities.of::<Health>(vid).hp;
    shoot(&mut game, vid, [0.0, 0.0, -1.0]);
    assert_eq!(game.world.entities.of::<Health>(vid).hp, full, "the nose turns it");
    shoot(&mut game, vid, [0.0, 0.0, 1.0]);
    assert!(game.world.entities.of::<Health>(vid).hp < full, "the tail does not");
}

#[test]
fn a_shell_plunging_onto_a_strvs_glacis_from_ahead_goes_through() {
    let mut game = game();
    let vid = of_kind(&game, KIND_STRV);
    let full = game.world.entities.of::<Health>(vid).hp;
    let (s, c) = 30f32.to_radians().sin_cos();
    shoot_at(&mut game, vid, [0.0, 0.3, -1.76], [0.0, s, -c]);
    assert!(game.world.entities.of::<Health>(vid).hp < full);
}

fn join(game: &mut Game) -> u32 {
    let (outbox, _inbox) = mpsc::channel(4096);
    let (reply, mut response) = oneshot::channel();
    game.handle(Command::Join { outbox, reply, profile: Default::default() });
    std::mem::forget(_inbox);
    response.try_recv().unwrap().unwrap()
}

#[test]
fn enough_damage_to_the_turret_takes_it_off_and_kills_the_gunner() {
    let mut game = game();
    let vid = of_kind(&game, KIND_TANK);
    let gunner = join(&mut game);
    game.world.entities.get_mut::<Seats>(vid).unwrap()[1] = Some(gunner);
    game.world.entities.get_mut::<Player>(gunner).unwrap().seat = Some(Seat { vehicle: vid, index: 1, remote: false, from: None });
    damage_turret(&mut game.world, vid, TANK_TURRET_HP / 2, None);
    assert_eq!(game.world.entities.of::<Vehicle>(vid).damage[DAMAGE_TURRET], 0, "still on");
    assert_eq!(game.world.entities.of::<Seats>(vid)[1], Some(gunner));
    damage_turret(&mut game.world, vid, TANK_TURRET_HP, None);
    let vehicle = &game.world.entities.of::<Vehicle>(vid);
    assert_eq!(vehicle.damage[DAMAGE_TURRET], TURRET_GONE);
    assert_eq!(game.world.entities.of::<Seats>(vid).rider(1), None);
    assert!(!game.world.entities.alive(gunner), "the gunner went with it");
    assert!(game.world.shots.iter().any(|shot| shot.weapon == WEAPON_TURRET));
    assert!(!game.world.entities.dead(vid), "the tank itself is not wrecked");
}

#[test]
fn the_machine_gunner_goes_with_the_turret_too() {
    let mut game = game();
    let vid = of_kind(&game, KIND_TANK);
    let (gunner, top) = (join(&mut game), join(&mut game));
    for (id, index) in [(gunner, 1), (top, 2)] {
        game.world.entities.get_mut::<Seats>(vid).unwrap()[index] = Some(id);
        game.world.entities.get_mut::<Player>(id).unwrap().seat = Some(Seat { vehicle: vid, index, remote: false, from: None });
    }
    damage_turret(&mut game.world, vid, 255, None);
    assert!(!game.world.entities.alive(gunner) && !game.world.entities.alive(top));
    assert_eq!(game.world.entities.of::<Seats>(vid).rider(2), None);
}

#[test]
fn a_tank_without_its_turret_cannot_fire_and_gets_one_back_on_respawn() {
    let mut game = game();
    let vid = of_kind(&game, KIND_TANK);
    damage_turret(&mut game.world, vid, 255, None);
    assert_eq!(game.world.entities.of::<Vehicle>(vid).damage[DAMAGE_TURRET], TURRET_GONE);
    // Wrecked and put back: the turret is on again.
    super::super::combat::damage_vehicle(&mut game.world, vid, 255, None);
    for _ in 0..(DOOM_TICKS + WRECK_TICKS + 5) {
        game.step();
    }
    let vehicle = &game.world.entities.of::<Vehicle>(vid);
    assert_eq!(vehicle.damage[DAMAGE_TURRET], 0);
    assert_eq!(vehicle.turret_hp, TANK_TURRET_HP);
}

/// Fires a tank shell at hull-frame point `target` on vehicle `vid` from hull-frame point `from`, and
/// lets it fly and burst.
fn shell_into(game: &mut Game, vid: u32, target: [f32; 3], from: [f32; 3]) {
    let pose = game.world.physics.car_pose(vid).unwrap();
    let (target, from) = (pose.world_point(target), pose.world_point(from));
    let dir = [target[0] - from[0], target[1] - from[1], target[2] - from[2]];
    let len = vec3::length(dir);
    let id = game.world.alloc_id();
    game.world.launch_as(id, Flying { kind: PROJECTILE_SHELL, owner: 0, source: 0, position: from, velocity: dir.map(|v| v / len * SHELL_SPEED), ttl: SHELL_TTL_TICKS, item: 0, back: 0, flown: 0.0, hits: None });
    for _ in 0..40 {
        game.step();
    }
}

#[test]
fn a_shell_into_a_tanks_turret_takes_the_turret_and_only_splashes_the_hull() {
    // A shell from the side, at the height of the turret drum...
    let mut game = game();
    let vid = of_kind(&game, KIND_TANK);
    let full = game.world.entities.of::<Health>(vid).hp;
    shell_into(&mut game, vid, TANK_TURRET_PIVOT, [-12.0, TANK_TURRET_PIVOT[1], TANK_TURRET_PIVOT[2]]);
    assert!(game.world.entities.of::<Vehicle>(vid).turret_hp < TANK_TURRET_HP, "turret took the hit");
    let splashed = full - game.world.entities.of::<Health>(vid).hp;
    // ...and the same shell into the hull's side below it.
    let mut other = self::game();
    let vid = of_kind(&other, KIND_TANK);
    shell_into(&mut other, vid, [0.0, 0.0, TANK_TURRET_PIVOT[2]], [-12.0, 0.0, TANK_TURRET_PIVOT[2]]);
    let struck = full - other.world.entities.of::<Health>(vid).hp;
    assert!(struck > 0 && splashed * 2 < struck, "the hull feels only the splash of a turret hit: {splashed} against {struck}");
}

/// The test world with a plane standing on its wheels well clear of the vehicles on the road.
fn with_plane() -> Game {
    let mut game = game();
    crate::mechanics::for_tests::add_vehicle(&mut game.world, KIND_PLANE, [0.0, 1.5, 15.0], 0.0);
    for _ in 0..60 {
        game.step();
    }
    game
}

#[test]
fn a_shell_bursting_on_a_wing_tip_hurts_the_wing_and_the_fuselage_only_by_its_reach() {
    use shared::consts::{PLANE_WING_CENTRE, PLANE_WING_HP};
    let [_, wy, wz] = PLANE_WING_CENTRE;
    let mut game = with_plane();
    let vid = of_kind(&game, KIND_PLANE);
    let full = game.world.entities.of::<Health>(vid).hp;
    shell_into(&mut game, vid, [-3.3, wy, wz], [-3.3, wy + 12.0, wz]);
    assert!(part(&game, vid, Part::WingLeft) < PLANE_WING_HP, "the wing took the hit");
    let splashed = full - game.world.entities.of::<Health>(vid).hp;
    let mut other = with_plane();
    let vid = of_kind(&other, KIND_PLANE);
    shell_into(&mut other, vid, [0.0, 0.0, 1.5], [0.0, 12.0, 1.5]);
    let struck = full - other.world.entities.of::<Health>(vid).hp;
    assert!(splashed < struck, "the fuselage feels only what reaches it from out on the wing: {splashed} against {struck}");
}

/// Fires an AK5 round at hull-frame point `target` on vehicle `vid` from 12 m away in the direction
/// `local_from`, as a hitscan (a round in flight lands the same way). Returns the shot events it caused.
fn rifle_at(game: &mut Game, vid: u32, target: [f32; 3], local_from: [f32; 3]) -> Vec<ShotEvent> {
    gun_at(game, shared::items::ITEM_AK5, vid, target, local_from)
}

/// [`rifle_at`] with gun `item`.
fn gun_at(game: &mut Game, item: u8, vid: u32, target: [f32; 3], local_from: [f32; 3]) -> Vec<ShotEvent> {
    use super::super::combat::{Round, hitscan};
    let pose = game.world.physics.car_pose(vid).unwrap();
    let at = pose.world_point(target);
    let from: [f32; 3] = std::array::from_fn(|i| at[i] + pose.world_dir(local_from)[i] * 12.0);
    let flat = [at[0] - from[0], at[1] - from[1], at[2] - from[2]];
    let len = vec3::length(flat);
    let gun = shared::items::def(item).unwrap();
    let round = Round { damage: gun.damage, vehicle: gun.damage / 4, plane: gun.damage / 4, weapon: gun.weapon, range: 50.0, falloff: gun.falloff, pen: gun.pen };
    game.world.shots.clear();
    game.world.marks.clear();
    hitscan(&mut game.world, 0, from, flat.map(|v| v / len), &round, 0, 0);
    game.world.shots.clone()
}

/// One of the Pbv's 20 mm rounds at vehicle `vid`, as [`gun_at`] aims.
fn cannon_at(game: &mut Game, vid: u32, target: [f32; 3], local_from: [f32; 3]) -> Vec<ShotEvent> {
    use super::super::combat::{Round, hitscan};
    let shared::mounts::Fire::Bullet { damage, vehicle, plane, weapon, pen, .. } = vehicle_def(shared::protocol::KIND_PBV).mounts[0].fire else { panic!("the Pbv's cannon fires bullets") };
    let pose = game.world.physics.car_pose(vid).unwrap();
    let at = pose.world_point(target);
    let from: [f32; 3] = std::array::from_fn(|i| at[i] + pose.world_dir(local_from)[i] * 12.0);
    let flat = [at[0] - from[0], at[1] - from[1], at[2] - from[2]];
    let len = vec3::length(flat);
    let round = Round { damage, vehicle, plane, weapon, range: 50.0, falloff: shared::items::Falloff::NONE, pen };
    game.world.shots.clear();
    game.world.marks.clear();
    hitscan(&mut game.world, 0, from, flat.map(|v| v / len), &round, 0, 0);
    game.world.shots.clone()
}

#[test]
fn a_rifle_round_strikes_sparks_off_a_tank_and_does_it_no_harm() {
    let mut game = game();
    let vid = of_kind(&game, KIND_TANK);
    let full = game.world.entities.of::<Health>(vid).hp;
    for from in [[-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0]] {
        rifle_at(&mut game, vid, [0.0; 3], from);
        assert!(game.world.marks.iter().any(|(mark, _)| mark.vehicle == vid && matches!(mark.style, shared::protocol::MARK_GLANCE | shared::protocol::MARK_SCUFF)), "{:?}", game.world.marks);
    }
    assert_eq!(game.world.entities.of::<Health>(vid).hp, full);
}

#[test]
fn a_rifle_round_still_holes_a_jeep() {
    let mut game = game();
    let vid = of_kind(&game, KIND_JEEP);
    let full = game.world.entities.of::<Health>(vid).hp;
    rifle_at(&mut game, vid, [0.0; 3], [-1.0, 0.0, 0.0]);
    assert!(game.world.entities.of::<Health>(vid).hp < full);
}

#[test]
fn rifle_rounds_into_a_jeeps_bonnet_kill_its_engine_and_it_cannot_drive() {
    let mut game = game();
    let vid = of_kind(&game, KIND_JEEP);
    let engine = [0.0, 0.05, -1.4];
    rifle_at(&mut game, vid, engine, [-1.0, 0.0, 0.0]);
    let (mark, _) = game.world.marks[0];
    assert_eq!(mark.style, shared::protocol::MARK_HOLE | shared::protocol::MARK_VITAL, "the hole its smoke comes out of");
    assert!(game.world.armor_hits.iter().any(|hit| hit.inside.hurt == 1 << Part::Engine.slot().unwrap()), "called out");
    // Capped, so a round that misses the engine fails here rather than spinning for ever.
    for _ in 0..50 {
        if part(&game, vid, Part::Engine) == 0 {
            break;
        }
        rifle_at(&mut game, vid, engine, [-1.0, 0.0, 0.0]);
    }
    assert_eq!(part(&game, vid, Part::Engine), 0, "the engine is shot out");
    assert_eq!(condition(&game, vid).power, 0.0);
}

#[test]
fn a_rifle_round_through_a_jeep_that_hits_nothing_inside_leaves_a_plain_hole_and_no_callout() {
    let mut game = game();
    let vid = of_kind(&game, KIND_JEEP);
    game.world.armor_hits.clear();
    rifle_at(&mut game, vid, [0.0, 0.2, 0.3], [-1.0, 0.0, 0.0]);
    assert_eq!(game.world.marks[0].0.style, shared::protocol::MARK_HOLE);
    assert!(game.world.armor_hits.is_empty());
}

#[test]
fn rifle_rounds_into_a_jeeps_fuel_tank_set_it_alight() {
    let mut game = game();
    let vid = of_kind(&game, KIND_JEEP);
    for _ in 0..4 {
        rifle_at(&mut game, vid, [0.0, -0.15, 1.6], [-1.0, 0.0, 0.0]);
    }
    assert!(game.world.entities.has::<Burning>(vid));
}

#[test]
fn a_helicopter_with_its_engine_shot_dead_has_no_power_to_fly() {
    let mut game = game();
    let vid = of_kind(&game, KIND_HELI);
    // Capped, so a round that misses the engine fails here rather than spinning for ever.
    for _ in 0..50 {
        if part(&game, vid, Part::Engine) == 0 {
            break;
        }
        cannon_at(&mut game, vid, [0.0, 0.75, 1.0], [-1.0, 0.0, 0.0]);
    }
    assert_eq!(part(&game, vid, Part::Engine), 0, "the engine is shot out");
    assert_eq!(condition(&game, vid).power, 0.0);
}

#[test]
fn an_ak_does_the_gunship_no_harm() {
    let mut game = game();
    let vid = of_kind(&game, KIND_HELI);
    let (pilot, beside) = (seat(&mut game, vid, 0), seat(&mut game, vid, 1));
    let full = game.world.entities.of::<Health>(vid).hp;
    let crew = [pilot, beside].map(|id| game.world.entities.of::<Health>(id).hp);
    // The cabin, the engine, the fuel, and the glass with the crew behind it, from either side.
    let aims = [[0.0, 0.2, 0.9], [0.0, 0.75, 1.0], [0.0, -0.45, 0.6], [0.0, 0.5, -0.7], [0.0, 0.3, -0.6]];
    for at in aims {
        for side in [-1.0, 1.0] {
            for _ in 0..5 {
                rifle_at(&mut game, vid, at, [side, 0.0, 0.0]);
            }
        }
    }
    assert_eq!(game.world.entities.of::<Health>(vid).hp, full, "the hull is unhurt");
    assert_eq!(part(&game, vid, Part::Engine), vehicle_def(KIND_HELI).armor.module(Part::Engine.slot().unwrap()).unwrap().hp);
    assert_eq!(part(&game, vid, Part::Fuel), vehicle_def(KIND_HELI).armor.module(Part::Fuel.slot().unwrap()).unwrap().hp);
    assert!(!game.world.entities.has::<Burning>(vid), "nothing burns");
    assert_eq!([pilot, beside].map(|id| game.world.entities.of::<Health>(id).hp), crew, "the crew behind the armoured glass are unhurt");
}

#[test]
fn an_ak_still_shoots_the_gunships_tail_rotor_off() {
    let mut game = game();
    let vid = of_kind(&game, KIND_HELI);
    let full = game.world.entities.of::<Health>(vid).hp;
    // Capped, so a round that misses the tail rotor fails here rather than spinning for ever.
    let mut shots = 0;
    while part(&game, vid, Part::TailRotor) > 0 && shots < 30 {
        rifle_at(&mut game, vid, shared::consts::HELI_TAIL_CENTRE, [-1.0, 0.0, 0.0]);
        shots += 1;
    }
    assert_eq!(part(&game, vid, Part::TailRotor), 0, "shot away after {shots} rounds");
    assert!(shots <= 15, "easily: {shots} rounds");
    assert_eq!(game.world.entities.of::<Health>(vid).hp, full, "the hull takes none of it");
}

#[test]
fn a_20mm_round_goes_through_the_gunships_armour() {
    let mut game = game();
    let vid = of_kind(&game, KIND_HELI);
    let beside = seat(&mut game, vid, 1);
    let full = game.world.entities.of::<Health>(vid).hp;
    cannon_at(&mut game, vid, [0.0, 0.2, 0.9], [-1.0, 0.0, 0.0]);
    assert!(game.world.entities.of::<Health>(vid).hp < full, "through the cabin's side");
    let before = game.world.entities.of::<Health>(beside).hp;
    // From the left, so the round meets the one beside the pilot first.
    cannon_at(&mut game, vid, [0.0, 0.4, -0.7], [-1.0, 0.0, 0.0]);
    assert!(game.world.entities.get::<Health>(beside).is_none_or(|health| health.hp < before), "through the armoured glass to the one beside the pilot");
}

#[test]
fn rounds_meet_the_helicopters_own_outline_not_its_physics_box() {
    let game = game();
    let vid = of_kind(&game, KIND_HELI);
    let pose = game.world.physics.car_pose(vid).unwrap();
    // A level round from `local` in the hull frame along `dir`: whether it meets the helicopter.
    let meets = |local: [f32; 3], dir: [f32; 3]| {
        let from = pose.world_point(local);
        game.world.physics.cast_ray_hit(from, pose.world_dir(dir), 30.0, 0).is_some_and(|(_, hit)| hit == Some(vid))
    };
    assert!(!meets([-15.0, 1.15, -1.5], [1.0, 0.0, 0.0]), "over the glass at the nose, inside the box, it passes");
    assert!(meets([-15.0, 0.5, -1.0], [1.0, 0.0, 0.0]), "through the glass it hits");
    assert!(meets([1.4, -0.55, -20.0], [0.0, 0.0, 1.0]), "from ahead, a pod");
    assert!(!meets([1.4, 0.5, -20.0], [0.0, 0.0, 1.0]), "but not over it, beside the cabin");
    assert!(meets([-15.0, 1.7, 4.85], [1.0, 0.0, 0.0]), "the tailplane");
}

#[test]
fn a_round_through_a_walkers_cab_hits_its_pilot() {
    let mut game = game();
    let vid = of_kind(&game, KIND_WALKER);
    let pilot = seat(&mut game, vid, 0);
    let full = game.world.entities.of::<Health>(pilot).hp;
    gun_at(&mut game, shared::items::ITEM_SNIPER, vid, [0.0, 0.4, -0.9], [-1.0, 0.0, 0.0]);
    assert!(game.world.entities.get::<Health>(pilot).is_none_or(|health| health.hp < full));
}

// --- inside ---

/// Seats a fresh player in seat `index` of vehicle `vid`.
fn seat(game: &mut Game, vid: u32, index: usize) -> u32 {
    let id = join(game);
    game.world.entities.get_mut::<Seats>(vid).unwrap()[index] = Some(id);
    game.world.entities.get_mut::<Player>(id).unwrap().seat = Some(Seat { vehicle: vid, index, remote: false, from: None });
    id
}

fn condition(game: &Game, vid: u32) -> sim::CarCondition {
    let vehicle = game.world.entities.of::<Vehicle>(vid);
    sim::CarCondition::of(vehicle.kind, game.world.entities.of::<Health>(vid).hp, vehicle.damage)
}

fn part(game: &Game, vid: u32, part: Part) -> u8 {
    game.world.entities.of::<Vehicle>(vid).parts[part.slot().unwrap()]
}

#[test]
fn a_rifle_round_through_the_drivers_visor_hits_the_driver_and_not_the_tank() {
    let mut game = game();
    let vid = of_kind(&game, KIND_TANK);
    let driver = seat(&mut game, vid, 0);
    let full = game.world.entities.of::<Health>(vid).hp;
    let before = game.world.entities.of::<Health>(driver).hp;
    rifle_at(&mut game, vid, VISOR, [0.0, 0.0, -1.0]);
    assert!(game.world.entities.of::<Health>(driver).hp < before, "the driver is hit");
    assert_eq!(game.world.entities.of::<Health>(vid).hp, full, "the tank is not");
    // A hand's breadth to the side, the glacis stops it.
    let after = game.world.entities.of::<Health>(driver).hp;
    rifle_at(&mut game, vid, [-0.2, VISOR[1], VISOR[2]], [0.0, 0.0, -1.0]);
    assert_eq!(game.world.entities.of::<Health>(driver).hp, after);
}

#[test]
fn a_shell_into_the_rear_wrecks_the_engine_and_the_tank_cannot_drive() {
    let mut game = game();
    let vid = of_kind(&game, KIND_TANK);
    assert_eq!(condition(&game, vid).power, 1.0);
    shoot_at(&mut game, vid, [0.0, 0.0, 3.8], [0.0, 0.0, 1.0]);
    assert!(!game.world.entities.dead(vid), "it is not a wreck");
    assert_eq!(part(&game, vid, Part::Engine), 0, "{:?}", game.world.entities.of::<Vehicle>(vid).parts);
    let now = condition(&game, vid);
    assert_eq!((now.power, now.turn), (0.0, 0.0), "{now:?}");
}

#[test]
fn a_shell_low_on_the_flank_breaks_that_track() {
    let mut game = game();
    let vid = of_kind(&game, KIND_TANK);
    shoot_at(&mut game, vid, [-1.7, -0.3, 1.0], [-1.0, 0.0, 0.0]);
    assert_eq!(part(&game, vid, Part::TrackLeft), 0);
    assert!(part(&game, vid, Part::TrackRight) > 0);
    let now = condition(&game, vid);
    assert_eq!(now.sides, [0.0, 1.0]);
    assert!(now.turn < 0.5 && now.speed < 0.5 && now.power > 0.0, "it crawls: {now:?}");
}

#[test]
fn a_shell_into_the_ammunition_cooks_it_off() {
    let mut game = game();
    let vid = of_kind(&game, KIND_TANK);
    let crew = seat(&mut game, vid, 0);
    shoot_at(&mut game, vid, [1.7, 0.0, 0.2], [1.0, 0.0, 0.0]);
    assert!(game.world.entities.dead(vid), "wrecked");
    assert!(!game.world.entities.alive(crew), "with its crew");
}

#[test]
fn a_shell_through_the_mantlet_smashes_the_breech_and_kills_the_gunner() {
    let mut game = game();
    let vid = of_kind(&game, KIND_TANK);
    let gunner = seat(&mut game, vid, 1);
    let driver = seat(&mut game, vid, 0);
    shoot_at(&mut game, vid, [0.0, 1.125, -1.55], [0.0, 0.0, -1.0]);
    assert!(!game.world.entities.dead(vid));
    assert!(part_gone(&game.world, vid, Part::Breech));
    assert!(!game.world.entities.alive(gunner), "the gunner was behind it");
    assert!(game.world.entities.alive(driver), "the driver was not");
}

#[test]
fn burning_fuel_eats_the_tank_until_it_is_a_wreck_and_a_fresh_one_is_whole() {
    let mut game = game();
    let vid = of_kind(&game, KIND_TANK);
    let entry = Entry { at: [-1.2, -0.3, 1.5], dir: [1.0, 0.0, 0.0], residual: 50.0, calibre: 75.0, kind: PenKind::Ap, slit: true, spall: true, crew: 100, weapon: WEAPON_SHELL, attacker: None };
    let done = inside(&mut game.world, vid, entry);
    let fuel = 1 << Part::Fuel.slot().unwrap();
    assert_eq!(done.gone & fuel, fuel, "{done:?}");
    assert!(game.world.entities.has::<crate::game::Burning>(vid));
    let full = game.world.entities.of::<Health>(vid).hp;
    for _ in 0..60 {
        game.step();
    }
    assert!(game.world.entities.of::<Health>(vid).hp < full, "it burns");
    assert_eq!(game.world.entities.of::<Vehicle>(vid).damage[shared::protocol::DAMAGE_FIRE], shared::protocol::BURNING);
    super::super::combat::damage_vehicle(&mut game.world, vid, 255, None);
    for _ in 0..(DOOM_TICKS + WRECK_TICKS + 5) {
        game.step();
    }
    assert_eq!(game.world.entities.of::<Vehicle>(vid).parts, Vehicle::fresh_parts(KIND_TANK));
    assert!(!game.world.entities.has::<crate::game::Burning>(vid));
    assert_eq!(condition(&game, vid), sim::CarCondition::of(KIND_TANK, game.world.entities.of::<Health>(vid).hp, [0; shared::protocol::DAMAGE_SLOTS]));
}

#[test]
fn a_spray_of_fragments_is_the_same_every_time() {
    let run = || {
        let mut game = game();
        let vid = of_kind(&game, KIND_TANK);
        let entry = Entry { at: [1.7, 0.1, -1.0], dir: [-1.0, 0.0, 0.0], residual: 60.0, calibre: 75.0, kind: PenKind::Ap, slit: false, spall: true, crew: 100, weapon: WEAPON_SHELL, attacker: None };
        inside(&mut game.world, vid, entry);
        game.world.entities.of::<Vehicle>(vid).parts
    };
    assert_eq!(run(), run());
}

#[test]
fn an_at_rifle_goes_through_a_tanks_sides_and_rear_but_not_its_front() {
    let mut game = game();
    let vid = of_kind(&game, KIND_TANK);
    let full = game.world.entities.of::<Health>(vid).hp;
    gun_at(&mut game, shared::items::ITEM_AT_RIFLE, vid, [0.0, 0.0, -3.8], [0.0, 0.0, -1.0]);
    assert_eq!(game.world.entities.of::<Health>(vid).hp, full, "the glacis stops it");
    gun_at(&mut game, shared::items::ITEM_AT_RIFLE, vid, [0.0, 0.0, 3.8], [0.0, 0.0, 1.0]);
    assert!(game.world.entities.of::<Health>(vid).hp < full, "the rear plate does not");
    assert!(part(&game, vid, Part::Engine) < Vehicle::fresh_parts(KIND_TANK)[Part::Engine.slot().unwrap()], "and it hits the engine behind it");
    let before = game.world.entities.of::<Health>(vid).hp;
    gun_at(&mut game, shared::items::ITEM_AT_RIFLE, vid, [-1.7, 0.0, 0.5], [-1.0, 0.0, -0.3]);
    assert!(game.world.entities.of::<Health>(vid).hp < before, "nor the side plate, a little off square");
    let (before, turret) = (game.world.entities.of::<Health>(vid).hp, game.world.entities.of::<Vehicle>(vid).turret_hp);
    gun_at(&mut game, shared::items::ITEM_AT_RIFLE, vid, [-1.15, 1.2, -0.4], [-1.0, 0.0, 0.0]);
    assert!(game.world.entities.of::<Vehicle>(vid).turret_hp < turret, "nor the turret's side");
    assert_eq!(game.world.entities.of::<Health>(vid).hp, before, "which hurts the turret, not the hull");
}

/// Fires a high-explosive shell, as [`shoot_at`] does an armour-piercing one.
fn he_at(game: &mut Game, vid: u32, target: [f32; 3], local_from: [f32; 3]) {
    let pose = game.world.physics.car_pose(vid).unwrap();
    let at = pose.world_point(target);
    let from: [f32; 3] = std::array::from_fn(|i| at[i] + pose.world_dir(local_from)[i] * 12.0);
    let flat = [at[0] - from[0], at[1] - from[1], at[2] - from[2]];
    let len = vec3::length(flat);
    let kind = shared::protocol::PROJECTILE_HE;
    let id = game.world.launch(Flying { kind, owner: 0, source: 0, position: from, velocity: flat.map(|v| v / len * SHELL_SPEED), ttl: SHELL_TTL_TICKS, item: 0, back: 0, flown: 0.0, hits: None });
    for _ in 0..40 {
        game.step();
        if !game.world.in_flight().contains_key(&id) {
            break;
        }
    }
}

#[test]
fn high_explosive_does_little_to_a_tanks_front_and_wrecks_a_jeep() {
    let mut game = game();
    let tank = of_kind(&game, KIND_TANK);
    let full = game.world.entities.of::<Health>(tank).hp;
    he_at(&mut game, tank, [0.0, 0.0, -3.8], [0.0, 0.0, -1.0]);
    let lost = full - game.world.entities.of::<Health>(tank).hp;
    assert!(lost > 0 && lost < 25, "the blast scorches it: {lost}");
    let jeep = of_kind(&game, KIND_JEEP);
    he_at(&mut game, jeep, [0.0; 3], [-1.0, 0.0, 0.0]);
    assert!(game.world.entities.dead(jeep), "a jeep is no match for it");
}

#[test]
fn the_shooter_and_the_crew_are_told_what_a_round_did() {
    use shared::protocol::{ARMOR_BLOCKED, ARMOR_PIERCED, ARMOR_SLIT};
    let mut game = game();
    let vid = of_kind(&game, KIND_TANK);
    seat(&mut game, vid, 0);
    game.world.armor_hits.clear();
    rifle_at(&mut game, vid, [0.0, 0.0, -3.8], [0.0, 0.0, -1.0]);
    assert_eq!(game.world.armor_hits.iter().map(|hit| hit.result).collect::<Vec<_>>(), [ARMOR_BLOCKED]);
    game.world.armor_hits.clear();
    rifle_at(&mut game, vid, VISOR, [0.0, 0.0, -1.0]);
    let slit = game.world.armor_hits[0];
    assert_eq!(slit.result, ARMOR_SLIT);
    assert_ne!(slit.inside.crew & 1, 0, "the driver was hit: {slit:?}");
    // An AT rifle through the rear plate, into the engine.
    game.world.armor_hits.clear();
    gun_at(&mut game, shared::items::ITEM_AT_RIFLE, vid, [0.0, 0.0, 3.8], [0.0, 0.0, 1.0]);
    let engine = 1 << Part::Engine.slot().unwrap();
    assert!(game.world.armor_hits.iter().any(|hit| hit.result == ARMOR_PIERCED && hit.inside.hurt & engine != 0), "{:?}", game.world.armor_hits);
}

#[test]
fn a_hail_of_rifle_rounds_on_a_tank_is_one_scuff_a_snapshot_but_every_one_is_called_out() {
    use super::super::combat::{Round, hitscan};
    use shared::protocol::{MARK_GLANCE, MARK_HOLE, MARK_SCUFF};
    let mut game = game();
    let vid = of_kind(&game, KIND_TANK);
    let pose = game.world.physics.car_pose(vid).unwrap();
    let gun = shared::items::def(shared::items::ITEM_AK5).unwrap();
    let round = Round { damage: gun.damage, vehicle: 3, plane: 3, weapon: gun.weapon, range: 50.0, falloff: gun.falloff, pen: gun.pen };
    let fire_at = |game: &mut Game, target: [f32; 3]| {
        let at = pose.world_point(target);
        let from: [f32; 3] = std::array::from_fn(|i| at[i] + pose.world_dir([0.0, 0.0, -1.0])[i] * 12.0);
        let dir = [at[0] - from[0], at[1] - from[1], at[2] - from[2]];
        let len = vec3::length(dir);
        hitscan(&mut game.world, 0, from, dir.map(|v| v / len), &round, 0, 0);
    };
    game.world.marks.clear();
    game.world.armor_hits.clear();
    for k in 0..10 {
        fire_at(&mut game, [-0.3 + k as f32 * 0.06, 0.0, -3.8]);
    }
    let scuffs = game.world.marks.iter().filter(|(mark, _)| mark.vehicle == vid && matches!(mark.style, MARK_GLANCE | MARK_SCUFF)).count();
    assert_eq!(scuffs, 1, "{:?}", game.world.marks);
    assert_eq!(game.world.armor_hits.len(), 10, "the shooter hears of every one");
    // A round through the visor leaves its mark even so: in the hull's frame, where the visor is, going back along the hull.
    fire_at(&mut game, VISOR);
    let (hole, _) = *game.world.marks.iter().find(|(mark, _)| mark.style == MARK_HOLE).expect("a hole");
    assert_eq!((hole.x, hole.y, hole.z), (-70, 32, -315));
    assert!(hole.dz > 120, "{hole:?}");
}

/// How many Carl Gustaf rockets fired from 30 m in the hull-frame direction `local_from`, a little from
/// above, it takes to wreck a fresh `kind` with someone at its wheel; and that someone's health after
/// the first. At most 40.
fn carl_gustaf_hits(kind: u8, local_from: [f32; 3]) -> (u32, u8) {
    let mut game = game();
    let y = game.world.map.ground.height_at(0.0, 150.0) + 2.0;
    let vid = crate::mechanics::for_tests::add_vehicle(&mut game.world, kind, [0.0, y, 150.0], 0.0);
    let (outbox, inbox) = mpsc::channel(4096);
    std::mem::forget(inbox);
    let (reply, mut response) = oneshot::channel();
    game.handle(Command::Join { outbox, reply, profile: crate::game::Profile::default() });
    let crew = response.try_recv().unwrap().unwrap();
    assert!(crate::mechanics::seat(&mut game.world, crew, vid, 0));
    for _ in 0..60 {
        game.step();
    }
    let (mut hits, mut after_first) = (0, 0);
    while hits < 40 && !game.world.entities.dead(vid) {
        let pose = game.world.physics.car_pose(vid).unwrap();
        let at = pose.world_point([0.0, 0.3, 0.0]);
        let back = pose.world_dir(local_from);
        let from: [f32; 3] = std::array::from_fn(|i| at[i] + back[i] * 30.0 + if i == 1 { 2.0 } else { 0.0 });
        let dir = vec3::sub(at, from).map(|v| v / vec3::distance(at, from));
        let id = game.world.alloc_id();
        game.world.launch_as(id, Flying { kind: shared::protocol::PROJECTILE_ROCKET, owner: 0, source: 0, position: from, velocity: dir.map(|v| v * ROCKET_SPEED), ttl: ROCKET_TTL_TICKS, item: shared::items::ITEM_CARL_GUSTAF, back: 0, flown: 0.0, hits: None });
        for _ in 0..90 {
            game.step();
            if !game.world.in_flight().contains_key(&id) {
                break;
            }
        }
        hits += 1;
        if hits == 1 {
            after_first = if game.world.entities.alive(crew) { game.world.entities.of::<Health>(crew).hp } else { 0 };
        }
    }
    (hits, after_first)
}

#[test]
fn a_carl_gustaf_wrecks_a_tank_in_a_few_hits_more_through_its_front_and_its_crew_lives_through_the_first() {
    let tank = shared::protocol::KIND_TANK;
    let (front, crew) = carl_gustaf_hits(tank, [0.0, 0.0, -1.0]);
    let (side, _) = carl_gustaf_hits(tank, [-1.0, 0.0, 0.0]);
    let (rear, _) = carl_gustaf_hits(tank, [0.0, 0.0, 1.0]);
    assert!((4..=6).contains(&front), "{front} through the front");
    assert!((3..=4).contains(&side) && (3..=4).contains(&rear), "{side} through the side, {rear} the rear");
    assert!(crew > 0, "the driver outlives the first");
}

#[test]
fn a_carl_gustaf_takes_many_hits_on_the_heaviest_plate_and_two_on_light_armour() {
    let (glacis, _) = carl_gustaf_hits(KIND_STRV, [0.0, 0.0, -1.0]);
    assert!((8..40).contains(&glacis), "{glacis} on the Strv's sloped glacis, which it no longer glances off");
    for kind in [KIND_STRF, shared::protocol::KIND_PBV, shared::protocol::KIND_AMV] {
        let (hits, _) = carl_gustaf_hits(kind, [-1.0, 0.0, 0.0]);
        assert!(hits <= 2, "kind {kind}: {hits}");
    }
}

/// Fires Anvil torpedoes from 30 m at the point `local_at` of a fresh `kind`, coming in along the hull-frame
/// direction `local_from` from it, until it is wrecked or `most` have struck; the vehicle's health after
/// each one, and its engine's.
fn torpedo_hits(kind: u8, local_at: [f32; 3], local_from: [f32; 3], most: u32) -> Vec<(u8, u8)> {
    let mut game = game();
    let y = game.world.map.ground.height_at(0.0, 150.0) + 2.0;
    let vid = crate::mechanics::for_tests::add_vehicle(&mut game.world, kind, [0.0, y, 150.0], 0.0);
    for _ in 0..120 {
        game.step();
    }
    let mut after = Vec::new();
    while (after.len() as u32) < most && !game.world.entities.dead(vid) {
        let pose = game.world.physics.car_pose(vid).unwrap();
        let at = pose.world_point(local_at);
        let back = pose.world_dir(local_from);
        let from: [f32; 3] = std::array::from_fn(|i| at[i] + back[i] * 30.0);
        let dir = vec3::sub(at, from).map(|v| v / vec3::distance(at, from));
        let id = game.world.alloc_id();
        game.world.launch_as(id, Flying { kind: PROJECTILE_TORPEDO, owner: 0, source: 0, position: from, velocity: dir.map(|v| v * ANVIL_TORPEDO_SPEED), ttl: TORPEDO_TTL_TICKS, item: 0, back: 0, flown: 0.0, hits: None });
        for _ in 0..240 {
            game.step();
            if !game.world.in_flight().contains_key(&id) {
                break;
            }
        }
        let engine = if game.world.entities.dead(vid) { 0 } else { part(&game, vid, Part::Engine) };
        after.push((if game.world.entities.dead(vid) { 0 } else { game.world.entities.of::<Health>(vid).hp }, engine));
        // Let it settle from the blow before the next.
        for _ in 0..90 {
            game.step();
        }
    }
    after
}

#[test]
fn ten_torpedoes_on_a_titans_chest_leave_it_badly_hurt_its_engine_lasting_four_and_a_few_more_wreck_it() {
    let after = torpedo_hits(KIND_TITAN, [0.0, 1.0, 0.0], [0.0, 0.0, -1.0], 20);
    // Each takes about 20 of its 255, a tenth of what a shaped charge through 300 mm leaves of 350.
    assert!(after.len() > 10, "it outlives ten: {after:?}");
    assert!(after[9].0 <= 64, "ten leave it at a quarter of its health or less: {after:?}");
    assert!(after.len() <= 14, "a few more wreck it: {after:?}");
    // The jet throws no fragments, so its engine, behind its chest, lasts four and is shot out by the fifth.
    assert!(after[3].1 > 0 && after[4].1 == 0, "{after:?}");
}

#[test]
fn a_torpedo_wrecks_a_tank_in_a_hit_or_two_even_through_its_front() {
    let after = torpedo_hits(KIND_TANK, [0.0, 0.3, 0.0], [0.0, 0.0, -1.0], 5);
    assert!(after.len() <= 2, "{after:?}");
}

/// A Volvo 240 and a technical, parked along the road.
fn cars() -> Game {
    let spawns: Vec<[i32; 2]> = [[-25_000, 0], [25_000, 0]].into_iter().chain((0..8).map(|i| [i * 2700 - 12_000, 0])).collect();
    let map = WorldFile {
        version: WORLD_VERSION,
        half_extent: 30_000,
        placed_vehicles: crate::mechanics::for_tests::parked(&spawns, &[shared::protocol::KIND_VOLVO_240, shared::protocol::KIND_TECHNICAL]),
        spawns,
        roads: vec![Road { width: 800, kind: 0, carried: false, points: vec![[-30_000, 0], [30_000, 0]], ..Default::default() }],
        ..Default::default()
    };
    let mut game = Game::new(map, 0).unwrap();
    for _ in 0..90 {
        game.step();
    }
    game
}

#[test]
fn a_rifle_round_through_a_cars_side_window_breaks_the_glass_and_does_the_car_no_harm() {
    let mut game = cars();
    let vid = of_kind(&game, shared::protocol::KIND_VOLVO_240);
    let full = game.world.entities.of::<Health>(vid).hp;
    // Through the rear side window, above the hull box, with nobody behind it.
    rifle_at(&mut game, vid, [0.0, 0.7, 0.9], [-1.0, 0.0, 0.0]);
    assert_eq!(game.world.entities.of::<Health>(vid).hp, full, "glass is not the car");
    let (mark, _) = game.world.marks[0];
    assert_eq!((mark.vehicle, mark.style), (vid, shared::protocol::MARK_HOLE));
    assert!(f32::from(mark.y) / 100.0 > shared::vehicles::volvo_240::VOLVO_240_HALF_EXTENTS[1], "on the glass, above the hull: {mark:?}");
    assert!(game.world.armor_hits.is_empty(), "nothing to call out");
}

#[test]
fn a_rifle_round_through_a_cars_window_hits_whoever_sits_behind_it_and_breaks_the_glass() {
    let mut game = cars();
    let vid = of_kind(&game, shared::protocol::KIND_VOLVO_240);
    let driver = seat(&mut game, vid, 0);
    let (before, full) = (game.world.entities.of::<Health>(driver).hp, game.world.entities.of::<Health>(vid).hp);
    // At their chest, which is above the hull box: only the side glass is in the way.
    let [x, y, z] = shared::vehicles::volvo_240::VOLVO_240_SEAT_HEADS[0];
    rifle_at(&mut game, vid, [x, y - 0.25, z], [-1.0, 0.0, 0.0]);
    assert!(game.world.entities.of::<Health>(driver).hp < before, "the glass does not shield the driver");
    assert_eq!(game.world.entities.of::<Health>(vid).hp, full);
    assert!(game.world.marks.iter().any(|(mark, _)| mark.vehicle == vid && mark.style == shared::protocol::MARK_HOLE), "the glass breaks where it went in: {:?}", game.world.marks);
}

#[test]
fn rifle_rounds_into_a_technicals_gun_break_it_but_a_revolvers_do_not() {
    let mut game = cars();
    let vid = of_kind(&game, shared::protocol::KIND_TECHNICAL);
    let receiver = shared::vehicles::technical::TECHNICAL_MG_PIVOT;
    let full = part(&game, vid, Part::Breech);
    gun_at(&mut game, shared::items::ITEM_REVOLVER, vid, receiver, [-1.0, 0.0, 0.0]);
    assert_eq!(part(&game, vid, Part::Breech), full, "its steel stops a revolver's round");
    assert!(game.world.marks.iter().any(|(mark, _)| mark.vehicle == vid && mark.style == shared::protocol::MARK_SCUFF), "{:?}", game.world.marks);
    for _ in 0..2 {
        rifle_at(&mut game, vid, receiver, [-1.0, 0.0, 0.0]);
    }
    assert!(part_gone(&game.world, vid, Part::Breech), "two rifle rounds break it: {}", part(&game, vid, Part::Breech));
}

#[test]
fn rounds_meet_an_ions_ball_and_wings_and_pass_between_them() {
    let mut game = game();
    let vid = crate::mechanics::vehicles::add_vehicle(&mut game.world, KIND_ION, [0.0, ION_PANEL_HALF[1] + 0.2, 60.0], 0.0);
    for _ in 0..90 {
        game.step();
    }
    let pose = game.world.physics.car_pose(vid).unwrap();
    // A level round from `local` in the hull frame along `dir`: whether it meets the Ion.
    let meets = |local: [f32; 3], dir: [f32; 3]| {
        let from = pose.world_point(local);
        game.world.physics.cast_ray_hit(from, pose.world_dir(dir), 40.0, 0).is_some_and(|(_, hit)| hit == Some(vid))
    };
    assert!(meets([0.0, 0.0, -20.0], [0.0, 0.0, 1.0]), "head on, the ball");
    assert!(meets([ION_PANEL_X, 1.8, -20.0], [0.0, 0.0, 1.0]), "head on, high on a wing's brace");
    assert!(meets([ION_BLADE_X, -0.8, -20.0], [0.0, 0.0, 1.0]), "head on, a lower blade");
    assert!(!meets([1.5, 0.9, -20.0], [0.0, 0.0, 1.0]), "between the ball and a wing, over the pylon, it passes");
    assert!(meets([-20.0, 0.0, 0.0], [1.0, 0.0, 0.0]), "from the side, the wing");
}

#[test]
fn rounds_meet_an_anvils_hull_nacelles_and_turret_and_pass_between_its_nacelles_and_hull() {
    let mut game = game();
    let vid = crate::mechanics::vehicles::add_vehicle(&mut game.world, KIND_ANVIL, [0.0, ANVIL_POD_HALF[1] + 0.2, 60.0], 0.0);
    for _ in 0..90 {
        game.step();
    }
    let pose = game.world.physics.car_pose(vid).unwrap();
    // A level round from `local` in the hull frame along `dir`: whether it meets the Anvil.
    let meets = |local: [f32; 3], dir: [f32; 3]| {
        let from = pose.world_point(local);
        game.world.physics.cast_ray_hit(from, pose.world_dir(dir), 40.0, 0).is_some_and(|(_, hit)| hit == Some(vid))
    };
    assert!(meets([0.0, 0.0, -20.0], [0.0, 0.0, 1.0]), "head on, the nose");
    assert!(meets([0.0, ANVIL_CANOPY_AT[1] + 0.1, -20.0], [0.0, 0.0, 1.0]), "head on, the canopy");
    assert!(meets([ANVIL_POD_AT[0], 0.0, -20.0], [0.0, 0.0, 1.0]), "head on, a nacelle");
    assert!(meets([0.0, 20.0, ANVIL_TURRET_PIVOT[2]], [0.0, -1.0, 0.0]), "from above, the turret's dome");
    assert!(!meets([ANVIL_STUB_AT[0], 0.5, -20.0], [0.0, 0.0, 1.0]), "between the hull and a nacelle, over the crossbar, it passes");
    assert!(!meets([0.0, 1.5, -20.0], [0.0, 0.0, 1.0]), "over the top it passes");
    assert!(meets([-20.0, 0.0, ANVIL_POD_AT[2]], [1.0, 0.0, 0.0]), "from the side, a nacelle");
}

#[test]
fn a_few_rifle_rounds_through_an_ions_window_hurt_its_pilot() {
    let mut game = game();
    let vid = crate::mechanics::vehicles::add_vehicle(&mut game.world, KIND_ION, [0.0, ION_PANEL_HALF[1] + 0.2, 60.0], 0.0);
    let pilot = seat(&mut game, vid, 0);
    let full = game.world.entities.of::<Health>(pilot).hp;
    gun_at(&mut game, shared::items::ITEM_SNIPER, vid, [0.0, 0.1, -0.2], [0.0, 0.0, -1.0]);
    assert!(game.world.entities.get::<Health>(pilot).is_none_or(|health| health.hp < full), "its thin skin stops nothing");
}

#[test]
fn the_skuas_plating_turns_everything_short_of_a_tank_shell_but_its_canopy_lets_a_rifle_round_in_for_three_times_the_harm() {
    use shared::protocol::{KIND_SKUA, KIND_SKUA_ROBOT, PROJECTILE_CANNON_AP};
    use shared::consts::{SKUA_CANOPY_MM, SKUA_CANOPY_WEAK};
    let item = |item: u8| shared::items::def(item).unwrap().pen.near;
    let pbv = match vehicle_def(shared::protocol::KIND_PBV).mounts[0].fire {
        shared::mounts::Fire::Bullet { pen, .. } => pen.near,
        _ => panic!("the Pbv's cannon fires bullets"),
    };
    let rounds = [("a rifle", item(shared::items::ITEM_AK5)), ("a sniper", item(shared::items::ITEM_SNIPER)), ("an autocannon", pbv), ("the AT rifle", item(shared::items::ITEM_AT_RIFLE)), ("40 mm", super::super::projectiles::pen_of(PROJECTILE_CANNON_AP).near)];
    let on = |solid: u8, normal: [f32; 3], point: [f32; 3]| Strike { solid: Some(solid), ..strike(normal, point) };
    // Square on: the jet's nose beside the canopy, its belly and its wing; the robot's chest beside the
    // canopy, its side and a leg.
    let plating = [
        (KIND_SKUA, on(5, [1.0, 0.0, 0.0], [0.9, -0.2, -5.0])),
        (KIND_SKUA, on(4, [0.0, -1.0, 0.0], [0.0, -0.75, 0.0])),
        (KIND_SKUA, on(6, [0.0, 1.0, 0.0], [4.0, 0.45, 0.2])),
        (KIND_SKUA_ROBOT, on(2, [0.0, 0.0, -1.0], [0.9, 3.5, -0.8])),
        (KIND_SKUA_ROBOT, on(2, [1.0, 0.0, 0.0], [1.3, 3.0, 0.0])),
        (KIND_SKUA_ROBOT, on(4, [1.0, 0.0, 0.0], [2.0, -4.0, 0.0])),
    ];
    for (kind, struck) in plating {
        let into = struck.normal.map(|c| -c);
        for (name, pen) in rounds {
            assert!(matches!(judge(kind, &struck, into, pen, 0.0), Outcome::Blocked { plate: "plating", .. }), "{name} at {struck:?}");
        }
        assert!(pierced(judge(kind, &struck, into, SHOT, 0.0)) > 0.5, "a tank's shell at {struck:?}");
    }
    assert!(vehicle_def(KIND_SKUA).armor.armoured() && vehicle_def(KIND_SKUA_ROBOT).armor.armoured(), "and splash does little");
    // The canopy: on the jet's nose from above and from the side, and on the robot's chest from ahead,
    // down to its crotch.
    let canopy = [
        (KIND_SKUA, on(5, [0.0, 1.0, 0.0], [0.0, 0.7, -4.8])),
        (KIND_SKUA, on(5, [1.0, 0.0, 0.0], [0.9, 0.6, -4.5])),
        (KIND_SKUA_ROBOT, on(2, [0.0, 0.0, -1.0], [0.0, 1.5, -0.8])),
        (KIND_SKUA_ROBOT, on(1, [0.0, 0.0, -1.0], [0.2, 0.2, -1.2])),
    ];
    let rifle = item(shared::items::ITEM_AK5);
    for (kind, struck) in canopy {
        let outcome = judge(kind, &struck, struck.normal.map(|c| -c), rifle, 0.0);
        assert!(matches!(outcome, Outcome::Pierced { plate: "canopy", .. }), "{struck:?}: {outcome:?}");
        let through = 0.5 + 0.5 * (rifle - SKUA_CANOPY_MM) / rifle;
        assert!((pierced(outcome) - through * SKUA_CANOPY_WEAK).abs() < 1e-4, "{outcome:?}");
    }
}

#[test]
fn rifle_rounds_into_a_skuas_canopy_hurt_it_and_its_pilot_and_into_its_back_do_nothing() {
    let spawns: Vec<[i32; 2]> = [[-25_000, 0], [25_000, 0]].into_iter().chain((0..11).map(|i| [i * 2700 - 12_000, 0])).collect();
    let map = WorldFile { version: WORLD_VERSION, half_extent: 30_000, placed_vehicles: crate::mechanics::for_tests::parked(&spawns, &[shared::protocol::KIND_SKUA]), spawns, ..Default::default() };
    let mut game = Game::new(map, 0).unwrap();
    for _ in 0..90 {
        game.step();
    }
    let vid = of_kind(&game, shared::protocol::KIND_SKUA);
    let pilot = seat(&mut game, vid, 0);
    // Into its seat from where it joined, which is where the jet stands.
    game.step();
    let (full, well) = (game.world.entities.of::<Health>(vid).hp, game.world.entities.of::<Health>(pilot).hp);
    for _ in 0..5 {
        rifle_at(&mut game, vid, [0.0, 0.5, 1.5], [0.0, 1.0, 0.0]);
    }
    assert_eq!(game.world.entities.of::<Health>(vid).hp, full, "its back turns them");
    // Aimed inside the nose, they come down on its top.
    rifle_at(&mut game, vid, [0.0, 0.5, -4.8], [0.0, 1.0, 0.0]);
    let hurt = full - game.world.entities.of::<Health>(vid).hp;
    let chip = shared::items::def(shared::items::ITEM_AK5).unwrap().damage / 4;
    assert!(hurt > 2 * chip, "through the canopy a round does it more than twice a rifle's harm: {hurt}");
    assert!(game.world.entities.of::<Health>(pilot).hp < well, "and goes on into its pilot");
}
