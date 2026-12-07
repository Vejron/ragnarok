//! Draws a place of a world with the engine on the desktop's own Vulkan and saves what the left eye
//! sees as a PNG: the way to look at the engine's output without a headset.
//!
//! ```sh
//! cargo run --release -p vkengine --example shot -- --world worlds/umea --at 120,-340 --yaw 40 --out shot.png
//! ```
//!
//! `--at x,z` is where the eyes are, metres (the world's first spawn without it), `--up` how far over
//! the ground (1.7), `--yaw` degrees clockwise from north (-z) and `--pitch` degrees up. `--size
//! 1680x1760` is an eye's image, and `--time` the time of day, 0 to 1 from midnight (0.5, noon). `--model <file.glb>` (or `<file.glb>#<node>` for one of its nodes), as often as wanted, stands a model on the ground 8 m ahead, the
//! next 4 m to its right, each turned a little to show its side;
//! `<file.glb>#<node>+<node>@<clip>:<seconds>` poses one or two skinned nodes of it by a clip of its, that far into it
//! (`player.glb#body_soldier_m+weapon_ak5@run_fwd:0.2`). `@=<file>` in a clip's place poses them by joint
//! matrices worked out elsewhere, 12 little-endian floats each, standing on the ground under the eyes: the headset's own arms
//! (`cargo run -p quest --example arms`). `--hurt strength:bearing` lays a hit taken over the view (0 to 1, from that many degrees clockwise of straight ahead), `--dead seconds` the dark of the dead with the count to rising, and `--ghost blocked` a ghost's veil (0 to 1 of the red that forbids taking shape). `--crater x,z:radius:depth`, as often as wanted, is a crater dug into the ground, metres. `--strike x,y,z:radius`, as often as wanted, is a shell that burst there on a building and broke its wall that far round, metres. `--blast <radius>:<seconds>` is a shell's blast of that many
//! metres on the ground 14 m ahead, that long after it went off, with a gun's muzzle flash 2 m ahead
//! and a round landing 5 m ahead when it is under 0.05 s old. `--samples 2` draws at two samples a pixel in place of four. `VK_VALIDATE=0` leaves the validation layers out; with them, anything
//! they complain of fails the run.

use anyhow::{Context, Result, bail};
use ash::vk;
use shared::carve::Shell;
use shared::terrain::Bowl;
use shared::world::{Manifest, Tile};
use std::path::PathBuf;
use std::time::Instant;
use vkengine::engine::{Body, Finish, Config, Engine, Eye, Figure, Moving, Scene};
use vkengine::rig::Mix;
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
    /// Models to stand ahead of the eyes, side by side.
    models: Vec<String>,
    /// A blast ahead of the eyes: its radius, metres, and how long ago it went off, seconds.
    blast: Option<[f32; 2]>,
    /// Shells that have struck buildings: where each burst, metres, and how far it broke the wall.
    strikes: Vec<[f64; 4]>,
    /// Craters dug into the ground: each one's middle, how wide it is and how deep, metres.
    craters: Vec<[f64; 4]>,
    /// What `--hurt`, `--dead` and `--ghost` lay over the view.
    overlay: vkengine::engine::Overlay,
    /// The samples a pixel is drawn with: 4, or 2 to see what the other two give.
    samples: u32,
}

fn args() -> Result<Args> {
    let mut args = Args { world: "worlds/umea".into(), at: None, up: 1.7, yaw: 0.0, pitch: 0.0, out: "shot.png".into(), size: [1680, 1760], time: 0.5, models: Vec::new(), blast: None, strikes: Vec::new(), craters: Vec::new(), overlay: vkengine::engine::Overlay::default(), samples: 4 };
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
            "--samples" => args.samples = value.parse()?,
            "--time" => args.time = value.parse()?,
            "--model" => args.models.push(value),
            "--blast" => {
                let (radius, seconds) = pair(':')?;
                args.blast = Some([radius.parse()?, seconds.parse()?]);
            }
            "--strike" => {
                let (at, radius) = value.split_once(':').context("--strike takes x,y,z:radius")?;
                let at: Vec<f64> = at.split(',').map(str::parse).collect::<Result<_, _>>()?;
                let [x, y, z] = at[..] else { bail!("--strike takes x,y,z:radius") };
                args.strikes.push([x, y, z, radius.parse()?]);
            }
            "--hurt" => {
                // A hit of this strength from this bearing (degrees clockwise from ahead), with one's
                // own blood, a heartbeat's worth of red and the mark of a shot that landed.
                let (strength, bearing) = pair(':')?;
                let strength: f32 = strength.parse()?;
                args.overlay.hurt = strength;
                args.overlay.blood = strength;
                args.overlay.marker = 1.0;
                args.overlay.arcs[0] = [bearing.parse::<f32>()?.to_radians(), 1.0];
            }
            "--dead" => {
                // Dead, with this many seconds until the ghost rises.
                args.overlay.wash = 1.0;
                args.overlay.count = Some(value.parse()?);
            }
            "--ghost" => {
                // A ghost, and how far it is forbidden to take shape, 0 to 1.
                args.overlay.ghost = 1.0;
                args.overlay.blocked = value.parse()?;
            }
            "--crater" => {
                let numbers: Vec<f64> = value.split([',', ':']).map(str::parse).collect::<Result<_, _>>()?;
                let [x, z, radius, depth] = numbers[..] else { bail!("--crater takes x,z:radius:depth") };
                args.craters.push([x, z, radius, depth]);
            }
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
    let config = Config { tile_size: grid.size as f32, ground_side: grid.ground_side(), vertices: 8 << 20, indices: 24 << 20, foveated: false, samples: vk::SampleCountFlags::from_raw(args.samples), subsampled: false };
    let mut engine = unsafe { Engine::new(gpu, config)? };
    let world = args.world.clone();
    let mut streamer = Streamer::new(&manifest, Box::new(move |path| Ok(std::fs::read(world.join(path))?)));

    for crater in &args.craters {
        let [x, z, radius, depth] = crater.map(|metres| (metres * 100.0).round() as i32);
        streamer.crater(Bowl { x, z, radius, depth });
    }
    // Each strike takes out of the buildings of its tile the cells a blast there breaks, as the server would.
    for &[sx, sy, sz, radius] in &args.strikes {
        let (col, row) = (((sx + grid.half) / grid.size).floor() as u16, ((sz + grid.half) / grid.size).floor() as u16);
        let tile = manifest.tiles.iter().find(|tile| (tile.col, tile.row) == (col, row)).context("no tile where the strike is")?;
        let tile = Tile::decode(&std::fs::read(args.world.join(tile.path()))?)?;
        let mut struck = false;
        for (index, building) in tile.buildings.iter().enumerate() {
            let Some(shell) = Shell::from_cells(&building.cells) else { continue };
            let mut removed = shell.untouched();
            let cut = shell.blast(&mut removed, [sx, sy, sz].map(|metres| (metres * 100.0).round() as i32), (radius * 100.0) as i32);
            if !cut.is_empty() {
                let cells: Vec<u32> = (0..removed.len() as u32).filter(|&cell| removed[cell as usize]).collect();
                println!("the strike took {} cells out of building {index}", cells.len());
                streamer.carve(col, row, index as u32, cells);
                struck = true;
            }
        }
        // A strike that broke nothing says where the nearest building is, to aim the next at.
        let far = |building: &&shared::world::Building| building.footprint.iter().map(|p| (f64::from(p[0]) / 100.0 - sx).hypot(f64::from(p[1]) / 100.0 - sz)).fold(f64::MAX, f64::min);
        if let Some(nearest) = tile.buildings.iter().filter(|_| !struck).min_by(|a, b| far(a).total_cmp(&far(b))) {
            let corner = nearest.footprint.iter().min_by_key(|p| (f64::from(p[0]) / 100.0 - sx).hypot(f64::from(p[1]) / 100.0 - sz) as i64);
            println!("the strike broke nothing: the nearest building has a corner {:.1} m off at {corner:?}, its floor at {} cm and {} cm tall", far(&nearest), nearest.base, nearest.height);
        }
    }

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
    let scene = Scene { origin: [x, y, z], eyes: [eye(-1.0), eye(1.0)], light: Light::at(args.time, grid.season()), waves: 0.0, overlay: args.overlay };

    // The models, in a row across the view 8 m ahead, each on the ground where it stands.
    let ahead = vkengine::maths::rotate(qy, [0.0, 0.0, -1.0]);
    let across = vkengine::maths::rotate(qy, [1.0, 0.0, 0.0]);
    let (mut bodies, mut figures, mut joints) = (Vec::new(), Vec::new(), Vec::new());
    for (at, named) in args.models.iter().enumerate() {
        let (named, clip) = named.split_once('@').map_or((named.as_str(), None), |(named, clip)| (named, Some(clip)));
        let (path, node) = named.split_once('#').map_or((named, None), |(path, node)| (path, Some(node)));
        let bytes = std::fs::read(path).with_context(|| format!("no model at {path}"))?;
        let model = vkengine::models::Model::read(&bytes)?;
        let side = (at as f32 - (args.models.len() as f32 - 1.0) * 0.5) * 4.0;
        let (bx, bz) = (x + f64::from(ahead[0] * 8.0 + across[0] * side), z + f64::from(ahead[2] * 8.0 + across[2] * side));
        let files = args.world.clone();
        let ground = ground_height(&manifest, &move |path| Ok(std::fs::read(files.join(path))?), bx, bz)?;
        let turn = yaw + 0.9;
        let orientation = [0.0, (turn * 0.5).sin(), 0.0, (turn * 0.5).cos()];
        let Some(clip) = clip else {
            let shape = engine.add_shape(&model.shape(|name| node.is_none_or(|node| node == name))?)?;
            bodies.push(Body { shape, position: [bx, ground, bz], orientation, scale: 1.0, glow: 0.0, finish: Finish::painted(Some([0xb3161c, 0x2d4a78, 0xf0c419][at % 3]), Finish::GLOSS) });
            continue;
        };
        let mut parts = [None; 2];
        for (part, node) in parts.iter_mut().zip(node.context("a posed model names its nodes")?.split('+')) {
            *part = Some(engine.add_figure(&model.figure(|name| name == node)?)?);
        }
        if let Some(file) = clip.strip_prefix('=') {
            // Joints worked out elsewhere, for a figure whose origin is on the ground under the eyes.
            let bytes = std::fs::read(file).with_context(|| format!("no joints at {file}"))?;
            figures.push(Figure { parts, position: [x, y - args.up, z], orientation: [0.0, 0.0, 0.0, 1.0], pose: joints.len() as u32 });
            joints.extend(bytes.chunks_exact(48).map(|joint| std::array::from_fn(|k| f32::from_le_bytes([joint[k * 4], joint[k * 4 + 1], joint[k * 4 + 2], joint[k * 4 + 3]]))));
            continue;
        }
        let (clip, seconds) = clip.split_once(':').map_or((clip, "0"), |(clip, seconds)| (clip, seconds));
        let rig = model.rig()?;
        let mut mix = Mix::default();
        mix.add(&rig, rig.clip(clip).with_context(|| format!("no clip {clip} in {path}"))?, seconds.parse()?, 1.0);
        figures.push(Figure { parts, position: [bx, ground, bz], orientation, pose: joints.len() as u32 });
        rig.skin(&mix.pose(&rig), &mut joints);
    }
    let moving = Moving { bodies: &bodies, figures: &figures, joints: &joints };
    if let Some([radius, seconds]) = args.blast {
        use vkengine::effects;
        let on = |far: f32, side: f32| -> Result<[f64; 3]> {
            let (bx, bz) = (x + f64::from(ahead[0] * far + across[0] * side), z + f64::from(ahead[2] * far + across[2] * side));
            let files = args.world.clone();
            Ok([bx, ground_height(&manifest, &move |path| Ok(std::fs::read(files.join(path))?), bx, bz)?, bz])
        };
        engine.particles.wind = [1.2, 0.0, 0.0];
        effects::blast(&mut engine.particles, on(14.0, 0.0)?, radius, &effects::Blast::SHELL, effects::EARTH);
        effects::muzzle(&mut engine.particles, [x + f64::from(ahead[0] * 2.0 - across[0] * 0.6), y - 0.3, z + f64::from(ahead[2] * 2.0 - across[2] * 0.6)], ahead);
        effects::strike(&mut engine.particles, on(5.0, 1.0)?);
        engine.particles.advance(seconds);
    }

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
            engine.record(&target, 0, &scene, &moving)?;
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
        "{} meshes drawn ({} triangles: ground {}, buildings {}, draped {}, water {}, trees {}), {} particles, {} in the shadow map ({} triangles); the arena holds {:.1} MB of vertices and {:.1} MB of indices",
        stats.draws,
        stats.triangles,
        stats.of[0],
        stats.of[1],
        stats.of[2],
        stats.of[3],
        stats.of[4],
        stats.particles,
        stats.casters,
        stats.shadow_triangles,
        vertices as f32 * 28.0 / 1e6,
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
