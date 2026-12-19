use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=../../assets/inkbridge.ico");
    println!("cargo:rerun-if-changed=../../assets/inkbridge.rc");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let assets_dir = manifest_dir.join("../../assets");
    let rc_file = assets_dir.join("inkbridge.rc");
    let out_res = PathBuf::from(env::var("OUT_DIR").unwrap()).join("inkbridge.res");

    let windres = if Command::new("x86_64-w64-mingw32-windres")
        .arg("--version")
        .output()
        .is_ok()
    {
        "x86_64-w64-mingw32-windres"
    } else {
        "windres"
    };

    let status = Command::new(windres)
        .arg(&rc_file)
        .arg("-I")
        .arg(&assets_dir)
        .arg("-O")
        .arg("coff")
        .arg("-o")
        .arg(&out_res)
        .status()
        .expect("failed to run windres to embed Windows .exe icon");
    assert!(status.success(), "windres failed");

    println!("cargo:rustc-link-arg={}", out_res.display());
}
