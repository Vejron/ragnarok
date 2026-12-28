mod accounts;
mod battle;
mod entities;
mod events;
mod files;
mod game;
mod jitter;
mod mechanics;
mod navigation;
mod netem;
mod placements;
mod profile;
mod replication;
mod rng;
mod scenario;
mod session;
mod tls;

use anyhow::{Context, Result};
use certon::{AcmeIssuer, FileStorage, Http01Solver, acme_issuer::CertIssuer};
use salvo::prelude::*;
use shared::world::{Manifest, Tile, WORLD_VERSION, WorldFile, plain_world_name, world_hash};
use std::{path::Path, sync::Arc};
use tokio::sync::mpsc;

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// Which `world.msgpack` to load: `RAGNAROK_WORLD`, else the world the map editor activated
/// (`worlds/active.json`), else the generated `client/public` one.
fn world_path() -> String {
    if let Some(path) = env("RAGNAROK_WORLD") {
        return path;
    }
    let active = std::fs::read_to_string("worlds/active.json")
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|value| value["name"].as_str().map(String::from))
        .filter(|name| plain_world_name(name));
    if let Some(name) = active {
        let path = format!("worlds/{name}/world.msgpack");
        if Path::new(&path).exists() {
            return path;
        }
        tracing::warn!(%name, "the active world has not been generated; using the default");
    }
    "client/public/world.msgpack".into()
}

/// Reads the manifest and every tile next to it, merged into the world the server simulates. The
/// returned hash is the manifest's, which vouches for each tile through the hashes listed in it.
fn load_world() -> Result<(WorldFile, u32)> {
    read_world(Path::new(&world_path()))
}

fn read_world(path: &Path) -> Result<(WorldFile, u32)> {
    let shown = path.display();
    let bytes = std::fs::read(path)
        .with_context(|| format!("reading {shown}; generate it with `cargo run -p osm-import`"))?;
    let manifest = Manifest::decode(&bytes).with_context(|| format!("decoding {shown}"))?;
    anyhow::ensure!(manifest.version == WORLD_VERSION, "{shown} is world version {}, expected {WORLD_VERSION}", manifest.version);
    let dir = path.parent().unwrap_or(Path::new("."));
    let mut tiles = Vec::with_capacity(manifest.tiles.len());
    for entry in &manifest.tiles {
        let file = dir.join(entry.path());
        let tile_bytes = std::fs::read(&file).with_context(|| format!("reading {}", file.display()))?;
        anyhow::ensure!(world_hash(&tile_bytes) == entry.hash, "{} does not match the manifest; regenerate the world", file.display());
        tiles.push((entry.col, entry.row, Tile::decode(&tile_bytes).with_context(|| format!("decoding {}", file.display()))?));
    }
    let mut world = WorldFile::assemble(&manifest, tiles);
    placements::apply(&mut world, &dir.join("area.json"))?;
    let course = dir.join(shared::golf::COURSE_FILE);
    if let Ok(text) = std::fs::read_to_string(&course) {
        let golf: shared::golf::Course = serde_json::from_str(&text).with_context(|| format!("reading {}", course.display()))?;
        tracing::info!(holes = golf.holes.len(), surfaces = golf.surfaces.len(), "golf course loaded");
        world.golf = Some(golf);
    }
    tracing::info!(path = %shown, tiles = manifest.tiles.len(), buildings = world.buildings.len(), roads = world.roads.len(), "world loaded");
    Ok((world, world_hash(&bytes)))
}

/// `RAGNAROK_BOTS=n` adds `n` bots on top of any placed ones, for trying them out: each on the bot
/// team at one of the world's spawn points just past the few players start at, on a made-up loop.
fn add_test_bots(game: &mut game::Game) {
    let Some(count) = env("RAGNAROK_BOTS").and_then(|n| n.parse::<usize>().ok()) else { return };
    let spawns = game.world.map.spawns.clone();
    for n in 0..count {
        let at = spawns.get((n + 6) % spawns.len().max(1)).copied().unwrap_or([0, 0]);
        if game.add_bot(at.map(shared::quant::from_cm), game::TEAM_BOTS, Vec::new()).is_none() {
            tracing::warn!(added = n, "MAX_BOTS reached, no more test bots");
            break;
        }
    }
}

/// `RAGNAROK_TANKS=n` adds `n` tank crews on the bot team, for trying them out: each tank at one of
/// the world's spawn points, from the last back, where one fits, driving along the nearest road.
fn add_test_tanks(game: &mut game::Game) {
    let Some(count) = env("RAGNAROK_TANKS").and_then(|n| n.parse::<usize>().ok()) else { return };
    let spawns = game.world.map.spawns.clone();
    let mut added = 0;
    for at in spawns.iter().rev() {
        if added == count {
            break;
        }
        let names = [format!("Tank {} driver", added + 1), format!("Tank {} gunner", added + 1)];
        if game.add_crew(names, at.map(shared::quant::from_cm), game::TEAM_BOTS, Vec::new()).is_some() {
            added += 1;
        }
    }
    if added < count {
        tracing::warn!(added, wanted = count, "room for fewer test tanks than asked for");
    }
}

/// `RAGNAROK_PARK=kind:x,z` parks a vehicle of that `KIND_*` at `x`, `z` (metres), facing -z, for
/// trying one out where a client is to start; several are parted by `;`.
fn park_test_vehicles(game: &mut game::Game) {
    let Some(asked) = env("RAGNAROK_PARK") else { return };
    for spot in asked.split(';') {
        let parsed = spot.split_once(':').and_then(|(kind, at)| Some((kind.trim().parse::<u8>().ok()?, at.split_once(',')?))).and_then(|(kind, (x, z))| Some((kind, [x.trim().parse::<f32>().ok()?, z.trim().parse::<f32>().ok()?])));
        match parsed {
            Some((kind, at)) if shared::vehicles::vehicle_def(kind).kind == kind => match mechanics::park(&mut game.world, kind, at, 0.0) {
                Some(id) => tracing::info!(id, kind, ?at, "parked a test vehicle"),
                None => tracing::warn!(kind, ?at, "no room to park a test vehicle there"),
            },
            _ => tracing::warn!(spot, "RAGNAROK_PARK wants kind:x,z with a vehicle's kind"),
        }
    }
}

/// The game as it starts: the world read from its files, with its scenario, traffic, emergency
/// services and whatever the environment adds for trying things out, its first entity `first_id`.
/// The server builds it when it starts, and again for every reset of the world (`game::run`).
fn build_game(first_id: u32, stats_writer: Option<mpsc::UnboundedSender<accounts::Save>>) -> Result<game::Game> {
    let (world, hash) = load_world()?;
    let mut game = game::Game::starting_at(world, hash, first_id)?;
    game.build = served_build();
    let scenario_path = Path::new(&world_path()).with_file_name("scenario.json");
    game.scenario = scenario::load(&scenario_path, &game.world.map)?;
    // `RAGNAROK_TRAFFIC=n` puts `n` cars on each kilometre of driven lane whatever the scenario says, for trying it out.
    game.world.traffic = env("RAGNAROK_TRAFFIC").and_then(|n| n.parse().ok()).unwrap_or_else(|| game.scenario.as_ref().map_or(0.0, scenario::Scenario::traffic));
    if game.world.traffic > 0.0 {
        tracing::info!(per_km = game.world.traffic, "traffic");
    }
    // `RAGNAROK_DROP_FROM=n` has people drop in from `n` metres up, for getting to the ground sooner while trying things out.
    if let Some(metres) = env("RAGNAROK_DROP_FROM").and_then(|n| n.parse().ok()) {
        game.world.drop_from = metres;
    }
    // `RAGNAROK_EMERGENCY=n` gives the world police and ambulances with `n` police cars on patrol, whatever the scenario says,
    // and `RAGNAROK_EMERGENCY=0` neither, for a world with nobody in it but the players.
    let (patrols, police, ambulance) = env("RAGNAROK_EMERGENCY").and_then(|n| n.parse::<usize>().ok()).map(|n| (n, n > 0, n > 0)).unwrap_or_else(|| game.scenario.as_ref().map_or((0, false, false), scenario::Scenario::emergency));
    (game.world.fleet.patrols, game.world.fleet.police, game.world.fleet.ambulance) = (patrols, police, ambulance);
    if game.world.fleet.on() {
        tracing::info!(patrols, police, ambulance, "emergency services");
    }
    if let Some(home) = game.scenario.as_ref().and_then(scenario::Scenario::backpack) {
        tracing::info!(?home, "backpack mode");
        game.world.backpack = Some(mechanics::BackpackState::new(home));
    }
    if let Some(jobs) = game.scenario.as_ref().and_then(scenario::Scenario::deliveries) {
        let state = mechanics::DeliveryState::from_map(&game.world.map, jobs as usize).map_err(|error| anyhow::anyhow!("{}: {error}", scenario_path.display()))?;
        tracing::info!(shops = state.shops.len(), houses = state.houses.len(), jobs, "delivery mode");
        game.world.deliveries = Some(state);
    }
    if let Some(day) = game.scenario.as_ref().map(scenario::Scenario::day) {
        game.world.day = day;
    }
    if let Some((battle, army)) = game.scenario.as_mut().and_then(scenario::Scenario::take_battle) {
        tracing::info!(points = battle.points.len(), ?army, minutes = battle.left / shared::consts::TICK_RATE / 60, "battle");
        game.start_battle(battle, army);
    }
    add_test_bots(&mut game);
    add_test_tanks(&mut game);
    park_test_vehicles(&mut game);
    game.stats_writer = stats_writer;
    Ok(game)
}

/// Has `SIGUSR1` put the world back as it was when the server started (SERVER-PERFORMANCE.md#the-load-test): only someone
/// on the server's own machine can send it, so it needs no password and no route of its own.
/// `scripts/reset-world.sh` sends it.
fn reset_on_signal(commands: mpsc::Sender<game::Command>) -> Result<()> {
    let mut asked = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::user_defined1()).context("listening for SIGUSR1")?;
    tokio::spawn(async move {
        while asked.recv().await.is_some() {
            tracing::info!("asked to reset the world");
            if commands.send(game::Command::Reset).await.is_err() {
                return;
            }
        }
    });
    Ok(())
}

/// The address the development server listens on: this machine alone, or `RAGNAROK_BIND` (`0.0.0.0`
/// for every interface), which lets a headset on the same network join it ([QUEST.md](../../../docs/QUEST.md)).
fn dev_address() -> Result<std::net::IpAddr> {
    env("RAGNAROK_BIND").map_or(Ok(std::net::Ipv4Addr::LOCALHOST.into()), |address| address.parse().with_context(|| format!("RAGNAROK_BIND={address}")))
}

/// The development server's WebTransport port, its certificate hash served on the next one up:
/// `RAGNAROK_PORT`, else 8698, which Vite's proxy expects. A test runs its own server on another.
fn dev_port() -> Result<u16> {
    env("RAGNAROK_PORT").map_or(Ok(8698), |port| port.parse().with_context(|| format!("RAGNAROK_PORT={port}")))
}

/// Accounts and their statistics, kept in `RAGNAROK_DATA` (else `data/`), with Google sign-in when
/// `RAGNAROK_GOOGLE_CLIENT_ID` names the OAuth client. `None`, and everyone plays unsigned, when the
/// directory cannot be used.
fn open_accounts() -> Option<Arc<accounts::Accounts>> {
    let dir = env("RAGNAROK_DATA").unwrap_or_else(|| "data".into());
    let client_id = env("RAGNAROK_GOOGLE_CLIENT_ID");
    match accounts::Accounts::open(Path::new(&dir), client_id) {
        Ok(accounts) => {
            tracing::info!(%dir, sign_in = accounts.client_id.is_some(), "accounts");
            Some(Arc::new(accounts))
        }
        Err(error) => {
            tracing::warn!(%error, %dir, "no accounts: everyone plays unsigned");
            None
        }
    }
}

/// Where the client's built files are, which the server hands out in production.
fn dist_path() -> String {
    env("RAGNAROK_DIST").unwrap_or_else(|| "client/dist".into())
}

/// The client build this server hands out, for `welcome`: the FNV hash of the `build.txt` Vite writes
/// beside the client's files, or 0 when it hands out none (in development Vite serves the client). A
/// page from any other build (one a service worker kept from before a deploy) predicts with other
/// tables and physics than the server's, so it must reload rather than play.
fn served_build() -> u32 {
    if env("RAGNAROK_DOMAIN").is_none() {
        return 0;
    }
    match std::fs::read(Path::new(&dist_path()).join("build.txt")) {
        Ok(id) => world_hash(id.trim_ascii()),
        Err(error) => {
            tracing::warn!(%error, "no build.txt beside the client's files: pages are not checked against this build");
            0
        }
    }
}

/// Whether a request names its content: Vite's hashed `assets/`, or a tile, map tile, model or sound
/// asked for with its hash in the query (`?h=`). What it gets back never changes.
fn names_its_content(path: &str, query: Option<&str>) -> bool {
    path.starts_with("/assets/") || query.is_some_and(|query| query.split('&').any(|part| part.starts_with("h=")))
}

/// How long browsers keep the client's files: what names its content (`names_its_content`) for good,
/// and whatever names the current build (the pages, the service worker, the app manifest) only after
/// asking, so a new build reaches installed apps on their next check.
#[handler]
async fn cache_headers(req: &mut Request, depot: &mut Depot, res: &mut Response, ctrl: &mut FlowCtrl) {
    ctrl.call_next(req, depot, res).await;
    let path = req.uri().path();
    let policy = if names_its_content(path, req.uri().query()) {
        "public, max-age=31536000, immutable"
    } else if path == "/"
        || path.ends_with(".html")
        || path.ends_with(".webmanifest")
        || path == "/sw.js"
        || path.starts_with("/workbox-")
        // The world must be the one the server runs: always asked for, and a 304 when it is unchanged.
        || path.ends_with("/world.msgpack")
        || path == "/minimap.webp"
        // How the map tiles lie, with the hash they are asked for by (`?h=`), which a new render changes.
        || path == "/maptiles/index.json"
        || path.ends_with("/active.json")
    {
        "no-cache"
    } else {
        return;
    };
    if res.status_code.is_none_or(|status| status.is_success()) {
        res.headers_mut().insert(salvo::http::header::CACHE_CONTROL, salvo::http::HeaderValue::from_static(policy));
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let accounts = open_accounts();
    let stats_writer = accounts.as_ref().map(|accounts| accounts.writer());
    let (commands, receiver) = mpsc::channel(session::COMMAND_CAPACITY);
    let game = build_game(1, stats_writer.clone())?;
    let game_task = tokio::spawn(game::run(game, receiver, move |first_id| build_game(first_id, stats_writer.clone())));
    // The sessions would keep accepting players into a dead simulation, so end the process and let
    // the supervisor restart it.
    tokio::spawn(async move {
        let outcome = game_task.await;
        tracing::error!(?outcome, "game loop ended, exiting");
        std::process::exit(1);
    });
    reset_on_signal(commands.clone())?;

    let netem = netem::NetemConfig::from_env();
    if netem.enabled() {
        tracing::warn!(?netem, "simulating a bad network");
    }
    let domain = env("RAGNAROK_DOMAIN");
    let mut router = Router::new().push(Router::with_path("transport").goal(session::Transport {
        commands: commands.clone(),
        domain: domain.clone(),
        netem,
        accounts: accounts.clone(),
    }));
    if let Some(accounts) = accounts {
        router = router.push(accounts::routes(accounts, commands));
    }

    if let Some(domain) = domain {
        let dist = dist_path();
        let listed = files::list(Path::new(&dist), Path::new(&dist))?;
        tracing::info!(files = listed.files.len(), "files for native clients");
        router = router.push(Router::with_path(shared::files::FILES_PATH).get(files::FileList::new(&listed)?));
        router = router.push(Router::with_path("{*path}").hoop(cache_headers).get(StaticDir::new([dist]).defaults("index.html")));
        let cache = env("RAGNAROK_ACME_CACHE").unwrap_or_else(|| "crates/server/acme".into());
        let staging = env("RAGNAROK_ACME_STAGING").is_some();
        let mut issuer = AcmeIssuer::builder()
            .agreed(true)
            .storage(Arc::new(FileStorage::new(&cache)))
            .http01_solver(Arc::new(Http01Solver::new(80)));
        if staging {
            issuer = issuer.ca("https://acme-staging-v02.api.letsencrypt.org/directory");
        }
        let issuer = issuer.build();
        let cert_path = Path::new(&cache)
            .join("certificates")
            .join(issuer.issuer_key())
            .join(&domain)
            .join(format!("{domain}.crt"));
        let had_certificate = cert_path.exists();
        let mut listener = TcpListener::new("0.0.0.0:443")
            .acme()
            .cache_path(cache)
            .add_domain(domain)
            .add_issuer(Arc::new(issuer));
        if staging {
            listener = listener.directory("staging", "https://acme-staging-v02.api.letsencrypt.org/directory");
        }
        let listener = listener
            .http01_challenge(&mut router)
            .quinn("0.0.0.0:443")
            .join(TcpListener::new("0.0.0.0:80"))
            .bind()
            .await;
        if !had_certificate && cert_path.exists() {
            anyhow::bail!("Initial ACME certificate issued; restart to load it into the TLS cache");
        }
        Server::new(listener).serve(router).await;
    } else {
        let (config, hash) = tls::local_certificate()?;
        router = router.push(Router::with_path("certificate-hash").get(hash));
        // The world's files, models and sounds, for a headset on the same network (QUEST.md).
        let world_dir = Path::new(&world_path()).parent().unwrap_or(Path::new(".")).to_path_buf();
        let assets = std::path::PathBuf::from("client/public");
        let listed = files::list(&world_dir, &assets)?;
        tracing::info!(files = listed.files.len(), world = %world_dir.display(), "files for native clients");
        router = router.push(Router::with_path(shared::files::FILES_PATH).get(files::FileList::new(&listed)?));
        router = router.push(Router::with_path("{*path}").get(files::DevFiles { world: world_dir, assets }));
        let port = dev_port()?;
        let address = dev_address()?;
        tracing::info!("dev server: WebTransport on https://{address}:{port}/transport, cert hash on :{}", port + 1);
        let listener = QuinnListener::new(config.clone(), (address, port))
            .join(TcpListener::new((address, port)).rustls(config))
            .join(TcpListener::new((address, port + 1)))
            .bind()
            .await;
        Server::new(listener).serve(router).await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::names_its_content;

    #[test]
    fn a_file_asked_for_by_its_hash_is_kept_for_good_and_a_bare_one_is_not() {
        assert!(names_its_content("/assets/main-abc123.js", None));
        assert!(names_its_content("/tiles/3_4.msgpack", Some("h=1f2e3d4c")));
        assert!(names_its_content("/models/player.glb", Some("h=0123456789ab")));
        assert!(!names_its_content("/models/player.glb", None));
        assert!(!names_its_content("/models/player.glb", Some("hash=1")));
        assert!(!names_its_content("/world.msgpack", None));
    }
}
