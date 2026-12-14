//! Fills a game server with synthetic players and says how it held up (SERVER-PERFORMANCE.md#the-load-test).
//!
//! ```sh
//! cargo build --release -p server -p loadtest
//! target/release/loadtest --spawn worlds/umea                  # its own server, stopped afterwards
//! target/release/loadtest --server 127.0.0.1:8698 --reset-after # a development server already running
//! target/release/loadtest --server example.org --production     # a live one
//! ```
//!
//! It ends with 0 when the server held and 1 when it did not.

use anyhow::{Context, Result};
use clap::Parser;
use loadtest::server::{first_spawn, manifest_path, parked, server_beside_this, spare_port};
use loadtest::{LocalServer, Mix, Plan, Report, Server, Tally};
use std::path::PathBuf;

#[derive(Parser)]
#[command(about = "Fills a game server with synthetic players and says how it held up")]
struct Args {
    /// Start a server of its own on this world (its directory, or its world.msgpack), with vehicles
    /// parked round the players, and stop it afterwards.
    #[arg(long, conflicts_with = "server")]
    spawn: Option<PathBuf>,
    /// A server already running: host:port of a development server, or with --production a live
    /// server's host name.
    #[arg(long)]
    server: Option<String>,
    /// --server names a live server, with a real certificate.
    #[arg(long, requires = "server")]
    production: bool,
    /// How many players. The room holds 64.
    #[arg(long, default_value_t = 50)]
    players: usize,
    /// How long they play once all have been asked in, seconds.
    #[arg(long, default_value_t = 120.0)]
    seconds: f64,
    /// Over how long they are asked in, seconds.
    #[arg(long, default_value_t = 5.0)]
    ramp: f64,
    /// The middle of where they start, metres: x,z. A started server's first spawn point when left
    /// out; with --server, wherever that server puts them.
    #[arg(long, value_parser = pair, allow_hyphen_values = true)]
    at: Option<[f32; 2]>,
    /// How far from the middle they start and stay, metres.
    #[arg(long, default_value_t = 120.0)]
    spread: f32,
    /// The players by role, in place of the usual shares of --players:
    /// riflemen,grenadiers,rocketeers,drivers.
    #[arg(long, value_parser = mix)]
    mix: Option<Mix>,
    /// The seed of the players' chance.
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Cars on each kilometre of lane in a started server (RAGNAROK_TRAFFIC).
    #[arg(long, requires = "spawn")]
    traffic: Option<f32>,
    /// Bots in a started server (RAGNAROK_BOTS).
    #[arg(long, requires = "spawn")]
    bots: Option<usize>,
    /// Afterwards, have the server, which must be on this machine, put its world back as it started:
    /// runs scripts/reset-world.sh, so from the repository's root.
    #[arg(long, requires = "server", conflicts_with = "production")]
    reset_after: bool,
    /// Say what each player did, before the report.
    #[arg(long)]
    each: bool,
    /// Print the report as JSON.
    #[arg(long)]
    json: bool,
}

fn pair(text: &str) -> Result<[f32; 2], String> {
    let (x, z) = text.split_once(',').ok_or("x,z")?;
    Ok([x.trim().parse().map_err(|_| "x,z in metres")?, z.trim().parse().map_err(|_| "x,z in metres")?])
}

fn mix(text: &str) -> Result<Mix, String> {
    let counts: Vec<usize> = text.split(',').map(|count| count.trim().parse()).collect::<Result<_, _>>().map_err(|_| "four counts")?;
    let [riflemen, grenadiers, rocketeers, drivers] = counts[..] else { return Err("riflemen,grenadiers,rocketeers,drivers".into()) };
    Ok(Mix { riflemen, grenadiers, rocketeers, drivers })
}

/// Says what each player did, when asked to.
fn told(tallies: &[Tally], each: bool) {
    for tally in tallies.iter().filter(|_| each) {
        eprintln!("{}: {} rounds, {} strikes, {} kills, {} deaths, walked {:.0} m, drove {:.0} m in {:.0} s; last {}", tally.name, tally.rounds, tally.strikes, tally.kills, tally.deaths, tally.walked_m, tally.drove_m, tally.drove_ticks as f64 / 60.0, tally.last);
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    let mix = args.mix.unwrap_or_else(|| Mix::of(args.players));
    anyhow::ensure!(mix.players() <= shared::consts::MAX_PLAYERS, "the room holds {} players", shared::consts::MAX_PLAYERS);
    let mut plan = Plan { server: Server::Development("127.0.0.1".into(), 0), mix, seconds: args.seconds, ramp: args.ramp, at: args.at, spread: args.spread, seed: args.seed };
    let report = if let Some(world) = &args.spawn {
        let world = manifest_path(world).canonicalize()?;
        let at = match args.at {
            Some(at) => at,
            None => first_spawn(&world)?,
        };
        let port = spare_port(0);
        let mut environment = vec![("RAGNAROK_PARK", parked(at, mix.drivers.max(4)))];
        environment.extend(args.traffic.map(|per_km| ("RAGNAROK_TRAFFIC", per_km.to_string())));
        environment.extend(args.bots.map(|bots| ("RAGNAROK_BOTS", bots.to_string())));
        eprintln!("starting a server on {} (port {port}), players round {:.0}, {:.0}", world.display(), at[0], at[1]);
        let server = LocalServer::start(&server_beside_this()?, &std::env::current_dir()?, &world, port, &environment).await?;
        plan.server = Server::Development("127.0.0.1".into(), port);
        plan.at = Some(at);
        eprintln!("{} players for {:.0} s…", mix.players(), plan.seconds);
        let tallies = loadtest::play(&plan).await;
        told(&tallies, args.each);
        Report::of(&tallies, plan.seconds, plan.seed, Some(server.stop().await))
    } else {
        let server = args.server.as_deref().context("--spawn <world> or --server <host:port>")?;
        plan.server = if args.production {
            Server::Production(server.to_owned())
        } else {
            let (host, port) = server.split_once(':').context("--server as host:port")?;
            Server::Development(host.to_owned(), port.parse().context("the server's port")?)
        };
        eprintln!("{} players for {:.0} s on {server}…", mix.players(), plan.seconds);
        let tallies = loadtest::play(&plan).await;
        told(&tallies, args.each);
        let report = Report::of(&tallies, plan.seconds, plan.seed, None);
        if let (true, Server::Development(_, port)) = (args.reset_after, &plan.server) {
            // The script signals only the game server listening on that port.
            let status = std::process::Command::new("scripts/reset-world.sh").env("RAGNAROK_PORT", port.to_string()).status().context("running scripts/reset-world.sh from the repository's root")?;
            anyhow::ensure!(status.success(), "the world was not reset");
        }
        report
    };
    if args.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!("{report}");
    }
    std::process::exit(i32::from(!report.held()));
}
