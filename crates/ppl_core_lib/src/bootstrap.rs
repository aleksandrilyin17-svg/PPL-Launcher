//! Single-file standalone EXE bootstrapper, `bootstrap.json` pointer,
//! embedded PE RCDATA extractor (`PPL_BUNDLE_ZIP`, `PPL_PACK_MRPACK`, `PPL_LOGO_PNG`,
//! `PPL_CORE_DLL`, `PPL_AGENT_JAR`), and folder setup validation.

use crate::config::LauncherConfig;
use crate::config_tune;
use crate::crypto;
use crate::lang;
use crate::launcher;
use crate::win32_util;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

pub const RES_BUNDLE_ZIP: &str = "PPL_BUNDLE_ZIP";
pub const RES_PACK_MRPACK: &str = "PPL_PACK_MRPACK";
pub const RES_LOGO_PNG: &str = "PPL_LOGO_PNG";
pub const RES_CORE_DLL: &str = "PPL_CORE_DLL";
pub const RES_AGENT_JAR: &str = "PPL_AGENT_JAR";

#[derive(Default)]
struct BootstrapState {
    initialized: bool,
    setup_completed: bool,
    configured_data_dir: String,
    installed_bundle_sig: String,
    cached_embedded_sig: String,
    cached_embedded_pack_sha256: String,
    saved_lang: String,
    dev_fallback_mode: bool,
}

static STATE: Mutex<BootstrapState> = Mutex::new(BootstrapState {
    initialized: false,
    setup_completed: false,
    configured_data_dir: String::new(),
    installed_bundle_sig: String::new(),
    cached_embedded_sig: String::new(),
    cached_embedded_pack_sha256: String::new(),
    saved_lang: String::new(),
    dev_fallback_mode: false,
});

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BootstrapFile {
    #[serde(default)]
    data_dir: String,
    #[serde(default)]
    setup_completed: bool,
    #[serde(default)]
    bundle_signature: String,
    #[serde(default)]
    lang: String,
}

pub fn bootstrap_config_dir() -> PathBuf {
    win32_util::local_appdata_dir().join("PPL-Launcher")
}

pub fn bootstrap_config_path() -> PathBuf {
    bootstrap_config_dir().join("bootstrap.json")
}

pub fn default_data_dir() -> PathBuf {
    win32_util::appdata_dir().join("PPL-Launcher")
}

pub fn documents_data_dir() -> PathBuf {
    win32_util::documents_dir().join("PPL-Launcher")
}

pub fn exe_base_dir() -> PathBuf {
    win32_util::exe_base_dir()
}

pub fn initialize(allow_dev_fallback: bool) {
    let mut st = match STATE.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    st.initialized = true;
    st.setup_completed = false;
    st.configured_data_dir.clear();
    st.installed_bundle_sig.clear();
    st.saved_lang = "ru".into();
    st.dev_fallback_mode = false;

    let cfg_path = bootstrap_config_path();
    if cfg_path.exists() {
        if let Ok(text) = fs::read_to_string(&cfg_path) {
            if let Ok(bf) = serde_json::from_str::<BootstrapFile>(&text) {
                let norm = normalize_directory_path(&bf.data_dir);
                if !norm.is_empty() {
                    st.configured_data_dir = norm;
                }
                st.setup_completed = bf.setup_completed && !st.configured_data_dir.is_empty();
                st.installed_bundle_sig = bf.bundle_signature.trim().to_string();
                st.saved_lang = if bf.lang.trim() == "en" { "en".into() } else { "ru".into() };
            }
        }
    }

    if !st.setup_completed && allow_dev_fallback {
        let exe_dir = exe_base_dir();
        if has_local_loose_assets(&exe_dir) {
            st.dev_fallback_mode = true;
        } else if let Ok(cwd) = std::env::current_dir() {
            if has_local_loose_assets(&cwd) {
                st.dev_fallback_mode = true;
            }
        }
    }
}

fn ensure_initialized() {
    let need = STATE.lock().map(|s| !s.initialized).unwrap_or(true);
    if need {
        initialize(false);
    }
}

pub fn is_setup_completed() -> bool {
    ensure_initialized();
    STATE.lock().map(|s| s.setup_completed).unwrap_or(false)
}

pub fn saved_language() -> String {
    ensure_initialized();
    STATE
        .lock()
        .map(|s| if s.saved_lang.is_empty() { "ru".into() } else { s.saved_lang.clone() })
        .unwrap_or_else(|_| "ru".into())
}

pub fn data_dir() -> PathBuf {
    ensure_initialized();
    let configured = STATE
        .lock()
        .map(|s| s.configured_data_dir.clone())
        .unwrap_or_default();
    let dir = if !configured.trim().is_empty() {
        PathBuf::from(configured)
    } else {
        default_data_dir()
    };
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn content_dir() -> PathBuf {
    ensure_initialized();
    let dev = STATE.lock().map(|s| s.dev_fallback_mode).unwrap_or(false);
    if dev {
        let exe_dir = exe_base_dir();
        if has_local_loose_assets(&exe_dir) {
            return exe_dir;
        }
        if let Ok(cwd) = std::env::current_dir() {
            if has_local_loose_assets(&cwd) {
                return cwd;
            }
        }
    }
    data_dir()
}

pub fn has_embedded_bundle() -> bool {
    win32_util::has_embedded_rcdata(RES_BUNDLE_ZIP)
}

pub fn has_embedded_pack() -> bool {
    win32_util::has_embedded_rcdata(RES_PACK_MRPACK)
}

pub fn has_local_loose_assets(base_dir: &Path) -> bool {
    base_dir.join("assets").join("pepe_mark_64.png").exists() && base_dir.join("models").is_dir()
}

fn sha256_hex_string(bytes: &[u8]) -> String {
    let hex = crypto::sha256_hex_bytes(bytes);
    String::from_utf8_lossy(&hex).into_owned()
}

pub fn sha256_file_string(path: &Path) -> String {
    match crypto::sha256_hex_file(path) {
        Ok(hex) => String::from_utf8_lossy(&hex).into_owned(),
        Err(_) => String::new(),
    }
}

pub fn sha1_file_string(path: &Path) -> String {
    match crypto::sha1_hex_file(path) {
        Ok(hex) => String::from_utf8_lossy(&hex).into_owned(),
        Err(_) => String::new(),
    }
}

pub fn get_embedded_bundle_signature() -> String {
    if let Ok(s) = STATE.lock() {
        if !s.cached_embedded_sig.is_empty() {
            return s.cached_embedded_sig.clone();
        }
    }
    let b_hash = win32_util::read_embedded_rcdata_slice(RES_BUNDLE_ZIP)
        .map(sha256_hex_string)
        .unwrap_or_default();
    let p_hash = win32_util::read_embedded_rcdata_slice(RES_PACK_MRPACK)
        .map(sha256_hex_string)
        .unwrap_or_default();
    let d_hash = win32_util::read_embedded_rcdata_slice(RES_CORE_DLL)
        .map(sha256_hex_string)
        .unwrap_or_default();

    let sig = if !b_hash.is_empty() || !p_hash.is_empty() {
        let b16 = &b_hash[..b_hash.len().min(16)];
        let p16 = &p_hash[..p_hash.len().min(16)];
        let d12 = &d_hash[..d_hash.len().min(12)];
        format!("emb3:{}:{}:{}", b16, p16, d12)
    } else {
        "loose:v3".to_string()
    };

    if let Ok(mut s) = STATE.lock() {
        s.cached_embedded_pack_sha256 = p_hash;
        s.cached_embedded_sig = sig.clone();
    }
    sig
}

pub fn needs_first_run_setup() -> bool {
    ensure_initialized();
    let (done, dir) = STATE
        .lock()
        .map(|s| (s.setup_completed, s.configured_data_dir.clone()))
        .unwrap_or((false, String::new()));
    if !done || dir.trim().is_empty() {
        return true;
    }
    !Path::new(&dir).is_dir()
}

pub fn needs_bundle_refresh() -> bool {
    ensure_initialized();
    if needs_first_run_setup() {
        return true;
    }
    let (dir_s, installed_sig) = STATE
        .lock()
        .map(|s| (s.configured_data_dir.clone(), s.installed_bundle_sig.clone()))
        .unwrap_or_default();
    let dir = PathBuf::from(dir_s);

    let has_logo = dir.join("assets").join("pepe_mark_64.png").exists();
    let has_models = fs::read_dir(dir.join("models"))
        .map(|rd| {
            rd.flatten()
                .filter(|e| {
                    e.path()
                        .extension()
                        .and_then(|x| x.to_str())
                        .map(|x| x.eq_ignore_ascii_case("bbmodel"))
                        .unwrap_or(false)
                })
                .count()
                >= 15
        })
        .unwrap_or(false);
    let has_pack = fs::read_dir(dir.join("pack"))
        .map(|rd| {
            rd.flatten().any(|e| {
                e.path()
                    .extension()
                    .and_then(|x| x.to_str())
                    .map(|x| x.eq_ignore_ascii_case("mrpack"))
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false);

    if !has_logo || !has_models {
        return has_embedded_bundle() || has_local_loose_assets(&exe_base_dir());
    }
    if !has_pack
        && (has_embedded_pack()
            || exe_base_dir()
                .join("pack")
                .join("PPL-26.3-fabric.mrpack")
                .exists())
    {
        return true;
    }

    let current_sig = get_embedded_bundle_signature();
    if has_embedded_bundle() && installed_sig != current_sig {
        return true;
    }
    false
}

pub fn normalize_directory_path(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"').trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let normalized = trimmed.replace('/', "\\");
    if normalized.len() > 3 {
        normalized.trim_end_matches('\\').to_string()
    } else {
        normalized
    }
}

pub fn path_drive_root(path: &str) -> Option<String> {
    let b = path.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        Some(format!("{}:\\", (b[0] as char).to_ascii_uppercase()))
    } else {
        None
    }
}

pub fn validate_target_directory(raw: &str) -> Result<String, String> {
    let norm = normalize_directory_path(raw);
    if norm.is_empty() {
        return Err(lang::t(
            "Укажите папку для хранения данных лаунчера.",
            "Please select a folder for launcher data.",
        )
        .into());
    }
    let p = Path::new(&norm);
    if !p.is_absolute() {
        return Err(lang::t(
            "Путь должен быть абсолютным (например, C:\\Users\\...\\PPL-Launcher).",
            "Path must be absolute (e.g. C:\\Users\\...\\PPL-Launcher).",
        )
        .into());
    }
    if let Some(root) = path_drive_root(&norm) {
        if norm.trim_end_matches('\\').eq_ignore_ascii_case(root.trim_end_matches('\\')) {
            return Err(format!(
                "{}{}PPL-Launcher.",
                lang::t(
                    "Нельзя выбрать корень диска — создайте подпапку, например ",
                    "Cannot use the drive root directly — pick a subfolder such as ",
                ),
                root
            ));
        }
    }
    let desktop = win32_util::desktop_dir();
    if !desktop.as_os_str().is_empty()
        && norm
            .trim_end_matches('\\')
            .eq_ignore_ascii_case(desktop.to_string_lossy().trim_end_matches('\\'))
    {
        return Err(lang::t(
            "Не выбирайте сам Рабочий стол — выберите отдельную папку (например, AppData\\Roaming\\PPL-Launcher).",
            "Do not select the Desktop itself — choose a dedicated folder (e.g. AppData\\Roaming\\PPL-Launcher).",
        )
        .into());
    }
    if p.is_file() {
        return Err(lang::t(
            "По указанному пути находится файл, а не папка.",
            "A file already exists at this path.",
        )
        .into());
    }
    Ok(norm)
}

pub fn safe_combine_under_root(root_dir: &Path, rel_path: &str) -> Result<PathBuf, String> {
    if rel_path.trim().is_empty() {
        return Err("Empty archive entry path".into());
    }
    let clean = rel_path.replace('\\', "/");
    let mut dst = root_dir.to_path_buf();
    for comp in Path::new(&clean).components() {
        match comp {
            Component::Normal(part) => dst.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("Blocked unsafe path traversal: {}", rel_path));
            }
        }
    }
    if dst == root_dir {
        return Err(format!("Invalid archive entry path: {}", rel_path));
    }
    Ok(dst)
}

/// Extracts embedded `ppl_core.dll` into `%LOCALAPPDATA%\PPL-Launcher\native\<hash>\ppl_core.dll`
/// for Java 25 Horizon FFM `-javaagent`, falling back to local build output in dev mode.
pub fn extract_native_dll_for_java() -> Option<PathBuf> {
    if let Some(bytes) = win32_util::read_embedded_rcdata_slice(RES_CORE_DLL) {
        if bytes.len() > 1024 {
            let hash = sha256_hex_string(bytes);
            let dir = bootstrap_config_dir().join("native").join(&hash[..12.min(hash.len())]);
            let dst = dir.join("ppl_core.dll");
            let need = match fs::metadata(&dst) {
                Ok(m) => m.len() != bytes.len() as u64,
                Err(_) => true,
            };
            if need {
                let _ = config_tune::atomic_write_bytes(&dst, bytes);
            }
            if dst.exists() {
                return Some(dst);
            }
        }
    }
    let exe_dir = exe_base_dir();
    let candidates = [
        exe_dir.join("ppl_core.dll"),
        std::env::temp_dir()
            .join("ppl_rust_target")
            .join("x86_64-pc-windows-gnu")
            .join("release")
            .join("ppl_core.dll"),
    ];
    for c in &candidates {
        if c.exists() {
            return Some(c.clone());
        }
    }
    None
}

/// Extracts embedded `assets/ppl_rust_agent.jar` into `%LOCALAPPDATA%\PPL-Launcher\native\horizon\ppl_rust_agent.jar`.
pub fn extract_horizon_agent_jar() -> Option<PathBuf> {
    if let Some(bytes) = win32_util::read_embedded_rcdata_slice(RES_AGENT_JAR) {
        if bytes.len() > 256 {
            let hash = sha256_hex_string(bytes);
            let dir = bootstrap_config_dir().join("native").join("horizon");
            let dst = dir.join(format!("ppl_rust_agent_{}.jar", &hash[..10.min(hash.len())]));
            let need = match fs::metadata(&dst) {
                Ok(m) => m.len() != bytes.len() as u64,
                Err(_) => true,
            };
            if need {
                let _ = config_tune::atomic_write_bytes(&dst, bytes);
            }
            if dst.exists() {
                return Some(dst);
            }
        }
    }
    let local = content_dir().join("assets").join("ppl_rust_agent.jar");
    if local.exists() {
        return Some(local);
    }
    let exe_local = exe_base_dir().join("assets").join("ppl_rust_agent.jar");
    if exe_local.exists() {
        return Some(exe_local);
    }
    if let Ok(cwd) = std::env::current_dir() {
        let cwd_local = cwd.join("assets").join("ppl_rust_agent.jar");
        if cwd_local.exists() {
            return Some(cwd_local);
        }
    }
    None
}

pub fn load_logo_png_bytes() -> Option<Vec<u8>> {
    let p = content_dir().join("assets").join("pepe_mark_64.png");
    if let Ok(b) = fs::read(&p) {
        if !b.is_empty() {
            return Some(b);
        }
    }
    if let Some(s) = win32_util::read_embedded_rcdata_slice(RES_LOGO_PNG) {
        return Some(s.to_vec());
    }
    if let Ok(cwd) = std::env::current_dir() {
        if let Ok(b) = fs::read(cwd.join("assets").join("pepe_mark_64.png")) {
            return Some(b);
        }
    }
    None
}

pub fn install_or_update_data_dir<F>(
    target_dir: &str,
    lang_code: &str,
    migrate_settings: bool,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(i32, &str),
{
    let norm_dir_str = validate_target_directory(target_dir)?;
    let norm_dir = PathBuf::from(&norm_dir_str);

    let prev_dir = {
        let c = STATE.lock().map(|s| s.configured_data_dir.clone()).unwrap_or_default();
        if c.trim().is_empty() { default_data_dir() } else { PathBuf::from(c) }
    };

    on_progress(3, lang::t("Проверка прав записи в папку...", "Checking folder write permissions..."));
    fs::create_dir_all(&norm_dir).map_err(|e| format!("Cannot create folder: {}", e))?;
    let probe = norm_dir.join(format!(".ppl_write_test_{}", win32_util::unique_suffix()));
    fs::write(&probe, b"ok").map_err(|e| format!("Write permission error: {}", e))?;
    let _ = fs::remove_file(&probe);

    if migrate_settings
        && !prev_dir.to_string_lossy().eq_ignore_ascii_case(&norm_dir_str)
        && prev_dir.is_dir()
    {
        on_progress(6, lang::t("Перенос настроек и аккаунта...", "Migrating settings and account..."));
        for fname in ["settings.json", "auth.dat"] {
            let src = prev_dir.join(fname);
            let dst = norm_dir.join(fname);
            if src.exists() && !dst.exists() {
                if let Ok(bytes) = fs::read(&src) {
                    let _ = config_tune::atomic_write_bytes(&dst, &bytes);
                }
            }
        }
    }

    // 1. Extract assets/ and models/ (10% -> 45%)
    if let Some(bundle_slice) = win32_util::read_embedded_rcdata_slice(RES_BUNDLE_ZIP) {
        let mut archive = zip::ZipArchive::new(Cursor::new(bundle_slice))
            .map_err(|e| format!("Corrupt embedded bundle.zip: {}", e))?;
        let total = archive.len().max(1);
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
            let name = entry.name().map_err(|e| e.to_string())?.into_owned();
            if entry.is_dir() || name.ends_with('/') || name.ends_with('\\') {
                continue;
            }
            let dst = safe_combine_under_root(&norm_dir, &name)?;
            let mut data = Vec::with_capacity(entry.size() as usize);
            entry.read_to_end(&mut data).map_err(|e| e.to_string())?;
            config_tune::atomic_write_bytes(&dst, &data).map_err(|e| e.to_string())?;
            let pct = 10 + (((i + 1) * 35) / total) as i32;
            let short = Path::new(&name)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&name);
            let msg = format!("{}{}", lang::t("Распаковка ресурсов: ", "Extracting assets: "), short);
            on_progress(pct, &msg);
        }
    } else {
        let src_root = if has_local_loose_assets(&exe_base_dir()) {
            Some(exe_base_dir())
        } else {
            std::env::current_dir().ok().filter(|d| has_local_loose_assets(d))
        };
        if let Some(sr) = src_root {
            if !sr.to_string_lossy().eq_ignore_ascii_case(&norm_dir_str) {
                on_progress(15, lang::t("Копирование ресурсов и 3D-моделей...", "Copying assets and 3D models..."));
                copy_dir_tree(&sr.join("assets"), &norm_dir.join("assets"))?;
                on_progress(30, lang::t("Копирование 3D-моделей...", "Copying 3D models..."));
                copy_dir_tree(&sr.join("models"), &norm_dir.join("models"))?;
            }
        }
    }

    // 2. Extract pack/PPL-26.3-fabric.mrpack (45% -> 94%)
    let pack_dir = norm_dir.join("pack");
    fs::create_dir_all(&pack_dir).map_err(|e| e.to_string())?;
    let pack_dst = pack_dir.join("PPL-26.3-fabric.mrpack");

    if let Some(pack_slice) = win32_util::read_embedded_rcdata_slice(RES_PACK_MRPACK) {
        let _ = get_embedded_bundle_signature();
        let expected_sha = STATE
            .lock()
            .map(|s| s.cached_embedded_pack_sha256.clone())
            .unwrap_or_default();
        let already_ok = fs::metadata(&pack_dst)
            .map(|m| m.len() == pack_slice.len() as u64 && m.len() > 1024 * 1024)
            .unwrap_or(false)
            && !expected_sha.is_empty()
            && sha256_file_string(&pack_dst).eq_ignore_ascii_case(&expected_sha);

        if already_ok {
            on_progress(
                94,
                lang::t(
                    "Сборка PPL-26.3-fabric.mrpack уже актуальна",
                    "PPL-26.3-fabric.mrpack already up to date",
                ),
            );
        } else {
            write_slice_atomically_with_progress(pack_slice, &pack_dst, 45, 94, &mut on_progress)?;
        }
    } else {
        let loose = exe_base_dir().join("pack").join("PPL-26.3-fabric.mrpack");
        let loose = if loose.exists() {
            Some(loose)
        } else {
            std::env::current_dir()
                .ok()
                .map(|d| d.join("pack").join("PPL-26.3-fabric.mrpack"))
                .filter(|p| p.exists())
        };
        if let Some(src_pack) = loose {
            if !src_pack.to_string_lossy().eq_ignore_ascii_case(&pack_dst.to_string_lossy()) {
                let bytes = fs::read(&src_pack).map_err(|e| e.to_string())?;
                write_slice_atomically_with_progress(&bytes, &pack_dst, 45, 94, &mut on_progress)?;
            }
        }
    }

    if pack_dst.exists() {
        on_progress(95, lang::t("Обновление модуля синхронизации PPL Theme...", "Syncing PPL Theme mod..."));
        sync_bundled_ppl_theme_into_instance(&pack_dst, &norm_dir.join("instance"));
    }

    // 3. Save bootstrap pointer & settings
    on_progress(96, lang::t("Сохранение конфигурации...", "Saving configuration..."));
    let clean_lang = if lang_code == "en" { "en".to_string() } else { "ru".to_string() };
    let sig = get_embedded_bundle_signature();
    if let Ok(mut st) = STATE.lock() {
        st.configured_data_dir = norm_dir_str.clone();
        st.setup_completed = true;
        st.installed_bundle_sig = sig.clone();
        st.saved_lang = clean_lang.clone();
        st.dev_fallback_mode = false;
        st.initialized = true;
    }

    let bf = BootstrapFile {
        data_dir: norm_dir_str,
        setup_completed: true,
        bundle_signature: sig,
        lang: clean_lang.clone(),
    };
    let json = serde_json::to_string_pretty(&bf).map_err(|e| e.to_string())?;
    config_tune::atomic_write_bytes(&bootstrap_config_path(), json.as_bytes())
        .map_err(|e| e.to_string())?;

    let settings_path = norm_dir.join("settings.json");
    if !settings_path.exists() {
        let mut cfg = LauncherConfig::default();
        cfg.lang = clean_lang;
        cfg.java_path = launcher::detect_java25();
        cfg.save();
    } else {
        let mut existing = LauncherConfig::load();
        if existing.lang != clean_lang {
            existing.lang = clean_lang;
            existing.save();
        }
    }

    on_progress(100, lang::t("Готово!", "Done!"));
    Ok(())
}

pub fn sync_bundled_ppl_theme_into_instance(mrpack_path: &Path, instance_dir: &Path) {
    if !mrpack_path.exists() || !instance_dir.join("mods").is_dir() {
        return;
    }
    let file = match File::open(mrpack_path) {
        Ok(f) => f,
        Err(_) => return,
    };
    let mut zip = match zip::ZipArchive::new(file) {
        Ok(z) => z,
        Err(_) => return,
    };
    for i in 0..zip.len() {
        let mut entry = match zip.by_index(i) {
            Ok(e) => e,
            Err(_) => continue,
        };
        if entry.is_dir() {
            continue;
        }
        let norm = match entry.name() {
            Ok(n) => n.replace('\\', "/"),
            Err(_) => continue,
        };
        let rel = if let Some(r) = norm.strip_prefix("overrides/") {
            r
        } else if let Some(r) = norm.strip_prefix("client-overrides/") {
            r
        } else {
            continue;
        };
        let rl = rel.to_ascii_lowercase();
        let is_theme_mod = rl.starts_with("mods/ppl-theme-") && rl.ends_with(".jar");
        let is_readme = rl == "ppl-music/readme.txt" || rl == "resourcepacks/ppl-music/readme_potop.txt";
        if !is_theme_mod && !is_readme {
            continue;
        }
        let dst = match safe_combine_under_root(instance_dir, rel) {
            Ok(p) => p,
            Err(_) => continue,
        };
        let mut data = Vec::new();
        if entry.read_to_end(&mut data).is_err() {
            continue;
        }
        let needs_copy = match fs::metadata(&dst) {
            Ok(m) if m.len() == data.len() as u64 => {
                !sha256_file_string(&dst).eq_ignore_ascii_case(&sha256_hex_string(&data))
            }
            _ => true,
        };
        if needs_copy {
            let _ = config_tune::atomic_write_bytes(&dst, &data);
        }
    }
}

fn write_slice_atomically_with_progress<F>(
    data: &[u8],
    dst: &Path,
    start_pct: i32,
    end_pct: i32,
    report: &mut F,
) -> Result<(), String>
where
    F: FnMut(i32, &str),
{
    let tmp = PathBuf::from(format!("{}.tmp.{}", dst.display(), win32_util::unique_suffix()));
    let res = (|| -> Result<(), String> {
        let mut f = File::create(&tmp).map_err(|e| e.to_string())?;
        let total = data.len().max(1);
        let mut off = 0usize;
        let mut last_pct = -1i32;
        while off < data.len() {
            let end = (off + 262_144).min(data.len());
            f.write_all(&data[off..end]).map_err(|e| e.to_string())?;
            off = end;
            let pct = start_pct + ((off as f64 / total as f64) * ((end_pct - start_pct) as f64)) as i32;
            if pct != last_pct {
                last_pct = pct;
                let mb_done = off as f64 / (1024.0 * 1024.0);
                let mb_tot = total as f64 / (1024.0 * 1024.0);
                let msg = if lang::is_ru() {
                    format!("Распаковка сборки PPL ({:.1} / {:.1} МБ)...", mb_done, mb_tot)
                } else {
                    format!("Extracting PPL modpack ({:.1} / {:.1} MB)...", mb_done, mb_tot)
                };
                report(pct, &msg);
            }
        }
        f.flush().map_err(|e| e.to_string())?;
        drop(f);
        if dst.exists() {
            let _ = fs::remove_file(dst);
        }
        fs::rename(&tmp, dst).map_err(|e| e.to_string())?;
        Ok(())
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

fn copy_dir_tree(src: &Path, dst: &Path) -> Result<(), String> {
    if !src.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let p = entry.path();
        let name = entry.file_name();
        let name_l = name.to_string_lossy().to_ascii_lowercase();
        if matches!(
            name_l.as_str(),
            "potop.wav" | "potop.mp4" | "potop_cover.png" | "app.manifest" | "ppl_rust_agent.jar"
        ) {
            continue;
        }
        let target = dst.join(name);
        if p.is_dir() {
            copy_dir_tree(&p, &target)?;
        } else if let Ok(bytes) = fs::read(&p) {
            config_tune::atomic_write_bytes(&target, &bytes).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
