//! Multi-account Microsoft Device Code OAuth + Windows DPAPI `auth.dat` storage.
//! 100% binary & JSON compatible with C# `MicrosoftAuth.cs` (`ProtectedData.Protect` CurrentUser),
//! including automatic migration from legacy single-account `auth.dat` to v2 multi-account list.

use crate::config::{LauncherConfig, DEFAULT_MICROSOFT_CLIENT_ID};
use crate::config_tune;
use crate::lang;
use crate::launcher;
use crate::win32_util;
use crate::winhttp;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct AuthAccount {
    pub username: String,
    pub uuid: String,
    pub access_token: String,
    pub refresh_token: String,
    pub has_java_license: bool,
    pub expires_unix: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct AuthAccountStore {
    pub schema_version: i32,
    pub active_uuid: String,
    pub accounts: Vec<AuthAccount>,
}

impl Default for AuthAccountStore {
    fn default() -> Self {
        Self {
            schema_version: 2,
            active_uuid: String::new(),
            accounts: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct DeviceCodeInfo {
    pub user_code: String,
    pub device_code: String,
    pub verification_uri: String,
    pub interval_sec: u32,
    pub expires_in_sec: u32,
}

pub fn auth_file_path() -> PathBuf {
    LauncherConfig::data_dir().join("auth.dat")
}

fn resolve_client_id(client_id: &str) -> String {
    let t = client_id.trim();
    if t.is_empty() || t == "00000000402b5328" {
        DEFAULT_MICROSOFT_CLIENT_ID.to_string()
    } else {
        t.to_string()
    }
}

pub fn is_expired(acc: &AuthAccount) -> bool {
    if acc.access_token.is_empty() || acc.expires_unix <= 0 {
        return true;
    }
    win32_util::utc_now_unix() >= acc.expires_unix
}

pub fn normalize_uuid_key(uuid: &str) -> String {
    let s = uuid.trim().to_ascii_lowercase();
    if s.is_empty() {
        return String::new();
    }
    if s.starts_with("nolicense:") {
        return s;
    }
    s.replace('-', "")
}

pub fn get_account_key(acc: &AuthAccount) -> String {
    let norm = normalize_uuid_key(&acc.uuid);
    if !norm.is_empty() {
        return norm;
    }
    let name = acc.username.trim().to_ascii_lowercase();
    if name.is_empty() {
        String::new()
    } else {
        format!("nolicense:{}", name)
    }
}

pub fn load_store() -> AuthAccountStore {
    load_store_from_file(&auth_file_path())
}

pub fn save_store(store: &mut AuthAccountStore) {
    save_store_to_file(&auth_file_path(), store, true);
}

pub fn get_active_account() -> Option<AuthAccount> {
    get_active_from_store(&load_store()).cloned()
}

pub fn add_or_update_account(acc: AuthAccount) -> AuthAccountStore {
    add_or_update_account_in_file(&auth_file_path(), acc, true)
}

pub fn set_active_account(uuid: &str) -> Option<AuthAccount> {
    set_active_account_in_file(&auth_file_path(), uuid, true)
}

pub fn remove_account(uuid: &str) -> Option<AuthAccount> {
    remove_account_in_file(&auth_file_path(), uuid, true)
}

pub fn sign_out_all() {
    sign_out_all_in_file(&auth_file_path(), true);
}

pub fn get_active_from_store(store: &AuthAccountStore) -> Option<&AuthAccount> {
    if store.accounts.is_empty() {
        return None;
    }
    let target = normalize_uuid_key(&store.active_uuid);
    if !target.is_empty() {
        if let Some(found) = store.accounts.iter().find(|a| get_account_key(a) == target) {
            return Some(found);
        }
    }
    store.accounts.first()
}

fn ensure_valid_active_uuid(store: &mut AuthAccountStore) {
    if store.accounts.is_empty() {
        store.active_uuid.clear();
        return;
    }
    let active = normalize_uuid_key(&store.active_uuid);
    if store.accounts.iter().any(|a| get_account_key(a) == active) {
        store.active_uuid = active;
    } else {
        store.active_uuid = get_account_key(&store.accounts[0]);
    }
}

fn parse_account_from_value(v: &Value) -> Option<AuthAccount> {
    let obj = v.as_object()?;
    let user = obj.get("Username").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
    let uuid = obj.get("Uuid").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
    let tok = obj.get("AccessToken").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let rtok = obj.get("RefreshToken").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let has_lic = obj.get("HasJavaLicense").and_then(|x| x.as_bool()).unwrap_or(false);
    let exp = obj.get("ExpiresUnix").and_then(|x| x.as_i64()).unwrap_or(0);
    if user.is_empty() && uuid.is_empty() && tok.is_empty() {
        return None;
    }
    Some(AuthAccount {
        username: user,
        uuid: normalize_uuid_key(&uuid),
        access_token: tok,
        refresh_token: rtok,
        has_java_license: has_lic,
        expires_unix: exp,
    })
}

pub fn load_store_from_file(path: &Path) -> AuthAccountStore {
    let mut empty = AuthAccountStore::default();
    let enc = match fs::read(path) {
        Ok(b) if !b.is_empty() => b,
        _ => return empty,
    };
    let dec = match win32_util::dpapi_unprotect(&enc) {
        Ok(d) => d,
        Err(_) => return empty,
    };
    let json_str = match String::from_utf8(dec) {
        Ok(s) => s,
        Err(_) => return empty,
    };
    let root: Value = match serde_json::from_str(&json_str) {
        Ok(v) => v,
        Err(_) => return empty,
    };
    let obj = match root.as_object() {
        Some(o) => o,
        None => return empty,
    };

    if let Some(arr) = obj.get("Accounts").and_then(|x| x.as_array()) {
        let mut store = AuthAccountStore {
            schema_version: obj.get("SchemaVersion").and_then(|x| x.as_i64()).unwrap_or(2).max(2) as i32,
            active_uuid: normalize_uuid_key(obj.get("ActiveUuid").and_then(|x| x.as_str()).unwrap_or("")),
            accounts: Vec::new(),
        };
        let mut seen = HashSet::new();
        for item in arr {
            if let Some(acc) = parse_account_from_value(item) {
                let k = get_account_key(&acc);
                if !k.is_empty() && seen.insert(k) {
                    store.accounts.push(acc);
                }
            }
        }
        ensure_valid_active_uuid(&mut store);
        return store;
    }

    // Automatic seamless migration from legacy single-account AuthAccount format
    if let Some(legacy) = parse_account_from_value(&root) {
        let k = get_account_key(&legacy);
        if !k.is_empty() {
            empty.schema_version = 2;
            empty.active_uuid = k;
            empty.accounts.push(legacy);
            save_store_to_file(path, &mut empty, false);
            return empty;
        }
    }
    empty
}

pub fn save_store_to_file(path: &Path, store: &mut AuthAccountStore, clear_launch_args_if_empty: bool) {
    if store.accounts.is_empty() {
        sign_out_all_in_file(path, clear_launch_args_if_empty);
        return;
    }
    store.schema_version = 2;
    ensure_valid_active_uuid(store);
    if let Ok(json) = serde_json::to_string(store) {
        if let Ok(enc) = win32_util::dpapi_protect(json.as_bytes()) {
            let _ = config_tune::atomic_write_bytes(path, &enc);
        }
    }
}

pub fn add_or_update_account_in_file(
    path: &Path,
    mut acc: AuthAccount,
    clear_launch_args_if_empty: bool,
) -> AuthAccountStore {
    let mut store = load_store_from_file(path);
    let key = get_account_key(&acc);
    if key.is_empty() {
        return store;
    }
    if !acc.uuid.trim().is_empty() {
        acc.uuid = normalize_uuid_key(&acc.uuid);
    }
    if let Some(existing) = store.accounts.iter_mut().find(|a| get_account_key(a) == key) {
        *existing = acc;
    } else {
        store.accounts.push(acc);
    }
    store.active_uuid = key;
    save_store_to_file(path, &mut store, clear_launch_args_if_empty);
    store
}

pub fn set_active_account_in_file(
    path: &Path,
    uuid: &str,
    clear_launch_args_if_empty: bool,
) -> Option<AuthAccount> {
    let mut store = load_store_from_file(path);
    if store.accounts.is_empty() {
        return None;
    }
    let key = normalize_uuid_key(uuid);
    if key.is_empty() {
        return get_active_from_store(&store).cloned();
    }
    if let Some(idx) = store.accounts.iter().position(|a| get_account_key(a) == key) {
        store.active_uuid = key;
        save_store_to_file(path, &mut store, clear_launch_args_if_empty);
        return Some(store.accounts[idx].clone());
    }
    get_active_from_store(&store).cloned()
}

pub fn remove_account_in_file(
    path: &Path,
    uuid: &str,
    clear_launch_args_if_empty: bool,
) -> Option<AuthAccount> {
    let mut store = load_store_from_file(path);
    if store.accounts.is_empty() {
        return None;
    }
    let key = normalize_uuid_key(uuid);
    let idx = match store.accounts.iter().position(|a| get_account_key(a) == key) {
        Some(i) => i,
        None => return get_active_from_store(&store).cloned(),
    };
    let was_active = normalize_uuid_key(&store.active_uuid) == key;
    store.accounts.remove(idx);

    if store.accounts.is_empty() {
        sign_out_all_in_file(path, clear_launch_args_if_empty);
        return None;
    }
    if was_active {
        let next_idx = if idx < store.accounts.len() { idx } else { 0 };
        store.active_uuid = get_account_key(&store.accounts[next_idx]);
    } else {
        ensure_valid_active_uuid(&mut store);
    }
    save_store_to_file(path, &mut store, clear_launch_args_if_empty);
    get_active_from_store(&store).cloned()
}

pub fn sign_out_all_in_file(path: &Path, clear_launch_args: bool) {
    let _ = fs::remove_file(path);
    if clear_launch_args {
        launcher::delete_launch_args_file();
    }
}

// ============================================================================
// Microsoft Device Code OAuth + Xbox Live + XSTS + Minecraft Services
// ============================================================================

pub fn parse_xbl_uhs_from_json(json_str: &str) -> String {
    let v: Value = match serde_json::from_str(json_str) {
        Ok(x) => x,
        Err(_) => return String::new(),
    };
    v.get("DisplayClaims")
        .and_then(|d| d.get("xui"))
        .and_then(|x| x.as_array())
        .and_then(|arr| arr.first())
        .and_then(|first| first.get("uhs"))
        .and_then(|u| u.as_str())
        .unwrap_or("")
        .to_string()
}

pub fn format_xsts_error(response_body: &str) -> String {
    let v: Value = serde_json::from_str(response_body).unwrap_or(Value::Null);
    let xerr = v.get("XErr").and_then(|x| x.as_i64()).unwrap_or(0);
    match xerr {
        2148916233 => lang::t(
            "У этого аккаунта Microsoft нет профиля Xbox. Создайте профиль на xbox.com и повторите вход.",
            "This Microsoft account has no Xbox profile. Create one at xbox.com and sign in again.",
        )
        .to_string(),
        2148916235 => lang::t(
            "Xbox Live недоступен в вашей стране или регионе.",
            "Xbox Live is not available in your country or region.",
        )
        .to_string(),
        2148916236 | 2148916237 => lang::t(
            "Требуется подтверждение возраста в аккаунте Xbox Live (проверьте настройки Microsoft).",
            "Adult age verification is required on this Xbox Live account.",
        )
        .to_string(),
        2148916238 => lang::t(
            "Это детский аккаунт Microsoft. Взрослый должен добавить его в семейную группу Microsoft (account.microsoft.com/family).",
            "This is a child Microsoft account. An adult must add it to a Microsoft Family group.",
        )
        .to_string(),
        code if code != 0 => {
            let msg = v.get("Message").and_then(|x| x.as_str()).unwrap_or("");
            if msg.is_empty() {
                format!("{}{})", lang::t("Ошибка Xbox Live XSTS (код ", "Xbox Live XSTS error (code "), code)
            } else {
                format!("{}{}): {}", lang::t("Ошибка Xbox Live XSTS (код ", "Xbox Live XSTS error (code "), code, msg)
            }
        }
        _ => format!(
            "{}{}",
            lang::t("Ошибка авторизации Xbox Live XSTS: ", "Xbox Live XSTS authorization error: "),
            truncate(response_body, 200)
        ),
    }
}

pub fn request_device_code(client_id: &str) -> Result<DeviceCodeInfo, String> {
    let cid = resolve_client_id(client_id);
    let resp = winhttp::post_form(
        "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode",
        &[("client_id", &cid), ("scope", "XboxLive.signin offline_access")],
        25_000,
    )
    .map_err(|e| format!("{}{}", lang::t("Не удалось связаться с Microsoft: ", "Failed to reach Microsoft: "), e))?;

    let body = resp.text();
    let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    let dc = v.get("device_code").and_then(|x| x.as_str()).unwrap_or("").to_string();
    if !resp.is_success() || dc.is_empty() {
        let desc = v.get("error_description").and_then(|x| x.as_str()).unwrap_or("");
        let err = v.get("error").and_then(|x| x.as_str()).unwrap_or("");
        let detail = if !desc.is_empty() { desc } else if !err.is_empty() { err } else { truncate(&body, 220) };
        return Err(format!("{}{}", lang::t("Ошибка Microsoft OAuth: ", "Microsoft OAuth error: "), detail));
    }

    let uri = v
        .get("verification_uri")
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("https://www.microsoft.com/link")
        .to_string();
    let interval = v.get("interval").and_then(|x| x.as_u64()).unwrap_or(5).max(2) as u32;
    let expires = v.get("expires_in").and_then(|x| x.as_u64()).unwrap_or(900).max(60) as u32;

    Ok(DeviceCodeInfo {
        user_code: v.get("user_code").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        device_code: dc,
        verification_uri: uri,
        interval_sec: interval,
        expires_in_sec: expires,
    })
}

pub fn poll_device_code(
    client_id: &str,
    dc: &DeviceCodeInfo,
    cancel: &AtomicBool,
) -> Result<AuthAccount, String> {
    if dc.device_code.is_empty() {
        return Err(lang::t("Неверный код устройства Microsoft.", "Invalid Microsoft device code.").into());
    }
    let cid = resolve_client_id(client_id);
    let mut interval_sec = dc.interval_sec.max(2) as u64;
    let max_wait = Duration::from_secs((dc.expires_in_sec as u64).min(900).max(60));
    let start = Instant::now();
    let mut transient_errors = 0u32;

    while start.elapsed() < max_wait {
        // Sleep in 200ms increments so Cancel responds immediately
        let sleep_end = Instant::now() + Duration::from_secs(interval_sec);
        while Instant::now() < sleep_end {
            if cancel.load(Ordering::Relaxed) {
                return Err("CANCELLED".into());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        if cancel.load(Ordering::Relaxed) {
            return Err("CANCELLED".into());
        }

        let resp = match winhttp::post_form(
            "https://login.microsoftonline.com/consumers/oauth2/v2.0/token",
            &[
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("client_id", &cid),
                ("device_code", &dc.device_code),
            ],
            25_000,
        ) {
            Ok(r) => r,
            Err(e) => {
                transient_errors += 1;
                if transient_errors > 3 {
                    return Err(format!("{}{}", lang::t("Сетевая ошибка при входе в Microsoft: ", "Network error during Microsoft sign-in: "), e));
                }
                continue;
            }
        };

        if resp.status >= 500 {
            transient_errors += 1;
            if transient_errors > 3 {
                return Err(format!(
                    "{}{}).",
                    lang::t("Сервер Microsoft временно недоступен (HTTP ", "Microsoft server is temporarily unavailable (HTTP "),
                    resp.status
                ));
            }
            continue;
        }
        transient_errors = 0;

        let body = resp.text();
        let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let access_tok = v.get("access_token").and_then(|x| x.as_str()).unwrap_or("");
        if resp.is_success() && !access_tok.is_empty() {
            let refresh_tok = v.get("refresh_token").and_then(|x| x.as_str()).unwrap_or("");
            let acc = exchange_for_minecraft(access_tok, refresh_tok)?;
            add_or_update_account(acc.clone());
            return Ok(acc);
        }

        let err = v.get("error").and_then(|x| x.as_str()).unwrap_or("");
        match err {
            "authorization_pending" => continue,
            "slow_down" => {
                interval_sec += 5;
                continue;
            }
            "authorization_declined" => {
                return Err(lang::t("Вы отклонили вход в аккаунт Microsoft.", "You declined the Microsoft sign-in.").into());
            }
            "expired_token" => {
                return Err(lang::t("Срок действия кода истёк. Нажмите «Войти» и попробуйте снова.", "The sign-in code expired. Click 'Sign in' to try again.").into());
            }
            "access_denied" => {
                return Err(lang::t("Доступ запрещён при авторизации Microsoft.", "Access was denied during Microsoft authorization.").into());
            }
            _ => {
                let desc = v.get("error_description").and_then(|x| x.as_str()).unwrap_or("");
                let detail = if !desc.is_empty() { desc.to_string() } else if !err.is_empty() { err.to_string() } else { format!("HTTP {}", resp.status) };
                return Err(format!("{}{}", lang::t("Ошибка входа Microsoft: ", "Microsoft sign-in error: "), detail));
            }
        }
    }

    Err(lang::t("Время входа истекло. Попробуйте снова.", "Sign-in timed out. Please try again.").into())
}

pub fn refresh_account(client_id: &str, acc: &AuthAccount) -> Result<AuthAccount, String> {
    if acc.refresh_token.is_empty() {
        return Err(lang::t("Сессия истекла. Войдите через Microsoft заново.", "Session expired. Please sign in with Microsoft again.").into());
    }
    let cid = resolve_client_id(client_id);
    let resp = winhttp::post_form(
        "https://login.microsoftonline.com/consumers/oauth2/v2.0/token",
        &[
            ("client_id", &cid),
            ("grant_type", "refresh_token"),
            ("refresh_token", &acc.refresh_token),
            ("scope", "XboxLive.signin offline_access"),
        ],
        25_000,
    )?;
    let body = resp.text();
    let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    let ms_tok = v.get("access_token").and_then(|x| x.as_str()).unwrap_or("");
    if !resp.is_success() || ms_tok.is_empty() {
        let err = v.get("error").and_then(|x| x.as_str()).unwrap_or("");
        let desc = v.get("error_description").and_then(|x| x.as_str()).unwrap_or("");
        let mut detail = if !err.is_empty() { err.to_string() } else { format!("HTTP {}", resp.status) };
        if !desc.is_empty() {
            detail.push_str(" — ");
            detail.push_str(truncate(desc, 140));
        }
        return Err(format!(
            "{}{}",
            lang::t("Не удалось обновить сессию Microsoft (войдите заново): ", "Failed to refresh Microsoft session (please sign in again): "),
            detail
        ));
    }
    let new_ref = v
        .get("refresh_token")
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(&acc.refresh_token);
    let refreshed = exchange_for_minecraft(ms_tok, new_ref)?;
    add_or_update_account(refreshed.clone());
    Ok(refreshed)
}

fn exchange_for_minecraft(ms_access_token: &str, refresh_token: &str) -> Result<AuthAccount, String> {
    // 1. Xbox Live User Authenticate
    let xbl_req = json!({
        "Properties": {
            "AuthMethod": "RPS",
            "SiteName": "user.auth.xboxlive.com",
            "RpsTicket": format!("d={}", ms_access_token)
        },
        "RelyingParty": "http://auth.xboxlive.com",
        "TokenType": "JWT"
    });
    let xbl_raw = winhttp::post_json("https://user.auth.xboxlive.com/user/authenticate", &xbl_req.to_string(), 25_000)?;
    let xbl_body = xbl_raw.text();
    if !xbl_raw.is_success() {
        return Err(format!(
            "{}{}): {}",
            lang::t("Ошибка входа Xbox Live (HTTP ", "Xbox Live sign-in error (HTTP "),
            xbl_raw.status,
            truncate(&xbl_body, 200)
        ));
    }
    let xbl_v: Value = serde_json::from_str(&xbl_body).unwrap_or(Value::Null);
    let xbl_tok = xbl_v.get("Token").and_then(|x| x.as_str()).unwrap_or("");
    let uhs = parse_xbl_uhs_from_json(&xbl_body);
    if xbl_tok.is_empty() || uhs.is_empty() {
        return Err(lang::t("Неверный ответ Xbox Live (отсутствует Token или uhs).", "Invalid Xbox Live response (missing Token or uhs).").into());
    }

    // 2. XSTS Authorize
    let xsts_req = json!({
        "Properties": {
            "SandboxId": "RETAIL",
            "UserTokens": [xbl_tok]
        },
        "RelyingParty": "rp://api.minecraftservices.com/",
        "TokenType": "JWT"
    });
    let xsts_raw = winhttp::post_json("https://xsts.auth.xboxlive.com/xsts/authorize", &xsts_req.to_string(), 25_000)?;
    let xsts_body = xsts_raw.text();
    if !xsts_raw.is_success() {
        return Err(format_xsts_error(&xsts_body));
    }
    let xsts_v: Value = serde_json::from_str(&xsts_body).unwrap_or(Value::Null);
    let xsts_tok = xsts_v.get("Token").and_then(|x| x.as_str()).unwrap_or("");
    if xsts_tok.is_empty() {
        return Err(lang::t("Неверный ответ XSTS (отсутствует Token).", "Invalid XSTS response (missing Token).").into());
    }

    // 3. Minecraft Services login_with_xbox
    let mc_req = json!({
        "identityToken": format!("XBL3.0 x={};{}", uhs, xsts_tok)
    });
    let mc_raw = winhttp::post_json("https://api.minecraftservices.com/authentication/login_with_xbox", &mc_req.to_string(), 25_000)?;
    let mc_body = mc_raw.text();
    if !mc_raw.is_success() {
        return Err(format!(
            "{}{}): {}",
            lang::t("Ошибка входа Minecraft Services (HTTP ", "Minecraft Services login error (HTTP "),
            mc_raw.status,
            truncate(&mc_body, 200)
        ));
    }
    let mc_v: Value = serde_json::from_str(&mc_body).unwrap_or(Value::Null);
    let mc_tok = mc_v.get("access_token").and_then(|x| x.as_str()).unwrap_or("").to_string();
    if mc_tok.is_empty() {
        return Err(lang::t("Неверный ответ Minecraft Services (нет access_token).", "Invalid Minecraft Services response (missing access_token).").into());
    }
    let expires_in = mc_v.get("expires_in").and_then(|x| x.as_i64()).unwrap_or(86400);
    let valid_for = (expires_in - 300).max(60);

    // 4. Fetch profile (ONLY HTTP 404 means no license!)
    let auth_hdr = format!("Bearer {}", mc_tok);
    let prof_resp = winhttp::request(
        "GET",
        "https://api.minecraftservices.com/minecraft/profile",
        &[("Authorization", &auth_hdr), ("Accept", "application/json")],
        None,
        25_000,
        2 * 1024 * 1024,
        true,
    )?;

    let mut acc = AuthAccount {
        username: String::new(),
        uuid: String::new(),
        access_token: mc_tok,
        refresh_token: refresh_token.to_string(),
        has_java_license: false,
        expires_unix: win32_util::utc_now_unix() + valid_for,
    };

    if prof_resp.is_success() {
        let prof_v: Value = serde_json::from_str(&prof_resp.text()).unwrap_or(Value::Null);
        let id = prof_v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let name = prof_v.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
        if id.is_empty() {
            return Err(lang::t("Сервер Minecraft вернул пустой профиль.", "Minecraft server returned an empty profile.").into());
        }
        acc.has_java_license = true;
        acc.uuid = normalize_uuid_key(&id);
        acc.username = if name.is_empty() { "Player".into() } else { name };
        return Ok(acc);
    }

    if prof_resp.status == 404 {
        acc.has_java_license = false;
        acc.username = "NoLicense".into();
        return Ok(acc);
    }
    if prof_resp.status == 429 {
        return Err(lang::t(
            "Слишком много запросов к Minecraft Services (HTTP 429). Подождите минуту и попробуйте снова.",
            "Too many requests to Minecraft Services (HTTP 429). Wait a minute and try again.",
        )
        .into());
    }
    Err(format!(
        "{}{}{}",
        lang::t("Не удалось проверить профиль Minecraft (HTTP ", "Failed to verify Minecraft profile (HTTP "),
        prof_resp.status,
        lang::t("). Попробуйте позже.", "). Please try again later.")
    ))
}

fn truncate(s: &str, max_chars: usize) -> &str {
    if s.len() <= max_chars {
        return s;
    }
    let mut end = max_chars;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

// ============================================================================
// Self-Test (Multi-Account DPAPI + Legacy 1-Account Migration + Zero Leak)
// ============================================================================

pub fn self_test_multi_account() -> String {
    let tmp_dir = std::env::temp_dir().join(format!("ppl_auth_test_{}", win32_util::unique_suffix()));
    let _ = fs::create_dir_all(&tmp_dir);
    let auth_path = tmp_dir.join("auth.dat");

    let res = (|| -> Result<String, String> {
        let secret_tok1 = "SECRET_ACCESS_TOKEN_ALPHA_998877";
        let secret_ref1 = "SECRET_REFRESH_TOKEN_ALPHA_112233";
        let legacy_acc = AuthAccount {
            username: "LegacyHero".into(),
            uuid: "11111111-2222-3333-4444-555555555555".into(),
            access_token: secret_tok1.into(),
            refresh_token: secret_ref1.into(),
            has_java_license: true,
            expires_unix: win32_util::utc_now_unix() + 3600,
        };
        let legacy_json = serde_json::to_string(&legacy_acc).map_err(|e| e.to_string())?;
        let legacy_enc = win32_util::dpapi_protect(legacy_json.as_bytes())?;
        fs::write(&auth_path, &legacy_enc).map_err(|e| e.to_string())?;

        let raw_ascii = String::from_utf8_lossy(&legacy_enc);
        if raw_ascii.contains(secret_tok1) || raw_ascii.contains(secret_ref1) {
            return Err("FAIL plaintext token leaked into legacy auth.dat".into());
        }

        // Seamless migration on first load
        let s1 = load_store_from_file(&auth_path);
        if s1.schema_version != 2
            || s1.accounts.len() != 1
            || s1.accounts[0].username != "LegacyHero"
            || s1.accounts[0].access_token != secret_tok1
            || s1.accounts[0].refresh_token != secret_ref1
            || s1.active_uuid != "11111111222233334444555555555555"
        {
            return Err("FAIL legacy auth.dat migration failed".into());
        }

        let mig_bytes = fs::read(&auth_path).map_err(|e| e.to_string())?;
        if String::from_utf8_lossy(&mig_bytes).contains(secret_tok1) {
            return Err("FAIL plaintext token leaked into migrated auth.dat".into());
        }
        let mig_plain = String::from_utf8(win32_util::dpapi_unprotect(&mig_bytes)?).map_err(|e| e.to_string())?;
        if !mig_plain.contains("\"Accounts\"") {
            return Err("FAIL migrated auth.dat not persisted in v2 multi-account format".into());
        }

        // Add 2nd and 3rd accounts
        let acc2 = AuthAccount {
            username: "BuilderTwo".into(),
            uuid: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
            access_token: "SECRET_TOK_BETA".into(),
            refresh_token: "SECRET_REF_BETA".into(),
            has_java_license: true,
            expires_unix: win32_util::utc_now_unix() + 7200,
        };
        let acc3 = AuthAccount {
            username: "RedstoneThree".into(),
            uuid: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into(),
            access_token: "SECRET_TOK_GAMMA".into(),
            refresh_token: "SECRET_REF_GAMMA".into(),
            has_java_license: true,
            expires_unix: win32_util::utc_now_unix() + 7200,
        };
        add_or_update_account_in_file(&auth_path, acc2.clone(), false);
        let s3 = add_or_update_account_in_file(&auth_path, acc3.clone(), false);
        if s3.accounts.len() != 3 || get_active_from_store(&s3).map(|a| a.username.as_str()) != Some("RedstoneThree") {
            return Err("FAIL adding multi-accounts failed".into());
        }

        // Dedup by UUID
        let acc1_upd = AuthAccount {
            username: "LegacyHeroRenamed".into(),
            uuid: "11111111-2222-3333-4444-555555555555".to_ascii_uppercase(),
            access_token: "SECRET_TOK_ALPHA_V2".into(),
            refresh_token: "SECRET_REF_ALPHA_V2".into(),
            has_java_license: true,
            expires_unix: win32_util::utc_now_unix() + 9000,
        };
        let s_dedup = add_or_update_account_in_file(&auth_path, acc1_upd.clone(), false);
        if s_dedup.accounts.len() != 3
            || s_dedup.accounts[0].username != "LegacyHeroRenamed"
            || s_dedup.accounts[0].access_token != "SECRET_TOK_ALPHA_V2"
            || get_active_from_store(&s_dedup).map(|a| a.username.as_str()) != Some("LegacyHeroRenamed")
        {
            return Err("FAIL UUID deduplication failed".into());
        }

        // Switch active profile
        let switched = set_active_account_in_file(&auth_path, &acc2.uuid, false);
        if switched.as_ref().map(|a| a.username.as_str()) != Some("BuilderTwo") {
            return Err("FAIL SetActiveAccount failed".into());
        }

        // Remove active -> auto fallback
        let after_rem = remove_account_in_file(&auth_path, &acc2.uuid, false);
        let after_store = load_store_from_file(&auth_path);
        if after_store.accounts.len() != 2 || after_rem.as_ref().map(|a| a.username.as_str()) != Some("RedstoneThree") {
            return Err("FAIL RemoveAccount active fallback failed".into());
        }

        // Remove remaining -> auth.dat deleted cleanly
        remove_account_in_file(&auth_path, &acc3.uuid, false);
        let last_rem = remove_account_in_file(&auth_path, &acc1_upd.uuid, false);
        if last_rem.is_some() || auth_path.exists() {
            return Err("FAIL removing last account did not clean up auth.dat".into());
        }

        Ok("PASS migration=OK dpapiNoLeak=OK add=3 dedup=OK switch=OK removeFallback=OK cleanup=OK".into())
    })();

    let _ = fs::remove_dir_all(&tmp_dir);
    match res {
        Ok(s) => s,
        Err(e) => e,
    }
}
