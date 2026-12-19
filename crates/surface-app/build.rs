use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let assets_dir = manifest_dir
        .join("../../assets")
        .canonicalize()
        .expect("assets/ directory not found");
    let rc_path = assets_dir.join("inkbridge.rc");
    let ico_path = assets_dir.join("inkbridge.ico");

    println!("cargo:rerun-if-changed={}", rc_path.display());
    println!("cargo:rerun-if-changed={}", ico_path.display());

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let obj_path = out_dir.join("inkbridge_res.o");

    let status = Command::new("x86_64-w64-mingw32-windres")
        .arg("-I")
        .arg(&assets_dir)
        .arg("-i")
        .arg(&rc_path)
        .arg("-O")
        .arg("coff")
        .arg("-o")
        .arg(&obj_path)
        .status()
        .expect("failed to execute x86_64-w64-mingw32-windres");

    assert!(status.success(), "windres failed to compile inkbridge.rc");
    println!("cargo:rustc-link-arg-bin=ink-surface-app={}", obj_path.display());
}
