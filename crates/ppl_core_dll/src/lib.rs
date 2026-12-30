//! Thin C-ABI dynamic library (`ppl_core.dll`) over `ppl_core_lib` (zero external crates).
//! Embedded inside `PPL-Launcher.exe` and loaded by the Java 25 Horizon FFM `-javaagent`.

use ppl_core_lib::{
    config_tune, crypto, discord_ipc, fireworks, fs_scan, mc_accel, physics, ringbuf, slp, sysinfo,
    uuid_util, voxel, vulkan_probe,
};
use std::path::Path;
use std::slice;

pub use sysinfo::HardwareInfo;
pub use voxel::VoxelFaceSpec;
pub use vulkan_probe::{VulkanDetails, VulkanGpuInfo};

/// Packed ABI version: 0x0001_0007 = v1.7
#[no_mangle]
pub extern "C" fn ppl_core_version() -> u32 {
    0x0001_0007
}

#[no_mangle]
pub unsafe extern "C" fn ppl_probe_hardware(out_info: *mut HardwareInfo) -> i32 {
    if out_info.is_null() {
        return -1;
    }
    *out_info = sysinfo::probe_hardware();
    0
}

#[no_mangle]
pub unsafe extern "C" fn ppl_probe_vulkan_gpu(out_gpu: *mut VulkanGpuInfo) -> i32 {
    if out_gpu.is_null() {
        return -1;
    }
    *out_gpu = vulkan_probe::probe_vulkan_gpu();
    0
}

#[no_mangle]
pub unsafe extern "C" fn ppl_probe_vulkan_details(out_det: *mut VulkanDetails) -> i32 {
    if out_det.is_null() {
        return -1;
    }
    *out_det = vulkan_probe::probe_vulkan_details();
    0
}

#[no_mangle]
pub extern "C" fn ppl_ring_push(val: u64) -> i32 {
    if ringbuf::TELEMETRY_RING.try_push(val) {
        1
    } else {
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn ppl_ring_pop(out_val: *mut u64) -> i32 {
    if out_val.is_null() {
        return -1;
    }
    match ringbuf::TELEMETRY_RING.try_pop() {
        Some(v) => {
            *out_val = v;
            1
        }
        None => 0,
    }
}

#[no_mangle]
pub extern "C" fn ppl_ring_len() -> u32 {
    ringbuf::TELEMETRY_RING.len() as u32
}

#[no_mangle]
pub unsafe extern "C" fn ppl_offline_uuid_v3(
    name_ptr: *const u8,
    name_len: usize,
    out_uuid: *mut u8,
    out_cap: usize,
) -> i32 {
    if out_uuid.is_null() || out_cap < 36 {
        return -1;
    }
    let name = if name_ptr.is_null() || name_len == 0 {
        "PPLPlayer"
    } else {
        match std::str::from_utf8(slice::from_raw_parts(name_ptr, name_len)) {
            Ok(s) if !s.is_empty() => s,
            _ => "PPLPlayer",
        }
    };
    let uuid = uuid_util::offline_uuid_v3(name);
    slice::from_raw_parts_mut(out_uuid, 36).copy_from_slice(&uuid);
    36
}

#[no_mangle]
pub unsafe extern "C" fn ppl_sanitize_mc_nick_utf8(
    raw_ptr: *const u8,
    raw_len: usize,
    out_buf: *mut u8,
    out_cap: usize,
) -> i32 {
    if out_buf.is_null() || out_cap < 16 {
        return -1;
    }
    let raw = if raw_ptr.is_null() || raw_len == 0 {
        ""
    } else {
        std::str::from_utf8(slice::from_raw_parts(raw_ptr, raw_len)).unwrap_or("")
    };
    let clean = config_tune::sanitize_mc_nick(raw);
    let b = clean.as_bytes();
    let n = b.len().min(out_cap);
    slice::from_raw_parts_mut(out_buf, n).copy_from_slice(&b[..n]);
    n as i32
}

#[no_mangle]
pub unsafe extern "C" fn ppl_atomic_write_utf8(
    path_ptr: *const u8,
    path_len: usize,
    data_ptr: *const u8,
    data_len: usize,
) -> i32 {
    if path_ptr.is_null() || path_len == 0 {
        return -1;
    }
    let path_str = match std::str::from_utf8(slice::from_raw_parts(path_ptr, path_len)) {
        Ok(s) => s,
        Err(_) => return -2,
    };
    let data = if data_ptr.is_null() || data_len == 0 {
        &[][..]
    } else {
        slice::from_raw_parts(data_ptr, data_len)
    };
    match config_tune::atomic_write_bytes(Path::new(path_str), data) {
        Ok(()) => 0,
        Err(_) => -3,
    }
}

#[no_mangle]
pub unsafe extern "C" fn ppl_ensure_vulkan_cache_utf8(dir_ptr: *const u8, dir_len: usize) -> i32 {
    if dir_ptr.is_null() || dir_len == 0 {
        return -1;
    }
    let dir_str = match std::str::from_utf8(slice::from_raw_parts(dir_ptr, dir_len)) {
        Ok(s) => s,
        Err(_) => return -2,
    };
    match config_tune::ensure_vulkan_cache_dir(Path::new(dir_str)) {
        Ok(()) => 0,
        Err(_) => -3,
    }
}

#[no_mangle]
pub unsafe extern "C" fn ppl_patch_mc_options_utf8(
    path_ptr: *const u8,
    path_len: usize,
    patches_ptr: *const u8,
    patches_len: usize,
) -> i32 {
    if path_ptr.is_null() || path_len == 0 || patches_ptr.is_null() || patches_len == 0 {
        return -1;
    }
    let path_str = match std::str::from_utf8(slice::from_raw_parts(path_ptr, path_len)) {
        Ok(s) => s,
        Err(_) => return -2,
    };
    let patches_str = match std::str::from_utf8(slice::from_raw_parts(patches_ptr, patches_len)) {
        Ok(s) => s,
        Err(_) => return -2,
    };
    match uuid_util::patch_mc_options_file(Path::new(path_str), patches_str) {
        Ok(()) => 0,
        Err(_) => -3,
    }
}

#[no_mangle]
pub unsafe extern "C" fn ppl_scan_screenshots_utf8(
    dir_ptr: *const u8,
    dir_len: usize,
    out_buf: *mut u8,
    out_cap: usize,
    out_needed: *mut usize,
) -> i32 {
    if dir_ptr.is_null() || dir_len == 0 || out_needed.is_null() {
        return -1;
    }
    let dir_str = match std::str::from_utf8(slice::from_raw_parts(dir_ptr, dir_len)) {
        Ok(s) => s,
        Err(_) => return -2,
    };
    let tsv = fs_scan::scan_screenshots_tsv(Path::new(dir_str));
    let bytes = tsv.as_bytes();
    *out_needed = bytes.len();
    if bytes.is_empty() {
        return 0;
    }
    if out_buf.is_null() || bytes.len() > out_cap {
        return -5;
    }
    slice::from_raw_parts_mut(out_buf, bytes.len()).copy_from_slice(bytes);
    bytes.len() as i32
}

#[no_mangle]
pub unsafe extern "C" fn ppl_detect_java25_utf8(
    launcher_java_ptr: *const u8,
    launcher_java_len: usize,
    out_buf: *mut u8,
    out_cap: usize,
) -> i32 {
    if out_buf.is_null() || out_cap < 16 {
        return -1;
    }
    let lr = if launcher_java_ptr.is_null() || launcher_java_len == 0 {
        ""
    } else {
        std::str::from_utf8(slice::from_raw_parts(launcher_java_ptr, launcher_java_len))
            .unwrap_or("")
    };
    match fs_scan::detect_java25_path(lr) {
        Some(found) => {
            let b = found.as_bytes();
            if b.len() > out_cap {
                return -5;
            }
            slice::from_raw_parts_mut(out_buf, b.len()).copy_from_slice(b);
            b.len() as i32
        }
        None => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn ppl_index_modrinth_cache_utf8(
    profiles_ptr: *const u8,
    profiles_len: usize,
    out_buf: *mut u8,
    out_cap: usize,
    out_needed: *mut usize,
) -> i32 {
    if profiles_ptr.is_null() || profiles_len == 0 || out_needed.is_null() {
        return -1;
    }
    let p_str = match std::str::from_utf8(slice::from_raw_parts(profiles_ptr, profiles_len)) {
        Ok(s) => s,
        Err(_) => return -2,
    };
    let tsv = fs_scan::index_modrinth_cache_tsv(Path::new(p_str));
    let bytes = tsv.as_bytes();
    *out_needed = bytes.len();
    if bytes.is_empty() {
        return 0;
    }
    if out_buf.is_null() || bytes.len() > out_cap {
        return -5;
    }
    slice::from_raw_parts_mut(out_buf, bytes.len()).copy_from_slice(bytes);
    bytes.len() as i32
}

// ============================================================================
// Horizon-Bridge v2: 8 Native Rust Kernels for Minecraft 26.3 (Java 25 FFM)
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn ppl_mc_cull_aabb_batch(
    planes_ptr: *const f32,
    boxes_ptr: *const f32,
    box_count: i32,
    out_vis_ptr: *mut u8,
) -> i32 {
    if planes_ptr.is_null() || boxes_ptr.is_null() || out_vis_ptr.is_null() || box_count <= 0 {
        return -1;
    }
    let n = box_count as usize;
    let planes: &[f32; 24] = &*(planes_ptr as *const [f32; 24]);
    let boxes = slice::from_raw_parts(boxes_ptr, n * 6);
    let vis = slice::from_raw_parts_mut(out_vis_ptr, n);
    mc_accel::cull_aabb_batch(planes, boxes, vis) as i32
}

#[no_mangle]
pub unsafe extern "C" fn ppl_mc_step_particles_soa(
    count: i32,
    x_ptr: *mut f32,
    y_ptr: *mut f32,
    z_ptr: *mut f32,
    vx_ptr: *mut f32,
    vy_ptr: *mut f32,
    vz_ptr: *mut f32,
    age_ptr: *mut i32,
    max_age_ptr: *const i32,
    gravity: f32,
    drag: f32,
    dt: f32,
) -> i32 {
    if count <= 0
        || x_ptr.is_null()
        || y_ptr.is_null()
        || z_ptr.is_null()
        || vx_ptr.is_null()
        || vy_ptr.is_null()
        || vz_ptr.is_null()
        || age_ptr.is_null()
        || max_age_ptr.is_null()
    {
        return -1;
    }
    let n = count as usize;
    mc_accel::step_particles_soa_parallel(
        slice::from_raw_parts_mut(x_ptr, n),
        slice::from_raw_parts_mut(y_ptr, n),
        slice::from_raw_parts_mut(z_ptr, n),
        slice::from_raw_parts_mut(vx_ptr, n),
        slice::from_raw_parts_mut(vy_ptr, n),
        slice::from_raw_parts_mut(vz_ptr, n),
        slice::from_raw_parts_mut(age_ptr, n),
        slice::from_raw_parts(max_age_ptr, n),
        gravity,
        drag,
        dt,
    ) as i32
}

#[no_mangle]
pub unsafe extern "C" fn ppl_mc_pack_chunk_vertices_20b(
    vert_count: i32,
    in_verts_ptr: *const f32,
    in_lc_ptr: *const u32,
    out_bytes_ptr: *mut u8,
) -> i32 {
    if vert_count <= 0 || in_verts_ptr.is_null() || in_lc_ptr.is_null() || out_bytes_ptr.is_null() {
        return -1;
    }
    let n = vert_count as usize;
    mc_accel::pack_chunk_vertices_20b(
        slice::from_raw_parts(in_verts_ptr, n * 8),
        slice::from_raw_parts(in_lc_ptr, n * 2),
        slice::from_raw_parts_mut(out_bytes_ptr, n * 20),
    ) as i32
}

#[no_mangle]
pub unsafe extern "C" fn ppl_mc_interpolate_entities_mat4(
    entity_count: i32,
    prev_pose_ptr: *const f32,
    curr_pose_ptr: *const f32,
    alpha: f32,
    out_mat4_ptr: *mut f32,
) -> i32 {
    if entity_count <= 0
        || prev_pose_ptr.is_null()
        || curr_pose_ptr.is_null()
        || out_mat4_ptr.is_null()
    {
        return -1;
    }
    let n = entity_count as usize;
    mc_accel::interpolate_entities_mat4(
        slice::from_raw_parts(prev_pose_ptr, n * 4),
        slice::from_raw_parts(curr_pose_ptr, n * 4),
        alpha,
        slice::from_raw_parts_mut(out_mat4_ptr, n * 16),
    ) as i32
}

#[no_mangle]
pub unsafe extern "C" fn ppl_mc_build_quad_indices(
    quad_count: i32,
    base_vertex: u32,
    out_indices_ptr: *mut u32,
) -> i32 {
    if quad_count <= 0 || out_indices_ptr.is_null() {
        return -1;
    }
    let n = quad_count as usize;
    mc_accel::build_quad_indices(
        n,
        base_vertex,
        slice::from_raw_parts_mut(out_indices_ptr, n * 6),
    ) as i32
}

#[no_mangle]
pub unsafe extern "C" fn ppl_mc_pack_hud_quads_batch(
    quad_count: i32,
    rects_ptr: *const f32,
    colors_ptr: *const u32,
    out_bytes_ptr: *mut u8,
) -> i32 {
    if quad_count <= 0 || rects_ptr.is_null() || colors_ptr.is_null() || out_bytes_ptr.is_null() {
        return -1;
    }
    let n = quad_count as usize;
    mc_accel::pack_hud_quads_batch(
        slice::from_raw_parts(rects_ptr, n * 8),
        slice::from_raw_parts(colors_ptr, n),
        slice::from_raw_parts_mut(out_bytes_ptr, n * 80),
    ) as i32
}

#[no_mangle]
pub unsafe extern "C" fn ppl_mc_smooth_light_ao_batch(
    face_count: i32,
    in_neighbors_ptr: *const u32,
    in_occluders_ptr: *const u8,
    out_lm_ptr: *mut u32,
    out_ao_ptr: *mut f32,
) -> i32 {
    if face_count <= 0
        || in_neighbors_ptr.is_null()
        || in_occluders_ptr.is_null()
        || out_lm_ptr.is_null()
        || out_ao_ptr.is_null()
    {
        return -1;
    }
    let n = face_count as usize;
    mc_accel::smooth_light_ao_batch(
        slice::from_raw_parts(in_neighbors_ptr, n * 16),
        slice::from_raw_parts(in_occluders_ptr, n * 4),
        slice::from_raw_parts_mut(out_lm_ptr, n * 4),
        slice::from_raw_parts_mut(out_ao_ptr, n * 4),
    ) as i32
}

#[no_mangle]
pub unsafe extern "C" fn ppl_mc_cull_occlusion_grid(
    sx: i32,
    sy: i32,
    sz: i32,
    start_x: i32,
    start_y: i32,
    start_z: i32,
    opaque_ptr: *const u8,
    out_vis_ptr: *mut u8,
) -> i32 {
    if sx <= 0
        || sy <= 0
        || sz <= 0
        || start_x < 0
        || start_y < 0
        || start_z < 0
        || opaque_ptr.is_null()
        || out_vis_ptr.is_null()
    {
        return -1;
    }
    let total = (sx as usize)
        .saturating_mul(sy as usize)
        .saturating_mul(sz as usize);
    if total == 0 || total > 65536 {
        return -1;
    }
    mc_accel::cull_occlusion_grid(
        sx as usize,
        sy as usize,
        sz as usize,
        start_x as usize,
        start_y as usize,
        start_z as usize,
        slice::from_raw_parts(opaque_ptr, total),
        slice::from_raw_parts_mut(out_vis_ptr, total),
    ) as i32
}

#[no_mangle]
pub extern "C" fn ppl_mc_get_kernel_ops() -> u64 {
    mc_accel::total_kernel_ops()
}

// ============================================================================
// Crypto, Voxel Mesher, Avatar Physics, Fireworks SoA & Minecraft SLP Exports
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn ppl_sha1_file_utf8(
    path_ptr: *const u8,
    path_len: usize,
    out_hex: *mut u8,
    out_cap: usize,
) -> i32 {
    if path_ptr.is_null() || out_hex.is_null() || path_len == 0 {
        return -1;
    }
    if out_cap < 40 {
        return -4;
    }
    let path_str = match std::str::from_utf8(slice::from_raw_parts(path_ptr, path_len)) {
        Ok(s) => s,
        Err(_) => return -2,
    };
    match crypto::sha1_hex_file(Path::new(path_str)) {
        Ok(hex) => {
            slice::from_raw_parts_mut(out_hex, 40).copy_from_slice(&hex);
            40
        }
        Err(_) => -3,
    }
}

#[no_mangle]
pub unsafe extern "C" fn ppl_sha256_file_utf8(
    path_ptr: *const u8,
    path_len: usize,
    out_hex: *mut u8,
    out_cap: usize,
) -> i32 {
    if path_ptr.is_null() || out_hex.is_null() || path_len == 0 {
        return -1;
    }
    if out_cap < 64 {
        return -4;
    }
    let path_str = match std::str::from_utf8(slice::from_raw_parts(path_ptr, path_len)) {
        Ok(s) => s,
        Err(_) => return -2,
    };
    match crypto::sha256_hex_file(Path::new(path_str)) {
        Ok(hex) => {
            slice::from_raw_parts_mut(out_hex, 64).copy_from_slice(&hex);
            64
        }
        Err(_) => -3,
    }
}

#[no_mangle]
pub unsafe extern "C" fn ppl_sha256_bytes(
    data_ptr: *const u8,
    data_len: usize,
    out_hex: *mut u8,
    out_cap: usize,
) -> i32 {
    if out_hex.is_null() || out_cap < 64 {
        return -1;
    }
    let data = if data_ptr.is_null() || data_len == 0 {
        &[][..]
    } else {
        slice::from_raw_parts(data_ptr, data_len)
    };
    let hex = crypto::sha256_hex_bytes(data);
    slice::from_raw_parts_mut(out_hex, 64).copy_from_slice(&hex);
    64
}

#[no_mangle]
pub unsafe extern "C" fn ppl_verify_sha1_batch_utf8(
    manifest_ptr: *const u8,
    manifest_len: usize,
    out_flags: *mut u8,
    out_len: usize,
) -> i32 {
    if manifest_ptr.is_null() || out_flags.is_null() || manifest_len == 0 || out_len == 0 {
        return -1;
    }
    let text = match std::str::from_utf8(slice::from_raw_parts(manifest_ptr, manifest_len)) {
        Ok(s) => s,
        Err(_) => return -2,
    };
    let flags = slice::from_raw_parts_mut(out_flags, out_len);
    crypto::verify_sha1_batch(text, flags) as i32
}

#[no_mangle]
pub unsafe extern "C" fn ppl_verify_size_batch_utf8(
    manifest_ptr: *const u8,
    manifest_len: usize,
    out_flags: *mut u8,
    out_len: usize,
) -> i32 {
    if manifest_ptr.is_null() || out_flags.is_null() || manifest_len == 0 || out_len == 0 {
        return -1;
    }
    let text = match std::str::from_utf8(slice::from_raw_parts(manifest_ptr, manifest_len)) {
        Ok(s) => s,
        Err(_) => return -2,
    };
    let flags = slice::from_raw_parts_mut(out_flags, out_len);
    crypto::verify_size_batch(text, flags) as i32
}

#[no_mangle]
pub unsafe extern "C" fn ppl_build_voxel_overlay_face(
    spec_ptr: *const VoxelFaceSpec,
    pixels_ptr: *const u8,
    pixels_len: usize,
    out_positions: *mut f64,
    out_normals: *mut f64,
    out_uvs: *mut f64,
    out_indices: *mut i32,
    max_quads: i32,
) -> i32 {
    if spec_ptr.is_null()
        || pixels_ptr.is_null()
        || out_positions.is_null()
        || out_normals.is_null()
        || out_uvs.is_null()
        || out_indices.is_null()
        || max_quads <= 0
    {
        return -1;
    }
    let spec = &*spec_ptr;
    let mq = max_quads as usize;
    let pixels = slice::from_raw_parts(pixels_ptr, pixels_len);
    let positions = slice::from_raw_parts_mut(out_positions, mq * 12);
    let normals = slice::from_raw_parts_mut(out_normals, mq * 12);
    let uvs = slice::from_raw_parts_mut(out_uvs, mq * 8);
    let indices = slice::from_raw_parts_mut(out_indices, mq * 6);
    voxel::build_voxel_overlay_face(spec, pixels, positions, normals, uvs, indices, mq)
}

#[no_mangle]
pub unsafe extern "C" fn ppl_upscale_nearest_bgra(
    src_ptr: *const u8,
    src_len: usize,
    w: i32,
    h: i32,
    scale: i32,
    dst_ptr: *mut u8,
    dst_len: usize,
) -> i32 {
    if src_ptr.is_null() || dst_ptr.is_null() || w <= 0 || h <= 0 || scale < 1 {
        return -1;
    }
    let src = slice::from_raw_parts(src_ptr, src_len);
    let dst = slice::from_raw_parts_mut(dst_ptr, dst_len);
    voxel::upscale_nearest_bgra(src, w as usize, h as usize, scale as usize, dst)
}

#[no_mangle]
pub unsafe extern "C" fn ppl_make_opaque_skin_bgra(buf_ptr: *mut u8, buf_len: usize) -> i32 {
    if buf_ptr.is_null() || buf_len < 4 {
        return -1;
    }
    let buf = slice::from_raw_parts_mut(buf_ptr, buf_len);
    voxel::make_opaque_skin_bgra(buf);
    0
}

#[no_mangle]
pub unsafe extern "C" fn ppl_detect_slim_skin_bgra(
    pixels_ptr: *const u8,
    pixels_len: usize,
    pw: i32,
    ph: i32,
) -> i32 {
    if pixels_ptr.is_null() || pw <= 0 || ph <= 0 {
        return 0;
    }
    let pixels = slice::from_raw_parts(pixels_ptr, pixels_len);
    if voxel::detect_slim_skin_bgra(pixels, pw as usize, ph as usize) {
        1
    } else {
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn ppl_physics_step(
    state_ptr: *mut f64,
    state_len: usize,
    dt: f64,
    is_dragging: i32,
    out_ptr: *mut f64,
    out_len: usize,
) -> i32 {
    if state_ptr.is_null() || out_ptr.is_null() {
        return -1;
    }
    let state = slice::from_raw_parts_mut(state_ptr, state_len);
    let out = slice::from_raw_parts_mut(out_ptr, out_len);
    physics::step_physics_slice(state, dt, is_dragging != 0, out)
}

#[no_mangle]
pub extern "C" fn ppl_fw_create(seed: u64) -> *mut fireworks::FireworksEngine {
    Box::into_raw(Box::new(fireworks::FireworksEngine::new(seed)))
}

#[no_mangle]
pub unsafe extern "C" fn ppl_fw_destroy(ptr: *mut fireworks::FireworksEngine) {
    if !ptr.is_null() {
        drop(Box::from_raw(ptr));
    }
}

#[no_mangle]
pub unsafe extern "C" fn ppl_fw_reset(ptr: *mut fireworks::FireworksEngine) {
    if !ptr.is_null() {
        (*ptr).reset();
    }
}

#[no_mangle]
pub unsafe extern "C" fn ppl_fw_prewarm(ptr: *mut fireworks::FireworksEngine, w: f64, h: f64) {
    if !ptr.is_null() {
        (*ptr).prewarm(w, h);
    }
}

#[no_mangle]
pub unsafe extern "C" fn ppl_fw_step_and_pack(
    ptr: *mut fireworks::FireworksEngine,
    dt: f64,
    w: f64,
    h: f64,
    rockets_out: *mut f64,
    max_rockets: i32,
    sparks_out: *mut f64,
    max_sparks: i32,
    out_rocket_count: *mut i32,
    out_spark_count: *mut i32,
) -> i32 {
    if ptr.is_null()
        || rockets_out.is_null()
        || sparks_out.is_null()
        || out_rocket_count.is_null()
        || out_spark_count.is_null()
        || max_rockets <= 0
        || max_sparks <= 0
    {
        return -1;
    }
    let eng = &mut *ptr;
    if dt > 0.0 {
        eng.step(dt, w, h);
    }
    let mr = max_rockets as usize;
    let ms = max_sparks as usize;
    let r_slice = slice::from_raw_parts_mut(rockets_out, mr * fireworks::ROCKET_OUT_STRIDE);
    let s_slice = slice::from_raw_parts_mut(sparks_out, ms * fireworks::SPARK_OUT_STRIDE);
    let (rc, sc) = eng.pack_output(r_slice, mr, s_slice, ms);
    *out_rocket_count = rc as i32;
    *out_spark_count = sc as i32;
    0
}

#[no_mangle]
pub unsafe extern "C" fn ppl_slp_ping(
    host_ptr: *const u8,
    host_len: usize,
    port: u16,
    timeout_ms: u32,
    protocol_ver: i32,
    out_json: *mut u8,
    out_json_cap: usize,
    out_json_len: *mut usize,
    out_ping_ms: *mut i32,
) -> i32 {
    if host_ptr.is_null()
        || host_len == 0
        || out_json.is_null()
        || out_json_len.is_null()
        || out_ping_ms.is_null()
    {
        return -1;
    }
    let host = match std::str::from_utf8(slice::from_raw_parts(host_ptr, host_len)) {
        Ok(s) => s,
        Err(_) => return -1,
    };
    match slp::slp_ping(host, port, timeout_ms, protocol_ver) {
        Ok(res) => {
            *out_ping_ms = res.ping_ms;
            *out_json_len = res.json_bytes.len();
            if res.json_bytes.len() > out_json_cap {
                return -5;
            }
            slice::from_raw_parts_mut(out_json, res.json_bytes.len())
                .copy_from_slice(&res.json_bytes);
            0
        }
        Err(code) => code,
    }
}

#[no_mangle]
pub unsafe extern "C" fn ppl_verify_pe_x64_utf8(path_ptr: *const u8, path_len: usize) -> i32 {
    if path_ptr.is_null() || path_len == 0 {
        return -1;
    }
    let path_str = match std::str::from_utf8(slice::from_raw_parts(path_ptr, path_len)) {
        Ok(s) if !s.is_empty() => s,
        _ => return -1,
    };
    config_tune::verify_pe_x64_file(Path::new(path_str))
}

unsafe fn utf8_arg_or_empty<'a>(ptr: *const u8, len: usize) -> &'a str {
    if ptr.is_null() || len == 0 {
        ""
    } else {
        std::str::from_utf8(slice::from_raw_parts(ptr, len)).unwrap_or("")
    }
}

#[no_mangle]
pub unsafe extern "C" fn ppl_discord_connect(client_id_ptr: *const u8, client_id_len: usize) -> i32 {
    let cid = utf8_arg_or_empty(client_id_ptr, client_id_len);
    discord_ipc::connect(cid)
}

#[no_mangle]
pub unsafe extern "C" fn ppl_discord_set_activity(
    details_ptr: *const u8,
    details_len: usize,
    state_ptr: *const u8,
    state_len: usize,
    start_unix: i64,
    large_key_ptr: *const u8,
    large_key_len: usize,
    large_text_ptr: *const u8,
    large_text_len: usize,
    btn1_label_ptr: *const u8,
    btn1_label_len: usize,
    btn1_url_ptr: *const u8,
    btn1_url_len: usize,
    btn2_label_ptr: *const u8,
    btn2_label_len: usize,
    btn2_url_ptr: *const u8,
    btn2_url_len: usize,
) -> i32 {
    let params = discord_ipc::ActivityParams {
        details: utf8_arg_or_empty(details_ptr, details_len),
        state: utf8_arg_or_empty(state_ptr, state_len),
        start_unix,
        large_key: utf8_arg_or_empty(large_key_ptr, large_key_len),
        large_text: utf8_arg_or_empty(large_text_ptr, large_text_len),
        btn1_label: utf8_arg_or_empty(btn1_label_ptr, btn1_label_len),
        btn1_url: utf8_arg_or_empty(btn1_url_ptr, btn1_url_len),
        btn2_label: utf8_arg_or_empty(btn2_label_ptr, btn2_label_len),
        btn2_url: utf8_arg_or_empty(btn2_url_ptr, btn2_url_len),
    };
    discord_ipc::set_activity(&params)
}

#[no_mangle]
pub extern "C" fn ppl_discord_clear() -> i32 {
    discord_ipc::clear_activity()
}

#[no_mangle]
pub extern "C" fn ppl_discord_disconnect() -> i32 {
    discord_ipc::disconnect()
}
