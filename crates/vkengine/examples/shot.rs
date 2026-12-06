//! Draws a place of a world with the engine on the desktop's own Vulkan and saves what the left eye
//! sees as a PNG: the way to look at the engine's output without a headset.
//!
//! ```sh
//! cargo run --release -p vkengine --example shot -- --world worlds/umea --at 120,-340 --yaw 40 --out shot.png
//! ```
//!
//! `--at x,z` is where the eyes are, metres (the world's first spawn without it), `--up` how far over
//! the ground (1.7), `--yaw` degrees clockwise from north (-z) and `--pitch` degrees up. `--size
//! 1680x1760` is an eye's image, and `--time` the time of day, 0 to 1 from midnight (0.5, noon). `VK_VALIDATE=0` leaves the validation layers out; with them, anything
//! they complain of fails the run.

use anyhow::{Context, Result, bail};
use ash::vk;
use shared::world::Manifest;
use std::path::PathBuf;
use std::time::Instant;
use vkengine::engine::{Config, Engine, Eye, Scene};
use vkengine::gpu::{Gpu, VIEWS, complaints};
use vkengine::light::Light;
use vkengine::passes::COLOUR_FORMAT;
use vkengine::world::{Grid, Streamer, ground_height};

struct Args {
    world: PathBuf,
    at: Option<[f64; 2]>,
    up: f64,
    yaw: f32,
    pitch: f32,
    out: PathBuf,
    size: [u32; 2],
    time: f32,
}

fn args() -> Result<Args> {
    let mut args = Args { world: "worlds/umea".into(), at: None, up: 1.7, yaw: 0.0, pitch: 0.0, out: "shot.png".into(), size: [1680, 1760], time: 0.5 };
    let mut given = std::env::args().skip(1);
    while let Some(flag) = given.next() {
        let value = given.next().with_context(|| format!("{flag} wants a value"))?;
        let pair = |separator: char| -> Result<(&str, &str)> { value.split_once(separator).with_context(|| format!("{flag} wants two numbers")) };
        match flag.as_str() {
            "--world" => args.world = value.into(),
            "--at" => {
                let (x, z) = pair(',')?;
                args.at = Some([x.parse()?, z.parse()?]);
            }
            "--up" => args.up = value.parse()?,
            "--yaw" => args.yaw = value.parse()?,
            "--pitch" => args.pitch = value.parse()?,
            "--out" => args.out = value.into(),
            "--time" => args.time = value.parse()?,
            "--size" => {
                let (w, h) = pair('x')?;
                args.size = [w.parse()?, h.parse()?];
            }
            _ => bail!("unknown flag {flag}"),
        }
    }
    Ok(args)
}

/// On a Mac, Homebrew's Vulkan loader and validation layer are libraries the system does not look for
/// by name where they are: starts the tool again with their directory among the places it looks.
#[cfg(target_os = "macos")]
fn find_homebrew() -> Result<()> {
    use std::os::unix::process::CommandExt;
    const LIBRARIES: &str = "/opt/homebrew/lib";
    // Cargo sets the variable to its own directories when it runs the tool.
    let now = std::env::var("DYLD_FALLBACK_LIBRARY_PATH").unwrap_or_default();
    if now.split(':').any(|path| path == LIBRARIES) || !std::path::Path::new(LIBRARIES).exists() {
        return Ok(());
    }
    let failed = std::process::Command::new(std::env::current_exe()?).args(std::env::args_os().skip(1)).env("DYLD_FALLBACK_LIBRARY_PATH", format!("{now}:{LIBRARIES}:/usr/local/lib:/usr/lib")).exec();
    Err(failed.into())
}

fn main() -> Result<()> {
    #[cfg(target_os = "macos")]
    find_homebrew()?;
    let args = args()?;
    let manifest = Manifest::decode(&std::fs::read(args.world.join("world.msgpack")).with_context(|| format!("no world in {}", args.world.display()))?)?;
    let grid = Grid::of(&manifest);
    let [x, z] = args.at.unwrap_or_else(|| manifest.spawns.first().map_or([0.0, 0.0], |s| [f64::from(s[0]) / 100.0, f64::from(s[1]) / 100.0]));
    let files = args.world.clone();
    let y = ground_height(&manifest, &move |path| Ok(std::fs::read(files.join(path))?), x, z)? + args.up;

    let validate = std::env::var("VK_VALIDATE").map_or(true, |v| v != "0");
    let gpu = Gpu::desktop(validate)?;
    let config = Config { tile_size: grid.size as f32, ground_side: grid.ground_side(), vertices: 8 << 20, indices: 24 << 20, foveated: false };
    let mut engine = unsafe { Engine::new(gpu, config)? };
    let world = args.world.clone();
    let mut streamer = Streamer::new(&manifest, Box::new(move |path| Ok(std::fs::read(world.join(path))?)));

    let extent = vk::Extent2D { width: args.size[0], height: args.size[1] };
    let (shown, target) = unsafe {
        let shown = engine.gpu.image(
            &vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(COLOUR_FORMAT)
                .extent(vk::Extent3D { width: extent.width, height: extent.height, depth: 1 })
                .mip_levels(1)
                .array_layers(VIEWS)
                .samples(vk::SampleCountFlags::TYPE_1)
                .usage(vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC),
            false,
            vk::ImageViewType::TYPE_2D_ARRAY,
            vk::ImageAspectFlags::COLOR,
        )?;
        let target = engine.target(extent, &[shown.view], None)?;
        (shown, target)
    };

    // The eyes: 64 mm apart, turned by the yaw about +y and then the pitch about their own x.
    let (yaw, pitch) = (-args.yaw.to_radians(), args.pitch.to_radians());
    let (qy, qx) = ([0.0, (yaw * 0.5).sin(), 0.0, (yaw * 0.5).cos()], [(pitch * 0.5).sin(), 0.0, 0.0, (pitch * 0.5).cos()]);
    // The yaw times the pitch, as quaternions.
    let orientation = [qy[3] * qx[0], qy[1] * qx[3], -qy[1] * qx[0], qy[3] * qx[3]];
    let right = vkengine::maths::rotate(orientation, [0.032, 0.0, 0.0]);
    let aspect = extent.height as f32 / extent.width as f32;
    let eye = |side: f32| Eye { position: right.map(|c| c * side), orientation, left: -1.0, right: 1.0, up: aspect, down: -aspect };
    let scene = Scene { origin: [x, y, z], eyes: [eye(-1.0), eye(1.0)], light: Light::at(args.time, grid.season()), waves: 0.0 };

    // Frames until every tile wanted here is in, then a few more for the timings.
    let began = Instant::now();
    let (mut frames, mut settled_at, mut times) = (0u32, None, Vec::new());
    while settled_at.is_none_or(|at| frames < at + 30) {
        if streamer.update(&mut engine, x, z)? && settled_at.is_none() {
            settled_at = Some(frames);
            println!("{} tiles in after {:.1} s", streamer.drawn(), began.elapsed().as_secs_f32());
        }
        unsafe {
            if let Some(time) = engine.begin()?
                && settled_at.is_some()
            {
                times.push(time);
            }
            engine.record(&target, 0, &scene)?;
            engine.submit()?;
        }
        frames += 1;
    }
    unsafe { engine.gpu.device.device_wait_idle()? };
    times.sort_by(|a, b| (a.shadow + a.eyes).total_cmp(&(b.shadow + b.eyes)));
    let (vertices, indices) = engine.arena_used();
    let stats = engine.stats;
    if let Some(median) = times.get(times.len() / 2) {
        println!("this GPU: shadow map {:.2} ms, eyes {:.2} ms", median.shadow, median.eyes);
    }
    println!(
        "{} meshes drawn ({} triangles: ground {}, buildings {}, draped {}, water {}, trees {}), {} in the shadow map ({} triangles); the arena holds {:.1} MB of vertices and {:.1} MB of indices",
        stats.draws,
        stats.triangles,
        stats.of[0],
        stats.of[1],
        stats.of[2],
        stats.of[3],
        stats.of[4],
        stats.casters,
        stats.shadow_triangles,
        vertices as f32 * 20.0 / 1e6,
        indices as f32 * 4.0 / 1e6
    );

    // The left eye's layer, read back and turned the right way up: the engine draws with +y up.
    let (width, height) = (extent.width as usize, extent.height as usize);
    let pixels = unsafe {
        let d = &engine.gpu.device;
        let read = engine.gpu.buffer((width * height * 4) as u64, vk::BufferUsageFlags::TRANSFER_DST)?;
        let pool = d.create_command_pool(&vk::CommandPoolCreateInfo::default().queue_family_index(engine.gpu.queue_family), None)?;
        let command = d.allocate_command_buffers(&vk::CommandBufferAllocateInfo::default().command_pool(pool).command_buffer_count(1))?[0];
        d.begin_command_buffer(command, &vk::CommandBufferBeginInfo::default())?;
        let layer = vk::ImageSubresourceRange { aspect_mask: vk::ImageAspectFlags::COLOR, base_mip_level: 0, level_count: 1, base_array_layer: 0, layer_count: 1 };
        let barrier = vk::ImageMemoryBarrier::default()
            .image(shown.image)
            .subresource_range(layer)
            .old_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
            .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
            .dst_access_mask(vk::AccessFlags::TRANSFER_READ)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED);
        d.cmd_pipeline_barrier(command, vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT, vk::PipelineStageFlags::TRANSFER, vk::DependencyFlags::empty(), &[], &[], &[barrier]);
        let region = vk::BufferImageCopy::default()
            .image_subresource(vk::ImageSubresourceLayers { aspect_mask: vk::ImageAspectFlags::COLOR, mip_level: 0, base_array_layer: 0, layer_count: 1 })
            .image_extent(vk::Extent3D { width: extent.width, height: extent.height, depth: 1 });
        d.cmd_copy_image_to_buffer(command, shown.image, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, read.buffer, &[region]);
        d.end_command_buffer(command)?;
        d.queue_submit(engine.gpu.queue, &[vk::SubmitInfo::default().command_buffers(&[command])], vk::Fence::null())?;
        d.device_wait_idle()?;
        let rows = std::slice::from_raw_parts(read.mapped, width * height * 4);
        let pixels: Vec<u8> = rows.to_vec();
        d.destroy_command_pool(pool, None);
        engine.gpu.free_buffer(read);
        pixels
    };
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(&args.out)?), extent.width, extent.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&pixels)?;
    println!("wrote {}", args.out.display());

    unsafe {
        engine.free_target(target);
        engine.gpu.free_image(shown);
        engine.destroy();
    }
    if complaints() > 0 {
        bail!("the validation layers complained {} times", complaints());
    }
    Ok(())
}
