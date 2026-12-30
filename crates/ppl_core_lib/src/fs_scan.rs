/// Native Rust fast filesystem scanners for launcher operations:
/// - Screenshot directory scanner & timestamp sorter (HubScreenshots)
/// - Java 25 multi-root installation detector (GameLauncher)
/// - Local Modrinth profile cache indexer (PackInstaller)

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Scans `dir` for `*.png` screenshots, sorts newest-first, and outputs UTF-8 TSV lines:
/// "<file_name>\t<full_path>\t<size_bytes>\t<mtime_unix_ms>\n"
pub fn scan_screenshots_tsv(dir: &Path) -> String {
    let entries = match fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(_) => return String::new(),
    };

    let mut items: Vec<(u64, u64, String, String)> = Vec::new();
    for entry_res in entries {
        let entry = match entry_res {
            Ok(e) => e,
            Err(_) => continue,
        };
        let path = entry.path();
        let name = match path.file_name().and_then(|n| n.to_str()) {
            Some(s) => s,
            None => continue,
        };
        if !name.to_ascii_lowercase().ends_with(".png") {
            continue;
        }
        let meta = match entry.metadata() {
            Ok(m) if m.is_file() => m,
            _ => continue,
        };
        let size = meta.len();
        let mtime_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis().min(u64::MAX as u128) as u64)
            .unwrap_or(0);
        let full = path.to_string_lossy().into_owned();
        items.push((mtime_ms, size, name.to_string(), full));
    }

    items.sort_unstable_by(|a, b| b.0.cmp(&a.0));

    let mut out = String::with_capacity(items.len() * 96);
    for (mtime_ms, size, name, full) in items {
        out.push_str(&name);
        out.push('\t');
        out.push_str(&full);
        out.push('\t');
        out.push_str(&size.to_string());
        out.push('\t');
        out.push_str(&mtime_ms.to_string());
        out.push('\n');
    }
    out
}

fn is_java25_folder_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("jre25")
        || lower.contains("jre-25")
        || lower.contains("jdk25")
        || lower.contains("jdk-25")
        || lower.contains("zulu25")
        || lower.contains("zulu-25")
        || lower.contains("temurin-25")
        || lower.contains("java-25")
        || lower.contains("corretto-25")
        || lower.contains("liberica-25")
        || lower.contains("-25.")
        || lower.starts_with("25.")
}

fn scan_java25_subdirs(root: &Path) -> Option<PathBuf> {
    let rd = fs::read_dir(root).ok()?;
    let mut dirs: Vec<PathBuf> = rd
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort_by(|a, b| {
        a.to_string_lossy()
            .to_ascii_lowercase()
            .cmp(&b.to_string_lossy().to_ascii_lowercase())
    });
    for p in dirs.into_iter().rev() {
        let fname = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if is_java25_folder_name(fname) {
            let cand = p.join("bin").join("javaw.exe");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

/// Searches standard Windows Java 25 installation roots + launcher runtime + JAVA_HOME + PATH.
pub fn detect_java25_path(launcher_java_root: &str) -> Option<String> {
    // 1. Launcher-provisioned Java 25 runtime first
    if !launcher_java_root.is_empty() {
        let lr = Path::new(launcher_java_root);
        let direct = lr.join("bin").join("javaw.exe");
        if direct.is_file() {
            return Some(direct.to_string_lossy().into_owned());
        }
        if let Ok(rd) = fs::read_dir(lr) {
            let mut subdirs: Vec<PathBuf> = rd
                .filter_map(|e| e.ok().map(|x| x.path()))
                .filter(|p| p.is_dir())
                .collect();
            subdirs.sort();
            for p in subdirs.into_iter().rev() {
                let cand = p.join("bin").join("javaw.exe");
                if cand.is_file() {
                    return Some(cand.to_string_lossy().into_owned());
                }
            }
        }
    }

    let appdata = std::env::var("APPDATA").unwrap_or_default();
    let localapp = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".to_string());
    let pf86 = std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| "C:\\Program Files (x86)".to_string());

    let roots = [
        Path::new(&appdata).join("ModrinthApp").join("meta").join("java_versions"),
        Path::new(&pf).join("Eclipse Adoptium"),
        Path::new(&pf).join("Zulu"),
        Path::new(&pf).join("Java"),
        Path::new(&pf).join("Microsoft"),
        Path::new(&pf).join("BellSoft"),
        Path::new(&pf).join("Amazon Corretto"),
        Path::new(&pf).join("Semeru"),
        Path::new(&localapp).join("Programs").join("Eclipse Adoptium"),
        Path::new(&localapp).join("Programs").join("Zulu"),
        Path::new(&localapp).join("Programs").join("Java"),
        Path::new(&appdata).join("PrismLauncher").join("java"),
        Path::new(&localapp).join("Packages").join("Microsoft.4297127D64EC6_8wekyb3d8bbwe").join("LocalCache").join("Local").join("runtime"),
        Path::new(&pf86).join("Minecraft Launcher").join("runtime"),
    ];

    for root in &roots {
        if let Some(found) = scan_java25_subdirs(root) {
            return Some(found.to_string_lossy().into_owned());
        }
    }

    if let Ok(jh) = std::env::var("JAVA_HOME") {
        if is_java25_folder_name(&jh) {
            let cand = Path::new(&jh).join("bin").join("javaw.exe");
            if cand.is_file() {
                return Some(cand.to_string_lossy().into_owned());
            }
        }
    }

    if let Ok(path_env) = std::env::var("PATH") {
        for part in path_env.split(';') {
            let dir = part.trim().trim_matches('"');
            if !dir.is_empty() && is_java25_folder_name(dir) {
                let cand = Path::new(dir).join("javaw.exe");
                if cand.is_file() {
                    return Some(cand.to_string_lossy().into_owned());
                }
            }
        }
    }

    None
}

/// Scans ModrinthApp/profiles/*/{mods,shaderpacks,resourcepacks} into TSV "<file_name>\t<full_path>\n".
pub fn index_modrinth_cache_tsv(profiles_root: &Path) -> String {
    let rd = match fs::read_dir(profiles_root) {
        Ok(r) => r,
        Err(_) => return String::new(),
    };
    let mut out = String::new();
    let specs = [
        ("mods", ".jar"),
        ("shaderpacks", ".zip"),
        ("resourcepacks", ".zip"),
    ];
    for p_entry in rd.flatten() {
        let p_dir = p_entry.path();
        if !p_dir.is_dir() {
            continue;
        }
        for &(sub, ext) in &specs {
            let folder = p_dir.join(sub);
            if let Ok(frd) = fs::read_dir(&folder) {
                for f_entry in frd.flatten() {
                    let fp = f_entry.path();
                    if !fp.is_file() {
                        continue;
                    }
                    if let Some(name) = fp.file_name().and_then(|n| n.to_str()) {
                        if name.to_ascii_lowercase().ends_with(ext) {
                            out.push_str(name);
                            out.push('\t');
                            out.push_str(&fp.to_string_lossy());
                            out.push('\n');
                        }
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java25_folder_matcher_works() {
        assert!(is_java25_folder_name("zulu25.30.17-ca-jre25.0.1-win_x64"));
        assert!(is_java25_folder_name("jdk-25.0.5.1+2-jre"));
        assert!(!is_java25_folder_name("jdk-17.0.12"));
    }
}
