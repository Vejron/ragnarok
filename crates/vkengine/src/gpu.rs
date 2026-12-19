//! The Vulkan device the engine draws with, and the memory, buffers and images made on it. On the
//! headset the OpenXR runtime makes the device and the engine takes it over (`Gpu::adopt`); on a
//! desktop the engine makes its own (`Gpu::desktop`).

use anyhow::{Context, Result, bail};
use ash::vk;
use std::ffi::{CStr, c_void};
use std::sync::atomic::{AtomicU32, Ordering};

/// Both eyes, drawn at once by multiview into the two layers of every attachment.
pub const VIEWS: u32 = 2;

/// What the validation layers have complained of since the start, on a desktop device made with them.
static COMPLAINTS: AtomicU32 = AtomicU32::new(0);

/// How many times the validation layers have complained since the start.
pub fn complaints() -> u32 {
    COMPLAINTS.load(Ordering::Relaxed)
}

/// The device and what is known of it.
pub struct Gpu {
    pub instance: ash::Instance,
    pub physical: vk::PhysicalDevice,
    pub device: ash::Device,
    pub queue: vk::Queue,
    pub queue_family: u32,
    memory: vk::PhysicalDeviceMemoryProperties,
    /// Nanoseconds a timestamp tick lasts.
    pub timestamp_period: f32,
    /// Whether an attachment that is never stored is given memory lazily, which on the headset's
    /// tiled GPU is never. Not on MoltenVK: with it the eyes' depth came back uncleared, and nothing
    /// passed the depth test.
    lazy: bool,
    /// The loader and the validation layers' messenger, on a device the engine made itself.
    own: Option<(ash::Entry, Option<(ash::ext::debug_utils::Instance, vk::DebugUtilsMessengerEXT)>)>,
}

/// A buffer the CPU writes straight into: its memory stays mapped for as long as it lives.
pub struct Buffer {
    pub buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    pub mapped: *mut u8,
    pub size: u64,
}

/// An image, its memory and a view of all of it.
pub struct Image {
    pub image: vk::Image,
    memory: vk::DeviceMemory,
    pub view: vk::ImageView,
}

/// The device features the engine draws with, for whoever makes the device: every list of draws is
/// one indirect call, and each draw finds its place by its first instance.
pub fn features() -> vk::PhysicalDeviceFeatures {
    vk::PhysicalDeviceFeatures::default().multi_draw_indirect(true).draw_indirect_first_instance(true)
}

/// The Vulkan the engine is written for, 1.3: every instance and device is made for it, and the
/// shaders are SPIR-V 1.6, which it reads.
pub const VULKAN: u32 = vk::make_api_version(0, 1, 3, 0);

/// The parts of Vulkan 1.1 to 1.3 the engine draws with, for whoever makes the device to chain onto
/// what it asks for: both eyes in one pass (multiview), real 16-bit floats, in which the shaders
/// work out colour and light, and a pixel thrown away still giving its neighbours their slopes
/// (what SPIR-V 1.6 makes of `discard`).
pub struct Core {
    pub v11: vk::PhysicalDeviceVulkan11Features<'static>,
    pub v12: vk::PhysicalDeviceVulkan12Features<'static>,
    pub v13: vk::PhysicalDeviceVulkan13Features<'static>,
}

/// What of `Core` to turn on when making a device of `physical`.
///
/// # Errors
///
/// Fails if the device is older than `VULKAN` or lacks a part the engine cannot draw without.
///
/// # Safety
///
/// The handles must be valid.
pub unsafe fn core(instance: &ash::Instance, physical: vk::PhysicalDevice) -> Result<Core> {
    unsafe {
        let has = instance.get_physical_device_properties(physical).api_version;
        if has < VULKAN {
            bail!("the device has Vulkan {}.{}, and the engine needs 1.3", vk::api_version_major(has), vk::api_version_minor(has));
        }
        let (mut v11, mut v12, mut v13) = (vk::PhysicalDeviceVulkan11Features::default(), vk::PhysicalDeviceVulkan12Features::default(), vk::PhysicalDeviceVulkan13Features::default());
        let mut offered = vk::PhysicalDeviceFeatures2::default().push_next(&mut v11).push_next(&mut v12).push_next(&mut v13);
        instance.get_physical_device_features2(physical, &mut offered);
        if v11.multiview != vk::TRUE {
            bail!("the device cannot draw both eyes in one pass (multiview)");
        }
        if v12.shader_float16 != vk::TRUE {
            bail!("the device has no 16-bit floats (`shaderFloat16`), which the shaders work out colour and light in");
        }
        if v13.shader_demote_to_helper_invocation != vk::TRUE {
            bail!("the device cannot throw a pixel away as the shaders do (`shaderDemoteToHelperInvocation`)");
        }
        Ok(Core {
            v11: vk::PhysicalDeviceVulkan11Features::default().multiview(true),
            v12: vk::PhysicalDeviceVulkan12Features::default().shader_float16(true),
            v13: vk::PhysicalDeviceVulkan13Features::default().shader_demote_to_helper_invocation(true),
        })
    }
}

/// Prints what the validation layers say, and counts it.
unsafe extern "system" fn complain(severity: vk::DebugUtilsMessageSeverityFlagsEXT, _: vk::DebugUtilsMessageTypeFlagsEXT, data: *const vk::DebugUtilsMessengerCallbackDataEXT<'_>, _: *mut c_void) -> vk::Bool32 {
    let message = unsafe { CStr::from_ptr((*data).p_message) }.to_string_lossy();
    if severity.contains(vk::DebugUtilsMessageSeverityFlagsEXT::ERROR) || severity.contains(vk::DebugUtilsMessageSeverityFlagsEXT::WARNING) {
        COMPLAINTS.fetch_add(1, Ordering::Relaxed);
        eprintln!("vulkan: {message}");
    }
    vk::FALSE
}

impl Gpu {
    /// Takes over a device someone else made (the OpenXR runtime) for `VULKAN`, with `core` and
    /// `features()` turned on. `destroy` then leaves the device and the instance standing.
    ///
    /// # Safety
    ///
    /// The handles must be valid and belong together.
    pub unsafe fn adopt(instance: ash::Instance, physical: vk::PhysicalDevice, device: ash::Device, queue_family: u32) -> Self {
        unsafe {
            let queue = device.get_device_queue(queue_family, 0);
            let memory = instance.get_physical_device_memory_properties(physical);
            let timestamp_period = instance.get_physical_device_properties(physical).limits.timestamp_period;
            Self { instance, physical, device, queue, queue_family, memory, timestamp_period, lazy: true, own: None }
        }
    }

    /// A device of the desktop's own Vulkan (MoltenVK on a Mac), with the validation layers when
    /// `validate`: what they say goes to stderr and is counted (`complaints`).
    ///
    /// # Errors
    ///
    /// Fails if there is no Vulkan loader or no device that can draw.
    pub fn desktop(validate: bool) -> Result<Self> {
        unsafe {
            // Homebrew's loader is not where the system looks for libraries by name.
            let entry = ash::Entry::load().or_else(|_| ash::Entry::load_from("/opt/homebrew/lib/libvulkan.dylib")).context("no Vulkan loader")?;
            let offered = entry.enumerate_instance_extension_properties(None)?;
            let has = |name: &CStr| offered.iter().any(|e| e.extension_name_as_c_str() == Ok(name));
            let mut extensions = Vec::new();
            let mut flags = vk::InstanceCreateFlags::empty();
            // MoltenVK is a "portability" driver, which the loader only lists when asked.
            if has(vk::KHR_PORTABILITY_ENUMERATION_NAME) {
                extensions.push(vk::KHR_PORTABILITY_ENUMERATION_NAME.as_ptr());
                flags |= vk::InstanceCreateFlags::ENUMERATE_PORTABILITY_KHR;
            }
            let validate = validate && has(vk::EXT_DEBUG_UTILS_NAME);
            let mut layers = Vec::new();
            if validate {
                extensions.push(vk::EXT_DEBUG_UTILS_NAME.as_ptr());
                layers.push(c"VK_LAYER_KHRONOS_validation".as_ptr());
            }
            let app = vk::ApplicationInfo::default().api_version(VULKAN);
            let instance = entry.create_instance(&vk::InstanceCreateInfo::default().application_info(&app).enabled_extension_names(&extensions).enabled_layer_names(&layers).flags(flags), None)?;
            let messenger = if validate {
                let debug = ash::ext::debug_utils::Instance::new(&entry, &instance);
                let info = vk::DebugUtilsMessengerCreateInfoEXT::default()
                    .message_severity(vk::DebugUtilsMessageSeverityFlagsEXT::ERROR | vk::DebugUtilsMessageSeverityFlagsEXT::WARNING)
                    .message_type(vk::DebugUtilsMessageTypeFlagsEXT::GENERAL | vk::DebugUtilsMessageTypeFlagsEXT::VALIDATION | vk::DebugUtilsMessageTypeFlagsEXT::PERFORMANCE)
                    .pfn_user_callback(Some(complain));
                let messenger = debug.create_debug_utils_messenger(&info, None)?;
                Some((debug, messenger))
            } else {
                None
            };

            let physical = *instance.enumerate_physical_devices()?.first().context("no Vulkan device")?;
            let queue_family = instance
                .get_physical_device_queue_family_properties(physical)
                .iter()
                .position(|q| q.queue_flags.contains(vk::QueueFlags::GRAPHICS))
                .context("no graphics queue")? as u32;
            // A portability driver says which parts of Vulkan it has, and each must be turned on: here
            // the multisampled attachments of two layers the eyes are drawn into.
            let mut extensions = Vec::new();
            let mut subset = vk::PhysicalDevicePortabilitySubsetFeaturesKHR::default();
            let portable = has_extension(&instance, physical, vk::KHR_PORTABILITY_SUBSET_NAME);
            if portable {
                extensions.push(vk::KHR_PORTABILITY_SUBSET_NAME.as_ptr());
                let mut asked = vk::PhysicalDeviceFeatures2::default().push_next(&mut subset);
                instance.get_physical_device_features2(physical, &mut asked);
            }
            let priorities = [1.0];
            let queues = [vk::DeviceQueueCreateInfo::default().queue_family_index(queue_family).queue_priorities(&priorities)];
            let wanted = features();
            let mut core = core(&instance, physical)?;
            let mut info = vk::DeviceCreateInfo::default().queue_create_infos(&queues).enabled_extension_names(&extensions).enabled_features(&wanted).push_next(&mut core.v11).push_next(&mut core.v12).push_next(&mut core.v13);
            if portable {
                info = info.push_next(&mut subset);
            }
            let device = instance.create_device(physical, &info, None)?;
            let mut gpu = Self::adopt(instance, physical, device, queue_family);
            gpu.own = Some((entry, messenger));
            gpu.lazy = !portable;
            Ok(gpu)
        }
    }

    /// Memory of a type `needs` allows with the `wanted` properties, or with only `fallback` if no type
    /// has them.
    ///
    /// # Safety
    ///
    /// The device must be valid.
    pub unsafe fn allocate(&self, needs: vk::MemoryRequirements, wanted: vk::MemoryPropertyFlags, fallback: vk::MemoryPropertyFlags) -> Result<vk::DeviceMemory> {
        let types = &self.memory.memory_types[..self.memory.memory_type_count as usize];
        let pick = |flags: vk::MemoryPropertyFlags| (0..types.len()).find(|&i| needs.memory_type_bits & (1 << i) != 0 && types[i].property_flags.contains(flags));
        let index = pick(wanted).or_else(|| pick(fallback)).context("no memory type fits")?;
        Ok(unsafe { self.device.allocate_memory(&vk::MemoryAllocateInfo::default().allocation_size(needs.size).memory_type_index(index as u32), None)? })
    }

    /// A buffer of `size` bytes the CPU writes into and the GPU reads as `usage`. The headset's memory
    /// is one pool shared by both, so nothing is staged or copied: what is written is what is drawn.
    ///
    /// # Safety
    ///
    /// The device must be valid.
    pub unsafe fn buffer(&self, size: u64, usage: vk::BufferUsageFlags) -> Result<Buffer> {
        unsafe {
            let buffer = self.device.create_buffer(&vk::BufferCreateInfo::default().size(size.max(1)).usage(usage), None)?;
            let needs = self.device.get_buffer_memory_requirements(buffer);
            let visible = vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
            let memory = self.allocate(needs, visible | vk::MemoryPropertyFlags::DEVICE_LOCAL, visible)?;
            self.device.bind_buffer_memory(buffer, memory, 0)?;
            let mapped = self.device.map_memory(memory, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty())?.cast::<u8>();
            Ok(Buffer { buffer, memory, mapped, size })
        }
    }

    /// Frees a buffer.
    ///
    /// # Safety
    ///
    /// The GPU must be done with it.
    pub unsafe fn free_buffer(&self, buffer: Buffer) {
        unsafe {
            self.device.destroy_buffer(buffer.buffer, None);
            self.device.free_memory(buffer.memory, None);
        }
    }

    /// An image as `info` says, with a `view_type` view of all of its `aspect`. A `transient` one lives
    /// only in the tile: its memory is made lazily where the device does that well (`lazy`).
    ///
    /// # Safety
    ///
    /// The device must be valid.
    pub unsafe fn image(&self, info: &vk::ImageCreateInfo, transient: bool, view_type: vk::ImageViewType, aspect: vk::ImageAspectFlags) -> Result<Image> {
        unsafe {
            let image = self.device.create_image(info, None)?;
            let needs = self.device.get_image_memory_requirements(image);
            let wanted = if transient && self.lazy { vk::MemoryPropertyFlags::LAZILY_ALLOCATED } else { vk::MemoryPropertyFlags::DEVICE_LOCAL };
            let memory = self.allocate(needs, wanted, vk::MemoryPropertyFlags::DEVICE_LOCAL)?;
            self.device.bind_image_memory(image, memory, 0)?;
            let range = vk::ImageSubresourceRange { aspect_mask: aspect, base_mip_level: 0, level_count: info.mip_levels, base_array_layer: 0, layer_count: info.array_layers };
            let view = self.device.create_image_view(&vk::ImageViewCreateInfo::default().image(image).view_type(view_type).format(info.format).subresource_range(range), None)?;
            Ok(Image { image, memory, view })
        }
    }

    /// A view of both eyes' layers of `image`, which someone else owns (a swapchain's).
    ///
    /// # Safety
    ///
    /// `image` must be a live image of this device with two layers.
    pub unsafe fn eyes_view(&self, image: vk::Image, format: vk::Format, aspect: vk::ImageAspectFlags) -> Result<vk::ImageView> {
        let range = vk::ImageSubresourceRange { aspect_mask: aspect, base_mip_level: 0, level_count: 1, base_array_layer: 0, layer_count: VIEWS };
        Ok(unsafe { self.device.create_image_view(&vk::ImageViewCreateInfo::default().image(image).view_type(vk::ImageViewType::TYPE_2D_ARRAY).format(format).subresource_range(range), None)? })
    }

    /// Frees an image.
    ///
    /// # Safety
    ///
    /// The GPU must be done with it.
    pub unsafe fn free_image(&self, image: Image) {
        unsafe {
            self.device.destroy_image_view(image.view, None);
            self.device.destroy_image(image.image, None);
            self.device.free_memory(image.memory, None);
        }
    }

    /// Destroys the device and the instance, if the engine made them.
    ///
    /// # Safety
    ///
    /// Everything made on the device must have been freed.
    pub unsafe fn destroy(self) {
        if let Some((_entry, messenger)) = &self.own {
            unsafe {
                self.device.destroy_device(None);
                if let Some((debug, messenger)) = messenger {
                    debug.destroy_debug_utils_messenger(*messenger, None);
                }
                self.instance.destroy_instance(None);
            }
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

/// Fails with what a pipeline could not be made for.
pub(crate) fn made<T>(result: std::result::Result<Vec<T>, (Vec<T>, vk::Result)>, what: &str) -> Result<T> {
    match result {
        Ok(mut all) => all.pop().with_context(|| format!("no {what}")),
        Err((_, e)) => bail!("{what}: {e}"),
    }
}
