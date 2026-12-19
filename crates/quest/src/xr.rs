//! What every mode of the app does with OpenXR: the Vulkan device made through the runtime, the eyes'
//! swapchain with its foveation maps, the foveation level, the display's rate and the buttons.

use anyhow::{Context, Result, bail};
use ash::vk::{self, Handle};
use openxr as xr;
use xr::sys::Handle as _;

pub const VIEW_TYPE: xr::ViewConfigurationType = xr::ViewConfigurationType::PRIMARY_STEREO;
/// Both eyes, in the two layers of every swapchain image.
const VIEWS: u32 = 2;
/// The refresh rate asked of the display, hertz.
pub const REFRESH: f32 = 90.0;
/// The foveation settings A steps through.
pub const FOVEATIONS: [(xr::FoveationLevelFB, bool, &str); 5] = [
    (xr::FoveationLevelFB::NONE, false, "off"),
    (xr::FoveationLevelFB::LOW, false, "low"),
    (xr::FoveationLevelFB::MEDIUM, false, "medium"),
    (xr::FoveationLevelFB::HIGH, false, "high"),
    (xr::FoveationLevelFB::HIGH, true, "high+dynamic"),
];

/// Fails with the OpenXR result if a raw call failed.
pub fn check(result: xr::sys::Result) -> Result<()> {
    if result.into_raw() < 0 {
        bail!("OpenXR: {result:?}");
    }
    Ok(())
}

/// What a foveation map's handle still holds if the runtime never wrote it.
const UNTOUCHED: u64 = 0xdead;

/// The runtime made a foveated swapchain but handed out no density map for its images.
#[derive(Debug)]
pub struct NoMap;

impl std::fmt::Display for NoMap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the runtime gave no foveation map")
    }
}

impl std::error::Error for NoMap {}

/// The OpenXR instance with what the app uses of the runtime turned on, whether the runtime foveates
/// by a fragment density map, and whether it has Space Warp.
///
/// # Errors
///
/// Fails if there is no OpenXR loader, or the runtime has no Vulkan.
pub fn instance<P: xr::PlatformInfo>(platform: &P) -> Result<(xr::Instance, bool, bool)> {
    let entry = unsafe { xr::Entry::load(platform) }.context("no OpenXR loader")?;
    let available = entry.enumerate_extensions()?;
    if !available.khr_vulkan_enable2 {
        bail!("the runtime has no Vulkan");
    }
    let mut wanted = xr::ExtensionSet::default();
    wanted.khr_vulkan_enable2 = true;
    #[cfg(target_os = "android")]
    {
        wanted.khr_android_create_instance = true;
    }
    wanted.fb_display_refresh_rate = available.fb_display_refresh_rate;
    wanted.ext_performance_settings = available.ext_performance_settings;
    let foveation = available.fb_foveation && available.fb_foveation_configuration && available.fb_foveation_vulkan && available.fb_swapchain_update_state;
    wanted.fb_foveation = foveation;
    wanted.fb_foveation_configuration = foveation;
    wanted.fb_foveation_vulkan = foveation;
    wanted.fb_swapchain_update_state = foveation;
    wanted.fb_space_warp = available.fb_space_warp;
    // The eyes' images kept at the foveation map's density, and the GPU's tiles told to the runtime.
    wanted.meta_vulkan_swapchain_create_info = foveation && available.meta_vulkan_swapchain_create_info;
    wanted.meta_tile_properties_hint = available.meta_tile_properties_hint;
    // Under OpenXR 1.0 the Quest's runtime (v210) makes the foveated swapchain but never fills in its
    // density maps; under 1.1 it does.
    let app = xr::ApplicationInfo { application_name: "Ragnarok", application_version: 0, engine_name: "Ragnarok", engine_version: 0, api_version: xr::Version::new(1, 1, 0) };
    let instance = entry.create_instance(&app, &wanted, &[], platform)?;
    let props = instance.properties()?;
    log::info!("OpenXR runtime {} {}", props.runtime_name, props.runtime_version);
    Ok((instance, foveation, available.fb_space_warp))
}

/// The eyes' swapchain: its images, and each one's foveation map when it is foveated.
pub struct EyeSwapchain {
    pub swapchain: xr::Swapchain<xr::Vulkan>,
    pub images: Vec<vk::Image>,
    /// A fragment density map for each image; empty when not foveated.
    pub maps: Vec<vk::Image>,
    pub map_size: vk::Extent2D,
}

/// A swapchain of both eyes at `extent` in `format`, with a fragment density map for each image when
/// `foveated`, its images subsampled (`VK_IMAGE_CREATE_SUBSAMPLED_BIT_EXT`) when `subsampled` as
/// well. Fails with `NoMap` if the runtime then hands out no maps.
///
/// # Safety
///
/// The session's device must have the fragment density map turned on when `foveated`, and the
/// instance `XR_META_vulkan_swapchain_create_info` when `subsampled`.
pub unsafe fn eye_swapchain(session: &xr::Session<xr::Vulkan>, extent: vk::Extent2D, format: vk::Format, foveated: bool, subsampled: bool) -> Result<EyeSwapchain> {
    let instance = session.instance();
    unsafe {
        let mut flags = xr::sys::VulkanSwapchainCreateInfoMETA {
            ty: xr::sys::VulkanSwapchainCreateInfoMETA::TYPE,
            next: std::ptr::null(),
            additional_create_flags: u64::from(vk::ImageCreateFlags::SUBSAMPLED_EXT.as_raw()),
            additional_usage_flags: 0,
        };
        let mut foveation = xr::sys::SwapchainCreateInfoFoveationFB {
            ty: xr::sys::SwapchainCreateInfoFoveationFB::TYPE,
            next: if subsampled { (&raw mut flags).cast() } else { std::ptr::null_mut() },
            flags: xr::sys::SwapchainCreateFoveationFlagsFB::FRAGMENT_DENSITY_MAP,
        };
        let info = xr::sys::SwapchainCreateInfo {
            ty: xr::sys::SwapchainCreateInfo::TYPE,
            next: if foveated { (&raw mut foveation).cast() } else { std::ptr::null() },
            create_flags: xr::SwapchainCreateFlags::EMPTY,
            usage_flags: xr::SwapchainUsageFlags::COLOR_ATTACHMENT,
            format: i64::from(format.as_raw()),
            sample_count: 1,
            width: extent.width,
            height: extent.height,
            face_count: 1,
            array_size: VIEWS,
            mip_count: 1,
        };
        let mut handle = xr::sys::Swapchain::NULL;
        check((instance.fp().create_swapchain)(session.as_raw(), &info, &mut handle))?;
        let swapchain = xr::Swapchain::<xr::Vulkan>::from_raw(session.clone(), handle);

        // The images, with each one's foveation map chained on.
        let enumerate = instance.fp().enumerate_swapchain_images;
        let mut count = 0;
        check(enumerate(handle, 0, &mut count, std::ptr::null_mut()))?;
        let mut maps = vec![xr::sys::SwapchainImageFoveationVulkanFB { ty: xr::sys::SwapchainImageFoveationVulkanFB::TYPE, next: std::ptr::null_mut(), image: UNTOUCHED, width: 0, height: 0 }; count as usize];
        let mut images: Vec<_> = maps
            .iter_mut()
            .map(|map| xr::sys::SwapchainImageVulkanKHR {
                ty: xr::sys::SwapchainImageVulkanKHR::TYPE,
                next: if foveated { (map as *mut xr::sys::SwapchainImageFoveationVulkanFB).cast() } else { std::ptr::null_mut() },
                image: 0,
            })
            .collect();
        check(enumerate(handle, count, &mut count, images.as_mut_ptr().cast()))?;
        if foveated && maps.iter().any(|m| m.image == 0 || m.image == UNTOUCHED) {
            return Err(NoMap.into());
        }
        let map_size = maps.first().map_or(vk::Extent2D::default(), |m| vk::Extent2D { width: m.width, height: m.height });
        Ok(EyeSwapchain {
            swapchain,
            images: images.iter().map(|image| vk::Image::from_raw(image.image)).collect(),
            maps: if foveated { maps.iter().map(|map| vk::Image::from_raw(map.image)).collect() } else { Vec::new() },
            map_size,
        })
    }
}

/// Sets the swapchain's foveation to `level`, if the runtime foveates.
pub fn foveate(session: &xr::Session<xr::Vulkan>, swapchain: &xr::Swapchain<xr::Vulkan>, (level, dynamic, _): (xr::FoveationLevelFB, bool, &str)) -> Result<()> {
    let Some(update) = session.instance().exts().fb_swapchain_update_state.as_ref() else { return Ok(()) };
    let profile = session.create_foveation_profile(Some(xr::FoveationLevelProfile {
        level,
        vertical_offset: 0.0,
        dynamic: if dynamic { xr::FoveationDynamicFB::LEVEL_ENABLED } else { xr::FoveationDynamicFB::DISABLED },
    }))?;
    let state = xr::sys::SwapchainStateFoveationFB {
        ty: xr::sys::SwapchainStateFoveationFB::TYPE,
        next: std::ptr::null_mut(),
        flags: xr::sys::SwapchainStateFoveationFlagsFB::EMPTY,
        profile: profile.as_raw(),
    };
    check(unsafe { (update.update_swapchain)(swapchain.as_raw(), (&raw const state).cast()) })
}

/// A button on the controllers, read for its presses.
pub struct Button(pub xr::Action<bool>);

impl Button {
    /// Whether it went down since the last sync.
    pub fn pressed(&self, session: &xr::Session<xr::Vulkan>) -> bool {
        self.0.state(session, xr::Path::NULL).is_ok_and(|s| s.is_active && s.changed_since_last_sync && s.current_state)
    }
}

/// Asks for the display's refresh rate and the CPU's and GPU's sustained clocks, as far as the runtime
/// offers them.
pub fn settle(instance: &xr::Instance, session: &xr::Session<xr::Vulkan>, refresh: f32) {
    if instance.exts().fb_display_refresh_rate.is_some() {
        let rates = session.enumerate_display_refresh_rates().unwrap_or_default();
        log::info!("refresh rates {rates:?}");
        if rates.contains(&refresh)
            && let Err(e) = session.request_display_refresh_rate(refresh)
        {
            log::warn!("refresh rate: {e}");
        }
    }
    if let Some(perf) = instance.exts().ext_performance_settings.as_ref() {
        for domain in [xr::sys::PerfSettingsDomainEXT::CPU, xr::sys::PerfSettingsDomainEXT::GPU] {
            let result = unsafe { (perf.perf_settings_set_performance_level)(session.as_raw(), domain, xr::sys::PerfSettingsLevelEXT::SUSTAINED_HIGH) };
            if result.into_raw() < 0 {
                log::warn!("performance level {domain:?}: {result:?}");
            }
        }
    }
}

/// The Vulkan instance and device the runtime made.
pub struct Device {
    pub instance: ash::Instance,
    pub physical: vk::PhysicalDevice,
    pub device: ash::Device,
    pub queue_family: u32,
    /// Whether the fragment density map is turned on, for foveation.
    pub foveated: bool,
    /// Whether images of both eyes' two layers can be subsampled (the second density map extension
    /// is on and takes that many layers).
    pub subsamples: bool,
    /// Whether `VK_QCOM_tile_properties` is on, which says how big the GPU's tiles are.
    pub tiles: bool,
    /// Whether `VK_QCOM_multiview_per_view_render_areas` is on, by which each eye is drawn into a
    /// part of the image of its own.
    pub areas: bool,
}

/// The Vulkan instance and device, made through the runtime so they carry what it needs, for
/// `vkengine::gpu::VULKAN` with its `core` and, when `foveation`, the fragment density map, and what the engine draws with (`vkengine::gpu::features`).
///
/// # Safety
///
/// `system` must be a system of `instance`.
pub unsafe fn device(instance: &xr::Instance, system: xr::SystemId, foveation: bool) -> Result<Device> {
    unsafe {
        let entry = ash::Entry::load()?;
        let get_proc = entry.static_fn().get_instance_proc_addr;
        let get_proc = std::mem::transmute::<vk::PFN_vkGetInstanceProcAddr, xr::sys::platform::VkGetInstanceProcAddr>(get_proc);
        let app = vk::ApplicationInfo::default().api_version(vkengine::gpu::VULKAN);
        let create = vk::InstanceCreateInfo::default().application_info(&app);
        let raw = instance
            .create_vulkan_instance(system, get_proc, (&raw const create).cast())?
            .map_err(vk::Result::from_raw)?;
        let vk_instance = ash::Instance::load(entry.static_fn(), vk::Instance::from_raw(raw as _));
        let physical = vk::PhysicalDevice::from_raw(instance.vulkan_graphics_device(system, vk_instance.handle().as_raw() as _)? as _);
        let properties = vk_instance.get_physical_device_properties(physical);
        log::info!("GPU {:?}, Vulkan {}.{}", properties.device_name_as_c_str().unwrap_or(c"?"), vk::api_version_major(properties.api_version), vk::api_version_minor(properties.api_version));
        // What the GPU offers, once in the log, for whoever wonders what more could be turned on.
        let offered = vk_instance.enumerate_device_extension_properties(physical)?;
        let names: Vec<_> = offered.iter().filter_map(|e| e.extension_name_as_c_str().ok()?.to_str().ok()).collect();
        for names in names.chunks(24) {
            log::info!("device extensions: {}", names.join(" "));
        }
        let (mut v11, mut v12, mut v13) = (vk::PhysicalDeviceVulkan11Features::default(), vk::PhysicalDeviceVulkan12Features::default(), vk::PhysicalDeviceVulkan13Features::default());
        let mut asked = vk::PhysicalDeviceFeatures2::default().push_next(&mut v11).push_next(&mut v12).push_next(&mut v13);
        vk_instance.get_physical_device_features2(physical, &mut asked);
        log::info!("device features: {:?}", asked.features);
        log::info!("device features: {v11:?}");
        log::info!("device features: {v12:?}");
        log::info!("device features: {v13:?}");
        let queue_family = vk_instance
            .get_physical_device_queue_family_properties(physical)
            .iter()
            .position(|q| q.queue_flags.contains(vk::QueueFlags::GRAPHICS))
            .context("no graphics queue")? as u32;

        let density = vk::EXT_FRAGMENT_DENSITY_MAP_NAME;
        let foveated = foveation && vkengine::gpu::has_extension(&vk_instance, physical, density);
        let mut extensions = if foveated { vec![density.as_ptr()] } else { vec![] };
        // The second density map extension lets the GPU read the map later in the frame (Meta's recipe).
        let density2 = vk::EXT_FRAGMENT_DENSITY_MAP2_NAME;
        let mut subsamples = false;
        if foveated && vkengine::gpu::has_extension(&vk_instance, physical, density2) {
            extensions.push(density2.as_ptr());
            let mut density2_properties = vk::PhysicalDeviceFragmentDensityMap2PropertiesEXT::default();
            let mut properties = vk::PhysicalDeviceProperties2::default().push_next(&mut density2_properties);
            vk_instance.get_physical_device_properties2(physical, &mut properties);
            subsamples = density2_properties.max_subsampled_array_layers >= VIEWS;
        }
        let tile_properties = ash::qcom::tile_properties::NAME;
        let tiles = vkengine::gpu::has_extension(&vk_instance, physical, tile_properties);
        if tiles {
            extensions.push(tile_properties.as_ptr());
        }
        // Each eye's own part of an image they share a field of view in (`world::shared`).
        let areas_name = ash::qcom::multiview_per_view_render_areas::NAME;
        let areas = vkengine::gpu::has_extension(&vk_instance, physical, areas_name);
        if areas {
            extensions.push(areas_name.as_ptr());
        }
        let mut areas_features = vk::PhysicalDeviceMultiviewPerViewRenderAreasFeaturesQCOM::default().multiview_per_view_render_areas(true);
        let priorities = [1.0];
        let queues = [vk::DeviceQueueCreateInfo::default().queue_family_index(queue_family).queue_priorities(&priorities)];
        let mut core = vkengine::gpu::core(&vk_instance, physical)?;
        let mut density_features = vk::PhysicalDeviceFragmentDensityMapFeaturesEXT::default().fragment_density_map(true);
        let mut tile_features = vk::PhysicalDeviceTilePropertiesFeaturesQCOM::default().tile_properties(true);
        let wanted = vkengine::gpu::features();
        let mut info = vk::DeviceCreateInfo::default().queue_create_infos(&queues).enabled_extension_names(&extensions).enabled_features(&wanted).push_next(&mut core.v11).push_next(&mut core.v12).push_next(&mut core.v13);
        if foveated {
            info = info.push_next(&mut density_features);
        }
        if tiles {
            info = info.push_next(&mut tile_features);
        }
        if areas {
            info = info.push_next(&mut areas_features);
        }
        let raw = instance.create_vulkan_device(system, get_proc, physical.as_raw() as _, (&raw const info).cast())?.map_err(vk::Result::from_raw)?;
        let device = ash::Device::load(vk_instance.fp_v1_0(), vk::Device::from_raw(raw as _));
        log::info!("foveation {}", if foveated { "by fragment density map" } else { "unavailable" });
        Ok(Device { instance: vk_instance, physical, device, queue_family, foveated, subsamples, tiles, areas })
    }
}

/// Reads the size of the GPU's tiles in each of `framebuffers` of the eyes' pass, logs it, and tells
/// the runtime, which then makes its foveation maps and recommended sizes whole tiles. The tile and
/// the apron round it are pixels. Does nothing the device or the runtime cannot.
///
/// # Safety
///
/// The framebuffers must be live framebuffers of `device`, made with `VK_QCOM_tile_properties` on.
pub unsafe fn hint_tiles(session: &xr::Session<xr::Vulkan>, instance: &ash::Instance, device: &ash::Device, framebuffers: &[(vk::Extent2D, vk::Framebuffer)]) {
    let tiles = ash::qcom::tile_properties::Device::new(instance, device);
    let mut hinted = Vec::new();
    for &(extent, framebuffer) in framebuffers {
        let mut count = 0;
        let fp = tiles.fp();
        unsafe {
            if (fp.get_framebuffer_tile_properties_qcom)(device.handle(), framebuffer, &mut count, std::ptr::null_mut()) != vk::Result::SUCCESS {
                continue;
            }
            let mut properties = vec![vk::TilePropertiesQCOM::default(); count as usize];
            let _ = (fp.get_framebuffer_tile_properties_qcom)(device.handle(), framebuffer, &mut count, properties.as_mut_ptr());
            for p in &properties[..count as usize] {
                log::info!(
                    "tiles of the {}×{} eyes: {}×{}, apron {}×{}, from {},{}",
                    extent.width,
                    extent.height,
                    p.tile_size.width,
                    p.tile_size.height,
                    p.apron_size.width,
                    p.apron_size.height,
                    p.origin.x,
                    p.origin.y
                );
                hinted.push(xr::sys::TilePropertiesMETA {
                    ty: xr::sys::TilePropertiesMETA::TYPE,
                    next: std::ptr::null_mut(),
                    tile_dimensions: xr::sys::Extent3DiMETA { width: p.tile_size.width as i32, height: p.tile_size.height as i32, depth: p.tile_size.depth as i32 },
                    apron_dimensions: xr::sys::Extent2Di { width: p.apron_size.width as i32, height: p.apron_size.height as i32 },
                    origin: xr::sys::Offset2Di { x: p.origin.x, y: p.origin.y },
                });
            }
        }
    }
    let Some(hint) = session.instance().exts().meta_tile_properties_hint.as_ref() else { return };
    if hinted.is_empty() {
        return;
    }
    let properties = xr::sys::TilePropertiesHintMETA { ty: xr::sys::TilePropertiesHintMETA::TYPE, next: std::ptr::null_mut(), properties_count: hinted.len() as u32, properties: hinted.as_ptr() };
    let result = unsafe { (hint.set_tile_properties_hint)(session.as_raw(), &properties) };
    if result.into_raw() < 0 {
        log::warn!("tile hint: {result:?}");
    } else {
        log::info!("the runtime has the tiles' sizes");
    }
}
