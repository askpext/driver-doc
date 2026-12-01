fn main() {
    println!("cargo:rerun-if-changed=build.rs");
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
