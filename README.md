# Driver Doc

A minimal Windows 11 driver dashboard built with Rust + [Rune](https://github.com/anomalyco/rune). Browse drivers, inspect details, and compare local snapshots.

![Driver Doc](docs/screenshot.png)

Requires Git, rustup, Visual Studio C++ Build Tools, and the Windows SDK.

```powershell
.\scripts\setup.ps1
cargo run --locked
```

Read-only inventory. [Lucide](https://lucide.dev) icons; AI-generated background.
