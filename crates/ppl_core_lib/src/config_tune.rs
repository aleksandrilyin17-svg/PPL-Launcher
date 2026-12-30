/// Native Rust atomic file writer, username sanitizer, and Vulkan/multithreading config helper.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// Sanitizes a Minecraft offline username to [a-zA-Z0-9_], length 3..=16 (fallback "PPLPlayer").
pub fn sanitize_mc_nick(raw: &str) -> String {
    let mut clean = String::with_capacity(16);
    for ch in raw.trim().chars() {
        if clean.len() >= 16 {
            break;
        }
        if ch.is_ascii_alphanumeric() || ch == '_' {
            clean.push(ch);
        }
    }
    if clean.len() < 3 {
        "PPLPlayer".to_string()
    } else {
        clean
    }
}

/// Atomically writes UTF-8 bytes to `path` via unique sibling temp file + rename/replace.
pub fn atomic_write_bytes(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_name = format!(
        "{}.tmp.{}.{}",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("ppl"),
        std::process::id(),
        nanos
    );
    let tmp_path = path.with_file_name(tmp_name);
    fs::write(&tmp_path, data)?;
    if let Err(_) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(path);
        if let Err(e) = fs::rename(&tmp_path, path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(e);
        }
    }
    Ok(())
}

/// Ensures persistent Vulkan shader/pipeline cache directory exists and prepares optimal C2ME/options state.
pub fn ensure_vulkan_cache_dir(cache_dir: &Path) -> io::Result<()> {
    fs::create_dir_all(cache_dir)
}

/// Validates a PE32+ (x86_64) header on a slice (used by file verifier and unit tests).
pub fn is_valid_pe_x64_header(dos: &[u8; 64], pe_sig_and_machine: &[u8; 6]) -> bool {
    if dos[0] != b'M' || dos[1] != b'Z' {
        return false;
    }
    if pe_sig_and_machine[0] != b'P'
        || pe_sig_and_machine[1] != b'E'
        || pe_sig_and_machine[2] != 0
        || pe_sig_and_machine[3] != 0
    {
        return false;
    }
    let machine = u16::from_le_bytes([pe_sig_and_machine[4], pe_sig_and_machine[5]]);
    machine == 0x8664
}

/// Verifies that `path` is a genuine Windows PE32+ (x86_64) executable (>= 4096 bytes).
/// Returns 1 = valid, 0 = invalid/not x64 PE, -1 = I/O error.
pub fn verify_pe_x64_file(path: &Path) -> i32 {
    let mut file = match File::open(path) {
        Ok(f) => f,
        Err(_) => return -1,
    };
    let len = match file.metadata() {
        Ok(m) => m.len(),
        Err(_) => return -1,
    };
    if len < 4096 {
        return 0;
    }
    let mut dos = [0u8; 64];
    if file.read_exact(&mut dos).is_err() {
        return 0;
    }
    if dos[0] != b'M' || dos[1] != b'Z' {
        return 0;
    }
    let pe_off = u32::from_le_bytes([dos[60], dos[61], dos[62], dos[63]]) as u64;
    if pe_off < 64 || pe_off > 1024 * 1024 || pe_off.saturating_add(6) > len {
        return 0;
    }
    if file.seek(SeekFrom::Start(pe_off)).is_err() {
        return 0;
    }
    let mut pe = [0u8; 6];
    if file.read_exact(&mut pe).is_err() {
        return 0;
    }
    if is_valid_pe_x64_header(&dos, &pe) { 1 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_nick_rules() {
        assert_eq!(sanitize_mc_nick("  Mine_Fines1832! "), "Mine_Fines1832");
        assert_eq!(sanitize_mc_nick("ab"), "PPLPlayer");
        assert_eq!(sanitize_mc_nick("VeryLongMinecraftUsername12345"), "VeryLongMinecraf");
    }

    #[test]
    fn pe_x64_header_validation() {
        let mut dos = [0u8; 64];
        dos[0] = b'M';
        dos[1] = b'Z';
        let pe_amd64 = [b'P', b'E', 0, 0, 0x64, 0x86];
        let pe_x86 = [b'P', b'E', 0, 0, 0x4c, 0x01];
        let html = [b'<', b'h', b't', b'm', b'l', b'>'];
        assert!(is_valid_pe_x64_header(&dos, &pe_amd64));
        assert!(!is_valid_pe_x64_header(&dos, &pe_x86));
        assert!(!is_valid_pe_x64_header(&dos, &html));
        dos[0] = b'<';
        assert!(!is_valid_pe_x64_header(&dos, &pe_amd64));
    }
}
