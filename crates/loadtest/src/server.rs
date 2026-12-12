//! A game server started for a run, on ports of its own, and what its log says of how it fared.

use anyhow::{Context, Result};
use client_core::Endpoint;
use serde::Serialize;
use shared::consts::*;
use shared::quant::from_cm;
use shared::world::Manifest;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How long a server may take to load its world and listen.
const START_TIMEOUT: Duration = Duration::from_secs(120);
/// How long a server is left after its players have gone, to say how their sessions ended.
const LAST_WORDS: Duration = Duration::from_millis(500);

/// What a server's log said over a run.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ServerLog {
    /// `tick load` reports read, each of ten seconds of ticks.
    pub reports: u32,
    /// A tick's time, milliseconds: the mean of the reports' means, and the worst of what 99 in 100
    /// kept within and of the longest.
    pub tick_mean_ms: f32,
    pub tick_p99_ms: f32,
    pub tick_worst_ms: f32,
    /// Ticks that ran past what a tick has.
    pub ticks_over: u64,
    /// Over the sessions that ended: input datagrams shed as a flood, input frames the jitter buffer
    /// dropped, ticks it had none for, and snapshots skipped for a client slow to take them.
    pub inputs_shed: u64,
    pub frames_dropped: u64,
    pub underruns: u64,
    pub snapshots_skipped: u64,
    /// Players dropped because their outbox was full.
    pub outbox_drops: u32,
    /// Times the world was reset.
    pub resets: u32,
}

/// The number after `key=` in a log line.
fn field(line: &str, key: &str) -> Option<f64> {
    let at = line.find(&format!(" {key}="))? + key.len() + 2;
    let rest = &line[at..];
    rest[..rest.find(' ').unwrap_or(rest.len())].parse().ok()
}

/// `line` without the colours a terminal would show it in.
fn plain(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            for c in chars.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

impl ServerLog {
    /// Takes in one line of the server's log.
    pub fn read(&mut self, line: &str) {
        let line = plain(line);
        let count = |key: &str| field(&line, key).unwrap_or(0.0) as u64;
        if line.contains(" tick load ") {
            let mean = field(&line, "mean_ms").unwrap_or(0.0) as f32;
            self.tick_mean_ms = (self.tick_mean_ms * self.reports as f32 + mean) / (self.reports + 1) as f32;
            self.reports += 1;
            self.tick_p99_ms = self.tick_p99_ms.max(field(&line, "p99_ms").unwrap_or(0.0) as f32);
            self.tick_worst_ms = self.tick_worst_ms.max(field(&line, "worst_ms").unwrap_or(0.0) as f32);
            self.ticks_over += count("over");
        } else if line.contains(" session ended ") {
            self.inputs_shed += count("inputs_shed");
        } else if line.contains(" player left ") {
            self.frames_dropped += count("frames_dropped");
            self.underruns += count("underruns");
            self.snapshots_skipped += count("snapshots_skipped");
        } else if line.contains("outbox full, dropping player") {
            self.outbox_drops += 1;
        } else if line.contains(" world reset ") {
            self.resets += 1;
        }
    }
}

/// A server this process started, stopped when it is dropped.
pub struct LocalServer {
    child: Child,
    pub port: u16,
    log: Arc<Mutex<ServerLog>>,
}

/// Vehicles for a run's drivers, as `RAGNAROK_PARK` takes them: `count` of them in rings round
/// `at` (metres x and z), cars and jeeps mostly, with a tank and a bus among them.
pub fn parked(at: [f32; 2], count: usize) -> String {
    const KINDS: [u8; 8] = [KIND_JEEP, KIND_SPORTS, KIND_VOLVO_240, KIND_TECHNICAL, KIND_TANK, KIND_SAAB_900, KIND_ROADSTER, KIND_BUS];
    // Twelve to a ring, the rings 14 m apart from 18 m out: room between them for the longest.
    (0..count)
        .map(|n| {
            let (ring, place) = (n / 12, n % 12);
            let radius = 18.0 + 14.0 * ring as f32;
            let angle = (place as f32 + 0.5 * ring as f32) / 12.0 * std::f32::consts::TAU;
            format!("{}:{:.1},{:.1}", KINDS[n % KINDS.len()], at[0] + radius * angle.cos(), at[1] + radius * angle.sin())
        })
        .collect::<Vec<_>>()
        .join(";")
}

/// The `world.msgpack` that `path` names, itself or the directory it is in.
pub fn manifest_path(path: &Path) -> PathBuf {
    if path.is_dir() { path.join("world.msgpack") } else { path.to_path_buf() }
}

/// The first spawn point of the world whose `world.msgpack` is at `world`, metres x and z.
pub fn first_spawn(world: &Path) -> Result<[f32; 2]> {
    let bytes = std::fs::read(world).with_context(|| format!("reading {}", world.display()))?;
    let manifest = Manifest::decode(&bytes).with_context(|| format!("decoding {}", world.display()))?;
    Ok(manifest.spawns.first().copied().unwrap_or([0, 0]).map(from_cm))
}

/// A pair of ports for a server of this process, which a test numbers apart with `offset`.
pub fn spare_port(offset: u16) -> u16 {
    20_000 + (std::process::id() % 9_000) as u16 * 2 + offset * 2
}

/// The `server` binary built beside this one.
pub fn server_beside_this() -> Result<PathBuf> {
    let path = std::env::current_exe()?.with_file_name("server");
    anyhow::ensure!(path.exists(), "no server at {}: build it with the same profile (`cargo build --release -p server -p loadtest`)", path.display());
    Ok(path)
}

impl LocalServer {
    /// Starts `binary` on `world` (its `world.msgpack`), WebTransport on `port` and its certificate's
    /// hash on the next, with `environment` on top of this process's own, from the repository's root
    /// `root`, and waits until it listens.
    pub async fn start(binary: &Path, root: &Path, world: &Path, port: u16, environment: &[(&str, String)]) -> Result<Self> {
        let mut command = Command::new(binary);
        command.current_dir(root).env("RAGNAROK_WORLD", world).env("RAGNAROK_PORT", port.to_string()).env("RUST_LOG", "info").env("NO_COLOR", "1").stdout(Stdio::piped()).stderr(Stdio::null());
        for (name, value) in environment {
            command.env(name, value);
        }
        let mut child = command.spawn().with_context(|| format!("starting {}", binary.display()))?;
        let log = Arc::new(Mutex::new(ServerLog::default()));
        let (out, reading) = (child.stdout.take().context("the server's output")?, log.clone());
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                reading.lock().expect("the log's reader holds no lock when it fails").read(&line);
            }
        });
        let mut server = Self { child, port, log };
        let waited = std::time::Instant::now();
        while Endpoint::local(port).await.is_err() {
            if let Some(status) = server.child.try_wait()? {
                anyhow::bail!("the server stopped as it started: {status}");
            }
            anyhow::ensure!(waited.elapsed() < START_TIMEOUT, "the server did not listen within {START_TIMEOUT:?}");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        Ok(server)
    }

    /// Asks the server to put its world back as it started (`SIGUSR1`).
    pub fn reset(&self) -> Result<()> {
        let status = Command::new("kill").args(["-USR1", &self.child.id().to_string()]).status()?;
        anyhow::ensure!(status.success(), "the signal was not sent");
        Ok(())
    }

    /// What its log has said so far.
    pub fn log(&self) -> ServerLog {
        self.log.lock().expect("the log's reader holds no lock when it fails").clone()
    }

    /// Stops it, having left it a moment to say how its sessions ended, and gives what its log said.
    pub async fn stop(mut self) -> ServerLog {
        tokio::time::sleep(LAST_WORDS).await;
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.log()
    }
}

impl Drop for LocalServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_servers_log_is_added_up_from_its_tick_reports_and_its_sessions_ends() {
        let mut log = ServerLog::default();
        log.read("2026-12-12T10:00:00Z  INFO server::game::load: tick load players=50 mean_ms=3.0 p99_ms=9.5 worst_ms=12.25 over=0");
        log.read("2026-12-12T10:00:10Z \u{1b}[33m WARN\u{1b}[0m server::game::load: tick load players=50 mean_ms=5.0 p99_ms=8.0 worst_ms=30.5 over=3");
        log.read("2026-12-12T10:00:11Z  INFO server::session: session ended id=9 reason=\"client left\" seconds=20 datagrams_in=1200 datagrams_out=600 too_large=0 inputs_shed=4 reliable=31");
        log.read("2026-12-12T10:00:11Z  INFO server::game: player left id=9 frames_dropped=2 underruns=7 snapshots_skipped=1 vehicle_kind=None vehicle_speed=None players=49");
        log.read("2026-12-12T10:00:12Z  WARN server::game: outbox full, dropping player id=4");
        log.read("2026-12-12T10:00:13Z  INFO server::game: world reset players=3 first_id=900 seconds=1.5");
        assert_eq!(log, ServerLog { reports: 2, tick_mean_ms: 4.0, tick_p99_ms: 9.5, tick_worst_ms: 30.5, ticks_over: 3, inputs_shed: 4, frames_dropped: 2, underruns: 7, snapshots_skipped: 1, outbox_drops: 1, resets: 1 });
    }

    #[test]
    fn vehicles_are_parked_apart_in_rings_round_the_middle() {
        let asked = parked([100.0, -50.0], 20);
        let spots: Vec<[f32; 2]> = asked.split(';').map(|spot| spot.split_once(':').unwrap().1).map(|at| at.split_once(',').unwrap()).map(|(x, z)| [x.parse().unwrap(), z.parse().unwrap()]).collect();
        assert_eq!(spots.len(), 20);
        for (n, a) in spots.iter().enumerate() {
            let out = (a[0] - 100.0).hypot(a[1] + 50.0);
            assert!((17.0..40.0).contains(&out), "{out} m out");
            for b in &spots[n + 1..] {
                assert!((a[0] - b[0]).hypot(a[1] - b[1]) > 8.0, "two parked on each other");
            }
        }
        assert!(asked.starts_with(&format!("{KIND_JEEP}:")));
    }
}
