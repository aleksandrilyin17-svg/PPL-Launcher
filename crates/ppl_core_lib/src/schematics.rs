//! Bundled schematics catalog reader (used for `--self-test` verification).
//! Per product rules (`AGENTS.md`), the launcher UI shows a clean "Это в разработке"
//! (`Work in progress`) placeholder in the Schematics tab until backend servers are live.

use crate::pack;
use serde_json::Value;
use std::fs::{self, File};
use std::io::{Cursor, Read};
use std::path::Path;

const BUNDLED_JAR_NAME: &str = "ppl-theme-1.5.1+mc26.3.jar";
const CATALOG_RESOURCE_PATH: &str = "assets/ppl_theme/schematics_catalog.json";

#[derive(Debug, Clone)]
pub struct SchematicEntry {
    pub id: String,
    pub name: String,
    pub file_name: String,
    pub repo: String,
    pub category: String,
    pub size: i64,
    pub url: String,
}

pub fn self_test() -> String {
    let entries = read_bundled_catalog_entries();
    let ok = entries.len() > 50;
    let sample = entries
        .first()
        .map(|e| e.name.as_str())
        .unwrap_or("<none>");
    format!(
        "{} catalog={} sample={}",
        if ok { "PASS" } else { "FAIL" },
        entries.len(),
        sample
    )
}

pub fn read_bundled_catalog_entries() -> Vec<SchematicEntry> {
    let json_txt = match read_bundled_catalog_json() {
        Some(s) if !s.trim().is_empty() => s,
        _ => return Vec::new(),
    };
    let arr = match serde_json::from_str::<Value>(&json_txt)
        .ok()
        .and_then(|v| v.as_array().cloned())
    {
        Some(a) => a,
        None => return Vec::new(),
    };
    let mut out = Vec::with_capacity(arr.len());
    for o in arr {
        let name = o.get("name").and_then(|x| x.as_str()).unwrap_or("Без названия").to_string();
        let file_name = o.get("fileName").and_then(|x| x.as_str()).unwrap_or("schematic.litematic").to_string();
        let repo = o.get("repo").and_then(|x| x.as_str()).unwrap_or("open-source").to_string();
        let id = o
            .get("id")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("{}:{}", repo, file_name));
        out.push(SchematicEntry {
            id,
            name,
            file_name,
            repo,
            category: o.get("category").and_then(|x| x.as_str()).unwrap_or("Разное").to_string(),
            size: o.get("size").and_then(|x| x.as_i64()).unwrap_or(0),
            url: o.get("url").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        });
    }
    out
}

fn read_bundled_catalog_json() -> Option<String> {
    let mods_dir = pack::instance_dir().join("mods");
    let primary = mods_dir.join(BUNDLED_JAR_NAME);
    if primary.exists() {
        if let Some(s) = read_entry_from_zip_file(&primary, CATALOG_RESOURCE_PATH) {
            return Some(s);
        }
    }
    if let Ok(rd) = fs::read_dir(&mods_dir) {
        for e in rd.flatten() {
            let p = e.path();
            if let Some(n) = p.file_name().and_then(|x| x.to_str()) {
                let nl = n.to_ascii_lowercase();
                if nl.starts_with("ppl-theme") && nl.ends_with(".jar") {
                    if let Some(s) = read_entry_from_zip_file(&p, CATALOG_RESOURCE_PATH) {
                        return Some(s);
                    }
                }
            }
        }
    }
    // Fallback: nested jar inside PPL-26.3-fabric.mrpack
    let mrpack = pack::find_mrpack_path()?;
    let f = File::open(&mrpack).ok()?;
    let mut mr_zip = zip::ZipArchive::new(f).ok()?;
    let mut jar_idx = None;
    for i in 0..mr_zip.len() {
        if let Ok(e) = mr_zip.by_index(i) {
            let n = match e.name() {
                Ok(x) => x.replace('\\', "/").to_ascii_lowercase(),
                Err(_) => continue,
            };
            if (n.starts_with("overrides/mods/ppl-theme")
                || n.starts_with("client-overrides/mods/ppl-theme"))
                && n.ends_with(".jar")
            {
                jar_idx = Some(i);
                break;
            }
        }
    }
    let idx = jar_idx?;
    let mut jar_bytes = Vec::new();
    mr_zip.by_index(idx).ok()?.read_to_end(&mut jar_bytes).ok()?;
    let mut inner = zip::ZipArchive::new(Cursor::new(jar_bytes)).ok()?;
    for i in 0..inner.len() {
        if let Ok(mut e) = inner.by_index(i) {
            let matched = e.name().map(|x| x.replace('\\', "/").eq_ignore_ascii_case(CATALOG_RESOURCE_PATH)).unwrap_or(false);
            if matched {
                let mut s = String::new();
                e.read_to_string(&mut s).ok()?;
                return Some(s);
            }
        }
    }
    None
}

fn read_entry_from_zip_file(zip_path: &Path, entry_path: &str) -> Option<String> {
    let f = File::open(zip_path).ok()?;
    let mut zip = zip::ZipArchive::new(f).ok()?;
    for i in 0..zip.len() {
        if let Ok(mut e) = zip.by_index(i) {
            let matched = e.name().map(|x| x.replace('\\', "/").eq_ignore_ascii_case(entry_path)).unwrap_or(false);
            if matched {
                let mut s = String::new();
                e.read_to_string(&mut s).ok()?;
                return Some(s);
            }
        }
    }
    None
}
