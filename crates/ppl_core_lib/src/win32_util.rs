//! Native Win32 system utilities (DPAPI, KnownFolders, Embedded PE RCDATA,
//! Clipboard text+DIB, File/Folder dialogs, Registry Java 25 scan, ANSI paths, Time).
//! Uses ONLY built-in Windows 10/11 system DLLs — zero external dependencies.

use std::ffi::OsStr;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalDateTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl LocalDateTime {
    pub fn ymd_tuple(self) -> (i32, u32, u32) {
        (self.year, self.month, self.day)
    }

    pub fn to_pseudo_unix_seconds(self) -> i64 {
        let days = days_from_civil(self.year, self.month, self.day);
        days * 86400 + (self.hour as i64) * 3600 + (self.minute as i64) * 60 + (self.second as i64)
    }

    pub fn from_pseudo_unix_seconds(secs: i64) -> Self {
        let days = secs.div_euclid(86400);
        let rem = secs.rem_euclid(86400) as u32;
        let (y, m, d) = civil_from_days(days);
        Self {
            year: y,
            month: m,
            day: d,
            hour: rem / 3600,
            minute: (rem % 3600) / 60,
            second: rem % 60,
        }
    }
}

/// Howard Hinnant's civil-from-days / days-from-civil algorithms (exact Gregorian calendar).
pub fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = (year as i64) - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = month as u64;
    let d = day as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + (doe as i64) - 719468
}

pub fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = (y + if m <= 2 { 1 } else { 0 }) as i32;
    (year, m as u32, d as u32)
}

pub fn utc_now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn utc_now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

pub fn path_to_wide_null(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

pub fn wide_slice_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    std::ffi::OsString::from_wide(&buf[..end])
        .to_string_lossy()
        .into_owned()
}

pub fn unique_suffix() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let ms = utc_now_unix_ms() as u64;
    format!("{:x}_{:x}_{:x}", pid, ms, n)
}

// ============================================================================
// Raw Win32 FFI Declarations (Windows 10/11 Built-in System DLLs Only)
// ============================================================================

#[repr(C)]
struct DATA_BLOB {
    cb_data: u32,
    pb_data: *mut u8,
}

#[repr(C)]
struct SYSTEMTIME {
    w_year: u16,
    w_month: u16,
    w_day_of_week: u16,
    w_day: u16,
    w_hour: u16,
    w_minute: u16,
    w_second: u16,
    w_milliseconds: u16,
}

#[repr(C)]
struct FILETIME {
    dw_low: u32,
    dw_high: u32,
}

#[repr(C)]
struct BROWSEINFOW {
    hwnd_owner: isize,
    pidl_root: *const std::ffi::c_void,
    psz_display_name: *mut u16,
    lpsz_title: *const u16,
    ul_flags: u32,
    lpfn: Option<unsafe extern "system" fn(isize, u32, isize, isize) -> i32>,
    l_param: isize,
    i_image: i32,
}

#[repr(C)]
struct OPENFILENAMEW {
    l_struct_size: u32,
    hwnd_owner: isize,
    h_instance: isize,
    lpstr_filter: *const u16,
    lpstr_custom_filter: *mut u16,
    n_max_cust_filter: u32,
    n_filter_index: u32,
    lpstr_file: *mut u16,
    n_max_file: u32,
    lpstr_file_title: *mut u16,
    n_max_file_title: u32,
    lpstr_initial_dir: *const u16,
    lpstr_title: *const u16,
    flags: u32,
    n_file_offset: u16,
    n_file_extension: u16,
    lpstr_def_ext: *const u16,
    l_cust_data: isize,
    lpfn_hook: isize,
    lp_template_name: *const u16,
    pv_reserved: *mut std::ffi::c_void,
    dw_reserved: u32,
    flags_ex: u32,
}

#[repr(C)]
struct BITMAPINFOHEADER {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

const INVALID_HANDLE_VALUE: isize = -1;
const RT_RCDATA: *const u16 = 10usize as *const u16;
const CP_ACP: u32 = 0;
const GMEM_MOVEABLE: u32 = 0x0002;
const CF_UNICODETEXT: u32 = 13;
const CF_DIB: u32 = 8;
const HKEY_LOCAL_MACHINE: isize = 0x80000002u32 as i32 as isize;
const KEY_READ: u32 = 0x20019;
const REG_SZ: u32 = 1;
const REG_EXPAND_SZ: u32 = 2;

const CSIDL_APPDATA: i32 = 0x001a;
const CSIDL_LOCAL_APPDATA: i32 = 0x001c;
const CSIDL_PERSONAL: i32 = 0x0005;
const CSIDL_DESKTOPDIRECTORY: i32 = 0x0010;
const CSIDL_COMMON_APPDATA: i32 = 0x0023;
const CSIDL_PROGRAM_FILES: i32 = 0x0026;
const CSIDL_PROGRAM_FILESX86: i32 = 0x002a;

#[link(name = "kernel32")]
extern "system" {
    fn LocalFree(hmem: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    fn GetLocalTime(lp_system_time: *mut SYSTEMTIME);
    fn FileTimeToLocalFileTime(lp_ft: *const FILETIME, lp_local: *mut FILETIME) -> i32;
    fn FileTimeToSystemTime(lp_ft: *const FILETIME, lp_st: *mut SYSTEMTIME) -> i32;
    fn GetShortPathNameW(lpsz_long: *const u16, lpsz_short: *mut u16, cch_buffer: u32) -> u32;
    fn GetDiskFreeSpaceExW(
        lp_dir: *const u16,
        lp_free_avail: *mut u64,
        lp_total: *mut u64,
        lp_total_free: *mut u64,
    ) -> i32;
    fn GetModuleHandleW(lp_module_name: *const u16) -> isize;
    fn FindResourceW(h_module: isize, lp_name: *const u16, lp_type: *const u16) -> isize;
    fn LoadResource(h_module: isize, h_res_info: isize) -> isize;
    fn LockResource(h_res_data: isize) -> *const u8;
    fn SizeofResource(h_module: isize, h_res_info: isize) -> u32;
    fn OpenProcess(dw_desired_access: u32, b_inherit: i32, dw_pid: u32) -> *mut std::ffi::c_void;
    fn WaitForSingleObject(h_handle: *mut std::ffi::c_void, dw_milliseconds: u32) -> u32;
    fn CloseHandle(h_object: *mut std::ffi::c_void) -> i32;
    fn CreateFileW(
        lp_file_name: *const u16,
        dw_desired_access: u32,
        dw_share_mode: u32,
        lp_sec: *mut std::ffi::c_void,
        dw_creation_disp: u32,
        dw_flags: u32,
        h_template: *mut std::ffi::c_void,
    ) -> *mut std::ffi::c_void;
    fn AttachConsole(dw_process_id: u32) -> i32;
    fn GetLastError() -> u32;
    fn GlobalAlloc(u_flags: u32, dw_bytes: usize) -> isize;
    fn GlobalLock(h_mem: isize) -> *mut u8;
    fn GlobalUnlock(h_mem: isize) -> i32;
    fn GlobalFree(h_mem: isize) -> isize;
    fn WideCharToMultiByte(
        code_page: u32,
        dw_flags: u32,
        lp_wide_char_str: *const u16,
        cch_wide_char: i32,
        lp_multi_byte_str: *mut u8,
        cb_multi_byte: i32,
        lp_default_char: *const u8,
        lp_used_default_char: *mut i32,
    ) -> i32;
}

#[link(name = "crypt32")]
extern "system" {
    fn CryptProtectData(
        p_data_in: *const DATA_BLOB,
        sz_data_descr: *const u16,
        p_optional_entropy: *const DATA_BLOB,
        pv_reserved: *mut std::ffi::c_void,
        p_prompt_struct: *mut std::ffi::c_void,
        dw_flags: u32,
        p_data_out: *mut DATA_BLOB,
    ) -> i32;
    fn CryptUnprotectData(
        p_data_in: *const DATA_BLOB,
        ppsz_data_descr: *mut *mut u16,
        p_optional_entropy: *const DATA_BLOB,
        pv_reserved: *mut std::ffi::c_void,
        p_prompt_struct: *mut std::ffi::c_void,
        dw_flags: u32,
        p_data_out: *mut DATA_BLOB,
    ) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn SHGetFolderPathW(
        hwnd: isize,
        csidl: i32,
        h_token: isize,
        dw_flags: u32,
        psz_path: *mut u16,
    ) -> i32;
    fn ShellExecuteW(
        hwnd: isize,
        lp_operation: *const u16,
        lp_file: *const u16,
        lp_parameters: *const u16,
        lp_directory: *const u16,
        n_show_cmd: i32,
    ) -> isize;
    fn SHBrowseForFolderW(lpbi: *mut BROWSEINFOW) -> *mut std::ffi::c_void;
    fn SHGetPathFromIDListW(pidl: *const std::ffi::c_void, psz_path: *mut u16) -> i32;
}

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(pv_reserved: *mut std::ffi::c_void, dw_co_init: u32) -> i32;
    fn CoTaskMemFree(pv: *mut std::ffi::c_void);
}

#[link(name = "user32")]
extern "system" {
    fn OpenClipboard(hwnd_new_owner: isize) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(u_format: u32, h_mem: isize) -> isize;
    fn GetClipboardData(u_format: u32) -> isize;
    fn SendMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
}

#[link(name = "comdlg32")]
extern "system" {
    fn GetOpenFileNameW(lpofn: *mut OPENFILENAMEW) -> i32;
}

#[link(name = "advapi32")]
extern "system" {
    fn RegOpenKeyExW(
        hkey: isize,
        lp_sub_key: *const u16,
        ul_options: u32,
        sam_desired: u32,
        phk_result: *mut isize,
    ) -> i32;
    fn RegEnumKeyExW(
        hkey: isize,
        dw_index: u32,
        lp_name: *mut u16,
        lpcch_name: *mut u32,
        lp_reserved: *mut u32,
        lp_class: *mut u16,
        lpcch_class: *mut u32,
        lpft_last_write_time: *mut FILETIME,
    ) -> i32;
    fn RegQueryValueExW(
        hkey: isize,
        lp_value_name: *const u16,
        lp_reserved: *mut u32,
        lp_type: *mut u32,
        lp_data: *mut u8,
        lpcb_data: *mut u32,
    ) -> i32;
    fn RegCloseKey(hkey: isize) -> i32;
}

// ============================================================================
// DPAPI (100% binary-compatible with .NET ProtectedData CurrentUser)
// ============================================================================

pub fn dpapi_protect(plain: &[u8]) -> Result<Vec<u8>, String> {
    if plain.is_empty() {
        return Err("Empty DPAPI payload".into());
    }
    let in_blob = DATA_BLOB {
        cb_data: plain.len() as u32,
        pb_data: plain.as_ptr() as *mut u8,
    };
    let mut out_blob = DATA_BLOB {
        cb_data: 0,
        pb_data: ptr::null_mut(),
    };
    let ok = unsafe {
        CryptProtectData(
            &in_blob,
            ptr::null(),
            ptr::null(),
            ptr::null_mut(),
            ptr::null_mut(),
            0, // DataProtectionScope.CurrentUser, zero entropy — identical to .NET ProtectedData
            &mut out_blob,
        )
    };
    if ok == 0 || out_blob.pb_data.is_null() {
        return Err(format!("CryptProtectData failed (Win32={})", unsafe { GetLastError() }));
    }
    let result = unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize).to_vec() };
    unsafe {
        LocalFree(out_blob.pb_data as *mut std::ffi::c_void);
    }
    Ok(result)
}

pub fn dpapi_unprotect(cipher: &[u8]) -> Result<Vec<u8>, String> {
    if cipher.is_empty() {
        return Err("Empty DPAPI ciphertext".into());
    }
    let in_blob = DATA_BLOB {
        cb_data: cipher.len() as u32,
        pb_data: cipher.as_ptr() as *mut u8,
    };
    let mut out_blob = DATA_BLOB {
        cb_data: 0,
        pb_data: ptr::null_mut(),
    };
    let ok = unsafe {
        CryptUnprotectData(
            &in_blob,
            ptr::null_mut(),
            ptr::null(),
            ptr::null_mut(),
            ptr::null_mut(),
            0,
            &mut out_blob,
        )
    };
    if ok == 0 || out_blob.pb_data.is_null() {
        return Err(format!("CryptUnprotectData failed (Win32={})", unsafe { GetLastError() }));
    }
    let result = unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize).to_vec() };
    unsafe {
        LocalFree(out_blob.pb_data as *mut std::ffi::c_void);
    }
    Ok(result)
}

// ============================================================================
// Known Folders & Disk Utilities
// ============================================================================

fn sh_known_folder(csidl: i32) -> Option<PathBuf> {
    let mut buf = [0u16; 520];
    let hr = unsafe { SHGetFolderPathW(0, csidl, 0, 0, buf.as_mut_ptr()) };
    if hr == 0 {
        let s = wide_slice_to_string(&buf);
        if !s.is_empty() {
            return Some(PathBuf::from(s));
        }
    }
    None
}

pub fn appdata_dir() -> PathBuf {
    sh_known_folder(CSIDL_APPDATA)
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public\AppData\Roaming"))
}

pub fn local_appdata_dir() -> PathBuf {
    sh_known_folder(CSIDL_LOCAL_APPDATA)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public\AppData\Local"))
}

pub fn documents_dir() -> PathBuf {
    sh_known_folder(CSIDL_PERSONAL)
        .or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Documents")))
        .unwrap_or_else(|| appdata_dir())
}

pub fn desktop_dir() -> PathBuf {
    sh_known_folder(CSIDL_DESKTOPDIRECTORY)
        .or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Desktop")))
        .unwrap_or_else(|| PathBuf::from(""))
}

pub fn program_data_dir() -> PathBuf {
    sh_known_folder(CSIDL_COMMON_APPDATA)
        .or_else(|| std::env::var_os("ProgramData").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"))
}

pub fn program_files_dir() -> PathBuf {
    sh_known_folder(CSIDL_PROGRAM_FILES)
        .or_else(|| std::env::var_os("ProgramFiles").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"))
}

pub fn program_files_x86_dir() -> PathBuf {
    sh_known_folder(CSIDL_PROGRAM_FILESX86)
        .or_else(|| std::env::var_os("ProgramFiles(x86)").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)"))
}

pub fn get_short_path_name(path: &Path) -> Option<PathBuf> {
    let wide = path_to_wide_null(path);
    let mut out = vec![0u16; 1024];
    let len = unsafe { GetShortPathNameW(wide.as_ptr(), out.as_mut_ptr(), out.len() as u32) };
    if len > 0 && (len as usize) < out.len() {
        let s = wide_slice_to_string(&out[..len as usize]);
        if !s.is_empty() {
            return Some(PathBuf::from(s));
        }
    }
    None
}

pub fn get_free_disk_bytes(path: &Path) -> Option<u64> {
    let mut probe = path.to_path_buf();
    while !probe.exists() {
        if let Some(p) = probe.parent() {
            if p == probe {
                break;
            }
            probe = p.to_path_buf();
        } else {
            break;
        }
    }
    let wide = path_to_wide_null(&probe);
    let mut avail = 0u64;
    let mut total = 0u64;
    let mut total_free = 0u64;
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, &mut total, &mut total_free) };
    if ok != 0 { Some(avail) } else { None }
}

pub fn current_exe_path() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("PPL-Launcher.exe"))
}

pub fn exe_base_dir() -> PathBuf {
    current_exe_path()
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

pub fn is_file_locked_exclusive(path: &Path) -> bool {
    if !path.exists() {
        return false;
    }
    let wide = path_to_wide_null(path);
    // GENERIC_READ | GENERIC_WRITE = 0xC0000000, dwShareMode = 0 (exclusive), OPEN_EXISTING = 3
    let h = unsafe {
        CreateFileW(
            wide.as_ptr(),
            0xC000_0000,
            0,
            ptr::null_mut(),
            3,
            0x80,
            ptr::null_mut(),
        )
    };
    if h as isize == INVALID_HANDLE_VALUE {
        let err = unsafe { GetLastError() };
        // ERROR_SHARING_VIOLATION (32) or ERROR_LOCK_VIOLATION (33)
        return err == 32 || err == 33;
    }
    unsafe { CloseHandle(h) };
    false
}

pub fn attach_parent_console() {
    const ATTACH_PARENT_PROCESS: u32 = 0xFFFF_FFFF;
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

pub fn wait_for_pid_exit(pid: u32, timeout_ms: u32) {
    if pid == 0 {
        return;
    }
    const SYNCHRONIZE: u32 = 0x0010_0000;
    let h = unsafe { OpenProcess(SYNCHRONIZE, 0, pid) };
    if !h.is_null() && h as isize != INVALID_HANDLE_VALUE {
        unsafe {
            WaitForSingleObject(h, timeout_ms);
            CloseHandle(h);
        }
    }
}

// ============================================================================
// Embedded PE RCDATA Resource Reader (Zero LLVM bloat for 125 MB .mrpack!)
// ============================================================================

pub fn has_embedded_rcdata(name: &str) -> bool {
    let wide = to_wide_null(name);
    unsafe {
        let hmod = GetModuleHandleW(ptr::null());
        FindResourceW(hmod, wide.as_ptr(), RT_RCDATA) != 0
    }
}

/// Returns a static slice directly into the memory-mapped PE `.rsrc` section (zero copy!).
pub fn read_embedded_rcdata_slice(name: &str) -> Option<&'static [u8]> {
    let wide = to_wide_null(name);
    unsafe {
        let hmod = GetModuleHandleW(ptr::null());
        let hres = FindResourceW(hmod, wide.as_ptr(), RT_RCDATA);
        if hres == 0 {
            return None;
        }
        let sz = SizeofResource(hmod, hres) as usize;
        if sz == 0 {
            return None;
        }
        let hdata = LoadResource(hmod, hres);
        if hdata == 0 {
            return None;
        }
        let ptr = LockResource(hdata);
        if ptr.is_null() {
            return None;
        }
        Some(std::slice::from_raw_parts(ptr, sz))
    }
}

// ============================================================================
// Local Time & File Time Helpers
// ============================================================================

pub fn local_now() -> LocalDateTime {
    let mut st = SYSTEMTIME {
        w_year: 0,
        w_month: 0,
        w_day_of_week: 0,
        w_day: 0,
        w_hour: 0,
        w_minute: 0,
        w_second: 0,
        w_milliseconds: 0,
    };
    unsafe { GetLocalTime(&mut st) };
    LocalDateTime {
        year: st.w_year as i32,
        month: st.w_month as u32,
        day: st.w_day as u32,
        hour: st.w_hour as u32,
        minute: st.w_minute as u32,
        second: st.w_second as u32,
    }
}

pub fn unix_ms_to_local_datetime(unix_ms: i64) -> LocalDateTime {
    // Convert Unix epoch ms to Windows FILETIME (100ns ticks since 1601-01-01)
    const EPOCH_DIFF_SECS: i64 = 11_644_473_600;
    let ft_100ns = (unix_ms / 1000 + EPOCH_DIFF_SECS).saturating_mul(10_000_000);
    let ft = FILETIME {
        dw_low: (ft_100ns as u64 & 0xFFFF_FFFF) as u32,
        dw_high: ((ft_100ns as u64) >> 32) as u32,
    };
    let mut local_ft = FILETIME { dw_low: 0, dw_high: 0 };
    let mut st = SYSTEMTIME {
        w_year: 0,
        w_month: 0,
        w_day_of_week: 0,
        w_day: 0,
        w_hour: 0,
        w_minute: 0,
        w_second: 0,
        w_milliseconds: 0,
    };
    unsafe {
        if FileTimeToLocalFileTime(&ft, &mut local_ft) != 0
            && FileTimeToSystemTime(&local_ft, &mut st) != 0
        {
            return LocalDateTime {
                year: st.w_year as i32,
                month: st.w_month as u32,
                day: st.w_day as u32,
                hour: st.w_hour as u32,
                minute: st.w_minute as u32,
                second: st.w_second as u32,
            };
        }
    }
    LocalDateTime::from_pseudo_unix_seconds(unix_ms / 1000)
}

// ============================================================================
// ANSI Codepage Encoding for Java @ppl_launch.args
// ============================================================================

pub fn can_represent_in_ansi(s: &str) -> bool {
    if s.is_empty() || s.is_ascii() {
        return true;
    }
    let wide: Vec<u16> = OsStr::new(s).encode_wide().collect();
    let mut used_default = 0i32;
    let needed = unsafe {
        WideCharToMultiByte(
            CP_ACP,
            0x0000_0400, // WC_NO_BEST_FIT_CHARS
            wide.as_ptr(),
            wide.len() as i32,
            ptr::null_mut(),
            0,
            ptr::null(),
            &mut used_default,
        )
    };
    needed > 0 && used_default == 0
}

pub fn encode_ansi_bytes(s: &str) -> Vec<u8> {
    if s.is_empty() {
        return Vec::new();
    }
    if s.is_ascii() {
        return s.as_bytes().to_vec();
    }
    let wide: Vec<u16> = OsStr::new(s).encode_wide().collect();
    let needed = unsafe {
        WideCharToMultiByte(
            CP_ACP,
            0,
            wide.as_ptr(),
            wide.len() as i32,
            ptr::null_mut(),
            0,
            ptr::null(),
            ptr::null_mut(),
        )
    };
    if needed <= 0 {
        return s.as_bytes().to_vec();
    }
    let mut out = vec![0u8; needed as usize];
    unsafe {
        WideCharToMultiByte(
            CP_ACP,
            0,
            wide.as_ptr(),
            wide.len() as i32,
            out.as_mut_ptr(),
            needed,
            ptr::null(),
            ptr::null_mut(),
        );
    }
    out
}

// ============================================================================
// Shell Open, Clipboard (Text + PNG/RGBA CF_DIB), Native File/Folder Dialogs
// ============================================================================

pub fn open_shell_target(target: &str) {
    if target.trim().is_empty() {
        return;
    }
    let op = to_wide_null("open");
    let file = to_wide_null(target);
    unsafe {
        ShellExecuteW(0, op.as_ptr(), file.as_ptr(), ptr::null(), ptr::null(), 5);
    }
}

pub fn clipboard_set_text(text: &str) -> bool {
    let wide = to_wide_null(text);
    let byte_len = wide.len() * 2;
    unsafe {
        if OpenClipboard(0) == 0 {
            return false;
        }
        EmptyClipboard();
        let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
        if hmem == 0 {
            CloseClipboard();
            return false;
        }
        let ptr = GlobalLock(hmem);
        if ptr.is_null() {
            GlobalFree(hmem);
            CloseClipboard();
            return false;
        }
        ptr::copy_nonoverlapping(wide.as_ptr() as *const u8, ptr, byte_len);
        GlobalUnlock(hmem);
        let ok = SetClipboardData(CF_UNICODETEXT, hmem) != 0;
        if !ok {
            GlobalFree(hmem);
        }
        CloseClipboard();
        ok
    }
}

pub fn clipboard_get_text() -> Option<String> {
    unsafe {
        if OpenClipboard(0) == 0 {
            return None;
        }
        let h = GetClipboardData(CF_UNICODETEXT);
        let res = if h != 0 {
            let p = GlobalLock(h) as *const u16;
            if !p.is_null() {
                let mut len = 0usize;
                while *p.add(len) != 0 && len < 1_048_576 {
                    len += 1;
                }
                let s = std::ffi::OsString::from_wide(std::slice::from_raw_parts(p, len))
                    .to_string_lossy()
                    .into_owned();
                GlobalUnlock(h);
                Some(s)
            } else {
                None
            }
        } else {
            None
        };
        CloseClipboard();
        res
    }
}

/// Copies an RGBA8 image into the Windows Clipboard as standard 32-bit BGRA `CF_DIB`.
pub fn clipboard_set_rgba_image(width: u32, height: u32, rgba: &[u8]) -> bool {
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return false;
    }
    let header_size = std::mem::size_of::<BITMAPINFOHEADER>();
    let pixels_size = w * h * 4;
    let total_size = header_size + pixels_size;

    let hdr = BITMAPINFOHEADER {
        bi_size: header_size as u32,
        bi_width: width as i32,
        bi_height: height as i32, // positive = bottom-up DIB (universal compatibility)
        bi_planes: 1,
        bi_bit_count: 32,
        bi_compression: 0, // BI_RGB
        bi_size_image: pixels_size as u32,
        bi_x_pels_per_meter: 0,
        bi_y_pels_per_meter: 0,
        bi_clr_used: 0,
        bi_clr_important: 0,
    };

    unsafe {
        if OpenClipboard(0) == 0 {
            return false;
        }
        EmptyClipboard();
        let hmem = GlobalAlloc(GMEM_MOVEABLE, total_size);
        if hmem == 0 {
            CloseClipboard();
            return false;
        }
        let dst = GlobalLock(hmem);
        if dst.is_null() {
            GlobalFree(hmem);
            CloseClipboard();
            return false;
        }
        ptr::copy_nonoverlapping(&hdr as *const BITMAPINFOHEADER as *const u8, dst, header_size);
        let pix_dst = std::slice::from_raw_parts_mut(dst.add(header_size), pixels_size);
        // Flip vertically and swizzle RGBA -> BGRA
        for y in 0..h {
            let src_y = h - 1 - y;
            for x in 0..w {
                let si = (src_y * w + x) * 4;
                let di = (y * w + x) * 4;
                pix_dst[di] = rgba[si + 2];
                pix_dst[di + 1] = rgba[si + 1];
                pix_dst[di + 2] = rgba[si];
                pix_dst[di + 3] = rgba[si + 3];
            }
        }
        GlobalUnlock(hmem);
        let ok = SetClipboardData(CF_DIB, hmem) != 0;
        if !ok {
            GlobalFree(hmem);
        }
        CloseClipboard();
        ok
    }
}

unsafe extern "system" fn browse_callback(hwnd: isize, umsg: u32, _lp: isize, lp_data: isize) -> i32 {
    const BFFM_INITIALIZED: u32 = 1;
    const BFFM_SETSELECTIONW: u32 = 0x0400 + 103;
    if umsg == BFFM_INITIALIZED && lp_data != 0 {
        SendMessageW(hwnd, BFFM_SETSELECTIONW, 1, lp_data);
    }
    0
}

pub fn pick_folder_dialog(title: &str, initial_dir: Option<&Path>) -> Option<PathBuf> {
    unsafe {
        // BIF_NEWDIALOGSTYLE requires STA COM init; harmless if already initialized
        CoInitializeEx(ptr::null_mut(), 0x2);
    }
    let title_w = to_wide_null(title);
    let init_w = initial_dir
        .filter(|p| p.exists())
        .map(path_to_wide_null);
    let mut display = [0u16; 260];
    let mut bi = BROWSEINFOW {
        hwnd_owner: 0,
        pidl_root: ptr::null(),
        psz_display_name: display.as_mut_ptr(),
        lpsz_title: title_w.as_ptr(),
        ul_flags: 0x0001 | 0x0040, // BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE
        lpfn: if init_w.is_some() { Some(browse_callback) } else { None },
        l_param: init_w.as_ref().map(|v| v.as_ptr() as isize).unwrap_or(0),
        i_image: 0,
    };
    let pidl = unsafe { SHBrowseForFolderW(&mut bi) };
    if pidl.is_null() {
        return None;
    }
    let mut out_path = [0u16; 520];
    let ok = unsafe { SHGetPathFromIDListW(pidl, out_path.as_mut_ptr()) };
    unsafe { CoTaskMemFree(pidl) };
    if ok != 0 {
        let s = wide_slice_to_string(&out_path);
        if !s.is_empty() {
            return Some(PathBuf::from(s));
        }
    }
    None
}

pub fn pick_file_dialog(title: &str, filter_pairs: &[(&str, &str)]) -> Option<PathBuf> {
    let mut filter_w: Vec<u16> = Vec::new();
    for (desc, pat) in filter_pairs {
        filter_w.extend(OsStr::new(desc).encode_wide());
        filter_w.push(0);
        filter_w.extend(OsStr::new(pat).encode_wide());
        filter_w.push(0);
    }
    filter_w.push(0);

    let title_w = to_wide_null(title);
    let mut file_buf = vec![0u16; 1024];
    let mut ofn = OPENFILENAMEW {
        l_struct_size: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwnd_owner: 0,
        h_instance: 0,
        lpstr_filter: filter_w.as_ptr(),
        lpstr_custom_filter: ptr::null_mut(),
        n_max_cust_filter: 0,
        n_filter_index: 1,
        lpstr_file: file_buf.as_mut_ptr(),
        n_max_file: file_buf.len() as u32,
        lpstr_file_title: ptr::null_mut(),
        n_max_file_title: 0,
        lpstr_initial_dir: ptr::null(),
        lpstr_title: title_w.as_ptr(),
        flags: 0x0000_1000 | 0x0000_0800 | 0x0000_0008, // FILEMUSTEXIST | PATHMUSTEXIST | NOCHANGEDIR
        n_file_offset: 0,
        n_file_extension: 0,
        lpstr_def_ext: ptr::null(),
        l_cust_data: 0,
        lpfn_hook: 0,
        lp_template_name: ptr::null(),
        pv_reserved: ptr::null_mut(),
        dw_reserved: 0,
        flags_ex: 0,
    };
    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok != 0 {
        let s = wide_slice_to_string(&file_buf);
        if !s.is_empty() {
            return Some(PathBuf::from(s));
        }
    }
    None
}

// ============================================================================
// Registry Java 25 Detector (HKLM)
// ============================================================================

fn reg_read_string(hkey: isize, value_name: &str) -> Option<String> {
    let val_w = to_wide_null(value_name);
    let mut typ = 0u32;
    let mut cb = 0u32;
    let rc = unsafe { RegQueryValueExW(hkey, val_w.as_ptr(), ptr::null_mut(), &mut typ, ptr::null_mut(), &mut cb) };
    if rc != 0 || cb == 0 || (typ != REG_SZ && typ != REG_EXPAND_SZ) {
        return None;
    }
    let mut buf = vec![0u8; cb as usize + 2];
    let rc2 = unsafe { RegQueryValueExW(hkey, val_w.as_ptr(), ptr::null_mut(), &mut typ, buf.as_mut_ptr(), &mut cb) };
    if rc2 != 0 {
        return None;
    }
    let u16_slice = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u16, (cb as usize) / 2) };
    let s = wide_slice_to_string(u16_slice).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

pub fn is_java25_folder_name(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let l = name.to_ascii_lowercase();
    l.contains("jre25")
        || l.contains("jre-25")
        || l.contains("jdk25")
        || l.contains("jdk-25")
        || l.contains("zulu25")
        || l.contains("zulu-25")
        || l.contains("temurin-25")
        || l.contains("java-25")
        || l.contains("corretto-25")
        || l.contains("liberica-25")
        || l.contains("-25.")
        || l.starts_with("25.")
}

pub fn registry_find_java25() -> Option<PathBuf> {
    const PATHS: &[&str] = &[
        r"SOFTWARE\JavaSoft\JDK",
        r"SOFTWARE\Eclipse Adoptium\JDK",
        r"SOFTWARE\Azul Systems\Zulu",
        r"SOFTWARE\Microsoft\JDK",
        r"SOFTWARE\BellSoft\Liberica",
    ];
    for base in PATHS {
        let base_w = to_wide_null(base);
        let mut hbase = 0isize;
        if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, base_w.as_ptr(), 0, KEY_READ, &mut hbase) } != 0 {
            continue;
        }
        let mut subs = Vec::new();
        let mut idx = 0u32;
        loop {
            let mut name_buf = [0u16; 260];
            let mut name_len = name_buf.len() as u32;
            let rc = unsafe {
                RegEnumKeyExW(
                    hbase,
                    idx,
                    name_buf.as_mut_ptr(),
                    &mut name_len,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                )
            };
            if rc != 0 {
                break;
            }
            subs.push(wide_slice_to_string(&name_buf[..name_len as usize]));
            idx += 1;
        }
        subs.sort_by(|a, b| a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()));
        for sub_name in subs.into_iter().rev() {
            if !is_java25_folder_name(&sub_name) {
                continue;
            }
            let sub_w = to_wide_null(&sub_name);
            let mut hsub = 0isize;
            if unsafe { RegOpenKeyExW(hbase, sub_w.as_ptr(), 0, KEY_READ, &mut hsub) } == 0 {
                let home = reg_read_string(hsub, "JavaHome")
                    .or_else(|| reg_read_string(hsub, "InstallationPath"));
                if let Some(h) = home {
                    let cand = PathBuf::from(h).join("bin").join("javaw.exe");
                    if cand.exists() {
                        unsafe {
                            RegCloseKey(hsub);
                            RegCloseKey(hbase);
                        }
                        return Some(cand);
                    }
                }
                let msi_w = to_wide_null(r"hotspot\MSI");
                let mut hmsi = 0isize;
                if unsafe { RegOpenKeyExW(hsub, msi_w.as_ptr(), 0, KEY_READ, &mut hmsi) } == 0 {
                    if let Some(p) = reg_read_string(hmsi, "Path") {
                        let cand = PathBuf::from(p).join("bin").join("javaw.exe");
                        if cand.exists() {
                            unsafe {
                                RegCloseKey(hmsi);
                                RegCloseKey(hsub);
                                RegCloseKey(hbase);
                            }
                            return Some(cand);
                        }
                    }
                    unsafe { RegCloseKey(hmsi) };
                }
                unsafe { RegCloseKey(hsub) };
            }
        }
        unsafe { RegCloseKey(hbase) };
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpapi_roundtrip_and_no_plaintext_leak() {
        let secret = b"{\"AccessToken\":\"SECRET_TEST_TOKEN_12345\"}";
        let enc = dpapi_protect(secret).expect("dpapi_protect");
        assert_ne!(enc.as_slice(), secret);
        assert!(
            !String::from_utf8_lossy(&enc).contains("SECRET_TEST_TOKEN_12345"),
            "plaintext leaked in DPAPI output"
        );
        let dec = dpapi_unprotect(&enc).expect("dpapi_unprotect");
        assert_eq!(dec.as_slice(), secret);
    }

    #[test]
    fn civil_date_roundtrip() {
        let dt = LocalDateTime {
            year: 2026,
            month: 12,
            day: 31,
            hour: 23,
            minute: 59,
            second: 59,
        };
        let s = dt.to_pseudo_unix_seconds();
        let next = LocalDateTime::from_pseudo_unix_seconds(s + 1);
        assert_eq!(next.year, 2027);
        assert_eq!(next.month, 1);
        assert_eq!(next.day, 1);
        assert_eq!(next.hour, 0);
        assert_eq!(next.minute, 0);
        assert_eq!(next.second, 0);
    }
}
