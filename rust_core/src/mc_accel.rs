/// Horizon-inspired native Rust acceleration kernels callable directly from Minecraft 26.3's
/// Java 25 JVM via Foreign Function & Memory API (java.lang.foreign.Linker) with zero heap allocations:
/// 1. Parallel SIMD-friendly Frustum AABB Culling (6 planes vs N boxes)
/// 2. Parallel Structure-of-Arrays (SoA) Particle Physics stepped in chunks of 1,000
/// 3. Off-heap 20-Byte Compact Chunk Vertex Encoder (packed pos, normal, UV, light, color)
/// 4. Parallel Entity Position/Yaw Lerp -> 4x4 Transform Matrix (FloatBuffer/SSBO ready)

use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

pub static STAT_CULL_BATCHES: AtomicU64 = AtomicU64::new(0);
pub static STAT_PARTICLES_STEPPED: AtomicU64 = AtomicU64::new(0);
pub static STAT_VERTICES_PACKED: AtomicU64 = AtomicU64::new(0);
pub static STAT_ENTITIES_INTERP: AtomicU64 = AtomicU64::new(0);

#[inline(always)]
fn test_aabb_frustum(planes: &[f32; 24], min_x: f32, min_y: f32, min_z: f32, max_x: f32, max_y: f32, max_z: f32) -> u8 {
    for p in 0..6 {
        let base = p * 4;
        let a = planes[base];
        let b = planes[base + 1];
        let c = planes[base + 2];
        let d = planes[base + 3];

        // Positive vertex along plane normal
        let px = if a >= 0.0 { max_x } else { min_x };
        let py = if b >= 0.0 { max_y } else { min_y };
        let pz = if c >= 0.0 { max_z } else { min_z };

        if a * px + b * py + c * pz + d < 0.0 {
            return 0;
        }
    }
    1
}

/// Bulk Frustum AABB Culling: tests `count` AABBs (6 floats each: minX,minY,minZ,maxX,maxY,maxZ)
/// against 6 frustum planes (24 floats: a,b,c,d * 6) -> writes 1 (visible) / 0 (culled).
/// Automatically parallelizes across worker threads for large batches (>= 2048 boxes).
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

/// Parallel Structure-of-Arrays (SoA) 3D Particle Physics Stepper!
/// Splits particle arrays into chunks of 1,000 and updates concurrently via Rust worker threads.
/// Returns number of still-alive particles.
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

/// Packs chunk vertices into ultra-compact 20-byte off-heap format:
///   [0..2] x_q16, [2..4] y_q16, [4..6] z_q16 (fixed-point 1/2048 block units)
///   [6..8] u_q16, [8..10] v_q16 (normalized 0..65535)
///   [10..12] light_packed (blockLight | skyLight<<8)
///   [12..16] normal_packed (snorm8x4: nx, ny, nz, 0)
///   [16..20] color_abgr (u32)
/// Input `in_verts` has 8 floats per vertex: [x, y, z, nx, ny, nz, u, v], plus `in_light_color` (2 u32/vert).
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

/// Computes interpolated column-major 4x4 transform matrices (SSBO / Instancing ready) for entities.
/// `prev_pose` and `curr_pose`: 4 floats per entity [x, y, z, yaw_rad].
/// `out_mat4`: 16 floats per entity (column-major Matrix4f).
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

        // Column-major Y-rotation + translation matrix (OpenGL / Vulkan GLSL layout)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frustum_culling_filters_correctly() {
        // Box inside [-10..10]^3 frustum
        let planes: [f32; 24] = [
            1.0, 0.0, 0.0, 10.0,  // x >= -10
           -1.0, 0.0, 0.0, 10.0,  // x <= 10
            0.0, 1.0, 0.0, 10.0,  // y >= -10
            0.0,-1.0, 0.0, 10.0,  // y <= 10
            0.0, 0.0, 1.0, 10.0,  // z >= -10
            0.0, 0.0,-1.0, 10.0,  // z <= 10
        ];
        let boxes: [f32; 12] = [
            -1.0, -1.0, -1.0,  1.0,  1.0,  1.0, // inside
            50.0, 50.0, 50.0, 52.0, 52.0, 52.0, // outside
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
        assert_eq!(out[13], 127); // ny = +1.0 -> 127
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
}
