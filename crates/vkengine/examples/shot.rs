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
//! (`player.glb#body_soldier_man+weapon_ak5@run_fwd:0.2`). `@=<file>` in a clip's place poses them by joint
//! matrices worked out elsewhere, 12 little-endian floats each, standing on the ground under the eyes: the headset's own arms
//! (`cargo run -p quest --example arms`). `--hurt strength:bearing` lays a hit taken over the view (0 to 1, from that many degrees clockwise of straight ahead), `--dead seconds` the dark of the dead with the count to rising, `--marker right,up` the mark of a hit where a gun that many degrees right of and above the look points, and `--ghost blocked` a ghost's veil (0 to 1 of the red that forbids taking shape). `--crater x,z:radius:depth`, as often as wanted, is a crater dug into the ground, metres, and `--crater x,z:radius:depth:yaw` a Titan's footprint with its toes toward `yaw` (degrees, the server's). `--fell x,z:yaw` fells the tree nearest there toward `yaw` (degrees, the server's), and it lies; `--fell x,z:yaw:seconds` pictures it that long after it was felled. `--strike x,y,z:radius`, as often as wanted, is a shell that burst there on a building and broke its wall that far round, metres; `--strike x,y,z:radius:seconds` breaks it once the tiles are in and pictures what it threw that long after. `--pane x,y,z`, as often as wanted, breaks the window nearest there as a round from the eyes would (`--pane ahead` the first straight ahead), and `--pane x,y,z:seconds` pictures its glass flying that long after. `--chip x,y,z:damage`, as often as wanted, is a round of one's own of that many hit points that ended on a wall there once the tiles are in, which chips it. `--skid <colour>:<seconds>` lays two tyres' marks of that colour (0xRRGGBB) curving away ahead, that long ago, with the smoke off their ends. `--tracer <name>` (a tracer of `looks::tracers` with a streak: bullet, cannon, shell, rocket, bolt, torpedo or flare) draws that round's light six times as it goes 280 m/s, or `--tracer <name>:<speed>` that many m/s: across the view 8, 30 and 120 m off, going away from beside the eyes, coming nearly straight at them, and as one's own shot going away from a gun low on the right. `--blast <radius>:<seconds>:<name>` is a blast of that name in `looks::blasts` (a shell's without one), that many
//! metres in radius on the ground 14 m ahead, that long after it went off, with a gun's muzzle flash 2 m ahead
//! and a round landing 5 m ahead when it is under 0.05 s old. `--samples 4` draws at four samples a pixel in place of two. `--far off` leaves the far shadows out. `--clouds off` leaves the clouds out, `--clouds plain` only their shadows on the ground, and `--clock <seconds>` is how far into the server's clock the clouds are drawn. `--water under` draws it as seen from under the water's surface, in its murk. `--glass <share>` makes the models' window panes that much seen through. `--outfit 0xrrggbb` tints the posed models' outfits as a player's colour does, and `--skin skin_<tone>_<sex>` is the skin the posed people wear (`skin_light_man` unless given). `--lamp ahead,up`, as often as wanted, is a lamp that many metres ahead of the eyes and over the ground there, shining every way; `--lamp ahead,up,beam` a headlight there shining ahead (with `--time 0` to see it at night). `--scope <zoom>` holds a scope's lens 0.4 m before the eyes, showing what is straight ahead that many times larger, drawn by a pass of its own. `--panel <file>` hangs a panel of lines 0.4 m before the eyes, as one's wrist is held up to be read: what `cargo run -p quest --example wrist` writes, its map drawn from the world's map tiles. `VK_VALIDATE=0` leaves the validation layers out; with them, anything
//! they complain of fails the run.

use anyhow::{Context, Result, bail};
use ash::vk;
use shared::carve::Shell;
use shared::terrain::Bowl;
use shared::world::{Manifest, Tile};
use std::path::PathBuf;
use std::time::Instant;
use vkengine::engine::{Body, Finish, Config, Engine, Eye, Figure, Moving, Scar, Scars, Scene, Scope};
use vkengine::rig::Mix;

/// Where nothing is known of the ground or the water: pieces come down on the ground they were
/// thrown over.
fn unknown(_: f64, _: f64) -> Option<f64> {
    None
}
const NO_LOOKUPS: vkengine::debris::Lookups<'static> = (&unknown, &unknown);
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
    /// A blast ahead of the eyes: its radius, metres, how long ago it went off, seconds, and its kind.
    blast: Option<(f32, f32, looks::blasts::Blast)>,
    /// Tyre marks ahead of the eyes: their colour, 0xRRGGBB, and how long ago they were laid, seconds.
    skid: Option<(u32, f32)>,
    /// A tracer's hot streak, and how fast its round goes, m/s.
    tracer: Option<(&'static looks::tracers::Ribbon, f32)>,
    /// Shells that have struck buildings: where each burst, metres, and how far it broke the wall.
    strikes: Vec<[f64; 4]>,
    /// How long ago the strikes happened, seconds, to see what they threw; `None` for long ago.
    struck: Option<f32>,
    /// Craters dug into the ground: each one's middle, how wide it is and how deep, metres.
    craters: Vec<([f64; 4], Option<i16>)>,
    /// A tree felled: the place it stands nearest, metres, the way it falls, degrees as the server's
    /// yaw, and how long ago it was felled, seconds, or `None` for one that already lies.
    fell: Option<([f64; 2], f32, Option<f32>)>,
    /// What `--hurt`, `--dead` and `--ghost` lay over the view.
    overlay: vkengine::engine::Overlay,
    /// The way the gun points that `--marker` marks a hit of: degrees right of and above the look.
    marker: Option<[f32; 2]>,
    /// The samples a pixel is drawn with: 2, or 4 to see what the other two give.
    samples: u32,
    /// How grimy the models are, 0 to 1, if they are to be scarred by rounds: a shell's hole, a
    /// scuff, a glance, a bullet's hole and chips, and blood, on the side that faces the eyes.
    scarred: Option<f32>,
    /// Window panes broken by rounds from the eyes: the window nearest each place, metres, or with
    /// none the first straight ahead; and how long ago they broke, seconds, to see their glass fly,
    /// or `None` for long ago.
    panes: Vec<Option<[f64; 3]>>,
    /// Rounds of one's own that ended on a wall once the tiles are in: where, metres, and the hit
    /// points each did.
    chips: Vec<[f64; 4]>,
    shattered: Option<f32>,
    /// A panel of lines hung before the eyes, as a wrist's is (`hud::Line`s worked out elsewhere).
    panel: Vec<vkengine::hud::Line>,
    /// How many times a scope's lens held up before the eyes magnifies what is straight ahead of
    /// them, if there is one.
    scope: Option<f32>,
    /// Whether the far shadows are left out, as they were before there were any.
    no_far: bool,
    /// What of the clouds is left out (`off`, or `plain` for their shadows alone), and how far into
    /// the server's clock they are drawn, seconds.
    clouds: String,
    clock: f64,
    /// Whether the eyes are under the water's surface, in its murk.
    under_water: bool,
    /// Lamps: each this far ahead of the eyes and this high over the ground there, metres, and
    /// whether it is a headlight shining ahead along the look rather than a lamp shining every way.
    lamps: Vec<(f32, f32, bool)>,
    /// The colour the posed models' outfits are tinted, sRGB, if any.
    outfit: Option<u32>,
    /// The skin the posed people wear, by its material's name (`skin_<tone>_<sex>`).
    skin: String,
    /// How much is seen through the models' window panes, which are then a body of their own.
    glass: Option<f32>,
}

fn args() -> Result<Args> {
    let mut args = Args { world: "worlds/umea".into(), at: None, up: 1.7, yaw: 0.0, pitch: 0.0, out: "shot.png".into(), size: [1680, 1760], time: 0.5, models: Vec::new(), blast: None, skid: None, tracer: None, strikes: Vec::new(), struck: None, craters: Vec::new(), fell: None, overlay: vkengine::engine::Overlay::default(), marker: None, samples: vkengine::passes::SAMPLES.as_raw(), scarred: None, panes: Vec::new(), shattered: None, chips: Vec::new(), panel: Vec::new(), scope: None, no_far: false, clouds: String::new(), clock: 0.0, under_water: false, lamps: Vec::new(), outfit: None, skin: "skin_light_man".into(), glass: None };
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
            "--far" => args.no_far = value == "off",
            "--clouds" => args.clouds = value.clone(),
            "--clock" => args.clock = value.parse()?,
            "--water" => args.under_water = value == "under",
            "--time" => args.time = value.parse()?,
            "--glass" => args.glass = Some(value.parse()?),
            "--outfit" => args.outfit = Some(u32::from_str_radix(value.trim_start_matches("0x"), 16)?),
            "--skin" => args.skin = value.clone(),
            "--lamp" => {
                let parts: Vec<&str> = value.split(',').collect();
                let (ahead, up, beam) = match parts[..] {
                    [ahead, up] => (ahead, up, false),
                    [ahead, up, "beam"] => (ahead, up, true),
                    _ => bail!("--lamp takes ahead,up or ahead,up,beam"),
                };
                args.lamps.push((ahead.parse()?, up.parse()?, beam));
            }
            "--model" => args.models.push(value),
            "--blast" => {
                let mut parts = value.split(':');
                let (Some(radius), Some(seconds)) = (parts.next(), parts.next()) else { bail!("--blast takes radius:seconds or radius:seconds:name") };
                let name = parts.next().unwrap_or("shell");
                let profile = looks::blasts::BLASTS.iter().find(|blast| blast.name == name).with_context(|| format!("no blast is called {name}"))?;
                args.blast = Some((radius.parse()?, seconds.parse()?, *profile));
            }
            "--tracer" => {
                let (name, speed) = value.split_once(':').unwrap_or((value.as_str(), "280"));
                let hot = looks::tracers::TRACERS.iter().find(|tracer| tracer.name == name).and_then(|tracer| tracer.hot());
                args.tracer = Some((hot.with_context(|| format!("--tracer takes a tracer with a streak (bullet, cannon, shell, rocket, bolt, torpedo or flare), not {name}"))?, speed.parse()?));
            }
            "--skid" => {
                let (colour, seconds) = value.split_once(':').context("--skid takes colour:seconds")?;
                args.skid = Some((u32::from_str_radix(colour.trim_start_matches("0x"), 16)?, seconds.parse()?));
            }
            "--strike" => {
                let (at, radius) = value.split_once(':').context("--strike takes x,y,z:radius")?;
                let at: Vec<f64> = at.split(',').map(str::parse).collect::<Result<_, _>>()?;
                let [x, y, z] = at[..] else { bail!("--strike takes x,y,z:radius") };
                let (radius, seconds) = radius.split_once(':').map_or((radius, None), |(radius, seconds)| (radius, Some(seconds)));
                args.strikes.push([x, y, z, radius.parse()?]);
                args.struck = seconds.map(str::parse).transpose()?;
            }
            "--pane" => {
                let (at, seconds) = value.split_once(':').map_or((value.as_str(), None), |(at, seconds)| (at, Some(seconds)));
                if at == "ahead" {
                    args.panes.push(None);
                } else {
                    let at: Vec<f64> = at.split(',').map(str::parse).collect::<Result<_, _>>()?;
                    let [x, y, z] = at[..] else { bail!("--pane takes x,y,z or ahead, then :seconds if wanted") };
                    args.panes.push(Some([x, y, z]));
                }
                args.shattered = seconds.map(str::parse).transpose()?;
            }
            "--chip" => {
                let (at, damage) = pair(':')?;
                let at: Vec<f64> = at.split(',').map(str::parse).collect::<Result<_, _>>()?;
                let [x, y, z] = at[..] else { bail!("--chip takes x,y,z:damage") };
                args.chips.push([x, y, z, damage.parse()?]);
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
            "--marker" => {
                // The mark of a shot that landed, where a gun this far right of and above the look points.
                let (right, up) = pair(',')?;
                args.overlay.marker = 1.0;
                args.marker = Some([right.parse()?, up.parse()?]);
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
            "--fell" => {
                let numbers: Vec<f64> = value.split([',', ':']).map(str::parse).collect::<Result<_, _>>()?;
                args.fell = match numbers[..] {
                    [x, z, yaw] => Some(([x, z], yaw as f32, None)),
                    [x, z, yaw, seconds] => Some(([x, z], yaw as f32, Some(seconds as f32))),
                    _ => bail!("--fell takes x,z:yaw or x,z:yaw:seconds"),
                };
            }
            "--crater" => {
                let numbers: Vec<f64> = value.split([',', ':']).map(str::parse).collect::<Result<_, _>>()?;
                let (bowl, print) = match numbers[..] {
                    [x, z, radius, depth] => ([x, z, radius, depth], None),
                    [x, z, radius, depth, yaw] => ([x, z, radius, depth], Some(shared::quant::to_mrad(yaw.to_radians() as f32))),
                    _ => bail!("--crater takes x,z:radius:depth or x,z:radius:depth:yaw"),
                };
                args.craters.push((bowl, print));
            }
            "--scarred" => args.scarred = Some(value.parse()?),
            "--panel" => args.panel = vkengine::hud::read_lines(&std::fs::read(&value).with_context(|| format!("no panel at {value}"))?),
            "--scope" => args.scope = Some(value.parse()?),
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
    let mut args = args()?;
    let manifest = Manifest::decode(&std::fs::read(args.world.join("world.msgpack")).with_context(|| format!("no world in {}", args.world.display()))?)?;
    let grid = Grid::of(&manifest);
    let [x, z] = args.at.unwrap_or_else(|| manifest.spawns.first().map_or([0.0, 0.0], |s| [f64::from(s[0]) / 100.0, f64::from(s[1]) / 100.0]));
    let files = args.world.clone();
    let y = ground_height(&manifest, &move |path| Ok(std::fs::read(files.join(path))?), x, z)? + args.up;

    let validate = std::env::var("VK_VALIDATE").map_or(true, |v| v != "0");
    let gpu = Gpu::desktop(validate)?;
    let config = Config { tile_size: grid.size as f32, ground_side: grid.ground_side(), vertices: 8 << 20, indices: 24 << 20, foveated: false, samples: vk::SampleCountFlags::from_raw(args.samples), subsampled: false };
    let mut engine = unsafe { Engine::new(gpu, config)? };
    engine.hidden[vkengine::engine::NO_FAR] = args.no_far;
    engine.hidden[vkengine::engine::NO_CLOUDS] = args.clouds == "off";
    engine.hidden[vkengine::engine::NO_CLOUD_SHADE] = args.clouds == "plain";
    let world = args.world.clone();
    let mut streamer = Streamer::new(&manifest, Box::new(move |path| Ok(std::fs::read(world.join(path))?)));

    for (crater, print) in &args.craters {
        let [x, z, radius, depth] = crater.map(|metres| (metres * 100.0).round() as i32);
        streamer.crater(Bowl { x, z, radius, depth, print: *print });
    }
    // Each strike takes out of the buildings of its tile the cells a blast there breaks, as the server
    // would: long ago now, or once the tiles are in, so what it breaks is seen thrown.
    // Each building to break once the tiles are in: its tile and index, the cells blasted and fallen, and where it burst.
    type Strike = (u16, u16, u32, Vec<u32>, Vec<u32>, [f64; 3]);
    let mut pending: Vec<Strike> = Vec::new();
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
                let fell: Vec<u32> = cut.fell.clone();
                let blasted: Vec<u32> = cut.blasted.clone();
                println!("the strike took {} cells out of building {index}, {} of them falling", cells.len(), fell.len());
                match args.struck {
                    None => streamer.carve(col, row, index as u32, &blasted, &fell, None),
                    Some(_) => pending.push((col, row, index as u32, blasted, fell, [sx, sy, sz])),
                }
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
    // A gun's way, clockwise from north like the look and then up.
    if let Some([right, up]) = args.marker {
        let (turn, climb) = ((args.yaw + right).to_radians(), (args.pitch + up).to_radians());
        args.overlay.aim = Some([turn.sin() * climb.cos(), climb.sin(), -turn.cos() * climb.cos()]);
    }
    // A scope: its lens `LENS` across, held `HELD` before the eyes, shows what lies straight ahead of
    // them as large as the lens's own share of the view times its magnification. Its camera is a
    // little ahead of the lens, as a scope's far end is.
    const LENS: f32 = 0.12;
    const HELD: f32 = 0.4;
    let scope = args.scope.map(|zoom| {
        let half = ((LENS * 0.5 / HELD).atan() / zoom).tan();
        let scope = Scope { eye: Eye { position: vkengine::maths::rotate(orientation, [0.0, 0.0, -HELD - 0.3]), orientation, left: -half, right: half, up: half, down: -half }, zoom };
        let mut sheet = vkengine::hud::Sheet::default();
        let ink = [0.0, 0.0, 0.0, 0.95];
        sheet.lens([0.0, 0.0], LENS, [1.0; 4]);
        sheet.line([-LENS * 0.5, 0.0], [LENS * 0.5, 0.0], 0.0006, ink);
        sheet.line([0.0, -LENS * 0.5], [0.0, LENS * 0.5], 0.0006, ink);
        sheet.ring([0.0, 0.0], LENS + 0.012, 0.008, [0.01, 0.01, 0.01, 1.0]);
        (scope, sheet.lines)
    });
    if let Some((_, lines)) = &scope {
        args.panel = lines.clone();
    }
    let scene = Scene { origin: [x, y, z], eyes: [eye(-1.0), eye(1.0)], light: Light::at(args.time, grid.season()), waves: 0.0, overlay: args.overlay, under_water: args.under_water, clock: args.clock, scope: scope.as_ref().map(|(scope, _)| *scope) };

    // The models, in a row across the view 8 m ahead, each on the ground where it stands.
    let ahead = vkengine::maths::rotate(qy, [0.0, 0.0, -1.0]);
    let across = vkengine::maths::rotate(qy, [1.0, 0.0, 0.0]);
    let (mut bodies, mut figures, mut joints) = (Vec::new(), Vec::new(), Vec::new());
    let mut pictured = false;
    let mut scars = Vec::new();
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
            // A vehicle painted by a picture (the gunship) has it in the layers after the people's.
            let pictures = model.pictures()?;
            let model = if pictures.is_empty() {
                model
            } else {
                engine.put_pictures(vkengine::engine::PEOPLE_PICTURES, &pictures)?;
                model.painted_from(vkengine::engine::PEOPLE_PICTURES as u16)
            };
            let named = |name: &str| node.is_none_or(|node| node == name);
            let mesh = match args.glass {
                Some(_) => model.shape_of(named, |material| material != vkengine::models::GLASS)?,
                None => model.shape(named)?,
            };
            let shape = engine.add_shape(&mesh)?;
            let mut finish = Finish::painted(Some([0xb3161c, 0x2d4a78, 0xf0c419][at % 3]), Finish::GLOSS);
            if let Some(grime) = args.scarred {
                let first = scars.len() as u32;
                // From the eyes' side, in the model's frame: the way back towards the eyes.
                let toward = vkengine::maths::rotate([0.0, -orientation[1], 0.0, orientation[3]], [-ahead[0], 0.0, -ahead[2]]);
                scars.extend(scarred(&mesh, toward));
                finish.scars = Scars { first, count: scars.len() as u32 - first, grime };
            }
            bodies.push(Body { shape, position: [bx, ground, bz], orientation, scale: 1.0, glow: 0.0, finish });
            if let Some(clear) = args.glass
                && let Ok(panes) = model.shape_of(named, |material| material == vkengine::models::GLASS)
            {
                bodies.push(Body { shape: engine.add_shape(&panes)?, position: [bx, ground, bz], orientation, scale: 1.0, glow: 0.0, finish: Finish::PLAIN.seen_through(clear) });
            }
            continue;
        };
        let mut parts = [None; 2];
        for (part, node) in parts.iter_mut().zip(node.context("a posed model names its nodes")?.split('+')) {
            *part = Some(engine.add_figure(&model.figure(|name| name == node)?)?);
        }
        // The pictures the people are painted from, once.
        let pictures = model.pictures()?;
        if !pictures.is_empty() && !pictured {
            engine.put_pictures(0, &pictures)?;
            pictured = true;
        }
        let skin = model.picture_of(&args.skin).unwrap_or(0);
        if let Some(file) = clip.strip_prefix('=') {
            // Joints worked out elsewhere, for a figure whose origin is on the ground under the eyes.
            let bytes = std::fs::read(file).with_context(|| format!("no joints at {file}"))?;
            figures.push(Figure { parts, position: [x, y - args.up, z], orientation: [0.0, 0.0, 0.0, 1.0], pose: joints.len() as u32, outfit: args.outfit.map(|c| [16, 8, 0].map(|shift| (((c >> shift) & 0xff) as f32 / 255.0).powf(2.2))), skin });
            joints.extend(bytes.chunks_exact(48).map(|joint| std::array::from_fn(|k| f32::from_le_bytes([joint[k * 4], joint[k * 4 + 1], joint[k * 4 + 2], joint[k * 4 + 3]]))));
            continue;
        }
        let (clip, seconds) = clip.split_once(':').map_or((clip, "0"), |(clip, seconds)| (clip, seconds));
        let rig = model.rig()?;
        let mut mix = Mix::default();
        mix.add(rig.clip(clip).with_context(|| format!("no clip {clip} in {path}"))?, seconds.parse()?, 1.0);
        figures.push(Figure { parts, position: [bx, ground, bz], orientation, pose: joints.len() as u32, outfit: args.outfit.map(|c| [16, 8, 0].map(|shift| (((c >> shift) & 0xff) as f32 / 255.0).powf(2.2))), skin });
        rig.skin(&mix.pose(&rig), &mut joints);
    }
    // The panel 0.4 m ahead of the eyes and 0.1 m under them, its face to them and leant back as a
    // wrist held up to be read is.
    // A scope's lens is held straight before them instead, square to their look.
    let lean = if scope.is_some() { 0.0 } else { 0.35_f32 };
    let held = shared::quat::times(orientation, [(-lean * 0.5).sin(), 0.0, 0.0, (-lean * 0.5).cos()]);
    let hung = vkengine::maths::rotate(orientation, if scope.is_some() { [0.0, 0.0, -HELD] } else { [0.0, -0.1, -0.4] });
    let panels = [vkengine::hud::Panel { position: [x + f64::from(hung[0]), y + f64::from(hung[1]), z + f64::from(hung[2])], orientation: held, fade: 1.0, lines: &args.panel }];
    // The lamps, a headlight's as the browser's (`entities/presenters/headlights.ts`): warm white,
    // 40 m, dipped a little below the look's level.
    let mut lamps = Vec::new();
    for &(out, up, beam) in &args.lamps {
        let (lx, lz) = (x + f64::from(ahead[0] * out), z + f64::from(ahead[2] * out));
        let files = args.world.clone();
        let ground = ground_height(&manifest, &move |path| Ok(std::fs::read(files.join(path))?), lx, lz)?;
        let lamp = vkengine::lamps::Lamp::browser([lx, ground + f64::from(up), lz], 0xfff1d6, 5.0, if beam { 40.0 } else { 20.0 });
        let dip = 0.08_f32;
        let way = [ahead[0], -dip, ahead[2]].map(|c| c / (1.0 + dip * dip).sqrt());
        lamps.push(if beam { lamp.along(vkengine::lamps::Beam { way, angle: 0.5, soft: 0.5 }) } else { lamp });
    }
    let moving = Moving { bodies: &bodies, figures: &figures, joints: &joints, scars: &scars, panels: if args.panel.is_empty() { &[] } else { &panels }, lamps: &lamps };
    // A panel with the map on it reads the world's map tiles round the point the map shows.
    let mut map = args.panel.iter().find_map(|line| if let vkengine::hud::Fill::Map { centre, .. } = line.fill { Some(centre) } else { None }).map(|centre| Ok::<_, anyhow::Error>((vkengine::map::Map::open(&args.world)?, centre))).transpose()?;
    if let Some((radius, seconds, profile)) = args.blast {
        use vkengine::effects;
        let on = |far: f32, side: f32| -> Result<[f64; 3]> {
            let (bx, bz) = (x + f64::from(ahead[0] * far + across[0] * side), z + f64::from(ahead[2] * far + across[2] * side));
            let files = args.world.clone();
            Ok([bx, ground_height(&manifest, &move |path| Ok(std::fs::read(files.join(path))?), bx, bz)?, bz])
        };
        engine.particles.wind = [1.2, 0.0, 0.0];
        effects::blast(&mut engine.particles, on(14.0, 0.0)?, radius, &profile, effects::Under::EARTH, [ahead[0] * 0.5, ahead[2] * 0.5]);
        effects::muzzle(&mut engine.particles, [x + f64::from(ahead[0] * 2.0 - across[0] * 0.6), y - 0.3, z + f64::from(ahead[2] * 2.0 - across[2] * 0.6)], ahead, &looks::muzzles::RIFLE);
        effects::strike(&mut engine.particles, on(5.0, 1.0)?);
        engine.particles.advance(seconds);
    }

    // Two tyres' marks curving away ahead, and the smoke off them where they end.
    if let Some((colour, seconds)) = args.skid {
        let files = args.world.clone();
        let read = move |path: &str| Ok(std::fs::read(files.join(path))?);
        for step in 0..60 {
            let far = 4.0 + step as f32 * 0.4;
            let bend = (far - 4.0).powi(2) * 0.02;
            for (wheel, side) in [-0.8_f32, 0.8].into_iter().enumerate() {
                let (mx, mz) = (x + f64::from(ahead[0] * far + across[0] * (side + bend)), z + f64::from(ahead[2] * far + across[2] * (side + bend)));
                let at = [mx, ground_height(&manifest, &read, mx, mz)?, mz];
                engine.ruts.mark((1, wheel as u8), at, across, 0.26, colour, 0.6);
                if step > 50 {
                    vkengine::effects::tyre_cloud(&mut engine.particles, at, [ahead[0] * 8.0, 0.0, ahead[2] * 8.0], 0xe4e4e4, 0.45, [0.5, 3.2], 2.2);
                }
            }
        }
        engine.ruts.advance(seconds);
        engine.particles.advance(seconds.min(1.0));
    }

    // The tree felled: the nearest to where it was asked for. One that already lies is felled now;
    // one that falls once its tile is drawn, so it is seen to.
    let mut felling = None;
    if let Some(([fx, fz], yaw, seconds)) = args.fell {
        let (col, row) = (((fx + grid.half) / grid.size).floor() as u16, ((fz + grid.half) / grid.size).floor() as u16);
        let tile = manifest.tiles.iter().find(|tile| (tile.col, tile.row) == (col, row)).context("no tile where the tree is")?;
        let tile = Tile::decode(&std::fs::read(args.world.join(tile.path()))?)?;
        let far = |tree: &shared::world::Tree| (f64::from(tree.x) / 100.0 - fx).hypot(f64::from(tree.z) / 100.0 - fz);
        let (index, tree) = tile.trees.iter().enumerate().filter(|(_, tree)| !matches!(tree.kind, shared::world::TREE_ROCK_BOULDER | shared::world::TREE_ROCK_SLAB)).min_by(|a, b| far(a.1).total_cmp(&far(b.1))).context("no tree in that tile")?;
        println!("felling tree {index} of tile {col},{row}, {:.1} m off and {:.1} m tall", far(tree), f64::from(tree.height) / 100.0);
        let fell = (col, row, index as u32, yaw.to_radians());
        match seconds {
            None => streamer.fell(fell.0, fell.1, fell.2, shared::consts::GROWN_LOG, fell.3, 0.0, false),
            Some(seconds) => felling = Some((fell, seconds, false)),
        }
    }

    // Frames until every tile wanted here is in, then a few more for the timings.
    let began = Instant::now();
    let (mut frames, mut settled_at, mut times) = (0u32, None, Vec::new());
    let mut broke = false;
    let mut panes = args.panes.clone();
    let mut chips = args.chips.clone();
    while settled_at.is_none_or(|at| frames < at + 30) {
        if let Some((map, [mx, mz])) = &mut map {
            map.follow(&mut engine, f64::from(*mx), f64::from(*mz))?;
        }
        if streamer.update(&mut engine, x, z)? && settled_at.is_none() {
            settled_at = Some(frames);
            println!("{} tiles in after {:.1} s", streamer.drawn(), began.elapsed().as_secs_f32());
        }
        // Strikes happening now break the walls once their tiles are in, and are pictured that long after.
        if !pending.is_empty() && settled_at.is_some() {
            for (col, row, index, blasted, fell, point) in pending.drain(..) {
                streamer.carve(col, row, index, &blasted, &fell, Some(point));
            }
            settled_at = None;
        } else if let Some(seconds) = args.struck.filter(|_| pending.is_empty() && settled_at.is_some() && !broke) {
            broke = true;
            let mut landed = 0;
            for _ in 0..(seconds * 90.0).round() as u32 {
                landed += streamer.advance(&mut engine, 1.0 / 90.0, [x, y, z], NO_LOOKUPS)?.landed.len();
            }
            println!("{landed} pieces landed in {seconds} s");
            engine.particles.advance(seconds);
        }
        // Panes break once their tiles are in, struck from the eyes, and are pictured that long after.
        if !panes.is_empty() && settled_at.is_some() {
            let ahead = vkengine::maths::rotate(orientation, [0.0, 0.0, -1.0]);
            for at in panes.drain(..) {
                // Straight ahead: the first window a round from the eyes would meet within 80 m.
                let found = match at {
                    Some(at) => streamer.pane_near(at, 30.0),
                    None => (0..320).find_map(|step| streamer.pane_near(std::array::from_fn(|k| [x, y, z][k] + f64::from(ahead[k]) * f64::from(step) * 0.25), 0.4)),
                };
                let Some(pane) = found else {
                    println!("no window there: {at:?}");
                    continue;
                };
                let struck = streamer.glass_struck(&mut engine, pane, Some([x, y, z]), |at| at[1] - 3.0)?;
                println!("the round at {pane:.2?} went through a window: {struck}");
            }
            if let Some(seconds) = args.shattered {
                let heard = streamer.advance(&mut engine, seconds, [x, y, z], NO_LOOKUPS)?;
                println!("heard glass: {:?}", heard.glass);
            }
            settled_at = None;
        }
        // One's own rounds chip the walls they end on once the tiles are in.
        if !chips.is_empty() && settled_at.is_some() {
            for [cx, cy, cz, damage] in chips.drain(..) {
                streamer.chipped([cx, cy, cz], damage);
            }
            settled_at = None;
        }
        // A tree to fall starts down once its tile is in, and is pictured that long after.
        if let Some(((col, row, index, heading), seconds, felled)) = &mut felling
            && settled_at.is_some()
        {
            if !*felled {
                streamer.fell(*col, *row, *index, shared::consts::GROWN_LOG, *heading, 0.3, true);
                *felled = true;
                settled_at = None;
            } else if streamer.falling() > 0 {
                for noise in streamer.advance(&mut engine, *seconds, [x, y, z], NO_LOOKUPS)?.trees {
                    println!("heard: {:?} of a {:.0} m tree", noise.phase, noise.size);
                }
                engine.particles.advance(0.3);
                felling = None;
            }
        }
        unsafe {
            if let Some(time) = engine.begin()?
                && settled_at.is_some()
            {
                times.push(time);
            }
            // The pieces of buildings broken are bodies too, where they are now.
            let mut all = moving.bodies.to_vec();
            streamer.bodies(&mut all);
            // A frame's streaks are drawn once, so each frame is given them again.
            if let Some((hot, speed)) = args.tracer {
                let at = |far: f32, side: f32, up: f32| -> [f64; 3] { [x + f64::from(ahead[0] * far + across[0] * side), y + f64::from(up), z + f64::from(ahead[2] * far + across[2] * side)] };
                for (far, up) in [(8.0, -0.4), (30.0, 0.5), (120.0, 3.0)] {
                    engine.streaks.behind(at(far, far * 0.25, up), across, speed, 1000.0, hot);
                }
                engine.streaks.behind(at(40.0, 3.0, 1.5), [ahead[0], 0.05, ahead[2]], speed, 1000.0, hot);
                engine.streaks.behind(at(12.0, -1.5, 0.3), [-ahead[0], 0.0, -ahead[2]], speed, 1000.0, hot);
                // One's own shot, from a gun low on the right going away, seen nearly along itself.
                engine.streaks.behind(at(45.0, 0.9, -0.2), [ahead[0], 0.01, ahead[2]], speed, 1000.0, hot);
            }
            engine.record(&target, 0, &scene, &Moving { bodies: &all, ..moving })?;
            engine.submit()?;
        }
        frames += 1;
    }
    unsafe { engine.gpu.device.device_wait_idle()? };
    times.sort_by(|a, b| a.whole().total_cmp(&b.whole()));
    let (vertices, indices) = engine.arena_used();
    let stats = engine.stats;
    if let Some(median) = times.get(times.len() / 2) {
        println!("this GPU: shadow map {:.2} ms, scope {:.2} ms, eyes {:.2} ms", median.shadow, median.scope, median.eyes);
    }
    println!(
        "{} meshes drawn ({} triangles: ground {}, buildings {}, draped {}, water {}, trees {}), {} particles, {} in the shadow map ({} triangles), {} triangles through the scope; the arena holds {:.1} MB of vertices and {:.1} MB of indices",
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
        stats.scoped,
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

/// Marks of each kind on the side of `mesh` that faces along `toward` (the model's frame, level): rays
/// from out there back across it at heights and places spread over it, each mark where one meets it.
fn scarred(mesh: &vkengine::engine::MeshData, toward: [f32; 3]) -> Vec<Scar> {
    use vkengine::engine::{SCAR_BLOOD, SCAR_DENT, SCAR_GOUGE, SCAR_HOLE, SCAR_HOT, SCAR_SOOT};
    let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
    for v in &mesh.vertices {
        for k in 0..3 {
            low[k] = low[k].min(v.position[k]);
            high[k] = high[k].max(v.position[k]);
        }
    }
    let middle: [f32; 3] = std::array::from_fn(|k| (low[k] + high[k]) * 0.5);
    let side = [-toward[2], 0.0, toward[0]];
    let (wide, tall) = ((high[0] - low[0]).max(high[2] - low[2]) * 0.5, high[1] - low[1]);
    // Across the side and up it as shares, the look, its reach and depth, metres, and its age, seconds.
    let marks: [(f32, f32, u32, f32, f32, f32); 7] = [
        (-0.5, 0.45, SCAR_DENT | SCAR_HOLE | SCAR_SOOT | SCAR_HOT, 0.36, 0.14, 1.0),
        (0.0, 0.5, SCAR_DENT | SCAR_SOOT | SCAR_HOT, 0.34, 0.16, 30.0),
        (0.45, 0.3, SCAR_GOUGE | SCAR_SOOT | SCAR_HOT, 0.22, 0.02, 30.0),
        (0.3, 0.6, SCAR_DENT | SCAR_HOLE | SCAR_SOOT | SCAR_HOT, 0.12, 0.05, 30.0),
        (0.15, 0.35, SCAR_GOUGE | SCAR_DENT, 0.05, 0.004, 30.0),
        (0.2, 0.42, SCAR_GOUGE | SCAR_DENT, 0.05, 0.004, 30.0),
        (-0.15, 0.7, SCAR_BLOOD, 0.2, 0.0, 30.0),
    ];
    let mut out = Vec::new();
    for (k, (across, up, style, reach, depth, age)) in marks.into_iter().enumerate() {
        let target = [middle[0] + side[0] * across * wide, low[1] + up * tall, middle[2] + side[2] * across * wide];
        let from: [f32; 3] = std::array::from_fn(|i| target[i] + toward[i] * 10.0);
        let way = toward.map(|c| -c);
        let mut nearest = f32::MAX;
        for t in mesh.indices.chunks_exact(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| mesh.vertices[i as usize].position);
            let (e1, e2) = (sub(b, a), sub(c, a));
            let p = cross(way, e2);
            let det = dot(e1, p);
            if det.abs() < 1e-9 {
                continue;
            }
            let s = sub(from, a);
            let (u, q) = (dot(s, p) / det, cross(s, e1));
            let v = dot(way, q) / det;
            let hit = dot(e2, q) / det;
            if (0.0..=1.0).contains(&u) && v >= 0.0 && u + v <= 1.0 && hit > 0.0 {
                nearest = nearest.min(hit);
            }
        }
        if nearest < f32::MAX {
            // A glance goes along the side; the rest went in.
            let along = if style & SCAR_GOUGE != 0 { std::array::from_fn(|i| way[i] * 0.4 + side[i] * 0.9) } else { way };
            out.push(Scar { at: std::array::from_fn(|i| from[i] + way[i] * nearest), reach, way: along, seed: k as f32 * 0.137, style: style as f32, age, depth, unused: 0.0 });
        }
    }
    out
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|k| a[k] - b[k])
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
