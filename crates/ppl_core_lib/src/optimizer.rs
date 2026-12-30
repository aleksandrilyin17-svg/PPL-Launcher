//! Hardware-aware PC Auto-Optimizer & 4-Profile Preset Engine (`auto`/`fps`/`balanced`/`ultra`),
//! driven directly by native Rust `sysinfo::probe_hardware` and `vulkan_probe::probe_vulkan_details`,
//! with atomic graphics-only `options.txt` + mod config patching and 1-click backup/rollback.

use crate::config::LauncherConfig;
use crate::config_tune;
use crate::launcher;
use crate::pack;
use crate::sysinfo::{self, HardwareInfo};
use crate::uuid_util;
use crate::vulkan_probe::{self, VulkanDetails};
use crate::win32_util;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

const MANAGED_RELATIVE_CONFIGS: &[&str] = &[
    "options.txt",
    "config/sodium-options.json",
    "config/immediatelyfast.json",
    "config/zakoopt.json",
    "config/voxy-config.json",
    "config/iris.properties",
];

#[derive(Debug, Clone)]
pub struct OptimizationPlan {
    pub requested_profile: String,
    pub resolved_tier: String,
    pub ram_mb: i32,
    pub worker_threads: i32,
    pub graphics_backend: String,
    pub needs_driver_update_for_vulkan: bool,
    pub driver_warning_ru: String,
    pub driver_warning_en: String,

    pub render_distance: i32,
    pub simulation_distance: i32,
    pub entity_distance_scaling: &'static str,
    pub particles_mode: i32,
    pub render_clouds: &'static str,
    pub mipmap_levels: i32,
    pub graphics_mode: i32,
    pub sync_chunk_writes: bool,

    pub sodium_chunk_threads: i32,
    pub sodium_hidden_fluid_culling: bool,
    pub sodium_improved_fluid_shaping: bool,
    pub sodium_closest_entity_sort: bool,
    pub immediatelyfast_font_atlas: i32,
    pub immediatelyfast_map_atlas: i32,
    pub enable_voxy_rendering: bool,
    pub voxy_section_distance: f64,
    pub voxy_service_threads: i32,
    pub enable_iris_shaders: bool,
    pub iris_shadow_distance: i32,
    pub zako_entity_lod_dist: i32,
    pub zako_player_lod_dist: i32,
    pub zako_item_lod_dist: i32,
    pub zako_entity_anim_freeze: bool,
    pub zako_far_leaves: bool,
    pub zako_spawner_dist: i32,
}

impl OptimizationPlan {
    pub fn format_short_summary(&self, is_ru: bool) -> String {
        let ram_gb_val = self.ram_mb as f64 / 1024.0;
        let ram_gb = if (ram_gb_val - ram_gb_val.round()).abs() < 0.05 {
            format!("{:.0}", ram_gb_val)
        } else {
            format!("{:.1}", ram_gb_val)
        };
        let api = if self.graphics_backend == "vulkan" { "Vulkan" } else { "OpenGL" };
        if is_ru {
            format!("RAM {} ГБ • {} пот. • {} • Дальность {}", ram_gb, self.worker_threads, api, self.render_distance)
        } else {
            format!("RAM {} GB • {} threads • {} • Render {}", ram_gb, self.worker_threads, api, self.render_distance)
        }
    }
}

#[derive(Debug, Clone)]
pub struct OptimizationApplyResult {
    pub plan: OptimizationPlan,
    pub created_backup: bool,
    pub patched_config_count: usize,
    pub summary_ru: String,
    pub summary_en: String,
}

pub fn backup_dir() -> PathBuf {
    LauncherConfig::data_dir().join("backups").join("pre_optimize")
}

pub fn has_backup() -> bool {
    backup_dir().join("backup_meta.json").exists()
}

pub fn normalize_profile_key(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "fps" => "fps".into(),
        "balanced" => "balanced".into(),
        "ultra" => "ultra".into(),
        _ => "auto".into(),
    }
}

pub fn format_hardware_summary(hw: HardwareInfo, vk: &VulkanDetails, is_ru: bool) -> String {
    let cores = hw.logical_cores.max(1);
    let ram_gb = if hw.total_ram_mb > 0 {
        ((hw.total_ram_mb as f64 / 1024.0).round() as u32).max(1)
    } else {
        0
    };
    let gpu_part = if vk.available != 0 {
        let mut gpu = vk.name_str();
        if gpu.is_empty() {
            gpu = "Vulkan GPU".into();
        }
        if let Some(r) = gpu.strip_prefix("NVIDIA ").or_else(|| gpu.strip_prefix("nvidia ")) {
            gpu = r.to_string();
        } else if let Some(r) = gpu.strip_prefix("AMD ").or_else(|| gpu.strip_prefix("amd ")) {
            gpu = r.to_string();
        }
        let vram_part = if vk.vram_mb >= 512 {
            let gb = ((vk.vram_mb as f64 / 1024.0).round() as u32).max(1);
            if is_ru { format!(" ({} ГБ)", gb) } else { format!(" ({} GB)", gb) }
        } else {
            String::new()
        };
        let drv = vk.driver_str();
        let drv_part = if drv.is_empty() { String::new() } else { format!(" ({})", drv) };
        format!("{}{} • Vulkan {}.{}{}", gpu, vram_part, vk.api_major, vk.api_minor, drv_part)
    } else if is_ru {
        "GPU: авто".into()
    } else {
        "GPU: auto".into()
    };

    if is_ru {
        if ram_gb > 0 {
            format!("{} ядер • {} ГБ RAM • {}", cores, ram_gb, gpu_part)
        } else {
            format!("{} ядер • {}", cores, gpu_part)
        }
    } else if ram_gb > 0 {
        format!("{} cores • {} GB RAM • {}", cores, ram_gb, gpu_part)
    } else {
        format!("{} cores • {}", cores, gpu_part)
    }
}

pub fn compute_plan(requested_profile: &str, hw: HardwareInfo, vk: &VulkanDetails) -> OptimizationPlan {
    let req = normalize_profile_key(requested_profile);
    let cores = if hw.logical_cores > 0 { hw.logical_cores } else { 4 };
    let total_ram_mb = if hw.total_ram_mb > 0 { hw.total_ram_mb } else { 8192 };
    let vk_avail = vk.available != 0;
    let vk_ready = vk_avail && vk.renderpearl_ready != 0;
    let vram_mb = if vk_avail { vk.vram_mb } else { 0 };
    let dev_type = if vk_avail { vk.device_type } else { 0 };

    let tier = if req == "auto" {
        let is_ultra = cores >= 12 && total_ram_mb >= 24_000 && vk_ready && vram_mb >= 8000 && dev_type == 2;
        let is_weak = cores <= 4
            || total_ram_mb <= 9000
            || dev_type == 4
            || (vk_avail && vram_mb > 0 && vram_mb < 3000)
            || (!vk_ready && vram_mb > 0 && vram_mb < 4096);
        if is_ultra { "ultra" } else if is_weak { "fps" } else { "balanced" }
    } else {
        req.as_str()
    };

    let ram_mb = compute_safe_ram_mb(total_ram_mb, tier);
    let worker_threads = compute_safe_workers(cores, tier);

    let (graphics_backend, needs_drv, warn_ru, warn_en) = if vk_ready {
        ("vulkan".to_string(), false, String::new(), String::new())
    } else if vk_avail {
        let gpu = {
            let n = vk.name_str();
            if n.is_empty() { "GPU".to_string() } else { n }
        };
        let drv = {
            let d = vk.driver_str();
            if d.is_empty() { format!("Vulkan {}.{}", vk.api_major, vk.api_minor) } else { d }
        };
        (
            "opengl".to_string(),
            true,
            format!("Обнови драйвер {} ({}) для нативного Vulkan 1.2 — пока выбран безопасный OpenGL", gpu, drv),
            format!("Update {} driver ({}) for native Vulkan 1.2 — safe OpenGL selected for now", gpu, drv),
        )
    } else {
        ("opengl".to_string(), false, String::new(), String::new())
    };

    let sodium_threads = worker_threads.clamp(1, 8);
    match tier {
        "fps" => OptimizationPlan {
            requested_profile: req,
            resolved_tier: "fps".into(),
            ram_mb,
            worker_threads,
            graphics_backend,
            needs_driver_update_for_vulkan: needs_drv,
            driver_warning_ru: warn_ru,
            driver_warning_en: warn_en,
            render_distance: if vram_mb >= 4096 && cores >= 8 { 10 } else { 8 },
            simulation_distance: 6,
            entity_distance_scaling: "0.75",
            particles_mode: 2,
            render_clouds: "\"false\"",
            mipmap_levels: 2,
            graphics_mode: 0,
            sync_chunk_writes: false,
            sodium_chunk_threads: sodium_threads,
            sodium_hidden_fluid_culling: true,
            sodium_improved_fluid_shaping: false,
            sodium_closest_entity_sort: false,
            immediatelyfast_font_atlas: 512,
            immediatelyfast_map_atlas: 1024,
            enable_voxy_rendering: false,
            voxy_section_distance: 8.0,
            voxy_service_threads: (worker_threads / 2).clamp(1, 2),
            enable_iris_shaders: false,
            iris_shadow_distance: 8,
            zako_entity_lod_dist: 20,
            zako_player_lod_dist: 22,
            zako_item_lod_dist: 6,
            zako_entity_anim_freeze: true,
            zako_far_leaves: true,
            zako_spawner_dist: 12,
        },
        "ultra" => {
            let ample = !vk_avail || vram_mb == 0 || vram_mb >= 6000;
            OptimizationPlan {
                requested_profile: req,
                resolved_tier: "ultra".into(),
                ram_mb,
                worker_threads,
                graphics_backend,
                needs_driver_update_for_vulkan: needs_drv,
                driver_warning_ru: warn_ru,
                driver_warning_en: warn_en,
                render_distance: if ample && total_ram_mb >= 24_000 { 20 } else { 16 },
                simulation_distance: if cores >= 12 { 10 } else { 8 },
                entity_distance_scaling: "1.25",
                particles_mode: 0,
                render_clouds: "\"true\"",
                mipmap_levels: 4,
                graphics_mode: 1,
                sync_chunk_writes: false,
                sodium_chunk_threads: sodium_threads,
                sodium_hidden_fluid_culling: true,
                sodium_improved_fluid_shaping: true,
                sodium_closest_entity_sort: true,
                immediatelyfast_font_atlas: 1024,
                immediatelyfast_map_atlas: 2048,
                enable_voxy_rendering: true,
                voxy_section_distance: if ample { 32.0 } else { 20.0 },
                voxy_service_threads: worker_threads.clamp(2, 8),
                enable_iris_shaders: vram_mb >= 4096 && total_ram_mb >= 14_000,
                iris_shadow_distance: if ample { 16 } else { 12 },
                zako_entity_lod_dist: 64,
                zako_player_lod_dist: 64,
                zako_item_lod_dist: 16,
                zako_entity_anim_freeze: false,
                zako_far_leaves: false,
                zako_spawner_dist: 24,
            }
        }
        _ => OptimizationPlan {
            requested_profile: req,
            resolved_tier: "balanced".into(),
            ram_mb,
            worker_threads,
            graphics_backend,
            needs_driver_update_for_vulkan: needs_drv,
            driver_warning_ru: warn_ru,
            driver_warning_en: warn_en,
            render_distance: if cores >= 8 && total_ram_mb >= 14_000 { 14 } else { 12 },
            simulation_distance: 8,
            entity_distance_scaling: "1.0",
            particles_mode: 1,
            render_clouds: "\"fast\"",
            mipmap_levels: 4,
            graphics_mode: 1,
            sync_chunk_writes: false,
            sodium_chunk_threads: sodium_threads,
            sodium_hidden_fluid_culling: true,
            sodium_improved_fluid_shaping: false,
            sodium_closest_entity_sort: false,
            immediatelyfast_font_atlas: 1024,
            immediatelyfast_map_atlas: 2048,
            enable_voxy_rendering: true,
            voxy_section_distance: 16.0,
            voxy_service_threads: worker_threads.clamp(2, 6),
            enable_iris_shaders: false,
            iris_shadow_distance: 12,
            zako_entity_lod_dist: 35,
            zako_player_lod_dist: 35,
            zako_item_lod_dist: 8,
            zako_entity_anim_freeze: false,
            zako_far_leaves: false,
            zako_spawner_dist: 16,
        },
    }
}

fn compute_safe_ram_mb(total_ram_mb: u32, tier: &str) -> i32 {
    let target = if total_ram_mb <= 6144 {
        if tier == "fps" { 2048 } else { 2560 }
    } else if total_ram_mb <= 9000 {
        match tier { "fps" => 3072, "ultra" => 4096, _ => 3584 }
    } else if total_ram_mb <= 17_000 {
        match tier { "fps" => 4096, "ultra" => 8192, _ => 6144 }
    } else {
        match tier {
            "fps" => 6144,
            "ultra" => if total_ram_mb >= 30_000 { 10240 } else { 8192 },
            _ => 8192,
        }
    };
    let os_reserve = if total_ram_mb <= 6144 { 2560 } else { 3072 };
    let ceiling = (total_ram_mb as i32 - os_reserve).max(2048);
    let clamped = target.min(ceiling).clamp(2048, 12288);
    (clamped / 512) * 512
}

fn compute_safe_workers(cores: u32, tier: &str) -> i32 {
    let c = cores.max(1) as i32;
    let w = if c <= 2 { 1 }
    else if c <= 4 { 2 }
    else if c <= 6 { if tier == "fps" { 3 } else { 4 } }
    else if c <= 8 { if tier == "fps" { 4 } else { 6 } }
    else if c <= 12 { if tier == "fps" { 6 } else { 8 } }
    else if tier == "fps" { 8 }
    else if tier == "ultra" { 12 }
    else { 10 };
    let max_allowed = (c - 1).clamp(1, 12);
    w.clamp(1, max_allowed)
}

pub fn apply_profile<FL: Fn(&str)>(
    cfg: &mut LauncherConfig,
    requested_profile: &str,
    log: FL,
) -> OptimizationApplyResult {
    let hw = sysinfo::probe_hardware();
    let vk = vulkan_probe::probe_vulkan_details();
    apply_profile_core(cfg, requested_profile, hw, &vk, &pack::instance_dir(), &backup_dir(), true, log)
}

#[allow(clippy::too_many_arguments)]
pub fn apply_profile_core<FL: Fn(&str)>(
    cfg: &mut LauncherConfig,
    requested_profile: &str,
    hw: HardwareInfo,
    vk: &VulkanDetails,
    instance_dir: &Path,
    bak_dir: &Path,
    save_cfg: bool,
    log: FL,
) -> OptimizationApplyResult {
    let plan = compute_plan(requested_profile, hw, vk);
    let mut created_backup = false;

    if !bak_dir.join("backup_meta.json").exists() {
        create_backup(cfg, instance_dir, bak_dir);
        created_backup = true;
        log(&format!("[Optimize] Saved pre-optimization backup to {}", bak_dir.display()));
    }

    cfg.ram_mb = plan.ram_mb;
    cfg.worker_threads = plan.worker_threads;
    cfg.graphics_backend = plan.graphics_backend.clone();
    cfg.optimization_profile = plan.requested_profile.clone();
    if save_cfg {
        cfg.save();
    }

    let mut patched = 0usize;
    let _ = fs::create_dir_all(instance_dir);
    if patch_options_graphics_only(&instance_dir.join("options.txt"), &plan) {
        patched += 1;
    }
    let cfg_dir = instance_dir.join("config");
    if cfg_dir.is_dir() {
        if patch_sodium(&cfg_dir.join("sodium-options.json"), &plan) { patched += 1; }
        if patch_immediatelyfast(&cfg_dir.join("immediatelyfast.json"), &plan) { patched += 1; }
        if patch_zakoopt(&cfg_dir.join("zakoopt.json"), &plan) { patched += 1; }
        if patch_voxy(&cfg_dir.join("voxy-config.json"), &plan) { patched += 1; }
        if patch_iris(&cfg_dir.join("iris.properties"), &plan) { patched += 1; }
    }

    let summary_ru = plan.format_short_summary(true);
    let summary_en = plan.format_short_summary(false);
    log(&format!(
        "[Optimize] Applied profile={} (tier={}) -> {} | patchedConfigs={}",
        plan.requested_profile, plan.resolved_tier, summary_en, patched
    ));

    OptimizationApplyResult {
        plan,
        created_backup,
        patched_config_count: patched,
        summary_ru,
        summary_en,
    }
}

pub fn rollback_to_backup<FL: Fn(&str)>(cfg: &mut LauncherConfig, log: FL) -> bool {
    rollback_core(cfg, &pack::instance_dir(), &backup_dir(), true, log)
}

pub fn rollback_core<FL: Fn(&str)>(
    cfg: &mut LauncherConfig,
    instance_dir: &Path,
    bak_dir: &Path,
    save_cfg: bool,
    log: FL,
) -> bool {
    let meta_path = bak_dir.join("backup_meta.json");
    let txt = match fs::read_to_string(&meta_path) {
        Ok(s) => s,
        Err(_) => return false,
    };
    let meta: Value = match serde_json::from_str(&txt) {
        Ok(v) => v,
        Err(_) => return false,
    };

    cfg.ram_mb = (meta.get("ramMb").and_then(|x| x.as_i64()).unwrap_or(cfg.ram_mb as i64) as i32).clamp(2048, 12288);
    cfg.worker_threads = (meta.get("workerThreads").and_then(|x| x.as_i64()).unwrap_or(cfg.worker_threads as i64) as i32).clamp(0, 16);
    cfg.graphics_backend = launcher::normalize_graphics_backend(
        meta.get("graphicsBackend").and_then(|x| x.as_str()).unwrap_or("vulkan"),
    );
    cfg.optimization_profile = meta
        .get("optimizationProfile")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if save_cfg {
        cfg.save();
    }

    let mut restored = 0usize;
    if let Some(files) = meta.get("files").and_then(|x| x.as_array()) {
        for f in files {
            let rel = f.get("rel").and_then(|x| x.as_str()).unwrap_or("");
            let existed = f.get("existed").and_then(|x| x.as_bool()).unwrap_or(false);
            if rel.is_empty() || !existed {
                continue;
            }
            let rel_win = rel.replace('/', "\\");
            let bak = bak_dir.join(&rel_win);
            let dst = instance_dir.join(&rel_win);
            if let Ok(bytes) = fs::read(&bak) {
                if config_tune::atomic_write_bytes(&dst, &bytes).is_ok() {
                    restored += 1;
                }
            }
        }
    }
    let _ = fs::remove_dir_all(bak_dir);
    log(&format!("[Optimize] Rolled back settings and {} config file(s) to pre-optimization backup.", restored));
    true
}

fn create_backup(cfg: &LauncherConfig, instance_dir: &Path, bak_dir: &Path) {
    let _ = fs::create_dir_all(bak_dir);
    let mut records = Vec::new();
    for &rel in MANAGED_RELATIVE_CONFIGS {
        let rel_win = rel.replace('/', "\\");
        let src = instance_dir.join(&rel_win);
        let exists = src.exists();
        if exists {
            if let Ok(bytes) = fs::read(&src) {
                let _ = config_tune::atomic_write_bytes(&bak_dir.join(&rel_win), &bytes);
            }
        }
        records.push(json!({ "rel": rel, "existed": exists }));
    }
    let meta = json!({
        "createdUtc": win32_util::utc_now_unix(),
        "ramMb": cfg.ram_mb,
        "workerThreads": cfg.worker_threads,
        "graphicsBackend": cfg.graphics_backend,
        "optimizationProfile": cfg.optimization_profile,
        "files": records
    });
    if let Ok(s) = serde_json::to_string_pretty(&meta) {
        let _ = config_tune::atomic_write_bytes(&bak_dir.join("backup_meta.json"), s.as_bytes());
    }
}

fn patch_options_graphics_only(options_path: &Path, plan: &OptimizationPlan) -> bool {
    let patches = format!(
        "renderDistance:{}\nsimulationDistance:{}\nentityDistanceScaling:{}\nparticles:{}\nrenderClouds:{}\nmipmapLevels:{}\ngraphicsMode:{}\npreferredGraphicsBackend:\"{}\"\nsyncChunkWrites:{}\n",
        plan.render_distance,
        plan.simulation_distance,
        plan.entity_distance_scaling,
        plan.particles_mode,
        plan.render_clouds,
        plan.mipmap_levels,
        plan.graphics_mode,
        plan.graphics_backend,
        if plan.sync_chunk_writes { "true" } else { "false" }
    );
    uuid_util::patch_mc_options_file(options_path, &patches).is_ok()
}

fn patch_sodium(path: &Path, plan: &OptimizationPlan) -> bool {
    let txt = match fs::read_to_string(path) { Ok(s) => s, Err(_) => return false };
    let mut root: Value = match serde_json::from_str(&txt) { Ok(v) => v, Err(_) => return false };
    if let Some(perf) = root.get_mut("performance").and_then(|x| x.as_object_mut()) {
        perf.insert("chunk_builder_threads".into(), json!(plan.sodium_chunk_threads));
        perf.insert("chunk_build_defer_mode".into(), json!("ALWAYS"));
        perf.insert("animate_only_visible_textures".into(), json!(true));
        perf.insert("use_entity_culling".into(), json!(true));
        perf.insert("use_fog_occlusion".into(), json!(true));
        perf.insert("use_block_face_culling".into(), json!(true));
        perf.insert("use_no_error_g_l_context".into(), json!(true));
    }
    if let Some(qual) = root.get_mut("quality").and_then(|x| x.as_object_mut()) {
        qual.insert("hidden_fluid_culling".into(), json!(plan.sodium_hidden_fluid_culling));
        qual.insert("improved_fluid_shaping".into(), json!(plan.sodium_improved_fluid_shaping));
        qual.insert("use_closest_point_entity_sort".into(), json!(plan.sodium_closest_entity_sort));
    }
    serde_json::to_string_pretty(&root)
        .ok()
        .map(|s| config_tune::atomic_write_bytes(path, s.as_bytes()).is_ok())
        .unwrap_or(false)
}

fn patch_immediatelyfast(path: &Path, plan: &OptimizationPlan) -> bool {
    let txt = match fs::read_to_string(path) { Ok(s) => s, Err(_) => return false };
    let mut root: Value = match serde_json::from_str(&txt) { Ok(v) => v, Err(_) => return false };
    if let Some(obj) = root.as_object_mut() {
        obj.insert("enhanced_batching".into(), json!(true));
        obj.insert("font_atlas_resizing".into(), json!(true));
        obj.insert("font_atlas_size".into(), json!(plan.immediatelyfast_font_atlas));
        obj.insert("map_atlas_generation".into(), json!(true));
        obj.insert("map_atlas_size".into(), json!(plan.immediatelyfast_map_atlas));
        obj.insert("skip_text_translucency_sorting".into(), json!(true));
        obj.insert("fast_text_lookup".into(), json!(true));
        obj.insert("avoid_redundant_framebuffer_switching".into(), json!(true));
        obj.insert("batch_animated_item_updates".into(), json!(true));
        obj.insert("fast_gui_layer_lookup".into(), json!(true));
    }
    serde_json::to_string_pretty(&root)
        .ok()
        .map(|s| config_tune::atomic_write_bytes(path, s.as_bytes()).is_ok())
        .unwrap_or(false)
}

fn patch_zakoopt(path: &Path, plan: &OptimizationPlan) -> bool {
    let txt = match fs::read_to_string(path) { Ok(s) => s, Err(_) => return false };
    let mut root: Value = match serde_json::from_str(&txt) { Ok(v) => v, Err(_) => return false };
    if let Some(obj) = root.as_object_mut() {
        obj.insert("enabled".into(), json!(true));
        obj.insert("hudCache".into(), json!(true));
        obj.insert("blockEntityCache".into(), json!(true));
        obj.insert("blockEntityEarlyCull".into(), json!(true));
        obj.insert("signCache".into(), json!(true));
        obj.insert("statePool".into(), json!(true));
        obj.insert("parallelParticles".into(), json!(true));
        obj.insert("fewerAllocations".into(), json!(true));
        obj.insert("leafCull".into(), json!(true));
        obj.insert("entityLod".into(), json!(true));
        obj.insert("entityLodDistance".into(), json!(plan.zako_entity_lod_dist));
        obj.insert("playerLod".into(), json!(true));
        obj.insert("playerLodDistance".into(), json!(plan.zako_player_lod_dist));
        obj.insert("itemLod".into(), json!(true));
        obj.insert("itemLodDistance".into(), json!(plan.zako_item_lod_dist));
        obj.insert("entityAnimFreeze".into(), json!(plan.zako_entity_anim_freeze));
        obj.insert("farLeaves".into(), json!(plan.zako_far_leaves));
        obj.insert("spawnerCull".into(), json!(true));
        obj.insert("spawnerDistance".into(), json!(plan.zako_spawner_dist));
    }
    serde_json::to_string_pretty(&root)
        .ok()
        .map(|s| config_tune::atomic_write_bytes(path, s.as_bytes()).is_ok())
        .unwrap_or(false)
}

fn patch_voxy(path: &Path, plan: &OptimizationPlan) -> bool {
    let txt = match fs::read_to_string(path) { Ok(s) => s, Err(_) => return false };
    let mut root: Value = match serde_json::from_str(&txt) { Ok(v) => v, Err(_) => return false };
    if let Some(obj) = root.as_object_mut() {
        obj.insert("enabled".into(), json!(true));
        obj.insert("enable_rendering".into(), json!(plan.enable_voxy_rendering));
        obj.insert("section_render_distance".into(), json!(plan.voxy_section_distance));
        obj.insert("service_threads".into(), json!(plan.voxy_service_threads));
    }
    serde_json::to_string_pretty(&root)
        .ok()
        .map(|s| config_tune::atomic_write_bytes(path, s.as_bytes()).is_ok())
        .unwrap_or(false)
}

fn patch_iris(path: &Path, plan: &OptimizationPlan) -> bool {
    let txt = match fs::read_to_string(path) { Ok(s) => s, Err(_) => return false };
    let lines: Vec<&str> = txt.lines().collect();
    let has_pack = lines.iter().any(|l| {
        l.strip_prefix("shaderPack=")
            .map(|v| {
                let t = v.trim();
                !t.is_empty() && !t.eq_ignore_ascii_case("(off)")
            })
            .unwrap_or(false)
    });
    let enable = plan.enable_iris_shaders && has_pack;
    let mut saw_enable = false;
    let mut saw_shadow = false;
    let mut out = Vec::with_capacity(lines.len() + 2);
    for l in lines {
        if l.starts_with("enableShaders=") {
            out.push(format!("enableShaders={}", if enable { "true" } else { "false" }));
            saw_enable = true;
        } else if l.starts_with("maxShadowRenderDistance=") {
            out.push(format!("maxShadowRenderDistance={}", plan.iris_shadow_distance));
            saw_shadow = true;
        } else {
            out.push(l.to_string());
        }
    }
    if !saw_enable {
        out.push(format!("enableShaders={}", if enable { "true" } else { "false" }));
    }
    if !saw_shadow {
        out.push(format!("maxShadowRenderDistance={}", plan.iris_shadow_distance));
    }
    let content = out.join("\n") + "\n";
    config_tune::atomic_write_bytes(path, content.as_bytes()).is_ok()
}

fn make_vk_details(available: u32, ready: u32, maj: u32, min: u32, dev_type: u32, vram: u32, name: &str, drv: &str) -> VulkanDetails {
    let mut vk = VulkanDetails::default();
    vk.available = available;
    vk.renderpearl_ready = ready;
    vk.api_major = maj;
    vk.api_minor = min;
    vk.device_type = dev_type;
    vk.vram_mb = vram;
    let nb = name.as_bytes();
    let nlen = nb.len().min(vk.name.len() - 1);
    vk.name[..nlen].copy_from_slice(&nb[..nlen]);
    let db = drv.as_bytes();
    let dlen = db.len().min(vk.driver_str.len() - 1);
    vk.driver_str[..dlen].copy_from_slice(&db[..dlen]);
    vk
}

pub fn self_test() -> String {
    let hw_weak = HardwareInfo { logical_cores: 4, recommended_workers: 2, total_ram_mb: 8192, ..Default::default() };
    let vk_weak = make_vk_details(1, 0, 1, 0, 2, 2048, "GeForce GT 1030", "NVIDIA 391.35");
    let p_weak = compute_plan("auto", hw_weak, &vk_weak);
    if p_weak.resolved_tier != "fps" || p_weak.graphics_backend != "opengl" || !p_weak.needs_driver_update_for_vulkan
        || p_weak.ram_mb < 2560 || p_weak.ram_mb > 4096 || p_weak.worker_threads != 2 || p_weak.render_distance > 10
    {
        return format!("FAIL weak PC profile mismatch: tier={} ram={} api={}", p_weak.resolved_tier, p_weak.ram_mb, p_weak.graphics_backend);
    }

    let hw_mid = HardwareInfo { logical_cores: 8, recommended_workers: 6, total_ram_mb: 16384, ..Default::default() };
    let vk_mid = make_vk_details(1, 1, 1, 3, 2, 6144, "GeForce RTX 3060", "NVIDIA 566.36");
    let p_mid = compute_plan("auto", hw_mid, &vk_mid);
    if p_mid.resolved_tier != "balanced" || p_mid.graphics_backend != "vulkan" || p_mid.needs_driver_update_for_vulkan
        || p_mid.ram_mb != 6144 || p_mid.worker_threads != 6 || p_mid.render_distance != 14
    {
        return format!("FAIL mid PC profile mismatch: tier={} ram={} api={}", p_mid.resolved_tier, p_mid.ram_mb, p_mid.graphics_backend);
    }

    let hw_high = HardwareInfo { logical_cores: 16, recommended_workers: 12, total_ram_mb: 32768, ..Default::default() };
    let vk_high = make_vk_details(1, 1, 1, 3, 2, 12288, "GeForce RTX 4070", "NVIDIA 572.60");
    let p_high = compute_plan("auto", hw_high, &vk_high);
    if p_high.resolved_tier != "ultra" || p_high.graphics_backend != "vulkan" || p_high.ram_mb != 10240
        || p_high.worker_threads != 12 || p_high.render_distance != 20 || !p_high.enable_iris_shaders
    {
        return format!("FAIL high-end PC profile mismatch: tier={} ram={} rd={}", p_high.resolved_tier, p_high.ram_mb, p_high.render_distance);
    }

    let tmp_root = std::env::temp_dir().join(format!("ppl_opt_test_{}", win32_util::unique_suffix()));
    let inst_dir = tmp_root.join("instance");
    let cfg_dir = inst_dir.join("config");
    let bak_dir = tmp_root.join("backups").join("pre_optimize");
    let _ = fs::create_dir_all(&cfg_dir);

    let orig_opt = "key_key.jump:key.keyboard.space\nlang:ru_ru\nmouseSensitivity:0.42\nrenderDistance:28\npreferredGraphicsBackend:\"vulkan\"\n";
    let orig_sod = r#"{"quality":{"hidden_fluid_culling":false,"improved_fluid_shaping":true,"use_closest_point_entity_sort":true},"performance":{"chunk_builder_threads":0}}"#;
    let orig_zako = r#"{"enabled":true,"entityLodDistance":40,"farLeaves":false}"#;
    let orig_iris = "enableShaders=true\nmaxShadowRenderDistance=12\nshaderPack=Complementary.zip\n";

    let test_res = (|| -> Result<(), String> {
        fs::write(inst_dir.join("options.txt"), orig_opt).map_err(|e| e.to_string())?;
        fs::write(cfg_dir.join("sodium-options.json"), orig_sod).map_err(|e| e.to_string())?;
        fs::write(cfg_dir.join("zakoopt.json"), orig_zako).map_err(|e| e.to_string())?;
        fs::write(cfg_dir.join("iris.properties"), orig_iris).map_err(|e| e.to_string())?;

        let mut test_cfg = LauncherConfig { ram_mb: 8192, worker_threads: 0, graphics_backend: "vulkan".into(), ..Default::default() };
        let ar = apply_profile_core(&mut test_cfg, "auto", hw_weak, &vk_weak, &inst_dir, &bak_dir, false, |_| {});
        if !ar.created_backup || ar.patched_config_count < 4 || test_cfg.ram_mb != p_weak.ram_mb || test_cfg.graphics_backend != "opengl" {
            return Err("ApplyProfileCore did not patch configs or create backup".into());
        }
        let patched_opt = fs::read_to_string(inst_dir.join("options.txt")).map_err(|e| e.to_string())?;
        if !patched_opt.contains("key_key.jump:key.keyboard.space")
            || !patched_opt.contains("lang:ru_ru")
            || !patched_opt.contains("mouseSensitivity:0.42")
            || !patched_opt.contains("renderDistance:8")
            || !patched_opt.contains("preferredGraphicsBackend:\"opengl\"")
        {
            return Err("options.txt patch corrupted user controls or missed graphics keys".into());
        }
        let patched_iris = fs::read_to_string(cfg_dir.join("iris.properties")).map_err(|e| e.to_string())?;
        if !patched_iris.contains("enableShaders=false") || !patched_iris.contains("shaderPack=Complementary.zip") {
            return Err("iris.properties patch mismatch".into());
        }
        if !rollback_core(&mut test_cfg, &inst_dir, &bak_dir, false, |_| {}) {
            return Err("RollbackCore returned false".into());
        }
        let restored_opt = fs::read_to_string(inst_dir.join("options.txt")).map_err(|e| e.to_string())?;
        if test_cfg.ram_mb != 8192 || test_cfg.worker_threads != 0 || test_cfg.graphics_backend != "vulkan"
            || restored_opt != orig_opt || bak_dir.exists()
        {
            return Err("RollbackCore did not restore exact pre-optimize state".into());
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&tmp_root);
    if let Err(e) = test_res {
        return format!("FAIL {}", e);
    }

    "PASS weak=fps/opengl(3072MB/2w) mid=balanced/vulkan(6144MB/6w) high=ultra/vulkan(10240MB/12w) backupRollback=OK".into()
}
