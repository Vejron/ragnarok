//! The Quest 3's native client ([docs/QUEST.md](../../../docs/QUEST.md)). For now it is two things: a
//! world drawn by the engine and flown through ([`world`]), and the spike ([`spike`]),
//! which measures what a frame can afford.
//!
//! The Android runtime loads this library as a NativeActivity and calls `android_main`. The library
//! also builds on the Mac, so the workspace's tests and clippy cover it without an NDK, but it only
//! runs on the headset.

pub mod airfields;
pub mod ambience;
pub mod ape;
pub mod cockpit;
pub mod chutes;
pub mod colours;
pub mod figures;
pub mod echo;
pub mod engines;
pub mod fire;
pub mod flights;
pub mod flying;
pub mod gibs;
pub mod grip;
pub mod guns;
pub mod handling;
pub mod hull;
pub mod loading;
pub mod menu;
pub mod hands;
pub mod harm;
pub mod hum;
pub mod gpu;
pub mod models;
pub mod notice;
pub mod rams;
pub mod recoil;
pub mod scope;
pub mod shed;
pub mod sound;
pub mod turret;
pub mod tyres;
pub mod lamps;
pub mod voice;
pub mod spike;
pub mod splash;
pub mod steps;
pub mod spin;
pub mod synth;
pub mod throw;
pub mod warp;
pub mod wear;
pub mod wheel;
pub mod world;
pub mod wrist;
pub mod xr;

pub use vkengine::maths;

/// What `scripts/quest-run.sh` asked of the app the last time it installed it: one `name=value` to a
/// line, in the file `settings` of the app's own directory on the headset. It is a file and not
/// system properties so that it outlasts a restart of the headset, and the app started from the
/// headset's library plays as it did when the script started it.
#[derive(Debug, Default, PartialEq)]
pub struct Settings(Vec<(String, String)>);

impl Settings {
    /// The settings a file's text holds. A line with no `=` in it is passed over.
    pub fn parse(text: &str) -> Self {
        Self(text.lines().filter_map(|line| line.split_once('=')).map(|(name, value)| (name.trim().to_owned(), value.trim().to_owned())).collect())
    }

    /// The value of `name`; `None` when the file does not set it or sets it to nothing.
    pub fn get(&self, name: &str) -> Option<String> {
        self.0.iter().find(|(named, value)| named == name && !value.is_empty()).map(|(_, value)| value.clone())
    }
}

/// The server `server` names: `host:port` a development server, a host name alone a server with
/// a real certificate, and `-` none.
pub fn server_asked(settings: &Settings) -> Option<client_core::Server> {
    let server = settings.get("server").filter(|server| server != "-")?;
    match server.rsplit_once(':') {
        Some((host, port)) => Some(client_core::Server::Development(host.to_owned(), port.parse().ok()?)),
        None => Some(client_core::Server::Production(server)),
    }
}

/// The directory, under `servers/` in the app's own, that the files fetched from `server` are kept
/// in: one for each server, so a development server's world does not replace the live one's.
pub fn mirror_name(server: &client_core::Server) -> String {
    match server {
        client_core::Server::Production(host) => host.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect(),
        client_core::Server::Development(host, port) => format!("{}_{port}", mirror_name(&client_core::Server::Production(host.clone()))),
    }
}

/// The settings in the app's own directory, none when the script has written no file there.
#[cfg(target_os = "android")]
fn settings(app: &android_activity::AndroidApp) -> Settings {
    let text = app.external_data_path().and_then(|dir| std::fs::read_to_string(dir.join("settings")).ok());
    Settings::parse(&text.unwrap_or_default())
}

/// Which sweep `sweep` asks for: `--sweep` sets it to 1 and `--sweep-warp` to 2, and
/// the spike then measures by itself ([`spike::Sweeping`]).
#[cfg(target_os = "android")]
fn sweep_asked(settings: &Settings) -> Option<spike::Sweeping> {
    match settings.get("sweep")?.as_str() {
        "1" => Some(spike::Sweeping::Sizes),
        "2" => Some(spike::Sweeping::SpaceWarp),
        _ => None,
    }
}

/// The world, if `world` asks for the one `--world` pushed into the app's own directory, or
/// `server` names a server to join, whose world is fetched from it into a mirror there; with where `at` (`x,z`, metres) starts the player, whether `still`
/// fixes the view, the time of day `time` (0 to 1 from midnight; without it the server's, or noon
/// with no server), and
/// the kinds `compare` names (`ground`, `buildings`, `draped`, `water`, `trees`, `patterns` for those on walls and roofs and the glass's mirror, `roads` for the asphalt and worn paths, `grass` for the strokes of grass, `far` for the far shadows, `clouds` for the clouds, `bark` for the trunks' bark, `cloudshade` for their shadows on the ground, `parts` to draw every mesh whole in place of by its parts, `impostors` for the trees' impostors, and `edges` for the alpha edges of their leaves, `soft` for the shadow map's soft edges, `cut` for the nearest impostors cut to their trees pixel by pixel, with
/// commas between) to leave out every other second, and what `budget` lets a frame cost
/// on the GPU, milliseconds, before the eyes are drawn smaller. `server` names a server
/// to join as an ape (APE.md) (`host:port` a development server, a host name alone a server with
/// a real certificate). `ride` has the app get
/// into a vehicle and drive it by itself. `ape` has it
/// paddle along on its hands by itself. `samples` is the samples a pixel of the
/// eyes is drawn with (the engine's two without it), and `subsampled` at 1 asks for the eyes'
/// images subsampled, which measured no faster. `symmetric` at 0 draws each eye with its own field
/// of view and not the one both share, to measure what sharing saves.
#[cfg(target_os = "android")]
fn world_asked(app: &android_activity::AndroidApp, settings: &Settings) -> Option<world::Options> {
    let server = server_asked(settings);
    let dir = match &server {
        Some(server) => client_core::files::world_dir(&app.external_data_path()?.join("servers").join(mirror_name(server))),
        None if settings.get("world").is_some_and(|world| world == "1") => app.external_data_path()?.join("world"),
        None => return None,
    };
    let at = settings.get("at").and_then(|at| {
        let (x, z) = at.split_once(',')?;
        Some([x.parse().ok()?, z.parse().ok()?])
    });
    Some(world::Options { dir, at, still: settings.get("still").is_some_and(|still| still == "1"), time: settings.get("time").and_then(|time| time.parse().ok()), compare: settings.get("compare").map_or([false; vkengine::engine::HIDDEN], |kinds| ["ground", "buildings", "draped", "water", "trees", "patterns", "roads", "grass", "far", "lamps", "panes", "clouds", "cloudshade", "bark", "parts", "impostors", "edges", "soft", "cut"].map(|kind| kinds.split(',').any(|named| named == kind))), budget: settings.get("budget").and_then(|budget| budget.parse().ok()).unwrap_or(world::BUDGET), server, ride: settings.get("ride").is_some_and(|ride| ride == "1"), ape: settings.get("ape").is_some_and(|ape| ape == "1"), choices: app.external_data_path().map(|dir| dir.join("choices")), samples: settings.get("samples").and_then(|samples| samples.parse().ok()).unwrap_or(vkengine::passes::SAMPLES.as_raw()), foveation: settings.get("foveation").and_then(|named| xr::FOVEATIONS.iter().position(|(_, _, name)| *name == named.as_str())).unwrap_or(world::FOVEATION), subsampled: settings.get("subsampled").is_some_and(|subsampled| subsampled == "1"), symmetric: settings.get("symmetric").is_none_or(|symmetric| symmetric != "0") })
}

/// Copies what a bundled APK carries (`scripts/quest-run.sh --bundle`: the settings, which name the
/// server whose world is then fetched) into the app's own directory, where the app reads it as it
/// does a file pushed over USB. The asset `bundle` lists them, a path to a line under `files/`, after a first
/// line naming the build; the copy of it left in the directory says the files there are this
/// build's, so they are copied at the first start alone. An APK without the asset copies nothing.
#[cfg(target_os = "android")]
fn unpack(app: &android_activity::AndroidApp) -> anyhow::Result<()> {
    use anyhow::Context;
    use std::io::Read;

    let assets = app.asset_manager();
    let read = |name: &str| -> anyhow::Result<Vec<u8>> {
        let mut asset = assets.open(&std::ffi::CString::new(name)?).with_context(|| format!("no asset {name}"))?;
        let mut bytes = Vec::new();
        asset.read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    let Ok(list) = read("bundle") else { return Ok(()) };
    let dir = app.external_data_path().context("no directory of the app's own")?;
    if std::fs::read(dir.join("bundle")).is_ok_and(|unpacked| unpacked == list) {
        return Ok(());
    }
    let list = String::from_utf8(list)?;
    let paths: Vec<&str> = list.lines().skip(1).filter(|path| !path.is_empty()).collect();
    log::info!("unpacking {} files of the bundle", paths.len());
    for path in paths {
        let to = dir.join(path);
        std::fs::create_dir_all(to.parent().context("a path with no directory")?)?;
        std::fs::write(&to, read(&format!("files/{path}"))?).with_context(|| format!("writing {}", to.display()))?;
    }
    std::fs::write(dir.join("bundle"), list)?;
    Ok(())
}

/// Where the Android runtime starts the app: logs go to logcat under the tag `quest`, and the world or
/// the spike runs until the activity is destroyed or the session ends.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: android_activity::AndroidApp) {
    use android_activity::{MainEvent, PollEvent};
    use std::time::Duration;

    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("quest"));
    std::panic::set_hook(Box::new(|info| log::error!("{info}")));
    let platform = unsafe { openxr::AndroidPlatformInfo::new(app.vm_as_ptr(), app.activity_as_ptr()) };
    let alive = || {
        let mut alive = true;
        app.poll_events(Some(Duration::ZERO), |event| {
            if let PollEvent::Main(MainEvent::Destroy) = event {
                alive = false;
            }
        });
        // Keys and touches Android sends (a volume button, a controller's system button) are taken
        // and left to the system: one left waiting five seconds has the system end the app as
        // not responding.
        if let Ok(mut waiting) = app.input_events_iter() {
            while waiting.next(|_| android_activity::InputStatus::Unhandled) {}
        }
        alive
    };
    if let Err(e) = unpack(&app) {
        log::error!("unpacking the bundle: {e:#}");
    }
    let settings = settings(&app);
    let ran = match world_asked(&app, &settings) {
        // The world, models and sounds come from the server, beside each other in its mirror,
        // fetched while the headset shows how it goes.
        Some(options) => match (&options.server, options.dir.parent()) {
            (Some(server), Some(mirror)) => {
                let fetch = loading::Fetch::start(server, mirror.to_path_buf());
                world::run(&platform, options, Some(fetch), alive)
            }
            (Some(_), None) => Err(anyhow::anyhow!("no directory for the server's files")),
            (None, _) => world::run(&platform, options, None, alive),
        },
        None => spike::run(&platform, sweep_asked(&settings), alive),
    };
    if let Err(e) = ran {
        log::error!("{e:#}");
    }
}

#[cfg(test)]
mod tests {
    use super::Settings;

    #[test]
    fn a_setting_is_read_from_its_line_and_one_missing_or_empty_is_not_set() {
        let settings = Settings::parse("server=game.example.com\nride=1\nat=\nnot a setting\n");
        assert_eq!(settings.get("server").as_deref(), Some("game.example.com"));
        assert_eq!(settings.get("ride").as_deref(), Some("1"));
        assert_eq!(settings.get("at"), None);
        assert_eq!(settings.get("ape"), None);
    }

    #[test]
    fn a_server_is_named_by_its_host_or_host_and_port_and_each_has_a_mirror_of_its_own() {
        use super::{mirror_name, server_asked};
        use client_core::Server;
        let live = server_asked(&Settings::parse("server=game.example.com")).unwrap();
        assert!(matches!(&live, Server::Production(host) if host == "game.example.com"));
        assert_eq!(live.files_base(), "https://game.example.com/");
        assert_eq!(mirror_name(&live), "game.example.com");
        let dev = server_asked(&Settings::parse("server=192.168.1.20:8698")).unwrap();
        assert!(matches!(&dev, Server::Development(host, 8698) if host == "192.168.1.20"));
        assert_eq!(dev.files_base(), "http://192.168.1.20:8699/");
        assert_eq!(mirror_name(&dev), "192.168.1.20_8698");
        assert!(server_asked(&Settings::parse("server=-")).is_none());
        assert!(server_asked(&Settings::parse("")).is_none());
    }
}
