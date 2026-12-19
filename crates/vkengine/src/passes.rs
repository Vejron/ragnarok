//! The engine's render passes and how its pipelines are made.

use crate::arena::Vertex;
use crate::engine::FigureVertex;
use crate::gpu::{VIEWS, made};
use anyhow::Result;
use ash::vk;
use std::ffi::CStr;

/// The swapchain's colour: 8-bit sRGB, which the compositor reads without a conversion. The shaders
/// tone map before they write it, so nothing wider is ever kept.
pub const COLOUR_FORMAT: vk::Format = vk::Format::R8G8B8A8_SRGB;
/// Depth, as a float for the reversed depth's precision. It is never stored.
pub const DEPTH_FORMAT: vk::Format = vk::Format::D32_SFLOAT;
/// The samples a pixel is drawn with unless the engine is told otherwise (`Config::samples`). They are
/// resolved in the tile at the end of the pass. Two, not four: on the headset four cost 2 ms more of a
/// 9 ms frame at the same eye size (QUEST.md, "Getting more out of the tiled GPU").
pub const SAMPLES: vk::SampleCountFlags = vk::SampleCountFlags::TYPE_2;
/// The shadow map's depth: sixteen bits are enough across the cascade and half the bytes to store.
pub const SHADOW_FORMAT: vk::Format = vk::Format::D16_UNORM;

/// The eyes' pass: colour and depth of `samples` a pixel that stay in the tile, resolved into the
/// swapchain's image at the end, for both eyes at once, and drawn at the density of the compositor's
/// foveation map when `foveated`. Attachments, in order: the multisampled colour, depth, the
/// swapchain's image, the map.
pub fn eyes_pass(device: &ash::Device, samples: vk::SampleCountFlags, foveated: bool) -> Result<vk::RenderPass> {
    let mut attachments = vec![
        vk::AttachmentDescription::default()
            .format(COLOUR_FORMAT)
            .samples(samples)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL),
        vk::AttachmentDescription::default()
            .format(DEPTH_FORMAT)
            .samples(samples)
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
    let subpasses = [vk::SubpassDescription::default().pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS).color_attachments(&colour).depth_stencil_attachment(&depth).resolve_attachments(&resolve)];
    // The last frame's pass wrote the same transient attachments: wait for it before writing them again.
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
    let mut density = vk::RenderPassFragmentDensityMapCreateInfoEXT::default().fragment_density_map_attachment(vk::AttachmentReference { attachment: 3, layout: vk::ImageLayout::FRAGMENT_DENSITY_MAP_OPTIMAL_EXT });
    let mut info = vk::RenderPassCreateInfo::default().attachments(&attachments).subpasses(&subpasses).dependencies(&dependencies).push_next(&mut multiview);
    if foveated {
        info = info.push_next(&mut density);
    }
    Ok(unsafe { device.create_render_pass(&info, None)? })
}

/// The side of the picture a scope shows, texels: its lens is a few hundred pixels across in an eye
/// at the most, and a quarter of a megapixel is a fortieth of what the eyes are.
pub const SCOPE_SIZE: u32 = 512;

/// A scope's pass: what one camera with a narrow view sees of the world, drawn as the eyes' is, in
/// `samples` a pixel that stay in the tile, and resolved into a picture that is stored and left ready
/// to be read on the scope's lens in the eyes' pass. Attachments, in order: the multisampled colour,
/// depth, the picture.
pub fn scope_pass(device: &ash::Device, samples: vk::SampleCountFlags) -> Result<vk::RenderPass> {
    let attachments = [
        vk::AttachmentDescription::default()
            .format(COLOUR_FORMAT)
            .samples(samples)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL),
        vk::AttachmentDescription::default()
            .format(DEPTH_FORMAT)
            .samples(samples)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::DONT_CARE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL),
        vk::AttachmentDescription::default()
            .format(COLOUR_FORMAT)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::DONT_CARE)
            .store_op(vk::AttachmentStoreOp::STORE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL),
    ];
    let colour = [vk::AttachmentReference { attachment: 0, layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL }];
    let depth = vk::AttachmentReference { attachment: 1, layout: vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL };
    let resolve = [vk::AttachmentReference { attachment: 2, layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL }];
    let subpasses = [vk::SubpassDescription::default().pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS).color_attachments(&colour).depth_stencil_attachment(&depth).resolve_attachments(&resolve)];
    let stages = vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS;
    let writes = vk::AccessFlags::COLOR_ATTACHMENT_WRITE | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE;
    let dependencies = [
        // The last frame's eyes read the picture this pass writes again, and its scope wrote the
        // same transient attachments.
        vk::SubpassDependency {
            src_subpass: vk::SUBPASS_EXTERNAL,
            dst_subpass: 0,
            src_stage_mask: stages | vk::PipelineStageFlags::FRAGMENT_SHADER,
            dst_stage_mask: stages,
            src_access_mask: writes | vk::AccessFlags::SHADER_READ,
            dst_access_mask: writes | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_READ,
            ..Default::default()
        },
        vk::SubpassDependency {
            src_subpass: 0,
            dst_subpass: vk::SUBPASS_EXTERNAL,
            src_stage_mask: vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
            dst_stage_mask: vk::PipelineStageFlags::FRAGMENT_SHADER,
            src_access_mask: vk::AccessFlags::COLOR_ATTACHMENT_WRITE,
            dst_access_mask: vk::AccessFlags::SHADER_READ,
            ..Default::default()
        },
    ];
    // One view of the two the shaders can draw: they read the first of each pair the frame gives.
    let masks = [1u32];
    let mut multiview = vk::RenderPassMultiviewCreateInfo::default().view_masks(&masks).correlation_masks(&masks);
    Ok(unsafe { device.create_render_pass(&vk::RenderPassCreateInfo::default().attachments(&attachments).subpasses(&subpasses).dependencies(&dependencies).push_next(&mut multiview), None)? })
}

/// The shadow map's pass: depth only, seen once from the sun, stored and left ready to be read by the
/// eyes' pass.
pub fn shadow_pass(device: &ash::Device) -> Result<vk::RenderPass> {
    let attachments = [vk::AttachmentDescription::default()
        .format(SHADOW_FORMAT)
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(vk::AttachmentLoadOp::CLEAR)
        .store_op(vk::AttachmentStoreOp::STORE)
        .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
        .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
        .final_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
    let depth = vk::AttachmentReference { attachment: 0, layout: vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL };
    let subpasses = [vk::SubpassDescription::default().pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS).depth_stencil_attachment(&depth)];
    let tests = vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS;
    let dependencies = [
        // The last frame's eyes read the map this pass writes again.
        vk::SubpassDependency {
            src_subpass: vk::SUBPASS_EXTERNAL,
            dst_subpass: 0,
            src_stage_mask: vk::PipelineStageFlags::FRAGMENT_SHADER | tests,
            dst_stage_mask: tests,
            src_access_mask: vk::AccessFlags::SHADER_READ | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
            dst_access_mask: vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_READ,
            ..Default::default()
        },
        vk::SubpassDependency {
            src_subpass: 0,
            dst_subpass: vk::SUBPASS_EXTERNAL,
            src_stage_mask: tests,
            dst_stage_mask: vk::PipelineStageFlags::FRAGMENT_SHADER,
            src_access_mask: vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
            dst_access_mask: vk::AccessFlags::SHADER_READ,
            ..Default::default()
        },
    ];
    Ok(unsafe { device.create_render_pass(&vk::RenderPassCreateInfo::default().attachments(&attachments).subpasses(&subpasses).dependencies(&dependencies), None)? })
}

/// What a pipeline is made from.
pub struct Pipeline<'a> {
    pub pass: vk::RenderPass,
    pub layout: vk::PipelineLayout,
    /// The vertex stage's SPIR-V and entry point, and the fragment stage's, which the shadow map has none of.
    pub vertex: (&'a [u8], &'a CStr),
    pub fragment: Option<(&'a [u8], &'a CStr)>,
    pub samples: vk::SampleCountFlags,
    /// Whether it reads the arena's vertices; the sky makes its own triangle.
    pub meshes: bool,
    /// Whether those vertices are a figure's, each with the joints it follows.
    pub skinned: bool,
    /// Whether its vertices' four numbers more are read (`Vertex::extra`), as a building's are.
    pub extra: bool,
    pub cull: vk::CullModeFlags,
    pub depth_write: bool,
    pub depth_compare: vk::CompareOp,
    /// The depth bias a shadow caster is drawn with: constant, and by its slope.
    pub bias: Option<(f32, f32)>,
    pub blend: Blend,
}

/// How what a pipeline draws meets what is there already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blend {
    /// It replaces it.
    Solid,
    /// It replaces as much of each pixel as its alpha says, counted out in the pixel's samples, and
    /// leaves the alpha that is there: the edges of the trees' leaves.
    Covered,
    /// It is laid over it by its alpha, as water is.
    Over,
    /// Its colour comes multiplied by its alpha already and is added to what its alpha leaves of
    /// what is there: the particles, where smoke (some alpha) and light (none) are one draw.
    Multiplied,
}

/// Which vertex attributes the SPIR-V module `code` reads, a bit for each location: its variables
/// that are inputs and have a location.
fn inputs(code: &[u8]) -> u32 {
    let words: Vec<u32> = code.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    let (mut places, mut read) = (std::collections::HashMap::new(), 0);
    let mut at = 5;
    while at < words.len() {
        let (count, op) = ((words[at] >> 16) as usize, words[at] & 0xffff);
        let w = &words[at..at + count.max(1)];
        match op {
            // OpDecorate with Location, and OpVariable of the storage class Input.
            71 if w[2] == 30 => drop(places.insert(w[1], w[3])),
            59 if w[3] == 1 => read |= places.get(&w[2]).map_or(0, |location| 1 << location),
            _ => {}
        }
        at += count.max(1);
    }
    read
}

impl Pipeline<'_> {
    /// Makes it. Faces counter-clockwise from outside are the front: the projection keeps +y up.
    pub fn make(&self, device: &ash::Device) -> Result<vk::Pipeline> {
        let module = |code: &[u8]| -> Result<vk::ShaderModule> {
            let words = ash::util::read_spv(&mut std::io::Cursor::new(code))?;
            Ok(unsafe { device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&words), None)? })
        };
        let vertex_module = module(self.vertex.0)?;
        let fragment_module = self.fragment.map(|(code, _)| module(code)).transpose()?;
        let mut stages = vec![vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::VERTEX).module(vertex_module).name(self.vertex.1)];
        if let (Some(module), Some((_, name))) = (fragment_module, self.fragment) {
            stages.push(vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::FRAGMENT).module(module).name(name));
        }
        let stride = if self.skinned { size_of::<FigureVertex>() } else { size_of::<Vertex>() } as u32;
        let bindings = [vk::VertexInputBindingDescription { binding: 0, stride, input_rate: vk::VertexInputRate::VERTEX }];
        let attributes = [
            vk::VertexInputAttributeDescription { location: 0, binding: 0, format: vk::Format::R32G32B32_SFLOAT, offset: 0 },
            vk::VertexInputAttributeDescription { location: 1, binding: 0, format: vk::Format::R8G8B8A8_SNORM, offset: 12 },
            vk::VertexInputAttributeDescription { location: 2, binding: 0, format: vk::Format::R8G8B8A8_UNORM, offset: 16 },
            // A figure's joints and weights come after the whole of a mesh's vertex.
            vk::VertexInputAttributeDescription { location: 3, binding: 0, format: vk::Format::R8G8B8A8_UINT, offset: size_of::<Vertex>() as u32 },
            vk::VertexInputAttributeDescription { location: 4, binding: 0, format: vk::Format::R8G8B8A8_UNORM, offset: size_of::<Vertex>() as u32 + 4 },
            // A figure's `Vertex::extra`: where it is in the picture it is painted from, and which layer
            // of them (`models::SKINNED`, `models::BARE`).
            vk::VertexInputAttributeDescription { location: 5, binding: 0, format: vk::Format::R16G16_UNORM, offset: 20 },
            vk::VertexInputAttributeDescription { location: 6, binding: 0, format: vk::Format::R16_UINT, offset: 24 },
        ];
        // A mesh's vertex ends in four numbers of 16 bits (`Vertex::extra`), where a figure's has
        // the joints it follows and their weights.
        let extra = [attributes[0], attributes[1], attributes[2], vk::VertexInputAttributeDescription { location: 3, binding: 0, format: vk::Format::R16G16B16A16_UINT, offset: 20 }];
        // Only what the vertex shader reads: the compiler leaves out what a shader does not use.
        let read = inputs(self.vertex.0);
        let attributes: Vec<_> = if self.skinned { &attributes[..] } else { &extra[..if self.extra { 4 } else { 3 }] }.iter().filter(|a| read & (1 << a.location) != 0).copied().collect();
        let mut vertices = vk::PipelineVertexInputStateCreateInfo::default();
        if self.meshes {
            vertices = vertices.vertex_binding_descriptions(&bindings).vertex_attribute_descriptions(&attributes);
        }
        let blend = [vk::PipelineColorBlendAttachmentState::default()
            .color_write_mask(if self.blend == Blend::Covered { vk::ColorComponentFlags::R | vk::ColorComponentFlags::G | vk::ColorComponentFlags::B } else { vk::ColorComponentFlags::RGBA })
            .blend_enable(matches!(self.blend, Blend::Over | Blend::Multiplied))
            .src_color_blend_factor(if self.blend == Blend::Multiplied { vk::BlendFactor::ONE } else { vk::BlendFactor::SRC_ALPHA })
            .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
            .color_blend_op(vk::BlendOp::ADD)
            .src_alpha_blend_factor(vk::BlendFactor::ONE)
            .dst_alpha_blend_factor(vk::BlendFactor::ONE)
            .alpha_blend_op(vk::BlendOp::MAX)];
        let dynamic = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
        let assembly = vk::PipelineInputAssemblyStateCreateInfo::default().topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let viewport = vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
        let (constant, slope) = self.bias.unwrap_or_default();
        let raster = vk::PipelineRasterizationStateCreateInfo::default()
            .polygon_mode(vk::PolygonMode::FILL)
            .cull_mode(self.cull)
            .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
            .depth_bias_enable(self.bias.is_some())
            .depth_bias_constant_factor(constant)
            .depth_bias_slope_factor(slope)
            .line_width(1.0);
        let multisample = vk::PipelineMultisampleStateCreateInfo::default().rasterization_samples(self.samples).alpha_to_coverage_enable(self.blend == Blend::Covered);
        let depth = vk::PipelineDepthStencilStateCreateInfo::default().depth_test_enable(true).depth_write_enable(self.depth_write).depth_compare_op(self.depth_compare);
        let mut blending = vk::PipelineColorBlendStateCreateInfo::default();
        if self.fragment.is_some() {
            blending = blending.attachments(&blend);
        }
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
            .layout(self.layout)
            .render_pass(self.pass)
            .subpass(0);
        let pipeline = unsafe { device.create_graphics_pipelines(vk::PipelineCache::null(), &[info], None) };
        unsafe {
            device.destroy_shader_module(vertex_module, None);
            if let Some(module) = fragment_module {
                device.destroy_shader_module(module, None);
            }
        }
        made(pipeline, "pipeline")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// The sum POSIX `cksum` prints for `bytes`.
    fn cksum(bytes: &[u8]) -> u32 {
        let mut crc = 0u32;
        let mut feed = |byte: u8| {
            crc ^= u32::from(byte) << 24;
            for _ in 0..8 {
                crc = if crc & 0x8000_0000 != 0 { (crc << 1) ^ 0x04c1_1db7 } else { crc << 1 };
            }
        };
        bytes.iter().copied().for_each(&mut feed);
        let mut length = bytes.len();
        while length > 0 {
            feed(length as u8);
            length >>= 8;
        }
        !crc
    }

    #[test]
    fn the_compiled_shaders_are_made_from_the_sources_as_they_stand() {
        assert_eq!(cksum(b"123456789"), 930_766_865, "as `cksum` has it");
        for shaders in ["src/shaders", "../quest/src/shaders"] {
            let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(shaders);
            let mut sources = Vec::new();
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().is_none_or(|e| e != "slang") {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                sources.push(format!("{} {} {}", cksum(text.as_bytes()), text.len(), path.file_name().unwrap().to_str().unwrap()));
                // Every entry point, the function after a `[shader("...")]`, has its module.
                let mut lines = text.lines();
                while let Some(line) = lines.next() {
                    if line.starts_with("[shader(\"") {
                        let named = lines.find(|line| !line.starts_with('[')).unwrap();
                        let name = named.split_whitespace().nth(1).unwrap().split('(').next().unwrap();
                        assert!(dir.join(format!("{name}.generated.spv")).exists(), "{name} of {shaders} is not compiled: run scripts/gen-slang.sh");
                    }
                }
            }
            sources.sort_by(|a, b| a.rsplit(' ').next().cmp(&b.rsplit(' ').next()));
            let listed = std::fs::read_to_string(dir.join("sources.generated.txt")).unwrap();
            assert_eq!(listed.lines().collect::<Vec<_>>(), sources, "a shader of {shaders} has changed since it was compiled: run scripts/gen-slang.sh");
        }
    }

    #[test]
    fn a_pipeline_is_fed_only_what_its_vertex_shader_reads() {
        assert_eq!(inputs(include_bytes!("shaders/sky_vs.generated.spv")), 0, "the sky's triangle is made from its corners' numbers");
        assert_eq!(inputs(include_bytes!("shaders/shadow_vs.generated.spv")), 0b1, "a caster's place alone");
        assert_eq!(inputs(include_bytes!("shaders/terrain_vs.generated.spv")), 0b11, "the ground's place and normal: its colour is a texture's");
        assert_eq!(inputs(include_bytes!("shaders/figure_vs.generated.spv")), 0b111_1111, "all of a figure's vertex");
    }
}
