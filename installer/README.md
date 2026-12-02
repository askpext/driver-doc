# Windows packages

`.github/workflows/windows.yml` runs on pushes to `main`, pull requests, version
tags, and manual dispatch. Windows 2022 builds with the repository's pinned Rust
toolchain and Rune revision. Official GitHub actions are pinned to commit SHAs.

The workflow runs Rust and phone tests, creates an optimized static-CRT portable
build, packages an MSI with WiX 5.0.2, smoke-tests installation/uninstall on the
disposable runner, and uploads the tested files with SHA-256 checksums.

## Downloads and releases

Every successful run exposes a `nook-windows-x64-<run>` artifact for 30 days:

- `Nook-windows-x64.exe`: portable executable, no installation.
- `Nook-windows-x64.zip`: executable, quick-start guide, third-party notices.
- `Nook-windows-x64.msi`: current-user Windows installer with embedded payload.
- `SHA256SUMS.txt`: hashes for the EXE, ZIP, and MSI.

Main/PR/manual branch builds do not publish a release. A `vMAJOR.MINOR.PATCH` tag
must match `Cargo.toml`; after testing, it publishes a new GitHub release with
the same downloads. Existing releases are not overwritten by a rerun. Release
publication has `contents: write`; the build job only has repository read access.

## Installation and versioning

The MSI installs to `%LOCALAPPDATA%\Nook`, creates a Start-menu shortcut, and
registers with Installed Apps. It does not install a service, startup entry, file
association, or firewall rule. It never owns the existing `DriverDoc` data folder,
so uninstall leaves notes, pins, snapshots, and download metadata alone.

The app version remains the Cargo version. The MSI version is
`CargoMajor.CargoMinor.GitHubRunNumber`: Windows Installer compares three numeric
fields, and using a run number lets continuous builds upgrade each other without
editing source on every push. Limits are `255.255.65535`; the workflow fails
explicitly if they are exceeded. A higher major/minor starts a new version range.
Same-run rebuilds may replace the same MSI version; lower MSI versions are blocked.
Keep the UpgradeCode and component GUID in `Nook.wxs` stable across updates.

Windows 11 x64 is the supported app platform. Packaging tools are required only
on the build machine. Outputs are unsigned; checksums identify file contents but
do not replace Authenticode signing or establish publisher reputation.

## Package locally

With the Windows build prerequisites and a .NET 8 SDK/runtime available:

```powershell
.\scripts\setup.ps1 -DependenciesOnly
.\scripts\build-release.ps1
dotnet tool install wix --tool-path .tools/wix --version 5.0.2
$env:DOTNET_ROLL_FORWARD = 'Major'
.\scripts\build-installer.ps1 -InstallerVersion 0.1.1 -WixExecutable ./.tools/wix/wix.exe
```

Use an appropriate increasing installer version locally. WiX 5 targets an earlier
.NET runtime; `DOTNET_ROLL_FORWARD=Major` lets it run on the installed .NET 8 runtime.
The CI job sets that variable for the packaging tool, not for Nook's native EXE.

`test-installer.ps1` deliberately refuses to run outside GitHub-hosted CI, because
it installs and removes the package. Local format validation can compile the MSI
without installing it. CI preserves verbose MSI logs as a seven-day artifact on
failure. No developer machine installation is part of the workflow setup.
