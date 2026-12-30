//! Minecraft 26.3 Fabric process launcher: Java 25 detection, Windows x64 classpath builder,
//! Horizon Java 25 FFM `-javaagent`, Vulkan 1.2+ shader cache + `--graphicsBackend`,
//! ASCII `@ppl_launch.args` without secrets, child process stdout/stderr streaming, and dry-run verifier.

use crate::auth::AuthAccount;
use crate::bootstrap;
use crate::config::LauncherConfig;
use crate::config_tune;
use crate::fs_scan;
use crate::lang;
use crate::pack;
use crate::pepeland;
use crate::runtime;
use crate::sysinfo::{self, HardwareInfo};
use crate::uuid_util;
use crate::vulkan_probe;
use crate::win32_util;
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn modrinth_meta_dir() -> PathBuf {
    win32_util::appdata_dir().join("ModrinthApp").join("meta")
}

pub fn detect_java25() -> String {
    let launcher_java = runtime::launcher_java_dir();
    if let Some(found) = fs_scan::detect_java25_path(&launcher_java.to_string_lossy()) {
        if Path::new(&found).exists() {
            return found;
        }
    }
    if let Some(p) = runtime::find_installed_launcher_java25() {
        return p.to_string_lossy().into_owned();
    }
    if let Some(p) = scan_java25_subdirs(&modrinth_meta_dir().join("java_versions")) {
        return p.to_string_lossy().into_owned();
    }
    let pf = win32_util::program_files_dir();
    let pf86 = win32_util::program_files_x86_dir();
    let local_app = win32_util::local_appdata_dir();
    let appdata = win32_util::appdata_dir();
    let roots = [
        pf.join("Eclipse Adoptium"),
        pf.join("Zulu"),
        pf.join("Java"),
        pf.join("Microsoft"),
        pf.join("BellSoft"),
        pf.join("Amazon Corretto"),
        pf.join("Semeru"),
        local_app.join("Programs").join("Eclipse Adoptium"),
        local_app.join("Programs").join("Zulu"),
        local_app.join("Programs").join("Java"),
        appdata.join("PrismLauncher").join("java"),
        local_app
            .join("Packages")
            .join("Microsoft.4297127D64EC6_8wekyb3d8bbwe")
            .join("LocalCache")
            .join("Local")
            .join("runtime"),
        pf86.join("Minecraft Launcher").join("runtime"),
    ];
    for r in &roots {
        if let Some(p) = scan_java25_subdirs(r) {
            return p.to_string_lossy().into_owned();
        }
    }
    if let Some(p) = win32_util::registry_find_java25() {
        return p.to_string_lossy().into_owned();
    }
    if let Ok(jh) = std::env::var("JAVA_HOME") {
        if win32_util::is_java25_folder_name(&jh) {
            let cand = PathBuf::from(jh).join("bin").join("javaw.exe");
            if cand.exists() {
                return cand.to_string_lossy().into_owned();
            }
        }
    }
    if let Ok(path_env) = std::env::var("PATH") {
        for part in path_env.split(';') {
            let dir = part.trim().trim_matches('"');
            if !dir.is_empty() && win32_util::is_java25_folder_name(dir) {
                let cand = PathBuf::from(dir).join("javaw.exe");
                if cand.exists() {
                    return cand.to_string_lossy().into_owned();
                }
            }
        }
    }
    "javaw.exe".to_string()
}

fn scan_java25_subdirs(root: &Path) -> Option<PathBuf> {
    let rd = fs::read_dir(root).ok()?;
    let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    dirs.sort();
    for d in dirs.into_iter().rev() {
        if let Some(name) = d.file_name().and_then(|x| x.to_str()) {
            if win32_util::is_java25_folder_name(name) {
                let cand = d.join("bin").join("javaw.exe");
                if cand.exists() {
                    return Some(cand);
                }
            }
        }
    }
    None
}

pub fn args_file_path() -> PathBuf {
    let data_dir = LauncherConfig::data_dir();
    if data_dir.to_string_lossy().is_ascii() {
        return data_dir.join("ppl_launch.args");
    }
    if let Some(short) = win32_util::get_short_path_name(&data_dir) {
        if short.to_string_lossy().is_ascii() {
            return short.join("ppl_launch.args");
        }
    }
    let safe_tmp = std::env::temp_dir().join("PPL-Launcher");
    let _ = fs::create_dir_all(&safe_tmp);
    if safe_tmp.to_string_lossy().is_ascii() {
        return safe_tmp.join("ppl_launch.args");
    }
    if let Some(short) = win32_util::get_short_path_name(&safe_tmp) {
        if short.to_string_lossy().is_ascii() {
            return short.join("ppl_launch.args");
        }
    }
    let pub_dir = win32_util::program_data_dir().join("PPL-Launcher");
    let _ = fs::create_dir_all(&pub_dir);
    pub_dir.join("ppl_launch.args")
}

pub fn delete_launch_args_file() {
    let p = args_file_path();
    if p.exists() {
        let _ = fs::remove_file(p);
    }
}

pub fn normalize_graphics_backend(raw: &str) -> String {
    let s = raw.trim().to_ascii_lowercase();
    if s == "opengl" || s == "default" {
        s
    } else {
        "vulkan".to_string()
    }
}

pub fn resolve_worker_threads(cfg: &LauncherConfig, hw: HardwareInfo) -> i32 {
    if (1..=16).contains(&cfg.worker_threads) {
        return cfg.worker_threads;
    }
    let rec = hw.recommended_workers as i32;
    (if rec > 0 { rec } else { 2 }).clamp(1, 12)
}

pub struct LaunchPlan {
    pub java_exe: PathBuf,
    pub instance_dir: PathBuf,
    pub version_id: String,
    pub main_class: String,
    pub username: String,
    pub access_token: String,
    pub ram_mb: i32,
    pub total_json_libraries: usize,
    pub classpath_library_count: usize,
    pub classpath_count: usize,
    pub missing_library_count: usize,
    pub arm64_or_x86_skipped: usize,
    pub arm64_or_x86_included: usize,
    pub native_java_dir: PathBuf,
    pub native_jna_dir: PathBuf,
    pub native_lwjgl_dir: PathBuf,
    pub native_netty_dir: PathBuf,
    pub log4j_config_path: String,
    pub horizon_agent_jar: String,
    pub args_file_path: PathBuf,
    pub args_file_content: String,
}

pub fn launch_game<FL, FE>(
    cfg: &LauncherConfig,
    account: Option<&AuthAccount>,
    on_log: FL,
    on_exit: FE,
) -> Result<Child, String>
where
    FL: Fn(String) + Send + Sync + 'static,
    FE: Fn(i32) + Send + 'static,
{
    let plan = prepare_launch(cfg, account, false)?;
    let ansi_bytes = win32_util::encode_ansi_bytes(&plan.args_file_content);
    config_tune::atomic_write_bytes(&plan.args_file_path, &ansi_bytes).map_err(|e| e.to_string())?;

    on_log(format!(
        "[Launch] Starting {} as {} ({} MB RAM)",
        plan.version_id, plan.username, plan.ram_mb
    ));
    on_log(format!("[Launch] Java: {}", plan.java_exe.display()));
    if !plan.horizon_agent_jar.is_empty() {
        on_log(format!(
            "[Launch] Horizon Rust FFM Agent (8 kernels): {}",
            plan.horizon_agent_jar
        ));
    }

    let vk_det = vulkan_probe::probe_vulkan_details();
    let vk_cache_dir = LauncherConfig::data_dir().join("cache").join("vulkan_pipeline");
    let _ = config_tune::ensure_vulkan_cache_dir(&vk_cache_dir);
    on_log(format!(
        "[Launch] Vulkan: {} | Cache={}",
        if vk_det.available != 0 {
            format!(
                "{} [{}, API {}.{}.{}, {} MB, {} exts, RenderPearl1.2={}]",
                vk_det.name_str(),
                vk_det.driver_str(),
                vk_det.api_major,
                vk_det.api_minor,
                vk_det.api_patch,
                vk_det.vram_mb,
                vk_det.extension_count,
                vk_det.renderpearl_ready != 0
            )
        } else {
            "unavailable".to_string()
        },
        vk_cache_dir.display()
    ));
    on_log(format!(
        "[Launch] Classpath entries: {} (missing: {})",
        plan.classpath_count, plan.missing_library_count
    ));
    on_log(format!("[Launch] Args file: {}", plan.args_file_path.display()));

    let mut cmd = Command::new(&plan.java_exe);
    cmd.arg(format!("@{}", plan.args_file_path.display()))
        .arg("--accessToken")
        .arg(&plan.access_token)
        .current_dir(&plan.instance_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .env("__GL_SHADER_DISK_CACHE", "1")
        .env("__GL_SHADER_DISK_CACHE_SKIP_CLEANUP", "1")
        .env("__GL_SHADER_DISK_CACHE_PATH", &vk_cache_dir)
        .env("VK_PIPELINE_CACHE_DIR", &vk_cache_dir)
        .env("MESA_SHADER_CACHE_DIR", &vk_cache_dir);

    let mut child = cmd.spawn().map_err(|e| format!("Failed to start Java: {}", e))?;
    let pid = child.id();
    on_log(format!("[Launch] Game PID = {}", pid));

    let log_arc = std::sync::Arc::new(on_log);
    if let Some(stdout) = child.stdout.take() {
        let log_c = log_arc.clone();
        std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines().flatten() {
                if !line.is_empty() {
                    log_c(line);
                }
            }
        });
    }
    if let Some(stderr) = child.stderr.take() {
        let log_c = log_arc.clone();
        std::thread::spawn(move || {
            let reader = BufReader::new(stderr);
            for line in reader.lines().flatten() {
                if !line.is_empty() {
                    log_c(format!("[ERR] {}", line));
                }
            }
        });
    }
    // Waiter thread using a separate OS wait handle on pid so caller keeps Child for kill() if needed
    std::thread::spawn(move || {
        win32_util::wait_for_pid_exit(pid, u32::MAX);
        on_exit(0);
    });

    Ok(child)
}

pub fn build_launch_dry_run_report(cfg: &LauncherConfig) -> String {
    let plan = match prepare_launch(cfg, None, true) {
        Ok(p) => p,
        Err(e) => return format!("FAIL LaunchDryRun: {}", e),
    };

    let java_exists = plan.java_exe.exists();
    let has_enable_native = plan.args_file_content.contains("--enable-native-access=ALL-UNNAMED");
    let has_add_exports = plan.args_file_content.contains("--add-exports")
        && plan.args_file_content.contains("java.base/jdk.internal.misc=ALL-UNNAMED");
    let has_all_four_natives = plan.native_java_dir.is_dir()
        && plan.native_jna_dir.is_dir()
        && plan.native_lwjgl_dir.is_dir()
        && plan.native_netty_dir.is_dir()
        && plan.args_file_content.contains("-Djava.library.path=")
        && plan.args_file_content.contains("-Djna.tmpdir=")
        && plan.args_file_content.contains("-Dorg.lwjgl.system.SharedLibraryExtractPath=")
        && plan.args_file_content.contains("-Dio.netty.native.workdir=");
    let args_path_ascii = plan.args_file_path.to_string_lossy().is_ascii();
    let uses_forward_slashes_only = !plan.args_file_content.contains('\\');
    let no_token_in_args = !plan.args_file_content.contains("--accessToken");
    let x64_arch_allowed = !is_disallowed_windows_native_arch("org.lwjgl:lwjgl:3.4.3:natives-windows-x86_64")
        && is_disallowed_windows_native_arch("org.lwjgl:lwjgl:3.4.3:natives-windows-x86")
        && is_disallowed_windows_native_arch("org.lwjgl:lwjgl:3.4.3:natives-windows-arm64");
    let expected_game_dir = quote_arg(&to_slash(&plan.instance_dir));
    let has_abs_game_dir = plan.instance_dir.is_absolute()
        && (plan.args_file_content.contains(&format!("--gameDir\r\n{}", expected_game_dir))
            || plan.args_file_content.contains(&format!("--gameDir\n{}", expected_game_dir)));
    let has_horizon_agent = !plan.horizon_agent_jar.is_empty()
        && Path::new(&plan.horizon_agent_jar).exists()
        && plan.args_file_content.contains("-javaagent:");

    let ok = java_exists
        && plan.version_id == "26.3-0.20.1"
        && plan.classpath_library_count >= 70
        && plan.missing_library_count == 0
        && plan.arm64_or_x86_included == 0
        && has_all_four_natives
        && has_enable_native
        && has_add_exports
        && args_path_ascii
        && uses_forward_slashes_only
        && no_token_in_args
        && x64_arch_allowed
        && has_abs_game_dir
        && has_horizon_agent;

    format!(
        "{} LaunchDryRun\n  versionId={}\n  mainClass={}\n  javaExe={} exists={}\n  jsonLibrariesTotal={} windowsX64Libs={} classpathTotal={} missingLibs={} arm64OrX86Skipped={} arm64OrX86Included={}\n  nativesSubdirs=java,jna,lwjgl,netty allExistAndPassed={}\n  jvmJava25Args: enableNativeAccess={} addExports={} horizonRustAgent={}\n  log4jConfig={}\n  argsFilePath={} ascii={} noSecretToken={}\n  argsForwardSlashesOnly={} absGameDir={} x64ArchFilter={}",
        if ok { "PASS" } else { "FAIL" },
        plan.version_id,
        plan.main_class,
        plan.java_exe.display(),
        java_exists,
        plan.total_json_libraries,
        plan.classpath_library_count,
        plan.classpath_count,
        plan.missing_library_count,
        plan.arm64_or_x86_skipped,
        plan.arm64_or_x86_included,
        has_all_four_natives,
        has_enable_native,
        has_add_exports,
        has_horizon_agent,
        if plan.log4j_config_path.is_empty() { "<none>" } else { &plan.log4j_config_path },
        plan.args_file_path.display(),
        args_path_ascii,
        no_token_in_args,
        uses_forward_slashes_only,
        has_abs_game_dir,
        x64_arch_allowed
    )
}

pub fn prepare_launch(
    cfg: &LauncherConfig,
    account: Option<&AuthAccount>,
    dry_run: bool,
) -> Result<LaunchPlan, String> {
    let mut java_str = if cfg.java_path.trim().is_empty() {
        detect_java25()
    } else {
        cfg.java_path.trim().to_string()
    };
    if !Path::new(&java_str).exists() {
        let redet = detect_java25();
        if Path::new(&redet).exists() {
            java_str = redet;
        }
    }
    if !dry_run && !Path::new(&java_str).exists() {
        if let Some(p) = find_on_path(&java_str) {
            java_str = p.to_string_lossy().into_owned();
        } else {
            return Err(if lang::is_ru() {
                format!(
                    "Java 25 не найдена ({}). Установите Java 25 (Zulu/Temurin) или укажите путь в Настройках.",
                    java_str
                )
            } else {
                format!(
                    "Java 25 not found ({}). Install Java 25 (Zulu/Temurin) or set the path in Settings.",
                    java_str
                )
            });
        }
    }

    let inst = pack::instance_dir();
    if !dry_run && !inst.join("mods").is_dir() {
        return Err(lang::t(
            "Сначала нажмите «Установить / Обновить сборку».",
            "Click 'Install / Update Pack' first.",
        )
        .into());
    }

    let (meta_dir, ver_dir, ver_id) = resolve_version_folder()?;
    let libs_root = meta_dir.join("libraries");
    let natives_dir = meta_dir.join("natives").join(&ver_id);
    let assets_dir = meta_dir.join("assets");
    let ver_json_path = ver_dir.join(format!("{}.json", ver_id));
    let ver_txt = fs::read_to_string(&ver_json_path).map_err(|e| e.to_string())?;
    let ver_obj: Value = serde_json::from_str(&ver_txt)
        .map_err(|e| format!("Failed to parse version metadata JSON: {}", e))?;

    let main_class = ver_obj
        .get("mainClass")
        .and_then(|x| x.as_str())
        .unwrap_or("net.fabricmc.loader.impl.launch.knot.KnotClient")
        .to_string();
    let asset_index = ver_obj
        .get("assetIndex")
        .and_then(|ai| ai.get("id"))
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("26.3")
        .to_string();

    let native_java = natives_dir.join("java");
    let native_jna = natives_dir.join("jna");
    let native_lwjgl = natives_dir.join("lwjgl");
    let native_netty = natives_dir.join("netty");
    let _ = fs::create_dir_all(&native_java);
    let _ = fs::create_dir_all(&native_jna);
    let _ = fs::create_dir_all(&native_lwjgl);
    let _ = fs::create_dir_all(&native_netty);

    let mut cp: Vec<String> = Vec::new();
    let mut cp_seen: HashSet<String> = HashSet::new();
    let mut missing_names: Vec<String> = Vec::new();
    let mut total_json_libs = 0usize;
    let mut missing_libs = 0usize;
    let mut arm_skipped = 0usize;
    let mut arm_included = 0usize;

    if let Some(libs) = ver_obj.get("libraries").and_then(|x| x.as_array()) {
        total_json_libs = libs.len();
        for lib in libs {
            if lib.get("include_in_classpath").and_then(|x| x.as_bool()) == Some(false) {
                continue;
            }
            if !is_rule_allowed_windows_x64(lib) {
                continue;
            }
            let name = lib.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let rel = match resolve_library_relative_path(lib, name) {
                Some(r) if !r.is_empty() => r,
                _ => continue,
            };
            if is_disallowed_windows_native_arch(name) || is_disallowed_windows_native_arch(&rel) {
                arm_skipped += 1;
                continue;
            }
            let full = libs_root.join(rel.replace('/', "\\"));
            if full.exists() {
                let k = full.to_string_lossy().to_ascii_lowercase();
                if cp_seen.insert(k) {
                    if is_disallowed_windows_native_arch(&full.to_string_lossy()) {
                        arm_included += 1;
                    }
                    cp.push(to_slash(&ensure_ansi_safe_path(&full)));
                }
            } else {
                missing_libs += 1;
                if missing_names.len() < 5 {
                    missing_names.push(if !name.is_empty() { name.to_string() } else { rel });
                }
            }
        }
    }

    if !dry_run && missing_libs > 0 {
        let sample = missing_names.join(", ");
        return Err(if lang::is_ru() {
            format!(
                "Отсутствуют библиотеки Minecraft ({}): {}. Нажмите «Установить / Обновить» в Настройках.",
                missing_libs, sample
            )
        } else {
            format!(
                "Missing Minecraft libraries ({}): {}. Click 'Install / Update' in Settings.",
                missing_libs, sample
            )
        });
    }

    let cp_lib_count = cp.len();
    let client_jar = ver_dir.join(format!("{}.jar", ver_id));
    if client_jar.exists() && cp_seen.insert(client_jar.to_string_lossy().to_ascii_lowercase()) {
        cp.push(to_slash(&ensure_ansi_safe_path(&client_jar)));
    }

    let ram_mb = cfg.ram_mb.max(2048);
    let local_mode = cfg.local_mode;
    let local_user = if cfg.local_username.trim().is_empty() {
        "PPLPlayer"
    } else {
        cfg.local_username.trim()
    };
    let username = if local_mode {
        local_user.to_string()
    } else {
        account
            .filter(|a| !a.username.is_empty())
            .map(|a| a.username.clone())
            .unwrap_or_else(|| "Player".into())
    };
    let off_uuid = String::from_utf8_lossy(&uuid_util::offline_uuid_v3(local_user)).into_owned();
    let uuid = if local_mode {
        off_uuid
    } else {
        account
            .filter(|a| !a.uuid.is_empty())
            .map(|a| a.uuid.clone())
            .unwrap_or(off_uuid)
    };
    let token = if local_mode {
        "0".to_string()
    } else {
        account
            .filter(|a| !a.access_token.is_empty())
            .map(|a| a.access_token.clone())
            .unwrap_or_else(|| "0".into())
    };
    let user_type = if local_mode { "legacy" } else { "msa" };

    let log4j_name = ver_obj
        .get("logging")
        .and_then(|l| l.get("client"))
        .and_then(|c| c.get("file"))
        .and_then(|f| f.get("id"))
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("client-1.21.2.xml");
    let log4j_cand = meta_dir.join("log_configs").join(log4j_name);
    let log4j_path = if log4j_cand.exists() {
        log4j_cand
    } else {
        let fb = meta_dir.join("log_configs").join("client-1.21.2.xml");
        if fb.exists() { fb } else { PathBuf::new() }
    };

    let safe_inst = ensure_ansi_safe_path(&inst);
    let safe_assets = ensure_ansi_safe_path(&assets_dir);
    let safe_n_java = ensure_ansi_safe_path(&native_java);
    let safe_n_jna = ensure_ansi_safe_path(&native_jna);
    let safe_n_lwjgl = ensure_ansi_safe_path(&native_lwjgl);
    let safe_n_netty = ensure_ansi_safe_path(&native_netty);

    let hw = sysinfo::probe_hardware();
    let workers = resolve_worker_threads(cfg, hw);
    let conc_gc = (workers / 2).clamp(1, 4);
    let backend = normalize_graphics_backend(&cfg.graphics_backend);
    if !dry_run {
        apply_graphics_and_multithread_configs(&inst, &backend, workers);
    }

    let mut args: Vec<String> = Vec::new();
    args.push(format!("-Xmx{}M", ram_mb));
    args.push("-Xms1024M".into());
    args.push("-XX:+UseG1GC".into());
    args.push("-XX:+UnlockExperimentalVMOptions".into());
    args.push("-XX:G1NewSizePercent=20".into());
    args.push("-XX:G1ReservePercent=20".into());
    args.push("-XX:MaxGCPauseMillis=25".into());
    args.push("-XX:G1HeapRegionSize=32M".into());
    args.push(format!("-XX:ParallelGCThreads={}", workers));
    args.push(format!("-XX:ConcGCThreads={}", conc_gc));
    args.push(format!("-Djava.util.concurrent.ForkJoinPool.common.parallelism={}", workers));
    args.push("-XX:HeapDumpPath=MojangTricksIntelDriversForPerformance_javaw.exe_minecraft.exe.heapdump".into());
    args.push("-XX:StackShadowPages=32".into());
    args.push("--enable-native-access=ALL-UNNAMED".into());

    let mut horizon_agent_jar = String::new();
    if let (Some(agent_jar), Some(dll_path)) = (
        bootstrap::extract_horizon_agent_jar(),
        bootstrap::extract_native_dll_for_java(),
    ) {
        let safe_agent = ensure_ansi_safe_path(&agent_jar);
        let safe_dll = ensure_ansi_safe_path(&dll_path);
        let sa_str = safe_agent.to_string_lossy().into_owned();
        let sd_str = safe_dll.to_string_lossy().into_owned();
        if !sa_str.contains('=')
            && win32_util::can_represent_in_ansi(&sa_str)
            && win32_util::can_represent_in_ansi(&sd_str)
        {
            horizon_agent_jar = sa_str;
            args.push(quote_arg(&format!(
                "-javaagent:{}={}",
                to_slash(&safe_agent),
                to_slash(&safe_dll)
            )));
        }
    }

    args.push("--add-exports".into());
    args.push("java.base/jdk.internal.misc=ALL-UNNAMED".into());
    args.push("-XX:+UnlockDiagnosticVMOptions".into());
    args.push("-XX:-UseBASE64Intrinsics".into());
    args.push(quote_arg("-DFabricMcEmu= net.minecraft.client.main.Main "));
    args.push(quote_arg(&format!("-Djava.library.path={}", to_slash(&safe_n_java))));
    args.push(quote_arg(&format!("-Djna.tmpdir={}", to_slash(&safe_n_jna))));
    args.push(quote_arg(&format!(
        "-Dorg.lwjgl.system.SharedLibraryExtractPath={}",
        to_slash(&safe_n_lwjgl)
    )));
    args.push(quote_arg(&format!(
        "-Dio.netty.native.workdir={}",
        to_slash(&safe_n_netty)
    )));
    if !log4j_path.as_os_str().is_empty() {
        let uri = format_file_uri(&log4j_path);
        args.push(quote_arg(&format!("-Dlog4j.configurationFile={}", uri)));
    }
    args.push("-Dstdout.encoding=UTF-8".into());
    args.push("-Dstderr.encoding=UTF-8".into());
    args.push("-Dminecraft.launcher.brand=PPL-Launcher".into());
    args.push(format!("-Dminecraft.launcher.version={}", crate::updater::APP_VERSION));
    args.push("-cp".into());
    args.push(quote_arg(&cp.join(";")));
    args.push(main_class.clone());

    args.push("--username".into());
    args.push(quote_arg(&username));
    args.push("--version".into());
    args.push(quote_arg(&ver_id));
    args.push("--gameDir".into());
    args.push(quote_arg(&to_slash(&safe_inst)));
    args.push("--assetsDir".into());
    args.push(quote_arg(&to_slash(&safe_assets)));
    args.push("--assetIndex".into());
    args.push(quote_arg(&asset_index));
    args.push("--uuid".into());
    args.push(quote_arg(&uuid));
    args.push("--userType".into());
    args.push(user_type.into());
    args.push("--versionType".into());
    args.push("release".into());

    let vk_probe = vulkan_probe::probe_vulkan_details();
    if backend == "vulkan" && vk_probe.renderpearl_ready != 0 {
        args.push("--graphicsBackend".into());
        args.push("VULKAN".into());
    } else if backend == "opengl" {
        args.push("--graphicsBackend".into());
        args.push("OPENGL".into());
    }

    if cfg.auto_join_pepeland && !local_mode {
        args.push("--quickPlayMultiplayer".into());
        args.push(quote_arg(pepeland::SERVER_HOST));
    }

    let content = args.join("\r\n") + "\r\n";

    Ok(LaunchPlan {
        java_exe: PathBuf::from(java_str),
        instance_dir: safe_inst,
        version_id: ver_id,
        main_class,
        username,
        access_token: token,
        ram_mb,
        total_json_libraries: total_json_libs,
        classpath_library_count: cp_lib_count,
        classpath_count: cp.len(),
        missing_library_count: missing_libs,
        arm64_or_x86_skipped: arm_skipped,
        arm64_or_x86_included: arm_included,
        native_java_dir: native_java,
        native_jna_dir: native_jna,
        native_lwjgl_dir: native_lwjgl,
        native_netty_dir: native_netty,
        log4j_config_path: log4j_path.to_string_lossy().into_owned(),
        horizon_agent_jar,
        args_file_path: args_file_path(),
        args_file_content: content,
    })
}

fn apply_graphics_and_multithread_configs(instance_dir: &Path, backend: &str, workers: i32) {
    let options_path = instance_dir.join("options.txt");
    let patches = format!("preferredGraphicsBackend:\"{}\"\nsyncChunkWrites:false\n", backend);
    let _ = uuid_util::patch_mc_options_file(&options_path, &patches);

    let cfg_dir = instance_dir.join("config");
    let _ = fs::create_dir_all(&cfg_dir);

    let sodium_path = cfg_dir.join("sodium-options.json");
    if let Ok(txt) = fs::read_to_string(&sodium_path) {
        if let Ok(mut root) = serde_json::from_str::<Value>(&txt) {
            if let Some(perf) = root.get_mut("performance").and_then(|x| x.as_object_mut()) {
                perf.insert("chunk_builder_threads".into(), Value::from(workers.clamp(1, 8)));
                perf.insert("chunk_build_defer_mode".into(), Value::from("ALWAYS"));
                perf.insert("use_entity_culling".into(), Value::from(true));
                perf.insert("use_block_face_culling".into(), Value::from(true));
                perf.insert("use_fog_occlusion".into(), Value::from(true));
                perf.insert("animate_only_visible_textures".into(), Value::from(true));
                if let Ok(s) = serde_json::to_string_pretty(&root) {
                    let _ = config_tune::atomic_write_bytes(&sodium_path, s.as_bytes());
                }
            }
        }
    }

    let if_path = cfg_dir.join("immediatelyfast.json");
    if let Ok(txt) = fs::read_to_string(&if_path) {
        if let Ok(mut root) = serde_json::from_str::<Value>(&txt) {
            if let Some(obj) = root.as_object_mut() {
                obj.insert("enhanced_batching".into(), Value::from(true));
                obj.insert("font_atlas_resizing".into(), Value::from(true));
                obj.insert("map_atlas_generation".into(), Value::from(true));
                obj.insert("avoid_redundant_framebuffer_switching".into(), Value::from(true));
                obj.insert("batch_animated_item_updates".into(), Value::from(true));
                obj.insert("fast_gui_layer_lookup".into(), Value::from(true));
                if let Ok(s) = serde_json::to_string_pretty(&root) {
                    let _ = config_tune::atomic_write_bytes(&if_path, s.as_bytes());
                }
            }
        }
    }
}

fn resolve_version_folder() -> Result<(PathBuf, PathBuf, String), String> {
    let preferred_id = pack::find_mrpack_path()
        .map(|p| pack::read_pack_fabric_version_id(&p))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "26.3-0.20.1".to_string());

    let roots = [modrinth_meta_dir(), runtime::launcher_meta_dir()];
    for root in &roots {
        if runtime::is_meta_complete_for_version(root, &preferred_id) {
            let vd = root.join("versions").join(&preferred_id);
            return Ok((root.clone(), vd, preferred_id));
        }
    }
    for root in &roots {
        let vd = root.join("versions").join(&preferred_id);
        if vd.join(format!("{}.json", preferred_id)).exists()
            && vd.join(format!("{}.jar", preferred_id)).exists()
        {
            return Ok((root.clone(), vd, preferred_id));
        }
    }
    for root in &roots {
        let vr = root.join("versions");
        if let Ok(rd) = fs::read_dir(&vr) {
            let mut cands: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_dir()
                        && p.file_name()
                            .and_then(|x| x.to_str())
                            .map(|n| {
                                n.starts_with("26.3-")
                                    && p.join(format!("{}.json", n)).exists()
                                    && p.join(format!("{}.jar", n)).exists()
                            })
                            .unwrap_or(false)
                })
                .collect();
            cands.sort();
            if let Some(best) = cands.pop() {
                let vid = best
                    .file_name()
                    .and_then(|x| x.to_str())
                    .unwrap_or(&preferred_id)
                    .to_string();
                return Ok((root.clone(), best, vid));
            }
        }
    }
    Err(lang::t(
        "Файлы Minecraft 26.3 Fabric не установлены. Нажмите «Установить / Обновить» или «Играть» при подключённом интернете.",
        "Minecraft 26.3 Fabric runtime is not installed yet. Click 'Install / Update' or 'Play' while online.",
    )
    .into())
}

pub fn is_rule_allowed_windows_x64(lib: &Value) -> bool {
    let rules = match lib.get("rules").and_then(|x| x.as_array()) {
        Some(a) if !a.is_empty() => a,
        _ => return true,
    };
    let mut allowed = false;
    for r in rules {
        let action = r.get("action").and_then(|x| x.as_str()).unwrap_or("allow");
        let mut matches = true;
        if let Some(os) = r.get("os") {
            if let Some(name) = os.get("name").and_then(|x| x.as_str()) {
                if !name.is_empty() {
                    let is_win = name.eq_ignore_ascii_case("windows")
                        || name.eq_ignore_ascii_case("windows-x86_64")
                        || name.eq_ignore_ascii_case("windows-x64");
                    if !is_win {
                        matches = false;
                    }
                }
            }
            if let Some(arch) = os.get("arch").and_then(|x| x.as_str()) {
                if !arch.is_empty() {
                    let is_x64 = arch.eq_ignore_ascii_case("x64")
                        || arch.eq_ignore_ascii_case("amd64")
                        || arch.eq_ignore_ascii_case("x86_64");
                    if !is_x64 {
                        matches = false;
                    }
                }
            }
        }
        if matches {
            allowed = action.eq_ignore_ascii_case("allow");
        }
    }
    allowed
}

pub fn is_disallowed_windows_native_arch(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    let lower = s.to_ascii_lowercase();
    if lower.contains("natives-windows-arm64") || lower.contains("natives-windows-32") {
        return true;
    }
    let needle = "natives-windows-x86";
    let mut start = 0usize;
    while let Some(pos) = lower[start..].find(needle) {
        let after = start + pos + needle.len();
        let rest = &lower[after..];
        let is_64 = rest.starts_with("_64") || rest.starts_with("-64") || rest.starts_with("64");
        if !is_64 {
            return true;
        }
        start = after;
    }
    false
}

pub fn resolve_library_relative_path(lib: &Value, name: &str) -> Option<String> {
    if let Some(p) = lib
        .get("downloads")
        .and_then(|d| d.get("artifact"))
        .and_then(|a| a.get("path"))
        .and_then(|x| x.as_str())
    {
        if !p.is_empty() {
            return Some(p.to_string());
        }
    }
    maven_to_relative_slash_path(name)
}

pub fn maven_to_relative_slash_path(coord: &str) -> Option<String> {
    if coord.is_empty() {
        return None;
    }
    let (base, ext) = match coord.split_once('@') {
        Some((b, e)) if !e.is_empty() => (b, e),
        Some((b, _)) => (b, "jar"),
        None => (coord, "jar"),
    };
    let parts: Vec<&str> = base.split(':').collect();
    if parts.len() < 3 {
        return None;
    }
    let group = parts[0].replace('.', "/");
    let art = parts[1];
    let ver = parts[2];
    let classifier = if parts.len() >= 4 && !parts[3].is_empty() {
        format!("-{}", parts[3])
    } else {
        String::new()
    };
    Some(format!("{}/{}/{}/{}-{}{}.{}", group, art, ver, art, ver, classifier, ext))
}

fn ensure_ansi_safe_path(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if win32_util::can_represent_in_ansi(&s) {
        return path.to_path_buf();
    }
    if let Some(short) = win32_util::get_short_path_name(path) {
        if win32_util::can_represent_in_ansi(&short.to_string_lossy()) {
            return short;
        }
    }
    path.to_path_buf()
}

fn to_slash(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn format_file_uri(path: &Path) -> String {
    let safe = ensure_ansi_safe_path(path);
    let slash = to_slash(&safe).replace(' ', "%20");
    format!("file:///{}", slash)
}

fn quote_arg(val: &str) -> String {
    let clean = val.replace(['\r', '\n'], "");
    let escaped = clean.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{}\"", escaped)
}

fn find_on_path(exe_name: &str) -> Option<PathBuf> {
    let path_env = std::env::var("PATH").ok()?;
    for part in path_env.split(';') {
        let dir = part.trim().trim_matches('"');
        if dir.is_empty() {
            continue;
        }
        let cand = PathBuf::from(dir).join(exe_name);
        if cand.exists() {
            return Some(cand);
        }
    }
    None
}
