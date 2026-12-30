//! `.mrpack` modpack installer & integrity verifier.
//! Uses pure-Rust `zip`, parallel Rust `crypto::verify_sha1_batch`,
//! read-only Modrinth local cache (`fs_scan::index_modrinth_cache_tsv`),
//! and parallel WinHTTP downloads with strict SHA-1 verification.

use crate::bootstrap;
use crate::config_tune;
use crate::crypto;
use crate::fs_scan;
use crate::lang;
use crate::win32_util;
use crate::winhttp;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub fn launcher_dir() -> PathBuf {
    bootstrap::content_dir()
}

pub fn instance_dir() -> PathBuf {
    launcher_dir().join("instance")
}

pub fn find_mrpack_path() -> Option<PathBuf> {
    let pack_dir = launcher_dir().join("pack");
    let local = pack_dir.join("PPL-26.3-fabric.mrpack");
    if local.exists() {
        return Some(local);
    }
    if let Ok(rd) = fs::read_dir(&pack_dir) {
        let mut mrpacks: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension()
                    .and_then(|x| x.to_str())
                    .map(|x| x.eq_ignore_ascii_case("mrpack"))
                    .unwrap_or(false)
            })
            .collect();
        mrpacks.sort();
        if let Some(last) = mrpacks.pop() {
            return Some(last);
        }
    }
    let modrinth = win32_util::appdata_dir()
        .join("ModrinthApp")
        .join("PPL-26.3-fabric.mrpack");
    if modrinth.exists() {
        return Some(modrinth);
    }
    None
}

fn read_index_value(mrpack_path: &Path) -> Option<Value> {
    let f = File::open(mrpack_path).ok()?;
    let mut zip = zip::ZipArchive::new(f).ok()?;
    let mut entry = zip.by_name("modrinth.index.json").ok()?;
    let mut s = String::new();
    entry.read_to_string(&mut s).ok()?;
    serde_json::from_str(&s).ok()
}

pub fn read_pack_version(mrpack_path: &Path) -> String {
    read_index_value(mrpack_path)
        .and_then(|v| v.get("versionId").and_then(|x| x.as_str()).map(|s| s.to_string()))
        .unwrap_or_default()
}

pub fn read_pack_fabric_version_id(mrpack_path: &Path) -> String {
    let v = match read_index_value(mrpack_path) {
        Some(x) => x,
        None => return String::new(),
    };
    let deps = match v.get("dependencies") {
        Some(d) => d,
        None => return String::new(),
    };
    let mc = deps.get("minecraft").and_then(|x| x.as_str()).unwrap_or("");
    let loader = deps.get("fabric-loader").and_then(|x| x.as_str()).unwrap_or("");
    if !mc.is_empty() && !loader.is_empty() {
        format!("{}-{}", mc, loader)
    } else {
        String::new()
    }
}

fn is_client_supported(fo: &Value) -> bool {
    if let Some(env) = fo.get("env") {
        if let Some(client) = env.get("client").and_then(|x| x.as_str()) {
            if client.eq_ignore_ascii_case("unsupported") {
                return false;
            }
        }
    }
    true
}

pub fn verify_sha1_batch_vec(items: &[(String, PathBuf)]) -> Vec<bool> {
    if items.is_empty() {
        return Vec::new();
    }
    let mut manifest = String::with_capacity(items.len() * 96);
    for (sha, p) in items {
        let s = sha.trim().to_ascii_lowercase();
        let ps = p.to_string_lossy().replace(['\r', '\n', '\t'], " ");
        manifest.push_str(&s);
        manifest.push('\t');
        manifest.push_str(&ps);
        manifest.push('\n');
    }
    let mut flags = vec![0u8; items.len()];
    crypto::verify_sha1_batch(&manifest, &mut flags);
    flags.into_iter().map(|b| b == 1).collect()
}

pub fn is_instance_complete(mrpack_path: &Path) -> bool {
    if !mrpack_path.exists() {
        return false;
    }
    let mods_dir = instance_dir().join("mods");
    if !mods_dir.is_dir() {
        return false;
    }
    let f = match File::open(mrpack_path) {
        Ok(x) => x,
        Err(_) => return false,
    };
    let mut zip = match zip::ZipArchive::new(f) {
        Ok(z) => z,
        Err(_) => return false,
    };

    let idx: Value = {
        let mut entry = match zip.by_name("modrinth.index.json") {
            Ok(e) => e,
            Err(_) => return false,
        };
        let mut s = String::new();
        if entry.read_to_string(&mut s).is_err() {
            return false;
        }
        match serde_json::from_str(&s) {
            Ok(v) => v,
            Err(_) => return false,
        }
    };

    let files = match idx.get("files").and_then(|x| x.as_array()) {
        Some(a) if !a.is_empty() => a,
        _ => return false,
    };

    let mut checks: Vec<(String, PathBuf)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for fo in files {
        if !is_client_supported(fo) {
            continue;
        }
        let rel = fo.get("path").and_then(|x| x.as_str()).unwrap_or("");
        let norm = rel.replace('\\', "/");
        let norm = norm.trim_start_matches('/');
        if norm.to_ascii_lowercase().starts_with("mods/") {
            if let Some(fn_str) = Path::new(norm).file_name().and_then(|x| x.to_str()) {
                let mod_path = mods_dir.join(fn_str);
                let key = mod_path.to_string_lossy().to_ascii_lowercase();
                if seen.insert(key) {
                    let sha1 = fo
                        .get("hashes")
                        .and_then(|h| h.get("sha1"))
                        .and_then(|s| s.as_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    checks.push((sha1, mod_path));
                }
            }
        }
    }

    for i in 0..zip.len() {
        if let Ok(e) = zip.by_index(i) {
            if e.is_dir() {
                continue;
            }
            let n = match e.name() {
                Ok(x) => x.replace('\\', "/"),
                Err(_) => continue,
            };
            let nl = n.to_ascii_lowercase();
            if nl.starts_with("overrides/mods/") || nl.starts_with("client-overrides/mods/") {
                if let Some(fn_str) = Path::new(&n).file_name().and_then(|x| x.to_str()) {
                    let mod_path = mods_dir.join(fn_str);
                    let key = mod_path.to_string_lossy().to_ascii_lowercase();
                    if seen.insert(key) {
                        checks.push((String::new(), mod_path));
                    }
                }
            }
        }
    }

    if checks.is_empty() {
        return false;
    }
    verify_sha1_batch_vec(&checks).into_iter().all(|ok| ok)
}

pub fn self_test_parse_mrpack(mrpack_path: Option<&Path>) -> String {
    let path = match mrpack_path {
        Some(p) if p.exists() => p,
        other => {
            return format!(
                "FAIL mrpack not found: {}",
                other.map(|p| p.display().to_string()).unwrap_or_else(|| "<null>".into())
            );
        }
    };
    let f = match File::open(path) {
        Ok(x) => x,
        Err(e) => return format!("FAIL open mrpack: {}", e),
    };
    let mut zip = match zip::ZipArchive::new(f) {
        Ok(z) => z,
        Err(e) => return format!("FAIL zip parse: {}", e),
    };
    let idx: Value = {
        let mut entry = match zip.by_name("modrinth.index.json") {
            Ok(e) => e,
            Err(_) => return "FAIL missing modrinth.index.json".into(),
        };
        let mut s = String::new();
        if entry.read_to_string(&mut s).is_err() {
            return "FAIL read modrinth.index.json".into();
        }
        match serde_json::from_str(&s) {
            Ok(v) => v,
            Err(_) => return "FAIL failed to parse modrinth.index.json".into(),
        }
    };
    let files = match idx.get("files").and_then(|x| x.as_array()) {
        Some(a) => a,
        None => return "FAIL files is not array".into(),
    };
    let version_id = idx.get("versionId").and_then(|x| x.as_str()).unwrap_or("");
    let total = files.len();
    let mut server_only_skipped = 0usize;
    let mut client_files = 0usize;
    for fo in files {
        if !is_client_supported(fo) {
            server_only_skipped += 1;
        } else {
            client_files += 1;
        }
    }
    let mut override_mods = 0usize;
    for i in 0..zip.len() {
        if let Ok(e) = zip.by_index(i) {
            if e.is_dir() {
                continue;
            }
            let n = match e.name() {
                Ok(x) => x.replace('\\', "/").to_ascii_lowercase(),
                Err(_) => continue,
            };
            if n.starts_with("overrides/mods/") || n.starts_with("client-overrides/mods/") {
                override_mods += 1;
            }
        }
    }
    let ok = total == 184 && server_only_skipped == 4 && client_files == 180 && override_mods == 4;
    format!(
        "{} version={} total={} serverOnlySkipped={} clientFiles={} overrideMods={} instanceComplete={}",
        if ok { "PASS" } else { "FAIL" },
        version_id,
        total,
        server_only_skipped,
        client_files,
        override_mods,
        is_instance_complete(path)
    )
}

#[derive(Clone)]
struct PackFileSpec {
    rel_path: String,
    dest_path: PathBuf,
    file_name: String,
    sha1: String,
    urls: Vec<String>,
}

pub fn install_or_update<FP, FL>(on_progress: FP, on_log: FL) -> Result<String, String>
where
    FP: Fn(i32, &str) + Send + Sync,
    FL: Fn(&str) + Send + Sync,
{
    let mrpack = find_mrpack_path().ok_or_else(|| {
        lang::t("Не найден PPL-26.3-fabric.mrpack", "PPL-26.3-fabric.mrpack not found").to_string()
    })?;

    let inst = instance_dir();
    let mods_dir = inst.join("mods");
    fs::create_dir_all(&mods_dir).map_err(|e| e.to_string())?;
    on_log(&format!("[Pack] Source: {}", mrpack.display()));

    let local_cache = index_local_modrinth_cache_read_only();

    let f = File::open(&mrpack).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;

    let idx: Value = {
        let mut entry = zip
            .by_name("modrinth.index.json")
            .map_err(|_| "Missing modrinth.index.json".to_string())?;
        let mut s = String::new();
        entry.read_to_string(&mut s).map_err(|e| e.to_string())?;
        serde_json::from_str(&s).map_err(|e| format!("Failed to parse modrinth.index.json: {}", e))?
    };

    let version_id = idx
        .get("versionId")
        .and_then(|x| x.as_str())
        .unwrap_or("unknown")
        .to_string();
    on_log(&format!("[Pack] Version: {}", version_id));

    // 1. Collect overrides/ then client-overrides/
    let mut ov_indices: Vec<(usize, String)> = Vec::new();
    for i in 0..zip.len() {
        if let Ok(e) = zip.by_index(i) {
            if e.is_dir() {
                continue;
            }
            let n = match e.name() {
                Ok(x) => x.replace('\\', "/"),
                Err(_) => continue,
            };
            if let Some(rel) = strip_prefix_ignore_ascii(&n, "overrides/") {
                ov_indices.push((i, rel.to_string()));
            }
        }
    }
    for i in 0..zip.len() {
        if let Ok(e) = zip.by_index(i) {
            if e.is_dir() {
                continue;
            }
            let n = match e.name() {
                Ok(x) => x.replace('\\', "/"),
                Err(_) => continue,
            };
            if let Some(rel) = strip_prefix_ignore_ascii(&n, "client-overrides/") {
                ov_indices.push((i, rel.to_string()));
            }
        }
    }

    let mut expected_mods: HashSet<String> = HashSet::new();
    let mut preserved = 0usize;
    let ov_total = ov_indices.len().max(1);

    for (idx_i, (zip_i, rel)) in ov_indices.iter().enumerate() {
        let dst = bootstrap::safe_combine_under_root(&inst, rel)?;
        let rel_slash = rel.replace('\\', "/");
        let rel_slash = rel_slash.trim_start_matches('/');
        if dst.exists() && should_preserve_existing_user_override(rel_slash) {
            preserved += 1;
        } else {
            let mut entry = zip.by_index(*zip_i).map_err(|e| e.to_string())?;
            let mut data = Vec::with_capacity(entry.size() as usize);
            entry.read_to_end(&mut data).map_err(|e| e.to_string())?;
            config_tune::atomic_write_bytes(&dst, &data).map_err(|e| e.to_string())?;
        }
        if rel_slash.to_ascii_lowercase().starts_with("mods/") {
            if let Some(fn_s) = dst.file_name().and_then(|x| x.to_str()) {
                expected_mods.insert(fn_s.to_ascii_lowercase());
            }
        }
        let pct = 5 + (((idx_i + 1) * 20) / ov_total) as i32;
        on_progress(pct, rel);
    }
    if preserved > 0 {
        on_log(&format!("[Pack] Preserved {} existing user config/setting files.", preserved));
    }

    // 2. Parse client file list
    let files = idx
        .get("files")
        .and_then(|x| x.as_array())
        .ok_or_else(|| "modrinth.index.json missing valid 'files' array".to_string())?;

    let total = files.len();
    let mut skipped_server = 0usize;
    let mut client_specs: Vec<PackFileSpec> = Vec::new();
    let mut verify_batch: Vec<(String, PathBuf)> = Vec::new();

    for fo in files {
        if !is_client_supported(fo) {
            skipped_server += 1;
            continue;
        }
        let rel_path = fo.get("path").and_then(|x| x.as_str()).unwrap_or("");
        if rel_path.is_empty() {
            continue;
        }
        let dst = bootstrap::safe_combine_under_root(&inst, rel_path)?;
        let file_name = dst
            .file_name()
            .and_then(|x| x.to_str())
            .unwrap_or("")
            .to_string();
        let rel_slash = rel_path.replace('\\', "/");
        if rel_slash.trim_start_matches('/').to_ascii_lowercase().starts_with("mods/")
            && !file_name.is_empty()
        {
            expected_mods.insert(file_name.to_ascii_lowercase());
        }
        if let Some(parent) = dst.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let sha1 = fo
            .get("hashes")
            .and_then(|h| h.get("sha1"))
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let mut urls = Vec::new();
        if let Some(dl_arr) = fo.get("downloads").and_then(|x| x.as_array()) {
            for u in dl_arr {
                if let Some(s) = u.as_str() {
                    if winhttp::is_allowed_http_url(s) {
                        urls.push(s.to_string());
                    }
                }
            }
        }
        verify_batch.push((sha1.clone(), dst.clone()));
        client_specs.push(PackFileSpec {
            rel_path: rel_path.to_string(),
            dest_path: dst,
            file_name,
            sha1,
            urls,
        });
    }

    let client_total = client_specs.len();
    on_progress(
        27,
        lang::t("Проверка целостности файлов (Rust)...", "Verifying file integrity (Rust)..."),
    );
    let already_ok = verify_sha1_batch_vec(&verify_batch);

    let mut already_valid = 0usize;
    let mut reused = 0usize;
    let mut to_download: Vec<PackFileSpec> = Vec::new();

    for (i, spec) in client_specs.into_iter().enumerate() {
        if already_ok.get(i).copied().unwrap_or(false) {
            already_valid += 1;
            continue;
        }
        let mut reused_ok = false;
        let key = spec.file_name.to_ascii_lowercase();
        if let Some(cands) = local_cache.get(&key) {
            for cand in cands {
                if !cand.exists() {
                    continue;
                }
                let sha_ok = spec.sha1.is_empty()
                    || bootstrap::sha1_file_string(cand).eq_ignore_ascii_case(&spec.sha1);
                if sha_ok {
                    if let Ok(bytes) = fs::read(cand) {
                        if config_tune::atomic_write_bytes(&spec.dest_path, &bytes).is_ok() {
                            reused_ok = true;
                            reused += 1;
                            break;
                        }
                    }
                }
            }
        }
        if !reused_ok {
            to_download.push(spec);
        }
    }

    let completed = AtomicUsize::new(already_valid + reused);
    if client_total > 0 {
        let done = completed.load(Ordering::Relaxed);
        let pct = 28 + ((done * 70) / client_total) as i32;
        on_progress(
            pct,
            &format!("{}{}/{}", lang::t("Проверено: ", "Verified: "), done, client_total),
        );
    }

    let downloaded = AtomicUsize::new(0);
    let failed_files: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));

    if !to_download.is_empty() {
        let queue_idx = AtomicUsize::new(0);
        let workers = to_download.len().min(6);
        let on_progress_ref = &on_progress;
        let on_log_ref = &on_log;
        let specs_ref = &to_download;
        let completed_ref = &completed;
        let downloaded_ref = &downloaded;
        let failed_ref = &failed_files;
        let queue_idx_ref = &queue_idx;

        std::thread::scope(|s| {
            for _ in 0..workers {
                s.spawn(move || loop {
                    let i = queue_idx_ref.fetch_add(1, Ordering::Relaxed);
                    if i >= specs_ref.len() {
                        break;
                    }
                    let spec = &specs_ref[i];
                    let ok = download_pack_file(spec, on_log_ref);
                    let done_now = completed_ref.fetch_add(1, Ordering::Relaxed) + 1;
                    if ok {
                        downloaded_ref.fetch_add(1, Ordering::Relaxed);
                    } else {
                        if let Ok(mut f) = failed_ref.lock() {
                            f.push(spec.rel_path.clone());
                        }
                        on_log_ref(&format!("[Pack] FAILED to install: {}", spec.rel_path));
                    }
                    let pct = 28 + ((done_now * 70) / client_total.max(1)) as i32;
                    on_progress_ref(pct, &spec.file_name);
                });
            }
        });
    }

    let failed = failed_files.lock().map(|g| g.clone()).unwrap_or_default();
    if !failed.is_empty() {
        let sample = failed.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
        return Err(if lang::is_ru() {
            format!("Не удалось скачать файлы сборки ({}): {}", failed.len(), sample)
        } else {
            format!("Failed to download pack files ({}): {}", failed.len(), sample)
        });
    }

    // Remove stale/obsolete mods not in expected_mods
    if let Ok(rd) = fs::read_dir(&mods_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|x| x.to_str()).map(|x| x.eq_ignore_ascii_case("jar")).unwrap_or(false) {
                if let Some(fn_s) = p.file_name().and_then(|x| x.to_str()) {
                    if !expected_mods.contains(&fn_s.to_ascii_lowercase()) {
                        if fs::remove_file(&p).is_ok() {
                            on_log(&format!("[Pack] Removed obsolete mod: {}", fn_s));
                        }
                    }
                }
            }
        }
    }

    on_log(&format!(
        "[Pack] Files ready: total={} client={} skippedServer={} valid={} reused={} downloaded={}",
        total,
        client_total,
        skipped_server,
        already_valid,
        reused,
        downloaded.load(Ordering::Relaxed)
    ));
    on_progress(100, &version_id);
    Ok(version_id)
}

fn download_pack_file<FL: Fn(&str)>(spec: &PackFileSpec, log: &FL) -> bool {
    const MAX_PACK_FILE_BYTES: u64 = 256 * 1024 * 1024;
    for url in &spec.urls {
        for attempt in 0..2 {
            if attempt > 0 {
                std::thread::sleep(std::time::Duration::from_millis(600));
            }
            let tmp = PathBuf::from(format!(
                "{}.tmp.{}",
                spec.dest_path.display(),
                win32_util::unique_suffix()
            ));
            let res = winhttp::download_to_file_bounded(
                url,
                &tmp,
                false,
                0,
                MAX_PACK_FILE_BYTES,
                45_000,
                None,
                |_, _, _| {},
            );
            if res.is_err() {
                let _ = fs::remove_file(&tmp);
                continue;
            }
            if !spec.sha1.is_empty() {
                let actual = bootstrap::sha1_file_string(&tmp);
                if !actual.eq_ignore_ascii_case(&spec.sha1) {
                    log(&format!("[Pack] SHA-1 mismatch for {} from {}", spec.file_name, url));
                    let _ = fs::remove_file(&tmp);
                    continue;
                }
            }
            if spec.dest_path.exists() {
                let _ = fs::remove_file(&spec.dest_path);
            }
            if fs::rename(&tmp, &spec.dest_path).is_ok() {
                return true;
            }
            let _ = fs::remove_file(&tmp);
        }
    }
    false
}

fn strip_prefix_ignore_ascii<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.len() >= prefix.len() && s[..prefix.len()].eq_ignore_ascii_case(prefix) {
        Some(&s[prefix.len()..])
    } else {
        None
    }
}

fn should_preserve_existing_user_override(rel_slash: &str) -> bool {
    let n = rel_slash.replace('\\', "/");
    let nl = n.trim_start_matches('/').to_ascii_lowercase();
    matches!(
        nl.as_str(),
        "options.txt"
            | "servers.dat"
            | "config/spotify_controller.json"
            | "config/sodium-options.json"
            | "config/sodium-extra-options.json"
            | "config/iris.properties"
    ) || nl.starts_with("config/ppl-cosmetics/")
        || nl.starts_with("config/ppl-music/")
        || nl.starts_with("config/ppl-schematics/")
        || nl.starts_with("config/voicechat/")
}

fn index_local_modrinth_cache_read_only() -> HashMap<String, Vec<PathBuf>> {
    let mut map: HashMap<String, Vec<PathBuf>> = HashMap::new();
    let profiles = win32_util::appdata_dir().join("ModrinthApp").join("profiles");
    if !profiles.is_dir() {
        return map;
    }
    let tsv = fs_scan::index_modrinth_cache_tsv(&profiles);
    for line in tsv.lines() {
        if let Some((fn_s, fp_s)) = line.split_once('\t') {
            map.entry(fn_s.to_ascii_lowercase())
                .or_default()
                .push(PathBuf::from(fp_s));
        }
    }
    map
}
