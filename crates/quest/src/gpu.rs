//! The spike's Vulkan objects: the one render pass both eyes are drawn in, its pipeline, the
//! attachments that never leave the tile, and what each frame in flight owns.

use anyhow::{Context, Result, bail};
use ash::vk;
use std::ffi::CStr;

/// The swapchain's colour: 8-bit sRGB, which the compositor reads without a conversion.
pub const COLOUR_FORMAT: vk::Format = vk::Format::R8G8B8A8_SRGB;
/// Depth, as a float for the reversed depth's precision. It is never stored.
pub const DEPTH_FORMAT: vk::Format = vk::Format::D32_SFLOAT;
/// The samples a pixel is drawn with. They are resolved in the tile at the end of the pass.
pub const SAMPLES: vk::SampleCountFlags = vk::SampleCountFlags::TYPE_4;
/// Both eyes, drawn at once by multiview into the two layers of every attachment.
pub const VIEWS: u32 = 2;
/// The frames the CPU may record ahead of the GPU.
pub const IN_FLIGHT: usize = 2;
/// Space Warp's motion vectors: how far each pixel's surface moved since the last frame.
pub const MOTION_FORMAT: vk::Format = vk::Format::R16G16B16A16_SFLOAT;
/// Timestamps a frame writes: before the eyes' pass, between it and Space Warp's, and after.
const STAMPS: u32 = 3;
/// The SPIR-V of the entry point `name` of `src/shaders/scene.slang`, as `scripts/gen-slang.sh` compiled it.
fn shader(name: &CStr) -> Result<&'static [u8]> {
    macro_rules! entry {
        ($name:literal) => {
            include_bytes!(concat!("shaders/", $name, ".generated.spv")).as_slice()
        };
    }
    Ok(match name.to_bytes() {
        b"boxes" => entry!("boxes"),
        b"shade" => entry!("shade"),
        b"boxes_moving" => entry!("boxes_moving"),
        b"motion" => entry!("motion"),
        _ => bail!("no shader {name:?}"),
    })
}

/// What the shaders read each frame: `Frame` in `scene.slang`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FrameUniform {
    pub view_proj: [[f32; 16]; 2],
    pub eye: [[f32; 4]; 2],
    pub grid: [f32; 4],
    pub motion: [f32; 4],
}

/// The device and everything made once on it.
pub struct Gpu {
    pub instance: ash::Instance,
    pub physical: vk::PhysicalDevice,
    pub device: ash::Device,
    pub queue: vk::Queue,
    pub queue_family: u32,
    memory: vk::PhysicalDeviceMemoryProperties,
    /// Nanoseconds a timestamp tick lasts.
    pub timestamp_period: f32,
    /// Whether the pass is drawn at the density the compositor's foveation map asks for.
    pub foveated: bool,
    pub render_pass: vk::RenderPass,
    layout: vk::PipelineLayout,
    set_layout: vk::DescriptorSetLayout,
    pool: vk::DescriptorPool,
    pub pipeline: vk::Pipeline,
    commands: vk::CommandPool,
    pub frames: Vec<FrameSlot>,
    pub queries: vk::QueryPool,
    /// Space Warp's pass and pipeline, made once its depth format is known.
    pub warp: Option<(vk::RenderPass, vk::Pipeline)>,
}

/// What one frame in flight owns: its command buffer, the fence the GPU signals when done with it,
/// and the uniforms it reads, mapped for good.
pub struct FrameSlot {
    pub command: vk::CommandBuffer,
    pub fence: vk::Fence,
    pub set: vk::DescriptorSet,
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    mapped: *mut FrameUniform,
    /// Whether its timestamps have been written and can be read back.
    pub timed: bool,
}

/// An image, its memory and its view.
pub struct Attachment {
    image: vk::Image,
    memory: vk::DeviceMemory,
    pub view: vk::ImageView,
}

impl Gpu {
    /// Builds everything on a device the OpenXR runtime made, which has multiview and, when
    /// `foveated`, the fragment density map turned on.
    ///
    /// # Safety
    ///
    /// The handles must be valid and belong together.
    pub unsafe fn new(instance: ash::Instance, physical: vk::PhysicalDevice, device: ash::Device, queue_family: u32, foveated: bool) -> Result<Self> {
        unsafe {
            let queue = device.get_device_queue(queue_family, 0);
            let memory = instance.get_physical_device_memory_properties(physical);
            let timestamp_period = instance.get_physical_device_properties(physical).limits.timestamp_period;
            let render_pass = render_pass(&device, foveated)?;

            let set_layout = device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&[vk::DescriptorSetLayoutBinding::default()
                    .binding(0)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)]),
                None,
            )?;
            let layout = device.create_pipeline_layout(&vk::PipelineLayoutCreateInfo::default().set_layouts(&[set_layout]), None)?;
            let pipeline = pipeline(&device, render_pass, layout, c"boxes", c"shade", SAMPLES)?;

            let pool = device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .max_sets(IN_FLIGHT as u32)
                    .pool_sizes(&[vk::DescriptorPoolSize { ty: vk::DescriptorType::UNIFORM_BUFFER, descriptor_count: IN_FLIGHT as u32 }]),
                None,
            )?;
            let commands = device.create_command_pool(
                &vk::CommandPoolCreateInfo::default()
                    .queue_family_index(queue_family)
                    .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER | vk::CommandPoolCreateFlags::TRANSIENT),
                None,
            )?;
            let buffers = device.allocate_command_buffers(&vk::CommandBufferAllocateInfo::default().command_pool(commands).command_buffer_count(IN_FLIGHT as u32))?;
            let sets = device.allocate_descriptor_sets(&vk::DescriptorSetAllocateInfo::default().descriptor_pool(pool).set_layouts(&[set_layout; IN_FLIGHT]))?;
            let queries = device.create_query_pool(&vk::QueryPoolCreateInfo::default().query_type(vk::QueryType::TIMESTAMP).query_count(STAMPS * IN_FLIGHT as u32), None)?;

            let mut gpu = Self {
                instance,
                physical,
                device,
                queue,
                queue_family,
                memory,
                timestamp_period,
                foveated,
                render_pass,
                layout,
                set_layout,
                pool,
                pipeline,
                commands,
                frames: Vec::new(),
                queries,
                warp: None,
            };
            for (command, set) in buffers.into_iter().zip(sets) {
                let size = size_of::<FrameUniform>() as u64;
                let buffer = gpu.device.create_buffer(&vk::BufferCreateInfo::default().size(size).usage(vk::BufferUsageFlags::UNIFORM_BUFFER), None)?;
                let needs = gpu.device.get_buffer_memory_requirements(buffer);
                let memory = gpu.allocate(needs, vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT, vk::MemoryPropertyFlags::empty())?;
                gpu.device.bind_buffer_memory(buffer, memory, 0)?;
                let mapped = gpu.device.map_memory(memory, 0, size, vk::MemoryMapFlags::empty())?.cast::<FrameUniform>();
                gpu.device.update_descriptor_sets(
                    &[vk::WriteDescriptorSet::default()
                        .dst_set(set)
                        .dst_binding(0)
                        .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                        .buffer_info(&[vk::DescriptorBufferInfo { buffer, offset: 0, range: size }])],
                    &[],
                );
                let fence = gpu.device.create_fence(&vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED), None)?;
                gpu.frames.push(FrameSlot { command, fence, set, buffer, memory, mapped, timed: false });
            }
            Ok(gpu)
        }
    }

    /// Draws without foveation from now on: the pass and its pipeline made again without the density
    /// map, for a runtime that hands out no map.
    ///
    /// # Safety
    ///
    /// The GPU must be idle.
    pub unsafe fn unfoveate(&mut self) -> Result<()> {
        unsafe {
            self.device.destroy_pipeline(self.pipeline, None);
            self.device.destroy_render_pass(self.render_pass, None);
            self.render_pass = render_pass(&self.device, false)?;
            self.pipeline = pipeline(&self.device, self.render_pass, self.layout, c"boxes", c"shade", SAMPLES)?;
        }
        self.foveated = false;
        Ok(())
    }

    /// Makes Space Warp's pass and pipeline for depth in `depth_format`.
    ///
    /// # Safety
    ///
    /// The device must be valid.
    pub unsafe fn make_warp(&mut self, depth_format: vk::Format) -> Result<()> {
        let pass = warp_pass(&self.device, depth_format)?;
        let pipe = pipeline(&self.device, pass, self.layout, c"boxes_moving", c"motion", vk::SampleCountFlags::TYPE_1)?;
        self.warp = Some((pass, pipe));
        Ok(())
    }

    /// Memory of a type `needs` allows with the `wanted` properties, or with only `fallback` if no type
    /// has them.
    unsafe fn allocate(&self, needs: vk::MemoryRequirements, wanted: vk::MemoryPropertyFlags, fallback: vk::MemoryPropertyFlags) -> Result<vk::DeviceMemory> {
        let types = &self.memory.memory_types[..self.memory.memory_type_count as usize];
        let pick = |flags: vk::MemoryPropertyFlags| (0..types.len()).find(|&i| needs.memory_type_bits & (1 << i) != 0 && types[i].property_flags.contains(flags));
        let index = pick(wanted).or_else(|| pick(fallback)).context("no memory type fits")?;
        Ok(unsafe { self.device.allocate_memory(&vk::MemoryAllocateInfo::default().allocation_size(needs.size).memory_type_index(index as u32), None)? })
    }

    /// A multisampled attachment of both eyes that lives only in the tile: made lazily, never stored.
    ///
    /// # Safety
    ///
    /// The device must be valid.
    pub unsafe fn transient(&self, format: vk::Format, aspect: vk::ImageAspectFlags, usage: vk::ImageUsageFlags, extent: vk::Extent2D) -> Result<Attachment> {
        unsafe {
            let image = self.device.create_image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(format)
                    .extent(vk::Extent3D { width: extent.width, height: extent.height, depth: 1 })
                    .mip_levels(1)
                    .array_layers(VIEWS)
                    .samples(SAMPLES)
                    .usage(usage | vk::ImageUsageFlags::TRANSIENT_ATTACHMENT),
                None,
            )?;
            let needs = self.device.get_image_memory_requirements(image);
            let memory = self.allocate(needs, vk::MemoryPropertyFlags::LAZILY_ALLOCATED, vk::MemoryPropertyFlags::DEVICE_LOCAL)?;
            self.device.bind_image_memory(image, memory, 0)?;
            let view = self.array_view(image, format, aspect)?;
            Ok(Attachment { image, memory, view })
        }
    }

    /// A view of both layers of `image`.
    ///
    /// # Safety
    ///
    /// `image` must be a live image of this device with two layers.
    pub unsafe fn array_view(&self, image: vk::Image, format: vk::Format, aspect: vk::ImageAspectFlags) -> Result<vk::ImageView> {
        Ok(unsafe {
            self.device.create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .image(image)
                    .view_type(vk::ImageViewType::TYPE_2D_ARRAY)
                    .format(format)
                    .subresource_range(vk::ImageSubresourceRange { aspect_mask: aspect, base_mip_level: 0, level_count: 1, base_array_layer: 0, layer_count: VIEWS }),
                None,
            )?
        })
    }

    /// Frees an attachment.
    ///
    /// # Safety
    ///
    /// The GPU must be done with it.
    pub unsafe fn free(&self, attachment: Attachment) {
        unsafe {
            self.device.destroy_image_view(attachment.view, None);
            self.device.destroy_image(attachment.image, None);
            self.device.free_memory(attachment.memory, None);
        }
    }

    /// Writes what slot `frame`'s draw reads.
    ///
    /// # Safety
    ///
    /// The GPU must be done with the slot (its fence waited on).
    pub unsafe fn write(&self, frame: usize, uniform: &FrameUniform) {
        unsafe { self.frames[frame].mapped.write(*uniform) };
    }

    /// Records slot `frame`'s draw of `instances` boxes and ground slabs into `framebuffer`, and, given
    /// `warp`'s framebuffer and size, Space Warp's motion vectors and depth, with timestamps around each.
    ///
    /// # Safety
    ///
    /// The slot's fence must have been waited on and reset.
    pub unsafe fn record(&self, frame: usize, framebuffer: vk::Framebuffer, extent: vk::Extent2D, instances: u32, warp: Option<(vk::Framebuffer, vk::Extent2D)>) -> Result<()> {
        let slot = &self.frames[frame];
        let d = &self.device;
        let first = STAMPS * frame as u32;
        unsafe {
            d.begin_command_buffer(slot.command, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT))?;
            d.cmd_reset_query_pool(slot.command, self.queries, first, STAMPS);
            d.cmd_write_timestamp(slot.command, vk::PipelineStageFlags::TOP_OF_PIPE, self.queries, first);
            let clear = [
                vk::ClearValue { color: vk::ClearColorValue { float32: [0.55, 0.68, 0.85, 1.0] } },
                vk::ClearValue { depth_stencil: vk::ClearDepthStencilValue { depth: 0.0, stencil: 0 } },
            ];
            let area = vk::Rect2D { offset: vk::Offset2D::default(), extent };
            d.cmd_begin_render_pass(
                slot.command,
                &vk::RenderPassBeginInfo::default().render_pass(self.render_pass).framebuffer(framebuffer).render_area(area).clear_values(&clear),
                vk::SubpassContents::INLINE,
            );
            d.cmd_set_viewport(slot.command, 0, &[vk::Viewport { x: 0.0, y: 0.0, width: extent.width as f32, height: extent.height as f32, min_depth: 0.0, max_depth: 1.0 }]);
            d.cmd_set_scissor(slot.command, 0, &[area]);
            d.cmd_bind_pipeline(slot.command, vk::PipelineBindPoint::GRAPHICS, self.pipeline);
            d.cmd_bind_descriptor_sets(slot.command, vk::PipelineBindPoint::GRAPHICS, self.layout, 0, &[slot.set], &[]);
            d.cmd_draw(slot.command, 36, instances, 0, 0);
            d.cmd_end_render_pass(slot.command);
            d.cmd_write_timestamp(slot.command, vk::PipelineStageFlags::BOTTOM_OF_PIPE, self.queries, first + 1);
            if let (Some((framebuffer, extent)), Some((pass, pipe))) = (warp, self.warp) {
                let clear = [
                    vk::ClearValue { color: vk::ClearColorValue { float32: [0.0; 4] } },
                    vk::ClearValue { depth_stencil: vk::ClearDepthStencilValue { depth: 0.0, stencil: 0 } },
                ];
                let area = vk::Rect2D { offset: vk::Offset2D::default(), extent };
                d.cmd_begin_render_pass(
                    slot.command,
                    &vk::RenderPassBeginInfo::default().render_pass(pass).framebuffer(framebuffer).render_area(area).clear_values(&clear),
                    vk::SubpassContents::INLINE,
                );
                d.cmd_set_viewport(slot.command, 0, &[vk::Viewport { x: 0.0, y: 0.0, width: extent.width as f32, height: extent.height as f32, min_depth: 0.0, max_depth: 1.0 }]);
                d.cmd_set_scissor(slot.command, 0, &[area]);
                d.cmd_bind_pipeline(slot.command, vk::PipelineBindPoint::GRAPHICS, pipe);
                d.cmd_draw(slot.command, 36, instances, 0, 0);
                d.cmd_end_render_pass(slot.command);
            }
            d.cmd_write_timestamp(slot.command, vk::PipelineStageFlags::BOTTOM_OF_PIPE, self.queries, first + 2);
            d.end_command_buffer(slot.command)?;
        }
        Ok(())
    }

    /// How long the GPU spent on slot `frame`'s eyes' pass and on Space Warp's the last time it ran,
    /// milliseconds, if it has run.
    ///
    /// # Safety
    ///
    /// The slot's fence must have been waited on.
    pub unsafe fn gpu_time(&self, frame: usize) -> Option<(f32, f32)> {
        if !self.frames[frame].timed {
            return None;
        }
        let mut stamps = [0u64; STAMPS as usize];
        unsafe { self.device.get_query_pool_results(self.queries, STAMPS * frame as u32, &mut stamps, vk::QueryResultFlags::TYPE_64).ok()? };
        let ms = |a: u64, b: u64| b.wrapping_sub(a) as f32 * self.timestamp_period * 1e-6;
        Some((ms(stamps[0], stamps[1]), ms(stamps[1], stamps[2])))
    }

    /// Frees everything made in `new`.
    ///
    /// # Safety
    ///
    /// The GPU must be idle.
    pub unsafe fn destroy(self) {
        unsafe {
            let d = &self.device;
            for slot in &self.frames {
                d.destroy_fence(slot.fence, None);
                d.destroy_buffer(slot.buffer, None);
                d.free_memory(slot.memory, None);
            }
            d.destroy_query_pool(self.queries, None);
            d.destroy_command_pool(self.commands, None);
            d.destroy_descriptor_pool(self.pool, None);
            d.destroy_pipeline(self.pipeline, None);
            if let Some((pass, pipe)) = self.warp {
                d.destroy_pipeline(pipe, None);
                d.destroy_render_pass(pass, None);
            }
            d.destroy_pipeline_layout(self.layout, None);
            d.destroy_descriptor_set_layout(self.set_layout, None);
            d.destroy_render_pass(self.render_pass, None);
            d.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }
}

/// The pass: 4× colour and depth that stay in the tile, resolved into the swapchain's image at the
/// end, for both eyes at once, and drawn at the density of the compositor's foveation map when
/// `foveated`. Attachments, in order: the multisampled colour, depth, the swapchain's image, the map.
fn render_pass(device: &ash::Device, foveated: bool) -> Result<vk::RenderPass> {
    let mut attachments = vec![
        vk::AttachmentDescription::default()
            .format(COLOUR_FORMAT)
            .samples(SAMPLES)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL),
        vk::AttachmentDescription::default()
            .format(DEPTH_FORMAT)
            .samples(SAMPLES)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::DONT_CARE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL),
        // The compositor wants the image back as a colour attachment.
        vk::AttachmentDescription::default()
            .format(COLOUR_FORMAT)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::DONT_CARE)
            .store_op(vk::AttachmentStoreOp::STORE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL),
    ];
    if foveated {
        attachments.push(
            vk::AttachmentDescription::default()
                .format(vk::Format::R8G8_UNORM)
                .samples(vk::SampleCountFlags::TYPE_1)
                .load_op(vk::AttachmentLoadOp::LOAD)
                .store_op(vk::AttachmentStoreOp::DONT_CARE)
                .initial_layout(vk::ImageLayout::FRAGMENT_DENSITY_MAP_OPTIMAL_EXT)
                .final_layout(vk::ImageLayout::FRAGMENT_DENSITY_MAP_OPTIMAL_EXT),
        );
    }
    let colour = [vk::AttachmentReference { attachment: 0, layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL }];
    let depth = vk::AttachmentReference { attachment: 1, layout: vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL };
    let resolve = [vk::AttachmentReference { attachment: 2, layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL }];
    let subpass = vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .color_attachments(&colour)
        .depth_stencil_attachment(&depth)
        .resolve_attachments(&resolve);
    // The last frame's pass wrote the same transient attachments: wait for it before writing them again.
    let stages = vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS;
    let writes = vk::AccessFlags::COLOR_ATTACHMENT_WRITE | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE;
    let dependency = vk::SubpassDependency {
        src_subpass: vk::SUBPASS_EXTERNAL,
        dst_subpass: 0,
        src_stage_mask: stages,
        dst_stage_mask: stages,
        src_access_mask: writes,
        dst_access_mask: writes | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_READ,
        ..Default::default()
    };
    let masks = [(1u32 << VIEWS) - 1];
    let mut multiview = vk::RenderPassMultiviewCreateInfo::default().view_masks(&masks).correlation_masks(&masks);
    let mut density = vk::RenderPassFragmentDensityMapCreateInfoEXT::default().fragment_density_map_attachment(vk::AttachmentReference {
        attachment: 3,
        layout: vk::ImageLayout::FRAGMENT_DENSITY_MAP_OPTIMAL_EXT,
    });
    let subpasses = [subpass];
    let dependencies = [dependency];
    let mut info = vk::RenderPassCreateInfo::default().attachments(&attachments).subpasses(&subpasses).dependencies(&dependencies).push_next(&mut multiview);
    if foveated {
        info = info.push_next(&mut density);
    }
    Ok(unsafe { device.create_render_pass(&info, None)? })
}

/// Space Warp's pass, for both eyes at once: the motion vectors and depth at one sample a pixel, both
/// stored for the compositor, which wants them back as attachments.
fn warp_pass(device: &ash::Device, depth_format: vk::Format) -> Result<vk::RenderPass> {
    let attachments = [
        vk::AttachmentDescription::default()
            .format(MOTION_FORMAT)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL),
        vk::AttachmentDescription::default()
            .format(depth_format)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL),
    ];
    let colour = [vk::AttachmentReference { attachment: 0, layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL }];
    let depth = vk::AttachmentReference { attachment: 1, layout: vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL };
    let subpasses = [vk::SubpassDescription::default().pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS).color_attachments(&colour).depth_stencil_attachment(&depth)];
    let stages = vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS;
    let writes = vk::AccessFlags::COLOR_ATTACHMENT_WRITE | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE;
    let dependencies = [vk::SubpassDependency {
        src_subpass: vk::SUBPASS_EXTERNAL,
        dst_subpass: 0,
        src_stage_mask: stages,
        dst_stage_mask: stages,
        src_access_mask: writes,
        dst_access_mask: writes | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_READ,
        ..Default::default()
    }];
    let masks = [(1u32 << VIEWS) - 1];
    let mut multiview = vk::RenderPassMultiviewCreateInfo::default().view_masks(&masks).correlation_masks(&masks);
    let info = vk::RenderPassCreateInfo::default().attachments(&attachments).subpasses(&subpasses).dependencies(&dependencies).push_next(&mut multiview);
    Ok(unsafe { device.create_render_pass(&info, None)? })
}

/// A pipeline drawing the boxes with the entry points `vertex` and `fragment` at `samples` a pixel:
/// reversed depth, back faces culled.
fn pipeline(device: &ash::Device, render_pass: vk::RenderPass, layout: vk::PipelineLayout, vertex: &CStr, fragment: &CStr, samples: vk::SampleCountFlags) -> Result<vk::Pipeline> {
    let module = |name: &CStr| -> Result<vk::ShaderModule> {
        let words = ash::util::read_spv(&mut std::io::Cursor::new(shader(name)?))?;
        Ok(unsafe { device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&words), None)? })
    };
    let (vertex_module, fragment_module) = (module(vertex)?, module(fragment)?);
    unsafe {
        let stages = [
            vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::VERTEX).module(vertex_module).name(vertex),
            vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::FRAGMENT).module(fragment_module).name(fragment),
        ];
        let blend = [vk::PipelineColorBlendAttachmentState::default().color_write_mask(vk::ColorComponentFlags::RGBA)];
        let dynamic = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
        let vertices = vk::PipelineVertexInputStateCreateInfo::default();
        let assembly = vk::PipelineInputAssemblyStateCreateInfo::default().topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let viewport = vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
        let raster = vk::PipelineRasterizationStateCreateInfo::default()
            .polygon_mode(vk::PolygonMode::FILL)
            .cull_mode(vk::CullModeFlags::BACK)
            .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
            .line_width(1.0);
        let multisample = vk::PipelineMultisampleStateCreateInfo::default().rasterization_samples(samples);
        let depth = vk::PipelineDepthStencilStateCreateInfo::default().depth_test_enable(true).depth_write_enable(true).depth_compare_op(vk::CompareOp::GREATER);
        let blending = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend);
        let dynamics = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic);
        let info = vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages)
            .vertex_input_state(&vertices)
            .input_assembly_state(&assembly)
            .viewport_state(&viewport)
            .rasterization_state(&raster)
            .multisample_state(&multisample)
            .depth_stencil_state(&depth)
            .color_blend_state(&blending)
            .dynamic_state(&dynamics)
            .layout(layout)
            .render_pass(render_pass)
            .subpass(0);
        let made = device.create_graphics_pipelines(vk::PipelineCache::null(), &[info], None);
        device.destroy_shader_module(vertex_module, None);
        device.destroy_shader_module(fragment_module, None);
        match made {
            Ok(p) => Ok(p[0]),
            Err((_, e)) => bail!("pipeline: {e}"),
        }
    }
}

/// Whether the physical device offers the Vulkan extension `name`.
///
/// # Safety
///
/// The handles must be valid.
pub unsafe fn has_extension(instance: &ash::Instance, physical: vk::PhysicalDevice, name: &CStr) -> bool {
    unsafe { instance.enumerate_device_extension_properties(physical) }.is_ok_and(|all| all.iter().any(|e| e.extension_name_as_c_str() == Ok(name)))
}
