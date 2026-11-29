# Driver Doc

A minimal Windows 11 driver dashboard built with Rust and [Rune](https://github.com/anomalyco/rune). See what is installed, inspect device problems, and compare driver snapshots through a simple icon-first interface.

![Driver Doc](docs/screenshot.png)

## Download and run

**[Download Driver Doc for Windows x64](https://github.com/askpext/driver-doc/releases/latest/download/DriverDoc-windows-x64.exe)** · [All releases](https://github.com/askpext/driver-doc/releases)

Download the `.exe` and open it. **No Rust, installer, developer tools, or account required.** A ZIP containing the same executable, a quick-start guide, and third-party notices is also available on the release page.

Requires **Windows 11 x64** (Intel/AMD). The first release is unsigned, so Windows may display an unknown-publisher or reputation prompt. SHA-256 checksums are included with each release.

## What it does

- Six device groups: **Sound, Graphics, Network, Storage, Accessories, and System**.
- A searchable list of installed drivers, with Windows-reported device problems highlighted.
- Driver versions, providers, dates, packages, signature metadata, and copyable device IDs.
- Local snapshots showing changed versions/packages, newly listed devices, and devices absent from the latest scan.
- A permanent illustrated background, subtle glass tiles, and smooth navigation. Use **Back** or **Escape** to return.

Choose a category, then a driver to see its details. **All drivers** searches across categories; the refresh icon scans again. The clock icon opens snapshots.

## Local and read-only

Driver Doc reads Windows' built-in driver inventory. It does **not** download, install, remove, or automatically update drivers. No account or telemetry is implemented.

Snapshots are saved in `%LOCALAPPDATA%\DriverDoc`. It keeps one baseline until you replace it. An absent device may simply be unplugged, and an older driver date alone does not mean an update is needed.

## Build from source

Developer builds require Git, rustup, Visual Studio C++ Build Tools, and the Windows SDK. Rust and Rune are pinned by the project.

```powershell
.\scripts\setup.ps1
cargo run --locked
```

```powershell
cargo test --locked
.\scripts\build-release.ps1
```

The release script builds an optimized x64 executable with a statically linked C runtime and packages it under `artifacts/release`. Release binaries omit Rune's development tooling; use `--features tooling` when building a release for headless screenshots.

[Lucide](https://lucide.dev) icons, [Rune](https://github.com/anomalyco/rune), and bundled fonts retain their upstream notices in [THIRD_PARTY_NOTICES.txt](THIRD_PARTY_NOTICES.txt). The background is AI-generated.
