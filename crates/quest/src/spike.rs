//! Phase 0's spike: OpenXR and Vulkan on the headset, drawing a field of boxes with multiview at 4×
//! MSAA resolved in the tile, with fixed foveation, and logging what each frame costs.
//!
//! The controllers change what is measured while it runs:
//!
//! | Button | Steps through |
//! |---|---|
//! | A | Foveation: off, low, medium, high, high and dynamic |
//! | B | Boxes along a side of the field: 16, 32, 64, 128, 256 |
//! | X | Made-up work in every pixel: 0, 8, 32, 128 turns of a loop |
//! | Y | The eye buffers' size, against the size the runtime recommends: 0.7 to 1.3 |
//! | Right stick, pressed | Space Warp on or off |
//!
//! Once a second a line goes to logcat (tag `quest`) with the settings, the CPU's and the GPU's time
//! a frame, and the frames the compositor had to repeat.
//!
//! Every eighth box slides to and fro. With Space Warp on, the frame also draws motion vectors and
//! depth for the compositor ([`warp`](crate::warp)).

use crate::gpu::{Attachment, COLOUR_FORMAT, DEPTH_FORMAT, FrameUniform, Gpu, IN_FLIGHT};
use crate::maths;
use crate::warp::{self, WarpTarget};
use crate::xr::{self, Button, EyeSwapchain, FOVEATIONS, NoMap, REFRESH, VIEW_TYPE, foveate, settle};
use anyhow::{Result, bail};
use ash::vk::{self, Handle};
use openxr as oxr;
use std::time::{Duration, Instant};

/// The ground's slabs, `GROUND` squared in `scene.slang`.
const GROUND_SLABS: u32 = 50 * 50;
/// The field's sizes B steps through, boxes along a side.
const FIELDS: [u32; 5] = [16, 32, 64, 128, 256];
/// The fragment loop's lengths X steps through.
const WORK: [u32; 4] = [0, 8, 32, 128];
/// The eye buffers' sizes Y steps through, against the recommended size.
const SCALES: [f32; 7] = [0.7, 0.8, 0.9, 1.0, 1.1, 1.2, 1.3];

/// How long the sweep holds each setting, and how much of that it lets settle before measuring.
const SWEEP_HOLD: Duration = Duration::from_millis(3000);
const SWEEP_SETTLE: Duration = Duration::from_millis(1000);
/// The boxes the sweep draws: `FIELDS[2]`, 4,096.
const SWEEP_FIELD: usize = 2;
/// How far the sliding boxes slide either way, metres.
const SLIDE: f32 = 1.5;

/// What a sweep measures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sweeping {
    /// Every eye size, foveation level (all but the dynamic one, whose cost depends on the load) and
    /// amount of pixel work.
    Sizes,
    /// Space Warp off and on in turn, at the design's eye size (1.2) and high foveation, for each
    /// amount of pixel work.
    SpaceWarp,
}

/// One setting the sweep holds: indices into `SCALES`, `FOVEATIONS` and `WORK`, and Space Warp.
#[derive(Clone, Copy)]
struct Step {
    scale: usize,
    level: usize,
    work: usize,
    warp: bool,
}

/// The automatic sweep, seen from a fixed place so that where the head looks does not change the cost.
struct Sweep {
    /// Eye size outermost, so the swapchain is made again as seldom as possible.
    steps: Vec<Step>,
    at: usize,
    since: Instant,
    gpu: Vec<f32>,
    warp: Vec<f32>,
    cpu: Vec<f32>,
    repeated: u32,
    frames: u32,
}

impl Sweep {
    fn new(what: Sweeping, foveated: bool, warps: bool) -> Self {
        let mut steps = Vec::new();
        match what {
            Sweeping::Sizes => {
                let levels = if foveated { 0..4 } else { 0..1 };
                for scale in 0..SCALES.len() {
                    for level in levels.clone() {
                        for work in 0..3 {
                            steps.push(Step { scale, level, work, warp: false });
                        }
                    }
                }
            }
            Sweeping::SpaceWarp => {
                let level = if foveated { 3 } else { 0 };
                // Twice through, so a drift in the clocks shows as a difference between the rounds.
                for _ in 0..2 {
                    for work in 0..WORK.len() {
                        for warp in [false, true] {
                            if warp && !warps {
                                continue;
                            }
                            steps.push(Step { scale: 5, level, work, warp });
                        }
                    }
                }
            }
        }
        log::info!("sweep: {} settings, {:.0} s", steps.len(), steps.len() as f32 * SWEEP_HOLD.as_secs_f32());
        Self { steps, at: 0, since: Instant::now(), gpu: Vec::new(), warp: Vec::new(), cpu: Vec::new(), repeated: 0, frames: 0 }
    }

    /// The setting now held, or none once the sweep is done.
    fn step(&self) -> Option<Step> {
        self.steps.get(self.at).copied()
    }

    /// Takes one frame's times, and moves on when the setting has been held long enough.
    fn frame(&mut self, gpu: Option<(f32, f32)>, cpu: f32, repeated: u32, extent: vk::Extent2D) {
        let Some(step) = self.step() else { return };
        if self.since.elapsed() >= SWEEP_SETTLE {
            if let Some((main, warp)) = gpu {
                self.gpu.push(main);
                self.warp.push(warp);
            }
            self.cpu.push(cpu);
            self.repeated += repeated;
            self.frames += 1;
        }
        if self.since.elapsed() < SWEEP_HOLD {
            return;
        }
        let (gpu50, gpu90) = (percentile(&mut self.gpu, 0.5), percentile(&mut self.gpu, 0.9));
        log::info!(
            "sweep | eyes {}×{} ({}) | foveation {} | {} turns | space warp {} | {:.0} fps | gpu median {gpu50:.2} ms, p90 {gpu90:.2} ms, warp pass {:.2} ms | cpu median {:.2} ms | {} of {} frames repeated",
            extent.width,
            extent.height,
            SCALES[step.scale],
            FOVEATIONS[step.level].2,
            WORK[step.work],
            if step.warp { "on" } else { "off" },
            self.frames as f32 / (SWEEP_HOLD - SWEEP_SETTLE).as_secs_f32(),
            percentile(&mut self.warp, 0.5),
            percentile(&mut self.cpu, 0.5),
            self.repeated,
            self.frames,
        );
        self.at += 1;
        self.since = Instant::now();
        self.gpu.clear();
        self.warp.clear();
        self.cpu.clear();
        self.repeated = 0;
        self.frames = 0;
        if self.step().is_none() {
            log::info!("sweep done");
        }
    }
}

/// The value a `share` of the way up `values` (0.5 the median), or 0 with none.
fn percentile(values: &mut [f32], share: f32) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(f32::total_cmp);
    values[((values.len() - 1) as f32 * share).round() as usize]
}

/// The swapchain at one size, and what draws into it.
struct Target {
    swapchain: oxr::Swapchain<oxr::Vulkan>,
    extent: vk::Extent2D,
    colour: Attachment,
    depth: Attachment,
    /// For each swapchain image: its view, its foveation map's view, and the framebuffer.
    images: Vec<(vk::ImageView, Option<vk::ImageView>, vk::Framebuffer)>,
}

impl Target {
    /// A swapchain of both eyes at `extent`, with a fragment density map for each image when the
    /// device draws foveated.
    unsafe fn new(gpu: &Gpu, session: &oxr::Session<oxr::Vulkan>, extent: vk::Extent2D, level: (oxr::FoveationLevelFB, bool, &str)) -> Result<Self> {
        unsafe {
            let EyeSwapchain { swapchain, images, maps, map_size } = xr::eye_swapchain(session, extent, COLOUR_FORMAT, gpu.foveated, false)?;

            let colour = gpu.transient(COLOUR_FORMAT, vk::ImageAspectFlags::COLOR, vk::ImageUsageFlags::COLOR_ATTACHMENT, extent)?;
            let depth = gpu.transient(DEPTH_FORMAT, vk::ImageAspectFlags::DEPTH, vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT, extent)?;
            let mut target = Self { swapchain, extent, colour, depth, images: Vec::new() };
            for (i, &image) in images.iter().enumerate() {
                let view = gpu.array_view(image, COLOUR_FORMAT, vk::ImageAspectFlags::COLOR)?;
                let map_view = match maps.get(i) {
                    Some(&map) => Some(gpu.array_view(map, vk::Format::R8G8_UNORM, vk::ImageAspectFlags::COLOR)?),
                    None => None,
                };
                let mut attachments = vec![target.colour.view, target.depth.view, view];
                attachments.extend(map_view);
                let framebuffer = gpu.device.create_framebuffer(
                    &vk::FramebufferCreateInfo::default().render_pass(gpu.render_pass).attachments(&attachments).width(extent.width).height(extent.height).layers(1),
                    None,
                )?;
                target.images.push((view, map_view, framebuffer));
            }
            if gpu.foveated {
                foveate(session, &target.swapchain, level)?;
                log::info!("foveation map {}×{} for {}×{} eyes", map_size.width, map_size.height, extent.width, extent.height);
            }
            Ok(target)
        }
    }

    /// Frees what `new` made. The GPU must be idle.
    unsafe fn destroy(self, gpu: &Gpu) {
        unsafe {
            for (view, map, framebuffer) in self.images {
                gpu.device.destroy_framebuffer(framebuffer, None);
                gpu.device.destroy_image_view(view, None);
                if let Some(map) = map {
                    gpu.device.destroy_image_view(map, None);
                }
            }
            gpu.free(self.colour);
            gpu.free(self.depth);
        }
    }
}

/// A second's frame times, summed for the log.
#[derive(Default)]
struct Tally {
    frames: u32,
    cpu: f32,
    gpu: f32,
    gpu_worst: f32,
    /// Space Warp's pass, summed over the frames that drew it.
    warp: f32,
    timed: u32,
    /// Frames the compositor showed twice because ours came late.
    repeated: u32,
}

/// Runs the spike until the runtime ends the session or `alive` says the app is going away. With
/// `sweep`, it measures by itself from a fixed place instead of following the buttons and the head.
///
/// # Errors
///
/// Fails if OpenXR or Vulkan cannot be set up: no runtime, no Vulkan, or a failed call.
pub fn run<P: oxr::PlatformInfo>(platform: &P, sweep: Option<Sweeping>, mut alive: impl FnMut() -> bool) -> Result<()> {
    let (instance, foveation, warps) = xr::instance(platform)?;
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
    let mut gpu = unsafe { Gpu::new(made.instance, made.physical, made.device, made.queue_family, made.foveated)? };

    let (session, mut frame_wait, mut frame_stream) = unsafe {
        instance.create_session::<oxr::Vulkan>(
            system,
            &oxr::vulkan::SessionCreateInfo {
                instance: gpu.instance.handle().as_raw() as _,
                physical_device: gpu.physical.as_raw() as _,
                device: gpu.device.handle().as_raw() as _,
                queue_family_index: gpu.queue_family,
                queue_index: 0,
            },
        )?
    };
    // The play area's floor, or without a boundary the starting place dropped to a standing eye's height.
    // Space Warp's motion vectors and depth: their size, and the depth format the runtime takes.
    let warp_setup = if warps {
        let size = warp::recommended_size(&instance, system)?;
        let format = warp::depth_format(&session)?;
        unsafe { gpu.make_warp(format)? };
        log::info!("space warp wants {}×{} motion vectors", size.width, size.height);
        Some((size, format))
    } else {
        log::info!("space warp unavailable");
        None
    };
    let stage = match session.create_reference_space(oxr::ReferenceSpaceType::STAGE, oxr::Posef::IDENTITY) {
        Ok(space) => space,
        Err(_) => {
            let down = oxr::Posef { orientation: oxr::Quaternionf::IDENTITY, position: oxr::Vector3f { x: 0.0, y: -1.6, z: 0.0 } };
            session.create_reference_space(oxr::ReferenceSpaceType::LOCAL, down)?
        }
    };

    let actions = instance.create_action_set("spike", "Spike", 0)?;
    let make = |name: &str| actions.create_action::<bool>(name, name, &[]);
    let (a, b, x, y, stick) = (make("a")?, make("b")?, make("x")?, make("y")?, make("stick")?);
    let path = |p: &str| instance.string_to_path(p);
    instance.suggest_interaction_profile_bindings(
        path("/interaction_profiles/oculus/touch_controller")?,
        &[
            oxr::Binding::new(&a, path("/user/hand/right/input/a/click")?),
            oxr::Binding::new(&b, path("/user/hand/right/input/b/click")?),
            oxr::Binding::new(&x, path("/user/hand/left/input/x/click")?),
            oxr::Binding::new(&y, path("/user/hand/left/input/y/click")?),
            oxr::Binding::new(&stick, path("/user/hand/right/input/thumbstick/click")?),
        ],
    )?;
    let (a, b, x, y, stick) = (Button(a), Button(b), Button(x), Button(y), Button(stick));
    session.attach_action_sets(&[&actions])?;

    let views = instance.enumerate_view_configuration_views(system, VIEW_TYPE)?;
    let recommended = (views[0].recommended_image_rect_width, views[0].recommended_image_rect_height);
    let (most_w, most_h) = (views[0].max_image_rect_width, views[0].max_image_rect_height);
    log::info!("recommended eye {}×{}, at most {most_w}×{most_h}", recommended.0, recommended.1);
    let extent_at = |scale: f32| vk::Extent2D {
        width: ((recommended.0 as f32 * scale) as u32).min(most_w),
        height: ((recommended.1 as f32 * scale) as u32).min(most_h),
    };

    let (mut foveation_at, mut field_at, mut work_at, mut scale_at) = (if foveation { 3 } else { 0 }, 2, 0, 3);
    let mut target: Option<Target> = None;
    let mut warping = false;
    let mut warp_target: Option<WarpTarget> = None;
    // The display time of the first frame, and of the last one drawn, nanoseconds: the scene's clock.
    let mut epoch: Option<i64> = None;
    let mut drawn_at: Option<f32> = None;
    let mut events = oxr::EventDataBuffer::new();
    let mut running = false;
    let mut frame = 0;
    let mut tally = Tally::default();
    let mut since = Instant::now();
    let mut last_display: Option<i64> = None;
    let mut sweep = sweep.map(|what| Sweep::new(what, gpu.foveated, warp_setup.is_some()));

    'main: loop {
        if !alive() {
            // The activity is going: tell the runtime, then tear down without waiting for it.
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
        let mut repeated = 0;
        if let Some(last) = last_display.replace(state.predicted_display_time.as_nanos()) {
            let period = state.predicted_display_period.as_nanos().max(1);
            repeated = ((state.predicted_display_time.as_nanos() - last) as f32 / period as f32 - 1.0).round().max(0.0) as u32;
            tally.repeated += repeated;
        }
        if !state.should_render {
            frame_stream.end(state.predicted_display_time, blend, &[])?;
            continue;
        }

        session.sync_actions(&[(&actions).into()])?;
        let mut rebuild = target.is_none();
        let mut refoveate = false;
        if a.pressed(&session) && gpu.foveated {
            foveation_at = (foveation_at + 1) % FOVEATIONS.len();
            refoveate = true;
        }
        if b.pressed(&session) {
            field_at = (field_at + 1) % FIELDS.len();
        }
        if x.pressed(&session) {
            work_at = (work_at + 1) % WORK.len();
        }
        if y.pressed(&session) {
            scale_at = (scale_at + 1) % SCALES.len();
            rebuild = true;
        }
        if stick.pressed(&session) {
            warping = !warping && warp_setup.is_some();
        }
        if let Some(step) = sweep.as_ref().and_then(Sweep::step) {
            field_at = SWEEP_FIELD;
            work_at = step.work;
            rebuild |= step.scale != scale_at;
            scale_at = step.scale;
            refoveate |= step.level != foveation_at;
            foveation_at = step.level;
            warping = step.warp;
        }
        if warping && warp_target.is_none()
            && let Some((size, format)) = warp_setup
        {
            warp_target = Some(unsafe { WarpTarget::new(&gpu, &session, size, format)? });
        }
        if rebuild {
            unsafe {
                gpu.device.device_wait_idle()?;
                if let Some(old) = target.take() {
                    old.destroy(&gpu);
                }
                let extent = extent_at(SCALES[scale_at]);
                target = Some(match Target::new(&gpu, &session, extent, FOVEATIONS[foveation_at]) {
                    Err(e) if e.is::<NoMap>() => {
                        log::warn!("{e}: drawing without foveation");
                        gpu.unfoveate()?;
                        foveation_at = 0;
                        Target::new(&gpu, &session, extent, FOVEATIONS[foveation_at])?
                    }
                    made => made?,
                });
            }
        }
        let t = target.as_mut().expect("made above");
        if refoveate {
            foveate(&session, &t.swapchain, FOVEATIONS[foveation_at])?;
        }

        let index = t.swapchain.acquire_image()? as usize;
        let gpu_ms;
        let slot = &gpu.frames[frame];
        unsafe {
            gpu.device.wait_for_fences(&[slot.fence], true, u64::MAX)?;
            gpu_ms = gpu.gpu_time(frame);
            if let Some((ms, warp_ms)) = gpu_ms {
                tally.gpu += ms;
                tally.gpu_worst = tally.gpu_worst.max(ms);
                tally.warp += warp_ms;
                tally.timed += 1;
            }
            gpu.device.reset_fences(&[slot.fence])?;
        }
        let side = FIELDS[field_at];
        // Space Warp's images, when it is on.
        let warp_images = match warp_target.as_mut() {
            Some(w) if warping => {
                let (m, d) = (w.motion.acquire_image()? as usize, w.depth.acquire_image()? as usize);
                Some((w.framebuffer(&gpu, m, d)?, w.extent))
            }
            _ => None,
        };
        unsafe { gpu.record(frame, t.images[index].2, t.extent, side * side + GROUND_SLABS, warp_images)? };

        // The eyes' poses as late as possible before the GPU starts.
        let (_, mut eyes) = session.locate_views(VIEW_TYPE, state.predicted_display_time, &stage)?;
        if sweep.is_some() {
            // Level, 1.6 m up at the middle of the field, looking along -z, the eyes as far apart as the
            // headset's: the compositor shows it where it was drawn, whichever way the head turns.
            let (a, b) = (eyes[0].pose.position, eyes[1].pose.position);
            let half = ((b.x - a.x).powi(2) + (b.y - a.y).powi(2) + (b.z - a.z).powi(2)).sqrt() * 0.5;
            for (i, eye) in eyes.iter_mut().enumerate().take(2) {
                eye.pose = oxr::Posef { orientation: oxr::Quaternionf::IDENTITY, position: oxr::Vector3f { x: if i == 0 { -half } else { half }, y: 1.6, z: 0.0 } };
            }
        }
        // The scene's clock is the display's, so the motion vectors span exactly the time between the
        // frames shown.
        let shown = state.predicted_display_time.as_nanos();
        let time = (shown - *epoch.get_or_insert(shown)) as f32 * 1e-9;
        let before = drawn_at.replace(time).unwrap_or(time);
        let mut uniform = FrameUniform {
            grid: [side as f32, 2.0, WORK[work_at] as f32, time],
            motion: [before, SLIDE, 0.0, 0.0],
            ..Default::default()
        };
        for (i, eye) in eyes.iter().enumerate().take(2) {
            let fov = eye.fov;
            let projection = maths::projection(fov.angle_left.tan(), fov.angle_right.tan(), fov.angle_up.tan(), fov.angle_down.tan());
            let (o, p) = (eye.pose.orientation, eye.pose.position);
            uniform.view_proj[i] = maths::mul(&projection, &maths::view([o.x, o.y, o.z, o.w], [p.x, p.y, p.z]));
            uniform.eye[i] = [p.x, p.y, p.z, 1.0];
        }
        unsafe { gpu.write(frame, &uniform) };

        t.swapchain.wait_image(oxr::Duration::INFINITE)?;
        if let Some(w) = warp_target.as_mut().filter(|_| warp_images.is_some()) {
            w.motion.wait_image(oxr::Duration::INFINITE)?;
            w.depth.wait_image(oxr::Duration::INFINITE)?;
        }
        unsafe {
            gpu.device.queue_submit(gpu.queue, &[vk::SubmitInfo::default().command_buffers(&[gpu.frames[frame].command])], gpu.frames[frame].fence)?;
        }
        t.swapchain.release_image()?;
        if let Some(w) = warp_target.as_mut().filter(|_| warp_images.is_some()) {
            w.motion.release_image()?;
            w.depth.release_image()?;
        }
        let warped = warp_target.as_ref().filter(|_| warp_images.is_some());
        let rect = oxr::Rect2Di { offset: oxr::Offset2Di { x: 0, y: 0 }, extent: oxr::Extent2Di { width: t.extent.width as i32, height: t.extent.height as i32 } };
        // Each eye's Space Warp info, chained onto its projection view; they must outlive the frame's end.
        let infos: Vec<_> = (0..2).filter_map(|i| warped.map(|w| w.info(i))).collect();
        let projected: Vec<_> = (0..2)
            .map(|i| {
                let view = oxr::sys::CompositionLayerProjectionView {
                    ty: oxr::sys::CompositionLayerProjectionView::TYPE,
                    next: infos.get(i).map_or(std::ptr::null(), |info| (info as *const oxr::sys::CompositionLayerSpaceWarpInfoFB).cast()),
                    pose: eyes[i].pose,
                    fov: eyes[i].fov,
                    sub_image: oxr::sys::SwapchainSubImage { swapchain: t.swapchain.as_raw(), image_rect: rect, image_array_index: i as u32 },
                };
                // SAFETY: the view names a live swapchain, and its chain lives in `infos` until the frame ends.
                unsafe { oxr::CompositionLayerProjectionView::from_raw(view) }
            })
            .collect();
        frame_stream.end(state.predicted_display_time, blend, &[&oxr::CompositionLayerProjection::new().space(&stage).views(&projected)])?;
        // Its queries hold times once its fence is next waited on.
        gpu.frames[frame].timed = true;
        frame = (frame + 1) % IN_FLIGHT;

        let cpu_ms = began.elapsed().as_secs_f32() * 1000.0;
        tally.frames += 1;
        tally.cpu += cpu_ms;
        if let Some(sweep) = sweep.as_mut() {
            sweep.frame(gpu_ms, cpu_ms, repeated, t.extent);
        }
        if since.elapsed() >= Duration::from_secs(1) {
            let n = tally.frames.max(1) as f32;
            let timed = tally.timed.max(1) as f32;
            log::info!(
                "{:.0} fps, {} repeated | cpu {:.2} ms | gpu {:.2} ms (worst {:.2}), warp pass {:.2} ms | eyes {}×{} ({}) | foveation {} | {} boxes | {} turns | space warp {}",
                n / since.elapsed().as_secs_f32(),
                tally.repeated,
                tally.cpu / n,
                tally.gpu / timed,
                tally.gpu_worst,
                tally.warp / timed,
                t.extent.width,
                t.extent.height,
                SCALES[scale_at],
                FOVEATIONS[foveation_at].2,
                side * side,
                WORK[work_at],
                if warping { "on" } else { "off" },
            );
            tally = Tally::default();
            since = Instant::now();
        }
    }

    // OpenXR lets go of the swapchain before Vulkan is torn down.
    unsafe {
        gpu.device.device_wait_idle()?;
        if let Some(t) = target {
            t.destroy(&gpu);
        }
        if let Some(w) = warp_target {
            w.destroy(&gpu);
        }
    }
    drop((stage, actions, a, b, x, y, stick, frame_stream, frame_wait, session));
    unsafe { gpu.destroy() };
    log::info!("spike ended");
    Ok(())
}

