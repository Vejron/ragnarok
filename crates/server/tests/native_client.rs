//! A native client (`client-core`, QUEST.md) joins a real server over WebTransport: the server binary
//! on the fixture world, on a port of its own, and the client predicting its soldier from the same
//! world's files. What the Quest client runs on, end to end, without a headset.

use client_core::client::Status;
use client_core::files;
use client_core::world::{DirSource, World};
use client_core::{Endpoint, Intent, Link, Server as Joined, Standing};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use tokio::runtime::Handle;

/// The workspace root, where the server looks for its files.
fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The server, stopped when the test ends however it ends.
struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start_server(port: u16) -> Server {
    let child = Command::new(env!("CARGO_BIN_EXE_server"))
        .current_dir(root())
        .env("RAGNAROK_WORLD", "fixtures/world/world.msgpack")
        .env("RAGNAROK_PORT", port.to_string())
        .env("RUST_LOG", "warn")
        // A few seconds under the parachute, not the whole way down.
        .env("RAGNAROK_DROP_FROM", "20")
        .stdout(Stdio::null())
        .spawn()
        .expect("starting the server");
    Server(child)
}

/// Waits for a dev server to answer: it loads the world first.
async fn listening(port: u16) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while let Err(error) = Endpoint::local(port).await {
        assert!(Instant::now() < deadline, "the server never answered: {error:#}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_native_client_drops_in_lands_walks_and_its_prediction_agrees_with_the_server() {
    let port = port(0);
    let _server = start_server(port);
    listening(port).await;
    // It asks for a spawn on the street along x = 0, which runs the way it then walks. Left to the
    // server, the spawn is any of the world's, and from one on a street along z = 0 the walk ahead
    // ends at the block's wall, 7 m on.
    let world = World::open(Box::new(DirSource(root().join("fixtures/world")))).expect("the fixture world");

    let started = Instant::now();
    let seconds = || started.elapsed().as_secs_f64();
    let mut link = Link::new(world, Joined::Development("127.0.0.1".into(), port), "name=Native&spawn=0,2000", Handle::current(), seconds());
    let tick = Duration::from_secs_f64(1.0 / f64::from(shared::consts::TICK_RATE));
    // A new player drops in under a parachute, then lands and walks ahead for
    // a few seconds.
    let mut landed: Option<(f64, [f32; 3])> = None;
    let mut gliding = Vec::new();
    let mut walking = Vec::new();
    let mut baseline = 0;
    loop {
        let now = seconds();
        assert!(now < 60.0, "never landed: {:?}", link.client.predictor.state);
        if landed.is_some_and(|(at, _)| now > at + WALK) {
            break;
        }
        match link.pump(now).clone() {
            Standing::Stopped(reason) => panic!("the link stopped: {reason}"),
            Standing::Reconnecting(reason) => panic!("the session was lost: {reason}"),
            Standing::Connecting | Standing::Playing => {}
        }
        let client = &mut link.client;
        let state = client.predictor.state;
        let on_foot = client.own.as_ref().and_then(|own| own.flags.as_ref()).is_some_and(|flags| flags.stance != shared::consts::STANCE_CHUTE);
        if landed.is_none() && on_foot && state.grounded && !state.chute {
            landed = Some((now, state.position));
        }
        // Gliding ahead the whole way down would carry it to the small fixture world's edge.
        let forward = if landed.is_some() { 1.0 } else { 0.0 };
        client.tick(Intent { forward, ..Intent::default() }, now);
        // How far each snapshot put the soldier right, once per snapshot.
        if client.entities.replica.baseline() != baseline && client.own.is_some() {
            baseline = client.entities.replica.baseline();
            if landed.is_some() { &mut walking } else { &mut gliding }.push(client.predictor.last_correction);
        }
        tokio::time::sleep(tick).await;
    }

    let client = &mut link.client;
    assert_eq!(client.status, Status::Playing, "welcomed");
    assert!(client.rtt.rtt.is_some(), "pongs came back");
    let (_, start) = landed.expect("landed");
    assert!(start[0].abs() < 2.0 && (start[2] - 20.0).abs() < 2.0, "landed at {start:?}, not at the spawn it asked for");
    let end = client.predictor.state.position;
    let walked = (end[0] - start[0]).hypot(end[2] - start[2]);
    let median = |corrections: &mut Vec<f32>| {
        corrections.sort_by(f32::total_cmp);
        corrections[corrections.len() / 2]
    };
    let (glide, walk) = (median(&mut gliding), median(&mut walking));
    eprintln!("walked {walked} m in {WALK} s; median correction {glide} m over {} snapshots gliding, {walk} m over {} walking", gliding.len(), walking.len());
    assert!(walked > WALK as f32 * 2.0 && walked < WALK as f32 * 10.0, "walked {walked} m in {WALK} s");
    // The server agrees with where the soldier was predicted: corrections are the odd centimetre.
    assert!(glide < 0.05, "median correction {glide} m gliding");
    assert!(walk < 0.05, "median correction {walk} m walking");
    assert!(client.predictor.pending() < 30, "{} inputs unacknowledged", client.predictor.pending());
    link.quit();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_native_client_whose_session_drops_connects_again_and_is_welcomed_afresh() {
    let port = port(4);
    let _server = start_server(port);
    listening(port).await;
    let world = World::open(Box::new(DirSource(root().join("fixtures/world")))).expect("the fixture world");

    let started = Instant::now();
    let seconds = || started.elapsed().as_secs_f64();
    let mut link = Link::new(world, Joined::Development("127.0.0.1".into(), port), "name=Dropped", Handle::current(), seconds());
    let tick = Duration::from_secs_f64(1.0 / f64::from(shared::consts::TICK_RATE));
    // The session is closed under the client a second into the game, as a network that went away
    // would close it.
    let mut playing_since = None;
    let mut dropped = false;
    let mut reconnecting = false;
    let mut first = None;
    loop {
        let now = seconds();
        assert!(now < 30.0, "never back in the game: {:?}, {} sessions", link.standing(), link.sessions);
        match link.pump(now).clone() {
            Standing::Stopped(reason) => panic!("the link stopped: {reason}"),
            Standing::Reconnecting(_) => reconnecting = true,
            Standing::Connecting => {}
            Standing::Playing => {
                let since = *playing_since.get_or_insert(now);
                if !dropped && now > since + 1.0 && link.client.own.is_some() {
                    first = link.client.local_id;
                    link.client.session().expect("a session").close();
                    dropped = true;
                }
            }
        }
        // Back in, and the new session's snapshots are rebuilt.
        if link.sessions == 2 && link.client.own.is_some() {
            break;
        }
        link.tick(Intent::default(), now);
        tokio::time::sleep(tick).await;
    }
    assert!(reconnecting, "it said it was reconnecting meanwhile");
    assert!(link.client.local_id.is_some() && link.client.local_id != first, "the new session is a new player: {:?} after {first:?}", link.client.local_id);
    link.quit();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_native_client_that_rejoins_with_another_name_and_colour_is_a_new_player_wearing_them() {
    let port = port(16);
    let _server = start_server(port);
    listening(port).await;
    let world = World::open(Box::new(DirSource(root().join("fixtures/world")))).expect("the fixture world");

    let started = Instant::now();
    let seconds = || started.elapsed().as_secs_f64();
    let mut link = Link::new(world, Joined::Development("127.0.0.1".into(), port), "name=Before&ape=1", Handle::current(), seconds());
    let tick = Duration::from_secs_f64(1.0 / f64::from(shared::consts::TICK_RATE));
    // A second into the game the player chooses another name and colour, as the headset's menu
    // has them do, and joins again as them.
    let mut first = None;
    let mut asked = false;
    loop {
        let now = seconds();
        assert!(now < 30.0, "never back in the game: {:?}, {} sessions", link.standing(), link.sessions);
        if let Standing::Stopped(reason) = link.pump(now) {
            panic!("the link stopped: {reason}");
        }
        if !asked && link.standing() == &Standing::Playing && link.client.own.is_some() && now > 1.0 {
            first = link.client.local_id;
            link.rejoin("name=After&color=3&ape=1", now);
            asked = true;
            assert_eq!(link.standing(), &Standing::Connecting, "it says it is connecting, not reconnecting after trouble");
        }
        if asked && link.client.local_id.is_some_and(|id| Some(id) != first) && link.client.own.is_some() {
            break;
        }
        link.tick(Intent::default(), now);
        tokio::time::sleep(tick).await;
    }
    assert_eq!(link.query(), "name=After&color=3&ape=1");
    // The new session's profiles name the new player as they chose, and the old player is gone.
    let me = link.client.local_id.expect("an id");
    let deadline = seconds() + 5.0;
    let profile = loop {
        let now = seconds();
        link.pump(now);
        let profiles = link.client.events.iter().filter_map(|event| if let client_core::messages::ServerMessage::Profiles(profiles) = event { Some(profiles) } else { None });
        let mut players = profiles.flat_map(|profiles| profiles.players.iter());
        if let Some(entry) = players.find(|entry| entry.id == me) {
            break entry.clone();
        }
        assert!(now < deadline, "no profile for the new player");
        tokio::time::sleep(tick).await;
    };
    assert_eq!((profile.name.as_str(), profile.color), ("After", 3));
    link.quit();
}

/// Both of an ape's hands at `tick` of a steady paddling, a stroke every 36 ticks: down to the ground
/// ahead, back along it, and up and forward again through the air. Metres from the middle of its capsule.
fn stroke(tick: u32) -> [[f32; 3]; 2] {
    let angle = (tick % 36) as f32 / 36.0 * std::f32::consts::TAU;
    let (y, z) = (-0.53 - 0.12 * angle.sin(), -0.25 - 0.27 * angle.cos());
    [[-0.3, y, z], [0.3, y, z]]
}

#[tokio::test(flavor = "multi_thread")]
async fn a_native_client_that_joins_as_an_ape_lands_paddles_on_its_hands_and_its_prediction_agrees_with_the_server() {
    let port = port(8);
    let _server = start_server(port);
    listening(port).await;
    let world = World::open(Box::new(DirSource(root().join("fixtures/world")))).expect("the fixture world");
    let started = Instant::now();
    let seconds = || started.elapsed().as_secs_f64();
    let mut link = Link::new(world, Joined::Development("127.0.0.1".into(), port), "name=Ape&ape=1&spawn=0,2000", Handle::current(), seconds());
    let tick = Duration::from_secs_f64(1.0 / f64::from(shared::consts::TICK_RATE));
    // It drops in under its canopy, lands and is told it is on its hands, then paddles
    // ahead (-z, along the street) for a few seconds.
    let mut ape: Option<(f64, [f32; 3])> = None;
    let mut paddling = Vec::new();
    let mut baseline = 0;
    let mut strokes = 0;
    loop {
        let now = seconds();
        assert!(now < 60.0, "never an ape: {:?}", link.client.predictor.state);
        if ape.is_some_and(|(at, _)| now > at + WALK) {
            break;
        }
        match link.pump(now).clone() {
            Standing::Stopped(reason) => panic!("the link stopped: {reason}"),
            Standing::Reconnecting(reason) => panic!("the session was lost: {reason}"),
            Standing::Connecting | Standing::Playing => {}
        }
        let client = &mut link.client;
        let state = client.predictor.state;
        if ape.is_none() && state.ape.is_some() {
            assert_eq!(client.own.as_ref().and_then(|own| own.kind.as_ref()).map(|kind| kind.kind), Some(shared::consts::KIND_APE));
            ape = Some((now, state.position));
        }
        if ape.is_some() {
            strokes += 1;
        }
        client.tick(Intent { reach: Some(stroke(strokes)), ..Intent::default() }, now);
        if client.entities.replica.baseline() != baseline && client.own.is_some() {
            baseline = client.entities.replica.baseline();
            if ape.is_some() {
                paddling.push(client.predictor.last_correction);
            }
        }
        tokio::time::sleep(tick).await;
    }

    let client = &mut link.client;
    let (_, start) = ape.expect("an ape");
    let end = client.predictor.state.position;
    let ahead = start[2] - end[2];
    paddling.sort_by(f32::total_cmp);
    let (median, worst) = (paddling[paddling.len() / 2], paddling[paddling.len() - 1]);
    eprintln!("paddled {ahead} m in {WALK} s; correction median {median} m, worst {worst} m, over {} snapshots", paddling.len());
    assert!(ahead > 1.5, "paddled {ahead} m ahead in {WALK} s");
    assert!((end[0] - start[0]).abs() < 0.5, "straight: {start:?} to {end:?}");
    // The server agrees with where the ape was predicted: corrections are the odd centimetre.
    assert!(median < 0.05, "median correction {median} m");
    assert!(client.predictor.pending() < 30, "{} inputs unacknowledged", client.predictor.pending());
    link.quit();
}

/// A port for a test's server, `offset` apart for each test (a server takes the next port up too),
/// away from a dev server's 8698.
#[tokio::test(flavor = "multi_thread")]
async fn a_native_client_fetches_the_world_from_the_server_and_again_only_what_changed() {
    let port = port(12);
    let mut server = Some(start_server(port));
    listening(port).await;
    let base = Joined::Development("127.0.0.1".into(), port).files_base();
    let into = root().join(format!("target/native-client-files-{port}"));
    let _ = std::fs::remove_dir_all(&into);
    let sync = |base: String, into: PathBuf| tokio::task::spawn_blocking(move || files::sync(&base, &into, |_| {}).expect("the sync"));

    // The first sync fetches everything, and the world it makes is the one the server runs.
    let first = sync(base.clone(), into.clone()).await.unwrap();
    assert!(first.files > 0 && first.fetched == first.files, "{first:?}");
    let fixture = std::fs::read(root().join("fixtures/world/world.msgpack")).unwrap();
    let world = World::open(Box::new(DirSource(files::world_dir(&into)))).expect("the fetched world");
    assert_eq!(world.hash, shared::world::world_hash(&fixture));
    assert!(files::kept_at(&into, "models/player.glb").is_file(), "the models beside it");

    // Again, nothing is fetched; with a tile spoilt, that tile alone.
    let again = sync(base.clone(), into.clone()).await.unwrap();
    assert_eq!(again.fetched, 0, "{again:?}");
    let tile = files::kept_at(&into, &world.manifest.tiles[0].path());
    std::fs::write(&tile, b"spoilt").unwrap();
    let mended = sync(base.clone(), into.clone()).await.unwrap();
    assert_eq!(mended.fetched, 1, "{mended:?}");

    // With the server gone, the mirror is played as it is.
    drop(server.take());
    let offline = sync(base, into.clone()).await.unwrap();
    assert!(offline.offline, "{offline:?}");
    let _ = std::fs::remove_dir_all(&into);
}

fn port(offset: u16) -> u16 {
    20_000 + (std::process::id() % 9_000) as u16 * 2 + offset
}

/// Seconds the soldier walks after landing.
const WALK: f64 = 4.0;
