//! Application Space Warp (`XR_FB_space_warp`): with it on, the game draws at half the display's rate
//! and the compositor makes up every other frame from the last one, moved by the head's pose and by
//! motion vectors the game draws in a small pass of its own, with that pass's depth.

use crate::gpu::{Gpu, MOTION_FORMAT, VIEWS};
use crate::maths::NEAR;
use anyhow::{Context, Result};
use ash::vk::{self, Handle};
use openxr as xr;
use std::collections::HashMap;

/// The size the runtime wants Space Warp's motion vectors and depth drawn at, for each eye.
pub fn recommended_size(instance: &xr::Instance, system: xr::SystemId) -> Result<vk::Extent2D> {
    let mut warp = xr::sys::SystemSpaceWarpPropertiesFB {
        ty: xr::sys::SystemSpaceWarpPropertiesFB::TYPE,
        next: std::ptr::null_mut(),
        recommended_motion_vector_image_rect_width: 0,
        recommended_motion_vector_image_rect_height: 0,
    };
    // SAFETY: an all-zero XrSystemProperties is valid once its type and chain are set.
    let mut properties: xr::sys::SystemProperties = unsafe { std::mem::zeroed() };
    properties.ty = xr::sys::SystemProperties::TYPE;
    properties.next = (&raw mut warp).cast();
    let result = unsafe { (instance.fp().get_system_properties)(instance.as_raw(), system, &mut properties) };
    if result.into_raw() < 0 {
        anyhow::bail!("xrGetSystemProperties: {result:?}");
    }
    Ok(vk::Extent2D { width: warp.recommended_motion_vector_image_rect_width, height: warp.recommended_motion_vector_image_rect_height })
}

/// The first depth format the runtime takes for a swapchain, among those Space Warp's pass can draw.
pub fn depth_format(session: &xr::Session<xr::Vulkan>) -> Result<vk::Format> {
    let offered = session.enumerate_swapchain_formats()?;
    [vk::Format::D32_SFLOAT, vk::Format::D24_UNORM_S8_UINT, vk::Format::D16_UNORM]
        .into_iter()
        .find(|f| offered.contains(&(f.as_raw() as u32)))
        .context("no depth format for Space Warp")
}

/// Space Warp's two swapchains, motion vectors and depth, both eyes in two layers each, and the
/// framebuffers drawing into a pair of their images.
pub struct WarpTarget {
    pub motion: xr::Swapchain<xr::Vulkan>,
    pub depth: xr::Swapchain<xr::Vulkan>,
    pub extent: vk::Extent2D,
    motion_views: Vec<vk::ImageView>,
    depth_views: Vec<vk::ImageView>,
    /// By the pair of image indices: the two swapchains hand out their images on their own.
    framebuffers: HashMap<(usize, usize), vk::Framebuffer>,
}

impl WarpTarget {
    /// Both swapchains at `extent`, depth in `depth_format`.
    ///
    /// # Safety
    ///
    /// `gpu` must have made Space Warp's pass for `depth_format`.
    pub unsafe fn new(gpu: &Gpu, session: &xr::Session<xr::Vulkan>, extent: vk::Extent2D, depth_format: vk::Format) -> Result<Self> {
        let make = |format: vk::Format, usage: xr::SwapchainUsageFlags| {
            session.create_swapchain(&xr::SwapchainCreateInfo {
                create_flags: xr::SwapchainCreateFlags::EMPTY,
                usage_flags: usage,
                format: format.as_raw() as u32,
                sample_count: 1,
                width: extent.width,
                height: extent.height,
                face_count: 1,
                array_size: VIEWS,
                mip_count: 1,
            })
        };
        let motion = make(MOTION_FORMAT, xr::SwapchainUsageFlags::COLOR_ATTACHMENT)?;
        let depth = make(depth_format, xr::SwapchainUsageFlags::DEPTH_STENCIL_ATTACHMENT)?;
        let aspect = if depth_format == vk::Format::D24_UNORM_S8_UINT { vk::ImageAspectFlags::DEPTH | vk::ImageAspectFlags::STENCIL } else { vk::ImageAspectFlags::DEPTH };
        let mut motion_views = Vec::new();
        for image in motion.enumerate_images()? {
            motion_views.push(unsafe { gpu.array_view(vk::Image::from_raw(image), MOTION_FORMAT, vk::ImageAspectFlags::COLOR)? });
        }
        let mut depth_views = Vec::new();
        for image in depth.enumerate_images()? {
            depth_views.push(unsafe { gpu.array_view(vk::Image::from_raw(image), depth_format, aspect)? });
        }
        log::info!("space warp {}×{}, depth {depth_format:?}", extent.width, extent.height);
        Ok(Self { motion, depth, extent, motion_views, depth_views, framebuffers: HashMap::new() })
    }

    /// The framebuffer drawing into motion image `m` and depth image `d`, made the first time it is asked for.
    pub fn framebuffer(&mut self, gpu: &Gpu, m: usize, d: usize) -> Result<vk::Framebuffer> {
        if let Some(&framebuffer) = self.framebuffers.get(&(m, d)) {
            return Ok(framebuffer);
        }
        let (pass, _) = gpu.warp.context("no Space Warp pass")?;
        let attachments = [self.motion_views[m], self.depth_views[d]];
        let framebuffer = unsafe {
            gpu.device.create_framebuffer(
                &vk::FramebufferCreateInfo::default().render_pass(pass).attachments(&attachments).width(self.extent.width).height(self.extent.height).layers(1),
                None,
            )?
        };
        self.framebuffers.insert((m, d), framebuffer);
        Ok(framebuffer)
    }

    /// What eye `eye`'s projection view carries for the compositor: where its motion vectors and depth
    /// are, and how its depth reads. Depth is reversed with no far plane, so 0 is infinitely far
    /// (`near_z`, the distance at `min_depth`) and 1 is at `NEAR` (`far_z`).
    pub fn info(&self, eye: u32) -> xr::sys::CompositionLayerSpaceWarpInfoFB {
        let rect = xr::Rect2Di { offset: xr::Offset2Di { x: 0, y: 0 }, extent: xr::Extent2Di { width: self.extent.width as i32, height: self.extent.height as i32 } };
        let sub = |swapchain: &xr::Swapchain<xr::Vulkan>| xr::sys::SwapchainSubImage { swapchain: swapchain.as_raw(), image_rect: rect, image_array_index: eye };
        xr::sys::CompositionLayerSpaceWarpInfoFB {
            ty: xr::sys::CompositionLayerSpaceWarpInfoFB::TYPE,
            next: std::ptr::null(),
            layer_flags: xr::sys::CompositionLayerSpaceWarpInfoFlagsFB::EMPTY,
            motion_vector_sub_image: sub(&self.motion),
            // The game's space does not move under the player: the locomotion comes later.
            app_space_delta_pose: xr::Posef::IDENTITY,
            depth_sub_image: sub(&self.depth),
            min_depth: 0.0,
            max_depth: 1.0,
            near_z: f32::INFINITY,
            far_z: NEAR,
        }
    }

    /// Frees what `new` made. The GPU must be idle.
    ///
    /// # Safety
    ///
    /// The GPU must be done with the images.
    pub unsafe fn destroy(self, gpu: &Gpu) {
        unsafe {
            for framebuffer in self.framebuffers.into_values() {
                gpu.device.destroy_framebuffer(framebuffer, None);
            }
            for view in self.motion_views.into_iter().chain(self.depth_views) {
                gpu.device.destroy_image_view(view, None);
            }
        }
    }
}
