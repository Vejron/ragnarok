//! The clouds, as the browser draws them (`engine/src/passes/sky.ts` and `materials/sky.wgsl.ts`): a
//! layer of cumulus 1800 m up and thin cirrus far above it, the same for every player at the same
//! moment of the server's clock.
//!
//! The cloud map is noise made once here. From it the GPU works out the cloud field, the clouds as
//! they are this moment over one tile: how far each point is in from a cloud's edge. A ray is traced
//! through the layer by that distance. The browser traces one for every pixel of sky; the headset
//! cannot afford that, so the rays are traced into a panorama of the whole sky, a strip of it a
//! frame, and the eyes' sky reads the panorama once a pixel. The clouds are so far off that both eyes
//! see the same picture of them, and they move so slowly that a picture a fifth of a second old is
//! the same picture. All of this is compute work before the frame's passes (`Engine::record`), and
//! its shaders are in `world.wgsl`.
//!
//! The weather is left out on the headset, so the cover never changes: `COVER`, a fair day's.

use crate::gpu::{Buffer, Gpu, Image, made};
use anyhow::Result;
use ash::vk;
use shared::wind::{HEADING, LOOP_SECONDS, VEER};
use std::sync::OnceLock;

/// How much of the sky the clouds cover, 0 to 1: the fair weather the headset's wind and birds are
/// already made for (`quest::ambience`).
pub const COVER: f32 = 0.4;
/// Texels a side of the cloud map's top level.
pub const MAP_SIZE: u32 = 256;
/// Texels a side of the cloud field.
pub const FIELD_SIZE: u32 = 512;
/// Texels a side of the panorama: the upper half of the sky folded into a square, about twelve texels
/// a degree.
pub const PANORAMA_SIZE: u32 = 1024;
/// Rows of the panorama drawn each frame. All of it is drawn again every `PANORAMA_SIZE / STRIP`
/// frames.
pub const STRIP: u32 = 64;
/// Frames in a round of the clouds' work: the panorama's strips, and in the round's first four
/// frames the four steps that work the field out again.
pub const ROUND: u64 = (PANORAMA_SIZE / STRIP) as u64;
/// Seconds over which the clouds' shapes come round to where they began (`CLOUD_CYCLE` in the browser).
pub const CYCLE: f64 = 3600.0;
/// How fast the wind aloft carries the cumulus and the cirrus, m/s (`CLOUD_SPEED` and `CIRRUS_SPEED`
/// in the browser's `daynight.ts`).
const SPEED: f64 = 9.0;
const CIRRUS_SPEED: f64 = 20.0;
/// How far the wind aloft turns from the wind on the ground, radians, from +X towards +Z.
const ALOFT: f64 = 0.25;
/// A whole number of the cumulus's and the cirrus's tiles (6 km and 12 km), metres, past which the
/// offsets wrap unseen.
const REPEAT: f64 = 60000.0;

/// The SPIR-V of the clouds' compute shader `$name` in `world.wgsl`, and its name.
macro_rules! shader {
    ($name:literal) => {
        (include_bytes!(concat!(env!("OUT_DIR"), "/world-", $name, ".spv")).as_slice(), concat!($name, "\0"))
    };
}

/// The steps that work the cloud field out, in the order they are taken, and the panorama's last.
const SHADERS: [(&[u8], &str); 5] = [shader!("cloud_density_cs"), shader!("cloud_across_cs"), shader!("cloud_smooth_cs"), shader!("cloud_shape_cs"), shader!("cloud_view_cs")];
/// Which of `SHADERS` makes the field's top level, after which its smaller levels are made, and which
/// draws the panorama.
const SHAPE: usize = 3;
const VIEW: usize = 4;

/// What the clouds are worked out with on the GPU: the cloud map, the field and the panorama, and
/// the compute pipelines that make the last two.
pub(crate) struct Gear {
    map: Image,
    /// The cover's density over the tile, the same smoothed along x, and smoothed both ways.
    density: Image,
    across: Image,
    smooth: Image,
    /// The cloud field with its mip chain, and a view of its top level alone, to write.
    pub field: Image,
    field_top: vk::ImageView,
    /// The clouds all round the sky.
    pub panorama: Image,
    /// Reads the cloud map and the field, which repeat.
    pub sampler: vk::Sampler,
    set_layout: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    set: vk::DescriptorSet,
    pipelines: [vk::Pipeline; SHADERS.len()],
    /// Whether the field and the whole panorama have been made, after which a frame makes a part.
    made: bool,
}

impl Gear {
    /// Makes it, with its set of descriptors from `pool`, and the cloud map's texels in a staging
    /// buffer to be copied into `map_image`. `frame_layout` is the layout of the frame's own set,
    /// which the compute shaders read the frame's numbers and the baked sky from.
    ///
    /// # Safety
    ///
    /// The device must be valid.
    pub unsafe fn new(gpu: &Gpu, frame_layout: vk::DescriptorSetLayout, pool: vk::DescriptorPool) -> Result<(Self, Buffer)> {
        unsafe {
            let d = &gpu.device;
            let image = |side: u32, format: vk::Format, levels: u32, usage: vk::ImageUsageFlags| {
                gpu.image(
                    &vk::ImageCreateInfo::default()
                        .image_type(vk::ImageType::TYPE_2D)
                        .format(format)
                        .extent(vk::Extent3D { width: side, height: side, depth: 1 })
                        .mip_levels(levels)
                        .array_layers(1)
                        .samples(vk::SampleCountFlags::TYPE_1)
                        .usage(usage),
                    false,
                    vk::ImageViewType::TYPE_2D,
                    vk::ImageAspectFlags::COLOR,
                )
            };
            let levels = |side: u32| crate::engine::mip_sizes(side).len() as u32;
            let map = image(MAP_SIZE, vk::Format::R8G8B8A8_UNORM, levels(MAP_SIZE), vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST)?;
            let texels = self::map();
            let staging = gpu.buffer(texels.len() as u64, vk::BufferUsageFlags::TRANSFER_SRC)?;
            std::ptr::copy_nonoverlapping(texels.as_ptr(), staging.mapped, texels.len());
            let density = image(FIELD_SIZE, vk::Format::R32_SFLOAT, 1, vk::ImageUsageFlags::STORAGE)?;
            let across = image(FIELD_SIZE, vk::Format::R32_SFLOAT, 1, vk::ImageUsageFlags::STORAGE)?;
            let smooth = image(FIELD_SIZE, vk::Format::R32_SFLOAT, 1, vk::ImageUsageFlags::STORAGE)?;
            let field = image(FIELD_SIZE, vk::Format::R16G16B16A16_SFLOAT, levels(FIELD_SIZE), vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::TRANSFER_SRC | vk::ImageUsageFlags::TRANSFER_DST)?;
            let top = vk::ImageSubresourceRange { aspect_mask: vk::ImageAspectFlags::COLOR, base_mip_level: 0, level_count: 1, base_array_layer: 0, layer_count: 1 };
            let field_top = d.create_image_view(&vk::ImageViewCreateInfo::default().image(field.image).view_type(vk::ImageViewType::TYPE_2D).format(vk::Format::R16G16B16A16_SFLOAT).subresource_range(top), None)?;
            let panorama = image(PANORAMA_SIZE, vk::Format::R16G16B16A16_SFLOAT, 1, vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::STORAGE)?;
            let sampler = d.create_sampler(
                &vk::SamplerCreateInfo::default()
                    .mag_filter(vk::Filter::LINEAR)
                    .min_filter(vk::Filter::LINEAR)
                    .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
                    .address_mode_u(vk::SamplerAddressMode::REPEAT)
                    .address_mode_v(vk::SamplerAddressMode::REPEAT)
                    .address_mode_w(vk::SamplerAddressMode::REPEAT)
                    .max_lod(vk::LOD_CLAMP_NONE),
                None,
            )?;

            let binding = |binding: u32, ty: vk::DescriptorType| vk::DescriptorSetLayoutBinding::default().binding(binding).descriptor_type(ty).descriptor_count(1).stage_flags(vk::ShaderStageFlags::COMPUTE);
            let bindings: Vec<_> = std::iter::once(binding(0, vk::DescriptorType::SAMPLED_IMAGE)).chain((1..=5).map(|at| binding(at, vk::DescriptorType::STORAGE_IMAGE))).collect();
            let set_layout = d.create_descriptor_set_layout(&vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings), None)?;
            let layout = d.create_pipeline_layout(&vk::PipelineLayoutCreateInfo::default().set_layouts(&[frame_layout, set_layout]), None)?;
            let set = d.allocate_descriptor_sets(&vk::DescriptorSetAllocateInfo::default().descriptor_pool(pool).set_layouts(&[set_layout]))?[0];
            let shown = |view: vk::ImageView, layout: vk::ImageLayout| [vk::DescriptorImageInfo { sampler: vk::Sampler::null(), image_view: view, image_layout: layout }];
            let views = [shown(map.view, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL), shown(density.view, vk::ImageLayout::GENERAL), shown(across.view, vk::ImageLayout::GENERAL), shown(smooth.view, vk::ImageLayout::GENERAL), shown(field_top, vk::ImageLayout::GENERAL), shown(panorama.view, vk::ImageLayout::GENERAL)];
            let writes: Vec<_> = views
                .iter()
                .enumerate()
                .map(|(at, view)| vk::WriteDescriptorSet::default().dst_set(set).dst_binding(at as u32).descriptor_type(if at == 0 { vk::DescriptorType::SAMPLED_IMAGE } else { vk::DescriptorType::STORAGE_IMAGE }).image_info(view))
                .collect();
            d.update_descriptor_sets(&writes, &[]);

            let mut pipelines = [vk::Pipeline::null(); SHADERS.len()];
            for (pipeline, (code, name)) in pipelines.iter_mut().zip(SHADERS) {
                let words = ash::util::read_spv(&mut std::io::Cursor::new(code))?;
                let module = d.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&words), None)?;
                let name = std::ffi::CStr::from_bytes_with_nul(name.as_bytes())?;
                let stage = vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::COMPUTE).module(module).name(name);
                let result = d.create_compute_pipelines(vk::PipelineCache::null(), &[vk::ComputePipelineCreateInfo::default().stage(stage).layout(layout)], None);
                d.destroy_shader_module(module, None);
                *pipeline = made(result, "compute pipeline")?;
            }
            Ok((Self { map, density, across, smooth, field, field_top, panorama, sampler, set_layout, layout, set, pipelines, made: false }, staging))
        }
    }

    /// The cloud map's image, for its texels to be copied into.
    pub fn map_image(&self) -> vk::Image {
        self.map.image
    }

    /// The first row of the panorama that frame `frame` draws.
    pub fn first_row(&self, frame: u64) -> u32 {
        if self.made { (frame % ROUND) as u32 * STRIP } else { 0 }
    }

    /// Has the next frame make the field and the whole panorama afresh: after frames that drew no
    /// clouds, what it holds is of another moment.
    pub fn forget(&mut self) {
        self.made = false;
    }

    /// Records the layouts its images start in: the ones only compute work touches stay in one
    /// layout for good, and the field is read between the times it is made.
    ///
    /// # Safety
    ///
    /// `command` must be recording, and this must be the first use of the images.
    pub unsafe fn start(&self, d: &ash::Device, command: vk::CommandBuffer) {
        let whole = vk::ImageSubresourceRange { aspect_mask: vk::ImageAspectFlags::COLOR, base_mip_level: 0, level_count: vk::REMAINING_MIP_LEVELS, base_array_layer: 0, layer_count: 1 };
        let put = |image: vk::Image, layout: vk::ImageLayout| {
            vk::ImageMemoryBarrier::default()
                .image(image)
                .subresource_range(whole)
                .old_layout(vk::ImageLayout::UNDEFINED)
                .new_layout(layout)
                .dst_access_mask(vk::AccessFlags::SHADER_READ | vk::AccessFlags::SHADER_WRITE)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        };
        let barriers = [
            put(self.density.image, vk::ImageLayout::GENERAL),
            put(self.across.image, vk::ImageLayout::GENERAL),
            put(self.smooth.image, vk::ImageLayout::GENERAL),
            put(self.panorama.image, vk::ImageLayout::GENERAL),
            put(self.field.image, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL),
            put(self.map.image, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL),
        ];
        unsafe { d.cmd_pipeline_barrier(command, vk::PipelineStageFlags::TOP_OF_PIPE, vk::PipelineStageFlags::COMPUTE_SHADER | vk::PipelineStageFlags::FRAGMENT_SHADER, vk::DependencyFlags::empty(), &[], &[], &barriers) };
    }

    /// Records frame `frame`'s share of the clouds' work: in the first four frames of a round one
    /// step of the field each, and every frame a strip of the panorama. The first time, all of it.
    /// `frame_set` is the frame's own set of descriptors, whose uniform says which strip
    /// (`first_row`).
    ///
    /// # Safety
    ///
    /// `command` must be recording outside a pass, after `start` and after the cloud map's texels
    /// are copied in.
    pub unsafe fn work(&mut self, d: &ash::Device, command: vk::CommandBuffer, frame_set: vk::DescriptorSet, frame: u64) {
        let shaders = vk::PipelineStageFlags::COMPUTE_SHADER | vk::PipelineStageFlags::FRAGMENT_SHADER;
        let compute = vk::PipelineStageFlags::COMPUTE_SHADER;
        // What one step wrote is there for the next, and for the frame's passes, to read.
        let settle = |from: vk::PipelineStageFlags, to: vk::PipelineStageFlags| {
            let barrier = [vk::MemoryBarrier::default().src_access_mask(vk::AccessFlags::SHADER_READ | vk::AccessFlags::SHADER_WRITE).dst_access_mask(vk::AccessFlags::SHADER_READ | vk::AccessFlags::SHADER_WRITE)];
            unsafe { d.cmd_pipeline_barrier(command, from, to, vk::DependencyFlags::empty(), &barrier, &[], &[]) };
        };
        let run = |which: usize, across: u32, down: u32| unsafe {
            d.cmd_bind_pipeline(command, vk::PipelineBindPoint::COMPUTE, self.pipelines[which]);
            d.cmd_dispatch(command, across.div_ceil(8), down.div_ceil(8), 1);
        };
        let levels = crate::engine::mip_sizes(FIELD_SIZE);
        // One level of the field, or all from `base` on, from one layout to another.
        let moved = |base: u32, count: u32, from: vk::ImageLayout, to: vk::ImageLayout, before: vk::PipelineStageFlags, after: vk::PipelineStageFlags| {
            let access = |layout: vk::ImageLayout| match layout {
                vk::ImageLayout::TRANSFER_DST_OPTIMAL => vk::AccessFlags::TRANSFER_WRITE,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL => vk::AccessFlags::TRANSFER_READ,
                vk::ImageLayout::GENERAL => vk::AccessFlags::SHADER_WRITE,
                _ => vk::AccessFlags::SHADER_READ,
            };
            let barrier = [vk::ImageMemoryBarrier::default()
                .image(self.field.image)
                .subresource_range(vk::ImageSubresourceRange { aspect_mask: vk::ImageAspectFlags::COLOR, base_mip_level: base, level_count: count, base_array_layer: 0, layer_count: 1 })
                .old_layout(from)
                .new_layout(to)
                .src_access_mask(access(from))
                .dst_access_mask(access(to))
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)];
            unsafe { d.cmd_pipeline_barrier(command, before, after, vk::DependencyFlags::empty(), &[], &[], &barrier) };
        };
        let transfer = vk::PipelineStageFlags::TRANSFER;
        let (read, written, source, target) = (vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL, vk::ImageLayout::GENERAL, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, vk::ImageLayout::TRANSFER_DST_OPTIMAL);
        unsafe {
            d.cmd_bind_descriptor_sets(command, vk::PipelineBindPoint::COMPUTE, self.layout, 0, &[frame_set, self.set], &[]);
            let round = (frame % ROUND) as usize;
            let steps = if self.made { round..(round + 1).min(SHAPE + 1) } else { 0..SHAPE + 1 };
            for step in steps {
                if step < SHAPE {
                    settle(compute, compute);
                    run(step, FIELD_SIZE, FIELD_SIZE);
                    settle(compute, compute);
                    continue;
                }
                // The top level from the density, then each level from the one above it, each
                // texel the mean of four.
                moved(0, 1, read, written, shaders, compute);
                run(SHAPE, FIELD_SIZE, FIELD_SIZE);
                moved(0, 1, written, source, compute, transfer);
                for level in 1..levels.len() {
                    moved(level as u32, 1, read, target, shaders, transfer);
                    let side = |level: usize| [vk::Offset3D::default(), vk::Offset3D { x: levels[level] as i32, y: levels[level] as i32, z: 1 }];
                    let layer = |level: usize| vk::ImageSubresourceLayers { aspect_mask: vk::ImageAspectFlags::COLOR, mip_level: level as u32, base_array_layer: 0, layer_count: 1 };
                    let region = vk::ImageBlit { src_subresource: layer(level - 1), src_offsets: side(level - 1), dst_subresource: layer(level), dst_offsets: side(level) };
                    d.cmd_blit_image(command, self.field.image, source, self.field.image, target, &[region], vk::Filter::LINEAR);
                    moved(level as u32, 1, target, source, transfer, transfer);
                }
                moved(0, levels.len() as u32, source, read, transfer, shaders);
            }
            // The panorama is read by the passes of the frame before as this one writes its strip.
            settle(shaders, compute);
            run(VIEW, PANORAMA_SIZE, if self.made { STRIP } else { PANORAMA_SIZE });
            settle(compute, shaders);
        }
        self.made = true;
    }

    /// Frees it. Its set of descriptors goes with the pool it came from.
    ///
    /// # Safety
    ///
    /// The GPU must be idle.
    pub unsafe fn destroy(self, gpu: &Gpu) {
        unsafe {
            let d = &gpu.device;
            for pipeline in self.pipelines {
                d.destroy_pipeline(pipeline, None);
            }
            d.destroy_pipeline_layout(self.layout, None);
            d.destroy_descriptor_set_layout(self.set_layout, None);
            d.destroy_sampler(self.sampler, None);
            d.destroy_image_view(self.field_top, None);
            for image in [self.map, self.density, self.across, self.smooth, self.field, self.panorama] {
                gpu.free_image(image);
            }
        }
    }
}

/// Where the cloud layers stand at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drift {
    /// What is added to a point of the world before the cloud field is read there, metres along x
    /// and z: it runs against the way the wind carries the clouds.
    pub cumulus: [f32; 2],
    /// The same for the cirrus, metres along and across `wind`.
    pub cirrus: [f32; 2],
    /// Which way the wind aloft blows on average, a unit vector along x and z: the cirrus's streaks
    /// lie along it.
    pub wind: [f32; 2],
    /// The clouds' clock, seconds, wrapped over `CYCLE`: their shapes boil by it.
    pub clock: f32,
}

/// How far a wind of 1 m/s aloft has carried the clouds by each whole second of the shared wind's
/// loop, metres along x and z: the wind's veering heading turned by `ALOFT` and summed by Simpson's
/// rule, as the browser's `carried` table is.
fn carried() -> &'static [[f64; 2]] {
    static TABLE: OnceLock<Vec<[f64; 2]>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let along = |t: f64| {
            let heading = f64::from(HEADING) + f64::from(VEER) * (std::f64::consts::TAU * t / f64::from(LOOP_SECONDS)).sin() + ALOFT;
            [heading.cos(), heading.sin()]
        };
        let steps = 8;
        let h = 1.0 / f64::from(steps);
        let mut at = [0.0f64; 2];
        let mut table = vec![at];
        for second in 0..LOOP_SECONDS {
            for step in 0..steps {
                let a = f64::from(second) + f64::from(step) * h;
                let (p, m, q) = (along(a), along(a + h / 2.0), along(a + h));
                for k in 0..2 {
                    at[k] += h / 6.0 * (p[k] + 4.0 * m[k] + q[k]);
                }
            }
            table.push(at);
        }
        table
    })
}

/// Where the cloud layers stand `seconds` into the server's clock (the browser's `cloudDrift` and
/// `cloudTime`).
pub fn drift(seconds: f64) -> Drift {
    let table = carried();
    let span = f64::from(LOOP_SECONDS);
    let loops = (seconds / span).floor();
    let within = seconds - loops * span;
    let second = (within.floor() as usize).min(table.len() - 2);
    let part = within - second as f64;
    let whole = table[table.len() - 1];
    let [x, z]: [f64; 2] = std::array::from_fn(|k| loops * whole[k] + table[second][k] + (table[second + 1][k] - table[second][k]) * part);
    let (sin, cos) = (f64::from(HEADING) + ALOFT).sin_cos();
    // A hair under the repeat rounds up to it as a float, which is the same place as nought.
    let wrap = |v: f64| Some(v.rem_euclid(REPEAT) as f32).filter(|&v| v < REPEAT as f32).unwrap_or(0.0);
    Drift {
        cumulus: [wrap(-x * SPEED), wrap(-z * SPEED)],
        cirrus: [wrap(-(x * cos + z * sin) * CIRRUS_SPEED), wrap(-(z * cos - x * sin) * CIRRUS_SPEED)],
        wind: [cos as f32, sin as f32],
        clock: seconds.rem_euclid(CYCLE) as f32,
    }
}

/// The cloud map: `MAP_SIZE`² texels of four bytes, then each smaller level down to one texel, all of
/// it repeating across the tile. Red is broad, billowing cover, evened out so that a cover of c
/// clouds over a share c of the sky; green finer detail; blue a slow noise that warps the cover, makes
/// and melts clouds and gathers the cirrus in patches; alpha the cirrus's streaks. It is the
/// browser's map (`makeCloudMap`), number for number.
pub fn map() -> Vec<u8> {
    let size = MAP_SIZE as usize;
    let mut broad = fbm(size, 4, 4, 6, 0x5eed);
    let mut channels = [fbm(size, 8, 8, 4, 0xc10d), fbm(size, 2, 2, 3, 0x51e7), fbm(size, 2, 16, 4, 0xc122)];
    equalize(&mut broad);
    channels.iter_mut().for_each(|values| stretch(values));
    let [fine, slow, streaks] = channels;
    let mut channels = [broad, fine, slow, streaks];
    let mut out = Vec::new();
    let mut width = size;
    loop {
        for i in 0..width * width {
            out.extend(channels.iter().map(|values| (f64::from(values[i]) * 255.0 + 0.5).floor() as u8));
        }
        if width == 1 {
            return out;
        }
        channels = channels.map(|values| halve(&values, width));
        width /= 2;
    }
}

/// Repeating fractal value noise over a `size`² grid: `octaves` octaves from `across` cells along x
/// and `down` along y, each twice as fine and half as strong.
fn fbm(size: usize, across: usize, down: usize, octaves: u32, seed: u32) -> Vec<f32> {
    let mut out = vec![0.0f32; size * size];
    let mut amplitude = 1.0f64;
    let smooth = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    for octave in 0..octaves {
        let (px, py) = (across << octave, down << octave);
        let lattice: Vec<f64> = (0..px * py).map(|i| f64::from(hash((i as u32).wrapping_add(seed.wrapping_mul(7919)).wrapping_add(octave.wrapping_mul(104_729))))).collect();
        let (sx, sy) = (px as f64 / size as f64, py as f64 / size as f64);
        for y in 0..size {
            let fy = y as f64 * sy;
            let iy = fy.floor() as usize;
            let ty = smooth(fy - iy as f64);
            let (y0, y1) = ((iy % py) * px, ((iy + 1) % py) * px);
            for x in 0..size {
                let fx = x as f64 * sx;
                let ix = fx.floor() as usize;
                let tx = smooth(fx - ix as f64);
                let (x0, x1) = (ix % px, (ix + 1) % px);
                let (a, b, c, d) = (lattice[y0 + x0], lattice[y0 + x1], lattice[y1 + x0], lattice[y1 + x1]);
                let at = &mut out[y * size + x];
                *at = (f64::from(*at) + amplitude * (a + (b - a) * tx + (c - a) * ty + (a - b - c + d) * tx * ty)) as f32;
            }
        }
        amplitude *= 0.5;
    }
    out
}

/// A hash of an integer, 0 to 1, as a float of 32 bits.
fn hash(n: u32) -> f32 {
    let mut h = (n ^ 0x9e37_79b9).wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    (f64::from(h) / 4_294_967_296.0) as f32
}

/// Replaces each value by its rank, 0 to 1, so the values are spread evenly.
fn equalize(values: &mut [f32]) {
    let mut order: Vec<u32> = (0..values.len() as u32).collect();
    order.sort_by(|&a, &b| values[a as usize].total_cmp(&values[b as usize]));
    let last = (values.len() - 1) as f64;
    for (rank, &at) in order.iter().enumerate() {
        values[at as usize] = (rank as f64 / last) as f32;
    }
}

/// Stretches the values to fill 0 to 1.
fn stretch(values: &mut [f32]) {
    let (lo, hi) = values.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), &v| (lo.min(v), hi.max(v)));
    let range = if hi > lo { f64::from(hi) - f64::from(lo) } else { 1.0 };
    for v in values {
        *v = ((f64::from(*v) - f64::from(lo)) / range) as f32;
    }
}

/// A `width`² grid averaged down to half its width.
fn halve(values: &[f32], width: usize) -> Vec<f32> {
    let half = width / 2;
    (0..half * half)
        .map(|at| {
            let i = (at / half) * 2 * width + (at % half) * 2;
            ((f64::from(values[i]) + f64::from(values[i + 1]) + f64::from(values[i + width]) + f64::from(values[i + width + 1])) / 4.0) as f32
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cloud_map_has_every_level_and_its_cover_is_spread_evenly() {
        let map = map();
        let texels: u32 = crate::engine::mip_sizes(MAP_SIZE).iter().map(|side| side * side).sum();
        assert_eq!(map.len() as u32, texels * 4);
        // A cover of c clouds over a share c of the sky: a quarter of the red is under a quarter.
        let top = (MAP_SIZE * MAP_SIZE) as usize;
        let under = (0..top).filter(|i| map[i * 4] < 64).count();
        assert!((under as f32 / top as f32 - 0.25).abs() < 0.01, "{under} of {top}");
        // The other channels fill their range.
        for channel in 1..4 {
            let values = (0..top).map(|i| map[i * 4 + channel]);
            assert_eq!((values.clone().min(), values.max()), (Some(0), Some(255)));
        }
    }

    #[test]
    fn the_cloud_map_repeats_across_its_edges() {
        // The texels either side of an edge differ no more than neighbours in the middle do.
        let map = map();
        let size = MAP_SIZE as usize;
        let red = |x: usize, y: usize| i32::from(map[(y * size + x) * 4]);
        let across: i32 = (0..size).map(|y| (red(0, y) - red(size - 1, y)).abs()).sum();
        let within: i32 = (0..size).map(|y| (red(size / 2, y) - red(size / 2 - 1, y)).abs()).sum();
        assert!(across < within * 2, "{across} across the edge, {within} within");
    }

    /// FNV-1a over `bytes`, 32 bits, as the browser's check hashes a level.
    fn fnv(bytes: &[u8]) -> u32 {
        bytes.iter().fold(0x811c_9dc5u32, |h, &b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
    }

    #[test]
    fn the_cloud_map_and_its_drift_are_the_browsers() {
        // Written by the browser's `quest-sky.spec.ts` from its own cloud map and `cloudDrift`.
        let checks: serde_json::Value = serde_json::from_str(include_str!("clouds.checks.generated.json")).unwrap();
        let numbers = |row: &serde_json::Value| row.as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect::<Vec<_>>();
        let map = map();
        let mut starts = Vec::new();
        let mut start = 0;
        for (level, row) in checks["levels"].as_array().unwrap().iter().enumerate() {
            let [side, hash] = numbers(row)[..] else { panic!("{row}") };
            let bytes = (side * side * 4.0) as usize;
            assert_eq!(f64::from(fnv(&map[start..start + bytes])), hash, "level {level}, {side} texels a side");
            starts.push((start, side as usize));
            start += bytes;
        }
        assert_eq!(start, map.len());
        for row in checks["texels"].as_array().unwrap() {
            let row = numbers(row);
            let (start, side) = starts[row[0] as usize];
            let at = start + (row[2] as usize * side + row[1] as usize) * 4;
            assert_eq!(map[at..at + 4].iter().map(|&b| f64::from(b)).collect::<Vec<_>>(), row[3..], "{row:?}");
        }
        for row in checks["drift"].as_array().unwrap() {
            let row = numbers(row);
            let drift = drift(row[0]);
            let got = [drift.cumulus[0], drift.cumulus[1], drift.cirrus[0], drift.cirrus[1], drift.clock].map(f64::from);
            for (k, (got, want)) in got.iter().zip(&row[1..]).enumerate() {
                // A whole number of tiles apart is the same place. The wind's loops add up the error
                // of its numbers over the clock: half a metre after six weeks, on a tile 6 km wide.
                let apart = (got - want).abs();
                assert!(apart.min(REPEAT - apart) < 0.01 + row[0] * 2e-7, "{k} at {} s: {got} against {want}", row[0]);
            }
        }
    }

    #[test]
    fn the_wind_carries_the_clouds_nine_metres_a_second_and_the_cirrus_faster() {
        let (a, b) = (drift(1000.0), drift(1001.0));
        let moved = |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]).hypot(b[1] - a[1]);
        assert!((moved(a.cumulus, b.cumulus) - 9.0).abs() < 0.01);
        assert!((moved(a.cirrus, b.cirrus) - 20.0).abs() < 0.01);
        // The offsets run against the wind, which blows towards +x and +z.
        assert!(b.cumulus[0] < a.cumulus[0] && a.wind[0] > 0.0 && a.wind[1] > 0.0);
        assert!((b.clock - a.clock - 1.0).abs() < 1e-3);
    }

    #[test]
    fn the_clouds_offsets_stay_small_and_carry_on_smoothly_past_the_winds_loop() {
        let span = f64::from(LOOP_SECONDS);
        for seconds in [0.0, span - 0.5, span, span * 1000.0 + 3.25, 4.0e6] {
            let (a, b) = (drift(seconds), drift(seconds + 0.5));
            for (a, b) in [(a.cumulus, b.cumulus), (a.cirrus, b.cirrus)] {
                assert!(a.iter().all(|c| (0.0..REPEAT as f32).contains(c)));
                // Half a second on, each has moved by half its speed, unless it has just wrapped.
                let moved = (0..2).map(|k| (b[k] - a[k]).abs()).map(|d| d.min(REPEAT as f32 - d)).fold(0.0, f32::hypot);
                assert!(moved > 4.0 && moved < 11.0, "{moved} m at {seconds}");
            }
        }
    }
}
