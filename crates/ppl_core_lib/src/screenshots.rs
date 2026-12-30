//! Screenshot gallery manager powered directly by `fs_scan::scan_screenshots_tsv`.

use crate::fs_scan;
use crate::pack;
use crate::win32_util::{self, LocalDateTime};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct ShotEntry {
    pub file_name: String,
    pub full_path: PathBuf,
    pub size_bytes: u64,
    pub modified_ms: i64,
    pub modified_local: LocalDateTime,
}

pub fn shots_dir() -> PathBuf {
    let dir = pack::instance_dir().join("screenshots");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn load_shots() -> Vec<ShotEntry> {
    let dir = shots_dir();
    if !dir.is_dir() {
        return Vec::new();
    }
    let tsv = fs_scan::scan_screenshots_tsv(&dir);
    let mut list = Vec::new();
    for line in tsv.lines() {
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 4 {
            continue;
        }
        let size_bytes = cols[2].parse::<u64>().unwrap_or(0);
        let modified_ms = cols[3].parse::<i64>().unwrap_or(0);
        let modified_local = win32_util::unix_ms_to_local_datetime(modified_ms);
        list.push(ShotEntry {
            file_name: cols[0].to_string(),
            full_path: PathBuf::from(cols[1]),
            size_bytes,
            modified_ms,
            modified_local,
        });
    }
    list
}

pub fn delete_shot(full_path: &Path) -> bool {
    let root = match fs::canonicalize(shots_dir()) {
        Ok(p) => p,
        Err(_) => return false,
    };
    let target = match fs::canonicalize(full_path) {
        Ok(p) => p,
        Err(_) => return false,
    };
    if !target.starts_with(&root) || !target.is_file() {
        return false;
    }
    fs::remove_file(&target).is_ok()
}
