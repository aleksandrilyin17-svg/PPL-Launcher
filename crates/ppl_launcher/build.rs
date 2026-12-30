//! Build script for `PPL-Launcher.exe` (100% Pure Rust, zero external `windres`/`rc.exe`).
//!
//! 1. Packs `assets/` + `models/` (excluding `potop.*`, `app.manifest`, `ppl_rust_agent.jar`)
//!    into `OUT_DIR/bundle.zip`.
//! 2. Emits a standards-compliant AMD64 COFF `.rsrc` object file (`OUT_DIR/ppl_resources.o`)
//!    containing:
//!    - `RT_ICON` (3) + `RT_GROUP_ICON` (14) parsed from `assets/ppl.ico`
//!    - `RT_MANIFEST` (24, ID=1) from `assets/app.manifest` (`PerMonitorV2`, `longPathAware`, Win10/11)
//!    - `RT_VERSION` (16, ID=1) (`VS_VERSIONINFO` for `PPL Launcher 1.3.0.0`)
//!    - `RT_RCDATA` (10) named payloads read zero-copy at runtime via `FindResourceW`:
//!      `PPL_AGENT_JAR`, `PPL_BUNDLE_ZIP`, `PPL_CORE_DLL`, `PPL_LOGO_PNG`, `PPL_PACK_MRPACK`.
//! 3. Links `ppl_resources.o` directly into the `PPL-Launcher` binary via `cargo:rustc-link-arg-bin`.

use std::collections::BTreeMap;
use std::env;
use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let workspace_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .to_path_buf();
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let profile = env::var("PROFILE").unwrap_or_else(|_| "debug".into());

    println!("cargo:rerun-if-env-changed=PPL_NO_BUNDLE");
    println!("cargo:rerun-if-env-changed=PPL_THIN_PACK");
    println!("cargo:rerun-if-env-changed=PPL_EMBED_PACK");
    println!("cargo:rerun-if-env-changed=PPL_CORE_DLL_PATH");
    println!("cargo:rerun-if-changed={}", workspace_root.join("assets/app.manifest").display());
    println!("cargo:rerun-if-changed={}", workspace_root.join("assets/ppl.ico").display());
    println!("cargo:rerun-if-changed={}", workspace_root.join("assets/pepe_mark_64.png").display());
    println!("cargo:rerun-if-changed={}", workspace_root.join("assets/ppl_rust_agent.jar").display());

    let no_bundle = env::var("PPL_NO_BUNDLE").map(|v| v == "1").unwrap_or(false);
    let thin_pack = env::var("PPL_THIN_PACK").map(|v| v == "1").unwrap_or(false);
    let embed_pack_in_debug = env::var("PPL_EMBED_PACK").map(|v| v == "1").unwrap_or(false);

    let mut rsrc = CoffRsrcBuilder::new();

    // 1. Icon (RT_ICON + RT_GROUP_ICON)
    let ico_path = workspace_root.join("assets/ppl.ico");
    if let Ok(ico_bytes) = fs::read(&ico_path) {
        add_ico_resources(&mut rsrc, &ico_bytes);
    }

    // 2. Windows Manifest (RT_MANIFEST, ID=1, PerMonitorV2 + longPathAware + Win10/11)
    let manifest_path = workspace_root.join("assets/app.manifest");
    if let Ok(man_bytes) = fs::read(&manifest_path) {
        rsrc.add_id(24, 1, 0x0000, man_bytes);
    }

    // 3. Version Info (RT_VERSION, ID=1)
    let pkg_ver = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "1.3.5".into());
    rsrc.add_id(16, 1, 0x0409, build_vs_version_info(&pkg_ver));

    // 4. RCDATA: Logo PNG
    let logo_path = workspace_root.join("assets/pepe_mark_64.png");
    if let Ok(logo_bytes) = fs::read(&logo_path) {
        rsrc.add_named(10, "PPL_LOGO_PNG", 0x0000, logo_bytes);
    }

    // 5. RCDATA: Horizon Java 25 FFM Agent JAR
    let agent_path = workspace_root.join("assets/ppl_rust_agent.jar");
    if let Ok(agent_bytes) = fs::read(&agent_path) {
        rsrc.add_named(10, "PPL_AGENT_JAR", 0x0000, agent_bytes);
    }

    // 6. RCDATA: Native Rust `ppl_core.dll` (for Java 25 Horizon FFM agent)
    if let Some(dll_path) = locate_ppl_core_dll(&out_dir) {
        println!("cargo:rerun-if-changed={}", dll_path.display());
        if let Ok(dll_bytes) = fs::read(&dll_path) {
            rsrc.add_named(10, "PPL_CORE_DLL", 0x0000, dll_bytes);
        }
    }

    // 7. RCDATA: Bundled assets/ + models/ ZIP
    if !no_bundle {
        let bundle_zip_path = out_dir.join("bundle.zip");
        if build_assets_bundle_zip(&workspace_root, &bundle_zip_path).is_ok() {
            if let Ok(zip_bytes) = fs::read(&bundle_zip_path) {
                rsrc.add_named(10, "PPL_BUNDLE_ZIP", 0x0000, zip_bytes);
            }
        }

        // 8. RCDATA: Modpack `pack/PPL-26.3-fabric.mrpack` (release by default, opt-in in debug)
        let should_embed_pack = !thin_pack && (profile == "release" || embed_pack_in_debug);
        if should_embed_pack {
            let mrpack_path = workspace_root.join("pack/PPL-26.3-fabric.mrpack");
            if mrpack_path.exists() {
                if let Ok(pack_bytes) = fs::read(&mrpack_path) {
                    rsrc.add_named(10, "PPL_PACK_MRPACK", 0x0000, pack_bytes);
                }
            }
        }
    }

    let obj_path = out_dir.join("ppl_resources.o");
    rsrc.write_coff_object(&obj_path)
        .expect("failed to write COFF .rsrc object");

    println!("cargo:rustc-link-arg-bin=PPL-Launcher={}", obj_path.display());
}

fn locate_ppl_core_dll(out_dir: &Path) -> Option<PathBuf> {
    if let Ok(p) = env::var("PPL_CORE_DLL_PATH") {
        let pb = PathBuf::from(p);
        if pb.is_file() {
            return Some(pb);
        }
    }
    // Check sibling target dirs: OUT_DIR = <target>/<triple>/<profile>/build/<crate>/out
    if let Some(triple_dir) = out_dir
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
    {
        for prof in ["release", "debug"] {
            let cand = triple_dir.join(prof).join("ppl_core.dll");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    if let Ok(tmp) = env::var("TEMP") {
        let cand = PathBuf::from(tmp)
            .join("ppl_rust_target")
            .join("x86_64-pc-windows-gnu")
            .join("release")
            .join("ppl_core.dll");
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

fn build_assets_bundle_zip(root: &Path, dst_zip: &Path) -> Result<(), String> {
    let file = File::create(dst_zip).map_err(|e| e.to_string())?;
    let mut zw = zip::ZipWriter::new(BufWriter::new(file));
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .compression_level(Some(6));

    for folder in ["assets", "models"] {
        let base = root.join(folder);
        if base.is_dir() {
            add_dir_recursive(root, &base, &mut zw, opts)?;
        }
    }
    zw.finish().map_err(|e| e.to_string())?;
    Ok(())
}

fn add_dir_recursive<W: Write + std::io::Seek>(
    root: &Path,
    dir: &Path,
    zw: &mut zip::ZipWriter<W>,
    opts: zip::write::SimpleFileOptions,
) -> Result<(), String> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .collect();
    entries.sort();

    for path in entries {
        if path.is_dir() {
            add_dir_recursive(root, &path, zw, opts)?;
            continue;
        }
        let fname = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(
            fname.as_str(),
            "potop.wav"
                | "potop.mp4"
                | "potop_cover.png"
                | "app.manifest"
                | "ppl_rust_agent.jar"
                | "desktop.ini"
                | "thumbs.db"
        ) || fname.ends_with(".tmp")
            || fname.ends_with(".bak")
        {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .replace('\\', "/");
        zw.start_file(&rel, opts).map_err(|e| e.to_string())?;
        let mut f = File::open(&path).map_err(|e| e.to_string())?;
        let mut buf = Vec::new();
        f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
        zw.write_all(&buf).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn add_ico_resources(rsrc: &mut CoffRsrcBuilder, ico: &[u8]) {
    if ico.len() < 6 {
        return;
    }
    let reserved = u16::from_le_bytes([ico[0], ico[1]]);
    let ico_type = u16::from_le_bytes([ico[2], ico[3]]);
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    if reserved != 0 || ico_type != 1 || count == 0 || ico.len() < 6 + count * 16 {
        return;
    }

    let mut grp = Vec::with_capacity(6 + count * 14);
    grp.extend_from_slice(&0u16.to_le_bytes());
    grp.extend_from_slice(&1u16.to_le_bytes());
    grp.extend_from_slice(&(count as u16).to_le_bytes());

    let mut valid_count = 0u16;
    for i in 0..count {
        let off = 6 + i * 16;
        let bytes_in_res =
            u32::from_le_bytes([ico[off + 8], ico[off + 9], ico[off + 10], ico[off + 11]]) as usize;
        let img_off =
            u32::from_le_bytes([ico[off + 12], ico[off + 13], ico[off + 14], ico[off + 15]]) as usize;
        if img_off + bytes_in_res > ico.len() || bytes_in_res == 0 {
            continue;
        }
        valid_count += 1;
        let icon_id = valid_count as u32;
        rsrc.add_id(3, icon_id, 0x0000, ico[img_off..img_off + bytes_in_res].to_vec());
        // GRPICONDIRENTRY: first 12 bytes of ICONDIRENTRY + u16 nID
        grp.extend_from_slice(&ico[off..off + 12]);
        grp.extend_from_slice(&(valid_count).to_le_bytes());
    }

    if valid_count > 0 {
        grp[4..6].copy_from_slice(&valid_count.to_le_bytes());
        rsrc.add_id(14, 1, 0x0000, grp);
    }
}

// ============================================================================
// Minimal Standards-Compliant VS_VERSIONINFO Builder (RT_VERSION, ID=1)
// ============================================================================

fn parse_ver_quad(ver: &str) -> (u16, u16, u16, u16) {
    let mut parts = ver.split('.').map(|s| s.parse::<u16>().unwrap_or(0));
    (
        parts.next().unwrap_or(1),
        parts.next().unwrap_or(3),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

fn pad4(v: &mut Vec<u8>) {
    while v.len() % 4 != 0 {
        v.push(0);
    }
}

fn push_utf16_null(v: &mut Vec<u8>, s: &str) {
    for u in s.encode_utf16() {
        v.extend_from_slice(&u.to_le_bytes());
    }
    v.extend_from_slice(&0u16.to_le_bytes());
}

fn make_ver_node(key: &str, w_type: u16, value_len: u16, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&0u16.to_le_bytes()); // wLength placeholder
    buf.extend_from_slice(&value_len.to_le_bytes());
    buf.extend_from_slice(&w_type.to_le_bytes());
    push_utf16_null(&mut buf, key);
    pad4(&mut buf);
    buf.extend_from_slice(value);
    for ch in children {
        pad4(&mut buf);
        buf.extend_from_slice(ch);
    }
    let total = buf.len() as u16;
    buf[0..2].copy_from_slice(&total.to_le_bytes());
    buf
}

fn make_ver_string(key: &str, val: &str) -> Vec<u8> {
    let mut vbytes = Vec::new();
    push_utf16_null(&mut vbytes, val);
    let w_val_len = (vbytes.len() / 2) as u16;
    make_ver_node(key, 1, w_val_len, &vbytes, &[])
}

fn build_vs_version_info(ver_str: &str) -> Vec<u8> {
    let (maj, min, pat, bld) = parse_ver_quad(ver_str);
    let ver_full = format!("{}.{}.{}.{}", maj, min, pat, bld);

    // VS_FIXEDFILEINFO (52 bytes)
    let mut ffi = Vec::with_capacity(52);
    let ver_ms = ((maj as u32) << 16) | (min as u32);
    let ver_ls = ((pat as u32) << 16) | (bld as u32);
    for word in [
        0xFEEF_04BDu32, // dwSignature
        0x0001_0000u32, // dwStrucVersion
        ver_ms,         // dwFileVersionMS
        ver_ls,         // dwFileVersionLS
        ver_ms,         // dwProductVersionMS
        ver_ls,         // dwProductVersionLS
        0x0000_003Fu32, // dwFileFlagsMask
        0x0000_0000u32, // dwFileFlags
        0x0004_0004u32, // dwFileOS (VOS_NT_WINDOWS32)
        0x0000_0001u32, // dwFileType (VFT_APP)
        0x0000_0000u32, // dwFileSubtype
        0x0000_0000u32, // dwFileDateMS
        0x0000_0000u32, // dwFileDateLS
    ] {
        ffi.extend_from_slice(&word.to_le_bytes());
    }

    let strings = vec![
        make_ver_string("CompanyName", "PPL Launcher"),
        make_ver_string("FileDescription", "PPL Launcher — PepeLand 26.3 Fabric (100% Rust)"),
        make_ver_string("FileVersion", &ver_full),
        make_ver_string("InternalName", "PPL-Launcher.exe"),
        make_ver_string("OriginalFilename", "PPL-Launcher.exe"),
        make_ver_string("ProductName", "PPL Launcher"),
        make_ver_string("ProductVersion", &ver_full),
    ];
    let str_table = make_ver_node("040904B0", 1, 0, &[], &strings);
    let str_file_info = make_ver_node("StringFileInfo", 1, 0, &[], &[str_table]);

    let trans_val: [u8; 4] = [0x09, 0x04, 0xB0, 0x04]; // 0x0409, 0x04B0
    let var_node = make_ver_node("Translation", 0, 4, &trans_val, &[]);
    let var_file_info = make_ver_node("VarFileInfo", 1, 0, &[], &[var_node]);

    make_ver_node("VS_VERSION_INFO", 0, ffi.len() as u16, &ffi, &[str_file_info, var_file_info])
}

// ============================================================================
// Pure-Rust AMD64 COFF `.rsrc` Object Generator
// ============================================================================

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum ResKey {
    Name(String), // Sorted BEFORE Id per PE spec (named entries precede ID entries)
    Id(u32),
}

struct CoffRsrcBuilder {
    // Type ID -> Name/ID -> Language ID -> Payload bytes
    tree: BTreeMap<u32, BTreeMap<ResKey, BTreeMap<u32, Vec<u8>>>>,
}

impl CoffRsrcBuilder {
    fn new() -> Self {
        Self { tree: BTreeMap::new() }
    }

    fn add_id(&mut self, type_id: u32, res_id: u32, lang: u32, data: Vec<u8>) {
        self.tree
            .entry(type_id)
            .or_default()
            .entry(ResKey::Id(res_id))
            .or_default()
            .insert(lang, data);
    }

    fn add_named(&mut self, type_id: u32, name: &str, lang: u32, data: Vec<u8>) {
        self.tree
            .entry(type_id)
            .or_default()
            .entry(ResKey::Name(name.to_ascii_uppercase()))
            .or_default()
            .insert(lang, data);
    }

    fn write_coff_object(&self, dst: &Path) -> Result<(), String> {
        // Compute exact layout of `.rsrc` section:
        // [L1 Dir][L2 Dirs...][L3 Dirs...][Strings][DataEntries][Payloads (aligned 8)]
        let type_count = self.tree.len();
        let l1_size = 16 + type_count * 8;

        let mut l2_offsets = Vec::with_capacity(type_count);
        let mut cursor = l1_size;
        for name_map in self.tree.values() {
            l2_offsets.push(cursor);
            cursor += 16 + name_map.len() * 8;
        }

        let mut l3_offsets = Vec::new();
        for name_map in self.tree.values() {
            for lang_map in name_map.values() {
                l3_offsets.push(cursor);
                cursor += 16 + lang_map.len() * 8;
            }
        }

        // Collect all unique resource names and encode IMAGE_RESOURCE_DIR_STRING_U
        let mut str_offsets: BTreeMap<String, usize> = BTreeMap::new();
        let mut str_blob: Vec<u8> = Vec::new();
        let str_base = cursor;
        for name_map in self.tree.values() {
            for k in name_map.keys() {
                if let ResKey::Name(s) = k {
                    if !str_offsets.contains_key(s) {
                        while str_blob.len() % 2 != 0 {
                            str_blob.push(0);
                        }
                        str_offsets.insert(s.clone(), str_base + str_blob.len());
                        let u16s: Vec<u16> = s.encode_utf16().collect();
                        str_blob.extend_from_slice(&(u16s.len() as u16).to_le_bytes());
                        for u in u16s {
                            str_blob.extend_from_slice(&u.to_le_bytes());
                        }
                    }
                }
            }
        }
        while (str_base + str_blob.len()) % 4 != 0 {
            str_blob.push(0);
        }
        cursor = str_base + str_blob.len();

        // Data entries (16 bytes each)
        let mut total_leaves = 0usize;
        for name_map in self.tree.values() {
            for lang_map in name_map.values() {
                total_leaves += lang_map.len();
            }
        }
        let data_entries_base = cursor;
        cursor += total_leaves * 16;
        while cursor % 8 != 0 {
            cursor += 1;
        }
        let payloads_base = cursor;

        // Compute payload offsets and total `.rsrc` raw size
        let mut leaf_offsets: Vec<(usize, usize)> = Vec::with_capacity(total_leaves);
        let mut p_cur = payloads_base;
        for name_map in self.tree.values() {
            for lang_map in name_map.values() {
                for bytes in lang_map.values() {
                    while p_cur % 8 != 0 {
                        p_cur += 1;
                    }
                    leaf_offsets.push((p_cur, bytes.len()));
                    p_cur += bytes.len();
                }
            }
        }
        while p_cur % 4 != 0 {
            p_cur += 1;
        }
        let rsrc_total_size = p_cur;

        // Build directory + strings + data entries header buffer (tiny, few KB)
        let mut hdr = Vec::with_capacity(payloads_base);
        // L1 Directory (all Type IDs)
        push_dir_header(&mut hdr, 0, type_count as u16);
        for (ti, &type_id) in self.tree.keys().enumerate() {
            hdr.extend_from_slice(&type_id.to_le_bytes());
            hdr.extend_from_slice(&(0x8000_0000u32 | l2_offsets[ti] as u32).to_le_bytes());
        }

        // L2 Directories
        let mut l3_idx = 0usize;
        for name_map in self.tree.values() {
            let named_cnt = name_map.keys().filter(|k| matches!(k, ResKey::Name(_))).count() as u16;
            let id_cnt = (name_map.len() as u16) - named_cnt;
            push_dir_header(&mut hdr, named_cnt, id_cnt);
            for k in name_map.keys() {
                let name_or_id = match k {
                    ResKey::Name(s) => 0x8000_0000u32 | (str_offsets[s] as u32),
                    ResKey::Id(id) => *id,
                };
                hdr.extend_from_slice(&name_or_id.to_le_bytes());
                hdr.extend_from_slice(&(0x8000_0000u32 | l3_offsets[l3_idx] as u32).to_le_bytes());
                l3_idx += 1;
            }
        }

        // L3 Directories
        let mut leaf_idx = 0usize;
        for name_map in self.tree.values() {
            for lang_map in name_map.values() {
                push_dir_header(&mut hdr, 0, lang_map.len() as u16);
                for &lang in lang_map.keys() {
                    let de_off = (data_entries_base + leaf_idx * 16) as u32;
                    hdr.extend_from_slice(&lang.to_le_bytes());
                    hdr.extend_from_slice(&de_off.to_le_bytes());
                    leaf_idx += 1;
                }
            }
        }

        // Strings
        hdr.extend_from_slice(&str_blob);
        assert_eq!(hdr.len(), data_entries_base);

        // Data entries + relocations (IMAGE_REL_AMD64_ADDR32NB = 3)
        let mut reloc_vas: Vec<u32> = Vec::with_capacity(total_leaves);
        for (i, &(payload_off, payload_len)) in leaf_offsets.iter().enumerate() {
            reloc_vas.push((data_entries_base + i * 16) as u32);
            hdr.extend_from_slice(&(payload_off as u32).to_le_bytes()); // OffsetToData (relocated!)
            hdr.extend_from_slice(&(payload_len as u32).to_le_bytes()); // Size
            hdr.extend_from_slice(&0u32.to_le_bytes()); // CodePage
            hdr.extend_from_slice(&0u32.to_le_bytes()); // Reserved
        }
        while hdr.len() < payloads_base {
            hdr.push(0);
        }

        // Stream COFF object to disk without duplicating 125 MB in RAM
        let ptr_to_raw = 60u32; // 20 (COFF header) + 40 (1 section header)
        let ptr_to_relocs = ptr_to_raw + rsrc_total_size as u32;
        let ptr_to_syms = ptr_to_relocs + (reloc_vas.len() as u32) * 10;

        let f = File::create(dst).map_err(|e| e.to_string())?;
        let mut w = BufWriter::with_capacity(1024 * 1024, f);

        // COFF IMAGE_FILE_HEADER (20 bytes)
        w.write_all(&0x8664u16.to_le_bytes()).map_err(|e| e.to_string())?; // Machine = AMD64
        w.write_all(&1u16.to_le_bytes()).map_err(|e| e.to_string())?;      // NumberOfSections = 1
        w.write_all(&0u32.to_le_bytes()).map_err(|e| e.to_string())?;      // TimeDateStamp
        w.write_all(&ptr_to_syms.to_le_bytes()).map_err(|e| e.to_string())?;
        w.write_all(&1u32.to_le_bytes()).map_err(|e| e.to_string())?;      // NumberOfSymbols = 1
        w.write_all(&0u16.to_le_bytes()).map_err(|e| e.to_string())?;      // SizeOfOptionalHeader
        w.write_all(&0u16.to_le_bytes()).map_err(|e| e.to_string())?;      // Characteristics

        // IMAGE_SECTION_HEADER `.rsrc` (40 bytes)
        w.write_all(b".rsrc\0\0\0").map_err(|e| e.to_string())?;
        w.write_all(&0u32.to_le_bytes()).map_err(|e| e.to_string())?;      // VirtualSize
        w.write_all(&0u32.to_le_bytes()).map_err(|e| e.to_string())?;      // VirtualAddress
        w.write_all(&(rsrc_total_size as u32).to_le_bytes()).map_err(|e| e.to_string())?;
        w.write_all(&ptr_to_raw.to_le_bytes()).map_err(|e| e.to_string())?;
        w.write_all(&ptr_to_relocs.to_le_bytes()).map_err(|e| e.to_string())?;
        w.write_all(&0u32.to_le_bytes()).map_err(|e| e.to_string())?;      // PointerToLinenumbers
        w.write_all(&(reloc_vas.len() as u16).to_le_bytes()).map_err(|e| e.to_string())?;
        w.write_all(&0u16.to_le_bytes()).map_err(|e| e.to_string())?;      // NumberOfLinenumbers
        w.write_all(&0x4000_0040u32.to_le_bytes()).map_err(|e| e.to_string())?; // INITIALIZED_DATA | MEM_READ

        // Raw `.rsrc` bytes
        w.write_all(&hdr).map_err(|e| e.to_string())?;
        let mut written = hdr.len();
        for name_map in self.tree.values() {
            for lang_map in name_map.values() {
                for bytes in lang_map.values() {
                    while written % 8 != 0 {
                        w.write_all(&[0u8]).map_err(|e| e.to_string())?;
                        written += 1;
                    }
                    w.write_all(bytes).map_err(|e| e.to_string())?;
                    written += bytes.len();
                }
            }
        }
        while written < rsrc_total_size {
            w.write_all(&[0u8]).map_err(|e| e.to_string())?;
            written += 1;
        }

        // Relocations (10 bytes each)
        for va in &reloc_vas {
            w.write_all(&va.to_le_bytes()).map_err(|e| e.to_string())?;
            w.write_all(&0u32.to_le_bytes()).map_err(|e| e.to_string())?; // SymbolTableIndex = 0 (.rsrc)
            w.write_all(&3u16.to_le_bytes()).map_err(|e| e.to_string())?; // IMAGE_REL_AMD64_ADDR32NB
        }

        // Symbol Table (1 entry = 18 bytes)
        w.write_all(b".rsrc\0\0\0").map_err(|e| e.to_string())?;
        w.write_all(&0u32.to_le_bytes()).map_err(|e| e.to_string())?; // Value
        w.write_all(&1i16.to_le_bytes()).map_err(|e| e.to_string())?; // SectionNumber = 1
        w.write_all(&0u16.to_le_bytes()).map_err(|e| e.to_string())?; // Type
        w.write_all(&[3u8, 0u8]).map_err(|e| e.to_string())?;         // IMAGE_SYM_CLASS_STATIC, Aux=0

        // Empty COFF String Table (size = 4)
        w.write_all(&4u32.to_le_bytes()).map_err(|e| e.to_string())?;
        w.flush().map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn push_dir_header(buf: &mut Vec<u8>, named: u16, ids: u16) {
    buf.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
    buf.extend_from_slice(&0u32.to_le_bytes()); // TimeDateStamp
    buf.extend_from_slice(&0u16.to_le_bytes()); // MajorVersion
    buf.extend_from_slice(&0u16.to_le_bytes()); // MinorVersion
    buf.extend_from_slice(&named.to_le_bytes());
    buf.extend_from_slice(&ids.to_le_bytes());
}
