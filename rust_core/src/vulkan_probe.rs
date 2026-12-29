/// Full native Vulkan 1.x physical device enumeration via dynamic vulkan-1.dll loading.
/// Extracts real GPU name, VRAM (MB), device type (discrete/integrated/etc.), and API version.
/// Zero external crates; safe fallback if Vulkan loader or GPU driver is absent.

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

const VK_STRUCTURE_TYPE_APPLICATION_INFO: u32 = 0;
const VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO: u32 = 1;
const VK_MEMORY_HEAP_DEVICE_LOCAL_BIT: u32 = 0x0000_0001;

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
    _limits_and_sparse: [u8; 640], // generous tail buffer (sizeof VkPhysicalDeviceProperties is 824 B)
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
    // offset is 4 + 32*8 + 4 = 264 (already 8-byte aligned for VkMemoryHeap!)
    memory_heaps: [VkMemoryHeap; 16],
}

type VkEnumerateInstanceVersionFn = unsafe extern "system" fn(*mut u32) -> i32;
type VkCreateInstanceFn = unsafe extern "system" fn(*const VkInstanceCreateInfo, *const c_void, *mut *mut c_void) -> i32;
type VkDestroyInstanceFn = unsafe extern "system" fn(*mut c_void, *const c_void);
type VkEnumeratePhysicalDevicesFn = unsafe extern "system" fn(*mut c_void, *mut u32, *mut *mut c_void) -> i32;
type VkGetPhysicalDevicePropertiesFn = unsafe extern "system" fn(*mut c_void, *mut VkPhysicalDeviceProperties);
type VkGetPhysicalDeviceMemoryPropertiesFn = unsafe extern "system" fn(*mut c_void, *mut VkPhysicalDeviceMemoryProperties);

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryA(lp_lib_file_name: *const u8) -> *mut c_void;
    fn FreeLibrary(h_lib_module: *mut c_void) -> i32;
    fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *mut c_void;
}

pub fn probe_vulkan_gpu() -> VulkanGpuInfo {
    let mut info = VulkanGpuInfo {
        available: 0,
        api_major: 0,
        api_minor: 0,
        api_patch: 0,
        device_type: 0,
        vram_mb: 0,
        device_count: 0,
        name_len: 0,
        name: [0u8; 128],
    };

    unsafe {
        let h = LoadLibraryA(b"vulkan-1.dll\0".as_ptr());
        if h.is_null() {
            return info;
        }

        // 1. Instance version check
        let p_ver = GetProcAddress(h, b"vkEnumerateInstanceVersion\0".as_ptr());
        if !p_ver.is_null() {
            let f_ver: VkEnumerateInstanceVersionFn = std::mem::transmute(p_ver);
            let mut ver: u32 = 0;
            if f_ver(&mut ver) == 0 && ver != 0 {
                info.available = 1;
                info.api_major = (ver >> 22) & 0x7F;
                info.api_minor = (ver >> 12) & 0x3FF;
                info.api_patch = ver & 0xFFF;
            }
        }

        let p_create = GetProcAddress(h, b"vkCreateInstance\0".as_ptr());
        let p_destroy = GetProcAddress(h, b"vkDestroyInstance\0".as_ptr());
        let p_enum = GetProcAddress(h, b"vkEnumeratePhysicalDevices\0".as_ptr());
        let p_props = GetProcAddress(h, b"vkGetPhysicalDeviceProperties\0".as_ptr());
        let p_mem = GetProcAddress(h, b"vkGetPhysicalDeviceMemoryProperties\0".as_ptr());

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
                engine_version: 1,
                api_version: (1 << 22), // Vulkan 1.0 minimum request so all 1.0..1.4 drivers succeed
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
                    info.available = 1;
                    info.device_count = dev_count;
                    let take = (dev_count as usize).min(16);
                    let mut devs: [*mut c_void; 16] = [ptr::null_mut(); 16];
                    let mut actual = take as u32;
                    if f_enum(inst, &mut actual, devs.as_mut_ptr()) >= 0 && actual > 0 {
                        // Prefer discrete GPU (type=2), then integrated (type=1), else first
                        let mut best_score: i32 = -1;
                        let mut best_dev: *mut c_void = devs[0];
                        let mut best_props: VkPhysicalDeviceProperties = std::mem::zeroed();

                        for i in 0..(actual as usize) {
                            let mut props: VkPhysicalDeviceProperties = std::mem::zeroed();
                            f_props(devs[i], &mut props);
                            let score = match props.device_type {
                                2 => 100, // Discrete GPU
                                1 => 60,  // Integrated GPU
                                3 => 30,  // Virtual GPU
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
                            info.api_major = (dver >> 22) & 0x7F;
                            info.api_minor = (dver >> 12) & 0x3FF;
                            info.api_patch = dver & 0xFFF;
                        }
                        info.device_type = best_props.device_type;

                        // Copy null-terminated GPU name
                        let mut nlen = 0usize;
                        while nlen < 127 && best_props.device_name[nlen] != 0 {
                            info.name[nlen] = best_props.device_name[nlen];
                            nlen += 1;
                        }
                        info.name_len = nlen as u32;

                        // Query device-local VRAM size
                        if !p_mem.is_null() {
                            let f_mem: VkGetPhysicalDeviceMemoryPropertiesFn = std::mem::transmute(p_mem);
                            let mut mprops: VkPhysicalDeviceMemoryProperties = std::mem::zeroed();
                            f_mem(best_dev, &mut mprops);
                            let hcount = (mprops.memory_heap_count as usize).min(16);
                            let mut total_vram: u64 = 0;
                            for hi in 0..hcount {
                                if (mprops.memory_heaps[hi].flags & VK_MEMORY_HEAP_DEVICE_LOCAL_BIT) != 0 {
                                    total_vram = total_vram.saturating_add(mprops.memory_heaps[hi].size);
                                }
                            }
                            info.vram_mb = (total_vram / (1024 * 1024)).min(u32::MAX as u64) as u32;
                        }
                    }
                }
                f_destroy(inst, ptr::null());
            }
        }

        FreeLibrary(h);
    }

    info
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vulkan_probe_does_not_crash() {
        let gpu = probe_vulkan_gpu();
        assert!(gpu.name_len <= 127);
    }
}
