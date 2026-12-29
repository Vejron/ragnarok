//! A world on the headset, drawn by the engine (`vkengine`, QUEST.md's "The engine"): its tiles are read
//! from the app's own directory, where `scripts/quest-run.sh --world` puts them. With a server to join
//! (`--server`) the player is an ape in its game (APE.md, QUEST.md's "Playing"): `client-core`
//! predicts it, and the play area hangs on it. With none the player flies through the world alone.
//!
//! | Control | As an ape | Flying |
//! |---|---|---|
//! | The controllers | Its hands: pressed on the ground and on things they move it | |
//! | The grips | Each has its hand take hold; in a car's driver's seat, of the steering wheel's rim | |
//! | Left stick | Steers the parachute, swims, drives; up and down in a mortar's seat walks its range dial | Flies the way the head faces |
//! | Right stick, sideways | Turns in steps of 30° | The same |
//! | Right stick, up and down | | Rises and sinks |
//! | Right trigger | Fires what is in hand; a car's accelerator, where its driver has no gun | |
//! | Left trigger | A car's brake and reverse, where its driver has no gun | |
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
//! With the menu's sticks set to "Right only" the right stick does what the left does, the left is
//! not read at all, and the player turns with their body alone: for a controller whose left stick is
//! broken.
//!
//! Once a second a line goes to logcat (tag `quest`) with what a frame costs and what it drew.

use crate::xr::{self, FOVEATIONS, NoMap, REFRESH, VIEW_TYPE, foveate, settle};
use anyhow::{Context, Result, bail};
use ash::vk::{self, Handle};
use openxr as oxr;
use client_core::world::{DirSource, World};
use client_core::{Barrel, Intent, Link, Server, Standing};
use crate::{ape, loading};
use crate::menu::{Asked, Choices, Menu, SMOOTH_TURN, Sticks, Talk, drop_words};
use crate::voice;
use std::sync::Arc;
use crate::figures::{Sat, Seen};
use client_core::figure::canopy::{APE_SHOULDERS, Under};
use client_core::figure::ragdoll::Fallen;
use crate::fire::{Fire, Heard};
use crate::{cockpit, flying, gibs, hull, rams, recoil, scope, throw, wear, wrist};
use crate::sound::{Ear, Muffle, Sound};
use crate::hands::Held;
use crate::harm::Harm;
use shared::consts::{BUTTON_FOLD, KIND_SKUA_ROBOT, SKUA_ARM_DROP, SKUA_ARM_LENGTH, SKUA_ARM_PIVOT, SKUA_ARM_X, BUTTON_GRAB_LEFT, BUTTON_GRAB_RIGHT, APE_CENTRE, APE_EYE_HEIGHT, GRAVITY, KIND_APE, KIND_SUBMARINE, KIND_TITAN, TITAN_GUN_HAND, TITAN_RIDE_HEIGHT, TITAN_GUN_LENGTH, TITAN_ROUND_SPEED, BUTTON_CROUCH, SIGHT_EYE_UP, BUTTON_ALT, BUTTON_AMMO, BUTTON_CHUTE, BUTTON_FIRE, BUTTON_FIRST_PERSON, BUTTON_LAMP, BUTTON_JUMP, BUTTON_RANGE_DOWN, BUTTON_RANGE_UP, BUTTON_RELOAD, BUTTON_RUN, BUTTON_USE, KIND_ZOMBIE, PHONE_AIRDROP, STANCE_CHUTE, STANCE_DOWN, STANCE_FORM, STANCE_GHOST, STAND_CENTRE, TICK_DT, TICK_RATE};
use shared::items::{HOTBAR_SLOTS, ITEM_NONE, ItemKind, SLOT_NONE, def};
use client_core::messages::ServerMessage;
use shared::protocol::{is_drone, DAMAGE_FRONT, FLAG_LAMP, FLAG_RELOADING, THRUST_LIFT, THRUST_LOW_ROTOR, BURNING, DAMAGE_FIRE, DAMAGE_PARTS, DAMAGE_WHEELS, FLAG_WRECKED, WHEEL_GONE, DAMAGE_TURRET, FLAG_DEAD, FLAG_GROUNDED, OBJ_BUILDING, OBJ_LINE, OBJ_TREE, TURRET_GONE};
use looks::footfall::{SMASHED, STEP_FELT, STEP_SHAKE, step_dust};
use worldmesh::ground::surface::SURFACE_GRASS;
use shared::terrain::Bowl;
use vkengine::effects;
use shared::quant::from_mrad;
use shared::vehicles::vehicle_def;
use shared::vehicles::titan::{TITAN_SLAM_FULL, TITAN_SLAM_RADIUS, TITAN_SLAM_RADIUS_FULL, TITAN_SLAM_SPEED};
use shared::armor;
use crate::turret::{self, Lay};
use shared::quat::{NO_TURN, about_y, times, undone};
use client_core::titan::{Animated, Gaze, Part, PilotHand, fists_from_hands, head_turn};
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
use vkengine::engine::{Body, Config, Engine, Eye, Figure, Finish, MAX_JOINTS, Moving, Overlay, Scar, Scene, Target};
use vkengine::gpu::Gpu;
use vkengine::light::Light;
use vkengine::maths;
use vkengine::passes::COLOUR_FORMAT;
use vkengine::resolution::Resolution;
use vkengine::world::{Grid, Streamer, ground_height};

/// How far from the player a car's wheels are drawn riding their springs, metres (`SPRUNG_REACH`
/// in the browser's `vehicles.ts`); further off they hang at rest.
const SPRUNG_REACH: f64 = 80.0;
/// The eye buffers' sizes against the size the runtime recommends, the largest last, which is the
/// design target the spike's sweep settled on: a frame is drawn at the largest the GPU has time for
/// (`vkengine::resolution`). Each is a swapchain of its own.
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
/// The foveation unless a run names another (an index into `FOVEATIONS`, high).
pub const FOVEATION: usize = 3;
/// The vertices and indices the arena holds: 80 MB and 48 MB.
const VERTICES: u32 = 4 << 20;
const INDICES: u32 = 12 << 20;
/// A round that lands no higher than this over the ground, metres, struck earth and not something hard.
const SOFT_OVER: f32 = 0.4;
/// How fast the sticks fly the player along the ground and up and down, m/s.
const FLY: f32 = 12.0;
const RISE: f32 = 6.0;
/// How far a push of the right stick turns the player, radians, and how far it must be pushed.
/// How far a stick must be pushed before it turns the player smoothly.
const SMOOTH_DEAD: f32 = 0.15;
/// How far the stick must be pushed up or down, of 1, to walk a mortar's range dial, as the
/// browser's gamepad does.
const DIAL_PUSHED: f32 = 0.5;
/// The tick in the right hand as the pointer comes onto something in the menu that can be pressed:
/// seconds and how strong.
const TOUCHED: (f32, f32) = (0.012, 0.25);
/// The tick both hands feel as a hand held up to the mouth turns the microphone on: how long, seconds,
/// and how strong, 0 to 1.
const TALK_TICK: (f32, f32) = (0.03, 0.3);
/// How often whose voices are playing is asked again for the wrist, seconds.
const SPEAKING_EVERY: f64 = 0.25;
const PUSHED: f32 = 0.7;
/// How long the view takes to sink as one dies, seconds, from the ape's height to an eye over the
/// ground where its body lies: `APE_CENTRE` lower.
const DYING: f32 = 1.2;
/// How long both hands feel a Titan's foot come down, seconds: its pilot's and those of anyone near
/// (`STEP_SHAKE`, less with the distance). Weaker than `FAINT` it is not felt.
const FOOTFALL: f32 = 0.07;
const FAINT: f32 = 0.04;
/// What a Titan's pilot feels in both hands as it lands out of the air at the least, seconds and how
/// strong: up to full strength for the hardest landing.
const SLAM: (f32, f32) = (0.3, 0.5);
/// How far below a folding machine that goes up the ground its parts come down on is looked for,
/// metres: as far as it can fly.
const WRECK_FALL: f32 = 1000.0;
/// How hard a Skua's foot comes down and its fold begins, each heard as something landing at this
/// speed, m/s (the browser's `SKUA_FOOTFALL` and `SKUA_FOLD_CLANK`).
const SKUA_FOOTFALL: f32 = 5.0;
const SKUA_FOLD_CLANK: f32 = 7.0;
/// The tick in the right hand as it lets a grenade go: seconds and how strong.
const THROWN: (f32, f32) = (0.03, 0.5);
/// The tick in the left hand as it closes on a helicopter's lever or the throttle, or lets go of
/// it: how long, seconds, and how hard, 0 to 1.
const LEVER_FELT: (f32, f32) = (0.015, 0.3);
/// How far a trigger is pulled, of its travel, before it works a car's pedal: a resting finger
/// does not creep the car along.
const PEDAL_SLACK: f32 = 0.05;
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
    /// The time of day, 0 to 1 from midnight, if it is pinned. Without it the day is the server's,
    /// as everyone in its game sees it, and noon with no server.
    pub time: Option<f32>,
    /// The kinds, in the order of the engine's `Stats::of`, to leave out every other second, saying so
    /// in the log: what they cost, measured in one run. The GPU's clock wanders too much between runs.
    /// The last three are looks left plain (`Engine::hidden`).
    pub compare: [bool; vkengine::engine::HIDDEN],
    /// What a frame's passes may cost on the GPU before the eyes are drawn smaller, milliseconds.
    pub budget: f32,
    /// A server to join: the player is then a soldier in its game. With none they fly through the
    /// world alone.
    pub server: Option<Server>,
    /// For a headset lying on a desk: once landed the app presses the button that gets in, and in
    /// a seat it holds the stick forward and a little to the left for six seconds in every
    /// twelve and pulls the trigger now and then, so that riding and a turret's gun are seen and
    /// measured with nobody wearing it.
    pub ride: bool,
    /// For a headset lying on a desk: once landed the app presses the button that makes its
    /// soldier an ape, and paddles its hands along the ground by itself (`rehearsed_stroke`), so that
    /// an ape's movement and its arms are seen with nobody wearing it.
    pub ape: bool,
    /// Where the player's choices in the menu are kept (`menu::Choices`), if anywhere.
    pub choices: Option<PathBuf>,
    /// The samples a pixel of the eyes is drawn with: 4, or 2 to measure what the other two cost.
    pub samples: u32,
    /// How much coarser the eyes' edges are drawn, an index into `FOVEATIONS`.
    pub foveation: usize,
    /// Whether the eyes' images are subsampled where the runtime and the GPU allow it: kept at the
    /// foveation map's density, so less of each is written out of the tile.
    pub subsampled: bool,
    /// Whether both eyes are drawn with the one field of view they share (`shared`), where the GPU
    /// can leave each eye's unseen part undrawn; off to measure what that saves.
    pub symmetric: bool,
}

/// How much wider than an eye's own image the image both eyes share a field of view in is, so that
/// each eye's own view is as many pixels of it as it was alone: the Quest 3's eyes see 54° outward
/// and 40° inward, and this is twice the outward tangent over the sum of the two. A headset with
/// other eyes is drawn as rightly, each eye's part being laid out from its real field of view
/// (`shared`), only a little denser or sparser.
const SHARED_WIDER: f32 = 1.2425;

/// Both eyes' views as one (Meta's "symmetric projection"): the field of view that holds both eyes',
/// which both are drawn with, and the part of the image each eye sees of it. Things then fall in the
/// same tiles for both eyes, which the tiled GPU draws faster, and with
/// `VK_QCOM_multiview_per_view_render_areas` it leaves each eye's unseen part undrawn.
struct Shared {
    /// The tangents of the shared view's half-angles, left and down negative.
    left: f32,
    right: f32,
    up: f32,
    down: f32,
    /// Each eye's part of the image, pixels.
    areas: [vk::Rect2D; 2],
    /// The field of view each eye's part is, for the compositor: the eye's own, to the pixel.
    fovs: [oxr::Fovf; 2],
}

/// The view both eyes with the fields of view `fovs` share in an image of `extent`.
fn shared(fovs: [oxr::Fovf; 2], extent: vk::Extent2D) -> Shared {
    let tangents = fovs.map(|fov| [fov.angle_left.tan(), fov.angle_right.tan(), fov.angle_up.tan(), fov.angle_down.tan()]);
    let left = tangents[0][0].min(tangents[1][0]);
    let right = tangents[0][1].max(tangents[1][1]);
    let up = tangents[0][2].max(tangents[1][2]);
    let down = tangents[0][3].min(tangents[1][3]);
    let (width, height) = (extent.width as f32, extent.height as f32);
    // The image's rows run downward from the top of the view.
    let column = |tangent: f32| ((tangent - left) / (right - left) * width).round();
    let row = |tangent: f32| ((up - tangent) / (up - down) * height).round();
    let mut areas = [vk::Rect2D::default(); 2];
    let mut seen = fovs;
    for (i, [l, r, u, d]) in tangents.into_iter().enumerate() {
        let (x0, x1, y0, y1) = (column(l), column(r), row(u), row(d));
        areas[i] = vk::Rect2D { offset: vk::Offset2D { x: x0 as i32, y: y0 as i32 }, extent: vk::Extent2D { width: (x1 - x0) as u32, height: (y1 - y0) as u32 } };
        seen[i] = oxr::Fovf {
            angle_left: (left + x0 / width * (right - left)).atan(),
            angle_right: (left + x1 / width * (right - left)).atan(),
            angle_up: (up - y0 / height * (up - down)).atan(),
            angle_down: (up - y1 / height * (up - down)).atan(),
        };
    }
    Shared { left, right, up, down, areas, fovs: seen }
}

/// One size the eyes can be drawn at: its swapchain and what the engine draws into it.
struct Rung {
    eyes: xr::EyeSwapchain,
    extent: vk::Extent2D,
    /// The size of one eye's own view in it: `extent`, but where the eyes share a field of view,
    /// when the image is wider than an eye sees.
    eye: vk::Extent2D,
    /// Views of its images, and of their foveation maps when foveated, which each engine's target
    /// for this size is made from.
    colours: Vec<vk::ImageView>,
    maps: Vec<vk::ImageView>,
}

/// What a frame is handed to the compositor through.
struct Frames<'a> {
    instance: &'a oxr::Instance,
    session: &'a oxr::Session<oxr::Vulkan>,
    stage: &'a oxr::Space,
    blend: oxr::EnvironmentBlendMode,
}

/// How the session stands, as the runtime's events have told it.
#[derive(Clone, Copy, Debug, Default)]
struct Lit {
    /// It has begun and not ended: frames are to be drawn.
    running: bool,
    /// It has the focus: the headset is on the head and nothing of the system's stands in front
    /// of the app.
    focused: bool,
}

/// What the runtime's events since the last frame came to.
#[derive(Default)]
struct Told {
    /// The session is ending, or the instance is lost.
    quit: bool,
}

/// Reads the runtime's events, beginning and ending the session as it asks, and keeps how it stands
/// in `lit`.
fn told(instance: &oxr::Instance, session: &oxr::Session<oxr::Vulkan>, events: &mut oxr::EventDataBuffer, lit: &mut Lit) -> Result<Told> {
    let mut told = Told::default();
    while let Some(event) = instance.poll_event(events)? {
        match event {
            oxr::Event::SessionStateChanged(e) => {
                log::info!("session {:?}", e.state());
                match e.state() {
                    oxr::SessionState::READY => {
                        session.begin(VIEW_TYPE)?;
                        lit.running = true;
                        settle(instance, session, REFRESH);
                    }
                    oxr::SessionState::FOCUSED => lit.focused = true,
                    oxr::SessionState::VISIBLE | oxr::SessionState::SYNCHRONIZED | oxr::SessionState::IDLE => lit.focused = false,
                    oxr::SessionState::STOPPING => {
                        session.end()?;
                        lit.running = false;
                        lit.focused = false;
                    }
                    oxr::SessionState::EXITING | oxr::SessionState::LOSS_PENDING => told.quit = true,
                    _ => {}
                }
            }
            oxr::Event::InstanceLossPending(_) => told.quit = true,
            _ => {}
        }
    }
    Ok(told)
}

/// Shows how `fetch` goes, a panel ahead of the eyes over the bare sky, drawn by `engine` into the
/// largest of the `rungs` through its target, until the files are all there: `Ok(true)`. One that
/// could not be fetched says why until the app is closed, and that, or the session ending first,
/// is `Ok(false)`. How the session stands is kept in `lit` meanwhile.
fn show_fetch(
    frames: &Frames,
    (frame_wait, frame_stream): (&mut oxr::FrameWaiter, &mut oxr::FrameStream<oxr::Vulkan>),
    engine: &mut Engine,
    (rungs, targets): (&mut [Rung], &[Target]),
    fetch: &mut loading::Fetch,
    lit: &mut Lit,
    alive: &mut impl FnMut() -> bool,
) -> Result<bool> {
    let Frames { instance, session, stage, blend } = *frames;
    let mut events = oxr::EventDataBuffer::new();
    let mut board = loading::Board::default();
    let mut sheet = vkengine::hud::Sheet::default();
    let light = Light::at(0.5, vkengine::light::Season::Summer);
    loop {
        if !alive() {
            let _ = session.request_exit();
            return Ok(false);
        }
        if told(instance, session, &mut events, lit)?.quit {
            return Ok(false);
        }
        let why = match fetch.poll() {
            Some(Ok(_)) => return Ok(true),
            Some(Err(why)) => Some(why.clone()),
            None => None,
        };
        if !lit.running {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        let state = frame_wait.wait()?;
        frame_stream.begin()?;
        if !state.should_render {
            frame_stream.end(state.predicted_display_time, blend, &[])?;
            continue;
        }
        let (_, located) = session.locate_views(VIEW_TYPE, state.predicted_display_time, stage)?;
        let eyes: [Eye; 2] = std::array::from_fn(|i| {
            let (o, p, fov) = (located[i].pose.orientation, located[i].pose.position, located[i].fov);
            Eye { position: [p.x, p.y, p.z], orientation: [o.x, o.y, o.z, o.w], left: fov.angle_left.tan(), right: fov.angle_right.tan(), up: fov.angle_up.tan(), down: fov.angle_down.tan() }
        });
        let eye: [f32; 3] = std::array::from_fn(|k| (eyes[0].position[k] + eyes[1].position[k]) * 0.5);
        let (middle, orientation) = board.hung(eye, maths::rotate(eyes[0].orientation, [0.0, 0.0, -1.0]));
        loading::write(&mut sheet, &fetch.from, fetch.progress(), why.as_deref());
        let scene = Scene { origin: [0.0; 3], eyes, light, waves: 0.0, overlay: Overlay::default(), under_water: false, clock: 0.0, scope: None };
        let largest = rungs.len() - 1;
        let Rung { eyes: swapchain, extent, .. } = &mut rungs[largest];
        let extent = *extent;
        unsafe {
            engine.begin()?;
            let index = swapchain.swapchain.acquire_image()? as usize;
            let panels = [vkengine::hud::Panel { position: middle.map(f64::from), orientation, fade: 1.0, lines: &sheet.lines }];
            engine.record(&targets[largest], index, &scene, &Moving { panels: &panels, ..Moving::default() })?;
            swapchain.swapchain.wait_image(oxr::Duration::INFINITE)?;
            engine.submit()?;
        }
        swapchain.swapchain.release_image()?;
        let rect = oxr::Rect2Di { offset: oxr::Offset2Di { x: 0, y: 0 }, extent: oxr::Extent2Di { width: extent.width as i32, height: extent.height as i32 } };
        let projected: Vec<_> = (0..2).map(|i| oxr::CompositionLayerProjectionView::new().pose(located[i].pose).fov(located[i].fov).sub_image(oxr::SwapchainSubImage::new().swapchain(&swapchain.swapchain).image_array_index(i as u32).image_rect(rect))).collect();
        frame_stream.end(state.predicted_display_time, blend, &[&oxr::CompositionLayerProjection::new().space(stage).views(&projected)])?;
    }
}

/// A second's frames, summed for the log.
#[derive(Default)]
struct Tally {
    frames: u32,
    cpu: f32,
    shadow: f32,
    eyes: f32,
    /// What a scope looked through took of the GPU, and whether one was at all this second.
    scope: f32,
    scoped: bool,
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
    /// The most ragdolls moving in one frame.
    ragdolls: usize,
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

/// Whether seat `seat` of a `kind` works a rocket launcher's pack, which is up only while its gunner holds it there.
fn raises(kind: u8, seat: usize) -> bool {
    vehicle_def(kind).mounts.iter().any(|mount| mount.seat == seat && matches!(mount.aim, shared::mounts::Aim::Launcher { .. }))
}

/// How long a round's fall is followed for a sight's mark, seconds, and in steps of how long: long
/// enough for a mortar's steepest lob, some 9 s in the air, to come down again.
const FALL_SECONDS: f32 = 12.0;
const FALL_STEP: f32 = 0.1;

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

/// Where vehicle `id` is drawn, at `position` turned by `orientation`, as the blows it took rock it
/// after `seconds` more (`client_core::flinch`), unless it is the one the player rides, `ridden`.
/// That one is drawn as it is: the play area rides the hull unrocked, so that the view is never
/// shaken, and a rocked hull would swing the cabin, the controls in the hands and the gun's sight
/// marks off the player and off where the server lays the gun. Its spring is moved on all the same,
/// so it rocks on as it should once they leave it. The browser rocks the hull of everything but the
/// Titan its pilot looks out of (PARITY.md, "Copies that differ").
fn drawn(flinch: &mut client_core::flinch::Flinch, ridden: Option<u32>, id: u32, position: [f64; 3], orientation: [f32; 4], seconds: f32) -> ([f64; 3], [f32; 4]) {
    let rocked = flinch.pose(id, position, orientation, seconds);
    if ridden == Some(id) { (position, orientation) } else { rocked }
}

/// Where a mark of what lies at `at` is drawn for an eye at `head`: on whatever stands between them,
/// as `cast` (from, along, how far) meets it, or else at `at`. A mortar's bomb comes down out of
/// sight, behind trees or a rise, and its mark is then seen where it would be, on what hides it.
fn in_sight(head: [f64; 3], at: [f64; 3], cast: impl Fn([f32; 3], [f32; 3], f32) -> Option<f32>) -> [f64; 3] {
    let line: [f64; 3] = std::array::from_fn(|k| at[k] - head[k]);
    let far = line.iter().map(|c| c * c).sum::<f64>().sqrt();
    if far < 1e-3 {
        return at;
    }
    let way = line.map(|c| (c / far) as f32);
    cast(head.map(|c| c as f32), way, far as f32).map_or(at, |met| std::array::from_fn(|k| head[k] + f64::from(way[k]) * f64::from(met)))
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

/// A vehicle as it was drawn this frame, for those who ride in it: the middle of its chassis, how it is
/// turned, its turret's yaw, and how the rear car of one built of two is bent.
struct Ridden {
    kind: u8,
    centre: [f64; 3],
    orientation: [f32; 4],
    yaw: f32,
    bend: Option<[f32; 4]>,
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
    /// The vehicle the seat is in: one flown away from it (a Titan's missile) is a seat of its own.
    vehicle: u32,
    /// Its `KIND_*`, and which of its seats: what it is flown with (`flying::Way`).
    kind: u8,
    seat: u8,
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

/// The time of day to draw, 0 to 1 from midnight: `pinned` if it is, else the server's at the
/// tick everyone else is drawn at, `now` seconds into the app, as the browser's `dayPhase` has it.
/// Noon with no server, and until the clock has heard from it.
fn day_phase(pinned: Option<f32>, link: Option<&Link>, now: f64) -> f32 {
    pinned.unwrap_or_else(|| match link {
        Some(link) if link.client.clock.synced() => link.client.day.phase(link.client.clock.tick_at(now) - link.client.clock.interp_delay()) as f32,
        _ => 0.5,
    })
}

///
/// With `fetch` the world's files are still being fetched from the server into `options.dir`'s
/// mirror: a panel ahead of the eyes says how it goes ([`loading`]) until they are all there, or why
/// they could not be, and the world is read once they are.
pub fn run<P: oxr::PlatformInfo>(platform: &P, options: Options, mut fetch: Option<loading::Fetch>, mut alive: impl FnMut() -> bool) -> Result<()> {
    let (instance, foveation, _) = xr::instance(platform)?;
    let system = instance.system(oxr::FormFactor::HEAD_MOUNTED_DISPLAY)?;
    let blend = instance.enumerate_environment_blend_modes(system, VIEW_TYPE)?[0];
    let requirements = instance.graphics_requirements::<oxr::Vulkan>(system)?;
    // The newest Vulkan a runtime names is the newest it was tried with, not a limit (the headset's
    // names 1.2 and takes 1.3), so only its oldest can rule the app's out.
    if requirements.min_api_version_supported > oxr::Version::new(1, 3, 0) {
        bail!("the runtime wants Vulkan {}, and the app is made for 1.3", requirements.min_api_version_supported);
    }
    log::info!("the runtime was tried with Vulkan up to {}", requirements.max_api_version_supported);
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
    let launch = xr::Button(actions.create_action::<bool>("launch", "Launch a missile", &[])?);
    let reload = actions.create_action::<bool>("reload", "Reload", &[])?;
    let board = xr::Button(actions.create_action::<bool>("board", "Get in or out", &[])?);
    let next = xr::Button(actions.create_action::<bool>("next", "Next in the hotbar", &[])?);
    let measure = xr::Button(actions.create_action::<bool>("measure", "Measure the ape's height again", &[])?);
    let menu_button = xr::Button(actions.create_action::<bool>("menu", "Open or close the menu", &[])?);
    let sides = [instance.string_to_path("/user/hand/left")?, instance.string_to_path("/user/hand/right")?];
    let grip = actions.create_action::<oxr::Posef>("grip", "Palms", &sides)?;
    let aim = actions.create_action::<oxr::Posef>("aim", "Where the hands point", &sides)?;
    let squeeze = actions.create_action::<f32>("squeeze", "Close a hand", &sides)?;
    // How far each trigger is pulled: a car's driver's brake (left) and accelerator (right).
    let pedals = actions.create_action::<f32>("pedals", "Brake and accelerate", &sides)?;
    let kick = actions.create_action::<oxr::Haptic>("kick", "A gun's kick", &[])?;
    let thump = actions.create_action::<oxr::Haptic>("thump", "A hit taken", &[])?;
    instance.suggest_interaction_profile_bindings(
        instance.string_to_path("/interaction_profiles/oculus/touch_controller")?,
        &[
            oxr::Binding::new(&fly, instance.string_to_path("/user/hand/left/input/thumbstick")?),
            oxr::Binding::new(&turn, instance.string_to_path("/user/hand/right/input/thumbstick")?),
            // Either stick's click runs: the right's is how a player with the menu's "Right only" sticks runs.
            oxr::Binding::new(&run, instance.string_to_path("/user/hand/left/input/thumbstick/click")?),
            oxr::Binding::new(&run, instance.string_to_path("/user/hand/right/input/thumbstick/click")?),
            oxr::Binding::new(&jump, instance.string_to_path("/user/hand/left/input/x/click")?),
            oxr::Binding::new(&fire, instance.string_to_path("/user/hand/right/input/trigger/value")?),
            oxr::Binding::new(&launch.0, instance.string_to_path("/user/hand/left/input/trigger/value")?),
            oxr::Binding::new(&reload, instance.string_to_path("/user/hand/right/input/a/click")?),
            oxr::Binding::new(&board.0, instance.string_to_path("/user/hand/left/input/y/click")?),
            oxr::Binding::new(&next.0, instance.string_to_path("/user/hand/right/input/b/click")?),
            // The left stick's click whichever stick walks: it is the stick's tilt that "Right only" leaves unread.
            oxr::Binding::new(&measure.0, instance.string_to_path("/user/hand/left/input/thumbstick/click")?),
            oxr::Binding::new(&menu_button.0, instance.string_to_path("/user/hand/left/input/menu/click")?),
            oxr::Binding::new(&squeeze, instance.string_to_path("/user/hand/left/input/squeeze/value")?),
            oxr::Binding::new(&squeeze, instance.string_to_path("/user/hand/right/input/squeeze/value")?),
            oxr::Binding::new(&pedals, instance.string_to_path("/user/hand/left/input/trigger/value")?),
            oxr::Binding::new(&pedals, instance.string_to_path("/user/hand/right/input/trigger/value")?),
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
    // Where the eyes share a field of view the image is wider, and an eye's own view as large as before.
    let symmetric = options.symmetric && made.areas;
    let own = extents;
    let extents = if symmetric { extents.map(|extent| vk::Extent2D { width: (extent.width as f32 * SHARED_WIDER).round() as u32, height: extent.height }) } else { extents };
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
            foveate(&session, &eyes.swapchain, FOVEATIONS[options.foveation])?;
        }
    }
    log::info!("eyes {} to {}×{}{}, foveation {}", own[0].width, own[EYE_SCALES.len() - 1].width, own[EYE_SCALES.len() - 1].height, if symmetric { format!(" in an image {} wide they share a field of view in", extents[EYE_SCALES.len() - 1].width) } else { String::new() }, if foveated { FOVEATIONS[options.foveation].2 } else { "off" });

    let samples = if options.samples == 2 { vk::SampleCountFlags::TYPE_2 } else { vk::SampleCountFlags::TYPE_4 };
    log::info!("{} samples a pixel, images {}", samples.as_raw(), if subsampled { "subsampled" } else { "whole" });
    let tiles = made.tiles;
    // The device, for each engine made on it: the one that shows the fetch, and the world's.
    let (physical, queue_family) = (made.physical, made.queue_family);
    let adopt = || unsafe { Gpu::adopt(vk_instance.clone(), physical, device.clone(), queue_family) };
    let (mut rungs, mut image_views) = (Vec::new(), Vec::new());
    let eyes_gpu = adopt();
    for ((eyes, extent), eye) in swapchains.into_iter().zip(extents).zip(own) {
        unsafe {
            let view = |image: &vk::Image, format: vk::Format| eyes_gpu.eyes_view(*image, format, vk::ImageAspectFlags::COLOR);
            let colours = eyes.images.iter().map(|image| view(image, COLOUR_FORMAT)).collect::<Result<Vec<_>>>()?;
            let maps = eyes.maps.iter().map(|image| view(image, vk::Format::R8G8_UNORM)).collect::<Result<Vec<_>>>()?;
            image_views.extend(colours.iter().chain(&maps).copied());
            rungs.push(Rung { eyes, extent, eye, colours, maps });
        }
    }
    let targets_of = |engine: &Engine, rungs: &[Rung]| -> Result<Vec<Target>> { rungs.iter().map(|rung| unsafe { engine.target(rung.extent, &rung.colours, foveated.then_some(&rung.maps[..])) }).collect() };
    let mut lit = Lit::default();

    // The server's files, if they are being fetched, with a panel over the bare sky saying how it
    // goes, drawn by an engine of its own made for no world.
    if let Some(fetch) = &mut fetch {
        // Its arena holds no more than the trees' shapes, which every engine is made with.
        let mut engine = unsafe { Engine::new(adopt(), Config { tile_size: 256.0, ground_side: 4, vertices: 1 << 19, indices: 1 << 20, foveated, samples, subsampled })? };
        let targets = targets_of(&engine, &rungs)?;
        let frames = Frames { instance: &instance, session: &session, stage: &stage, blend };
        let fetched = show_fetch(&frames, (&mut frame_wait, &mut frame_stream), &mut engine, (&mut rungs, &targets), fetch, &mut lit, &mut alive);
        unsafe {
            device.device_wait_idle()?;
            for target in targets {
                engine.free_target(target);
            }
            engine.destroy();
        }
        if !fetched? {
            unsafe {
                drop(rungs);
                for view in image_views {
                    device.destroy_image_view(view, None);
                }
            }
            drop((controllers, grip, aim, kick, thump, squeeze, fire, reload, board, next, measure));
            drop((stage, actions, fly, turn, run, jump, frame_stream, frame_wait, session));
            unsafe {
                device.destroy_device(None);
                vk_instance.destroy_instance(None);
            }
            log::info!("ended while fetching the world");
            return Ok(());
        }
    }

    let dir = options.dir.clone();
    let read = move |path: &str| -> Result<Vec<u8>> {
        let file = dir.join(path);
        std::fs::read(&file).with_context(|| format!("reading {}", file.display()))
    };
    let manifest = Manifest::decode(&read("world.msgpack")?).context("decoding world.msgpack")?;
    let grid = Grid::of(&manifest);
    // Off the ploughed roads a winter world is snow under the wheels.
    let winter = manifest.theme == shared::world::THEME_WINTER;
    // Its lakes and rivers are frozen, unless it keeps its open water.
    let iced = winter && !manifest.open_water;
    let [x, z] = options.at.unwrap_or_else(|| manifest.spawns.first().map_or([0.0, 0.0], |s| [f64::from(s[0]) / 100.0, f64::from(s[1]) / 100.0]));
    // Where the middle of the play area's floor is in the world, and how far the player has turned.
    let mut floor = [x, ground_height(&manifest, &read, x, z)? + START_HEIGHT, z];
    let mut yaw = 0.0f32;
    log::info!("world {} tiles, starting at {x:.0}, {z:.0}, {:.1} m up", manifest.tiles.len(), floor[1]);
    let mut engine = unsafe { Engine::new(adopt(), Config { tile_size: grid.size as f32, ground_side: grid.ground_side(), vertices: VERTICES, indices: INDICES, foveated, samples, subsampled })? };
    let targets = targets_of(&engine, &rungs)?;
    if tiles {
        let framebuffers: Vec<_> = rungs.iter().zip(&targets).filter_map(|(rung, target)| Some((rung.extent, *target.framebuffers().first()?))).collect();
        unsafe { xr::hint_tiles(&session, &engine.gpu.instance, &engine.gpu.device, &framebuffers) };
    }
    let mut resolution = Resolution::new(&extents.map(|e| (e.width * e.height) as f32), options.budget);
    // Frames whose times are still those of the size before a change.
    let mut stale = 0u32;
    let mut streamer = Streamer::new(&manifest, Box::new(read));

    // The models of what moves, from beside the world's files, if there is a game to see them in.
    let airfields = crate::airfields::Airfields::load(&mut engine, &manifest.airfields)?;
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
    // Everyone knocked down or falling as they die, and the dead lying as they fell.
    let mut dolls = client_core::figure::ragdoll::Dolls::default();
    let mut grips = crate::grip::Grips::default();
    let mut notice = crate::notice::Notice::default();
    let mut measuring = crate::notice::Measuring::default();
    // What cars have lost: the wear of each, and the pieces thrown off them.
    let mut wears = wear::Wears::default();
    let mut shed = crate::shed::Shed::default();
    let mut flying_flags = crate::colours::Flying::default();
    let mut wreckage = vkengine::debris::Debris::default();
    // Where rounds have marked vehicles.
    let mut hull_marks = hull::HullMarks::default();
    let mut flinch = client_core::flinch::Flinch::default();
    // What is heard, from the recordings beside the world's files, in a game.
    let mut sound = options.server.is_some().then(|| Sound::speaking(&options.dir.with_file_name("sfx")));
    engine.particles.wind = WIND;
    let mut bodies: Vec<Body> = Vec::new();
    let mut chutes = crate::chutes::Chutes::default();
    // The lamps on this frame, and how far on each vehicle's are.
    let mut shining: Vec<vkengine::lamps::Lamp> = Vec::new();
    let mut headlights = crate::lamps::Headlights::default();
    let (mut figures, mut joints): (Vec<Figure>, Vec<Affine>) = (Vec::new(), Vec::new());
    // Which of a frame's figures are the player's own arms and gun, and where each one's origin is
    // from between the eyes, metres along the world's axes.
    let mut own: Vec<(usize, [f32; 3])> = Vec::new();
    let mut scars: Vec<Scar> = Vec::new();
    // The game, if a server is to be joined: its sessions run on a runtime of their own, and the
    // soldier is predicted in the same world's files.
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
    // Voice chat on the channel the game was joined on, if one was (`voice`): the headset's
    // microphone feeds it, and what it hears is added to the mix. `talking` is whether the left
    // hand is held up to the mouth, and `speaking` whose voices were last heard, for the wrist.
    let mic = Arc::new(voice::Mic::default());
    let mut microphone = voice::Microphone::new();
    let mut chat: Option<voice::Chat> = None;
    let mut channel: Option<String> = None;
    let mut hand_to_mouth = false;
    let mut speaking: (Vec<u32>, f64) = (Vec::new(), 0.0);
    let started = Instant::now();
    // The player's choices, as they were kept. At the first start, with none kept, the menu opens
    // before the game is joined, unless nobody is wearing the headset to answer it.
    let kept = options.choices.as_ref().and_then(|path| std::fs::read_to_string(path).ok());
    let unattended = options.ride || options.ape || options.still;
    let mut menu = Menu::new(kept.as_deref().map(Choices::read).unwrap_or_default(), options.server.is_some() && kept.is_none() && !unattended);
    // The game, joined as the player `query` describes (`Choices::query`).
    let join = |query: &str, now: f64| -> Result<Option<Link>> {
        let Some(server) = &options.server else { return Ok(None) };
        let world = World::open(Box::new(DirSource(options.dir.clone())))?;
        log::info!("joining {server:?} as {query}");
        Ok(Some(Link::new(world, server.clone(), query, runtime.handle().clone(), now)))
    };
    // Where `--at` starts the player is asked for as their spawn; the server picks one of the
    // world's when that place will not do, or none is asked for.
    let mut link = if menu.open { None } else { join(&menu.choices.query(options.at), 0.0)? };
    if link.is_some() {
        menu.joined();
        channel = menu.choices.voice.clone();
    }
    // Whether the trigger that pressed something in the menu is still held, and so fires nothing.
    let mut trigger_spent = false;
    let mut standing = Standing::Connecting;
    let mut failure: Option<String> = None;
    // The time not yet stepped as ticks, seconds, and when the last frame was.
    let mut unstepped = 0.0f32;
    let mut last_frame = Instant::now();
    let mut events = oxr::EventDataBuffer::new();
    let mut tally = Tally::default();
    let mut since = Instant::now();
    let mut last_display: Option<i64> = None;
    let mut turning = false;
    let mut riding: Option<Riding> = None;
    // A helicopter's collective lever, and where in the play area the left hand closed on it
    // (`flying`), before any turn of the play area.
    let mut lever = flying::Lever::default();
    let mut lever_grip: Option<[f32; 3]> = None;
    // A car's driver's hands on its steering wheel (`wheel`), and the steer they ask for while they
    // hold it, to draw the wheel where the hands have it.
    let mut wheel = crate::wheel::Wheel::default();
    let mut wheel_steer: Option<f32>;
    // Where the lever is, 0 to 1, for the wrist, while the player flies a helicopter.
    let mut shown_lever: Option<f32> = None;
    // The pilot's hands on a cockpit's stick and throttle lever (`cockpit`), and the figures on its
    // dials, drawn on the dash.
    let mut pilot_hands = cockpit::Pilot::default();
    let mut dash_sheet = vkengine::hud::Sheet::default();
    // The lens of the scope on the gun in the hand, and its crosshair.
    let mut lens_sheet = vkengine::hud::Sheet::default();
    // The `BUTTON_*` pressed since the last tick's input went out, which the next carries once.
    let mut taps = 0u32;
    // A grenade in the right hand, thrown by letting the trigger go.
    let mut throw = throw::Throw::default();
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
    // How far the view has sunk as the player dies, 0 to 1.
    let mut sunk = 0.0f32;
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
    // The holes the driven vehicle's prediction broke that the server has not confirmed, and the
    // times the prediction had given up on such holes when they were last put back.
    let mut rammed = rams::Rammed::default();
    let mut rams_forgotten = 0;
    // Each Titan drawn as it is from frame to frame (its head, its arms knocked and kicked, its
    // barrels, the way its feet point and its walk), its thrusters' flames not yet made, and whether
    // it was drawn this frame: one not drawn for a frame is forgotten.
    let mut titans: HashMap<u32, (Animated, f32, bool)> = HashMap::new();
    // Each folding machine drawn as it is from frame to frame (how far it has folded, its walk), and
    // whether it was drawn in the frame; and the parts of the one being drawn.
    let mut folders: HashMap<u32, (client_core::fold::Folder, bool)> = HashMap::new();
    let mut folded: Vec<client_core::fold::Placed> = Vec::new();
    // Where the player looks, yaw and pitch in the world, radians, as last sent: a Titan's pilot's
    // head follows it.
    let mut look = (0.0f32, 0.0f32);
    let mut slides = recoil::Slides::default();
    // What each vehicle's tyres and tracks do to the ground: their marks, smoke, dust and spray.
    let mut tyres = crate::tyres::Tyres::default();
    // When the gun of the vehicle the player rides last fired, for its loading on the wrist.
    let mut loads = wrist::Loads::default();
    // How far each vehicle's wheels and rotors have turned.
    let mut turnings: HashMap<u32, spin::Turning> = HashMap::new();
    // The running gear of the rear car of each vehicle built of two.
    let mut trailing: HashMap<u32, spin::Turning> = HashMap::new();
    // Every running vehicle in earshot, what flies and the sirens, heard.
    let mut engines = crate::engines::Engines::default();
    let mut splashes = crate::splash::Splashes::default();
    // The feet that came down and the guns worked this frame, to be heard: where (nothing: in the
    // player's own head), on what or which sound, and how hard a step.
    let mut footfalls = crate::steps::Apes::default();
    let mut reloads = crate::handling::Reloads::default();
    let mut heard_steps: Vec<(Option<[f64; 3]>, crate::steps::Footing, f32)> = Vec::new();
    let mut heard_handling: Vec<(Option<[f64; 3]>, crate::handling::Handling)> = Vec::new();
    // The sound of the world when nobody is shooting: what is about the listener, looked for every
    // `SURROUND_PROBE` seconds, and the calls due.
    let mut ambience = crate::ambience::Ambience::default();
    let mut surround = crate::ambience::Surround::default();
    let mut probe = 0.0f32;
    let mut calls: Vec<crate::ambience::Heard> = Vec::new();
    // Each vehicle gun's count of rounds as last seen, and whether the player sat in a seat in the
    // frame before, to hear a door shut as they get in or out.
    let mut gun_counts = crate::guns::Counts::default();
    let mut was_seated = false;
    // Each hurt vehicle's puffs of smoke not yet made, and how long it has burned, seconds.
    let mut plumes: HashMap<u32, (f32, f32)> = HashMap::new();
    // The vehicle nearest the player in the frame before, x and z, which `Options::ride` walks to.
    let mut nearest: Option<[f64; 2]> = None;
    'main: loop {
        if !alive() {
            let _ = session.request_exit();
            break;
        }
        let was = lit;
        let told = told(&instance, &session, &mut events, &mut lit)?;
        // The headset has been put on, by somebody taller or shorter perhaps.
        if lit.focused && !was.focused {
            measuring.worn(started.elapsed().as_secs_f64());
        }
        // Off the head, or with the system's own menu in front of the app, nothing is heard.
        if let Some(sound) = &mut sound {
            sound.hush(!lit.focused);
        }
        if told.quit {
            break 'main;
        }
        if !lit.running {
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
        // The menu, opened and closed in a game by the left controller's menu button. While it is
        // open the player's controllers are for it alone, and the game is sent nothing pressed.
        if options.server.is_some() && menu_button.pressed(&session) {
            menu.toggle();
        }
        let idle = options.still || menu.open || !lit.focused;
        let stick = |action: &oxr::Action<oxr::Vector2f>| action.state(&session, oxr::Path::NULL).map_or([0.0, 0.0], |s| [s.current_state.x, s.current_state.y]);
        // From a fixed place nothing moves, whatever a stick lying on the desk says.
        // With the menu's "Right only" sticks the left is not read at all.
        let one_stick = menu.choices.sticks == Sticks::Right;
        let (flown, turn_stick) = match (idle, one_stick) {
            (true, _) => ([0.0; 2], [0.0; 2]),
            (false, true) => (stick(&turn), [0.0; 2]),
            (false, false) => (stick(&fly), stick(&turn)),
        };
        // The sticks as a pilot's controls (`flying`): the right always, the left where it is read.
        let (right_stick, left_stick) = if one_stick { (flown, [0.0; 2]) } else { (turn_stick, flown) };
        // What the seat flies, if the player is the pilot of something that flies.
        let flier = riding.as_ref().and_then(|sat| flying::Way::of(sat.kind, sat.seat));
        // A Titan's pilot turns the Titan with it instead, and a pilot flies with it.
        let piloting = riding.as_ref().is_some_and(|sat| sat.pilot);
        let driving = riding.as_ref().is_some_and(|sat| sat.seat == 0);
        match menu.choices.turning.step() {
            _ if flier.is_some() => {}
            Some(step) if turn_stick[0].abs() > PUSHED && !turning && !piloting => yaw -= step * turn_stick[0].signum(),
            None if turn_stick[0].abs() > SMOOTH_DEAD && !piloting => yaw -= SMOOTH_TURN * turn_stick[0] * (period as f32 * 1e-9),
            _ => {}
        }
        turning = turn_stick[0].abs() > PUSHED * 0.5;
        let facing = times(lean, about_y(yaw));
        let pose = |i: usize| {
            let (o, p) = (located[i].pose.orientation, located[i].pose.position);
            (times(facing, [o.x, o.y, o.z, o.w]), maths::rotate(facing, [p.x, p.y, p.z]))
        };
        let seconds = period as f32 * 1e-9;
        engine.particles.advance(seconds);
        engine.ruts.advance(seconds);
        let ahead = maths::rotate(pose(0).0, [0.0, 0.0, -1.0]);
        let length = ahead[0].hypot(ahead[2]).max(1e-3);
        let (ax, az) = (ahead[0] / length, ahead[2] / length);
        let mut waves = started.elapsed().as_secs_f32() % WAVES_LOOP;
        // How far into the server's clock this frame is, seconds, which the clouds go by: alone, the
        // time since the start.
        let mut clock = started.elapsed().as_secs_f64();
        // The trigger that pressed something in the menu fires nothing until it is let go.
        let trigger = fire.state(&session, oxr::Path::NULL).ok();
        trigger_spent &= trigger.is_some_and(|state| state.current_state);
        let mut menu_at = None;
        if menu.open {
            let eye: [f32; 3] = std::array::from_fn(|k| (pose(0).1[k] + pose(1).1[k]) * 0.5);
            let hung = menu.hang(eye, ahead);
            // The pointer is the right controller's aim.
            let ray = controllers[1].1.locate(&stage, state.predicted_display_time).ok().filter(|aim| aim.location_flags.contains(oxr::SpaceLocationFlags::POSITION_VALID | oxr::SpaceLocationFlags::ORIENTATION_VALID)).map(|aim| {
                let (o, p) = (aim.pose.orientation, aim.pose.position);
                (maths::rotate(facing, [p.x, p.y, p.z]), maths::rotate(times(facing, [o.x, o.y, o.z, o.w]), [0.0, 0.0, -1.0]))
            });
            let pulled = trigger.is_some_and(|state| state.changed_since_last_sync && state.current_state);
            let (asked, touched) = menu.point(ray, pulled);
            if touched {
                let _ = kick.apply_feedback(&session, oxr::Path::NULL, &oxr::HapticVibration::new().duration(oxr::Duration::from_nanos((TOUCHED.0 * 1e9) as i64)).amplitude(TOUCHED.1).frequency(oxr::FREQUENCY_UNSPECIFIED));
            }
            if asked != Asked::Nothing {
                trigger_spent = true;
                if let Some(path) = &options.choices
                    && let Err(error) = std::fs::write(path, menu.choices.written())
                {
                    log::warn!("the choices could not be kept in {}: {error}", path.display());
                }
            }
            if asked == Asked::Drop
                && let Some(session) = link.as_mut().and_then(|link| link.client.session())
            {
                session.send_reliable(client_core::messages::encode_phone(PHONE_AIRDROP, 0));
            }
            if asked == Asked::Join {
                let (query, now) = (menu.choices.query(options.at), started.elapsed().as_secs_f64());
                match &mut link {
                    Some(link) => {
                        log::info!("joining again as {query}");
                        link.rejoin(&query, now);
                    }
                    None => link = join(&query, now)?,
                }
                menu.joined();
                // The channel is the server's to introduce afresh on the new session.
                channel = menu.choices.voice.clone();
                chat = None;
            }
            menu_at = menu.open.then_some(hung);
        }
        let firing = !idle && !trigger_spent && trigger.is_some_and(|state| state.current_state);
        bodies.clear();
        // Where the dash's figures are hung this frame, if they are.
        let mut dash_at: Option<([f64; 3], [f32; 4])> = None;
        shining.clear();
        figures.clear();
        joints.clear();
        own.clear();
        scars.clear();
        // The way the gun in the hand points, in the world: the mark of a hit is laid where it points.
        let mut aimed = None;
        // Where the lens of the scope on the gun in the hand is hung, from the floor, and how it is
        // turned; and what the scope sees, while an eye is behind it.
        let mut lens_at: Option<([f32; 3], [f32; 4])> = None;
        let mut scoped: Option<vkengine::engine::Scope> = None;
        // How far off what the sight the player looks through is laid on is, metres.
        let mut ranged = None;
        // Where a Titan's foot came down this frame, and how fast it was falling if it slammed down out
        // of the air, to be heard.
        let mut stomped: Vec<([f64; 3], Option<f32>)> = Vec::new();
        // Where a Skua's foot came down this frame, or its fold began.
        let mut trod: Vec<([f64; 3], f32)> = Vec::new();
        if let Some(link) = &mut link {
            // On foot: the soldier walks the way the head faces, a tick at a time, and the floor of the
            // play area goes with their feet.
            let now = started.elapsed().as_secs_f64();
            let elapsed = last_frame.elapsed().as_secs_f32();
            last_frame = Instant::now();
            let now_standing = link.pump(now).clone();
            if now_standing != standing {
                log::info!("link: {now_standing:?}");
                match (&standing, &now_standing) {
                    // A session lost on the way: the player is told as the link joins again.
                    (Standing::Playing, Standing::Reconnecting(_)) => notice.show("Connection lost: joining again", now),
                    (Standing::Reconnecting(_), Standing::Playing) => notice.show("Back in the game", now),
                    // Joining again by itself cannot help: the menu says why, and its Play tries.
                    (_, Standing::Stopped(why)) => menu.stopped(why),
                    _ => {}
                }
                standing = now_standing;
            }
            if link.failure != failure {
                failure.clone_from(&link.failure);
                log::info!("link: no session, {}", failure.as_deref().unwrap_or("for no reason given"));
            }
            let pressed = |action: &oxr::Action<bool>| !idle && action.state(&session, oxr::Path::NULL).is_ok_and(|s| s.current_state);
            // The slots in turn, and after the last of them empty hands; in a seat B is the lamps'.
            let in_seat = link.client.own.as_ref().is_some_and(|own| own.seated.is_some());
            if !idle && next.pressed(&session) && !in_seat {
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
            if !idle && measure.pressed(&session) {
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
                let palm = controllers[side].0.locate(&stage, state.predicted_display_time).ok().filter(|palm| !idle && palm.location_flags.contains(oxr::SpaceLocationFlags::POSITION_VALID));
                if let Some(palm) = palm {
                    let p = palm.pose.position;
                    // The ape's arm is longer than the player's: its hand is further out from the neck, the same way.
                    // In a seat the hand is where the controller is, so that it lands on the wheel or the
                    // stick where the grip takes them.
                    let neck = [between[0], between[1] - APE_NECK, between[2]];
                    let arm = if seated { 1.0 } else { APE_ARM };
                    let hand: [f32; 3] = std::array::from_fn(|k| neck[k] + ([p.x, p.y, p.z][k] - neck[k]) * arm);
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
                && let (Some(hands), Some(shape)) = (&people.hands, people.weapon(in_hand))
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
            // A grenade in the hand is thrown by letting the trigger go, not by pulling it.
            let grenade = !idle && def(in_hand).is_some_and(|item| item.kind == ItemKind::Grenade);
            let (pressed_trigger, firing) = (firing, firing && !grenade);
            // A gun brought up so an eye is behind its sights is aimed.
            let seen_from = maths::rotate(facing, between);
            aimed = gun.map(|gun| gun.along);
            let eye_from = |eye: usize| -> [f32; 3] { std::array::from_fn(|k| pose(eye).1[k] - seen_from[k]) };
            // A gun with a scope has its lens, and the eye nearest the scope's line looks through
            // it: what it sees along the barrel is drawn into the lens, larger, with a crosshair.
            let through = gun.zip(scope::sight_of(in_hand)).and_then(|(gun, sight)| {
                use scope::Mounted;
                let through = (0..2).filter_map(|eye| sight.through(&gun, eye_from(eye))).min_by(|a, b| a.off.total_cmp(&b.off));
                let (middle, turned) = sight.lens(&gun);
                lens_at = Some((std::array::from_fn(|k| seen_from[k] + middle[k]), turned));
                lens_sheet.clear();
                sight.draw(through.map(|through| through.half), &mut lens_sheet);
                through
            });
            scoped = through.map(|through| {
                let eye = through.scope.eye;
                vkengine::engine::Scope { eye: vkengine::engine::Eye { position: std::array::from_fn(|k| seen_from[k] + eye.position[k]), ..eye }, ..through.scope }
            });
            let sighted = through.is_some() || gun.is_some_and(|gun| (0..2).any(|eye| gun.sighted(eye_from(eye))));
            tally.sighted = sighted;
            tally.scoped |= through.is_some();
            // A ride nobody steers: the button that gets in, every two seconds while on the
            // ground, and then the stick held.
            // The server takes the button that gets in and out as a press for every tick's input
            // that carries it, so a press of it goes out with one tick's input alone, however long
            // the button is held.
            if !idle && board.pressed(&session) {
                taps |= BUTTON_USE;
            }
            // In a seat the button that reloads moves to the next free seat, a seat a press.
            let reloading = reload.state(&session, oxr::Path::NULL).ok().filter(|_| !idle);
            // A machine with two forms has one seat, and there the button folds it (the browser's Y).
            let folding = riding.as_ref().is_some_and(|sat| sat.seat == 0 && vehicle_def(sat.kind).folds.is_some());
            if seated && !piloting && reloading.is_some_and(|state| state.changed_since_last_sync && state.current_state) {
                taps |= if folding { BUTTON_FOLD } else { BUTTON_RELOAD };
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
                let hands = match (options.ride, idle) {
                    (true, _) => rehearsed(head, sat.facing, now),
                    (false, true) => [PilotHand::default(); 2],
                    (false, false) => [hand(0), hand(1)],
                };
                ducked = !idle && head[1] < sat.head[1] - if ducked { DUCK * 0.6 } else { DUCK };
                fists_from_hands(head, hands, sat.facing, times(undone(sat.hull), about_y(yaw)))
            });
            ducked &= piloting;
            // A Titan's pilot sends a missile up from its shoulder with the left trigger, once a pull;
            // in any other seat it loads a gun's other kind of round (the browser's Q).
            // The left trigger of a hand on a cockpit's stick fires instead.
            if seated && !idle && launch.pressed(&session) && pilot_hands.holds(0) != Some(cockpit::Control::Stick) {
                taps |= if piloting || folding { BUTTON_CHUTE } else { BUTTON_AMMO };
            }
            let buttons = if piloting {
                // The cannon in its fist is the mount's own trigger, which running would hold back.
                // X switches the searchlight in its visor, as the browser's L does.
                BUTTON_FIRST_PERSON
                    | if pressed(&reload) { BUTTON_JUMP } else { 0 }
                    | if pressed(&jump) { BUTTON_LAMP } else { 0 }
                    | if firing || (options.ride && now % 6.0 < 2.0) { BUTTON_ALT } else { 0 }
                    | if ducked { BUTTON_CROUCH } else { 0 }
            } else if is_ape {
                // On its hands an ape goes by them alone: a squeezed grip has its hand take hold,
                // and what the other buttons do to a soldier's legs they do not do to it.
                let closed = |side: usize| !idle && squeeze.state(&session, sides[side]).is_ok_and(|state| state.current_state > SQUEEZED);
                BUTTON_FIRST_PERSON
                    | if closed(0) { BUTTON_GRAB_LEFT } else { 0 }
                    | if closed(1) { BUTTON_GRAB_RIGHT } else { 0 }
                    | if firing { BUTTON_FIRE } else { 0 }
                    | if pressed(&reload) { BUTTON_RELOAD } else { 0 }
                    | if sighted { BUTTON_ALT } else { 0 }
            } else {
                // In a seat, under the canopy, in the water and as a ghost.
                // A rocket launcher's gunner holds its pack up with the right grip, as the browser's
                // right mouse button does.
                let raising = !idle
                    && tally.seat.is_some_and(|(kind, seat)| raises(kind, usize::from(seat)))
                    && squeeze.state(&session, sides[1]).is_ok_and(|state| state.current_state > SQUEEZED);
                BUTTON_FIRST_PERSON
                    | if pressed(&run) { BUTTON_RUN } else { 0 }
                    | if pressed(&jump) { BUTTON_JUMP } else { 0 }
                    | if firing || (options.ride && seated && now % 4.0 < 0.2) { BUTTON_FIRE } else { 0 }
                    | if !seated && pressed(&reload) { BUTTON_RELOAD } else { 0 }
                    // In the driver's seat B switches the vehicle's lamps, as the browser's L does
                    // (A is the next seat, and X the handbrake): the server switches them on a
                    // fresh press.
                    | if driving && pressed(&next.0) { BUTTON_LAMP } else { 0 }
                    | if sighted || raising { BUTTON_ALT } else { 0 }
            };
            // With two sticks a pilot turns the Titan with either.
            let flown = if piloting { [(flown[0] + turn_stick[0]).clamp(-1.0, 1.0), flown[1]] } else { flown };
            // In a seat the stick pushed up or down walks a mortar's range dial, as the browser's W
            // and S do: the server reads it of a mortar's gunner alone.
            let buttons = buttons
                | match (seated, flown[1]) {
                    (true, up) if up > DIAL_PUSHED => BUTTON_RANGE_UP,
                    (true, down) if down < -DIAL_PUSHED => BUTTON_RANGE_DOWN,
                    _ => 0,
                };
            // The muzzle from the middle of the capsule. On its hands that is the play area's
            // `anchor`; off them the capsule stands on the play area's middle, `STAND_CENTRE` over its floor.
            let from = if is_ape { eyes } else { [seen_from[0], seen_from[1] - STAND_CENTRE, seen_from[2]] };
            let barrel = gun.map(|gun| {
                let (yaw, pitch) = gun.look();
                Barrel { muzzle: [from[0] + gun.muzzle[0], from[1] + gun.muzzle[1], from[2] + gun.muzzle[2]], yaw, pitch, speed: 0.0 }
            });
            // The hand a grenade is in, where it is from the middle of the capsule and how it moves,
            // as fast as an ape's longer arm carries it.
            let hand = palms[1].filter(|_| grenade).and_then(|_| {
                let (_, moving) = controllers[1].0.relate(&stage, state.predicted_display_time).ok()?;
                let velocity = match moving.velocity_flags.contains(oxr::SpaceVelocityFlags::LINEAR_VALID) {
                    true => moving.linear_velocity,
                    false => oxr::Vector3f::default(),
                };
                let arm = if is_ape { APE_ARM } else { 1.0 };
                let velocity = maths::rotate(facing, [velocity.x, velocity.y, velocity.z]).map(|v| v * arm);
                Some((std::array::from_fn(|k| from[k] + reach[1][k] - eyes[k]), velocity))
            });
            let sent = throw.frame(now, grenade, pressed_trigger, hand);
            if sent.thrown {
                taps |= BUTTON_FIRE;
                if let Some(barrel) = sent.barrel {
                    log::info!("thrown at {:.1} m/s, {:.0}° up", barrel.speed, barrel.pitch.to_degrees());
                }
                let felt = oxr::HapticVibration::new().duration(oxr::Duration::from_nanos((THROWN.0 * 1e9) as i64)).amplitude(THROWN.1).frequency(oxr::FREQUENCY_UNSPECIFIED);
                let _ = kick.apply_feedback(&session, oxr::Path::NULL, &felt);
            }
            let barrel = sent.barrel.or(barrel);
            // Yaw 0 faces -z, and turns to the left as it grows.
            let mut intent = Intent { barrel, strafe: flown[0], forward: flown[1], yaw: (-ax).atan2(-az), pitch: ahead[1].clamp(-1.0, 1.0).asin(), buttons, slot, hands, reach: Some(reach), ..Intent::default() };
            // A ride nobody steers walks to the nearest vehicle first, to under a Titan's hull.
            if let (true, false, Some([x, z])) = (options.ride && link.client.predictor.state.grounded, seated, nearest) {
                let (dx, dz) = ((x - floor[0]) as f32, (z - floor[2]) as f32);
                if dx.hypot(dz) > 1.5 {
                    intent = Intent { strafe: 0.0, forward: 1.0, yaw: (-dx).atan2(-dz), ..intent };
                }
            }
            // A pilot in a cockpit flies with the stick and the levers in it, which the hands take hold
            // of, or with the thumbsticks. A helicopter's lift lever is its collective.
            let cockpit = riding.as_ref().filter(|sat| sat.seat == 0).and_then(|sat| Some((sat, shared::cockpit::cockpit(sat.kind)?)));
            if let (Some(way), Some((sat, cockpit))) = (flier, cockpit) {
                // Where each closed grip is in the hull's frame: the head's point of the play area is
                // at the pilot's eye.
                let hand = |i: usize| -> Option<[f32; 3]> {
                    let palm = controllers[i].0.locate(&stage, state.predicted_display_time).ok().filter(|palm| palm.location_flags.contains(oxr::SpaceLocationFlags::POSITION_VALID))?;
                    let closed = !idle && squeeze.state(&session, sides[i]).is_ok_and(|state| state.current_state > SQUEEZED);
                    let p = palm.pose.position;
                    let from_head = maths::rotate(facing, [p.x - sat.head[0], p.y - sat.head[1], p.z - sat.head[2]]);
                    let inside = maths::rotate(undone(sat.hull), from_head);
                    closed.then(|| std::array::from_fn(|k| cockpit.eye[k] + inside[k]))
                };
                let rate = match vehicle_def(sat.kind).spec.lift {
                    shared::vehicles::Lift::Fighter(fighter) => fighter.throttle_rate,
                    _ => 1.0,
                };
                let throttle = link.client.world.physics.car_throttle(sat.vehicle).unwrap_or(pilot_hands.lever);
                // The thumbsticks, as the hand that holds the stick has them: its thumb is the
                // stick's hat, which pushes aside and climbs.
                let thumbs = if idle { [[0.0; 2]; 2] } else { [stick(&fly), stick(&turn)] };
                let held_by = (0..2).find(|&side| pilot_hands.holds(side) == Some(cockpit::Control::Stick));
                let left = if held_by == Some(0) { [0.0; 2] } else { left_stick };
                let thumbed = flying::dead(left[1]) != 0.0;
                // An aeroplane's lever clicks into notches; it is set up again when the seat changes.
                let aeroplane = matches!(way, flying::Way::Wing);
                if aeroplane != pilot_hands.is_notched() {
                    pilot_hands = if aeroplane { cockpit::Pilot::aeroplane() } else { cockpit::Pilot::take(throttle) };
                }
                let worked = pilot_hands.work(&cockpit, [hand(0), hand(1)], throttle, rate, thumbed);
                for side in (0..2).filter(|&side| worked.changed[side]) {
                    let felt = oxr::HapticVibration::new().duration(oxr::Duration::from_nanos((LEVER_FELT.0 * 1e9) as i64)).amplitude(LEVER_FELT.1).frequency(oxr::FREQUENCY_UNSPECIFIED);
                    let _ = thump.apply_feedback(&session, sides[side], &felt);
                }
                // Only the Ion's and the Anvil's stick has a hat: an aeroplane's thumb would only roll
                // it and work the throttle again, and a helicopter's would bank it again.
                let fighter = matches!(way, flying::Way::Fighter { .. });
                let hat = worked.stick_hand.filter(|_| fighter).map_or([0.0; 2], |side| thumbs[side].map(flying::dead));
                let right = match worked.stick {
                    Some(stick) => stick,
                    // The right thumb is the hat while the right hand holds the stick.
                    None if worked.stick_hand == Some(1) => [0.0; 2],
                    None => right_stick,
                };
                // The hand on the lift lever, as the hand on the invisible lever is read: the Ion's
                // throttle is the other lever's, so its move ahead is not.
                let lifted = worked.lift.map(|[x, y, z]| if fighter { [x, y, 0.0] } else { [x, y, z] });
                let sticks = flying::Sticks { right, left, lever: lifted };
                if let flying::Way::Rotor(rotorcraft) = way {
                    lever.work(rotorcraft, &sticks, seconds);
                    pilot_hands.lift = lever.value;
                }
                let nose = maths::rotate(sat.hull, [0.0, 0.0, -1.0]);
                let asked = flying::fly(way, (-nose[0]).atan2(-nose[2]), nose[1].clamp(-1.0, 1.0).asin(), &sticks, &lever);
                let climb = if hat[1] > flying::STICK_PUSHED { BUTTON_JUMP } else if hat[1] < -flying::STICK_PUSHED { BUTTON_RUN } else { 0 };
                // The trigger of the hand on the stick fires its guns.
                let trigger = match worked.stick_hand {
                    Some(0) => !idle && launch.0.state(&session, oxr::Path::NULL).is_ok_and(|state| state.current_state),
                    _ => false,
                };
                intent = Intent {
                    strafe: (asked.strafe + hat[0]).clamp(-1.0, 1.0),
                    forward: worked.forward.unwrap_or(asked.forward),
                    yaw: asked.yaw,
                    pitch: asked.pitch,
                    // The left thumbstick pushed past its middle works an aeroplane's throttle over the lever's notch.
                    buttons: intent.buttons | if asked.buttons != 0 { asked.buttons } else { worked.buttons } | climb | if trigger { BUTTON_FIRE } else { 0 },
                    collective: asked.collective,
                    ..intent
                };
                lever_grip = None;
                shown_lever = matches!(way, flying::Way::Rotor(_)).then_some(lever.value);
            } else if let (Some(way), Some(sat)) = (flier, riding.as_ref()) {
                pilot_hands = cockpit::Pilot::default();
                let palm = controllers[0].0.locate(&stage, state.predicted_display_time).ok().filter(|palm| palm.location_flags.contains(oxr::SpaceLocationFlags::POSITION_VALID));
                let closed = !idle && squeeze.state(&session, sides[0]).is_ok_and(|state| state.current_state > SQUEEZED);
                let held = palm.filter(|_| closed).map(|palm| [palm.pose.position.x, palm.pose.position.y, palm.pose.position.z]);
                if held.is_some() != lever_grip.is_some() {
                    let felt = oxr::HapticVibration::new().duration(oxr::Duration::from_nanos((LEVER_FELT.0 * 1e9) as i64)).amplitude(LEVER_FELT.1).frequency(oxr::FREQUENCY_UNSPECIFIED);
                    let _ = thump.apply_feedback(&session, sides[0], &felt);
                }
                lever_grip = held.map(|at| lever_grip.unwrap_or(at));
                // How far it has moved since it closed, along the hull's own right, up and nose.
                let moved = held.zip(lever_grip).map(|(at, from)| {
                    let moved = maths::rotate(facing, std::array::from_fn(|k| at[k] - from[k]));
                    let along = |axis: [f32; 3]| {
                        let axis = maths::rotate(sat.hull, axis);
                        moved[0] * axis[0] + moved[1] * axis[1] + moved[2] * axis[2]
                    };
                    [along([1.0, 0.0, 0.0]), along([0.0, 1.0, 0.0]), along([0.0, 0.0, -1.0])]
                });
                let sticks = flying::Sticks { right: right_stick, left: left_stick, lever: moved };
                if let flying::Way::Rotor(rotorcraft) = way {
                    lever.work(rotorcraft, &sticks, seconds);
                }
                let nose = maths::rotate(sat.hull, [0.0, 0.0, -1.0]);
                let asked = flying::fly(way, (-nose[0]).atan2(-nose[2]), nose[1].clamp(-1.0, 1.0).asin(), &sticks, &lever);
                shown_lever = matches!(way, flying::Way::Rotor(_)).then_some(lever.value);
                intent = Intent { strafe: asked.strafe, forward: asked.forward, yaw: asked.yaw, pitch: asked.pitch, buttons: intent.buttons | asked.buttons, collective: asked.collective, ..intent };
            } else {
                lever_grip = None;
                shown_lever = None;
                pilot_hands = cockpit::Pilot::default();
            }
            // A car's driver steers with their hands on its wheel, and with a seat that has no gun
            // of its own the triggers are its pedals: the right accelerates, the left brakes and
            // then reverses ([docs/VEHICLES.md#cockpits](../../../docs/VEHICLES.md#steering-wheel-and-speedometer)).
            let car = riding.as_ref().filter(|sat| sat.seat == 0 && flier.is_none()).and_then(|sat| Some((sat, models.of(sat.kind)?.steering?, models.of(sat.kind)?.centre)));
            match car {
                Some((sat, steering, centre)) => {
                    let def = vehicle_def(sat.kind);
                    let eye = def.seat_heads.first().copied().unwrap_or_default();
                    // Where each closed grip is in the model's frame: the head's point of the play area is
                    // at the driver's eye, and the model sits `centre` under the hull's middle.
                    let hand = |i: usize| -> Option<[f32; 3]> {
                        let palm = controllers[i].0.locate(&stage, state.predicted_display_time).ok().filter(|palm| palm.location_flags.contains(oxr::SpaceLocationFlags::POSITION_VALID))?;
                        let closed = !idle && squeeze.state(&session, sides[i]).is_ok_and(|state| state.current_state > SQUEEZED);
                        let p = palm.pose.position;
                        let from_head = maths::rotate(facing, [p.x - sat.head[0], p.y - sat.head[1], p.z - sat.head[2]]);
                        let inside = maths::rotate(undone(sat.hull), from_head);
                        closed.then(|| [eye[0] + inside[0], eye[1] + inside[1] + centre, eye[2] + inside[2]])
                    };
                    let turned = wheel.work(steering.hub, steering.radius, [hand(0), hand(1)], spin::lock(&def.spec) * spin::STEERING_RATIO);
                    for side in (0..2).filter(|&side| turned.changed[side]) {
                        let felt = oxr::HapticVibration::new().duration(oxr::Duration::from_nanos((LEVER_FELT.0 * 1e9) as i64)).amplitude(LEVER_FELT.1).frequency(oxr::FREQUENCY_UNSPECIFIED);
                        let _ = thump.apply_feedback(&session, sides[side], &felt);
                    }
                    wheel_steer = turned.steer;
                    intent.strafe = turned.steer.unwrap_or(intent.strafe);
                    if def.mounts.iter().all(|mount| mount.seat != 0) {
                        let pulled = |side: usize| if idle { 0.0 } else { pedals.state(&session, sides[side]).map_or(0.0, |state| state.current_state) };
                        let (brake, gas) = (pulled(0), pulled(1));
                        // Either pulled past its slack drives; the brake wins over the accelerator.
                        if brake > PEDAL_SLACK {
                            intent.forward = -brake;
                        } else if gas > PEDAL_SLACK {
                            intent.forward = gas;
                        }
                        intent.buttons &= !BUTTON_FIRE;
                    }
                }
                None => {
                    wheel = crate::wheel::Wheel::default();
                    wheel_steer = None;
                }
            }
            nearest = None;
            unstepped = (unstepped + elapsed).min(MOST_TICKS as f32 * TICK_DT);
            while unstepped >= TICK_DT {
                unstepped -= TICK_DT;
                link.tick(Intent { buttons: intent.buttons | std::mem::take(&mut taps), ..intent }, now);
                look = (intent.yaw, intent.pitch);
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
                // The dead sink to the ground, eased, and rise at once with the ghost.
                sunk = if link.client.dead() { (sunk + elapsed / DYING).min(1.0) } else { 0.0 };
                floor[1] -= f64::from(sunk * sunk * (3.0 - 2.0 * sunk) * APE_CENTRE);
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
                figures.push(Figure { parts: [Some(apes.figure), None], position: [0.0; 3], orientation, pose, outfit: None, skin: 0 });
                if let Some((shape, pose)) = weapon {
                    own.push((figures.len(), [0.0; 3]));
                    figures.push(Figure { parts: [Some(shape), None], position: [0.0; 3], orientation: [0.0, 0.0, 0.0, 1.0], pose, outfit: None, skin: 0 });
                }
                let going = link.client.predictor.state;
                tally.ape = Some((own_ape.map_or(0, |ape| ape.touching), going.knock[0].hypot(going.knock[1]).hypot(going.vy), hands.map(|hand| hand.map(|hand| hand.at))));
            }
            if link.client.clock.synced() {
                clock = link.client.clock.tick_at(now) / f64::from(TICK_RATE);
                waves = (clock % f64::from(WAVES_LOOP)) as f32;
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
                rammed.clear();
                caught_up = false;
                fates.forget();
                gibs.forget();
                bleeds.forget();
                dolls.clear();
                grips.forget();
                wears.forget();
                wreckage.forget(&mut engine);
                hull_marks = hull::HullMarks::default();
                flinch.clear();
                if let Some(chat) = &mut chat {
                    chat.reset();
                }
            }
            let mut side = None;
            for event in link.client.events.drain(..) {
                wrist.heard(&event, link.client.local_id, now);
                // The side a battle put the player on is theirs when its world is put back, too.
                if let (ServerMessage::Profiles(_), Some(me)) = (&event, link.client.local_id)
                    && wrist.side_of(me) != crate::menu::Side::Either
                {
                    side = Some(wrist.side_of(me));
                }
                if let ServerMessage::Front(front) = &event {
                    menu.sides = [front.blue.clone(), front.red.clone()];
                    menu.drop = drop_words(front);
                    flying_flags.told(front, now);
                }
                match event {
                    // A hit taken shakes both hands, and a shot of one's own that landed ticks
                    // in the hand that fired it.
                    ServerMessage::Hit(hit) => {
                        let shake = harm.hit(&hit, now);
                        // One that struck someone where it counts is told in a word.
                        if let Some(word) = shared::anatomy::called(hit.part).filter(|_| hit.role == shared::protocol::HIT_DEALT) {
                            notice.add(word, now);
                        }
                        if let Some(sound) = &mut sound {
                            if hit.role == shared::protocol::HIT_DEALT { sound.hit(hit.kind == shared::protocol::HIT_KILL) } else { sound.hurt(f32::from(hit.amount)) }
                        }
                        let felt = oxr::HapticVibration::new().duration(oxr::Duration::from_nanos((f64::from(shake.seconds) * 1e9) as i64)).amplitude(shake.amplitude.clamp(0.0, 1.0)).frequency(oxr::FREQUENCY_UNSPECIFIED);
                        let _ = if shake.both { thump.apply_feedback(&session, oxr::Path::NULL, &felt) } else { kick.apply_feedback(&session, oxr::Path::NULL, &felt) };
                        tally.hits += 1;
                    }
                    // What is worth only 1, as a bot killed, would be before the eyes all the time: it counts on the wrist alone.
                    ServerMessage::Earned(earned) if earned.merit > 1 => notice.add(&format!("+{} {}", earned.merit, earned.what), now),
                    // What is called out to the player's side of a front is read before their eyes, and heard.
                    ServerMessage::Notice(called) if matches!(called.kind, shared::protocol::NOTICE_ORDER | shared::protocol::NOTICE_ALARM) => {
                        let alarm = called.kind == shared::protocol::NOTICE_ALARM;
                        notice.call(&called.text, alarm, now);
                        if let Some(sound) = &mut sound {
                            sound.radio(alarm);
                        }
                    }
                    ServerMessage::Marks(marks) => hull_marks.told(&marks.marks),
                    ServerMessage::Kill(kill) => {
                        harm.killed(&kill);
                        fates.killed(&kill);
                        // The blow throws the body as it falls, if it is seen, as the browser's `Gore.die` has it.
                        if models.people.as_ref().is_some_and(|people| people.figures.drawn(kill.victim)) {
                            dolls.kill(kill.victim, kill.style, f64::from(kill.yaw) / 1000.0, f64::from(kill.power) / 5.0);
                        }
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
                                OBJ_TREE => streamer.fell(object.col, object.row, object.index, object.stage, 0.0, 0.0, object.stage == shared::consts::GROWN_CLEARED),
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
                            // What the prediction drew already raised its dust then.
                            let shown = rammed.confirmed(building.col, building.row, building.index, building.blasted.iter().chain(&building.fell).copied());
                            streamer.carve(building.col, building.row, building.index, &building.blasted, &building.fell, point);
                            if carved.live && shown < cells {
                                effects::crumble(&mut engine.particles, building.point.map(|cm| f64::from(cm) / 100.0), (((cells - shown) as f32).cbrt() * CRUMBLE).min(CRUMBLE_MOST));
                            }
                            tally.gone += cells;
                        }
                    }
                    // A joiner's craters are marked only: their ground comes in `Dug`.
                    ServerMessage::Cratered(cratered) if cratered.live => {
                        for crater in &cratered.craters {
                            streamer.crater(Bowl::from(crater));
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
                    // The voice channel's signalling, and a player gone from it.
                    ServerMessage::Rtc(rtc) => {
                        if let Some(chat) = &mut chat {
                            chat.receive(rtc.peer, rtc.kind, &rtc.json, now);
                        }
                    }
                    ServerMessage::Leave(leave) => {
                        if let Some(chat) = &mut chat {
                            chat.forget(leave.id);
                        }
                    }
                    _ => {}
                }
            }
            if let Some(side) = side {
                link.join_next(crate::menu::Choices { side, ..menu.choices.clone() }.query(options.at));
            }
            // The holes the prediction broke and gave up on are put back, after the server's `Carved`
            // of this frame have confirmed theirs (a stalled line brings a ram's `Carved` and the
            // snapshot that gives up on it together), and before those it broke since are drawn:
            // giving up drops what was not yet taken, so what is left came after.
            if link.client.driver.forgotten != rams_forgotten {
                rams_forgotten = link.client.driver.forgotten;
                rammed.forget(&mut streamer);
            }
            for ram in link.client.driver.breaches.drain(..) {
                let cells = rammed.breached(&mut streamer, &ram);
                if cells > 0 {
                    effects::crumble(&mut engine.particles, ram.point.map(f64::from), ((cells as f32).cbrt() * CRUMBLE).min(CRUMBLE_MOST));
                }
            }
            // The voice chat, made once there is a channel and something to hear it with. The
            // microphone sends while the left hand is held up to the mouth, or always, as chosen.
            if channel.is_none() {
                chat = None;
            }
            if let (Some(_), Some(sound), None) = (&channel, &sound, &chat) {
                chat = Some(voice::Chat::new(runtime.handle().clone(), mic.clone(), sound.heard.clone(), vec![voice::STUN.to_owned()], voice::local_address()));
            }
            if let Some(chat) = &mut chat {
                microphone.open(&mic, now);
                let was = hand_to_mouth;
                hand_to_mouth = !idle
                    && menu.choices.talk == Talk::Hand
                    && controllers[0].0.locate(&stage, state.predicted_display_time).ok().filter(|palm| palm.location_flags.contains(oxr::SpaceLocationFlags::POSITION_VALID)).is_some_and(|palm| {
                        let o = located[0].pose.orientation;
                        let p = palm.pose.position;
                        voice::at_mouth(between, [o.x, o.y, o.z, o.w], [p.x, p.y, p.z], was)
                    });
                // The hand feels the microphone come on.
                if hand_to_mouth && !was {
                    let felt = oxr::HapticVibration::new().duration(oxr::Duration::from_nanos((TALK_TICK.0 * 1e9) as i64)).amplitude(TALK_TICK.1).frequency(oxr::FREQUENCY_UNSPECIFIED);
                    let _ = thump.apply_feedback(&session, oxr::Path::NULL, &felt);
                }
                chat.set_talking(!idle && (menu.choices.talk == Talk::Open || hand_to_mouth));
                let local = link.client.local_id;
                let mut relay = link.client.session();
                chat.update(local, now, |signal| {
                    if let Some(relay) = relay.as_mut() {
                        relay.send_reliable(shared::protocol::encode(&shared::protocol::Rtc { tag: shared::protocol::C_RTC, peer: signal.peer, kind: signal.kind, json: signal.json }));
                    }
                });
                if now - speaking.1 > SPEAKING_EVERY {
                    speaking = (sound.as_ref().map_or_else(Vec::new, |sound| sound.heard.speaking()), now);
                }
            }
            // Everyone else, a little behind the newest snapshot and blended between two.
            // Those on foot are posed by the soldier's rig, as what they do; the rest are rigid.
            if let Some(people) = &mut models.people {
                people.figures.begin(&mut dolls);
            }
            if let Some(apes) = &mut models.apes {
                apes.begin(&mut dolls);
            }
            chutes.begin();
            if link.client.clock.synced() {
                let tick = link.client.clock.tick_at(now) - link.client.clock.interp_delay();
                // Everyone else as the browser draws them at that moment, from the same store.
                link.client.entities.store.sample(tick);
                // The rounds in the air are seen at the same moment as those who fired them.
                // In a seat the play area rides with the hull as it is drawn: the point of it the
                // head was at on sitting down stays at the seat's head, it turns as the hull turns
                // about +y, and it leans and pitches as the hull does, so that the cabin stays
                // still round the player and the horizon tilts. The turn and the lean are taken
                // up in the next frame's view.
                let mut ridden = None;
                // The vehicle the player drives is where their own prediction has it.
                let predicted = link.client.driver.driving().zip(link.client.driver.pose(unstepped / TICK_DT, elapsed));
                let driven = predicted.map(|(id, pose)| (id, pose.position, pose.rotation));
                // The steering of the vehicle one drives, as one turns it, not as the server says it back.
                let steered = predicted.map(|(id, pose)| (id, wheel_steer.unwrap_or(pose.steer)));
                tally.car = tally.car.max(link.client.driver.last_correction);
                match others::seat(&link.client.entities.store, link.client.local_id, driven) {
                    Some(seat) => {
                        ridden = Some(seat.vehicle);
                        let raw = located[0].pose.position;
                        let pilot = seat.kind == KIND_TITAN && seat.seat == 0;
                        // A drone or a missile flies where its flier looks: the world stays still round
                        // them, or turning with it would have it chase their look round and round.
                        let steered = is_drone(seat.kind);
                        if riding.as_ref().is_some_and(|sat| sat.vehicle != seat.vehicle) {
                            riding = None;
                        }
                        let sat = riding.get_or_insert_with(|| {
                            let o = located[0].pose.orientation;
                            let faced = maths::rotate([o.x, o.y, o.z, o.w], [0.0, 0.0, -1.0]);
                            let faced = (-faced[0]).atan2(-faced[2]);
                            // A pilot takes the seat facing the way the Titan does.
                            if pilot {
                                yaw = seat.heading - faced;
                            }
                            // A helicopter's lever is taken up where it should start.
                            if let Some(flying::Way::Rotor(rotorcraft)) = flying::Way::of(seat.kind, seat.seat) {
                                let newest = link.client.entities.replica.newest();
                                let entity = newest.and_then(|scene| scene.binary_search_by_key(&seat.vehicle, |(id, _)| *id).ok().map(|at| &scene[at].1));
                                let rotor = entity.and_then(|entity| entity.thrust.as_ref()).map_or(0.0, |thrust| f32::from(thrust.air) / 255.0);
                                let head = seat.head.map(|v| v as f32);
                                let height = link.client.world.physics.cast_ray_static(head, [0.0, -1.0, 0.0], 500.0).unwrap_or(500.0);
                                lever.take(rotorcraft, rotor, height);
                                log::info!("the collective taken at {:.2} (rotor {rotor:.2}, {height:.0} m up)", lever.value);
                            }
                            Riding { head: [raw.x, raw.y, raw.z], heading: seat.heading, facing: faced, hull: seat.orientation, pilot, vehicle: seat.vehicle, kind: seat.kind, seat: seat.seat }
                        });
                        sat.hull = seat.orientation;
                        let anchor = maths::rotate(facing, sat.head);
                        floor = std::array::from_fn(|k| seat.head[k] - f64::from(anchor[k]));
                        let turn = (seat.heading - sat.heading + PI).rem_euclid(TAU) - PI;
                        sat.heading = seat.heading;
                        if !steered {
                            yaw += turn;
                        }
                        // A Titan leans as it walks and crouches; its cockpit stays level, for the
                        // pilot's stomach.
                        lean = if pilot || steered { NO_TURN } else { times(seat.orientation, about_y(-seat.heading)) };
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
                gunfire.ear = Some((std::array::from_fn(|k| floor[k] + f64::from(head[k])), link.client.local_id));
                // Who is near enough the eyes for the layer the browser lays near its camera (the feet
                // on the ground, the hand on the grip), a scope looked through counting by its zoom,
                // as the browser's `animationFocus` counts it.
                let eyes: [f64; 3] = std::array::from_fn(|k| floor[k] + f64::from((pose(0).1[k] + pose(1).1[k]) * 0.5));
                let zoom = scoped.as_ref().map_or(1.0, |scope| f64::from(scope.zoom));
                // The player's own canopy, over their head.
                let own_state = link.client.predictor.state;
                chutes.own.update(
                    &Under {
                        at: [eyes[0], eyes[1] - crate::chutes::UNDER_EYES, eyes[2]],
                        yaw: f64::from(intent.yaw),
                        velocity: [own_state.knock[0], own_state.vy, own_state.knock[1]].map(f64::from),
                        hung: own_state.chute && riding.is_none() && !link.client.dead(),
                        ground: own_state.grounded.then(|| eyes[1] - f64::from(APE_CENTRE + APE_EYE_HEIGHT)),
                        afloat: false,
                    },
                    f64::from(seconds),
                );
                if let (Some(shapes), Some(own)) = (&models.chutes, link.client.local_id) {
                    shapes.draw(&mut chutes.own, wrist.colour_of(own), eyes, |x, z| link.client.world.ground_at(x, z), &mut bodies);
                }
                let near = |at: [f64; 3]| ((at[0] - eyes[0]).powi(2) + (at[1] - eyes[1]).powi(2) + (at[2] - eyes[2]).powi(2)).sqrt() / zoom < client_core::figure::ik::LAYER_RANGE;
                let mut in_flight = others::in_flight(&link.client.entities.store);
                // A shot from the vehicle one drives leaves its barrel as drawn, as the browser's `Projectiles` draws it.
                {
                    let entities = &mut link.client.entities;
                    let hull = driven.and_then(|(id, position, rotation)| {
                        let sampled = entities.store.sampled_one(id)?;
                        let (place, turn) = (sampled.component::<shared::replicated::Place>()?, sampled.component::<shared::replicated::Orientation>()?);
                        Some(client_core::shells::Hull {
                            sampled: client_core::shells::Pose { position: [place[0], place[1], place[2]], rotation: [turn[0], turn[1], turn[2], turn[3]].map(|c| c as f32) },
                            drawn: client_core::shells::Pose { position: position.map(f64::from), rotation },
                        })
                    });
                    entities.shells.retain(|id| in_flight.iter().any(|shot| shot.id == id));
                    for shot in &mut in_flight {
                        shot.position = entities.shells.drawn(shot.id, shot.position, hull);
                    }
                }
                tally.flying = tally.flying.max(gunfire.draw(tick, seconds, &mut link.client.entities.rounds, &in_flight, &mut bodies, &mut engine.streaks, &mut engine.particles, |at| vkengine::effects::Under::of(at, streamer.surface_at(at[0], at[2]), winter, |x, z| link.client.world.ground_at(x, z)), |at| {
                    // At or under the water's surface, waves and all, or its still level, as the browser's `Surroundings.watery`.
                    let physics = &link.client.world.physics;
                    let (x, z) = (at[0] as f32, at[2] as f32);
                    physics.water_surface(x, z).is_some_and(|surface| at[1] as f32 <= surface.max(physics.water_level(x, z).unwrap_or(surface)) + 0.05)
                }));
                // Whoever fired, swung or threw, as the picture reaches it, is drawn doing so.
                for (id, kick) in gunfire.kicked.drain(..) {
                    if let Some(people) = &mut models.people {
                        people.figures.kicked(id, kick);
                    }
                }
                // What is heard while it lasts: rockets, shells and bombs in flight, each at the
                // velocity it is drawn going.
                for shot in &in_flight {
                    let velocity = shot.heading.map_or([0.0; 3], |heading| heading.map(|c| f64::from(c * shot.speed)));
                    engines.projectile(shot.id, shot.kind, shot.position, velocity);
                }
                // A round through a window breaks its pane, and one that stopped on a window marks
                // nothing else; the rest strike what they met. A blast breaks the panes round it.
                // Glass lands on the ground, or the floor, under where it is thrown.
                let physics = &link.client.world.physics;
                let under = |at: [f64; 3]| physics.cast_ray_static([at[0] as f32, at[1] as f32, at[2] as f32], [0.0, -1.0, 0.0], 60.0).map_or(at[1] - 1.0, |reach| at[1] - f64::from(reach));
                splashes.begin();
                footfalls.begin();
                reloads.begin();
                // The player's own feet, on foot, splash into the water and out of it too.
                if riding.is_none()
                    && let Some(own) = link.client.local_id
                {
                    let state = &link.client.predictor.state;
                    let [x, y, z] = state.position;
                    let feet = [f64::from(x), f64::from(y - if state.ape.is_some() { APE_CENTRE } else { STAND_CENTRE }), f64::from(z)];
                    splashes.wade(own, feet, link.client.world.physics.water_surface(x, z), seconds);
                    // Their own hands, each heard where it comes down.
                    if let Some(hands) = own_ape.filter(|_| !link.client.dead()) {
                        for (side, hard) in footfalls.hands(own, hands.touching, state.knock[0].hypot(state.knock[1]), seconds) {
                            let at: [f64; 3] = std::array::from_fn(|k| f64::from(state.position[k] + hands.reach[side][k]));
                            heard_steps.push((Some(at), crate::steps::footing_at(&link.client.world.physics, &streamer, at, winter, iced), hard));
                        }
                    }
                }
                // Their own gun being reloaded, as far as the server says it has got, and the trigger
                // pulled on an empty one.
                if let Some(own) = link.client.local_id.filter(|_| riding.is_none() && !link.client.dead()) {
                    let progress = link.client.vitals().map_or(0, |vitals| vitals.progress);
                    if progress > 0 {
                        heard_handling.extend(reloads.run(own, in_hand, Some(f32::from(progress) / 255.0), seconds).map(|sound| (None, sound)));
                    }
                    let pulled = !idle && !trigger_spent && trigger.is_some_and(|state| state.changed_since_last_sync && state.current_state);
                    let empty = link.client.own.as_ref().and_then(|own| own.hotbar.as_ref()).and_then(|hotbar| hotbar.slots.get(usize::from(slot))).is_some_and(|held| held.item == in_hand && held.ammo == 0);
                    if pulled && empty && progress == 0 && def(in_hand).is_some_and(|def| def.reload_ticks > 0) {
                        heard_handling.push((None, crate::handling::Handling::Dry));
                    }
                }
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
                    // One that went into the water splashes, and stirs up no dust.
                    if splashes.struck(at, physics.water_surface(at[0] as f32, at[2] as f32), 0.25, 10.0) {
                        continue;
                    }
                    let soft = physics.cast_ray_static([at[0] as f32, at[1] as f32 + 0.5, at[2] as f32], [0.0, -1.0, 0.0], 0.5 + SOFT_OVER).is_some_and(|reach| reach > 0.3);
                    gunfire.strike(at, soft, &mut engine.particles);
                }
                for &(at, radius) in &gunfire.blasted {
                    streamer.glass_blast(&mut engine, at, f64::from(radius), under)?;
                }
                // Each shot, strike and blast is heard from where it was, by the head where it is now.
                if let Some(sound) = &mut sound {
                    let right = maths::rotate(pose(0).0, [1.0, 0.0, 0.0]);
                    let heard_from: [f64; 3] = std::array::from_fn(|k| floor[k] + f64::from(head[k]));
                    sound.listen(Ear { position: heard_from, right, ahead });
                    // The world outside is dulled in a closed cabin, and more under water.
                    let alive = link.client.own.as_ref().is_some_and(|own| own.flags.as_ref().is_none_or(|flags| flags.flags & FLAG_DEAD == 0));
                    let surface = link.client.world.physics.water_surface(heard_from[0] as f32, heard_from[2] as f32);
                    let underwater = surface.is_some_and(|surface| (heard_from[1] as f32) < surface);
                    sound.muffle(Muffle::of(riding.as_ref().map(|sat| (sat.kind, sat.seat)), alive, underwater));
                    surround.at = heard_from;
                    surround.phase = day_phase(options.time, Some(&*link), started.elapsed().as_secs_f64());
                    surround.winter = winter;
                    probe -= seconds;
                    if probe <= 0.0 {
                        probe = crate::ambience::SURROUND_PROBE;
                        crate::ambience::look_round(&mut surround, &link.client.world.physics, &streamer, riding.is_none() && alive, iced);
                    }
                    if let Some(told) = ambience.update(&surround, seconds, &mut calls) {
                        sound.ambience(told);
                    }
                    for call in calls.drain(..) {
                        sound.call(call, surround.indoors);
                    }
                    for event in gunfire.heard.drain(..) {
                        match event {
                            Heard::Shot { at, item } => sound.gunshot(at, item),
                            Heard::Strike { at, soft } => sound.impact(at, soft),
                            Heard::Blast { at, weapon: shared::protocol::WEAPON_TURRET } => sound.turret_off(at),
                            Heard::Blast { at, weapon } => sound.blast(at, weapon),
                            Heard::Crack { at } => sound.crack(at),
                            Heard::Ricochet { at } => sound.ricochet(at),
                            Heard::Crash { at, vehicle } => sound.crash(at, engines.impact_speed(vehicle)),
                            Heard::Scrape { vehicle } => engines.scrape(vehicle),
                            Heard::Launch { at, what } => sound.launch(at, what),
                            Heard::Splash { at } => sound.splash(at, 1.6, 22.0),
                            Heard::Smash { at } => sound.debris(at, SMASHED),
                        }
                    }
                    // A door shuts as the player gets in or out, if they are alive to.
                    let own = link.client.own.as_ref();
                    let seated = own.is_some_and(|own| own.seated.is_some());
                    if seated != was_seated && own.is_some_and(|own| own.flags.as_ref().is_none_or(|flags| flags.flags & FLAG_DEAD == 0)) {
                        sound.door();
                    }
                    was_seated = seated;
                }
                gunfire.heard.clear();
                // The gun of the vehicle the player rides in: the point it nods about and the way it
                // points, in the world, and the hull's place and turn.
                let mut bore = None;
                // The cannon on the forearm of the Titan the player pilots: its muzzle in the world and
                // the way it points.
                let mut cannon = None;
                // The roof gun the player works, if they do: where it nods about in the world and
                // the way it points.
                let mut roof_bore = None;
                let mut turned = Vec::new();
                let mut smoking = Vec::new();
                let mut hulls: HashMap<u32, Ridden> = HashMap::new();
                let mut marked = Vec::new();
                let mut bled = Vec::new();
                let mut everyone = others::shown(&link.client.entities.store, link.client.local_id);
                // Whoever is in a fist of the Titan the player pilots is drawn in that fist as the
                // player's own prediction has it, not a round trip behind where the server has it.
                let gripped = driven.and_then(|(id, position, orientation)| {
                    let told = everyone.iter().find(|shown| shown.id == id)?;
                    let was = told.limbs()?;
                    let own = link.client.driver.limbs(unstepped / TICK_DT)?;
                    let gap: [[f64; 3]; 2] = std::array::from_fn(|hand| {
                        let (mine, theirs) = (maths::rotate(orientation, own.fists[hand]), maths::rotate(told.orientation, was.fists[hand]));
                        std::array::from_fn(|k| f64::from(position[k]) + f64::from(mine[k]) - told.position[k] - f64::from(theirs[k]))
                    });
                    Some((id, gap))
                });
                // The seats taken, but for the player's: a vehicle and a seat of it. Read from everyone
                // drawn, since `everyone` leaves out whoever rides in something.
                let taken: std::collections::HashSet<(u32, u8)> = link
                    .client
                    .entities
                    .store
                    .sampled()
                    .filter(|drawn| Some(drawn.id) != link.client.local_id)
                    .filter_map(|drawn| drawn.entity.seated.as_ref().map(|seated| (seated.vehicle, seated.seat)))
                    .collect();
                // Who drives what: a vehicle with someone in its first seat runs.
                let own_seat = link.client.own.as_ref().and_then(|own| own.seated.as_ref()).map(|seated| (seated.vehicle, seated.seat));
                let driven_ids: std::collections::HashSet<u32> = taken.iter().filter(|(_, seat)| *seat == 0).map(|(vehicle, _)| *vehicle).chain(own_seat.filter(|(_, seat)| *seat == 0).map(|(vehicle, _)| vehicle)).collect();
                let mut heard_vehicles: Vec<crate::engines::Seen> = Vec::new();
                // The vehicles' guns that fired since the frame before: each muzzle, the way it
                // points, how it sounds and how many rounds.
                let mut fired_guns: Vec<([f64; 3], crate::guns::Bang, u8)> = Vec::new();
                // And where each rocket that has just left a launcher's tube went from.
                let mut fired_rockets: Vec<[f64; 3]> = Vec::new();
                gun_counts.begin();
                titans.retain(|_, (.., drawn)| std::mem::take(drawn));
                folders.retain(|_, (_, drawn)| std::mem::take(drawn));
                slides.step(seconds);
                tyres.begin(&mut engine.ruts);
                // How dark it is, for how strongly lamps shine.
                let night = crate::ambience::night_at(day_phase(options.time, Some(&*link), now));
                for shown in &mut everyone {
                    if let Some((titan, gap)) = gripped
                        && let Some(held) = shown.entity.held.as_ref().filter(|held| held.vehicle == titan)
                    {
                        let gap = gap[usize::from(held.hand.min(1))];
                        shown.position = std::array::from_fn(|k| shown.position[k] + gap[k]);
                    }
                    if let Some((_, position, orientation)) = driven.filter(|(id, ..)| *id == shown.id) {
                        shown.position = position.map(f64::from);
                        shown.orientation = orientation;
                    }
                }
                // Before anyone is drawn: what has become of each soldier in sight, and what the
                // ragdolls see of everyone on foot, which brings them into line and runs them on. A
                // ragdoll is made from the pose drawn a frame before.
                let mut fated_of: HashMap<u32, gibs::Fated> = HashMap::new();
                for shown in &everyone {
                    let flags = shown.entity.flags.clone().unwrap_or_default();
                    if matches!(flags.stance, STANCE_GHOST | STANCE_FORM) {
                        continue;
                    }
                    let dead = flags.flags & FLAG_DEAD != 0;
                    let down = flags.stance == STANCE_DOWN;
                    let velocity = shown.entity.motion.as_ref().map_or([0.0; 3], |motion| [motion.knock_x, motion.vy, motion.knock_z].map(|v| f64::from(from_cm_i16(v))));
                    if shown.kind == KIND_APE {
                        if models.apes.is_some() {
                            dolls.see(Fallen { key: ape::DOLL | shown.id, intact: true, down, dead, at: shown.position, velocity, lost: 0 });
                        }
                    } else if let Some(people) = &models.people
                        && people.parts(shown.kind, shown.id, flags.held).is_some()
                    {
                        let limbs = shown.entity.limbs.as_ref().map_or(0, |limbs| limbs.lost);
                        let fate = fates.soldier(shown.id, dead, limbs, seconds);
                        fated_of.insert(shown.id, fate);
                        // One blown to pieces has no body to fall.
                        dolls.see(Fallen { key: shown.id, intact: fate.lost != gibs::ALL, down, dead, at: shown.position, velocity, lost: limbs });
                    }
                }
                let moving = crate::figures::ragdolls(&mut dolls, &link.client.world.physics, eyes, seconds, models.people.as_mut().map(|people| &mut people.figures), models.apes.as_mut());
                tally.ragdolls = tally.ragdolls.max(moving);
                for shown in everyone {
                    let [x, y, z] = shown.position;
                    let flags = shown.entity.flags.clone().unwrap_or_default();
                    // Someone on foot splashes into the water and out of it, and an ape is heard working
                    // its gun (a soldier's gait has them heard as it reloads, below).
                    if matches!(shown.kind, KIND_APE | shared::consts::KIND_SOLDIER | shared::consts::KIND_COMMANDER | shared::consts::KIND_ZOMBIE) && shown.entity.seated.is_none() {
                        let centre = if shown.kind == KIND_APE && shown.entity.reach.is_some() { APE_CENTRE } else { STAND_CENTRE };
                        let level = link.client.world.physics.water_surface(x as f32, z as f32);
                        splashes.wade(shown.id, [x, y - f64::from(centre), z], level, seconds);
                        if shown.kind == KIND_APE && flags.flags & (FLAG_RELOADING | FLAG_DEAD) == FLAG_RELOADING {
                            heard_handling.extend(reloads.run(shown.id, flags.held, None, seconds).map(|sound| (Some(shown.position), sound)));
                        }
                    }
                    // An ape: on its hands, its arms bent to where the server says they are, and
                    // off them as its clips have it. A ghost is smoke, whoever it was.
                    if shown.kind == KIND_APE {
                        if matches!(flags.stance, STANCE_GHOST | STANCE_FORM) {
                            harm.ghost(shown.position, flags.stance == STANCE_FORM, seconds, &mut engine.particles);
                            continue;
                        }
                        if let Some(shapes) = &models.chutes {
                            let feet = y - f64::from(if shown.entity.reach.is_some() { APE_CENTRE } else { STAND_CENTRE });
                            let vy = shown.entity.motion.as_ref().map_or(0.0, |motion| from_cm_i16(motion.vy));
                            let under = Under {
                                at: [x, feet + APE_SHOULDERS, z],
                                yaw: shown.entity.heading.as_ref().map_or(0.0, |heading| f64::from(from_mrad(heading.yaw))),
                                velocity: [shown.velocity[0], vy, shown.velocity[1]].map(f64::from),
                                hung: flags.stance == STANCE_CHUTE && flags.flags & FLAG_DEAD == 0,
                                ground: (flags.flags & FLAG_GROUNDED != 0).then_some(feet),
                                afloat: false,
                            };
                            shapes.draw(chutes.ape(shown.id, &under, seconds), wrist.colour_of(shown.id), eyes, |x, z| link.client.world.ground_at(x, z), &mut bodies);
                        }
                        // Each hand is heard as it comes down on something.
                        if let Some(told) = shown.entity.reach.as_ref().filter(|_| flags.flags & FLAG_DEAD == 0) {
                            let reach = [[told.lx, told.ly, told.lz], [told.rx, told.ry, told.rz]];
                            for (side, hard) in footfalls.hands(shown.id, told.flags, shown.velocity[0].hypot(shown.velocity[1]), seconds) {
                                let at: [f64; 3] = std::array::from_fn(|k| shown.position[k] + f64::from(from_cm_i16(reach[side][k])));
                                heard_steps.push((Some(at), crate::steps::footing_at(&link.client.world.physics, &streamer, at, winter, iced), hard));
                            }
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
                                sitting: false,
                                dead,
                            };
                            let pose = joints.len() as u32;
                            let drawn = apes.pose(shown.id, &seen, seconds, &mut joints);
                            // Knocked down or seen to drop, it falls as a ragdoll as a soldier does,
                            // made from how it stood; up again, it eases out of how it was left.
                            let held = apes.ragdoll(shown.id, [x, y, z], &drawn, &mut dolls, &mut joints, pose as usize);
                            let ragdolled = held.is_some();
                            let (position, orientation) = held.unwrap_or(([x + f64::from(drawn.offset[0]), y + f64::from(drawn.offset[1]), z + f64::from(drawn.offset[2])], drawn.orientation));
                            figures.push(Figure { parts: [Some(apes.figure), None], position, orientation, pose, outfit: None, skin: 0 });
                            // What it holds, in its right hand, along the way it looks.
                            if let (false, false, Some(people)) = (dead, ragdolled, &models.people)
                                && let (Some(hands), Some(shape)) = (&people.hands, people.weapon(flags.held))
                            {
                                let pitch = shown.entity.look.as_ref().map_or(0.0, |look| from_mrad(look.pitch));
                                let aim = times(about_y(heading), [(pitch * 0.5).sin(), 0.0, 0.0, (pitch * 0.5).cos()]);
                                let pose = joints.len() as u32;
                                let gun = hands.place(&people.figures.rig, flags.held, None, Some(Held { palm: drawn.palm, aim }), &mut joints);
                                figures.push(Figure { parts: [Some(shape), None], position: shown.position, orientation: [0.0, 0.0, 0.0, 1.0], pose, outfit: None, skin: 0 });
                                if let Some(gun) = gun {
                                    gunfire.muzzles.insert(shown.id, [x + f64::from(gun.muzzle[0]), y + f64::from(gun.muzzle[1]), z + f64::from(gun.muzzle[2])]);
                                }
                            }
                        }
                        continue;
                    }
                    let parts = models.people.as_ref().and_then(|people| people.parts(shown.kind, shown.id, flags.held));
                    if let (Some(parts), Some(people)) = (parts, models.people.as_mut()) {
                        // A ghost is not a body to see but smoke, and a frame has room for so many joints.
                        if matches!(flags.stance, STANCE_GHOST | STANCE_FORM) {
                            harm.ghost(shown.position, flags.stance == STANCE_FORM, seconds, &mut engine.particles);
                            continue;
                        }
                        // What has become of them, told before anyone was drawn.
                        let Some(&fated) = fated_of.get(&shown.id) else { continue };
                        if joints.len() + people.figures.rig.joints.len() > MAX_JOINTS {
                            // What they lost this frame is thrown in the next they are drawn in.
                            fates.spare(shown.id, fated.thrown);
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
                        // One in an ape's hands hangs limp in them as they are carried; a swimmer strokes
                        // against the water's current, and one a ragdoll has is posed by it.
                        let current = link.client.world.physics.water_flow(x as f32, z as f32);
                        let seen = Seen::of(shown.entity, [x, y, z], shown.velocity, current);
                        // Their feet stand on the ground as the browser's `Terrain` has it.
                        let terrain = &link.client.world;
                        let stood = people.figures.pose(shown.id, &seen, seconds, near([x, y, z]), &mut |x, z| terrain.ground_at(x, z).unwrap_or(f64::NAN), &mut dolls, &mut joints);
                        if let (Some(shapes), Some(canopy)) = (&models.chutes, people.figures.canopy(shown.id)) {
                            shapes.draw(canopy, wrist.colour_of(shown.id), eyes, |x, z| terrain.ground_at(x, z), &mut bodies);
                        }
                        heard_handling.extend(people.figures.handlings(shown.id).iter().map(|&sound| (Some(shown.position), sound.into())));
                        if !seen.dead && !seen.buried && !seen.limp {
                            let feet = [x, y - f64::from(STAND_CENTRE), z];
                            for &hard in people.figures.steps(shown.id) {
                                heard_steps.push((Some(feet), crate::steps::footing_at(&link.client.world.physics, &streamer, feet, winter, iced), hard as f32));
                            }
                        }
                        // A zombie holds nothing, and the gait hides what is in hand with the hands up.
                        let parts = if zombie || !people.figures.shows_weapon(shown.id) { [parts[0], None] } else { parts };
                        // What they have lost of themselves: what was lost just now is thrown from
                        // where the pose has it, and nothing lost is drawn. A body killed outright
                        // is thrown the way the blow went.
                        let dead = flags.flags & FLAG_DEAD != 0;
                        // The dead lie on the ground, whatever height the server's body has.
                        let lying = if dead { ground } else { y + f64::from(stood.offset[1]) };
                        let mut position = [x + f64::from(stood.offset[0] + fated.offset[0]), lying, z + f64::from(stood.offset[2] + fated.offset[2])];
                        let orientation = stood.orientation;
                        // One knocked down, or seen to drop, falls as a ragdoll, thrown as the server
                        // or the blow throws them; the dead lie as they land, and the knocked down get up.
                        let ragdolled = stood.ragdoll.is_some();
                        if let Some(ragdoll) = stood.ragdoll {
                            position = ragdoll.at;
                            // The ground under the body where it was thrown, not where the server has it.
                            let [px, py, pz] = ragdoll.pelvis.map(|c| c as f32);
                            ground = link.client.world.physics.cast_ray_static([px, py + 0.5, pz], [0.0, -1.0, 0.0], 4.0).map_or(ground, |reach| ragdoll.pelvis[1] + 0.5 - f64::from(reach));
                        }
                        // What the other hand has of them is drawn out to it.
                        if let (false, Some((part, hand))) = (ragdolled, carried.and_then(|carried| carried.pulled))
                            && let Some(pull) = people.pulls.iter().find(|pull| pull.part == part)
                        {
                            crate::grip::draw_out(&mut joints[pose as usize..], pull, position, orientation, hand);
                        }
                        // What they wear, tinted as the browser dresses them.
                        let outfit = models::outfit(shown.kind, shown.id, wrist.colour_of(shown.id));
                        let posed = gibs::Posed { position, orientation, palette: &joints[pose as usize..], ground, outfit };
                        // Their blood when they are struck, from the part struck as the pose has it:
                        // the server says where on the body from its middle, and the body is drawn
                        // where the picture has it, not where the server had it as it was struck.
                        let falling = stood.ragdoll.is_some_and(|ragdoll| ragdoll.falling);
                        // A ragdoll is drawn from its pelvis, the rest from the server's middle.
                        let drawn = stood.ragdoll.map_or([position[0], y, position[2]], |ragdoll| ragdoll.pelvis);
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
                            gibs.throw(people.pieces(shown.kind, shown.id), fated.thrown, &posed, fated.yaw, fated.power, &mut engine.particles);
                        }
                        if fated.lost == gibs::ALL {
                            continue;
                        }
                        // The stump of a limb just taken sprays.
                        bleeds.sever(shown.id, gibs::severed(fated.thrown));
                        bleeds.soldier(shown.id, &posed, &people.stumps, seconds, &mut engine.particles, &mut bled);
                        gibs::fold(&mut joints, pose as usize, &people.folding, fated.lost);
                        // A gun falls with the hand that held it.
                        let parts = if fated.lost & gibs::RIGHT_HAND != 0 { [parts[0], None] } else { parts };
                        figures.push(Figure { parts, position, orientation, pose, outfit, skin: people.skin(shown.kind, shown.id) });
                    } else if let Some(parts) = models.of(shown.kind) {
                        let position = [x, y - f64::from(parts.centre), z];
                        // Rocked by the blows it took, about the ground under it; not the one the
                        // player rides, whose cabin, controls and sights stay with the play area.
                        let half = vehicle_def(shown.kind).half_extents();
                        let pivot = [0.0, parts.centre - if shown.kind == KIND_TITAN { TITAN_RIDE_HEIGHT } else { half[1] }, 0.0];
                        let (position, orientation) = drawn(&mut flinch, ridden, shown.id, position, shown.orientation, seconds);
                        // How one built of two is bent, and where its rear car is (`others::rear_of`).
                        let bend = predicted.filter(|(id, _)| *id == shown.id).map_or_else(|| shown.bend(), |(_, pose)| pose.bend);
                        let behind = others::rear_of(shown.kind, [x, y, z], shown.orientation, bend);
                        let damage = shown.entity.damage.as_ref().map(|damage| &damage.parts[..]);
                        let wrecked = shown.entity.flags.as_ref().is_some_and(|flags| flags.flags & FLAG_WRECKED != 0);
                        // How far on its lamps are: switched on by its driver, and out once it is a
                        // wreck or a car's front lamps are smashed.
                        let lit = if crate::lamps::has_lamps(shown.kind) {
                            let alive = shown.entity.health.as_ref().is_some_and(|health| health.hp > 0);
                            let smashed = vehicle_def(shown.kind).car_wheels && damage.is_some_and(|damage| damage[DAMAGE_FRONT] >= wear::LIGHTS_BREAK);
                            let on = shown.entity.flags.as_ref().is_some_and(|flags| flags.flags & FLAG_LAMP != 0) && alive && !smashed;
                            headlights.step(shown.id, on, night, seconds)
                        } else {
                            0.0
                        };
                        // What its tyres or tracks leave on the ground and throw up off it.
                        {
                            let physics = &link.client.world.physics;
                            let steer = shown.entity.steer.as_ref();
                            let rolling = crate::tyres::Rolling {
                                id: shown.id,
                                behind: false,
                                kind: shown.kind,
                                position: [x, y, z],
                                orientation: shown.orientation,
                                steer: steered.filter(|(id, _)| *id == shown.id).map_or_else(|| steer.map_or(0.0, |steer| f32::from(steer.steer) / 127.0), |(_, steer)| steer),
                                throttle: steer.map_or(0.0, |steer| f32::from(steer.throttle) / 127.0),
                                slip: steer.map_or(0.0, |steer| f32::from(steer.slip) / 127.0),
                                powered: driven_ids.contains(&shown.id) && shown.entity.health.as_ref().is_some_and(|health| health.hp > 0),
                            };
                            let land = crate::tyres::Land {
                                ground: &|at| physics.ground_under(at),
                                surface: &|x, z| streamer.surface_at(x, z),
                                water: &|x, z| physics.water_surface(x, z),
                                winter,
                                iced,
                                eye: std::array::from_fn(|k| floor[k] + f64::from(head[k])),
                            };
                            tyres.roll(&rolling, &land, seconds, &mut engine.ruts, &mut engine.particles);
                            if let Some((position, orientation)) = behind {
                                tyres.roll(&crate::tyres::Rolling { behind: true, position, orientation, ..rolling }, &land, seconds, &mut engine.ruts, &mut engine.particles);
                            }
                        }
                        // How it is heard: what it rolls on or floats in, and how its engine is worked.
                        {
                            let def = vehicle_def(shown.kind);
                            let physics = &link.client.world.physics;
                            let (fx, fz) = (x as f32, z as f32);
                            let water = physics.water_surface(fx, fz);
                            let floor = physics.ground_under([fx, y as f32, fz]);
                            let bottom = y as f32 - half[1];
                            let afloat = water.is_some_and(|water| floor.is_none_or(|floor| water > floor) && bottom < water + 0.3);
                            let hp = f32::from(shown.entity.health.as_ref().map_or(0, |health| health.hp));
                            splashes.hull(shown.id, [x, y, z], bottom, half[0], water, seconds);
                            if hp > 0.0 && shown.entity.flags.as_ref().is_some_and(|flags| flags.flags & shared::protocol::FLAG_SIREN != 0) && matches!(shown.kind, shared::consts::KIND_POLICE_CAR | shared::consts::KIND_AMBULANCE | shared::consts::KIND_POLICE_VAN) {
                                engines.siren(shown.id);
                            }
                            let wheels: Option<[u8; 4]> = damage.and_then(|parts| parts.get(DAMAGE_WHEELS..DAMAGE_WHEELS + 4)).filter(|wheels| wheels.iter().any(|&wear| wear > 0)).map(|wheels| std::array::from_fn(|k| wheels[k]));
                            let jets = shown.entity.thrust.as_ref().map_or(0, |thrust| thrust.flags);
                            heard_vehicles.push(crate::engines::Seen {
                                id: shown.id,
                                kind: shown.kind,
                                position: [x, y, z],
                                orientation: shown.orientation,
                                throttle: shown.entity.steer.as_ref().map_or(0.0, |steer| f32::from(steer.throttle) / 127.0),
                                // The drawn tyres' slip, rolled just now; locked wheels slide without
                                // running the revs away: the clutch is in.
                                slip: if shown.entity.steer.as_ref().is_some_and(|steer| steer.slip < 0) { 0.0 } else { tyres.slip(shown.id) },
                                // A towed gun has no engine.
                                powered: driven_ids.contains(&shown.id) && hp > 0.0 && !def.body.towed,
                                hp,
                                max_hp: f32::from(def.hp),
                                wheels,
                                cut: shown.entity.arms.as_ref().is_some_and(|arms| arms.flags & shared::protocol::ARMS_CUT != 0),
                                jets: if shown.kind == KIND_TITAN { jets & THRUST_LIFT } else { jets },
                                rotor: def.spec.rotor.map(|_| shown.entity.thrust.as_ref().map_or(0.0, |thrust| f32::from(thrust.air) / 255.0)),
                                ground: if afloat {
                                    client_core::audible::Ground::Water
                                } else {
                                    crate::steps::ground_of(streamer.surface_at(x, z).unwrap_or(SURFACE_GRASS), winter, iced)
                                },
                                wheeled: tyres.wheeled(shown.kind),
                                touching: tyres.touching(shown.id),
                                clearance: floor.map_or(f32::INFINITY, |floor| bottom - floor),
                                submerged: water.is_some_and(|water| y as f32 + half[1] < water),
                                own: own_seat.is_some_and(|(vehicle, _)| vehicle == shown.id),
                            });
                        }
                        let mut finish = parts.worn(shown.id, damage, wrecked);
                        // Its turret and gun, trained between the two snapshots round the moment drawn.
                        // A tank whose turret has been shot off has neither, nor has a wreck: it is
                        // thrown clear the frame it comes off (below, once the ground is known).
                        let (yaw, pitch) = shown.turret();
                        let shot_off = !vehicle_def(shown.kind).car_wheels && shown.entity.damage.as_ref().is_some_and(|damage| damage.parts[DAMAGE_TURRET] == TURRET_GONE);
                        let off = shot_off || (wrecked && parts.turret.is_some());
                        let turret_thrown = parts.whole_turret.as_ref().filter(|whole| shed.piece(shown.id, whole.piece, off) == crate::shed::Off::Thrown).map(|whole| (whole, Lay::of(parts.turret.map(|turret| turret.pivot), parts.gun.map(|gun| gun.pivot), yaw, pitch).turret, wrecked));
                        let joint = parts.rear.as_ref().map(|rear| rear.body.pivot);
                        let lay = (!off && (parts.turret.is_some() || parts.gun.is_some() || joint.is_some())).then(|| Lay::of(parts.turret.map(|turret| turret.pivot), parts.gun.map(|gun| gun.pivot), yaw, pitch).bent(joint, bend));
                        let centre = std::array::from_fn(|k| position[k] + if k == 1 { f64::from(parts.centre) } else { 0.0 });
                        hulls.insert(shown.id, Ridden { kind: shown.kind, centre, orientation, yaw, bend });
                        // Where rounds have marked it, and how grimy its hurt has made it all over.
                        let size = hull::size(half);
                        for blow in hull_marks.place(shown.id, size, parts.centre, &parts.surfaces, lay.as_ref()) {
                            flinch.hit(shown.id, size, pivot, blow.at, blow.way, blow.strength);
                            let turned = maths::rotate(orientation, blow.at);
                            let at = std::array::from_fn(|k| position[k] + f64::from(turned[k]));
                            match (&mut sound, blow.heard) {
                                (Some(sound), Some(hull::Struck::Glance)) => sound.ricochet(at),
                                (Some(sound), Some(hull::Struck::Pierce { big })) => sound.pierce(at, big),
                                _ => {}
                            }
                        }
                        hull_marks.wrecked(shown.id, wrecked);
                        // A blast that went off by it, which the server marks only if it struck, soots its
                        // nearest face and rocks it.
                        for &(at, radius) in &gunfire.blasted {
                            let reach = f64::from(radius + (half[0] * half[0] + half[1] * half[1] + half[2] * half[2]).sqrt());
                            let off = |car: [f64; 3]| (0..3).map(|k| (at[k] - car[k]).powi(2)).sum::<f64>().sqrt();
                            // Whichever of its cars is nearer, for one built of two.
                            let rear = behind.map(|(car, _)| car).filter(|car| off(*car) < off(shown.position));
                            if off(rear.unwrap_or(shown.position)) > reach {
                                continue;
                            }
                            let [qx, qy, qz, qw] = orientation;
                            let inside = |point: [f64; 3]| maths::rotate([-qx, -qy, -qz, qw], std::array::from_fn(|k| (point[k] - position[k]) as f32));
                            let local = inside(at);
                            let middle = rear.map_or([0.0, parts.centre, 0.0], inside);
                            if let Some(blow) = hull_marks.scorch(shown.id, (local, radius), size, middle, &parts.surfaces, lay.as_ref()) {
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
                        // One dropped from an aeroplane hangs from its canopies.
                        if let Some(canopy) = &shown.entity.canopy {
                            chutes.cargo.hang(shown.id, position, orientation.map(f64::from), f64::from(canopy.fill) / 255.0);
                        }
                        // A folding machine's hull rides its legs, as its parts do below.
                        let riding = folders.get(&shown.id).filter(|_| parts.fold.is_some()).map_or(0.0, |(folder, _)| f64::from(folder.lift()));
                        bodies.push(Body { shape: parts.solid, position: [position[0], position[1] + riding, position[2]], orientation, scale: 1.0, glow: 0.0, finish });
                        // A car's wear: its lamps, panes, bumpers and doors, what came off thrown, and
                        // the dents its sides took.
                        let ground = link.client.world.physics.cast_ray_static([x as f32, y as f32, z as f32], [0.0, -1.0, 0.0], 6.0).map_or(position[1], |reach| y - f64::from(reach));
                        // What comes off it by itself or as it goes up (`shed`): its turret, thrown from
                        // where it was trained, and its wings or legs, drawn on it until then.
                        let moving = [shown.velocity[0], 0.0, shown.velocity[1]];
                        let middle = [0.0, parts.centre, 0.0];
                        let mut throw = |shed: &mut crate::shed::Shed, piece: &models::Loose, at: [f64; 3], turn: [f32; 4], blown: bool| {
                            let out = maths::rotate(orientation, std::array::from_fn(|k| piece.at[k] - middle[k]));
                            let velocity = if blown { shed.blown(out, moving) } else { shed.torn(moving) };
                            wreckage.toss(piece.shape, piece.reach.clone(), at, turn, velocity, ground, plain);
                        };
                        if let Some((whole, trained, blown)) = turret_thrown {
                            let (origin, turn) = trained.on(position, orientation);
                            let centre = maths::rotate(turn, whole.at);
                            throw(&mut shed, whole, std::array::from_fn(|k| origin[k] + f64::from(centre[k])), turn, blown);
                        }
                        let states = damage.map(|damage| shared::armor::unpack([damage[DAMAGE_PARTS], damage[DAMAGE_PARTS + 1]]));
                        let part_gone = |slot: Option<usize>| slot.zip(states).is_some_and(|(slot, states)| states[slot] == shared::armor::State::Gone);
                        for piece in &parts.loose {
                            let at = maths::rotate(orientation, piece.at);
                            let at: [f64; 3] = std::array::from_fn(|k| position[k] + f64::from(at[k]));
                            match shed.piece(shown.id, piece.piece, wrecked || part_gone(piece.shed_by)) {
                                crate::shed::Off::On => bodies.push(Body { shape: piece.shape, position: at, orientation, scale: 1.0, glow: 0.0, finish }),
                                crate::shed::Off::Thrown => throw(&mut shed, piece, at, orientation, wrecked),
                                crate::shed::Off::Gone => {}
                            }
                        }
                        // The emblem of the army it is of, until its paint is burnt off.
                        if let (Some(side), Some(colours), false) = (&shown.entity.side, &models.colours, wrecked) {
                            let away = (x - floor[0]).hypot(z - floor[2]);
                            let on = |node: &str| parts.loose.iter().all(|piece| looks::wear::WRECK_PIECES.get(piece.piece) != Some(&node) || !part_gone(piece.shed_by));
                            colours.emblems(side.team, shown.kind, position, orientation, away, lay.as_ref(), on, &mut bodies);
                        }
                        if let Some(kit) = &parts.wear {
                            let doors = shown.entity.doors.as_ref().map_or(([0.0; shared::vehicles::MAX_DOORS], 0), |doors| ([doors.left, doors.right, doors.back].map(|open| f32::from(open) / 255.0), doors.gone));
                            let rear = lay.as_ref().map_or(turret::Moved { turn: NO_TURN, offset: [0.0; 3] }, |lay| lay.rear);
                            // A tracked vehicle's body keeps its shape: only its doors show wear.
                            let damage = damage.filter(|_| vehicle_def(shown.kind).car_wheels);
                            let car = wear::Car { id: shown.id, kind: shown.kind, position, orientation, velocity: [shown.velocity[0], 0.0, shown.velocity[1]], ground, damage, doors, rear, ridden: ridden == Some(shown.id), lit, clear: models::seen_through(shown.kind), wrecked };
                            // Each door wears the body's marks about its hinge.
                            let door_finish = std::array::from_fn(|n| kit.hinge(n).map_or(plain, |(hinge, behind)| Finish { scars: hull_marks.scars_about(shown.id, if behind { hull::REAR } else { hull::HULL }, grime, hinge, &mut scars), ..plain }));
                            for dent in wears.car(&car, kit, parts.centre, (finish, door_finish), parts.panes, seconds, &mut wreckage, &mut bodies) {
                                hull_marks.dent(shown.id, dent.at, dent.way, dent.reach, dent.depth, &parts.surfaces);
                            }
                        } else if let Some(panes) = parts.panes.filter(|_| ridden != Some(shown.id)) {
                            // Its window panes, seen through as the browser's are; the vehicle the
                            // player sits in has none, to see out of.
                            bodies.push(Body { shape: panes, position, orientation, scale: 1.0, glow: 0.0, finish: plain.seen_through(models::seen_through(shown.kind)) });
                        }
                        // And those of the rear car of one built of two.
                        if let (Some(panes), Some(lay)) = (parts.rear.as_ref().and_then(|rear| rear.panes).filter(|_| ridden != Some(shown.id)), &lay) {
                            let (position, orientation) = lay.rear.on(position, orientation);
                            bodies.push(Body { shape: panes, position, orientation, scale: 1.0, glow: 0.0, finish: plain.seen_through(models::seen_through(shown.kind)) });
                        }
                        // Its lamps' beam: a Titan's is its head's, below.
                        if lit > 0.0 && parts.giant.is_none() {
                            shining.push(crate::lamps::lamp(position, orientation, crate::lamps::mounted(shown.kind, parts.centre, parts.headlight), lit));
                        }
                        // Its wheels rolled and steered, and its rotors and propeller turned.
                        if !parts.spinners.is_empty() {
                            let spec = &vehicle_def(shown.kind).spec;
                            let steer = shown.entity.steer.as_ref();
                            let cut = shown.entity.arms.as_ref().is_some_and(|arms| arms.flags & shared::protocol::ARMS_CUT != 0);
                            let ground_speed = shown.velocity[0].hypot(shown.velocity[1]);
                            let (rotor, up, down) = spin::Going::rotor(shown.kind, shown.entity.thrust.as_ref().map(|thrust| f32::from(thrust.air) / 255.0), driven_ids.contains(&shown.id), cut, ground_speed);
                            let going = spin::Going {
                                orientation,
                                velocity: shown.velocity,
                                radius: spec.wheel_radius,
                                steer: steered.filter(|(id, _)| *id == shown.id).map_or_else(|| steer.map_or(0.0, |steer| f32::from(steer.steer) / 127.0), |(_, steer)| steer),
                                lock: spin::lock(spec),
                                rotor,
                                up,
                                down,
                            };
                            let turning = turnings.entry(shown.id).or_default();
                            turning.advance(&going, spec.track_half, seconds);
                            // Its wheels ride their springs on the ground under it, near enough to see.
                            let near = (x - floor[0]).hypot(z - floor[2]) < SPRUNG_REACH;
                            // Each is lifted from where the model has it, settled on flat ground: its spring's
                            // height for it in the vehicle's frame, less the model's, which sits `centre` lower.
                            let sprung = || parts.spinners.iter().filter(|spinner| spinner.sprung.is_some());
                            let mut lifts = [0.0; spin::MOST_SPRUNG];
                            if near {
                                let at = [x as f32, y as f32, z as f32];
                                link.client.world.physics.wheel_heights(shown.kind, at, orientation, sprung().map(|spinner| [spinner.at[0], spinner.at[2]]), &mut lifts);
                                for (lift, spinner) in lifts.iter_mut().zip(sprung()) {
                                    *lift -= spinner.at[1] - parts.centre;
                                }
                            }
                            turning.ride(&lifts, seconds);
                            // An aeroplane's wheels fold away well clear of the ground or the water, each leg and
                            // the doors over it, and go with the wing they are on.
                            if let Some(gear) = looks::look(shown.kind).and_then(|look| look.gear) {
                                let physics = &link.client.world.physics;
                                let at = [x as f32, y as f32, z as f32];
                                let under = physics.ground_under(at).into_iter().chain(physics.water_surface(at[0], at[2])).fold(f32::MIN, f32::max);
                                let folded = turning.fold(&gear, at[1] - under, seconds);
                                for leg in parts.legs.iter().filter(|leg| !wrecked && !part_gone(leg.shed_by)) {
                                    let (position, orientation) = cockpit::turned(leg.leg.pivot, leg.fold.turn(folded)).on(position, orientation);
                                    bodies.push(Body { shape: leg.leg.shape, position, orientation, scale: 1.0, glow: 0.0, finish: plain });
                                }
                            }
                            // A transport's ramp is as far open as the server says.
                            let open = shown.entity.doors.as_ref().map_or(0.0, |doors| f32::from(doors.back) / 255.0);
                            for part in &parts.ramp {
                                let (position, orientation) = cockpit::turned(part.leg.pivot, part.fold.turn(open)).on(position, orientation);
                                bodies.push(Body { shape: part.leg.shape, position, orientation, scale: 1.0, glow: 0.0, finish: plain });
                            }
                            turned.push(shown.id);
                            let car = vehicle_def(shown.kind).car_wheels;
                            // From far off a tracked vehicle's wheels are its plain ones, which stand still,
                            // as the browser's `TankModel.setDistance` draws them.
                            let off = (0..3).map(|k| [x, y, z][k] - (floor[k] + f64::from(head[k]))).map(|d| d * d).sum::<f64>().sqrt();
                            let far = parts.far_wheels.filter(|_| off > f64::from(looks::tracks::FAR_WHEELS));
                            if let Some(shape) = far {
                                bodies.push(Body { shape, position, orientation, scale: 1.0, glow: 0.0, finish: plain });
                            }
                            // The rear car's running gear rolls as that car goes, and rides on it.
                            if let (Some(rear), Some((at, facing)), Some(lay)) = (&parts.rear, behind, &lay) {
                                let turning = trailing.entry(shown.id).or_default();
                                let velocity = turning.went(at, seconds);
                                turning.advance(&spin::Going { orientation: facing, velocity, ..going }, spec.track_half, seconds);
                                if far.is_some() {
                                    let (position, orientation) = lay.rear.on(position, orientation);
                                    bodies.push(Body { shape: rear.far_wheels, position, orientation, scale: 1.0, glow: 0.0, finish: plain });
                                } else {
                                    for spinner in &rear.spinners {
                                        let (position, orientation) = turning.moved(spinner, &going).on_top_of(&lay.rear).on(position, orientation);
                                        bodies.push(Body { shape: spinner.shape, position, orientation, scale: 1.0, glow: 0.0, finish: plain });
                                    }
                                }
                            }
                            for spinner in &parts.spinners {
                                if far.is_some() && matches!(spinner.spin, models::Spin::Wheel { .. }) {
                                    continue;
                                }
                                // A car's hurt wheel leans out, and one shot or torn off rolls away; a
                                // wreck's are all blown off.
                                let mut moved = turning.moved(spinner, &going);
                                if let (true, Some(slot)) = (car, spinner.slot) {
                                    if wrecked || damage.is_some_and(|damage| damage[DAMAGE_WHEELS + slot] == WHEEL_GONE) {
                                        if wears.wheel_gone(shown.id, slot) {
                                            let (at, turn) = moved.on(position, orientation);
                                            let out = maths::rotate(orientation, [if slot % 2 == 0 { -1.0 } else { 1.0 }, 0.6, 0.0]);
                                            let velocity = if wrecked { shed.blown(out, moving) } else { std::array::from_fn(|k| moving[k] * 0.7 + out[k] * 3.0) };
                                            wreckage.toss(spinner.shape, spinner.reach.clone(), at, turn, velocity, ground, plain);
                                        }
                                        continue;
                                    }
                                    wears.wheel_on(shown.id, slot);
                                    let lean = wear::camber(damage, slot);
                                    moved.turn = shared::quat::times([0.0, 0.0, (lean * 0.5).sin(), (lean * 0.5).cos()], moved.turn);
                                }
                                // A rotor or a propeller torn off by itself or blown off a wreck.
                                if let (false, Some(piece)) = (car, spinner.piece) {
                                    match shed.piece(shown.id, piece, wrecked || part_gone(spinner.shed_by)) {
                                        crate::shed::Off::On => {}
                                        crate::shed::Off::Thrown => {
                                            let (at, turn) = moved.on(position, orientation);
                                            let out = maths::rotate(orientation, std::array::from_fn(|k| spinner.at[k] - middle[k]));
                                            let velocity = if wrecked { shed.blown(out, moving) } else { shed.torn(moving) };
                                            wreckage.toss(spinner.shape, spinner.reach.clone(), at, turn, velocity, ground, plain);
                                            continue;
                                        }
                                        crate::shed::Off::Gone => continue,
                                    }
                                }
                                let (position, orientation) = moved.on(position, orientation);
                                bodies.push(Body { shape: spinner.shape, position, orientation, scale: 1.0, glow: 0.0, finish: plain });
                            }
                        }
                        // The cockpit of the one the player pilots: its stick and lever where the hands
                        // have them, its dials' needles reading how fast it goes and how high, and the
                        // dash's panel (`client_core::instruments`) printed on their faces and the screen
                        // between them. Nobody else sees into it.
                        if let (Some(shapes), true, Some(layout)) = (parts.cockpit, own_seat == Some((shown.id, 0)), shared::cockpit::cockpit(shown.kind)) {
                            let physics = &link.client.world.physics;
                            let predicted = link.client.driver.driving().filter(|&id| id == shown.id).and(link.client.driver.velocity());
                            let speed = predicted.map_or(shown.velocity[0].hypot(shown.velocity[1]), |v| v.iter().map(|k| k * k).sum::<f32>().sqrt());
                            let below = [x as f32, y as f32, z as f32];
                            let ground = physics.ground_under(below).into_iter().chain(physics.water_surface(below[0], below[2])).fold(f32::MIN, f32::max);
                            let height = y as f32 - vehicle_def(shown.kind).half_extents()[1] - ground;
                            let power = if layout.throttle.is_some() { pilot_hands.lever } else { pilot_hands.lift };
                            let readings = cockpit::Readings::of(orientation, speed, predicted.map_or(0.0, |v| v[1]), height, power);
                            bodies.push(Body { shape: shapes.dash, position, orientation, scale: 1.0, glow: 0.0, finish: plain });
                            let needles = cockpit::needle_turns(readings);
                            let moved = [
                                (shapes.stick, cockpit::turned(shapes.stick.pivot, cockpit::stick_turn(pilot_hands.stick))),
                                (shapes.needles[0], cockpit::turned(shapes.needles[0].pivot, needles[0])),
                                (shapes.needles[1], cockpit::turned(shapes.needles[1].pivot, needles[1])),
                            ];
                            let levers = [
                                shapes.throttle.map(|throttle| (throttle, cockpit::turned(throttle.pivot, cockpit::lever_turn(pilot_hands.lever)))),
                                shapes.lift.map(|lift| (lift, cockpit::turned(lift.pivot, cockpit::lift_turn(pilot_hands.lift)))),
                            ];
                            for (part, moved) in moved.into_iter().chain(levers.into_iter().flatten()) {
                                let (position, orientation) = moved.on(position, orientation);
                                bodies.push(Body { shape: part.shape, position, orientation, scale: 1.0, glow: 0.0, finish: plain });
                            }
                            client_core::instruments::dash(&mut dash_sheet, readings);
                            dash_at = Some(client_core::instruments::dash_placed(&layout).on(position, orientation));
                        }
                        // A car's speedometer, for whoever rides in it: its needle at the speed, and its
                        // face and the figure under it printed on its panel.
                        if let (Some(needle), true) = (parts.speedo, own_seat.is_some_and(|(vehicle, _)| vehicle == shown.id)) {
                            let speed = match link.client.driver.driving() {
                                Some(id) if id == shown.id => link.client.driver.speed(),
                                _ => shown.velocity[0].hypot(shown.velocity[1]),
                            };
                            let (at, turned) = cockpit::turned(needle.pivot, cockpit::speedo_turn(speed)).on(position, orientation);
                            bodies.push(Body { shape: needle.shape, position: at, orientation: turned, scale: 1.0, glow: 0.0, finish: plain });
                            client_core::instruments::speedo(&mut dash_sheet, speed);
                            dash_at = Some(client_core::instruments::speedo_placed(needle.pivot).on(position, orientation));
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
                                if burning {
                                    shining.push(crate::lamps::fire(shown.id, at, now));
                                }
                            }
                        }
                        // A Titan's head and limbs, bent to where its fists and feet are: as the
                        // player's own prediction has those of the one they pilot, and for another
                        // between where the two snapshots have them.
                        let mut titan_muzzle = None;
                        if let Some(giant) = parts.giant {
                            let own = driven.filter(|(id, ..)| *id == shown.id).and_then(|_| link.client.driver.limbs(unstepped / TICK_DT));
                            let told = shown.limbs();
                            if let (Some(own), Some(told)) = (own, shown.entity.titan.as_ref()) {
                                let server = [told.rx, told.ry, told.rz].map(from_cm_i16);
                                let apart = (0..3).map(|k| (own.fists[1][k] - server[k]).powi(2)).sum::<f32>().sqrt();
                                tally.fist = Some(tally.fist.map_or(apart, |most| most.max(apart)));
                            }
                            // Its own pilot's head follows their look at once, as the server turns it.
                            let gaze = (ridden == Some(shown.id)).then(|| Gaze { turn: head_turn(look.0, look.1, orientation), snap: true });
                            let (animated, owed, drawn) = titans.entry(shown.id).or_default();
                            *drawn = true;
                            let frame = animated.frame(own.or(told).as_ref(), position, orientation, seconds, gaze);
                            if lit > 0.0 {
                                let (at, way) = frame.lamp;
                                shining.push(crate::lamps::lamp(position, orientation, (at, way, crate::lamps::TITAN_LIGHT), lit));
                            }
                            // Its walk seen, heard and, by its pilot, felt: each foot that comes down,
                            // a landing out of the air, and its thrusters while they burn.
                            let stomp = frame.stomp;
                            let soles: [[f64; 3]; 2] = frame.soles.map(|sole| std::array::from_fn(|k| position[k] + f64::from(sole[k])));
                            let felt = |seconds: f32, amplitude: f32| oxr::HapticVibration::new().duration(oxr::Duration::from_nanos((seconds * 1e9) as i64)).amplitude(amplitude).frequency(oxr::FREQUENCY_UNSPECIFIED);
                            let between: [f64; 3] = std::array::from_fn(|k| (soles[0][k] + soles[1][k]) * 0.5);
                            // Its weight comes down where a foot is put down, and between them as it is
                            // set down gently out of the air: a boom, dust, and a tremor in the hands.
                            let set_down = stomp.landed.filter(|&fall| fall < TITAN_SLAM_SPEED).map(|_| between);
                            for at in (0..2).filter(|&foot| stomp.feet[foot]).map(|foot| soles[foot]).chain(set_down) {
                                stomped.push((at, None));
                                let surface = streamer.surface_at(at[0], at[2]).unwrap_or(SURFACE_GRASS);
                                if let Some(dust) = step_dust(surface, winter) {
                                    effects::tread(&mut engine.particles, at, dust);
                                }
                                let off = (0..3).map(|k| (at[k] - floor[k] - f64::from(head[k])).powi(2)).sum::<f64>().sqrt() as f32;
                                let strength = STEP_SHAKE.quest * (1.0 - off / STEP_FELT);
                                if strength > FAINT {
                                    let _ = thump.apply_feedback(&session, oxr::Path::NULL, &felt(FOOTFALL, strength));
                                }
                            }
                            if let Some(fall) = stomp.landed.filter(|&fall| fall >= TITAN_SLAM_SPEED) {
                                let at = between;
                                stomped.push((at, Some(fall)));
                                let power = ((fall - TITAN_SLAM_SPEED) / (TITAN_SLAM_FULL - TITAN_SLAM_SPEED)).clamp(0.0, 1.0);
                                effects::slam(&mut engine.particles, at, TITAN_SLAM_RADIUS + (TITAN_SLAM_RADIUS_FULL - TITAN_SLAM_RADIUS) * power);
                                if own.is_some() {
                                    let _ = thump.apply_feedback(&session, oxr::Path::NULL, &felt(SLAM.0, SLAM.1 + (1.0 - SLAM.1) * power));
                                }
                            }
                            if shown.entity.thrust.as_ref().is_some_and(|thrust| thrust.flags & THRUST_LIFT != 0) {
                                let physics = &link.client.world.physics;
                                let nozzles: [([f64; 3], [f32; 3]); 4] = frame.nozzles.map(|(mouth, way)| {
                                    let mouth = maths::rotate(orientation, mouth);
                                    (std::array::from_fn(|k| position[k] + f64::from(mouth[k])), maths::rotate(orientation, way))
                                });
                                let ground = nozzles.map(|([x, y, z], _)| physics.cast_ray_static([x as f32, y as f32, z as f32], [0.0, -1.0, 0.0], 60.0).map_or(y - 1e3, |reach| y - f64::from(reach)));
                                effects::thrusters(&mut engine.particles, &nozzles, &ground, [shown.velocity[0], 0.0, shown.velocity[1]], seconds, owed);
                            }
                            // The missiles it has left in its pods.
                            let gone = shown.entity.arms.as_ref().map_or(0, |arms| giant.missiles.len().saturating_sub(usize::from(arms.bombs)));
                            if let Some(&shape) = giant.missiles.get(gone) {
                                bodies.push(Body { shape, position, orientation, scale: 1.0, glow: 0.0, finish });
                            }
                            // The head the player looks out of is not drawn.
                            let inside = ridden == Some(shown.id);
                            for placed in frame.posed.parts {
                                // A part where the posed bone is, or `beside` it there, turned on it by `spin`
                                // about its pivot, shining by `glow`.
                                let mut put = |part: models::Moved, beside: [f32; 3], spin: [f32; 4], glow: f32| {
                                    let (beside, turn) = (maths::rotate(placed.turn, beside), times(placed.turn, spin));
                                    let pivot = maths::rotate(turn, part.pivot);
                                    let moved = turret::Moved { turn, offset: std::array::from_fn(|k| placed.at[k] + beside[k] - pivot[k]) };
                                    let (position, orientation) = moved.on(position, orientation);
                                    bodies.push(Body { shape: part.shape, position, orientation, scale: 1.0, glow, finish });
                                };
                                if let Some((_, lit)) = giant.lit.iter().find(|(part, _)| *part == placed.part && !(inside && *part == Part::Head)) {
                                    put(*lit, [0.0; 3], NO_TURN, 1.0);
                                }
                                match placed.part {
                                    Part::Head if inside => {}
                                    Part::Fist(side) => {
                                        if side == TITAN_GUN_HAND {
                                            put(giant.barrels, giant.beside, about_y(frame.barrels), 0.0);
                                        }
                                        put(giant.fist[side], [0.0; 3], NO_TURN, 0.0);
                                        put(if frame.closed[side] { giant.closed[side] } else { giant.open[side] }, [0.0; 3], NO_TURN, 0.0);
                                    }
                                    part => {
                                        if let Some(part) = giant.of(part) {
                                            put(part, [0.0; 3], NO_TURN, 0.0);
                                        }
                                    }
                                }
                            }
                            let (abreast, along) = frame.gun;
                            let muzzle = maths::rotate(orientation, std::array::from_fn(|k| abreast[k] + along[k] * TITAN_GUN_LENGTH));
                            let muzzle: [f64; 3] = std::array::from_fn(|k| position[k] + f64::from(muzzle[k]));
                            titan_muzzle = Some((muzzle, maths::rotate(orientation, along)));
                            if inside {
                                cannon = Some((muzzle.map(|c| c as f32), maths::rotate(orientation, along)));
                            }
                        }
                        // A machine with two forms: each part where its fold, its walk and its guns
                        // have it (`client_core::fold`), as the browser's `SkuaModel` places them.
                        if let Some(fold) = &parts.fold {
                            let (folder, drawn) = folders.entry(shown.id).or_default();
                            *drawn = true;
                            let drop = link.client.world.physics.cast_ray_static([x as f32, y as f32, z as f32], [0.0, -1.0, 0.0], 60.0).unwrap_or(f32::INFINITY);
                            let walking = shown.kind == KIND_SKUA_ROBOT;
                            let aim = if walking { shown.turret() } else { (0.0, 0.0) };
                            let shots = shown.entity.turret.as_ref().map_or(0, |turret| u32::from(turret.shots));
                            let flags = shown.entity.thrust.as_ref().map_or(0, |thrust| thrust.flags);
                            let seen = client_core::fold::Seen { kind: shown.kind, position, rotation: orientation, drop, aim: [aim.0, aim.1], shots, flags };
                            let told = folder.frame(&fold.rig, &seen, seconds, &mut folded);
                            // It rides its legs: lower as its feet spread in a stride.
                            let riding = [position[0], position[1] + f64::from(told.lift), position[2]];
                            for ((((node, &shape), pane), placed), piece) in fold.rig.nodes.iter().zip(&fold.shapes).zip(&fold.panes).zip(&folded).zip(&fold.loose) {
                                // Its shape is as the model is built: turned from there to where it is.
                                let turn = times(placed.turn, undone(node.rest.turn));
                                let pivot = maths::rotate(turn, node.rest.at);
                                let moved = turret::Moved { turn, offset: std::array::from_fn(|k| placed.at[k] - pivot[k]) };
                                let (position, orientation) = moved.on(riding, orientation);
                                // As it goes up, every part is blown clear from where it is drawn, as the
                                // browser's `wreckPieces`.
                                match shed.piece(shown.id, piece.piece, wrecked) {
                                    crate::shed::Off::On => {}
                                    crate::shed::Off::Thrown => {
                                        let centre = maths::rotate(orientation, piece.at);
                                        let at: [f64; 3] = std::array::from_fn(|k| position[k] + f64::from(centre[k]));
                                        let out = [(at[0] - x) as f32, 0.0, (at[2] - z) as f32];
                                        let velocity = shed.blown(out, moving);
                                        // It stands or flies far higher than a car: the ground under it, however far down.
                                        let floor = link.client.world.physics.cast_ray_static([x as f32, y as f32, z as f32], [0.0, -1.0, 0.0], WRECK_FALL).map_or(ground, |reach| y - f64::from(reach));
                                        wreckage.toss(piece.shape, piece.reach.clone(), at, orientation, velocity, floor, plain);
                                        continue;
                                    }
                                    crate::shed::Off::Gone => continue,
                                }
                                bodies.push(Body { shape, position, orientation, scale: 1.0, glow: 0.0, finish });
                                // Its canopy, seen through, but not by its pilot, who sees out.
                                if let Some(pane) = pane.filter(|_| ridden != Some(shown.id)) {
                                    bodies.push(Body { shape: pane, position, orientation, scale: 1.0, glow: 0.0, finish: plain.seen_through(models::seen_through(shown.kind)) });
                                }
                                if let Some((side, client_core::fold::Bone::Foot)) = node.leg
                                    && told.feet[side]
                                {
                                    trod.push(([position[0], y - f64::from(drop), position[2]], SKUA_FOOTFALL));
                                }
                            }
                            if told.began {
                                trod.push(([x, y, z], SKUA_FOLD_CLANK));
                            }
                            // The robot's cannon is on its right forearm, out from where its body
                            // turns, as the server has it (`Muzzle::Arm`).
                            if walking {
                                let turn = times(about_y(aim.0), [(aim.1 * 0.5).sin(), 0.0, 0.0, (aim.1 * 0.5).cos()]);
                                let from = maths::rotate(turn, [SKUA_ARM_X, -SKUA_ARM_DROP, -SKUA_ARM_LENGTH]);
                                let from = maths::rotate(orientation, std::array::from_fn(|k| SKUA_ARM_PIVOT[k] + from[k]));
                                titan_muzzle = Some((std::array::from_fn(|k| position[k] + f64::from(from[k])), maths::rotate(orientation, maths::rotate(turn, [0.0, 0.0, -1.0]))));
                            }
                        }
                        // Its roof gun, trained on what it sits on: on the turret it goes round with it,
                        // and with the turret it goes too.
                        let carrier = |roof: &models::Roof| if roof.on_turret { lay.map(|lay| lay.turret) } else { Some(turret::Moved { turn: NO_TURN, offset: [0.0; 3] }) };
                        if let Some((roof, carrier)) = parts.roof.as_ref().and_then(|roof| Some((roof, carrier(roof)?))) {
                            let (yaw, pitch) = shown.pintle();
                            let trained = Lay::of(Some(roof.mount.pivot), Some(roof.gun.pivot), yaw, pitch);
                            for (part, moved) in [(roof.mount, trained.turret), (roof.gun, trained.gun)] {
                                let (position, orientation) = moved.on_top_of(&carrier).on(position, orientation);
                                bodies.push(Body { shape: part.shape, position, orientation, scale: 1.0, glow: 0.0, finish: plain });
                            }
                            let (from, turn) = turret::Moved { turn: NO_TURN, offset: trained.from }.on_top_of(&carrier).on(position, orientation);
                            let along = maths::rotate(turn, trained.along);
                            if ridden == Some(shown.id) {
                                roof_bore = Some((from.map(|c| c as f32), along));
                            }
                            if let Some(pintle) = &shown.entity.pintle {
                                let rounds = gun_counts.fired(shown.id, crate::guns::Counter::Roof, pintle.shots);
                                let (bang, length) = crate::guns::roof_gun(shown.kind);
                                if rounds > 0 {
                                    let muzzle = std::array::from_fn(|k| from[k] + f64::from(along[k] * length));
                                    fired_guns.push((muzzle, bang, rounds));
                                    effects::muzzle(&mut engine.particles, muzzle, along, &looks::muzzles::MACHINE_GUN);
                                    if let Some((range, weapon)) = crate::guns::bullets(shown.kind, crate::guns::Counter::Roof) {
                                        for _ in 0..rounds {
                                            gunfire.mounted.fire(&link.client.world.physics, shown.id, muzzle, along, range, weapon);
                                        }
                                    }
                                }
                            }
                        }
                        // Its main gun's rounds since the frame before, from its muzzle: a Titan's beside
                        // its forearm, a turret's out along its barrel, and a plane's ring gun's from
                        // over its middle.
                        if let Some(turret) = &shown.entity.turret
                            && let Some((bang, length)) = crate::guns::turret_gun(shown.kind)
                        {
                            let rounds = gun_counts.fired(shown.id, crate::guns::Counter::Turret, turret.shots);
                            // A Titan's fist is kicked back along its forearm by each, drawn so from
                            // the next frame.
                            if let Some((animated, ..)) = titans.get_mut(&shown.id) {
                                animated.kick(u32::from(rounds));
                            }
                            if rounds > 0 {
                                let (at, along) = match (titan_muzzle, &lay) {
                                    (Some(muzzle), _) => muzzle,
                                    (None, Some(lay)) => {
                                        let along = maths::rotate(orientation, lay.along);
                                        let (from, _) = turret::Moved { turn: NO_TURN, offset: lay.from }.on(position, orientation);
                                        (std::array::from_fn(|k| from[k] + f64::from(along[k] * length)), along)
                                    }
                                    (None, None) => ([x, y, z], maths::rotate(orientation, [0.0, 0.0, -1.0])),
                                };
                                fired_guns.push((at, bang, rounds));
                                slides.fired(shown.id);
                                if let Some(gun) = looks::look(shown.kind).and_then(|look| look.gun) {
                                    effects::muzzle(&mut engine.particles, at, along, gun);
                                }
                                // A gun whose rounds the server does not send: each is flown from here.
                                if let Some((range, weapon)) = crate::guns::bullets(shown.kind, crate::guns::Counter::Turret) {
                                    for _ in 0..rounds {
                                        gunfire.mounted.fire(&link.client.world.physics, shown.id, at, along, range, weapon);
                                    }
                                }
                            }
                        }
                        // A plane's forward guns, each round from the muzzle of the gun whose turn it was.
                        if let Some(arms) = &shown.entity.arms
                            && crate::guns::has_forward_guns(shown.kind)
                        {
                            let bang = crate::guns::forward_guns(shown.kind);
                            // The server fires round n from gun n, then counts it: the last new one is one less than the count.
                            let fired = gun_counts.fired(shown.id, crate::guns::Counter::Forward, arms.shots);
                            for (at, way) in (1..=fired).rev().filter_map(|back| crate::guns::forward_round(shown.kind, arms.shots.wrapping_sub(back))) {
                                let (at, along) = (maths::rotate(orientation, at), maths::rotate(orientation, way));
                                let muzzle: [f64; 3] = std::array::from_fn(|k| [x, y, z][k] + f64::from(at[k]));
                                fired_guns.push((muzzle, bang, 1));
                                effects::muzzle(&mut engine.particles, muzzle, along, crate::guns::forward_muzzle(shown.kind));
                                if let Some((range, weapon)) = crate::guns::bullets(shown.kind, crate::guns::Counter::Forward) {
                                    gunfire.mounted.fire(&link.client.world.physics, shown.id, muzzle, along, range, weapon);
                                }
                            }
                        }
                        if let Some(lay) = lay {
                            // A gun that has just fired is drawn run back on its slide: along its
                            // barrel, or level in its turret's frame, where back is +z.
                            let mut gun = lay.gun;
                            if let Some((back, along)) = slides.back(shown.id, shown.kind) {
                                let run = if along { lay.along.map(|c| -c * back) } else { maths::rotate(lay.turret.turn, [0.0, 0.0, back]) };
                                gun.offset = std::array::from_fn(|k| gun.offset[k] + run[k]);
                            }
                            for (on, part, moved) in [(hull::TURRET, parts.turret, lay.turret), (hull::GUN, parts.gun, gun), (hull::REAR, parts.rear.as_ref().map(|rear| rear.body), lay.rear)] {
                                if let Some(part) = part {
                                    let (position, orientation) = moved.on(position, orientation);
                                    let finish = Finish { scars: hull_marks.scars(shown.id, on, grime, &mut scars), ..plain };
                                    bodies.push(Body { shape: part.shape, position, orientation, scale: 1.0, glow: 0.0, finish });
                                }
                            }
                            // A rocket launcher's rams, in line between its base and its pack, and a lid on
                            // each tube that still holds its rocket.
                            if let Some(launcher) = &parts.launcher {
                                let hinge = parts.gun.map_or([0.0; 3], |gun| gun.pivot);
                                let [ram, rod] = lay.rams(hinge, launcher.ram.pivot, launcher.rod.pivot, pitch);
                                let left = shown.entity.arms.as_ref().map_or(launcher.lids.len(), |arms| usize::from(arms.bombs));
                                let shut = launcher.lids.iter().skip(launcher.lids.len().saturating_sub(left)).map(|lid| (*lid, gun));
                                for (shape, moved) in [(launcher.ram.shape, ram), (launcher.rod.shape, rod)].into_iter().chain(shut) {
                                    let (position, orientation) = moved.on(position, orientation);
                                    bodies.push(Body { shape, position, orientation, scale: 1.0, glow: 0.0, finish: plain });
                                }
                                // A rocket gone: fire out of its mouth, and its blast out of the open back of the tube.
                                if let Some(turret) = &shown.entity.turret
                                    && let Some(shared::mounts::Muzzle::Pack { cells, .. }) = vehicle_def(shown.kind).mounts.first().map(|mount| mount.muzzle)
                                {
                                    let rockets = gun_counts.fired(shown.id, crate::guns::Counter::Turret, turret.shots);
                                    for back in 1..=rockets {
                                        let cell = cells[usize::from(turret.shots.wrapping_sub(back)) % cells.len()];
                                        let mouth = std::array::from_fn(|k| hinge[k] + cell[k]);
                                        let (origin, turn) = gun.on(position, orientation);
                                        let (at, along) = (maths::rotate(turn, mouth), maths::rotate(orientation, lay.along));
                                        let mouth: [f64; 3] = std::array::from_fn(|k| origin[k] + f64::from(at[k]));
                                        effects::muzzle(&mut engine.particles, mouth, along, &looks::muzzles::CANNON);
                                        effects::muzzle(&mut engine.particles, std::array::from_fn(|k| mouth[k] - f64::from(along[k] * shared::consts::HIMARS_TUBE_LENGTH)), along.map(|c| -c), &looks::muzzles::CANNON);
                                        fired_rockets.push(mouth);
                                    }
                                }
                            }
                            if ridden == Some(shown.id) && (parts.turret.is_some() || parts.gun.is_some()) {
                                let (from, _) = turret::Moved { turn: NO_TURN, offset: lay.from }.on(position, orientation);
                                bore = Some((from, maths::rotate(orientation, lay.along), shown.position, orientation));
                            }
                        }
                    }
                }
                // The canopies over the vehicles dropped from an aeroplane, where they were just drawn, and round those just down.
                if let Some(shapes) = &models.cargo_chutes {
                    shapes.draw_cargo(&mut chutes.cargo, seconds, eyes, |x, z| link.client.world.ground_at(x, z), &mut bodies);
                }
                turnings.retain(|id, _| turned.contains(id));
                trailing.retain(|id, _| turned.contains(id));
                // What went into the water throws it up, seen as well as heard.
                for splash in &splashes.heard {
                    effects::splash(&mut engine.particles, splash.at, splash.size, splash.speed, std::array::from_fn(|k| floor[k] + f64::from(head[k])));
                }
                if let Some(sound) = &mut sound {
                    for (at, bang, rounds) in fired_guns {
                        sound.gun(at, bang, rounds);
                    }
                    for at in fired_rockets {
                        sound.launch(at, crate::sound::Launch::Rocket);
                    }
                    for (n, [x, z]) in flying_flags.raided() {
                        engines.air_raid(n, [x, link.client.world.ground_at(x, z).unwrap_or(0.0), z]);
                    }
                    engines.hear(sound, &heard_vehicles, seconds);
                    for splash in splashes.heard.drain(..) {
                        sound.splash(splash.at, splash.size, splash.speed);
                    }
                    for (at, footing, hard) in heard_steps.drain(..) {
                        sound.step(at, footing, hard);
                    }
                    for (at, handled) in heard_handling.drain(..) {
                        sound.handling(at, handled);
                    }
                } else {
                    engines.unheard();
                }
                heard_steps.clear();
                heard_handling.clear();
                splashes.heard.clear();
                splashes.sweep();
                hull_marks.advance(seconds, |id| marked.contains(&id));
                flinch.sweep(|id| marked.contains(&id));
                headlights.keep(|id| marked.contains(&id));
                gunfire.blasted.clear();
                fates.sweep();
                wears.sweep();
                shed.sweep();
                if let Some(airfields) = &airfields {
                    airfields.draw(std::array::from_fn(|k| floor[k] + f64::from(head[k])), night, seconds, &mut bodies, &mut engine.particles);
                }
                if let Some(colours) = &models.colours {
                    let eye = std::array::from_fn(|k| floor[k] + f64::from(head[k]));
                    let tick = link.client.clock.tick_at(now) - link.client.clock.interp_delay();
                    flying_flags.draw(colours, eye, tick, now, seconds, |x, z| link.client.world.ground_at(x, z), &mut bodies);
                }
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
                // Everyone else riding in something sits in their seat of it as it was drawn, their
                // head where the seat puts it. A crew sealed in is not drawn.
                if let Some(people) = &mut models.people {
                    for rider in others::riders(&link.client.entities.store, link.client.local_id) {
                        let Some(&Ridden { kind, centre, orientation, yaw, bend }) = hulls.get(&rider.vehicle) else { continue };
                        let Some(head) = shared::vehicles::seat_head(kind, usize::from(rider.seat), yaw) else { continue };
                        // In the ward of a Bv 206 the rear car carries them, and its door with them.
                        let (centre, orientation) = others::carrier(kind, centre, orientation, bend, head);
                        // The model faces +z and the hull's nose is its -z.
                        let turn = times(orientation, about_y(PI));
                        let seat = maths::rotate(orientation, head);
                        // An ape sits as an ape, the middle of its head on the seat's head point,
                        // and holds what it has in its right hand along the hull.
                        if rider.kind == KIND_APE {
                            let Some(apes) = models.apes.as_mut() else { continue };
                            if joints.len() + apes.rig.joints.len() + people.figures.rig.joints.len() > MAX_JOINTS {
                                break;
                            }
                            let pose = joints.len() as u32;
                            let (middle, palm) = apes.sit(rider.id, seconds, &mut joints);
                            let lifted = maths::rotate(turn, middle);
                            let position: [f64; 3] = std::array::from_fn(|k| centre[k] + f64::from(seat[k] - lifted[k]));
                            figures.push(Figure { parts: [Some(apes.figure), None], position, orientation: turn, pose, outfit: None, skin: 0 });
                            if let (Some(hands), Some(shape)) = (&people.hands, people.weapon(rider.held)) {
                                let pose = joints.len() as u32;
                                hands.place(&people.figures.rig, rider.held, None, Some(Held { palm: maths::rotate(turn, palm), aim: orientation }), &mut joints);
                                figures.push(Figure { parts: [Some(shape), None], position, orientation: NO_TURN, pose, outfit: None, skin: 0 });
                            }
                            continue;
                        }
                        let astern = crate::figures::faces_astern(kind, rider.seat);
                        let held = if astern { ITEM_NONE } else { rider.held };
                        let Some([outfit, weapon]) = people.parts(rider.kind, rider.id, held) else { continue };
                        if joints.len() + people.figures.rig.joints.len() > MAX_JOINTS {
                            break;
                        }
                        let rotation = if astern { times(orientation, about_y(PI)) } else { orientation };
                        let ahead = maths::rotate(rotation, [0.0, 0.0, -1.0]);
                        let head: [f64; 3] = std::array::from_fn(|k| centre[k] + f64::from(seat[k]));
                        // Getting in or out by the seat's door, and where they stand once out, in the world.
                        let door = shared::vehicles::door_of(kind, usize::from(rider.seat)).filter(|_| rider.step > 0.0).map(|(_, door)| {
                            let spot = maths::rotate(orientation, door.spot());
                            client_core::figure::gait::Door { step: f64::from(rider.step), side: f64::from(door.side()), spot: std::array::from_fn(|k| centre[k] + f64::from(spot[k])) }
                        });
                        let sat = Sat { head, rotation, yaw: rider.yaw.unwrap_or((-ahead[0]).atan2(-ahead[2])), pitch: rider.pitch, standing: crate::figures::stands(kind, rider.seat), door, held, limbs: rider.limbs, struck: rider.struck };
                        let pose = joints.len() as u32;
                        let stood = people.figures.seat(rider.id, &sat, seconds, near(head), &mut dolls, &mut joints);
                        let position = std::array::from_fn(|k| head[k] + f64::from(stood.offset[k]));
                        let weapon = weapon.filter(|_| people.figures.shows_weapon(rider.id));
                        figures.push(Figure { parts: [outfit, weapon], position, orientation: stood.orientation, pose, outfit: models::outfit(rider.kind, rider.id, wrist.colour_of(rider.id)), skin: people.skin(rider.kind, rider.id) });
                    }
                }
                // The sight of a gun the player trains by looking (a turret, or a gun on a mount): a
                // mark of light where their look meets the world, which is what the server lays the
                // gun on (from a turret's sight, `SIGHT_EYE_UP` over its pivot, or from the gunner's
                // eye), and a red one where a round from the gun as it bears now would fall, which
                // follows it round.
                if let (Some((kind, seat)), Some((from, along, hull, turn)), Some(vehicle)) = (tally.seat, bore, ridden)
                    && let Some(turret) = others::trained(kind).filter(|turret| usize::from(seat) == turret.seat || turret.stand_in == Some(usize::from(seat)))
                {
                    let physics = &link.client.world.physics;
                    let pivot = maths::rotate(turn, turret.pivot);
                    let head: [f64; 3] = std::array::from_fn(|k| floor[k] + f64::from(head[k]));
                    // A gun with no sight (an RG-32's, a helicopter's) is laid from its gunner's eye.
                    let eye = if turret.sighted { [hull[0] + f64::from(pivot[0]), hull[1] + f64::from(pivot[1] + SIGHT_EYE_UP), hull[2] + f64::from(pivot[2])] } else { head };
                    let hit = physics.cast_ray(eye.map(|c| c as f32), ahead, SIGHT_REACH, vehicle);
                    ranged = hit.filter(|_| turret.sighted);
                    let reach = hit.unwrap_or(SIGHT_REACH);
                    let looked: [f64; 3] = std::array::from_fn(|k| eye[k] + f64::from(ahead[k] * reach));
                    let fall = fallen(from.map(|c| c as f32), along, turret.arc, |from, along, far| physics.cast_ray(from, along, far, vehicle));
                    let seen = in_sight(head, fall.map(f64::from), |from, along, far| physics.cast_ray(from, along, far, vehicle));
                    for (at, size, red) in [(looked, LOOK_MARK, false), (seen, GUN_MARK, true)] {
                        // Drawn a little short of what it lies on, so that it is in front of it.
                        let line: [f64; 3] = std::array::from_fn(|k| at[k] - head[k]);
                        let far = line.iter().map(|c| c * c).sum::<f64>().sqrt();
                        bodies.push(gunfire.mark(std::array::from_fn(|k| head[k] + line[k] * f64::from(MARK_SHORT)), size * far as f32, red));
                    }
                    let to: [f32; 3] = std::array::from_fn(|k| fall[k] - looked[k] as f32);
                    tally.off = Some(to.iter().map(|c| c * c).sum::<f32>().sqrt());
                }
                // Working a roof gun, a red mark where a round from it as it bears now would fall.
                if let (Some((kind, seat)), Some((from, along)), Some(vehicle)) = (tally.seat, roof_bore, ridden)
                    && let Some(gun) = others::roof_gun(kind).filter(|gun| usize::from(seat) == gun.seat)
                {
                    let physics = &link.client.world.physics;
                    let fall = fallen(from, along, gun.arc, |from, along, far| physics.cast_ray(from, along, far, vehicle));
                    let head: [f64; 3] = std::array::from_fn(|k| floor[k] + f64::from(head[k]));
                    let fall = in_sight(head, fall.map(f64::from), |from, along, far| physics.cast_ray(from, along, far, vehicle));
                    let line: [f64; 3] = std::array::from_fn(|k| fall[k] - head[k]);
                    let far = line.iter().map(|c| c * c).sum::<f64>().sqrt();
                    bodies.push(gunfire.mark(std::array::from_fn(|k| head[k] + line[k] * f64::from(MARK_SHORT)), GUN_MARK * far as f32, true));
                }
                // A Titan's cannon points where its pilot's forearm does: a red mark where a
                // round from it would fall.
                if let (Some((from, along)), Some(vehicle)) = (cannon, ridden) {
                    let physics = &link.client.world.physics;
                    let fall = fallen(from, along, Some((TITAN_ROUND_SPEED, GRAVITY)), |from, along, far| physics.cast_ray(from, along, far, vehicle));
                    let head: [f64; 3] = std::array::from_fn(|k| floor[k] + f64::from(head[k]));
                    let fall = in_sight(head, fall.map(f64::from), |from, along, far| physics.cast_ray(from, along, far, vehicle));
                    let line: [f64; 3] = std::array::from_fn(|k| fall[k] - head[k]);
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
        // Pieces come down on the bare ground where they fall, and into the water there.
        let physics = link.as_ref().map(|link| &link.client.world.physics);
        let ground = |x: f64, z: f64| physics.and_then(|physics| physics.ground_under([x as f32, 0.0, z as f32])).map(f64::from);
        let water = |x: f64, z: f64| physics.and_then(|physics| physics.water_surface(x as f32, z as f32)).map(f64::from);
        let heard = streamer.advance(&mut engine, seconds, floor, (&ground, &water))?;
        streamer.bodies(&mut bodies);
        // What came off cars flies, lands and lies, and is heard landing as a blast's pieces are.
        let thrown = wreckage.advance(&mut engine, seconds, floor, (&ground, &water));
        wreckage.bodies(&mut bodies);
        // What went into the water throws it up.
        for landed in thrown.iter().chain(&heard.landed) {
            if let Some(speed) = landed.splash {
                effects::splash(&mut engine.particles, landed.at, landed.size, speed, floor);
            }
        }
        if let Some(sound) = &mut sound {
            // A blast's pieces land together: a few of them are heard, landing or splashing.
            for landed in thrown.iter().take(LANDINGS_HEARD).chain(heard.landed.iter().take(LANDINGS_HEARD)) {
                match landed.splash {
                    Some(speed) => sound.splash(landed.at, landed.size, speed),
                    None => sound.debris(landed.at, landed.size),
                }
            }
            for noise in heard.trees {
                sound.tree(noise);
            }
            for &(at, panes) in &heard.glass {
                sound.glass(at, panes);
            }
            // A Titan's foot comes down with a boom, and come down hard out of the air it goes off as a
            // vehicle blowing up does.
            for (at, fall) in trod {
                sound.thud(at, fall);
            }
            for (at, landed) in stomped {
                match landed {
                    None => sound.titan_step(at),
                    Some(fall) => {
                        sound.thud(at, 3.0 * fall);
                        sound.boom(at);
                    }
                }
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
            overlay = Overlay { aim: aimed, ..harm.overlay(&link.client, now, seconds, (-ahead[0]).atan2(-ahead[2])) };
            // Near death the heart is heard beating, in time with the red that pulses over the view.
            if let (Some(level), Some(sound)) = (harm.beat(&link.client, now), &mut sound) {
                sound.heartbeat(level);
            }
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
                    let (_, it) = client.entities.replica.newest()?.iter().find(|(id, _)| *id == seated.vehicle)?;
                    let def = shared::vehicles::vehicle_def(it.kind.as_ref()?.kind);
                    Some((def.name, it.health.as_ref().map_or(1.0, |health| f32::from(health.hp) / f32::from(def.hp.max(1)))))
                });
                // The gun of the seat sat in: its round, range, heat and loading.
                let gun = own.and_then(|own| own.seated.as_ref()).and_then(|seated| {
                    let (_, it) = client.entities.replica.newest()?.iter().find(|(id, _)| *id == seated.vehicle)?;
                    let seat = usize::from(seated.seat);
                    let roof = others::roof_gun(it.kind.as_ref()?.kind).is_some_and(|gun| gun.seat == seat);
                    let shots = if roof { it.pintle.as_ref().map(|pintle| pintle.shots) } else { it.turret.as_ref().map(|turret| turret.shots) };
                    let since = shots.and_then(|shots| loads.since(seated.vehicle, shots, now));
                    wrist::gun(it.kind.as_ref()?.kind, seat, it, since, ranged)
                });
                // A helicopter's pilot: the lever, and the rotor's speed by the newest snapshot.
                let rotor = shown_lever.zip(own.and_then(|own| own.seated.as_ref())).map(|(lever, seated)| {
                    let thrust = client.entities.replica.newest().and_then(|scene| scene.iter().find(|(id, _)| *id == seated.vehicle)).and_then(|(_, it)| it.thrust.as_ref());
                    wrist::Rotor { lever, speed: thrust.map_or(0.0, |thrust| f32::from(thrust.air) / 255.0), low: thrust.is_some_and(|thrust| thrust.flags & THRUST_LOW_ROTOR != 0) }
                });
                // A submarine's crew: how deep its middle is under the still water, by the newest snapshot.
                let depth = own.and_then(|own| own.seated.as_ref()).and_then(|seated| {
                    let (_, it) = client.entities.replica.newest()?.iter().find(|(id, _)| *id == seated.vehicle)?;
                    let place = it.place.filter(|_| it.kind.as_ref().is_some_and(|kind| kind.kind == KIND_SUBMARINE))?;
                    let [x, y, z] = [place.x, place.y, place.z].map(shared::quant::from_cm);
                    Some(client.world.physics.water_level(x, z)? - y)
                });
                // The map round the player's head, held to the world on the wrist, and what it may
                // mark: everything in the newest snapshot with a place that is not in something,
                // in flight or lying to be picked up, but for wrecks.
                let others: Vec<(u32, u8, [f64; 2])> = client
                    .entities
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
                    progress: vitals.map_or(0.0, |vitals| f32::from(vitals.progress) / 255.0),
                    slots: own.and_then(|own| own.hotbar.as_ref()).map(|hotbar| &hotbar.slots[..]),
                    selected: usize::from(slot),
                    life,
                    link: trouble.as_deref(),
                    vehicle,
                    gun,
                    rotor,
                    depth,
                    map,
                    voice: channel.as_deref().zip(chat.as_ref()).map(|(channel, chat)| {
                        let status = chat.status();
                        wrist::Voice { channel, heard: status.peers, talking: status.talking, speaking: &speaking.0, deaf: microphone.trouble }
                    }),
                };
                wrist_lines = wrist.sheet(&seen, client.local_id, now);
            }
        }
        // The eyes are under the water when the middle of them is below its surface, waves and all.
        let between: [f64; 3] = std::array::from_fn(|k| floor[k] + f64::from(pose(0).1[k] + pose(1).1[k]) * 0.5);
        let under_water = link.as_ref().and_then(|link| link.client.world.physics.water_surface(between[0] as f32, between[2] as f32)).is_some_and(|surface| (between[1] as f32) < surface);
        let mut scene = Scene {
            origin: floor,
            eyes: std::array::from_fn(|i| {
                let (orientation, position) = pose(i);
                let fov = located[i].fov;
                Eye { position, orientation, left: fov.angle_left.tan(), right: fov.angle_right.tan(), up: fov.angle_up.tan(), down: fov.angle_down.tan() }
            }),
            light: Light::at(day_phase(options.time, link.as_ref(), started.elapsed().as_secs_f64()), grid.season()),
            waves,
            overlay,
            under_water,
            clock,
            scope: scoped,
        };
        let mut drawn_at = resolution.rung();
        unsafe {
            if let Some(times) = engine.begin()? {
                if stale > 0 {
                    stale -= 1;
                } else if resolution.timed(times.whole()) != drawn_at {
                    drawn_at = resolution.rung();
                    stale = vkengine::engine::IN_FLIGHT as u32;
                    tally.resized += 1;
                }
                tally.shadow += times.shadow;
                tally.eyes += times.eyes;
                tally.scope += times.scope;
                tally.worst = tally.worst.max(times.whole());
                tally.timed += 1;
            }
        }
        let Rung { eyes, extent, eye, .. } = &mut rungs[drawn_at];
        let target = &targets[drawn_at];
        let (extent, eye) = (*extent, *eye);
        // Both eyes drawn with the view they share, each into its own part of the image.
        let shared = symmetric.then(|| shared([located[0].fov, located[1].fov], extent));
        engine.view_areas = shared.as_ref().map(|shared| shared.areas);
        if let Some(shared) = &shared {
            for eye in &mut scene.eyes {
                (eye.left, eye.right, eye.up, eye.down) = (shared.left, shared.right, shared.up, shared.down);
            }
        }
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
            if let Some((middle, orientation)) = lens_at {
                panels.push(vkengine::hud::Panel { position: std::array::from_fn(|k| floor[k] + f64::from(middle[k])), orientation, fade: 1.0, lines: &lens_sheet.lines });
            }
            if let Some((middle, orientation)) = dash_at {
                panels.push(vkengine::hud::Panel { position: middle, orientation, fade: 1.0, lines: &dash_sheet.lines });
            }
            if let Some((middle, orientation)) = menu_at {
                panels.push(vkengine::hud::Panel { position: std::array::from_fn(|k| floor[k] + f64::from(middle[k])), orientation, fade: 1.0, lines: menu.lines() });
            }
            engine.record(target, index, &scene, &Moving { bodies: &bodies, figures: &figures, joints: &joints, scars: &scars, panels: &panels, lamps: &shining })?;
            tally.puffs = tally.puffs.max(engine.stats.particles as usize);
            eyes.swapchain.wait_image(oxr::Duration::INFINITE)?;
            engine.submit()?;
        }
        eyes.swapchain.release_image()?;
        // What the compositor shows of each eye: all of the image, or the eye's part of a shared view.
        let whole = vk::Rect2D { offset: vk::Offset2D::default(), extent };
        let part = |i: usize| {
            let (area, fov) = shared.as_ref().map_or((whole, located[i].fov), |shared| (shared.areas[i], shared.fovs[i]));
            (oxr::Rect2Di { offset: oxr::Offset2Di { x: area.offset.x, y: area.offset.y }, extent: oxr::Extent2Di { width: area.extent.width as i32, height: area.extent.height as i32 } }, fov)
        };
        let projected: Vec<_> = (0..2).map(|i| oxr::CompositionLayerProjectionView::new().pose(shown[i]).fov(part(i).1).sub_image(oxr::SwapchainSubImage::new().swapchain(&eyes.swapchain).image_array_index(i as u32).image_rect(part(i).0))).collect();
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
                "{which}{:.0} fps, {} repeated | eyes {}×{}, {} changes | cpu {:.2} ms | gpu {:.2} ms: shadow map {:.2}, eyes {:.2}{} (worst frame {:.2}) | {} meshes, {} triangles (ground {}, buildings {}, draped {}, water {}, trees {}); {} in the shadow map, {} triangles | {} tiles, {} being made | arena {:.0} MB",
                n / since.elapsed().as_secs_f32(),
                tally.repeated,
                eye.width,
                eye.height,
                tally.resized,
                tally.cpu / n,
                (tally.shadow + tally.eyes + tally.scope) / timed,
                tally.shadow / timed,
                tally.eyes / timed,
                if tally.scoped { format!(", scope {:.2} with {} triangles", tally.scope / timed, stats.scoped) } else { String::new() },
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
                    "{standing:?} | soldier at {x:.1}, {y:.1}, {z:.1} | round trip {} | largest correction {:.3} m | {} inputs unacknowledged | {} figures and bodies drawn of {} in the scene | hands {}, item {} in hand{}{}, {} rounds fired, {} told of, {} in the air, {} ragdolls moving and {} particles at most, {} things said to be gone, {} hits told of, health {}{}{}",
                    link.client.rtt.rtt.map_or("unknown".into(), |rtt| format!("{:.0} ms", rtt * 1000.0)),
                    tally.correction,
                    link.client.predictor.pending(),
                    stats.bodies + stats.figures,
                    link.client.entities.replica.newest().map_or(0, Vec::len),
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
                        (Some((kind, seat)), None) => format!(
                            ", in seat {seat} of a vehicle of kind {kind}{}",
                            tally.off.map_or(String::new(), |off| format!(", its gun bearing {off:.1} m from the look"))
                        ),
                        (None, _) => String::new(),
                    },
                    tally.fired,
                    tally.told,
                    tally.flying,
                    tally.ragdolls,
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
        for target in targets {
            engine.free_target(target);
        }
        drop(rungs);
        for view in image_views {
            device.destroy_image_view(view, None);
        }
    }
    if let Some(link) = &mut link {
        link.quit();
        // The byes go out before the runtime is dropped.
        std::thread::sleep(Duration::from_millis(150));
    }
    drop((chat, link, runtime));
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

    #[test]
    fn eyes_sharing_a_view_each_see_a_part_as_large_as_their_own_image_was() {
        // The Quest 3's eyes, 54° outward and 40° inward, in the widened image of its largest eyes.
        let fov = |left: f32, right: f32| oxr::Fovf { angle_left: left.to_radians(), angle_right: right.to_radians(), angle_up: 44.0_f32.to_radians(), angle_down: -55.0_f32.to_radians() };
        let fovs = [fov(-54.0, 40.0), fov(-40.0, 54.0)];
        let extent = vk::Extent2D { width: (2016.0 * SHARED_WIDER).round() as u32, height: 2112 };
        let shared = shared(fovs, extent);
        // The same to both sides, and as high as either eye.
        assert!((shared.left + shared.right).abs() < 1e-6 && (shared.right - 54.0_f32.to_radians().tan()).abs() < 1e-6);
        assert!((shared.up - fovs[0].angle_up.tan()).abs() < 1e-6 && (shared.down - fovs[0].angle_down.tan()).abs() < 1e-6);
        // The left eye's part is the image's left, the right eye's its right, each the eye's own size.
        assert_eq!(shared.areas[0], vk::Rect2D { offset: vk::Offset2D { x: 0, y: 0 }, extent: vk::Extent2D { width: 2016, height: 2112 } });
        assert_eq!(shared.areas[1], vk::Rect2D { offset: vk::Offset2D { x: extent.width as i32 - 2016, y: 0 }, extent: vk::Extent2D { width: 2016, height: 2112 } });
        // What the compositor is told a part shows is the eye's own view, to within a pixel.
        let pixel = (54.0_f32.to_radians().tan() + 40.0_f32.to_radians().tan()) / 2016.0;
        for (seen, own) in shared.fovs.iter().zip(fovs) {
            for (a, b) in [(seen.angle_left, own.angle_left), (seen.angle_right, own.angle_right), (seen.angle_up, own.angle_up), (seen.angle_down, own.angle_down)] {
                assert!((a.tan() - b.tan()).abs() < pixel, "{seen:?} against {own:?}");
            }
        }
    }

    #[test]
    fn a_mark_hidden_from_the_eye_is_drawn_on_what_hides_it_in_the_same_line() {
        // A wall 10 m ahead, from the ground up to 3 m, of an eye 2 m up; a fall 100 m out behind it.
        let wall = |from: [f32; 3], along: [f32; 3], far: f32| {
            let met = (-10.0 - from[2]) / along[2];
            (along[2] < 0.0 && met <= far && from[1] + along[1] * met <= 3.0).then_some(met).or_else(|| ground(from, along, far))
        };
        let head = [0.0, 2.0, 0.0];
        let seen = in_sight(head, [0.0, 0.0, -100.0], wall);
        assert!((seen[2] + 10.0).abs() < 1e-3 && (seen[1] - 1.8).abs() < 1e-3, "on the wall, in the line to the fall: {seen:?}");
        // One in plain sight is where it is.
        let seen = in_sight(head, [0.0, 0.0, -8.0], wall);
        assert!(seen.iter().zip([0.0, 0.0, -8.0]).all(|(a, b)| (a - b).abs() < 1e-3), "{seen:?}");
    }

    #[test]
    fn the_vehicle_the_player_rides_is_drawn_unrocked_and_rocks_on_once_they_leave_it() {
        use client_core::flinch::Flinch;
        let (at, level) = ([10.0, 2.0, -5.0], [0.0, 0.0, 0.0, 1.0]);
        let mut flinch = Flinch::default();
        // Two tanks shot through high on their sides, 1.2 m above the ground they rock about.
        for id in [1, 2] {
            flinch.hit(id, 1.0, [0.0, -1.0, 0.0], [1.5, 0.2, 0.0], [-1.0, 0.0, 0.0], 1.0);
        }
        // The one ridden stays where the play area has it; the other rocks.
        let mut other_moved = 0.0f64;
        for _ in 0..20 {
            let (p, q) = drawn(&mut flinch, Some(1), 1, at, level, 1.0 / 72.0);
            assert_eq!((p, q), (at, level), "the ridden hull is never rocked");
            let (p, q) = drawn(&mut flinch, Some(1), 2, at, level, 1.0 / 72.0);
            other_moved = other_moved.max((p[0] - at[0]).abs()).max(f64::from(q[2].abs()));
        }
        assert!(other_moved > 1e-3, "the other tank rocks: {other_moved}");
        // Left after a fifth of a second, the first rocks on from where its spring has got to, as the
        // second does, and not from the blow afresh.
        let (p1, q1) = drawn(&mut flinch, None, 1, at, level, 1.0 / 72.0);
        let (p2, q2) = drawn(&mut flinch, None, 2, at, level, 1.0 / 72.0);
        assert!(p1.iter().zip(p2).all(|(a, b)| (a - b).abs() < 1e-9) && q1.iter().zip(q2).all(|(a, b)| (a - b).abs() < 1e-7), "{p1:?} {q1:?} against {p2:?} {q2:?}");
        assert_ne!(q1, level, "it is still rocking");
    }

    #[test]
    fn a_mortars_steepest_lob_is_followed_down_to_where_it_lands() {
        use shared::consts::GRAVITY;
        use shared::mounts::Aim;
        // The AMV's mortar dialled to its shortest range: its bomb is in the air for longest.
        let mount = shared::vehicles::vehicle_def(shared::consts::KIND_AMV).mounts.iter().find_map(|mount| match mount.aim {
            Aim::Lob { dial, .. } => Some(dial),
            _ => None,
        });
        let dial = mount.expect("the AMV's mortar");
        let pitch = dial.pitch(dial.min);
        let along = [0.0, pitch.sin(), -pitch.cos()];
        let fell = fallen([0.0, 0.0, 0.0], along, Some((dial.speed, GRAVITY)), |from, along, far| ground([from[0], from[1] + 1e-3, from[2]], along, far));
        assert!((-fell[2] - dial.min).abs() < 2.0 && fell[1].abs() < 0.01, "lands {fell:?} for {} m", dial.min);
    }
}
