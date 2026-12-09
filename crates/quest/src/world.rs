//! A world on the headset, drawn by the engine (`vkengine`, QUEST.md's phase 3): its tiles are read
//! from the app's own directory, where `scripts/quest-run.sh --world` puts them. With a server to join
//! (`--server`) the player is an ape in its game (APE.md, QUEST.md's phase 4): `client-core`
//! predicts it, and the play area hangs on it. With none the player flies through the world alone.
//!
//! | Control | As an ape | Flying |
//! |---|---|---|
//! | The controllers | Its hands: pressed on the ground and on things they move it | |
//! | The grips | Each has its hand take hold | |
//! | Left stick | Steers the parachute, swims, drives | Flies the way the head faces |
//! | Right stick, sideways | Turns in steps of 30° | The same |
//! | Right stick, up and down | | Rises and sinks |
//! | Right trigger | Fires what is in hand | |
//! | A | Reloads | |
//! | B | Takes the next thing of the hotbar in hand, and after the last empty hands | |
//! | Y | Gets into a vehicle and out | |
//!
//! The ape's arms are drawn from under the eyes to where the controllers are (`ape`), and a gun
//! lies along the right one and fires from its own muzzle. Brought up so an eye is behind its
//! sights it is aimed, as holding aim is in the browser.
//!
//! Turned to the eyes, the back of the left forearm shows what the browser's HUD does (`wrist`): the
//! body and its health, what is in hand and its rounds, the hotbar, the kills, the link's troubles,
//! and beside them the map round the player (`vkengine::map`).
//!
//! In a Titan's head (`client_core::titan`) the controllers are its fists: each moves its fist the
//! same way from the Titan's shoulder, fifty times as far. A grip closes that hand, the right
//! trigger fires the cannon in the right fist along its forearm, the stick walks and turns it, X or
//! A leaps, and ducking the head crouches it.
//!
//! With `--one-stick` the right stick does what the left does, the left is not read at all, and the
//! player turns with their body alone: for a controller whose left stick is broken.
//!
//! Once a second a line goes to logcat (tag `quest`) with what a frame costs and what it drew.

use crate::xr::{self, FOVEATIONS, NoMap, REFRESH, VIEW_TYPE, foveate, settle};
use anyhow::{Context, Result, bail};
use ash::vk::{self, Handle};
use openxr as oxr;
use client_core::world::{DirSource, World};
use client_core::{Barrel, Intent, Link, Server, Standing};
use crate::ape;
use crate::figures::Seen;
use crate::fire::{Fire, Heard};
use crate::{flinch, gibs, hull, ragdoll, wear, wrist};
use crate::sound::{Ear, Sound};
use crate::hands::Held;
use crate::harm::Harm;
use shared::consts::{BUTTON_GRAB_LEFT, BUTTON_GRAB_RIGHT, APE_CENTRE, APE_EYE_HEIGHT, GRAVITY, KIND_APE, KIND_TITAN, TITAN_GUN_HAND, TITAN_RIDE_HEIGHT, TITAN_GUN_LENGTH, TITAN_ROUND_SPEED, BUTTON_CROUCH, SIGHT_EYE_UP, BUTTON_ALT, BUTTON_FIRE, BUTTON_FIRST_PERSON, BUTTON_JUMP, BUTTON_RELOAD, BUTTON_RUN, BUTTON_USE, KIND_SOLDIER, KIND_ZOMBIE, STANCE_CHUTE, STANCE_DOWN, STANCE_FORM, STANCE_GHOST, STAND_CENTRE, TICK_DT, TICK_RATE};
use shared::items::{HOTBAR_SLOTS, SLOT_NONE};
use client_core::messages::ServerMessage;
use shared::protocol::{BURNING, DAMAGE_FIRE, DAMAGE_PARTS, DAMAGE_WHEELS, FLAG_WRECKED, WHEEL_GONE, DAMAGE_TURRET, FLAG_DEAD, OBJ_BUILDING, OBJ_LINE, OBJ_TREE, TURRET_GONE};
use shared::terrain::Bowl;
use vkengine::effects;
use shared::quant::from_mrad;
use shared::vehicles::vehicle_def;
use shared::armor;
use crate::turret::{self, Lay};
use shared::quat::{NO_TURN, about_y, times, undone};
use client_core::titan::{Footing, Limbs, Part, PilotHand, fists_from_hands, posed};
use shared::quant::from_cm_i16;
use std::collections::HashMap;
use vkengine::rig::Affine;
use shared::world::Manifest;
use std::f32::consts::{PI, TAU};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use crate::models::{self, Models};
use crate::spin;
use client_core::others;
use vkengine::engine::{Body, Config, Engine, Eye, Figure, Finish, MAX_JOINTS, Moving, Overlay, Scar, Scene};
use vkengine::gpu::Gpu;
use vkengine::light::Light;
use vkengine::maths;
use vkengine::passes::COLOUR_FORMAT;
use vkengine::resolution::Resolution;
use vkengine::world::{Grid, Streamer, ground_height};

/// The eye buffers' sizes against the size the runtime recommends, the largest last, which is the
/// design target the spike's sweep settled on: a frame is drawn at the largest the GPU has time for
/// (`vkengine::resolution`). Each is a swapchain of its own, since a foveation map is laid over a whole
/// image and would be off its middle in a part of one.
const EYE_SCALES: [f32; 3] = [0.9, 1.05, 1.2];
/// What a frame's two passes may cost on the GPU before the eyes are drawn smaller, milliseconds: of
/// the 11.1 ms of a frame at 90 Hz, the compositor wants its own share after them.
pub const BUDGET: f32 = 9.0;
/// How long the waves take to come round again, seconds (`shared::waves::LOOP_SECONDS`). With a
/// server joined the waves' clock is its tick; flying about alone it is the time since the start.
const WAVES_LOOP: f32 = 64.0;
/// The most pieces of a building heard landing in one frame: a blast's land together.
const LANDINGS_HEARD: usize = 3;
/// How long a vehicle that has caught fire throws embers hard before it settles to a steady burn,
/// seconds (`BURST_SECONDS` in the browser's `vehiclesmoke.ts`).
const PLUME_BURST: f32 = 6.0;
/// The foveation (an index into `FOVEATIONS`, high).
const FOVEATION: usize = 3;
/// The vertices and indices the arena holds: 80 MB and 48 MB.
const VERTICES: u32 = 4 << 20;
const INDICES: u32 = 12 << 20;
/// A round that lands no higher than this over the ground, metres, struck earth and not something hard.
const SOFT_OVER: f32 = 0.4;
/// How fast the sticks fly the player along the ground and up and down, m/s.
const FLY: f32 = 12.0;
const RISE: f32 = 6.0;
/// How far a push of the right stick turns the player, radians, and how far it must be pushed.
const TURN: f32 = std::f32::consts::PI / 6.0;
const PUSHED: f32 = 0.7;
/// How high over the ground the floor of the play area starts, metres.
const START_HEIGHT: f64 = 0.0;

/// The wind that carries smoke, m/s: a light air out of the west, until the game's own wind is read.
const WIND: [f32; 3] = [1.1, 0.0, 0.4];
/// The kick of a round fired, as the right controller gives it: how long, seconds, and how hard, 0 to 1.
const KICK: (f32, f32) = (0.04, 0.8);

/// Ticks stepped in one frame at most: after a stall the soldier does not run to catch up.
const MOST_TICKS: u32 = 4;

/// What to show.
pub struct Options {
    /// The directory holding the world's `world.msgpack` and `tiles/`.
    pub dir: PathBuf,
    /// Where the player starts, metres; the world's first spawn without it.
    pub at: Option<[f64; 2]>,
    /// Draw from a fixed place whatever the head does, so the cost can be read with the headset on a desk.
    pub still: bool,
    /// The time of day, 0 to 1 from midnight.
    pub time: f32,
    /// The kinds, in the order of the engine's `Stats::of`, to leave out every other second, saying so
    /// in the log: what they cost, measured in one run. The GPU's clock wanders too much between runs.
    /// The last three are looks left plain (`Engine::hidden`).
    pub compare: [bool; vkengine::engine::HIDDEN],
    /// What a frame's passes may cost on the GPU before the eyes are drawn smaller, milliseconds.
    pub budget: f32,
    /// A server to join: the player is then a soldier in its game. With none they fly through the
    /// world alone.
    pub server: Option<Server>,
    /// The right stick walks (pressed, it runs), the left stick is not read, and nothing turns the
    /// play area: the player turns with their body.
    pub one_stick: bool,
    /// For a headset lying on a desk: once landed the app presses the button that gets in, and in
    /// a seat it holds the stick forward and a little to the left for six seconds in every
    /// twelve and pulls the trigger now and then, so that riding and a turret's gun are seen and
    /// measured with nobody wearing it.
    pub ride: bool,
    /// For a headset lying on a desk: once landed the app presses the button that makes its
    /// soldier an ape, and paddles its hands along the ground by itself (`rehearsed_stroke`), so that
    /// an ape's movement and its arms are seen with nobody wearing it.
    pub ape: bool,
    /// The samples a pixel of the eyes is drawn with: 4, or 2 to measure what the other two cost.
    pub samples: u32,
    /// Whether the eyes' images are subsampled where the runtime and the GPU allow it: kept at the
    /// foveation map's density, so less of each is written out of the tile.
    pub subsampled: bool,
}

/// One size the eyes can be drawn at: its swapchain and what the engine draws into it.
struct Rung {
    eyes: xr::EyeSwapchain,
    extent: vk::Extent2D,
    target: vkengine::engine::Target,
}

/// A second's frames, summed for the log.
#[derive(Default)]
struct Tally {
    frames: u32,
    cpu: f32,
    shadow: f32,
    eyes: f32,
    worst: f32,
    timed: u32,
    repeated: u32,
    /// Times the eyes' size changed.
    resized: u32,
    /// The largest correction a snapshot made to the predicted soldier, metres.
    correction: f32,
    /// The largest correction a snapshot made to the vehicle the player drives, metres.
    car: f32,
    /// How far from what the player looks at a round from the gun they train by looking would
    /// fall, metres.
    off: Option<f32>,
    /// Rounds of our own the server said were fired.
    fired: u32,
    /// Rounds anyone fired that the server told of.
    told: u32,
    /// Trees and buildings the server said were gone, cells blasted out of buildings, and craters dug.
    gone: usize,
    /// Hits the server told the player of, dealt and taken.
    hits: u32,
    /// The kind of vehicle the player rides in and which of its seats, if they ride.
    seat: Option<(u8, u8)>,
    /// As an ape in the newest frame: which hands are on something (`REACH_*`), and how fast it
    /// goes, m/s, and where each of its hands that is drawn is from between the eyes, metres along
    /// the world's axes.
    ape: Option<(u8, f32, Drawn)>,
    /// The most rounds anyone fired that were in the air in one frame.
    flying: usize,
    /// The most particles drawn in one frame.
    puffs: usize,
    /// Whether the left and the right controller were tracked in the newest frame, so their arms were drawn.
    hands: [bool; 2],
    /// Whether an eye was behind the sights of the gun in hand in the newest frame.
    sighted: bool,
    /// How far the right fist of the Titan the player pilots was, as their own prediction moves
    /// it, from where the newest snapshot had it, metres at most.
    fist: Option<f32>,
}

/// How far a sight's look is followed, metres; with nothing met its mark is drawn that far off.
const SIGHT_REACH: f32 = 400.0;
/// The share of the way from the head to what a mark lies on that the mark is drawn at, so that
/// it is in front of it and not in it.
const MARK_SHORT: f32 = 0.97;
/// How far the mark of the look and the mark of the gun reach from their middles, as a share of
/// how far off they are: a third and a little over half of a degree across.
const LOOK_MARK: f32 = 0.003;
const GUN_MARK: f32 = 0.005;

/// How long a round's fall is followed for a sight's mark, seconds, and in steps of how long.
const FALL_SECONDS: f32 = 4.0;
const FALL_STEP: f32 = 0.05;

/// Where a round that leaves `from` along `along` falls: it flies at the speed and under the
/// gravity of `arc` (m/s and m/s²), or straight with none, until `cast` (from, along, how far)
/// says how far along a stretch of its way it met something. With nothing met it is where it
/// has got to after `FALL_SECONDS`, or `SIGHT_REACH` off.
fn fallen(from: [f32; 3], along: [f32; 3], arc: Option<(f32, f32)>, cast: impl Fn([f32; 3], [f32; 3], f32) -> Option<f32>) -> [f32; 3] {
    let Some((speed, gravity)) = arc else {
        let far = cast(from, along, SIGHT_REACH).unwrap_or(SIGHT_REACH);
        return std::array::from_fn(|k| from[k] + along[k] * far);
    };
    let (mut at, mut velocity) = (from, along.map(|c| c * speed));
    for _ in 0..(FALL_SECONDS / FALL_STEP) as usize {
        let step: [f32; 3] = std::array::from_fn(|k| velocity[k] * FALL_STEP - if k == 1 { 0.5 * gravity * FALL_STEP * FALL_STEP } else { 0.0 });
        let far = step.iter().map(|c| c * c).sum::<f32>().sqrt().max(1e-6);
        let way = step.map(|c| c / far);
        if let Some(met) = cast(at, way, far) {
            return std::array::from_fn(|k| at[k] + way[k] * met);
        }
        at = std::array::from_fn(|k| at[k] + step[k]);
        velocity[1] -= gravity * FALL_STEP;
    }
    at
}

/// Where `Options::ride` holds the stick in a seat, x and y of -1 to 1: ahead at a little over
/// half, a little to the left.
const RIDE_STICK: [f32; 2] = [-0.25, 0.6];

/// How wide the dust of a breaking wall is for one cell gone, metres: it grows with the cube root of
/// the cells, up to the most.
const CRUMBLE: f32 = 0.6;
const CRUMBLE_MOST: f32 = 4.0;
/// How far a Titan's pilot ducks their head to crouch it, metres under where it was when they
/// took the seat; they are up again at 0.6 of it.
const DUCK: f32 = 0.25;
/// How far a grip is squeezed, 0 to 1, for its hand to be closed.
const SQUEEZED: f32 = 0.5;
/// How far the mark of a Titan's cannon reaches from its middle, as a share of how far off it is.
const CANNON_MARK: f32 = 0.01;

/// The hands of a pilot nobody is (`Options::ride`), `now` seconds in: the right jabs out ahead
/// of its shoulder once every two seconds, closed as it goes out, and the left is held out low to
/// the side. `head` is where the eyes are and `facing` the way the body faces, as
/// `fists_from_hands` takes them.
fn rehearsed(head: [f32; 3], facing: f32, now: f64) -> [PilotHand; 2] {
    let turn = about_y(facing);
    let out = ((now * std::f64::consts::PI).sin() as f32).max(0.0);
    let at = |v: [f32; 3]| {
        let v = maths::rotate(turn, v);
        Some(std::array::from_fn(|k| head[k] + v[k]))
    };
    [PilotHand { at: at([-0.45, -0.5, -0.2]), closed: false }, PilotHand { at: at([0.19, -0.22, -0.2 - 0.4 * out]), closed: out > 0.1 }]
}

/// The player in a seat: how the play area is held to the vehicle.
struct Riding {
    /// Where the head was in the play area when they sat down, metres from the middle of its
    /// floor, before any turn of it: the point of it that stays at the seat's head, so that
    /// leaning moves the view in the cabin.
    head: [f32; 3],
    /// The way the hull headed in the frame before, radians about +y.
    heading: f32,
    /// The way the head faced in the play area when they sat down, radians about +y before any
    /// turn of it: the way a Titan's pilot's body is taken to face, which its shoulders are
    /// measured by.
    facing: f32,
    /// How the hull was turned in the frame before.
    hull: [f32; 4],
    /// They pilot a Titan: its fists are their hands, and its cockpit stays level.
    pilot: bool,
}

/// Runs until the runtime ends the session or `alive` says the app is going away.
///
/// # Errors
///
/// Fails if the world cannot be read, or OpenXR or Vulkan cannot be set up.
/// Where each of an ape's own hands that is drawn is, metres.
type Drawn = [Option<[f32; 3]>; 2];

/// How many times longer an ape's arm is than its player's: the ape's hand is this many times as far
/// from the player's neck as their own hand is. Stood upright with their arms hanging, a player's
/// hands are then on the ground, and a swing of the arm moves the ape that much further and faster.
const APE_ARM: f32 = 1.35;
/// How far under the eyes the neck that an ape's arms are lengthened from is, metres.
const APE_NECK: f32 = 0.2;

/// A point of the play area in the world: the area's `floor` and the point as the area is turned.
fn pose_eyes(floor: [f64; 3], at: [f32; 3]) -> [f64; 3] {
    [floor[0] + f64::from(at[0]), floor[1] + f64::from(at[1]), floor[2] + f64::from(at[2])]
}

/// Both of an ape's hands `tick` ticks into a steady paddling that nobody's hands make
/// (`Options::ape`), a stroke every 36 ticks: down to the ground ahead, back along it, and up and
/// forward again through the air. Metres from the middle of its capsule, ahead being -z.
fn rehearsed_stroke(tick: u32) -> [[f32; 3]; 2] {
    let angle = (tick % 36) as f32 / 36.0 * std::f32::consts::TAU;
    let (y, z) = (-0.53 - 0.12 * angle.sin(), -0.25 - 0.27 * angle.cos());
    [[-0.3, y, z], [0.3, y, z]]
}

pub fn run<P: oxr::PlatformInfo>(platform: &P, options: Options, mut alive: impl FnMut() -> bool) -> Result<()> {
    let dir = options.dir.clone();
    let read = move |path: &str| -> Result<Vec<u8>> {
        let file = dir.join(path);
        std::fs::read(&file).with_context(|| format!("reading {}", file.display()))
    };
    let manifest = Manifest::decode(&read("world.msgpack")?).context("decoding world.msgpack")?;
    let grid = Grid::of(&manifest);
    let [x, z] = options.at.unwrap_or_else(|| manifest.spawns.first().map_or([0.0, 0.0], |s| [f64::from(s[0]) / 100.0, f64::from(s[1]) / 100.0]));
    // Where the middle of the play area's floor is in the world, and how far the player has turned.
    let mut floor = [x, ground_height(&manifest, &read, x, z)? + START_HEIGHT, z];
    let mut yaw = 0.0f32;
    log::info!("world {} tiles, starting at {x:.0}, {z:.0}, {:.1} m up", manifest.tiles.len(), floor[1]);

    let (instance, foveation, _) = xr::instance(platform)?;
    let system = instance.system(oxr::FormFactor::HEAD_MOUNTED_DISPLAY)?;
    let blend = instance.enumerate_environment_blend_modes(system, VIEW_TYPE)?[0];
    let requirements = instance.graphics_requirements::<oxr::Vulkan>(system)?;
    if requirements.min_api_version_supported > oxr::Version::new(1, 1, 0) {
        bail!("the runtime wants Vulkan {}", requirements.min_api_version_supported);
    }
    let made = unsafe { xr::device(&instance, system, foveation)? };
    // The engine leaves a device it did not make standing: these are destroyed last.
    let (vk_instance, device) = (made.instance.clone(), made.device.clone());
    let (session, mut frame_wait, mut frame_stream) = unsafe {
        instance.create_session::<oxr::Vulkan>(
            system,
            &oxr::vulkan::SessionCreateInfo { instance: made.instance.handle().as_raw() as _, physical_device: made.physical.as_raw() as _, device: made.device.handle().as_raw() as _, queue_family_index: made.queue_family, queue_index: 0 },
        )?
    };
    let stage = match session.create_reference_space(oxr::ReferenceSpaceType::STAGE, oxr::Posef::IDENTITY) {
        Ok(space) => space,
        Err(_) => {
            let down = oxr::Posef { orientation: oxr::Quaternionf::IDENTITY, position: oxr::Vector3f { x: 0.0, y: -1.6, z: 0.0 } };
            session.create_reference_space(oxr::ReferenceSpaceType::LOCAL, down)?
        }
    };

    let actions = instance.create_action_set("world", "World", 0)?;
    let fly = actions.create_action::<oxr::Vector2f>("fly", "Walk or fly", &[])?;
    let turn = actions.create_action::<oxr::Vector2f>("turn", "Turn and rise", &[])?;
    let run = actions.create_action::<bool>("run", "Run", &[])?;
    let jump = actions.create_action::<bool>("jump", "Jump", &[])?;
    let fire = actions.create_action::<bool>("fire", "Fire", &[])?;
    let reload = actions.create_action::<bool>("reload", "Reload", &[])?;
    let board = xr::Button(actions.create_action::<bool>("board", "Get in or out", &[])?);
    let next = xr::Button(actions.create_action::<bool>("next", "Next in the hotbar", &[])?);
    let measure = xr::Button(actions.create_action::<bool>("measure", "Measure the ape's height again", &[])?);
    let sides = [instance.string_to_path("/user/hand/left")?, instance.string_to_path("/user/hand/right")?];
    let grip = actions.create_action::<oxr::Posef>("grip", "Palms", &sides)?;
    let aim = actions.create_action::<oxr::Posef>("aim", "Where the hands point", &sides)?;
    let squeeze = actions.create_action::<f32>("squeeze", "Close a hand", &sides)?;
    let kick = actions.create_action::<oxr::Haptic>("kick", "A gun's kick", &[])?;
    let thump = actions.create_action::<oxr::Haptic>("thump", "A hit taken", &[])?;
    instance.suggest_interaction_profile_bindings(
        instance.string_to_path("/interaction_profiles/oculus/touch_controller")?,
        &[
            oxr::Binding::new(&fly, instance.string_to_path("/user/hand/left/input/thumbstick")?),
            oxr::Binding::new(&turn, instance.string_to_path("/user/hand/right/input/thumbstick")?),
            oxr::Binding::new(&run, instance.string_to_path(if options.one_stick { "/user/hand/right/input/thumbstick/click" } else { "/user/hand/left/input/thumbstick/click" })?),
            oxr::Binding::new(&jump, instance.string_to_path("/user/hand/left/input/x/click")?),
            oxr::Binding::new(&fire, instance.string_to_path("/user/hand/right/input/trigger/value")?),
            oxr::Binding::new(&reload, instance.string_to_path("/user/hand/right/input/a/click")?),
            oxr::Binding::new(&board.0, instance.string_to_path("/user/hand/left/input/y/click")?),
            oxr::Binding::new(&next.0, instance.string_to_path("/user/hand/right/input/b/click")?),
            // The left stick's click whichever stick walks: it is the stick's tilt that `--one-stick` leaves unread.
            oxr::Binding::new(&measure.0, instance.string_to_path("/user/hand/left/input/thumbstick/click")?),
            oxr::Binding::new(&squeeze, instance.string_to_path("/user/hand/left/input/squeeze/value")?),
            oxr::Binding::new(&squeeze, instance.string_to_path("/user/hand/right/input/squeeze/value")?),
            oxr::Binding::new(&grip, instance.string_to_path("/user/hand/left/input/grip/pose")?),
            oxr::Binding::new(&grip, instance.string_to_path("/user/hand/right/input/grip/pose")?),
            oxr::Binding::new(&aim, instance.string_to_path("/user/hand/left/input/aim/pose")?),
            oxr::Binding::new(&aim, instance.string_to_path("/user/hand/right/input/aim/pose")?),
            oxr::Binding::new(&kick, instance.string_to_path("/user/hand/right/output/haptic")?),
            oxr::Binding::new(&thump, instance.string_to_path("/user/hand/left/output/haptic")?),
            oxr::Binding::new(&thump, instance.string_to_path("/user/hand/right/output/haptic")?),
        ],
    )?;
    session.attach_action_sets(&[&actions])?;
    // Where each controller's palm is and the way it points, the left hand's first.
    let palms = [sides[0], sides[1]].map(|side| grip.create_space(&session, side, oxr::Posef::IDENTITY));
    let aims = [sides[0], sides[1]].map(|side| aim.create_space(&session, side, oxr::Posef::IDENTITY));
    let controllers: Vec<(oxr::Space, oxr::Space)> = palms.into_iter().zip(aims).map(|(palm, aim)| Ok((palm?, aim?))).collect::<Result<_>>()?;

    // The eyes' swapchains, one a size, foveated if the runtime hands out the maps.
    let views = instance.enumerate_view_configuration_views(system, VIEW_TYPE)?;
    let extents = EYE_SCALES.map(|scale| vk::Extent2D {
        width: ((views[0].recommended_image_rect_width as f32 * scale) as u32).min(views[0].max_image_rect_width),
        height: ((views[0].recommended_image_rect_height as f32 * scale) as u32).min(views[0].max_image_rect_height),
    });
    let mut foveated = made.foveated;
    // Subsampled images need the runtime to pass the flag on and the GPU to take both eyes' layers.
    let mut subsampled = foveated && options.subsampled && made.subsamples && instance.exts().meta_vulkan_swapchain_create_info.is_some();
    let mut swapchains = Vec::new();
    for extent in extents {
        swapchains.push(match unsafe { xr::eye_swapchain(&session, extent, COLOUR_FORMAT, foveated, subsampled) } {
            Err(e) if e.is::<NoMap>() && swapchains.is_empty() => {
                log::warn!("{e}: drawing without foveation");
                foveated = false;
                subsampled = false;
                unsafe { xr::eye_swapchain(&session, extent, COLOUR_FORMAT, false, false)? }
            }
            made => made?,
        });
    }
    if foveated {
        for eyes in &swapchains {
            foveate(&session, &eyes.swapchain, FOVEATIONS[FOVEATION])?;
        }
    }
    log::info!("eyes {} to {}×{}, foveation {}", extents[0].width, extents[EYE_SCALES.len() - 1].width, extents[EYE_SCALES.len() - 1].height, if foveated { FOVEATIONS[FOVEATION].2 } else { "off" });

    let samples = if options.samples == 2 { vk::SampleCountFlags::TYPE_2 } else { vk::SampleCountFlags::TYPE_4 };
    log::info!("{} samples a pixel, images {}", samples.as_raw(), if subsampled { "subsampled" } else { "whole" });
    let tiles = made.tiles;
    let gpu = unsafe { Gpu::adopt(made.instance, made.physical, made.device, made.queue_family) };
    let mut engine = unsafe { Engine::new(gpu, Config { tile_size: grid.size as f32, ground_side: grid.ground_side(), vertices: VERTICES, indices: INDICES, foveated, samples, subsampled })? };
    let (mut rungs, mut image_views) = (Vec::new(), Vec::new());
    for (eyes, extent) in swapchains.into_iter().zip(extents) {
        unsafe {
            let view = |image: &vk::Image, format: vk::Format| engine.gpu.eyes_view(*image, format, vk::ImageAspectFlags::COLOR);
            let colours = eyes.images.iter().map(|image| view(image, COLOUR_FORMAT)).collect::<Result<Vec<_>>>()?;
            let maps = eyes.maps.iter().map(|image| view(image, vk::Format::R8G8_UNORM)).collect::<Result<Vec<_>>>()?;
            let target = engine.target(extent, &colours, foveated.then_some(&maps[..]))?;
            image_views.extend([colours, maps].concat());
            rungs.push(Rung { eyes, extent, target });
        }
    }
    if tiles {
        let framebuffers: Vec<_> = rungs.iter().filter_map(|rung| Some((rung.extent, *rung.target.framebuffers().first()?))).collect();
        unsafe { xr::hint_tiles(&session, &engine.gpu.instance, &engine.gpu.device, &framebuffers) };
    }
    let mut resolution = Resolution::new(&extents.map(|e| (e.width * e.height) as f32), options.budget);
    // Frames whose times are still those of the size before a change.
    let mut stale = 0u32;
    let mut streamer = Streamer::new(&manifest, Box::new(read));

    // The models of what moves, from beside the world's files, if there is a game to see them in.
    let mut models = if options.server.is_some() { Models::load(&mut engine, &options.dir.with_file_name("models")) } else { Models::default() };
    let mut gunfire = Fire::new(&mut engine)?;
    let mut harm = Harm::new(&mut engine)?;
    // What the left wrist tells the player of themselves, and the world's map it shows, if the
    // world's map tiles were pushed beside its files.
    let mut wrist = wrist::Wrist::default();
    let mut map = vkengine::map::Map::open(&options.dir).map_err(|error| log::warn!("no map on the wrist: {error:#}")).ok();
    // What has become of each soldier in sight, and the pieces of them thrown about.
    let mut fates = gibs::Fates::default();
    let mut gibs = gibs::Gibs::default();
    let mut bleeds = gibs::Bleeds::default();
    let mut dolls = ragdoll::Dolls::default();
    let mut grips = crate::grip::Grips::default();
    let mut notice = crate::notice::Notice::default();
    let mut measuring = crate::notice::Measuring::default();
    // What cars have lost: the wear of each, and the pieces thrown off them.
    let mut wears = wear::Wears::default();
    let mut wreckage = vkengine::debris::Debris::default();
    // Where rounds have marked vehicles.
    let mut hull_marks = hull::HullMarks::default();
    let mut flinch = flinch::Flinch::default();
    // What is heard, from the recordings beside the world's files, in a game.
    let mut sound = options.server.is_some().then(|| Sound::speaking(&options.dir.with_file_name("sfx")));
    engine.particles.wind = WIND;
    let mut bodies: Vec<Body> = Vec::new();
    let (mut figures, mut joints): (Vec<Figure>, Vec<Affine>) = (Vec::new(), Vec::new());
    // Which of a frame's figures are the player's own arms and gun, and where each one's origin is
    // from between the eyes, metres along the world's axes.
    let mut own: Vec<(usize, [f32; 3])> = Vec::new();
    let mut scars: Vec<Scar> = Vec::new();
    // The game, if a server is to be joined: its sessions run on a runtime of their own, and the
    // soldier is predicted in the same world's files.
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
    let started = Instant::now();
    let mut link = match &options.server {
        Some(server) => {
            let world = World::open(Box::new(DirSource(options.dir.clone())))?;
            log::info!("joining {server:?}");
            // Where `--at` starts the player is asked for as their spawn, centimetres; the server
            // picks one of the world's when that place will not do, or none is asked for.
            let spawn = options.at.map_or(String::new(), |[x, z]| format!("&spawn={:.0},{:.0}", x * 100.0, z * 100.0));
            Some(Link::new(world, server.clone(), &format!("name=Quest&ape=1{spawn}"), runtime.handle().clone(), 0.0))
        }
        None => None,
    };
    let mut standing = Standing::Connecting;
    let mut failure: Option<String> = None;
    // The time not yet stepped as ticks, seconds, and when the last frame was.
    let mut unstepped = 0.0f32;
    let mut last_frame = Instant::now();
    let mut events = oxr::EventDataBuffer::new();
    let mut running = false;
    let mut tally = Tally::default();
    let mut since = Instant::now();
    let mut last_display: Option<i64> = None;
    let mut turning = false;
    let mut riding: Option<Riding> = None;
    // The `BUTTON_*` pressed since the last tick's input went out, which the next carries once.
    let mut taps = 0u32;
    // When `Options::ride` last pressed the button that gets in, seconds.
    let mut asked = f64::NEG_INFINITY;
    // How the play area leans and pitches, over its turn about +y: as the hull does in a seat, and
    // not at all on foot.
    let mut lean = NO_TURN;
    // The hotbar's slot in hand.
    let mut slot = 0u8;
    // An ape (docs/APE.md). The point of the play area that is at the middle of its capsule, metres
    // before any turn: under the head as the soldier became an ape, as far under the eyes as an
    // ape's middle is, so that an ape's low eyes are where the player's are however tall they stand
    // or sit. It stays there while they are an ape, so a hand held still in the room is still in
    // the world.
    let mut anchor = [0.0f32; 3];
    // Where each hand was last tracked from the middle of the capsule, along the world's axes, metres.
    let mut reach = [[-0.35, -0.2, 0.0], [0.35, -0.2, 0.0]];
    // Since when the trigger that makes an ape has been held, seconds, and whether that press has
    // been sent.
    // The ticks `Options::ape` has paddled.
    let mut strokes = 0u32;
    // Whether a Titan's pilot has their head ducked, and the way each Titan's feet point.
    let mut ducked = false;
    // The sessions the link had forgotten when the streamer last forgot what was gone.
    let mut forgotten = 0;
    // Whether this session's first `Destroyed`, its catch-up of what was gone before it joined, has
    // come: only what is felled after that falls.
    let mut caught_up = false;
    let mut footings: HashMap<u32, Footing> = HashMap::new();
    // How far each vehicle's wheels and rotors have turned.
    let mut turnings: HashMap<u32, spin::Turning> = HashMap::new();
    // Each hurt vehicle's puffs of smoke not yet made, and how long it has burned, seconds.
    let mut plumes: HashMap<u32, (f32, f32)> = HashMap::new();
    // The vehicle nearest the player in the frame before, x and z, which `Options::ride` walks to.
    let mut nearest: Option<[f64; 2]> = None;
    'main: loop {
        if !alive() {
            let _ = session.request_exit();
            break;
        }
        while let Some(event) = instance.poll_event(&mut events)? {
            match event {
                oxr::Event::SessionStateChanged(e) => {
                    log::info!("session {:?}", e.state());
                    match e.state() {
                        oxr::SessionState::READY => {
                            session.begin(VIEW_TYPE)?;
                            running = true;
                            settle(&instance, &session, REFRESH);
                        }
                        // The headset has been put on, by somebody taller or shorter perhaps.
                        oxr::SessionState::FOCUSED => measuring.worn(started.elapsed().as_secs_f64()),
                        oxr::SessionState::STOPPING => {
                            session.end()?;
                            running = false;
                        }
                        oxr::SessionState::EXITING | oxr::SessionState::LOSS_PENDING => break 'main,
                        _ => {}
                    }
                }
                oxr::Event::InstanceLossPending(_) => break 'main,
                _ => {}
            }
        }
        if !running {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }

        let state = frame_wait.wait()?;
        let began = Instant::now();
        frame_stream.begin()?;
        let period = state.predicted_display_period.as_nanos().max(1);
        if let Some(last) = last_display.replace(state.predicted_display_time.as_nanos()) {
            tally.repeated += ((state.predicted_display_time.as_nanos() - last) as f32 / period as f32 - 1.0).round().max(0.0) as u32;
        }
        if !state.should_render {
            frame_stream.end(state.predicted_display_time, blend, &[])?;
            continue;
        }

        let (_, mut located) = session.locate_views(VIEW_TYPE, state.predicted_display_time, &stage)?;
        // The compositor is told where the head really is, so the fixed view stays in front of it
        // rather than being reprojected off to one side (a headset on a desk then shows black).
        let shown = [located[0].pose, located[1].pose];
        if options.still {
            // Level, 1.6 m up, the eyes as far apart as the headset's: the cost does not depend on the head.
            let (a, b) = (located[0].pose.position, located[1].pose.position);
            let half = ((b.x - a.x).powi(2) + (b.y - a.y).powi(2) + (b.z - a.z).powi(2)).sqrt() * 0.5;
            for (i, eye) in located.iter_mut().enumerate().take(2) {
                eye.pose = oxr::Posef { orientation: oxr::Quaternionf::IDENTITY, position: oxr::Vector3f { x: if i == 0 { -half } else { half }, y: 1.6, z: 0.0 } };
            }
        }

        // The sticks: the left flies the way the head faces, the right turns in steps and rises.
        session.sync_actions(&[(&actions).into()])?;
        let stick = |action: &oxr::Action<oxr::Vector2f>| action.state(&session, oxr::Path::NULL).map_or([0.0, 0.0], |s| [s.current_state.x, s.current_state.y]);
        // From a fixed place nothing moves, whatever a stick lying on the desk says.
        let (flown, turn_stick) = match (options.still, options.one_stick) {
            (true, _) => ([0.0; 2], [0.0; 2]),
            (false, true) => (stick(&turn), [0.0; 2]),
            (false, false) => (stick(&fly), stick(&turn)),
        };
        // A Titan's pilot turns the Titan with it instead.
        let piloting = riding.as_ref().is_some_and(|sat| sat.pilot);
        if turn_stick[0].abs() > PUSHED && !turning && !piloting {
            yaw -= TURN * turn_stick[0].signum();
        }
        turning = turn_stick[0].abs() > PUSHED * 0.5;
        let facing = times(lean, about_y(yaw));
        let pose = |i: usize| {
            let (o, p) = (located[i].pose.orientation, located[i].pose.position);
            (times(facing, [o.x, o.y, o.z, o.w]), maths::rotate(facing, [p.x, p.y, p.z]))
        };
        let seconds = period as f32 * 1e-9;
        engine.particles.advance(seconds);
        let ahead = maths::rotate(pose(0).0, [0.0, 0.0, -1.0]);
        let length = ahead[0].hypot(ahead[2]).max(1e-3);
        let (ax, az) = (ahead[0] / length, ahead[2] / length);
        let mut waves = started.elapsed().as_secs_f32() % WAVES_LOOP;
        bodies.clear();
        figures.clear();
        joints.clear();
        own.clear();
        scars.clear();
        if let Some(link) = &mut link {
            // On foot: the soldier walks the way the head faces, a tick at a time, and the floor of the
            // play area goes with their feet.
            let now = started.elapsed().as_secs_f64();
            let elapsed = last_frame.elapsed().as_secs_f32();
            last_frame = Instant::now();
            let now_standing = link.pump(now).clone();
            if now_standing != standing {
                log::info!("link: {now_standing:?}");
                standing = now_standing;
            }
            if link.failure != failure {
                failure.clone_from(&link.failure);
                log::info!("link: no session, {}", failure.as_deref().unwrap_or("for no reason given"));
            }
            let pressed = |action: &oxr::Action<bool>| !options.still && action.state(&session, oxr::Path::NULL).is_ok_and(|s| s.current_state);
            // The slots in turn, and after the last of them empty hands.
            if !options.still && next.pressed(&session) {
                slot = if slot == SLOT_NONE { 0 } else if usize::from(slot) + 1 >= HOTBAR_SLOTS { SLOT_NONE } else { slot + 1 };
            }
            // The player is an ape (APE.md), alive and no ghost, and is on its hands unless it
            // sits, hangs under its canopy or swims. The prediction's own word for that is stale
            // in a seat and while dead, when nothing puts it right.
            let head = pose(0).1;
            let seated = link.client.own.as_ref().is_some_and(|own| own.seated.is_some());
            let bodied = link.client.own.as_ref().is_some_and(|own| own.flags.as_ref().is_none_or(|flags| flags.flags & FLAG_DEAD == 0 && !matches!(flags.stance, STANCE_GHOST | STANCE_FORM)));
            let is_ape = bodied && !seated && link.client.predictor.state.ape.is_some();
            // An ape's hands are the controllers, from the middle of its capsule. Off its hands
            // they are sent too, for where they start when it is on them again.
            let between = {
                let (a, b) = (located[0].pose.position, located[1].pose.position);
                [(a.x + b.x) * 0.5, (a.y + b.y) * 0.5, (a.z + b.z) * 0.5]
            };
            // The play area hangs on the ape by where the head is when it comes onto its hands.
            // That is measured again when the headset is put on and when the left stick is
            // pressed, for a player of another height, or one who has walked off from their ape.
            if !options.still && measure.pressed(&session) {
                measuring.asked(now);
            }
            let measured = measuring.due(now) && is_ape;
            if !is_ape || measured {
                anchor = [between[0], between[1] - APE_EYE_HEIGHT, between[2]];
            }
            if measured {
                notice.show("HEIGHT SET", now);
                let felt = oxr::HapticVibration::new().duration(oxr::Duration::from_nanos(60_000_000)).amplitude(0.6).frequency(oxr::FREQUENCY_UNSPECIFIED);
                let _ = thump.apply_feedback(&session, oxr::Path::NULL, &felt);
            }
            // How each tracked hand is held: its grip's axes along the world's.
            let mut palms: [Option<[[f32; 3]; 3]>; 2] = [None; 2];
            for side in 0..2 {
                let palm = controllers[side].0.locate(&stage, state.predicted_display_time).ok().filter(|palm| !options.still && palm.location_flags.contains(oxr::SpaceLocationFlags::POSITION_VALID));
                if let Some(palm) = palm {
                    let p = palm.pose.position;
                    // The ape's arm is longer than the player's: its hand is further out from the neck, the same way.
                    let neck = [between[0], between[1] - APE_NECK, between[2]];
                    let hand: [f32; 3] = std::array::from_fn(|k| neck[k] + ([p.x, p.y, p.z][k] - neck[k]) * APE_ARM);
                    reach[side] = maths::rotate(facing, [hand[0] - anchor[0], hand[1] - anchor[1], hand[2] - anchor[2]]);
                    let q = palm.pose.orientation;
                    palms[side] = Some([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|axis| maths::rotate(facing, maths::rotate([q.x, q.y, q.z, q.w], axis))));
                }
            }
            if options.ape {
                reach = rehearsed_stroke(strokes).map(|hand| maths::rotate(facing, hand));
                // Thumbs up, fingers ahead.
                palms = [Some([[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]].map(|axis| maths::rotate(facing, axis))); 2];
            }
            // What the right hand holds, turned so its barrel lies along the controller's aim. It
            // is the soldier's weapon, held as the soldier's rig holds it, with only the weapon drawn.
            let in_hand = link.client.own.as_ref().filter(|_| bodied && !seated).and_then(|own| own.flags.as_ref()).map_or(0, |flags| flags.held);
            let eyes = maths::rotate(facing, [between[0] - anchor[0], between[1] - anchor[1], between[2] - anchor[2]]);
            let mut gun = None;
            let mut weapon = None;
            tally.hands = palms.map(|palm| palm.is_some());
            if let (Some(people), Some(_), false) = (&models.people, palms[1], options.still)
                && let (Some(hands), Some([_, Some(shape)])) = (&people.hands, people.parts(KIND_SOLDIER, in_hand))
                && joints.len() + people.figures.rig.joints.len() <= MAX_JOINTS
            {
                let aim = match controllers[1].1.locate(&stage, state.predicted_display_time) {
                    Ok(aim) if aim.location_flags.contains(oxr::SpaceLocationFlags::ORIENTATION_VALID) => {
                        let o = aim.pose.orientation;
                        Some(times(facing, [o.x, o.y, o.z, o.w]))
                    }
                    // The rehearsed hands point the way the head faces.
                    _ if options.ape => Some(about_y((-ax).atan2(-az))),
                    _ => None,
                };
                if let Some(aim) = aim {
                    let pose = joints.len() as u32;
                    let held = Held { palm: [reach[1][0] - eyes[0], reach[1][1] - eyes[1], reach[1][2] - eyes[2]], aim };
                    gun = hands.place(&people.figures.rig, in_hand, None, Some(held), &mut joints);
                    weapon = Some((shape, pose));
                }
            }
            // A gun brought up so an eye is behind its sights is aimed.
            let seen_from = maths::rotate(facing, between);
            let sighted = gun.is_some_and(|gun| (0..2).any(|eye| gun.sighted(std::array::from_fn(|k| pose(eye).1[k] - seen_from[k]))));
            tally.sighted = sighted;
            // A ride nobody steers: the button that gets in, every two seconds while on the
            // ground, and then the stick held.
            // The server takes the button that gets in and out as a press for every tick's input
            // that carries it, so a press of it goes out with one tick's input alone, however long
            // the button is held.
            if !options.still && board.pressed(&session) {
                taps |= BUTTON_USE;
            }
            // In a seat the button that reloads moves to the next free seat, a seat a press.
            let reloading = reload.state(&session, oxr::Path::NULL).ok().filter(|_| !options.still);
            if seated && !piloting && reloading.is_some_and(|state| state.changed_since_last_sync && state.current_state) {
                taps |= BUTTON_RELOAD;
            }
            if options.ride && !seated && link.client.predictor.state.grounded && now - asked >= 2.0 {
                taps |= BUTTON_USE;
                asked = now;
            }
            let flown = match (options.ride && seated, now % 12.0 < 6.0) {
                (true, true) => RIDE_STICK,
                (true, false) => [0.0; 2],
                (false, _) => flown,
            };
            // A Titan's pilot: where their hands are in the play area, before any turn of it, asks
            // for its fists, and a ducked head crouches it.
            let pilot = riding.as_ref().filter(|sat| sat.pilot);
            let hands = pilot.map(|sat| {
                let eye = |i: usize| located[i].pose.position;
                let head = [(eye(0).x + eye(1).x) * 0.5, (eye(0).y + eye(1).y) * 0.5, (eye(0).z + eye(1).z) * 0.5];
                let hand = |i: usize| {
                    let palm = controllers[i].0.locate(&stage, state.predicted_display_time).ok().filter(|palm| palm.location_flags.contains(oxr::SpaceLocationFlags::POSITION_VALID));
                    PilotHand { at: palm.map(|palm| [palm.pose.position.x, palm.pose.position.y, palm.pose.position.z]), closed: squeeze.state(&session, sides[i]).is_ok_and(|state| state.current_state > SQUEEZED) }
                };
                let hands = match (options.ride, options.still) {
                    (true, _) => rehearsed(head, sat.facing, now),
                    (false, true) => [PilotHand::default(); 2],
                    (false, false) => [hand(0), hand(1)],
                };
                ducked = !options.still && head[1] < sat.head[1] - if ducked { DUCK * 0.6 } else { DUCK };
                fists_from_hands(head, hands, sat.facing, times(undone(sat.hull), about_y(yaw)))
            });
            ducked &= piloting;
            let buttons = if piloting {
                // The cannon in its fist is the mount's own trigger, which running would hold back.
                BUTTON_FIRST_PERSON
                    | if pressed(&jump) || pressed(&reload) { BUTTON_JUMP } else { 0 }
                    | if pressed(&fire) || (options.ride && now % 6.0 < 2.0) { BUTTON_ALT } else { 0 }
                    | if ducked { BUTTON_CROUCH } else { 0 }
            } else if is_ape {
                // On its hands an ape goes by them alone: a squeezed grip has its hand take hold,
                // and what the other buttons do to a soldier's legs they do not do to it.
                let closed = |side: usize| squeeze.state(&session, sides[side]).is_ok_and(|state| state.current_state > SQUEEZED);
                BUTTON_FIRST_PERSON
                    | if closed(0) { BUTTON_GRAB_LEFT } else { 0 }
                    | if closed(1) { BUTTON_GRAB_RIGHT } else { 0 }
                    | if pressed(&fire) { BUTTON_FIRE } else { 0 }
                    | if pressed(&reload) { BUTTON_RELOAD } else { 0 }
                    | if sighted { BUTTON_ALT } else { 0 }
            } else {
                // In a seat, under the canopy, in the water and as a ghost.
                BUTTON_FIRST_PERSON
                    | if pressed(&run) { BUTTON_RUN } else { 0 }
                    | if pressed(&jump) { BUTTON_JUMP } else { 0 }
                    | if pressed(&fire) || (options.ride && seated && now % 4.0 < 0.2) { BUTTON_FIRE } else { 0 }
                    | if !seated && pressed(&reload) { BUTTON_RELOAD } else { 0 }
                    | if sighted { BUTTON_ALT } else { 0 }
            };
            // With two sticks a pilot turns the Titan with either.
            let flown = if piloting { [(flown[0] + turn_stick[0]).clamp(-1.0, 1.0), flown[1]] } else { flown };
            // The muzzle from the middle of the capsule. On its hands that is the play area's
            // `anchor`; off them the capsule stands on the play area's middle, `STAND_CENTRE` over its floor.
            let barrel = gun.map(|gun| {
                let (yaw, pitch) = gun.look();
                let from = if is_ape { eyes } else { [seen_from[0], seen_from[1] - STAND_CENTRE, seen_from[2]] };
                Barrel { muzzle: [from[0] + gun.muzzle[0], from[1] + gun.muzzle[1], from[2] + gun.muzzle[2]], yaw, pitch }
            });
            // Yaw 0 faces -z, and turns to the left as it grows.
            let mut intent = Intent { barrel, strafe: flown[0], forward: flown[1], yaw: (-ax).atan2(-az), pitch: ahead[1].clamp(-1.0, 1.0).asin(), buttons, slot, hands, reach: Some(reach), ..Intent::default() };
            // A ride nobody steers walks to the nearest vehicle first, to under a Titan's hull.
            if let (true, false, Some([x, z])) = (options.ride && link.client.predictor.state.grounded, seated, nearest) {
                let (dx, dz) = ((x - floor[0]) as f32, (z - floor[2]) as f32);
                if dx.hypot(dz) > 1.5 {
                    intent = Intent { strafe: 0.0, forward: 1.0, yaw: (-dx).atan2(-dz), ..intent };
                }
            }
            nearest = None;
            unstepped = (unstepped + elapsed).min(MOST_TICKS as f32 * TICK_DT);
            while unstepped >= TICK_DT {
                unstepped -= TICK_DT;
                link.tick(Intent { buttons: intent.buttons | std::mem::take(&mut taps), ..intent }, now);
                if options.ape && link.client.predictor.state.ape.is_some() {
                    strokes += 1;
                    intent.reach = Some(rehearsed_stroke(strokes).map(|hand| maths::rotate(facing, hand)));
                }
            }
            let own_ape = link.client.predictor.state.ape.filter(|_| is_ape);
            if link.client.own.is_some() {
                let [x, y, z] = link.client.predictor.render_position(unstepped / TICK_DT, elapsed);
                floor = match own_ape {
                    // The play area's `anchor` is at the middle of the capsule of an ape on its hands.
                    Some(_) => {
                        let at = maths::rotate(facing, anchor);
                        [f64::from(x) - f64::from(at[0]), f64::from(y) - f64::from(at[1]), f64::from(z) - f64::from(at[2])]
                    }
                    None => [f64::from(x), f64::from(y - STAND_CENTRE), f64::from(z)],
                };
            }
            // The ape's hands in the world, for whoever is in them.
            let grasping: Option<[[f64; 3]; 2]> = own_ape.map(|_| {
                let middle = link.client.predictor.render_position(unstepped / TICK_DT, elapsed);
                reach.map(|hand| std::array::from_fn(|k| f64::from(middle[k]) + f64::from(hand[k])))
            });
            // The player's own arms: each hand where its controller is, or where what it is
            // pressed on stopped it. They and the gun hang from between the eyes, which is put in
            // the world once the floor is known for good (`own`): a seat moves it yet.
            if let (true, Some(apes), false) = (bodied, models.apes.as_mut(), options.still) {
                let hands = [0, 1].map(|side| {
                    let at = own_ape.filter(|ape| ape.touching & (1 << side) != 0).map_or(reach[side], |ape| ape.reach[side]);
                    let closed = squeeze.state(&session, sides[side]).map_or(0.0, |state| state.current_state);
                    palms[side].map(|grip| ape::Hand { at: [at[0] - eyes[0], at[1] - eyes[1], at[2] - eyes[2]], grip, closed })
                });
                let pose = joints.len() as u32;
                let (offset, orientation) = apes.own(intent.yaw, hands, &mut joints);
                own.push((figures.len(), offset));
                figures.push(Figure { parts: [Some(apes.figure), None], position: [0.0; 3], orientation, pose });
                if let Some((shape, pose)) = weapon {
                    own.push((figures.len(), [0.0; 3]));
                    figures.push(Figure { parts: [Some(shape), None], position: [0.0; 3], orientation: [0.0, 0.0, 0.0, 1.0], pose });
                }
                let going = link.client.predictor.state;
                tally.ape = Some((own_ape.map_or(0, |ape| ape.touching), going.knock[0].hypot(going.knock[1]).hypot(going.vy), hands.map(|hand| hand.map(|hand| hand.at))));
            }
            if link.client.clock.synced() {
                waves = (link.client.clock.tick_at(now) / f64::from(TICK_RATE) % f64::from(WAVES_LOOP)) as f32;
            }
            tally.correction = tally.correction.max(link.client.predictor.last_correction);
            // Our own rounds leave the gun in the hand as it is drawn now, not where the server's
            // ape, a little behind ours, held it.
            if let (Some(gun), Some(local)) = (gun, link.client.local_id) {
                gunfire.muzzles.insert(local, pose_eyes(floor, [seen_from[0] + gun.muzzle[0], seen_from[1] + gun.muzzle[1], seen_from[2] + gun.muzzle[2]]));
            }
            // Each round of our own that the server says left the gun is felt in the hand.
            let local = link.client.local_id;
            for round in link.client.rounds.drain(..) {
                gunfire.fired(&round);
                wrist.fired(round.shooter, [f64::from(round.x) / 100.0, f64::from(round.z) / 100.0], local, started.elapsed().as_secs_f64());
                tally.told += 1;
                if Some(round.shooter) == local {
                    let _ = kick.apply_feedback(&session, oxr::Path::NULL, &oxr::HapticVibration::new().duration(oxr::Duration::from_nanos((KICK.0 * 1e9) as i64)).amplitude(KICK.1).frequency(oxr::FREQUENCY_UNSPECIFIED));
                    tally.fired += 1;
                }
            }
            for (told, shot) in link.client.shots.drain(..) {
                gunfire.shot(told, &shot);
            }
            // What the server says is gone from the world is no longer drawn: the physics has it already.
            if link.client.forgotten != forgotten {
                forgotten = link.client.forgotten;
                streamer.forget();
                caught_up = false;
                fates.forget();
                gibs.forget();
                bleeds.forget();
                dolls.forget();
                grips.forget();
                wears.forget();
                wreckage.forget(&mut engine);
                hull_marks = hull::HullMarks::default();
                flinch = flinch::Flinch::default();
            }
            for event in link.client.events.drain(..) {
                wrist.heard(&event, link.client.local_id, now);
                match event {
                    // A hit taken shakes both hands, and a shot of one's own that landed ticks
                    // in the hand that fired it.
                    ServerMessage::Hit(hit) => {
                        let shake = harm.hit(&hit, now);
                        if let Some(sound) = &mut sound {
                            if hit.role == shared::protocol::HIT_DEALT { sound.hit(hit.kind == shared::protocol::HIT_KILL) } else { sound.hurt(f32::from(hit.amount)) }
                        }
                        let felt = oxr::HapticVibration::new().duration(oxr::Duration::from_nanos((f64::from(shake.seconds) * 1e9) as i64)).amplitude(shake.amplitude.clamp(0.0, 1.0)).frequency(oxr::FREQUENCY_UNSPECIFIED);
                        let _ = if shake.both { thump.apply_feedback(&session, oxr::Path::NULL, &felt) } else { kick.apply_feedback(&session, oxr::Path::NULL, &felt) };
                        tally.hits += 1;
                    }
                    ServerMessage::Marks(marks) => hull_marks.told(&marks.marks),
                    ServerMessage::Kill(kill) => {
                        harm.killed(&kill);
                        fates.killed(&kill);
                    }
                    ServerMessage::Destroyed(destroyed) => {
                        let news = std::mem::replace(&mut caught_up, true);
                        for object in &destroyed.objects {
                            match object.kind {
                                OBJ_TREE => streamer.fell(object.col, object.row, object.index, object.stage, f32::from(object.yaw) / 1000.0, f32::from(object.force) / 255.0, news),
                                OBJ_BUILDING => streamer.raze(object.col, object.row, object.index),
                                OBJ_LINE => streamer.broke(object.col, object.row, object.index, true),
                                _ => {}
                            }
                        }
                        tally.gone += destroyed.objects.len();
                    }
                    ServerMessage::Regrown(regrown) => {
                        for object in &regrown.objects {
                            match object.kind {
                                OBJ_TREE => streamer.fell(object.col, object.row, object.index, object.stage, 0.0, 0.0, false),
                                // A fence or a wall is mended in one go.
                                OBJ_LINE if object.stage == shared::consts::GROWN_WHOLE => streamer.broke(object.col, object.row, object.index, false),
                                _ => {}
                            }
                        }
                    }
                    ServerMessage::Carved(carved) => {
                        for building in &carved.buildings {
                            let cells = building.blasted.len() + building.fell.len();
                            let point = carved.live.then(|| building.point.map(|cm| f64::from(cm) / 100.0));
                            streamer.carve(building.col, building.row, building.index, &building.blasted, &building.fell, point);
                            if carved.live {
                                effects::crumble(&mut engine.particles, building.point.map(|cm| f64::from(cm) / 100.0), ((cells as f32).cbrt() * CRUMBLE).min(CRUMBLE_MOST));
                            }
                            tally.gone += cells;
                        }
                    }
                    // A joiner's craters are marked only: their ground comes in `Dug`.
                    ServerMessage::Cratered(cratered) if cratered.live => {
                        for crater in &cratered.craters {
                            streamer.crater(Bowl { x: crater.x, z: crater.z, radius: crater.radius, depth: crater.depth });
                        }
                        tally.gone += cratered.craters.len();
                    }
                    ServerMessage::Dug(dug) => {
                        for tile in dug.tiles {
                            streamer.dug(tile.col, tile.row, tile.runs);
                        }
                    }
                    // A building about to come down smoulders from where the blast marked it.
                    ServerMessage::Damaged(damaged) => {
                        for building in &damaged.buildings {
                            streamer.damaged(building.stage, building.mark.map(|mark| mark.map(|cm| f64::from(cm) / 100.0)));
                        }
                    }
                    ServerMessage::Healed(healed) => {
                        for tile in &healed.tiles {
                            streamer.healed(tile.col, tile.row);
                        }
                    }
                    _ => {}
                }
            }
            // Everyone else, a little behind the newest snapshot and blended between two.
            // Those on foot are posed by the soldier's rig, as what they do; the rest are rigid.
            if let Some(people) = &mut models.people {
                people.figures.begin();
            }
            if let Some(apes) = &mut models.apes {
                apes.begin();
            }
            if link.client.clock.synced() {
                let tick = link.client.clock.tick_at(now) - link.client.clock.interp_delay();
                // The rounds in the air are seen at the same moment as those who fired them.
                // In a seat the play area rides with the hull as it is drawn: the point of it the
                // head was at on sitting down stays at the seat's head, it turns as the hull turns
                // about +y, and it leans and pitches as the hull does, so that the cabin stays
                // still round the player and the horizon tilts. The turn and the lean are taken
                // up in the next frame's view.
                let mut ridden = None;
                // The vehicle the player drives is where their own prediction has it.
                let driven = link.client.driver.driving().zip(link.client.driver.pose(unstepped / TICK_DT, elapsed)).map(|(id, pose)| (id, pose.position, pose.rotation));
                tally.car = tally.car.max(link.client.driver.last_correction);
                match others::seat(&link.client.replica, tick, link.client.local_id, driven) {
                    Some(seat) => {
                        ridden = Some(seat.vehicle);
                        let raw = located[0].pose.position;
                        let pilot = seat.kind == KIND_TITAN && seat.seat == 0;
                        let sat = riding.get_or_insert_with(|| {
                            let o = located[0].pose.orientation;
                            let faced = maths::rotate([o.x, o.y, o.z, o.w], [0.0, 0.0, -1.0]);
                            let faced = (-faced[0]).atan2(-faced[2]);
                            // A pilot takes the seat facing the way the Titan does.
                            if pilot {
                                yaw = seat.heading - faced;
                            }
                            Riding { head: [raw.x, raw.y, raw.z], heading: seat.heading, facing: faced, hull: seat.orientation, pilot }
                        });
                        sat.hull = seat.orientation;
                        let anchor = maths::rotate(facing, sat.head);
                        floor = std::array::from_fn(|k| seat.head[k] - f64::from(anchor[k]));
                        let turn = (seat.heading - sat.heading + PI).rem_euclid(TAU) - PI;
                        sat.heading = seat.heading;
                        yaw += turn;
                        // A Titan leans as it walks and crouches; its cockpit stays level, for the
                        // pilot's stomach.
                        lean = if pilot { NO_TURN } else { times(seat.orientation, about_y(-seat.heading)) };
                        tally.seat = Some((seat.kind, seat.seat));
                    }
                    None => {
                        riding = None;
                        lean = NO_TURN;
                    }
                }
                // The player's own arms and gun, now that a seat has had its say on the floor.
                for &(figure, offset) in &own {
                    figures[figure].position = pose_eyes(floor, [seen_from[0] + offset[0], seen_from[1] + offset[1], seen_from[2] + offset[2]]);
                }
                tally.flying = tally.flying.max(gunfire.draw(tick, seconds, &others::in_flight(&link.client.replica, tick), &mut bodies, &mut engine.particles));
                // A round through a window breaks its pane, and one that stopped on a window marks
                // nothing else; the rest strike what they met. A blast breaks the panes round it.
                // Glass lands on the ground, or the floor, under where it is thrown.
                let physics = &link.client.world.physics;
                let under = |at: [f64; 3]| physics.cast_ray_static([at[0] as f32, at[1] as f32, at[2] as f32], [0.0, -1.0, 0.0], 60.0).map_or(at[1] - 1.0, |reach| at[1] - f64::from(reach));
                for ended in std::mem::take(&mut gunfire.ended) {
                    if streamer.glass_struck(&mut engine, ended.at, ended.from, under)? || ended.through {
                        continue;
                    }
                    // A round that ends within `SOFT_OVER` of the ground went into it; higher up
                    // it met a wall, a hull or a rock (the browser's rule, without its asphalt).
                    let at = ended.at;
                    // One's own round chips the wall it struck, here only, by what it does.
                    if let Some((shooter, item)) = ended.fired
                        && link.client.local_id == Some(shooter)
                    {
                        streamer.chipped(at, shared::items::def(item).map_or(0.0, |def| f64::from(def.damage)));
                    }
                    let soft =physics.cast_ray_static([at[0] as f32, at[1] as f32 + 0.5, at[2] as f32], [0.0, -1.0, 0.0], 0.5 + SOFT_OVER).is_some_and(|reach| reach > 0.3);
                    gunfire.strike(at, soft, &mut engine.particles);
                }
                for &(at, radius) in &gunfire.blasted {
                    streamer.glass_blast(&mut engine, at, f64::from(radius), under)?;
                }
                // Each shot, strike and blast is heard from where it was, by the head where it is now.
                if let Some(sound) = &mut sound {
                    let right = maths::rotate(pose(0).0, [1.0, 0.0, 0.0]);
                    sound.listen(Ear { position: std::array::from_fn(|k| floor[k] + f64::from(head[k])), right, ahead });
                    for event in gunfire.heard.drain(..) {
                        match event {
                            Heard::Shot { at, item } => sound.gunshot(at, item),
                            Heard::Strike { at, soft } => sound.impact(at, soft),
                            Heard::Blast { at, weapon } => sound.blast(at, weapon),
                        }
                    }
                }
                gunfire.heard.clear();
                // The gun of the vehicle the player rides in: the point it nods about and the way it
                // points, in the world, and the hull's place and turn.
                let mut bore = None;
                // The cannon in the fist of the Titan the player pilots: its muzzle in the world and
                // the way it points.
                let mut cannon = None;
                let mut turned = Vec::new();
                let mut smoking = Vec::new();
                let mut marked = Vec::new();
                let mut bled = Vec::new();
                dolls.step(&link.client.world.physics, seconds);
                for mut shown in others::shown(&link.client.replica, tick, link.client.local_id) {
                    if let Some((_, position, orientation)) = driven.filter(|(id, ..)| *id == shown.id) {
                        shown.position = position.map(f64::from);
                        shown.orientation = orientation;
                    }
                    let [x, y, z] = shown.position;
                    let flags = shown.entity.flags.clone().unwrap_or_default();
                    // An ape: on its hands, its arms bent to where the server says they are, and
                    // off them as its clips have it. A ghost is smoke, whoever it was.
                    if shown.kind == KIND_APE {
                        if matches!(flags.stance, STANCE_GHOST | STANCE_FORM) {
                            harm.ghost(shown.position, flags.stance == STANCE_FORM, seconds, &mut engine.particles);
                            continue;
                        }
                        let room = models.people.as_ref().map_or(0, |people| people.figures.rig.joints.len());
                        if let Some(apes) = models.apes.as_mut()
                            && joints.len() + apes.rig.joints.len() + room <= MAX_JOINTS
                        {
                            let told = shown.entity.reach.as_ref();
                            let stood = if told.is_some() { APE_CENTRE } else { STAND_CENTRE };
                            let height = link.client.world.physics.cast_ray_static([x as f32, y as f32, z as f32], [0.0, -1.0, 0.0], 4.0).map_or(4.0, |far| far - stood);
                            let heading = shown.entity.heading.as_ref().map_or(0.0, |heading| from_mrad(heading.yaw));
                            let dead = flags.flags & FLAG_DEAD != 0;
                            let seen = ape::Seen {
                                yaw: heading,
                                reach: told.map(|told| [[told.lx, told.ly, told.lz].map(from_cm_i16), [told.rx, told.ry, told.rz].map(from_cm_i16)]),
                                touching: told.map_or(0, |told| told.flags),
                                height,
                                hung: flags.stance == STANCE_CHUTE,
                                dead,
                            };
                            let pose = joints.len() as u32;
                            let drawn = apes.pose(shown.id, &seen, seconds, &mut joints);
                            figures.push(Figure { parts: [Some(apes.figure), None], position: [x + f64::from(drawn.offset[0]), y + f64::from(drawn.offset[1]), z + f64::from(drawn.offset[2])], orientation: drawn.orientation, pose });
                            // What it holds, in its right hand, along the way it looks.
                            if let (false, Some(people)) = (dead, &models.people)
                                && let (Some(hands), Some([_, Some(shape)])) = (&people.hands, people.parts(KIND_SOLDIER, flags.held))
                            {
                                let pitch = shown.entity.look.as_ref().map_or(0.0, |look| from_mrad(look.pitch));
                                let aim = times(about_y(heading), [(pitch * 0.5).sin(), 0.0, 0.0, (pitch * 0.5).cos()]);
                                let pose = joints.len() as u32;
                                let gun = hands.place(&people.figures.rig, flags.held, None, Some(Held { palm: drawn.palm, aim }), &mut joints);
                                figures.push(Figure { parts: [Some(shape), None], position: shown.position, orientation: [0.0, 0.0, 0.0, 1.0], pose });
                                if let Some(gun) = gun {
                                    gunfire.muzzles.insert(shown.id, [x + f64::from(gun.muzzle[0]), y + f64::from(gun.muzzle[1]), z + f64::from(gun.muzzle[2])]);
                                }
                            }
                        }
                        continue;
                    }
                    let parts = models.people.as_ref().and_then(|people| people.parts(shown.kind, flags.held));
                    if let (Some(parts), Some(people)) = (parts, models.people.as_mut()) {
                        // A ghost is not a body to see but smoke, and a frame has room for so many joints.
                        if matches!(flags.stance, STANCE_GHOST | STANCE_FORM) {
                            harm.ghost(shown.position, flags.stance == STANCE_FORM, seconds, &mut engine.particles);
                            continue;
                        }
                        if joints.len() + people.figures.rig.joints.len() > MAX_JOINTS {
                            continue;
                        }
                        // One in the player's own hands hangs from the hand, not from where the
                        // server last said that put them, and the hands feel them: a knock as
                        // they are taken, and a tremble that grows as what is pulled nears going.
                        let mine = shown.entity.gripped.as_ref().filter(|gripped| Some(gripped.ape) == link.client.local_id).zip(grasping);
                        let carried = grips.carried(shown.id, mine, shown.position);
                        let [x, y, z] = carried.map_or(shown.position, |carried| carried.at);
                        if let Some(carried) = carried.filter(|carried| carried.taken || carried.strain > 0.05) {
                            let (seconds, amplitude) = if carried.taken { (0.06, 0.6) } else { (0.03, 0.15 + 0.85 * carried.strain) };
                            let felt = oxr::HapticVibration::new().duration(oxr::Duration::from_nanos((seconds * 1e9) as i64)).amplitude(amplitude).frequency(oxr::FREQUENCY_UNSPECIFIED);
                            let _ = thump.apply_feedback(&session, oxr::Path::NULL, &felt);
                        }
                        let mut ground = link.client.world.physics.cast_ray_static([x as f32, y as f32, z as f32], [0.0, -1.0, 0.0], 4.0).map_or(y - f64::from(STAND_CENTRE), |reach| y - f64::from(reach));
                        let zombie = shown.kind == KIND_ZOMBIE;
                        let pose = joints.len() as u32;
                        // One in an ape's hands is held as they stand: they neither fall nor run as they are carried.
                        let seen = Seen::of(shown.entity, shown.velocity, zombie);
                        let seen = if shown.entity.gripped.is_some() { Seen { velocity: [0.0; 2], rising: 0.0, grounded: true, crouching: false, sliding: false, prone: false, chute: false, swim: 0, ..seen } } else { seen };
                        let stood = people.figures.pose(shown.id, &seen, seconds, &mut joints);
                        let parts = if zombie { [parts[0], None] } else { parts };
                        // What they have lost of themselves: what was lost just now is thrown from
                        // where the pose has it, and nothing lost is drawn. A body killed outright
                        // is thrown the way the blow went.
                        let dead = flags.flags & FLAG_DEAD != 0;
                        let limbs = shown.entity.limbs.as_ref().map_or(0, |limbs| limbs.lost);
                        let fated = fates.soldier(shown.id, dead, limbs, seconds);
                        // The dead lie on the ground, whatever height the server's body has.
                        let lying = if dead { ground } else { y + f64::from(stood.offset[1]) };
                        let mut position = [x + f64::from(stood.offset[0] + fated.offset[0]), lying, z + f64::from(stood.offset[2] + fated.offset[2])];
                        let mut orientation = stood.orientation;
                        let mut ragdolled = false;
                        // One knocked down, or seen to drop, falls as a ragdoll, thrown as the server
                        // or the blow throws them; the dead lie as they land, and the knocked down get up.
                        if fated.lost != gibs::ALL
                            && let Some(carriage) = &people.carriage
                        {
                            let death = ragdoll::Death { style: fated.style, yaw: fated.yaw, power: fated.power, velocity: [shown.velocity[0], 0.0, shown.velocity[1]] };
                            let thrown = shown.entity.motion.as_ref().map_or([0.0; 3], |motion| [motion.knock_x, motion.vy, motion.knock_z].map(from_cm_i16));
                            let fallen = ragdoll::Fallen { id: shown.id, dead, down: flags.stance == STANCE_DOWN, lost: limbs, at: [x, y, z], thrown };
                            let figure = ragdoll::Figure { position, orientation, palette: &mut joints[pose as usize..] };
                            let held = dolls.soldier(&link.client.world.physics, carriage, fallen, Some(death), figure);
                            if let Some((back, yaw)) = dolls.rises(shown.id) {
                                people.figures.rise(shown.id, back, yaw);
                            }
                            if held.is_none() {
                                dolls.ease(shown.id, ragdoll::Figure { position, orientation, palette: &mut joints[pose as usize..] });
                            }
                            if let Some(origin) = held {
                                position = origin;
                                orientation = NO_TURN;
                                ragdolled = true;
                                // The ground under the body where it was thrown, not where the server has it.
                                let [ox, oy, oz] = origin.map(|c| c as f32);
                                ground = link.client.world.physics.cast_ray_static([ox, oy + 0.5, oz], [0.0, -1.0, 0.0], 4.0).map_or(ground, |reach| origin[1] + 0.5 - f64::from(reach));
                            }
                        }
                        // What the other hand has of them is drawn out to it.
                        if let (false, Some((part, hand))) = (ragdolled, carried.and_then(|carried| carried.pulled))
                            && let Some(pull) = people.pulls.iter().find(|pull| pull.part == part)
                        {
                            crate::grip::draw_out(&mut joints[pose as usize..], pull, position, orientation, hand);
                        }
                        let posed = gibs::Posed { position, orientation, palette: &joints[pose as usize..], ground };
                        // Their blood when they are struck, from the part struck as the pose has it:
                        // the server says where on the body from its middle, and the body is drawn
                        // where the picture has it, not where the server had it as it was struck.
                        let falling = dolls.falling(shown.id);
                        // A ragdoll is drawn from its pelvis, the rest from the server's middle.
                        let drawn = [position[0], if ragdolled { position[1] } else { y }, position[2]];
                        let wound = shown.entity.struck.as_ref().and_then(|struck| {
                            let offset = [struck.x, struck.y, struck.z].map(from_cm_i16);
                            let near = (offset != [0.0; 3]).then(|| std::array::from_fn(|k| drawn[k] + f64::from(offset[k])));
                            gibs::wound(&people.bones, &posed, struck.part, near)
                        });
                        harm.soldier(shown.id, shown.entity, (drawn, wound, !falling), (ground, seconds), now, &mut engine.particles);
                        // Their gun's muzzle, which their next round leaves from.
                        if fated.lost & gibs::RIGHT_HAND == 0
                            && let Some(&(joint, bound)) = people.muzzles.get(&flags.held)
                            && let Some(muzzle) = posed.at(joint, bound)
                        {
                            gunfire.muzzles.insert(shown.id, muzzle);
                        }
                        if fated.thrown != 0 {
                            gibs.throw(people.pieces(shown.kind), fated.thrown, &posed, fated.yaw, fated.power, &mut engine.particles);
                        }
                        // Their stumps spray, then drip while they bleed, and a crawler smears the ground.
                        if fated.lost != gibs::ALL {
                            let wounded = gibs::Wounded { id: shown.id, limbs, severed: gibs::severed(fated.thrown), dead, posed: &posed };
                            bleeds.soldier(&wounded, &people.stumps, seconds, &mut engine.particles, &mut bled);
                        }
                        if fated.lost == gibs::ALL {
                            continue;
                        }
                        gibs::fold(&mut joints, pose as usize, &people.joint_pieces, fated.lost);
                        // A gun falls with the hand that held it.
                        let parts = if fated.lost & gibs::RIGHT_HAND != 0 { [parts[0], None] } else { parts };
                        figures.push(Figure { parts, position, orientation, pose });
                    } else if let Some(parts) = models.of(shown.kind) {
                        let position = [x, y - f64::from(parts.centre), z];
                        // Rocked by the blows it took, about the ground under it; the one the player
                        // rides is not, since the view is never shaken.
                        let half = vehicle_def(shown.kind).half_extents();
                        let pivot = [0.0, parts.centre - if shown.kind == KIND_TITAN { TITAN_RIDE_HEIGHT } else { half[1] }, 0.0];
                        let (position, orientation) = if ridden == Some(shown.id) { (position, shown.orientation) } else { flinch.pose(shown.id, position, shown.orientation, seconds) };
                        let damage = shown.entity.damage.as_ref().map(|damage| &damage.parts[..]);
                        let wrecked = shown.entity.flags.as_ref().is_some_and(|flags| flags.flags & FLAG_WRECKED != 0);
                        let mut finish = parts.worn(shown.id, damage, wrecked);
                        // Its turret and gun, trained as the newest snapshot has them. A tank whose
                        // turret has been shot off has neither.
                        let (yaw, pitch) = shown.entity.turret.as_ref().map_or((0.0, 0.0), |turret| (from_mrad(turret.yaw), from_mrad(turret.pitch)));
                        let off = !vehicle_def(shown.kind).car_wheels && shown.entity.damage.as_ref().is_some_and(|damage| damage.parts[DAMAGE_TURRET] == TURRET_GONE);
                        let lay = (!off && (parts.turret.is_some() || parts.gun.is_some())).then(|| Lay::of(parts.turret.map(|turret| turret.pivot), parts.gun.map(|gun| gun.pivot), yaw, pitch));
                        // Where rounds have marked it, and how grimy its hurt has made it all over.
                        let size = hull::size(half);
                        for blow in hull_marks.place(shown.id, size, parts.centre, &parts.surfaces, lay.as_ref()) {
                            flinch.hit(shown.id, size, pivot, blow.at, blow.way, blow.strength);
                        }
                        hull_marks.wrecked(shown.id, wrecked);
                        // A blast that went off by it, which the server marks only if it struck, soots its
                        // nearest face and rocks it.
                        for &(at, radius) in &gunfire.blasted {
                            let reach = f64::from(radius + (half[0] * half[0] + half[1] * half[1] + half[2] * half[2]).sqrt());
                            if (0..3).map(|k| (at[k] - shown.position[k]).powi(2)).sum::<f64>().sqrt() > reach {
                                continue;
                            }
                            let [qx, qy, qz, qw] = orientation;
                            let local = maths::rotate([-qx, -qy, -qz, qw], std::array::from_fn(|k| (at[k] - position[k]) as f32));
                            if let Some(blow) = hull_marks.scorch(shown.id, (local, radius), size, parts.centre, &parts.surfaces, lay.as_ref()) {
                                flinch.hit(shown.id, size, pivot, blow.at, blow.way, blow.strength);
                            }
                        }
                        marked.push(shown.id);
                        let full = f32::from(vehicle_def(shown.kind).hp);
                        let grime = match &shown.entity.health {
                            Some(health) if health.hp == 0 => 1.0,
                            Some(health) if full > 0.0 => (1.0 - f32::from(health.hp) / full).clamp(0.0, 1.0) * 0.8,
                            _ => 0.0,
                        };
                        let plain = finish;
                        finish.scars = hull_marks.scars(shown.id, hull::HULL, grime, &mut scars);
                        let further = |[nx, nz]: [f64; 2]| (nx - floor[0]).hypot(nz - floor[2]) > (x - floor[0]).hypot(z - floor[2]);
                        if shown.entity.orientation.is_some() && nearest.is_none_or(further) {
                            nearest = Some([x, z]);
                        }
                        bodies.push(Body { shape: parts.solid, position, orientation, scale: 1.0, glow: 0.0, finish });
                        // A car's wear: its lamps, panes, bumpers and doors, what came off thrown, and
                        // the dents its sides took.
                        let ground = link.client.world.physics.cast_ray_static([x as f32, y as f32, z as f32], [0.0, -1.0, 0.0], 6.0).map_or(position[1], |reach| y - f64::from(reach));
                        if let Some(kit) = &parts.wear {
                            let doors = shown.entity.doors.as_ref().map_or((0.0, 0.0, 0), |doors| (f32::from(doors.left) / 255.0, f32::from(doors.right) / 255.0, doors.gone));
                            let car = wear::Car { id: shown.id, kind: shown.kind, position, orientation, velocity: [shown.velocity[0], 0.0, shown.velocity[1]], ground, damage, doors, ridden: ridden == Some(shown.id) };
                            // Each door wears the body's marks about its hinge.
                            let door_finish = [0, 1].map(|n| kit.hinge(n).map_or(plain, |hinge| Finish { scars: hull_marks.scars_about(shown.id, hull::HULL, grime, hinge, &mut scars), ..plain }));
                            for dent in wears.car(&car, kit, parts.centre, (finish, door_finish), parts.panes, seconds, &mut wreckage, &mut bodies) {
                                hull_marks.dent(shown.id, dent.at, dent.way, dent.reach, dent.depth, &parts.surfaces);
                            }
                        } else if let Some(panes) = parts.panes.filter(|_| ridden != Some(shown.id)) {
                            // Its window panes are solid, so the vehicle the player sits in has none.
                            bodies.push(Body { shape: panes, position, orientation, scale: 1.0, glow: 0.0, finish: plain });
                        }
                        // Its wheels rolled and steered, and its rotors and propeller turned.
                        if !parts.spinners.is_empty() {
                            let spec = &vehicle_def(shown.kind).spec;
                            let steer = shown.entity.steer.as_ref();
                            let (rotor, accel) = spin::Going::rotor(shown.entity.thrust.as_ref().map(|thrust| f32::from(thrust.air) / 255.0), steer.map(|steer| f32::from(steer.throttle) / 127.0));
                            let going = spin::Going {
                                orientation,
                                velocity: shown.velocity,
                                radius: spec.wheel_radius,
                                steer: steer.map_or(0.0, |steer| f32::from(steer.steer) / 127.0),
                                lock: spec.steer_lock,
                                rotor,
                                accel,
                            };
                            let turning = turnings.entry(shown.id).or_default();
                            turning.advance(&going, spec.track_half, seconds);
                            turned.push(shown.id);
                            let car = vehicle_def(shown.kind).car_wheels;
                            for spinner in &parts.spinners {
                                // A car's hurt wheel leans out, and one shot or torn off rolls away.
                                let mut moved = turning.moved(spinner, &going);
                                if let (true, Some(slot)) = (car, spinner.slot) {
                                    if damage.is_some_and(|damage| damage[DAMAGE_WHEELS + slot] == WHEEL_GONE) {
                                        if wears.wheel_gone(shown.id, slot) {
                                            let (at, turn) = moved.on(position, orientation);
                                            let out = maths::rotate(orientation, [if slot % 2 == 0 { -1.0 } else { 1.0 }, 0.6, 0.0]);
                                            let velocity = std::array::from_fn(|k| [shown.velocity[0], 0.0, shown.velocity[1]][k] * 0.7 + out[k] * 3.0);
                                            wreckage.toss(spinner.shape, spinner.reach.clone(), at, turn, velocity, ground, plain);
                                        }
                                        continue;
                                    }
                                    wears.wheel_on(shown.id, slot);
                                    let lean = wear::camber(damage, slot);
                                    moved.turn = shared::quat::times([0.0, 0.0, (lean * 0.5).sin(), (lean * 0.5).cos()], moved.turn);
                                }
                                let (position, orientation) = moved.on(position, orientation);
                                bodies.push(Body { shape: spinner.shape, position, orientation, scale: 1.0, glow: 0.0, finish: plain });
                            }
                        }
                        // A hurt one smokes, black as it dies, and a wreck or one whose fuel is alight burns
                        // (the browser's `smoke.ts`), from over the middle of its body.
                        if let Some(health) = &shown.entity.health {
                            let limit = f32::from(vehicle_def(shown.kind).hp) * 0.4;
                            let parts_now = damage.map(|damage| armor::unpack([damage[DAMAGE_PARTS], damage[DAMAGE_PARTS + 1]]));
                            let engine_part = parts_now.map_or(armor::State::Sound, |states| states[0]);
                            let burning = health.hp == 0 || damage.is_some_and(|damage| damage[DAMAGE_FIRE] == BURNING);
                            let hurt = if f32::from(health.hp) < limit { 1.0 - f32::from(health.hp) / limit } else { -1.0 };
                            let severity = hurt.max(match (burning, engine_part) {
                                (true, _) => 1.0,
                                (false, armor::State::Gone) => 0.75,
                                (false, armor::State::Hurt) => 0.35,
                                (false, armor::State::Sound) => -1.0,
                            });
                            if severity >= 0.0 {
                                let (owed, burnt) = plumes.entry(shown.id).or_default();
                                *burnt = if burning { *burnt + seconds } else { 0.0 };
                                let fresh = 1.0 - *burnt / PLUME_BURST;
                                let vent = maths::rotate(orientation, hull_marks.vent(shown.id, lay.as_ref()).unwrap_or(parts.vent));
                                let at = std::array::from_fn(|k| position[k] + f64::from(vent[k]));
                                let seen_from = std::array::from_fn(|k| floor[k] + f64::from(head[k]));
                                let velocity = [shown.velocity[0], 0.0, shown.velocity[1]];
                                effects::plume(&mut engine.particles, at, velocity, severity, burning, fresh, seconds, owed, seen_from);
                                smoking.push(shown.id);
                            }
                        }
                        // A Titan's head and limbs, bent to where its fists and feet are: as the
                        // player's own prediction has those of the one they pilot, and for another
                        // between where the two snapshots have them.
                        if let Some(giant) = parts.giant {
                            let own = driven.filter(|(id, ..)| *id == shown.id).and_then(|_| link.client.driver.limbs(unstepped / TICK_DT));
                            let told = shown.entity.titan.as_ref().map(|now| {
                                let now = Limbs::of(now);
                                shown.was.and_then(|was| was.titan.as_ref()).map_or(now, |was| Limbs::of(was).towards(&now, shown.share))
                            });
                            if let (Some(own), Some(told)) = (own, shown.entity.titan.as_ref()) {
                                let server = [told.rx, told.ry, told.rz].map(from_cm_i16);
                                let apart = (0..3).map(|k| (own.fists[1][k] - server[k]).powi(2)).sum::<f32>().sqrt();
                                tally.fist = Some(tally.fist.map_or(apart, |most| most.max(apart)));
                            }
                            let limbs = own.or(told).unwrap_or_else(|| Limbs::hanging(orientation));
                            let footing = footings.entry(shown.id).or_default().step(orientation, limbs.step);
                            let posed = posed(&limbs, orientation, footing);
                            // The head the player looks out of is not drawn.
                            let inside = ridden == Some(shown.id);
                            for placed in posed.parts {
                                let mut put = |part: models::Moved| {
                                    let pivot = maths::rotate(placed.turn, part.pivot);
                                    let moved = turret::Moved { turn: placed.turn, offset: std::array::from_fn(|k| placed.at[k] - pivot[k]) };
                                    let (position, orientation) = moved.on(position, orientation);
                                    bodies.push(Body { shape: part.shape, position, orientation, scale: 1.0, glow: 0.0, finish });
                                };
                                match placed.part {
                                    Part::Head if inside => {}
                                    Part::Fist(side) => {
                                        put(giant.fist[side]);
                                        put(if limbs.closed[side] { giant.closed[side] } else { giant.open[side] });
                                    }
                                    part => {
                                        if let Some(part) = giant.of(part) {
                                            put(part);
                                        }
                                    }
                                }
                            }
                            if inside {
                                let (elbow, fist) = (posed.elbows[TITAN_GUN_HAND], limbs.fists[TITAN_GUN_HAND]);
                                let along: [f32; 3] = std::array::from_fn(|k| fist[k] - elbow[k]);
                                let length = along.iter().map(|c| c * c).sum::<f32>().sqrt().max(1e-3);
                                let along = along.map(|c| c / length);
                                let muzzle = maths::rotate(orientation, std::array::from_fn(|k| fist[k] + along[k] * TITAN_GUN_LENGTH));
                                cannon = Some((std::array::from_fn(|k| (position[k] + f64::from(muzzle[k])) as f32), maths::rotate(orientation, along)));
                            }
                        }
                        if let Some(lay) = lay {
                            for (on, part, moved) in [(hull::TURRET, parts.turret, lay.turret), (hull::GUN, parts.gun, lay.gun)] {
                                if let Some(part) = part {
                                    let (position, orientation) = moved.on(position, orientation);
                                    let finish = Finish { scars: hull_marks.scars(shown.id, on, grime, &mut scars), ..plain };
                                    bodies.push(Body { shape: part.shape, position, orientation, scale: 1.0, glow: 0.0, finish });
                                }
                            }
                            if ridden == Some(shown.id) {
                                let (from, _) = turret::Moved { turn: NO_TURN, offset: lay.from }.on(position, orientation);
                                bore = Some((from, maths::rotate(orientation, lay.along), shown.position, orientation));
                            }
                        }
                    }
                }
                turnings.retain(|id, _| turned.contains(id));
                hull_marks.advance(seconds, |id| marked.contains(&id));
                flinch.sweep(|id| marked.contains(&id));
                gunfire.blasted.clear();
                fates.sweep();
                bleeds.sweep();
                dolls.sweep();
                wears.sweep();
                for landed in bled {
                    let turn = engine.particles.roll(0.0, TAU);
                    harm.stain(landed.at, landed.size, turn, now);
                }
                // The pieces thrown fly and land, and stain where they come down.
                let physics = &link.client.world.physics;
                for landed in gibs.advance(seconds, &mut engine.particles, |at| physics.cast_ray_static([at[0] as f32, at[1] as f32 + 1.0, at[2] as f32], [0.0, -1.0, 0.0], 6.0).map(|reach| at[1] + 1.0 - f64::from(reach))) {
                    let turn = engine.particles.roll(0.0, TAU);
                    harm.stain(landed.at, landed.size, turn, now);
                }
                gibs.bodies(&mut bodies);
                plumes.retain(|id, _| smoking.contains(id));
                // The sight of a turret the player trains by looking: a mark of light where their
                // look meets the world, which is what the server lays the gun on (from the
                // sight's eye, `SIGHT_EYE_UP` over the turret's pivot), and a red one where a
                // round from the gun as it bears now would fall, which follows it round.
                if let (Some((kind, seat)), Some((from, along, hull, turn)), Some(vehicle)) = (tally.seat, bore, ridden)
                    && let Some(turret) = others::trained(kind).filter(|turret| usize::from(seat) == turret.seat || turret.stand_in == Some(usize::from(seat)))
                {
                    let physics = &link.client.world.physics;
                    let pivot = maths::rotate(turn, turret.pivot);
                    let eye = [hull[0] + f64::from(pivot[0]), hull[1] + f64::from(pivot[1] + SIGHT_EYE_UP), hull[2] + f64::from(pivot[2])];
                    let reach = physics.cast_ray(eye.map(|c| c as f32), ahead, SIGHT_REACH, vehicle).unwrap_or(SIGHT_REACH);
                    let looked: [f64; 3] = std::array::from_fn(|k| eye[k] + f64::from(ahead[k] * reach));
                    let fall = fallen(from.map(|c| c as f32), along, turret.arc, |from, along, far| physics.cast_ray(from, along, far, vehicle));
                    let head: [f64; 3] = std::array::from_fn(|k| floor[k] + f64::from(head[k]));
                    for (at, size, red) in [(looked, LOOK_MARK, false), (fall.map(f64::from), GUN_MARK, true)] {
                        // Drawn a little short of what it lies on, so that it is in front of it.
                        let line: [f64; 3] = std::array::from_fn(|k| at[k] - head[k]);
                        let far = line.iter().map(|c| c * c).sum::<f64>().sqrt();
                        bodies.push(gunfire.mark(std::array::from_fn(|k| head[k] + line[k] * f64::from(MARK_SHORT)), size * far as f32, red));
                    }
                    let to: [f32; 3] = std::array::from_fn(|k| fall[k] - looked[k] as f32);
                    tally.off = Some(to.iter().map(|c| c * c).sum::<f32>().sqrt());
                }
                // A Titan's cannon points where its pilot's forearm does: a red mark where a
                // round from it would fall.
                if let (Some((from, along)), Some(vehicle)) = (cannon, ridden) {
                    let physics = &link.client.world.physics;
                    let fall = fallen(from, along, Some((TITAN_ROUND_SPEED, GRAVITY)), |from, along, far| physics.cast_ray(from, along, far, vehicle));
                    let head: [f64; 3] = std::array::from_fn(|k| floor[k] + f64::from(head[k]));
                    let line: [f64; 3] = std::array::from_fn(|k| f64::from(fall[k]) - head[k]);
                    let far = line.iter().map(|c| c * c).sum::<f64>().sqrt();
                    bodies.push(gunfire.mark(std::array::from_fn(|k| head[k] + line[k] * f64::from(MARK_SHORT)), CANNON_MARK * far as f32, true));
                }
            }
        } else {
            floor[0] += f64::from((ax * flown[1] - az * flown[0]) * FLY * seconds);
            floor[2] += f64::from((az * flown[1] + ax * flown[0]) * FLY * seconds);
            if turn_stick[1].abs() > 0.3 {
                floor[1] += f64::from(turn_stick[1] * RISE * seconds);
            }
        }

        streamer.update(&mut engine, floor[0], floor[2])?;
        if let Some(map) = &mut map {
            map.follow(&mut engine, floor[0], floor[2])?;
        }
        let heard = streamer.advance(&mut engine, seconds, floor)?;
        streamer.bodies(&mut bodies);
        // What came off cars flies, lands and lies, and is heard landing as a blast's pieces are.
        let thrown = wreckage.advance(&mut engine, seconds, floor);
        wreckage.bodies(&mut bodies);
        if let Some(sound) = &mut sound {
            for landed in thrown.iter().take(LANDINGS_HEARD) {
                sound.debris(landed.at, landed.size);
            }
            for noise in heard.trees {
                sound.tree(noise);
            }
            // A blast's pieces land together: a few of them are heard.
            for landed in heard.landed.iter().take(LANDINGS_HEARD) {
                sound.debris(landed.at, landed.size);
            }
            for &(at, panes) in &heard.glass {
                sound.glass(at, panes);
            }
        }
        // What harm has left to see: the stains on the ground, and what is laid over the view.
        let mut overlay = Overlay::default();
        let mut wrist_lines: &[vkengine::hud::Line] = &[];
        let mut wrist_at = None;
        if let Some(link) = &link {
            let now = started.elapsed().as_secs_f64();
            harm.keep();
            harm.draw(now, &mut bodies);
            overlay = harm.overlay(&link.client, now, seconds, (-ahead[0]).atan2(-ahead[2]));
            // The left wrist, where the left controller is, while it is tracked.
            let (palm, aim) = &controllers[0];
            let tracked = oxr::SpaceLocationFlags::POSITION_VALID | oxr::SpaceLocationFlags::ORIENTATION_VALID;
            let located = |space: &oxr::Space| space.locate(&stage, state.predicted_display_time).ok().filter(|at| at.location_flags.contains(tracked));
            if let (Some(palm), Some(aim), false) = (located(palm), located(aim), options.still) {
                let (p, o) = (palm.pose.position, aim.pose.orientation);
                let eyes: [f32; 3] = std::array::from_fn(|k| (pose(0).1[k] + pose(1).1[k]) * 0.5);
                wrist_at = Some(wrist::hung(maths::rotate(facing, [p.x, p.y, p.z]), times(facing, [o.x, o.y, o.z, o.w]), eyes));
            }
            if wrist_at.is_some_and(|(_, _, shown)| shown > 0.0) {
                let client = &link.client;
                let own = client.own.as_ref();
                let vitals = client.vitals();
                let life = if client.ghost() {
                    wrist::Life::Ghost { left: vitals.map_or(0, |vitals| vitals.ghost), block: vitals.map_or(0, |vitals| vitals.block) }
                } else if client.dead() {
                    wrist::Life::Dead { rising: harm.feedback.rising_in(now) }
                } else {
                    wrist::Life::Alive
                };
                let trouble = match &standing {
                    Standing::Playing => None,
                    Standing::Connecting => Some("Connecting".to_owned()),
                    Standing::Reconnecting(why) => Some(format!("Reconnecting: {why}")),
                    Standing::Stopped(why) => Some(format!("Stopped: {why}")),
                };
                // The vehicle sat in, by the newest snapshot: its name and what is left of it.
                let vehicle = own.and_then(|own| own.seated.as_ref()).and_then(|seated| {
                    let (_, it) = client.replica.newest()?.iter().find(|(id, _)| *id == seated.vehicle)?;
                    let def = shared::vehicles::vehicle_def(it.kind.as_ref()?.kind);
                    Some((def.name, it.health.as_ref().map_or(1.0, |health| f32::from(health.hp) / f32::from(def.hp.max(1)))))
                });
                // The map round the player's head, held to the world on the wrist, and what it may
                // mark: everything in the newest snapshot with a place that is not in something,
                // in flight or lying to be picked up, but for wrecks.
                let others: Vec<(u32, u8, [f64; 2])> = client
                    .replica
                    .newest()
                    .into_iter()
                    .flatten()
                    .filter(|(id, it)| Some(*id) != client.local_id && it.seated.is_none() && it.projectile.is_none() && it.pickup.is_none())
                    .filter(|(_, it)| !it.flags.as_ref().is_some_and(|flags| flags.flags & FLAG_WRECKED != 0))
                    .filter_map(|(id, it)| Some((*id, it.kind.as_ref()?.kind, it.place.map(|place| [place.x, place.z].map(|c| f64::from(shared::quant::from_cm(c))))?)))
                    .collect();
                let head: [f32; 3] = std::array::from_fn(|k| (pose(0).1[k] + pose(1).1[k]) * 0.5);
                let map = wrist_at.map(|(_, orientation, _)| wrist::Around { at: [floor[0] + f64::from(head[0]), floor[2] + f64::from(head[2])], facing: [ax, az], north: wrist::north(orientation), others: &others });
                let seen = wrist::Seen {
                    hp: vitals.map_or(0, |vitals| vitals.hp),
                    parts: vitals.map_or([0; 5], |vitals| vitals.parts),
                    limbs: own.and_then(|own| own.limbs.as_ref()).map_or(0, |limbs| limbs.lost),
                    progress: vitals.map_or(0.0, |vitals| f32::from(vitals.progress) / 255.0),
                    slots: own.and_then(|own| own.hotbar.as_ref()).map(|hotbar| &hotbar.slots[..]),
                    selected: usize::from(slot),
                    life,
                    link: trouble.as_deref(),
                    vehicle,
                    map,
                };
                wrist_lines = wrist.sheet(&seen, client.local_id, now);
            }
        }
        let scene = Scene {
            origin: floor,
            eyes: std::array::from_fn(|i| {
                let (orientation, position) = pose(i);
                let fov = located[i].fov;
                Eye { position, orientation, left: fov.angle_left.tan(), right: fov.angle_right.tan(), up: fov.angle_up.tan(), down: fov.angle_down.tan() }
            }),
            light: Light::at(options.time, grid.season()),
            waves,
            overlay,
        };
        let mut drawn_at = resolution.rung();
        unsafe {
            if let Some(times) = engine.begin()? {
                if stale > 0 {
                    stale -= 1;
                } else if resolution.timed(times.shadow + times.eyes) != drawn_at {
                    drawn_at = resolution.rung();
                    stale = vkengine::engine::IN_FLIGHT as u32;
                    tally.resized += 1;
                }
                tally.shadow += times.shadow;
                tally.eyes += times.eyes;
                tally.worst = tally.worst.max(times.shadow + times.eyes);
                tally.timed += 1;
            }
        }
        let Rung { eyes, extent, target } = &mut rungs[drawn_at];
        let extent = *extent;
        let index = eyes.swapchain.acquire_image()? as usize;
        unsafe {
            let mut panels: Vec<vkengine::hud::Panel> = wrist_at
                .filter(|_| !wrist_lines.is_empty())
                .map(|(middle, orientation, fade)| vkengine::hud::Panel { position: std::array::from_fn(|k| floor[k] + f64::from(middle[k])), orientation, fade, lines: wrist_lines })
                .into_iter()
                .collect();
            // A word to the player, ahead of their eyes.
            let eye: [f32; 3] = std::array::from_fn(|k| (pose(0).1[k] + pose(1).1[k]) * 0.5);
            if let Some((middle, orientation, fade, lines)) = notice.hung(eye, ahead, started.elapsed().as_secs_f64()) {
                panels.push(vkengine::hud::Panel { position: std::array::from_fn(|k| floor[k] + f64::from(middle[k])), orientation, fade, lines });
            }
            engine.record(target, index, &scene, &Moving { bodies: &bodies, figures: &figures, joints: &joints, scars: &scars, panels: &panels })?;
            tally.puffs = tally.puffs.max(engine.stats.particles as usize);
            eyes.swapchain.wait_image(oxr::Duration::INFINITE)?;
            engine.submit()?;
        }
        eyes.swapchain.release_image()?;
        let rect = oxr::Rect2Di { offset: oxr::Offset2Di { x: 0, y: 0 }, extent: oxr::Extent2Di { width: extent.width as i32, height: extent.height as i32 } };
        let projected: Vec<_> = (0..2).map(|i| oxr::CompositionLayerProjectionView::new().pose(shown[i]).fov(located[i].fov).sub_image(oxr::SwapchainSubImage::new().swapchain(&eyes.swapchain).image_array_index(i as u32).image_rect(rect))).collect();
        frame_stream.end(state.predicted_display_time, blend, &[&oxr::CompositionLayerProjection::new().space(&stage).views(&projected)])?;

        tally.frames += 1;
        tally.cpu += began.elapsed().as_secs_f32() * 1000.0;
        if since.elapsed() >= Duration::from_secs(1) {
            let (n, timed) = (tally.frames.max(1) as f32, tally.timed.max(1) as f32);
            let (stats, (vertices, indices)) = (engine.stats, engine.arena_used());
            let comparing = options.compare.contains(&true);
            let which = match (comparing, engine.hidden == options.compare) {
                (false, _) => "",
                (true, false) => "full | ",
                (true, true) => "bare | ",
            };
            log::info!(
                "{which}{:.0} fps, {} repeated | eyes {}×{}, {} changes | cpu {:.2} ms | gpu {:.2} ms: shadow map {:.2}, eyes {:.2} (worst frame {:.2}) | {} meshes, {} triangles (ground {}, buildings {}, draped {}, water {}, trees {}); {} in the shadow map, {} triangles | {} tiles, {} being made | arena {:.0} MB",
                n / since.elapsed().as_secs_f32(),
                tally.repeated,
                extent.width,
                extent.height,
                tally.resized,
                tally.cpu / n,
                (tally.shadow + tally.eyes) / timed,
                tally.shadow / timed,
                tally.eyes / timed,
                tally.worst,
                stats.draws,
                stats.triangles,
                stats.of[0],
                stats.of[1],
                stats.of[2],
                stats.of[3],
                stats.of[4],
                stats.casters,
                stats.shadow_triangles,
                streamer.drawn(),
                streamer.pending(),
                (vertices as f32 * 28.0 + indices as f32 * 4.0) / 1e6,
            );
            if let Some((touching, speed, hands)) = tally.ape {
                log::info!("an ape going {speed:.1} m/s, {} on something, its hands drawn at {hands:.2?} from the eyes", match touching { 0 => "no hand", 1 => "the left hand", 2 => "the right hand", _ => "both hands" });
            }
            if let Some(link) = &link {
                let [x, y, z] = link.client.predictor.state.position;
                log::info!(
                    "{standing:?} | soldier at {x:.1}, {y:.1}, {z:.1} | round trip {} | largest correction {:.3} m | {} inputs unacknowledged | {} figures and bodies drawn of {} in the scene | hands {}, item {} in hand{}{}, {} rounds fired, {} told of, {} in the air and {} particles at most, {} things said to be gone, {} hits told of, health {}{}{}",
                    link.client.rtt.rtt.map_or("unknown".into(), |rtt| format!("{:.0} ms", rtt * 1000.0)),
                    tally.correction,
                    link.client.predictor.pending(),
                    stats.bodies + stats.figures,
                    link.client.replica.newest().map_or(0, Vec::len),
                    match tally.hands {
                        [true, true] => "both tracked",
                        [true, false] => "left tracked",
                        [false, true] => "right tracked",
                        [false, false] => "not tracked",
                    },
                    link.client.own.as_ref().and_then(|own| own.flags.as_ref()).map_or(0, |flags| flags.held),
                    if tally.sighted { ", aimed" } else { "" },
                    match (tally.seat, link.client.driver.driving()) {
                        (Some((kind, seat)), Some(_)) => format!(
                            ", in seat {seat} of a vehicle of kind {kind}, driving it at {:.1} m/s and put right by {:.3} m at most{}",
                            link.client.driver.speed(),
                            tally.car,
                            tally.off.map_or(String::new(), |off| format!(", its gun bearing {off:.1} m from the look"))
                                + &tally.fist.map_or(String::new(), |fist| format!(", its right fist at most {fist:.1} m from where the server last had it")),
                        ),
                        (Some((kind, seat)), None) => format!(", in seat {seat} of a vehicle of kind {kind}"),
                        (None, _) => String::new(),
                    },
                    tally.fired,
                    tally.told,
                    tally.flying,
                    tally.puffs,
                    tally.gone,
                    tally.hits,
                    link.client.vitals().map_or(0, |vitals| vitals.hp),
                    if link.client.dead() { ", dead" } else if link.client.ghost() { ", a ghost" } else { "" },
                    sound.as_mut().map_or(String::new(), |sound| {
                        let started = std::mem::take(&mut sound.started);
                        format!(", {started} sounds started, loudest {:.2}", sound.peak())
                    }),
                );
            }
            if comparing {
                engine.hidden = if engine.hidden == options.compare { [false; vkengine::engine::HIDDEN] } else { options.compare };
            }
            tally = Tally::default();
            since = Instant::now();
        }
    }

    // OpenXR lets go of the swapchain before Vulkan is torn down.
    unsafe {
        device.device_wait_idle()?;
        let mut swapchains = Vec::new();
        for rung in rungs {
            engine.free_target(rung.target);
            swapchains.push(rung.eyes);
        }
        drop(swapchains);
        for view in image_views {
            device.destroy_image_view(view, None);
        }
    }
    if let Some(link) = &mut link {
        link.quit();
        // The byes go out before the runtime is dropped.
        std::thread::sleep(Duration::from_millis(150));
    }
    drop((link, runtime));
    drop((controllers, grip, aim, kick, squeeze, fire, reload, board, next));
    drop((streamer, stage, actions, fly, turn, run, jump, frame_stream, frame_wait, session));
    unsafe {
        engine.destroy();
        device.destroy_device(None);
        vk_instance.destroy_instance(None);
    }
    log::info!("world ended");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Flat ground at height 0, as a ray meets it.
    fn ground(from: [f32; 3], along: [f32; 3], far: f32) -> Option<f32> {
        let met = -from[1] / along[1];
        (along[1] < 0.0 && met <= far).then_some(met)
    }

    #[test]
    fn a_round_fired_level_falls_short_of_where_its_barrel_points_and_one_that_flies_straight_does_not() {
        // From 2 m up, level, at 100 m/s under 20 m/s²: it is down after √0.2 s, 44.7 m out.
        let fell = fallen([0.0, 2.0, 0.0], [0.0, 0.0, -1.0], Some((100.0, 20.0)), ground);
        assert!((fell[2] + 44.7).abs() < 0.5 && fell[1].abs() < 1e-3, "{fell:?}");
        // Straight, a barrel pointed 2 m down in 100 m meets the ground 100 m out.
        let along = [0.0, -0.02f32, -1.0].map(|c| c / 1.0002f32.sqrt());
        let met = fallen([0.0, 2.0, 0.0], along, None, ground);
        assert!((met[2] + 100.0).abs() < 0.1, "{met:?}");
        // Level and straight it meets nothing, and is as far off as a sight looks.
        assert_eq!(fallen([0.0, 2.0, 0.0], [0.0, 0.0, -1.0], None, ground), [0.0, 2.0, -SIGHT_REACH]);
    }
}
