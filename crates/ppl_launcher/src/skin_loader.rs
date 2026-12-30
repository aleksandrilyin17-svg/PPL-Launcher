//! Player skin loader & cache (Mojang sessionserver + mc-heads.net fallback,
//! slim Alex detector via `ppl_core_lib::voxel`, built-in PepeLand hoodie 64×64 fallback,
//! and crisp 2D head crop for multi-account switcher).

use base64::Engine;
use ppl_core_lib::bbmodel::{self, RgbaImage};
use ppl_core_lib::config::LauncherConfig;
use ppl_core_lib::config_tune;
use ppl_core_lib::voxel;
use ppl_core_lib::winhttp;
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone)]
pub struct SkinData {
    pub image: RgbaImage,
    pub is_slim: bool,
}

static SESSION_REFRESHED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

#[allow(dead_code)]
pub fn clear_skin_session_cache() {
    if let Ok(mut s) = SESSION_REFRESHED.get_or_init(|| Mutex::new(HashSet::new())).lock() {
        s.clear();
    }
}

pub fn normalize_uuid(uuid: &str) -> String {
    let s = uuid.trim().replace('-', "");
    if s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        s.to_ascii_lowercase()
    } else {
        String::new()
    }
}

pub fn skin_cache_path(username: &str, clean_uuid: &str) -> Option<PathBuf> {
    let raw = if !username.trim().is_empty() {
        username.trim()
    } else {
        clean_uuid
    };
    if raw.is_empty() {
        return None;
    }
    let safe: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    let safe = if safe.is_empty() { "player".to_string() } else { safe };
    Some(LauncherConfig::data_dir().join("skins").join(format!("{}.png", safe)))
}

/// Immediately reads a cached skin PNG from disk (fast, zero network).
pub fn load_cached_skin(username: &str, uuid: &str) -> Option<SkinData> {
    let clean_uuid = normalize_uuid(uuid);
    let path = skin_cache_path(username, &clean_uuid)?;
    if !path.exists() {
        return None;
    }
    let bytes = fs::read(&path).ok()?;
    let img = decode_skin_bytes(&bytes)?;
    let slim = detect_slim(&img);
    Some(SkinData { image: img, is_slim: slim })
}

/// Fetches a skin from Mojang sessionserver (with metadata `slim` flag) or `mc-heads.net`,
/// updates the local disk cache atomically, and returns the decoded `SkinData`.
pub fn fetch_skin_online(username: &str, uuid: &str) -> Option<SkinData> {
    let clean_uuid = normalize_uuid(uuid);
    let cache_key = if !clean_uuid.is_empty() {
        clean_uuid.clone()
    } else {
        username.trim().to_ascii_lowercase()
    };

    let mut is_slim_meta = false;
    let mut fetched_bytes: Option<Vec<u8>> = None;

    if !clean_uuid.is_empty() {
        let profile_url = format!(
            "https://sessionserver.mojang.com/session/minecraft/profile/{}",
            clean_uuid
        );
        if let Ok(json_txt) = winhttp::get_text(&profile_url, 12_000) {
            if let Ok(root) = serde_json::from_str::<Value>(&json_txt) {
                if let Some(props) = root.get("properties").and_then(|x| x.as_array()) {
                    let b64 = props
                        .iter()
                        .find(|p| {
                            p.get("name")
                                .and_then(|n| n.as_str())
                                .map(|s| s.eq_ignore_ascii_case("textures"))
                                .unwrap_or(false)
                        })
                        .or_else(|| props.first())
                        .and_then(|p| p.get("value"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    if let Ok(dec) = base64::engine::general_purpose::STANDARD.decode(b64.trim()) {
                        if let Ok(tex_root) = serde_json::from_slice::<Value>(&dec) {
                            if let Some(skin_obj) = tex_root.get("textures").and_then(|t| t.get("SKIN")) {
                                if let Some(m) = skin_obj
                                    .get("metadata")
                                    .and_then(|md| md.get("model"))
                                    .and_then(|s| s.as_str())
                                {
                                    if m.eq_ignore_ascii_case("slim") {
                                        is_slim_meta = true;
                                    }
                                }
                                if let Some(url) = skin_obj.get("url").and_then(|u| u.as_str()) {
                                    if winhttp::is_allowed_http_url(url) {
                                        if let Ok(data) = winhttp::get_bytes(url, 12_000, 4 * 1024 * 1024) {
                                            if data.len() >= 64 {
                                                fetched_bytes = Some(data);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if fetched_bytes.is_none() && !username.trim().is_empty() {
        let url = format!(
            "https://mc-heads.net/skin/{}",
            winhttp::url_encode_component(username.trim())
        );
        if let Ok(data) = winhttp::get_bytes(&url, 12_000, 4 * 1024 * 1024) {
            if data.len() >= 64 {
                fetched_bytes = Some(data);
            }
        }
    }

    let bytes = fetched_bytes?;
    let img = decode_skin_bytes(&bytes)?;
    let is_slim = is_slim_meta || detect_slim(&img);

    if let Some(cache_path) = skin_cache_path(username, &clean_uuid) {
        let _ = config_tune::atomic_write_bytes(&cache_path, &bytes);
    }
    if let Ok(mut s) = SESSION_REFRESHED.get_or_init(|| Mutex::new(HashSet::new())).lock() {
        s.insert(cache_key);
    }

    Some(SkinData { image: img, is_slim })
}

pub fn needs_session_refresh(username: &str, uuid: &str) -> bool {
    let clean_uuid = normalize_uuid(uuid);
    let key = if !clean_uuid.is_empty() {
        clean_uuid
    } else {
        username.trim().to_ascii_lowercase()
    };
    if key.is_empty() {
        return false;
    }
    SESSION_REFRESHED
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .map(|s| !s.contains(&key))
        .unwrap_or(true)
}

fn decode_skin_bytes(bytes: &[u8]) -> Option<RgbaImage> {
    let img = bbmodel::decode_png_rgba(bytes)?;
    if img.width < 32 || img.height < 32 {
        return None;
    }
    Some(img)
}

pub fn rgba_to_bgra(rgba: &[u8]) -> Vec<u8> {
    let mut bgra = rgba.to_vec();
    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    bgra
}

pub fn make_opaque_skin_rgba(src: &RgbaImage) -> RgbaImage {
    let mut bgra = rgba_to_bgra(&src.data);
    voxel::make_opaque_skin_bgra(&mut bgra);
    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    RgbaImage {
        width: src.width,
        height: src.height,
        data: bgra,
    }
}

pub fn detect_slim(img: &RgbaImage) -> bool {
    if img.width != img.height {
        return false;
    }
    let bgra = rgba_to_bgra(&img.data);
    voxel::detect_slim_skin_bgra(&bgra, img.width as usize, img.height as usize)
}

/// Renders a crisp 8×8 Minecraft player head (base face + hat overlay) into a 24×24 RGBA icon
/// for the compact multi-account switcher!
pub fn render_mini_head_rgba(skin: &RgbaImage, out_size: u32) -> RgbaImage {
    let w = skin.width as usize;
    let h = skin.height as usize;
    let is_legacy = w == h * 2;
    let tex_w = 64.0f32;
    let tex_h = if is_legacy { 32.0f32 } else { 64.0f32 };

    let mut head8 = vec![0u8; 8 * 8 * 4];
    for py in 0..8usize {
        for px in 0..8usize {
            // Base face (8..16, 8..16)
            let sx = (((8.0 + px as f32 + 0.5) / tex_w) * w as f32).floor() as usize;
            let sy = (((8.0 + py as f32 + 0.5) / tex_h) * h as f32).floor() as usize;
            let si = (sy.min(h - 1) * w + sx.min(w - 1)) * 4;
            let di = (py * 8 + px) * 4;
            head8[di] = skin.data[si];
            head8[di + 1] = skin.data[si + 1];
            head8[di + 2] = skin.data[si + 2];
            head8[di + 3] = 255;

            // Hat overlay (40..48, 8..16)
            let hx = (((40.0 + px as f32 + 0.5) / tex_w) * w as f32).floor() as usize;
            let hy = (((8.0 + py as f32 + 0.5) / tex_h) * h as f32).floor() as usize;
            let hi = (hy.min(h - 1) * w + hx.min(w - 1)) * 4;
            let a = skin.data[hi + 3];
            if a > 20 {
                let af = a as f32 / 255.0;
                let inv = 1.0 - af;
                head8[di] = (skin.data[hi] as f32 * af + head8[di] as f32 * inv) as u8;
                head8[di + 1] = (skin.data[hi + 1] as f32 * af + head8[di + 1] as f32 * inv) as u8;
                head8[di + 2] = (skin.data[hi + 2] as f32 * af + head8[di + 2] as f32 * inv) as u8;
            }
        }
    }

    let sz = out_size.max(8) as usize;
    let mut out = vec![0u8; sz * sz * 4];
    for y in 0..sz {
        let sy = (y * 8) / sz;
        for x in 0..sz {
            let sx = (x * 8) / sz;
            let si = (sy * 8 + sx) * 4;
            let di = (y * sz + x) * 4;
            out[di..di + 4].copy_from_slice(&head8[si..si + 4]);
        }
    }
    RgbaImage {
        width: sz as u32,
        height: sz as u32,
        data: out,
    }
}

/// Built-in procedural PepeLand Hoodie Skin (64×64 RGBA8) — identical to WPF `GetOrCreateDefaultSkin()`.
pub fn default_pepeland_skin() -> &'static RgbaImage {
    static DEF: OnceLock<RgbaImage> = OnceLock::new();
    DEF.get_or_init(|| {
        const W: usize = 64;
        const H: usize = 64;
        let mut px = vec![0u8; W * H * 4];

        let set_px = |buf: &mut [u8], x: usize, y: usize, c: [u8; 4]| {
            if x < W && y < H {
                let i = (y * W + x) * 4;
                buf[i..i + 4].copy_from_slice(&c);
            }
        };
        let fill = |buf: &mut [u8], x: usize, y: usize, rw: usize, rh: usize, c: [u8; 4]| {
            for yy in y..(y + rh).min(H) {
                for xx in x..(x + rw).min(W) {
                    let i = (yy * W + xx) * 4;
                    buf[i..i + 4].copy_from_slice(&c);
                }
            }
        };

        let skin_base = [236, 193, 159, 255];
        let skin_shade = [218, 170, 134, 255];
        let hair_dark = [30, 38, 46, 255];
        let hair_hi = [46, 58, 70, 255];
        let eye_white = [245, 249, 252, 255];
        let eye_iris = [16, 185, 129, 255];
        let mouth_col = [186, 126, 98, 255];

        let hoodie = [22, 46, 52, 255];
        let hoodie_light = [32, 66, 74, 255];
        let hoodie_dark = [14, 31, 36, 255];
        let emerald = [34, 197, 94, 255];
        let emerald_bright = [74, 222, 128, 255];
        let frog_green = [94, 152, 58, 255];

        let pants = [28, 36, 44, 255];
        let pants_shade = [20, 27, 34, 255];
        let shoe = [18, 24, 30, 255];
        let sole = [226, 232, 240, 255];

        // Head
        fill(&mut px, 0, 8, 32, 8, skin_base);
        fill(&mut px, 8, 0, 8, 8, hair_dark);
        fill(&mut px, 16, 0, 8, 8, skin_shade);
        fill(&mut px, 24, 8, 8, 7, hair_dark);
        fill(&mut px, 0, 8, 8, 3, hair_dark);
        fill(&mut px, 0, 11, 4, 3, hair_dark);
        fill(&mut px, 16, 8, 8, 3, hair_dark);
        fill(&mut px, 20, 11, 4, 3, hair_dark);
        fill(&mut px, 8, 8, 8, 2, hair_dark);
        set_px(&mut px, 8, 10, hair_dark);
        set_px(&mut px, 15, 10, hair_dark);
        fill(&mut px, 9, 1, 6, 2, hair_hi);
        fill(&mut px, 10, 4, 4, 2, hair_hi);
        set_px(&mut px, 9, 12, eye_white);
        set_px(&mut px, 10, 12, eye_iris);
        set_px(&mut px, 13, 12, eye_iris);
        set_px(&mut px, 14, 12, eye_white);
        set_px(&mut px, 11, 14, mouth_col);
        set_px(&mut px, 12, 14, mouth_col);
        set_px(&mut px, 8, 15, skin_shade);
        set_px(&mut px, 15, 15, skin_shade);

        // Hat hair fluff
        fill(&mut px, 40, 8, 8, 2, hair_hi);
        set_px(&mut px, 41, 10, hair_dark);
        set_px(&mut px, 42, 10, hair_hi);
        set_px(&mut px, 46, 10, hair_dark);
        fill(&mut px, 41, 1, 6, 6, [46, 58, 70, 180]);

        // Torso hoodie
        fill(&mut px, 16, 20, 24, 12, hoodie);
        fill(&mut px, 20, 16, 16, 4, hoodie_dark);
        fill(&mut px, 22, 20, 4, 1, skin_shade);
        fill(&mut px, 20, 30, 8, 2, hoodie_dark);
        fill(&mut px, 20, 29, 8, 1, emerald);
        fill(&mut px, 22, 23, 4, 3, frog_green);
        set_px(&mut px, 22, 24, eye_white);
        set_px(&mut px, 25, 24, eye_white);
        set_px(&mut px, 23, 25, emerald_bright);
        set_px(&mut px, 24, 25, emerald_bright);
        fill(&mut px, 33, 20, 6, 3, hoodie_light);
        fill(&mut px, 32, 29, 8, 1, emerald);
        set_px(&mut px, 35, 24, emerald_bright);
        set_px(&mut px, 36, 24, emerald_bright);
        set_px(&mut px, 34, 25, emerald);
        set_px(&mut px, 37, 25, emerald);

        // Jacket strings & pocket overlay
        fill(&mut px, 22, 37, 1, 3, sole);
        fill(&mut px, 25, 37, 1, 3, sole);
        fill(&mut px, 21, 45, 6, 2, hoodie_light);

        // Arms
        for (ox, oy) in [(40usize, 16usize), (32, 48)] {
            fill(&mut px, ox + 4, oy, 8, 4, hoodie_light);
            fill(&mut px, ox, oy + 4, 16, 8, hoodie);
            fill(&mut px, ox, oy + 12, 16, 1, emerald);
            fill(&mut px, ox, oy + 13, 16, 3, skin_base);
            fill(&mut px, ox + 8, oy, 4, 4, skin_shade);
        }

        // Legs
        for (ox, oy) in [(0usize, 16usize), (16, 48)] {
            fill(&mut px, ox + 4, oy, 8, 4, pants_shade);
            fill(&mut px, ox, oy + 4, 16, 8, pants);
            fill(&mut px, ox, oy + 12, 16, 2, shoe);
            fill(&mut px, ox + 4, oy + 13, 4, 1, emerald);
            fill(&mut px, ox, oy + 14, 16, 2, sole);
            fill(&mut px, ox + 8, oy, 4, 4, shoe);
        }

        RgbaImage {
            width: W as u32,
            height: H as u32,
            data: px,
        }
    })
}
