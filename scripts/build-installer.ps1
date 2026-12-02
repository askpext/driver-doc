param(
    [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$InstallerVersion,
    [string]$OutputDirectory = '',
    [string]$WixExecutable = 'wix'
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (-not $OutputDirectory) { $OutputDirectory = Join-Path $root 'artifacts\release' }
$parts = $InstallerVersion.Split('.') | ForEach-Object { [int]$_ }
if ($parts[0] -gt 255 -or $parts[1] -gt 255 -or $parts[2] -gt 65535) {
    throw 'MSI version fields must be at most 255.255.65535.'
}
$payload = (Resolve-Path -LiteralPath $OutputDirectory).Path
$executable = Join-Path $payload 'Nook-windows-x64.exe'
foreach ($file in @($executable, (Join-Path $payload 'THIRD_PARTY_NOTICES.txt'), (Join-Path $payload 'README.txt'), (Join-Path $payload 'Nook-windows-x64.zip'))) {
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw "Missing release payload: $file" }
}
$installer = Join-Path $payload 'Nook-windows-x64.msi'
& $WixExecutable build (Join-Path $root 'installer\Nook.wxs') -arch x64 `
    -d "InstallerVersion=$InstallerVersion" -d "Executable=$executable" `
    -d "PayloadDirectory=$payload" -d "ProjectRoot=$root" `
    -intermediateFolder (Join-Path $payload '.wix') -pdbtype none -o $installer
if ($LASTEXITCODE -ne 0) { throw 'MSI packaging failed' }
$checksums = foreach ($name in @('Nook-windows-x64.exe', 'Nook-windows-x64.zip', 'Nook-windows-x64.msi')) {
    $hash = Get-FileHash -LiteralPath (Join-Path $payload $name) -Algorithm SHA256
    $hash.Hash.ToLowerInvariant() + '  ' + $name
}
[IO.File]::WriteAllText((Join-Path $payload 'SHA256SUMS.txt'), ($checksums -join "`n") + "`n", [Text.UTF8Encoding]::new($false))
Get-Item -LiteralPath $installer | Select-Object Name, Length
