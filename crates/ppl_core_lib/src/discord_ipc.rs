/// Native Discord Rich Presence (IPC v1) client over Windows Named Pipes (`\\.\pipe\discord-ipc-0..9`).
/// Zero external crates (`std` + built-in `kernel32.dll` only), non-blocking peek with bounded timeouts,
/// leak-free RAII handle management, and silent auto-reconnect when Discord restarts.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

const OP_HANDSHAKE: u32 = 0;
const OP_FRAME: u32 = 1;
const OP_CLOSE: u32 = 2;
const OP_PING: u32 = 3;
const OP_PONG: u32 = 4;

const MAX_IPC_PAYLOAD: usize = 256 * 1024;
const PIPE_SLOTS: u32 = 10;

static NONCE_COUNTER: AtomicU64 = AtomicU64::new(1);
static DISCORD_STATE: Mutex<DiscordIpcState> = Mutex::new(DiscordIpcState::new());

#[cfg(windows)]
mod winpipe {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    pub type Handle = *mut core::ffi::c_void;
    pub const INVALID_HANDLE: Handle = (-1isize) as Handle;

    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const OPEN_EXISTING: u32 = 3;
    const FILE_ATTRIBUTE_NORMAL: u32 = 0x0000_0080;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(
            lpFileName: *const u16,
            dwDesiredAccess: u32,
            dwShareMode: u32,
            lpSecurityAttributes: *mut core::ffi::c_void,
            dwCreationDisposition: u32,
            dwFlagsAndAttributes: u32,
            hTemplateFile: Handle,
        ) -> Handle;

        fn ReadFile(
            hFile: Handle,
            lpBuffer: *mut u8,
            nNumberOfBytesToRead: u32,
            lpNumberOfBytesRead: *mut u32,
            lpOverlapped: *mut core::ffi::c_void,
        ) -> i32;

        fn WriteFile(
            hFile: Handle,
            lpBuffer: *const u8,
            nNumberOfBytesToWrite: u32,
            lpNumberOfBytesWritten: *mut u32,
            lpOverlapped: *mut core::ffi::c_void,
        ) -> i32;

        fn PeekNamedPipe(
            hNamedPipe: Handle,
            lpBuffer: *mut u8,
            nBufferSize: u32,
            lpBytesRead: *mut u32,
            lpTotalBytesAvail: *mut u32,
            lpBytesLeftThisMessage: *mut u32,
        ) -> i32;

        fn CloseHandle(hObject: Handle) -> i32;
    }

    pub struct PipeHandle {
        raw: Handle,
    }

    // Safe to move/hold inside Mutex<DiscordIpcState> across threads.
    unsafe impl Send for PipeHandle {}

    impl PipeHandle {
        pub fn open(pipe_name: &str) -> Option<Self> {
            let mut wide: Vec<u16> = OsStr::new(pipe_name).encode_wide().collect();
            wide.push(0);
            let h = unsafe {
                CreateFileW(
                    wide.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    0,
                    ptr::null_mut(),
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL,
                    ptr::null_mut(),
                )
            };
            if h.is_null() || h == INVALID_HANDLE {
                None
            } else {
                Some(Self { raw: h })
            }
        }

        pub fn peek_available(&self) -> Result<u32, ()> {
            let mut avail: u32 = 0;
            let ok = unsafe {
                PeekNamedPipe(
                    self.raw,
                    ptr::null_mut(),
                    0,
                    ptr::null_mut(),
                    &mut avail,
                    ptr::null_mut(),
                )
            };
            if ok == 0 { Err(()) } else { Ok(avail) }
        }

        pub fn write_all(&self, data: &[u8]) -> Result<(), ()> {
            let mut offset = 0usize;
            while offset < data.len() {
                let chunk = &data[offset..];
                let to_write = chunk.len().min(65536) as u32;
                let mut written: u32 = 0;
                let ok = unsafe {
                    WriteFile(
                        self.raw,
                        chunk.as_ptr(),
                        to_write,
                        &mut written,
                        ptr::null_mut(),
                    )
                };
                if ok == 0 || written == 0 {
                    return Err(());
                }
                offset += written as usize;
            }
            Ok(())
        }

        pub fn read_exact(&self, buf: &mut [u8]) -> Result<(), ()> {
            let mut offset = 0usize;
            while offset < buf.len() {
                let rem = (buf.len() - offset).min(65536) as u32;
                let mut read_n: u32 = 0;
                let ok = unsafe {
                    ReadFile(
                        self.raw,
                        buf.as_mut_ptr().add(offset),
                        rem,
                        &mut read_n,
                        ptr::null_mut(),
                    )
                };
                if ok == 0 || read_n == 0 {
                    return Err(());
                }
                offset += read_n as usize;
            }
            Ok(())
        }
    }

    impl Drop for PipeHandle {
        fn drop(&mut self) {
            if !self.raw.is_null() && self.raw != INVALID_HANDLE {
                unsafe {
                    CloseHandle(self.raw);
                }
                self.raw = INVALID_HANDLE;
            }
        }
    }
}

#[cfg(not(windows))]
mod winpipe {
    pub struct PipeHandle;
    impl PipeHandle {
        pub fn open(_pipe_name: &str) -> Option<Self> { None }
        pub fn peek_available(&self) -> Result<u32, ()> { Err(()) }
        pub fn write_all(&self, _data: &[u8]) -> Result<(), ()> { Err(()) }
        pub fn read_exact(&self, _buf: &mut [u8]) -> Result<(), ()> { Err(()) }
    }
}

use winpipe::PipeHandle;

struct DiscordIpcState {
    pipe: Option<PipeHandle>,
    client_id: Option<String>,
}

impl DiscordIpcState {
    const fn new() -> Self {
        Self {
            pipe: None,
            client_id: None,
        }
    }

    fn close_pipe(&mut self, send_close_frame: bool) {
        if let Some(pipe) = self.pipe.take() {
            if send_close_frame {
                let frame = encode_ipc_frame(OP_CLOSE, "{}");
                let _ = pipe.write_all(&frame);
            }
            drop(pipe);
        }
    }
}

pub struct ActivityParams<'a> {
    pub details: &'a str,
    pub state: &'a str,
    pub start_unix: i64,
    pub large_key: &'a str,
    pub large_text: &'a str,
    pub btn1_label: &'a str,
    pub btn1_url: &'a str,
    pub btn2_label: &'a str,
    pub btn2_url: &'a str,
}

/// Validates a Discord Application ID (Snowflake: 16..=22 ASCII digits).
pub fn is_valid_client_id(raw: &str) -> bool {
    let s = raw.trim();
    if s.len() < 16 || s.len() > 22 {
        return false;
    }
    s.bytes().all(|b| b.is_ascii_digit())
}

/// Encodes a Discord IPC v1 binary frame: `[opcode: u32 LE][payload_len: u32 LE][UTF-8 JSON]`.
pub fn encode_ipc_frame(opcode: u32, json_payload: &str) -> Vec<u8> {
    let bytes = json_payload.as_bytes();
    let mut out = Vec::with_capacity(8 + bytes.len());
    out.extend_from_slice(&opcode.to_le_bytes());
    out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(bytes);
    out
}

/// Decodes a Discord IPC v1 frame header `(opcode, payload_len)` with strict length cap.
pub fn decode_ipc_header(hdr: &[u8; 8]) -> Result<(u32, usize), ()> {
    let op = u32::from_le_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]);
    let len = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as usize;
    if len > MAX_IPC_PAYLOAD {
        return Err(());
    }
    Ok((op, len))
}

/// RFC 8259 JSON string escaper preserving UTF-8 characters.
pub fn json_escape_into(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Truncates a UTF-8 string safely on a char boundary so its byte length does not exceed `max_bytes`.
pub fn truncate_utf8(s: &str, max_bytes: usize) -> &str {
    let trimmed = s.trim();
    if trimmed.len() <= max_bytes {
        return trimmed;
    }
    let mut end = max_bytes;
    while end > 0 && !trimmed.is_char_boundary(end) {
        end -= 1;
    }
    &trimmed[..end]
}

fn is_valid_button_url(url: &str) -> bool {
    let u = url.trim();
    if u.len() < 10 || u.len() > 512 {
        return false;
    }
    u.starts_with("https://") || u.starts_with("http://")
}

/// Builds the JSON payload for `OP_HANDSHAKE` (`{"v":1,"client_id":"..."}`).
pub fn build_handshake_json(client_id: &str) -> String {
    let mut s = String::with_capacity(48);
    s.push_str("{\"v\":1,\"client_id\":");
    json_escape_into(&mut s, client_id.trim());
    s.push('}');
    s
}

/// Builds the JSON payload for `SET_ACTIVITY` (`OP_FRAME`).
pub fn build_set_activity_json(pid: u32, nonce: &str, p: &ActivityParams<'_>) -> String {
    let mut out = String::with_capacity(512);
    out.push_str("{\"cmd\":\"SET_ACTIVITY\",\"args\":{\"pid\":");
    out.push_str(&pid.to_string());
    out.push_str(",\"activity\":{");

    let mut first = true;

    let det = truncate_utf8(p.details, 128);
    if det.len() >= 2 {
        out.push_str("\"details\":");
        json_escape_into(&mut out, det);
        first = false;
    }

    let st = truncate_utf8(p.state, 128);
    if st.len() >= 2 {
        if !first { out.push(','); }
        out.push_str("\"state\":");
        json_escape_into(&mut out, st);
        first = false;
    }

    if p.start_unix > 0 {
        if !first { out.push(','); }
        out.push_str("\"timestamps\":{\"start\":");
        out.push_str(&p.start_unix.to_string());
        out.push('}');
        first = false;
    }

    let lk = truncate_utf8(p.large_key, 128);
    let lt = truncate_utf8(p.large_text, 128);
    if !lk.is_empty() {
        if !first { out.push(','); }
        out.push_str("\"assets\":{\"large_image\":");
        json_escape_into(&mut out, lk);
        if lt.len() >= 2 {
            out.push_str(",\"large_text\":");
            json_escape_into(&mut out, lt);
        }
        out.push('}');
        first = false;
    }

    let b1_lbl = truncate_utf8(p.btn1_label, 32);
    let b1_ok = !b1_lbl.is_empty() && is_valid_button_url(p.btn1_url);
    let b2_lbl = truncate_utf8(p.btn2_label, 32);
    let b2_ok = !b2_lbl.is_empty() && is_valid_button_url(p.btn2_url);
    if b1_ok || b2_ok {
        if !first { out.push(','); }
        out.push_str("\"buttons\":[");
        let mut bf = true;
        if b1_ok {
            out.push_str("{\"label\":");
            json_escape_into(&mut out, b1_lbl);
            out.push_str(",\"url\":");
            json_escape_into(&mut out, p.btn1_url.trim());
            out.push('}');
            bf = false;
        }
        if b2_ok {
            if !bf { out.push(','); }
            out.push_str("{\"label\":");
            json_escape_into(&mut out, b2_lbl);
            out.push_str(",\"url\":");
            json_escape_into(&mut out, p.btn2_url.trim());
            out.push('}');
        }
        out.push(']');
    }

    out.push_str("}},\"nonce\":");
    json_escape_into(&mut out, nonce);
    out.push('}');
    out
}

/// Builds the JSON payload that clears the current Discord activity (`activity: null`).
pub fn build_clear_activity_json(pid: u32, nonce: &str) -> String {
    let mut out = String::with_capacity(96);
    out.push_str("{\"cmd\":\"SET_ACTIVITY\",\"args\":{\"pid\":");
    out.push_str(&pid.to_string());
    out.push_str(",\"activity\":null},\"nonce\":");
    json_escape_into(&mut out, nonce);
    out.push('}');
    out
}

fn next_nonce(pid: u32) -> String {
    let n = NONCE_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("ppl-{}-{}", pid, n)
}

fn read_frame_with_timeout(pipe: &PipeHandle, timeout_ms: u64) -> Result<Option<(u32, String)>, ()> {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        let avail = pipe.peek_available()?;
        if avail >= 8 {
            let mut hdr = [0u8; 8];
            pipe.read_exact(&mut hdr)?;
            let (op, len) = decode_ipc_header(&hdr)?;
            let mut payload = vec![0u8; len];
            if len > 0 {
                // Wait briefly for remaining payload bytes to arrive on the pipe
                let body_deadline = Instant::now() + Duration::from_millis(500);
                while pipe.peek_available()? < len as u32 {
                    if Instant::now() >= body_deadline {
                        return Err(());
                    }
                    thread::sleep(Duration::from_millis(5));
                }
                pipe.read_exact(&mut payload)?;
            }
            let text = String::from_utf8_lossy(&payload).into_owned();
            return Ok(Some((op, text)));
        }
        if Instant::now() >= deadline {
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// Drains any pending frames from Discord (answers PING with PONG, detects OP_CLOSE).
fn drain_pending_frames(pipe: &PipeHandle) -> Result<(), ()> {
    for _ in 0..8 {
        let avail = pipe.peek_available()?;
        if avail < 8 {
            return Ok(());
        }
        match read_frame_with_timeout(pipe, 50)? {
            Some((OP_PING, body)) => {
                let pong = encode_ipc_frame(OP_PONG, &body);
                pipe.write_all(&pong)?;
            }
            Some((OP_CLOSE, _)) => return Err(()),
            Some(_) => {}
            None => return Ok(()),
        }
    }
    Ok(())
}

fn open_and_handshake(client_id: &str) -> Result<PipeHandle, i32> {
    let hs_json = build_handshake_json(client_id);
    let hs_frame = encode_ipc_frame(OP_HANDSHAKE, &hs_json);

    let mut opened_any = false;
    for slot in 0..PIPE_SLOTS {
        let pipe_name = format!(r"\\.\pipe\discord-ipc-{}", slot);
        let pipe = match PipeHandle::open(&pipe_name) {
            Some(p) => p,
            None => continue,
        };
        opened_any = true;
        if pipe.write_all(&hs_frame).is_err() {
            continue;
        }

        // Wait up to 1.5s for Discord READY frame (answering PING if received first)
        let mut ready = false;
        for _ in 0..4 {
            match read_frame_with_timeout(&pipe, 1500) {
                Ok(Some((OP_PING, body))) => {
                    let pong = encode_ipc_frame(OP_PONG, &body);
                    if pipe.write_all(&pong).is_err() {
                        break;
                    }
                }
                Ok(Some((OP_FRAME, body))) => {
                    if body.contains("\"evt\":\"READY\"") || body.contains("\"READY\"") {
                        ready = true;
                    }
                    break;
                }
                Ok(Some((OP_CLOSE, _))) | Err(_) | Ok(None) => break,
                Ok(Some(_)) => {}
            }
        }

        if ready {
            return Ok(pipe);
        }
    }

    if opened_any { Err(-3) } else { Err(-2) }
}

/// Connects to Discord IPC (`\\.\pipe\discord-ipc-0..9`) and completes handshake.
/// Returns 0 on success, -1 invalid client_id, -2 Discord not running, -3 handshake rejected/failed.
pub fn connect(client_id: &str) -> i32 {
    let trimmed = client_id.trim();
    if !is_valid_client_id(trimmed) {
        return -1;
    }

    let mut guard = match DISCORD_STATE.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };

    // Fast path: already connected with same client_id and pipe is still healthy
    if guard.client_id.as_deref() == Some(trimmed) {
        if let Some(ref pipe) = guard.pipe {
            if drain_pending_frames(pipe).is_ok() {
                return 0;
            }
        }
    }

    guard.close_pipe(true);
    guard.client_id = Some(trimmed.to_string());

    match open_and_handshake(trimmed) {
        Ok(pipe) => {
            guard.pipe = Some(pipe);
            0
        }
        Err(code) => code,
    }
}

fn send_frame_with_reconnect(guard: &mut DiscordIpcState, frame: &[u8]) -> i32 {
    // Attempt 1: send on existing pipe if open
    if let Some(ref pipe) = guard.pipe {
        if drain_pending_frames(pipe).is_ok() && pipe.write_all(frame).is_ok() {
            let _ = read_frame_with_timeout(pipe, 120);
            return 0;
        }
    }

    // Silent reconnect once if Discord was started later or restarted
    guard.close_pipe(false);
    let cid = match guard.client_id.clone() {
        Some(c) if is_valid_client_id(&c) => c,
        _ => return -2,
    };

    match open_and_handshake(&cid) {
        Ok(pipe) => {
            let res = if pipe.write_all(frame).is_ok() {
                let _ = read_frame_with_timeout(&pipe, 120);
                0
            } else {
                -4
            };
            if res == 0 {
                guard.pipe = Some(pipe);
            }
            res
        }
        Err(code) => code,
    }
}

/// Sends a Discord Rich Presence `SET_ACTIVITY` update.
/// Returns 0 on success, -2 if Discord is not running, negative error code on failure.
pub fn set_activity(params: &ActivityParams<'_>) -> i32 {
    let mut guard = match DISCORD_STATE.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };

    let pid = std::process::id();
    let nonce = next_nonce(pid);
    let json = build_set_activity_json(pid, &nonce, params);
    let frame = encode_ipc_frame(OP_FRAME, &json);
    send_frame_with_reconnect(&mut guard, &frame)
}

/// Clears the current Discord Rich Presence activity without dropping the IPC connection.
/// Returns 0 on success or if already disconnected.
pub fn clear_activity() -> i32 {
    let mut guard = match DISCORD_STATE.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };

    if guard.pipe.is_none() {
        return 0;
    }

    let pid = std::process::id();
    let nonce = next_nonce(pid);
    let json = build_clear_activity_json(pid, &nonce);
    let frame = encode_ipc_frame(OP_FRAME, &json);

    if let Some(ref pipe) = guard.pipe {
        if pipe.write_all(&frame).is_ok() {
            let _ = read_frame_with_timeout(pipe, 100);
            return 0;
        }
    }
    guard.close_pipe(false);
    -2
}

/// Cleanly closes the Discord IPC connection (`OP_CLOSE` + `CloseHandle`) and resets client_id.
pub fn disconnect() -> i32 {
    let mut guard = match DISCORD_STATE.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.close_pipe(true);
    guard.client_id = None;
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_frame_encode_decode_roundtrip() {
        let payload = "{\"v\":1,\"client_id\":\"1323000000000000000\"}";
        let frame = encode_ipc_frame(OP_HANDSHAKE, payload);
        assert_eq!(frame.len(), 8 + payload.len());
        let mut hdr = [0u8; 8];
        hdr.copy_from_slice(&frame[0..8]);
        let (op, len) = decode_ipc_header(&hdr).expect("valid header");
        assert_eq!(op, OP_HANDSHAKE);
        assert_eq!(len, payload.len());
        assert_eq!(&frame[8..], payload.as_bytes());

        // Reject oversized header length
        let huge = [1, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0x7F];
        assert!(decode_ipc_header(&huge).is_err());
    }

    #[test]
    fn json_escaping_and_utf8_truncation() {
        let mut buf = String::new();
        json_escape_into(&mut buf, "Игра \"PPL\" \\ \n\t\x01");
        assert_eq!(buf, "\"Игра \\\"PPL\\\" \\\\ \\n\\t\\u0001\"");

        // Ensure multi-byte Cyrillic truncation never splits a UTF-8 codepoint
        let cyr = "Играет на PepeLand 26.3";
        let cut = truncate_utf8(cyr, 7);
        assert!(cut.len() <= 7);
        assert_eq!(cut, "Игр");
    }

    #[test]
    fn set_activity_and_clear_payload_format() {
        let params = ActivityParams {
            details: "Играет на PepeLand 26.3",
            state: "ru.play.pepeland.net • 265 онлайн",
            start_unix: 1798555000,
            large_key: "ppl_logo",
            large_text: "PPL Launcher v1.3.0",
            btn1_label: "PepeLand",
            btn1_url: "https://pepeland.net/",
            btn2_label: "BadBtn",
            btn2_url: "javascript:alert(1)",
        };
        let json = build_set_activity_json(4242, "ppl-4242-1", &params);
        assert!(json.contains("\"cmd\":\"SET_ACTIVITY\""));
        assert!(json.contains("\"pid\":4242"));
        assert!(json.contains("\"details\":\"Играет на PepeLand 26.3\""));
        assert!(json.contains("\"timestamps\":{\"start\":1798555000}"));
        assert!(json.contains("\"large_image\":\"ppl_logo\""));
        assert!(json.contains("\"label\":\"PepeLand\""));
        assert!(!json.contains("javascript:alert(1)"));

        let clr = build_clear_activity_json(4242, "ppl-4242-2");
        assert!(clr.contains("\"activity\":null"));
    }

    #[test]
    fn client_id_and_missing_pipe_safe() {
        assert!(!is_valid_client_id(""));
        assert!(!is_valid_client_id("not-digits"));
        assert!(is_valid_client_id("1323000000000000000"));
        assert!(PipeHandle::open(r"\\.\pipe\ppl_nonexistent_discord_ipc_test_999").is_none());
        assert_eq!(connect("bad-id"), -1);
        assert_eq!(disconnect(), 0);
        assert_eq!(clear_activity(), 0);
    }
}
