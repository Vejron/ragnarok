//! The Quest 3's native client ([docs/QUEST.md](../../../docs/QUEST.md)). For now it is two things: a
//! world drawn by the engine and flown through ([`world`], phase 3), and phase 0's spike ([`spike`]),
//! which measures what a frame can afford.
//!
//! The Android runtime loads this library as a NativeActivity and calls `android_main`. The library
//! also builds on the Mac, so the workspace's tests and clippy cover it without an NDK, but it only
//! runs on the headset.

pub mod ape;
pub mod figures;
pub mod fire;
pub mod flinch;
pub mod gibs;
pub mod grip;
pub mod ragdoll;
pub mod hull;
pub mod hands;
pub mod harm;
pub mod gpu;
pub mod models;
pub mod sound;
pub mod turret;
pub mod spike;
pub mod spin;
pub mod warp;
pub mod wear;
pub mod world;
pub mod wrist;
pub mod xr;

pub use vkengine::maths;

/// The system property `name`, which `scripts/quest-run.sh` sets before it starts the app; `None`
/// when it is not set or empty.
#[cfg(target_os = "android")]
fn property(name: &std::ffi::CStr) -> Option<String> {
    unsafe extern "C" {
        fn __system_property_get(name: *const std::ffi::c_char, value: *mut std::ffi::c_char) -> std::ffi::c_int;
    }
    // A property's value is at most 92 bytes with its terminator.
    let mut value = [0u8; 92];
    let length = unsafe { __system_property_get(name.as_ptr(), value.as_mut_ptr().cast()) };
    (length > 0).then(|| String::from_utf8_lossy(&value[..length as usize]).into_owned())
}

/// Which sweep `debug.ragnarok.sweep` asks for: `--sweep` sets it to 1 and `--sweep-warp` to 2, and
/// the spike then measures by itself ([`spike::Sweeping`]).
#[cfg(target_os = "android")]
fn sweep_asked() -> Option<spike::Sweeping> {
    match property(c"debug.ragnarok.sweep")?.as_str() {
        "1" => Some(spike::Sweeping::Sizes),
        "2" => Some(spike::Sweeping::SpaceWarp),
        _ => None,
    }
}

/// The world `--world` pushed into the app's own directory, if `debug.ragnarok.world` asks for it,
/// with where `debug.ragnarok.at` (`x,z`, metres) starts the player, whether `debug.ragnarok.still`
/// fixes the view, the time of day `debug.ragnarok.time` (0 to 1 from midnight; noon without it), and
/// the kinds `debug.ragnarok.compare` names (`ground`, `buildings`, `draped`, `water`, `trees`, `patterns` for those on walls and roofs and the glass's mirror, `roads` for the asphalt and worn paths, `grass` for the strokes of grass, with
/// commas between) to leave out every other second, and what `debug.ragnarok.budget` lets a frame cost
/// on the GPU, milliseconds, before the eyes are drawn smaller. `debug.ragnarok.server` names a server
/// to join as an ape (APE.md) (`host:port` a development server, a host name alone a server with
/// a real certificate), and `debug.ragnarok.onestick` moves
/// walking to the right stick and leaves the left unread. `debug.ragnarok.ride` has the app get
/// into a vehicle and drive it by itself. `debug.ragnarok.ape` has it
/// paddle along on its hands by itself. `debug.ragnarok.samples` is the samples a pixel of the
/// eyes is drawn with (the engine's two without it), and `debug.ragnarok.subsampled` at 1 asks for the eyes'
/// images subsampled, which measured no faster.
#[cfg(target_os = "android")]
fn world_asked(app: &android_activity::AndroidApp) -> Option<world::Options> {
    if property(c"debug.ragnarok.world")? != "1" {
        return None;
    }
    let at = property(c"debug.ragnarok.at").and_then(|at| {
        let (x, z) = at.split_once(',')?;
        Some([x.parse().ok()?, z.parse().ok()?])
    });
    Some(world::Options { dir: app.external_data_path()?.join("world"), at, still: property(c"debug.ragnarok.still").is_some_and(|still| still == "1"), time: property(c"debug.ragnarok.time").and_then(|time| time.parse().ok()).unwrap_or(0.5), compare: property(c"debug.ragnarok.compare").map_or([false; vkengine::engine::HIDDEN], |kinds| ["ground", "buildings", "draped", "water", "trees", "patterns", "roads", "grass"].map(|kind| kinds.split(',').any(|named| named == kind))), budget: property(c"debug.ragnarok.budget").and_then(|budget| budget.parse().ok()).unwrap_or(world::BUDGET), server: property(c"debug.ragnarok.server").filter(|server| server != "-").and_then(|server| match server.rsplit_once(':') {
        Some((host, port)) => Some(client_core::Server::Development(host.to_owned(), port.parse().ok()?)),
        None => Some(client_core::Server::Production(server)),
    }), one_stick: property(c"debug.ragnarok.onestick").is_some_and(|one| one == "1"), ride: property(c"debug.ragnarok.ride").is_some_and(|ride| ride == "1"), ape: property(c"debug.ragnarok.ape").is_some_and(|ape| ape == "1"), samples: property(c"debug.ragnarok.samples").and_then(|samples| samples.parse().ok()).unwrap_or(vkengine::passes::SAMPLES.as_raw()), subsampled: property(c"debug.ragnarok.subsampled").is_some_and(|subsampled| subsampled == "1") })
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
    let ran = match world_asked(&app) {
        Some(options) => world::run(&platform, options, alive),
        None => spike::run(&platform, sweep_asked(), alive),
    };
    if let Err(e) = ran {
        log::error!("{e:#}");
    }
}
