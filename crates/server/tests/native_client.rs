//! A native client (`client-core`, QUEST.md) joins a real server over WebTransport: the server binary
//! on the fixture world, on a port of its own, and the client predicting its soldier from the same
//! world's files. What the Quest client runs on, end to end, without a headset.

use client_core::client::Status;
use client_core::world::{DirSource, World};
use client_core::{Client, Endpoint, Intent, Session};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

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
        .stdout(Stdio::null())
        .spawn()
        .expect("starting the server");
    Server(child)
}

/// A dev server's endpoint, once it answers: it loads the world first.
async fn endpoint(port: u16) -> Endpoint {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        match Endpoint::local(port).await {
            Ok(endpoint) => return endpoint,
            Err(error) if Instant::now() < deadline => {
                let _ = error;
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            Err(error) => panic!("the server never answered: {error:#}"),
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_native_client_drops_in_lands_walks_and_its_prediction_agrees_with_the_server() {
    // A port of its own, away from a dev server's 8698.
    let port = 20_000 + (std::process::id() % 20_000) as u16 * 2;
    let _server = start_server(port);
    let endpoint = endpoint(port).await;
    let session = Session::connect(&endpoint, "name=Native").await.expect("a session");
    let world = World::open(Box::new(DirSource(root().join("fixtures/world")))).expect("the fixture world");

    let started = Instant::now();
    let seconds = || started.elapsed().as_secs_f64();
    let mut client = Client::new(world, session, seconds());
    let tick = Duration::from_secs_f64(1.0 / f64::from(shared::consts::TICK_RATE));
    // A new player drops in under a parachute from `SPAWN_ALTITUDE`, then lands and walks ahead for
    // a few seconds.
    let mut landed: Option<(f64, [f32; 3])> = None;
    let mut gliding = Vec::new();
    let mut walking = Vec::new();
    let mut baseline = 0;
    loop {
        let now = seconds();
        assert!(now < 60.0, "never landed: {:?}", client.predictor.state);
        if landed.is_some_and(|(at, _)| now > at + WALK) {
            break;
        }
        match client.pump(now).clone() {
            Status::Ended(reason) => panic!("the session ended: {reason}"),
            Status::Trouble(trouble) => panic!("the session is in trouble: {trouble:?}"),
            Status::Joining | Status::Playing => {}
        }
        let state = client.predictor.state;
        let on_foot = client.own.as_ref().and_then(|own| own.flags.as_ref()).is_some_and(|flags| flags.stance != shared::consts::STANCE_CHUTE);
        if landed.is_none() && on_foot && state.grounded && !state.chute {
            landed = Some((now, state.position));
        }
        // Gliding ahead the whole way down would carry it to the small fixture world's edge.
        let forward = if landed.is_some() { 1.0 } else { 0.0 };
        client.tick(Intent { forward, ..Intent::default() }, now);
        // How far each snapshot put the soldier right, once per snapshot.
        if client.replica.baseline() != baseline && client.own.is_some() {
            baseline = client.replica.baseline();
            if landed.is_some() { &mut walking } else { &mut gliding }.push(client.predictor.last_correction);
        }
        tokio::time::sleep(tick).await;
    }

    assert_eq!(client.status, Status::Playing, "welcomed");
    assert!(client.rtt.rtt.is_some(), "pongs came back");
    let (_, start) = landed.expect("landed");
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
    client.session().bye(shared::consts::BYE_LEAVING, shared::consts::WHY_NONE);
}

/// Seconds the soldier walks after landing.
const WALK: f64 = 4.0;
