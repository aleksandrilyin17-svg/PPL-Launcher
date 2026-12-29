/// Ultra-fast pixel-art image helpers and greedy 3D voxel overlay mesher for Minecraft skins.

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VoxelFaceSpec {
    pub tl_x: f64,
    pub tl_y: f64,
    pub tl_z: f64,
    pub tr_x: f64,
    pub tr_y: f64,
    pub tr_z: f64,
    pub bl_x: f64,
    pub bl_y: f64,
    pub bl_z: f64,
    pub nx: f64,
    pub ny: f64,
    pub nz: f64,
    pub depth: f64,
    pub tex_w: f64,
    pub tex_h: f64,
    pub rx: f64,
    pub ry: f64,
    pub rw: f64,
    pub rh: f64,
    pub pw: i32,
    pub ph: i32,
}

#[inline(always)]
fn lerp_quad(spec: &VoxelFaceSpec, fu: f64, fv: f64) -> [f64; 3] {
    let dux = spec.tr_x - spec.tl_x;
    let duy = spec.tr_y - spec.tl_y;
    let duz = spec.tr_z - spec.tl_z;
    let dvx = spec.bl_x - spec.tl_x;
    let dvy = spec.bl_y - spec.tl_y;
    let dvz = spec.bl_z - spec.tl_z;
    [
        spec.tl_x + dux * fu + dvx * fv,
        spec.tl_y + duy * fu + dvy * fv,
        spec.tl_z + duz * fu + dvz * fv,
    ]
}

#[inline(always)]
fn add_vec(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

struct QuadWriter<'a> {
    positions: &'a mut [f64],
    normals: &'a mut [f64],
    uvs: &'a mut [f64],
    indices: &'a mut [i32],
    max_quads: usize,
    quads: usize,
    overflowed: bool,
    tex_w: f64,
    tex_h: f64,
}

impl<'a> QuadWriter<'a> {
    #[inline]
    fn push_quad(
        &mut self,
        tl: [f64; 3],
        tr: [f64; 3],
        br: [f64; 3],
        bl: [f64; 3],
        normal: [f64; 3],
        uv_u1: f64,
        uv_v1: f64,
        uv_u2: f64,
        uv_v2: f64,
    ) {
        if self.quads >= self.max_quads {
            self.overflowed = true;
            return;
        }
        let v_base = self.quads * 4;
        let p_base = v_base * 3;
        let t_base = v_base * 2;
        let i_base = self.quads * 6;

        let verts = [tl, tr, br, bl];
        for (k, v) in verts.iter().enumerate() {
            let po = p_base + k * 3;
            self.positions[po] = v[0];
            self.positions[po + 1] = v[1];
            self.positions[po + 2] = v[2];
            self.normals[po] = normal[0];
            self.normals[po + 1] = normal[1];
            self.normals[po + 2] = normal[2];
        }

        let mut u1 = uv_u1 / self.tex_w;
        let mut v1 = uv_v1 / self.tex_h;
        let mut u2 = uv_u2 / self.tex_w;
        let mut v2 = uv_v2 / self.tex_h;

        const EPS: f64 = 0.0002;
        if u2 > u1 + EPS * 2.0 {
            u1 += EPS;
            u2 -= EPS;
        } else if u1 > u2 + EPS * 2.0 {
            u1 -= EPS;
            u2 += EPS;
        }
        if v2 > v1 + EPS * 2.0 {
            v1 += EPS;
            v2 -= EPS;
        } else if v1 > v2 + EPS * 2.0 {
            v1 -= EPS;
            v2 += EPS;
        }

        self.uvs[t_base] = u1;
        self.uvs[t_base + 1] = v1;
        self.uvs[t_base + 2] = u2;
        self.uvs[t_base + 3] = v1;
        self.uvs[t_base + 4] = u2;
        self.uvs[t_base + 5] = v2;
        self.uvs[t_base + 6] = u1;
        self.uvs[t_base + 7] = v2;

        let idx = v_base as i32;
        self.indices[i_base] = idx;
        self.indices[i_base + 1] = idx + 3;
        self.indices[i_base + 2] = idx + 2;
        self.indices[i_base + 3] = idx;
        self.indices[i_base + 4] = idx + 2;
        self.indices[i_base + 5] = idx + 1;

        self.quads += 1;
    }
}

/// Builds greedy-merged outer/inner faces + extruded 3D side-walls for one Minecraft overlay face.
/// Returns number of quads written (>= 0), or -2 if output buffers were too small.
pub fn build_voxel_overlay_face(
    spec: &VoxelFaceSpec,
    pixels: &[u8],
    positions: &mut [f64],
    normals: &mut [f64],
    uvs: &mut [f64],
    indices: &mut [i32],
    max_quads: usize,
) -> i32 {
    if spec.pw <= 0 || spec.ph <= 0 || spec.tex_w <= 0.0 || spec.tex_h <= 0.0 {
        return 0;
    }
    let pw = spec.pw as usize;
    let ph = spec.ph as usize;
    let stride = pw * 4;
    if pixels.len() < stride * ph {
        return -1;
    }

    let sx = (spec.pw as f64) / spec.tex_w;
    let sy = (spec.ph as f64) / spec.tex_h;
    let px0 = (spec.rx * sx).round() as i32;
    let py0 = (spec.ry * sy).round() as i32;
    let gw = (spec.rw * sx).round() as i32;
    let gh = (spec.rh * sy).round() as i32;
    if gw <= 0 || gh <= 0 {
        return 0;
    }

    let mut step = 1i32;
    while gw / step > 32 || gh / step > 32 {
        step *= 2;
    }
    let cw = (gw / step).max(1) as usize;
    let ch = (gh / step).max(1) as usize;
    let grid_len = cw * ch;

    let mut solid = [false; 1024]; // 32 * 32 max grid on stack!
    let mut visited = [false; 1024];
    let mut any_solid = false;

    for cy in 0..ch {
        for cx in 0..cw {
            let mut vis = false;
            let sy0 = py0 + (cy as i32) * step;
            let sx0 = px0 + (cx as i32) * step;
            'cell: for dy in 0..step {
                let py = sy0 + dy;
                if py < 0 || py >= spec.ph {
                    continue;
                }
                let row = (py as usize) * stride;
                for dx in 0..step {
                    let px = sx0 + dx;
                    if px < 0 || px >= spec.pw {
                        continue;
                    }
                    if pixels[row + (px as usize) * 4 + 3] > 12 {
                        vis = true;
                        break 'cell;
                    }
                }
            }
            solid[cy * cw + cx] = vis;
            if vis {
                any_solid = true;
            }
        }
    }

    if !any_solid {
        return 0;
    }

    let u_vec = [
        spec.tr_x - spec.tl_x,
        spec.tr_y - spec.tl_y,
        spec.tr_z - spec.tl_z,
    ];
    let v_vec = [
        spec.bl_x - spec.tl_x,
        spec.bl_y - spec.tl_y,
        spec.bl_z - spec.tl_z,
    ];
    let u_len = (u_vec[0] * u_vec[0] + u_vec[1] * u_vec[1] + u_vec[2] * u_vec[2]).sqrt();
    let v_len = (v_vec[0] * v_vec[0] + v_vec[1] * v_vec[1] + v_vec[2] * v_vec[2]).sqrt();
    let u_dir = if u_len > 1e-12 {
        [u_vec[0] / u_len, u_vec[1] / u_len, u_vec[2] / u_len]
    } else {
        [1.0, 0.0, 0.0]
    };
    let v_dir = if v_len > 1e-12 {
        [v_vec[0] / v_len, v_vec[1] / v_len, v_vec[2] / v_len]
    } else {
        [0.0, -1.0, 0.0]
    };
    let neg_u = [-u_dir[0], -u_dir[1], -u_dir[2]];
    let neg_v = [-v_dir[0], -v_dir[1], -v_dir[2]];

    let normal = [spec.nx, spec.ny, spec.nz];
    let neg_normal = [-spec.nx, -spec.ny, -spec.nz];
    let inward = [
        -spec.nx * spec.depth,
        -spec.ny * spec.depth,
        -spec.nz * spec.depth,
    ];

    let mut writer = QuadWriter {
        positions,
        normals,
        uvs,
        indices,
        max_quads,
        quads: 0,
        overflowed: false,
        tex_w: spec.tex_w,
        tex_h: spec.tex_h,
    };

    let inv_cw = 1.0 / (cw as f64);
    let inv_ch = 1.0 / (ch as f64);

    // 1. Greedy 2D rectangle merging for outer & inner faces
    for cy in 0..ch {
        for cx in 0..cw {
            let idx = cy * cw + cx;
            if !solid[idx] || visited[idx] {
                continue;
            }

            let mut w = 1usize;
            while cx + w < cw && solid[cy * cw + cx + w] && !visited[cy * cw + cx + w] {
                w += 1;
            }

            let mut h = 1usize;
            'grow_h: while cy + h < ch {
                let row_off = (cy + h) * cw;
                for k in 0..w {
                    if !solid[row_off + cx + k] || visited[row_off + cx + k] {
                        break 'grow_h;
                    }
                }
                h += 1;
            }

            for dy in 0..h {
                let row_off = (cy + dy) * cw;
                for dx in 0..w {
                    visited[row_off + cx + dx] = true;
                }
            }

            let fu0 = (cx as f64) * inv_cw;
            let fu1 = ((cx + w) as f64) * inv_cw;
            let fv0 = (cy as f64) * inv_ch;
            let fv1 = ((cy + h) as f64) * inv_ch;

            let o_tl = lerp_quad(spec, fu0, fv0);
            let o_tr = lerp_quad(spec, fu1, fv0);
            let o_br = lerp_quad(spec, fu1, fv1);
            let o_bl = lerp_quad(spec, fu0, fv1);

            let u1 = spec.rx + fu0 * spec.rw;
            let v1 = spec.ry + fv0 * spec.rh;
            let u2 = spec.rx + fu1 * spec.rw;
            let v2 = spec.ry + fv1 * spec.rh;

            writer.push_quad(o_tl, o_tr, o_br, o_bl, normal, u1, v1, u2, v2);

            let i_tl = add_vec(o_tl, inward);
            let i_tr = add_vec(o_tr, inward);
            let i_br = add_vec(o_br, inward);
            let i_bl = add_vec(o_bl, inward);
            writer.push_quad(i_tr, i_tl, i_bl, i_br, neg_normal, u2, v1, u1, v2);
        }
    }

    // 2. Solid 3D voxel perimeter side-walls
    if spec.depth > 0.001 && grid_len <= 1024 {
        for cy in 0..ch {
            let fv0 = (cy as f64) * inv_ch;
            let fv1 = ((cy + 1) as f64) * inv_ch;
            let pv1 = spec.ry + fv0 * spec.rh;
            let pv2 = spec.ry + fv1 * spec.rh;
            let inset_v = (pv2 - pv1) * 0.2;

            for cx in 0..cw {
                if !solid[cy * cw + cx] {
                    continue;
                }
                let fu0 = (cx as f64) * inv_cw;
                let fu1 = ((cx + 1) as f64) * inv_cw;
                let pu1 = spec.rx + fu0 * spec.rw;
                let pu2 = spec.rx + fu1 * spec.rw;
                let inset_u = (pu2 - pu1) * 0.2;

                let p_u1 = pu1 + inset_u;
                let p_v1 = pv1 + inset_v;
                let p_u2 = pu2 - inset_u;
                let p_v2 = pv2 - inset_v;

                let o_tl = lerp_quad(spec, fu0, fv0);
                let o_tr = lerp_quad(spec, fu1, fv0);
                let o_br = lerp_quad(spec, fu1, fv1);
                let o_bl = lerp_quad(spec, fu0, fv1);

                let i_tl = add_vec(o_tl, inward);
                let i_tr = add_vec(o_tr, inward);
                let i_br = add_vec(o_br, inward);
                let i_bl = add_vec(o_bl, inward);

                if cx == 0 || !solid[cy * cw + cx - 1] {
                    writer.push_quad(i_tl, o_tl, o_bl, i_bl, neg_u, p_u1, p_v1, p_u2, p_v2);
                }
                if cx + 1 == cw || !solid[cy * cw + cx + 1] {
                    writer.push_quad(o_tr, i_tr, i_br, o_br, u_dir, p_u1, p_v1, p_u2, p_v2);
                }
                if cy == 0 || !solid[(cy - 1) * cw + cx] {
                    writer.push_quad(i_tl, i_tr, o_tr, o_tl, neg_v, p_u1, p_v1, p_u2, p_v2);
                }
                if cy + 1 == ch || !solid[(cy + 1) * cw + cx] {
                    writer.push_quad(o_bl, o_br, i_br, i_bl, v_dir, p_u1, p_v1, p_u2, p_v2);
                }
            }
        }
    }

    if writer.overflowed {
        return -2;
    }
    writer.quads as i32
}

/// Fast nearest-neighbor BGRA32 pixel-art upscaler using row replication.
pub fn upscale_nearest_bgra(src: &[u8], w: usize, h: usize, scale: usize, dst: &mut [u8]) -> i32 {
    if w == 0 || h == 0 || scale < 1 {
        return -1;
    }
    let src_stride = w * 4;
    let dst_w = w * scale;
    let dst_stride = dst_w * 4;
    if src.len() < src_stride * h || dst.len() < dst_stride * h * scale {
        return -2;
    }

    for y in 0..h {
        let src_row = &src[y * src_stride..(y + 1) * src_stride];
        let dst_row0_start = (y * scale) * dst_stride;

        for x in 0..w {
            let si = x * 4;
            let px = [src_row[si], src_row[si + 1], src_row[si + 2], src_row[si + 3]];
            let mut di = dst_row0_start + (x * scale) * 4;
            for _ in 0..scale {
                dst[di] = px[0];
                dst[di + 1] = px[1];
                dst[di + 2] = px[2];
                dst[di + 3] = px[3];
                di += 4;
            }
        }

        let dst_row0_end = dst_row0_start + dst_stride;
        for sy in 1..scale {
            let target = dst_row0_start + sy * dst_stride;
            dst.copy_within(dst_row0_start..dst_row0_end, target);
        }
    }
    0
}

/// Forces skin base layer opaque (prevents alpha=0 Z-buffer holes on base mesh).
pub fn make_opaque_skin_bgra(buf: &mut [u8]) {
    for px in buf.chunks_exact_mut(4) {
        if px[3] <= 12 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
        }
        px[3] = 255;
    }
}

/// Detects Alex (slim 3px arm) vs Steve (4px arm) 64x64 skin layout.
pub fn detect_slim_skin_bgra(pixels: &[u8], pw: usize, ph: usize) -> bool {
    if pw == 0 || ph == 0 || pw != ph || pixels.len() < pw * ph * 4 {
        return false;
    }
    let has_vis = |rx: f64, ry: f64, rw: f64, rh: f64| -> bool {
        let sx = (pw as f64) / 64.0;
        let sy = (ph as f64) / 64.0;
        let x0 = ((rx * sx).floor() as isize).clamp(0, pw as isize) as usize;
        let y0 = ((ry * sy).floor() as isize).clamp(0, ph as isize) as usize;
        let x1 = (((rx + rw) * sx).ceil() as isize).clamp(0, pw as isize) as usize;
        let y1 = (((ry + rh) * sy).ceil() as isize).clamp(0, ph as isize) as usize;
        let stride = pw * 4;
        for y in y0..y1 {
            let row = y * stride;
            for x in x0..x1 {
                if pixels[row + x * 4 + 3] > 12 {
                    return true;
                }
            }
        }
        false
    };
    let right_col_visible = has_vis(54.0, 20.0, 2.0, 12.0);
    let arm_core_visible = has_vis(44.0, 20.0, 3.0, 12.0);
    arm_core_visible && !right_col_visible
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn greedy_voxel_merges_full_face() {
        let pw = 8usize;
        let ph = 8usize;
        let pixels = vec![255u8; pw * ph * 4];
        let spec = VoxelFaceSpec {
            tl_x: 4.0, tl_y: 8.0, tl_z: -4.0,
            tr_x: -4.0, tr_y: 8.0, tr_z: -4.0,
            bl_x: 4.0, bl_y: 0.0, bl_z: -4.0,
            nx: 0.0, ny: 0.0, nz: -1.0,
            depth: 0.36,
            tex_w: 8.0, tex_h: 8.0,
            rx: 0.0, ry: 0.0, rw: 8.0, rh: 8.0,
            pw: 8, ph: 8,
        };
        let mut pos = vec![0.0; 256 * 12];
        let mut nrm = vec![0.0; 256 * 12];
        let mut uvs = vec![0.0; 256 * 8];
        let mut idx = vec![0i32; 256 * 6];
        let q = build_voxel_overlay_face(&spec, &pixels, &mut pos, &mut nrm, &mut uvs, &mut idx, 256);
        // 1 greedy outer + 1 greedy inner + 32 perimeter walls (8*4) = 34 quads!
        assert_eq!(q, 34);
    }

    #[test]
    fn upscale_nearest_2x() {
        let src = [10u8, 20, 30, 255, 40, 50, 60, 255]; // 2x1
        let mut dst = [0u8; 4 * 2 * 4]; // 4x2
        assert_eq!(upscale_nearest_bgra(&src, 2, 1, 2, &mut dst), 0);
        assert_eq!(&dst[0..8], &[10, 20, 30, 255, 10, 20, 30, 255]);
        assert_eq!(&dst[8..16], &[40, 50, 60, 255, 40, 50, 60, 255]);
        assert_eq!(&dst[16..32], &dst[0..16]);
    }
}
