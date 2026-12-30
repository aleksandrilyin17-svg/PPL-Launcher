/// Horizon-inspired native Rust acceleration kernels (8 kernels in v1.5) callable directly
/// from Minecraft 26.3's Java 25 JVM via Foreign Function & Memory API (java.lang.foreign.Linker):
/// 1. Parallel Frustum AABB Culling (6 planes vs N boxes)
/// 2. Parallel Structure-of-Arrays (SoA) Particle Physics stepped in chunks of 1,000
/// 3. Off-heap 20-Byte Compact Chunk Vertex Encoder (packed pos, normal, UV, light, color)
/// 4. Entity Position/Yaw Lerp -> column-major 4x4 Transform Matrices (SSBO / Instancing ready)
/// 5. Fast Quad-to-Triangle Index Buffer Generator (0,1,2, 2,3,0 for Vulkan/GL MDI)
/// 6. Single-Batch 2D HUD Quad Vertex Packer (1 draw call HUD batching)
/// 7. Batch 4-Corner Smooth Lighting & Ambient Occlusion (AO) Interpolator
/// 8. 3D Chunk-Section Occlusion / Visibility 6-Neighbor BFS Flood-Fill

use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

pub static STAT_CULL_BATCHES: AtomicU64 = AtomicU64::new(0);
pub static STAT_PARTICLES_STEPPED: AtomicU64 = AtomicU64::new(0);
pub static STAT_VERTICES_PACKED: AtomicU64 = AtomicU64::new(0);
pub static STAT_ENTITIES_INTERP: AtomicU64 = AtomicU64::new(0);
pub static STAT_INDICES_BUILT: AtomicU64 = AtomicU64::new(0);
pub static STAT_HUD_QUADS_PACKED: AtomicU64 = AtomicU64::new(0);
pub static STAT_LIGHT_FACES: AtomicU64 = AtomicU64::new(0);
pub static STAT_OCCLUSION_CELLS: AtomicU64 = AtomicU64::new(0);

#[inline(always)]
fn test_aabb_frustum(planes: &[f32; 24], min_x: f32, min_y: f32, min_z: f32, max_x: f32, max_y: f32, max_z: f32) -> u8 {
    for p in 0..6 {
        let base = p * 4;
        let a = planes[base];
        let b = planes[base + 1];
        let c = planes[base + 2];
        let d = planes[base + 3];

        let px = if a >= 0.0 { max_x } else { min_x };
        let py = if b >= 0.0 { max_y } else { min_y };
        let pz = if c >= 0.0 { max_z } else { min_z };

        if a * px + b * py + c * pz + d < 0.0 {
            return 0;
        }
    }
    1
}

/// Kernel 1: Bulk Frustum AABB Culling (parallelized for >= 2048 boxes).
pub fn cull_aabb_batch(planes: &[f32; 24], boxes: &[f32], out_vis: &mut [u8]) -> usize {
    let count = (boxes.len() / 6).min(out_vis.len());
    if count == 0 {
        return 0;
    }

    if count < 2048 {
        for i in 0..count {
            let b = i * 6;
            out_vis[i] = test_aabb_frustum(
                planes,
                boxes[b], boxes[b + 1], boxes[b + 2],
                boxes[b + 3], boxes[b + 4], boxes[b + 5],
            );
        }
    } else {
        let workers = thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(2, 8);
        let chunk = (count + workers - 1) / workers;
        thread::scope(|s| {
            let mut rem_vis = &mut out_vis[..count];
            let mut offset = 0usize;
            while !rem_vis.is_empty() {
                let take = chunk.min(rem_vis.len());
                let (vis_slice, next_vis) = rem_vis.split_at_mut(take);
                let box_slice = &boxes[offset * 6..(offset + take) * 6];
                rem_vis = next_vis;
                offset += take;
                s.spawn(move || {
                    for i in 0..vis_slice.len() {
                        let b = i * 6;
                        vis_slice[i] = test_aabb_frustum(
                            planes,
                            box_slice[b], box_slice[b + 1], box_slice[b + 2],
                            box_slice[b + 3], box_slice[b + 4], box_slice[b + 5],
                        );
                    }
                });
            }
        });
    }

    STAT_CULL_BATCHES.fetch_add(1, Ordering::Relaxed);
    count
}

/// Kernel 2: Parallel Structure-of-Arrays (SoA) 3D Particle Physics Stepper (chunks of 1,000).
pub fn step_particles_soa_parallel(
    x: &mut [f32],
    y: &mut [f32],
    z: &mut [f32],
    vx: &mut [f32],
    vy: &mut [f32],
    vz: &mut [f32],
    age: &mut [i32],
    max_age: &[i32],
    gravity: f32,
    drag: f32,
    dt: f32,
) -> usize {
    let n = x.len()
        .min(y.len())
        .min(z.len())
        .min(vx.len())
        .min(vy.len())
        .min(vz.len())
        .min(age.len())
        .min(max_age.len());
    if n == 0 {
        return 0;
    }

    const CHUNK_SIZE: usize = 1000;
    let grav_dt = gravity * dt;
    let alive_total = AtomicU64::new(0);

    if n <= CHUNK_SIZE {
        let mut alive = 0u64;
        for i in 0..n {
            if age[i] >= max_age[i] {
                continue;
            }
            let nvx = vx[i] * drag;
            let nvy = vy[i] * drag - grav_dt;
            let nvz = vz[i] * drag;
            vx[i] = nvx;
            vy[i] = nvy;
            vz[i] = nvz;
            x[i] += nvx * dt;
            y[i] += nvy * dt;
            z[i] += nvz * dt;
            age[i] += 1;
            if age[i] < max_age[i] {
                alive += 1;
            }
        }
        STAT_PARTICLES_STEPPED.fetch_add(n as u64, Ordering::Relaxed);
        return alive as usize;
    }

    thread::scope(|scope| {
        let mut rx = &mut x[..n];
        let mut ry = &mut y[..n];
        let mut rz = &mut z[..n];
        let mut rvx = &mut vx[..n];
        let mut rvy = &mut vy[..n];
        let mut rvz = &mut vz[..n];
        let mut rage = &mut age[..n];
        let mut rmax = &max_age[..n];

        while !rx.is_empty() {
            let take = CHUNK_SIZE.min(rx.len());
            let (cx, nx) = rx.split_at_mut(take); rx = nx;
            let (cy, ny) = ry.split_at_mut(take); ry = ny;
            let (cz, nz) = rz.split_at_mut(take); rz = nz;
            let (cvx, nvx_s) = rvx.split_at_mut(take); rvx = nvx_s;
            let (cvy, nvy_s) = rvy.split_at_mut(take); rvy = nvy_s;
            let (cvz, nvz_s) = rvz.split_at_mut(take); rvz = nvz_s;
            let (cage, nage) = rage.split_at_mut(take); rage = nage;
            let (cmax, nmax) = rmax.split_at(take); rmax = nmax;
            let alive_ref = &alive_total;

            scope.spawn(move || {
                let mut alive = 0u64;
                for i in 0..take {
                    if cage[i] >= cmax[i] {
                        continue;
                    }
                    let nvx = cvx[i] * drag;
                    let nvy = cvy[i] * drag - grav_dt;
                    let nvz = cvz[i] * drag;
                    cvx[i] = nvx;
                    cvy[i] = nvy;
                    cvz[i] = nvz;
                    cx[i] += nvx * dt;
                    cy[i] += nvy * dt;
                    cz[i] += nvz * dt;
                    cage[i] += 1;
                    if cage[i] < cmax[i] {
                        alive += 1;
                    }
                }
                alive_ref.fetch_add(alive, Ordering::Relaxed);
            });
        }
    });

    STAT_PARTICLES_STEPPED.fetch_add(n as u64, Ordering::Relaxed);
    alive_total.load(Ordering::Relaxed) as usize
}

/// Kernel 3: Off-heap 20-byte compact chunk vertex encoder.
pub fn pack_chunk_vertices_20b(
    in_verts: &[f32],
    in_light_color: &[u32],
    out_bytes: &mut [u8],
) -> usize {
    let count = (in_verts.len() / 8)
        .min(in_light_color.len() / 2)
        .min(out_bytes.len() / 20);
    for i in 0..count {
        let vf = i * 8;
        let lc = i * 2;
        let o = i * 20;

        let xq = (in_verts[vf] * 2048.0).clamp(-32768.0, 32767.0) as i16;
        let yq = (in_verts[vf + 1] * 2048.0).clamp(-32768.0, 32767.0) as i16;
        let zq = (in_verts[vf + 2] * 2048.0).clamp(-32768.0, 32767.0) as i16;
        let uq = (in_verts[vf + 6].clamp(0.0, 1.0) * 65535.0) as u16;
        let vq = (in_verts[vf + 7].clamp(0.0, 1.0) * 65535.0) as u16;
        let light = (in_light_color[lc] & 0xFFFF) as u16;
        let color = in_light_color[lc + 1];

        let nx = (in_verts[vf + 3].clamp(-1.0, 1.0) * 127.0) as i8 as u8;
        let ny = (in_verts[vf + 4].clamp(-1.0, 1.0) * 127.0) as i8 as u8;
        let nz = (in_verts[vf + 5].clamp(-1.0, 1.0) * 127.0) as i8 as u8;

        out_bytes[o..o + 2].copy_from_slice(&xq.to_le_bytes());
        out_bytes[o + 2..o + 4].copy_from_slice(&yq.to_le_bytes());
        out_bytes[o + 4..o + 6].copy_from_slice(&zq.to_le_bytes());
        out_bytes[o + 6..o + 8].copy_from_slice(&uq.to_le_bytes());
        out_bytes[o + 8..o + 10].copy_from_slice(&vq.to_le_bytes());
        out_bytes[o + 10..o + 12].copy_from_slice(&light.to_le_bytes());
        out_bytes[o + 12] = nx;
        out_bytes[o + 13] = ny;
        out_bytes[o + 14] = nz;
        out_bytes[o + 15] = 0;
        out_bytes[o + 16..o + 20].copy_from_slice(&color.to_le_bytes());
    }
    STAT_VERTICES_PACKED.fetch_add(count as u64, Ordering::Relaxed);
    count
}

/// Kernel 4: Entity pose lerp -> column-major 4x4 transform matrix (Vulkan/GL SSBO ready).
pub fn interpolate_entities_mat4(
    prev_pose: &[f32],
    curr_pose: &[f32],
    alpha: f32,
    out_mat4: &mut [f32],
) -> usize {
    let count = (prev_pose.len() / 4)
        .min(curr_pose.len() / 4)
        .min(out_mat4.len() / 16);
    let t = alpha.clamp(0.0, 1.0);

    for i in 0..count {
        let p = i * 4;
        let m = i * 16;
        let x = prev_pose[p] + (curr_pose[p] - prev_pose[p]) * t;
        let y = prev_pose[p + 1] + (curr_pose[p + 1] - prev_pose[p + 1]) * t;
        let z = prev_pose[p + 2] + (curr_pose[p + 2] - prev_pose[p + 2]) * t;
        let yaw = prev_pose[p + 3] + (curr_pose[p + 3] - prev_pose[p + 3]) * t;
        let (sy, cy) = yaw.sin_cos();

        out_mat4[m] = cy;
        out_mat4[m + 1] = 0.0;
        out_mat4[m + 2] = -sy;
        out_mat4[m + 3] = 0.0;

        out_mat4[m + 4] = 0.0;
        out_mat4[m + 5] = 1.0;
        out_mat4[m + 6] = 0.0;
        out_mat4[m + 7] = 0.0;

        out_mat4[m + 8] = sy;
        out_mat4[m + 9] = 0.0;
        out_mat4[m + 10] = cy;
        out_mat4[m + 11] = 0.0;

        out_mat4[m + 12] = x;
        out_mat4[m + 13] = y;
        out_mat4[m + 14] = z;
        out_mat4[m + 15] = 1.0;
    }

    STAT_ENTITIES_INTERP.fetch_add(count as u64, Ordering::Relaxed);
    count
}

/// Kernel 5: Fast Quad-to-Triangle index generator (6 u32 indices per quad: 0,1,2, 2,3,0).
pub fn build_quad_indices(quad_count: usize, base_vertex: u32, out_indices: &mut [u32]) -> usize {
    let n = quad_count.min(out_indices.len() / 6);
    for q in 0..n {
        let v = base_vertex.wrapping_add((q as u32) << 2);
        let o = q * 6;
        out_indices[o] = v;
        out_indices[o + 1] = v + 1;
        out_indices[o + 2] = v + 2;
        out_indices[o + 3] = v + 2;
        out_indices[o + 4] = v + 3;
        out_indices[o + 5] = v;
    }
    STAT_INDICES_BUILT.fetch_add((n * 6) as u64, Ordering::Relaxed);
    n * 6
}

/// Kernel 6: Single-batch 2D HUD quad packer (20 bytes/vertex = 80 bytes/quad: x:f32, y:f32, u:f32, v:f32, abgr:u32).
/// Input `rects`: 8 floats per quad [x, y, w, h, u0, v0, u1, v1]; `colors`: 1 u32 ABGR per quad.
pub fn pack_hud_quads_batch(rects: &[f32], colors: &[u32], out_bytes: &mut [u8]) -> usize {
    let n = (rects.len() / 8)
        .min(colors.len())
        .min(out_bytes.len() / 80);
    for q in 0..n {
        let r = q * 8;
        let x0 = rects[r];
        let y0 = rects[r + 1];
        let x1 = x0 + rects[r + 2];
        let y1 = y0 + rects[r + 3];
        let u0 = rects[r + 4];
        let v0 = rects[r + 5];
        let u1 = rects[r + 6];
        let v1 = rects[r + 7];
        let col = colors[q].to_le_bytes();

        let corners: [(f32, f32, f32, f32); 4] = [
            (x0, y0, u0, v0),
            (x0, y1, u0, v1),
            (x1, y1, u1, v1),
            (x1, y0, u1, v0),
        ];
        let base = q * 80;
        for c in 0..4 {
            let o = base + c * 20;
            out_bytes[o..o + 4].copy_from_slice(&corners[c].0.to_le_bytes());
            out_bytes[o + 4..o + 8].copy_from_slice(&corners[c].1.to_le_bytes());
            out_bytes[o + 8..o + 12].copy_from_slice(&corners[c].2.to_le_bytes());
            out_bytes[o + 12..o + 16].copy_from_slice(&corners[c].3.to_le_bytes());
            out_bytes[o + 16..o + 20].copy_from_slice(&col);
        }
    }
    STAT_HUD_QUADS_PACKED.fetch_add(n as u64, Ordering::Relaxed);
    n
}

/// Kernel 7: Batch 4-corner smooth lighting & Ambient Occlusion (AO) calculator for chunk faces.
/// `in_neighbors`: 4 packed light samples (low16=blockLight 0..240, high16=skyLight 0..240) per corner -> 16 u32/face.
/// `in_occluders`: 4 bytes per face (bits 0..2 = side1, side2, corner opaque flags for each of 4 vertices).
/// `out_packed_lm`: 4 u32 per face (averaged packed lightmap); `out_ao`: 4 f32 per face (0.2, 0.5, 0.75, 1.0).
pub fn smooth_light_ao_batch(
    in_neighbors: &[u32],
    in_occluders: &[u8],
    out_packed_lm: &mut [u32],
    out_ao: &mut [f32],
) -> usize {
    const AO_LUT: [f32; 4] = [1.0, 0.75, 0.5, 0.2];
    let faces = (in_neighbors.len() / 16)
        .min(in_occluders.len() / 4)
        .min(out_packed_lm.len() / 4)
        .min(out_ao.len() / 4);

    for f in 0..faces {
        let nb_base = f * 16;
        let out_base = f * 4;
        for v in 0..4 {
            let nb = nb_base + v * 4;
            let s0 = in_neighbors[nb];
            let s1 = in_neighbors[nb + 1];
            let s2 = in_neighbors[nb + 2];
            let s3 = in_neighbors[nb + 3];

            let blk = ((s0 & 0xFFFF) + (s1 & 0xFFFF) + (s2 & 0xFFFF) + (s3 & 0xFFFF)) >> 2;
            let sky = (((s0 >> 16) & 0xFFFF)
                + ((s1 >> 16) & 0xFFFF)
                + ((s2 >> 16) & 0xFFFF)
                + ((s3 >> 16) & 0xFFFF))
                >> 2;
            out_packed_lm[out_base + v] = (blk & 0xFFFF) | ((sky & 0xFFFF) << 16);

            let occ = in_occluders[out_base + v];
            let side1 = (occ & 1) != 0;
            let side2 = (occ & 2) != 0;
            let corner = (occ & 4) != 0;
            let occ_level = if side1 && side2 {
                3usize
            } else {
                (side1 as usize) + (side2 as usize) + (corner as usize)
            };
            out_ao[out_base + v] = AO_LUT[occ_level];
        }
    }
    STAT_LIGHT_FACES.fetch_add(faces as u64, Ordering::Relaxed);
    faces
}

/// Kernel 8: 3D 6-neighbor BFS chunk-section occlusion/visibility flood-fill on a grid [sx * sy * sz].
/// `opaque_grid`: 1 = opaque section (blocks flood), 0 = transparent.
/// `out_visible`: writes 1 for every section reachable from (start_x, start_y, start_z), 0 otherwise.
/// Returns total reachable sections.
pub fn cull_occlusion_grid(
    sx: usize,
    sy: usize,
    sz: usize,
    start_x: usize,
    start_y: usize,
    start_z: usize,
    opaque_grid: &[u8],
    out_visible: &mut [u8],
) -> usize {
    let total = sx.saturating_mul(sy).saturating_mul(sz);
    if total == 0 || total > 65536 || opaque_grid.len() < total || out_visible.len() < total {
        return 0;
    }
    if start_x >= sx || start_y >= sy || start_z >= sz {
        return 0;
    }
    for v in &mut out_visible[..total] {
        *v = 0;
    }

    let stride_y = sx;
    let stride_z = sx * sy;
    let start_idx = start_x + start_y * stride_y + start_z * stride_z;
    out_visible[start_idx] = 1;

    let mut queue = Vec::with_capacity(total.min(4096));
    queue.push(start_idx as u32);
    let mut head = 0usize;
    let mut visited = 1usize;

    while head < queue.len() {
        let idx = queue[head] as usize;
        head += 1;
        if opaque_grid[idx] != 0 && idx != start_idx {
            continue;
        }
        let z = idx / stride_z;
        let rem = idx - z * stride_z;
        let y = rem / stride_y;
        let x = rem - y * stride_y;

        if x > 0 {
            let n = idx - 1;
            if out_visible[n] == 0 { out_visible[n] = 1; visited += 1; queue.push(n as u32); }
        }
        if x + 1 < sx {
            let n = idx + 1;
            if out_visible[n] == 0 { out_visible[n] = 1; visited += 1; queue.push(n as u32); }
        }
        if y > 0 {
            let n = idx - stride_y;
            if out_visible[n] == 0 { out_visible[n] = 1; visited += 1; queue.push(n as u32); }
        }
        if y + 1 < sy {
            let n = idx + stride_y;
            if out_visible[n] == 0 { out_visible[n] = 1; visited += 1; queue.push(n as u32); }
        }
        if z > 0 {
            let n = idx - stride_z;
            if out_visible[n] == 0 { out_visible[n] = 1; visited += 1; queue.push(n as u32); }
        }
        if z + 1 < sz {
            let n = idx + stride_z;
            if out_visible[n] == 0 { out_visible[n] = 1; visited += 1; queue.push(n as u32); }
        }
    }

    STAT_OCCLUSION_CELLS.fetch_add(visited as u64, Ordering::Relaxed);
    visited
}

pub fn total_kernel_ops() -> u64 {
    STAT_CULL_BATCHES.load(Ordering::Relaxed)
        + STAT_PARTICLES_STEPPED.load(Ordering::Relaxed)
        + STAT_VERTICES_PACKED.load(Ordering::Relaxed)
        + STAT_ENTITIES_INTERP.load(Ordering::Relaxed)
        + STAT_INDICES_BUILT.load(Ordering::Relaxed)
        + STAT_HUD_QUADS_PACKED.load(Ordering::Relaxed)
        + STAT_LIGHT_FACES.load(Ordering::Relaxed)
        + STAT_OCCLUSION_CELLS.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frustum_culling_filters_correctly() {
        let planes: [f32; 24] = [
            1.0, 0.0, 0.0, 10.0, -1.0, 0.0, 0.0, 10.0,
            0.0, 1.0, 0.0, 10.0,  0.0,-1.0, 0.0, 10.0,
            0.0, 0.0, 1.0, 10.0,  0.0, 0.0,-1.0, 10.0,
        ];
        let boxes: [f32; 12] = [
            -1.0, -1.0, -1.0,  1.0,  1.0,  1.0,
            50.0, 50.0, 50.0, 52.0, 52.0, 52.0,
        ];
        let mut vis = [0u8; 2];
        assert_eq!(cull_aabb_batch(&planes, &boxes, &mut vis), 2);
        assert_eq!(vis, [1, 0]);
    }

    #[test]
    fn soa_particles_parallel_chunks_of_1000() {
        let n = 2500usize;
        let mut x = vec![0.0f32; n];
        let mut y = vec![10.0f32; n];
        let mut z = vec![0.0f32; n];
        let mut vx = vec![1.0f32; n];
        let mut vy = vec![0.5f32; n];
        let mut vz = vec![-1.0f32; n];
        let mut age = vec![0i32; n];
        let max_age = vec![20i32; n];
        let alive = step_particles_soa_parallel(&mut x, &mut y, &mut z, &mut vx, &mut vy, &mut vz, &mut age, &max_age, 9.8, 0.98, 0.05);
        assert_eq!(alive, n);
        assert!(x[0] > 0.0 && age[n - 1] == 1);
    }

    #[test]
    fn chunk_vertex_20b_packing() {
        let verts = [1.5f32, 2.0, -0.5, 0.0, 1.0, 0.0, 0.5, 0.25];
        let lc = [0x00F0u32, 0xFF112233u32];
        let mut out = [0u8; 20];
        assert_eq!(pack_chunk_vertices_20b(&verts, &lc, &mut out), 1);
        assert_eq!(out[13], 127);
    }

    #[test]
    fn entity_mat4_interpolation() {
        let prev = [0.0f32, 0.0, 0.0, 0.0];
        let curr = [10.0f32, 4.0, -6.0, 0.0];
        let mut mat = [0.0f32; 16];
        assert_eq!(interpolate_entities_mat4(&prev, &curr, 0.5, &mut mat), 1);
        assert!((mat[12] - 5.0).abs() < 1e-5);
        assert!((mat[13] - 2.0).abs() < 1e-5);
        assert!((mat[14] + 3.0).abs() < 1e-5);
        assert!((mat[15] - 1.0).abs() < 1e-5);
    }

    #[test]
    fn quad_indices_and_hud_batch() {
        let mut idx = [0u32; 12];
        assert_eq!(build_quad_indices(2, 0, &mut idx), 12);
        assert_eq!(idx, [0, 1, 2, 2, 3, 0, 4, 5, 6, 6, 7, 4]);

        let rects = [10.0f32, 20.0, 100.0, 40.0, 0.0, 0.0, 1.0, 1.0];
        let cols = [0xFFFFFFFFu32];
        let mut out = [0u8; 80];
        assert_eq!(pack_hud_quads_batch(&rects, &cols, &mut out), 1);
        let x1 = f32::from_le_bytes([out[40], out[41], out[42], out[43]]);
        assert!((x1 - 110.0).abs() < 1e-5);
    }

    #[test]
    fn smooth_light_ao_and_occlusion_bfs() {
        let nb = [0x00F0_0080u32; 16];
        let occ = [0u8, 1u8, 3u8, 7u8];
        let mut lm = [0u32; 4];
        let mut ao = [0.0f32; 4];
        assert_eq!(smooth_light_ao_batch(&nb, &occ, &mut lm, &mut ao), 1);
        assert_eq!(lm[0], 0x00F0_0080u32);
        assert!((ao[0] - 1.0).abs() < 1e-5);
        assert!((ao[1] - 0.75).abs() < 1e-5);
        assert!((ao[2] - 0.2).abs() < 1e-5);

        // 3x3x3 grid with solid opaque wall at x=1 -> start at (0,1,1) cannot reach x=2!
        let mut grid = [0u8; 27];
        for z in 0..3 {
            for y in 0..3 {
                grid[1 + y * 3 + z * 9] = 1;
            }
        }
        let mut vis = [0u8; 27];
        let count = cull_occlusion_grid(3, 3, 3, 0, 1, 1, &grid, &mut vis);
        assert_eq!(count, 18); // 9 cells on x=0 + 9 wall cells on x=1; 0 cells on x=2!
        assert_eq!(vis[2 + 1 * 3 + 1 * 9], 0);
    }
}
