//! The trunks' barks, worked out once into a texture the trees' shader reads (`shaders/tree.slang`):
//! worked out for every pixel of every trunk in sight, the bark cost the headset's GPU a fifth of a
//! frame in a forest, nearly all of it on trunks too far off to show much of it. A compute shader
//! (`shaders/bark_bake.slang`) runs the same bark the trees' shader works out from close by, a layer
//! for each bark, and the smaller levels are made by halving.

use crate::gpu::{Gpu, Image, made};
use anyhow::Result;
use ash::vk;

/// The texels round and up a layer: `BARK_TILE` of `shaders/bark.slang` at about 2 mm a texel.
pub const WIDTH: u32 = 256;
pub const HEIGHT: u32 = 1024;
/// The layers: a pine's bark, a birch's from its foot up, and a birch's above that.
pub const LAYERS: u32 = 3;
const FORMAT: vk::Format = vk::Format::R16G16B16A16_SFLOAT;

/// `bark_bake_cs` of `shaders/bark_bake.slang`, as `scripts/gen-slang.sh` compiled it.
const BAKE: &[u8] = include_bytes!("shaders/bark_bake_cs.generated.spv");

/// The levels' sizes, largest first, down to one texel across.
fn levels() -> Vec<(u32, u32)> {
    crate::engine::mip_sizes(HEIGHT).into_iter().map(|down| ((down * WIDTH / HEIGHT).max(1), down)).collect()
}

/// The barks' texture and what works it out.
pub struct Gear {
    /// Every layer with its levels, and a view of the largest level of them all, to write.
    pub barks: Image,
    top: vk::ImageView,
    set_layout: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    set: vk::DescriptorSet,
    pipeline: vk::Pipeline,
}

impl Gear {
    /// Makes it, with its set of descriptors from `pool`.
    ///
    /// # Safety
    ///
    /// The device must be valid and have `gpu::core` on.
    pub unsafe fn new(gpu: &Gpu, pool: vk::DescriptorPool) -> Result<Self> {
        unsafe {
            let d = &gpu.device;
            let barks = gpu.image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(FORMAT)
                    .extent(vk::Extent3D { width: WIDTH, height: HEIGHT, depth: 1 })
                    .mip_levels(levels().len() as u32)
                    .array_layers(LAYERS)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::TRANSFER_SRC | vk::ImageUsageFlags::TRANSFER_DST),
                false,
                vk::ImageViewType::TYPE_2D_ARRAY,
                vk::ImageAspectFlags::COLOR,
            )?;
            let largest = vk::ImageSubresourceRange { aspect_mask: vk::ImageAspectFlags::COLOR, base_mip_level: 0, level_count: 1, base_array_layer: 0, layer_count: LAYERS };
            let top = d.create_image_view(&vk::ImageViewCreateInfo::default().image(barks.image).view_type(vk::ImageViewType::TYPE_2D_ARRAY).format(FORMAT).subresource_range(largest), None)?;
            let bindings = [vk::DescriptorSetLayoutBinding::default().binding(0).descriptor_type(vk::DescriptorType::STORAGE_IMAGE).descriptor_count(1).stage_flags(vk::ShaderStageFlags::COMPUTE)];
            let set_layout = d.create_descriptor_set_layout(&vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings), None)?;
            let layout = d.create_pipeline_layout(&vk::PipelineLayoutCreateInfo::default().set_layouts(&[set_layout]), None)?;
            let set = d.allocate_descriptor_sets(&vk::DescriptorSetAllocateInfo::default().descriptor_pool(pool).set_layouts(&[set_layout]))?[0];
            let shown = [vk::DescriptorImageInfo { sampler: vk::Sampler::null(), image_view: top, image_layout: vk::ImageLayout::GENERAL }];
            d.update_descriptor_sets(&[vk::WriteDescriptorSet::default().dst_set(set).dst_binding(0).descriptor_type(vk::DescriptorType::STORAGE_IMAGE).image_info(&shown)], &[]);
            let words = ash::util::read_spv(&mut std::io::Cursor::new(BAKE))?;
            let module = d.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&words), None)?;
            let stage = vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::COMPUTE).module(module).name(c"bark_bake_cs");
            let result = d.create_compute_pipelines(vk::PipelineCache::null(), &[vk::ComputePipelineCreateInfo::default().stage(stage).layout(layout)], None);
            d.destroy_shader_module(module, None);
            let pipeline = made(result, "compute pipeline")?;
            Ok(Self { barks, top, set_layout, layout, set, pipeline })
        }
    }

    /// Records the working out of the barks: the largest level of every layer, then each level from
    /// the one above it, each texel the mean of four, and all of it left to be read.
    ///
    /// # Safety
    ///
    /// `command` must be recording outside a pass, and this must be the first use of the texture.
    pub unsafe fn bake(&self, d: &ash::Device, command: vk::CommandBuffer) {
        let moved = |base: u32, count: u32, from: vk::ImageLayout, to: vk::ImageLayout, before: vk::PipelineStageFlags, after: vk::PipelineStageFlags| {
            let access = |layout: vk::ImageLayout| match layout {
                vk::ImageLayout::UNDEFINED => vk::AccessFlags::empty(),
                vk::ImageLayout::TRANSFER_DST_OPTIMAL => vk::AccessFlags::TRANSFER_WRITE,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL => vk::AccessFlags::TRANSFER_READ,
                vk::ImageLayout::GENERAL => vk::AccessFlags::SHADER_WRITE,
                _ => vk::AccessFlags::SHADER_READ,
            };
            let barrier = [vk::ImageMemoryBarrier::default()
                .image(self.barks.image)
                .subresource_range(vk::ImageSubresourceRange { aspect_mask: vk::ImageAspectFlags::COLOR, base_mip_level: base, level_count: count, base_array_layer: 0, layer_count: LAYERS })
                .old_layout(from)
                .new_layout(to)
                .src_access_mask(access(from))
                .dst_access_mask(access(to))
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)];
            unsafe { d.cmd_pipeline_barrier(command, before, after, vk::DependencyFlags::empty(), &[], &[], &barrier) };
        };
        let (start, compute, transfer, fragment) = (vk::PipelineStageFlags::TOP_OF_PIPE, vk::PipelineStageFlags::COMPUTE_SHADER, vk::PipelineStageFlags::TRANSFER, vk::PipelineStageFlags::FRAGMENT_SHADER);
        let (unset, read, written, source, target) = (vk::ImageLayout::UNDEFINED, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL, vk::ImageLayout::GENERAL, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, vk::ImageLayout::TRANSFER_DST_OPTIMAL);
        let levels = levels();
        unsafe {
            moved(0, 1, unset, written, start, compute);
            d.cmd_bind_pipeline(command, vk::PipelineBindPoint::COMPUTE, self.pipeline);
            d.cmd_bind_descriptor_sets(command, vk::PipelineBindPoint::COMPUTE, self.layout, 0, &[self.set], &[]);
            d.cmd_dispatch(command, WIDTH.div_ceil(8), HEIGHT.div_ceil(8), 1);
            moved(0, 1, written, source, compute, transfer);
            for level in 1..levels.len() {
                moved(level as u32, 1, unset, target, start, transfer);
                let side = |level: usize| [vk::Offset3D::default(), vk::Offset3D { x: levels[level].0 as i32, y: levels[level].1 as i32, z: 1 }];
                let layers = |level: usize| vk::ImageSubresourceLayers { aspect_mask: vk::ImageAspectFlags::COLOR, mip_level: level as u32, base_array_layer: 0, layer_count: LAYERS };
                let region = vk::ImageBlit { src_subresource: layers(level - 1), src_offsets: side(level - 1), dst_subresource: layers(level), dst_offsets: side(level) };
                d.cmd_blit_image(command, self.barks.image, source, self.barks.image, target, &[region], vk::Filter::LINEAR);
                moved(level as u32, 1, target, source, transfer, transfer);
            }
            moved(0, levels.len() as u32, source, read, transfer, fragment);
        }
    }

    /// Frees it. Its set of descriptors goes with the pool it came from.
    ///
    /// # Safety
    ///
    /// The GPU must be idle.
    pub unsafe fn destroy(self, gpu: &Gpu) {
        unsafe {
            let d = &gpu.device;
            d.destroy_pipeline(self.pipeline, None);
            d.destroy_pipeline_layout(self.layout, None);
            d.destroy_descriptor_set_layout(self.set_layout, None);
            d.destroy_image_view(self.top, None);
            gpu.free_image(self.barks);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_texel_is_about_two_millimetres_of_the_shaders_tile() {
        let tile = include_str!("shaders/bark.slang").lines().find(|line| line.starts_with("static const float2 BARK_TILE = ")).expect("the tile");
        assert_eq!(tile, "static const float2 BARK_TILE = float2(0.48, 2.4);");
        assert!(0.48 / (WIDTH as f32) < 0.0025 && 2.4 / (HEIGHT as f32) < 0.0025);
    }

    #[test]
    fn the_levels_halve_down_to_one_texel() {
        let levels = levels();
        assert_eq!(levels[0], (WIDTH, HEIGHT));
        assert_eq!(*levels.last().expect("a level"), (1, 1));
        assert!(levels.windows(2).all(|pair| pair[1].1 == pair[0].1 / 2 && pair[1].0 == (pair[0].0 / 2).max(1)));
    }
}
