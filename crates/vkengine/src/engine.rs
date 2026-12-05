//! The engine: what is in the scene, and the frame that draws it. A frame is two passes: the sun's
//! shadow map, then both eyes at once (multiview) at 4× MSAA resolved in the tile, with the ground, the
//! buildings and the sky. Each pass's meshes are one indirect call; the CPU culls them and writes the list.

use crate::arena::{Arena, Slot, Vertex};
use crate::gpu::{Buffer, Gpu, Image, VIEWS};
use crate::light::{self, Light};
use crate::maths::{self, Mat4};
use crate::passes::{self, COLOUR_FORMAT, DEPTH_FORMAT, Pipeline, SAMPLES, SHADOW_FORMAT};
use anyhow::{Context, Result, bail, ensure};
use ash::vk;

/// The frames the CPU may record ahead of the GPU.
pub const IN_FLIGHT: usize = 2;
/// The most meshes a frame draws.
const MAX_DRAWS: usize = 2048;
/// The lists of draws a frame has: the terrain, the buildings, and what casts a shadow.
const LISTS: usize = 3;
/// Bytes of a `VkDrawIndexedIndirectCommand`.
const COMMAND: usize = 20;
/// The shadow map's side, texels.
const SHADOW_SIZE: u32 = 2048;
/// How far from its middle the shadow map reaches, metres: a texel is under 10 cm.
const SHADOW_RADIUS: f32 = 96.0;
/// How far towards the sun and away from it the shadow map holds casters, metres.
const SHADOW_DEPTH: f32 = 400.0;
/// The tiles whose ground can be held at once, each a layer of one texture.
pub const GROUND_LAYERS: u32 = 128;
/// Timestamps a frame writes: before the shadow map, between it and the eyes, and after.
const STAMPS: u32 = 3;

/// The SPIR-V of `src/shaders/world.wgsl`'s entry point `$name`, compiled by the build script.
macro_rules! shader {
    ($name:literal) => {
        (include_bytes!(concat!(env!("OUT_DIR"), "/world-", $name, ".spv")).as_slice(), entry(concat!($name, "\0").as_bytes()))
    };
}

/// An entry point's name from its bytes, which end in a nul.
const fn entry(bytes: &'static [u8]) -> &'static std::ffi::CStr {
    match std::ffi::CStr::from_bytes_with_nul(bytes) {
        Ok(name) => name,
        Err(_) => panic!("an entry point's name ends in one nul"),
    }
}

/// What the engine is sized for.
#[derive(Clone, Copy, Debug)]
pub struct Config {
    /// A tile's side, metres.
    pub tile_size: f32,
    /// The texels along a side of a tile's ground texture.
    pub ground_side: u32,
    /// How many vertices and indices the arena holds.
    pub vertices: u32,
    pub indices: u32,
    /// Whether the eyes' pass is drawn at the density of a foveation map given with each target.
    pub foveated: bool,
}

/// What a mesh is drawn as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A tile's ground, coloured by layer `layer` of the ground texture.
    Terrain { layer: u32 },
    /// Buildings: a colour a vertex.
    Buildings,
}

/// Which of a frame's passes a mesh is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Role {
    /// The eyes see it.
    pub eyes: bool,
    /// It casts a shadow.
    pub shadow: bool,
}

impl Role {
    pub const BOTH: Self = Self { eyes: true, shadow: true };
    pub const EYES: Self = Self { eyes: true, shadow: false };
    pub const SHADOW: Self = Self { eyes: false, shadow: true };
}

/// A mesh as it is handed over: its vertices about its own origin and the ball round them.
#[derive(Clone, Debug, Default)]
pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub centre: [f32; 3],
    pub radius: f32,
}

/// A mesh in the scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MeshId(u32);

struct Mesh {
    slot: Slot,
    kind: Kind,
    role: Role,
    /// Where its origin is in the world, metres.
    origin: [f64; 3],
    centre: [f32; 3],
    radius: f32,
}

/// One eye: where it is, metres about the frame's origin, which way it is turned (a unit quaternion
/// x, y, z, w) and the tangents of its field of view's half-angles (left and down negative).
#[derive(Clone, Copy, Debug)]
pub struct Eye {
    pub position: [f32; 3],
    pub orientation: [f32; 4],
    pub left: f32,
    pub right: f32,
    pub up: f32,
    pub down: f32,
}

/// What a frame is drawn from.
#[derive(Clone, Copy, Debug)]
pub struct Scene {
    /// Where in the world the eyes' positions are measured from, metres. Everything is drawn about
    /// it, so a float is exact enough however far from the world's middle the player is.
    pub origin: [f64; 3],
    pub eyes: [Eye; 2],
    pub light: Light,
}

/// What a frame's shaders read: `Frame` in `world.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct FrameUniform {
    view_proj: [Mat4; 2],
    sky_x: [[f32; 4]; 2],
    sky_y: [[f32; 4]; 2],
    sky_z: [[f32; 4]; 2],
    eye: [[f32; 4]; 2],
    shadow: Mat4,
    towards: [f32; 4],
    light: [f32; 4],
    sky_fill: [f32; 4],
    ground_fill: [f32; 4],
    tint: [f32; 4],
    night: [f32; 4],
    disc: [f32; 4],
    sun: [f32; 4],
    moon: [f32; 4],
    params: [f32; 4],
}

/// What one frame in flight owns.
struct FrameSlot {
    command: vk::CommandBuffer,
    fence: vk::Fence,
    set: vk::DescriptorSet,
    uniform: Buffer,
    /// Each draw's place (`draws` in `world.wgsl`).
    draws: Buffer,
    /// The lists of indirect commands, `MAX_DRAWS` each.
    indirect: Buffer,
    /// Whether its timestamps have been written and can be read back.
    timed: bool,
    /// Staging buffers its uploads read, freed when the GPU is done with it.
    spent: Vec<Buffer>,
}

/// What the eyes are drawn into: the attachments that stay in the tile, and a framebuffer for each of
/// the swapchain's images.
pub struct Target {
    pub extent: vk::Extent2D,
    colour: Image,
    depth: Image,
    framebuffers: Vec<vk::Framebuffer>,
}

/// How long the GPU spent on a frame's two passes, milliseconds.
#[derive(Clone, Copy, Debug, Default)]
pub struct Times {
    pub shadow: f32,
    pub eyes: f32,
}

/// What the last frame recorded drew.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    /// Meshes drawn for the eyes, and into the shadow map.
    pub draws: u32,
    pub casters: u32,
    /// Triangles sent to the eyes' pass (once, for both eyes) and to the shadow map.
    pub triangles: u32,
    pub shadow_triangles: u32,
    /// How many of `triangles` are the ground's.
    pub terrain_triangles: u32,
}

/// The engine.
pub struct Engine {
    pub gpu: Gpu,
    config: Config,
    pub eyes_pass: vk::RenderPass,
    shadow_pass: vk::RenderPass,
    set_layout: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    pool: vk::DescriptorPool,
    terrain: vk::Pipeline,
    buildings: vk::Pipeline,
    sky: vk::Pipeline,
    caster: vk::Pipeline,
    arena: Arena,
    ground: Image,
    ground_sampler: vk::Sampler,
    /// Whether the ground texture has been put in the layout it is read in.
    ground_ready: bool,
    /// The layers of the ground texture no tile holds.
    ground_free: Vec<u32>,
    /// Ground layers handed over and not yet copied in: the layer and its staged texels.
    uploads: Vec<(u32, Buffer)>,
    shadow: Image,
    shadow_frame: vk::Framebuffer,
    shadow_sampler: vk::Sampler,
    /// The sky at each step of the day (`light::SKY`), and what it is copied from in the first frame.
    day: Image,
    day_sampler: vk::Sampler,
    day_staging: Option<Buffer>,
    commands: vk::CommandPool,
    queries: vk::QueryPool,
    frames: Vec<FrameSlot>,
    /// The slot the frame being made uses, and how many frames have been submitted.
    slot: usize,
    frame: u64,
    meshes: Vec<Option<Mesh>>,
    vacant: Vec<u32>,
    pub stats: Stats,
}

impl Engine {
    /// Builds everything on `gpu`.
    ///
    /// # Safety
    ///
    /// The device must have multiview and `gpu::features()` turned on, and the fragment density map
    /// when `config.foveated`.
    pub unsafe fn new(gpu: Gpu, config: Config) -> Result<Self> {
        unsafe {
            let d = &gpu.device;
            let eyes_pass = passes::eyes_pass(d, config.foveated)?;
            let shadow_pass = passes::shadow_pass(d)?;

            let stages = vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT;
            let binding = |binding: u32, ty: vk::DescriptorType| vk::DescriptorSetLayoutBinding::default().binding(binding).descriptor_type(ty).descriptor_count(1).stage_flags(stages);
            let set_layout = d.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&[
                    binding(0, vk::DescriptorType::UNIFORM_BUFFER),
                    binding(1, vk::DescriptorType::STORAGE_BUFFER),
                    binding(2, vk::DescriptorType::SAMPLED_IMAGE),
                    binding(3, vk::DescriptorType::SAMPLER),
                    binding(4, vk::DescriptorType::SAMPLED_IMAGE),
                    binding(5, vk::DescriptorType::SAMPLER),
                    binding(6, vk::DescriptorType::SAMPLED_IMAGE),
                    binding(7, vk::DescriptorType::SAMPLER),
                ]),
                None,
            )?;
            let layout = d.create_pipeline_layout(&vk::PipelineLayoutCreateInfo::default().set_layouts(&[set_layout]), None)?;
            let lit = |vertex, fragment| Pipeline { pass: eyes_pass, layout, vertex, fragment: Some(fragment), samples: SAMPLES, meshes: true, cull: vk::CullModeFlags::BACK, depth_write: true, depth_compare: vk::CompareOp::GREATER, bias: None };
            let terrain = lit(shader!("terrain_vs"), shader!("terrain_fs")).make(d)?;
            let buildings = lit(shader!("building_vs"), shader!("building_fs")).make(d)?;
            // The sky is drawn at the far end of depth, where nothing was drawn before it.
            let sky = Pipeline { meshes: false, cull: vk::CullModeFlags::NONE, depth_write: false, depth_compare: vk::CompareOp::GREATER_OR_EQUAL, ..lit(shader!("sky_vs"), shader!("sky_fs")) }.make(d)?;
            let caster = Pipeline {
                pass: shadow_pass,
                layout,
                vertex: shader!("shadow_vs"),
                fragment: None,
                samples: vk::SampleCountFlags::TYPE_1,
                meshes: true,
                cull: vk::CullModeFlags::NONE,
                depth_write: true,
                depth_compare: vk::CompareOp::LESS,
                bias: Some((2.0, 2.5)),
            }
            .make(d)?;

            let arena = Arena::new(&gpu, config.vertices, config.indices)?;

            let levels = mip_sizes(config.ground_side).len() as u32;
            let ground = gpu.image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(vk::Format::R8G8B8A8_SRGB)
                    .extent(vk::Extent3D { width: config.ground_side, height: config.ground_side, depth: 1 })
                    .mip_levels(levels)
                    .array_layers(GROUND_LAYERS)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST),
                false,
                vk::ImageViewType::TYPE_2D_ARRAY,
                vk::ImageAspectFlags::COLOR,
            )?;
            let ground_sampler = d.create_sampler(
                &vk::SamplerCreateInfo::default()
                    .mag_filter(vk::Filter::LINEAR)
                    .min_filter(vk::Filter::LINEAR)
                    .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
                    .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .max_lod(vk::LOD_CLAMP_NONE),
                None,
            )?;

            let shadow = gpu.image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(SHADOW_FORMAT)
                    .extent(vk::Extent3D { width: SHADOW_SIZE, height: SHADOW_SIZE, depth: 1 })
                    .mip_levels(1)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .usage(vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED),
                false,
                vk::ImageViewType::TYPE_2D,
                vk::ImageAspectFlags::DEPTH,
            )?;
            let shadow_frame = d.create_framebuffer(&vk::FramebufferCreateInfo::default().render_pass(shadow_pass).attachments(&[shadow.view]).width(SHADOW_SIZE).height(SHADOW_SIZE).layers(1), None)?;
            // Four texels are compared and blended in one read; past the map's edge the sun shines.
            let shadow_sampler = d.create_sampler(
                &vk::SamplerCreateInfo::default()
                    .mag_filter(vk::Filter::LINEAR)
                    .min_filter(vk::Filter::LINEAR)
                    .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_BORDER)
                    .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_BORDER)
                    .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_BORDER)
                    .border_color(vk::BorderColor::FLOAT_OPAQUE_WHITE)
                    .compare_enable(true)
                    .compare_op(vk::CompareOp::LESS_OR_EQUAL),
                None,
            )?;

            // The baked day's skies, one behind the other in a volume, so a read between two steps of the
            // day blends them. Along the day it wraps: midnight follows the last step.
            let day = gpu.image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_3D)
                    .format(vk::Format::R16G16B16A16_SFLOAT)
                    .extent(vk::Extent3D { width: light::SKY_COLUMNS, height: light::SKY_ROWS, depth: light::STEPS as u32 })
                    .mip_levels(1)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST),
                false,
                vk::ImageViewType::TYPE_3D,
                vk::ImageAspectFlags::COLOR,
            )?;
            let day_staging = gpu.buffer(light::SKY.len() as u64, vk::BufferUsageFlags::TRANSFER_SRC)?;
            std::ptr::copy_nonoverlapping(light::SKY.as_ptr(), day_staging.mapped, light::SKY.len());
            let day_sampler = d.create_sampler(
                &vk::SamplerCreateInfo::default()
                    .mag_filter(vk::Filter::LINEAR)
                    .min_filter(vk::Filter::LINEAR)
                    .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_w(vk::SamplerAddressMode::REPEAT),
                None,
            )?;

            let n = IN_FLIGHT as u32;
            let pool = d.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default().max_sets(n).pool_sizes(&[
                    vk::DescriptorPoolSize { ty: vk::DescriptorType::UNIFORM_BUFFER, descriptor_count: n },
                    vk::DescriptorPoolSize { ty: vk::DescriptorType::STORAGE_BUFFER, descriptor_count: n },
                    vk::DescriptorPoolSize { ty: vk::DescriptorType::SAMPLED_IMAGE, descriptor_count: 3 * n },
                    vk::DescriptorPoolSize { ty: vk::DescriptorType::SAMPLER, descriptor_count: 3 * n },
                ]),
                None,
            )?;
            let commands = d.create_command_pool(
                &vk::CommandPoolCreateInfo::default().queue_family_index(gpu.queue_family).flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER | vk::CommandPoolCreateFlags::TRANSIENT),
                None,
            )?;
            let buffers = d.allocate_command_buffers(&vk::CommandBufferAllocateInfo::default().command_pool(commands).command_buffer_count(n))?;
            let sets = d.allocate_descriptor_sets(&vk::DescriptorSetAllocateInfo::default().descriptor_pool(pool).set_layouts(&[set_layout; IN_FLIGHT]))?;
            let queries = d.create_query_pool(&vk::QueryPoolCreateInfo::default().query_type(vk::QueryType::TIMESTAMP).query_count(STAMPS * n), None)?;

            let mut frames = Vec::new();
            for (command, set) in buffers.into_iter().zip(sets) {
                let uniform = gpu.buffer(size_of::<FrameUniform>() as u64, vk::BufferUsageFlags::UNIFORM_BUFFER)?;
                let draws = gpu.buffer((MAX_DRAWS * 16) as u64, vk::BufferUsageFlags::STORAGE_BUFFER)?;
                let indirect = gpu.buffer((LISTS * MAX_DRAWS * COMMAND) as u64, vk::BufferUsageFlags::INDIRECT_BUFFER)?;
                let whole = |buffer: &Buffer| [vk::DescriptorBufferInfo { buffer: buffer.buffer, offset: 0, range: vk::WHOLE_SIZE }];
                let image = |view: vk::ImageView, layout: vk::ImageLayout| [vk::DescriptorImageInfo { sampler: vk::Sampler::null(), image_view: view, image_layout: layout }];
                let sampler = |sampler: vk::Sampler| [vk::DescriptorImageInfo { sampler, image_view: vk::ImageView::null(), image_layout: vk::ImageLayout::UNDEFINED }];
                let write = |binding: u32, ty: vk::DescriptorType| vk::WriteDescriptorSet::default().dst_set(set).dst_binding(binding).descriptor_type(ty);
                d.update_descriptor_sets(
                    &[
                        write(0, vk::DescriptorType::UNIFORM_BUFFER).buffer_info(&whole(&uniform)),
                        write(1, vk::DescriptorType::STORAGE_BUFFER).buffer_info(&whole(&draws)),
                        write(2, vk::DescriptorType::SAMPLED_IMAGE).image_info(&image(ground.view, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)),
                        write(3, vk::DescriptorType::SAMPLER).image_info(&sampler(ground_sampler)),
                        write(4, vk::DescriptorType::SAMPLED_IMAGE).image_info(&image(shadow.view, vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)),
                        write(5, vk::DescriptorType::SAMPLER).image_info(&sampler(shadow_sampler)),
                        write(6, vk::DescriptorType::SAMPLED_IMAGE).image_info(&image(day.view, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)),
                        write(7, vk::DescriptorType::SAMPLER).image_info(&sampler(day_sampler)),
                    ],
                    &[],
                );
                let fence = d.create_fence(&vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED), None)?;
                frames.push(FrameSlot { command, fence, set, uniform, draws, indirect, timed: false, spent: Vec::new() });
            }

            Ok(Self {
                gpu,
                config,
                eyes_pass,
                shadow_pass,
                set_layout,
                layout,
                pool,
                terrain,
                buildings,
                sky,
                caster,
                arena,
                ground,
                ground_sampler,
                ground_ready: false,
                ground_free: (0..GROUND_LAYERS).rev().collect(),
                uploads: Vec::new(),
                shadow,
                shadow_frame,
                shadow_sampler,
                day,
                day_sampler,
                day_staging: Some(day_staging),
                commands,
                queries,
                frames,
                slot: 0,
                frame: 0,
                meshes: Vec::new(),
                vacant: Vec::new(),
                stats: Stats::default(),
            })
        }
    }

    /// Puts a mesh in the scene, its origin at `origin` in the world, metres.
    ///
    /// # Errors
    ///
    /// Fails when the arena is full.
    pub fn add(&mut self, kind: Kind, role: Role, data: &MeshData, origin: [f64; 3]) -> Result<MeshId> {
        check(data)?;
        let slot = self.arena.put(&data.vertices, &data.indices)?;
        let mesh = Some(Mesh { slot, kind, role, origin, centre: data.centre, radius: data.radius });
        Ok(MeshId(match self.vacant.pop() {
            Some(id) => {
                self.meshes[id as usize] = mesh;
                id
            }
            None => {
                self.meshes.push(mesh);
                self.meshes.len() as u32 - 1
            }
        }))
    }

    /// Changes which passes a mesh is drawn in.
    pub fn set_role(&mut self, id: MeshId, role: Role) {
        if let Some(Some(mesh)) = self.meshes.get_mut(id.0 as usize) {
            mesh.role = role;
        }
    }

    /// Takes a mesh out of the scene.
    pub fn remove(&mut self, id: MeshId) {
        if let Some(mesh) = self.meshes.get_mut(id.0 as usize).and_then(Option::take) {
            self.arena.retire(mesh.slot, self.frame.saturating_sub(1));
            self.vacant.push(id.0);
        }
    }

    /// A layer of the ground texture for a tile, filled with `texels`: every mip level in turn, RGBA.
    ///
    /// # Errors
    ///
    /// Fails when every layer is taken, or `texels` is not the levels' size.
    pub fn add_ground(&mut self, texels: &[u8]) -> Result<u32> {
        let wanted: usize = mip_sizes(self.config.ground_side).iter().map(|&side| (side * side * 4) as usize).sum();
        ensure!(texels.len() == wanted, "a ground layer is {wanted} bytes, not {}", texels.len());
        let layer = self.ground_free.pop().context("every ground layer is taken")?;
        // SAFETY: the staging buffer is as long as the texels copied into it.
        unsafe {
            let staging = self.gpu.buffer(texels.len() as u64, vk::BufferUsageFlags::TRANSFER_SRC)?;
            std::ptr::copy_nonoverlapping(texels.as_ptr(), staging.mapped, texels.len());
            self.uploads.push((layer, staging));
        }
        Ok(layer)
    }

    /// Gives a ground layer back, once no mesh in the scene reads it.
    pub fn remove_ground(&mut self, layer: u32) {
        self.ground_free.push(layer);
    }

    /// The vertices and indices the arena holds now.
    pub fn arena_used(&self) -> (u32, u32) {
        self.arena.used()
    }

    /// What the eyes are drawn into, at `extent` a layer: a framebuffer for each of `colours`, views of
    /// both layers of the swapchain's images, with each one's foveation map from `maps` when the
    /// engine draws foveated. The views stay their owner's.
    ///
    /// # Safety
    ///
    /// The views must be of live images of this device, `extent` across with two layers.
    pub unsafe fn target(&self, extent: vk::Extent2D, colours: &[vk::ImageView], maps: Option<&[vk::ImageView]>) -> Result<Target> {
        ensure!(maps.is_some() == self.config.foveated, "a foveated engine wants a foveation map with each image, another none");
        unsafe {
            let transient = |format: vk::Format, usage: vk::ImageUsageFlags, aspect: vk::ImageAspectFlags| {
                self.gpu.image(
                    &vk::ImageCreateInfo::default()
                        .image_type(vk::ImageType::TYPE_2D)
                        .format(format)
                        .extent(vk::Extent3D { width: extent.width, height: extent.height, depth: 1 })
                        .mip_levels(1)
                        .array_layers(VIEWS)
                        .samples(SAMPLES)
                        .usage(usage | vk::ImageUsageFlags::TRANSIENT_ATTACHMENT),
                    true,
                    vk::ImageViewType::TYPE_2D_ARRAY,
                    aspect,
                )
            };
            let colour = transient(COLOUR_FORMAT, vk::ImageUsageFlags::COLOR_ATTACHMENT, vk::ImageAspectFlags::COLOR)?;
            let depth = transient(DEPTH_FORMAT, vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT, vk::ImageAspectFlags::DEPTH)?;
            let mut framebuffers = Vec::new();
            for (i, &view) in colours.iter().enumerate() {
                let mut attachments = vec![colour.view, depth.view, view];
                attachments.extend(maps.map(|maps| maps[i]));
                framebuffers.push(self.gpu.device.create_framebuffer(&vk::FramebufferCreateInfo::default().render_pass(self.eyes_pass).attachments(&attachments).width(extent.width).height(extent.height).layers(1), None)?);
            }
            Ok(Target { extent, colour, depth, framebuffers })
        }
    }

    /// Frees a target.
    ///
    /// # Safety
    ///
    /// The GPU must be idle.
    pub unsafe fn free_target(&self, target: Target) {
        unsafe {
            for framebuffer in target.framebuffers {
                self.gpu.device.destroy_framebuffer(framebuffer, None);
            }
            self.gpu.free_image(target.colour);
            self.gpu.free_image(target.depth);
        }
    }

    /// Starts a frame: waits for the GPU to be done with the frame that last used its slot, and gives
    /// how long that one took, once one has.
    ///
    /// # Safety
    ///
    /// The device must be valid.
    pub unsafe fn begin(&mut self) -> Result<Option<Times>> {
        unsafe {
            let d = &self.gpu.device;
            let slot = &mut self.frames[self.slot];
            d.wait_for_fences(&[slot.fence], true, u64::MAX)?;
            d.reset_fences(&[slot.fence])?;
            for buffer in slot.spent.drain(..) {
                self.gpu.free_buffer(buffer);
            }
            if self.frame >= IN_FLIGHT as u64 {
                self.arena.collect(self.frame - IN_FLIGHT as u64);
            }
            if !slot.timed {
                return Ok(None);
            }
            let mut stamps = [0u64; STAMPS as usize];
            if d.get_query_pool_results(self.queries, STAMPS * self.slot as u32, &mut stamps, vk::QueryResultFlags::TYPE_64).is_err() {
                return Ok(None);
            }
            let ms = |a: u64, b: u64| b.wrapping_sub(a) as f32 * self.gpu.timestamp_period * 1e-6;
            Ok(Some(Times { shadow: ms(stamps[0], stamps[1]), eyes: ms(stamps[1], stamps[2]) }))
        }
    }

    /// Records the frame begun: `scene` drawn into image `image` of `target`.
    ///
    /// # Safety
    ///
    /// `begin` must have been called for this frame, and `target` made by this engine.
    pub unsafe fn record(&mut self, target: &Target, image: usize, scene: &Scene) -> Result<()> {
        let framebuffer = *target.framebuffers.get(image).context("no such image in the target")?;
        let (uniform, shadow) = self.uniform(scene);
        let counts = self.cull(scene, &uniform, &shadow);
        let slot = &mut self.frames[self.slot];
        let d = &self.gpu.device;
        let first = STAMPS * self.slot as u32;
        let command = slot.command;
        unsafe {
            slot.uniform.mapped.cast::<FrameUniform>().write(uniform);
            d.begin_command_buffer(command, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT))?;
            d.cmd_reset_query_pool(command, self.queries, first, STAMPS);
            d.cmd_write_timestamp(command, vk::PipelineStageFlags::TOP_OF_PIPE, self.queries, first);

            // The ground layers handed over since the last frame.
            let layers = |base: u32, count: u32| vk::ImageSubresourceRange { aspect_mask: vk::ImageAspectFlags::COLOR, base_mip_level: 0, level_count: vk::REMAINING_MIP_LEVELS, base_array_layer: base, layer_count: count };
            let moved = |range: vk::ImageSubresourceRange, from: vk::ImageLayout, to: vk::ImageLayout| {
                let access = |layout: vk::ImageLayout| match layout {
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL => vk::AccessFlags::TRANSFER_WRITE,
                    vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL => vk::AccessFlags::SHADER_READ,
                    _ => vk::AccessFlags::empty(),
                };
                vk::ImageMemoryBarrier::default()
                    .image(self.ground.image)
                    .subresource_range(range)
                    .old_layout(from)
                    .new_layout(to)
                    .src_access_mask(access(from))
                    .dst_access_mask(access(to))
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            };
            let reads = vk::PipelineStageFlags::FRAGMENT_SHADER;
            if !self.ground_ready {
                d.cmd_pipeline_barrier(command, vk::PipelineStageFlags::TOP_OF_PIPE, reads, vk::DependencyFlags::empty(), &[], &[], &[moved(layers(0, GROUND_LAYERS), vk::ImageLayout::UNDEFINED, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)]);
                self.ground_ready = true;
            }
            if let Some(staging) = self.day_staging.take() {
                let whole = vk::ImageSubresourceRange { aspect_mask: vk::ImageAspectFlags::COLOR, base_mip_level: 0, level_count: 1, base_array_layer: 0, layer_count: 1 };
                let turned = |from: vk::ImageLayout, to: vk::ImageLayout, before: vk::AccessFlags, after: vk::AccessFlags| {
                    vk::ImageMemoryBarrier::default()
                        .image(self.day.image)
                        .subresource_range(whole)
                        .old_layout(from)
                        .new_layout(to)
                        .src_access_mask(before)
                        .dst_access_mask(after)
                        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                };
                d.cmd_pipeline_barrier(command, vk::PipelineStageFlags::TOP_OF_PIPE, vk::PipelineStageFlags::TRANSFER, vk::DependencyFlags::empty(), &[], &[], &[turned(vk::ImageLayout::UNDEFINED, vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::AccessFlags::empty(), vk::AccessFlags::TRANSFER_WRITE)]);
                let region = vk::BufferImageCopy::default()
                    .image_subresource(vk::ImageSubresourceLayers { aspect_mask: vk::ImageAspectFlags::COLOR, mip_level: 0, base_array_layer: 0, layer_count: 1 })
                    .image_extent(vk::Extent3D { width: light::SKY_COLUMNS, height: light::SKY_ROWS, depth: light::STEPS as u32 });
                d.cmd_copy_buffer_to_image(command, staging.buffer, self.day.image, vk::ImageLayout::TRANSFER_DST_OPTIMAL, &[region]);
                d.cmd_pipeline_barrier(command, vk::PipelineStageFlags::TRANSFER, vk::PipelineStageFlags::VERTEX_SHADER | reads, vk::DependencyFlags::empty(), &[], &[], &[turned(vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL, vk::AccessFlags::TRANSFER_WRITE, vk::AccessFlags::SHADER_READ)]);
                slot.spent.push(staging);
            }
            for (layer, staging) in self.uploads.drain(..) {
                d.cmd_pipeline_barrier(command, reads, vk::PipelineStageFlags::TRANSFER, vk::DependencyFlags::empty(), &[], &[], &[moved(layers(layer, 1), vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL, vk::ImageLayout::TRANSFER_DST_OPTIMAL)]);
                let mut offset = 0;
                let regions: Vec<_> = mip_sizes(self.config.ground_side)
                    .into_iter()
                    .enumerate()
                    .map(|(level, side)| {
                        let region = vk::BufferImageCopy::default()
                            .buffer_offset(offset)
                            .image_subresource(vk::ImageSubresourceLayers { aspect_mask: vk::ImageAspectFlags::COLOR, mip_level: level as u32, base_array_layer: layer, layer_count: 1 })
                            .image_extent(vk::Extent3D { width: side, height: side, depth: 1 });
                        offset += u64::from(side * side * 4);
                        region
                    })
                    .collect();
                d.cmd_copy_buffer_to_image(command, staging.buffer, self.ground.image, vk::ImageLayout::TRANSFER_DST_OPTIMAL, &regions);
                d.cmd_pipeline_barrier(command, vk::PipelineStageFlags::TRANSFER, reads, vk::DependencyFlags::empty(), &[], &[], &[moved(layers(layer, 1), vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)]);
                slot.spent.push(staging);
            }

            let stride = COMMAND as u32;
            let list = |index: usize| (index * MAX_DRAWS * COMMAND) as u64;
            let viewport = |width: u32, height: u32| [vk::Viewport { x: 0.0, y: 0.0, width: width as f32, height: height as f32, min_depth: 0.0, max_depth: 1.0 }];
            // Bound again in each pass: a pass with multiview starts with nothing bound.
            let bind = || {
                d.cmd_bind_descriptor_sets(command, vk::PipelineBindPoint::GRAPHICS, self.layout, 0, &[slot.set], &[]);
                d.cmd_bind_vertex_buffers(command, 0, &[self.arena.vertices.buffer], &[0]);
                d.cmd_bind_index_buffer(command, self.arena.indices.buffer, 0, vk::IndexType::UINT32);
            };

            // The shadow map.
            let area = vk::Rect2D { offset: vk::Offset2D::default(), extent: vk::Extent2D { width: SHADOW_SIZE, height: SHADOW_SIZE } };
            let clear = [vk::ClearValue { depth_stencil: vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 } }];
            d.cmd_begin_render_pass(command, &vk::RenderPassBeginInfo::default().render_pass(self.shadow_pass).framebuffer(self.shadow_frame).render_area(area).clear_values(&clear), vk::SubpassContents::INLINE);
            d.cmd_set_viewport(command, 0, &viewport(SHADOW_SIZE, SHADOW_SIZE));
            d.cmd_set_scissor(command, 0, &[area]);
            bind();
            if counts[2] > 0 {
                d.cmd_bind_pipeline(command, vk::PipelineBindPoint::GRAPHICS, self.caster);
                d.cmd_draw_indexed_indirect(command, slot.indirect.buffer, list(2), counts[2], stride);
            }
            d.cmd_end_render_pass(command);
            d.cmd_write_timestamp(command, vk::PipelineStageFlags::BOTTOM_OF_PIPE, self.queries, first + 1);

            // Both eyes. The colour's clear is never seen: the sky covers what nothing else does.
            let area = vk::Rect2D { offset: vk::Offset2D::default(), extent: target.extent };
            let clear = [vk::ClearValue { color: vk::ClearColorValue { float32: [0.0, 0.0, 0.0, 1.0] } }, vk::ClearValue { depth_stencil: vk::ClearDepthStencilValue { depth: 0.0, stencil: 0 } }];
            d.cmd_begin_render_pass(command, &vk::RenderPassBeginInfo::default().render_pass(self.eyes_pass).framebuffer(framebuffer).render_area(area).clear_values(&clear), vk::SubpassContents::INLINE);
            d.cmd_set_viewport(command, 0, &viewport(target.extent.width, target.extent.height));
            d.cmd_set_scissor(command, 0, &[area]);
            bind();
            // The buildings first: they hide the ground behind them.
            if counts[1] > 0 {
                d.cmd_bind_pipeline(command, vk::PipelineBindPoint::GRAPHICS, self.buildings);
                d.cmd_draw_indexed_indirect(command, slot.indirect.buffer, list(1), counts[1], stride);
            }
            if counts[0] > 0 {
                d.cmd_bind_pipeline(command, vk::PipelineBindPoint::GRAPHICS, self.terrain);
                d.cmd_draw_indexed_indirect(command, slot.indirect.buffer, list(0), counts[0], stride);
            }
            d.cmd_bind_pipeline(command, vk::PipelineBindPoint::GRAPHICS, self.sky);
            d.cmd_draw(command, 3, 1, 0, 0);
            d.cmd_end_render_pass(command);
            d.cmd_write_timestamp(command, vk::PipelineStageFlags::BOTTOM_OF_PIPE, self.queries, first + 2);
            d.end_command_buffer(command)?;
        }
        Ok(())
    }

    /// Hands the frame recorded to the GPU.
    ///
    /// # Safety
    ///
    /// `record` must have been called for this frame.
    pub unsafe fn submit(&mut self) -> Result<()> {
        let slot = &mut self.frames[self.slot];
        unsafe { self.gpu.device.queue_submit(self.gpu.queue, &[vk::SubmitInfo::default().command_buffers(&[slot.command])], slot.fence)? };
        slot.timed = true;
        self.slot = (self.slot + 1) % IN_FLIGHT;
        self.frame += 1;
        Ok(())
    }

    /// What the shaders read this frame, and the shadow map's matrix again for culling.
    fn uniform(&self, scene: &Scene) -> (FrameUniform, Mat4) {
        let light = &scene.light;
        let mut uniform = FrameUniform::default();
        for (i, eye) in scene.eyes.iter().enumerate() {
            let projection = maths::projection(eye.left, eye.right, eye.up, eye.down);
            uniform.view_proj[i] = maths::mul(&projection, &maths::view(eye.orientation, eye.position));
            let turned = |v: [f32; 3]| {
                let [x, y, z] = maths::rotate(eye.orientation, v);
                [x, y, z, 0.0]
            };
            uniform.sky_x[i] = turned([(eye.right - eye.left) * 0.5, 0.0, 0.0]);
            uniform.sky_y[i] = turned([0.0, (eye.up - eye.down) * 0.5, 0.0]);
            uniform.sky_z[i] = turned([(eye.right + eye.left) * 0.5, (eye.up + eye.down) * 0.5, -1.0]);
            uniform.eye[i] = [eye.position[0], eye.position[1], eye.position[2], 1.0];
        }
        let wide = |c: [f32; 3], w: f32| [c[0], c[1], c[2], w];
        uniform.shadow = shadow_matrix(scene);
        uniform.towards = wide(light.towards, 0.0);
        uniform.light = wide(light.colour, 0.0);
        uniform.sky_fill = wide(light.sky, 0.0);
        uniform.ground_fill = wide(light.ground, 0.0);
        uniform.tint = wide(light.tint, light.haze);
        uniform.night = wide(light.night, light.exposure);
        uniform.disc = wide(light.disc, 0.0);
        // The sun's bearing, which the baked sky's columns are counted from, goes with its direction.
        let level = light.sun[0].hypot(light.sun[2]).max(1e-6);
        uniform.sun = wide(light.sun, light.sun[0] / level);
        uniform.moon = wide(light.moon, light.moon_shown);
        // The middle of the sky's picture for this time of day, along the volume's depth.
        let step = (light.phase * light::STEPS as f32 + 0.5) / light::STEPS as f32;
        uniform.params = [1.0 / self.config.tile_size, 1.5 * 2.0 * SHADOW_RADIUS / SHADOW_SIZE as f32, step, light.sun[2] / level];
        (uniform, uniform.shadow)
    }

    /// Writes this frame's draws and its lists of indirect commands: the terrain and the buildings
    /// either eye sees, and what reaches into the shadow map. Returns how many each list holds.
    fn cull(&mut self, scene: &Scene, uniform: &FrameUniform, shadow: &Mat4) -> [u32; LISTS] {
        let slot = &self.frames[self.slot];
        let planes = [maths::planes(&uniform.view_proj[0]), maths::planes(&uniform.view_proj[1])];
        let mut counts = [0u32; LISTS];
        let mut placed = 0usize;
        let mut stats = Stats::default();
        // SAFETY: the slot's buffers hold `MAX_DRAWS` places and `LISTS` lists of as many commands, and
        // the GPU is done with them (`begin` waited).
        let (places, commands) = unsafe { (std::slice::from_raw_parts_mut(slot.draws.mapped.cast::<[f32; 4]>(), MAX_DRAWS), std::slice::from_raw_parts_mut(slot.indirect.mapped.cast::<[u32; 5]>(), LISTS * MAX_DRAWS)) };
        for mesh in self.meshes.iter().flatten() {
            if placed == MAX_DRAWS {
                log::warn!("more than {MAX_DRAWS} meshes to draw: the rest are left out");
                break;
            }
            let offset: [f32; 3] = std::array::from_fn(|k| (mesh.origin[k] - scene.origin[k]) as f32);
            let centre: [f32; 3] = std::array::from_fn(|k| offset[k] + mesh.centre[k]);
            let seen = mesh.role.eyes && planes.iter().any(|eye| maths::ball_inside(eye, centre, mesh.radius));
            // Where the ball is in the shadow map, and how far it reaches there.
            let lit = |row: usize| shadow[row] * centre[0] + shadow[4 + row] * centre[1] + shadow[8 + row] * centre[2] + shadow[12 + row];
            let reach = mesh.radius / SHADOW_RADIUS;
            let casts = mesh.role.shadow && lit(0).abs() <= 1.0 + reach && lit(1).abs() <= 1.0 + reach;
            if !seen && !casts {
                continue;
            }
            let (layer, list) = match mesh.kind {
                Kind::Terrain { layer } => (layer as f32, 0),
                Kind::Buildings => (0.0, 1),
            };
            places[placed] = [offset[0], offset[1], offset[2], layer];
            let command = [mesh.slot.index_count, 1, mesh.slot.first_index, mesh.slot.base_vertex, placed as u32];
            if seen {
                commands[list * MAX_DRAWS + counts[list] as usize] = command;
                counts[list] += 1;
                stats.draws += 1;
                stats.triangles += mesh.slot.index_count / 3;
                if list == 0 {
                    stats.terrain_triangles += mesh.slot.index_count / 3;
                }
            }
            if casts {
                commands[2 * MAX_DRAWS + counts[2] as usize] = command;
                counts[2] += 1;
                stats.casters += 1;
                stats.shadow_triangles += mesh.slot.index_count / 3;
            }
            placed += 1;
        }
        self.stats = stats;
        counts
    }

    /// Frees everything made in `new`, and the device if the engine made it.
    ///
    /// # Safety
    ///
    /// The GPU must be idle and every target freed.
    pub unsafe fn destroy(mut self) {
        unsafe {
            let d = &self.gpu.device;
            for slot in self.frames.drain(..) {
                d.destroy_fence(slot.fence, None);
                for buffer in [slot.uniform, slot.draws, slot.indirect].into_iter().chain(slot.spent) {
                    self.gpu.free_buffer(buffer);
                }
            }
            for staging in self.uploads.drain(..).map(|(_, staging)| staging).chain(self.day_staging.take()) {
                self.gpu.free_buffer(staging);
            }
            d.destroy_query_pool(self.queries, None);
            d.destroy_command_pool(self.commands, None);
            d.destroy_descriptor_pool(self.pool, None);
            for pipeline in [self.terrain, self.buildings, self.sky, self.caster] {
                d.destroy_pipeline(pipeline, None);
            }
            d.destroy_pipeline_layout(self.layout, None);
            d.destroy_descriptor_set_layout(self.set_layout, None);
            d.destroy_framebuffer(self.shadow_frame, None);
            d.destroy_sampler(self.shadow_sampler, None);
            d.destroy_sampler(self.ground_sampler, None);
            d.destroy_sampler(self.day_sampler, None);
            d.destroy_render_pass(self.eyes_pass, None);
            d.destroy_render_pass(self.shadow_pass, None);
            self.gpu.free_image(self.ground);
            self.gpu.free_image(self.shadow);
            self.gpu.free_image(self.day);
            self.arena.destroy(&self.gpu);
            self.gpu.destroy();
        }
    }
}

/// The side of each mip level of a texture `side` texels a side, down to one texel.
pub fn mip_sizes(side: u32) -> Vec<u32> {
    let mut sizes = vec![side.max(1)];
    while *sizes.last().expect("one level") > 1 {
        sizes.push(sizes.last().expect("one level") / 2);
    }
    sizes
}

/// The matrix from metres about the frame's origin into the shadow map: a box `SHADOW_RADIUS` to each
/// side of a point ahead of the head, seen from the sun. Its middle moves a whole texel at a time in the
/// world, so the shadows' edges do not crawl as the head moves.
fn shadow_matrix(scene: &Scene) -> Mat4 {
    let sun = scene.light.towards;
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let unit = |v: [f32; 3]| {
        let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-9);
        v.map(|c| c / length)
    };
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let right = unit(cross([0.0, 1.0, 0.0], sun));
    let up = cross(sun, right);
    // The middle: between the eyes, pushed the way they look along the ground.
    let (a, b) = (scene.eyes[0], scene.eyes[1]);
    let ahead = maths::rotate(a.orientation, [0.0, 0.0, -1.0]);
    let flat = unit([ahead[0], 0.0, ahead[2]]);
    let middle: [f32; 3] = std::array::from_fn(|k| (a.position[k] + b.position[k]) * 0.5 + flat[k] * SHADOW_RADIUS * 0.5);
    // Snapped to the map's texels where they lie in the world, not about the frame's origin.
    let texel = f64::from(2.0 * SHADOW_RADIUS / SHADOW_SIZE as f32);
    let along = |axis: [f32; 3]| {
        let origin: f64 = (0..3).map(|k| f64::from(axis[k]) * scene.origin[k]).sum();
        let world = origin + f64::from(dot(axis, middle));
        ((world / texel).round() * texel - origin) as f32
    };
    let (cx, cy, cz) = (along(right), along(up), dot(sun, middle));
    let (r, depth) = (SHADOW_RADIUS, SHADOW_DEPTH);
    let mut m = [0.0; 16];
    for k in 0..3 {
        m[k * 4] = right[k] / r;
        m[k * 4 + 1] = up[k] / r;
        m[k * 4 + 2] = -sun[k] / (2.0 * depth);
    }
    m[12] = -cx / r;
    m[13] = -cy / r;
    m[14] = (cz + depth) / (2.0 * depth);
    m[15] = 1.0;
    m
}

/// Fails unless `data` is a mesh the arena can hold.
fn check(data: &MeshData) -> Result<()> {
    if !data.indices.len().is_multiple_of(3) || data.indices.iter().any(|&i| i as usize >= data.vertices.len()) {
        bail!("a mesh's indices do not fit its vertices");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(m: &Mat4, p: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|row| m[row] * p[0] + m[4 + row] * p[1] + m[8 + row] * p[2] + m[12 + row])
    }

    fn scene(origin: [f64; 3]) -> Scene {
        let eye = Eye { position: [0.0, 1.6, 0.0], orientation: [0.0, 0.0, 0.0, 1.0], left: -1.0, right: 1.0, up: 1.0, down: -1.0 };
        Scene { origin, eyes: [eye; 2], light: Light::noon() }
    }

    #[test]
    fn mips_halve_down_to_one_texel() {
        assert_eq!(mip_sizes(250), [250, 125, 62, 31, 15, 7, 3, 1]);
    }

    #[test]
    fn the_shadow_map_holds_the_ground_ahead_and_puts_what_is_nearer_the_sun_first() {
        let scene = scene([1234.5, 0.0, -987.25]);
        let m = shadow_matrix(&scene);
        // The eyes look along -z: the ground half a radius ahead is near the map's middle.
        let ahead = apply(&m, [0.0, 0.0, -SHADOW_RADIUS * 0.5]);
        assert!(ahead[0].abs() < 0.05 && ahead[1].abs() < 0.05, "{ahead:?}");
        assert!(ahead[2] > 0.0 && ahead[2] < 1.0);
        let sun = scene.light.towards;
        let higher = apply(&m, [sun[0] * 10.0, sun[1] * 10.0, -SHADOW_RADIUS * 0.5 + sun[2] * 10.0]);
        assert!(higher[2] < ahead[2], "towards the sun is nearer in the map");
        assert!((higher[0] - ahead[0]).abs() < 1e-4 && (higher[1] - ahead[1]).abs() < 1e-4, "and straight over it");
    }

    #[test]
    fn the_shadow_map_moves_by_whole_texels_as_the_frames_origin_moves() {
        let texel = 2.0 * SHADOW_RADIUS / SHADOW_SIZE as f32;
        // The same place in the world, seen from two origins a little apart.
        let (a, b) = (scene([100.0, 0.0, 100.0]), scene([100.37, 0.0, 99.81]));
        let place = [140.0f64, 3.0, 60.0];
        let seen = |s: &Scene| apply(&shadow_matrix(s), std::array::from_fn(|k| (place[k] - s.origin[k]) as f32));
        let (pa, pb) = (seen(&a), seen(&b));
        for k in 0..2 {
            let texels = (pa[k] - pb[k]) * SHADOW_RADIUS / texel;
            assert!((texels - texels.round()).abs() < 0.02, "axis {k} moved {texels} texels");
        }
    }
}
