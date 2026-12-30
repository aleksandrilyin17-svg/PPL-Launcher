//! Blockbench 4.x/5.x `.bbmodel` parser + embedded/file PNG texture decoder.

use crate::pack;
use base64::Engine;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Default)]
pub struct UvBox {
    pub u1: f32,
    pub v1: f32,
    pub u2: f32,
    pub v2: f32,
    pub enabled: bool,
}

impl UvBox {
    pub const fn from_rect(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { u1: x, v1: y, u2: x + w, v2: y + h, enabled: true }
    }
    pub const fn from_coords(u1: f32, v1: f32, u2: f32, v2: f32) -> Self {
        Self { u1, v1, u2, v2, enabled: true }
    }
    pub const fn from_mirrored_rect(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { u1: x + w, v1: y, u2: x, v2: y + h, enabled: true }
    }
}

#[derive(Debug, Clone)]
pub struct BbCube {
    pub uuid: String,
    pub name: String,
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub origin: [f32; 3],
    pub rotation: [f32; 3],
    pub light_emission: i32,
    pub north: UvBox,
    pub south: UvBox,
    pub east: UvBox,
    pub west: UvBox,
    pub up: UvBox,
    pub down: UvBox,
}

#[derive(Debug, Clone)]
pub struct BbGroupNode {
    pub name: String,
    pub origin: [f32; 3],
    pub rotation: [f32; 3],
    pub cube_uuids: Vec<String>,
    pub children: Vec<BbGroupNode>,
}

#[derive(Debug, Clone)]
pub struct ParsedBbModel {
    pub source_path: PathBuf,
    pub res_w: f32,
    pub res_h: f32,
    pub cubes: Vec<BbCube>,
    pub cube_by_uuid: HashMap<String, usize>,
    pub root_groups: Vec<BbGroupNode>,
    pub embedded_png_base64: String,
}

#[derive(Debug, Clone)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// Decodes any PNG (RGBA, RGB, Grayscale, Grayscale+Alpha, Indexed/Palette) into tight `RGBA8` pixels.
pub fn decode_png_rgba(bytes: &[u8]) -> Option<RgbaImage> {
    if bytes.len() < 16 {
        return None;
    }
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let w = info.width;
    let h = info.height;
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        return None;
    }
    let src = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => src.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity((w * h * 4) as usize);
            for chunk in src.chunks_exact(3) {
                out.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity((w * h * 4) as usize);
            for chunk in src.chunks_exact(2) {
                out.extend_from_slice(&[chunk[0], chunk[0], chunk[0], chunk[1]]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity((w * h * 4) as usize);
            for &g in src {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        _ => return None,
    };
    if rgba.len() != (w as usize * h as usize * 4) {
        return None;
    }
    Some(RgbaImage { width: w, height: h, data: rgba })
}

pub fn decode_png_file_rgba(path: &Path) -> Option<RgbaImage> {
    let bytes = fs::read(path).ok()?;
    decode_png_rgba(&bytes)
}

pub fn encode_rgba_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, width, height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(rgba).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

pub fn resolve_bbmodel_path(model_name: &str) -> Option<PathBuf> {
    let user_ov = pack::instance_dir()
        .join("config")
        .join("ppl-cosmetics")
        .join("models")
        .join(format!("{}.bbmodel", model_name));
    if user_ov.exists() {
        return Some(user_ov);
    }
    let bundled = pack::launcher_dir()
        .join("models")
        .join(format!("{}.bbmodel", model_name));
    if bundled.exists() {
        return Some(bundled);
    }
    None
}

pub fn load_bbmodel(model_name: &str) -> Option<ParsedBbModel> {
    let path = resolve_bbmodel_path(model_name)?;
    load_bbmodel_from_path(&path)
}

pub fn load_bbmodel_from_path(path: &Path) -> Option<ParsedBbModel> {
    let text = fs::read_to_string(path).ok()?;
    let root: Value = serde_json::from_str(&text).ok()?;

    let mut res_w = 64.0f32;
    let mut res_h = 64.0f32;
    if let Some(res) = root.get("resolution") {
        let rw = val_f32(res.get("width"), 64.0);
        let rh = val_f32(res.get("height"), 64.0);
        if rw > 0.0 { res_w = rw; }
        if rh > 0.0 { res_h = rh; }
    }

    let mut embedded_b64 = String::new();
    if let Some(t0) = root.get("textures").and_then(|x| x.as_array()).and_then(|a| a.first()) {
        if let Some(src) = t0.get("source").and_then(|x| x.as_str()) {
            if let Some(comma) = src.find(',') {
                embedded_b64 = src[comma + 1..].to_string();
            }
        }
    }

    let mut cubes = Vec::new();
    let mut cube_by_uuid = HashMap::new();
    if let Some(elems) = root.get("elements").and_then(|x| x.as_array()) {
        for ed in elems {
            let typ = ed.get("type").and_then(|x| x.as_str()).unwrap_or("cube");
            if !typ.eq_ignore_ascii_case("cube") {
                continue;
            }
            let from_raw = read_vec3(ed.get("from"));
            let to_raw = read_vec3(ed.get("to"));
            let orig = read_vec3(ed.get("origin"));
            let rot = read_vec3(ed.get("rotation"));
            let uuid = ed.get("uuid").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let name = ed.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let light_emission = val_f32(ed.get("light_emission"), 0.0).round() as i32;
            let faces = ed.get("faces");
            let cube = BbCube {
                uuid: uuid.clone(),
                name,
                from: [
                    from_raw[0].min(to_raw[0]),
                    from_raw[1].min(to_raw[1]),
                    from_raw[2].min(to_raw[2]),
                ],
                to: [
                    from_raw[0].max(to_raw[0]),
                    from_raw[1].max(to_raw[1]),
                    from_raw[2].max(to_raw[2]),
                ],
                origin: orig,
                rotation: rot,
                light_emission,
                north: parse_face_uv(faces, "north"),
                south: parse_face_uv(faces, "south"),
                east: parse_face_uv(faces, "east"),
                west: parse_face_uv(faces, "west"),
                up: parse_face_uv(faces, "up"),
                down: parse_face_uv(faces, "down"),
            };
            let idx = cubes.len();
            cubes.push(cube);
            if !uuid.is_empty() {
                cube_by_uuid.insert(uuid.to_ascii_lowercase(), idx);
            }
        }
    }

    let mut root_groups = Vec::new();
    if let Some(outliner) = root.get("outliner").and_then(|x| x.as_array()) {
        for item in outliner {
            if item.is_object() {
                root_groups.push(parse_group(item));
            }
        }
    }

    Some(ParsedBbModel {
        source_path: path.to_path_buf(),
        res_w,
        res_h,
        cubes,
        cube_by_uuid,
        root_groups,
        embedded_png_base64: embedded_b64,
    })
}

pub fn load_cosmetic_texture_or_embedded(tex_file: &str, embedded_b64: &str) -> Option<RgbaImage> {
    if !embedded_b64.is_empty() {
        if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(embedded_b64.trim()) {
            if let Some(img) = decode_png_rgba(&bytes) {
                return Some(img);
            }
        }
    }
    if !tex_file.is_empty() {
        let p = pack::launcher_dir().join("assets").join("cosmetics").join(tex_file);
        if let Some(img) = decode_png_file_rgba(&p) {
            return Some(img);
        }
    }
    None
}

fn parse_group(v: &Value) -> BbGroupNode {
    let mut node = BbGroupNode {
        name: v.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        origin: read_vec3(v.get("origin")),
        rotation: read_vec3(v.get("rotation")),
        cube_uuids: Vec::new(),
        children: Vec::new(),
    };
    if let Some(kids) = v.get("children").and_then(|x| x.as_array()) {
        for k in kids {
            if let Some(s) = k.as_str() {
                node.cube_uuids.push(s.to_ascii_lowercase());
            } else if k.is_object() {
                node.children.push(parse_group(k));
            }
        }
    }
    node
}

fn parse_face_uv(faces: Option<&Value>, name: &str) -> UvBox {
    let uv = match faces
        .and_then(|f| f.get(name))
        .and_then(|fn_v| fn_v.get("uv"))
        .and_then(|u| u.as_array())
    {
        Some(a) if a.len() >= 4 => a,
        _ => return UvBox::default(),
    };
    UvBox::from_coords(
        val_f32(Some(&uv[0]), 0.0),
        val_f32(Some(&uv[1]), 0.0),
        val_f32(Some(&uv[2]), 1.0),
        val_f32(Some(&uv[3]), 1.0),
    )
}

fn read_vec3(v: Option<&Value>) -> [f32; 3] {
    let arr = match v.and_then(|x| x.as_array()) {
        Some(a) => a,
        None => return [0.0; 3],
    };
    [
        val_f32(arr.first(), 0.0),
        val_f32(arr.get(1), 0.0),
        val_f32(arr.get(2), 0.0),
    ]
}

fn val_f32(v: Option<&Value>, def: f32) -> f32 {
    match v {
        Some(Value::Number(n)) => n.as_f64().map(|x| x as f32).unwrap_or(def),
        Some(Value::String(s)) => s.parse::<f32>().unwrap_or(def),
        _ => def,
    }
}
