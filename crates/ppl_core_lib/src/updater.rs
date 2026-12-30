//! Modular Auto-Updater (GitHub Releases + Custom PepeLand Server UpdateManifest),
//! strict SemVer 2.0.0 comparator, ETag cache, HTTPS streaming downloads,
//! Rust SHA-256 + PE64 verification, split `.mrpack` SHA-256 cache,
//! and atomic Windows self-replacement with automatic `.bak` rollback.

use crate::bootstrap;
use crate::config::LauncherConfig;
use crate::config_tune;
use crate::lang;
use crate::pack;
use crate::win32_util;
use crate::winhttp;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const APP_VERSION: &str = "1.3.5";
pub const GITHUB_OWNER: &str = "aleksandrilyin17-svg";
pub const GITHUB_REPO: &str = "PPL-Launcher";
pub const AUTO_CHECK_INTERVAL_SECS: i64 = 1800;
pub const MAX_LAUNCHER_BYTES: u64 = 250 * 1024 * 1024;
pub const MAX_MODPACK_BYTES: u64 = 512 * 1024 * 1024;

// ============================================================================
// SemVer 2.0.0
// ============================================================================

#[derive(Debug, Clone, Eq)]
pub struct SemVer {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
    pub revision: u32,
    pub pre_release: String,
    pub build_metadata: String,
}

impl SemVer {
    pub fn normalize_tag(raw: &str) -> String {
        let mut s = raw.trim();
        while let Some(rest) = s.strip_prefix('v').or_else(|| s.strip_prefix('V')) {
            s = rest.trim();
        }
        s.to_string()
    }

    pub fn parse(raw: &str) -> Option<Self> {
        let norm = Self::normalize_tag(raw);
        if norm.is_empty() {
            return None;
        }
        let (before_build, build) = match norm.split_once('+') {
            Some((a, b)) => (a.trim(), b.trim().to_string()),
            None => (norm.as_str(), String::new()),
        };
        let (ver_part, pre) = match before_build.split_once('-') {
            Some((a, b)) => {
                let p = b.trim();
                if p.is_empty() {
                    return None;
                }
                (a.trim(), p.to_string())
            }
            None => (before_build, String::new()),
        };
        let nums: Vec<&str> = ver_part.split('.').collect();
        if !(2..=4).contains(&nums.len()) {
            return None;
        }
        let parse_u32 = |s: &str| -> Option<u32> {
            if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            s.parse::<u32>().ok()
        };
        let major = parse_u32(nums[0])?;
        let minor = parse_u32(nums[1])?;
        let patch = if nums.len() >= 3 { parse_u32(nums[2])? } else { 0 };
        let revision = if nums.len() >= 4 { parse_u32(nums[3])? } else { 0 };
        Some(Self {
            major,
            minor,
            patch,
            revision,
            pre_release: pre,
            build_metadata: build,
        })
    }

    pub fn is_newer(candidate: &str, current: &str) -> bool {
        match (Self::parse(candidate), Self::parse(current)) {
            (Some(c), Some(cur)) => c > cur,
            _ => false,
        }
    }
}

impl std::fmt::Display for SemVer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if self.revision > 0 {
            write!(f, ".{}", self.revision)?;
        }
        if !self.pre_release.is_empty() {
            write!(f, "-{}", self.pre_release)?;
        }
        Ok(())
    }
}

impl PartialEq for SemVer {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        self.major
            .cmp(&other.major)
            .then_with(|| self.minor.cmp(&other.minor))
            .then_with(|| self.patch.cmp(&other.patch))
            .then_with(|| self.revision.cmp(&other.revision))
            .then_with(|| {
                let a: Vec<&str> = self.pre_release.split('.').filter(|s| !s.is_empty()).collect();
                let b: Vec<&str> = other.pre_release.split('.').filter(|s| !s.is_empty()).collect();
                match (a.is_empty(), b.is_empty()) {
                    (true, true) => Ordering::Equal,
                    (true, false) => Ordering::Greater,
                    (false, true) => Ordering::Less,
                    (false, false) => {
                        for (pa, pb) in a.iter().zip(b.iter()) {
                            let na = pa.parse::<u32>().ok();
                            let nb = pb.parse::<u32>().ok();
                            let ord = match (na, nb) {
                                (Some(x), Some(y)) => x.cmp(&y),
                                (Some(_), None) => Ordering::Less,
                                (None, Some(_)) => Ordering::Greater,
                                (None, None) => pa.cmp(pb),
                            };
                            if ord != Ordering::Equal {
                                return ord;
                            }
                        }
                        a.len().cmp(&b.len())
                    }
                }
            })
    }
}

// ============================================================================
// UpdateManifest & Artifacts
// ============================================================================

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateArtifact {
    pub name: String,
    pub download_url: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub is_thin_binary: bool,
    pub pack_version: String,
}

impl UpdateArtifact {
    pub fn to_json(&self) -> Value {
        json!({
            "name": self.name,
            "url": self.download_url,
            "size": self.size_bytes,
            "sha256": self.sha256,
            "thin": self.is_thin_binary,
            "packVersion": self.pack_version
        })
    }

    pub fn from_json(v: &Value) -> Option<Self> {
        let obj = v.as_object()?;
        let url = obj
            .get("url")
            .or_else(|| obj.get("downloadUrl"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if url.is_empty() {
            return None;
        }
        Some(Self {
            name: obj.get("name").and_then(|x| x.as_str()).unwrap_or("").trim().to_string(),
            download_url: url,
            size_bytes: obj
                .get("size")
                .or_else(|| obj.get("sizeBytes"))
                .and_then(|x| x.as_u64())
                .unwrap_or(0),
            sha256: normalize_sha256(obj.get("sha256").and_then(|x| x.as_str()).unwrap_or("")),
            is_thin_binary: obj
                .get("thin")
                .or_else(|| obj.get("isThinBinary"))
                .and_then(|x| x.as_bool())
                .unwrap_or(false),
            pack_version: obj.get("packVersion").and_then(|x| x.as_str()).unwrap_or("").trim().to_string(),
        })
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateManifest {
    pub schema_version: i32,
    pub provider_id: String,
    pub channel: String,
    pub version: String,
    pub tag_name: String,
    pub title: String,
    pub release_notes: String,
    pub release_notes_ru: String,
    pub release_notes_en: String,
    pub published_at: String,
    pub html_url: String,
    pub mandatory: bool,
    pub min_supported_version: String,
    pub launcher: UpdateArtifact,
    pub modpack: Option<UpdateArtifact>,
}

impl UpdateManifest {
    pub fn localized_notes(&self, is_ru: bool) -> &str {
        if is_ru && !self.release_notes_ru.trim().is_empty() {
            return &self.release_notes_ru;
        }
        if !is_ru && !self.release_notes_en.trim().is_empty() {
            return &self.release_notes_en;
        }
        if !self.release_notes.trim().is_empty() {
            return &self.release_notes;
        }
        if !self.release_notes_ru.trim().is_empty() {
            return &self.release_notes_ru;
        }
        &self.release_notes_en
    }

    pub fn to_json(&self) -> Value {
        let mut v = json!({
            "schemaVersion": self.schema_version,
            "providerId": self.provider_id,
            "channel": self.channel,
            "version": self.version,
            "tagName": self.tag_name,
            "title": self.title,
            "releaseNotes": self.release_notes,
            "releaseNotesRu": self.release_notes_ru,
            "releaseNotesEn": self.release_notes_en,
            "publishedAt": self.published_at,
            "htmlUrl": self.html_url,
            "mandatory": self.mandatory,
            "minSupportedVersion": self.min_supported_version,
            "launcher": self.launcher.to_json()
        });
        if let Some(mp) = &self.modpack {
            v["modpack"] = mp.to_json();
        }
        v
    }

    pub fn from_json(v: &Value) -> Option<Self> {
        let obj = v.as_object()?;
        let ver_raw = obj
            .get("version")
            .and_then(|x| x.as_str())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| obj.get("tagName").and_then(|x| x.as_str()))
            .unwrap_or("");
        let parsed = SemVer::parse(ver_raw)?;
        let ver_str = parsed.to_string();

        let mut notes_ru = obj.get("releaseNotesRu").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let mut notes_en = obj.get("releaseNotesEn").and_then(|x| x.as_str()).unwrap_or("").to_string();
        if let Some(n) = obj.get("notes").and_then(|x| x.as_object()) {
            if notes_ru.is_empty() {
                notes_ru = n.get("ru").and_then(|x| x.as_str()).unwrap_or("").to_string();
            }
            if notes_en.is_empty() {
                notes_en = n.get("en").and_then(|x| x.as_str()).unwrap_or("").to_string();
            }
        }

        let launcher_val = obj
            .get("launcher")
            .or_else(|| obj.get("artifacts").and_then(|a| a.get("launcher")))?;
        let launcher = UpdateArtifact::from_json(launcher_val)?;
        if !winhttp::is_valid_https_url(&launcher.download_url) {
            return None;
        }
        let modpack = obj
            .get("modpack")
            .or_else(|| obj.get("artifacts").and_then(|a| a.get("modpack")))
            .and_then(UpdateArtifact::from_json)
            .filter(|m| winhttp::is_valid_https_url(&m.download_url));

        let tag = obj
            .get("tagName")
            .and_then(|x| x.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|| format!("v{}", ver_str));
        let title = obj
            .get("title")
            .and_then(|x| x.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|| format!("PPL Launcher {}", tag));

        Some(Self {
            schema_version: obj.get("schemaVersion").and_then(|x| x.as_i64()).unwrap_or(1) as i32,
            provider_id: obj.get("providerId").and_then(|x| x.as_str()).unwrap_or("").trim().to_string(),
            channel: obj.get("channel").and_then(|x| x.as_str()).unwrap_or("stable").trim().to_string(),
            version: ver_str,
            tag_name: tag,
            title,
            release_notes: obj.get("releaseNotes").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            release_notes_ru: notes_ru,
            release_notes_en: notes_en,
            published_at: obj.get("publishedAt").and_then(|x| x.as_str()).unwrap_or("").trim().to_string(),
            html_url: obj.get("htmlUrl").and_then(|x| x.as_str()).unwrap_or("").trim().to_string(),
            mandatory: obj.get("mandatory").and_then(|x| x.as_bool()).unwrap_or(false),
            min_supported_version: SemVer::normalize_tag(
                obj.get("minSupportedVersion").and_then(|x| x.as_str()).unwrap_or(""),
            ),
            launcher,
            modpack,
        })
    }
}

pub fn normalize_sha256(raw: &str) -> String {
    let s = raw.trim().to_ascii_lowercase();
    let s = s.strip_prefix("sha256:").unwrap_or(&s).trim();
    if s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        s.to_string()
    } else {
        String::new()
    }
}

// ============================================================================
// UpdateProvider Abstraction (GitHub Releases + Custom PepeLand Server)
// ============================================================================

#[derive(Debug, Clone, Default)]
pub struct UpdateCheckResponse {
    pub success: bool,
    pub not_modified: bool,
    pub etag: String,
    pub manifest: Option<UpdateManifest>,
    pub error: String,
    pub rate_limited: bool,
    pub rate_limit_reset_unix: i64,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateCheckResult {
    pub success: bool,
    pub from_cache: bool,
    pub update_available: bool,
    pub is_skipped: bool,
    pub below_min_supported: bool,
    pub current_version: String,
    pub provider_name: String,
    pub error: String,
    pub manifest: Option<UpdateManifest>,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateDownloadProgress {
    pub percent: i32,
    pub bytes_downloaded: u64,
    pub total_bytes: u64,
    pub bytes_per_sec: f64,
    pub stage: String,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateStageResult {
    pub staged_exe_path: PathBuf,
    pub computed_sha256: String,
    pub expected_sha256_verified: bool,
    pub pack_reused_from_cache: bool,
    pub pack_downloaded: bool,
}

pub trait UpdateProvider: Send + Sync {
    fn provider_id(&self) -> &'static str;
    fn endpoint_key(&self) -> &str;
    fn display_name(&self) -> &'static str;
    fn fetch_latest(&self, prev_etag: &str) -> UpdateCheckResponse;
}

pub fn create_provider(cfg: &LauncherConfig) -> Box<dyn UpdateProvider> {
    let url = cfg.update_manifest_url.trim();
    let want_custom = cfg.update_provider.eq_ignore_ascii_case("custom") || !url.is_empty();
    if want_custom && winhttp::is_valid_https_url(url) {
        Box::new(CustomServerUpdateProvider::new(url, &cfg.update_channel))
    } else {
        Box::new(GitHubReleasesUpdateProvider::new(GITHUB_OWNER, GITHUB_REPO))
    }
}

pub struct GitHubReleasesUpdateProvider {
    api_url: String,
}

impl GitHubReleasesUpdateProvider {
    pub fn new(owner: &str, repo: &str) -> Self {
        let o = if owner.trim().is_empty() { GITHUB_OWNER } else { owner.trim() };
        let r = if repo.trim().is_empty() { GITHUB_REPO } else { repo.trim() };
        Self {
            api_url: format!("https://api.github.com/repos/{}/{}/releases/latest", o, r),
        }
    }

    pub fn parse_release_json(json_str: &str) -> Option<UpdateManifest> {
        let v: Value = serde_json::from_str(json_str).ok()?;
        let obj = v.as_object()?;
        if obj.get("draft").and_then(|x| x.as_bool()).unwrap_or(false) {
            return None;
        }
        let tag = obj.get("tag_name").and_then(|x| x.as_str())?.trim().to_string();
        let ver = SemVer::parse(&tag)?;
        let body = obj.get("body").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let title = obj
            .get("name")
            .and_then(|x| x.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|| format!("PPL Launcher {}", tag));

        let assets = obj.get("assets")?.as_array()?;
        let mut launcher: Option<UpdateArtifact> = None;
        let mut modpack: Option<UpdateArtifact> = None;

        for ao in assets {
            let name = ao.get("name").and_then(|x| x.as_str()).unwrap_or("").trim();
            let dl_url = ao.get("browser_download_url").and_then(|x| x.as_str()).unwrap_or("").trim();
            let size = ao.get("size").and_then(|x| x.as_u64()).unwrap_or(0);
            let digest = normalize_sha256(ao.get("digest").and_then(|x| x.as_str()).unwrap_or(""));
            if name.is_empty() || !winhttp::is_valid_https_url(dl_url) || !is_allowed_github_host(dl_url) {
                continue;
            }
            let nl = name.to_ascii_lowercase();
            if nl.ends_with(".exe") {
                let is_primary = nl == "ppl-launcher.exe";
                if launcher.is_none() || is_primary {
                    let sha = if !digest.is_empty() {
                        digest
                    } else {
                        extract_sha256_from_body(&body, name)
                    };
                    launcher = Some(UpdateArtifact {
                        name: name.to_string(),
                        download_url: dl_url.to_string(),
                        size_bytes: size,
                        sha256: sha,
                        is_thin_binary: nl.contains("thin"),
                        pack_version: String::new(),
                    });
                }
            } else if nl.ends_with(".mrpack") {
                if modpack.is_none() || nl == "ppl-26.3-fabric.mrpack" {
                    let sha = if !digest.is_empty() {
                        digest
                    } else {
                        extract_sha256_from_body(&body, name)
                    };
                    modpack = Some(UpdateArtifact {
                        name: name.to_string(),
                        download_url: dl_url.to_string(),
                        size_bytes: size,
                        sha256: sha,
                        is_thin_binary: false,
                        pack_version: extract_pack_version_from_body(&body),
                    });
                }
            }
        }

        let mut launcher = launcher?;
        if modpack.is_some() && launcher.size_bytes > 0 && launcher.size_bytes < 30 * 1024 * 1024 {
            launcher.is_thin_binary = true;
        }
        let html_url = obj
            .get("html_url")
            .and_then(|x| x.as_str())
            .filter(|u| winhttp::is_valid_https_url(u))
            .unwrap_or("")
            .to_string();

        Some(UpdateManifest {
            schema_version: 1,
            provider_id: "github".into(),
            channel: if obj.get("prerelease").and_then(|x| x.as_bool()).unwrap_or(false) {
                "beta".into()
            } else {
                "stable".into()
            },
            version: ver.to_string(),
            tag_name: tag,
            title,
            release_notes: body,
            release_notes_ru: String::new(),
            release_notes_en: String::new(),
            published_at: obj.get("published_at").and_then(|x| x.as_str()).unwrap_or("").trim().to_string(),
            html_url,
            mandatory: false,
            min_supported_version: String::new(),
            launcher,
            modpack,
        })
    }
}

impl UpdateProvider for GitHubReleasesUpdateProvider {
    fn provider_id(&self) -> &'static str { "github" }
    fn endpoint_key(&self) -> &str { &self.api_url }
    fn display_name(&self) -> &'static str { "GitHub Releases" }

    fn fetch_latest(&self, prev_etag: &str) -> UpdateCheckResponse {
        let mut resp = UpdateCheckResponse::default();
        let mut headers = vec![
            ("Accept", "application/vnd.github+json"),
            ("X-GitHub-Api-Version", "2022-11-28"),
        ];
        if !prev_etag.trim().is_empty() {
            headers.push(("If-None-Match", prev_etag.trim()));
        }
        let http = match winhttp::request("GET", &self.api_url, &headers, None, 7_000, 1024 * 1024, true) {
            Ok(r) => r,
            Err(e) => {
                resp.error = e;
                return resp;
            }
        };
        resp.etag = if !http.etag.is_empty() { http.etag.clone() } else { prev_etag.to_string() };
        if http.status == 304 {
            resp.success = true;
            resp.not_modified = true;
            return resp;
        }
        if http.status == 403 || http.status == 429 {
            resp.rate_limited = true;
            resp.rate_limit_reset_unix = http
                .rate_limit_reset
                .unwrap_or_else(|| win32_util::utc_now_unix() + 900);
            resp.error = format!("GitHub API rate limit reached (HTTP {})", http.status);
            return resp;
        }
        if !http.is_success() {
            resp.error = format!("HTTP {}", http.status);
            return resp;
        }
        match Self::parse_release_json(&http.text()) {
            Some(m) => {
                resp.success = true;
                resp.manifest = Some(m);
            }
            None => {
                resp.error = "Release JSON does not contain a valid PPL-Launcher.exe HTTPS asset".into();
            }
        }
        resp
    }
}

pub struct CustomServerUpdateProvider {
    manifest_url: String,
    channel: String,
}

impl CustomServerUpdateProvider {
    pub fn new(manifest_url: &str, channel: &str) -> Self {
        Self {
            manifest_url: manifest_url.trim().to_string(),
            channel: if channel.trim().is_empty() {
                "stable".into()
            } else {
                channel.trim().to_ascii_lowercase()
            },
        }
    }

    pub fn parse_manifest_json(json_str: &str) -> Option<UpdateManifest> {
        let v: Value = serde_json::from_str(json_str).ok()?;
        let mut m = UpdateManifest::from_json(&v)?;
        if m.provider_id.is_empty() {
            m.provider_id = "custom-server".into();
        }
        if m.launcher.name.is_empty() {
            m.launcher.name = "PPL-Launcher.exe".into();
        }
        if let Some(mp) = &mut m.modpack {
            if mp.name.is_empty() {
                mp.name = "PPL-26.3-fabric.mrpack".into();
            }
        }
        Some(m)
    }
}

impl UpdateProvider for CustomServerUpdateProvider {
    fn provider_id(&self) -> &'static str { "custom-server" }
    fn endpoint_key(&self) -> &str { &self.manifest_url }
    fn display_name(&self) -> &'static str { "PPL Server" }

    fn fetch_latest(&self, prev_etag: &str) -> UpdateCheckResponse {
        let mut resp = UpdateCheckResponse::default();
        if !winhttp::is_valid_https_url(&self.manifest_url) {
            resp.error = "Custom update manifest URL must use HTTPS".into();
            return resp;
        }
        let mut headers = vec![
            ("Accept", "application/json"),
            ("X-PPL-Channel", self.channel.as_str()),
            ("X-PPL-Current-Version", APP_VERSION),
        ];
        if !prev_etag.trim().is_empty() {
            headers.push(("If-None-Match", prev_etag.trim()));
        }
        let http = match winhttp::request("GET", &self.manifest_url, &headers, None, 7_000, 1024 * 1024, true) {
            Ok(r) => r,
            Err(e) => {
                resp.error = e;
                return resp;
            }
        };
        resp.etag = if !http.etag.is_empty() { http.etag.clone() } else { prev_etag.to_string() };
        if http.status == 304 {
            resp.success = true;
            resp.not_modified = true;
            return resp;
        }
        if !http.is_success() {
            resp.error = format!("HTTP {}", http.status);
            return resp;
        }
        match Self::parse_manifest_json(&http.text()) {
            Some(m) => {
                resp.success = true;
                resp.manifest = Some(m);
            }
            None => {
                resp.error = "Invalid custom UpdateManifest JSON or non-HTTPS artifact URL".into();
            }
        }
        resp
    }
}

fn is_allowed_github_host(url: &str) -> bool {
    match winhttp::parse_url(url) {
        Ok(u) => {
            let h = u.host.to_ascii_lowercase();
            h == "github.com"
                || h.ends_with(".github.com")
                || h == "githubusercontent.com"
                || h.ends_with(".githubusercontent.com")
        }
        Err(_) => false,
    }
}

fn find_64_hex_in_line(line: &str) -> Option<String> {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_hexdigit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_hexdigit() {
                i += 1;
            }
            if i - start == 64 {
                let left_ok = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
                let right_ok = i == bytes.len() || !bytes[i].is_ascii_alphanumeric();
                if left_ok && right_ok {
                    return Some(line[start..i].to_ascii_lowercase());
                }
            }
        } else {
            i += 1;
        }
    }
    None
}

pub fn extract_sha256_from_body(body: &str, file_name: &str) -> String {
    let fn_l = file_name.to_ascii_lowercase();
    if !fn_l.is_empty() {
        for line in body.lines() {
            if line.to_ascii_lowercase().contains(&fn_l) {
                if let Some(hex) = find_64_hex_in_line(line) {
                    return hex;
                }
            }
        }
    }
    if fn_l.ends_with(".exe") {
        for line in body.lines() {
            let ll = line.to_ascii_lowercase();
            if (ll.contains("sha-256") || ll.contains("sha256")) && !ll.contains(".mrpack") {
                if let Some(hex) = find_64_hex_in_line(line) {
                    return hex;
                }
            }
        }
    }
    String::new()
}

fn extract_pack_version_from_body(body: &str) -> String {
    for tok in body.split(|c: char| c.is_whitespace() || matches!(c, '`' | '(' | ')' | ',' | ';' | ':' | '"' | '\'')) {
        if tok.starts_with('v') && tok.contains("-ppl-") {
            return tok.to_string();
        }
    }
    String::new()
}

// ============================================================================
// Persistent ETag Cache + Check / Download / Self-Apply / Rollback
// ============================================================================

#[derive(Debug, Clone, Default)]
struct UpdateCacheData {
    provider_id: String,
    endpoint_key: String,
    etag: String,
    checked_at_unix: i64,
    rate_limit_until_unix: i64,
    manifest: Option<UpdateManifest>,
}

fn cache_path() -> PathBuf {
    bootstrap::bootstrap_config_dir().join("update_cache.json")
}

pub fn updates_dir() -> PathBuf {
    bootstrap::bootstrap_config_dir().join("updates")
}

pub fn pack_cache_dir() -> PathBuf {
    updates_dir().join("pack-cache")
}

pub fn get_pack_cache_file_path(sha256_hex: &str) -> Option<PathBuf> {
    let norm = normalize_sha256(sha256_hex);
    if norm.is_empty() {
        return None;
    }
    Some(pack_cache_dir().join(&norm[..16]).join("PPL-26.3-fabric.mrpack"))
}

fn load_cache() -> Option<UpdateCacheData> {
    let txt = fs::read_to_string(cache_path()).ok()?;
    let v: Value = serde_json::from_str(&txt).ok()?;
    Some(UpdateCacheData {
        provider_id: v.get("providerId").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        endpoint_key: v.get("endpointKey").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        etag: v.get("etag").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        checked_at_unix: v.get("checkedAtUnixUtc").and_then(|x| x.as_i64()).unwrap_or(0),
        rate_limit_until_unix: v.get("rateLimitUntilUnixUtc").and_then(|x| x.as_i64()).unwrap_or(0),
        manifest: v.get("manifest").and_then(UpdateManifest::from_json),
    })
}

fn save_cache(c: &UpdateCacheData) {
    let mut v = json!({
        "providerId": c.provider_id,
        "endpointKey": c.endpoint_key,
        "etag": c.etag,
        "checkedAtUnixUtc": c.checked_at_unix,
        "rateLimitUntilUnixUtc": c.rate_limit_until_unix
    });
    if let Some(m) = &c.manifest {
        v["manifest"] = m.to_json();
    }
    if let Ok(s) = serde_json::to_string_pretty(&v) {
        let _ = config_tune::atomic_write_bytes(&cache_path(), s.as_bytes());
    }
}

pub fn check_for_updates<FL: Fn(&str)>(
    cfg: &LauncherConfig,
    force_check: bool,
    log: FL,
) -> UpdateCheckResult {
    let provider = create_provider(cfg);
    let mut result = UpdateCheckResult {
        current_version: APP_VERSION.into(),
        provider_name: provider.display_name().into(),
        ..Default::default()
    };

    let now = win32_util::utc_now_unix();
    let cache = load_cache();
    let same_cache = cache.as_ref().map(|c| {
        c.provider_id.eq_ignore_ascii_case(provider.provider_id())
            && c.endpoint_key.eq_ignore_ascii_case(provider.endpoint_key())
    }).unwrap_or(false);

    if !force_check && same_cache {
        if let Some(c) = &cache {
            if let Some(m) = &c.manifest {
                let age = now - c.checked_at_unix;
                if (0..AUTO_CHECK_INTERVAL_SECS).contains(&age) {
                    populate_result(&mut result, m.clone(), cfg, true);
                    log(&format!("[Updater] Cache hit ({}s old): latest=v{} current=v{}", age, m.version, APP_VERSION));
                    return result;
                }
                if c.rate_limit_until_unix > now {
                    populate_result(&mut result, m.clone(), cfg, true);
                    log(&format!("[Updater] Deferred during rate-limit window; using cached v{}", m.version));
                    return result;
                }
            }
        }
    }

    let prev_etag = if same_cache {
        cache.as_ref().map(|c| c.etag.as_str()).unwrap_or("")
    } else {
        ""
    };
    let mut resp = provider.fetch_latest(prev_etag);
    if resp.success {
        let mut resolved = if resp.not_modified {
            if same_cache { cache.as_ref().and_then(|c| c.manifest.clone()) } else { None }
        } else {
            resp.manifest.clone()
        };
        if resolved.is_none() && resp.not_modified {
            resp = provider.fetch_latest("");
            if resp.success {
                resolved = resp.manifest.clone();
            }
        }
        if let Some(m) = resolved {
            save_cache(&UpdateCacheData {
                provider_id: provider.provider_id().into(),
                endpoint_key: provider.endpoint_key().into(),
                etag: if !resp.etag.is_empty() { resp.etag.clone() } else { prev_etag.to_string() },
                checked_at_unix: now,
                rate_limit_until_unix: 0,
                manifest: Some(m.clone()),
            });
            populate_result(&mut result, m.clone(), cfg, resp.not_modified);
            log(&format!(
                "[Updater] Checked {}{}: latest=v{} current=v{} {}",
                provider.display_name(),
                if resp.not_modified { " (304 ETag)" } else { "" },
                m.version,
                APP_VERSION,
                if result.update_available {
                    if result.is_skipped { "[skipped]" } else { "[UPDATE AVAILABLE]" }
                } else {
                    "[up to date]"
                }
            ));
            return result;
        }
    }

    if resp.rate_limited && same_cache {
        if let Some(mut c) = cache.clone() {
            c.rate_limit_until_unix = resp.rate_limit_reset_unix;
            save_cache(&c);
        }
    }

    if !force_check && same_cache {
        if let Some(m) = cache.and_then(|c| c.manifest) {
            populate_result(&mut result, m.clone(), cfg, true);
            result.error = resp.error;
            log(&format!("[Updater] Offline/error ({}); using cached v{}", result.error, m.version));
            return result;
        }
    }

    result.success = false;
    result.error = if resp.error.is_empty() { "Unknown update check error".into() } else { resp.error };
    log(&format!("[Updater] Check failed ({}): {}", provider.display_name(), result.error));
    result
}

fn populate_result(res: &mut UpdateCheckResult, m: UpdateManifest, cfg: &LauncherConfig, from_cache: bool) {
    res.success = true;
    res.from_cache = from_cache;
    res.update_available = SemVer::is_newer(&m.version, APP_VERSION);
    if !m.min_supported_version.is_empty() {
        res.below_min_supported = SemVer::is_newer(&m.min_supported_version, APP_VERSION);
    }
    let skipped = SemVer::normalize_tag(&cfg.skipped_update_version);
    res.is_skipped = res.update_available
        && !m.mandatory
        && !skipped.is_empty()
        && skipped.eq_ignore_ascii_case(&m.version);
    res.manifest = Some(m);
}

pub fn download_and_verify_update<FP, FL>(
    manifest: &UpdateManifest,
    cancel: &AtomicBool,
    on_progress: FP,
    log: FL,
) -> Result<UpdateStageResult, String>
where
    FP: Fn(UpdateDownloadProgress),
    FL: Fn(&str),
{
    if !winhttp::is_valid_https_url(&manifest.launcher.download_url) {
        return Err("Refused non-HTTPS launcher download URL.".into());
    }
    fs::create_dir_all(updates_dir()).map_err(|e| e.to_string())?;
    let mut stage = UpdateStageResult::default();

    // 1. Optional split .mrpack artifact (SHA-256 local cache)
    if let Some(mp) = &manifest.modpack {
        if winhttp::is_valid_https_url(&mp.download_url) {
            ensure_cached_modpack(mp, &mut stage, cancel, &on_progress, &log)?;
        }
    }

    // 2. Download launcher binary
    let safe_ver: String = manifest
        .version
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    let safe_ver = if safe_ver.is_empty() { "next".into() } else { safe_ver };
    let tmp_path = updates_dir().join(format!("PPL-Launcher.{}.exe.tmp", safe_ver));
    let staged_path = updates_dir().join(format!("PPL-Launcher.{}.staged.exe", safe_ver));
    let _ = fs::remove_file(&tmp_path);
    let _ = fs::remove_file(&staged_path);

    let dl_start_pct = if stage.pack_downloaded { 45 } else { 0 };
    let dl_span = 90 - dl_start_pct;
    log(&format!(
        "[Updater] Downloading {} v{} (HTTPS)...",
        manifest.launcher.name, manifest.version
    ));

    let dl_res = winhttp::download_to_file_bounded(
        &manifest.launcher.download_url,
        &tmp_path,
        true,
        manifest.launcher.size_bytes,
        MAX_LAUNCHER_BYTES,
        600_000,
        Some(cancel),
        |dl, tot, bps| {
            let pct = if tot > 0 {
                dl_start_pct + ((dl as f64 / tot as f64) * dl_span as f64).clamp(1.0, dl_span as f64) as i32
            } else {
                dl_start_pct + 15
            };
            on_progress(UpdateDownloadProgress {
                percent: pct,
                bytes_downloaded: dl,
                total_bytes: tot,
                bytes_per_sec: bps,
                stage: lang::t("Скачивание обновления...", "Downloading update...").into(),
            });
        },
    );
    if let Err(e) = dl_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(e);
    }

    on_progress(UpdateDownloadProgress {
        percent: 92,
        bytes_downloaded: manifest.launcher.size_bytes,
        total_bytes: manifest.launcher.size_bytes,
        bytes_per_sec: 0.0,
        stage: lang::t("Проверка PE64-заголовка (Rust)...", "Verifying PE64 header (Rust)...").into(),
    });
    if config_tune::verify_pe_x64_file(&tmp_path) != 1 {
        let _ = fs::remove_file(&tmp_path);
        return Err(lang::t(
            "Скачанный файл не является корректным 64-битным исполняемым файлом Windows (PE64). Обновление отменено.",
            "Downloaded file is not a valid 64-bit Windows executable (PE64). Update cancelled.",
        )
        .into());
    }

    on_progress(UpdateDownloadProgress {
        percent: 95,
        bytes_downloaded: manifest.launcher.size_bytes,
        total_bytes: manifest.launcher.size_bytes,
        bytes_per_sec: 0.0,
        stage: lang::t("Проверка контрольной суммы SHA-256 (Rust)...", "Verifying SHA-256 checksum (Rust)...").into(),
    });
    let actual_sha = bootstrap::sha256_file_string(&tmp_path);
    if actual_sha.len() != 64 {
        let _ = fs::remove_file(&tmp_path);
        return Err("Failed to compute SHA-256 checksum of downloaded launcher.".into());
    }
    stage.computed_sha256 = actual_sha.clone();

    let expected_sha = normalize_sha256(&manifest.launcher.sha256);
    if !expected_sha.is_empty() {
        if !actual_sha.eq_ignore_ascii_case(&expected_sha) {
            let _ = fs::remove_file(&tmp_path);
            log(&format!(
                "[Updater] SECURITY ERROR: SHA-256 mismatch! expected={} actual={}",
                expected_sha, actual_sha
            ));
            return Err(lang::t(
                "Контрольная сумма SHA-256 не совпадает! Временный файл удалён, обновление отменено.",
                "SHA-256 checksum mismatch! Temporary file deleted and update cancelled.",
            )
            .into());
        }
        stage.expected_sha256_verified = true;
        log(&format!("[Updater] Rust SHA-256 verified OK: {}", actual_sha));
    } else {
        log(&format!("[Updater] Rust SHA-256 computed (no expected hash in release): {}", actual_sha));
    }

    fs::rename(&tmp_path, &staged_path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        e.to_string()
    })?;
    stage.staged_exe_path = staged_path;

    on_progress(UpdateDownloadProgress {
        percent: 100,
        bytes_downloaded: manifest.launcher.size_bytes,
        total_bytes: manifest.launcher.size_bytes,
        bytes_per_sec: 0.0,
        stage: lang::t("Готово к установке!", "Ready to install!").into(),
    });
    Ok(stage)
}

fn ensure_cached_modpack<FP: Fn(UpdateDownloadProgress), FL: Fn(&str)>(
    modpack: &UpdateArtifact,
    stage: &mut UpdateStageResult,
    cancel: &AtomicBool,
    on_progress: &FP,
    log: &FL,
) -> Result<(), String> {
    let expected_sha = normalize_sha256(&modpack.sha256);
    let pack_dst = bootstrap::data_dir().join("pack").join("PPL-26.3-fabric.mrpack");

    if !expected_sha.is_empty() && pack_dst.exists() {
        if bootstrap::sha256_file_string(&pack_dst).eq_ignore_ascii_case(&expected_sha) {
            stage.pack_reused_from_cache = true;
            log("[Updater] Modpack SHA-256 already cached in DataDir\\pack (0 bytes downloaded).");
            return Ok(());
        }
    }
    if let Some(cache_file) = get_pack_cache_file_path(&expected_sha) {
        if cache_file.exists() {
            if bootstrap::sha256_file_string(&cache_file).eq_ignore_ascii_case(&expected_sha) {
                let bytes = fs::read(&cache_file).map_err(|e| e.to_string())?;
                config_tune::atomic_write_bytes(&pack_dst, &bytes).map_err(|e| e.to_string())?;
                stage.pack_reused_from_cache = true;
                log("[Updater] Modpack restored from local SHA-256 cache.");
                return Ok(());
            }
            let _ = fs::remove_file(&cache_file);
        }
    }

    fs::create_dir_all(pack_cache_dir()).map_err(|e| e.to_string())?;
    let tmp_pack = pack_cache_dir().join(format!("pack_{}.mrpack.tmp", win32_util::unique_suffix()));
    log(&format!("[Updater] Downloading updated modpack {}...", modpack.name));
    let res = winhttp::download_to_file_bounded(
        &modpack.download_url,
        &tmp_pack,
        true,
        modpack.size_bytes,
        MAX_MODPACK_BYTES,
        600_000,
        Some(cancel),
        |dl, tot, bps| {
            let pct = if tot > 0 { ((dl as f64 / tot as f64) * 40.0).clamp(1.0, 40.0) as i32 } else { 10 };
            on_progress(UpdateDownloadProgress {
                percent: pct,
                bytes_downloaded: dl,
                total_bytes: tot,
                bytes_per_sec: bps,
                stage: lang::t("Скачивание сборки модов...", "Downloading modpack...").into(),
            });
        },
    );
    if let Err(e) = res {
        let _ = fs::remove_file(&tmp_pack);
        return Err(e);
    }
    let actual_sha = bootstrap::sha256_file_string(&tmp_pack);
    if !expected_sha.is_empty() && !actual_sha.eq_ignore_ascii_case(&expected_sha) {
        let _ = fs::remove_file(&tmp_pack);
        return Err(format!("Modpack SHA-256 mismatch: expected {}, got {}", expected_sha, actual_sha));
    }
    if let Some(final_cache) = get_pack_cache_file_path(&actual_sha) {
        if let Some(p) = final_cache.parent() {
            let _ = fs::create_dir_all(p);
        }
        if final_cache.exists() {
            let _ = fs::remove_file(&final_cache);
        }
        fs::rename(&tmp_pack, &final_cache).map_err(|e| e.to_string())?;
        let bytes = fs::read(&final_cache).map_err(|e| e.to_string())?;
        config_tune::atomic_write_bytes(&pack_dst, &bytes).map_err(|e| e.to_string())?;
    }
    stage.pack_downloaded = true;
    log(&format!("[Updater] Modpack downloaded, Rust SHA-256 verified, and cached ({}).", &actual_sha[..12.min(actual_sha.len())]));
    Ok(())
}

pub fn is_external_minecraft_running_in_instance() -> bool {
    let log_path = pack::instance_dir().join("logs").join("latest.log");
    if !log_path.exists() {
        return false;
    }
    if let Ok(meta) = fs::metadata(&log_path) {
        if let Ok(mtime) = meta.modified() {
            if let Ok(age) = SystemTime::now().duration_since(mtime) {
                if age > Duration::from_secs(12 * 3600) {
                    return false;
                }
            }
        }
    }
    win32_util::is_file_locked_exclusive(&log_path)
}

pub fn can_write_target_directory(target_exe: &Path) -> Result<(), String> {
    let dir = target_exe.parent().ok_or_else(|| {
        lang::t("Папка исполняемого файла не найдена.", "Executable directory not found.").to_string()
    })?;
    if !dir.is_dir() {
        return Err(lang::t("Папка исполняемого файла не найдена.", "Executable directory not found.").into());
    }
    let probe = dir.join(format!(".ppl_upd_probe_{}", win32_util::unique_suffix()));
    match fs::write(&probe, b"ok") {
        Ok(()) => {
            let _ = fs::remove_file(&probe);
            Ok(())
        }
        Err(e) => Err(format!(
            "{}{}",
            lang::t(
                "Нет прав на запись в папку с PPL-Launcher.exe. Переместите лаунчер в папку пользователя (например, Рабочий стол) или запустите обновление вручную.\n",
                "No write permission for the folder containing PPL-Launcher.exe. Move the launcher to a user folder (e.g. Desktop) or update manually.\n",
            ),
            e
        )),
    }
}

pub fn launch_staged_self_apply(
    staged_exe: &Path,
    target_exe: &Path,
    old_ver: &str,
    new_ver: &str,
    expected_sha256: &str,
) -> Result<(), String> {
    if !staged_exe.exists() {
        return Err(format!("Staged update executable not found: {}", staged_exe.display()));
    }
    let pid = std::process::id().to_string();
    let mut cmd = Command::new(staged_exe);
    cmd.args([
        "--apply-update",
        "--wait-pid",
        &pid,
        "--target-exe",
        &target_exe.to_string_lossy(),
        "--source-exe",
        &staged_exe.to_string_lossy(),
        "--old-ver",
        old_ver,
        "--new-ver",
        new_ver,
        "--expected-sha256",
        expected_sha256,
    ]);
    if let Some(dir) = target_exe.parent() {
        cmd.current_dir(dir);
    }
    cmd.spawn().map_err(|e| format!("Failed to launch update helper: {}", e))?;
    Ok(())
}

pub fn run_apply_update_helper(args: &[String]) -> i32 {
    let mut wait_pid = 0u32;
    let mut target_exe = String::new();
    let mut source_exe = String::new();
    let mut old_ver = String::new();
    let mut expected_sha = String::new();
    let mut no_relaunch = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].to_ascii_lowercase().as_str() {
            "--wait-pid" if i + 1 < args.len() => {
                wait_pid = args[i + 1].parse::<u32>().unwrap_or(0);
                i += 2;
            }
            "--target-exe" if i + 1 < args.len() => {
                target_exe = args[i + 1].clone();
                i += 2;
            }
            "--source-exe" if i + 1 < args.len() => {
                source_exe = args[i + 1].clone();
                i += 2;
            }
            "--old-ver" if i + 1 < args.len() => {
                old_ver = args[i + 1].clone();
                i += 2;
            }
            "--expected-sha256" if i + 1 < args.len() => {
                expected_sha = args[i + 1].clone();
                i += 2;
            }
            "--no-relaunch" => {
                no_relaunch = true;
                i += 1;
            }
            _ => i += 1,
        }
    }

    if source_exe.is_empty() {
        source_exe = win32_util::current_exe_path().to_string_lossy().into_owned();
    }
    if target_exe.is_empty() {
        return 2;
    }

    win32_util::wait_for_pid_exit(wait_pid, 20_000);
    std::thread::sleep(Duration::from_millis(200));

    let swap_res = apply_binary_swap_atomic(Path::new(&source_exe), Path::new(&target_exe), &expected_sha);
    if no_relaunch {
        return if swap_res.is_ok() { 0 } else { 1 };
    }

    let my_pid = std::process::id().to_string();
    match swap_res {
        Ok(backup_path) => {
            let _ = Command::new(&target_exe)
                .args([
                    "--updated-from",
                    &old_ver,
                    "--cleanup-pid",
                    &my_pid,
                    "--cleanup-file",
                    &source_exe,
                    "--cleanup-backup",
                    &backup_path.to_string_lossy(),
                ])
                .spawn();
            0
        }
        Err(err) => {
            let _ = Command::new(&target_exe)
                .args(["--update-failed", &err])
                .spawn();
            1
        }
    }
}

pub fn apply_binary_swap_atomic(
    source_exe: &Path,
    target_exe: &Path,
    expected_sha256: &str,
) -> Result<PathBuf, String> {
    if !source_exe.exists() {
        return Err("Source update binary is missing.".into());
    }
    if config_tune::verify_pe_x64_file(source_exe) != 1 {
        return Err("Source binary failed PE64 validation.".into());
    }
    let norm_exp = normalize_sha256(expected_sha256);
    let src_sha = bootstrap::sha256_file_string(source_exe);
    if !norm_exp.is_empty() && !src_sha.eq_ignore_ascii_case(&norm_exp) {
        return Err("Source binary SHA-256 verification failed.".into());
    }

    let temp_new = PathBuf::from(format!(
        "{}.new.{}",
        target_exe.display(),
        win32_util::unique_suffix()
    ));
    let mut backup_exe = PathBuf::from(format!("{}.bak", target_exe.display()));
    let mut moved_orig = false;

    let res = (|| -> Result<PathBuf, String> {
        fs::copy(source_exe, &temp_new).map_err(|e| e.to_string())?;
        if !bootstrap::sha256_file_string(&temp_new).eq_ignore_ascii_case(&src_sha) {
            return Err("Post-copy SHA-256 verification failed.".into());
        }

        let mut last_err = None;
        for _ in 0..25 {
            if backup_exe.exists() && fs::remove_file(&backup_exe).is_err() {
                backup_exe = PathBuf::from(format!(
                    "{}.{}.bak",
                    target_exe.display(),
                    win32_util::unique_suffix()
                ));
            }
            if target_exe.exists() {
                match fs::rename(target_exe, &backup_exe) {
                    Ok(()) => {
                        moved_orig = true;
                        last_err = None;
                        break;
                    }
                    Err(e) => {
                        last_err = Some(e.to_string());
                        std::thread::sleep(Duration::from_millis(250));
                    }
                }
            } else {
                last_err = None;
                break;
            }
        }
        if let Some(e) = last_err {
            return Err(format!("Could not release old PPL-Launcher.exe: {}", e));
        }

        fs::rename(&temp_new, target_exe).map_err(|e| e.to_string())?;
        Ok(backup_exe.clone())
    })();

    if res.is_err() {
        let _ = fs::remove_file(&temp_new);
        if moved_orig && !target_exe.exists() && backup_exe.exists() {
            let _ = fs::rename(&backup_exe, target_exe);
        }
    }
    res
}

pub fn schedule_post_update_cleanup(
    wait_pid: u32,
    cleanup_file: Option<String>,
    cleanup_backup: Option<String>,
) {
    std::thread::spawn(move || {
        if wait_pid > 0 {
            win32_util::wait_for_pid_exit(wait_pid, 10_000);
        }
        std::thread::sleep(Duration::from_millis(350));
        if let Some(f) = cleanup_file {
            delete_with_retry(Path::new(&f), 12, 250);
        }
        if let Some(b) = cleanup_backup {
            delete_with_retry(Path::new(&b), 12, 250);
        }
        let default_bak = PathBuf::from(format!("{}.bak", win32_util::current_exe_path().display()));
        if default_bak.exists() {
            delete_with_retry(&default_bak, 3, 150);
        }
        if let Ok(rd) = fs::read_dir(updates_dir()) {
            let cutoff = SystemTime::now().checked_sub(Duration::from_secs(24 * 3600)).unwrap_or(UNIX_EPOCH);
            for e in rd.flatten() {
                let p = e.path();
                let n = p.file_name().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
                if n.ends_with(".tmp") || n.ends_with(".staged.exe") {
                    if let Ok(m) = fs::metadata(&p) {
                        if m.modified().map(|t| t < cutoff).unwrap_or(false) {
                            let _ = fs::remove_file(&p);
                        }
                    }
                }
            }
        }
    });
}

fn delete_with_retry(path: &Path, retries: usize, delay_ms: u64) {
    for _ in 0..retries {
        if !path.exists() || fs::remove_file(path).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(delay_ms));
    }
}

pub fn format_size(bytes: u64, is_ru: bool) -> String {
    if bytes == 0 {
        return if is_ru { "неизвестно".into() } else { "unknown".into() };
    }
    if bytes < 1024 * 1024 {
        format!("{:.1}{}", bytes as f64 / 1024.0, if is_ru { " КБ" } else { " KB" })
    } else {
        format!("{:.1}{}", bytes as f64 / (1024.0 * 1024.0), if is_ru { " МБ" } else { " MB" })
    }
}

pub fn format_release_notes_for_display(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_blank = true;
    for line_raw in raw.replace("\r\n", "\n").lines() {
        let mut line = line_raw.trim().to_string();
        if line.is_empty() {
            if !prev_blank {
                out.push('\n');
                prev_blank = true;
            }
            continue;
        }
        prev_blank = false;
        if let Some(rest) = line.strip_prefix("### ") {
            line = rest.to_uppercase();
        } else if let Some(rest) = line.strip_prefix("## ") {
            line = rest.to_uppercase();
        } else if let Some(rest) = line.strip_prefix("# ") {
            line = rest.to_uppercase();
        } else if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            line = format!("• {}", rest);
        }
        line = line.replace("**", "").replace('`', "");
        out.push_str(&line);
        out.push('\n');
    }
    out.trim().to_string()
}

pub fn create_preview_manifest() -> UpdateManifest {
    UpdateManifest {
        schema_version: 1,
        provider_id: "github".into(),
        channel: "stable".into(),
        version: "1.4.0".into(),
        tag_name: "v1.4.0".into(),
        title: "PPL Launcher v1.4.0".into(),
        published_at: "2026-12-30T15:00:00Z".into(),
        html_url: "https://github.com/aleksandrilyin17-svg/PPL-Launcher/releases/tag/v1.4.0".into(),
        release_notes: String::new(),
        release_notes_ru: "- Быстрые тонкие обновления лаунчера (~7.2 МБ вместо 126 МБ) с локальным кэшем сборки по SHA-256.\n\
- Поддержка собственных серверов обновлений PepeLand через единый UpdateManifest.\n\
- 100% нативный Rust-лаунчер на wgpu + egui с аппаратной проверкой PE64 и SHA-256.\n\
- Улучшенный Vulkan 1.2+ кэш шейдеров и ускоренный запуск Minecraft 26.3."
            .into(),
        release_notes_en: "- Fast thin launcher updates (~7.2 MB instead of 126 MB) with SHA-256 modpack caching.\n\
- Ready for dedicated PepeLand update servers via unified UpdateManifest.\n\
- 100% native Rust launcher on wgpu + egui with PE64 and SHA-256 verification.\n\
- Improved Vulkan 1.2+ shader cache and faster Minecraft 26.3 startup."
            .into(),
        mandatory: false,
        min_supported_version: String::new(),
        launcher: UpdateArtifact {
            name: "PPL-Launcher.exe".into(),
            download_url: "https://github.com/aleksandrilyin17-svg/PPL-Launcher/releases/download/v1.4.0/PPL-Launcher.exe".into(),
            size_bytes: 7_549_747,
            sha256: "d4e65392c8c431324ce22d5f194d262257c1a32df2385aaa246bb7b8c0be7372".into(),
            is_thin_binary: true,
            pack_version: String::new(),
        },
        modpack: Some(UpdateArtifact {
            name: "PPL-26.3-fabric.mrpack".into(),
            download_url: "https://github.com/aleksandrilyin17-svg/PPL-Launcher/releases/download/v1.4.0/PPL-26.3-fabric.mrpack".into(),
            size_bytes: 128_450_560,
            sha256: "5a05ebec4b7ee31f1c1a754a8240deeb1aa3cd8705b1435cce88870b49da1099".into(),
            is_thin_binary: false,
            pack_version: "v2.0.751-ppl-26.3-r19".into(),
        }),
    }
}

fn make_synthetic_pe64(tag: u8) -> Vec<u8> {
    let mut buf = vec![0u8; 8192];
    buf[0] = b'M';
    buf[1] = b'Z';
    buf[60] = 0x80;
    buf[128] = b'P';
    buf[129] = b'E';
    buf[132] = 0x64;
    buf[133] = 0x86;
    for b in &mut buf[256..] {
        *b = tag;
    }
    buf
}

pub fn self_test() -> String {
    let (v130, v140a, v140b2, v140b10, v140rc, v140, v140b) = match (
        SemVer::parse("v1.3.0"),
        SemVer::parse("1.4.0-alpha.1"),
        SemVer::parse("1.4.0-beta.2"),
        SemVer::parse("1.4.0-beta.10"),
        SemVer::parse("1.4.0-rc.1"),
        SemVer::parse("V1.4.0"),
        SemVer::parse("1.4.0+build.99"),
    ) {
        (Some(a), Some(b), Some(c), Some(d), Some(e), Some(f), Some(g)) => (a, b, c, d, e, f, g),
        _ => return "FAIL SemVer parse test failed".into(),
    };
    if SemVer::parse("not-a-ver").is_some()
        || !(v130 < v140a && v140a < v140b2 && v140b2 < v140b10 && v140b10 < v140rc && v140rc < v140 && v140 == v140b)
        || !SemVer::is_newer("v1.4.0", "1.3.0")
        || SemVer::is_newer("1.3.0", "1.3.0")
    {
        return "FAIL SemVer comparison order mismatch".into();
    }

    let fake_sha1 = "1111111111111111111111111111111111111111111111111111111111111111";
    let fake_sha2 = "2222222222222222222222222222222222222222222222222222222222222222";
    let gh_json = format!(
        r####"{{"tag_name":"v1.4.0","name":"PPL Launcher v1.4.0","draft":false,"prerelease":false,"published_at":"2026-12-30T10:00:00Z","html_url":"https://github.com/aleksandrilyin17-svg/PPL-Launcher/releases/tag/v1.4.0","body":"### Update\n- Pack v2.0.751-ppl-26.3-r20\n- SHA-256 (`PPL-26.3-fabric.mrpack`): `{}`","assets":[{{"name":"PPL-Launcher.exe","size":7400000,"digest":"sha256:{}","browser_download_url":"https://github.com/aleksandrilyin17-svg/PPL-Launcher/releases/download/v1.4.0/PPL-Launcher.exe"}},{{"name":"PPL-26.3-fabric.mrpack","size":125000000,"browser_download_url":"https://github.com/aleksandrilyin17-svg/PPL-Launcher/releases/download/v1.4.0/PPL-26.3-fabric.mrpack"}}]}}"####,
        fake_sha2, fake_sha1
    );
    let gh_man = match GitHubReleasesUpdateProvider::parse_release_json(&gh_json) {
        Some(m) => m,
        None => return "FAIL GitHubReleasesUpdateProvider parser check failed".into(),
    };
    if gh_man.version != "1.4.0"
        || gh_man.launcher.sha256 != fake_sha1
        || !gh_man.launcher.is_thin_binary
        || gh_man.modpack.as_ref().map(|m| m.sha256.as_str()) != Some(fake_sha2)
        || gh_man.modpack.as_ref().map(|m| m.pack_version.as_str()) != Some("v2.0.751-ppl-26.3-r20")
    {
        return "FAIL GitHubReleasesUpdateProvider fields mismatch".into();
    }
    if GitHubReleasesUpdateProvider::parse_release_json(&gh_json.replace("https://github.com/", "http://github.com/")).is_some() {
        return "FAIL GitHubReleasesUpdateProvider accepted non-HTTPS asset".into();
    }

    let custom_json = format!(
        r#"{{"schemaVersion":1,"channel":"stable","version":"1.5.0","tagName":"v1.5.0","title":"PPL Server Release 1.5.0","mandatory":false,"minSupportedVersion":"1.2.0","notes":{{"ru":"Обновление со своего сервера","en":"Custom server update"}},"launcher":{{"name":"PPL-Launcher.exe","url":"https://updates.pepeland.net/v1.5.0/PPL-Launcher.exe","size":6800000,"sha256":"{}","thin":true}},"modpack":{{"name":"PPL-26.3-fabric.mrpack","url":"https://updates.pepeland.net/packs/r21.mrpack","size":129000000,"sha256":"{}","packVersion":"v2.0.751-ppl-26.3-r21"}}}}"#,
        fake_sha1, fake_sha2
    );
    let srv_man = match CustomServerUpdateProvider::parse_manifest_json(&custom_json) {
        Some(m) => m,
        None => return "FAIL CustomServerUpdateProvider parser failed".into(),
    };
    if srv_man.version != "1.5.0"
        || srv_man.provider_id != "custom-server"
        || srv_man.localized_notes(true) != "Обновление со своего сервера"
        || srv_man.localized_notes(false) != "Custom server update"
        || !srv_man.launcher.is_thin_binary
    {
        return "FAIL CustomServerUpdateProvider fields mismatch".into();
    }
    if CustomServerUpdateProvider::parse_manifest_json(&custom_json.replace("https://updates.pepeland.net/v1.5.0/", "http://updates.pepeland.net/v1.5.0/")).is_some() {
        return "FAIL CustomServerUpdateProvider accepted non-HTTPS URL".into();
    }

    let c_def = LauncherConfig::default();
    let mut c_srv = LauncherConfig::default();
    c_srv.update_provider = "custom".into();
    c_srv.update_manifest_url = "https://updates.pepeland.net/stable.json".into();
    if create_provider(&c_def).provider_id() != "github"
        || create_provider(&c_srv).provider_id() != "custom-server"
    {
        return "FAIL UpdateProviderFactory routing mismatch".into();
    }

    let rt = UpdateManifest::from_json(&srv_man.to_json());
    if rt.as_ref().map(|m| m.version.as_str()) != Some("1.5.0") {
        return "FAIL UpdateManifest roundtrip failed".into();
    }

    if format_size(7_549_747, true) != "7.2 МБ" || format_size(132_342_272, false) != "126.2 MB" {
        return format!("FAIL FormatSize mismatch: {}", format_size(7_549_747, true));
    }

    // Atomic swap & rollback test in a Cyrillic temp folder
    let test_dir = std::env::temp_dir().join(format!("ppl_upd_тест_{}", win32_util::unique_suffix()));
    let _ = fs::create_dir_all(&test_dir);
    let old_bin = test_dir.join("PPL-Launcher.exe");
    let new_bin = test_dir.join("PPL-Launcher.1.4.0.staged.exe");
    let swap_ok = (|| -> Result<(), String> {
        fs::write(&old_bin, make_synthetic_pe64(0x11)).map_err(|e| e.to_string())?;
        fs::write(&new_bin, make_synthetic_pe64(0x22)).map_err(|e| e.to_string())?;
        let old_sha = bootstrap::sha256_file_string(&old_bin);
        let new_sha = bootstrap::sha256_file_string(&new_bin);

        if apply_binary_swap_atomic(&new_bin, &old_bin, fake_sha1).is_ok()
            || bootstrap::sha256_file_string(&old_bin) != old_sha
        {
            return Err("Atomic swap did not reject mismatched SHA-256".into());
        }
        let bak = apply_binary_swap_atomic(&new_bin, &old_bin, &new_sha)?;
        if bootstrap::sha256_file_string(&old_bin) != new_sha
            || !bak.exists()
            || bootstrap::sha256_file_string(&bak) != old_sha
        {
            return Err("Atomic swap failed on Cyrillic path".into());
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&test_dir);
    if let Err(e) = swap_ok {
        return format!("FAIL {}", e);
    }

    format!(
        "PASS semver=OK githubProvider=OK customProvider=OK factory=OK roundtrip=OK atomicSwapCyrillic=OK current=v{}",
        APP_VERSION
    )
}
