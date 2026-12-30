//! 100% Native GPU 3D Avatar & Blockbench `.bbmodel` Renderer on `wgpu`.
//! Renders the articulated Minecraft player skeleton (64×64 & legacy 64×32, slim Alex support),
//! voxel-extruded 3D skin overlays via `ppl_core_lib::voxel`, all 21 `.bbmodel` cosmetic models
//! with hierarchical animated bones, 6-segment cloth capes (including custom PNG), orbiting aura,
//! studio 3-point lighting, glowing emerald pedestal, and 19-spring physics (`ppl_core_lib::physics`).

use crate::skin_loader::{self, SkinData};
use bytemuck::{Pod, Zeroable};
use ppl_core_lib::bbmodel::{self, BbCube, BbGroupNode, ParsedBbModel, RgbaImage, UvBox};
use ppl_core_lib::cosmetics;
use ppl_core_lib::pack;
use ppl_core_lib::physics;
use ppl_core_lib::voxel::{self, VoxelFaceSpec};
use std::collections::HashMap;
use std::f32::consts::PI;

// ============================================================================
// Compact Pure-Rust 4×4 Matrix Math (Column-Major for WGSL `mat4x4<f32>`)
// ============================================================================

#[derive(Clone, Copy)]
struct Mat4([[f32; 4]; 4]);

impl Mat4 {
    const IDENTITY: Self = Self([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]);

    fn mul(self, rhs: Self) -> Self {
        let mut out = [[0.0f32; 4]; 4];
        for c in 0..4 {
            for r in 0..4 {
                out[c][r] = self.0[0][r] * rhs.0[c][0]
                    + self.0[1][r] * rhs.0[c][1]
                    + self.0[2][r] * rhs.0[c][2]
                    + self.0[3][r] * rhs.0[c][3];
            }
        }
        Self(out)
    }

    fn translate(x: f32, y: f32, z: f32) -> Self {
        Self([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [x, y, z, 1.0],
        ])
    }

    fn rotate_x_deg(deg: f32) -> Self {
        let r = deg * (PI / 180.0);
        let (s, c) = r.sin_cos();
        Self([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, c, s, 0.0],
            [0.0, -s, c, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    fn rotate_y_deg(deg: f32) -> Self {
        let r = deg * (PI / 180.0);
        let (s, c) = r.sin_cos();
        Self([
            [c, 0.0, -s, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [s, 0.0, c, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    fn rotate_z_deg(deg: f32) -> Self {
        let r = deg * (PI / 180.0);
        let (s, c) = r.sin_cos();
        Self([
            [c, s, 0.0, 0.0],
            [-s, c, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    /// Pivot rotation applying local X then Y then Z (matching WPF Transform3DGroup order).
    fn pivot_rot_xyz(px: f32, py: f32, pz: f32, rx: f32, ry: f32, rz: f32) -> Self {
        Self::translate(px, py, pz)
            .mul(Self::rotate_z_deg(rz))
            .mul(Self::rotate_y_deg(ry))
            .mul(Self::rotate_x_deg(rx))
            .mul(Self::translate(-px, -py, -pz))
    }

    fn transform_point(&self, p: [f32; 3]) -> [f32; 3] {
        [
            self.0[0][0] * p[0] + self.0[1][0] * p[1] + self.0[2][0] * p[2] + self.0[3][0],
            self.0[0][1] * p[0] + self.0[1][1] * p[1] + self.0[2][1] * p[2] + self.0[3][1],
            self.0[0][2] * p[0] + self.0[1][2] * p[1] + self.0[2][2] * p[2] + self.0[3][2],
        ]
    }

    fn transform_dir(&self, n: [f32; 3]) -> [f32; 3] {
        let x = self.0[0][0] * n[0] + self.0[1][0] * n[1] + self.0[2][0] * n[2];
        let y = self.0[0][1] * n[0] + self.0[1][1] * n[1] + self.0[2][1] * n[2];
        let z = self.0[0][2] * n[0] + self.0[1][2] * n[1] + self.0[2][2] * n[2];
        let len = (x * x + y * y + z * z).sqrt();
        if len > 1e-6 { [x / len, y / len, z / len] } else { [0.0, 1.0, 0.0] }
    }

    /// Right-handed look-at view matrix.
    fn look_at_rh(eye: [f32; 3], target: [f32; 3], up: [f32; 3]) -> Self {
        let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let norm = |v: [f32; 3]| {
            let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
            [v[0] / l, v[1] / l, v[2] / l]
        };
        let cross = |a: [f32; 3], b: [f32; 3]| [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ];
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

        let f = norm(sub(target, eye));
        let s = norm(cross(f, up));
        let u = cross(s, f);
        Self([
            [s[0], u[0], -f[0], 0.0],
            [s[1], u[1], -f[1], 0.0],
            [s[2], u[2], -f[2], 0.0],
            [-dot(s, eye), -dot(u, eye), dot(f, eye), 1.0],
        ])
    }

    /// Right-handed perspective projection to wgpu `[0, 1]` clip depth, parameterized by horizontal FOV.
    fn perspective_rh_fovx(fov_x_deg: f32, aspect: f32, near: f32, far: f32) -> Self {
        let tan_half_x = (fov_x_deg * 0.5 * PI / 180.0).tan();
        let tan_half_y = tan_half_x / aspect.max(0.2);
        let fx = 1.0 / tan_half_x;
        let fy = 1.0 / tan_half_y;
        let a = far / (near - far);
        let b = (near * far) / (near - far);
        Self([
            [fx, 0.0, 0.0, 0.0],
            [0.0, fy, 0.0, 0.0],
            [0.0, 0.0, a, -1.0],
            [0.0, 0.0, b, 0.0],
        ])
    }
}

// ============================================================================
// GPU Vertex & Uniform Layouts
// ============================================================================

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex3D {
    pos: [f32; 3],
    nrm: [f32; 3],
    uv: [f32; 2],
    color: [f32; 4], // multiplier (white = 1,1,1,1; pedestal/ring uses vertex color)
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CameraUniform {
    view_proj: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MaterialUniform {
    emissive_boost: f32, // 0.0 = standard lit, 0.58 = glowing bbmodel, 1.0 = fullbright
    opacity: f32,        // 1.0 = opaque/cutout, 0.80 = translucent visor
    alpha_cutoff: f32,   // 0.05 for cutout, 0.0 for smooth translucent
    _pad: f32,
}

const AVATAR_WGSL: &str = r#"
struct Camera {
    view_proj: mat4x4<f32>,
};
struct Material {
    emissive_boost: f32,
    opacity: f32,
    alpha_cutoff: f32,
    _pad: f32,
};

@group(0) @binding(0) var<uniform> u_cam: Camera;
@group(1) @binding(0) var t_tex: texture_2d<f32>;
@group(1) @binding(1) var s_tex: sampler;
@group(1) @binding(2) var<uniform> u_mat: Material;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) nrm: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) col: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_nrm: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) col: vec4<f32>,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    var out: VsOut;
    out.clip_pos = u_cam.view_proj * vec4<f32>(in.pos, 1.0);
    out.world_nrm = in.nrm;
    out.uv = in.uv;
    out.col = in.col;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let tex = textureSample(t_tex, s_tex, in.uv);
    let base_alpha = tex.a * in.col.a * u_mat.opacity;
    if (base_alpha < u_mat.alpha_cutoff) {
        discard;
    }

    let n = normalize(in.world_nrm);
    // Exact 3-point PPL Studio Lighting matching PplAvatar3D.cs
    let l1_dir = normalize(vec3<f32>(0.35, 0.52, -0.78));
    let l2_dir = normalize(vec3<f32>(-0.68, 0.25, -0.69));
    let l3_dir = normalize(vec3<f32>(-0.32, 0.22, 0.92));

    let amb = vec3<f32>(108.0 / 255.0, 114.0 / 255.0, 124.0 / 255.0);
    let d1 = max(dot(n, l1_dir), 0.0) * vec3<f32>(148.0 / 255.0, 152.0 / 255.0, 158.0 / 255.0);
    let d2 = max(dot(n, l2_dir), 0.0) * vec3<f32>(64.0 / 255.0, 72.0 / 255.0, 82.0 / 255.0);
    let d3 = max(dot(n, l3_dir), 0.0) * vec3<f32>(90.0 / 255.0, 128.0 / 255.0, 116.0 / 255.0);

    let lit_factor = clamp(amb + d1 + d2 + d3, vec3<f32>(0.35), vec3<f32>(1.18));
    let albedo = tex.rgb * in.col.rgb;
    let lit = albedo * lit_factor;
    let final_rgb = mix(lit, albedo * 1.15, clamp(u_mat.emissive_boost, 0.0, 1.0));
    return vec4<f32>(clamp(final_rgb, vec3<f32>(0.0), vec3<f32>(1.0)), base_alpha);
}
"#;

// ============================================================================
// Scene Data Structures (CPU Mesh Parts + GPU Texture Cache)
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq)]
enum MatKind {
    Standard,
    Glowing,
    Translucent,
    Fullbright,
}

#[derive(Clone)]
struct CpuMeshPart {
    verts: Vec<Vertex3D>,
    indices: Vec<u32>,
    tex_key: String,
    mat_kind: MatKind,
}

#[derive(Clone)]
struct BoneNode {
    name: String,
    origin: [f32; 3],
    base_rot: [f32; 3],
    parts: Vec<CpuMeshPart>,
    children: Vec<BoneNode>,
}

struct GpuTextureEntry {
    _texture: wgpu::Texture,
    bind_group_std: wgpu::BindGroup,
    bind_group_glow: wgpu::BindGroup,
    bind_group_glass: wgpu::BindGroup,
    bind_group_full: wgpu::BindGroup,
}

pub struct Avatar3DScene {
    // Player state & 19-spring physics
    pub yaw_angle: f64,
    pub target_yaw: f64,
    pub is_dragging: bool,
    pub show_rotate_hint: bool,
    has_wings: bool,
    phys_state: [f64; 44],
    phys_out: [f64; 82],

    // Skin & cached static meshes per articulated skeleton bone
    skin: SkinData,
    head_mesh: Vec<CpuMeshPart>,
    torso_mesh: Vec<CpuMeshPart>,
    left_arm_mesh: Vec<CpuMeshPart>,
    right_arm_mesh: Vec<CpuMeshPart>,
    left_leg_mesh: Vec<CpuMeshPart>,
    right_leg_mesh: Vec<CpuMeshPart>,

    // Cosmetic bone trees attached to respective body bones
    head_cosmetics: Vec<BoneNode>,
    torso_cosmetics: Vec<BoneNode>,
    left_arm_cosmetics: Vec<BoneNode>,
    right_arm_cosmetics: Vec<BoneNode>,
    left_leg_cosmetics: Vec<BoneNode>,
    right_leg_cosmetics: Vec<BoneNode>,

    // 6-segment articulated cloth cape & orbiting aura
    cape_segments: Vec<CpuMeshPart>,
    aura_mesh: Option<CpuMeshPart>,

    // CPU texture bank (queued for upload to GPU)
    cpu_textures: HashMap<String, RgbaImage>,
    dirty_textures: Vec<String>,
}

impl Avatar3DScene {
    pub fn new(show_rotate_hint: bool) -> Self {
        let mut s = Self {
            yaw_angle: 18.0,
            target_yaw: 18.0,
            is_dragging: false,
            show_rotate_hint,
            has_wings: false,
            phys_state: [0.0; 44],
            phys_out: [0.0; 82],
            skin: SkinData {
                image: skin_loader::default_pepeland_skin().clone(),
                is_slim: false,
            },
            head_mesh: Vec::new(),
            torso_mesh: Vec::new(),
            left_arm_mesh: Vec::new(),
            right_arm_mesh: Vec::new(),
            left_leg_mesh: Vec::new(),
            right_leg_mesh: Vec::new(),
            head_cosmetics: Vec::new(),
            torso_cosmetics: Vec::new(),
            left_arm_cosmetics: Vec::new(),
            right_arm_cosmetics: Vec::new(),
            left_leg_cosmetics: Vec::new(),
            right_leg_cosmetics: Vec::new(),
            cape_segments: Vec::new(),
            aura_mesh: None,
            cpu_textures: HashMap::new(),
            dirty_textures: Vec::new(),
        };
        s.phys_state[1] = s.yaw_angle;
        s.phys_state[2] = s.yaw_angle;
        s.phys_state[3] = s.target_yaw;
        s.register_texture("__white__", RgbaImage { width: 1, height: 1, data: vec![255, 255, 255, 255] });
        s.register_texture("__pedestal__", build_pedestal_radial_texture(128));
        s.rebuild_player_mesh();
        s.refresh_cosmetics();
        s.step_physics(0.02);
        s
    }

    #[allow(dead_code)]
    pub fn set_yaw(&mut self, deg: f64) {
        self.yaw_angle = deg;
        self.target_yaw = deg;
        self.phys_state[1] = deg;
        self.phys_state[2] = deg;
        self.phys_state[3] = deg;
    }

    pub fn toggle_flip_180(&mut self) {
        let mut norm = self.target_yaw % 360.0;
        if norm > 180.0 { norm -= 360.0; }
        if norm < -180.0 { norm += 360.0; }
        if norm.abs() < 90.0 {
            self.target_yaw += 180.0;
        } else {
            self.target_yaw -= 180.0;
        }
        self.phys_state[3] = self.target_yaw;
    }

    pub fn drag_delta(&mut self, dx: f32) {
        self.yaw_angle -= dx as f64 * 0.72;
        self.target_yaw = self.yaw_angle;
        self.phys_state[1] = self.yaw_angle;
        self.phys_state[3] = self.target_yaw;
    }

    pub fn set_skin(&mut self, skin: SkinData) {
        self.skin = skin;
        self.rebuild_player_mesh();
        // Guard pauldrons shift slightly between slim/classic arms
        self.refresh_cosmetics();
    }

    pub fn step_physics(&mut self, dt: f64) {
        self.phys_state[1] = self.yaw_angle;
        self.phys_state[3] = self.target_yaw;
        let _ = physics::step_physics_slice(
            &mut self.phys_state,
            dt.clamp(0.004, 0.05),
            self.is_dragging,
            &mut self.phys_out,
        );
        self.yaw_angle = self.phys_out[0];
    }

    fn register_texture(&mut self, key: &str, img: RgbaImage) {
        self.cpu_textures.insert(key.to_string(), img);
        self.dirty_textures.push(key.to_string());
    }

    fn rebuild_player_mesh(&mut self) {
        self.head_mesh.clear();
        self.torso_mesh.clear();
        self.left_arm_mesh.clear();
        self.right_arm_mesh.clear();
        self.left_leg_mesh.clear();
        self.right_leg_mesh.clear();

        let opaque = skin_loader::make_opaque_skin_rgba(&self.skin.image);
        self.register_texture("__skin_opaque__", opaque);
        self.register_texture("__skin_overlay__", self.skin.image.clone());

        let pw = self.skin.image.width as i32;
        let ph = self.skin.image.height as i32;
        let is_legacy32 = pw == ph * 2;
        let tex_w = 64.0f32;
        let tex_h = if is_legacy32 { 32.0f32 } else { 64.0f32 };
        let arm_w = if self.skin.is_slim { 3.0f32 } else { 4.0f32 };

        let mut head = new_part("__skin_opaque__", MatKind::Standard);
        add_textured_box(&mut head, -4.0, 24.0, -4.0, 4.0, 32.0, 4.0,
            UvBox::from_rect(8.0, 8.0, 8.0, 8.0), UvBox::from_rect(24.0, 8.0, 8.0, 8.0),
            UvBox::from_rect(16.0, 8.0, 8.0, 8.0), UvBox::from_rect(0.0, 8.0, 8.0, 8.0),
            UvBox::from_rect(8.0, 0.0, 8.0, 8.0), UvBox::from_rect(16.0, 0.0, 8.0, 8.0),
            tex_w, tex_h, None);
        self.head_mesh.push(head);

        let mut torso = new_part("__skin_opaque__", MatKind::Standard);
        add_textured_box(&mut torso, -4.0, 12.0, -2.0, 4.0, 24.0, 2.0,
            UvBox::from_rect(20.0, 20.0, 8.0, 12.0), UvBox::from_rect(32.0, 20.0, 8.0, 12.0),
            UvBox::from_rect(28.0, 20.0, 4.0, 12.0), UvBox::from_rect(16.0, 20.0, 4.0, 12.0),
            UvBox::from_rect(20.0, 16.0, 8.0, 4.0), UvBox::from_rect(28.0, 16.0, 8.0, 4.0),
            tex_w, tex_h, None);
        self.torso_mesh.push(torso);

        let mut rarm = new_part("__skin_opaque__", MatKind::Standard);
        add_textured_box(&mut rarm, 4.0, 12.0, -2.0, 4.0 + arm_w, 24.0, 2.0,
            UvBox::from_rect(44.0, 20.0, arm_w, 12.0), UvBox::from_rect(44.0 + arm_w + 4.0, 20.0, arm_w, 12.0),
            UvBox::from_rect(44.0 + arm_w, 20.0, 4.0, 12.0), UvBox::from_rect(40.0, 20.0, 4.0, 12.0),
            UvBox::from_rect(44.0, 16.0, arm_w, 4.0), UvBox::from_rect(44.0 + arm_w, 16.0, arm_w, 4.0),
            tex_w, tex_h, None);
        self.right_arm_mesh.push(rarm);

        let mut larm = new_part("__skin_opaque__", MatKind::Standard);
        if !is_legacy32 {
            add_textured_box(&mut larm, -4.0 - arm_w, 12.0, -2.0, -4.0, 24.0, 2.0,
                UvBox::from_rect(36.0, 52.0, arm_w, 12.0), UvBox::from_rect(36.0 + arm_w + 4.0, 52.0, arm_w, 12.0),
                UvBox::from_rect(36.0 + arm_w, 52.0, 4.0, 12.0), UvBox::from_rect(32.0, 52.0, 4.0, 12.0),
                UvBox::from_rect(36.0, 48.0, arm_w, 4.0), UvBox::from_rect(36.0 + arm_w, 48.0, arm_w, 4.0),
                tex_w, tex_h, None);
        } else {
            add_textured_box(&mut larm, -4.0 - arm_w, 12.0, -2.0, -4.0, 24.0, 2.0,
                UvBox::from_mirrored_rect(44.0, 20.0, arm_w, 12.0), UvBox::from_mirrored_rect(44.0 + arm_w + 4.0, 20.0, arm_w, 12.0),
                UvBox::from_mirrored_rect(40.0, 20.0, 4.0, 12.0), UvBox::from_mirrored_rect(44.0 + arm_w, 20.0, 4.0, 12.0),
                UvBox::from_mirrored_rect(44.0, 16.0, arm_w, 4.0), UvBox::from_mirrored_rect(44.0 + arm_w, 16.0, arm_w, 4.0),
                tex_w, tex_h, None);
        }
        self.left_arm_mesh.push(larm);

        let mut rleg = new_part("__skin_opaque__", MatKind::Standard);
        add_textured_box(&mut rleg, 0.0, 0.0, -2.0, 4.0, 12.0, 2.0,
            UvBox::from_rect(4.0, 20.0, 4.0, 12.0), UvBox::from_rect(12.0, 20.0, 4.0, 12.0),
            UvBox::from_rect(8.0, 20.0, 4.0, 12.0), UvBox::from_rect(0.0, 20.0, 4.0, 12.0),
            UvBox::from_rect(4.0, 16.0, 4.0, 4.0), UvBox::from_rect(8.0, 16.0, 4.0, 4.0),
            tex_w, tex_h, None);
        self.right_leg_mesh.push(rleg);

        let mut lleg = new_part("__skin_opaque__", MatKind::Standard);
        if !is_legacy32 {
            add_textured_box(&mut lleg, -4.0, 0.0, -2.0, 0.0, 12.0, 2.0,
                UvBox::from_rect(20.0, 52.0, 4.0, 12.0), UvBox::from_rect(28.0, 52.0, 4.0, 12.0),
                UvBox::from_rect(24.0, 52.0, 4.0, 12.0), UvBox::from_rect(16.0, 52.0, 4.0, 12.0),
                UvBox::from_rect(20.0, 48.0, 4.0, 4.0), UvBox::from_rect(24.0, 48.0, 4.0, 4.0),
                tex_w, tex_h, None);
        } else {
            add_textured_box(&mut lleg, -4.0, 0.0, -2.0, 0.0, 12.0, 2.0,
                UvBox::from_mirrored_rect(4.0, 20.0, 4.0, 12.0), UvBox::from_mirrored_rect(12.0, 20.0, 4.0, 12.0),
                UvBox::from_mirrored_rect(0.0, 20.0, 4.0, 12.0), UvBox::from_mirrored_rect(8.0, 20.0, 4.0, 12.0),
                UvBox::from_mirrored_rect(4.0, 16.0, 4.0, 4.0), UvBox::from_mirrored_rect(8.0, 16.0, 4.0, 4.0),
                tex_w, tex_h, None);
        }
        self.left_leg_mesh.push(lleg);

        // Voxel-extruded 3D overlay layers via `ppl_core_lib::voxel` (zero holes!)
        let bgra = skin_loader::rgba_to_bgra(&self.skin.image.data);
        let mut head_ov = new_part("__skin_overlay__", MatKind::Standard);
        add_voxel_overlay_box(&mut head_ov, -4.4, 23.6, -4.4, 4.4, 32.4, 4.4, 0.36,
            &bgra, pw, ph, tex_w as f64, tex_h as f64,
            [40.0, 8.0, 8.0, 8.0], [56.0, 8.0, 8.0, 8.0], [48.0, 8.0, 8.0, 8.0],
            [32.0, 8.0, 8.0, 8.0], [40.0, 0.0, 8.0, 8.0], [48.0, 0.0, 8.0, 8.0]);
        if !head_ov.indices.is_empty() { self.head_mesh.push(head_ov); }

        if !is_legacy32 {
            let mut torso_ov = new_part("__skin_overlay__", MatKind::Standard);
            add_voxel_overlay_box(&mut torso_ov, -4.25, 11.75, -2.25, 4.25, 24.25, 2.25, 0.21,
                &bgra, pw, ph, tex_w as f64, tex_h as f64,
                [20.0, 36.0, 8.0, 12.0], [32.0, 36.0, 8.0, 12.0], [28.0, 36.0, 4.0, 12.0],
                [16.0, 36.0, 4.0, 12.0], [20.0, 32.0, 8.0, 4.0], [28.0, 32.0, 8.0, 4.0]);
            if !torso_ov.indices.is_empty() { self.torso_mesh.push(torso_ov); }

            let aw = arm_w as f64;
            let mut rarm_ov = new_part("__skin_overlay__", MatKind::Standard);
            add_voxel_overlay_box(&mut rarm_ov, 3.76, 11.74, -2.25, 4.0 + arm_w as f64 + 0.25, 24.25, 2.25, 0.21,
                &bgra, pw, ph, tex_w as f64, tex_h as f64,
                [44.0, 36.0, aw, 12.0], [44.0 + aw + 4.0, 36.0, aw, 12.0], [44.0 + aw, 36.0, 4.0, 12.0],
                [40.0, 36.0, 4.0, 12.0], [44.0, 32.0, aw, 4.0], [44.0 + aw, 32.0, aw, 4.0]);
            if !rarm_ov.indices.is_empty() { self.right_arm_mesh.push(rarm_ov); }

            let mut larm_ov = new_part("__skin_overlay__", MatKind::Standard);
            add_voxel_overlay_box(&mut larm_ov, -4.0 - aw - 0.25, 11.74, -2.25, -3.76, 24.25, 2.25, 0.21,
                &bgra, pw, ph, tex_w as f64, tex_h as f64,
                [52.0, 52.0, aw, 12.0], [52.0 + aw + 4.0, 52.0, aw, 12.0], [52.0 + aw, 52.0, 4.0, 12.0],
                [48.0, 52.0, 4.0, 12.0], [52.0, 48.0, aw, 4.0], [52.0 + aw, 48.0, aw, 4.0]);
            if !larm_ov.indices.is_empty() { self.left_arm_mesh.push(larm_ov); }

            let mut rleg_ov = new_part("__skin_overlay__", MatKind::Standard);
            add_voxel_overlay_box(&mut rleg_ov, 0.01, -0.22, -2.24, 4.24, 12.22, 2.24, 0.20,
                &bgra, pw, ph, tex_w as f64, tex_h as f64,
                [4.0, 36.0, 4.0, 12.0], [12.0, 36.0, 4.0, 12.0], [8.0, 36.0, 4.0, 12.0],
                [0.0, 36.0, 4.0, 12.0], [4.0, 32.0, 4.0, 4.0], [8.0, 32.0, 4.0, 4.0]);
            if !rleg_ov.indices.is_empty() { self.right_leg_mesh.push(rleg_ov); }

            let mut lleg_ov = new_part("__skin_overlay__", MatKind::Standard);
            add_voxel_overlay_box(&mut lleg_ov, -4.24, -0.22, -2.24, -0.01, 12.22, 2.24, 0.20,
                &bgra, pw, ph, tex_w as f64, tex_h as f64,
                [4.0, 52.0, 4.0, 12.0], [12.0, 52.0, 4.0, 12.0], [8.0, 52.0, 4.0, 12.0],
                [0.0, 52.0, 4.0, 12.0], [4.0, 48.0, 4.0, 4.0], [8.0, 48.0, 4.0, 4.0]);
            if !lleg_ov.indices.is_empty() { self.left_leg_mesh.push(lleg_ov); }
        }
    }

    pub fn refresh_cosmetics(&mut self) {
        self.head_cosmetics.clear();
        self.torso_cosmetics.clear();
        self.left_arm_cosmetics.clear();
        self.right_arm_cosmetics.clear();
        self.left_leg_cosmetics.clear();
        self.right_leg_cosmetics.clear();
        self.cape_segments.clear();
        self.aura_mesh = None;
        self.has_wings = false;

        // 1. Head
        match cosmetics::get_selected("HEAD").as_str() {
            "PPL_CROWN" => self.attach_bbmodel(BoneTarget::Head, "crown", "crown.png", [0.0, 32.0, 0.0], [0.0; 3], None),
            "PEPE_HAT" => self.attach_bbmodel(BoneTarget::Head, "pepe_hat", "pepe_hat.png", [0.0, 32.0, 0.0], [0.0; 3], None),
            "EMERALD_HALO" => self.attach_bbmodel(BoneTarget::Head, "emerald_halo", "halo.png", [0.0, 32.0, 0.0], [0.0; 3], None),
            "WINTER_HAT" => self.attach_bbmodel(BoneTarget::Head, "winter_hat", "winter_hat.png", [0.0, 32.0, 0.0], [0.0; 3], None),
            "CAT_EARS" => self.attach_bbmodel(BoneTarget::Head, "cat_ears", "cat_ears.png", [0.0, 32.0, 0.0], [0.0; 3], None),
            _ => {}
        }

        // 2. Face
        match cosmetics::get_selected("FACE").as_str() {
            "PEPE_GLASSES" => self.attach_bbmodel(BoneTarget::Head, "face_glasses", "face_glasses.png", [0.0, 24.0, 0.0], [0.0; 3], None),
            "GOLD_MONOCLE" => self.attach_bbmodel(BoneTarget::Head, "face_monocle", "face_monocle.png", [0.0, 24.0, 0.0], [0.0; 3], None),
            "EMERALD_VISOR" => self.attach_bbmodel(BoneTarget::Head, "face_visor", "face_visor.png", [0.0, 24.0, 0.0], [0.0; 3], None),
            _ => {}
        }

        // 3. Wings
        match cosmetics::get_selected("WINGS").as_str() {
            "EMERALD_WINGS" => { self.has_wings = true; self.attach_bbmodel(BoneTarget::Torso, "wings_emerald", "wings_emerald.png", [0.0, 18.8, 2.35], [0.0; 3], None); }
            "SUNSET_WINGS" => { self.has_wings = true; self.attach_bbmodel(BoneTarget::Torso, "wings_sunset", "wings_sunset.png", [0.0, 18.8, 2.35], [0.0; 3], None); }
            "WINTER_WINGS" => { self.has_wings = true; self.attach_bbmodel(BoneTarget::Torso, "wings_winter", "wings_winter.png", [0.0, 18.8, 2.35], [0.0; 3], None); }
            "ENDER_WINGS" => { self.has_wings = true; self.attach_bbmodel(BoneTarget::Torso, "wings_ender", "wings_ender.png", [0.0, 18.8, 2.35], [0.0; 3], None); }
            _ => {}
        }

        // 4. Back
        match cosmetics::get_selected("BACK").as_str() {
            "TRAVEL_PACK" => self.attach_bbmodel(BoneTarget::Torso, "back_pack", "back_pack.png", [0.0, 14.0, 2.05], [0.0; 3], None),
            "PEPE_SHIELD" => self.attach_bbmodel(BoneTarget::Torso, "back_shield", "back_shield.png", [0.0, 14.0, 2.1], [0.0; 3], None),
            "EMERALD_SWORD" => self.attach_bbmodel(BoneTarget::Torso, "back_sword", "back_sword.png", [0.0, 18.5, 2.55], [0.0, 0.0, 42.0], None),
            _ => {}
        }

        // 5. Shoulders
        match cosmetics::get_selected("SHOULDERS").as_str() {
            "MINI_PEPE" => self.attach_bbmodel(BoneTarget::Torso, "shoulder_pepe", "shoulder_pepe.png", [-6.35, 24.0, 0.0], [0.0; 3], None),
            "EMERALD_CRYSTALS" => self.attach_bbmodel(BoneTarget::Torso, "shoulder_crystals", "shoulder_crystals.png", [0.0, 23.6, 0.0], [0.0; 3], None),
            "GUARD_PAULDRONS" => {
                let arm_c = 4.0 + if self.skin.is_slim { 1.5 } else { 2.0 };
                self.attach_bbmodel(BoneTarget::LeftArm, "shoulder_pauldrons", "shoulder_pauldrons.png", [-arm_c + 6.0, 23.2, 0.0], [0.0; 3], Some("left_pauldron"));
                self.attach_bbmodel(BoneTarget::RightArm, "shoulder_pauldrons", "shoulder_pauldrons.png", [arm_c - 6.0, 23.2, 0.0], [0.0; 3], Some("right_pauldron"));
            }
            _ => {}
        }

        // 6. Feet
        let feet_pair = match cosmetics::get_selected("FEET").as_str() {
            "EMERALD_BOOTS" => Some(("feet_emerald", "feet_emerald.png")),
            "SUNSET_BOOTS" => Some(("feet_sunset", "feet_sunset.png")),
            "ICE_SKATES" => Some(("feet_skates", "feet_skates.png")),
            _ => None,
        };
        if let Some((mn, tf)) = feet_pair {
            self.attach_bbmodel(BoneTarget::LeftLeg, mn, tf, [0.02, 0.0, 0.0], [0.0; 3], Some("left_foot"));
            self.attach_bbmodel(BoneTarget::RightLeg, mn, tf, [-0.02, 0.0, 0.0], [0.0; 3], Some("right_foot"));
        }

        // 7. 6-Segment Articulated Cloth Cape
        let cape_key = cosmetics::get_selected("CAPES");
        self.build_cape(&cape_key);

        // 8. Orbiting Aura
        let aura_key = cosmetics::get_selected("AURA");
        self.build_aura(&aura_key);
    }

    fn attach_bbmodel(
        &mut self,
        target: BoneTarget,
        model_name: &str,
        tex_file: &str,
        offset: [f32; 3],
        base_rot: [f32; 3],
        only_root_group: Option<&str>,
    ) {
        let model = match bbmodel::load_bbmodel(model_name) {
            Some(m) if !m.cubes.is_empty() => m,
            _ => return,
        };
        let tex_key = format!("bb:{}", model_name);
        if !self.cpu_textures.contains_key(&tex_key) {
            if let Some(img) = bbmodel::load_cosmetic_texture_or_embedded(tex_file, &model.embedded_png_base64) {
                self.register_texture(&tex_key, img);
            } else {
                return;
            }
        }
        let wrapper = build_bbmodel_tree(&model, &tex_key, offset, base_rot, only_root_group);
        match target {
            BoneTarget::Head => self.head_cosmetics.push(wrapper),
            BoneTarget::Torso => self.torso_cosmetics.push(wrapper),
            BoneTarget::LeftArm => self.left_arm_cosmetics.push(wrapper),
            BoneTarget::RightArm => self.right_arm_cosmetics.push(wrapper),
            BoneTarget::LeftLeg => self.left_leg_cosmetics.push(wrapper),
            BoneTarget::RightLeg => self.right_leg_cosmetics.push(wrapper),
        }
    }

    fn build_cape(&mut self, key: &str) {
        let capes_dir = pack::launcher_dir().join("assets").join("capes");
        let path = match key {
            "PEPE_CLASSIC" => Some(capes_dir.join("pepeland_classic.png")),
            "PEPE_SUNSET" => Some(capes_dir.join("pepeland_sunset.png")),
            "EMERALD_AURORA" => Some(capes_dir.join("emerald_aurora.png")),
            "MIDNIGHT_MINIMAL" => Some(capes_dir.join("midnight_minimal.png")),
            "PEPE_GOLD" => Some(capes_dir.join("pepeland_gold.png")),
            "WINTER_FROST" => Some(capes_dir.join("winter_frost.png")),
            "CUSTOM" => Some(cosmetics::get_custom_cape_path()),
            _ => None,
        };
        let path = match path {
            Some(p) if p.exists() => p,
            _ => return,
        };
        let img = match bbmodel::decode_png_file_rgba(&path) {
            Some(i) => i,
            None => return,
        };
        let is_std_2to1 = img.width == img.height * 2 && img.width >= 22 && img.height >= 17;
        let tex_key = format!("cape:{}", key);
        self.register_texture(&tex_key, img);

        const SEGS: usize = 6;
        let seg_h = 16.0 / SEGS as f32;
        for i in 0..SEGS {
            let mut part = new_part(&tex_key, MatKind::Standard);
            if is_std_2to1 {
                let v_start = 1.0 + (16.0 * i as f32 / SEGS as f32);
                let v_len = 16.0 / SEGS as f32;
                let u_top = if i == 0 { UvBox::from_rect(1.0, 0.0, 10.0, 1.0) } else { UvBox::default() };
                let u_bot = if i == SEGS - 1 { UvBox::from_rect(11.0, 0.0, 10.0, 1.0) } else { UvBox::default() };
                add_textured_box(&mut part, -5.0, -seg_h - 0.04, 0.0, 5.0, 0.04, 0.9,
                    UvBox::from_rect(12.0, v_start, 10.0, v_len),
                    UvBox::from_rect(1.0, v_start, 10.0, v_len),
                    UvBox::from_rect(11.0, v_start, 1.0, v_len),
                    UvBox::from_rect(0.0, v_start, 1.0, v_len),
                    u_top, u_bot, 64.0, 32.0, None);
            } else {
                let nf0 = i as f32 / SEGS as f32;
                let nf1 = (i + 1) as f32 / SEGS as f32;
                let strip = UvBox::from_coords(0.0, nf0, 1.0, nf1);
                add_textured_box(&mut part, -5.0, -seg_h - 0.04, 0.0, 5.0, 0.04, 0.9,
                    strip, strip, strip, strip,
                    if i == 0 { strip } else { UvBox::default() },
                    if i == SEGS - 1 { strip } else { UvBox::default() },
                    1.0, 1.0, None);
            }
            self.cape_segments.push(part);
        }
    }

    fn build_aura(&mut self, key: &str) {
        let uv = match key {
            "FIREFLIES" => UvBox::from_rect(0.0, 0.0, 32.0, 32.0),
            "SNOWFLAKES" => UvBox::from_rect(32.0, 0.0, 32.0, 32.0),
            "EMERALD_ORBIT" => UvBox::from_rect(0.0, 32.0, 32.0, 32.0),
            "GOLD_STARS" => UvBox::from_rect(32.0, 32.0, 32.0, 32.0),
            _ => return,
        };
        let tex_key = "cos:aura_particles".to_string();
        if !self.cpu_textures.contains_key(&tex_key) {
            let p = pack::launcher_dir().join("assets").join("cosmetics").join("aura_particles.png");
            if let Some(img) = bbmodel::decode_png_file_rgba(&p) {
                self.register_texture(&tex_key, img);
            } else {
                return;
            }
        }

        let heights = [9.0f32, 14.5, 20.5, 26.5, 11.5, 17.5, 23.5, 28.0];
        let radii = [10.2f32, 11.0, 10.4, 10.8, 11.2, 10.1, 10.9, 10.3];
        let sizes = [2.7f32, 3.1, 2.5, 2.9, 2.6, 3.2, 2.8, 2.4];
        let mut part = new_part(&tex_key, MatKind::Fullbright);
        for i in 0..8 {
            let rad = (i as f32 * 45.0) * PI / 180.0;
            let px = rad.cos() * radii[i];
            let pz = rad.sin() * radii[i];
            let py = heights[i];
            let hs = sizes[i] * 0.5;
            let tf = Mat4::translate(px, py, pz).mul(Mat4::rotate_y_deg(i as f32 * 33.0));
            add_quad_tf(&mut part, [hs, hs, 0.0], [-hs, hs, 0.0], [-hs, -hs, 0.0], [hs, -hs, 0.0], [0.0, 0.0, -1.0], uv, 64.0, 64.0, Some(tf));
            add_quad_tf(&mut part, [0.0, hs, hs], [0.0, hs, -hs], [0.0, -hs, -hs], [0.0, -hs, hs], [1.0, 0.0, 0.0], uv, 64.0, 64.0, Some(tf));
        }
        self.aura_mesh = Some(part);
    }
}

#[derive(Clone, Copy)]
enum BoneTarget {
    Head,
    Torso,
    LeftArm,
    RightArm,
    LeftLeg,
    RightLeg,
}

// ============================================================================
// GPU Renderer (`wgpu` Pipeline + Per-Scene Offscreen Color/Depth Target)
// ============================================================================

pub struct Avatar3DRenderer {
    pipeline_opaque: wgpu::RenderPipeline,
    pipeline_trans: wgpu::RenderPipeline,
    cam_buf: wgpu::Buffer,
    cam_bg: wgpu::BindGroup,
    mat_bgl: wgpu::BindGroupLayout,
    sampler_nearest: wgpu::Sampler,
    sampler_linear: wgpu::Sampler,
    mat_buf_std: wgpu::Buffer,
    mat_buf_glow: wgpu::Buffer,
    mat_buf_glass: wgpu::Buffer,
    mat_buf_full: wgpu::Buffer,
    textures: HashMap<String, GpuTextureEntry>,
    pedestal_disc: CpuMeshPart,
    pedestal_ring: CpuMeshPart,
}

pub struct AvatarRenderTarget {
    pub width: u32,
    pub height: u32,
    #[allow(dead_code)]
    pub color_tex: wgpu::Texture,
    pub color_view: wgpu::TextureView,
    pub depth_view: wgpu::TextureView,
    pub egui_tex_id: Option<egui::TextureId>,
}

impl Avatar3DRenderer {
    pub fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ppl_avatar3d_shader"),
            source: wgpu::ShaderSource::Wgsl(AVATAR_WGSL.into()),
        });

        let cam_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("avatar_cam_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let mat_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("avatar_mat_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("avatar_pipe_layout"),
            bind_group_layouts: &[&cam_bgl, &mat_bgl],
            push_constant_ranges: &[],
        });

        let vbuf_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex3D>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 24, shader_location: 2 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 32, shader_location: 3 },
            ],
        };

        let make_pipe = |label: &str, depth_write: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipe_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[vbuf_layout.clone()],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: depth_write,
                    depth_compare: wgpu::CompareFunction::LessEqual,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };

        let pipeline_opaque = make_pipe("avatar_opaque_pipe", true);
        let pipeline_trans = make_pipe("avatar_trans_pipe", false);

        let cam_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("avatar_cam_buf"),
            size: std::mem::size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let cam_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("avatar_cam_bg"),
            layout: &cam_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: cam_buf.as_entire_binding(),
            }],
        });

        let sampler_nearest = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let sampler_linear = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let make_mat_buf = |u: MaterialUniform| {
            let b = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("avatar_mat_buf"),
                size: std::mem::size_of::<MaterialUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: true,
            });
            b.slice(..).get_mapped_range_mut().copy_from_slice(bytemuck::bytes_of(&u));
            b.unmap();
            b
        };

        Self {
            pipeline_opaque,
            pipeline_trans,
            cam_buf,
            cam_bg,
            mat_bgl,
            sampler_nearest,
            sampler_linear,
            mat_buf_std: make_mat_buf(MaterialUniform { emissive_boost: 0.0, opacity: 1.0, alpha_cutoff: 0.06, _pad: 0.0 }),
            mat_buf_glow: make_mat_buf(MaterialUniform { emissive_boost: 0.58, opacity: 1.0, alpha_cutoff: 0.06, _pad: 0.0 }),
            mat_buf_glass: make_mat_buf(MaterialUniform { emissive_boost: 0.32, opacity: 0.80, alpha_cutoff: 0.02, _pad: 0.0 }),
            mat_buf_full: make_mat_buf(MaterialUniform { emissive_boost: 1.0, opacity: 1.0, alpha_cutoff: 0.02, _pad: 0.0 }),
            textures: HashMap::new(),
            pedestal_disc: create_disc_part(9.4, -0.38, 36),
            pedestal_ring: create_ring_part(6.8, 7.25, -0.34, 40),
        }
    }

    pub fn ensure_target(
        &self,
        device: &wgpu::Device,
        egui_renderer: &mut egui_wgpu::Renderer,
        target: &mut Option<AvatarRenderTarget>,
        width: u32,
        height: u32,
    ) -> egui::TextureId {
        let w = width.clamp(64, 1400);
        let h = height.clamp(64, 1400);
        if let Some(t) = target.as_ref() {
            if t.width == w && t.height == h {
                if let Some(id) = t.egui_tex_id {
                    return id;
                }
            }
        }
        let color_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("avatar_color_rt"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let color_view = color_tex.create_view(&Default::default());
        let depth_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("avatar_depth_rt"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let depth_view = depth_tex.create_view(&Default::default());

        let tid = if let Some(old) = target.as_mut() {
            if let Some(id) = old.egui_tex_id {
                egui_renderer.update_egui_texture_from_wgpu_texture(
                    device,
                    &color_view,
                    wgpu::FilterMode::Linear,
                    id,
                );
                id
            } else {
                egui_renderer.register_native_texture(device, &color_view, wgpu::FilterMode::Linear)
            }
        } else {
            egui_renderer.register_native_texture(device, &color_view, wgpu::FilterMode::Linear)
        };

        *target = Some(AvatarRenderTarget {
            width: w,
            height: h,
            color_tex,
            color_view,
            depth_view,
            egui_tex_id: Some(tid),
        });
        tid
    }

    fn sync_textures(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, scene: &mut Avatar3DScene) {
        let dirty: Vec<String> = scene.dirty_textures.drain(..).collect();
        for key in dirty {
            if let Some(img) = scene.cpu_textures.get(&key) {
                self.upload_texture(device, queue, &key, img, key == "__pedestal__");
            }
        }
        // Also ensure every referenced texture exists if a second scene shares the renderer
        for (key, img) in &scene.cpu_textures {
            if !self.textures.contains_key(key) {
                self.upload_texture(device, queue, key, img, key == "__pedestal__");
            }
        }
    }

    fn upload_texture(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, key: &str, img: &RgbaImage, linear: bool) {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(key),
            size: wgpu::Extent3d { width: img.width, height: img.height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &img.data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(img.width * 4),
                rows_per_image: Some(img.height),
            },
            wgpu::Extent3d { width: img.width, height: img.height, depth_or_array_layers: 1 },
        );
        let view = tex.create_view(&Default::default());
        let samp = if linear { &self.sampler_linear } else { &self.sampler_nearest };
        let make_bg = |mbuf: &wgpu::Buffer| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(key),
                layout: &self.mat_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(samp) },
                    wgpu::BindGroupEntry { binding: 2, resource: mbuf.as_entire_binding() },
                ],
            })
        };
        let entry = GpuTextureEntry {
            bind_group_std: make_bg(&self.mat_buf_std),
            bind_group_glow: make_bg(&self.mat_buf_glow),
            bind_group_glass: make_bg(&self.mat_buf_glass),
            bind_group_full: make_bg(&self.mat_buf_full),
            _texture: tex,
        };
        self.textures.insert(key.to_string(), entry);
    }

    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &mut Avatar3DScene,
        target: &AvatarRenderTarget,
    ) {
        self.sync_textures(device, queue, scene);

        // Camera framing matched 1:1 with original `01_play.png` & `02_wardrobe.png`
        // (comfortable breathing room above head/hat and below pedestal above PLAY button)
        let aspect = (target.width as f32 / target.height.max(1) as f32).clamp(0.45, 4.2);
        let half_w = if scene.has_wings { 24.0f32 } else { 17.5f32 };
        let half_h = if scene.show_rotate_hint { 27.6f32 } else { 26.8f32 };
        let target_y = if scene.show_rotate_hint { 15.6f32 } else { 16.0f32 };
        let tan_half_x = (34.0f32 * 0.5 * PI / 180.0).tan();
        let tan_half_y = tan_half_x / aspect;
        let dist = (half_w / tan_half_x).max(half_h / tan_half_y).max(66.0);
        let cam_y = target_y + 2.4;

        let view = Mat4::look_at_rh([0.0, cam_y, -dist], [0.0, target_y, 0.0], [0.0, 1.0, 0.0]);
        let proj = Mat4::perspective_rh_fovx(34.0, aspect, 1.0, 300.0);
        let vp = proj.mul(view);
        queue.write_buffer(&self.cam_buf, 0, bytemuck::bytes_of(&CameraUniform { view_proj: vp.0 }));

        // Collect all transformed draw batches (opaque first, translucent second)
        let mut opaque_batches: Vec<(String, MatKind, Vec<Vertex3D>, Vec<u32>)> = Vec::new();
        let mut trans_batches: Vec<(String, MatKind, Vec<Vertex3D>, Vec<u32>)> = Vec::new();

        // Pedestal disc & glowing emerald ring (translucent)
        emit_part(&self.pedestal_disc, Mat4::IDENTITY, &mut opaque_batches, &mut trans_batches);
        emit_part(&self.pedestal_ring, Mat4::IDENTITY, &mut opaque_batches, &mut trans_batches);

        // Articulated skeleton matrices driven by Rust 19-spring physics (`scene.phys_out`)
        let o = &scene.phys_out;
        let player_root = Mat4::translate(0.0, o[1] as f32, 0.0).mul(Mat4::rotate_y_deg(o[0] as f32));
        let torso_tf = player_root.mul(Mat4::pivot_rot_xyz(0.0, 12.0, 0.0, o[2] as f32, o[3] as f32, 0.0));
        let head_tf = torso_tf.mul(Mat4::pivot_rot_xyz(0.0, 24.0, 0.0, o[4] as f32, o[5] as f32, o[6] as f32));
        let larm_tf = torso_tf.mul(Mat4::pivot_rot_xyz(-4.0, 22.5, 0.0, o[7] as f32, 0.0, o[9] as f32));
        let rarm_tf = torso_tf.mul(Mat4::pivot_rot_xyz(4.0, 22.5, 0.0, o[8] as f32, 0.0, o[10] as f32));
        let lleg_tf = player_root.mul(Mat4::pivot_rot_xyz(-2.0, 12.0, 0.0, o[11] as f32, 0.0, 0.0));
        let rleg_tf = player_root.mul(Mat4::pivot_rot_xyz(2.0, 12.0, 0.0, o[12] as f32, 0.0, 0.0));

        for p in &scene.head_mesh { emit_part(p, head_tf, &mut opaque_batches, &mut trans_batches); }
        for p in &scene.torso_mesh { emit_part(p, torso_tf, &mut opaque_batches, &mut trans_batches); }
        for p in &scene.left_arm_mesh { emit_part(p, larm_tf, &mut opaque_batches, &mut trans_batches); }
        for p in &scene.right_arm_mesh { emit_part(p, rarm_tf, &mut opaque_batches, &mut trans_batches); }
        for p in &scene.left_leg_mesh { emit_part(p, lleg_tf, &mut opaque_batches, &mut trans_batches); }
        for p in &scene.right_leg_mesh { emit_part(p, rleg_tf, &mut opaque_batches, &mut trans_batches); }

        for n in &scene.head_cosmetics { emit_bone_tree(n, head_tf, o, &mut opaque_batches, &mut trans_batches); }
        for n in &scene.torso_cosmetics { emit_bone_tree(n, torso_tf, o, &mut opaque_batches, &mut trans_batches); }
        for n in &scene.left_arm_cosmetics { emit_bone_tree(n, larm_tf, o, &mut opaque_batches, &mut trans_batches); }
        for n in &scene.right_arm_cosmetics { emit_bone_tree(n, rarm_tf, o, &mut opaque_batches, &mut trans_batches); }
        for n in &scene.left_leg_cosmetics { emit_bone_tree(n, lleg_tf, o, &mut opaque_batches, &mut trans_batches); }
        for n in &scene.right_leg_cosmetics { emit_bone_tree(n, rleg_tf, o, &mut opaque_batches, &mut trans_batches); }

        // 6-Segment Articulated Cloth Cape
        if !scene.cape_segments.is_empty() {
            let seg_h = 16.0 / scene.cape_segments.len() as f32;
            let mut cur_tf = torso_tf;
            for (i, seg) in scene.cape_segments.iter().enumerate() {
                let pitch = o[13 + i.min(5)] as f32;
                let roll = o[19 + i.min(5)] as f32;
                let local = if i == 0 {
                    Mat4::translate(0.0, 23.6, 2.15)
                        .mul(Mat4::rotate_z_deg(roll))
                        .mul(Mat4::rotate_x_deg(pitch))
                } else {
                    Mat4::translate(0.0, -seg_h, 0.0)
                        .mul(Mat4::rotate_z_deg(roll))
                        .mul(Mat4::rotate_x_deg(pitch))
                };
                cur_tf = cur_tf.mul(local);
                emit_part(seg, cur_tf, &mut opaque_batches, &mut trans_batches);
            }
        }

        // Orbiting Aura
        if let Some(aura) = &scene.aura_mesh {
            let aura_tf = torso_tf
                .mul(Mat4::translate(0.0, o[81] as f32, 0.0))
                .mul(Mat4::rotate_y_deg(o[80] as f32));
            emit_part(aura, aura_tf, &mut opaque_batches, &mut trans_batches);
        }

        // Build flat GPU vertex & index buffers for this frame
        let mut all_verts: Vec<Vertex3D> = Vec::with_capacity(4096);
        let mut all_indices: Vec<u32> = Vec::with_capacity(6144);
        struct DrawCmd {
            tex_key: String,
            mat_kind: MatKind,
            is_trans: bool,
            index_start: u32,
            index_count: u32,
        }
        let mut draws: Vec<DrawCmd> = Vec::new();

        for (is_trans, list) in [(false, opaque_batches), (true, trans_batches)] {
            for (tk, mk, vs, is) in list {
                if is.is_empty() || !self.textures.contains_key(&tk) {
                    continue;
                }
                let v_base = all_verts.len() as u32;
                let i_start = all_indices.len() as u32;
                all_verts.extend_from_slice(&vs);
                for idx in is {
                    all_indices.push(v_base + idx);
                }
                let i_count = all_indices.len() as u32 - i_start;
                draws.push(DrawCmd {
                    tex_key: tk,
                    mat_kind: mk,
                    is_trans,
                    index_start: i_start,
                    index_count: i_count,
                });
            }
        }

        if all_verts.is_empty() || all_indices.is_empty() {
            return;
        }

        let vb = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("avatar_frame_vb"),
            size: (all_verts.len() * std::mem::size_of::<Vertex3D>()) as u64,
            usage: wgpu::BufferUsages::VERTEX,
            mapped_at_creation: true,
        });
        vb.slice(..).get_mapped_range_mut().copy_from_slice(bytemuck::cast_slice(&all_verts));
        vb.unmap();

        let ib = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("avatar_frame_ib"),
            size: (all_indices.len() * std::mem::size_of::<u32>()) as u64,
            usage: wgpu::BufferUsages::INDEX,
            mapped_at_creation: true,
        });
        ib.slice(..).get_mapped_range_mut().copy_from_slice(bytemuck::cast_slice(&all_indices));
        ib.unmap();

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("avatar_render_enc"),
        });
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("avatar_rpass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.color_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &target.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });

            rpass.set_bind_group(0, &self.cam_bg, &[]);
            rpass.set_vertex_buffer(0, vb.slice(..));
            rpass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);

            for d in &draws {
                rpass.set_pipeline(if d.is_trans { &self.pipeline_trans } else { &self.pipeline_opaque });
                if let Some(tex) = self.textures.get(&d.tex_key) {
                    let bg = match d.mat_kind {
                        MatKind::Standard => &tex.bind_group_std,
                        MatKind::Glowing => &tex.bind_group_glow,
                        MatKind::Translucent => &tex.bind_group_glass,
                        MatKind::Fullbright => &tex.bind_group_full,
                    };
                    rpass.set_bind_group(1, bg, &[]);
                    rpass.draw_indexed(d.index_start..d.index_start + d.index_count, 0, 0..1);
                }
            }
        }
        queue.submit(Some(encoder.finish()));
    }
}

// ============================================================================
// Bone Physics Lookup & Geometry Builders
// ============================================================================

fn bone_dynamic_delta(name: &str, o: &[f64; 82]) -> ([f32; 3], [f32; 3]) {
    let n = name.to_ascii_lowercase();
    match n.as_str() {
        "left_inner" => ([0.0, o[25] as f32, o[26] as f32], [0.0; 3]),
        "right_inner" => ([0.0, o[27] as f32, o[28] as f32], [0.0; 3]),
        "left_outer" => ([0.0, o[29] as f32, o[30] as f32], [0.0; 3]),
        "right_outer" => ([0.0, o[31] as f32, o[32] as f32], [0.0; 3]),
        "phys_tail_1" => ([o[33] as f32, 0.0, o[34] as f32], [0.0; 3]),
        "phys_tail_2" => ([o[35] as f32, 0.0, o[36] as f32], [0.0; 3]),
        "phys_pom" => ([o[37] as f32, 0.0, o[38] as f32], [0.0; 3]),
        "phys_ear_l" => ([o[39] as f32, 0.0, o[40] as f32], [0.0; 3]),
        "phys_ear_r" => ([o[41] as f32, 0.0, o[42] as f32], [0.0; 3]),
        "phys_flap_l" => ([o[43] as f32, 0.0, o[44] as f32], [0.0; 3]),
        "phys_flap_r" => ([o[45] as f32, 0.0, o[46] as f32], [0.0; 3]),
        "phys_sway_l" => ([o[47] as f32, 0.0, o[48] as f32], [0.0; 3]),
        "phys_sway_r" => ([o[49] as f32, 0.0, o[50] as f32], [0.0; 3]),
        "phys_chain_1" => ([o[51] as f32, 0.0, o[52] as f32], [0.0; 3]),
        "phys_chain_2" => ([o[53] as f32, 0.0, o[54] as f32], [0.0; 3]),
        "phys_chain_3" => ([o[55] as f32, 0.0, o[56] as f32], [0.0; 3]),
        "phys_antenna" => ([o[57] as f32, 0.0, o[58] as f32], [0.0; 3]),
        "phys_lantern" => ([o[59] as f32, 0.0, o[60] as f32], [0.0; 3]),
        "phys_tassel" => ([o[61] as f32, 0.0, o[62] as f32], [0.0; 3]),
        "phys_head" => ([o[63] as f32, o[64] as f32, o[65] as f32], [0.0; 3]),
        "phys_scarf" => ([o[66] as f32, 0.0, o[67] as f32], [0.0; 3]),
        "phys_leg_l" => ([o[68] as f32, 0.0, 0.0], [0.0; 3]),
        "phys_leg_r" => ([o[69] as f32, 0.0, 0.0], [0.0; 3]),
        "phys_arm_l" => ([o[70] as f32, 0.0, 0.0], [0.0; 3]),
        "phys_arm_r" => ([o[71] as f32, 0.0, 0.0], [0.0; 3]),
        "phys_ring" => ([5.0, o[72] as f32, 0.0], [0.0, o[73] as f32, 0.0]),
        "phys_orbit" => ([-4.0, o[74] as f32, 0.0], [0.0, o[75] as f32, 0.0]),
        "phys_crystal_l" => ([0.0, o[76] as f32, 0.0], [0.0, o[77] as f32, 0.0]),
        "phys_crystal_r" => ([0.0, o[78] as f32, 0.0], [0.0, o[79] as f32, 0.0]),
        _ => ([0.0; 3], [0.0; 3]),
    }
}

fn emit_bone_tree(
    node: &BoneNode,
    parent_tf: Mat4,
    o: &[f64; 82],
    opaque: &mut Vec<(String, MatKind, Vec<Vertex3D>, Vec<u32>)>,
    trans: &mut Vec<(String, MatKind, Vec<Vertex3D>, Vec<u32>)>,
) {
    let (dr, dt) = bone_dynamic_delta(&node.name, o);
    let rx = node.base_rot[0] + dr[0];
    let ry = node.base_rot[1] + dr[1];
    let rz = node.base_rot[2] + dr[2];
    let local = Mat4::translate(dt[0], dt[1], dt[2])
        .mul(Mat4::pivot_rot_xyz(node.origin[0], node.origin[1], node.origin[2], rx, ry, rz));
    let world = parent_tf.mul(local);
    for p in &node.parts {
        emit_part(p, world, opaque, trans);
    }
    for c in &node.children {
        emit_bone_tree(c, world, o, opaque, trans);
    }
}

fn emit_part(
    part: &CpuMeshPart,
    tf: Mat4,
    opaque: &mut Vec<(String, MatKind, Vec<Vertex3D>, Vec<u32>)>,
    trans: &mut Vec<(String, MatKind, Vec<Vertex3D>, Vec<u32>)>,
) {
    if part.indices.is_empty() {
        return;
    }
    let mut verts = Vec::with_capacity(part.verts.len());
    for v in &part.verts {
        verts.push(Vertex3D {
            pos: tf.transform_point(v.pos),
            nrm: tf.transform_dir(v.nrm),
            uv: v.uv,
            color: v.color,
        });
    }
    let is_trans = matches!(part.mat_kind, MatKind::Translucent)
        || part.tex_key == "__pedestal__"
        || part.tex_key == "__white__";
    let dst = if is_trans { trans } else { opaque };
    dst.push((part.tex_key.clone(), part.mat_kind, verts, part.indices.clone()));
}

fn build_bbmodel_tree(
    model: &ParsedBbModel,
    tex_key: &str,
    offset: [f32; 3],
    base_rot: [f32; 3],
    only_root_group: Option<&str>,
) -> BoneNode {
    let mut root = BoneNode {
        name: String::new(),
        origin: [0.0; 3],
        base_rot,
        parts: Vec::new(),
        children: Vec::new(),
    };
    let mut used = std::collections::HashSet::new();

    // Wrap offset as a child translation or apply directly to cube vertices
    let off_tf = Mat4::translate(offset[0], offset[1], offset[2]);
    let mut inner_children = Vec::new();
    let mut inner_parts = Vec::new();

    if !model.root_groups.is_empty() {
        for grp in &model.root_groups {
            if let Some(filter) = only_root_group {
                if !grp.name.eq_ignore_ascii_case(filter) {
                    continue;
                }
            }
            inner_children.push(build_bb_group_node(grp, model, tex_key, &mut used));
        }
        if only_root_group.is_none() {
            for c in &model.cubes {
                if !c.uuid.is_empty() && used.contains(&c.uuid.to_ascii_lowercase()) {
                    continue;
                }
                inner_parts.push(build_bb_cube_part(c, tex_key, model.res_w, model.res_h));
            }
        }
    } else {
        for c in &model.cubes {
            inner_parts.push(build_bb_cube_part(c, tex_key, model.res_w, model.res_h));
        }
    }

    // Apply model-level offset into a static wrapper node (shift origins + vertices via offset)
    if offset[0].abs() > 1e-4 || offset[1].abs() > 1e-4 || offset[2].abs() > 1e-4 {
        fn shift_node(n: &mut BoneNode, d: [f32; 3], tf: Mat4) {
            n.origin[0] += d[0];
            n.origin[1] += d[1];
            n.origin[2] += d[2];
            for p in &mut n.parts {
                for v in &mut p.verts {
                    v.pos = tf.transform_point(v.pos);
                }
            }
            for c in &mut n.children {
                shift_node(c, d, tf);
            }
        }
        for p in &mut inner_parts {
            for v in &mut p.verts {
                v.pos = off_tf.transform_point(v.pos);
            }
        }
        for c in &mut inner_children {
            shift_node(c, offset, off_tf);
        }
        root.origin = offset;
    }

    root.parts = inner_parts;
    root.children = inner_children;
    root
}

fn build_bb_group_node(
    grp: &BbGroupNode,
    model: &ParsedBbModel,
    tex_key: &str,
    used: &mut std::collections::HashSet<String>,
) -> BoneNode {
    let mut node = BoneNode {
        name: grp.name.clone(),
        origin: grp.origin,
        base_rot: grp.rotation,
        parts: Vec::new(),
        children: Vec::new(),
    };
    for id in &grp.cube_uuids {
        if let Some(&idx) = model.cube_by_uuid.get(&id.to_ascii_lowercase()) {
            used.insert(id.to_ascii_lowercase());
            node.parts.push(build_bb_cube_part(&model.cubes[idx], tex_key, model.res_w, model.res_h));
        }
    }
    for ch in &grp.children {
        node.children.push(build_bb_group_node(ch, model, tex_key, used));
    }
    node
}

fn build_bb_cube_part(c: &BbCube, tex_key: &str, res_w: f32, res_h: f32) -> CpuMeshPart {
    let nl = c.name.to_ascii_lowercase();
    let mat_kind = if nl.contains("glass") || nl.starts_with("hud_") {
        MatKind::Translucent
    } else if c.light_emission > 0 {
        MatKind::Glowing
    } else {
        MatKind::Standard
    };
    let mut part = new_part(tex_key, mat_kind);
    let tf = if c.rotation[0].abs() > 1e-3 || c.rotation[1].abs() > 1e-3 || c.rotation[2].abs() > 1e-3 {
        Some(Mat4::pivot_rot_xyz(
            c.origin[0], c.origin[1], c.origin[2],
            c.rotation[0], c.rotation[1], c.rotation[2],
        ))
    } else {
        None
    };
    add_textured_box(
        &mut part,
        c.from[0], c.from[1], c.from[2],
        c.to[0], c.to[1], c.to[2],
        c.north, c.south, c.west, c.east, c.up, c.down,
        res_w, res_h, tf,
    );
    part
}

fn new_part(tex_key: &str, mat_kind: MatKind) -> CpuMeshPart {
    CpuMeshPart {
        verts: Vec::new(),
        indices: Vec::new(),
        tex_key: tex_key.to_string(),
        mat_kind,
    }
}

#[allow(clippy::too_many_arguments)]
fn add_textured_box(
    part: &mut CpuMeshPart,
    x1: f32, y1: f32, z1: f32,
    x2: f32, y2: f32, z2: f32,
    north: UvBox, south: UvBox, left: UvBox, right: UvBox, up: UvBox, down: UvBox,
    tex_w: f32, tex_h: f32, tf: Option<Mat4>,
) {
    // Matches PplAvatar3D.cs AddTexturedBox face winding & orientation 1:1
    if north.enabled {
        add_quad_tf(part, [x2, y2, z1], [x1, y2, z1], [x1, y1, z1], [x2, y1, z1], [0.0, 0.0, -1.0], north, tex_w, tex_h, tf);
    }
    if south.enabled {
        add_quad_tf(part, [x1, y2, z2], [x2, y2, z2], [x2, y1, z2], [x1, y1, z2], [0.0, 0.0, 1.0], south, tex_w, tex_h, tf);
    }
    if right.enabled {
        add_quad_tf(part, [x2, y2, z2], [x2, y2, z1], [x2, y1, z1], [x2, y1, z2], [1.0, 0.0, 0.0], right, tex_w, tex_h, tf);
    }
    if left.enabled {
        add_quad_tf(part, [x1, y2, z1], [x1, y2, z2], [x1, y1, z2], [x1, y1, z1], [-1.0, 0.0, 0.0], left, tex_w, tex_h, tf);
    }
    if up.enabled {
        add_quad_tf(part, [x2, y2, z2], [x1, y2, z2], [x1, y2, z1], [x2, y2, z1], [0.0, 1.0, 0.0], up, tex_w, tex_h, tf);
    }
    if down.enabled {
        add_quad_tf(part, [x2, y1, z1], [x1, y1, z1], [x1, y1, z2], [x2, y1, z2], [0.0, -1.0, 0.0], down, tex_w, tex_h, tf);
    }
}

#[allow(clippy::too_many_arguments)]
fn add_quad_tf(
    part: &mut CpuMeshPart,
    tl: [f32; 3], tr: [f32; 3], br: [f32; 3], bl: [f32; 3],
    nrm: [f32; 3], uv: UvBox, tex_w: f32, tex_h: f32, tf: Option<Mat4>,
) {
    let mut u1 = uv.u1 / tex_w;
    let mut v1 = uv.v1 / tex_h;
    let mut u2 = uv.u2 / tex_w;
    let mut v2 = uv.v2 / tex_h;
    let eps = 0.0002f32;
    if u2 > u1 + eps * 2.0 { u1 += eps; u2 -= eps; } else if u1 > u2 + eps * 2.0 { u1 -= eps; u2 += eps; }
    if v2 > v1 + eps * 2.0 { v1 += eps; v2 -= eps; } else if v1 > v2 + eps * 2.0 { v1 -= eps; v2 += eps; }

    let (p0, p1, p2, p3, nn) = match tf {
        Some(m) => (m.transform_point(tl), m.transform_point(tr), m.transform_point(br), m.transform_point(bl), m.transform_dir(nrm)),
        None => (tl, tr, br, bl, nrm),
    };
    let base = part.verts.len() as u32;
    let white = [1.0; 4];
    part.verts.push(Vertex3D { pos: p0, nrm: nn, uv: [u1, v1], color: white });
    part.verts.push(Vertex3D { pos: p1, nrm: nn, uv: [u2, v1], color: white });
    part.verts.push(Vertex3D { pos: p2, nrm: nn, uv: [u2, v2], color: white });
    part.verts.push(Vertex3D { pos: p3, nrm: nn, uv: [u1, v2], color: white });
    part.indices.extend_from_slice(&[base, base + 3, base + 2, base, base + 2, base + 1]);
}

#[allow(clippy::too_many_arguments)]
fn add_voxel_overlay_box(
    part: &mut CpuMeshPart,
    x1: f64, y1: f64, z1: f64, x2: f64, y2: f64, z2: f64, depth: f64,
    bgra: &[u8], pw: i32, ph: i32, tex_w: f64, tex_h: f64,
    fn_uv: [f64; 4], bk_uv: [f64; 4], lt_uv: [f64; 4], rt_uv: [f64; 4], tp_uv: [f64; 4], bt_uv: [f64; 4],
) {
    let faces = [
        ([x2, y2, z1], [x1, y2, z1], [x2, y1, z1], [0.0, 0.0, -1.0], fn_uv),
        ([x1, y2, z2], [x2, y2, z2], [x1, y1, z2], [0.0, 0.0, 1.0], bk_uv),
        ([x2, y2, z2], [x2, y2, z1], [x2, y1, z2], [1.0, 0.0, 0.0], rt_uv),
        ([x1, y2, z1], [x1, y2, z2], [x1, y1, z1], [-1.0, 0.0, 0.0], lt_uv),
        ([x2, y2, z2], [x1, y2, z2], [x2, y2, z1], [0.0, 1.0, 0.0], tp_uv),
        ([x2, y1, z1], [x1, y1, z1], [x2, y1, z2], [0.0, -1.0, 0.0], bt_uv),
    ];
    let max_quads = 2048usize;
    let mut pos_buf = vec![0.0f64; max_quads * 12];
    let mut nrm_buf = vec![0.0f64; max_quads * 12];
    let mut uv_buf = vec![0.0f64; max_quads * 8];
    let mut idx_buf = vec![0i32; max_quads * 6];

    for (tl, tr, bl, n, uv) in faces {
        let spec = VoxelFaceSpec {
            tl_x: tl[0], tl_y: tl[1], tl_z: tl[2],
            tr_x: tr[0], tr_y: tr[1], tr_z: tr[2],
            bl_x: bl[0], bl_y: bl[1], bl_z: bl[2],
            nx: n[0], ny: n[1], nz: n[2],
            depth,
            tex_w, tex_h,
            rx: uv[0], ry: uv[1], rw: uv[2], rh: uv[3],
            pw, ph,
        };
        let quads = voxel::build_voxel_overlay_face(
            &spec, bgra, &mut pos_buf, &mut nrm_buf, &mut uv_buf, &mut idx_buf, max_quads,
        );
        if quads > 0 {
            let q = quads as usize;
            let base = part.verts.len() as u32;
            for v in 0..(q * 4) {
                part.verts.push(Vertex3D {
                    pos: [pos_buf[v * 3] as f32, pos_buf[v * 3 + 1] as f32, pos_buf[v * 3 + 2] as f32],
                    nrm: [nrm_buf[v * 3] as f32, nrm_buf[v * 3 + 1] as f32, nrm_buf[v * 3 + 2] as f32],
                    uv: [uv_buf[v * 2] as f32, uv_buf[v * 2 + 1] as f32],
                    color: [1.0; 4],
                });
            }
            for i in 0..(q * 6) {
                part.indices.push(base + idx_buf[i] as u32);
            }
        }
    }
}

fn build_pedestal_radial_texture(sz: u32) -> RgbaImage {
    let mut data = vec![0u8; (sz * sz * 4) as usize];
    let half = sz as f32 * 0.5;
    for y in 0..sz {
        for x in 0..sz {
            let dx = (x as f32 + 0.5 - half) / half;
            let dy = (y as f32 + 0.5 - half) / half;
            let r = (dx * dx + dy * dy).sqrt().clamp(0.0, 1.0);
            let (cr, cg, cb, ca) = if r < 0.48 {
                let t = r / 0.48;
                (16.0 - t, 185.0 - 67.0 * t, 129.0 - 19.0 * t, 165.0 - 65.0 * t)
            } else if r < 0.78 {
                let t = (r - 0.48) / 0.30;
                (15.0 + t, 118.0 + 67.0 * t, 110.0 + 19.0 * t, 100.0 - 62.0 * t)
            } else {
                let t = (r - 0.78) / 0.22;
                (12.0, 120.0 * (1.0 - t), 95.0 * (1.0 - t), 38.0 * (1.0 - t))
            };
            let i = ((y * sz + x) * 4) as usize;
            data[i] = cr as u8;
            data[i + 1] = cg as u8;
            data[i + 2] = cb as u8;
            data[i + 3] = ca as u8;
        }
    }
    RgbaImage { width: sz, height: sz, data }
}

fn create_disc_part(radius: f32, y: f32, segments: usize) -> CpuMeshPart {
    let mut p = new_part("__pedestal__", MatKind::Fullbright);
    p.verts.push(Vertex3D { pos: [0.0, y, 0.0], nrm: [0.0, 1.0, 0.0], uv: [0.5, 0.5], color: [1.0; 4] });
    for i in 0..=segments {
        let a = (i as f32 * 2.0 * PI) / segments as f32;
        let (s, c) = a.sin_cos();
        p.verts.push(Vertex3D {
            pos: [c * radius, y, s * radius],
            nrm: [0.0, 1.0, 0.0],
            uv: [0.5 + c * 0.5, 0.5 + s * 0.5],
            color: [1.0; 4],
        });
    }
    for i in 1..=segments as u32 {
        p.indices.extend_from_slice(&[0, i + 1, i]);
    }
    p
}

fn create_ring_part(r_in: f32, r_out: f32, y: f32, segments: usize) -> CpuMeshPart {
    let mut p = new_part("__white__", MatKind::Fullbright);
    let col = [52.0 / 255.0, 211.0 / 255.0, 153.0 / 255.0, 165.0 / 255.0];
    for i in 0..=segments {
        let a = (i as f32 * 2.0 * PI) / segments as f32;
        let (s, c) = a.sin_cos();
        p.verts.push(Vertex3D { pos: [c * r_in, y, s * r_in], nrm: [0.0, 1.0, 0.0], uv: [0.5, 0.5], color: col });
        p.verts.push(Vertex3D { pos: [c * r_out, y, s * r_out], nrm: [0.0, 1.0, 0.0], uv: [0.5, 0.5], color: col });
    }
    for i in 0..segments as u32 {
        let a = i * 2;
        p.indices.extend_from_slice(&[a, a + 2, a + 1, a + 1, a + 2, a + 3]);
    }
    p
}
