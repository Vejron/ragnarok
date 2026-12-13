//! A stand-in for a second player: joins a development server as a soldier and walks up and down a
//! line, so that someone on a headset or in a browser has a moving soldier to look at.
//!
//! ```sh
//! cargo run --release -p client-core --example walker -- worlds/umea 127.0.0.1:8798 300,-528
//! ```
//!
//! The arguments are the world's directory, the server's host and WebTransport port, and where to
//! start, metres x and z. It goes 3 s east and 3 s back, at a run every other lap, until it is stopped.
//! With a fourth argument, `fire`, it holds the trigger of its rifle on its way east; with `grenades`,
//! it carries grenades and throws one every second of that way; with `rockets`, it carries a Carl
//! Gustaf and launches a rocket every second of that way. Each waits until it has landed. With
//! `shoot=<x>,<z>` it stands where it started, walking back there when thrown off it, faces that
//! place and holds its rifle's trigger: someone to be shot by. With `shoot=<x>,<z> rockets` it launches its three rockets at that place, one a
//! second as it can, aimed a metre under its eye: something to shell a parked vehicle and knock
//! down whoever stands by it. With `ape` it joins as an ape (docs/APE.md) and
//! paddles up and down the line on its hands: an ape to look at. With `ride` it stands where it
//! landed and presses use every two seconds until it is in a seat of whatever is within reach (park one there with
//! `RAGNAROK_PARK`), and sits in it: a rider to look at, an ape with `ride ape`. Every ten seconds it says where it is and what its first slot holds.

use anyhow::{Context, Result};
use client_core::world::{DirSource, World};
use client_core::{Intent, Link, Server};
use shared::consts::{BUTTON_FIRE, BUTTON_RELOAD, BUTTON_RUN, BUTTON_USE, TICK_DT};
use std::f32::consts::FRAC_PI_2;
use std::time::{Duration, Instant};

/// How long it goes each way, seconds.
const LEG: f64 = 3.0;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (ape, args) = match args.as_slice() {
        [rest @ .., last] if last == "ape" => (true, rest),
        all => (false, all),
    };
    let (rides, args) = match args {
        [rest @ .., last] if last == "ride" => (true, rest),
        all => (false, all),
    };
    let (fires, throws, launches, args) = match args {
        [rest @ .., last] if last == "fire" => (true, false, false, rest),
        [rest @ .., last] if last == "grenades" => (false, true, false, rest),
        [rest @ .., last] if last == "rockets" => (false, false, true, rest),
        all => (false, false, false, all),
    };
    // Where a `shoot=` has it stand and fire at, metres x and z.
    let (target, args) = match args {
        [rest @ .., last] if last.starts_with("shoot=") => {
            let (tx, tz) = last["shoot=".len()..].split_once(',').context("the target as x,z")?;
            (Some((tx.parse::<f32>()?, tz.parse::<f32>()?)), rest)
        }
        all => (None, all),
    };
    let [dir, server, at] = args else { anyhow::bail!("usage: walker <world dir> <host:port> <x,z> [shoot=<x>,<z>] [fire|grenades|rockets] [ride] [ape]") };
    let (host, port) = server.split_once(':').context("the server as host:port")?;
    let (x, z) = at.split_once(',').context("the start as x,z")?;
    let (x, z): (f64, f64) = (x.parse()?, z.parse()?);
    let start = (x, z);
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
    let world = World::open(Box::new(DirSource(dir.into())))?;
    // A thrower's first hotbar slot holds grenades (`ITEM_GRENADE`), a launcher's a Carl Gustaf
    // (`ITEM_CARL_GUSTAF`).
    let loadout = if throws {
        "&loadout=3,2,0,0,0"
    } else if launches {
        "&loadout=12,2,0,0,0"
    } else {
        ""
    };
    let query = format!("name=Walker{}&spawn={:.0},{:.0}{loadout}", if ape { "&ape=1" } else { "" }, x * 100.0, z * 100.0);
    let mut link = Link::new(world, Server::Development(host.to_owned(), port.parse()?), &query, runtime.handle().clone(), 0.0);
    let began = Instant::now();
    let mut ticks = 0u64;
    let mut said = String::new();
    // The rounds and the blasts and strikes it has been told of since it last said so, and when
    // that was, seconds. The ends of the rounds it holds are not among the strikes: those are struck
    // where a frame loop flies them to (`Rounds::fly`), which this loop never does.
    let (mut rounds, mut shots, mut told) = (0, 0, 0.0);
    loop {
        let now = began.elapsed().as_secs_f64();
        let standing = format!("{:?}", link.pump(now));
        // A soldier comes into the game under a parachute, and uses nothing until they have landed.
        let landed = link.client.predictor.state.grounded;
        let standing = if landed { format!("{standing}, on the ground") } else { standing };
        if standing != said {
            println!("{standing}");
            said = standing;
        }
        // What is fired round it is taken as a frame loop would take it, and counted, so that a
        // run shows whether the server tells of the shooting.
        rounds += link.client.rounds.drain(..).count();
        shots += link.client.shots.drain(..).count();
        if now - told >= 10.0 {
            let [x, y, z] = link.client.predictor.state.position;
            println!("at {x:.0}, {y:.0}, {z:.0}: {rounds} rounds and {shots} strikes and blasts heard of in 10 s");
            if let Some(seated) = link.client.own.as_ref().and_then(|own| own.seated.as_ref()) {
                println!("  in seat {} of vehicle {}", seated.seat, seated.vehicle);
            }
            if let Some(hotbar) = link.client.own.as_ref().and_then(|own| own.hotbar.as_ref()) {
                let slot = hotbar.slots[0];
                println!("  first slot: item {}, {} of it, {} rounds in it", slot.item, slot.count, slot.ammo);
            }
            // What has a chassis within sight, nearest first: somewhere to send a player who is to ride.
            if link.client.clock.synced() {
                let tick = link.client.clock.tick_at(now) - link.client.clock.interp_delay();
                link.client.entities.store.sample(tick);
                let mut hulls: Vec<(f64, u8, [f64; 3])> = client_core::others::shown(&link.client.entities.store, link.client.local_id)
                    .iter()
                    .filter(|shown| shown.entity.orientation.is_some())
                    .map(|shown| ((shown.position[0] - f64::from(x)).hypot(shown.position[2] - f64::from(z)), shown.kind, shown.position))
                    .collect();
                hulls.sort_by(|a, b| a.0.total_cmp(&b.0));
                for (far, kind, [x, vy, z]) in hulls.iter().take(14) {
                    println!("  a vehicle of kind {kind} at {x:.1}, {vy:.1}, {z:.1}, {far:.0} m off");
                }
            }
            (rounds, shots, told) = (0, 0, now);
        }
        // As many ticks as the time gone asks for, each walking the way this part of the lap goes.
        while (ticks as f64) * f64::from(TICK_DT) < now {
            let lap = (now / LEG) as u64;
            // A yaw of 0 faces -z and grows to the left: east is a quarter turn to the right.
            let yaw = if lap.is_multiple_of(2) { -FRAC_PI_2 } else { FRAC_PI_2 };
            // A rifle's trigger is held; a grenade is thrown and a rocket launched by a press, in the
            // first half of each second.
            let pressed = fires || ((throws || launches) && now.fract() < 0.5);
            let buttons = if lap % 4 >= 2 { BUTTON_RUN } else { 0 } | if pressed && landed && lap.is_multiple_of(2) { BUTTON_FIRE } else { 0 };
            // A grenade is thrown upwards of level, to land well ahead.
            let walking = Intent { forward: 1.0, yaw, pitch: if throws { 0.4 } else { 0.0 }, buttons, ..Intent::default() };
            // An ape goes the same way by a steady paddling of both hands, a stroke every 36 ticks:
            // down to the ground ahead, back along it, and up and forward again through the air.
            let walking = if ape {
                let angle = (ticks % 36) as f32 / 36.0 * std::f32::consts::TAU;
                let (y, z) = (-0.53 - 0.12 * angle.sin(), -0.25 - 0.27 * angle.cos());
                let (sin, cos) = yaw.sin_cos();
                let hand = |x: f32| [x * cos + z * sin, y, -x * sin + z * cos];
                Intent { yaw, reach: Some([hand(-0.3), hand(0.3)]), ..Intent::default() }
            } else {
                walking
            };
            // A rider presses use for a tick every two seconds once down, until it sits, and then
            // sits still.
            let seated = link.client.own.as_ref().is_some_and(|own| own.seated.is_some());
            if rides {
                let buttons = if landed && !seated && ticks.is_multiple_of(120) { BUTTON_USE } else { 0 };
                link.tick(Intent { buttons, ..Intent::default() }, now);
                ticks += 1;
                continue;
            }
            let intent = match target {
                Some((tx, tz)) => {
                    let [x, _, z] = link.client.predictor.state.position;
                    // Thrown off its place, it walks back to it.
                    let (back_x, back_z) = (start.0 as f32 - x, start.1 as f32 - z);
                    if back_x.hypot(back_z) > 1.5 {
                        link.tick(Intent { forward: 1.0, yaw: (-back_x).atan2(-back_z), ..Intent::default() }, now);
                        ticks += 1;
                        continue;
                    }
                    let pitch = if launches { -(1.0 / (x - tx).hypot(z - tz).max(1.0)).atan() } else { 0.0 };
                    // A launcher fires in the first half of each second and reloads in the second.
                    let buttons = match (landed, launches, now.fract() < 0.5) {
                        (false, ..) => 0,
                        (true, false, _) | (true, true, true) => BUTTON_FIRE,
                        (true, true, false) => BUTTON_RELOAD,
                    };
                    Intent { forward: 0.0, yaw: (x - tx).atan2(z - tz), pitch, buttons, ..Intent::default() }
                }
                None => walking,
            };
            link.tick(intent, now);
            ticks += 1;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
}
