/// Deep native Vulkan 1.x physical device, extension, queue-family, memory-heap, and driver-version
/// enumerator via dynamic vulkan-1.dll loading (zero external crates).
/// Checks exact Minecraft 26.3 RenderPearl Vulkan 1.2+ readiness.

use std::ffi::c_void;
use std::ptr;

#[repr(C)]
pub struct VulkanGpuInfo {
    pub available: u32,
    pub api_major: u32,
    pub api_minor: u32,
    pub api_patch: u32,
    pub device_type: u32, // 0=other, 1=integrated, 2=discrete, 3=virtual, 4=cpu
    pub vram_mb: u32,
    pub device_count: u32,
    pub name_len: u32,
    pub name: [u8; 128],
}

/// Extended Vulkan hardware & RenderPearl 1.2+ readiness report (256 bytes, #[repr(C)]).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VulkanDetails {
    pub available: u32,            // 0
    pub renderpearl_ready: u32,    // 4  (1 iff Vulkan >= 1.2 + VK_KHR_swapchain)
    pub api_major: u32,            // 8
    pub api_minor: u32,            // 12
    pub api_patch: u32,            // 16
    pub inst_major: u32,           // 20
    pub inst_minor: u32,           // 24
    pub inst_patch: u32,           // 28
    pub vendor_id: u32,            // 32 (0x10DE=NVIDIA, 0x1002=AMD, 0x8086=Intel)
    pub device_id: u32,            // 36
    pub device_type: u32,          // 40 (2=discrete, 1=integrated, ...)
    pub vram_mb: u32,              // 44 (device-local VRAM)
    pub staging_ram_mb: u32,       // 48 (host-visible staging heap)
    pub device_count: u32,         // 52
    pub queue_family_count: u32,   // 56
    pub queue_flags: u32,          // 60 bit0=graphics, bit1=async_compute, bit2=async_transfer
    pub extension_count: u32,      // 64
    pub ext_flags: u32,            // 68 bit0=swapchain,1=dyn_render,2=timeline_sem,3=sync2,4=desc_idx,5=bda,6=mem_budget,7=pipe_lib
    pub driver_raw: u32,           // 72
    pub name_len: u32,             // 76
    pub driver_str_len: u32,       // 80
    pub _reserved: u32,            // 84
    pub driver_str: [u8; 40],      // 88..127 (NUL-terminated decoded driver, e.g. "NVIDIA 391.35")
    pub name: [u8; 128],           // 128..255 (NUL-terminated GPU name)
}

impl Default for VulkanDetails {
    fn default() -> Self {
        Self {
            available: 0,
            renderpearl_ready: 0,
            api_major: 0,
            api_minor: 0,
            api_patch: 0,
            inst_major: 0,
            inst_minor: 0,
            inst_patch: 0,
            vendor_id: 0,
            device_id: 0,
            device_type: 0,
            vram_mb: 0,
            staging_ram_mb: 0,
            device_count: 0,
            queue_family_count: 0,
            queue_flags: 0,
            extension_count: 0,
            ext_flags: 0,
            driver_raw: 0,
            name_len: 0,
            driver_str_len: 0,
            _reserved: 0,
            driver_str: [0u8; 40],
            name: [0u8; 128],
        }
    }
}

impl VulkanDetails {
    pub fn name_str(&self) -> String {
        let len = if self.name_len > 0 && (self.name_len as usize) <= self.name.len() {
            self.name_len as usize
        } else {
            self.name.iter().position(|&b| b == 0).unwrap_or(self.name.len())
        };
        String::from_utf8_lossy(&self.name[..len]).trim().to_string()
    }

    pub fn driver_str(&self) -> String {
        let len = if self.driver_str_len > 0 && (self.driver_str_len as usize) <= self.driver_str.len() {
            self.driver_str_len as usize
        } else {
            self.driver_str.iter().position(|&b| b == 0).unwrap_or(self.driver_str.len())
        };
        String::from_utf8_lossy(&self.driver_str[..len]).trim().to_string()
    }
}

const VK_STRUCTURE_TYPE_APPLICATION_INFO: u32 = 0;
const VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO: u32 = 1;
const VK_MEMORY_HEAP_DEVICE_LOCAL_BIT: u32 = 0x0000_0001;
const VK_QUEUE_GRAPHICS_BIT: u32 = 0x0000_0001;
const VK_QUEUE_COMPUTE_BIT: u32 = 0x0000_0002;
const VK_QUEUE_TRANSFER_BIT: u32 = 0x0000_0004;

#[repr(C)]
struct VkApplicationInfo {
    s_type: u32,
    p_next: *const c_void,
    p_application_name: *const u8,
    application_version: u32,
    p_engine_name: *const u8,
    engine_version: u32,
    api_version: u32,
}

#[repr(C)]
struct VkInstanceCreateInfo {
    s_type: u32,
    p_next: *const c_void,
    flags: u32,
    p_application_info: *const VkApplicationInfo,
    enabled_layer_count: u32,
    pp_enabled_layer_names: *const *const u8,
    enabled_extension_count: u32,
    pp_enabled_extension_names: *const *const u8,
}

#[repr(C)]
struct VkPhysicalDeviceProperties {
    api_version: u32,
    driver_version: u32,
    vendor_id: u32,
    device_id: u32,
    device_type: u32,
    device_name: [u8; 256],
    pipeline_cache_uuid: [u8; 16],
    _limits_and_sparse: [u8; 640],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct VkMemoryType {
    property_flags: u32,
    heap_index: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct VkMemoryHeap {
    size: u64,
    flags: u32,
    _pad: u32,
}

#[repr(C)]
struct VkPhysicalDeviceMemoryProperties {
    memory_type_count: u32,
    memory_types: [VkMemoryType; 32],
    memory_heap_count: u32,
    // offset = 4 + 32*8 + 4 = 264 (8-byte aligned)
    memory_heaps: [VkMemoryHeap; 16],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct VkExtent3D {
    width: u32,
    height: u32,
    depth: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct VkQueueFamilyProperties {
    queue_flags: u32,
    queue_count: u32,
    timestamp_valid_bits: u32,
    min_image_transfer_granularity: VkExtent3D,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct VkExtensionProperties {
    extension_name: [u8; 256],
    spec_version: u32,
}

type VkEnumerateInstanceVersionFn = unsafe extern "system" fn(*mut u32) -> i32;
type VkCreateInstanceFn = unsafe extern "system" fn(*const VkInstanceCreateInfo, *const c_void, *mut *mut c_void) -> i32;
type VkDestroyInstanceFn = unsafe extern "system" fn(*mut c_void, *const c_void);
type VkEnumeratePhysicalDevicesFn = unsafe extern "system" fn(*mut c_void, *mut u32, *mut *mut c_void) -> i32;
type VkGetPhysicalDevicePropertiesFn = unsafe extern "system" fn(*mut c_void, *mut VkPhysicalDeviceProperties);
type VkGetPhysicalDeviceMemoryPropertiesFn = unsafe extern "system" fn(*mut c_void, *mut VkPhysicalDeviceMemoryProperties);
type VkGetPhysicalDeviceQueueFamilyPropertiesFn = unsafe extern "system" fn(*mut c_void, *mut u32, *mut VkQueueFamilyProperties);
type VkEnumerateDeviceExtensionPropertiesFn = unsafe extern "system" fn(*mut c_void, *const u8, *mut u32, *mut VkExtensionProperties) -> i32;

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryA(lp_lib_file_name: *const u8) -> *mut c_void;
    fn FreeLibrary(h_lib_module: *mut c_void) -> i32;
    fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *mut c_void;
}

pub fn decode_driver_string(vendor_id: u32, driver_raw: u32) -> String {
    match vendor_id {
        0x10DE => {
            // NVIDIA encoding: major[31:22], minor[21:14], secondary[13:6], tertiary[5:0]
            let maj = (driver_raw >> 22) & 0x3FF;
            let min = (driver_raw >> 14) & 0xFF;
            format!("NVIDIA {}.{:02}", maj, min)
        }
        0x1002 => {
            let maj = (driver_raw >> 22) & 0x7F;
            let min = (driver_raw >> 12) & 0x3FF;
            let pat = driver_raw & 0xFFF;
            format!("AMD {}.{}.{}", maj, min, pat)
        }
        0x8086 => {
            // Intel Windows convention: major = raw >> 14, minor = raw & 0x3FFF
            let maj = driver_raw >> 14;
            let min = driver_raw & 0x3FFF;
            format!("Intel {}.{}", maj, min)
        }
        _ => {
            let maj = (driver_raw >> 22) & 0x7F;
            let min = (driver_raw >> 12) & 0x3FF;
            let pat = driver_raw & 0xFFF;
            format!("GPU {}.{}.{}", maj, min, pat)
        }
    }
}

fn cstr_slice(buf: &[u8]) -> &[u8] {
    let mut len = 0usize;
    while len < buf.len() && buf[len] != 0 {
        len += 1;
    }
    &buf[..len]
}

pub fn probe_vulkan_details() -> VulkanDetails {
    let mut d = VulkanDetails {
        available: 0,
        renderpearl_ready: 0,
        api_major: 0,
        api_minor: 0,
        api_patch: 0,
        inst_major: 0,
        inst_minor: 0,
        inst_patch: 0,
        vendor_id: 0,
        device_id: 0,
        device_type: 0,
        vram_mb: 0,
        staging_ram_mb: 0,
        device_count: 0,
        queue_family_count: 0,
        queue_flags: 0,
        extension_count: 0,
        ext_flags: 0,
        driver_raw: 0,
        name_len: 0,
        driver_str_len: 0,
        _reserved: 0,
        driver_str: [0u8; 40],
        name: [0u8; 128],
    };

    unsafe {
        let h = LoadLibraryA(b"vulkan-1.dll\0".as_ptr());
        if h.is_null() {
            return d;
        }

        // 1. Instance loader API version
        let p_ver = GetProcAddress(h, b"vkEnumerateInstanceVersion\0".as_ptr());
        if !p_ver.is_null() {
            let f_ver: VkEnumerateInstanceVersionFn = std::mem::transmute(p_ver);
            let mut ver: u32 = 0;
            if f_ver(&mut ver) == 0 && ver != 0 {
                d.available = 1;
                d.inst_major = (ver >> 22) & 0x7F;
                d.inst_minor = (ver >> 12) & 0x3FF;
                d.inst_patch = ver & 0xFFF;
                d.api_major = d.inst_major;
                d.api_minor = d.inst_minor;
                d.api_patch = d.inst_patch;
            }
        }

        let p_create = GetProcAddress(h, b"vkCreateInstance\0".as_ptr());
        let p_destroy = GetProcAddress(h, b"vkDestroyInstance\0".as_ptr());
        let p_enum = GetProcAddress(h, b"vkEnumeratePhysicalDevices\0".as_ptr());
        let p_props = GetProcAddress(h, b"vkGetPhysicalDeviceProperties\0".as_ptr());
        let p_mem = GetProcAddress(h, b"vkGetPhysicalDeviceMemoryProperties\0".as_ptr());
        let p_qfam = GetProcAddress(h, b"vkGetPhysicalDeviceQueueFamilyProperties\0".as_ptr());
        let p_exts = GetProcAddress(h, b"vkEnumerateDeviceExtensionProperties\0".as_ptr());

        if !p_create.is_null() && !p_destroy.is_null() && !p_enum.is_null() && !p_props.is_null() {
            let f_create: VkCreateInstanceFn = std::mem::transmute(p_create);
            let f_destroy: VkDestroyInstanceFn = std::mem::transmute(p_destroy);
            let f_enum: VkEnumeratePhysicalDevicesFn = std::mem::transmute(p_enum);
            let f_props: VkGetPhysicalDevicePropertiesFn = std::mem::transmute(p_props);

            let app_info = VkApplicationInfo {
                s_type: VK_STRUCTURE_TYPE_APPLICATION_INFO,
                p_next: ptr::null(),
                p_application_name: b"PPL-Launcher\0".as_ptr(),
                application_version: 1,
                p_engine_name: b"PPL-Horizon-Rust\0".as_ptr(),
                engine_version: 5,
                api_version: (1 << 22), // Request 1.0 so we can inspect ANY 1.0..1.4 GPU safely
            };
            let create_info = VkInstanceCreateInfo {
                s_type: VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO,
                p_next: ptr::null(),
                flags: 0,
                p_application_info: &app_info,
                enabled_layer_count: 0,
                pp_enabled_layer_names: ptr::null(),
                enabled_extension_count: 0,
                pp_enabled_extension_names: ptr::null(),
            };

            let mut inst: *mut c_void = ptr::null_mut();
            if f_create(&create_info, ptr::null(), &mut inst) == 0 && !inst.is_null() {
                let mut dev_count: u32 = 0;
                if f_enum(inst, &mut dev_count, ptr::null_mut()) == 0 && dev_count > 0 {
                    d.available = 1;
                    d.device_count = dev_count;
                    let take = (dev_count as usize).min(16);
                    let mut devs: [*mut c_void; 16] = [ptr::null_mut(); 16];
                    let mut actual = take as u32;
                    if f_enum(inst, &mut actual, devs.as_mut_ptr()) >= 0 && actual > 0 {
                        let mut best_score: i32 = -1;
                        let mut best_dev: *mut c_void = devs[0];
                        let mut best_props: VkPhysicalDeviceProperties = std::mem::zeroed();

                        for i in 0..(actual as usize) {
                            let mut props: VkPhysicalDeviceProperties = std::mem::zeroed();
                            f_props(devs[i], &mut props);
                            let score = match props.device_type {
                                2 => 100, // Discrete
                                1 => 60,  // Integrated
                                3 => 30,  // Virtual
                                _ => 10,
                            };
                            if score > best_score {
                                best_score = score;
                                best_dev = devs[i];
                                best_props = props;
                            }
                        }

                        let dver = best_props.api_version;
                        if dver != 0 {
                            d.api_major = (dver >> 22) & 0x7F;
                            d.api_minor = (dver >> 12) & 0x3FF;
                            d.api_patch = dver & 0xFFF;
                        }
                        d.vendor_id = best_props.vendor_id;
                        d.device_id = best_props.device_id;
                        d.device_type = best_props.device_type;
                        d.driver_raw = best_props.driver_version;

                        // Copy GPU name
                        let mut nlen = 0usize;
                        while nlen < 127 && best_props.device_name[nlen] != 0 {
                            d.name[nlen] = best_props.device_name[nlen];
                            nlen += 1;
                        }
                        d.name_len = nlen as u32;

                        // Decode driver string (e.g. "NVIDIA 391.35")
                        let drv = decode_driver_string(d.vendor_id, d.driver_raw);
                        let drv_b = drv.as_bytes();
                        let dlen = drv_b.len().min(39);
                        d.driver_str[..dlen].copy_from_slice(&drv_b[..dlen]);
                        d.driver_str_len = dlen as u32;

                        // Memory heaps: device-local VRAM + host-visible staging RAM
                        if !p_mem.is_null() {
                            let f_mem: VkGetPhysicalDeviceMemoryPropertiesFn = std::mem::transmute(p_mem);
                            let mut mprops: VkPhysicalDeviceMemoryProperties = std::mem::zeroed();
                            f_mem(best_dev, &mut mprops);
                            let hcount = (mprops.memory_heap_count as usize).min(16);
                            let mut total_vram: u64 = 0;
                            let mut total_staging: u64 = 0;
                            for hi in 0..hcount {
                                if (mprops.memory_heaps[hi].flags & VK_MEMORY_HEAP_DEVICE_LOCAL_BIT) != 0 {
                                    total_vram = total_vram.saturating_add(mprops.memory_heaps[hi].size);
                                } else {
                                    total_staging = total_staging.saturating_add(mprops.memory_heaps[hi].size);
                                }
                            }
                            d.vram_mb = (total_vram / (1024 * 1024)).min(u32::MAX as u64) as u32;
                            d.staging_ram_mb = (total_staging / (1024 * 1024)).min(u32::MAX as u64) as u32;
                        }

                        // Queue families (graphics, async compute, async DMA transfer)
                        if !p_qfam.is_null() {
                            let f_qfam: VkGetPhysicalDeviceQueueFamilyPropertiesFn = std::mem::transmute(p_qfam);
                            let mut qcount: u32 = 0;
                            f_qfam(best_dev, &mut qcount, ptr::null_mut());
                            d.queue_family_count = qcount;
                            if qcount > 0 {
                                let qt = (qcount as usize).min(16);
                                let mut qfams: [VkQueueFamilyProperties; 16] = std::mem::zeroed();
                                let mut qact = qt as u32;
                                f_qfam(best_dev, &mut qact, qfams.as_mut_ptr());
                                let mut qflags = 0u32;
                                for qi in 0..(qact as usize) {
                                    let f = qfams[qi].queue_flags;
                                    if (f & VK_QUEUE_GRAPHICS_BIT) != 0 {
                                        qflags |= 1;
                                    }
                                    if (f & VK_QUEUE_COMPUTE_BIT) != 0 && (f & VK_QUEUE_GRAPHICS_BIT) == 0 {
                                        qflags |= 2; // Dedicated async compute queue
                                    }
                                    if (f & VK_QUEUE_TRANSFER_BIT) != 0 && (f & (VK_QUEUE_GRAPHICS_BIT | VK_QUEUE_COMPUTE_BIT)) == 0 {
                                        qflags |= 4; // Dedicated async DMA transfer queue
                                    }
                                }
                                d.queue_flags = qflags;
                            }
                        }

                        // Device extensions enumeration (checks key RenderPearl / Iris / Sodium Vulkan extensions)
                        if !p_exts.is_null() {
                            let f_exts: VkEnumerateDeviceExtensionPropertiesFn = std::mem::transmute(p_exts);
                            let mut ecount: u32 = 0;
                            if f_exts(best_dev, ptr::null(), &mut ecount, ptr::null_mut()) == 0 && ecount > 0 {
                                d.extension_count = ecount;
                                let cap = (ecount as usize).min(512);
                                let mut exts = vec![
                                    VkExtensionProperties {
                                        extension_name: [0u8; 256],
                                        spec_version: 0,
                                    };
                                    cap
                                ];
                                let mut eact = cap as u32;
                                if f_exts(best_dev, ptr::null(), &mut eact, exts.as_mut_ptr()) >= 0 {
                                    let mut ef = 0u32;
                                    for ei in 0..(eact as usize) {
                                        let nm = cstr_slice(&exts[ei].extension_name);
                                        if nm == b"VK_KHR_swapchain" { ef |= 1 << 0; }
                                        else if nm == b"VK_KHR_dynamic_rendering" { ef |= 1 << 1; }
                                        else if nm == b"VK_KHR_timeline_semaphore" { ef |= 1 << 2; }
                                        else if nm == b"VK_KHR_synchronization2" { ef |= 1 << 3; }
                                        else if nm == b"VK_EXT_descriptor_indexing" { ef |= 1 << 4; }
                                        else if nm == b"VK_KHR_buffer_device_address" { ef |= 1 << 5; }
                                        else if nm == b"VK_EXT_memory_budget" { ef |= 1 << 6; }
                                        else if nm == b"VK_KHR_pipeline_library" || nm == b"VK_EXT_graphics_pipeline_library" { ef |= 1 << 7; }
                                    }
                                    d.ext_flags = ef;
                                }
                            }
                        }

                        // Minecraft 26.3 RenderPearl requires VK_API_VERSION_1_2 + VK_KHR_swapchain
                        let api_ge_12 = d.api_major > 1 || (d.api_major == 1 && d.api_minor >= 2);
                        let has_swapchain = (d.ext_flags & 1) != 0;
                        if api_ge_12 && has_swapchain {
                            d.renderpearl_ready = 1;
                        }
                    }
                }
                f_destroy(inst, ptr::null());
            }
        }

        FreeLibrary(h);
    }

    d
}

pub fn probe_vulkan_gpu() -> VulkanGpuInfo {
    let d = probe_vulkan_details();
    VulkanGpuInfo {
        available: d.available,
        api_major: d.api_major,
        api_minor: d.api_minor,
        api_patch: d.api_patch,
        device_type: d.device_type,
        vram_mb: d.vram_mb,
        device_count: d.device_count,
        name_len: d.name_len,
        name: d.name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vulkan_details_probe_and_driver_decode() {
        // NVIDIA 391.35 packed driverVersion check: (391 << 22) | (35 << 14)
        let nv_raw = (391u32 << 22) | (35u32 << 14);
        assert_eq!(decode_driver_string(0x10DE, nv_raw), "NVIDIA 391.35");

        let det = probe_vulkan_details();
        assert!(det.name_len <= 127);
        assert!(det.driver_str_len <= 39);
        assert_eq!(std::mem::size_of::<VulkanDetails>(), 256);
    }
}
