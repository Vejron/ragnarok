//! The server under synthetic players (SERVER-PERFORMANCE.md#the-load-test): real WebTransport sessions from `loadtest`
//! that shoot, throw, launch and drive, against the server binary as it is built.
//!
//! None runs unless it is asked for: they play in real time. The first two take half a minute together, on any build, and are
//! for a change to the netcode, the reset or the load test itself:
//!
//! ```sh
//! cargo test -p server --test stress -- --ignored a_
//! ```
//!
//! The third is the stress test itself, fifty players for a minute, on an optimised build:
//!
//! ```sh
//! cargo test --release -p server --test stress -- --ignored --nocapture fifty
//! RAGNAROK_WORLD=worlds/umea/world.msgpack cargo test --release -p server --test stress -- --ignored --nocapture fifty
//! ```

use loadtest::server::{first_spawn, parked, spare_port};
use loadtest::{LocalServer, Mix, Plan, Report, Server, Tally};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("the repository's root")
}

/// The fixture world's `world.msgpack`, and where on it the players start, metres x and z: an open square, with no
/// wall between them and the vehicles parked round it.
fn fixture() -> (PathBuf, [f32; 2]) {
    (root().join("fixtures/world/world.msgpack"), [-14.0, 4.0])
}

/// How high the players of the short tests drop in from, metres: a few seconds under the parachute.
const LOW: f32 = 20.0;

/// How far from there they start and stay, metres: clear of the roofs round the square.
const SQUARE: f32 = 12.0;

/// A server of this build on `world`, on ports of its own by `offset`, with vehicles parked round `at` and players dropping
/// in from `height` metres up.
async fn server(world: &Path, at: [f32; 2], vehicles: usize, offset: u16, height: f32) -> LocalServer {
    let environment = [("RAGNAROK_PARK", parked(at, vehicles)), ("RAGNAROK_DROP_FROM", height.to_string())];
    LocalServer::start(Path::new(env!("CARGO_BIN_EXE_server")), &root(), world, spare_port(offset), &environment).await.expect("the server starts")
}

fn plan(server: &LocalServer, mix: Mix, seconds: f64, at: [f32; 2], spread: f32) -> Plan {
    Plan { server: Server::Development("127.0.0.1".into(), server.port), mix, seconds, ramp: 1.0, at: Some(at), spread, seed: 1 }
}

/// One player who joins for three seconds, to be told how the world stands.
async fn witness(server: &LocalServer, at: [f32; 2]) -> Tally {
    let mix = Mix { riflemen: 1, grenadiers: 0, rocketeers: 0, drivers: 0 };
    loadtest::play(&plan(server, mix, 2.0, at, 5.0)).await.remove(0)
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "plays in real time, for half a minute"]
async fn a_handful_of_synthetic_players_join_shoot_and_drive() {
    let (world, at) = fixture();
    let server = server(&world, at, 4, 1, LOW).await;
    let mix = Mix { riflemen: 2, grenadiers: 1, rocketeers: 1, drivers: 3 };
    let tallies = loadtest::play(&plan(&server, mix, 20.0, at, SQUARE)).await;
    let log = server.stop().await;
    let report = Report::of(&tallies, 20.0, 1, Some(log));
    println!("{report}");
    // How long its ticks took is not asked of an unoptimised server on a machine busy with tests.
    assert_eq!((report.joined, report.playing), (7, 7));
    assert!(report.drops.is_empty() && report.rejoins == 0, "{:?}", report.drops);
    assert_eq!(report.unrebuilt, 0);
    assert!(report.rounds > 0 && report.strikes > 0, "nobody fired");
    assert!(tallies.iter().any(|tally| tally.drove_ticks + tally.rode_ticks > 0), "nobody got into a vehicle");
    assert!(tallies.iter().all(|tally| tally.walked_m > 1.0), "someone never moved");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "plays in real time, for half a minute"]
async fn a_reset_puts_the_world_back_and_players_rejoin() {
    let (world, at) = fixture();
    let server = server(&world, at, 2, 2, LOW).await;
    // Rockets and grenades into the ground leave craters, which a joiner is told of.
    let mix = Mix { riflemen: 0, grenadiers: 2, rocketeers: 3, drivers: 0 };
    let tallies = loadtest::play(&plan(&server, mix, 14.0, at, SQUARE)).await;
    assert!(tallies.iter().any(|tally| tally.craters > 0), "no crater was dug to put back");
    let before = witness(&server, at).await;
    assert!(before.caught_up[1] > 0, "a joiner is told of the craters");
    assert!(before.first_tick > 12 * 60, "the world is a quarter of a minute old: tick {}", before.first_tick);

    // Two players are in the game when the world is reset, and stay to the end of their run.
    let through = plan(&server, Mix { riflemen: 2, grenadiers: 0, rocketeers: 0, drivers: 0 }, 12.0, at, 10.0);
    let playing = tokio::spawn(async move { loadtest::play(&through).await });
    tokio::time::sleep(Duration::from_secs(5)).await;
    server.reset().expect("the signal is sent");
    let through = playing.await.expect("the players play");
    assert_eq!(server.log().resets, 1);
    for tally in &through {
        assert_eq!((tally.joins, tally.drops.len(), tally.playing), (2, 1, true), "{}: {:?}", tally.name, tally.drops);
        assert!(tally.first_tick < 10 * 60, "their second session is in the new world: tick {}", tally.first_tick);
    }

    let after = witness(&server, at).await;
    assert_eq!(after.caught_up, [0, 0, 0], "the world is as it started");
    assert!(after.first_tick < before.first_tick, "the new world's ticks start over: {} after {}", after.first_tick, before.first_tick);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "the stress test: fifty players for a minute, on an optimised build"]
async fn fifty_players_fighting_and_driving_hold_the_tick() {
    let (world, at) = match std::env::var("RAGNAROK_WORLD") {
        Ok(world) => {
            let world = root().join(world);
            let at = first_spawn(&world).expect("the world's manifest");
            (world, at)
        }
        Err(_) => fixture(),
    };
    let mix = Mix::of(50);
    let server = server(&world, at, mix.drivers, 3, shared::consts::SPAWN_ALTITUDE).await;
    let tallies = loadtest::play(&Plan { ramp: 5.0, ..plan(&server, mix, 60.0, at, 120.0) }).await;
    let report = Report::of(&tallies, 60.0, 1, Some(server.stop().await));
    println!("{report}");
    assert!(report.shooters > 20 && report.drivers > 0, "the players did not load the server as meant");
    assert!(report.held(), "{:?}", report.failures());
}
