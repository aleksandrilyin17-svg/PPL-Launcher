/// Native Windows hardware capability probe in Rust:
/// - CPU logical core count & optimal worker thread count
/// - Total / Available system RAM (via Win32 GlobalMemoryStatusEx)
/// - Full Vulkan 1.x GPU enumeration (via vulkan_probe.rs)

use std::thread;
use crate::vulkan_probe;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct HardwareInfo {
    pub logical_cores: u32,
    pub recommended_workers: u32,
    pub total_ram_mb: u32,
    pub avail_ram_mb: u32,
    pub vulkan_available: u32,
    pub vulkan_major: u32,
    pub vulkan_minor: u32,
    pub vulkan_patch: u32,
}

#[repr(C)]
struct MemoryStatusEx {
    dw_length: u32,
    dw_memory_load: u32,
    ull_total_phys: u64,
    ull_avail_phys: u64,
    ull_total_page_file: u64,
    ull_avail_page_file: u64,
    ull_total_virtual: u64,
    ull_avail_virtual: u64,
    ull_avail_extended_virtual: u64,
}

#[link(name = "kernel32")]
extern "system" {
    fn GlobalMemoryStatusEx(lp_buffer: *mut MemoryStatusEx) -> i32;
}

pub fn probe_hardware() -> HardwareInfo {
    let cores = thread::available_parallelism()
        .map(|n| n.get() as u32)
        .unwrap_or(4)
        .max(1);

    let workers = if cores <= 2 {
        1
    } else if cores <= 4 {
        2
    } else {
        (cores - 2).min(12)
    };

    let mut total_mb = 8192u32;
    let mut avail_mb = 4096u32;
    unsafe {
        let mut ms: MemoryStatusEx = std::mem::zeroed();
        ms.dw_length = std::mem::size_of::<MemoryStatusEx>() as u32;
        if GlobalMemoryStatusEx(&mut ms) != 0 {
            total_mb = (ms.ull_total_phys / (1024 * 1024)).min(u32::MAX as u64) as u32;
            avail_mb = (ms.ull_avail_phys / (1024 * 1024)).min(u32::MAX as u64) as u32;
        }
    }

    let vk = vulkan_probe::probe_vulkan_gpu();

    HardwareInfo {
        logical_cores: cores,
        recommended_workers: workers,
        total_ram_mb: total_mb,
        avail_ram_mb: avail_mb,
        vulkan_available: vk.available,
        vulkan_major: vk.api_major,
        vulkan_minor: vk.api_minor,
        vulkan_patch: vk.api_patch,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardware_probe_returns_sane_values() {
        let info = probe_hardware();
        assert!(info.logical_cores >= 1);
        assert!(info.recommended_workers >= 1);
        assert!(info.total_ram_mb >= 512);
    }
}
