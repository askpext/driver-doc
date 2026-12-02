fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/brand/nook.rc");
    println!("cargo:rerun-if-changed=assets/brand/nook.ico");
    println!("cargo:rerun-if-env-changed=RC");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        embed_icon();
    }
    // Rune's large Windows dependency graph can overflow MSVC's development PDB
    // even with Rust debug info disabled. This affects only this app's local
    // debug/test link; no dependency rebuild or system setting change is needed.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
        && std::env::var("PROFILE").as_deref() == Ok("debug")
    {
        println!("cargo:rustc-link-arg=/PDB:NONE");
        println!("cargo:rustc-link-arg=/DEBUG:NONE");
    }
}

fn embed_icon() {
    use std::{path::PathBuf, process::Command};
    let resource = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("nook.res");
    let compiler = std::env::var_os("RC")
        .map(PathBuf::from)
        .or_else(|| {
            let kits =
                PathBuf::from(std::env::var_os("ProgramFiles(x86)")?).join("Windows Kits/10/bin");
            let host = std::env::var("HOST").unwrap_or_default();
            let arch = if host.starts_with("aarch64") {
                "arm64"
            } else {
                "x64"
            };
            let mut versions: Vec<_> = std::fs::read_dir(kits)
                .ok()?
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .collect();
            versions.sort();
            versions
                .into_iter()
                .rev()
                .map(|p| p.join(arch).join("rc.exe"))
                .find(|p| p.is_file())
        })
        .unwrap_or_else(|| PathBuf::from("rc.exe"));
    let status = Command::new(compiler)
        .arg("/nologo")
        .arg("/I")
        .arg("assets/brand")
        .arg("/fo")
        .arg(&resource)
        .arg("assets/brand/nook.rc")
        .status()
        .expect(
            "Windows SDK resource compiler missing; install the Windows SDK or set RC to rc.exe",
        );
    assert!(status.success(), "Could not compile the Nook icon resource");
    println!("cargo:rustc-link-arg-bin=driver-doc={}", resource.display());
}
