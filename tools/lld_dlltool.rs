//! Tiny zero-dependency `dlltool` shim for `x86_64-pc-windows-gnu` `raw-dylib` crates.
//! Translates GNU `dlltool -d <def> -D <dll> -l <out.lib>` into Rust's bundled
//! `lld-link.exe /lib /def:<def> /out:<out.lib> /machine:x64` (needs zero MinGW `as.exe`).

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::{exit, Command};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut def_file = String::new();
    let mut dll_name = String::new();
    let mut out_lib = String::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-d" | "--input-def" if i + 1 < args.len() => {
                def_file = args[i + 1].clone();
                i += 2;
            }
            "-D" | "--dllname" if i + 1 < args.len() => {
                dll_name = args[i + 1].clone();
                i += 2;
            }
            "-l" | "--output-lib" if i + 1 < args.len() => {
                out_lib = args[i + 1].clone();
                i += 2;
            }
            _ => i += 1,
        }
    }

    if def_file.is_empty() || out_lib.is_empty() {
        eprintln!("lld_dlltool: missing -d or -l");
        exit(2);
    }

    // Ensure `.def` starts with `LIBRARY <dll_name>` if rustc passed `-D <dll_name>`
    let mut effective_def = PathBuf::from(&def_file);
    let mut temp_def: Option<PathBuf> = None;
    if !dll_name.is_empty() {
        if let Ok(text) = fs::read_to_string(&def_file) {
            let has_lib = text
                .lines()
                .any(|l| l.trim_start().to_ascii_uppercase().starts_with("LIBRARY "));
            if !has_lib {
                let p = PathBuf::from(format!("{}.lld.def", def_file));
                let patched = format!("LIBRARY \"{}\"\n{}", dll_name, text);
                if fs::write(&p, patched).is_ok() {
                    effective_def = p.clone();
                    temp_def = Some(p);
                }
            }
        }
    }

    let lld_link = env::var("PPL_LLD_LINK").unwrap_or_else(|_| {
        let home = env::var("USERPROFILE").unwrap_or_else(|_| r"C:\Users\PC2".into());
        format!(
            r"{}\.rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\gcc-ld\lld-link.exe",
            home
        )
    });

    let status = Command::new(&lld_link)
        .arg("/lib")
        .arg(format!("/def:{}", effective_def.display()))
        .arg(format!("/out:{}", out_lib))
        .arg("/machine:x64")
        .status();

    if let Some(td) = temp_def {
        let _ = fs::remove_file(td);
    }

    match status {
        Ok(s) if s.success() => exit(0),
        Ok(s) => exit(s.code().unwrap_or(1)),
        Err(e) => {
            eprintln!("lld_dlltool: failed to invoke {}: {}", lld_link, e);
            exit(1);
        }
    }
}
