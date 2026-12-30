//! `settings.json` persistence — 100% PascalCase JSON compatible with existing C# user configs.

use crate::bootstrap;
use crate::config_tune;
use crate::launcher;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

pub const DEFAULT_MICROSOFT_CLIENT_ID: &str = "c36a9fb6-4f2a-41ff-90bd-ae7cc92031eb";

fn default_lang() -> String { "ru".into() }
fn default_ram() -> i32 { 4096 }
fn default_true() -> bool { true }
fn default_local_user() -> String { "PPLPlayer".into() }
fn default_ms_client_id() -> String { DEFAULT_MICROSOFT_CLIENT_ID.into() }
fn default_graphics_backend() -> String { "vulkan".into() }
fn default_update_channel() -> String { "stable".into() }
fn default_update_provider() -> String { "github".into() }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct LauncherConfig {
    #[serde(default = "default_lang")]
    pub lang: String,
    #[serde(default = "default_ram")]
    pub ram_mb: i32,
    #[serde(default)]
    pub java_path: String,
    #[serde(default = "default_true")]
    pub auto_join_pepeland: bool,
    #[serde(default)]
    pub local_mode: bool,
    #[serde(default = "default_local_user")]
    pub local_username: String,
    #[serde(default)]
    pub last_account_name: String,
    #[serde(default)]
    pub last_account_uuid: String,
    #[serde(default = "default_ms_client_id")]
    pub microsoft_client_id: String,
    #[serde(default)]
    pub installed_version: String,
    #[serde(default = "default_graphics_backend")]
    pub graphics_backend: String,
    #[serde(default)]
    pub worker_threads: i32,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default = "default_true")]
    pub enable_discord_rpc: bool,
    #[serde(default)]
    pub optimization_profile: String,
    #[serde(default)]
    pub skipped_update_version: String,
    #[serde(default = "default_update_channel")]
    pub update_channel: String,
    #[serde(default = "default_update_provider")]
    pub update_provider: String,
    #[serde(default)]
    pub update_manifest_url: String,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            lang: default_lang(),
            ram_mb: default_ram(),
            java_path: String::new(),
            auto_join_pepeland: true,
            local_mode: false,
            local_username: default_local_user(),
            last_account_name: String::new(),
            last_account_uuid: String::new(),
            microsoft_client_id: default_ms_client_id(),
            installed_version: String::new(),
            graphics_backend: default_graphics_backend(),
            worker_threads: 0,
            auto_check_updates: true,
            enable_discord_rpc: true,
            optimization_profile: String::new(),
            skipped_update_version: String::new(),
            update_channel: default_update_channel(),
            update_provider: default_update_provider(),
            update_manifest_url: String::new(),
        }
    }
}

impl LauncherConfig {
    pub fn data_dir() -> PathBuf {
        bootstrap::data_dir()
    }

    pub fn config_path() -> PathBuf {
        Self::data_dir().join("settings.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if path.exists() {
            if let Ok(text) = fs::read_to_string(&path) {
                if let Ok(mut cfg) = serde_json::from_str::<LauncherConfig>(&text) {
                    let mut migrated = false;
                    if cfg.ram_mb < 2048 { cfg.ram_mb = 2048; migrated = true; }
                    if cfg.ram_mb > 12288 { cfg.ram_mb = 12288; migrated = true; }
                    if cfg.lang.trim().is_empty() { cfg.lang = "ru".into(); migrated = true; }
                    if cfg.local_username.trim().is_empty() { cfg.local_username = "PPLPlayer".into(); migrated = true; }
                    let cid = cfg.microsoft_client_id.trim();
                    if cid.is_empty() || cid == "00000000402b5328" {
                        cfg.microsoft_client_id = DEFAULT_MICROSOFT_CLIENT_ID.into();
                        migrated = true;
                    }
                    let gb = cfg.graphics_backend.trim().to_ascii_lowercase();
                    if gb != "vulkan" && gb != "opengl" && gb != "default" {
                        cfg.graphics_backend = "vulkan".into();
                        migrated = true;
                    } else if cfg.graphics_backend != gb {
                        cfg.graphics_backend = gb;
                        migrated = true;
                    }
                    if cfg.worker_threads < 0 || cfg.worker_threads > 16 {
                        cfg.worker_threads = 0;
                        migrated = true;
                    }
                    let ch = cfg.update_channel.trim().to_ascii_lowercase();
                    if ch != "stable" && ch != "beta" {
                        cfg.update_channel = "stable".into();
                        migrated = true;
                    } else if cfg.update_channel != ch {
                        cfg.update_channel = ch;
                        migrated = true;
                    }
                    let prov = cfg.update_provider.trim().to_ascii_lowercase();
                    if prov != "github" && prov != "custom" {
                        cfg.update_provider = "github".into();
                        migrated = true;
                    } else if cfg.update_provider != prov {
                        cfg.update_provider = prov;
                        migrated = true;
                    }
                    let opt = cfg.optimization_profile.trim().to_ascii_lowercase();
                    if !matches!(opt.as_str(), "" | "auto" | "fps" | "balanced" | "ultra") {
                        cfg.optimization_profile.clear();
                        migrated = true;
                    } else if cfg.optimization_profile != opt {
                        cfg.optimization_profile = opt;
                        migrated = true;
                    }
                    if cfg.java_path.trim().is_empty() || !std::path::Path::new(&cfg.java_path).exists() {
                        let detected = launcher::detect_java25();
                        if !detected.is_empty() && detected != cfg.java_path {
                            cfg.java_path = detected;
                            migrated = true;
                        }
                    }
                    if migrated {
                        cfg.save();
                    }
                    return cfg;
                }
            }
        }

        let mut def = LauncherConfig::default();
        def.java_path = launcher::detect_java25();
        def.save();
        def
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = config_tune::atomic_write_bytes(&Self::config_path(), json.as_bytes());
        }
    }
}
