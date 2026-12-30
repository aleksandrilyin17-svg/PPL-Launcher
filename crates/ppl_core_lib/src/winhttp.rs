//! Pure Win32 WinHTTP (`winhttp.dll`) HTTPS/HTTP client.
//! Uses native Windows 10/11 Schannel TLS 1.2/1.3, automatic system proxy,
//! GZip/Deflate decompression, bounded reads, strict HTTPS redirect verification,
//! and zero third-party C TLS libraries.

use crate::win32_util::{to_wide_null, wide_slice_to_string};
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

type HINTERNET = *mut std::ffi::c_void;

const WINHTTP_ACCESS_TYPE_DEFAULT_PROXY: u32 = 0;
const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
const WINHTTP_ADDREQ_FLAG_ADD: u32 = 0x2000_0000;
const WINHTTP_ADDREQ_FLAG_REPLACE: u32 = 0x8000_0000;

const WINHTTP_OPTION_REDIRECT_POLICY: u32 = 88;
const WINHTTP_OPTION_REDIRECT_POLICY_NEVER: u32 = 0;
const WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP: u32 = 1;
const WINHTTP_OPTION_SECURITY_FLAGS: u32 = 31;
const WINHTTP_OPTION_SECURE_PROTOCOLS: u32 = 84;
const WINHTTP_OPTION_DECOMPRESSION: u32 = 118;
const WINHTTP_DECOMPRESSION_FLAG_ALL: u32 = 0x0000_0003;
const WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2: u32 = 0x0000_0800;
const WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3: u32 = 0x0000_2000;

const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
const WINHTTP_QUERY_CONTENT_LENGTH: u32 = 5;
const WINHTTP_QUERY_LOCATION: u32 = 33;
const WINHTTP_QUERY_ETAG: u32 = 54;
const WINHTTP_QUERY_CUSTOM: u32 = 65535;
const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;

#[repr(C)]
struct URL_COMPONENTSW {
    dw_struct_size: u32,
    lpsz_scheme: *mut u16,
    dw_scheme_length: u32,
    n_scheme: i32,
    lpsz_host_name: *mut u16,
    dw_host_name_length: u32,
    n_port: u16,
    lpsz_user_name: *mut u16,
    dw_user_name_length: u32,
    lpsz_password: *mut u16,
    dw_password_length: u32,
    lpsz_url_path: *mut u16,
    dw_url_path_length: u32,
    lpsz_extra_info: *mut u16,
    dw_extra_info_length: u32,
}

#[link(name = "winhttp")]
extern "system" {
    fn WinHttpOpen(
        psz_agent: *const u16,
        dw_access_type: u32,
        psz_proxy: *const u16,
        psz_proxy_bypass: *const u16,
        dw_flags: u32,
    ) -> HINTERNET;
    fn WinHttpCloseHandle(h_internet: HINTERNET) -> i32;
    fn WinHttpSetTimeouts(
        h_internet: HINTERNET,
        n_resolve: i32,
        n_connect: i32,
        n_send: i32,
        n_receive: i32,
    ) -> i32;
    fn WinHttpSetOption(
        h_internet: HINTERNET,
        dw_option: u32,
        lp_buffer: *const std::ffi::c_void,
        dw_buffer_length: u32,
    ) -> i32;
    fn WinHttpCrackUrl(
        pwsz_url: *const u16,
        dw_url_length: u32,
        dw_flags: u32,
        lp_url_components: *mut URL_COMPONENTSW,
    ) -> i32;
    fn WinHttpConnect(
        h_session: HINTERNET,
        pswz_server_name: *const u16,
        n_server_port: u16,
        dw_reserved: u32,
    ) -> HINTERNET;
    fn WinHttpOpenRequest(
        h_connect: HINTERNET,
        pwsz_verb: *const u16,
        pwsz_object_name: *const u16,
        pwsz_version: *const u16,
        pwsz_referrer: *const u16,
        ppwsz_accept_types: *const *const u16,
        dw_flags: u32,
    ) -> HINTERNET;
    fn WinHttpAddRequestHeaders(
        h_request: HINTERNET,
        lpsz_headers: *const u16,
        dw_headers_length: u32,
        dw_modifiers: u32,
    ) -> i32;
    fn WinHttpSendRequest(
        h_request: HINTERNET,
        lpsz_headers: *const u16,
        dw_headers_length: u32,
        lp_optional: *const u8,
        dw_optional_length: u32,
        dw_total_length: u32,
        dw_context: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(h_request: HINTERNET, lp_reserved: *mut std::ffi::c_void) -> i32;
    fn WinHttpQueryHeaders(
        h_request: HINTERNET,
        dw_info_level: u32,
        pwsz_name: *const u16,
        lp_buffer: *mut std::ffi::c_void,
        lpdw_buffer_length: *mut u32,
        lpdw_index: *mut u32,
    ) -> i32;
    fn WinHttpReadData(
        h_request: HINTERNET,
        lp_buffer: *mut u8,
        dw_number_of_bytes_to_read: u32,
        lpdw_number_of_bytes_read: *mut u32,
    ) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetLastError() -> u32;
}

struct HandleGuard(HINTERNET);
impl Drop for HandleGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub body: Vec<u8>,
    pub etag: String,
    pub location: String,
    pub content_length: Option<u64>,
    pub rate_limit_reset: Option<i64>,
}

impl HttpResponse {
    pub fn is_success(&self) -> bool {
        self.status >= 200 && self.status < 300
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

pub struct ParsedUrl {
    pub is_https: bool,
    pub host: String,
    pub port: u16,
    pub path_and_query: String,
}

pub fn is_valid_https_url(url: &str) -> bool {
    match parse_url(url) {
        Ok(u) => u.is_https && !u.host.is_empty(),
        Err(_) => false,
    }
}

pub fn is_allowed_http_url(url: &str) -> bool {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://")
        || trimmed.starts_with("http://")
        || trimmed.starts_with("HTTPS://")
        || trimmed.starts_with("HTTP://"))
    {
        return false;
    }
    parse_url(trimmed).map(|u| !u.host.is_empty()).unwrap_or(false)
}

pub fn parse_url(url: &str) -> Result<ParsedUrl, String> {
    let wide = to_wide_null(url.trim());
    let mut scheme = vec![0u16; 32];
    let mut host = vec![0u16; 512];
    let mut path = vec![0u16; 2048];
    let mut extra = vec![0u16; 2048];

    let mut comp = URL_COMPONENTSW {
        dw_struct_size: std::mem::size_of::<URL_COMPONENTSW>() as u32,
        lpsz_scheme: scheme.as_mut_ptr(),
        dw_scheme_length: scheme.len() as u32,
        n_scheme: 0,
        lpsz_host_name: host.as_mut_ptr(),
        dw_host_name_length: host.len() as u32,
        n_port: 0,
        lpsz_user_name: ptr::null_mut(),
        dw_user_name_length: 0,
        lpsz_password: ptr::null_mut(),
        dw_password_length: 0,
        lpsz_url_path: path.as_mut_ptr(),
        dw_url_path_length: path.len() as u32,
        lpsz_extra_info: extra.as_mut_ptr(),
        dw_extra_info_length: extra.len() as u32,
    };

    let ok = unsafe { WinHttpCrackUrl(wide.as_ptr(), (wide.len() - 1) as u32, 0, &mut comp) };
    if ok == 0 {
        return Err(format!("Invalid URL: {}", url));
    }

    let scheme_s = wide_slice_to_string(&scheme[..comp.dw_scheme_length as usize]).to_ascii_lowercase();
    let is_https = match scheme_s.as_str() {
        "https" => true,
        "http" => false,
        _ => return Err(format!("Unsupported URL scheme: {}", scheme_s)),
    };
    let host_s = wide_slice_to_string(&host[..comp.dw_host_name_length as usize]);
    if host_s.is_empty() {
        return Err("Empty URL host".into());
    }
    let path_s = wide_slice_to_string(&path[..comp.dw_url_path_length as usize]);
    let extra_s = wide_slice_to_string(&extra[..comp.dw_extra_info_length as usize]);
    let mut pq = if path_s.is_empty() { "/".to_string() } else { path_s };
    pq.push_str(&extra_s);

    Ok(ParsedUrl {
        is_https,
        host: host_s,
        port: if comp.n_port == 0 { if is_https { 443 } else { 80 } } else { comp.n_port },
        path_and_query: pq,
    })
}

fn open_session(timeout_ms: u32, allow_decompression: bool) -> Result<HandleGuard, String> {
    let ua = to_wide_null(concat!("PPL-Launcher/", env!("CARGO_PKG_VERSION")));
    let mut h = unsafe {
        WinHttpOpen(
            ua.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            ptr::null(),
            ptr::null(),
            0,
        )
    };
    if h.is_null() {
        h = unsafe {
            WinHttpOpen(
                ua.as_ptr(),
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                ptr::null(),
                ptr::null(),
                0,
            )
        };
    }
    if h.is_null() {
        return Err(format!("WinHttpOpen failed (Win32={})", unsafe { GetLastError() }));
    }
    let guard = HandleGuard(h);
    let t = timeout_ms.max(1000) as i32;
    unsafe {
        WinHttpSetTimeouts(guard.0, t.min(15_000), t.min(20_000), t, t);
        // Enable TLS 1.2 + TLS 1.3 (falls back silently if OS < Win11 for TLS 1.3 flag)
        let mut protos = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3;
        if WinHttpSetOption(
            guard.0,
            WINHTTP_OPTION_SECURE_PROTOCOLS,
            &protos as *const u32 as *const _,
            4,
        ) == 0
        {
            protos = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2;
            WinHttpSetOption(
                guard.0,
                WINHTTP_OPTION_SECURE_PROTOCOLS,
                &protos as *const u32 as *const _,
                4,
            );
        }
        if allow_decompression {
            let decomp = WINHTTP_DECOMPRESSION_FLAG_ALL;
            let _ = WinHttpSetOption(
                guard.0,
                WINHTTP_OPTION_DECOMPRESSION,
                &decomp as *const u32 as *const _,
                4,
            );
        }
    }
    Ok(guard)
}

fn query_header_u32(hreq: HINTERNET, query: u32) -> Option<u32> {
    let mut val = 0u32;
    let mut len = 4u32;
    let ok = unsafe {
        WinHttpQueryHeaders(
            hreq,
            query | WINHTTP_QUERY_FLAG_NUMBER,
            ptr::null(),
            &mut val as *mut u32 as *mut _,
            &mut len,
            ptr::null_mut(),
        )
    };
    if ok != 0 { Some(val) } else { None }
}

fn query_header_string(hreq: HINTERNET, query: u32, custom_name: Option<&str>) -> String {
    let custom_w = custom_name.map(to_wide_null);
    let name_ptr = custom_w.as_ref().map(|v| v.as_ptr()).unwrap_or(ptr::null());
    let mut cb = 0u32;
    unsafe {
        WinHttpQueryHeaders(hreq, query, name_ptr, ptr::null_mut(), &mut cb, ptr::null_mut());
    }
    if cb == 0 || cb > 65536 {
        return String::new();
    }
    let mut buf = vec![0u16; (cb as usize / 2) + 2];
    let ok = unsafe {
        WinHttpQueryHeaders(
            hreq,
            query,
            name_ptr,
            buf.as_mut_ptr() as *mut _,
            &mut cb,
            ptr::null_mut(),
        )
    };
    if ok != 0 {
        wide_slice_to_string(&buf).trim().to_string()
    } else {
        String::new()
    }
}

pub fn request(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    timeout_ms: u32,
    max_response_bytes: usize,
    follow_redirects: bool,
) -> Result<HttpResponse, String> {
    let parsed = parse_url(url)?;
    let session = open_session(timeout_ms, true)?;

    let host_w = to_wide_null(&parsed.host);
    let hconn = unsafe { WinHttpConnect(session.0, host_w.as_ptr(), parsed.port, 0) };
    if hconn.is_null() {
        return Err(format!("WinHttpConnect failed (Win32={})", unsafe { GetLastError() }));
    }
    let conn = HandleGuard(hconn);

    let verb_w = to_wide_null(method);
    let path_w = to_wide_null(&parsed.path_and_query);
    let flags = if parsed.is_https { WINHTTP_FLAG_SECURE } else { 0 };
    let hreq = unsafe {
        WinHttpOpenRequest(
            conn.0,
            verb_w.as_ptr(),
            path_w.as_ptr(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            flags,
        )
    };
    if hreq.is_null() {
        return Err(format!("WinHttpOpenRequest failed (Win32={})", unsafe { GetLastError() }));
    }
    let req = HandleGuard(hreq);

    unsafe {
        let policy = if follow_redirects {
            WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP
        } else {
            WINHTTP_OPTION_REDIRECT_POLICY_NEVER
        };
        let _ = WinHttpSetOption(
            req.0,
            WINHTTP_OPTION_REDIRECT_POLICY,
            &policy as *const u32 as *const _,
            4,
        );
        let _ = WINHTTP_OPTION_SECURITY_FLAGS; // keep strict default certificate validation!
    }

    for (k, v) in headers {
        let line = format!("{}: {}\r\n", k, v);
        let w = to_wide_null(&line);
        unsafe {
            WinHttpAddRequestHeaders(
                req.0,
                w.as_ptr(),
                (w.len() - 1) as u32,
                WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
            );
        }
    }

    let (opt_ptr, opt_len) = match body {
        Some(b) if !b.is_empty() => (b.as_ptr(), b.len() as u32),
        _ => (ptr::null(), 0u32),
    };
    let sent = unsafe { WinHttpSendRequest(req.0, ptr::null(), 0, opt_ptr, opt_len, opt_len, 0) };
    if sent == 0 {
        return Err(format!("WinHttpSendRequest failed (Win32={})", unsafe { GetLastError() }));
    }
    let recvd = unsafe { WinHttpReceiveResponse(req.0, ptr::null_mut()) };
    if recvd == 0 {
        return Err(format!("WinHttpReceiveResponse failed (Win32={})", unsafe { GetLastError() }));
    }

    let status = query_header_u32(req.0, WINHTTP_QUERY_STATUS_CODE).unwrap_or(0) as u16;
    let etag = query_header_string(req.0, WINHTTP_QUERY_ETAG, None);
    let location = query_header_string(req.0, WINHTTP_QUERY_LOCATION, None);
    let cl_str = query_header_string(req.0, WINHTTP_QUERY_CONTENT_LENGTH, None);
    let content_length = cl_str.parse::<u64>().ok();
    let rl_str = query_header_string(req.0, WINHTTP_QUERY_CUSTOM, Some("X-RateLimit-Reset"));
    let rate_limit_reset = rl_str.parse::<i64>().ok();

    if let Some(cl) = content_length {
        if cl > max_response_bytes as u64 {
            return Err(format!("Response exceeds maximum allowed size ({} B)", max_response_bytes));
        }
    }

    let mut out = Vec::new();
    if status != 304 && status != 204 {
        let mut buf = [0u8; 16384];
        loop {
            let mut read = 0u32;
            let ok = unsafe { WinHttpReadData(req.0, buf.as_mut_ptr(), buf.len() as u32, &mut read) };
            if ok == 0 {
                return Err(format!("WinHttpReadData failed (Win32={})", unsafe { GetLastError() }));
            }
            if read == 0 {
                break;
            }
            if out.len().saturating_add(read as usize) > max_response_bytes {
                return Err(format!("Response stream exceeds maximum allowed size ({} B)", max_response_bytes));
            }
            out.extend_from_slice(&buf[..read as usize]);
        }
    }

    Ok(HttpResponse {
        status,
        body: out,
        etag,
        location,
        content_length,
        rate_limit_reset,
    })
}

pub fn get_text(url: &str, timeout_ms: u32) -> Result<String, String> {
    let resp = request("GET", url, &[], None, timeout_ms, 16 * 1024 * 1024, true)?;
    if !resp.is_success() {
        return Err(format!("HTTP {} for {}", resp.status, url));
    }
    Ok(resp.text())
}

pub fn get_bytes(url: &str, timeout_ms: u32, max_bytes: usize) -> Result<Vec<u8>, String> {
    let resp = request("GET", url, &[], None, timeout_ms, max_bytes, true)?;
    if !resp.is_success() {
        return Err(format!("HTTP {} for {}", resp.status, url));
    }
    Ok(resp.body)
}

pub fn post_json(url: &str, json_body: &str, timeout_ms: u32) -> Result<HttpResponse, String> {
    request(
        "POST",
        url,
        &[
            ("Content-Type", "application/json"),
            ("Accept", "application/json"),
        ],
        Some(json_body.as_bytes()),
        timeout_ms,
        4 * 1024 * 1024,
        true,
    )
}

pub fn post_form(url: &str, pairs: &[(&str, &str)], timeout_ms: u32) -> Result<HttpResponse, String> {
    let mut encoded = String::new();
    for (i, (k, v)) in pairs.iter().enumerate() {
        if i > 0 {
            encoded.push('&');
        }
        encoded.push_str(&url_encode_component(k));
        encoded.push('=');
        encoded.push_str(&url_encode_component(v));
    }
    request(
        "POST",
        url,
        &[
            ("Content-Type", "application/x-www-form-urlencoded"),
            ("Accept", "application/json"),
        ],
        Some(encoded.as_bytes()),
        timeout_ms,
        4 * 1024 * 1024,
        true,
    )
}

pub fn url_encode_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        let safe = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if safe {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// Streams an HTTP/HTTPS download directly to `dst_path` with strict optional HTTPS-only redirect
/// verification, max byte limit, live progress callback `(downloaded, total, bytes_per_sec)`, and cancel flag.
pub fn download_to_file_bounded<F>(
    initial_url: &str,
    dst_path: &Path,
    https_only: bool,
    expected_size_hint: u64,
    max_bytes: u64,
    timeout_ms: u32,
    cancel: Option<&AtomicBool>,
    mut on_progress: F,
) -> Result<u64, String>
where
    F: FnMut(u64, u64, f64),
{
    if expected_size_hint > max_bytes {
        return Err(format!("Artifact exceeds maximum allowed size ({} B)", max_bytes));
    }

    let mut current_url = initial_url.trim().to_string();
    let session = open_session(timeout_ms, false)?;

    // Follow up to 6 redirects manually so every single hop is checked when https_only == true
    for hop in 0..=6 {
        if let Some(c) = cancel {
            if c.load(Ordering::Relaxed) {
                return Err("CANCELLED".into());
            }
        }
        let parsed = parse_url(&current_url)?;
        if https_only && !parsed.is_https {
            return Err(format!("Blocked non-HTTPS download or redirect URL: {}", current_url));
        }

        let host_w = to_wide_null(&parsed.host);
        let hconn = unsafe { WinHttpConnect(session.0, host_w.as_ptr(), parsed.port, 0) };
        if hconn.is_null() {
            return Err(format!("WinHttpConnect failed (Win32={})", unsafe { GetLastError() }));
        }
        let conn = HandleGuard(hconn);

        let verb_w = to_wide_null("GET");
        let path_w = to_wide_null(&parsed.path_and_query);
        let flags = if parsed.is_https { WINHTTP_FLAG_SECURE } else { 0 };
        let hreq = unsafe {
            WinHttpOpenRequest(
                conn.0,
                verb_w.as_ptr(),
                path_w.as_ptr(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                flags,
            )
        };
        if hreq.is_null() {
            return Err(format!("WinHttpOpenRequest failed (Win32={})", unsafe { GetLastError() }));
        }
        let req = HandleGuard(hreq);

        unsafe {
            let policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
            let _ = WinHttpSetOption(
                req.0,
                WINHTTP_OPTION_REDIRECT_POLICY,
                &policy as *const u32 as *const _,
                4,
            );
        }

        let sent = unsafe { WinHttpSendRequest(req.0, ptr::null(), 0, ptr::null(), 0, 0, 0) };
        if sent == 0 {
            return Err(format!("WinHttpSendRequest failed (Win32={})", unsafe { GetLastError() }));
        }
        let recvd = unsafe { WinHttpReceiveResponse(req.0, ptr::null_mut()) };
        if recvd == 0 {
            return Err(format!("WinHttpReceiveResponse failed (Win32={})", unsafe { GetLastError() }));
        }

        let status = query_header_u32(req.0, WINHTTP_QUERY_STATUS_CODE).unwrap_or(0) as u16;
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            if hop == 6 {
                return Err("Too many redirects while downloading".into());
            }
            let loc = query_header_string(req.0, WINHTTP_QUERY_LOCATION, None);
            if loc.is_empty() {
                return Err("Redirect response missing Location header".into());
            }
            current_url = resolve_redirect_url(&parsed, &loc);
            continue;
        }

        if status < 200 || status >= 300 {
            return Err(format!("Download failed: HTTP {}", status));
        }

        let cl_str = query_header_string(req.0, WINHTTP_QUERY_CONTENT_LENGTH, None);
        let content_len = cl_str.parse::<u64>().unwrap_or(0);
        let total_bytes = if content_len > 0 { content_len } else { expected_size_hint };
        if total_bytes > max_bytes {
            return Err(format!("Download Content-Length exceeds limit ({} B)", max_bytes));
        }

        if let Some(parent) = dst_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut file = File::create(dst_path).map_err(|e| format!("File create error: {}", e))?;
        let mut buf = [0u8; 65536];
        let mut downloaded = 0u64;
        let started = Instant::now();
        let mut last_report_ms = 0u128;

        loop {
            if let Some(c) = cancel {
                if c.load(Ordering::Relaxed) {
                    drop(file);
                    let _ = fs::remove_file(dst_path);
                    return Err("CANCELLED".into());
                }
            }
            let mut read = 0u32;
            let ok = unsafe { WinHttpReadData(req.0, buf.as_mut_ptr(), buf.len() as u32, &mut read) };
            if ok == 0 {
                drop(file);
                let _ = fs::remove_file(dst_path);
                return Err(format!("WinHttpReadData failed (Win32={})", unsafe { GetLastError() }));
            }
            if read == 0 {
                break;
            }
            downloaded += read as u64;
            if downloaded > max_bytes {
                drop(file);
                let _ = fs::remove_file(dst_path);
                return Err(format!("Download exceeded maximum allowed size ({} B)", max_bytes));
            }
            file.write_all(&buf[..read as usize])
                .map_err(|e| format!("File write error: {}", e))?;

            let elapsed = started.elapsed().as_millis();
            if elapsed.saturating_sub(last_report_ms) >= 100 {
                last_report_ms = elapsed;
                let bps = if elapsed > 0 {
                    (downloaded as f64) * 1000.0 / (elapsed as f64)
                } else {
                    0.0
                };
                on_progress(downloaded, total_bytes, bps);
            }
        }
        file.flush().map_err(|e| format!("File flush error: {}", e))?;
        let elapsed = started.elapsed().as_millis();
        let final_bps = if elapsed > 0 {
            (downloaded as f64) * 1000.0 / (elapsed as f64)
        } else {
            0.0
        };
        on_progress(downloaded, if total_bytes > 0 { total_bytes } else { downloaded }, final_bps);
        return Ok(downloaded);
    }

    Err("Too many redirects".into())
}

fn resolve_redirect_url(base: &ParsedUrl, location: &str) -> String {
    let loc = location.trim();
    if loc.starts_with("https://") || loc.starts_with("http://") {
        return loc.to_string();
    }
    let scheme = if base.is_https { "https" } else { "http" };
    if loc.starts_with("//") {
        return format!("{}:{}", scheme, loc);
    }
    let port_part = if (base.is_https && base.port == 443) || (!base.is_https && base.port == 80) {
        String::new()
    } else {
        format!(":{}", base.port)
    };
    if loc.starts_with('/') {
        format!("{}://{}{}{}", scheme, base.host, port_part, loc)
    } else {
        format!("{}://{}{}/{}", scheme, base.host, port_part, loc)
    }
}
