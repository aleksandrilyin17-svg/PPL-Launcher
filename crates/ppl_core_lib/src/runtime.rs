//! Standalone Java 25 + Minecraft 26.3 + Fabric Loader + Libraries + Assets provisioner.
//! Eliminates any dependency on ModrinthApp or preinstalled Java 25 on clean Windows 10/11 PCs.

use crate::bootstrap;
use crate::config::LauncherConfig;
use crate::config_tune;
use crate::crypto;
use crate::lang;
use crate::launcher;
use crate::pack;
use crate::win32_util;
use crate::winhttp;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const MOJANG_MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const ADOPTIUM_JAVA25_URL: &str = "https://api.adoptium.net/v3/assets/latest/25/hotspot?architecture=x64&image_type=jre&os=windows&vendor=eclipse";
const AZUL_JAVA25_URL: &str = "https://api.azul.com/metadata/v1/zulu/packages/?java_version=25&os=windows&arch=x64&archive_type=zip&java_package_type=jre&latest=true&release_status=ga&javafx_bundled=false";
const ASSETS_BASE_URL: &str = "https://resources.download.minecraft.net/";

pub fn launcher_meta_dir() -> PathBuf {
    bootstrap::content_dir().join("meta")
}

pub fn launcher_java_dir() -> PathBuf {
    bootstrap::content_dir().join("runtime").join("java25")
}

pub fn find_installed_launcher_java25() -> Option<PathBuf> {
    let root = launcher_java_dir();
    if !root.is_dir() {
        return None;
    }
    let direct = root.join("bin").join("javaw.exe");
    if direct.exists() {
        return Some(direct);
    }
    if let Ok(rd) = fs::read_dir(&root) {
        let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        dirs.sort();
        for d in dirs.into_iter().rev() {
            let cand = d.join("bin").join("javaw.exe");
            if cand.exists() {
                return Some(cand);
            }
        }
    }
    None
}

pub fn resolve_target_versions() -> (String, String) {
    if let Some(mrp) = pack::find_mrpack_path() {
        let combined = pack::read_pack_fabric_version_id(&mrp);
        if let Some((mc, fb)) = combined.split_once('-') {
            if !mc.is_empty() && !fb.is_empty() {
                return (mc.to_string(), fb.to_string());
            }
        }
    }
    ("26.3".to_string(), "0.20.1".to_string())
}

pub fn is_meta_complete_for_version(meta_dir: &Path, ver_id: &str) -> bool {
    if ver_id.is_empty() {
        return false;
    }
    let ver_dir = meta_dir.join("versions").join(ver_id);
    let ver_json = ver_dir.join(format!("{}.json", ver_id));
    let ver_jar = ver_dir.join(format!("{}.jar", ver_id));
    if !ver_json.exists() || !ver_jar.exists() {
        return false;
    }
    if fs::metadata(&ver_jar).map(|m| m.len() < 1024 * 1024).unwrap_or(true) {
        return false;
    }
    let text = match fs::read_to_string(&ver_json) {
        Ok(s) => s,
        Err(_) => return false,
    };
    let ver_obj: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(_) => return false,
    };
    let libs_root = meta_dir.join("libraries");
    let libs = match ver_obj.get("libraries").and_then(|x| x.as_array()) {
        Some(a) if a.len() >= 30 => a,
        _ => return false,
    };
    for lib in libs {
        if lib.get("include_in_classpath").and_then(|x| x.as_bool()) == Some(false) {
            continue;
        }
        if !launcher::is_rule_allowed_windows_x64(lib) {
            continue;
        }
        let name = lib.get("name").and_then(|x| x.as_str()).unwrap_or("");
        let rel = match launcher::resolve_library_relative_path(lib, name) {
            Some(r) if !r.is_empty() => r,
            _ => continue,
        };
        if launcher::is_disallowed_windows_native_arch(name)
            || launcher::is_disallowed_windows_native_arch(&rel)
        {
            continue;
        }
        let full = libs_root.join(rel.replace('/', "\\"));
        if fs::metadata(&full).map(|m| m.len() == 0).unwrap_or(true) {
            return false;
        }
    }

    let asset_id = ver_obj
        .get("assetIndex")
        .and_then(|ai| ai.get("id"))
        .and_then(|id| id.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("34");
    let idx_path = meta_dir
        .join("assets")
        .join("indexes")
        .join(format!("{}.json", asset_id));
    let idx_text = match fs::read_to_string(&idx_path) {
        Ok(s) => s,
        Err(_) => return false,
    };
    let idx_obj: Value = match serde_json::from_str(&idx_text) {
        Ok(v) => v,
        Err(_) => return false,
    };
    let objects = match idx_obj.get("objects").and_then(|x| x.as_object()) {
        Some(o) if !o.is_empty() => o,
        _ => return false,
    };

    let objects_root = meta_dir.join("assets").join("objects");
    let mut manifest = String::with_capacity(objects.len() * 88);
    let mut count = 0usize;
    for item in objects.values() {
        let hash = item.get("hash").and_then(|x| x.as_str()).unwrap_or("");
        let sz = item.get("size").and_then(|x| x.as_i64()).unwrap_or(0);
        if hash.len() < 4 {
            continue;
        }
        let p = objects_root.join(&hash[..2]).join(hash);
        manifest.push_str(&format!("{}\t{}\n", sz, p.to_string_lossy().replace(['\r', '\n', '\t'], " ")));
        count += 1;
    }
    let mut flags = vec![0u8; count];
    crypto::verify_size_batch(&manifest, &mut flags);
    flags.into_iter().all(|b| b == 1)
}

pub fn needs_runtime_provision(cfg: &LauncherConfig) -> bool {
    let jp = cfg.java_path.trim();
    if jp.is_empty() || !Path::new(jp).exists() {
        let det = launcher::detect_java25();
        if det.is_empty() || !Path::new(&det).exists() {
            return true;
        }
    }
    let (mc, fb) = resolve_target_versions();
    let ver_id = format!("{}-{}", mc, fb);
    if is_meta_complete_for_version(&launcher::modrinth_meta_dir(), &ver_id) {
        return false;
    }
    if is_meta_complete_for_version(&launcher_meta_dir(), &ver_id) {
        return false;
    }
    true
}

#[derive(Clone)]
struct DownloadSpec {
    label: String,
    url: String,
    dest_path: PathBuf,
    sha1: String,
    max_bytes: u64,
}

pub fn ensure_runtime_ready<FP, FL>(
    cfg: &mut LauncherConfig,
    on_progress: FP,
    on_log: FL,
) -> Result<(), String>
where
    FP: Fn(i32, &str) + Send + Sync,
    FL: Fn(&str) + Send + Sync,
{
    // 1. Ensure Java 25 (0% -> 28%)
    let mut java_exe = cfg.java_path.trim().to_string();
    if java_exe.is_empty() || !Path::new(&java_exe).exists() {
        let det = launcher::detect_java25();
        if !det.is_empty() && Path::new(&det).exists() {
            java_exe = det;
            cfg.java_path = java_exe.clone();
            cfg.save();
        } else {
            on_progress(
                2,
                lang::t(
                    "Java 25 не найдена — скачиваем автоматически...",
                    "Java 25 not found — downloading automatically...",
                ),
            );
            on_log("[Runtime] Java 25 not found on PC. Downloading standalone Java 25 JRE...");
            java_exe = download_and_install_java25(&on_progress, &on_log)?;
            cfg.java_path = java_exe.clone();
            cfg.save();
            on_log(&format!("[Runtime] Installed Java 25: {}", java_exe));
        }
    }

    // 2. Check existing complete meta
    let (mc_ver, fabric_ver) = resolve_target_versions();
    let ver_id = format!("{}-{}", mc_ver, fabric_ver);
    if is_meta_complete_for_version(&launcher::modrinth_meta_dir(), &ver_id) {
        on_log(&format!("[Runtime] Using existing complete ModrinthApp meta ({}).", ver_id));
        on_progress(100, lang::t("Компоненты Minecraft готовы", "Minecraft runtime ready"));
        return Ok(());
    }
    if is_meta_complete_for_version(&launcher_meta_dir(), &ver_id) {
        on_log(&format!("[Runtime] Using existing complete PPL-Launcher meta ({}).", ver_id));
        on_progress(100, lang::t("Компоненты Minecraft готовы", "Minecraft runtime ready"));
        return Ok(());
    }

    let meta_dir = launcher_meta_dir();
    let ver_dir = meta_dir.join("versions").join(&ver_id);
    fs::create_dir_all(&ver_dir).map_err(|e| e.to_string())?;
    let ver_json_path = ver_dir.join(format!("{}.json", ver_id));
    let ver_jar_path = ver_dir.join(format!("{}.jar", ver_id));

    // 3. Merged Mojang + Fabric JSON (28% -> 34%)
    on_progress(
        29,
        &if lang::is_ru() {
            format!("Загрузка метаданных Minecraft {} + Fabric...", mc_ver)
        } else {
            format!("Fetching Minecraft {} + Fabric metadata...", mc_ver)
        },
    );

    let merged_ver: Value = if let Ok(txt) = fs::read_to_string(&ver_json_path) {
        match serde_json::from_str::<Value>(&txt) {
            Ok(v)
                if v.get("libraries").is_some()
                    && v.get("downloads").is_some()
                    && v.get("assetIndex").is_some() =>
            {
                v
            }
            _ => {
                let v = fetch_and_merge_version_json(&mc_ver, &fabric_ver, &ver_id)?;
                config_tune::atomic_write_bytes(
                    &ver_json_path,
                    serde_json::to_string_pretty(&v).unwrap_or_default().as_bytes(),
                )
                .map_err(|e| e.to_string())?;
                v
            }
        }
    } else {
        on_log(&format!("[Runtime] Fetching Mojang {} + Fabric {} profiles...", mc_ver, fabric_ver));
        let v = fetch_and_merge_version_json(&mc_ver, &fabric_ver, &ver_id)?;
        config_tune::atomic_write_bytes(
            &ver_json_path,
            serde_json::to_string_pretty(&v).unwrap_or_default().as_bytes(),
        )
        .map_err(|e| e.to_string())?;
        on_log(&format!("[Runtime] Saved version metadata: {}", ver_json_path.display()));
        v
    };

    // 4. Client JAR + log4j XML (34% -> 46%)
    let client_dl = merged_ver
        .get("downloads")
        .and_then(|d| d.get("client"))
        .ok_or_else(|| format!("Minecraft {} client URL not found", mc_ver))?;
    let client_url = client_dl.get("url").and_then(|x| x.as_str()).unwrap_or("");
    let client_sha1 = client_dl
        .get("sha1")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if client_url.is_empty() {
        return Err(format!("Minecraft {} client URL not found", mc_ver));
    }
    let client_ok = ver_jar_path.exists()
        && (client_sha1.is_empty()
            || bootstrap::sha1_file_string(&ver_jar_path).eq_ignore_ascii_case(&client_sha1));
    if !client_ok {
        on_progress(
            35,
            &if lang::is_ru() {
                format!("Скачивание клиента Minecraft {}...", mc_ver)
            } else {
                format!("Downloading Minecraft {} client...", mc_ver)
            },
        );
        on_log(&format!("[Runtime] Downloading client jar: {}", client_url));
        download_file_with_sha1(client_url, &ver_jar_path, &client_sha1, 256 * 1024 * 1024)?;
    }

    if let Some(log_file) = merged_ver
        .get("logging")
        .and_then(|l| l.get("client"))
        .and_then(|c| c.get("file"))
    {
        let log_id = log_file.get("id").and_then(|x| x.as_str()).unwrap_or("");
        let log_url = log_file.get("url").and_then(|x| x.as_str()).unwrap_or("");
        let log_sha1 = log_file.get("sha1").and_then(|x| x.as_str()).unwrap_or("");
        if !log_id.is_empty() && !log_url.is_empty() {
            let log_dst = meta_dir.join("log_configs").join(log_id);
            let ok = log_dst.exists()
                && (log_sha1.is_empty()
                    || bootstrap::sha1_file_string(&log_dst).eq_ignore_ascii_case(log_sha1));
            if !ok {
                let _ = download_file_with_sha1(log_url, &log_dst, log_sha1, 2 * 1024 * 1024);
            }
        }
    }

    // 5. Verify & download Windows x64 libraries in parallel (46% -> 68%)
    on_progress(
        46,
        lang::t(
            "Проверка библиотек Minecraft и Fabric (Rust)...",
            "Verifying Minecraft & Fabric libraries (Rust)...",
        ),
    );
    let libs_root = meta_dir.join("libraries");
    fs::create_dir_all(&libs_root).map_err(|e| e.to_string())?;

    let lib_specs = collect_windows_x64_library_specs(&merged_ver, &libs_root);
    let check_pairs: Vec<(String, PathBuf)> = lib_specs
        .iter()
        .map(|s| (s.sha1.clone(), s.dest_path.clone()))
        .collect();
    let valid_flags = pack::verify_sha1_batch_vec(&check_pairs);
    let missing_libs: Vec<DownloadSpec> = lib_specs
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !valid_flags.get(*i).copied().unwrap_or(false))
        .map(|(_, s)| s)
        .collect();

    if !missing_libs.is_empty() {
        on_log(&format!("[Runtime] Downloading {} Minecraft/Fabric libraries...", missing_libs.len()));
        download_batch_parallel(
            &missing_libs,
            6,
            47,
            68,
            lang::t("Библиотеки: ", "Libraries: "),
            &on_progress,
            &on_log,
        )?;
    }

    // 6. Download asset index & missing Minecraft assets (68% -> 99%)
    if let Some(ai) = merged_ver.get("assetIndex") {
        let asset_id = ai.get("id").and_then(|x| x.as_str()).unwrap_or("34");
        let asset_url = ai.get("url").and_then(|x| x.as_str()).unwrap_or("");
        let asset_sha1 = ai.get("sha1").and_then(|x| x.as_str()).unwrap_or("");
        if !asset_url.is_empty() {
            let idx_path = meta_dir
                .join("assets")
                .join("indexes")
                .join(format!("{}.json", asset_id));
            let idx_ok = idx_path.exists()
                && (asset_sha1.is_empty()
                    || bootstrap::sha1_file_string(&idx_path).eq_ignore_ascii_case(asset_sha1));
            if !idx_ok {
                on_progress(
                    69,
                    lang::t("Загрузка индекса ресурсов Minecraft...", "Downloading Minecraft asset index..."),
                );
                download_file_with_sha1(asset_url, &idx_path, asset_sha1, 32 * 1024 * 1024)?;
            }

            if let Ok(idx_txt) = fs::read_to_string(&idx_path) {
                if let Ok(idx_obj) = serde_json::from_str::<Value>(&idx_txt) {
                    if let Some(objects) = idx_obj.get("objects").and_then(|x| x.as_object()) {
                        let objects_root = meta_dir.join("assets").join("objects");
                        let mr_objects_root = launcher::modrinth_meta_dir().join("assets").join("objects");
                        let has_mr = mr_objects_root.is_dir();

                        let mut missing_assets = Vec::new();
                        let mut seen = HashSet::new();

                        for item in objects.values() {
                            let hash = item
                                .get("hash")
                                .and_then(|x| x.as_str())
                                .unwrap_or("")
                                .to_ascii_lowercase();
                            let sz = item.get("size").and_then(|x| x.as_u64()).unwrap_or(0);
                            if hash.len() < 4 || !seen.insert(hash.clone()) {
                                continue;
                            }
                            let sub = &hash[..2];
                            let dst = objects_root.join(sub).join(&hash);
                            if dst.exists() {
                                if let Ok(m) = fs::metadata(&dst) {
                                    if sz == 0 || m.len() == sz {
                                        continue;
                                    }
                                }
                            }
                            if has_mr {
                                let mr_src = mr_objects_root.join(sub).join(&hash);
                                if mr_src.exists() {
                                    if let Some(p) = dst.parent() {
                                        let _ = fs::create_dir_all(p);
                                    }
                                    if fs::copy(&mr_src, &dst).is_ok() {
                                        continue;
                                    }
                                }
                            }
                            missing_assets.push(DownloadSpec {
                                label: hash[..8.min(hash.len())].to_string(),
                                url: format!("{}{}/{}", ASSETS_BASE_URL, sub, hash),
                                dest_path: dst,
                                sha1: hash,
                                max_bytes: 64 * 1024 * 1024,
                            });
                        }

                        if !missing_assets.is_empty() {
                            on_log(&format!("[Runtime] Downloading {} Minecraft game assets...", missing_assets.len()));
                            download_batch_parallel(
                                &missing_assets,
                                10,
                                70,
                                99,
                                lang::t("Ресурсы игры: ", "Game assets: "),
                                &on_progress,
                                &on_log,
                            )?;
                        }
                    }
                }
            }
        }
    }

    on_progress(
        100,
        &if lang::is_ru() {
            format!("Minecraft {} и Java 25 готовы!", mc_ver)
        } else {
            format!("Minecraft {} & Java 25 ready!", mc_ver)
        },
    );
    on_log(&format!("[Runtime] Standalone Minecraft {} runtime ready in {}", ver_id, meta_dir.display()));
    Ok(())
}

fn download_and_install_java25<FP, FL>(report: &FP, log: &FL) -> Result<String, String>
where
    FP: Fn(i32, &str),
    FL: Fn(&str),
{
    let mut download_url = String::new();
    let mut expected_sha256 = String::new();
    let mut pkg_name = "Java 25".to_string();

    if let Ok(json_s) = winhttp::get_text(ADOPTIUM_JAVA25_URL, 30_000) {
        if let Ok(v) = serde_json::from_str::<Value>(&json_s) {
            if let Some(pkg) = v
                .as_array()
                .and_then(|a| a.first())
                .and_then(|f| f.get("binary"))
                .and_then(|b| b.get("package"))
            {
                let link = pkg.get("link").and_then(|x| x.as_str()).unwrap_or("");
                if winhttp::is_allowed_http_url(link) {
                    download_url = link.to_string();
                    expected_sha256 = pkg
                        .get("checksum")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    pkg_name = pkg
                        .get("name")
                        .and_then(|x| x.as_str())
                        .unwrap_or("Temurin 25 JRE")
                        .to_string();
                }
            }
        }
    }

    if download_url.is_empty() {
        if let Ok(json_s) = winhttp::get_text(AZUL_JAVA25_URL, 30_000) {
            if let Ok(v) = serde_json::from_str::<Value>(&json_s) {
                if let Some(first) = v.as_array().and_then(|a| a.first()) {
                    let link = first.get("download_url").and_then(|x| x.as_str()).unwrap_or("");
                    if winhttp::is_allowed_http_url(link) {
                        download_url = link.to_string();
                        pkg_name = first
                            .get("name")
                            .and_then(|x| x.as_str())
                            .unwrap_or("Zulu 25 JRE")
                            .to_string();
                    }
                }
            }
        }
    }

    if download_url.is_empty() {
        return Err(lang::t(
            "Не удалось получить ссылку на Java 25. Проверьте интернет или установите Java 25 вручную.",
            "Could not fetch Java 25 download link. Check your internet connection or install Java 25 manually.",
        )
        .into());
    }

    let java_root = launcher_java_dir();
    fs::create_dir_all(&java_root).map_err(|e| e.to_string())?;
    let tmp_zip = java_root.join(format!("java25_download_{}.zip", win32_util::unique_suffix()));

    let res = (|| -> Result<String, String> {
        log(&format!("[Runtime] Downloading {} from {}", pkg_name, download_url));
        winhttp::download_to_file_bounded(
            &download_url,
            &tmp_zip,
            true,
            0,
            350 * 1024 * 1024,
            180_000,
            None,
            |dl, tot, _| {
                if tot > 0 {
                    let pct = 3 + ((dl as f64 / tot as f64) * 19.0) as i32;
                    let mb_d = dl as f64 / (1024.0 * 1024.0);
                    let mb_t = tot as f64 / (1024.0 * 1024.0);
                    let msg = if lang::is_ru() {
                        format!("Скачивание Java 25 ({:.1} / {:.1} МБ)...", mb_d, mb_t)
                    } else {
                        format!("Downloading Java 25 ({:.1} / {:.1} MB)...", mb_d, mb_t)
                    };
                    report(pct, &msg);
                }
            },
        )?;

        if !expected_sha256.is_empty() {
            report(
                23,
                lang::t("Проверка SHA-256 архива Java 25 (Rust)...", "Verifying Java 25 SHA-256 (Rust)..."),
            );
            let actual = bootstrap::sha256_file_string(&tmp_zip);
            if !actual.eq_ignore_ascii_case(&expected_sha256) {
                return Err(lang::t(
                    "Контрольная сумма Java 25 не совпала.",
                    "Java 25 SHA-256 checksum mismatch.",
                )
                .into());
            }
        }

        report(24, lang::t("Распаковка Java 25...", "Extracting Java 25..."));
        let f = File::open(&tmp_zip).map_err(|e| e.to_string())?;
        let mut zip = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
        let total = zip.len().max(1);
        for i in 0..zip.len() {
            let mut e = zip.by_index(i).map_err(|err| err.to_string())?;
            if e.is_dir() {
                continue;
            }
            let entry_name = e.name().map_err(|err| err.to_string())?.into_owned();
            let dst = bootstrap::safe_combine_under_root(&java_root, &entry_name)?;
            let mut buf = Vec::with_capacity(e.size() as usize);
            e.read_to_end(&mut buf).map_err(|err| err.to_string())?;
            config_tune::atomic_write_bytes(&dst, &buf).map_err(|err| err.to_string())?;
            if i % 40 == 0 {
                let pct = 24 + ((i * 4) / total) as i32;
                report(pct, lang::t("Распаковка Java 25...", "Extracting Java 25..."));
            }
        }

        let installed = find_installed_launcher_java25().ok_or_else(|| {
            lang::t(
                "Не найден bin\\javaw.exe после распаковки Java 25.",
                "bin\\javaw.exe not found after extracting Java 25.",
            )
            .to_string()
        })?;
        Ok(installed.to_string_lossy().into_owned())
    })();

    let _ = fs::remove_file(&tmp_zip);
    res
}

fn fetch_and_merge_version_json(mc_ver: &str, fabric_ver: &str, ver_id: &str) -> Result<Value, String> {
    let manifest_txt = winhttp::get_text(MOJANG_MANIFEST_URL, 30_000)?;
    let manifest: Value = serde_json::from_str(&manifest_txt).map_err(|e| e.to_string())?;
    let mc_url = manifest
        .get("versions")
        .and_then(|x| x.as_array())
        .and_then(|arr| {
            arr.iter().find(|v| {
                v.get("id")
                    .and_then(|id| id.as_str())
                    .map(|s| s.eq_ignore_ascii_case(mc_ver))
                    .unwrap_or(false)
            })
        })
        .and_then(|v| v.get("url"))
        .and_then(|u| u.as_str())
        .unwrap_or("");
    if mc_url.is_empty() || !winhttp::is_allowed_http_url(mc_url) {
        return Err(format!("Minecraft {} not found in Mojang manifest.", mc_ver));
    }

    let mj: Value = serde_json::from_str(&winhttp::get_text(mc_url, 30_000)?).map_err(|e| e.to_string())?;
    let fb_url = format!(
        "https://meta.fabricmc.net/v2/versions/loader/{}/{}/profile/json",
        winhttp::url_encode_component(mc_ver),
        winhttp::url_encode_component(fabric_ver)
    );
    let fb: Value = serde_json::from_str(&winhttp::get_text(&fb_url, 30_000)?).map_err(|e| e.to_string())?;

    let mut merged_libs: Vec<Value> = Vec::new();
    if let Some(arr) = mj.get("libraries").and_then(|x| x.as_array()) {
        merged_libs.extend(arr.iter().cloned());
    }
    if let Some(arr) = fb.get("libraries").and_then(|x| x.as_array()) {
        for fl in arr {
            let name = fl.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let rel = match launcher::maven_to_relative_slash_path(name) {
                Some(r) => r,
                None => continue,
            };
            let mut repo = fl
                .get("url")
                .and_then(|x| x.as_str())
                .unwrap_or("https://maven.fabricmc.net/")
                .to_string();
            if !repo.ends_with('/') {
                repo.push('/');
            }
            let sha1 = fl
                .get("sha1")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let mut art = json!({
                "path": rel,
                "url": format!("{}{}", repo, rel),
            });
            if !sha1.is_empty() {
                art["sha1"] = Value::String(sha1);
            }
            merged_libs.push(json!({
                "name": name,
                "url": repo,
                "downloads": { "artifact": art }
            }));
        }
    }

    let mut merged = json!({
        "id": ver_id,
        "inheritsFrom": mc_ver,
        "type": "release",
        "mainClass": fb.get("mainClass").and_then(|x| x.as_str()).unwrap_or("net.fabricmc.loader.impl.launch.knot.KnotClient"),
        "libraries": merged_libs
    });
    if let Some(ai) = mj.get("assetIndex") {
        merged["assetIndex"] = ai.clone();
    }
    if let Some(dl) = mj.get("downloads") {
        merged["downloads"] = dl.clone();
    }
    if let Some(lg) = mj.get("logging") {
        merged["logging"] = lg.clone();
    }
    Ok(merged)
}

fn collect_windows_x64_library_specs(ver_obj: &Value, libs_root: &Path) -> Vec<DownloadSpec> {
    let mut specs = Vec::new();
    let mut seen = HashSet::new();
    let libs = match ver_obj.get("libraries").and_then(|x| x.as_array()) {
        Some(a) => a,
        None => return specs,
    };
    for lib in libs {
        if lib.get("include_in_classpath").and_then(|x| x.as_bool()) == Some(false) {
            continue;
        }
        if !launcher::is_rule_allowed_windows_x64(lib) {
            continue;
        }
        let name = lib.get("name").and_then(|x| x.as_str()).unwrap_or("");
        let rel = match launcher::resolve_library_relative_path(lib, name) {
            Some(r) if !r.is_empty() => r,
            _ => continue,
        };
        if launcher::is_disallowed_windows_native_arch(name)
            || launcher::is_disallowed_windows_native_arch(&rel)
        {
            continue;
        }
        let art = lib.get("downloads").and_then(|d| d.get("artifact"));
        let mut url = art.and_then(|a| a.get("url")).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let sha1 = art
            .and_then(|a| a.get("sha1"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if url.is_empty() {
            let mut repo = lib
                .get("url")
                .and_then(|x| x.as_str())
                .unwrap_or("https://libraries.minecraft.net/")
                .to_string();
            if !repo.ends_with('/') {
                repo.push('/');
            }
            url = format!("{}{}", repo, rel.replace('\\', "/").trim_start_matches('/'));
        }
        if !winhttp::is_allowed_http_url(&url) {
            continue;
        }
        let dst = match bootstrap::safe_combine_under_root(libs_root, &rel) {
            Ok(p) => p,
            Err(_) => continue,
        };
        if !seen.insert(dst.to_string_lossy().to_ascii_lowercase()) {
            continue;
        }
        let label = dst
            .file_name()
            .and_then(|x| x.to_str())
            .unwrap_or("lib.jar")
            .to_string();
        specs.push(DownloadSpec {
            label,
            url,
            dest_path: dst,
            sha1,
            max_bytes: 64 * 1024 * 1024,
        });
    }
    specs
}

fn download_batch_parallel<FP, FL>(
    specs: &[DownloadSpec],
    max_concurrency: usize,
    start_pct: i32,
    end_pct: i32,
    label_prefix: &str,
    report: &FP,
    log: &FL,
) -> Result<(), String>
where
    FP: Fn(i32, &str) + Send + Sync,
    FL: Fn(&str) + Send + Sync,
{
    let total = specs.len();
    if total == 0 {
        return Ok(());
    }
    let idx = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let failed: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let workers = total.min(max_concurrency.max(1));

    let idx_ref = &idx;
    let done_ref = &done;
    let failed_ref = &failed;

    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(move || loop {
                let i = idx_ref.fetch_add(1, Ordering::Relaxed);
                if i >= total {
                    break;
                }
                let item = &specs[i];
                if let Err(e) = download_file_with_sha1(&item.url, &item.dest_path, &item.sha1, item.max_bytes) {
                    if let Ok(mut f) = failed_ref.lock() {
                        f.push(item.label.clone());
                        if f.len() <= 5 {
                            log(&format!("[Runtime] Failed {}: {}", item.label, e));
                        }
                    }
                }
                let now_done = done_ref.fetch_add(1, Ordering::Relaxed) + 1;
                if now_done == total || now_done % 5 == 0 || total <= 30 {
                    let pct = start_pct
                        + ((now_done as f64 / total as f64) * ((end_pct - start_pct) as f64)) as i32;
                    report(pct, &format!("{}{}/{}", label_prefix, now_done, total));
                }
            });
        }
    });

    let fail_list = failed.lock().map(|g| g.clone()).unwrap_or_default();
    if !fail_list.is_empty() {
        let sample = fail_list.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
        return Err(format!("Failed to download {} runtime files: {}", fail_list.len(), sample));
    }
    Ok(())
}

fn download_file_with_sha1(url: &str, dst: &Path, expected_sha1: &str, max_bytes: u64) -> Result<(), String> {
    if let Some(p) = dst.parent() {
        let _ = fs::create_dir_all(p);
    }
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(500 * attempt as u64));
        }
        let tmp = PathBuf::from(format!("{}.tmp.{}", dst.display(), win32_util::unique_suffix()));
        let res = winhttp::download_to_file_bounded(url, &tmp, false, 0, max_bytes, 90_000, None, |_, _, _| {});
        if res.is_err() {
            let _ = fs::remove_file(&tmp);
            continue;
        }
        if !expected_sha1.is_empty() {
            let actual = bootstrap::sha1_file_string(&tmp);
            if !actual.eq_ignore_ascii_case(expected_sha1) {
                let _ = fs::remove_file(&tmp);
                continue;
            }
        }
        if dst.exists() {
            let _ = fs::remove_file(dst);
        }
        if fs::rename(&tmp, dst).is_ok() {
            return Ok(());
        }
        let _ = fs::remove_file(&tmp);
    }
    Err(format!("Failed after retries: {}", url))
}
