param(
    [string]$BuildDirectory = '',
    [string]$OutputDirectory = ''
)
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path -Parent $PSScriptRoot
if (-not $BuildDirectory) { $BuildDirectory = Join-Path $projectRoot 'target\portable' }
if (-not $OutputDirectory) { $OutputDirectory = Join-Path $projectRoot 'artifacts\release' }
$versionLine = Get-Content (Join-Path $projectRoot 'Cargo.toml') | Where-Object { $_ -match '^version\s*=' } | Select-Object -First 1
$version = [regex]::Match($versionLine, '"([^"]+)"').Groups[1].Value
$previousRustFlags = $env:RUSTFLAGS
Push-Location $projectRoot
try {
    # An explicit target keeps static-CRT flags off host-side procedural macros.
    $env:RUSTFLAGS = (($previousRustFlags + ' -C target-feature=+crt-static').Trim())
    cargo build --release --locked --target x86_64-pc-windows-msvc --target-dir $BuildDirectory
    if ($LASTEXITCODE -ne 0) { throw 'Portable release build failed' }
    New-Item -ItemType Directory -Force $OutputDirectory | Out-Null
    $executable = Join-Path $OutputDirectory 'Nook-windows-x64.exe'
    Copy-Item -LiteralPath (Join-Path $BuildDirectory 'x86_64-pc-windows-msvc\release\driver-doc.exe') -Destination $executable -Force
    $notices = Join-Path $OutputDirectory 'THIRD_PARTY_NOTICES.txt'
    Copy-Item -LiteralPath (Join-Path $projectRoot 'THIRD_PARTY_NOTICES.txt') -Destination $notices -Force
    $guide = Join-Path $OutputDirectory 'README.txt'
    $guideText = "Nook $version for Windows 11 x64`r`n`r`nRun Nook-windows-x64.exe for the portable app, or use Nook-windows-x64.msi to install it for your Windows account. No Rust or developer tools are required.`r`n`r`nDrivers, processes, storage, files, downloads, apps, Control Center, clipboard, Discover, Notes, Workspaces, Excalidraw, and Pocket in one workspace. Optional local CLI and MCP access is available from Agent access.`r`n`r`nExcalidraw requires Microsoft Edge WebView2 Runtime, normally included with Windows 11. Its canvas loads only when opened.`r`n`r`nSaved data remains in %LOCALAPPDATA%\DriverDoc for compatibility. Uninstalling the MSI preserves your notes and saved data. Pocket and clipboard capture are opt-in. Use Pocket only on trusted Wi-Fi; its local HTTP connection is not encrypted.`r`n`r`nThese builds are unsigned. Windows may display an unknown-publisher warning.`r`n`r`nSource and issues: https://github.com/askpext/nook`r`n"
    [IO.File]::WriteAllText($guide, $guideText, [Text.UTF8Encoding]::new($false))
    $archive = Join-Path $OutputDirectory 'Nook-windows-x64.zip'
    Compress-Archive -LiteralPath @($executable, $notices, $guide) -DestinationPath $archive -Force
    $checksums = @($executable, $archive) | ForEach-Object {
        $hash = Get-FileHash -LiteralPath $_ -Algorithm SHA256
        $hash.Hash.ToLowerInvariant() + '  ' + [IO.Path]::GetFileName($_)
    }
    [IO.File]::WriteAllText((Join-Path $OutputDirectory 'SHA256SUMS.txt'), ($checksums -join "`n") + "`n", [Text.UTF8Encoding]::new($false))
    Get-ChildItem -LiteralPath $OutputDirectory -File | Select-Object Name, Length
} finally {
    $env:RUSTFLAGS = $previousRustFlags
    Pop-Location
}
