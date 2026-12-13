use super::*;
use crate::mechanics::for_tests::{Flying, Harm, add_vehicle, damage_entity, launch_drone};
use shared::consts::DOOM_TICKS;
use shared::protocol::{FLAG_LAMP, FLAG_SIREN, FLAG_WRECKED, KIND_DRONE, KIND_JEEP, KIND_POLICE_CAR, PROJECTILE_ROCKET};
use shared::world::{WORLD_VERSION, WorldFile};
use tokio::sync::{mpsc, oneshot};

#[test]
fn a_client_rebuilds_exactly_what_the_server_has_near_it_in_a_busy_room() {
    // The committed city if it is there, for vehicles, buildings and spawn points; else open ground.
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/world/world.msgpack");
    let map = crate::read_world(&fixture).map(|(map, _)| map).unwrap_or_else(|_| WorldFile { version: WORLD_VERSION, half_extent: 20_000, spawns: vec![[0, 0], [3000, 0]], ..Default::default() });
    let mut game = Game::new(map, 0).unwrap();
    let mut inboxes = Vec::new();
    let mut ids = Vec::new();
    for _ in 0..13 {
        let (outbox, inbox) = mpsc::channel(4096);
        let (reply, mut response) = oneshot::channel();
        game.handle(Command::Join { outbox, reply, profile: Default::default() });
        ids.push(response.try_recv().unwrap().unwrap());
        inboxes.push(inbox);
    }
    // The last to join only watches, and acknowledges what it rebuilt as a client does.
    let observer = ids.pop().unwrap();
    let mut watching = inboxes.pop().unwrap();
    let mut held: Vec<(u32, Scene)> = Vec::new();
    let mut rebuilt = 0u32;
    let (mut deltas, mut dropped) = (0, 0);
    let spawn = game.world.map.spawns.first().map_or([0.0, 0.0], |s| [s[0] as f32 / 100.0, s[1] as f32 / 100.0]);
    for n in 0..4 {
        game.add_bot([spawn[0] + n as f32 * 3.0, spawn[1]], TEAM_BOTS, Vec::new());
    }
    game.add_crew(["Driver".into(), "Gunner".into()], spawn, TEAM_BOTS, Vec::new());

    let mut seen = (0, 0, 0, 0);
    let (mut drones, mut hurt, mut wrecks, mut dead, mut crews) = (false, false, false, false, false);
    for t in 1..=360u32 {
        for (n, &id) in ids.iter().enumerate() {
            // Different items in hand, fired now and then, some crouching.
            let slot = (n % 3) as u8;
            let fire = if (t as usize + n * 7).is_multiple_of(40) { BUTTON_FIRE } else { 0 };
            let crouch = if n % 4 == 1 { BUTTON_CROUCH } else { 0 };
            let frame = InputFrame { seq: t, strafe: if n % 2 == 0 { 90 } else { -90 }, forward: 127, yaw: (t as i16 * 9 + n as i16 * 300) % 3000, buttons: fire | crouch, pitch: 100, view: t as u16, slot, collective: 0, hands: None };
            game.handle(Command::Input(id, t.saturating_sub(2), vec![frame]));
        }
        game.handle(Command::Input(observer, rebuilt, vec![InputFrame { seq: t, ..Default::default() }]));
        match t {
            // A drone in the air, a rocket in flight, a hurt car with someone in the back, a wreck, a death.
            30 => assert!(launch_drone(&mut game.world, ids[0], KIND_DRONE), "a drone goes up"),
            40 => {
                let at = game.world.entities.of::<Player>(ids[1]).character.position;
                game.world.launch(Flying { kind: PROJECTILE_ROCKET, owner: ids[1], source: 0, position: [at[0], at[1] + 2.0, at[2]], velocity: [0.0, 0.0, -20.0], ttl: 200, item: 0, back: 0, flown: 0.0, hits: None });
            }
            50 => {
                let jeep = game.world.entities.ids_where::<Vehicle>(|_, vehicle| vehicle.kind == KIND_JEEP).first().copied().or_else(|| {
                    let at = game.world.entities.of::<Player>(ids[2]).character.position;
                    Some(add_vehicle(&mut game.world, KIND_JEEP, [at[0] + 6.0, at[1] + 1.0, at[2]], 0.0))
                });
                let jeep = jeep.unwrap();
                game.world.entities.of_mut::<Vehicle>(jeep).damage = [10, 0, 200, 0, 0, 255, 0, 0, 0, 0, 0];
                crate::mechanics::seat(&mut game.world, ids[2], jeep, 2);
            }
            70 => {
                let other = game.world.entities.ids_where::<Vehicle>(|_, vehicle| !shared::protocol::is_drone(vehicle.kind)).last().copied();
                if let Some(vid) = other {
                    crate::mechanics::damage_vehicle(&mut game.world, vid, 255, Some(ids[3]));
                }
            }
            80 => {
                damage_entity(&mut game.world, ids[4], Harm::new(PLAYER_MAX_HP, Some(ids[5]), shared::protocol::WEAPON_RIFLE));
            }
            _ => {}
        }
        game.step();
        while let Ok(out) = watching.try_recv() {
            let Outgoing::Datagram(bytes) = out else { continue };
            assert!(bytes.len() <= MAX_PACKET);
            let snapshot: Snapshot = decode(&bytes).expect("a snapshot decodes");
            let Some(base) = (snapshot.baseline == 0).then(Vec::new).or_else(|| held.iter().find(|(tick, _)| *tick == snapshot.baseline).map(|(_, scene)| scene.clone())) else {
                dropped += 1;
                continue;
            };
            deltas += usize::from(snapshot.baseline != 0);
            held.push((snapshot.tick, wire::apply(&base, &snapshot.updates, &snapshot.removed)));
            rebuilt = snapshot.tick;
        }
        if t >= 90 && t % SNAPSHOT_EVERY == 0 {
            // What a client holds now is exactly what the server has near it.
            let client = &held.last().expect("snapshots arrive").1;
            // As the observer is told it: all of what they own, only the public rest of everything else.
            let owned = game.owned(observer);
            let server: Vec<(u32, Replicated)> = game.replicated().into_iter().map(|(id, e)| (id, if owned.contains(&Some(id)) { e } else { e.public() })).collect();
            let at = game.world.entities.of::<Player>(observer).character.position;
            let near = |e: &Replicated| e.place.is_some_and(|p| ((p.x as f32 / 100.0 - at[0]).powi(2) + (p.z as f32 / 100.0 - at[2]).powi(2)).sqrt() <= INTEREST_RADIUS);
            for (id, entity) in server.iter().filter(|(_, e)| near(e) && e.pickup.is_none()) {
                let mine = client.iter().find(|(held, _)| held == id).map(|(_, e)| e);
                assert_eq!(mine, Some(entity), "entity {id} near the client, tick {t}");
            }
            for (id, entity) in client {
                assert_eq!(server.iter().find(|(had, _)| had == id).map(|(_, e)| e), Some(entity), "the client holds {id} as the server has it, tick {t}");
            }
            let count = |which: fn(&Replicated) -> bool| client.iter().filter(|(_, e)| which(e)).count();
            let entities = count(|e| e.orientation.is_none() && e.projectile.is_none() && e.pickup.is_none());
            let (vehicles, rockets, pickups) = (count(|e| e.orientation.is_some()), count(|e| e.projectile.is_some()), count(|e| e.pickup.is_some()));
            seen = (seen.0.max(entities), seen.1.max(vehicles), seen.2.max(rockets), seen.3.max(pickups));
        }
        if t % 6 == 0 {
            let vehicles = game.seen_vehicles();
            drones |= vehicles.iter().any(|(_, v)| v.thrust.as_ref().is_some_and(|t| t.flags & THRUST_LINKED != 0));
            hurt |= vehicles.iter().any(|(_, v)| v.damage.is_some());
            wrecks |= vehicles.iter().any(|(_, v)| v.health.as_ref().is_some_and(|h| h.hp == 0));
            crews |= vehicles.iter().any(|(vid, _)| game.seen_riders(*vid).iter().any(|(_, rider)| rider.look.is_some() && rider.flags.as_ref().is_some_and(|f| f.held != 0)));
            dead |= game.seen_people(KIND_SOLDIER).iter().any(|(_, e)| e.flags.as_ref().is_some_and(|f| f.flags & FLAG_DEAD != 0));
        }
    }
    let (entities, vehicles, rockets, _) = seen;
    assert!(entities >= 12 && vehicles >= 2 && rockets >= 1, "the client saw a busy room: {seen:?}");
    assert!(deltas > 150 && dropped == 0, "{deltas} snapshots came as deltas on what the client acknowledged, {dropped} named a baseline it lacked");
    assert!(drones && hurt && wrecks && dead && crews, "every case was met: drone {drones}, hurt {hurt}, wreck {wrecks}, dead {dead}, crew {crews}");
    drop(inboxes);
}

#[test]
fn what_a_player_owns_is_told_to_them_alone_and_wherever_they_sit() {
    let map = WorldFile { version: WORLD_VERSION, half_extent: 20_000, spawns: vec![[0, 0], [3000, 0]], ..Default::default() };
    let mut game = Game::new(map, 0).unwrap();
    let mut join = || {
        let (outbox, inbox) = mpsc::channel(4096);
        let (reply, mut response) = oneshot::channel();
        game.handle(Command::Join { outbox, reply, profile: Default::default() });
        (response.try_recv().unwrap().unwrap(), inbox)
    };
    let ((driver, mut theirs), (other, mut others)) = (join(), join());
    let at = game.world.entities.of::<Player>(driver).character.position;
    let jeep = add_vehicle(&mut game.world, KIND_JEEP, [at[0] + 4.0, at[1] + 1.0, at[2]], 0.0);
    crate::mechanics::seat(&mut game.world, driver, jeep, 0);
    for _ in 0..SNAPSHOT_EVERY * 3 {
        game.step();
    }
    let snapshots = |inbox: &mut mpsc::Receiver<Outgoing>| -> Vec<Snapshot> {
        std::iter::from_fn(|| inbox.try_recv().ok()).filter_map(|out| if let Outgoing::Datagram(bytes) = out { decode(&bytes) } else { None }).collect()
    };
    let (theirs, others) = (snapshots(&mut theirs), snapshots(&mut others));
    let last = theirs.last().expect("the driver is sent snapshots");
    let me = last.updates.iter().find(|update| update.id == driver).expect("seated, the driver is still told of themself");
    assert_eq!(me.vitals.as_ref().map(|vitals| vitals.hp), Some(PLAYER_MAX_HP));
    assert!(me.hotbar.is_some() && me.place.is_none(), "their health and hotbar, and no body: they sit in the jeep");
    assert!(last.updates.iter().any(|update| update.id == jeep && update.drive.is_some()), "the jeep's motion, to its driver");
    for update in others.iter().flat_map(|snapshot| &snapshot.updates) {
        let private = update.vitals.is_some() || update.hotbar.is_some() || update.drive.is_some();
        assert!(!private || update.id == other, "{} is told only what is theirs: {update:?}", other);
    }
    assert!(others.iter().flat_map(|snapshot| &snapshot.updates).any(|update| update.id == jeep), "the jeep itself is public");
}

#[test]
fn everyone_is_told_how_hard_a_driver_works_the_throttle() {
    let map = WorldFile { version: WORLD_VERSION, half_extent: 20_000, spawns: vec![[0, 0], [3000, 0]], ..Default::default() };
    let mut game = Game::new(map, 0).unwrap();
    let mut join = || {
        let (outbox, inbox) = mpsc::channel(4096);
        let (reply, mut response) = oneshot::channel();
        game.handle(Command::Join { outbox, reply, profile: Default::default() });
        (response.try_recv().unwrap().unwrap(), inbox)
    };
    let ((driver, _theirs), (_other, mut others)) = (join(), join());
    let at = game.world.entities.of::<Player>(driver).character.position;
    let jeep = add_vehicle(&mut game.world, KIND_JEEP, [at[0] + 4.0, at[1] + 1.0, at[2]], 0.0);
    let throttle_heard = |others: &mut mpsc::Receiver<Outgoing>| {
        let mut heard = None;
        for out in std::iter::from_fn(|| others.try_recv().ok()) {
            let Outgoing::Datagram(bytes) = out else { continue };
            let Some(snapshot): Option<Snapshot> = decode(&bytes) else { continue };
            if let Some(steer) = snapshot.updates.iter().find(|update| update.id == jeep).and_then(|update| update.steer) {
                heard = Some(steer[1]);
            }
        }
        heard
    };
    for _ in 0..SNAPSHOT_EVERY * 2 {
        game.step();
    }
    assert_eq!(throttle_heard(&mut others).unwrap_or(0), 0, "nobody drives it: an idle engine");
    crate::mechanics::seat(&mut game.world, driver, jeep, 0);
    for seq in 1..=SNAPSHOT_EVERY * 3 {
        game.handle(Command::Input(driver, 0, vec![InputFrame { seq, forward: 127, ..Default::default() }]));
        game.step();
    }
    assert_eq!(throttle_heard(&mut others), Some(127), "the other player hears the jeep floored");
}

#[test]
fn a_vehicle_with_its_siren_on_says_so_in_its_flags_and_one_without_sends_none() {
    let map = WorldFile { version: WORLD_VERSION, half_extent: 20_000, spawns: vec![[0, 0], [3000, 0]], ..Default::default() };
    let mut game = Game::new(map, 0).unwrap();
    let police = add_vehicle(&mut game.world, KIND_POLICE_CAR, [8.0, 1.5, 0.0], 0.0);
    let jeep = add_vehicle(&mut game.world, KIND_JEEP, [16.0, 1.5, 0.0], 0.0);
    let flags = |game: &Game, id: u32| game.seen(id).expect("the vehicle is replicated").flags.map(|flags| flags.flags);
    assert_eq!(flags(&game, police), None, "a quiet police car sends no flags");

    game.world.entities.of_mut::<Vehicle>(police).siren = true;
    assert_eq!(flags(&game, police), Some(FLAG_SIREN), "the siren's bit and no other: its lamps are off");
    assert_eq!(flags(&game, jeep), None, "the jeep beside it has neither on");

    game.world.entities.of_mut::<Vehicle>(police).lamp = true;
    assert_eq!(flags(&game, police), Some(FLAG_SIREN | FLAG_LAMP), "the lamps' bit beside it");
    game.world.entities.of_mut::<Vehicle>(police).siren = false;
    assert_eq!(flags(&game, police), Some(FLAG_LAMP), "and the lamps alone once the siren stops");
}

#[test]
fn a_vehicle_says_it_is_a_wreck_only_once_it_has_gone_up() {
    let map = WorldFile { version: WORLD_VERSION, half_extent: 20_000, spawns: vec![[0, 0], [3000, 0]], ..Default::default() };
    let mut game = Game::new(map, 0).unwrap();
    let jeep = add_vehicle(&mut game.world, KIND_JEEP, [8.0, 1.5, 0.0], 0.0);
    let flags = |game: &Game| game.seen(jeep).expect("the vehicle is replicated").flags.map_or(0, |flags| flags.flags);
    crate::mechanics::damage_vehicle(&mut game.world, jeep, 255, None);
    game.step();
    assert!(game.world.entities.dead(jeep), "its health is gone");
    assert_eq!(flags(&game) & FLAG_WRECKED, 0, "it burns before it goes up, and is no wreck yet");
    for _ in 0..=DOOM_TICKS {
        if game.world.entities.has::<crate::game::Wreck>(jeep) {
            break;
        }
        game.step();
    }
    assert_eq!(flags(&game) & FLAG_WRECKED, FLAG_WRECKED, "once it has gone up it says so");
}

#[test]
fn others_see_a_soldier_aim_where_they_look_and_reload_until_the_magazine_is_full() {
    use shared::items::{ITEM_AK5, def};
    use shared::consts::{BUTTON_ALT, BUTTON_RELOAD};
    use shared::protocol::{FLAG_AIMING, FLAG_RELOADING};
    let map = WorldFile { version: WORLD_VERSION, half_extent: 20_000, spawns: vec![[0, 0]], ..Default::default() };
    let mut game = Game::new(map, 0).unwrap();
    let (outbox, _inbox) = mpsc::channel(4096);
    let (reply, mut response) = oneshot::channel();
    game.handle(Command::Join { outbox, reply, profile: Default::default() });
    let id = response.try_recv().unwrap().unwrap();
    let slot = game.world.entities.of::<Player>(id).hands.hotbar.iter().position(|s| s.item == ITEM_AK5).expect("the loadout has an AK5") as u8;
    let mut seq = 0;
    let mut hold = |game: &mut Game, buttons: u32, ticks: u32| {
        for _ in 0..ticks {
            seq += 1;
            game.handle(Command::Input(id, 0, vec![InputFrame { seq, buttons, slot, pitch: 300, ..Default::default() }]));
            game.step();
        }
    };
    let flags = |game: &Game| game.seen(id).and_then(|seen| seen.flags).map_or(0, |flags| flags.flags);
    hold(&mut game, 0, 10);
    assert_eq!(flags(&game) & (FLAG_AIMING | FLAG_RELOADING), 0, "neither aiming nor reloading");
    assert_eq!(game.seen(id).and_then(|seen| seen.look).map(|look| look.pitch), Some(300), "where they look up, for everyone");

    hold(&mut game, BUTTON_ALT, 5);
    assert_ne!(flags(&game) & FLAG_AIMING, 0, "aim held with a gun in hand");
    hold(&mut game, 0, 5);
    assert_eq!(flags(&game) & FLAG_AIMING, 0, "and let go");

    game.world.entities.of_mut::<Player>(id).hands.hotbar[slot as usize].ammo = 3;
    hold(&mut game, BUTTON_RELOAD, 1);
    hold(&mut game, 0, 4);
    assert_ne!(flags(&game) & FLAG_RELOADING, 0, "reloading a part-empty magazine");
    hold(&mut game, 0, def(ITEM_AK5).unwrap().reload_ticks as u32);
    assert_eq!(flags(&game) & FLAG_RELOADING, 0, "done once the magazine is full");
    assert_eq!(game.world.entities.of::<Player>(id).hands.hotbar[slot as usize].ammo, def(ITEM_AK5).unwrap().mag);
}

/// Not a regression test: records the snapshot datagrams one client is sent over ten seconds of a
/// crowded room, length-prefixed (`u32` little-endian) into one file, for the client's replica bench
/// (`client/src/__tests__/replica.bench.spec.ts`, PARITY.md step 5). The observer acknowledges each
/// snapshot two snapshots after it arrives, as a client some 70 ms away does, so every snapshot but
/// the first is a delta. Around it: players walking, turning, crouching and firing, bots on their
/// made-up loops, players driving cars, trucks and tanks (some out of range and some into it), bot
/// tank crews, and rockets, grenades and mortar rounds flying and bursting.
///
/// `STREAM_OUT=<file> cargo test --release -p server -- --ignored --nocapture writes_a_snapshot_stream`
#[test]
#[ignore]
fn writes_a_snapshot_stream_for_the_replica_bench() {
    use shared::protocol::{KIND_AMV, KIND_BUS, KIND_GTI, KIND_KADETT, KIND_PBV, KIND_ROADSTER, KIND_SPORTS, KIND_STRV, KIND_TANK, KIND_TECHNICAL, PROJECTILE_GRENADE, PROJECTILE_MORTAR};
    use std::io::Write;
    let out = std::env::var("STREAM_OUT").unwrap_or_else(|_| "/private/tmp/claude-501/s/313288667613/scratchpad/step5/stream.bin".into());
    let fixture = std::env::var_os("RAGNAROK_WORLD")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/world/world.msgpack"));
    let map = crate::read_world(&fixture).map(|(map, _)| map).unwrap_or_else(|_| WorldFile { version: WORLD_VERSION, half_extent: 100_000, spawns: vec![[0, 0]], ..Default::default() });
    println!("world half extent {} m, {} spawns, {} roads", map.half_extent / 100, map.spawns.len(), map.roads.len());
    let mut game = Game::new(map, 0).unwrap();
    // Off to one side of the world, so vehicles crossing it leave the observer's range and come into it.
    let half = game.world.map.half_extent as f32 / 100.0 - 10.0;
    let centre = [-half * 0.7, 0.0];
    let inside = |[x, z]: [f32; 2]| [x.clamp(-half, half), z.clamp(-half, half)];
    let ground = |game: &Game, x: f32, z: f32| game.world.map.ground.height_at(x, z);
    let mut inboxes = Vec::new();
    let mut join = |game: &mut Game| {
        let (outbox, inbox) = mpsc::channel(4096);
        let (reply, mut response) = oneshot::channel();
        game.handle(Command::Join { outbox, reply, profile: Default::default() });
        inboxes.push(inbox);
        response.try_recv().unwrap().unwrap()
    };
    // A ring of points round the centre: `n` of `of`, `radius` metres out.
    let ring = |n: usize, of: usize, radius: f32| {
        let angle = n as f32 / of as f32 * std::f32::consts::TAU;
        inside([centre[0] + angle.cos() * radius, centre[1] + angle.sin() * radius])
    };

    // Players on foot: most on the bots' side, six all against all, whom the bots hunt.
    let mut walkers = Vec::new();
    for n in 0..22 {
        let id = join(&mut game);
        let [x, z] = ring(n, 22, 15.0 + (n % 6) as f32 * 20.0);
        let y = ground(&game, x, z) + sim::STANDING_Y + 0.5;
        let mut player = game.world.entities.of_mut::<Player>(id);
        player.character.position = [x, y, z];
        player.team = if n % 4 == 0 { TEAM_NONE } else { TEAM_BOTS };
        walkers.push(id);
    }
    // Players driving: cars, trucks and tanks of several kinds round the centre, three heading out of
    // range and three in from beyond it.
    let kinds = [KIND_JEEP, KIND_SPORTS, KIND_ROADSTER, KIND_TECHNICAL, KIND_GTI, KIND_KADETT, KIND_POLICE_CAR, KIND_BUS, KIND_STRV, KIND_TANK, KIND_PBV, KIND_AMV];
    let mut drivers = Vec::new();
    for n in 0..22 {
        // Three heading across the world, out of range, and three coming in from beyond it; the rest
        // round about the observer.
        let ([x, z], [dx, dz]) = match n {
            0..3 => (inside([centre[0] + 120.0, (n as f32 - 1.0) * 30.0]), [1.0, 0.0]),
            3..6 => (inside([half, (n as f32 - 4.0) * 30.0]), [-1.0, 0.0]),
            _ => {
                let [x, z] = ring(n, 22, 40.0 + (n % 6) as f32 * 22.0);
                (inside([x, z]), if n % 2 == 0 { [x - centre[0], z - centre[1]] } else { [-(z - centre[1]), x - centre[0]] })
            }
        };
        let yaw = (-dx).atan2(-dz);
        let kind = kinds[n % kinds.len()];
        let y = ground(&game, x, z) + 2.0;
        let vid = add_vehicle(&mut game.world, kind, [x, y, z], yaw);
        let id = join(&mut game);
        game.world.entities.of_mut::<Player>(id).team = TEAM_BOTS;
        assert!(crate::mechanics::seat(&mut game.world, id, vid, 0), "driver {n} sits in their {kind}");
        if n % 5 == 0 && n >= 6 {
            // A gunner beside some of them.
            let gunner = join(&mut game);
            game.world.entities.of_mut::<Player>(gunner).team = TEAM_BOTS;
            crate::mechanics::seat(&mut game.world, gunner, vid, 1);
            drivers.push((gunner, false));
        }
        drivers.push((id, true));
    }
    // Bots on foot, and bot tank crews on the roads.
    for n in 0..40 {
        game.add_bot(ring(n, 40, 25.0 + (n % 5) as f32 * 30.0), TEAM_BOTS, Vec::new()).expect("room for the bots");
    }
    let mut crews = 0;
    for n in 0..24 {
        if crews < 4 && game.add_crew(["Driver".into(), "Gunner".into()], ring(n * 5 + 1, 24, 60.0 + (n % 4) as f32 * 30.0), TEAM_BOTS, Vec::new()).is_some() {
            crews += 1;
        }
    }
    println!("{} walkers, {} in vehicles, 40 bots, {crews} bot tank crews, {} vehicles in the world", walkers.len(), drivers.len(), game.world.entities.count::<Vehicle>());

    // Everyone's input, tick `t`.
    let inputs = |game: &mut Game, t: u32| {
        for (n, &id) in walkers.iter().enumerate() {
            let slot = (n % 4) as u8;
            let fire = if (t as usize + n * 13).is_multiple_of(45) { BUTTON_FIRE } else { 0 };
            let crouch = if n % 5 == 1 && (t / 120).is_multiple_of(2) { BUTTON_CROUCH } else { 0 };
            let run = if n % 3 == 0 { BUTTON_RUN } else { 0 };
            let forward = if (t as usize / 90 + n) % 4 == 3 { 0 } else { 127 };
            let yaw = ((n as i32 * 700 + t as i32 * (3 + n as i32 % 5)) % 6283) as i16;
            let pitch = ((t as f32 / 40.0 + n as f32).sin() * 300.0) as i16;
            let strafe = ((t as f32 / 70.0 + n as f32).sin() * 127.0) as i8;
            game.handle(Command::Input(id, t.saturating_sub(2), vec![InputFrame { seq: t, strafe, forward, yaw, buttons: fire | crouch | run, pitch, view: t as u16, slot, collective: 0, hands: None }]));
        }
        for (n, &(id, driving)) in drivers.iter().enumerate() {
            let strafe = if driving { ((t as f32 / 50.0 + n as f32).sin() * 60.0) as i8 } else { 0 };
            let forward = if driving { if (t / 150 + n as u32) % 5 == 4 { -60 } else { 127 } } else { 0 };
            let yaw = ((n as i32 * 400 + t as i32 * 4) % 6283) as i16;
            let fire = if !driving && (t as usize + n * 7).is_multiple_of(50) { BUTTON_FIRE } else { 0 };
            game.handle(Command::Input(id, t.saturating_sub(2), vec![InputFrame { seq: t, strafe, forward, yaw, buttons: fire, pitch: 50, view: t as u16, slot: 0, collective: 0, hands: None }]));
        }
    };
    // A rocket, grenade or mortar round set off now and then over the ring round the centre.
    let mut projectile = 0u32;
    let mut launch = |game: &mut Game, t: u32| {
        if !t.is_multiple_of(16) {
            return;
        }
        projectile += 1;
        let n = projectile as usize;
        let [x, z] = ring(n * 7, 31, 60.0 + (n % 4) as f32 * 30.0);
        let y = ground(&*game, x, z) + 2.0;
        let angle = n as f32 * 2.4;
        let (kind, velocity, ttl) = match n % 3 {
            0 => (PROJECTILE_ROCKET, [angle.cos() * 60.0, 1.0, angle.sin() * 60.0], 150),
            1 => (PROJECTILE_GRENADE, [angle.cos() * 9.0, 8.0, angle.sin() * 9.0], 150),
            _ => (PROJECTILE_MORTAR, [angle.cos() * 12.0, 30.0, angle.sin() * 12.0], 400),
        };
        game.world.launch(Flying { kind, owner: walkers[n % walkers.len()], source: 0, position: [x, y, z], velocity, ttl, item: 0, back: 0, flown: 0.0, hits: None });
    };

    // Two seconds to get going, then the observer joins in the middle of it all and is recorded.
    let mut t = 0u32;
    for _ in 0..120 {
        t += 1;
        inputs(&mut game, t);
        launch(&mut game, t);
        game.step();
    }
    let observer = join(&mut game);
    {
        let y = ground(&game, centre[0], centre[1]) + sim::STANDING_Y + 0.5;
        let mut player = game.world.entities.of_mut::<Player>(observer);
        player.character.position = [centre[0] + 3.0, y, centre[1] + 3.0];
        player.team = TEAM_BOTS;
    }
    let mut watching = inboxes.pop().unwrap();
    for inbox in &mut inboxes {
        while inbox.try_recv().is_ok() {}
    }
    let mut stream = Vec::new();
    let mut received: Vec<u32> = Vec::new();
    let mut held: Vec<(u32, Scene)> = Vec::new();
    let (mut sizes, mut most) = (Vec::new(), (0usize, 0usize, 0usize, 0usize));
    let (mut entered, mut left) = (0usize, 0usize);
    for _ in 0..600 {
        t += 1;
        inputs(&mut game, t);
        launch(&mut game, t);
        // What the observer has rebuilt, two snapshots late.
        let ack = received.len().checked_sub(3).map_or(0, |at| received[at]);
        let yaw = ((t as i32 * 3) % 6283) as i16;
        game.handle(Command::Input(observer, ack, vec![InputFrame { seq: t, forward: if (t / 120).is_multiple_of(2) { 60 } else { 0 }, yaw, pitch: 0, view: t as u16, ..Default::default() }]));
        game.step();
        for inbox in &mut inboxes {
            while inbox.try_recv().is_ok() {}
        }
        while let Ok(out) = watching.try_recv() {
            let Outgoing::Datagram(bytes) = out else { continue };
            stream.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            stream.extend_from_slice(&bytes);
            sizes.push(bytes.len());
            let snapshot: Snapshot = decode(&bytes).expect("a snapshot decodes");
            let base = if snapshot.baseline == 0 { Vec::new() } else { held.iter().find(|(tick, _)| *tick == snapshot.baseline).expect("the baseline acknowledged").1.clone() };
            let scene = wire::apply(&base, &snapshot.updates, &snapshot.removed);
            if let Some((_, before)) = held.last() {
                entered += scene.iter().filter(|(id, _)| before.binary_search_by_key(id, |(held, _)| *held).is_err()).count();
                left += before.iter().filter(|(id, _)| scene.binary_search_by_key(id, |(held, _)| *held).is_err()).count();
            }
            let count = |which: fn(&Replicated) -> bool| scene.iter().filter(|(_, e)| which(e)).count();
            let soldiers = count(|e| e.kind.as_ref().is_some_and(|k| k.kind == KIND_SOLDIER) && e.orientation.is_none());
            let vehicles = count(|e| e.orientation.is_some());
            let projectiles = count(|e| e.projectile.is_some());
            most = (most.0.max(soldiers), most.1.max(vehicles), most.2.max(projectiles), most.3.max(scene.len()));
            if sizes.len() % 60 == 1 {
                println!("snapshot {} (tick {}, baseline {}): {} bytes, {} updates, {} removed; holds {} soldiers, {vehicles} vehicles, {projectiles} projectiles, {} in all", sizes.len(), snapshot.tick, snapshot.baseline, bytes.len(), snapshot.updates.len(), snapshot.removed.len(), soldiers, scene.len());
            }
            held.push((snapshot.tick, scene));
            if held.len() > 64 {
                held.remove(0);
            }
            received.push(snapshot.tick);
        }
    }
    std::fs::File::create(&out).and_then(|mut file| file.write_all(&stream)).expect("the stream is written");
    let full = sizes.iter().filter(|&&size| size >= MAX_PACKET - 40).count();
    println!(
        "{} datagrams, {} bytes: average {} bytes, largest {}, {full} within 40 bytes of MAX_PACKET; at most {} soldiers, {} vehicles, {} projectiles, {} entities held; {entered} entered and {left} left between snapshots; written to {out}",
        sizes.len(),
        stream.len(),
        sizes.iter().sum::<usize>() / sizes.len().max(1),
        sizes.iter().max().unwrap_or(&0),
        most.0,
        most.1,
        most.2,
        most.3
    );
}
