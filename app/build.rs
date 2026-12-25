//! Windows: gives rusted.exe its icon, version and manifest.

use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../data/windows");
    if env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    let data = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../data/windows");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("rusted-res.o");
    let v = |n: &str| env::var(format!("CARGO_PKG_VERSION_{n}")).unwrap();
    // MSYS2 has it as plain windres, a cross compiler with its prefix.
    let tool = if cfg!(windows) { "windres" } else { "x86_64-w64-mingw32-windres" };
    let status = Command::new(tool)
        .current_dir(&data)
        .arg(format!("-DV_MAJOR={}", v("MAJOR")))
        .arg(format!("-DV_MINOR={}", v("MINOR")))
        .arg(format!("-DV_PATCH={}", v("PATCH")))
        .args(["-O", "coff", "-i", "rusted.rc", "-o"])
        .arg(&out)
        .status()
        .unwrap_or_else(|e| panic!("couldn't run {tool}: {e}"));
    assert!(status.success(), "{tool} failed");
    println!("cargo:rustc-link-arg-bins={}", out.display());
}
