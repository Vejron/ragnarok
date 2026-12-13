//! The entity store both clients draw from and what the browser reads of each snapshot, carried over
//! from the TypeScript's specs (`store.spec.ts`, `units.spec.ts`, `replicated.spec.ts` and the snapshot
//! parts of `codec.spec.ts`) when they moved here, and the Quest's `Replica::around` when it moved to
//! the store too.

use super::*;
use shared::protocol::{ItemSlot, S_SNAPSHOT, Snapshot, decode, encode};
use shared::replicated::{Arms, CLEARED, Damage, Doors, Drive, Flags, Fuel, Health, Heading, Hotbar, Kind, Look, Motion, Orientation, Place, Projectile, Seated, Steer, Thrust, Titan, Turret, Update, Velocity, diff};
use std::collections::BTreeMap;

/// A soldier at `x` metres, facing `yaw` radians, as the wire has it.
fn person(x: f64, yaw: f64) -> Replicated {
    Replicated {
        kind: Some(Kind { kind: 0 }),
        place: Some(Place { x: (x * 100.0).round() as i32, y: 100, z: 0 }),
        heading: Some(Heading { yaw: (yaw * 1000.0).round() as i16 }),
        flags: Some(Flags { flags: 1, stance: 0, held: 0 }),
        ..Default::default()
    }
}

/// A vehicle at `x` centimetres turned `angle` radians about +y, as the wire has it.
fn turned(x: i32, angle: f64) -> Replicated {
    Replicated {
        kind: Some(Kind { kind: 1 }),
        place: Some(Place { x, y: 70, z: 0 }),
        orientation: Some(Orientation { qx: 0, qy: ((angle / 2.0).sin() * 32767.0).round() as i16, qz: 0 }),
        ..Default::default()
    }
}

/// One entity as `out` lists it.
#[derive(Debug)]
struct Listed {
    id: u32,
    serial: u32,
    velocity: Option<[f64; 2]>,
    /// Its components by name, each its numbers in the game's units; empty when it was drawn as the
    /// same snapshot last frame and no numbers were written.
    components: BTreeMap<&'static str, Vec<f64>>,
}

impl Listed {
    fn get(&self, name: &str) -> &[f64] {
        self.components.get(name).unwrap_or_else(|| panic!("entity {} has no {name}: {:?}", self.id, self.components))
    }

    fn x(&self) -> f64 {
        self.get("place")[0]
    }
}

/// Reads entities in `out`'s layout from `numbers`.
fn read(numbers: &[f64]) -> Vec<Listed> {
    let plans = plans();
    let names: BTreeMap<u8, &'static str> = schema().iter().map(|c| (c.id, c.name)).collect();
    let mut at = 0;
    let mut entities = Vec::new();
    while at < numbers.len() {
        let mask = numbers[at + 1] as u64 | (numbers[at + 2] as u64) << 32;
        let count = numbers[at + 6] as usize;
        let mut components = BTreeMap::new();
        if count > 0 {
            let mut i = at + HEAD;
            for (id, name) in &names {
                if mask & 1 << id == 0 {
                    continue;
                }
                let len = plans[usize::from(*id)].as_ref().unwrap().len;
                components.insert(*name, numbers[i..i + len].to_vec());
                i += len;
            }
            assert_eq!(i, at + HEAD + count, "entity {}'s count", numbers[at]);
        }
        let velocity = (!numbers[at + 4].is_nan()).then(|| [numbers[at + 4], numbers[at + 5]]);
        entities.push(Listed { id: numbers[at] as u32, serial: numbers[at + 3] as u32, velocity, components });
        at += HEAD + count;
    }
    entities
}

/// Every entity at render tick `tick`, freshly written: a new store's samples are always written whole
/// the first time, so each case samples a store of its own unless it checks what is kept.
fn sample_all(store: &mut EntityStore, tick: f64) -> Vec<Listed> {
    store.sample_all(tick);
    read(store.out())
}

/// Entity `id` at render tick `tick`, written whole.
fn sample(store: &mut EntityStore, id: u32, tick: f64) -> Listed {
    for track in store.tracks.values_mut() {
        track.shown = 0;
    }
    sample_all(store, tick).into_iter().find(|listed| listed.id == id).unwrap_or_else(|| panic!("entity {id} is not drawn at {tick}"))
}

fn ids(store: &EntityStore) -> Vec<u32> {
    store.ids().collect()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// Entity `wire` in the game's units, by component.
fn in_game_units(wire: Replicated) -> Listed {
    let mut store = EntityStore::default();
    store.push(10, &vec![(1, wire)], true);
    sample(&mut store, 1, 10.0)
}

/// Snapshots `a` (tick 10) and `b` (tick 12) of one entity blended a fraction `t` of the way.
fn blend(a: Replicated, b: Replicated, t: f64) -> Listed {
    let mut store = EntityStore::default();
    store.push(10, &vec![(1, a)], true);
    store.push(12, &vec![(1, b)], true);
    sample(&mut store, 1, 10.0 + 2.0 * t)
}

#[test]
fn an_entity_between_two_snapshots_is_blended_with_its_velocity_over_the_ground() {
    let mut store = EntityStore::default();
    store.push(10, &vec![(7, person(0.0, 0.0))], true);
    store.push(12, &vec![(7, person(2.0, 0.0))], true);
    let at = sample(&mut store, 7, 11.0);
    assert!(close(at.x(), 1.0));
    assert_eq!(at.serial, 0, "a blend is made afresh");
    assert!(close(at.velocity.unwrap()[0], 60.0), "2 m in 2 ticks is 60 m/s");
}

#[test]
fn the_velocity_between_the_two_newest_snapshots_is_reported() {
    let mut store = EntityStore::default();
    assert!(store.latest_velocity(7).is_none());
    store.push(10, &vec![(7, person(0.0, 0.0))], true);
    assert!(store.latest_velocity(7).is_none(), "one snapshot says nothing of how it moves");
    store.push(12, &vec![(7, person(2.0, 0.0))], true);
    assert!(close(store.latest_velocity(7).unwrap()[0], 60.0));
}

#[test]
fn snapshots_out_of_order_are_put_in_order() {
    let mut store = EntityStore::default();
    store.push(10, &vec![(7, person(0.0, 0.0))], true);
    store.push(14, &vec![(7, person(4.0, 0.0))], true);
    store.push(12, &vec![(7, person(1.0, 0.0))], false);
    assert!(close(sample(&mut store, 7, 13.0).x(), 2.5));
}

#[test]
fn a_shell_is_drawn_only_once_the_picture_reaches_the_moment_it_was_first_seen() {
    let shell = |x: i32| Replicated { projectile: Some(Projectile { kind: 2 }), place: Some(Place { x: x * 100, y: 200, z: 0 }), velocity: Some(Velocity { vx: 14_000, vy: 0, vz: 0 }), ..Default::default() };
    let mut store = EntityStore::default();
    store.push(10, &vec![(7, person(0.0, 0.0)), (9, shell(0))], true);
    // The soldier is held at its first state; the shell is not drawn yet, so it never hangs at the muzzle.
    assert_eq!(sample_all(&mut store, 8.0).iter().map(|listed| listed.id).collect::<Vec<_>>(), vec![7]);
    let drawn = sample_all(&mut store, 10.0);
    let shell = drawn.iter().find(|listed| listed.id == 9).unwrap();
    assert_eq!(shell.x(), 0.0, "and once drawn its numbers are written, though it was not drawn last frame");
}

#[test]
fn the_newest_state_is_held_past_the_end() {
    let mut store = EntityStore::default();
    store.push(10, &vec![(7, person(0.0, 0.0))], true);
    store.push(12, &vec![(7, person(2.0, 0.0))], true);
    let past = sample(&mut store, 7, 20.0);
    assert_eq!(past.x(), 2.0);
    assert!(past.velocity.is_none(), "still outside the snapshots");
    assert_eq!(store.newest(7).unwrap().place.unwrap().x, 200);
}

#[test]
fn a_heading_turns_the_short_way_round() {
    let at = blend(person(0.0, 3.0), person(0.0, -3.0), 0.5);
    assert!((at.get("heading")[0].abs() - PI).abs() < 0.01, "{:?} turned the long way, through 0", at.get("heading"));
}

#[test]
fn what_the_newest_scene_no_longer_has_ends_when_the_picture_gets_there() {
    let mut store = EntityStore::default();
    store.push(10, &vec![(7, person(0.0, 0.0)), (8, person(5.0, 0.0))], true);
    store.push(12, &vec![(7, person(1.0, 0.0))], true);
    // An older scene arriving late says nothing about what is gone.
    store.push(11, &vec![(7, person(0.5, 0.0))], false);
    let listed = |store: &mut EntityStore, tick| sample_all(store, tick).iter().map(|listed| listed.id).collect::<Vec<_>>();
    assert_eq!(listed(&mut store, 11.9), vec![7, 8]);
    assert_eq!(listed(&mut store, 12.0), vec![7]);
    assert_eq!(ids(&store), vec![7]);
}

#[test]
fn what_comes_back_before_the_picture_reached_its_end_carries_on() {
    let mut store = EntityStore::default();
    store.push(10, &vec![(7, person(0.0, 0.0))], true);
    store.push(12, &vec![], true);
    store.push(14, &vec![(7, person(4.0, 0.0))], true);
    assert!(sample_all(&mut store, 13.0).iter().any(|listed| listed.id == 7));
    assert!(sample_all(&mut store, 20.0).iter().any(|listed| listed.id == 7));
}

#[test]
fn an_entity_unchanged_is_one_sample_converted_once_and_its_numbers_are_written_once() {
    let mut store = EntityStore::default();
    let standing = person(3.0, 0.0);
    store.push(10, &vec![(7, standing.clone())], true);
    store.push(12, &vec![(7, standing)], true);
    let first = sample(&mut store, 7, 10.0);
    assert!(first.serial != 0);
    assert_eq!(sample(&mut store, 7, 12.0).serial, first.serial);
    // Between the two it is no blend at all: the same sample, its numbers not written again.
    let between = sample_all(&mut store, 11.0).remove(0);
    assert_eq!(between.serial, first.serial);
    assert!(between.components.is_empty(), "drawn as the same sample last frame: {between:?}");
    assert!(close(between.velocity.unwrap()[0], 0.0));
}

#[test]
fn an_entity_drawn_as_a_blend_and_then_as_a_snapshot_has_its_numbers_written_again() {
    let mut store = EntityStore::default();
    store.push(10, &vec![(7, person(0.0, 0.0))], true);
    store.push(12, &vec![(7, person(2.0, 0.0))], true);
    assert_eq!(sample_all(&mut store, 11.0)[0].serial, 0);
    let after = sample_all(&mut store, 12.0).remove(0);
    assert_eq!(after.x(), 2.0);
    let again = sample_all(&mut store, 13.0).remove(0);
    assert_eq!((again.serial, again.components.len()), (after.serial, 0));
}

#[test]
fn a_tick_between_two_snapshots_is_drawn_between_them_and_one_outside_them_as_the_nearest() {
    // Carried over from the Quest's `Replica::around`, which it drew from before it drew from the store.
    let mut store = EntityStore::default();
    assert_eq!(store.sample(5.0), 0);
    store.push(10, &vec![(7, person(0.0, 0.0))], true);
    store.push(12, &vec![(7, person(1.0, 0.0))], true);
    let x = |store: &mut EntityStore, tick| {
        store.sample(tick);
        let drawn = store.sampled_one(7).expect("drawn");
        (drawn.field::<Place>("x").unwrap(), drawn.velocity)
    };
    assert_eq!(x(&mut store, 10.5), (0.25, Some([30.0, 0.0, 0.0])));
    assert_eq!(x(&mut store, 12.0), (1.0, None));
    assert_eq!(x(&mut store, 30.0), (1.0, None));
    assert_eq!(x(&mut store, 3.0), (0.0, None));
}

#[test]
fn sampled_for_rust_every_entity_has_all_its_numbers_and_the_nearer_snapshots_state() {
    let mut store = EntityStore::default();
    let standing = |x: f64, flags: u8| Replicated { flags: Some(Flags { flags, stance: 0, held: 0 }), ..person(x, 0.0) };
    store.push(10, &vec![(7, standing(0.0, 1)), (8, turned(0, 0.0))], true);
    store.push(12, &vec![(7, standing(2.0, 2)), (8, turned(0, 0.0))], true);
    store.sample(10.0);
    // Drawn as the same snapshot again, its numbers are still all there for a reader in Rust.
    assert_eq!(store.sample(10.0), 2);
    let vehicle = store.sampled_one(8).expect("the vehicle");
    assert_eq!(vehicle.component::<Orientation>(), Some(&[0.0, 0.0, 0.0, 1.0][..]));
    assert_eq!(vehicle.component::<Heading>(), None);
    for (tick, x, flags) in [(10.9, 0.9, 1), (11.0, 1.0, 2)] {
        store.sample(tick);
        let drawn: Vec<_> = store.sampled().collect();
        assert_eq!(drawn.iter().map(|drawn| drawn.id).collect::<Vec<_>>(), vec![7, 8]);
        assert!(close(drawn[0].field::<Place>("x").unwrap(), x), "{:?}", drawn[0].component::<Place>());
        assert_eq!(drawn[0].entity.flags.as_ref().unwrap().flags, flags, "what does not blend is the nearer snapshot's");
        assert!(close(drawn[0].velocity.unwrap()[0], 60.0), "2 m in 2 ticks");
        assert_eq!(drawn[0].field::<Flags>("flags"), Some(f64::from(flags)));
    }
    // Sampled for the browser, only a Titan is read back, for its limbs.
    store.sample_all(12.0);
    assert_eq!(store.sampled().count(), 0, "no Titan");
}

/// A Titan at the origin as the wire has it, its left fist at `lz` centimetres and its walk at `step`.
fn titan(lz: i16, step: u8) -> Replicated {
    Replicated {
        kind: Some(Kind { kind: shared::consts::KIND_TITAN }),
        place: Some(Place { x: 0, y: 1500, z: 0 }),
        titan: Some(Titan { lx: -500, lz, fly: -1500, fry: -1500, step, ..Default::default() }),
        ..Default::default()
    }
}

#[test]
fn a_titans_limbs_are_read_as_drawn_whether_kept_unchanged_or_blended_with_the_stepping_foot_lifted_between() {
    let mut store = EntityStore::default();
    store.push(10, &vec![(9, titan(-1000, 0)), (8, turned(0, 0.0))], true);
    store.push(12, &vec![(9, titan(-1000, 0)), (8, turned(0, 0.0))], true);
    store.sample_all(11.0);
    // Drawn as the same snapshot as the frame before, none of its numbers are written, and it reads.
    store.sample_all(11.5);
    let limbs = store.limbs(9).expect("a Titan's limbs");
    assert_eq!(limbs.fists[0], [-5.0, 0.0, -10.0]);
    assert_eq!(store.limbs(8), None, "not a Titan");
    assert_eq!(store.limbs(77), None, "not drawn");
    // Half way from planted to half way through the left foot's step, the foot is half as high.
    store.push(14, &vec![(9, titan(-2000, 51)), (8, turned(0, 0.0))], true);
    store.sample_all(13.0);
    let limbs = store.limbs(9).expect("blended");
    assert!((limbs.fists[0][2] + 15.0).abs() < 1e-4, "{:?}", limbs.fists);
    assert!((limbs.soles[0][1] + 15.0 - shared::consts::TITAN_STEP_LIFT / 2.0).abs() < 0.01, "{:?}", limbs.soles);
    assert_eq!(limbs.soles[1][1], -15.0);
}

#[test]
fn an_entity_missing_for_long_is_dropped() {
    let mut store = EntityStore::default();
    store.push(10, &vec![(7, person(0.0, 0.0))], true);
    store.push(500, &vec![], true);
    assert!(ids(&store).is_empty());
}

#[test]
fn a_player_who_left_is_forgotten_at_once_and_a_cleared_store_takes_old_ticks_again() {
    let mut store = EntityStore::default();
    store.push(1000, &vec![(7, person(0.0, 0.0)), (8, person(1.0, 0.0))], true);
    store.remove(8);
    assert_eq!(ids(&store), vec![7]);
    store.clear();
    assert!(ids(&store).is_empty());
    store.push(5, &vec![(9, person(0.0, 0.0))], true);
    assert_eq!(ids(&store), vec![9], "a new session's ticks start over");
}

#[test]
fn each_field_is_scaled_by_its_unit() {
    let person = in_game_units(Replicated {
        kind: Some(Kind { kind: 0 }),
        place: Some(Place { x: 1234, y: -123_456, z: 101 }),
        heading: Some(Heading { yaw: 1571 }),
        motion: Some(Motion { vy: -500, knock_x: 650, knock_z: -300 }),
        flags: Some(Flags { flags: 0, stance: 0, held: 0 }),
        ..Default::default()
    });
    assert_eq!(person.get("place"), [12.34, -1234.56, 1.01]);
    assert_eq!(person.get("heading"), [1.571]);
    assert_eq!(person.get("motion"), [-5.0, 6.5, -3.0]);

    let roadster = in_game_units(Replicated {
        place: Some(Place { x: -250, y: 80, z: 4100 }),
        orientation: Some(Orientation { qx: 1200, qy: -3000, qz: 15 }),
        steer: Some(Steer { steer: -64, throttle: 0, slip: 0 }),
        health: Some(Health { hp: 100 }),
        damage: Some(Damage { parts: [0, 0, 40, 0, 0, 0, 255, 3, 0, 0, 0] }),
        thrust: Some(Thrust { air: 51, flags: 1 }),
        fuel: Some(Fuel { level: 51 }),
        ..Default::default()
    });
    assert_eq!(roadster.get("place"), [-2.5, 0.8, 41.0]);
    assert_eq!(roadster.get("steer"), [-64.0 / 127.0, 0.0, 0.0]);
    assert_eq!(roadster.get("health"), [100.0]);
    assert_eq!(roadster.get("damage"), [0.0, 0.0, 40.0, 0.0, 0.0, 0.0, 255.0, 3.0, 0.0, 0.0, 0.0]);
    assert_eq!(roadster.get("thrust"), [0.2, 1.0]);
    assert_eq!(roadster.get("fuel"), [0.2]);
    let q = |n: f64| n / 32767.0;
    let w = (1.0 - (1200.0f64.powi(2) + 3000.0f64.powi(2) + 15.0f64.powi(2)) / 32767.0f64.powi(2)).sqrt();
    let orientation = roadster.get("orientation");
    assert_eq!(&orientation[..3], [q(1200.0), q(-3000.0), q(15.0)]);
    assert!(close(orientation[3], w));

    let tank = in_game_units(Replicated { place: Some(Place::default()), orientation: Some(Orientation { qx: 0, qy: 0, qz: 0 }), turret: Some(Turret { yaw: -700, pitch: 250, shots: 3, range: 1234, heat: 51, flags: 1 }), ..Default::default() });
    assert_eq!(tank.get("turret"), [-0.7, 0.25, 3.0, 123.4, 0.2, 1.0]);
    assert_eq!(tank.get("orientation"), [0.0, 0.0, 0.0, 1.0]);

    let plane = in_game_units(Replicated { arms: Some(Arms { shots: 17, heat: 255, rear_heat: 51, bombs: 3, flags: 1 }), ..Default::default() });
    assert_eq!(plane.get("arms"), [17.0, 1.0, 0.2, 3.0, 1.0]);

    let gunner = in_game_units(Replicated { kind: Some(Kind { kind: 0 }), seated: Some(Seated { vehicle: 70_000, seat: 1, step: 0 }), heading: Some(Heading { yaw: 1571 }), look: Some(Look { pitch: -100 }), ..Default::default() });
    assert_eq!(gunner.components.keys().copied().collect::<Vec<_>>(), vec!["heading", "kind", "look", "seated"], "nothing it does not have");
    assert_eq!(gunner.get("seated"), [70_000.0, 1.0, 0.0]);
    assert_eq!(gunner.get("look"), [-0.1]);
}

#[test]
fn steering_stays_within_full_lock() {
    assert_eq!(in_game_units(Replicated { steer: Some(Steer { steer: -128, throttle: 0, slip: 0 }), ..Default::default() }).get("steer")[0], -1.0);
}

#[test]
fn a_component_held_by_the_owner_alone_reads_whole() {
    let hotbar = Hotbar { slots: [ItemSlot { item: 3, count: 1, ammo: 17 }, ItemSlot::default(), ItemSlot { item: 9, count: 2, ammo: 0 }, ItemSlot::default(), ItemSlot { item: 1, count: 255, ammo: 255 }] };
    let own = in_game_units(Replicated { hotbar: Some(hotbar), drive: Some(Drive { vx: 120, vy: -5, vz: -2500, wx: 30, wy: -400, wz: 15, steer: 250, spin: -600 }), ..Default::default() });
    assert_eq!(own.get("hotbar"), [3.0, 1.0, 17.0, 0.0, 0.0, 0.0, 9.0, 2.0, 0.0, 0.0, 0.0, 0.0, 1.0, 255.0, 255.0]);
    assert_eq!(own.get("drive"), [1.2, -0.05, -25.0, 0.03, -0.4, 0.015, 0.25, -0.6]);
}


#[test]
fn a_vehicle_moves_and_turns_the_short_way_and_stays_a_unit_rotation() {
    let mid = blend(turned(0, 0.2), turned(200, -0.2), 0.5);
    assert!(close(mid.x(), 1.0));
    let q = mid.get("orientation");
    assert!(close(q.iter().map(|v| v * v).sum::<f64>(), 1.0));
    // Halfway between +0.2 and -0.2 rad is no rotation at all.
    assert!(q[1].abs() < 0.01 && q[3] > 0.99);
}

#[test]
fn a_rotation_that_flips_sign_is_blended_the_short_way() {
    let (s, c) = (0.1f64.sin(), 0.1f64.cos());
    let mid = rotation([0.0, s, 0.0, c], [0.0, s, 0.0, -c], 0.5);
    assert!(close(mid.iter().map(|v| v * v).sum::<f64>(), 1.0));
    // The second is -0.2 rad about +y written as -q: halfway between it and +0.2 is no rotation at all.
    assert!(mid[1].abs() < 0.01 && mid[3].abs() > 0.99, "{mid:?} went the long way round");
}

#[test]
fn a_turret_turns_the_short_way_and_its_counters_are_the_nearer_snapshots() {
    let gun = |yaw: i16, pitch: i16, shots: u8, range: u16| Replicated { turret: Some(Turret { yaw, pitch, shots, range, heat: 0, flags: 0 }), ..turned(0, 0.0) };
    let (a, b) = (gun(3000, 0, 4, 100), gun(-3000, 400, 5, 900));
    let mid = blend(a.clone(), b.clone(), 0.5);
    let turret = mid.get("turret");
    assert!((turret[0].abs() - PI).abs() < 0.01);
    assert!(close(turret[1], 0.2));
    assert_eq!(blend(a.clone(), b.clone(), 0.4).get("turret")[2..4], [4.0, 10.0]);
    assert_eq!(blend(a, b, 0.6).get("turret")[2..4], [5.0, 90.0]);
}

#[test]
fn a_riders_look_turns_and_their_seat_is_the_nearer_snapshots() {
    let rider = |seat: u8, yaw: i16, pitch: i16| Replicated { seated: Some(Seated { vehicle: 4, seat, step: 0 }), heading: Some(Heading { yaw }), look: Some(Look { pitch }), ..Default::default() };
    let (a, b) = (rider(0, 0, 0), rider(1, 1000, 400));
    let early = blend(a.clone(), b.clone(), 0.25);
    assert_eq!(early.get("seated")[1], 0.0);
    assert!(close(early.get("heading")[0], 0.25));
    assert!(close(early.get("look")[0], 0.1));
    assert_eq!(blend(a, b, 0.75).get("seated"), [4.0, 1.0, 0.0]);
}

#[test]
fn a_component_only_one_snapshot_has_is_the_nearer_ones_to_have_or_not() {
    let whole = turned(0, 0.0);
    let hurt = Replicated { damage: Some(Damage { parts: [0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0] }), ..whole.clone() };
    assert!(!blend(whole.clone(), hurt.clone(), 0.4).components.contains_key("damage"));
    assert_eq!(blend(whole.clone(), hurt.clone(), 0.6).get("damage")[1], 3.0);
    assert_eq!(blend(hurt, whole, 0.4).get("damage")[1], 3.0, "and one the older has and the newer lacks is the older's while it is nearer");
}

#[test]
fn what_did_not_move_is_the_later_snapshots_as_it_is() {
    let a = Replicated { turret: Some(Turret { yaw: 100, pitch: 50, shots: 1, range: 0, heat: 0, flags: 0 }), ..turned(0, 0.3) };
    let b = Replicated { place: Some(Place { x: 900, y: 900, z: 900 }), ..a.clone() };
    let mid = blend(a.clone(), b, 0.5);
    let alone = in_game_units(a);
    assert_eq!(mid.get("orientation"), alone.get("orientation"));
    assert_eq!(mid.get("turret"), alone.get("turret"));
}

/// Snapshot `tick` of `scene` on no baseline, as the server sends a newcomer it, as bytes.
fn whole(tick: u32, scene: &Scene, ack: u32) -> Vec<u8> {
    let (updates, removed) = diff::<Replicated, Replicated>(&[], scene);
    encode(&Snapshot { tag: S_SNAPSHOT, tick, baseline: 0, ack, ride: 0, updates, removed, shots: Vec::new(), bullets: Vec::new() })
}

/// The snapshot of `messages.fixture.json`, as the server encodes it.
fn fixture_snapshot() -> Snapshot {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../client/src/__tests__/messages.fixture.json");
    let fixture: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).expect("the message fixture")).expect("JSON");
    let bytes: Vec<u8> = serde_json::from_value(fixture["snapshot"].clone()).expect("a list of bytes");
    decode(&bytes).expect("the fixture's snapshot decodes")
}

/// The news's own entity and vehicles, as `read` gives them, each vehicle with whether it is driven.
fn news_entities(news: &[f64]) -> (Option<Listed>, Vec<(bool, Listed)>) {
    let mut at = NEWS_HEAD + news[5] as usize * SHOT + news[6] as usize * BULLET;
    let one = |at: &mut usize| {
        let len = HEAD + news[*at + 6] as usize;
        let listed = read(&news[*at..*at + len]).remove(0);
        *at += len;
        listed
    };
    let own = (news[7] == 1.0).then(|| one(&mut at));
    let mut vehicles = Vec::new();
    for _ in 0..news[8] as usize {
        let driven = news[at] == 1.0;
        at += 1;
        vehicles.push((driven, one(&mut at)));
    }
    assert_eq!(at, news.len(), "nothing after the vehicles");
    (own, vehicles)
}

#[test]
fn a_snapshot_on_a_baseline_not_held_is_dropped_but_says_what_it_acknowledges() {
    let mut entities = Entities::default();
    assert_eq!(entities.receive(&encode(&fixture_snapshot()), Some(1)), Received::Dropped);
    // Its round is new, and flown all the same; its shots, told once, are lost with it.
    assert_eq!(entities.news(), [1234.0, 42.0, 9.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 77.0, 7.0, 2.0, 1.2, 1.65, -30.0, 15.0, -0.2, -270.0, 1233.0]);
    assert_eq!(entities.replica.baseline(), 0);
    let snapshot = Snapshot { baseline: 0, ..fixture_snapshot() };
    assert_eq!(entities.receive(&encode(&snapshot), Some(1)), Received::Rebuilt);
    assert_eq!(entities.news()[5..7], [2.0, 0.0], "rebuilt, it lists its shots, and its round was told already");
}

/// Rifle round `id`, fired level along -z from 1.5 m up at 270 m/s on tick `tick`.
fn round(id: u32, tick: u32) -> BulletSpawn {
    BulletSpawn { id, shooter: 7, item: shared::items::ITEM_AK5, x: 0, y: 150, z: 0, vx: 0, vy: 0, vz: -27000, tick }
}

/// A snapshot on no baseline of nobody, with `bullets` and `shots`, as bytes.
fn with(tick: u32, bullets: Vec<BulletSpawn>, shots: Vec<ShotEvent>) -> Vec<u8> {
    encode(&Snapshot { tag: S_SNAPSHOT, tick, baseline: 0, ack: 0, ride: 0, updates: Vec::new(), removed: Vec::new(), shots, bullets })
}

#[test]
fn a_bullets_end_is_left_out_of_the_news_and_struck_when_the_round_gets_there() {
    let mut entities = Entities::default();
    let end = ShotEvent { shooter: 5, weapon: shared::protocol::WEAPON_BULLET, x: 0, y: 150, z: -900, yaw: 0, dip: 0 };
    let blast = ShotEvent { shooter: 7, weapon: shared::protocol::WEAPON_GRENADE, x: 100, y: 0, z: 0, yaw: 0, dip: 0 };
    let stray = ShotEvent { shooter: 6, ..end };
    entities.receive(&with(100, vec![round(5, 100)], Vec::new()), None);
    assert_eq!(entities.receive(&with(102, Vec::new(), vec![end, blast, stray]), None), Received::Rebuilt);
    let news = entities.news();
    assert_eq!(news[5], 2.0, "the grenade and the end of a round never told are shots; round 5's end is not");
    assert_eq!(news[NEWS_HEAD + 1], f64::from(shared::protocol::WEAPON_GRENADE));
    assert_eq!(news[NEWS_HEAD + SHOT], 6.0);
    entities.rounds.leaving(100.0);
    assert_eq!(entities.rounds.fly(101.0, None).flying.len(), 1);
    // 9 m at 270 m/s is two ticks.
    let struck = &entities.rounds.fly(102.1, None).struck;
    assert_eq!(struck.len(), 1);
    assert_eq!((struck[0].id, struck[0].at), (5, [0.0, 1.5, -9.0]));
}

#[test]
fn a_bullet_repeated_in_the_next_snapshot_is_not_listed_again() {
    let mut entities = Entities::default();
    entities.receive(&with(100, vec![round(5, 100)], Vec::new()), None);
    assert_eq!(entities.news()[6], 1.0);
    entities.receive(&with(102, vec![round(5, 100), round(6, 101)], Vec::new()), None);
    let news = entities.news();
    assert_eq!(news[6], 1.0, "only the new one");
    assert_eq!(news[NEWS_HEAD], 6.0);
}

#[test]
fn forgetting_the_baselines_forgets_the_rounds() {
    let mut entities = Entities::default();
    entities.receive(&with(100, vec![round(5, 100)], Vec::new()), None);
    entities.forget_baselines();
    assert!(entities.rounds.fly(101.0, None).flying.is_empty(), "none in the air");
    // A new session's server starts its ids over.
    entities.receive(&with(10, vec![round(5, 10)], Vec::new()), None);
    assert_eq!(entities.news()[6], 1.0, "its round 5 is a new one");
    entities.reset();
    assert!(entities.rounds.fly(11.0, None).flying.is_empty());
}

#[test]
fn the_fixtures_snapshot_gives_its_shots_bullets_own_entity_and_vehicles_in_the_games_units() {
    let mut entities = Entities::default();
    let snapshot = Snapshot { baseline: 0, ..fixture_snapshot() };
    assert_eq!(entities.receive(&encode(&snapshot), Some(1)), Received::Rebuilt);
    let news = entities.news();
    assert_eq!(news[..NEWS_HEAD], [1234.0, 42.0, 9.0, 1.0, 1.0, 2.0, 1.0, 1.0, 1.0]);
    let shots = &news[NEWS_HEAD..NEWS_HEAD + 2 * SHOT];
    assert_eq!(shots, [7.0, 0.0, 15.0, 1.6, -42.0, 0.785, 0.2, 1.0, 0.0, -0.2, 0.9, 310.0, 0.0, 1.0]);
    let bullet = &news[NEWS_HEAD + 2 * SHOT..NEWS_HEAD + 2 * SHOT + BULLET];
    assert_eq!(bullet, [77.0, 7.0, 2.0, 1.2, 1.65, -30.0, 15.0, -0.2, -270.0, 1233.0]);
    let (own, vehicles) = news_entities(news);
    let own = own.expect("the receiver is listed");
    assert_eq!((own.id, own.serial), (1, 0));
    assert!(own.velocity.is_none());
    assert_eq!(own.get("vitals")[0], 73.0);
    assert_eq!(own.get("hotbar")[..3], [2.0, 1.0, 17.0]);
    // The tank the receiver drives, whole, with its motion; the one repaired came as its damage alone,
    // which on no baseline is no vehicle. Nobody sits in its driver's seat.
    assert_eq!(vehicles.iter().map(|(driven, listed)| (*driven, listed.id)).collect::<Vec<_>>(), vec![(false, 10)]);
    let tank = &vehicles[0].1;
    assert_eq!(tank.get("place"), [3.0, 0.9, -20.0]);
    assert_eq!(tank.get("drive")[2], -25.0);
    assert_eq!(tank.get("steer"), [32.0 / 127.0, -64.0 / 127.0, 64.0 / 127.0]);
    assert_eq!(tank.velocity, Some([0.0, 0.0]), "one snapshot of it: still");
}

#[test]
fn a_vehicle_says_whether_someone_drives_it_and_how_fast_it_went_between_its_two_newest_snapshots() {
    let mut entities = Entities::default();
    let driver = Replicated { seated: Some(Seated { vehicle: 4, seat: 0, step: 0 }), ..Default::default() };
    let gunner = Replicated { seated: Some(Seated { vehicle: 5, seat: 1, step: 0 }), ..Default::default() };
    let scene = |x: i32| vec![(4, turned(x, 0.0)), (5, turned(0, 0.0)), (7, person(0.0, 0.0)), (8, driver.clone()), (9, gunner.clone())];
    entities.receive(&whole(10, &scene(0), 1), Some(7));
    assert_eq!(entities.receive(&whole(12, &scene(200), 2), Some(7)), Received::Rebuilt);
    let (own, vehicles) = news_entities(entities.news());
    assert_eq!(own.unwrap().id, 7);
    let vehicles: Vec<(bool, u32, Option<[f64; 2]>)> = vehicles.into_iter().map(|(driven, listed)| (driven, listed.id, listed.velocity)).collect();
    assert_eq!(vehicles, vec![(true, 4, Some([60.0, 0.0])), (false, 5, Some([0.0, 0.0]))]);
}

#[test]
fn a_late_snapshot_is_rebuilt_but_not_the_latest_and_before_the_welcome_nothing_is_ones_own() {
    let mut entities = Entities::default();
    let scene = vec![(7, person(0.0, 0.0))];
    entities.receive(&whole(12, &scene, 0), None);
    assert_eq!(entities.news()[7], 0.0, "no own entity without a player");
    assert_eq!(entities.receive(&whole(10, &scene, 0), Some(7)), Received::Rebuilt);
    assert_eq!(entities.news()[3..5], [1.0, 0.0]);
    assert_eq!(entities.replica.baseline(), 12);
}

#[test]
fn forgetting_the_baselines_keeps_the_entities_and_a_reset_forgets_both() {
    let mut entities = Entities::default();
    entities.receive(&whole(10, &vec![(7, person(0.0, 0.0))], 0), Some(7));
    entities.forget_baselines();
    assert_eq!(entities.replica.baseline(), 0);
    assert_eq!(ids(&entities.store), vec![7]);
    entities.reset();
    assert!(ids(&entities.store).is_empty());
}

/// A snapshot whose updates are `updates` and removed ids `removed`, any values at all, as bytes.
fn raw_snapshot(updates: serde_json::Value, removed: serde_json::Value) -> Vec<u8> {
    encode(&serde_json::json!([S_SNAPSHOT, 5, 0, 3, 0, updates, removed, [], []]))
}

#[test]
fn a_malformed_snapshot_is_refused_rather_than_guessed_at() {
    use serde_json::json;
    let bit = |name: &str| 1u64 << schema().iter().find(|c| c.name == name).unwrap().id;
    let mut entities = Entities::default();
    let mut receive = |bytes: Vec<u8>| entities.receive(&bytes, None);
    assert_eq!(receive(raw_snapshot(json!([]), json!([]))), Received::Rebuilt);
    assert_eq!(receive(vec![0xc1]), Received::Not);
    assert_eq!(receive(vec![0x92, 0x09, 0x01]), Received::Not, "not a snapshot");
    // An update with no mask, or an id that is not a number.
    assert_eq!(receive(raw_snapshot(json!([[5]]), json!([]))), Received::Not);
    assert_eq!(receive(raw_snapshot(json!([["5", 0]]), json!([]))), Received::Not);
    // Place is set but only two of its three fields came, and one field too many.
    assert_eq!(receive(raw_snapshot(json!([[9, 1, 10, 20]]), json!([]))), Received::Not);
    assert_eq!(receive(raw_snapshot(json!([[5, 2, 30, 99]]), json!([]))), Received::Not);
    // A hotbar slot that is not three numbers.
    assert_eq!(receive(raw_snapshot(json!([[5, bit("hotbar"), [[1, 2], [0, 0, 0], [0, 0, 0], [0, 0, 0], [0, 0, 0]]]]), json!([]))), Received::Not);
    // A field that is not an integer, or a list of them; a removed id that is not one; updates that are no list.
    assert_eq!(receive(raw_snapshot(json!([[9, 2, "north"]]), json!([]))), Received::Not);
    assert_eq!(receive(raw_snapshot(json!([[5, bit("damage"), [1, "x"]]]), json!([]))), Received::Not);
    assert_eq!(receive(raw_snapshot(json!([]), json!(["x"]))), Received::Not);
    assert_eq!(receive(raw_snapshot(json!("x"), json!([]))), Received::Not);
}

#[test]
fn an_update_sets_what_it_lists_and_clears_past_bit_32() {
    use serde_json::json;
    let bit = |name: &str| 1u64 << schema().iter().find(|c| c.name == name).unwrap().id;
    let doors = Replicated { doors: Some(Doors { left: 1, right: 2, gone: 0 }), ..Default::default() };
    let mut entities = Entities::default();
    let (updates, _) = diff::<Replicated, Replicated>(&[], &[(5, doors)]);
    entities.receive(&encode(&Snapshot { tag: S_SNAPSHOT, tick: 4, baseline: 0, ack: 0, ride: 0, updates, removed: Vec::new(), shots: Vec::new(), bullets: Vec::new() }), None);
    let bytes = encode(&json!([S_SNAPSHOT, 6, 4, 0, 0, [[5, CLEARED + bit("heading"), bit("doors"), 30]], [], [], []]));
    assert_eq!(entities.receive(&bytes, Some(5)), Received::Rebuilt);
    let (own, _) = news_entities(entities.news());
    let own = own.unwrap();
    assert_eq!(own.components.keys().copied().collect::<Vec<_>>(), vec!["heading"], "the doors cleared");
    assert_eq!(own.get("heading"), [0.03]);
    let updates: Option<Vec<Update>> = decode(&encode(&json!([[5, bit("heading"), 30]])));
    assert!(updates.is_some_and(|updates| updates[0].heading.is_some()));
}

/// Where the time goes natively over a recorded snapshot stream (`replica.bench.spec.ts`'s): decoding,
/// rebuilding, keeping and what the game reads of each snapshot, then sampling, each summed over the
/// stream. Skipped unless asked for:
///
///   STREAM=<file> cargo test --release -p client-core -- --ignored --nocapture entities_over_a_stream
#[test]
#[ignore]
fn entities_over_a_stream() {
    use std::time::{Duration, Instant};
    let bytes = std::fs::read(std::env::var("STREAM").expect("STREAM names the stream")).unwrap();
    let mut datagrams = Vec::new();
    let mut at = 0;
    while at + 4 <= bytes.len() {
        let length = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        datagrams.push(&bytes[at + 4..at + 4 + length]);
        at += 4 + length;
    }
    let mut best = [Duration::MAX; 2];
    for _ in 0..9 {
        let mut entities = Entities::default();
        let mut spent = [Duration::ZERO; 2];
        let mut newest = 0.0f64;
        for datagram in &datagrams {
            let begun = Instant::now();
            if entities.receive(datagram, None) == Received::Rebuilt {
                newest = newest.max(entities.news()[0]);
            }
            let received = Instant::now();
            for frame in [0.25, 1.25] {
                std::hint::black_box(entities.store.sample_all(newest - 3.0 + frame));
            }
            spent[0] += received - begun;
            spent[1] += received.elapsed();
        }
        for (best, spent) in best.iter_mut().zip(spent) {
            *best = (*best).min(spent);
        }
    }
    println!("receive {:?}, sample {:?}", best[0], best[1]);
}
